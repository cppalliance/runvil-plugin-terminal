//! Drives the Plugin through the SDK's Host and real OS sandbox.

use std::sync::{Arc, Mutex};

use plugin_terminal::Terminal;
use runvil_plugin_sdk::testing::{self, Decision};
use runvil_plugin_sdk::{Caller, ToolErrorKind};
use serde_json::{Value, json};

const PACK: &str = "runvil/terminal";

fn read_only(dir: &tempfile::TempDir) -> String {
    json!({"runvil/terminal":{"root":dir.path().canonicalize().unwrap()}}).to_string()
}

// Pass the exact Cargo-built launcher without changing the test process's
// environment while other threads are running.
fn native_test() -> bool {
    let launcher = env!("CARGO_BIN_EXE_terminal-sandbox");
    if std::env::var_os("RUNVIL_TERMINAL_HELPER").as_deref() == Some(launcher.as_ref()) {
        return true;
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .env("RUNVIL_TERMINAL_HELPER", launcher)
        .args(["--exact", std::thread::current().name().unwrap()])
        .status()
        .unwrap();
    assert!(status.success());
    false
}

#[test]
fn shell_identity_is_visible_before_execution() {
    let loaded = testing::load::<Terminal>().unwrap();
    let pack = loaded.new_pack(PACK).unwrap();
    let identity = pack
        .start("shell", "{}")
        .with_caller(Caller::Script)
        .run()
        .unwrap()
        .unwrap();
    let info: Value = serde_json::from_str(identity.text()).unwrap();
    let rendered = pack.render("0.1", "{}", pack.tools()).unwrap();
    let exec = &rendered[0];
    assert_eq!(exec.wire_name(), Some("exec_command"));
    assert!(exec.description().contains(info["name"].as_str().unwrap()));
    assert!(
        exec.description()
            .contains(info["version"].as_str().unwrap())
    );
    assert!(rendered.iter().all(|t| t.name() != "shell"));
    assert!(pack.call("shell", "{}").unwrap().is_err());
}

#[test]
fn refusal_precedes_workspace_io_and_unknown_arguments_never_prompt() {
    let loaded = testing::load::<Terminal>().unwrap();
    let pack = loaded.new_pack(PACK).unwrap();
    for cmd in [
        json!({"cmd":" "}),
        json!({"cmd":"pwd","shell":"invalid"}),
        json!({"cmd":"pwd","sandbox_permissions":"require_escalated"}),
    ] {
        let error = pack
            .start("exec", &cmd.to_string())
            .with_approval(|_| panic!("invalid"))
            .run()
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), ToolErrorKind::InvalidArguments);
    }
    let dir = tempfile::tempdir().unwrap();
    let pack = pack.with_resources(read_only(&dir));
    let denied = pack
        .start("exec", r#"{"cmd":"echo hello"}"#)
        .with_approval(|request| {
            assert_eq!(request.action(), "terminal.run");
            assert!(
                request
                    .details()
                    .iter()
                    .any(|(k, v)| k == "Command" && v == "echo hello")
            );
            Decision::Deny
        })
        .run()
        .unwrap()
        .unwrap_err();
    assert_eq!(denied.message(), "permission denied");
}

#[test]
fn native_grant_never_widens_on_denial_or_disabled_review() {
    if !native_test() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let loaded = testing::load::<Terminal>().unwrap();
    let pack = loaded.new_pack(PACK).unwrap().with_resources(
        json!({"runvil/terminal":{"root":dir.path().canonicalize().unwrap(),"writable":true}})
            .to_string(),
    );
    let request = json!({"cmd":"echo approved > proof"}).to_string();
    let denied = pack
        .start("exec", &request)
        .with_approval(|_| Decision::Deny)
        .run()
        .unwrap();
    assert!(denied.is_err());
    assert!(!dir.path().join("proof").exists());
    let result = pack
        .start("exec", &request)
        .with_approval(|_| Decision::AllowOnce)
        .run()
        .unwrap()
        .unwrap();
    assert!(!result.is_trusted());
    assert!(dir.path().join("proof").is_file(), "{}", result.text());
    let readonly = pack.with_resources(read_only(&dir));
    readonly
        .call("exec", r#"{"cmd":"echo blocked > second"}"#)
        .unwrap()
        .unwrap();
    assert!(!dir.path().join("second").exists());
}

#[test]
fn command_reads_the_native_directory_and_reports_exit_and_progress() {
    if !native_test() {
        return;
    }
    let loaded = testing::load::<Terminal>().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pack = loaded
        .new_pack(PACK)
        .unwrap()
        .with_resources(read_only(&dir));
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/input"), "native-data\n").unwrap();
    let trace = Arc::new(Mutex::new(String::new()));
    let capture = Arc::clone(&trace);
    let cmd = if cfg!(windows) {
        "Get-Content input; exit 7"
    } else {
        "cat input; exit 7"
    };
    let args = json!({"cmd":cmd,"workdir":"src"}).to_string();
    let out = pack
        .start("exec", &args)
        .with_output(move |s| capture.lock().unwrap().push_str(s))
        .run()
        .unwrap()
        .unwrap();
    let data: Value = serde_json::from_str(out.text()).unwrap();
    assert_eq!(data["exit_code"], 7, "{data}");
    assert!(
        data["output"].as_str().unwrap().contains("native-data"),
        "{data}"
    );
    assert!(trace.lock().unwrap().contains("native-data"));
}
