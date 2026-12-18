//! Docker access through the `docker` CLI plus parsers for its JSON formats.

use crate::config::Config;
use crate::tmpl::{self, Ctx};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};

/// English text upstream shows when the Docker client cannot be reached.
pub const CONNECTION_FAILED: &str =
    "connection to docker client failed. You may need to restart the docker client";

/// Runs docker commands. Implemented by `CliRunner`; tests use a recording fake.
pub trait Runner {
    fn run(&self, args: &[&str]) -> Result<String, String>;
    /// stdout + stderr merged (used for `docker logs`, which writes container stderr to stderr).
    fn run_logs(&self, args: &[&str]) -> Result<String, String> {
        self.run(args)
    }
    /// Run a shell command line (custom commands). `sh -c` on Unix, `cmd /c` on Windows.
    fn run_shell(&self, command: &str) -> Result<String, String> {
        let _ = command;
        Err("shell commands are not supported by this runner".into())
    }
}

/// `docker` executable from PATH. `LAZYDOCKER_DOCKER_BIN` overrides the binary.
pub struct CliRunner {
    pub bin: String,
}

impl Default for CliRunner {
    fn default() -> Self {
        Self {
            bin: std::env::var("LAZYDOCKER_DOCKER_BIN").unwrap_or_else(|_| "docker".into()),
        }
    }
}

fn spawn_error(bin: &str, e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("cannot find {bin} client executable")
    } else {
        e.to_string()
    }
}

impl Runner for CliRunner {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new(&self.bin)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| spawn_error(&self.bin, e))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            let se = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if !se.is_empty() {
                Err(se)
            } else {
                Err(format!("docker {} failed", args.first().unwrap_or(&"")))
            }
        }
    }

    fn run_shell(&self, command: &str) -> Result<String, String> {
        let out = if cfg!(windows) {
            Command::new("cmd")
                .args(["/C", command])
                .stdin(Stdio::null())
                .output()
        } else {
            Command::new("sh")
                .args(["-c", command])
                .stdin(Stdio::null())
                .output()
        }
        .map_err(|e| e.to_string())?;
        let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        if !err.is_empty() {
            if !s.is_empty() && !s.ends_with('\n') {
                s.push('\n');
            }
            s.push_str(&err);
        }
        if out.status.success() {
            Ok(s)
        } else {
            Err(if err.trim().is_empty() {
                format!("command failed: {command}")
            } else {
                err.trim().to_string()
            })
        }
    }

    fn run_logs(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new(&self.bin)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| spawn_error(&self.bin, e))?;
        let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        if !err.is_empty() {
            if !s.is_empty() && !s.ends_with('\n') {
                s.push('\n');
            }
            s.push_str(&err);
        }
        if out.status.success() || !s.is_empty() {
            Ok(s)
        } else {
            Err(err.trim().to_string())
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub ports: String,
    pub created_at: String,
    pub service_name: String,
    pub project_name: String,
    pub container_number: String,
    pub one_off: bool,
    pub labels: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct Image {
    pub id: String,
    pub repository: String,
    pub tag: String,
    pub digest: String,
    pub size: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub scope: String,
    pub mountpoint: String,
}

#[derive(Clone, Debug, Default)]
pub struct Network {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    pub internal: String,
}

#[derive(Clone, Debug, Default)]
pub struct Service {
    pub name: String,
    pub id: String,
    pub project_name: String,
    pub container_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub containers: Vec<Container>,
    pub services: Vec<Service>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub project_name: String,
}

/// Parse `k=v,k2=v2` (docker CLI's flattened map format).
pub fn parse_kv_list(s: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for pair in s.split(',') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            out.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    out
}

fn labels_of(v: &serde_json::Value, key: &str) -> BTreeMap<String, String> {
    match v.get(key) {
        Some(serde_json::Value::String(s)) => parse_kv_list(s),
        Some(serde_json::Value::Object(m)) => m
            .iter()
            .map(|(k, val)| (k.clone(), val.as_str().unwrap_or("").to_string()))
            .collect(),
        _ => BTreeMap::new(),
    }
}

fn s_of(v: &serde_json::Value, key: &str) -> String {
    match v.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// Parse `docker ps -a --no-trunc --format '{{json .}}'` output.
pub fn parse_containers(output: &str) -> Vec<Container> {
    let mut out = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let labels = labels_of(&v, "Labels");
        let names = s_of(&v, "Names");
        let name = match labels.get("name").filter(|n| !n.is_empty()) {
            Some(n) => n.clone(),
            None => names
                .split(',')
                .next()
                .map(|n| n.trim_start_matches('/').to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| s_of(&v, "ID")),
        };
        out.push(Container {
            id: s_of(&v, "ID"),
            name,
            image: s_of(&v, "Image"),
            state: s_of(&v, "State"),
            status: s_of(&v, "Status"),
            ports: s_of(&v, "Ports"),
            created_at: s_of(&v, "CreatedAt"),
            service_name: labels
                .get("com.docker.compose.service")
                .cloned()
                .unwrap_or_default(),
            project_name: labels
                .get("com.docker.compose.project")
                .cloned()
                .unwrap_or_default(),
            container_number: labels
                .get("com.docker.compose.container")
                .cloned()
                .unwrap_or_default(),
            one_off: labels.get("com.docker.compose.oneoff").map(String::as_str) == Some("True"),
            labels,
        });
    }
    out
}

/// Parse `docker images --no-trunc --format '{{json .}}'` output.
pub fn parse_images(output: &str) -> Vec<Image> {
    let mut out = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        out.push(Image {
            id: s_of(&v, "ID"),
            repository: s_of(&v, "Repository"),
            tag: s_of(&v, "Tag"),
            digest: s_of(&v, "Digest"),
            size: s_of(&v, "Size"),
            created_at: s_of(&v, "CreatedAt"),
        });
    }
    out
}

