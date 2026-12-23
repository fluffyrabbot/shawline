//! Draws generated sheets nobody drew, with a few comments, and checks
//! every drawing: no errors, canonical, every comment kept, the same
//! program and the same run as the sheet it came from, and the same
//! drawing when laid out again.
//!
//! Runs generated programs, so run it under `scripts/capped`:
//! `scripts/capped --time 300 -- cargo test -p shawline-layout --test generated`.
//! `SHAWLINE_SWEEP=<n>` sets how many seeds each size sweeps (200 by default).

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use shawline_doc::Doc;
use shawline_layout::generate::{self, Size};
use shawline_layout::score::{Score, score};
use shawline_layout::{Comment, Place, RefusalKind, draw, equiv, relayout};

mod oracle;

/// Everything wrong with drawing one sheet, or the drawing's score when
/// it was drawn and passed, or the refusal when it was refused.
fn check(seed: u64, size: Size) -> Result<Result<Score, (RefusalKind, String)>, String> {
    let sheet = generate::sheet(seed, size);
    let (program, diags) = shawline_ir::lower(&sheet);
    let input = program.ok_or_else(|| format!("the generated sheet doesn't lower: {diags:?}"))?;
    let comments = comments(&sheet, seed);
    let drawn = catch_unwind(AssertUnwindSafe(|| draw(&sheet, &comments)))
        .map_err(|panic| format!("draw panicked: {}", message(&*panic)))?;
    let text = match drawn {
        Ok(text) => text,
        Err(refusal) => {
            let count: usize = sheet.definitions.iter().map(|d| nodes(&d.body)).sum();
            return Ok(Err((refusal.kind, format!("{} ({count} nodes)", refusal.reason))));
        }
    };
    let doc = Doc::new(text.as_str());
    let errors: Vec<String> =
        doc.diagnostics().iter().filter(|d| !d.is_warning()).map(|d| format!("{} {}", d.at, d.code)).collect();
    if !errors.is_empty() {
        return Err(format!("the drawing has errors: {}", errors.join(", ")));
    }
    if doc.formatted() != Some(text.as_str()) {
        return Err("the drawing isn't canonical: formatting changes it".to_owned());
    }
    let output = doc.program().ok_or("the drawing has no program")?;
    equiv::same_program(&input, output)?;
    equiv::same_run(&input, output)?;
    match relayout(&doc) {
        Ok(again) if again == text => Ok(Ok(score(&doc).ok_or("the drawing has no score")?)),
        Ok(_) => Err("laying the drawing out again changes it".to_owned()),
        Err(r) => Err(format!("laying the drawing out again was refused: {}", r.reason)),
    }
}

/// A few comments for `sheet`: one above the first definition, one at the
/// top of each body, and one beside every third node.
fn comments(sheet: &shawline_syntax::ast::Sheet, seed: u64) -> Vec<Comment> {
    let mut out = vec![Comment { text: "※ 𐑕𐑰𐑛".to_owned(), place: Place::Before(0) }];
    for (d, def) in sheet.definitions.iter().enumerate() {
        out.push(Comment { text: format!("※ 𐑑𐑪𐑐 {d}"), place: Place::Inside { def: d, node: None } });
        for i in (0..def.body.nodes.len()).filter(|i| (*i as u64 + seed).is_multiple_of(3)) {
            out.push(Comment { text: format!("※ 𐑯𐑴𐑑 {d} {i}"), place: Place::Inside { def: d, node: Some(i) } });
        }
    }
    out
}

/// Every node in `g` and its switches' arms.
fn nodes(g: &shawline_syntax::ast::Graph) -> usize {
    g.nodes
        .iter()
        .map(|n| match &n.kind {
            shawline_syntax::ast::NodeKind::Switch(sw) => 1 + sw.arms.iter().map(|a| nodes(&a.body)).sum::<usize>(),
            _ => 1,
        })
        .sum()
}

fn message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".to_owned())
}

