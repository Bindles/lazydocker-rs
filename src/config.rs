//! Config defaults, YAML merge and config directory discovery (`pkg/config/app_config.go`).

use serde_yaml::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_CONFIG_YAML: &str = include_str!("../assets/default-config.yaml");

/// Upstream's platform defaults from `pkg/config/config_*.go`.
pub fn platform_open_commands() -> (&'static str, &'static str) {
    if cfg!(windows) {
        (
            r#"cmd /c "start "" {{filename}}""#,
            r#"cmd /c "start "" {{link}}""#,
        )
    } else if cfg!(target_os = "linux") {
        (
            r#"sh -c "xdg-open {{filename}} >/dev/null""#,
            r#"sh -c "xdg-open {{link}} >/dev/null""#,
        )
    } else {
        ("open {{filename}}", "open {{link}}")
    }
}

#[derive(Clone, Debug)]
pub struct CustomCommand {
    pub name: String,
    pub attach: bool,
    pub shell: bool,
    pub command: String,
    pub service_names: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub raw: Value,
}

impl Default for Config {
    fn default() -> Self {
        Self::default_config()
    }
}

fn merge_value(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Mapping(b), Value::Mapping(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) => merge_value(existing, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (slot, o) => *slot = o,
    }
}

impl Config {
    /// The same YAML that `lazydocker --config` prints.
    pub fn default_config() -> Self {
        let mut raw: Value = serde_yaml::from_str(DEFAULT_CONFIG_YAML).unwrap_or(Value::Null);
        let (open_file, open_link) = platform_open_commands();
        if let Some(os_map) = raw
            .as_mapping_mut()
            .and_then(|m| m.get_mut(Value::String("oS".into())))
            .and_then(Value::as_mapping_mut)
        {
            os_map.insert(
                Value::String("openCommand".into()),
                Value::String(open_file.into()),
            );
            os_map.insert(
                Value::String("openLinkCommand".into()),
                Value::String(open_link.into()),
            );
        }
        Self { raw }
    }

    /// Deep merge a user config onto the defaults: mappings merge key by key,
    /// everything else (scalars, lists, null) replaces the default value.
    pub fn merge_yaml(&mut self, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let overlay: Value = serde_yaml::from_str(text).map_err(|e| e.to_string())?;
        if overlay.is_null() {
            return Ok(());
        }
        if !overlay.is_mapping() {
            return Err("config root must be a YAML mapping".into());
        }
        merge_value(&mut self.raw, overlay);
        Ok(())
    }

    pub fn get(&self, path: &[&str]) -> Option<&Value> {
        let mut cur = &self.raw;
        for key in path {
            cur = cur.as_mapping()?.get(Value::String((*key).to_string()))?;
        }
        Some(cur)
    }

    pub fn string(&self, path: &[&str]) -> Option<String> {
        match self.get(path)? {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            Value::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    }

    pub fn bool_or(&self, path: &[&str], default: bool) -> bool {
        match self.get(path) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => matches!(s.as_str(), "true" | "True" | "TRUE" | "1"),
            _ => default,
        }
    }

    pub fn f64_or(&self, path: &[&str], default: f64) -> f64 {
        match self.get(path) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
            Some(Value::String(s)) => s.parse().unwrap_or(default),
            _ => default,
        }
    }

    pub fn u64_or(&self, path: &[&str], default: u64) -> u64 {
        match self.get(path) {
            Some(Value::Number(n)) => n.as_u64().unwrap_or(default),
            Some(Value::String(s)) => s.parse().unwrap_or(default),
            _ => default,
        }
    }

    pub fn command_template(&self, key: &str) -> String {
        self.string(&["commandTemplates", key]).unwrap_or_default()
    }

    /// customCommands.<panel> (containers, services, images, volumes, networks).
    pub fn custom_commands(&self, panel: &str) -> Vec<CustomCommand> {
        let mut out = Vec::new();
        let Some(seq) = self
            .get(&["customCommands", panel])
            .and_then(|v| v.as_sequence())
        else {
            return out;
        };
        for item in seq {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let attach = item
                .get("attach")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let shell = item.get("shell").and_then(|v| v.as_bool()).unwrap_or(false);
            let command = item
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let service_names = item
                .get("serviceNames")
                .and_then(|v| v.as_sequence())
                .map(|s| {
                    s.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            out.push(CustomCommand {
                name,
                attach,
                shell,
                command,
                service_names,
            });
        }
        out
    }

    pub fn logs_since(&self) -> String {
        self.string(&["logs", "since"])
            .unwrap_or_else(|| "60m".into())
    }

    pub fn image_name_prefixes(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        if let Some(m) = self
            .get(&["replacements", "imageNamePrefixes"])
            .and_then(|v| v.as_mapping())
        {
            for (k, v) in m {
                if let (Some(ks), Some(vs)) = (k.as_str(), v.as_str()) {
                    out.insert(ks.to_string(), vs.to_string());
                }
            }
        }
        out
    }

    /// `-f/--file` values are appended to dockerCompose as " -f a -f b".
    pub fn append_compose_files(&mut self, files: &[String]) {
        if files.is_empty() {
            return;
        }
        let mut dc = self.command_template("dockerCompose");
        for f in files {
            dc.push_str(" -f ");
            dc.push_str(f);
        }
        if let Some(m) = self.raw.as_mapping_mut() {
            let key = Value::String("commandTemplates".into());
            match m.get_mut(&key) {
                Some(Value::Mapping(t)) => {
                    t.insert(Value::String("dockerCompose".into()), Value::String(dc));
                }
                _ => {
                    let mut t = serde_yaml::Mapping::new();
                    t.insert(Value::String("dockerCompose".into()), Value::String(dc));
                    m.insert(key, Value::Mapping(t));
                }
            }
        }
    }
}

/// CONFIG_DIR, then XDG config home (`$XDG_CONFIG_HOME`; `%APPDATA%`/`%LOCALAPPDATA%`
/// on Windows; `~/.config` elsewhere), using `jesseduffield/lazydocker` if that legacy
/// directory exists, otherwise `lazydocker`.
pub fn config_dir(env: &dyn Fn(&str) -> Option<String>, home: &Path) -> PathBuf {
    if let Some(d) = env("CONFIG_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let base = if let Some(x) = env("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
        PathBuf::from(x)
    } else if cfg!(windows) {
        env("APPDATA")
            .or_else(|| env("LOCALAPPDATA"))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    } else {
        home.join(".config")
    };
    let legacy = base.join("jesseduffield").join("lazydocker");
    if legacy.is_dir() {
        legacy
    } else {
        base.join("lazydocker")
    }
}

/// Create the config directory, create an empty config.yml when absent, merge it
/// onto the defaults (upstream `NewAppConfig`).
pub fn load_config(dir: &Path) -> Result<Config, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join("config.yml");
    if !file.exists() {
        fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&file)
            .map_err(|e| e.to_string())?;
    }
    let mut cfg = Config::default_config();
    let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    cfg.merge_yaml(&text)?;
    Ok(cfg)
}
