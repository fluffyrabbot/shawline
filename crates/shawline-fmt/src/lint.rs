//! SPEC §12: the aesthetic lints `L001`–`L006`.

use std::collections::{BTreeSet, HashMap, VecDeque};

use shawline_grid::{Diagnostic, Dir, Grid, Pos};
use shawline_shape::stroke::{E, Kind, N, S, W};
use shawline_shape::{BoxShape, BoxStyle, Diagram, EndKind, PortKind, TextKind, Wire, WireEnd};

use crate::THRESHOLDS;

pub(crate) fn lint(grid: &Grid, diagram: &Diagram) -> Vec<Diagnostic> {
    lint_summary(grid, diagram).0
}

/// Reports the aesthetic lints `L001`–`L006` (SPEC §12), sorted by position,
/// together with the most bends on any wire path from a source to a sink.
pub fn lint_summary(grid: &Grid, diagram: &Diagram) -> (Vec<Diagnostic>, usize) {
    let mut found = Vec::new();
    mixed_style(diagram, &mut found);
    short_wires(diagram, &mut found);
    let worst_bends = bends(diagram, &mut found);
    definitions(grid, diagram, &mut found);
    padding(diagram, &mut found);
    found.sort_by(|a, b| (a.at, a.code).cmp(&(b.at, b.code)));
    (found, worst_bends)
}

/// L001: a box with some rounded and some square corners.
fn mixed_style(diagram: &Diagram, found: &mut Vec<Diagnostic>) {
    for b in diagram.boxes.iter().filter(|b| b.style == BoxStyle::Mixed) {
        let at = Pos::new(b.rect.top, b.rect.left);
        found.push(Diagnostic::new(at, "L001", "box mixes rounded and square corners"));
    }
}

/// L002: an arrowhead with no line cell before it. A definition's inputs
/// have nothing before them by design.
fn short_wires(diagram: &Diagram, found: &mut Vec<Diagnostic>) {
    let ports = diagram.boxes.iter().flat_map(|b| {
        b.ports
            .iter()
            .filter(move |p| p.kind == PortKind::Arrow && !(b.parent.is_none() && p.is_inward()))
            .map(|p| (p.pos, p.dir))
    });
    let free = diagram
        .wires
        .iter()
        .flat_map(|w| &w.ends)
        .filter(|e| e.kind == EndKind::Arrow)
        .map(|e| (e.pos, e.facing));
    let arrows: BTreeSet<(Pos, Dir)> = ports.chain(free).collect();
    for (pos, dir) in arrows {
        let before = pos.step(dir.opposite()).and_then(|p| diagram.strokes.get(p));
        let line = before
            .is_some_and(|s| s.kind == Kind::Crossing || (s.kind == Kind::Line && s.runs(dir)));
        if !line {
            found.push(Diagnostic::new(pos, "L002", "arrowhead with no line before it"));
        }
    }
}

/// L003: a wire that bends too often between a source and a sink. Returns the
/// most bends on any path from a source to a sink.
fn bends(diagram: &Diagram, found: &mut Vec<Diagnostic>) -> usize {
    let mut worst = 0;
    for (w, most) in diagram.wires.iter().zip(wire_bends(diagram)) {
        if let Some(n) = most {
            worst = worst.max(n);
            if n > THRESHOLDS.max_bends {
                let message = format!("wire bends {n} times between its source and a sink");
                found.push(Diagnostic::new(w.cells[0], "L003", message));
            }
        }
    }
    worst
}

/// For each wire, the most bends between one of its sources and one of
/// its sinks, counting a turn into or out of the ports at either end:
/// what `L003` holds to a limit, and what a layout's score counts. `None`
/// for a wire with no path from a source to a sink.
pub fn wire_bends(diagram: &Diagram) -> Vec<Option<usize>> {
    let arrow_dir: HashMap<Pos, (PortKind, Dir)> = diagram
        .boxes
        .iter()
        .flat_map(|b| b.ports.iter().map(|p| (p.pos, (p.kind, p.dir))))
        .collect();
    let most = |w: &Wire| {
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
        // Each search covers the whole wire, and a wire half drawn can have
        // many sources and no sink.
        if sinks.is_empty() {
            return None;
        }
        sources
            .iter()
            .filter_map(|s| Paths::from(diagram, w, s))
            .flat_map(|paths| sinks.iter().filter_map(move |k| paths.bends(k)))
            .max()
    };
    diagram.wires.iter().map(most).collect()
}

