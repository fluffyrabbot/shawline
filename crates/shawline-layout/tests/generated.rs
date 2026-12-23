//! Draws generated sheets nobody drew and checks every drawing: no errors,
//! canonical, the same program and the same run as the sheet it came from.
//!
//! Runs generated programs, so run it under `scripts/capped`:
//! `scripts/capped --time 300 -- cargo test -p shawline-layout --test generated`.
//! `SHAWLINE_SWEEP=<n>` sets how many seeds each size sweeps (200 by default).

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use shawline_doc::Doc;
use shawline_layout::generate::{self, Size};
use shawline_layout::{RefusalKind, draw, equiv};

mod oracle;

/// Everything wrong with drawing one sheet, or `Ok(None)` when it was
/// drawn and passed, `Ok(Some(kind))` when it was refused.
fn check(seed: u64, size: Size) -> Result<Option<(RefusalKind, String)>, String> {
    let sheet = generate::sheet(seed, size);
    let (program, diags) = shawline_ir::lower(&sheet);
    let input = program.ok_or_else(|| format!("the generated sheet doesn't lower: {diags:?}"))?;
    let drawn = catch_unwind(AssertUnwindSafe(|| draw(&sheet, &[])))
        .map_err(|panic| format!("draw panicked: {}", message(&*panic)))?;
    let text = match drawn {
        Ok(text) => text,
        Err(refusal) => {
            let count: usize = sheet.definitions.iter().map(|d| nodes(&d.body)).sum();
            return Ok(Some((refusal.kind, format!("{} ({count} nodes)", refusal.reason))));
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
    Ok(None)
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
        for seed in 0..n {
            let began = Instant::now();
            let checked = check(seed, size);
            let took = began.elapsed();
            if took > Duration::from_secs(2) {
                eprintln!("{label} seed {seed}: took {took:.1?}");
            }
            match checked {
                Ok(None) => laid_out += 1,
                Ok(Some((kind, reason))) => {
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
/// is drawn, and compares the result with the oracle's. `SHAWLINE_SWEEP`
/// sets the seeds, as above.
#[test]
fn generated_calls_inline_faithfully() {
    let n: u64 = std::env::var("SHAWLINE_SWEEP").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let (mut inlined, mut failed) = (0, Vec::new());
    let start = Instant::now();
    for seed in 0..n {
        let Ok(text) = draw(&generate::sheet(seed, Size::SMALL), &[]) else { continue };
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
