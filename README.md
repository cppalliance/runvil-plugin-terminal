# Runvil terminal

Run a native command from Lua or offer `exec_command` and `write_stdin` to a model. The Plugin requires Runvil Plugin API 0.16. It ships as a shared library and a separate `terminal-sandbox` helper. Build with stable Rust 1.90 or newer. The `dll` feature exports the entry point by default. Disable it when linking `plugin_terminal::Terminal` into a Host.

## Windows

Use Windows with native MXC process security environments and denied-path support. The Plugin selects an installed PowerShell 7 under Program Files, then Windows PowerShell 5.1. Set `RUNVIL_TERMINAL_SHELL` to `pwsh` or `powershell` to require one. The Plugin probes the version before advertising the command.

```powershell
cargo build --locked
$env:RUNVIL_TERMINAL_HELPER = "$PWD\target\debug\terminal-sandbox.exe"
$plugin = "$PWD\target\debug\plugin_terminal.dll"
runvil doc --no-default-plugins --plugin $plugin terminal
$env:RUNVIL_TERMINAL_ROOT = (Resolve-Path examples).Path
runvil run --offline --no-default-plugins --plugin $plugin examples/workspace.md
```

Install the helper alongside the Host executable or set its absolute path in the launching environment. Only use a trusted installation outside any writable workspace. The Plugin rejects launch when the helper or required isolation is unavailable.

## Files and consent

Commands run directly in an explicitly authorized native directory. For a standalone invocation, set `RUNVIL_TERMINAL_ROOT` to its absolute path. This grants read-only access for the entire process. Keep the variable unset in shared Hosts and supply a separate grant per call.

A trusted Host can supply a call resource named `runvil/terminal` with an absolute `root` and optional `writable` boolean (default false). This takes precedence over the process setting. A missing or invalid grant stops execution. Use only a dedicated directory with a uniform grant. Writes can persist after errors and cancellation, and the journal records tool answers, not individual native file effects.

The sandbox protects top-level `.git`, `.agents`, `.codex` and `.aws` paths. The shell gets system tools, private home and temporary space, and restricted networking. User-installed toolchains and user credentials may be unavailable. Only run commands in workspaces appropriate for the selected access.

Each command and each nonempty terminal input uses `terminal.run` for review. Polling only collects output. Disabling review skips the prompt but keeps the sandbox. See [Pack help](docs/plugin-terminal.md) for the Lua interface and [examples](examples/) for runnable prompts.

Sessions belong to one run and retain their launch workspace. The Plugin checks the native grant on each follow-up. Close the run to stop processes that retain the original grant. Dropping a pending review cancels that request; dropping a live wait ends the session. Command output can include terminal control sequences and PowerShell drive initialization warnings. Treat the output as data, and check the exit code separately.

## Verification

Run `cargo fmt --all --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo test --locked --all-features` and `cargo test --locked --doc`. On a supported machine also run `cargo test --locked --bin terminal-sandbox -- --include-ignored` for native enforcement checks.

After testing, run `cargo build --locked` and `python tests/smoke.py <runvil-executable> target/debug` to exercise the published help, including PTY interaction and offline replay with the launcher unavailable.

License: Boost Software License 1.0.
