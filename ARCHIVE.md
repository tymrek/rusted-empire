# Archive: original vms-empire 1.23 Rust port (frozen)

This branch holds the original, faithful 1:1 Rust port of **vms-empire 1.23**, the classic Empire wargame by Chuck
Simmons, Eric S. Raymond et al. It was written in October 2026 and is kept here unchanged, for history. It is the
ancestor of rusted-empire (the `main` branch of this repository).

- **Read-only.** This branch is frozen: no updates, no fixes, no releases. Development continues on `main`.
- The files are exactly as they were in October 2026. Only this note and `LICENSE` (GPL-2.0, as the port is
  GPL-2.0-or-later) were added.
- Original credits are in `NOTES.md` and `Cargo.toml`.
- The differential-test tools in `tools/` expect the Rust binary at the original sandbox path
  (`/home/claude/vms-empire-rs/target/release/vms-empire`); edit that line in `tools/drive.py` and `tools/fuzz.py`
  before running them.