/// The paths through wire `w` from one of its sources, found breadth
/// first. A node is a cell of `w` and the directions it owns there; a
/// crossing is two nodes, one per axis, as in the tracer. Nodes are
/// numbered by their cell's place in `w.cells`, which is sorted, so no
/// table is keyed by cell.
struct Paths<'a> {
    diagram: &'a Diagram,
    w: &'a Wire,
    source: WireEnd,
    /// By node: whether the search reached it, and the node and step it
    /// was reached by. The source's node has no step.
    came: Vec<(bool, Option<(usize, Dir)>)>,
}

impl<'a> Paths<'a> {
    fn from(diagram: &'a Diagram, w: &'a Wire, source: &WireEnd) -> Option<Self> {
        let mut paths = Paths { diagram, w, source: *source, came: vec![(false, None); 2 * w.cells.len()] };
        let start = paths.node(source.pos, source.facing)?;
        paths.came[start.0].0 = true;
        let mut queue = VecDeque::from([start]);
        while let Some((n, p, mask)) = queue.pop_front() {
            for d in Dir::ALL.into_iter().filter(|d| mask & d.bit() != 0) {
                let joins = |q: &Pos| diagram.strokes.get(*q).is_some_and(|s| s.connects(d.opposite()));
                let Some(m) = p.step(d).filter(joins).and_then(|q| paths.node(q, d.opposite())) else {
                    continue;
                };
                if !paths.came[m.0].0 {
                    paths.came[m.0] = (true, Some((n, d)));
                    queue.push_back(m);
                }
            }
        }
        Some(paths)
    }

    /// The node of cell `p` that owns direction `d`, with its cell and the
    /// directions it owns.
    fn node(&self, p: Pos, d: Dir) -> Option<(usize, Pos, u8)> {
        let s = self.diagram.strokes.get(p)?;
        let mask = match (s.kind, d.is_horizontal()) {
            (Kind::Crossing, true) => E | W,
            (Kind::Crossing, false) => N | S,
            _ => s.conn,
        };
        // None for a stroke beside the wire that isn't one of its cells.
        let i = self.w.cells.binary_search(&p).ok()?;
        Some((2 * i + usize::from(mask == N | S), p, mask))
    }

    /// The bends on the path from the source to `sink`, counting a turn
    /// into or out of the ports at either end.
    fn bends(&self, sink: &WireEnd) -> Option<usize> {
        let goal = self.node(sink.pos, sink.facing)?.0;
        if !self.came[goal].0 {
            return None;
        }
        let mut moves = vec![sink.facing];
        let mut at = goal;
        while let (_, Some((prev, d))) = self.came[at] {
            moves.push(d);
            at = prev;
        }
        moves.push(self.source.facing.opposite());
        Some(moves.windows(2).filter(|m| m[0] != m[1]).count())
    }
}

/// L004 and L005, per definition: crossings and ink density.
fn definitions(grid: &Grid, diagram: &Diagram, found: &mut Vec<Diagnostic>) {
    let crossings: BTreeSet<Pos> =
        diagram.wires.iter().flat_map(|w| w.crossings.iter().copied()).collect();
    for (i, b) in diagram.boxes.iter().enumerate().filter(|(_, b)| b.parent.is_none()) {
        let r = b.rect;
        let at = name_pos(diagram, i, b);
        let crossed = crossings.iter().filter(|&&p| r.interior_contains(p)).count();
        if crossed > THRESHOLDS.max_crossings {
            let message = format!("{crossed} crossings in one definition");
            found.push(Diagnostic::new(at, "L004", message));
        }
        if r.bottom - r.top < 2 || r.right - r.left < 2 {
            continue;
        }
        let area = (r.bottom - r.top - 1) * (r.right - r.left - 1);
        let ink = (r.top + 1..r.bottom)
            .flat_map(|row| (r.left + 1..r.right).map(move |col| Pos::new(row, col)))
            .filter(|&p| grid.get(p) != ' ')
            .count();
        if ink * 100 > THRESHOLDS.max_ink_percent * area {
            let message = format!("interior is {}% ink", ink * 100 / area);
            found.push(Diagnostic::new(at, "L005", message));
        }
    }
}

