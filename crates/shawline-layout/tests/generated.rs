//! Draws generated sheets nobody drew and checks every drawing: no errors,
//! canonical, the same program and the same run as the sheet it came from.
//!
//! Runs generated programs, so run it under `scripts/capped`:
//! `scripts/capped --time 300 -- cargo test -p shawline-layout --test generated`.
//! `SHAWLINE_SWEEP=<n>` sets how many seeds each size sweeps (200 by default).

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use shawline_doc::Doc;
use shawline_layout::generate::{self, Size};
use shawline_layout::{RefusalKind, draw, equiv};

/// Everything wrong with drawing one sheet, or `Ok(None)` when it was
/// drawn and passed, `Ok(Some(kind))` when it was refused.
fn check(seed: u64, size: Size) -> Result<Option<RefusalKind>, String> {
    let sheet = generate::sheet(seed, size);
    let (program, diags) = shawline_ir::lower(&sheet);
    let input = program.ok_or_else(|| format!("the generated sheet doesn't lower: {diags:?}"))?;
    let drawn = catch_unwind(AssertUnwindSafe(|| draw(&sheet, &[])))
        .map_err(|panic| format!("draw panicked: {}", message(&*panic)))?;
    let text = match drawn {
        Ok(text) => text,
        Err(refusal) => return Ok(Some(refusal.kind)),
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
    for (label, size) in [("small", Size::SMALL), ("large", Size::LARGE)] {
        for seed in 0..n {
            match check(seed, size) {
                Ok(None) => laid_out += 1,
                Ok(Some(kind)) => {
                    *refused.entry(kind.name()).or_default() += 1;
                    if kind != RefusalKind::TooLarge {
                        failed.push(format!("{label} seed {seed}: refused as {}", kind.name()));
                    }
                }
                Err(e) => failed.push(format!("{label} seed {seed}: {e}")),
            }
        }
    }
    for f in &failed {
        eprintln!("{f}");
    }
    let refusals: Vec<String> = refused.iter().map(|(k, n)| format!("{k} {n}")).collect();
    eprintln!(
        "seeds 0..{n} at both sizes: laid out {laid_out}, refused {} ({}), failed {}",
        refused.values().sum::<usize>(),
        if refusals.is_empty() { "none".to_owned() } else { refusals.join(", ") },
        failed.len()
    );
    assert!(failed.is_empty(), "{} generated sheets failed a check", failed.len());
}
