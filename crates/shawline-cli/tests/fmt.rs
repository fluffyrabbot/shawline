//! `shawline fmt --relayout`, run as a reader runs it: what it prints, how
//! it exits, and what `--write` leaves in the file.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shawline_doc::Doc;

fn corpus(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus").join(name);
    std::fs::read_to_string(path).expect("a corpus sheet")
}

/// A copy of `text` in a file of its own, under the system's temp folder.
fn sheet(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("shawline-fmt-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    let path = dir.join(format!("{name}.shaw"));
    std::fs::write(&path, text).expect("a temp sheet");
    path
}

fn shawline(args: &[&str], path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_shawline")).args(args).arg(path).output().expect("shawline runs")
}

/// A sheet past the layout's limits: one more inline node in a definition
/// than it may hold.
fn too_large() -> String {
    let mut row = String::from("│ 0 ");
    for i in 0..shawline_layout::MAX_SCOPE_NODES {
        row.push_str(if i % 2 == 0 { "──▶ 𐑖 " } else { "──▶ 𐑠 " });
    }
    row.push_str("──");
    let border = row.chars().count();
    format!(
        "╭─ ·𐑥𐑱𐑯 {}╮\n│{}│\n{row}▶ 𐑬\n│{}│\n╰{}╯\n",
        "─".repeat(border - 8),
        " ".repeat(border - 1),
        " ".repeat(border - 1),
        "─".repeat(border - 1),
    )
}

#[test]
fn relayout_writes_the_layout_once() {
    let text = corpus("03-double-ascii.shaw");
    let want = shawline_layout::relayout(&Doc::new(text.as_str())).expect("laid out");
    let path = sheet("write", &text);
    let out = shawline(&["fmt", "--relayout", "--write"], &path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stdout.is_empty());
    assert_eq!(std::fs::read_to_string(&path).expect("the sheet"), want);
    let again = shawline(&["fmt", "--relayout", "--write"], &path);
    assert!(again.status.success());
    assert_eq!(std::fs::read_to_string(&path).expect("the sheet"), want, "a second run changes nothing");
    let printed = shawline(&["fmt", "--relayout"], &path);
    assert_eq!(String::from_utf8_lossy(&printed.stdout), want);
}

#[test]
fn a_refused_relayout_exits_1_and_leaves_the_file() {
    for (name, text) in [("dangling", corpus("97-dangling.shaw")), ("large", too_large())] {
        let path = sheet(name, &text);
        let out = shawline(&["fmt", "--relayout", "--write"], &path);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        assert!(out.stdout.is_empty(), "{name}");
        assert!(!out.stderr.is_empty(), "{name}: says why");
        assert_eq!(std::fs::read_to_string(&path).expect("the sheet"), text, "{name}: the file is unchanged");
    }
}

#[test]
fn a_warning_doesnt_stop_relayout() {
    let path = sheet("warning", &corpus("82-no-arm.shaw"));
    let out = shawline(&["fmt", "--relayout"], &path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!out.stdout.is_empty());
}

#[test]
fn fix_and_relayout_dont_combine() {
    let path = sheet("both", &corpus("03-double.shaw"));
    let out = shawline(&["fmt", "--fix", "--relayout"], &path);
    assert_eq!(out.status.code(), Some(2));
}
