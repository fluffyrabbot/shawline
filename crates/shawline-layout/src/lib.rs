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
//!   no errors. It may have lints the input hadn't: a dense program may not
//!   fit the bend and crossing thresholds (PLAN's Lints row).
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

use std::collections::HashMap;
use std::fmt;

use shawline_doc::Doc;
use shawline_grid::{Grid, Pos};
use shawline_shape::{Diagram, TextKind};
use shawline_syntax::ast::{Literal, NodeKind, Sheet};

pub use inline::{inline, inline_doc};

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
    /// The sheet is drawn in a way the edit can't keep: for [`inline`],
    /// another definition on the rows of the caller or of the definition it
    /// would remove.
    Unsupported,
    /// No drawing passed every check. A fault in the layout, never in the
    /// sheet.
    Failed,
}

impl RefusalKind {
    /// Its name in dumps and in JS: `invalid`, `target`, `too-large`,
    /// `unsupported` or `failed`.
    pub const fn name(self) -> &'static str {
        match self {
            RefusalKind::Invalid => "invalid",
            RefusalKind::Target => "target",
            RefusalKind::TooLarge => "too-large",
            RefusalKind::Unsupported => "unsupported",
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

/// The refusal of a sheet with errors.
fn invalid() -> Refusal {
    Refusal {
        kind: RefusalKind::Invalid,
        reason: "This sheet has errors, so it can't be laid out. Fix the errors first.".to_owned(),
    }
}

/// Lays out the valid sheet in `doc` from nothing (module docs).
pub fn relayout(doc: &Doc) -> Result<String, Refusal> {
    relayout_doc(doc).map(|d| d.text().to_owned())
}

/// Like [`relayout`], returning the verified canonical [`Doc`].
pub fn relayout_doc(doc: &Doc) -> Result<Doc, Refusal> {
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
        _ => return Err(invalid()),
    };
    let defs = model::defs(sheet, &|_, lit| model::literal_text(lit));
    lay(&defs, comments, &program).map(|d| d.text().to_owned())
}

/// Lays out `defs`, loosening the spacing until a drawing passes every
/// check.
fn lay(defs: &[model::Def], comments: &[Comment], program: &shawline_ir::ir::Program) -> Result<Doc, Refusal> {
    if let Some(why) = too_large(defs, true) {
        return Err(Refusal { kind: RefusalKind::TooLarge, reason: format!("This sheet is too large to lay out: {why}") });
    }
    let expected = Expected { program, words: words(defs), comments: comments.iter().map(|c| c.text.clone()).collect() };
    settle(&expected, "Automatic layout couldn't draw this sheet", |spacing| draw::sheet(defs, comments, spacing))
}

/// Which of the layout's limits `defs`, drawn together, pass, as the end
/// of a sentence naming a next step, or `None` within them all. `sheet`
/// says they are the whole sheet rather than one definition redrawn.
pub(crate) fn too_large(defs: &[model::Def], sheet: bool) -> Option<String> {
    let make = "Move part of it into a definition of its own first (Make definition, in Studio).";
    for d in defs {
        let widest = model::widest(&d.body);
        if widest > MAX_SCOPE_NODES {
            return Some(format!(
                "·{} has {widest} nodes in one scope, and automatic layout draws at most {MAX_SCOPE_NODES} in a definition or arm. {make}",
                d.name
            ));
        }
        let depth = model::depth(&d.body);
        if depth > MAX_DEPTH {
            return Some(format!(
                "·{} nests switches {depth} deep, and automatic layout draws them at most {MAX_DEPTH} deep. {make}",
                d.name
            ));
        }
    }
    let total: usize = defs.iter().map(|d| model::count(&d.body)).sum();
    (total > MAX_SHEET_NODES).then(|| match defs {
        [d] if !sheet => {
            format!("·{} has {total} nodes, and automatic layout draws at most {MAX_SHEET_NODES} at once. {make}", d.name)
        }
        _ => format!(
            "the sheet has {total} nodes, and automatic layout draws at most {MAX_SHEET_NODES} at once. Move some definitions to a sheet of their own first."
        ),
    })
}

/// What a drawing must keep: the program, the words, and the comments.
pub(crate) struct Expected<'a> {
    pub program: &'a shawline_ir::ir::Program,
    pub words: Vec<String>,
    pub comments: Vec<String>,
}

/// Draws with `draw`, loosening the spacing until a drawing passes every
/// check. A wire with no path has had its definition loosened already, so
/// it ends the tries. `what` begins the refusal's sentence.
pub(crate) fn settle(
    expected: &Expected<'_>,
    what: &str,
    mut draw: impl FnMut(place::Spacing) -> Result<String, shawline_route::Miss>,
) -> Result<Doc, Refusal> {
    let failed = || Refusal {
        kind: RefusalKind::Failed,
        reason: format!("{what}, so nothing changed. This is a fault in Shawline, not in the sheet: please report the sheet."),
    };
    let mut spacing = place::Spacing::TIGHT;
    for _ in 0..3 {
        let doc = finish(draw(spacing).map_err(|_| failed())?);
        match check(&doc, expected) {
            Ok(()) => return Ok(doc),
            Err(why) => {
                if std::env::var_os("SHAWLINE_LAYOUT_DEBUG").is_some() {
                    eprintln!("-- failed ({why}):\n{}", doc.text());
                }
            }
        }
        spacing = spacing.wider();
    }
    Err(failed())
}

