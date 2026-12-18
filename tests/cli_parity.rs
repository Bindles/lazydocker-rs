//! CLI parity tests: stdout, stderr and exit codes against goldens captured from
//! the lazydocker v0.25.2 oracle. Set ORACLE_BIN to also compare live.

use std::path::PathBuf;
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_lazydocker")
}

fn run(args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("spawn lazydocker")
}

fn golden(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

#[test]
fn help_goes_to_stderr() {
    let help = golden("help.stdout");
    for args in [&["--help"][..], &["-h"][..], &["--file", "a.yml", "-h"][..]] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?} stdout must be empty");
        assert_eq!(out.stderr, help, "{args:?}");
    }
    assert_eq!(golden("help-h.stdout"), help);
}

#[test]
fn config_flag_prints_default_config() {
    let mut cfg_text = String::from_utf8(golden("config.stdout")).unwrap();
    let (open_file, open_link) = lazydocker_rs::config::platform_open_commands();
    cfg_text = cfg_text.replace(
        "openCommand: cmd /c \"start \"\" {{filename}}\"",
        &format!("openCommand: {open_file}"),
    );
    cfg_text = cfg_text.replace(
        "openLinkCommand: cmd /c \"start \"\" {{link}}\"",
        &format!("openLinkCommand: {open_link}"),
    );
    let cfg = cfg_text.into_bytes();
    for args in [
        &["-c"][..],
        &["--config"][..],
        &["-d", "-c"][..],
        &["-f", "a.yml", "-c"][..],
        &["-p", "proj", "-c"][..],
        &["--file=a.yml", "--project=p", "-c"][..],
        &["-c=1"][..],
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(out.stdout, cfg, "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn unknown_and_incomplete_flags_exit_2_with_help() {
    let help = golden("help.stdout");
    let cases: &[(&[&str], &str)] = &[
        (
            &["--badflag"],
            "Expected a following arg for flag badflag, but it did not exist.\n",
        ),
        (
            &["-f"],
            "Expected a following arg for flag f, but it did not exist.\n",
        ),
        (
            &["-p"],
            "Expected a following arg for flag p, but it did not exist.\n",
        ),
        (
            &["-z"],
            "Expected a following arg for flag z, but it did not exist.\n",
        ),
        (&["--nope", "x"], "Unknown arguments supplied:  nope x\n"),
        (&["-z", "foo"], "Unknown arguments supplied:  z foo\n"),
        (
            &["-fa.yml", "-c"],
            "Unknown arguments supplied:  fa.yml c\n",
        ),
    ];
    for (args, msg) in cases {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let mut want = help.clone();
        want.extend_from_slice(msg.as_bytes());
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&want),
            "{args:?}"
        );
    }
}

#[test]
fn version_is_six_lines_and_wins_over_other_flags() {
    for args in [
        &["--version"][..],
        &["--version", "-c"][..],
        &["-h", "--version"][..],
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let s = String::from_utf8_lossy(&out.stdout).to_string();
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines.len(), 6, "{s}");
        assert_eq!(lines[0], "Version: 0.25.2");
        assert!(lines[1].starts_with("Date: "));
        assert_eq!(lines[2], "BuildSource: rust-port");
        assert_eq!(lines[3], "Commit: v0.25.2");
        assert!(lines[4].starts_with("OS: "));
        assert!(lines[5].starts_with("Arch: "));
        assert!(out.stderr.is_empty());
    }
    // The oracle file records the upstream shape this output follows.
    let oracle = String::from_utf8_lossy(&golden("version-oracle.txt")).to_string();
    let keys: Vec<&str> = oracle.lines().filter_map(|l| l.split(':').next()).collect();
    assert_eq!(
        keys,
        vec!["Version", "Date", "BuildSource", "Commit", "OS", "Arch"]
    );
}

#[test]
fn oracle_matrix_when_available() {
    let Ok(oracle) = std::env::var("ORACLE_BIN") else {
        eprintln!("ORACLE_BIN not set; skipping live oracle matrix");
        return;
    };
    let matrix: &[&[&str]] = &[
        &["--help"],
        &["-h"],
        &["-c"],
        &["--config"],
        &["-d", "-c"],
        &["--badflag"],
        &["-f"],
        &["-p"],
        &["-z"],
        &["--nope", "x"],
        &["-z", "foo"],
        &["-f", "a.yml", "-c"],
        &["-fa.yml", "-c"],
        &["-p", "proj", "-c"],
        &["--file=a.yml", "--project=p", "-c"],
        &["-c=1"],
        &["-f", "a.yml", "-f", "b.yml", "-c"],
        &["--file", "a.yml", "-h"],
    ];
    let mut mismatches = 0;
    for args in matrix {
        let want = Command::new(&oracle)
            .args(*args)
            .output()
            .expect("spawn oracle");
        let got = run(args);
        let same = want.status.code() == got.status.code()
            && want.stdout == got.stdout
            && want.stderr == got.stderr;
        if !same {
            mismatches += 1;
            eprintln!("MISMATCH {args:?}");
            eprintln!("  oracle: {:?}", want.status.code());
            eprintln!("  rust:   {:?}", got.status.code());
            eprintln!("  oracle stdout: {}", String::from_utf8_lossy(&want.stdout));
            eprintln!("  rust   stdout: {}", String::from_utf8_lossy(&got.stdout));
            eprintln!("  oracle stderr: {}", String::from_utf8_lossy(&want.stderr));
            eprintln!("  rust   stderr: {}", String::from_utf8_lossy(&got.stderr));
        }
    }
    assert_eq!(mismatches, 0, "oracle matrix mismatches: {mismatches}");
    eprintln!("oracle matrix: {} cases, 0 mismatches", matrix.len());
}
