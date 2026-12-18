# 23 · lazydocker

| Field | Value |
|---|---|
| Rank | #23 of 50 · 53,624 stars · 17 Dec 2026 |
| Upstream | https://github.com/jesseduffield/lazydocker |
| License | MIT (permissive) |
| Upstream release | v0.25.2 |
| Go module | `github.com/jesseduffield/lazydocker` · go 1.22 |
| Category | Docker Terminal UI |
| Port folder | `C:\project\Port\Go\lazydocker-rs` · own git repo |
| Cargo package / binaries | `lazydocker-rs` / `lazydocker` |
| Wave | 1 |
| Effort | M |

## What it is

lazydocker is a terminal UI for Docker and Docker Compose. It shows
containers, services, images, volumes and networks in panels, with live logs,
stats, container attach/exec, restart/stop/remove/rebuild actions, pruning,
graph views, custom commands and configurable keybindings. It drives the
`docker` (and `docker compose`) command line through configurable command
templates and displays the results.

## Upstream surface to match

### CLI (`lazydocker`)

- `lazydocker` starts the UI in the current project directory.
- Flags from `lazydocker --help` (verify exact tree in v0.25.2): `--config`
  (`-c`), `--debug` (`-d`), `--logs` (view log output), `--version`,
  `--help`, and any others (for example `--profile` or `--gocui` if
  present).
- Environment: `LAZYGIT_*`? no; `DOCKER_HOST`, `COMPOSE_FILE`,
  `COMPOSE_PROJECT_NAME` and the usual Docker env vars flow through to the
  `docker` commands. Config/log/state dirs follow OS conventions.
- Config file discovery: `--config` path, then platform user config dir
  (`~/.config/lazydocker/config.yml`, macOS
  `~/Library/Application Support/lazydocker/config.yml`, Windows
  `%APPDATA%\lazydocker\config.yml`), legacy `~/.lazydocker/config.yml`?
  (verify order in `config/app_config.go`), plus `LG_CONFIG_FILE` if it
  exists in v0.25.
- Exit codes and error messages when Docker is not running/no permission.

### Docker interaction (default command templates)

- `commandTemplates` defaults (verify from upstream config):
  - `dockerCompose`: `docker compose` (or legacy `docker-compose` detection),
  - `restartService`: `docker compose restart {{ .Service.Name }}`,
  - `stopService`: `docker compose stop {{ .Service.Name }}`,
  - `startService`: `docker compose start {{ .Service.Name }}`,
  - `removeService`: `docker compose rm -f -s {{ .Service.Name }}`,
  - `rebuildService`: `docker compose up -d --force-recreate {{ .Service.Name }}`,
  - `pauseContainer`: `docker pause {{ .Container.ID }}`,
  - `unpauseContainer`: `docker unpause {{ .Container.ID }}`,
  - `stopContainer`: `docker stop {{ .Container.ID }}`,
  - `restartContainer`: `docker restart {{ .Container.ID }}`,
  - `removeContainer`: `docker rm -f {{ .Container.ID }}`,
  - `pruneContainers`, `removeImage`, `pruneImages`, `removeVolume`,
  - `pruneVolumes`?, `removeNetwork`, `pruneNetworks`? (capture all names).
  Templates use Go template syntax with keys like `.Container.ID`,
  `.Container.Name`, `.Service.Name`, `.Image.ID`, `.Volume.Name`,
  `.Network.Name`. The Rust port renders the same templates (shared
  mini Go-template or the `gotmpl` crate).
- Data gathering: `docker ps -a`, `docker inspect` (containers, images,
  volumes, networks), `docker compose ps`/`ls`/`config`? (compose project
  detection), `docker stats --no-stream` (JSON or formatted?), `docker
  images`, `docker volume ls`, `docker network ls`, `docker logs -f`/
  streaming logs, `docker attach`/`exec` for attach, `docker events`? Polling
  and refresh triggers, background task cancellation and command log.
