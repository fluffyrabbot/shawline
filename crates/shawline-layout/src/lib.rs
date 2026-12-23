//! Automatic layout: from a program's graph to a clean canonical drawing
//! (`shawline fmt --relayout`, Studio's Tidy, and the body Inline lays out).
//!
//! # Contract
//!
//! Lead-owned: the signatures and promises in this file, and in the module
//! docs of [`equiv`], [`generate`] and [`score`]. The bodies behind them may
//! change freely.
//!
//! [`relayout`] reads a valid sheet's structure and draws it again from
//! nothing. It keeps what the sheet means and nothing of where it was drawn:
//!
//! - **The program is the same.** The drawing's program equals the input's
//!   with positions erased ([`equiv::same_program`]): the same wiring, the
//!   same port order, and the same evaluation order (SPEC §10), so a run
//!   prints the same output or fails with the same code at the same node.
//! - **The drawing is canonical.** Formatting it changes nothing, and it has
//!   no diagnostics beyond the input's warnings.
//! - **Words stay.** Each definition, node, inline node, constant, port name,
//!   guard and comment keeps its text. An inline node stays inline and a
//!   boxed `𐑯𐑦𐑤` stays boxed.
//! - **Definitions keep their order,** stacked top to bottom with one blank
//!   line between top-level items. A top-level comment stays above the
//!   definition that follows it.
//!
//! Every drawing is checked before it is returned. A drawing that fails a
//! check is never returned: the layout refuses instead ([`RefusalKind`]).

mod draw;
pub mod equiv;
pub mod generate;
mod inline;
mod model;
mod place;
pub mod score;
#[cfg(test)]
mod tests;

use std::fmt;

use shawline_doc::Doc;
use shawline_grid::{Grid, Pos};
use shawline_shape::{Diagram, TextKind};
use shawline_syntax::ast::{Literal, Sheet};

pub use inline::inline;

/// The most nodes one scope (a definition body or a switch arm) may hold,
/// counting constants and inline nodes. Larger scopes are refused as
/// [`RefusalKind::TooLarge`].
pub const MAX_SCOPE_NODES: usize = 48;

/// The most nodes a whole sheet may hold, arms included.
pub const MAX_SHEET_NODES: usize = 400;

/// How deeply switches may nest inside one definition.
pub const MAX_DEPTH: usize = 6;

/// Why a sheet wasn't laid out. The sheet is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub kind: RefusalKind,
    /// A sentence any surface can show as is: it names the rule and a next
    /// step.
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefusalKind {
    /// The sheet has errors, so it has no program to lay out.
    Invalid,
    /// The cell named isn't what the edit needs: for [`inline`], a call of
    /// a definition on the sheet.
    Target,
    /// The sheet is larger than [`MAX_SCOPE_NODES`], [`MAX_SHEET_NODES`] or
    /// [`MAX_DEPTH`] allow.
    TooLarge,
    /// No drawing passed every check. A fault in the layout, never in the
    /// sheet.
    Failed,
}

