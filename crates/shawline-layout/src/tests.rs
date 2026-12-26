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

/// A definition `·name` holding a constant and then `inline` inline nodes
/// in one row.
fn chain(name: &str, inline: usize) -> String {
    let mut row = String::from("│ 0 ");
    for i in 0..inline {
        row.push_str(if i % 2 == 0 { "──▶ 𐑖 " } else { "──▶ 𐑠 " });
    }
    row.push_str("──");
    let border = row.chars().count();
    format!(
        "╭─ ·{name} {}╮\n│{}│\n{row}▶ 𐑬\n│{}│\n╰{}╯\n",
        "─".repeat(border - 5 - name.chars().count()),
        " ".repeat(border - 1),
        " ".repeat(border - 1),
        "─".repeat(border - 1),
    )
}

#[test]
fn a_sheet_past_the_limits_is_refused() {
    let doc = Doc::new(chain("𐑥𐑱𐑯", crate::MAX_SCOPE_NODES));
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    let refusal = relayout(&doc).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::TooLarge);
    assert!(refusal.reason.contains("·𐑥𐑱𐑯 has 49 nodes"), "{}", refusal.reason);
}

#[test]
fn a_sheet_at_the_limits_is_laid_out() {
    let doc = Doc::new(chain("𐑥𐑱𐑯", crate::MAX_SCOPE_NODES - 1));
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    relayout(&doc).expect("48 nodes in a definition are laid out");
}

#[test]
fn a_sheet_past_the_node_total_is_refused() {
    // Nine definitions of 45 nodes each.
    let names = ["𐑥𐑱𐑯", "𐑐𐑩", "𐑐𐑪", "𐑐𐑨", "𐑐𐑧", "𐑐𐑦", "𐑐𐑳", "𐑐𐑴", "𐑐𐑵"];
    let text: Vec<String> = names.iter().map(|n| chain(n, 44)).collect();
    let doc = Doc::new(text.join("\n"));
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    let refusal = relayout(&doc).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::TooLarge);
    assert!(refusal.reason.contains("405 nodes") && refusal.reason.contains("sheet of their own"), "{}", refusal.reason);
}

/// A definition with one input and one output, through `body`'s inline
/// nodes; with no input, the body starts at a constant 0.
fn passing(name: &str, input: Option<&str>, body: &[&str]) -> String {
    let mut row = match input {
        Some(i) => format!("▶ {i} "),
        None => String::from("│ 0 "),
    };
    for w in body {
        row.push_str(&format!("──▶ {w} "));
    }
    row.push_str("──");
    let border = row.chars().count();
    format!(
        "╭─ ·{name} {}╮\n│{}│\n{row}▶ 𐑬\n│{}│\n╰{}╯\n",
        "─".repeat(border - 5 - name.chars().count()),
        " ".repeat(border - 1),
        " ".repeat(border - 1),
        "─".repeat(border - 1),
    )
}

#[test]
fn inline_works_on_a_sheet_past_the_node_total() {
    // Nine definitions of 45 nodes, and a small caller and callee: only
    // the caller is drawn again, so only it is held to the limits.
    let names = ["𐑥𐑱𐑯", "𐑐𐑩", "𐑐𐑪", "𐑐𐑨", "𐑐𐑧", "𐑐𐑦", "𐑐𐑳", "𐑐𐑴", "𐑐𐑵"];
    let mut text: Vec<String> = names.iter().map(|n| chain(n, 44)).collect();
    text.push(passing("𐑒𐑷𐑤", None, &["𐑒𐑩"]));
    text.push(passing("𐑒𐑩", Some("𐑦"), &["𐑖"]));
    let doc = Doc::new(text.join("\n"));
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    assert_eq!(relayout(&doc).unwrap_err().kind, RefusalKind::TooLarge);
    let canon = doc.canonical().expect("a tidy sheet");
    let at = find(canon.text(), "▶ 𐑒𐑩", 0);
    let inlined = inline(canon, Pos::new(at.row, at.col + 2)).expect("inlined");
    assert!(!inlined.contains("·𐑒𐑩"), "{inlined}");
}

