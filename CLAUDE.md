# CLAUDE.md: rusted-empire

Workflow: `~/Rust/dev-workflow/WORKFLOW.md`. `design/` = plans and parking lot (tracked), `docs/` = what exists, `.prompts/` = never tracked.

## Doc map

| File | Authoritative for |
|---|---|
| `STATUS.md` | current state, open questions, next steps; read it first |
| `README.md` | overview |
| `docs/MANUAL.md` | player manual |
| `docs/DEVELOPING.md` | developer notes |
| `CHANGELOG.md` | release history |
| `design/parking-lot.md` | ideas and scope creep, timestamped |

## Build and test

`cargo build --release`, `cargo test`, `cargo clippy --all-targets`.
