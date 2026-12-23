//! How a drawing measures: bends, crossings and area, to compare a layout's
//! drawings with the hand-drawn corpus.
//!
//! Lead-owned contract: the signatures and promises here. The counts are
//! what SPEC §12's lints measure, summed rather than thresholded.

use shawline_doc::Doc;

/// One drawing's measures. Every count is over the whole sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    /// Rows and columns of the sheet's text, trailing blank lines excluded.
    pub rows: usize,
    pub cols: usize,
    /// The sum over definitions of their boxes' areas in cells.
    pub area: usize,
    /// Stroke cells that belong to wires.
    pub wire_cells: usize,
    /// Bends, counted once per corner cell of a wire.
    pub bends: usize,
    /// `┼` cells: two wires crossing.
    pub crossings: usize,
    /// The most bends on one path from a source to one of its arrowheads.
    pub worst_bends: usize,
    /// Lint diagnostics (`L001`–`L006`).
    pub lints: usize,
}

/// The measures of `doc`'s drawing, or `None` when its text has grid errors.
pub fn score(doc: &Doc) -> Option<Score> {
    let _ = doc;
    todo!("checker: score")
}
