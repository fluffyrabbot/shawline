//! How the layout's drawings measure against the hand-drawn ones: one row per
//! valid corpus and example sheet, the hand-drawn sheet's score and then its
//! relayout's, and totals over the sheets both have.
//!
//! `cargo run -p shawline-layout --example report`

use std::path::Path;

use shawline_doc::Doc;
use shawline_layout::relayout;
use shawline_layout::score::{Score, score};

fn sheets() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for dir in ["corpus", "examples"] {
        let entries = std::fs::read_dir(root.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".shaw") && !n.ends_with(".fmt.shaw"))
            .collect();
        names.sort();
        for name in names {
            let text = std::fs::read_to_string(root.join(dir).join(&name)).expect("a readable sheet");
            found.push((format!("{dir}/{name}"), text));
        }
    }
    found
}

/// rows, cols, area, wire cells, bends, crossings, worst bends, lints.
fn cells(s: &Score) -> String {
    format!(
        "{:>4} {:>4} {:>6} {:>5} {:>5} {:>5} {:>5} {:>5}",
        s.rows, s.cols, s.area, s.wire_cells, s.bends, s.crossings, s.worst_bends, s.lints
    )
}

fn add(total: &mut Score, s: &Score) {
    total.rows += s.rows;
    total.cols += s.cols;
    total.area += s.area;
    total.wire_cells += s.wire_cells;
    total.bends += s.bends;
    total.crossings += s.crossings;
    total.worst_bends = total.worst_bends.max(s.worst_bends);
    total.lints += s.lints;
}

fn main() {
    let head = format!(
        "{:>4} {:>4} {:>6} {:>5} {:>5} {:>5} {:>5} {:>5}",
        "rows", "cols", "area", "wire", "bends", "cross", "worst", "lints"
    );
    println!("{:<34} {head}   │ {head}", "sheet (hand │ relayout)");
    let (mut hand, mut auto) = (Score::default(), Score::default());
    let mut both = 0;
    for (name, text) in sheets() {
        let doc = Doc::new(text);
        if doc.has_errors() {
            continue;
        }
        let Some(drawn) = score(&doc) else { continue };
        let right = match relayout(&doc) {
            Ok(laid) => match score(&Doc::new(laid)) {
                Some(s) => {
                    both += 1;
                    add(&mut hand, &drawn);
                    add(&mut auto, &s);
                    cells(&s)
                }
                None => "the relayout has grid errors".to_owned(),
            },
            Err(refusal) => format!("refused: {}", refusal.reason),
        };
        println!("{name:<34} {}   │ {right}", cells(&drawn));
    }
    let label = format!("total over {both} (worst: max)");
    println!("{label:<34} {}   │ {}", cells(&hand), cells(&auto));
}
