# lazydocker-rs

Rust port of [lazydocker](https://github.com/jesseduffield/lazydocker) **v0.25.2**:
a terminal UI and CLI to manage Docker containers, Compose services, images,
volumes and networks.

- Crate: `lazydocker-rs` 0.25.2 · binary: `lazydocker`
- Upstream pinned: `jesseduffield/lazydocker` tag `v0.25.2` (MIT)
- Spec: [`docs/SPEC.md`](docs/SPEC.md) · Parity notes: [`PARITY.md`](PARITY.md)

## What works

- **CLI** (flaggy-compatible, checked against the Go binary byte for byte):
  - `--version` (wins over other flags), `-h/--help` (help goes to stderr,
    exit 0, like upstream), `-d/--debug`, `-f/--file` (repeatable),
    `-p/--project`.
  - `-c/--config` prints the embedded default `config.yml` and exits 0.
  - Unknown flags and missing values print the help text plus the flaggy error
    on stderr and exit 2.
- **Config**: `CONFIG_DIR`, then XDG config home (Windows: `%APPDATA%`),
  using the legacy `jesseduffield/lazydocker` directory when it exists,
  otherwise `lazydocker`. Missing `config.yml` is created empty. The user
  file is deep-merged over the defaults: mappings merge, scalars and lists
  replace. `-f a -f b` appends ` -f a -f b` to `commandTemplates.dockerCompose`.
- **Command templates**: Go-template field access (`{{ .DockerCompose }}`,
  `{{ .Service.Name }}`, `{{ .Container.ID }}`, ...) plus shell-word
  splitting. All default `commandTemplates` and all 9 `bulkCommands.services`
  entries are present in the embedded config.
- **Custom commands**: `customCommands.<panel>` entries (`name`, `attach`,
  `shell`, `command`, `serviceNames`), run directly or through the shell
  when `shell: true`.
- **Docker access** through the `docker` CLI (`ps -a`, `images`,
  `volume ls`, `network ls`, `logs`, `inspect`, `docker compose ...`); see
  `PARITY.md` for the difference from the Go SDK.
- **TUI** (ratatui + crossterm): stacked panels for Containers, Services,
  Images, Volumes and Networks; main pane with Config / Logs / lazydocker
  config views; action menu; confirm dialog; help overlay; hide-stopped
  filter; custom-command menu. Keys: arrows/`j`/`k`, `h`/`l`, `tab`,
  `space`, `m`, `r`, `s`, `S`, `p`, `u`, `d`, `c`, `e`, `w`, `D`/`U`, `?`,
  `q`.

## Build and test

```bash
cargo test
ORACLE_BIN=/path/to/lazydocker cargo test --test cli_parity   # live oracle matrix
scripts/fetch-oracle.sh                                       # build Go v0.25.2 oracle
scripts/run-parity.sh                                         # full CLI matrix
cargo clippy --all-targets -- -D warnings
```

`scripts/fetch-oracle.sh` needs Go 1.24+. The oracle matrix compares 18
argument vectors (stdout, stderr, exit code); all match. `--version` text is
a documented deviation (see `PARITY.md`).

## Limits

- No Docker daemon is needed for tests: a fake runner records commands.
- The TUI was not compared screen by screen with gocui. It is a working
  ratatui UI with the same information and core actions, not a pixel clone.
- No `unsafe` code.
