# locus-mcp

An MCP server over stdio through which an AI agent inspects, edits and playtests a running locus3d engine. Each engine command is a tool; `engine_list`, `engine_connect`, `engine_start` and `engine_log` manage engines.

## Register

Build both binaries, so that `engine_start` finds `locus-engine` beside the server:

    cargo build -p locus-engine -p locus-mcp     # builds both locus-mcp and locus

In Claude Code:

    claude mcp add locus -- /path/to/locus3d/target/debug/locus-mcp

In a client configured by JSON:

    {"mcpServers": {"locus": {"command": "/path/to/locus3d/target/debug/locus-mcp"}}}

Set `LOCUS_ENGINE` to use an engine binary elsewhere. Engines are found in `$XDG_RUNTIME_DIR/locus3d`, so the client must pass that variable on; some clients need it listed in the server's `env`.

A command that gets no answer in 120 s fails as a hung engine; `step` gets 100 ms more for each tick. Relative paths in commands are taken from the directory the server or `locus` runs in.

## The `locus` command line

    locus new <directory>                # a project with a scene, a script, a playtest and an AGENTS.md; --rust for a Rust script
    locus types                          # in a project, after an engine update or a change of input.json: write its locus.d.ts again
    locus tools                          # the commands, their arguments (? is optional) and what they do
    locus tools hold                     # one of them, with the JSON schema of its arguments
    locus start [scene]                  # a headless engine that stays until quit; prints its socket
    locus do '{"do": "query"}'           # one command; prints the JSON reply
    locus do --engine <socket> <json>    # when several engines run
    locus do '{"do": "quit"}'
    locus run playtest.jsonl             # for CI

`locus run` starts a fresh headless engine, sends one line at a time and ends the engine. It prints each reply, stops at the first failure with `<file>:<line>: <why>` on stderr and exits non-zero. Blank lines are skipped. A line is a command, or a command with what its reply must contain:

    {"do": "open", "path": "levels/hall.bsn"}
    {"do": "play"}
    {"do": "pause"}
    {"do": "hold", "keys": ["KeyW"]}
    {"do": "step", "ticks": 60}
    {"command": {"do": "status"}, "expect": {"value": {"mode": "paused"}}}
    {"command": {"do": "get", "id": 3}, "expect": {"value": {"components": {"Transform": {"translation": [0, 1, -4]}}}}, "within": 0.05}
    {"do": "stop"}

In `expect`, an object may leave keys out; a list must be as long as the reply's and is compared item by item; numbers may differ by `within` (absolute, 0.001 unless given); anything else must be equal.
