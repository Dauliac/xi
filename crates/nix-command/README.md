# nix-command

`nix-command` provides a schema-driven builder API for constructing and running
`nix` subcommands. Each supported command (build, develop, eval, flake, run,
shell) carries predefined defaults via `CommandSpec`, so flags like
`--print-build-logs` and interactive stdio are set correctly without manual
wiring.

## Features

- Each `CommandKind` carries default flags (`--print-build-logs`, interactive
  mode) via `CommandSpec`.
- Chain `.arg()`, `.env()`, `.impure()`, `.interactive()`,
  `.print_build_logs()`, `.with_timeout()` to configure a `NixCommand` via the
  builder API.
- Stdout and stderr are forwarded as they arrive via
  `run_with_logs(&mut out, &mut err)`, which relays the child's bytes to two
  `std::io::Write` sinks the caller owns. This crate never picks the
  destination, so the caller decides whether that is the terminal, a capture
  buffer in a test, or its own output sink.
- Interactive commands (`develop`, `repl`, `run`, `shell`) inherit the
  parent's stdio and relay nothing; `run_inherited()` is that path on its own,
  for call sites that have no writers to offer.
- Captured execution via `output()`; stdout and stderr are collected into
  buffers.

## Quick start

```rust
use nix_command::{CommandKind, NixCommand};

// Build a command
let cmd = NixCommand::new(CommandKind::Build)
    .arg("nixpkgs#hello")
    .impure(true);

// Inspect the argv
assert_eq!(cmd.argv(), [
    "nix", "build", "--print-build-logs", "--impure", "nixpkgs#hello"
]);

// Run with streaming output, relayed to writers you own
let mut out = std::io::stdout();
let mut err = std::io::stderr();
let status = cmd.run_with_logs(&mut out, &mut err)?;
assert!(status.success());

// Or capture output
let output = cmd.output()?;
let stdout = String::from_utf8_lossy(&output.stdout);
```

## Supported commands

| Command   | `--print-build-logs` | Interactive |
| --------- | -------------------- | ----------- |
| `build`   | yes                  | no          |
| `develop` | yes                  | yes         |
| `eval`    | no                   | no          |
| `flake`   | no                   | no          |
| `run`     | yes                  | yes         |
| `shell`   | yes                  | yes         |