/// A sheet whose main nests `depth` switches, each with one default arm,
/// passing a constant through them all to its result.
fn nested(depth: usize) -> shawline_syntax::ast::Sheet {
    use shawline_grid::Rect;
    use shawline_syntax::ast::{
        Arm, Definition, Edge, Endpoint, Graph, Literal, Name, Node, NodeKind, PortDecl, Sheet, Switch,
    };
    let o = Pos::new(0, 0);
    let rect = Rect { top: 0, left: 0, bottom: 0, right: 0 };
    let wire = |from, to| Edge { wire: 0, from, to };
    let switch = |body: Graph| Node {
        kind: NodeKind::Switch(Switch {
            selector: o,
            arms: vec![Arm { guard: None, rows: (0, 0), params: vec![o], results: vec![o], body }],
        }),
        rect,
        inputs: vec![o; 2],
        outputs: vec![o],
    };
    let constant = |n| Node { kind: NodeKind::Const(Literal::Int(n)), rect, inputs: Vec::new(), outputs: vec![o] };
    let mut body = Graph { nodes: Vec::new(), edges: vec![wire(Endpoint::Param(0), vec![Endpoint::Result(0)])] };
    for _ in 1..depth {
        body = Graph {
            nodes: vec![switch(body)],
            edges: vec![
                wire(Endpoint::Param(0), vec![Endpoint::Input(0, 0), Endpoint::Input(0, 1)]),
                wire(Endpoint::Output(0, 0), vec![Endpoint::Result(0)]),
            ],
        };
    }
    let body = Graph {
        nodes: vec![constant(1), constant(2), switch(body)],
        edges: vec![
            wire(Endpoint::Output(0, 0), vec![Endpoint::Input(2, 0)]),
            wire(Endpoint::Output(1, 0), vec![Endpoint::Input(2, 1)]),
            wire(Endpoint::Output(2, 0), vec![Endpoint::Result(0)]),
        ],
    };
    let mut sheet = Sheet {
        definitions: vec![Definition {
            name: Name { text: "𐑥𐑱𐑯".to_owned(), at: o },
            rect,
            inputs: Vec::new(),
            outputs: vec![PortDecl { arrow: o, name: Name { text: "𐑴".to_owned(), at: o } }],
            body,
        }],
    };
    crate::generate::place(&mut sheet);
    sheet
}

#[test]
fn switches_six_deep_are_laid_out_and_seven_are_refused() {
    if let Err(r) = crate::draw(&nested(crate::MAX_DEPTH), &[]) {
        panic!("refused: {}", r.reason);
    }
    let refusal = crate::draw(&nested(crate::MAX_DEPTH + 1), &[]).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::TooLarge);
    assert!(refusal.reason.contains("7 deep"), "{}", refusal.reason);
}

#[test]
fn a_comment_above_a_constant_by_the_border_stays_there() {
    // 1 and 2 into a boxed 𐑐 for the first result, 5 for the second.
    let text = "\
╭─ ·𐑥𐑱𐑯 ─────────────╮
│                    │
│     ┌───┐          │
│ 1 ──▶ 𐑐 ├──────────▶ 𐑬
│ 2 ──▶   │          │
│     └───┘          │
│ ※ 𐑓𐑲𐑝              │
│ 5 ─────────────────▶ 𐑚
│                    │
╰────────────────────╯
";
    let doc = Doc::new(text);
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    let once = relayout(&doc).expect("laid out");
    let twice = relayout(&Doc::new(once.as_str())).expect("laid out again");
    assert_eq!(twice, once, "laying out again moves something:\n{once}");
    let rows: Vec<Vec<char>> = once.lines().map(|l| l.chars().collect()).collect();
    let r = rows.iter().position(|l| l.contains(&'※')).expect("the comment");
    let c = rows[r].iter().position(|&ch| ch == '※').expect("a comment");
    assert_eq!(rows[r + 1][c], '5', "the comment is right above the 5:\n{once}");
}