/// Parse `docker volume ls --format '{{json .}}'` output.
pub fn parse_volumes(output: &str) -> Vec<Volume> {
    let mut out = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        out.push(Volume {
            name: s_of(&v, "Name"),
            driver: s_of(&v, "Driver"),
            scope: s_of(&v, "Scope"),
            mountpoint: s_of(&v, "Mountpoint"),
        });
    }
    out
}

/// Parse `docker network ls --format '{{json .}}'` output.
pub fn parse_networks(output: &str) -> Vec<Network> {
    let mut out = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        out.push(Network {
            id: s_of(&v, "ID"),
            name: s_of(&v, "Name"),
            driver: s_of(&v, "Driver"),
            scope: s_of(&v, "Scope"),
            internal: s_of(&v, "Internal"),
        });
    }
    out
}

/// `docker compose config --services` output (one service name per line).
pub fn parse_services(output: &str, project_name: &str) -> Vec<Service> {
    output
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|name| Service {
            name: name.to_string(),
            id: format!("{project_name}-{name}"),
            project_name: project_name.to_string(),
            container_id: None,
        })
        .collect()
}

/// Project name from `docker compose config` (`name: <project>`) when present.
pub fn parse_project_name(config_output: &str) -> Option<String> {
    for line in config_output.lines() {
        if let Some(rest) = line.strip_prefix("name:") {
            let name = rest.trim().trim_matches('"').trim_matches('\'');
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

pub fn command_context(
    cfg: &Config,
    container: Option<&Container>,
    service: Option<&Service>,
) -> Ctx {
    let mut ctx = Ctx::obj().with(
        "DockerCompose",
        Ctx::Str(cfg.command_template("dockerCompose")),
    );
    if let Some(s) = service {
        ctx = ctx.with(
            "Service",
            Ctx::obj()
                .with("Name", Ctx::Str(s.name.clone()))
                .with("ID", Ctx::Str(s.id.clone()))
                .with("ProjectName", Ctx::Str(s.project_name.clone())),
        );
    }
    if let Some(c) = container {
        ctx = ctx.with(
            "Container",
            Ctx::obj()
                .with("ID", Ctx::Str(c.id.clone()))
                .with("Name", Ctx::Str(c.name.clone()))
                .with("ServiceName", Ctx::Str(c.service_name.clone()))
                .with("ProjectName", Ctx::Str(c.project_name.clone()))
                .with("ContainerNumber", Ctx::Str(c.container_number.clone()))
                .with("OneOff", Ctx::Bool(c.one_off))
                .with("State", Ctx::Str(c.state.clone()))
                .with("Image", Ctx::Str(c.image.clone())),
        );
    }
    ctx
}

/// Render a commandTemplates entry for the given context and split it into argv.
pub fn render_template_command(
    cfg: &Config,
    key: &str,
    container: Option<&Container>,
    service: Option<&Service>,
) -> Result<Vec<String>, String> {
    let template = cfg.command_template(key);
    let rendered = tmpl::render(&template, &command_context(cfg, container, service))?;
    tmpl::split_command(&rendered)
}

/// Collect containers, compose services, images, volumes and networks through the CLI.
pub fn refresh(
    runner: &dyn Runner,
    cfg: &Config,
    project_dir: &Path,
    project_override: Option<&str>,
) -> Result<Snapshot, String> {
    let containers_out = runner.run(&["ps", "-a", "--no-trunc", "--format", "{{json .}}"])?;
    let mut containers = parse_containers(&containers_out);

    let images = runner
        .run(&["images", "--no-trunc", "--format", "{{json .}}"])
        .map(|o| parse_images(&o))
        .unwrap_or_default();
    let volumes = runner
        .run(&["volume", "ls", "--format", "{{json .}}"])
        .map(|o| parse_volumes(&o))
        .unwrap_or_default();
    let networks = runner
        .run(&["network", "ls", "--format", "{{json .}}"])
        .map(|o| parse_networks(&o))
        .unwrap_or_default();

    // Compose project detection through the configured check command.
    let mut services: Vec<Service> = Vec::new();
    let mut project_name = String::new();
    if let Ok(check_args) = render_template_command(cfg, "checkDockerComposeConfig", None, None) {
        let args: Vec<&str> = check_args.iter().map(String::as_str).collect();
        if !args.is_empty() && runner.run(&args).is_ok() {
            project_name = project_override.map(|s| s.to_string()).unwrap_or_default();
            if project_name.is_empty() {
                if let Ok(cfg_args) =
                    render_template_command(cfg, "dockerComposeConfig", None, None)
                {
                    let refs: Vec<&str> = cfg_args.iter().map(String::as_str).collect();
                    if let Ok(out) = runner.run(&refs) {
                        project_name = parse_project_name(&out).unwrap_or_default();
                    }
                }
            }
            if project_name.is_empty() {
                project_name = project_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
            }
            if let Ok(s_args) = render_template_command(cfg, "dockerComposeConfig", None, None) {
                let _ = s_args; // keep template use symmetrical; services come from the same CLI
            }
            let svc_args: Vec<String> = {
                let mut v =
                    tmpl::split_command(&cfg.command_template("dockerCompose")).unwrap_or_default();
                v.push("config".into());
                v.push("--services".into());
                v
            };
            let refs: Vec<&str> = svc_args.iter().map(String::as_str).collect();
            if let Ok(out) = runner.run(&refs) {
                services = parse_services(&out, &project_name);
            }
        }
    }
    for s in services.iter_mut() {
        s.container_id = containers
            .iter()
            .find(|c| c.service_name == s.name)
            .map(|c| c.id.clone());
    }
    let _ = &mut containers;

    Ok(Snapshot {
        containers,
        services,
        images,
        volumes,
        networks,
        project_name,
    })
}
