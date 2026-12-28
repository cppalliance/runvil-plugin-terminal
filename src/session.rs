//! Supervises the sandbox helper and drains output even between Host polls.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use runvil_plugin_sdk::ToolCall;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::api::Exec;
use crate::shell::Shell;
use crate::workspace::Workspace;

const CAP: usize = 1024 * 1024;

#[derive(Default)]
struct Capture {
    tail: VecDeque<u8>,
    total: usize,
}

impl Capture {
    fn push(&mut self, bytes: &[u8]) {
        self.total = self.total.saturating_add(bytes.len());
        self.tail.extend(bytes);
        self.tail.drain(..self.tail.len().saturating_sub(CAP));
    }

    fn take(&mut self, tokens: Option<usize>) -> Value {
        let limit = tokens.unwrap_or(CAP / 4).saturating_mul(4).min(CAP);
        let skipped = self.total.saturating_sub(limit);
        let cut = self.tail.len().saturating_sub(limit);
        let text = String::from_utf8_lossy(&self.tail.make_contiguous()[cut..]);
        let output = if skipped == 0 {
            text.into_owned()
        } else {
            format!("[{skipped} earlier bytes omitted]\n{text}")
        };
        let result = json!({"output":output,"original_token_count":self.total.div_ceil(4)});
        self.tail.clear();
        self.total = 0;
        result
    }
}

type Output = Arc<Mutex<Capture>>;

fn drain(mut reader: impl Read, output: &Output, updates: &tokio::sync::mpsc::Sender<String>) {
    let mut chunk = [0; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => {
                let bytes = &chunk[..n];
                output
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(bytes);
                let _ = updates.try_send(String::from_utf8_lossy(bytes).into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

fn helper() -> Result<PathBuf, String> {
    let path = std::env::var_os("RUNVIL_TERMINAL_HELPER")
        .map(PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            Some(exe.with_file_name(format!("terminal-sandbox{}", std::env::consts::EXE_SUFFIX)))
        });
    path.filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| "Set RUNVIL_TERMINAL_HELPER to the absolute path of the installed terminal-sandbox executable.".into())
}

fn environment(workspace: &Workspace) -> Vec<(&'static str, OsString)> {
    let mut vars: Vec<_> = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "PATHEXT"]
        .into_iter()
        .filter_map(|k| std::env::var_os(k).map(|v| (k, v)))
        .collect();
    #[cfg(windows)]
    vars.push(("PATH", std::env::var_os("PATH").unwrap_or_default()));
    #[cfg(unix)]
    vars.push(("PATH", "/usr/bin:/bin".into()));
    for key in [
        "HOME",
        "TMP",
        "TEMP",
        "TMPDIR",
        "LOCALAPPDATA",
        "USERPROFILE",
    ] {
        vars.push((key, workspace.scratch.clone().into_os_string()));
    }
    vars.extend([
        ("LANG", "C.UTF-8".into()),
        ("TERM", "dumb".into()),
        ("NO_COLOR", "1".into()),
    ]);
    vars
}

pub(crate) struct Session {
    output: Output,
    updates: tokio::sync::mpsc::Receiver<String>,
    status: watch::Receiver<Option<Result<i32, String>>>,
}

impl Session {
    pub(crate) fn start(
        runtime: &Handle,
        workspace: Workspace,
        shell: &Shell,
        args: &Exec,
    ) -> Self {
        let output = Output::default();
        let capture = Arc::clone(&output);
        let (sender, updates) = tokio::sync::mpsc::channel(8);
        let (done, status) = watch::channel(None);
        let mut command = vec![shell.path.clone().into_os_string()];
        command.extend(
            shell
                .args(&args.cmd, args.login)
                .into_iter()
                .map(OsString::from),
        );
        runtime.spawn_blocking(move || {
            let result = supervise(&workspace, command, &capture, &sender, &done);
            drop(workspace);
            done.send_replace(Some(result));
        });
        Self {
            output,
            updates,
            status,
        }
    }

    pub(crate) async fn wait(
        &mut self,
        call: ToolCall<'_>,
        tokens: Option<usize>,
    ) -> Result<Value, String> {
        let start = Instant::now();
        loop {
            tokio::select! {
                result = self.status.changed() => {
                    result.map_err(|_| "Terminal supervisor ended unexpectedly.")?;
                    break;
                }
                Some(text) = self.updates.recv() => call.emit(&text),
            }
        }
        while let Ok(text) = self.updates.try_recv() {
            call.emit(&text);
        }
        let code = self
            .status
            .borrow()
            .clone()
            .ok_or("Missing command outcome.")??;
        let mut result = self
            .output
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(tokens);
        result["exit_code"] = code.into();
        result["wall_time_seconds"] = start.elapsed().as_secs_f64().into();
        Ok(result)
    }
}

fn supervise(
    workspace: &Workspace,
    command: Vec<OsString>,
    output: &Output,
    updates: &tokio::sync::mpsc::Sender<String>,
    done: &watch::Sender<Option<Result<i32, String>>>,
) -> Result<i32, String> {
    let private = tempfile::tempdir().map_err(|_| "Cannot create launcher control directory.")?;
    let error = private.path().join("error");
    let mut launch = Command::new(helper()?);
    launch
        .env_clear()
        .envs(environment(workspace))
        .current_dir(&workspace.cwd)
        .arg(&error)
        .arg(&workspace.root)
        .arg(&workspace.scratch)
        .arg(if workspace.writable { "write" } else { "read" })
        .args(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        launch.creation_flags(0x0800_0000);
    }
    if done.is_closed() {
        return Err("Terminal cancelled before launch.".into());
    }
    let mut child = launch
        .spawn()
        .map_err(|e| format!("Sandbox launcher: {e}"))?;
    let status = std::thread::scope(|scope| {
        let stdout = child
            .stdout
            .take()
            .expect("stdout was configured as a pipe");
        let stderr = child
            .stderr
            .take()
            .expect("stderr was configured as a pipe");
        scope.spawn(move || drain(stdout, output, updates));
        scope.spawn(move || drain(stderr, output, updates));
        loop {
            if done.is_closed() {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Terminal cancelled.");
            }
            match child.try_wait() {
                Ok(Some(status)) => return status.code().ok_or("Sandbox interrupted."),
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Could not confirm terminal exit.");
                }
            }
        }
    })?;
    match std::fs::read_to_string(error) {
        Ok(reason) => Err(reason),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(status),
        Err(_) => Err("Cannot verify launch status.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_bounded_and_drained_once() {
        let mut capture = Capture::default();
        capture.push(&vec![b'x'; CAP]);
        capture.push(b"done");
        assert_eq!(capture.tail.len(), CAP);
        assert_eq!(
            capture.take(Some(1))["output"],
            format!("[{CAP} earlier bytes omitted]\ndone")
        );
        assert_eq!(capture.take(None)["output"], "");
    }
}