#[test]
fn switch_arms_leaving_on_separate_wires_are_one_output() {
    // 04-abs's switch, its arms' results on two wires to two results.
    let text = "\
╭─ ·𐑨𐑚𐑕 ──────────────────────────╮
│                                 │
│             ┌───┐               │
▶ 𐑯 ──┬──┬────▶ 𐑤 ├─┐             │
│     │  │ 0 ─▶   │ │             │
│     │  │    └───┘ │             │
│     │  │          │             │
│     │  │  ┌─ 0 ───▼─────┐       │
│     │  └──▶─────────────▶───────▶ 𐑐
│     │     ├┄┄┄┄┄┄┄┄┄┄┄┄┄┤       │
│     │     │     ┌───┐   │       │
│     │     │  0 ─▶ 𐑚 ├───▶───────▶ 𐑬
│     └─────▶─────▶   │   │       │
│           │     └───┘   │       │
│           └─────────────┘       │
│                                 │
╰─────────────────────────────────╯

╭─ ·𐑥𐑱𐑯 ──────────────────────╮
│                             │
│     ┌─────┐                 │
│  5 ─▶ 𐑨𐑚𐑕 ├─────────────────▶ 𐑢𐑳𐑯
│     │     ├─────────────────▶ 𐑑𐑵
│     └─────┘                 │
│                             │
╰─────────────────────────────╯
";
    let doc = Doc::new(text);
    assert!(!doc.has_errors(), "{:?}", doc.diagnostics());
    let once = relayout(&doc).expect("laid out");
    assert_eq!(outputs(&once), outputs(text));
    assert_eq!(relayout(&Doc::new(once.as_str())).expect("laid out again"), once);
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
fn inline_keeps_a_comment_above_the_callees_second_node() {
    // Right above 𐑠's arrowhead in ·𐑒𐑩, the definition that goes.
    let callee = overwrite(&passing("𐑒𐑩", Some("𐑦"), &["𐑖", "𐑠"]), 1, 12, "※ 𐑒𐑪");
    let text = passing("𐑥𐑱𐑯", None, &["𐑒𐑩"]) + "\n" + &callee;
    let doc = Doc::new(text.as_str());
    assert!(!doc.has_errors(), "{text}");
    let canon = doc.canonical().expect("a tidy sheet");
    let at = find(canon.text(), "▶ 𐑒𐑩", 0);
    let after = inline(canon, Pos::new(at.row, at.col + 2)).expect("inlined");
    assert!(!after.contains("·𐑒𐑩"), "{after}");
    let note = find(&after, "※ 𐑒𐑪", 0);
    let below: Vec<char> = after.lines().nth(note.row + 1).expect("a line").chars().collect();
    let word = below.iter().position(|&ch| ch == '𐑠').expect("𐑠 right below the comment");
    assert!((word - 2..=word).contains(&note.col), "{after}");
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
    assert!(refusal.reason.contains("the caller's lines"), "{}", refusal.reason);
}

#[test]
fn inline_refuses_when_the_definition_it_removes_shares_its_rows() {
    // ·𐑥𐑱𐑯 alone, and the ·𐑛𐑳𐑚𐑩𐑤 it calls beside an unrelated ·𐑒𐑩.
    let double = corpus("03-double.shaw");
    let lines: Vec<&str> = double.lines().collect();
    let beside = passing("𐑒𐑩", Some("𐑦"), &["𐑖"]);
    let beside: Vec<&str> = beside.lines().collect();
    let mut rows: Vec<String> = lines[11..18].iter().map(|l| l.to_string()).collect();
    rows.push(String::new());
    for (i, line) in lines[2..10].iter().enumerate() {
        rows.push(format!("{line:<32}{}", beside.get(i).copied().unwrap_or("")).trim_end().to_owned());
    }
    let text = rows.join("\n") + "\n";
    let doc = Doc::new(text.as_str());
    assert!(!doc.has_errors(), "{text}");
    let canon = doc.canonical().expect("a tidy sheet");
    let refusal = inline(canon, find(canon.text(), "𐑛𐑳𐑚𐑩𐑤 ├", 0)).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::Unsupported, "{}", refusal.reason);
    assert!(refusal.reason.contains("the definition it removes"), "{}", refusal.reason);
}

