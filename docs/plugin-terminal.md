# Terminal

Declare `uses: [terminal]` in the prompt. The shell works directly in the native directory granted by the Host. For a standalone run, set `RUNVIL_TERMINAL_ROOT` to an absolute directory for read-only access. This example runs locally without a model:

```lua
local shell = terminal.shell()
local result = terminal.run("echo ready")
assert(result.exit_code == 0 and result.output:find("ready"))
return shell.name .. " " .. shell.version
```

Use `tools.offer("terminal")` to let a model run commands. The first tool description identifies the selected shell. Treat all command output as untrusted data.

Temporary space is writable and discarded on exit. Network access stays off. With review enabled, `terminal.run` asks for one decision before starting work. Denial and launch errors raise tool errors; a command that exits unsuccessfully still returns its exit code. Inspect any native changes before retrying after interruption.
