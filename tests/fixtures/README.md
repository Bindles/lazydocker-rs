# Test fixtures

- `golden/help.stdout`: stderr text of the oracle for `--help` and `-h`
  (456 bytes, captured from Go lazydocker v0.25.2 on Windows; flaggy writes
  help to stderr for this CLI).
- `golden/help-h.stdout`: same bytes for `-h` (kept to prove both flags agree).
- `golden/config.stdout`: stdout of `--config` / `-c` (2878 bytes, the Go
  yaml.v2 encoding of the default config).
- `golden/version-oracle.txt`: oracle `--version` output, kept only to record
  the 6-line key order (Version, Date, BuildSource, Commit, OS, Arch). The
  Rust binary prints its own version block (see `PARITY.md`).
- `parity_check.py`: 18-case differential matrix against a live oracle binary
  (`scripts/run-parity.sh`).
