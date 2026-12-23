//! Relays out every valid corpus and example sheet and checks the result:
//! no errors, canonical, no lints, the same program and the same run as the
//! sheet drawn by hand, a fixed point of relayout, and no more readings
//! hidden; and over the whole corpus, no more area, bends or crossings than
//! the hand drawings. Then inlines every call (see the oracle).
//!
//! Runs programs, so run it under `scripts/capped`. A sheet whose run takes
//! more than [`RUN_STEPS`] VM steps (`83-runaway` and `84-heap-runaway`, which
//! run into the VM's limits) is checked without comparing runs: running it
//! to its limit takes seconds and hundreds of megabytes, twice.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use shawline_doc::Doc;
use shawline_layout::score::{Score, score};
use shawline_layout::{equiv, relayout};

mod oracle;

/// The longest run compared, in VM steps.
const RUN_STEPS: u64 = 2_000_000;

/// Every `.shaw` file in `corpus/` (but not the formatter's `.fmt.shaw`
/// copies) and `examples/`, by name, in name order.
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

fn message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".to_owned())
}

fn laid_out(doc: &Doc) -> Result<String, String> {
    match catch_unwind(AssertUnwindSafe(|| relayout(doc))) {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(refusal)) => Err(format!("refused ({}): {}", refusal.kind.name(), refusal.reason)),
        Err(panic) => Err(format!("relayout panicked: {}", message(&*panic))),
    }
}

/// Readings the strip under each row can't show.
fn hidden(doc: &Doc) -> usize {
    let Ok((grid, diagram, sheet)) = doc.analysis() else { return 0 };
    shawline_render::glosses(grid, diagram, sheet).words().iter().filter(|g| !g.shown()).count()
}

/// Everything wrong with relaying out the valid sheet in `doc`, and the
/// relayout's score. Runs are compared only when `run` is set.
fn check(doc: &Doc, run: bool) -> Result<Score, String> {
    let input = doc.program().expect("a valid sheet");
    let text = laid_out(doc)?;
    let out = Doc::new(text.as_str());
    let errors: Vec<String> =
        out.diagnostics().iter().filter(|d| !d.is_warning()).map(|d| format!("{} {}", d.at, d.code)).collect();
    if !errors.is_empty() {
        return Err(format!("the relayout has errors: {}", errors.join(", ")));
    }
    if out.formatted() != Some(text.as_str()) {
        return Err("the relayout isn't canonical: formatting changes it".to_owned());
    }
    let lints: Vec<String> = out
        .diagnostics()
        .iter()
        .filter(|d| d.code.starts_with('L'))
        .map(|d| format!("{} {}", d.at, d.code))
        .collect();
    if !lints.is_empty() {
        return Err(format!("the relayout has lints: {}", lints.join(", ")));
    }
    let output = out.program().ok_or("the relayout has no program")?;
    equiv::same_program(input, output)?;
    if run {
        equiv::same_run(input, output)?;
    }
    let again = laid_out(&out).map_err(|e| format!("relaying out the relayout: {e}"))?;
    if again != text {
        return Err("relayout isn't idempotent: relaying out the relayout changes it".to_owned());
    }
    let (before, after) = (hidden(doc), hidden(&out));
    if after > before {
        return Err(format!("the relayout hides {after} readings, the hand drawing {before}"));
    }
    score(&out).ok_or_else(|| "the relayout has no score".to_owned())
}

fn add(total: &mut Score, s: &Score) {
    total.area += s.area;
    total.wire_cells += s.wire_cells;
    total.bends += s.bends;
    total.crossings += s.crossings;
}

#[test]
fn every_valid_sheet_relays_out_faithfully() {
    let mut checked = 0;
    let mut long = Vec::new();
    let mut failed = Vec::new();
    let (mut hand, mut auto) = (Score::default(), Score::default());
    for (name, text) in sheets() {
        let doc = Doc::new(text);
        let Some(module) = doc.module() else { continue };
        checked += 1;
        let run = !shawline_vm::run_traced(module, RUN_STEPS).stopped;
        if !run {
            long.push(name.clone());
        }
        match check(&doc, run) {
            Ok(s) => {
                add(&mut auto, &s);
                add(&mut hand, &score(&doc).expect("a valid sheet has a score"));
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    for f in &failed {
        eprintln!("{f}");
    }
    eprintln!("{checked} valid sheets: {} failed", failed.len());
    if !long.is_empty() {
        eprintln!("runs not compared (over {RUN_STEPS} steps): {}", long.join(", "));
    }
    let totals = |s: &Score| format!("area {}, {} wire cells, {} bends, {} crossings", s.area, s.wire_cells, s.bends, s.crossings);
    eprintln!("by hand: {}\nautomatic: {}", totals(&hand), totals(&auto));
    assert!(checked > 0, "found no valid sheets");
    assert!(failed.is_empty(), "{} of {checked} sheets failed", failed.len());
    // Over the corpus, automatic layout draws no worse than the hands did.
    assert!(
        auto.area <= hand.area && auto.bends <= hand.bends && auto.crossings <= hand.crossings,
        "automatic layout draws worse than by hand"
    );
}

/// Inlines every call of a definition on every valid sheet, each on the
/// sheet as tidied, and compares the result with the oracle's.
#[test]
fn every_call_on_a_valid_sheet_inlines_faithfully() {
    let mut inlined = 0;
    let mut failed = Vec::new();
    for (name, text) in sheets() {
        let doc = Doc::new(text);
        if doc.module().is_none() {
            continue;
        }
        let Ok(tidy) = laid_out(&doc) else { continue };
        let tidy = Doc::new(tidy);
        for (def, word) in oracle::calls(&tidy) {
            inlined += 1;
            if let Err(e) = oracle::check_inline(&tidy, def, word) {
                failed.push(format!("{name}, the call at {word}: {e}"));
            }
        }
    }
    for f in &failed {
        eprintln!("{f}");
    }
    eprintln!("{inlined} calls inlined: {} failed", failed.len());
    assert!(inlined > 0, "found no calls");
    assert!(failed.is_empty(), "{} of {inlined} inlines failed", failed.len());
}
