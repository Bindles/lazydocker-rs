//! Unit and behavioural tests with a fake docker runner (no Docker daemon needed).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lazydocker_rs::app::{App, Panel, Tab};
use lazydocker_rs::config::{self, Config};
use lazydocker_rs::docker::{self, parse_containers, Runner};
use lazydocker_rs::tmpl::{self, Ctx};
use lazydocker_rs::tui;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::cell::RefCell;
use std::path::PathBuf;

const PS: &str = r#"{"ID":"abc123","Names":"web","Image":"nginx:latest","State":"running","Status":"Up 2 minutes","Ports":"0.0.0.0:8080->80/tcp, :::8080->80/tcp","CreatedAt":"2026-12-17 10:00:00 +0000 UTC","Labels":"com.docker.compose.service=web,com.docker.compose.project=shop,com.docker.compose.container=1,com.docker.compose.oneoff=False,name=web"}
{"ID":"def456","Names":"cache","Image":"redis:7","State":"exited","Status":"Exited (0) 5 minutes ago","Ports":"","CreatedAt":"2026-12-17 10:00:00 +0000 UTC","Labels":"name=cache"}
{"ID":"ghi789","Names":"/shop-db-1","Image":"postgres:16","State":"running","Status":"Up 1 hour","Ports":"5432/tcp","CreatedAt":"2026-12-17 09:00:00 +0000 UTC","Labels":"com.docker.compose.service=db,com.docker.compose.project=shop,com.docker.compose.container=1,com.docker.compose.oneoff=True"}"#;

const IMAGES: &str = r#"{"ID":"sha256:1111","Repository":"nginx","Tag":"latest","Digest":"","Size":"183MB","CreatedAt":"2026-12-01 10:00:00 +0000 UTC"}
{"ID":"sha256:2222","Repository":"redis","Tag":"7","Digest":"","Size":"41.2MB","CreatedAt":"2026-12-01 10:00:00 +0000 UTC"}"#;

const VOLUMES: &str = r#"{"Name":"shop_data","Driver":"local","Scope":"local","Mountpoint":"/var/lib/docker/volumes/shop_data/_data"}"#;

const NETWORKS: &str = r#"{"ID":"net1","Name":"shop_default","Driver":"bridge","Scope":"local","IPv6":"false","Internal":"false"}"#;

struct FakeRunner {
    calls: RefCell<Vec<String>>,
    compose: bool,
    logs: String,
}

impl FakeRunner {
    fn new(compose: bool) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            compose,
            logs: "line one\nline two\n".into(),
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
    fn clear(&self) {
        self.calls.borrow_mut().clear();
    }
}