/// L006: a node whose word is off-centre by more than centring requires.
fn padding(diagram: &Diagram, found: &mut Vec<Diagnostic>) {
    for (i, b) in diagram.boxes.iter().enumerate() {
        let is_switch = !b.dividers.is_empty() || b.ports.iter().any(|p| p.side == Dir::N);
        if b.parent.is_none() || is_switch {
            continue;
        }
        let held: Vec<_> = diagram.texts.iter().filter(|t| t.owner == Some(i)).collect();
        let [t] = held[..] else { continue };
        if t.kind == TextKind::Comment {
            continue;
        }
        let left = t.pos.col - b.rect.left - 1;
        let right = b.rect.right - (t.pos.col + t.width);
        if left.abs_diff(right) > THRESHOLDS.max_padding_skew {
            let message = format!("node padding is {left} left and {right} right");
            found.push(Diagnostic::new(t.pos, "L006", message));
        }
    }
}

/// Where a definition-wide lint points: the title's namer dot, or the
/// top-left corner of an untitled box.
fn name_pos(diagram: &Diagram, i: usize, b: &BoxShape) -> Pos {
    diagram
        .texts
        .iter()
        .find(|t| t.title_of == Some(i))
        .map_or(Pos::new(b.rect.top, b.rect.left), |t| t.pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(src: &str) -> Vec<(Pos, &'static str)> {
        let grid = Grid::parse(src).unwrap();
        let d = shawline_shape::recognize(&grid);
        lint(&grid, &d).into_iter().map(|d| (d.at, d.code)).collect()
    }

    #[test]
    fn clean_definition() {
        assert_eq!(
            codes(
                "╭─ ·𐑨𐑛 ──────╮\n│            │\n▶ 𐑯 ─────────▶ 𐑚\n│            │\n╰────────────╯\n"
            ),
            []
        );
    }

    #[test]
    fn mixed_box() {
        let src =
            "╭─ ·𐑨𐑛 ──────┐\n│            │\n▶ 𐑯 ─────────▶ 𐑚\n│            │\n╰────────────╯\n";
        assert_eq!(codes(src), [(Pos::new(0, 0), "L001")]);
    }

    #[test]
    fn arrowhead_without_line() {
        let src =
            "╭─ ·𐑨𐑛 ──────╮\n│            │\n│ 1 ▶ 𐑖 ──────▶ 𐑚\n│            │\n╰────────────╯\n";
        assert_eq!(codes(src), [(Pos::new(2, 4), "L002")]);
    }

    #[test]
    fn too_many_bends() {
        let src = concat!(
            "╭─ ·𐑨𐑛 ─────────╮\n",
            "│               │\n",
            "▶ 𐑯 ─┐ ┌─┐      │\n",
            "│    └─┘ └──────▶ 𐑚\n",
            "│               │\n",
            "╰───────────────╯\n",
        );
        assert_eq!(codes(src), [(Pos::new(2, 4), "L003")]);
    }

    #[test]
    fn too_many_crossings() {
        let src = concat!(
            "╭─ ·𐑨𐑛 ──────────╮\n",
            "│    1  2  3     │\n",
            "│    │  │  │     │\n",
            "▶ 𐑯 ─┼──┼──┼─────▶ 𐑚\n",
            "│    │  │  │     │\n",
            "│    ▼  ▼  ▼     │\n",
            "│                │\n",
            "╰────────────────╯\n",
        );
        let found = codes(src);
        assert!(found.contains(&(Pos::new(0, 3), "L004")), "{found:?}");
    }

    #[test]
    fn dense_ink() {
        let src = "╭─ ·𐑨𐑛 ─╮\n│1 ─────▶ 𐑚\n╰───────╯\n";
        assert_eq!(codes(src), [(Pos::new(0, 3), "L005")]);
    }

    #[test]
    fn asymmetric_padding() {
        let node = |row: &str| {
            format!(
                "╭─ ·𐑨𐑛 ────────────╮\n│     ┌─────┐      │\n▶ 𐑯 ──▶{row}├──────▶ 𐑚\n│     └─────┘      │\n╰──────────────────╯\n"
            )
        };
        assert_eq!(codes(&node("  𐑖  ")), []);
        assert_eq!(codes(&node(" 𐑖   ")), [(Pos::new(2, 8), "L006")]);
        let wide = "╭─ ·𐑨𐑛 ────────────╮\n│     ┌────┐       │\n▶ 𐑯 ──▶ 𐑖  ├───────▶ 𐑚\n│     └────┘       │\n╰──────────────────╯\n";
        assert_eq!(codes(wide), [], "centring is impossible in an even gap");
    }
}
