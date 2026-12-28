# Run a command

`terminal.run("echo ready", {workdir="src"})` waits for completion. The directory must already exist inside the workspace. Omit `shell` to use the detected executable. Profile loading defaults to off. Check `exit_code` before using `output`. Captured output keeps the most recent 1 MiB; `max_output_tokens` can lower that limit.
