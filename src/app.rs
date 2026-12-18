//! Application state, menus, key handling and action execution (no terminal I/O).

use crate::config::Config;
use crate::docker::{self, Container, Image, Network, Runner, Service, Volume};
use crate::tmpl;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Containers,
    Services,
    Images,
    Volumes,
    Networks,
}

impl Panel {
    pub const ALL: [Panel; 5] = [
        Panel::Containers,
        Panel::Services,
        Panel::Images,
        Panel::Volumes,
        Panel::Networks,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Panel::Containers => "Containers",
            Panel::Services => "Services",
            Panel::Images => "Images",
            Panel::Volumes => "Volumes",
            Panel::Networks => "Networks",
        }
    }
    pub fn config_key(self) -> &'static str {
        match self {
            Panel::Containers => "containers",
            Panel::Services => "services",
            Panel::Images => "images",
            Panel::Volumes => "volumes",
            Panel::Networks => "networks",
        }
    }
    pub fn idx(self) -> usize {
        match self {
            Panel::Containers => 0,
            Panel::Services => 1,
            Panel::Images => 2,
            Panel::Volumes => 3,
            Panel::Networks => 4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Details,
    Logs,
    Config,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::Details => "Config",
            Tab::Logs => "Logs",
            Tab::Config => "lazydocker config",
        }
    }
    fn next(self) -> Tab {
        match self {
            Tab::Details => Tab::Logs,
            Tab::Logs => Tab::Config,
            Tab::Config => Tab::Details,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Step {
    Args(Vec<String>),
    Template {
        key: String,
        container: Option<String>,
        service: Option<String>,
    },
    Custom {
        command: String,
        container: Option<String>,
        service: Option<String>,
        shell: bool,
    },
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub step: Option<Step>,
    pub tab: Option<Tab>,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub title: String,
    pub items: Vec<MenuItem>,
    pub index: usize,
}

pub struct App {
    pub cfg: Config,
    pub project_dir: PathBuf,
    pub project_override: Option<String>,
    pub config_file: PathBuf,
    pub containers: Vec<Container>,
    pub services: Vec<Service>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub project_name: String,
    pub panel: Panel,
    pub sel: [usize; 5],
    pub tab: Tab,
    pub logs: Option<(String, String)>,
    pub inspect: Option<(String, String)>,
    pub config_text: String,
    pub menu: Option<Menu>,
    pub confirm: Option<(String, Step)>,
    pub help: bool,
    pub hide_stopped: bool,
    pub message: Option<String>,
    pub quit: bool,
}

impl App {
    pub fn new(
        cfg: Config,
        project_dir: PathBuf,
        project_override: Option<String>,
        config_file: PathBuf,
    ) -> Self {
        let config_text = fs::read_to_string(&config_file).unwrap_or_default();
        Self {
            cfg,
            project_dir,
            project_override,
            config_file,
            containers: Vec::new(),
            services: Vec::new(),
            images: Vec::new(),
            volumes: Vec::new(),
            networks: Vec::new(),
            project_name: String::new(),
            panel: Panel::Containers,
            sel: [0; 5],
            tab: Tab::Details,
            logs: None,
            inspect: None,
            config_text,
            menu: None,
            confirm: None,
            help: false,
            hide_stopped: false,
            message: None,
            quit: false,
        }
    }

    pub fn refresh(&mut self, runner: &dyn Runner) {
        match docker::refresh(
            runner,
            &self.cfg,
            &self.project_dir,
            self.project_override.as_deref(),
        ) {
            Ok(s) => {
                self.containers = s.containers;
                self.services = s.services;
                self.images = s.images;
                self.volumes = s.volumes;
                self.networks = s.networks;
                self.project_name = s.project_name;
                for p in Panel::ALL {
                    let n = self.len(p);
                    let i = p.idx();
                    if n == 0 {
                        self.sel[i] = 0;
                    } else if self.sel[i] >= n {
                        self.sel[i] = n - 1;
                    }
                }
                if self.panel == Panel::Services && self.services.is_empty() {
                    self.panel = Panel::Containers;
                }
            }
            Err(e) => {
                self.message = Some(format!("{} ({e})", docker::CONNECTION_FAILED));
            }
        }
    }

    pub fn visible_containers(&self) -> Vec<&Container> {
        self.containers
            .iter()
            .filter(|c| !self.hide_stopped || c.state == "running")
            .collect()
    }

    pub fn len(&self, p: Panel) -> usize {
        match p {
            Panel::Containers => self.visible_containers().len(),
            Panel::Services => self.services.len(),
            Panel::Images => self.images.len(),
            Panel::Volumes => self.volumes.len(),
            Panel::Networks => self.networks.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        Panel::ALL.iter().all(|p| self.len(*p) == 0)
    }

    pub fn selected_container(&self) -> Option<&Container> {
        self.visible_containers()
            .get(self.sel[Panel::Containers.idx()])
            .copied()
    }

    pub fn selected_service(&self) -> Option<&Service> {
        self.services.get(self.sel[Panel::Services.idx()])
    }

    pub fn selected_image(&self) -> Option<&Image> {
        self.images.get(self.sel[Panel::Images.idx()])
    }

    pub fn selected_volume(&self) -> Option<&Volume> {
        self.volumes.get(self.sel[Panel::Volumes.idx()])
    }

    pub fn selected_network(&self) -> Option<&Network> {
        self.networks.get(self.sel[Panel::Networks.idx()])
    }

    /// Title shown in the main pane for the current selection.
    pub fn main_title(&self) -> String {
        match self.panel {
            Panel::Containers => self
                .selected_container()
                .map(|c| format!("{} ({})", c.name, c.status))
                .unwrap_or_else(|| "no container".into()),
            Panel::Services => self
                .selected_service()
                .map(|s| format!("{} ({})", s.name, s.project_name))
                .unwrap_or_else(|| "no service".into()),
            Panel::Images => self
                .selected_image()
                .map(|i| format!("{}:{}", i.repository, i.tag))
                .unwrap_or_else(|| "no image".into()),
            Panel::Volumes => self
                .selected_volume()
                .map(|v| v.name.clone())
                .unwrap_or_else(|| "no volume".into()),
            Panel::Networks => self
                .selected_network()
                .map(|n| n.name.clone())
                .unwrap_or_else(|| "no network".into()),
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let n = self.len(self.panel) as isize;
        if n == 0 {
            return;
        }
        let i = self.panel.idx();
        let cur = self.sel[i] as isize;
        self.sel[i] = (cur + delta).clamp(0, n - 1) as usize;
    }

    fn switch_panel(&mut self, dir: isize) {
        let mut p = self.panel;
        for _ in 0..Panel::ALL.len() {
            let idx = p.idx() as isize;
            let next = (idx + dir).rem_euclid(Panel::ALL.len() as isize) as usize;
            p = Panel::ALL[next];
            if p != Panel::Services || !self.services.is_empty() {
                break;
            }
        }
        self.panel = p;
    }

    pub fn fetch_logs(&mut self, runner: &dyn Runner) {
        let Some(c) = self.selected_container().cloned() else {
            self.logs = Some((String::new(), "no container selected".into()));
            return;
        };
        let since = self.cfg.logs_since();
        let args = ["logs", "--tail", "300", "--since", &since, &c.id];
        match runner.run_logs(&args) {
            Ok(text) => self.logs = Some((c.id.clone(), text)),
            Err(e) => {
                self.logs = Some((c.id.clone(), format!("could not get logs: {e}")));
                self.message = Some(format!("could not get logs: {e}"));
            }
        }
    }

    fn fetch_inspect(&mut self, runner: &dyn Runner) {
        let Some(c) = self.selected_container().cloned() else {
            return;
        };
        if let Some((id, _)) = &self.inspect {
            if id == &c.id {
                return;
            }
        }
        let args = ["inspect", &c.id];
        match runner.run(&args) {
            Ok(out) => {
                let pretty = match serde_json::from_str::<serde_json::Value>(&out) {
                    Ok(v) => serde_json::to_string_pretty(&v).unwrap_or(out),
                    Err(_) => out,
                };
                self.inspect = Some((c.id.clone(), pretty));
            }
            Err(e) => {
                self.inspect = Some((c.id.clone(), format!("docker inspect failed: {e}")));
                self.message = Some(format!("docker inspect failed: {e}"));
            }
        }
    }

    fn reload_config_text(&mut self) {
        self.config_text = fs::read_to_string(&self.config_file).unwrap_or_default();
    }

    /// Execute a step with the runner and refresh the snapshot afterwards.
    pub fn execute(&mut self, step: &Step, runner: &dyn Runner) -> Result<String, String> {
        let result = self.execute_inner(step, runner);
        match &result {
            Ok(out) => {
                let first = out.lines().next().unwrap_or("").trim().to_string();
                self.message = Some(if first.is_empty() {
                    "done".to_string()
                } else {
                    first
                });
            }
            Err(e) => self.message = Some(format!("Error: {e}")),
        }
        self.refresh(runner);
        self.reload_config_text();
        result
    }

    fn execute_inner(&self, step: &Step, runner: &dyn Runner) -> Result<String, String> {
        match step {
            Step::Args(a) => {
                if a.is_empty() {
                    return Err("empty command".into());
                }
                let refs: Vec<&str> = a.iter().map(String::as_str).collect();
                runner.run(&refs)
            }
            Step::Template {
                key,
                container,
                service,
            } => {
                let c = container
                    .as_ref()
                    .and_then(|id| self.containers.iter().find(|x| &x.id == id));
                let s = service
                    .as_ref()
                    .and_then(|n| self.services.iter().find(|x| &x.name == n));
                let args = docker::render_template_command(&self.cfg, key, c, s)?;
                if args.is_empty() {
                    return Err(format!("command template '{key}' is empty"));
                }
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                runner.run(&refs)
            }
            Step::Custom {
                command,
                container,
                service,
                shell,
            } => {
                let c = container
                    .as_ref()
                    .and_then(|id| self.containers.iter().find(|x| &x.id == id));
                let s = service
                    .as_ref()
                    .and_then(|n| self.services.iter().find(|x| &x.name == n));
                let rendered = tmpl::render(command, &docker::command_context(&self.cfg, c, s))?;
                if rendered.trim().is_empty() {
                    return Err("empty custom command".into());
                }
                if *shell {
                    runner.run_shell(rendered.trim())
                } else {
                    let args = tmpl::split_command(rendered.trim())?;
                    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                    runner.run(&refs)
                }
            }
        }
    }

    fn build_menu(&self) -> Menu {
        let mut items: Vec<MenuItem> = Vec::new();
        let mut item = |label: &str, step: Option<Step>, tab: Option<Tab>| {
            items.push(MenuItem {
                label: label.to_string(),
                step,
                tab,
            });
        };
        match self.panel {
            Panel::Containers => {
                if let Some(c) = self.selected_container() {
                    item(
                        "Restart (r)",
                        Some(Step::Args(vec!["restart".into(), c.id.clone()])),
                        None,
                    );
                    item(
                        "Stop (s)",
                        Some(Step::Args(vec!["stop".into(), c.id.clone()])),
                        None,
                    );
                    item(
                        "Start (S)",
                        Some(Step::Args(vec!["start".into(), c.id.clone()])),
                        None,
                    );
                    item(
                        "Pause (p)",
                        Some(Step::Args(vec!["pause".into(), c.id.clone()])),
                        None,
                    );
                    item(
                        "Unpause (u)",
                        Some(Step::Args(vec!["unpause".into(), c.id.clone()])),
                        None,
                    );
                    item(
                        "Remove (d)",
                        Some(Step::Args(vec!["rm".into(), "-f".into(), c.id.clone()])),
                        None,
                    );
                    item("View logs (m)", None, Some(Tab::Logs));
                }
            }
            Panel::Services => {
                if let Some(s) = self.selected_service() {
                    for (label, key) in [
                        ("Up (u)", "upService"),
                        ("Restart (r)", "restartService"),
                        ("Stop (s)", "stopService"),
                        ("Start (S)", "startService"),
                    ] {
                        item(
                            label,
                            Some(Step::Template {
                                key: key.into(),
                                container: None,
                                service: Some(s.name.clone()),
                            }),
                            None,
                        );
                    }
                    item("View logs (m)", None, Some(Tab::Logs));
                }
            }
            Panel::Images => {
                if let Some(i) = self.selected_image() {
                    item(
                        "Remove (d)",
                        Some(Step::Args(vec!["rmi".into(), i.id.clone()])),
                        None,
                    );
                }
                item(
                    "Prune images (p)",
                    Some(Step::Args(vec![
                        "image".into(),
                        "prune".into(),
                        "-f".into(),
                    ])),
                    None,
                );
            }
            Panel::Volumes => {
                if let Some(v) = self.selected_volume() {
                    item(
                        "Remove (d)",
                        Some(Step::Args(vec![
                            "volume".into(),
                            "rm".into(),
                            v.name.clone(),
                        ])),
                        None,
                    );
                }
                item(
                    "Prune volumes (p)",
                    Some(Step::Args(vec![
                        "volume".into(),
                        "prune".into(),
                        "-f".into(),
                    ])),
                    None,
                );
            }
            Panel::Networks => {
                if let Some(n) = self.selected_network() {
                    item(
                        "Remove (d)",
                        Some(Step::Args(vec![
                            "network".into(),
                            "rm".into(),
                            n.name.clone(),
                        ])),
                        None,
                    );
                }
                item(
                    "Prune networks (p)",
                    Some(Step::Args(vec![
                        "network".into(),
                        "prune".into(),
                        "-f".into(),
                    ])),
                    None,
                );
            }
        }
        Menu {
            title: format!(" {} ", self.main_title()),
            items,
            index: 0,
        }
    }

    fn build_custom_menu(&self) -> Result<Menu, String> {
        let cmds = self.cfg.custom_commands(self.panel.config_key());
        if cmds.is_empty() {
            return Err(format!(
                "no custom commands configured for {}",
                self.panel.label().to_lowercase()
            ));
        }
        let container = self.selected_container().map(|c| c.id.clone());
        let service = self.selected_service().map(|s| s.name.clone());
        let items = cmds
            .iter()
            .map(|c| MenuItem {
                label: c.name.clone(),
                step: Some(Step::Custom {
                    command: c.command.clone(),
                    container: container.clone(),
                    service: service.clone(),
                    shell: c.shell,
                }),
                tab: None,
            })
            .collect();
        Ok(Menu {
            title: format!(" custom commands ({}) ", self.panel.config_key()),
            items,
            index: 0,
        })
    }

    fn pending_step_for_key(&self, key: &str) -> Option<Step> {
        let c = self.selected_container().map(|c| c.id.clone());
        match self.panel {
            Panel::Containers => {
                let id = c?;
                let args = match key {
                    "r" => vec!["restart".into(), id],
                    "s" => vec!["stop".into(), id],
                    "S" => vec!["start".into(), id],
                    "p" => vec!["pause".into(), id],
                    "u" => vec!["unpause".into(), id],
                    "d" => vec!["rm".into(), "-f".into(), id],
                    _ => return None,
                };
                Some(Step::Args(args))
            }
            Panel::Services => {
                let s = self.selected_service()?.name.clone();
                let key_name = match key {
                    "r" => "restartService",
                    "s" => "stopService",
                    "S" => "startService",
                    "u" => "upService",
                    "U" => "up",
                    "D" => "down",
                    _ => return None,
                };
                Some(Step::Template {
                    key: key_name.into(),
                    container: None,
                    service: if key_name == "up" || key_name == "down" {
                        None
                    } else {
                        Some(s)
                    },
                })
            }
            Panel::Images => match key {
                "d" => self
                    .selected_image()
                    .map(|i| Step::Args(vec!["rmi".into(), i.id.clone()])),
                "p" => Some(Step::Args(vec![
                    "image".into(),
                    "prune".into(),
                    "-f".into(),
                ])),
                _ => None,
            },
            Panel::Volumes => match key {
                "d" => self
                    .selected_volume()
                    .map(|v| Step::Args(vec!["volume".into(), "rm".into(), v.name.clone()])),
                "p" => Some(Step::Args(vec![
                    "volume".into(),
                    "prune".into(),
                    "-f".into(),
                ])),
                _ => None,
            },
            Panel::Networks => match key {
                "d" => self
                    .selected_network()
                    .map(|n| Step::Args(vec!["network".into(), "rm".into(), n.name.clone()])),
                "p" => Some(Step::Args(vec![
                    "network".into(),
                    "prune".into(),
                    "-f".into(),
                ])),
                _ => None,
            },
        }
    }

    fn needs_confirm(&self, key: &str) -> Option<String> {
        match (self.panel, key) {
            (Panel::Containers, "d") => Some("Stop and remove the container?".into()),
            (Panel::Images, "d") => Some("Remove the image?".into()),
            (Panel::Volumes, "d") => Some("Remove the volume?".into()),
            (Panel::Networks, "d") => Some("Remove the network?".into()),
            (Panel::Images | Panel::Volumes | Panel::Networks, "p") => {
                Some("Prune unused items?".into())
            }
            (Panel::Services, "D") => Some("Bring the compose project down?".into()),
            _ => None,
        }
    }

    /// Handle one key press. Returns true when the app should quit.
    pub fn handle_key(&mut self, key: KeyEvent, runner: &dyn Runner) -> bool {
        if key.kind != crossterm::event::KeyEventKind::Press {
            return false;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // Confirm dialog.
        if let Some((prompt, step)) = self.confirm.clone() {
            let _ = prompt;
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.confirm = None;
                    if step_is_logs(&step) {
                        self.tab = Tab::Logs;
                        self.fetch_logs(runner);
                    } else if step_is_quit(&step) {
                        self.quit = true;
                        return true;
                    } else {
                        let _ = self.execute(&step, runner);
                    }
                }
                _ => {
                    self.confirm = None;
                    self.message = Some("cancelled".into());
                }
            }
            return false;
        }

        // Menu popup.
        if let Some(mut menu) = self.menu.take() {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {}
                KeyCode::Up | KeyCode::Char('k') => {
                    if menu.index > 0 {
                        menu.index -= 1;
                    }
                    self.menu = Some(menu);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if menu.index + 1 < menu.items.len() {
                        menu.index += 1;
                    }
                    self.menu = Some(menu);
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    if let Some(item) = menu.items.get(menu.index).cloned() {
                        if let Some(tab) = item.tab {
                            self.tab = tab;
                            if tab == Tab::Logs {
                                self.fetch_logs(runner);
                            }
                        } else if let Some(step) = item.step {
                            let _ = self.execute(&step, runner);
                        }
                    }
                }
                _ => self.menu = Some(menu),
            }
            return false;
        }

        if self.help {
            self.help = false;
            return false;
        }

        if ctrl && matches!(key.code, KeyCode::Char('c')) {
            self.quit = true;
            return true;
        }

        match key.code {
            KeyCode::Char('q') => {
                if self.cfg.bool_or(&["confirmOnQuit"], false) {
                    self.confirm = Some((
                        "Quit lazydocker?".into(),
                        Step::Args(vec!["__quit__".into()]),
                    ));
                } else {
                    self.quit = true;
                }
                self.quit
            }
            KeyCode::Char('?') | KeyCode::F(1) => {
                self.help = true;
                false
            }
            KeyCode::Tab => {
                self.tab = self.tab.next();
                if self.tab == Tab::Logs {
                    self.fetch_logs(runner);
                } else if self.tab == Tab::Details {
                    self.fetch_inspect(runner);
                } else {
                    self.reload_config_text();
                }
                false
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_selection(-1);
                false
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_selection(1);
                false
            }
            KeyCode::PageUp => {
                self.move_selection(-10);
                false
            }
            KeyCode::PageDown => {
                self.move_selection(10);
                false
            }
            KeyCode::Home => {
                self.sel[self.panel.idx()] = 0;
                false
            }
            KeyCode::End => {
                let i = self.panel.idx();
                let n = self.len(self.panel);
                self.sel[i] = n.saturating_sub(1);
                false
            }
            KeyCode::Left | KeyCode::Char('h') => {
                self.switch_panel(-1);
                false
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.switch_panel(1);
                false
            }
            KeyCode::Char(' ') => {
                self.menu = Some(self.build_menu());
                false
            }
            KeyCode::Char('m') => {
                self.tab = Tab::Logs;
                self.fetch_logs(runner);
                false
            }
            KeyCode::Char('c') => {
                match self.build_custom_menu() {
                    Ok(m) => self.menu = Some(m),
                    Err(m) => self.message = Some(m),
                }
                false
            }
            KeyCode::Char('e') if self.panel == Panel::Containers => {
                self.hide_stopped = !self.hide_stopped;
                self.sel[Panel::Containers.idx()] = 0;
                false
            }
            KeyCode::Char('w') => {
                if let Some(c) = self.selected_container() {
                    let ports = c.ports.clone();
                    self.message = Some(if ports.is_empty() {
                        format!("{} has no published ports", c.name)
                    } else {
                        format!("open http://localhost:{}", first_host_port(&ports))
                    });
                }
                false
            }
            KeyCode::Char(ch) => {
                let key = ch.to_string();
                if let Some(step) = self.pending_step_for_key(&key) {
                    if let Some(prompt) = self.needs_confirm(&key) {
                        self.confirm = Some((prompt, step));
                    } else {
                        let _ = self.execute(&step, runner);
                    }
                }
                false
            }
            _ => false,
        }
    }
}

fn step_is_logs(step: &Step) -> bool {
    matches!(step, Step::Args(a) if a.len() == 1 && a[0] == "__logs__")
}

fn step_is_quit(step: &Step) -> bool {
    matches!(step, Step::Args(a) if a.len() == 1 && a[0] == "__quit__")
}

fn first_host_port(ports: &str) -> String {
    // Docker ports format: "0.0.0.0:8080->80/tcp, :::8080->80/tcp"
    for part in ports.split(',') {
        if let Some((left, _)) = part.trim().split_once("->") {
            if let Some((_, port)) = left.rsplit_once(':') {
                if !port.is_empty() {
                    return port.to_string();
                }
            }
        }
    }
    ports.trim().to_string()
}