/// The drawing as the formatter leaves it, wrapped in a [`Doc`] without
/// seeding `formatted`. The router keeps clear of borders where it can, so a
/// long wire on the row by a border may take a detour the formatter
/// straightens.
pub(crate) fn finish(text: String) -> Doc {
    let doc = Doc::new(text);
    match doc.formatted() {
        Some(f) if f != doc.text() => Doc::new(f),
        _ => doc,
    }
}

/// Every check a drawing must pass before it is returned.
pub(crate) fn check(doc: &Doc, expected: &Expected<'_>) -> Result<(), String> {
    if let Some(d) = doc.diagnostics().iter().find(|d| d.severity() == shawline_grid::Severity::Error) {
        return Err(format!("{} {} at {}", d.code, d.message, d.at));
    }
    if doc.formatted() != Some(doc.text()) {
        return Err("not canonical".to_owned());
    }
    let drawn = doc.program().ok_or("no program")?;
    equiv::same_program(expected.program, drawn)?;
    let (grid, diagram, sheet) = doc.analysis().map_err(|_| "no sheet")?;
    if words(&model::defs(sheet, &raw(grid, diagram))) != expected.words {
        return Err("a word, port name or node's form changed".to_owned());
    }
    let mut kept: Vec<String> = diagram
        .texts
        .iter()
        .filter(|t| t.kind == TextKind::Comment)
        .map(|t| text_cells(grid, t.pos, t.width).trim_end().to_owned())
        .collect();
    let mut wanted = expected.comments.clone();
    kept.sort();
    wanted.sort();
    if kept != wanted {
        return Err("a comment was lost or joined to another".to_owned());
    }
    Ok(())
}

/// What the module docs promise stays of each definition, one fact per
/// line: its name and port names, and each scope's nodes in evaluation
/// order by form and word (constants by their text, in any order, since a
/// layout may move them in the order).
fn words<'a>(defs: impl IntoIterator<Item = &'a model::Def>) -> Vec<String> {
    fn scope(s: &model::Scope, depth: usize, out: &mut Vec<String>) {
        let pad = " ".repeat(depth);
        let mut consts: Vec<&str> = Vec::new();
        for &i in &s.order {
            match &s.items[i].kind {
                model::Kind::Call(w) => out.push(format!("{pad}box {w}")),
                model::Kind::Inline(w) => out.push(format!("{pad}inline {w}")),
                model::Kind::Const(text, _) => consts.push(text),
                model::Kind::Switch(arms) => {
                    out.push(format!("{pad}switch"));
                    for a in arms {
                        out.push(format!("{pad} arm {}", a.guard.as_ref().map_or("default", |g| g.0.as_str())));
                        scope(&a.scope, depth + 2, out);
                    }
                }
            }
        }
        consts.sort_unstable();
        out.extend(consts.into_iter().map(|c| format!("{pad}constant {c}")));
    }
    let mut out = Vec::new();
    for d in defs {
        out.push(format!("·{} ({}) -> ({})", d.name, d.inputs.join(" "), d.outputs.join(" ")));
        scope(&d.body, 1, &mut out);
    }
    out
}

fn text_cells(grid: &Grid, at: Pos, width: usize) -> String {
    (0..width).map(|k| grid.get(Pos::new(at.row, at.col + k))).collect()
}

/// How a literal or guard is written in `grid`: its cells, as drawn.
pub(crate) fn raw<'a>(grid: &'a Grid, diagram: &'a Diagram) -> impl Fn(Pos, &Literal) -> String + 'a {
    move |at: Pos, lit: &Literal| -> String {
        diagram
            .text_at(at)
            .map(|i| &diagram.texts[i])
            .filter(|t| t.pos == at)
            .map(|t| text_cells(grid, at, t.width))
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
    located(grid, diagram, sheet).into_iter().map(|(_, c)| c).collect()
}

/// The sheet's comments, each with the cell of its `※`.
pub(crate) fn located(grid: &Grid, diagram: &Diagram, sheet: &Sheet) -> Vec<(Pos, Comment)> {
    // Comments are in row-major order, so walking backwards resolves each
    // vertically stacked comment block's last row in O(1) per comment.
    let mut last_rows: HashMap<Pos, usize> = HashMap::new();
    for t in diagram.texts.iter().rev().filter(|t| t.kind == TextKind::Comment) {
        let last_row = last_rows.get(&Pos::new(t.pos.row + 1, t.pos.col)).copied().unwrap_or(t.pos.row);
        last_rows.insert(t.pos, last_row);
    }
    let mut out = Vec::new();
    for t in diagram.texts.iter().filter(|t| t.kind == TextKind::Comment) {
        let text = text_cells(grid, t.pos, t.width).trim_end().to_owned();
        let place = match sheet.definitions.iter().position(|d| d.rect.contains(t.pos)) {
            Some(def) => {
                // Comments on the rows right below, in the same column, are
                // one block with this one, which the last describes.
                let last = Pos::new(last_rows[&t.pos], t.pos.col);
                // A block two rows or more above every node is at the top
                // of the body, where a comment with no node is drawn.
                let body = &sheet.definitions[def].body;
                let top = body.nodes.iter().all(|n| n.rect.top >= last.row + 2);
                // The node right below the block's last row, counting an
                // inline node's arrowhead, two cells left of its word.
                let below = body.nodes.iter().position(|n| {
                    let left = if matches!(n.kind, NodeKind::Inline(_)) { n.rect.left.saturating_sub(2) } else { n.rect.left };
                    n.rect.top == last.row + 1 && (left..=n.rect.right).contains(&last.col)
                });
                Place::Inside { def, node: if top { None } else { below.or_else(|| nearest(body, last)) } }
            }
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
        out.push((t.pos, Comment { text, place }));
    }
    out
}
