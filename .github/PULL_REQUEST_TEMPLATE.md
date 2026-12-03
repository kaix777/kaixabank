## Summary
Describe the change, root cause (if fixing a bug), and affected crates/presets.

## Verification Checklist
- [ ] `cargo xtask policy` passes with 0 violations
- [ ] `cargo test --offline --locked` passes for affected crates (or full workspace `--test-threads=1`)
- [ ] `cargo build --release --locked -p victory` compiles with 0 new warnings
- [ ] No game assets, proprietary binaries, GDKX headers, or local private paths are included
- [ ] Presets (`presets/*.bat`) remain UTF-8 without BOM + CRLF (`\r\n`) if touched
