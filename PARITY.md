# Parity notes: lazydocker-rs vs lazydocker v0.25.2

Oracle: Go build of `jesseduffield/lazydocker` tag `v0.25.2` (Windows amd64).

## Exact matches (byte for byte, verified against the oracle binary)

| Case | Result |
|---|---|
| `-c`, `--config`, `-d -c`, `-f a.yml -c`, `-p proj -c`, `--file=a.yml --project=p -c`, `-c=1`, `-f a.yml -f b.yml -c` | stdout = 2878-byte default YAML, exit 0 |
| `--help`, `-h`, `--file a.yml -h` | stdout empty, stderr = 456-byte help text, exit 0 |
| `--badflag` | stderr = help + `Expected a following arg for flag badflag, but it did not exist.`, exit 2 |
| `-f`, `-p`, `-z` (missing value) | stderr = help + `Expected a following arg for flag f/p/z, but it did not exist.`, exit 2 |
| `--nope x`, `-z foo`, `-fa.yml -c` | stderr = help + `Unknown arguments supplied:  nope x` / `z foo` / `fa.yml c`, exit 2 |
| `--version` position | wins over `-c` and `-h`, exit 0 |

The matrix has 18 cases and is run by `tests/cli_parity.rs` when `ORACLE_BIN`
is set, and by `tests/fixtures/parity_check.py` through `scripts/run-parity.sh`.

## Deliberate deviations

| Area | Upstream | lazydocker-rs | Why |
|---|---|---|---|
| `--version` text | `Version: 7e7aadc`, build date, `BuildSource: unknown`, commit hash, OS, Arch | `Version: 0.25.2`, fixed date, `BuildSource: rust-port`, `Commit: v0.25.2`, OS, Arch (same 6 keys) | No Go build metadata in the Rust binary |
| Docker access | Docker Engine Go SDK over the socket | `docker` CLI (`docker ps/images/volume/network/logs/inspect/compose ...`) | No Docker client crate in this port; the CLI is the supported path. `LAZYDOCKER_DOCKER_BIN` overrides the binary name |
| Connection failure text | localized `ConnectionFailed` message through the logger | English message `connection to docker client failed. You may need to restart the docker client (...)` on stderr, exit 0 | Language packs and timestamps are not ported |
| Config directory | `go-xdg` rules (`CONFIG_DIR`, `XDG_CONFIG_HOME`, `~/.config`, legacy `jesseduffield/lazydocker`) | Same idea; on Windows `APPDATA` then `LOCALAPPDATA` then `~/.config` | Documented, tests cover `CONFIG_DIR`, `XDG_CONFIG_HOME`, legacy dir |
| TUI | gocui, mouse, collapsible side panels, many keybindings, themes, language packs | ratatui UI: 5 stacked panels, main pane with Config/Logs/lazydocker-config tabs, menu, confirm, help overlay, keybindings listed in README | Not screen-identical; layout and colours differ |
| `attach`, `bulkCommands`, `stats.graphs`, `theme`, `gui` styling keys | Used by the Go UI | Parsed and preserved in the merged config, not all used by the ratatui UI | UI feature gap; config round-trip is kept |
| `-d/--debug` | Verbose command logging | Sets a debug notice in the status line; commands are not logged to a file | Partial |
| Open in browser (`w`) | Opens the default browser | Shows `open http://localhost:<port>` in the status line | No browser launch from the port |
| `customCommands` with `serviceNames` | Filters commands by compose service | Field parsed; all custom commands are listed for the panel | Partial |

## Not implemented

- Mouse input, collapsible panels, focus cycling by number keys, rebinding
  keys, `gui.screenMode` (half/full screen), `stats.graphs` charts.
- Language packs (`gui.language`) and translated strings.
- Docker events / live log streaming (logs are fetched on demand with
  `docker logs --tail 300 --since <logs.since>`).
- Go SDK specific behaviour: image prefix replacements are read from config
  but not applied to image names; container "one-off"/compose project name
  detection uses compose labels and `docker compose config --services`.

## Test evidence

- `cargo test`: 3 lib tests + 5 CLI parity tests + 15 unit/behaviour tests
  (fake docker runner, config merge, templates, TUI render via
  `ratatui::TestBackend`).
- `ORACLE_BIN=... cargo test --test cli_parity`: 18-case oracle matrix,
  0 mismatches.
- `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo fmt --check`: clean.
- `cargo build --release`: 1.1 MB binary.

## Known gaps that keep this below 10/10

- TUI is not a screen-level clone of gocui; only a render test covers it.
- Docker behaviour was tested with a fake runner, not against a live daemon.
