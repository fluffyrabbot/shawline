//! The layout's own checks on a few corpus sheets. The sweeps over the
//! whole corpus and over generated sheets are in `tests/`.

use shawline_doc::Doc;
use shawline_grid::Pos;
use shawline_vm::bytecode::Value;

use crate::{RefusalKind, inline, relayout};

fn corpus(name: &str) -> String {
    let path = format!("{}/../../corpus/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("a corpus sheet")
}

fn outputs(text: &str) -> Vec<Value> {
    Doc::new(text).run().expect("a valid sheet").expect("a run that ends")
}

#[test]
fn relayout_keeps_the_run_and_is_canonical() {
    let before = corpus("03-double.shaw");
    let after = relayout(&Doc::new(before.as_str())).expect("laid out");
    assert_eq!(Doc::new(after.as_str()).formatted(), Some(after.as_str()));
    assert_eq!(outputs(&after), outputs(&before));
    assert!(after.starts_with("※ 𐑛𐑳𐑚𐑩𐑤\n\n╭─ ·𐑛𐑳𐑚𐑩𐑤 "), "the comment stays above its definition:\n{after}");
}

#[test]
fn relayout_is_idempotent() {
    for name in ["03-double.shaw", "04-abs.shaw", "11-even-odd.shaw", "12-guards.shaw"] {
        let once = relayout(&Doc::new(corpus(name))).expect("laid out");
        let twice = relayout(&Doc::new(once.as_str())).expect("laid out again");
        assert_eq!(once, twice, "{name}");
    }
}

#[test]
fn a_sheet_with_errors_is_refused() {
    let refusal = relayout(&Doc::new(corpus("97-dangling.shaw"))).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::Invalid);
}

#[test]
fn inline_replaces_a_call_with_its_body() {
    let before = corpus("03-double.shaw");
    // The corner of ·𐑥𐑱𐑯's 𐑛𐑳𐑚𐑩𐑤 box.
    let after = inline(&Doc::new(before.as_str()), Pos::new(13, 8)).expect("inlined");
    let doc = Doc::new(after.as_str());
    assert!(!doc.has_errors(), "{after}");
    assert_eq!(doc.definition_names(), ["𐑥𐑱𐑯"], "nothing calls ·𐑛𐑳𐑚𐑩𐑤 any more:\n{after}");
    assert_eq!(outputs(&after), outputs(&before));
    assert_eq!(doc.formatted(), Some(after.as_str()));
}

#[test]
fn inline_refuses_a_primitive() {
    // 𐑐's word in ·𐑛𐑳𐑚𐑩𐑤.
    let refusal = inline(&Doc::new(corpus("03-double.shaw")), Pos::new(5, 12)).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::Target);
}

#[test]
fn a_sheet_past_the_limits_is_refused() {
    // A constant and then one more inline node than a definition may hold.
    let mut row = String::from("│ 0 ");
    for i in 0..crate::MAX_SCOPE_NODES {
        row.push_str(if i % 2 == 0 { "──▶ 𐑖 " } else { "──▶ 𐑠 " });
    }
    row.push_str("──");
    let border = row.chars().count();
    let text = format!(
        "╭─ ·𐑥𐑱𐑯 {}╮\n│{}│\n{row}▶ 𐑬\n│{}│\n╰{}╯\n",
        "─".repeat(border - 8),
        " ".repeat(border - 1),
        " ".repeat(border - 1),
        "─".repeat(border - 1),
    );
    let doc = Doc::new(text.as_str());
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    let refusal = relayout(&doc).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::TooLarge);
}

#[test]
fn a_comment_inside_a_definition_stays_above_its_node() {
    let mut lines: Vec<String> = corpus("03-double.shaw").lines().map(str::to_owned).collect();
    // The blank row under ·𐑥𐑱𐑯's title, above its 𐑛𐑳𐑚𐑩𐑤 box.
    assert_eq!(lines[12], format!("│{}│", " ".repeat(21)));
    lines[12] = format!("│ ※ 𐑣𐑲{}│", " ".repeat(16));
    let before = lines.join("\n") + "\n";
    assert!(!Doc::new(before.as_str()).has_errors());
    let after = relayout(&Doc::new(before.as_str())).expect("laid out");
    let rows: Vec<Vec<char>> = after.lines().map(|l| l.chars().collect()).collect();
    let r = rows.iter().position(|l| l.contains(&'※') && l[0] == '│').expect("the comment is inside a box");
    let c = rows[r].iter().position(|&ch| ch == '※').expect("a comment");
    assert_eq!(rows[r + 1][c], '┌', "the comment sits on the box:\n{after}");
    assert_eq!(relayout(&Doc::new(after.as_str())).expect("again"), after);
}

