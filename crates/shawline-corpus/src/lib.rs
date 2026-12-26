//! The golden corpus: the one oracle every stage is checked against.
//!
//! Each `corpus/**/*.shaw` program may have an expected-output file per stage
//! beside it, named `<program>.<stage>`. A stage is checked where its
//! expected file exists, or where its fallback supplies an expectation.
//!
//! `SHAWLINE_BLESS=<stage>[,<stage>…]` (or `all`) writes actual output over the
//! expected files for those stages instead of comparing. Selective stages
//! only rewrite files that already exist; to add one, create it empty first.
//! Only the lead blesses; see `CLAUDE.md`.

pub mod jitter;
pub mod repair;
pub mod studio;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use shawline_doc::Doc;
use shawline_grid::Diagnostic;
use shawline_render::{Poster, Theme};
use shawline_shape::Diagram;

pub struct Stage {
    pub name: &'static str,
    pub run: fn(&str) -> String,
    /// Runs the stage on a pre-parsed revision, sharing one `Doc` across stages.
    pub run_doc: fn(&Doc) -> String,
    /// The expectation when the stage's file is missing.
    pub fallback: Option<fn(&Path, &str) -> Option<String>>,
    /// Kept for a handful of programs, not all of them.
    pub selective: bool,
}

impl Stage {
    const fn new(name: &'static str, run: fn(&str) -> String, run_doc: fn(&Doc) -> String) -> Self {
        Stage { name, run, run_doc, fallback: None, selective: false }
    }
}

/// Every stage, in pipeline order.
pub const STAGES: &[Stage] = &[
    Stage::new(
        "diagram",
        |src| with_diagram_doc(&Doc::new(src), |d| d.to_string()),
        |doc| with_diagram_doc(doc, |d| d.to_string()),
    ),
    Stage::new(
        "wires",
        |src| with_diagram_doc(&Doc::new(src), |d| shawline_shape::wire::dump(&d.wires)),
        |doc| with_diagram_doc(doc, |d| shawline_shape::wire::dump(&d.wires)),
    ),
    Stage::new(
        "ast",
        |src| ast_doc(&Doc::new(src)),
        ast_doc,
    ),
    Stage::new(
        "check",
        |src| lines(Doc::new(src).diagnostics()),
        |doc| lines(doc.diagnostics()),
    ),
    Stage::new("out", |src| out_doc(&Doc::new(src)), out_doc),
    Stage {
        name: "fmt.shaw",
        run: |src| fmt_doc(&Doc::new(src)),
        run_doc: fmt_doc,
        // A program with no diagnostics and no `.fmt.shaw` is canonical.
        fallback: Some(|program, src| {
            let check = fs::read_to_string(program.with_extension("check")).ok()?;
            check.is_empty().then(|| src.to_owned())
        }),
        selective: true,
    },
    Stage {
        name: "fix.shaw",
        run: |src| fix_doc(&Doc::new(src)),
        run_doc: fix_doc,
        fallback: None,
        selective: true,
    },
    Stage {
        name: "svg",
        run: |src| svg_doc(&Doc::new(src)),
        run_doc: svg_doc,
        fallback: None,
        selective: true,
    },
    // A4, light, with readings, titled from the sheet (PLAN P12). Kept for
    // `01-hello` and `11-even-odd` once the user has looked at them at the
    // wave 1 gate; until then no file exists, so the stage doesn't run.
    Stage {
        name: "poster.svg",
        run: |src| poster_doc(&Doc::new(src)),
        run_doc: poster_doc,
        fallback: None,
        selective: true,
    },
    // Kept for every valid program (01–79): how each Studio edit ends.
    Stage { name: "studio", run: studio::dump, run_doc: studio::dump_doc, fallback: None, selective: true },
    // Kept for every program with static diagnostics: how each repair
    // `shawline_edit::repairs` offers ends (PLAN P10, wave 3).
    Stage {
        name: "repair",
        run: repair::dump,
        run_doc: |doc| repair::dump(doc.text()),
        fallback: None,
        selective: true,
    },
    // Kept for every valid program (01–79): each word's reading, a
    // primitive's short name, and whether the gloss strip shows it.
    Stage {
        name: "gloss",
        run: |src| gloss_doc(&Doc::new(src)),
        run_doc: gloss_doc,
        fallback: None,
        selective: true,
    },
];

fn ast_doc(doc: &Doc) -> String {
    doc.sheet().map_or_else(|| lines(doc.diagnostics()), ToString::to_string)
}

fn fmt_doc(doc: &Doc) -> String {
    doc.formatted().map_or_else(|| lines(doc.diagnostics()), str::to_owned)
}

fn fix_doc(doc: &Doc) -> String {
    doc.fixed().map_or_else(|| lines(doc.diagnostics()), str::to_owned)
}

fn svg_doc(doc: &Doc) -> String {
    match doc.grid() {
        Ok(grid) => shawline_render::render(grid, Theme::LIGHT),
        Err(errors) => lines(errors),
    }
}

fn poster_doc(doc: &Doc) -> String {
    match doc.analysis() {
        Ok((grid, diagram, sheet)) => shawline_render::poster(
            grid,
            diagram,
            Some(&shawline_render::glosses(grid, diagram, sheet)),
            &Poster { names: doc.definition_names(), ..Poster::default() },
        ),
        Err(errors) => lines(errors),
    }
}

fn gloss_doc(doc: &Doc) -> String {
    match doc.analysis() {
        Ok((grid, diagram, sheet)) => shawline_render::glosses(grid, diagram, sheet)
            .words()
            .iter()
            .map(|g| format!("{g}\n"))
            .collect(),
        Err(errors) => lines(errors),
    }
}

/// Program stdout, or `error ROW:COL CODE` (SPEC §9).
fn out_doc(doc: &Doc) -> String {
    match doc.run() {
        None => "static errors\n".to_owned(),
        Some(Ok(values)) => values.iter().map(|v| format!("{v}\n")).collect(),
        Some(Err(e)) => format!("error {} {}\n", e.at, e.code),
    }
}

/// `ROW:COL CODE` per line, the `.check` format.
fn lines(diagnostics: &[Diagnostic]) -> String {
    diagnostics.iter().map(|d| format!("{} {}\n", d.at, d.code)).collect()
}

fn with_diagram_doc(doc: &Doc, show: fn(&Diagram) -> String) -> String {
    match doc.diagram() {
        Some(diagram) => show(diagram),
        None => doc.diagnostics().iter().map(|e| format!("error {e}\n")).collect(),
    }
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// Every `.shaw` program under `dir`, sorted. Expected formatter output
/// (`*.fmt.shaw`, `*.fix.shaw`) is not itself a program.
pub fn programs(dir: &Path) -> Vec<PathBuf> {
    programs_with_files(dir).0
}

/// Like [`programs`], also returning all non-program file paths seen during
/// the same directory walk so callers can skip probing missing expectations.
pub fn programs_with_files(dir: &Path) -> (Vec<PathBuf>, HashSet<PathBuf>) {
    let mut found = Vec::new();
    let mut files = HashSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "shaw")
                && ![".fmt.shaw", ".fix.shaw"].iter().any(|e| path.to_string_lossy().ends_with(e))
            {
                found.push(path);
            } else {
                files.insert(path);
            }
        }
    }
    found.sort();
    (found, files)
}