#[test]
fn generated_sheets_are_drawn_faithfully() {
    let n: u64 = std::env::var("SHAWLINE_SWEEP").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let mut laid_out = 0;
    let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
    let mut failed = Vec::new();
    let start = Instant::now();
    let mut times = Vec::new();
    for (label, size) in [("small", Size::SMALL), ("large", Size::LARGE)] {
        let began_size = Instant::now();
        let mut total = Score::default();
        for seed in 0..n {
            let began = Instant::now();
            let checked = check(seed, size);
            let took = began.elapsed();
            if took > Duration::from_secs(2) {
                eprintln!("{label} seed {seed}: took {took:.1?}");
            }
            match checked {
                Ok(Ok(s)) => {
                    laid_out += 1;
                    total.area += s.area;
                    total.wire_cells += s.wire_cells;
                    total.bends += s.bends;
                    total.crossings += s.crossings;
                    total.worst_bends = total.worst_bends.max(s.worst_bends);
                    total.lints += s.lints;
                }
                Ok(Err((kind, reason))) => {
                    // Generated sheets are within every limit, so any
                    // refusal is a fault.
                    *refused.entry(kind.name()).or_default() += 1;
                    eprintln!("{label} seed {seed}: refused as {}: {reason}", kind.name());
                    failed.push((label, seed));
                }
                Err(e) => {
                    eprintln!("{label} seed {seed}: {e}");
                    failed.push((label, seed));
                }
            }
        }
        times.push(format!("{label} {:.1?}", began_size.elapsed()));
        // Totals over the sheets laid out, to compare layouts by.
        eprintln!(
            "{label}: area {}, {} wire cells, {} bends, {} crossings, {} lints, at most {} bends on one path",
            total.area, total.wire_cells, total.bends, total.crossings, total.lints, total.worst_bends
        );
    }
    let refusals: Vec<String> = refused.iter().map(|(k, n)| format!("{k} {n}")).collect();
    eprintln!(
        "seeds 0..{n} at both sizes: laid out {laid_out}, refused {} ({}), failed {}, in {:.1?} ({})",
        refused.values().sum::<usize>(),
        if refusals.is_empty() { "none".to_owned() } else { refusals.join(", ") },
        failed.len(),
        start.elapsed(),
        times.join(", ")
    );
    assert!(failed.is_empty(), "{} generated sheets failed a check", failed.len());
}

/// Inlines every call of a definition on small generated sheets, once each
/// is drawn with comments, and compares the result with the oracle's and
/// its comments with the sheet's. `SHAWLINE_SWEEP` sets the seeds, as above.
/// A sheet the first sweep refuses is skipped here; that sweep fails it.
#[test]
fn generated_calls_inline_faithfully() {
    let n: u64 = std::env::var("SHAWLINE_SWEEP").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let (mut inlined, mut failed) = (0, Vec::new());
    let start = Instant::now();
    for seed in 0..n {
        let sheet = generate::sheet(seed, Size::SMALL);
        let Ok(text) = draw(&sheet, &comments(&sheet, seed)) else { continue };
        let doc = Doc::new(text);
        for (def, word) in oracle::calls(&doc) {
            inlined += 1;
            if let Err(e) = oracle::check_inline(&doc, def, word) {
                eprintln!("small seed {seed}, the call at {word}: {e}");
                failed.push(seed);
            }
        }
    }
    eprintln!("seeds 0..{n}: {inlined} calls inlined, {} failed, in {:.1?}", failed.len(), start.elapsed());
    assert!(inlined > 0, "found no calls");
    assert!(failed.is_empty(), "{} inlines failed", failed.len());
}

/// Inlining a call whose caller would pass the layout's limits is refused
/// as too large before anything is drawn; any other refusal is a fault.
#[test]
fn inline_refuses_a_caller_past_the_limits() {
    let size = Size { definitions: 3, nodes: 40, depth: 0 };
    let (mut refused, mut drawn, mut failed) = (0, 0, Vec::new());
    for seed in 0..10 {
        let text = match draw(&generate::sheet(seed, size), &[]) {
            Ok(text) => text,
            // Its scope, with the constants its results need, may itself
            // pass the limits.
            Err(r) if r.kind == RefusalKind::TooLarge => continue,
            Err(r) => {
                failed.push(format!("seed {seed}: the sheet was refused ({}): {}", r.kind.name(), r.reason));
                continue;
            }
        };
        let doc = Doc::new(text);
        for (_, word) in oracle::calls(&doc) {
            match shawline_layout::inline(&doc, word) {
                Ok(_) => drawn += 1,
                Err(r) if r.kind == RefusalKind::TooLarge => refused += 1,
                Err(r) => failed.push(format!("seed {seed}, the call at {word}: refused ({}): {}", r.kind.name(), r.reason)),
            }
        }
    }
    eprintln!("{refused} inlines refused as too large, {drawn} drawn, {} failed", failed.len());
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(refused > 0, "no inline passed the limits");
}

/// A few sheets near the limits: scopes of 46 nodes, and switches nested 3
/// and 6 deep. Each must be drawn and pass every check, or be refused as
/// too large in total.
#[test]
fn sheets_near_the_limits_are_drawn() {
    let sizes = [
        Size { definitions: 2, nodes: 46, depth: 0 },
        Size { definitions: 1, nodes: 6, depth: 3 },
        Size { definitions: 1, nodes: 4, depth: 6 },
    ];
    let (mut drawn, mut failed) = (0, Vec::new());
    for size in sizes {
        for seed in 0..3 {
            match check(seed, size) {
                Ok(Ok(_)) => drawn += 1,
                Ok(Err((RefusalKind::TooLarge, _))) => {}
                Ok(Err((kind, reason))) => failed.push(format!("{size:?} seed {seed}: refused as {}: {reason}", kind.name())),
                Err(e) => failed.push(format!("{size:?} seed {seed}: {e}")),
            }
        }
    }
    eprintln!("near the limits: {drawn} of 9 drawn, {} failed", failed.len());
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(drawn > 0, "nothing near the limits was drawn");
}