/// The cell of `needle`'s first character in the `nth` line holding it.
fn find(text: &str, needle: &str, nth: usize) -> Pos {
    let (row, line) = text.lines().enumerate().filter(|(_, l)| l.contains(needle)).nth(nth).expect("the text");
    let byte = line.find(needle).expect("the text");
    Pos::new(row, line[..byte].chars().count())
}

/// Every comment's text in `text`, sorted.
fn comment_texts(text: &str) -> Vec<String> {
    let doc = Doc::new(text);
    let (grid, diagram, sheet) = doc.analysis().expect("a sheet");
    let mut texts: Vec<String> = crate::comments(grid, diagram, sheet).into_iter().map(|c| c.text).collect();
    texts.sort();
    texts
}

/// Replaces the characters of `line` from column `col` with `with`.
fn overwrite(text: &str, row: usize, col: usize, with: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut chars: Vec<char> = lines[row].chars().collect();
    let new: Vec<char> = with.chars().collect();
    if chars.len() < col + new.len() {
        chars.resize(col + new.len(), ' ');
    }
    chars.splice(col..col + new.len(), new);
    lines[row] = chars.into_iter().collect();
    lines.join("\n") + "\n"
}

#[test]
fn inline_keeps_every_comment() {
    let mut text = corpus("03-double.shaw");
    // Inside the definition that goes, beside both boxes, and right above
    // the definition that goes.
    text = overwrite(&text, 3, 2, "※ 𐑣𐑲");
    text = overwrite(&text, 2, 24, "※ 𐑞𐑱");
    text = overwrite(&text, 11, 24, "※ 𐑚𐑲");
    let text = text.replacen("※ 𐑛𐑳𐑚𐑩𐑤\n\n", "※ 𐑛𐑳𐑚𐑩𐑤\n", 1);
    let doc = Doc::new(text.as_str());
    let canon = doc.canonical().expect("a tidy sheet");
    let before = comment_texts(canon.text());
    assert_eq!(before.len(), 4, "{}", canon.text());
    let after = inline(canon, find(canon.text(), "𐑛𐑳𐑚𐑩𐑤 ├", 0)).expect("inlined");
    assert_eq!(comment_texts(&after), before, "{after}");
}

#[test]
fn inline_keeps_a_comment_above_its_node() {
    // Right above the third call of ·𐑯𐑱𐑥; the second is inlined.
    let text = overwrite(&corpus("12-guards.shaw"), 25, 9, "※ 𐑔𐑮𐑰");
    let doc = Doc::new(text.as_str());
    let canon = doc.canonical().expect("a tidy sheet");
    let after = inline(canon, find(canon.text(), "𐑯𐑱𐑥 ├", 1)).expect("inlined");
    let at = find(&after, "※ 𐑔𐑮𐑰", 0);
    let below: Vec<char> = after.lines().nth(at.row + 1).expect("a line").chars().collect();
    assert_eq!(below.get(at.col), Some(&'┌'), "{after}");
    assert!(after.lines().nth(at.row + 2).expect("a line").contains('9'), "{after}");
}

#[test]
fn inline_refuses_definitions_side_by_side() {
    let double = corpus("03-double.shaw");
    let lines: Vec<&str> = double.lines().collect();
    let mut rows: Vec<String> = Vec::new();
    for i in 2..10 {
        rows.push(format!("{:<32}{}", lines[i], lines.get(i + 9).copied().unwrap_or("")).trim_end().to_owned());
    }
    let text = rows.join("\n") + "\n";
    let doc = Doc::new(text.as_str());
    assert!(!doc.has_errors(), "{text}");
    let canon = doc.canonical().expect("a tidy sheet");
    let refusal = inline(canon, find(canon.text(), "𐑛𐑳𐑚𐑩𐑤 ├", 0)).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::Unsupported, "{}", refusal.reason);
}
