//! How a drawing measures: bends, crossings and area, to compare a layout's
//! drawings with the hand-drawn corpus.
//!
//! Lead-owned contract: the signatures and promises here. The counts are
//! what SPEC §12's lints measure, summed rather than thresholded.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use shawline_doc::Doc;
use shawline_grid::{Dir, Grid, Pos};
use shawline_shape::stroke::{E, Kind, N, S, W};
use shawline_shape::{Diagram, EndKind, PortKind, Wire, WireEnd};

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
    let grid = doc.grid().ok()?;
    let diagram = doc.diagram()?;
    let (rows, cols) = extent(grid);
    let cells: BTreeSet<Pos> = diagram.wires.iter().flat_map(|w| w.cells.iter().copied()).collect();
    let crossings: BTreeSet<Pos> =
        diagram.wires.iter().flat_map(|w| w.crossings.iter().copied()).collect();
    let corner = |p: &&Pos| diagram.strokes.get(**p).is_some_and(|s| matches!(s.kind, Kind::Corner { .. }));
    Some(Score {
        rows,
        cols,
        area: diagram.boxes.iter().filter(|b| b.parent.is_none()).map(|b| b.rect.area()).sum(),
        wire_cells: cells.len(),
        bends: cells.iter().filter(corner).count(),
        crossings: crossings.len(),
        worst_bends: diagram.wires.iter().filter_map(|w| worst_path(diagram, w)).max().unwrap_or(0),
        lints: shawline_fmt::lint(grid, diagram).len(),
    })
}

/// Rows up to the last one with ink, and the widest of them without its
/// trailing spaces.
fn extent(grid: &Grid) -> (usize, usize) {
    let width = |row: usize| {
        let cells = grid.row(row);
        cells.iter().rposition(|&ch| ch != ' ').map_or(0, |i| i + 1)
    };
    let rows = (0..grid.height()).rev().find(|&r| width(r) > 0).map_or(0, |r| r + 1);
    (rows, (0..rows).map(width).max().unwrap_or(0))
}

/// The most bends between one of `w`'s sources and one of its sinks, as the
/// `L003` lint counts them: sources and sinks are classified the same way,
/// and a turn into or out of a port counts.
fn worst_path(diagram: &Diagram, w: &Wire) -> Option<usize> {
    let arrow_dir: HashMap<Pos, (PortKind, Dir)> = diagram
        .boxes
        .iter()
        .flat_map(|b| b.ports.iter().map(|p| (p.pos, (p.kind, p.dir))))
        .collect();
    let (mut sources, mut sinks) = (Vec::new(), Vec::new());
    for e in &w.ends {
        match e.kind {
            EndKind::Arrow => sinks.push(*e),
            EndKind::Port(p) => match arrow_dir.get(&p) {
                Some(&(PortKind::Arrow, d)) if d == e.facing => sinks.push(*e),
                Some(&(PortKind::Arrow, d)) if d == e.facing.opposite() => sources.push(*e),
                Some(&(PortKind::Tee, _)) => sources.push(*e),
                _ => {}
            },
            EndKind::Open if e.facing == Dir::W => sources.push(*e),
            _ => {}
        }
    }
    sources
        .iter()
        .flat_map(|s| sinks.iter().filter_map(move |k| path_bends(diagram, w, s, k)))
        .max()
}

/// The bends on the shortest path through `w` from `source` to `sink`,
/// counting a turn into or out of the ports at either end. The same walk as
/// `shawline-fmt`'s `L003`, which keeps its own private.
fn path_bends(diagram: &Diagram, w: &Wire, source: &WireEnd, sink: &WireEnd) -> Option<usize> {
    let cells: HashSet<Pos> = w.cells.iter().copied().collect();
    // A crossing is two nodes, one per axis.
    let node = |p: Pos, d: Dir| -> Option<(Pos, u8)> {
        let s = diagram.strokes.get(p)?;
        let mask = match (s.kind, d.is_horizontal()) {
            (Kind::Crossing, true) => E | W,
            (Kind::Crossing, false) => N | S,
            _ => s.conn,
        };
        Some((p, mask))
    };
    let start = node(source.pos, source.facing)?;
    let goal = node(sink.pos, sink.facing)?;
    let mut came: HashMap<(Pos, u8), ((Pos, u8), Dir)> = HashMap::new();
    let mut queue = VecDeque::from([start]);
    let mut seen = HashSet::from([start]);
    while let Some(n @ (p, mask)) = queue.pop_front() {
        if n == goal {
            break;
        }
        for d in Dir::ALL.into_iter().filter(|d| mask & d.bit() != 0) {
            let Some(q) = p.step(d).filter(|q| cells.contains(q)) else {
                continue;
            };
            if !diagram.strokes.get(q).is_some_and(|s| s.connects(d.opposite())) {
                continue;
            }
            let Some(m) = node(q, d.opposite()) else {
                continue;
            };
            if seen.insert(m) {
                came.insert(m, (n, d));
                queue.push_back(m);
            }
        }
    }
    if !seen.contains(&goal) {
        return None;
    }
    let mut moves = vec![sink.facing];
    let mut at = goal;
    while let Some(&(prev, d)) = came.get(&at) {
        moves.push(d);
        at = prev;
    }
    moves.push(source.facing.opposite());
    Some(moves.windows(2).filter(|m| m[0] != m[1]).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(name: &str) -> Doc {
        let path = format!("{}/../../corpus/{name}", env!("CARGO_MANIFEST_DIR"));
        Doc::new(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
    }

    #[test]
    fn double() {
        // One fan-out wire turns once, `└`, on its way to 𐑐's second input.
        let s = score(&corpus("03-double.shaw")).unwrap();
        let want = Score {
            rows: 18,
            cols: 25,
            area: 8 * 23 + 7 * 23,
            wire_cells: 10 + 7 + 3 + 5,
            bends: 1,
            crossings: 0,
            worst_bends: 2,
            lints: 0,
        };
        assert_eq!(s, want);
    }

    #[test]
    fn fanout_cross() {
        // One wire crosses itself; its path to 𐑚 turns four times.
        let s = score(&corpus("15-fanout-cross.shaw")).unwrap();
        let want = Score {
            rows: 10,
            cols: 25,
            area: 10 * 23,
            wire_cells: 59,
            bends: 5,
            crossings: 1,
            worst_bends: 4,
            lints: 0,
        };
        assert_eq!(s, want);
    }

    #[test]
    fn lints_are_counted() {
        // One wire turns eight times: L003.
        let src = concat!(
            "╭─ ·𐑨𐑛 ──────────╮\n",
            "│                │\n",
            "▶ 𐑯 ─┐ ┌─┐       │\n",
            "│    └─┘ └─┐     │\n",
            "│          └─────▶ 𐑚\n",
            "│                │\n",
            "╰────────────────╯\n",
            "\n",
            "\n",
        );
        let s = score(&Doc::new(src)).unwrap();
        assert_eq!((s.rows, s.cols, s.area), (7, 20, 7 * 18));
        assert_eq!((s.bends, s.worst_bends, s.crossings), (8, 8, 0));
        assert_eq!(s.lints, 1);
    }

    #[test]
    fn grid_errors_have_no_score() {
        assert_eq!(score(&Doc::new("\t\n")), None);
    }
}