- Actions available in panels (defaults and config): view status, logs,
  stats (CPU/mem graphs), attach to container (exec shell, requires
  `docker exec -it ... sh`/`bash`), restart/stop/pause/remove/rebuild,
  prune, view image history/layers? (`docker history`?), remove image/volume/
  network, open in file manager? (no), custom commands.
- Compose support: services list from compose project, per-service actions,
  containers grouped, project dir detection (`docker compose ls`, walking up
  for compose files).

### UI panels and keybindings

- Panels/tabs: Containers (default), Services, Images, Volumes, Networks,
  plus Main views for selected item details (Config/Env, Logs, Stats,
  History? verify), Help, Command log, menu popups, confirmation dialogs,
  error popups.
- Status/containers panel: name, status, CPU/memory? (stats), health,
  ports; container menu (`m`? or Enter menu), `d` remove, `r` restart, `s`
  stop, `p` pause, `u` unpause, `a` attach, `l` logs, `E` exec?, `e`?
  view config, `w`? open in browser? (capture keybinding map from
  `pkg/gui`/README).
- Keybindings config groups: `universal` (`quit`, `togglePause`?),
  `containers` (`select`, `next`, `prev`, `nextTab`, `prevTab`, `remove`,
  `restart`, `stop`, `pause`, `attach`, `logs`, `stats`, `viewConfig`,
  `exposePort`?, `bulkCommand`?), `services`, `images`, `volumes`,
  `networks`, `main` (`scrollUp`, `scrollDown`, `openConfig`?), plus
  `customCommands` (`key`, `command`, `serviceNames`, `context`, ...) and
  `bulkCommands`.
- Config schema sections (verify from `docs/Config.md`): `gui`
  (`scrollHeight`, `tabWidth`?, `border`?, `theme` (activeBorderColor,
  inactiveBorderColor, optionsTextColor, selectedLineBgColor,
  selectedRangeBgColor, defaultFgColor?), `returnImmediately`?,
  `displayIcons`?), `logs` (`timestamps`, `since`, `tail`, `color`?),
  `stats` (`graphs`, `colorlesGraphs`, `maxDuration`?, `minDuration`?),
  `commandTemplates`, `customCommands`, `keybindings`, `confirmOnQuit`?,
  `reporting`?, `update`?, `os`? (`open`, `openLink`?), `notifications`?
  (an update notification setting).
- TUI details: tab bar, colored status, log stream pane with follow and
  wrap, stats sparkline/braille graphs, menu popup, help screen listing
  keybindings, toast notifications, busy spinners.

## Parity requirements

1. Config schema: existing user `config.yml` files parse with the same
   sections, defaults and unknown-key behavior as upstream; custom commands,
   bulk commands, command templates and keybinding overrides work the same.
2. Command invocation: with a fake `docker`/`docker compose` executable in
   PATH that records argv and returns recorded fixture output, the Rust UI
   issues the same command sequence (templates rendered identically, project
   directory, env) for each scripted action as Go lazydocker. This is the
   main automation gate and avoids needing a live daemon.
3. Parsing: container/image/volume/network/compose/stats outputs are parsed
   into the same panel data as upstream for fixture outputs from several
   Docker/Compose versions (JSON and table formats).
4. Keybindings and menus: default key map and config overrides trigger the
   same actions; panel navigation order matches; help/menu contents match.
5. TUI snapshots: scripted PTY sessions (navigate tabs, open menus, view
   logs/stats, trigger actions) at fixed sizes show the same content
   (normalized for colors/width where needed).
6. CLI/flags/config paths and error messages match.
7. Live Docker smoke test in Linux CI: start a compose stack with a simple
   service, perform restart/logs/stop through both Go and Rust UIs via
   scripted keys, compare resulting container states and outputs.

## Deliberate limits

- Container attach/exec opens an interactive shell in the terminal. Tests
  cover the command invocation and pty handover, not real interactive shells.