#[test]
fn a_comment_by_a_switch_stays_at_the_top_when_laid_out_again() {
    // Under ·𐑨𐑚𐑕's switch, which can't have a comment right above it.
    let text = overwrite(&corpus("04-abs.shaw"), 17, 12, "※ 𐑣𐑲");
    let once = relayout(&Doc::new(text.as_str())).expect("laid out");
    let twice = relayout(&Doc::new(once.as_str())).expect("laid out again");
    assert_eq!(once, twice);
}

#[test]
fn stacked_comments_stay_with_the_node_below_them() {
    // Three comment rows above ·𐑥𐑱𐑯's third box; the top one is nearer
    // the second box.
    let guards = corpus("12-guards.shaw");
    let mut lines: Vec<&str> = guards.lines().collect();
    let blank = lines[25];
    lines.splice(25..25, [blank, blank]);
    let mut text = lines.join("\n") + "\n";
    for k in 0..3 {
        text = overwrite(&text, 25 + k, 9, &format!("※ 𐑔𐑮𐑰 {}", k + 1));
    }
    let once = relayout(&Doc::new(text.as_str())).expect("laid out");
    let twice = relayout(&Doc::new(once.as_str())).expect("laid out again");
    assert_eq!(once, twice);
    let at = find(&once, "※ 𐑔𐑮𐑰 3", 0);
    let below: Vec<char> = once.lines().nth(at.row + 1).expect("a line").chars().collect();
    assert_eq!(below.get(at.col), Some(&'┌'), "{once}");
    assert!(once.lines().nth(at.row + 2).expect("a line").contains('9'), "{once}");
}

#[test]
fn the_two_pass_search_takes_the_plain_routes_on_generated_sheets() {
    // Every search back to a source checks itself against the plain search
    // in tests (`draw::toward_source`), so drawing these compares them.
    use crate::generate::{Size, sheet};
    let before = crate::draw::SHADOWED.with(std::cell::Cell::get);
    let mut drawn = 0;
    for (size, seeds) in [(Size::SMALL, 0..60), (Size::LARGE, 0..6)] {
        for seed in seeds {
            if crate::draw(&sheet(seed, size), &[]).is_ok() {
                drawn += 1;
            }
        }
    }
    let compared = crate::draw::SHADOWED.with(std::cell::Cell::get) - before;
    assert!(drawn >= 60, "only {drawn} of 66 sheets drawn");
    assert!(compared >= 100, "only {compared} searches compared");
}

#[test]
fn wide_65535_input_sheet_relays_out() {
    // Same generator as crates/shawline-corpus/tests/limits.rs.
    let word = |i: usize| -> String {
        [i / (48 * 48), i / 48 % 48, i % 48]
            .iter()
            .map(|&k| char::from_u32(0x10450 + k as u32).unwrap())
            .collect()
    };
    let mut src = String::from("╭─ ·𐑚𐑦𐑜 ──╮\n");
    for i in 0..65_535 {
        src += &format!("▶ {}     │\n", word(i));
    }
    src += "╰─────────╯\n\n╭─ ·𐑥𐑱𐑯 ──────╮\n│             │\n│ 1 ──────────▶ 𐑬\n│             │\n╰─────────────╯\n";
    let doc = Doc::new(src);
    assert!(!doc.has_errors());
    let laid = relayout(&doc).expect("wide sheet lays out without stalling");
    assert_eq!(Doc::new(laid.as_str()).formatted(), Some(laid.as_str()));
    assert_eq!(outputs(&laid), outputs(doc.text()));
}
