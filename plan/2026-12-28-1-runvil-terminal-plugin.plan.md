---
name: Runvil terminal Plugin
overview: Build a Windows-first native terminal Plugin for Runvil prompts and models. Use Codex as the behavioral reference, keep permission and sandbox decisions in the Plugin, and ship tested increments with their own help.
todos: []
isProject: false
---

# Runvil terminal Plugin

With `uses: [terminal]`, a prompt author should be able to write:

```lua
local result = terminal.run("cargo test")
print(result.exit_code, result.output)
```

The simple call waits for completion. A nonzero exit is a command result. Denial or failure to launch raises a tool error. Models and scripts can also interact with a running session through the same tools and sandbox.

## Guardrails

- **Use your judgment during execution.** Make implementation decisions without asking the user. Use Codex, the rulebooks and tests to resolve uncertainty. If blocked, report the constraint and continue with independent work within scope.
- **Change only `runvil-plugin-terminal`.** Treat every other repository as read-only, including during builds and tests. If a dependency needs a change, report the blocker and leave that repository untouched.
- **Apply both rulebooks.** Follow the [API design rulebook](tools-public/rulebooks/api-design-rulebook.md) for Rust, Lua and model-facing interfaces. Start with a caller example and have a fresh reader try it from the public material alone, including failure recovery and a change in requirements. Follow the [Rust rulebook](tools-public/rulebooks/rust-rulebook.md) when writing and reviewing Rust.
- **When in doubt, refer to [Codex](codex/codex-rs/).** Before each increment, trace the corresponding behavior through source and tests. Implement independently in Rust. Let working examples and tests settle details as you go.
- **Keep the Plugin self-contained.** Start with one crate in the existing repository. Separate the Pack, prelude and help from session management and platform sandboxing using modules. Split out `terminal-session` or `terminal-sandbox` when an independent build or test boundary warrants it. Follow [Runvil's decentralized Plugin principle](runvil-core/AGENTS.md).
- **Keep consent coarse.** Use [Plugin API 0.16](runvil-plugin-api/README.md) unchanged. One permission, `terminal.run`, with Allow Once or Deny when review is enabled. The Plugin describes the attempt; the Host presents it generically. Skip persistent grants, prefix rules and sandbox escalation.
- **Know the shell before writing the command.** Resolve the actual executable, detect its version and expose both shell identity and version to Lua and in the first model-facing tool description. Launch that same shell. If detection fails, say so. Test Windows PowerShell 5.1 versus PowerShell 7, then Bash and Zsh. See [shell selection](codex/codex-rs/shell-command/src/shell_detect.rs) and [version detection](codex/codex-rs/core/src/context/world_state/environment.rs).
- **Use the whole authorized sandbox workspace.** Preserve its read, write and protected paths across commands and subprocesses. Keep networking off initially. First prove how [Runvil's VFS](runvil-core/decisions/files-and-the-vfs.md) maps to an OS-visible workspace. If the selected workspace or policy cannot be represented safely, report the gap before launch. Never substitute the process working directory or silently run unrestricted.

## Delivery order

1. **Prove a real Windows command end to end.** Start with [Windows MXC](codex/codex-rs/mxc-sandbox/README.md). Demonstrate shell discovery, consent, workspace access, blocked access and a structured exit result through a real prompt. Start with a thin [Lua prelude](runvil-plugin-rag/crates/plugin-rag/src/rag.lua) over `tools.call`; use native Rust prelude support where it simplifies the caller.
2. **Grow into interactive sessions.** Compare [Codex's tool definitions](codex/codex-rs/core/src/tools/handlers/shell_spec.rs) with the [captured catalog](runvil-assistant/design/sources/tool-catalog.md). Match `exec_command` and `write_stdin` names, descriptions, defaults, input and output schemas for supported behavior. Add bounded progress, pipes, PTYs, yielding and follow-up input. Keep sessions scoped to the run. Verify cancellation, cleanup and [session continuity](codex/codex-rs/core/tests/suite/unified_exec.rs). Replay must never restart a command.
3. **Port the same behavior.** Use [Bubblewrap and seccomp on Linux](codex/codex-rs/linux-sandbox/README.md) and [Seatbelt on macOS](codex/codex-rs/sandboxing/src/seatbelt.rs). Keep platform helpers and packaging with the Plugin. Run the same behavior checks natively on each platform before claiming support.

## Commit and documentation discipline

Commit each noticeable, tested improvement. Combine scaffolding with its first working example. Before each commit, pass rustfmt, strict Clippy, tests and doctests. Include success and failure checks, Plugin-owned `docs/plugin-terminal.md`, applicable `docs/tools/` notes and schema updates in the same commit. Verify installed `runvil doc terminal` help and run its Lua examples, including how to follow a live session to completion.