impl RefusalKind {
    /// Its name in dumps and in JS: `invalid`, `target`, `too-large` or
    /// `failed`.
    pub const fn name(self) -> &'static str {
        match self {
            RefusalKind::Invalid => "invalid",
            RefusalKind::Target => "target",
            RefusalKind::TooLarge => "too-large",
            RefusalKind::Failed => "failed",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

/// A comment to keep in a drawing, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    /// The comment's text, from `※` on.
    pub text: String,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// On its own line above definition `n` (the index into
    /// `Sheet::definitions`), or after the last when `n` is their count.
    /// Comments with the same place keep their order.
    Before(usize),
    /// Inside definition `def`, beside the node `node` of its body (an index
    /// into `body.nodes`), or at the top of the body when `None`.
    Inside { def: usize, node: Option<usize> },
}

/// Lays out the valid sheet in `doc` from nothing (module docs).
pub fn relayout(doc: &Doc) -> Result<String, Refusal> {
    let invalid = || Refusal {
        kind: RefusalKind::Invalid,
        reason: "This sheet has errors, so it can't be laid out. Fix the errors first.".to_owned(),
    };
    if doc.has_errors() {
        return Err(invalid());
    }
    let (grid, diagram, sheet) = doc.analysis().map_err(|_| invalid())?;
    let program = doc.program().ok_or_else(invalid)?;
    let raw = raw(grid, diagram);
    let comments = comments(grid, diagram, sheet);
    let defs = model::defs(sheet, &raw);
    lay(&defs, &comments, program)
}

/// Draws `sheet` from its structure alone, with `comments`. The node
/// positions in `sheet` are read only for the evaluation order they give
/// (SPEC §10: dependency order, ties by the row-major order of words), so a
/// generated sheet may give any distinct positions. Checked as [`relayout`]
/// is, against `shawline_ir::lower(sheet)`.
pub fn draw(sheet: &Sheet, comments: &[Comment]) -> Result<String, Refusal> {
    let (program, diags) = shawline_ir::lower(sheet);
    let program = match program {
        Some(p) if !diags.iter().any(|d| d.severity() == shawline_grid::Severity::Error) => p,
        _ => {
            return Err(Refusal {
                kind: RefusalKind::Invalid,
                reason: "This sheet has errors, so it can't be laid out. Fix the errors first.".to_owned(),
            });
        }
    };
    let defs = model::defs(sheet, &|_, lit| model::literal_text(lit));
    lay(&defs, comments, &program)
}

/// Lays out `defs`, loosening the spacing until a drawing passes every
/// check.
fn lay(defs: &[model::Def], comments: &[Comment], program: &shawline_ir::ir::Program) -> Result<String, Refusal> {
    let total: usize = defs.iter().map(|d| model::count(&d.body)).sum();
    let widest = defs.iter().map(|d| model::widest(&d.body)).max().unwrap_or(0);
    let deepest = defs.iter().map(|d| model::depth(&d.body)).max().unwrap_or(0);
    if total > MAX_SHEET_NODES || widest > MAX_SCOPE_NODES || deepest > MAX_DEPTH {
        return Err(Refusal {
            kind: RefusalKind::TooLarge,
            reason: format!(
                "This sheet is too large to lay out: at most {MAX_SCOPE_NODES} nodes in a definition or arm, \
                 {MAX_SHEET_NODES} in a sheet, and switches {MAX_DEPTH} deep. Move part of a definition into one of its own first (Make definition, in Studio)."
            ),
        });
    }
    let mut spacing = place::Spacing::TIGHT;
    let mut last = String::new();
    for _ in 0..3 {
        match draw::sheet(defs, comments, spacing).map(finish) {
            Ok(text) => match check(&text, program) {
                Ok(()) => return Ok(text),
                Err(why) => {
                    if std::env::var_os("SHAWLINE_LAYOUT_DEBUG").is_some() {
                        eprintln!("-- failed ({why}):\n{text}");
                        if let Some(f) = Doc::new(text.as_str()).formatted() {
                            for (i, (a, b)) in text.lines().zip(f.lines()).enumerate() {
                                if a != b {
                                    eprintln!("-- line {}:\n   {a}\n-> {b}", i + 1);
                                }
                            }
                        }
                    }
                    last = why;
                }
            },
            Err(fault) => last = format!("{fault:?}"),
        }
        spacing = spacing.wider();
    }
    Err(Refusal {
        kind: RefusalKind::Failed,
        reason: format!(
            "Automatic layout couldn't draw this sheet ({last}), so nothing changed. This is a fault in Shawline, not in the sheet."
        ),
    })
}

/// The drawing as the formatter leaves it. The router keeps clear of
/// borders where it can, so a long wire on the row by a border may take a
/// detour the formatter straightens.
pub(crate) fn finish(text: String) -> String {
    match Doc::new(text.as_str()).formatted() {
        Some(f) if f != text => f.to_owned(),
        _ => text,
    }
}

/// Every check a drawing must pass before it is returned.
pub(crate) fn check(text: &str, program: &shawline_ir::ir::Program) -> Result<(), String> {
    let doc = Doc::new(text);
    if let Some(d) = doc.diagnostics().iter().find(|d| d.severity() == shawline_grid::Severity::Error) {
        return Err(format!("{} {} at {}", d.code, d.message, d.at));
    }
    if doc.formatted() != Some(text) {
        return Err("not canonical".to_owned());
    }
    let drawn = doc.program().ok_or("no program")?;
    equiv::same_program(program, drawn)
}

/// How a literal or guard is written in `grid`: its cells, as drawn.
pub(crate) fn raw<'a>(grid: &'a Grid, diagram: &'a Diagram) -> impl Fn(Pos, &Literal) -> String + 'a {
    move |at: Pos, lit: &Literal| -> String {
        diagram
            .texts
            .iter()
            .find(|t| t.pos == at)
            .map(|t| (0..t.width).map(|k| grid.get(Pos::new(at.row, at.col + k))).collect())
            .unwrap_or_else(|| model::literal_text(lit))
    }
}

/// The node of `body` nearest `at`, measured to its box. Of two as near,
/// the one below: a comment describes what follows it.
fn nearest(body: &shawline_syntax::ast::Graph, at: Pos) -> Option<usize> {
    let gap = |lo: usize, hi: usize, x: usize| if x < lo { lo - x } else { x.saturating_sub(hi) };
    (0..body.nodes.len()).min_by_key(|&i| {
        let r = body.nodes[i].rect;
        (gap(r.top, r.bottom, at.row) + gap(r.left, r.right, at.col), r.bottom < at.row, i)
    })
}

/// The sheet's comments and where each belongs.
pub(crate) fn comments(grid: &Grid, diagram: &Diagram, sheet: &Sheet) -> Vec<Comment> {
    let mut out = Vec::new();
    for t in diagram.texts.iter().filter(|t| t.kind == TextKind::Comment) {
        let text: String = (0..t.width).map(|k| grid.get(Pos::new(t.pos.row, t.pos.col + k))).collect();
        let text = text.trim_end().to_owned();
        let place = match sheet.definitions.iter().position(|d| d.rect.contains(t.pos)) {
            Some(def) => Place::Inside { def, node: nearest(&sheet.definitions[def].body, t.pos) },
            // Beside a definition's box it describes that definition;
            // otherwise the one below it.
            None => Place::Before(
                sheet
                    .definitions
                    .iter()
                    .position(|d| d.rect.top <= t.pos.row && t.pos.row <= d.rect.bottom)
                    .or_else(|| sheet.definitions.iter().position(|d| d.rect.top > t.pos.row))
                    .unwrap_or(sheet.definitions.len()),
            ),
        };
        out.push(Comment { text, place });
    }
    out
}
