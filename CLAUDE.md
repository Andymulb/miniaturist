# Miniaturist

Free app that turns photos into printable 3D figures. Rust only: nothing a user installs may contain Python or Blender.
`docs/design.md` explains the parts. Read it before you change how they fit together.

## Rules

- Keep it simple. It should be a really powerful tool, not a complicated one. No setting, safety step or abstraction that nobody asked for.
- Never state a measurement the app didn't make. What can't be measured is marked as a guess, in the interface, the command line and MCP alike.
- Every client uses the same operations in `crates/engine`: the command line, AI agents and the app in the browser. Nothing is possible in one of them only.
- Same input, same result: no random numbers, no dependence on the order of a hash map or of threads.
- Bad input gives an error with a sentence that helps, never a panic.
- Millimetres, Z up, floor at z = 0, head towards +X, the viewer looks from -Y.
- Every dependency, font and model has to allow commercial use. `cargo deny check licenses` must pass.
- `private/` is ignored by git and stays that way. No photos, models, names or paths from it in code, tests, commits or examples.

## Before you finish

```sh
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

Tests sit next to the code, use small made-up shapes and run in seconds. Checks against big real models live in `tests/` folders, are marked `#[ignore]`, and read their files from the folder in `MINIATURIST_REFERENCE`.

## Style

Plain names, short functions, comments only where the code can't say why. Public items have a doc comment that says what they do and in which unit. Errors use `thiserror`. No `unsafe` outside `crates/photo/src/apple.rs`.