impl Runner for FakeRunner {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let j = args.join(" ");
        self.calls.borrow_mut().push(j.clone());
        match j.as_str() {
            "ps -a --no-trunc --format {{json .}}" => Ok(PS.to_string()),
            s if s.starts_with("images ") => Ok(IMAGES.to_string()),
            s if s.starts_with("volume ls") => Ok(VOLUMES.to_string()),
            s if s.starts_with("network ls") => Ok(NETWORKS.to_string()),
            "docker compose version" if self.compose => {
                Ok("Docker Compose version v2.29.0\n".into())
            }
            "docker compose config --services" if self.compose => Ok("web\ndb\n".into()),
            "docker compose config" if self.compose => {
                Ok("name: shop\nservices:\n  web: {}\n  db: {}\n".into())
            }
            _ => Ok(String::new()),
        }
    }
    fn run_logs(&self, args: &[&str]) -> Result<String, String> {
        self.calls
            .borrow_mut()
            .push(format!("LOGS {}", args.join(" ")));
        Ok(self.logs.clone())
    }
    fn run_shell(&self, command: &str) -> Result<String, String> {
        self.calls.borrow_mut().push(format!("SHELL {command}"));
        Ok("shell ok".into())
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn app_with(runner: &FakeRunner) -> App {
    let cfg = Config::default_config();
    let mut app = App::new(
        cfg,
        PathBuf::from("project-dir"),
        None,
        PathBuf::from("no-such-config.yml"),
    );
    app.refresh(runner);
    app
}

#[test]
fn parses_docker_json_lines() {
    let cs = parse_containers(PS);
    assert_eq!(cs.len(), 3);
    assert_eq!(cs[0].id, "abc123");
    assert_eq!(cs[0].name, "web");
    assert_eq!(cs[0].state, "running");
    assert_eq!(cs[0].service_name, "web");
    assert_eq!(cs[0].project_name, "shop");
    assert_eq!(cs[0].container_number, "1");
    assert!(!cs[0].one_off);
    assert_eq!(cs[1].name, "cache");
    assert!(cs[1].service_name.is_empty());
    assert_eq!(cs[2].name, "shop-db-1"); // leading '/' stripped when no name label
    assert!(cs[2].one_off);

    let imgs = docker::parse_images(IMAGES);
    assert_eq!(imgs.len(), 2);
    assert_eq!(
        (imgs[0].repository.as_str(), imgs[0].tag.as_str()),
        ("nginx", "latest")
    );
    let vols = docker::parse_volumes(VOLUMES);
    assert_eq!(vols[0].name, "shop_data");
    let nets = docker::parse_networks(NETWORKS);
    assert_eq!(nets[0].name, "shop_default");
    // Bad lines are skipped, not fatal.
    assert!(parse_containers("not json\n\n").is_empty());
}

#[test]
fn parses_services_and_project_name() {
    let svcs = docker::parse_services("web\r\ndb\n\n", "shop");
    assert_eq!(svcs.len(), 2);
    assert_eq!(svcs[0].id, "shop-web");
    assert_eq!(
        docker::parse_project_name("name: shop\nservices:\n  web: {}\n"),
        Some("shop".into())
    );
    assert_eq!(docker::parse_project_name("services: {}\n"), None);
}

#[test]
fn refresh_without_compose_has_no_services() {
    let r = FakeRunner::new(false);
    let app = app_with(&r);
    assert_eq!(app.containers.len(), 3);
    assert_eq!(app.images.len(), 2);
    assert_eq!(app.volumes.len(), 1);
    assert_eq!(app.networks.len(), 1);
    assert!(app.services.is_empty());
    assert_eq!(app.panel, Panel::Containers);
}

#[test]
fn refresh_with_compose_builds_services() {
    let r = FakeRunner::new(true);
    let app = app_with(&r);
    assert_eq!(app.project_name, "shop");
    assert_eq!(app.services.len(), 2);
    let web = &app.services[0];
    assert_eq!(web.name, "web");
    assert_eq!(web.id, "shop-web");
    assert_eq!(web.container_id.as_deref(), Some("abc123"));
    let db = &app.services[1];
    assert_eq!(db.container_id.as_deref(), Some("ghi789"));
    assert!(r
        .calls()
        .contains(&"docker compose config --services".to_string()));
}

#[test]
fn config_merge_and_overrides() {
    let mut cfg = Config::default_config();
    assert_eq!(cfg.string(&["gui", "language"]).as_deref(), Some("auto"));
    assert_eq!(cfg.u64_or(&["gui", "scrollHeight"], 0), 2);
    assert_eq!(cfg.command_template("dockerCompose"), "docker compose");
    cfg.merge_yaml("gui:\n  language: zh\n  scrollHeight: 9\n")
        .unwrap();
    assert_eq!(cfg.string(&["gui", "language"]).as_deref(), Some("zh"));
    assert_eq!(cfg.u64_or(&["gui", "scrollHeight"], 0), 9);
    // Untouched keys keep defaults.
    assert!(cfg.bool_or(&["gui", "wrapMainPanel"], false));
    assert_eq!(cfg.logs_since(), "60m");
    // Lists replace, scalars replace.
    cfg.merge_yaml("commandTemplates:\n  restartService: 'dc restart {{ .Service.Name }}'\n")
        .unwrap();
    assert_eq!(
        cfg.command_template("restartService"),
        "dc restart {{ .Service.Name }}"
    );
    assert_eq!(
        cfg.command_template("stopService"),
        "{{ .DockerCompose }} stop {{ .Service.Name }}"
    );
    // A null mapping clears the templates (upstream warns about this).
    cfg.merge_yaml("commandTemplates: null\n").unwrap();
    assert_eq!(cfg.command_template("dockerCompose"), "");
    assert!(cfg.merge_yaml("just a string").is_err());
    assert!(cfg.merge_yaml("a: [unclosed").is_err());
}

#[test]
fn compose_files_are_appended_to_docker_compose() {
    let mut cfg = Config::default_config();
    cfg.append_compose_files(&["a.yml".into(), "b.yml".into()]);
    assert_eq!(
        cfg.command_template("dockerCompose"),
        "docker compose -f a.yml -f b.yml"
    );
    let app = App::new(cfg, PathBuf::from("d"), None, PathBuf::from("none"));
    let args = docker::render_template_command(&app.cfg, "down", None, None).unwrap();
    assert_eq!(
        args,
        vec!["docker", "compose", "-f", "a.yml", "-f", "b.yml", "down"]
    );
}

#[test]
fn custom_commands_are_parsed_and_rendered() {
    let mut cfg = Config::default_config();
    cfg.merge_yaml(
        "customCommands:\n  containers:\n    - name: bash\n      attach: true\n      command: docker exec -it {{ .Container.ID }} sh\n    - name: echo\n      shell: true\n      command: echo {{ .Container.Name }}\n",
    )
    .unwrap();
    let cmds = cfg.custom_commands("containers");
    assert_eq!(cmds.len(), 2);
    assert_eq!(cmds[0].name, "bash");
    assert!(cmds[0].attach);
    assert!(!cmds[0].shell);
    assert!(cfg.custom_commands("images").is_empty());

    let r = FakeRunner::new(false);
    let mut app = App::new(cfg, PathBuf::from("d"), None, PathBuf::from("none"));
    app.refresh(&r);
    r.clear();
    assert_eq!(app.selected_container().unwrap().name, "web");
    let handled = app.handle_key(key(KeyCode::Char('c')), &r);
    assert!(!handled);
    let menu = app.menu.as_ref().expect("custom menu");
    assert_eq!(menu.items.len(), 2);
    app.handle_key(key(KeyCode::Enter), &r); // runs the first: bash
    assert!(r.calls().contains(&"docker exec -it abc123 sh".to_string()));
    // Second command runs through the shell.
    app.handle_key(key(KeyCode::Char('c')), &r);
    app.handle_key(key(KeyCode::Down), &r);
    app.handle_key(key(KeyCode::Enter), &r);
    assert!(r.calls().contains(&"SHELL echo web".to_string()));
}

#[test]
fn container_keys_run_docker_actions() {
    let r = FakeRunner::new(false);
    let mut app = app_with(&r);
    r.clear();
    app.handle_key(key(KeyCode::Char('r')), &r);
    assert!(r.calls().contains(&"restart abc123".to_string()));
    app.handle_key(key(KeyCode::Char('s')), &r);
    assert!(r.calls().contains(&"stop abc123".to_string()));
    app.handle_key(key(KeyCode::Char('S')), &r);
    assert!(r.calls().contains(&"start abc123".to_string()));
    app.handle_key(key(KeyCode::Char('p')), &r);
    assert!(r.calls().contains(&"pause abc123".to_string()));
    app.handle_key(key(KeyCode::Char('u')), &r);
    assert!(r.calls().contains(&"unpause abc123".to_string()));

    // Remove asks for confirmation first.
    app.handle_key(key(KeyCode::Char('d')), &r);
    assert!(app.confirm.is_some());
    assert!(!r.calls().contains(&"rm -f abc123".to_string()));
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(app.confirm.is_none());
    assert!(r.calls().contains(&"rm -f abc123".to_string()));

    // Cancelled remove does nothing.
    r.clear();
    app.handle_key(key(KeyCode::Char('d')), &r);
    app.handle_key(key(KeyCode::Char('n')), &r);
    assert!(app.confirm.is_none());
    assert!(!r.calls().contains(&"rm -f abc123".to_string()));
}

#[test]
fn logs_and_tabs_and_panels() {
    let r = FakeRunner::new(false);
    let mut app = app_with(&r);
    r.clear();
    app.handle_key(key(KeyCode::Char('m')), &r);
    assert_eq!(app.tab, Tab::Logs);
    assert!(r
        .calls()
        .contains(&"LOGS logs --tail 300 --since 60m abc123".to_string()));
    assert_eq!(app.logs.as_ref().unwrap().1, "line one\nline two\n");

    app.handle_key(key(KeyCode::Tab), &r);
    assert_eq!(app.tab, Tab::Config);
    app.handle_key(key(KeyCode::Tab), &r);
    assert_eq!(app.tab, Tab::Details);

    // Panels: services are skipped when there is no compose project.
    app.handle_key(key(KeyCode::Right), &r);
    assert_eq!(app.panel, Panel::Images);
    app.handle_key(key(KeyCode::Right), &r);
    assert_eq!(app.panel, Panel::Volumes);
    app.handle_key(key(KeyCode::Left), &r);
    assert_eq!(app.panel, Panel::Images);

    // Hide stopped containers.
    app.panel = Panel::Containers;
    app.handle_key(key(KeyCode::Char('e')), &r);
    assert_eq!(app.visible_containers().len(), 2);
    app.handle_key(key(KeyCode::Char('e')), &r);
    assert_eq!(app.visible_containers().len(), 3);

    // Selection movement clamps.
    app.handle_key(key(KeyCode::End), &r);
    assert_eq!(app.sel[0], 2);
    app.handle_key(key(KeyCode::Down), &r);
    assert_eq!(app.sel[0], 2);
    app.handle_key(key(KeyCode::Home), &r);
    assert_eq!(app.sel[0], 0);

    // Open-port hint.
    app.handle_key(key(KeyCode::Char('w')), &r);
    assert_eq!(app.message.as_deref(), Some("open http://localhost:8080"));

    // Help overlay closes on the next key.
    app.handle_key(key(KeyCode::Char('?')), &r);
    assert!(app.help);
    app.handle_key(key(KeyCode::Char('x')), &r);
    assert!(!app.help);

    // Quit.
    assert!(app.handle_key(key(KeyCode::Char('q')), &r));
    assert!(app.quit);
}

#[test]
fn other_panels_actions() {
    let r = FakeRunner::new(true);
    let mut app = app_with(&r);
    assert_eq!(app.services.len(), 2);
    r.clear();

    // Services: template commands.
    app.panel = Panel::Services;
    app.handle_key(key(KeyCode::Char('r')), &r);
    assert!(r
        .calls()
        .contains(&"docker compose restart web".to_string()));
    app.handle_key(key(KeyCode::Char('s')), &r);
    assert!(r.calls().contains(&"docker compose stop web".to_string()));
    app.handle_key(key(KeyCode::Char('u')), &r);
    assert!(r.calls().contains(&"docker compose up -d web".to_string()));
    app.handle_key(key(KeyCode::Char('D')), &r);
    assert!(app.confirm.is_some());
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(r.calls().contains(&"docker compose down".to_string()));

    // Images: remove with confirm, prune.
    app.panel = Panel::Images;
    r.clear();
    app.handle_key(key(KeyCode::Char('d')), &r);
    app.handle_key(key(KeyCode::Enter), &r);
    assert!(r.calls().contains(&"rmi sha256:1111".to_string()));
    app.handle_key(key(KeyCode::Char('p')), &r);
    assert!(app.confirm.is_some());
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(r.calls().contains(&"image prune -f".to_string()));

    // Volumes: remove and prune.
    app.panel = Panel::Volumes;
    r.clear();
    app.handle_key(key(KeyCode::Char('d')), &r);
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(r.calls().contains(&"volume rm shop_data".to_string()));
    app.handle_key(key(KeyCode::Char('p')), &r);
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(r.calls().contains(&"volume prune -f".to_string()));

    // Networks: remove and prune.
    app.panel = Panel::Networks;
    r.clear();
    app.handle_key(key(KeyCode::Char('d')), &r);
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(r.calls().contains(&"network rm shop_default".to_string()));
    app.handle_key(key(KeyCode::Char('p')), &r);
    app.handle_key(key(KeyCode::Char('y')), &r);
    assert!(r.calls().contains(&"network prune -f".to_string()));
}

#[test]
fn action_menu_runs_items() {
    let r = FakeRunner::new(false);
    let mut app = app_with(&r);
    r.clear();
    app.handle_key(key(KeyCode::Char(' ')), &r);
    let menu = app.menu.clone().expect("menu");
    assert!(menu.items.iter().any(|i| i.label.starts_with("Restart")));
    app.handle_key(key(KeyCode::Char('j')), &r);
    app.handle_key(key(KeyCode::Enter), &r);
    assert!(app.menu.is_none());
    assert!(r.calls().contains(&"stop abc123".to_string()));
    // Esc closes the menu without running anything.
    r.clear();
    app.handle_key(key(KeyCode::Char(' ')), &r);
    app.handle_key(key(KeyCode::Esc), &r);
    assert!(app.menu.is_none());
    assert!(r
        .calls()
        .iter()
        .all(|c| !c.starts_with("restart") && !c.starts_with("stop")));
}

#[test]
fn confirm_on_quit_and_docker_failure() {
    let mut cfg = Config::default_config();
    cfg.merge_yaml("confirmOnQuit: true\n").unwrap();
    let r = FakeRunner::new(false);
    let mut app = App::new(cfg, PathBuf::from("d"), None, PathBuf::from("none"));
    app.refresh(&r);
    assert!(!app.handle_key(key(KeyCode::Char('q')), &r));
    assert!(app.confirm.is_some());
    assert!(app.handle_key(key(KeyCode::Char('y')), &r));
    assert!(app.quit);

    struct Down;
    impl Runner for Down {
        fn run(&self, _args: &[&str]) -> Result<String, String> {
            Err("cannot connect".into())
        }
    }
    let mut app = App::new(
        Config::default_config(),
        PathBuf::from("d"),
        None,
        PathBuf::from("none"),
    );
    app.refresh(&Down);
    let msg = app.message.clone().unwrap();
    assert!(msg.starts_with(docker::CONNECTION_FAILED), "{msg}");
    assert!(app.is_empty());
}

#[test]
fn config_dir_discovery() {
    let home = std::env::temp_dir().join(format!("ldcfg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let no_env = |_: &str| None;
    assert_eq!(
        config::config_dir(&no_env, &home),
        home.join(".config").join("lazydocker")
    );
    let xdg = home.join("xdg");
    let env = |k: &str| {
        if k == "XDG_CONFIG_HOME" {
            Some(xdg.to_string_lossy().into_owned())
        } else {
            None
        }
    };
    assert_eq!(config::config_dir(&env, &home), xdg.join("lazydocker"));
    // Legacy directory wins when it exists.
    std::fs::create_dir_all(xdg.join("jesseduffield").join("lazydocker")).unwrap();
    assert_eq!(
        config::config_dir(&env, &home),
        xdg.join("jesseduffield").join("lazydocker")
    );
    let env2 = |k: &str| {
        if k == "CONFIG_DIR" {
            Some(home.join("custom").to_string_lossy().into_owned())
        } else {
            None
        }
    };
    assert_eq!(config::config_dir(&env2, &home), home.join("custom"));

    // load_config creates an empty config.yml and keeps defaults.
    let dir = home.join("created");
    let cfg = config::load_config(&dir).unwrap();
    assert!(dir.join("config.yml").exists());
    assert_eq!(cfg.string(&["gui", "language"]).as_deref(), Some("auto"));
    std::fs::write(dir.join("config.yml"), "gui:\n  language: fr\n").unwrap();
    let cfg = config::load_config(&dir).unwrap();
    assert_eq!(cfg.string(&["gui", "language"]).as_deref(), Some("fr"));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn template_edge_cases() {
    let c = Ctx::obj()
        .with("DockerCompose", Ctx::Str("docker compose".into()))
        .with("Container", Ctx::obj().with("OneOff", Ctx::Bool(true)));
    assert_eq!(tmpl::render("{{.Container.OneOff}}", &c).unwrap(), "true");
    assert_eq!(tmpl::render("plain", &c).unwrap(), "plain");
    assert!(tmpl::render("{{ .Missing }}", &c).is_err());
    assert!(tmpl::render("{{ .Container }}", &c).is_err());
    assert!(tmpl::render("{{ if .DockerCompose }}x{{ end }}", &c).is_err());
    assert!(tmpl::render("{{ .DockerCompose", &c).is_err());
    assert!(tmpl::render("{{ }}", &c).is_err());
    assert!(tmpl::split_command("").unwrap().is_empty());
    assert_eq!(
        tmpl::split_command("a \"b c\" 'd e'").unwrap(),
        vec!["a", "b c", "d e"]
    );
}

#[test]
fn tui_draws_without_panicking() {
    let r = FakeRunner::new(true);
    let mut app = app_with(&r);
    let backend = TestBackend::new(120, 40);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| tui::draw(f, &app)).unwrap();
    let buf = terminal.backend().buffer().clone();
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("Containers"));
    assert!(text.contains("Services"));
    assert!(text.contains("web"));
    // Overlays render too.
    app.handle_key(key(KeyCode::Char(' ')), &r);
    terminal.draw(|f| tui::draw(f, &app)).unwrap();
    app.handle_key(key(KeyCode::Esc), &r);
    app.handle_key(key(KeyCode::Char('d')), &r);
    terminal.draw(|f| tui::draw(f, &app)).unwrap();
    app.handle_key(key(KeyCode::Char('y')), &r);
    app.handle_key(key(KeyCode::Char('?')), &r);
    terminal.draw(|f| tui::draw(f, &app)).unwrap();
    // Tiny terminal must not panic.
    let mut small = Terminal::new(TestBackend::new(20, 6)).unwrap();
    small.draw(|f| tui::draw(f, &app)).unwrap();
    assert_eq!(
        lazydocker_rs::run::panel_labels(),
        vec!["Containers", "Services", "Images", "Volumes", "Networks"]
    );
}
