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

pub mod equiv;
pub mod generate;
pub mod score;

use std::fmt;

use shawline_doc::Doc;
use shawline_syntax::ast::Sheet;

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
    /// The sheet is larger than [`MAX_SCOPE_NODES`], [`MAX_SHEET_NODES`] or
    /// [`MAX_DEPTH`] allow.
    TooLarge,
    /// No drawing passed every check. A fault in the layout, never in the
    /// sheet.
    Failed,
}

impl RefusalKind {
    /// Its name in dumps and in JS: `invalid`, `too-large` or `failed`.
    pub const fn name(self) -> &'static str {
        match self {
            RefusalKind::Invalid => "invalid",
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
    let _ = doc;
    todo!("lead: relayout")
}

/// Draws `sheet` from its structure alone, with `comments`. The node
/// positions in `sheet` are read only for the evaluation order they give
/// (SPEC §10: dependency order, ties by the row-major order of words), so a
/// generated sheet may give any distinct positions. Checked as [`relayout`]
/// is, against `shawline_ir::lower(sheet)`.
pub fn draw(sheet: &Sheet, comments: &[Comment]) -> Result<String, Refusal> {
    let _ = (sheet, comments);
    todo!("lead: draw")
}
