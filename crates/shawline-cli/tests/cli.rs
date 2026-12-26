//! CLI ergonomics tests: `--version`, `--help`, `G003` Latin runs, and `C005`.

use std::path::Path;
use std::process::{Command, Output};

fn corpus_path(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus").join(name)
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_shawline"))
        .args(args)
        .output()
        .expect("shawline runs")
}

#[test]
fn version_flag_prints_package_version() {
    let want = format!("shawline {}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V"] {
        let out = run_cli(&[flag]);
        assert!(out.status.success(), "{flag}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), want);
        assert!(out.stderr.is_empty());
    }
}

#[test]
fn help_lists_dumps_apart_and_gives_an_example() {
    let out = run_cli(&["--help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    let commands = text.find("commands:").expect("commands section");
    let dumps = text.find("dumps:").expect("dumps section");
    let flags = text.find("flags:").expect("flags section");
    let example = text.find("example:").expect("example section");
    assert!(commands < dumps && dumps < flags && flags < example);
    let dump_section = &text[dumps..flags];
    for name in ["diagram", "ast", "asm"] {
        assert!(dump_section.contains(name), "missing dump {name}");
    }
    assert!(text[flags..example].contains("--version"));
    assert!(text[example..].contains("shawline run corpus/03-double.shaw"));
}

#[test]
fn g003_reports_one_error_per_latin_run_with_transliteration_hint() {
    let path = corpus_path("90-latin.shaw");
    let out = run_cli(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let g003_lines: Vec<_> = stderr.lines().filter(|l| l.contains("G003")).collect();
    assert_eq!(g003_lines.len(), 1, "{stderr}");
    assert!(g003_lines[0].contains("\"hello\""), "{stderr}");
    assert!(g003_lines[0].contains("transliteration"), "{stderr}");
}

#[test]
fn c005_explains_run_starts_at_main() {
    let path = corpus_path("98-no-main.shaw");
    let out = run_cli(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("C005") && stderr.contains("a run starts at a definition named ·𐑥𐑱𐑯 (mayn)"),
        "{stderr}"
    );
}
