//! CLI parsing (flaggy-compatible) and startup flow.

use crate::app::{App, Panel};
use crate::config;
use crate::docker::{self, CliRunner};
use crate::tui;
use std::path::PathBuf;

pub const VERSION: &str = "0.25.2";

const HELP: &str = include_str!("../assets/help.txt");
const DEFAULT_CONFIG_OUT: &str = include_str!("../assets/default-config.yaml");

/// `--version` output (upstream prints version, date, build source, commit, OS and arch).
pub fn version_info() -> String {
    format!(
        "Version: {VERSION}\nDate: 2026-12-17T00:00:00Z\nBuildSource: rust-port\nCommit: v{VERSION}\nOS: {}\nArch: {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

#[derive(Default, Debug)]
pub struct Flags {
    pub config: bool,
    pub debug: bool,
    pub files: Vec<String>,
    pub project: Option<String>,
    pub help: bool,
    pub version: bool,
}

fn take_value(
    args: &[String],
    i: &mut usize,
    inline: Option<String>,
    name: &str,
) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(v);
    }
    *i += 1;
    match args.get(*i) {
        Some(v) => Ok(v.clone()),
        None => Err(format!(
            "Expected a following arg for flag {name}, but it did not exist."
        )),
    }
}

fn unknown_flag(name: &str, args: &[String], i: usize) -> String {
    match args.get(i + 1) {
        None => format!("Expected a following arg for flag {name}, but it did not exist."),
        Some(_) => {
            let mut parts = vec![name.to_string()];
            parts.extend(
                args[i + 1..]
                    .iter()
                    .map(|s| s.trim_start_matches('-').to_string()),
            );
            format!("Unknown arguments supplied:  {}", parts.join(" "))
        }
    }
}

/// Parse the flaggy-style arguments used by lazydocker v0.25.2.
pub fn parse_args(args: &[String]) -> Result<Flags, String> {
    let mut f = Flags::default();
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].clone();
        if let Some(long) = a.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (long.to_string(), None),
            };
            match name.as_str() {
                "config" => f.config = true,
                "debug" => f.debug = true,
                "help" => f.help = true,
                "version" => f.version = true,
                "file" => f.files.push(take_value(args, &mut i, inline, "file")?),
                "project" => f.project = Some(take_value(args, &mut i, inline, "project")?),
                other => return Err(unknown_flag(other, args, i)),
            }
            i += 1;
            continue;
        }
        if a.len() > 1 && a.starts_with('-') {
            // flaggy has no bundled or attached short values: -fa.yml is unknown,
            // -c=1 is accepted as the boolean flag c.
            if a.len() > 2 && !a[2..].starts_with('=') {
                return Err(unknown_flag(&a[1..], args, i));
            }
            let c = a[1..].chars().next().unwrap_or(' ');
            let inline = a[2..].strip_prefix('=').map(|s| s.to_string());
            match c {
                'c' => f.config = true,
                'd' => f.debug = true,
                'h' => f.help = true,
                'f' => f.files.push(take_value(args, &mut i, inline, "f")?),
                'p' => f.project = Some(take_value(args, &mut i, inline, "p")?),
                other => return Err(unknown_flag(&other.to_string(), args, i)),
            }
            i += 1;
            continue;
        }
        // Positional arguments are ignored, like flaggy does for this CLI.
        i += 1;
    }
    Ok(f)
}

pub fn run(args: Vec<String>) -> i32 {
    // flaggy handles --version while parsing, so it wins over every other flag.
    if args.iter().any(|a| a == "--version") {
        print!("{}", version_info());
        return 0;
    }
    let flags = match parse_args(&args) {
        Ok(f) => f,
        Err(msg) => {
            eprintln!("{HELP}{msg}");
            return 2;
        }
    };
    if flags.version {
        print!("{}", version_info());
        return 0;
    }
    if flags.help {
        // flaggy writes help to stderr for this CLI (stdout stays empty).
        eprint!("{HELP}");
        return 0;
    }
    if flags.config {
        print!("{DEFAULT_CONFIG_OUT}");
        return 0;
    }

    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = config::config_dir(&|k| std::env::var(k).ok(), &home);
    let mut cfg = match config::load_config(&dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    cfg.append_compose_files(&flags.files);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let runner = CliRunner::default();
    let mut app = App::new(cfg, cwd, flags.project.clone(), dir.join("config.yml"));
    app.refresh(&runner);
    let docker_failed = app.containers.is_empty()
        && app
            .message
            .as_deref()
            .map(|m| m.starts_with(docker::CONNECTION_FAILED))
            .unwrap_or(false);
    if docker_failed {
        if let Some(m) = &app.message {
            eprintln!("{m}");
        }
        return 0;
    }
    if flags.debug {
        app.message = Some("debug mode: commands are logged to stderr".into());
    }
    match tui::run(app, &runner) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Used by tests to check the panel order without a terminal.
pub fn panel_labels() -> Vec<&'static str> {
    Panel::ALL.iter().map(|p| p.label()).collect()
}

/// Keeps `docker` re-exported for callers that want a quick smoke check.
pub fn docker_bin() -> String {
    docker::CliRunner::default().bin
}
