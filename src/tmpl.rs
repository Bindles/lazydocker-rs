//! Minimal Go text/template renderer for the `{{ .Field.Path }}` forms used by
//! lazydocker's command templates.

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Ctx {
    Str(String),
    Bool(bool),
    Obj(BTreeMap<String, Ctx>),
}

impl Ctx {
    pub fn obj() -> Ctx {
        Ctx::Obj(BTreeMap::new())
    }
    pub fn with(mut self, key: &str, value: Ctx) -> Ctx {
        if let Ctx::Obj(m) = &mut self {
            m.insert(key.to_string(), value);
        }
        self
    }
    pub fn get(&self, key: &str) -> Option<Ctx> {
        match self {
            Ctx::Obj(m) => m.get(key).cloned(),
            _ => None,
        }
    }
    pub fn display(&self) -> String {
        match self {
            Ctx::Str(s) => s.clone(),
            Ctx::Bool(b) => {
                if *b {
                    "true".into()
                } else {
                    "false".into()
                }
            }
            Ctx::Obj(_) => "{...}".into(),
        }
    }
}

/// Render a Go template string. Supports `{{ .A.B }}`, `{{- ... -}}` trim markers
/// and literal text. Unsupported actions (pipelines, if, range, functions) return
/// an error instead of guessing.
pub fn render(template: &str, ctx: &Ctx) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = template;
    loop {
        let Some(start) = rest.find("{{") else {
            out.push_str(rest);
            break;
        };
        let mut before = &rest[..start];
        let mut inner_start = start + 2;
        let trim_left =
            rest[inner_start..].starts_with('-') && !rest[inner_start..].starts_with("-}}");
        if trim_left {
            before = before.trim_end();
            inner_start += 1;
        }
        out.push_str(before);
        let Some(end_rel) = rest[inner_start..].find("}}") else {
            return Err("template: unclosed action".into());
        };
        let mut expr = &rest[inner_start..inner_start + end_rel];
        let trim_right = expr.ends_with('-');
        if trim_right {
            expr = &expr[..expr.len() - 1];
        }
        expr = expr.trim();
        if expr.is_empty() {
            return Err("template: missing value for command".into());
        }
        if !expr.starts_with('.') {
            return Err(format!(
                "template: unsupported action {{{{{expr}}}}} (only field access is supported)"
            ));
        }
        let mut cur = ctx.clone();
        for field in expr[1..].split('.') {
            if field.is_empty() {
                return Err(format!("template: bad field path {expr}"));
            }
            match cur.get(field) {
                Some(next) => cur = next,
                None => {
                    return Err(format!(
                        "template: can't evaluate field {field} in expression {expr}"
                    ))
                }
            }
        }
        if matches!(cur, Ctx::Obj(_)) {
            return Err(format!("template: can't print object {expr}"));
        }
        out.push_str(&cur.display());
        rest = &rest[inner_start + end_rel + 2..];
        if trim_right {
            rest = rest.trim_start();
        }
    }
    Ok(out)
}

/// Split a command line into words, honouring single and double quotes
/// (Go `shellwords`-like, used when `shell` is false).
pub fn split_command(cmd: &str) -> Result<Vec<String>, String> {
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => cur.push(ch),
                        None => return Err("unclosed single quote".into()),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(n @ ('"' | '\\' | '$' | '`')) => cur.push(n),
                            Some(n) => {
                                cur.push('\\');
                                cur.push(n);
                            }
                            None => return Err("unclosed double quote".into()),
                        },
                        Some(ch) => cur.push(ch),
                        None => return Err("unclosed double quote".into()),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx::obj()
            .with("DockerCompose", Ctx::Str("docker compose".into()))
            .with(
                "Service",
                Ctx::obj()
                    .with("Name", Ctx::Str("web".into()))
                    .with("ID", Ctx::Str("proj-web".into())),
            )
            .with(
                "Container",
                Ctx::obj()
                    .with("ID", Ctx::Str("abc123".into()))
                    .with("Name", Ctx::Str("my-app".into())),
            )
    }

    #[test]
    fn renders_default_templates() {
        let c = ctx();
        assert_eq!(
            render("{{ .DockerCompose }} restart {{ .Service.Name }}", &c).unwrap(),
            "docker compose restart web"
        );
        assert_eq!(
            render("{{ .DockerCompose }} up -d {{ .Service.Name }}", &c).unwrap(),
            "docker compose up -d web"
        );
        assert_eq!(render("docker ps -a", &c).unwrap(), "docker ps -a");
        assert_eq!(
            render("{{ .Container.ID }} / {{ .Container.Name }}", &c).unwrap(),
            "abc123 / my-app"
        );
        assert_eq!(
            render("  {{- .DockerCompose -}}  x", &c).unwrap(),
            "docker composex"
        );
    }

    #[test]
    fn unknown_field_is_an_error() {
        let c = ctx();
        let e = render("{{ .DockerCompose }} x {{ .Service.Nope }}", &c).unwrap_err();
        assert!(e.contains("can't evaluate field Nope"), "{e}");
        let bare = Ctx::obj().with("DockerCompose", Ctx::Str("docker compose".into()));
        assert!(render("{{ .Service.Name }}", &bare).is_err());
        assert!(render("{{ len .DockerCompose }}", &c).is_err());
    }

    #[test]
    fn splits_quotes_like_shellwords() {
        assert_eq!(
            split_command("docker compose exec web sh -c 'echo hi there'").unwrap(),
            vec![
                "docker",
                "compose",
                "exec",
                "web",
                "sh",
                "-c",
                "echo hi there"
            ]
        );
        assert_eq!(
            split_command("cmd /c \"start \"\" {{filename}}\"").unwrap(),
            vec!["cmd", "/c", "start  {{filename}}"]
        );
        assert!(split_command("echo 'oops").is_err());
    }
}