- Docker Desktop/Windows named pipe differences follow the Docker CLI;
  tests on Windows use the docker CLI shim and a live smoke test where
  Docker is available.
- Podman/nvidia-specific behaviors follow whatever the configured command
  templates call; no extra engine support beyond templates.
- Exact color/theme rendering is not gated; layout and text are.

## Rust design

- Workspace crates (or one crate with modules):
  - `cli` (`lazydocker` binary, clap, config path resolution),
  - `config` (serde_yaml full schema, defaults, merge, validation errors;
    path discovery; theme colors),
  - `commands` (runner with cancellation, streaming logs, command log ring
    buffer; Go-template renderer for `commandTemplates` with a small
    context value model),
  - `docker` (data collection: ps/inspect/images/volumes/networks/compose
    listing/stats; parsers with fixtures per Docker version; compose
    project detection),
  - `state` (app state: panels, selection, filtered/sorted lists, focus,
    popups, tasks/refresh generation counters like lazygit),
  - `ui` (ratatui + crossterm: tab bar, list panels, main detail panes,
    logs view, stats graphs, menus, confirmation, help, toasts, keybinding
    config),
  - `controllers` (per-panel handlers and actions; custom commands with
    prompts if present),
  - `os` (open link/file commands, clipboard via `arboard` if needed).
- Dependencies: `tokio`, `ratatui`, `crossterm`, `clap`, `serde`,
  `serde_yaml`, `serde_json`, `regex`, `unicode-width`, `unicode-segmentation`,
  `chrono`, `tracing`, `dirs`, `shell-words`/`shlex`, `anyhow`, `notify`?
  (no file watching needed), optional `gotmpl-mini` for template rendering.
- Concurrency: UI thread with an event channel; background tasks for
  polling/streaming run under `tokio` and report results tagged with
  generation counters so stale output is dropped on refresh, mirroring
  upstream's task model.

## Parity verification

- Fake docker shim tests: a small script/binary prepended to PATH logs argv
  and returns fixtures selected by command/args; run Go and Rust lazydocker
  under a PTY with the same key script; diff the command logs and final
  screen content.
- Fixture parsers: capture real `docker ps -a --format ...`, `docker inspect
  ...`, `docker compose ps`, `docker stats --no-stream` outputs from multiple
  Docker versions; unit-test parsers against expected panel structures.
- Config tests: full documented config, minimal config, invalid YAML,
  unknown keys; compare parsed config dump with Go.
- Live Docker CI job (Linux): compose stack with a tiny service; scripted
  actions compare container state with Go lazydocker.
- CLI contract tests for flags, paths, error messages.

## Milestones

| Milestone | Content | Gate |
|---|---|---|
| M1 | CLI/config/paths, command runner + templates, docker data collection + parsers | Config tests + fixture parsers |
| M2 | UI shell: tab bar, list panels, status, selection, main panes, menus, help | PTY snapshot tests |
| M3 | Container/service actions (restart/stop/pause/remove/rebuild/prune) + confirmations | Fake-docker command log parity |
| M4 | Logs streaming pane, stats graphs, attach/exec handover, images/volumes/networks panels + actions | PTY + fake-docker tests |
| M5 | Custom commands, bulk commands, keybinding overrides, themes, polish | Full config + E2E live smoke |

## Risks

- Docker CLI output formats (tables vs JSON) vary by version and by
  Compose v1/v2/v5. Fixtures must pin versions and the parser must tolerate
  the same variants upstream does.
- Custom command templates use Go template syntax; reuse the shared
  template mini-engine rather than inventing a new format.
- PTY snapshot tests can be flaky on Windows; use fixed-size virtual
  terminals and normalize line endings.

## References

- Repo: https://github.com/jesseduffield/lazydocker
- Config docs: `docs/Config.md`, `docs/keybindings` in repo
- README: features and quick start
