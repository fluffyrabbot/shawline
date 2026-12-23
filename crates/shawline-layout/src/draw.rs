//! Drawing: boxes and texts painted where placement put them, then every
//! wire routed with the shared router (`shawline-route`) and painted in
//! canonical glyphs.

use shawline_grid::{Dir, Pos};
use shawline_route::{CELL, CLEARANCE, Cell, Found, Miss, Start, TEE, Terrain, search, search_toward};

use crate::model::{Def, End, Kind, Scope};
use crate::place::{self, Laid, Shape, Spacing, SwitchShape, char_width};
use crate::{Comment, Place as CommentPlace};

const N: u8 = 1;
const E: u8 = 2;
const S: u8 = 4;
const W: u8 = 8;

fn bit(d: Dir) -> u8 {
    match d {
        Dir::N => N,
        Dir::E => E,
        Dir::S => S,
        Dir::W => W,
    }
}

fn glyph(dirs: u8) -> char {
    match dirs {
        x if x == E | W => '─',
        x if x == N | S => '│',
        x if x == S | E => '┌',
        x if x == S | W => '┐',
        x if x == N | E => '└',
        x if x == N | W => '┘',
        x if x == N | S | E => '├',
        x if x == N | S | W => '┤',
        x if x == E | W | S => '┬',
        x if x == E | W | N => '┴',
        _ => '┼',
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Occ {
    Free,
    Block,
    Wire { net: usize, dirs: u8, forced: bool },
    Cross,
}

/// Why a drawing failed.
#[derive(Debug)]
pub(crate) enum Fault {
    /// A wire found no path.
    NoPath,
    /// A wire's search ran out of budget.
    GaveUp,
}

impl From<shawline_route::Miss> for Fault {
    fn from(m: shawline_route::Miss) -> Self {
        match m {
            shawline_route::Miss::NoPath => Fault::NoPath,
            shawline_route::Miss::GaveUp => Fault::GaveUp,
        }
    }
}

struct Canvas {
    chars: Vec<Vec<char>>,
    occ: Vec<Vec<Occ>>,
    scope: Vec<Vec<usize>>,
}

impl Canvas {
    fn new(rows: usize, cols: usize) -> Self {
        Canvas {
            chars: vec![vec![' '; cols]; rows],
            occ: vec![vec![Occ::Free; cols]; rows],
            scope: vec![vec![usize::MAX; cols]; rows],
        }
    }

    /// The budget for one wire's search: enough to visit every state of
    /// the canvas, a cell entered from each of four sides, straight on or
    /// not, so that a wire across a large definition isn't given up on
    /// while a route exists. At least `BUDGET`, and at most four times it,
    /// which bounds a search's time and memory. A search spends only what
    /// it needs, and one back to a source needs little (`toward_source`),
    /// so the cap is reached only on a canvas of over 200 000 cells.
    fn budget(&self) -> usize {
        let cells = self.occ.len() * self.occ.first().map_or(0, Vec::len);
        (8 * cells + 1).clamp(BUDGET, 4 * BUDGET)
    }

    fn put(&mut self, p: Pos, c: char) {
        self.chars[p.row][p.col] = c;
        self.occ[p.row][p.col] = Occ::Block;
    }

    fn text(&mut self, p: Pos, s: &str) {
        for (i, c) in s.chars().enumerate() {
            self.put(Pos::new(p.row, p.col + i), c);
        }
        // The spaces either side of a text keep wires from meeting it.
        if p.col > 0 {
            self.block(Pos::new(p.row, p.col - 1));
        }
        self.block(Pos::new(p.row, p.col + char_width(s)));
    }

    /// Under `SHAWLINE_LAYOUT_DEBUG`, prints the canvas with `marks` as `@`.
    fn dump(&self, why: &str, marks: &[Pos]) {
        if std::env::var_os("SHAWLINE_LAYOUT_DEBUG").is_none() {
            return;
        }
        eprintln!("-- {why}");
        for (r, row) in self.chars.iter().enumerate() {
            let line: String = row
                .iter()
                .enumerate()
                .map(|(c, &ch)| match self.occ[r][c] {
                    _ if marks.contains(&Pos::new(r, c)) => '@',
                    Occ::Wire { dirs, .. } if ch == ' ' => glyph(dirs),
                    Occ::Cross => '┼',
                    _ => ch,
                })
                .collect();
            eprintln!("{}", line.trim_end());
        }
    }

    fn block(&mut self, p: Pos) {
        if p.row < self.occ.len() && p.col < self.occ[0].len() && self.occ[p.row][p.col] == Occ::Free {
            self.occ[p.row][p.col] = Occ::Block;
        }
    }

    fn fill_scope(&mut self, top: usize, left: usize, bottom: usize, right: usize, id: usize) {
        for r in top..=bottom {
            for c in left..=right {
                self.scope[r][c] = id;
            }
        }
    }

    fn rows(&self) -> usize {
        self.chars.len()
    }

    fn cols(&self) -> usize {
        self.chars[0].len()
    }
}

/// A wire to route: where it starts, where it ends, in which scope.
struct Job {
    net: usize,
    scope: usize,
    /// The first cell of the wire, beside its source; it runs east.
    source: Pos,
    /// Further sources whose wires merge into it (a switch's arms).
    merges: Vec<Pos>,
    /// Each arrowhead's approach: the cell before it and the direction from
    /// that cell to the arrowhead.
    sinks: Vec<(Pos, Dir)>,
}

/// Everything placed, before wiring.
struct Builder {
    canvas: Canvas,
    jobs: Vec<Job>,
    next_scope: usize,
    next_net: usize,
    /// Constants drawn against a border: row, column and width.
    flush: Vec<(usize, usize, usize)>,
}

/// One definition's drawing: its box's rows, ready to stack, and its
/// constants drawn against a border (row, column, width).
pub(crate) struct Drawn {
    pub rows: Vec<String>,
    flush: Vec<(usize, usize, usize)>,
}

pub(crate) fn sheet(defs: &[Def], comments: &[Comment], spacing: Spacing) -> Result<String, Fault> {
    let mut out: Vec<String> = Vec::new();
    let push_item = |out: &mut Vec<String>, rows: Vec<String>| {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.extend(rows);
    };
    let mut drawn = Vec::with_capacity(defs.len());
    for (i, d) in defs.iter().enumerate() {
        let inside: Vec<(Option<usize>, &str)> = comments
            .iter()
            .filter_map(|c| match c.place {
                CommentPlace::Inside { def, node } if def == i => Some((node, c.text.as_str())),
                _ => None,
            })
            .collect();
        drawn.push(loosened(d, &inside, spacing)?);
    }
    // Definitions near the widest one's width are widened to it, so their
    // right borders line up.
    let width = |rows: &[String]| rows[0].chars().position(|c| c == '╮').unwrap_or(0);
    let widest = drawn.iter().map(|d| width(&d.rows)).max().unwrap_or(0);
    for d in &mut drawn {
        let w = width(&d.rows);
        if w < widest && w * 5 >= widest * 4 {
            widen(d, w, widest - w);
        }
    }
    for (i, rows) in drawn.into_iter().map(|d| d.rows).enumerate() {
        for c in comments.iter().filter(|c| c.place == CommentPlace::Before(i)) {
            push_item(&mut out, vec![c.text.clone()]);
        }
        push_item(&mut out, rows);
    }
    for c in comments.iter().filter(|c| c.place == CommentPlace::Before(defs.len())) {
        push_item(&mut out, vec![c.text.clone()]);
    }
    let mut text = out.join("\n");
    text.push('\n');
    Ok(text)
}

/// Moves a drawn definition's right border `by` cells right, from column
/// `at`: its top and bottom and the wires into its results grow, and a
/// constant against the border moves with it.
fn widen(d: &mut Drawn, at: usize, by: usize) {
    let last = d.rows.len() - 1;
    for (r, row) in d.rows.iter_mut().enumerate() {
        let mut chars: Vec<char> = row.chars().collect();
        if chars.len() <= at {
            continue;
        }
        let against = d.flush.iter().find(|&&(fr, c, w)| fr == r && c + w + 2 == at);
        let (cut, fill) = match against {
            Some(&(_, c, _)) => (c, ' '),
            None if r == 0 || r == last || chars[at] == '▶' => (at, '─'),
            None => (at, ' '),
        };
        chars.splice(cut..cut, std::iter::repeat_n(fill, by));
        *row = chars.into_iter().collect();
    }
}

/// Draws one definition at `spacing`, loosening only it, twice at most,
/// while a wire finds no path.
pub(crate) fn loosened(d: &Def, notes: &[(Option<usize>, &str)], mut spacing: Spacing) -> Result<Drawn, Fault> {
    // Drawn from its program alone, so a drawing laid out again is the same.
    let (d, perm) = crate::model::canonical_def(d);
    let mut notes: Vec<(Option<usize>, &str)> = notes.iter().map(|&(n, t)| (n.map(|i| perm[i]), t)).collect();
    notes.sort_by_key(|&(n, _)| n);
    let mut tries = 0;
    loop {
        match definition(&d, &notes, spacing) {
            // A wider spacing only lengthens a wire whose search gave up.
            Err(Fault::NoPath) if tries < 2 => {
                tries += 1;
                spacing = spacing.wider();
            }
            drawn => return drawn,
        }
    }
}

/// `notes` with the `k`th of those beside a node moved to the top of the
/// body wherever `moved(k)`.
fn to_top<'a>(notes: &[(Option<usize>, &'a str)], moved: impl Fn(usize) -> bool) -> Vec<(Option<usize>, &'a str)> {
    let mut k = 0;
    notes
        .iter()
        .map(|&(node, t)| {
            let node = node.filter(|_| {
                k += 1;
                !moved(k - 1)
            });
            (node, t)
        })
        .collect()
}

/// Draws one definition. Each note is a comment's text and the node of
/// the body it describes, if any.
fn definition(d: &Def, all_notes: &[(Option<usize>, &str)], spacing: Spacing) -> Result<Drawn, Fault> {
    let name_w = d.inputs.iter().map(|s| char_width(s)).max().unwrap_or(0);
    let reach = if d.inputs.is_empty() { 1 } else { 2 + name_w + 1 };
    let beside: Vec<(usize, &str)> = all_notes.iter().filter_map(|&(node, t)| node.map(|n| (n, t))).collect();
    let asked: Vec<(usize, usize)> = beside.iter().map(|&(n, t)| (n, char_width(t))).collect();
    let laid = place::scope(&d.body, reach, spacing, &asked);
    // A comment whose node can't take one goes at the top of the body, as
    // one with no node does, and the body is placed again without it: read
    // back, it describes no node.
    if laid.notes.iter().any(Option::is_none) {
        return definition(d, &to_top(all_notes, |k| laid.notes[k].is_none()), spacing);
    }
    let notes: Vec<&str> = all_notes.iter().filter(|(node, _)| node.is_none()).map(|&(_, t)| t).collect();
    // Comments inside the box take rows at the top of its body.
    let lead = if notes.is_empty() { 0 } else { notes.len() + 1 };
    let note_w = notes.iter().map(|s| char_width(s) + 3).max().unwrap_or(0);
    let width = laid.width.max(char_width(&d.name) + 7).max(note_w);
    let height = laid.height + lead + 4;
    let out_w = d.outputs.iter().map(|s| char_width(s) + 2).max().unwrap_or(0);
    let mut b = Builder {
        canvas: Canvas::new(height, width + 1 + out_w),
        jobs: Vec::new(),
        next_scope: 0,
        next_net: 0,
        flush: Vec::new(),
    };
    let cv = &mut b.canvas;
    // The box.
    cv.put(Pos::new(0, 0), '╭');
    cv.put(Pos::new(0, width), '╮');
    cv.put(Pos::new(height - 1, 0), '╰');
    cv.put(Pos::new(height - 1, width), '╯');
    for c in 1..width {
        cv.put(Pos::new(0, c), '─');
        cv.put(Pos::new(height - 1, c), '─');
    }
    for r in 1..height - 1 {
        cv.put(Pos::new(r, 0), '│');
        cv.put(Pos::new(r, width), '│');
    }
    let title = format!(" ·{} ", d.name);
    for (i, ch) in title.chars().enumerate() {
        cv.put(Pos::new(0, 2 + i), ch);
    }
    for (i, note) in notes.iter().enumerate() {
        cv.text(Pos::new(2 + i, 2), note);
    }
    let origin = Pos::new(2 + lead, 0);
    let scope_id = b.next_scope;
    b.next_scope += 1;
    b.canvas.fill_scope(1, 1, height - 2, width - 1, scope_id);
    // Ports.
    let mut param_sources = Vec::new();
    for (i, name) in d.inputs.iter().enumerate() {
        let r = origin.row + laid.param_rows[i];
        b.canvas.put(Pos::new(r, 0), '▶');
        b.canvas.text(Pos::new(r, 2), name);
        param_sources.push(Pos::new(r, 2 + char_width(name) + 1));
    }
    let mut result_sinks = Vec::new();
    for (i, name) in d.outputs.iter().enumerate() {
        let r = origin.row + laid.result_rows[i];
        b.canvas.put(Pos::new(r, width), '▶');
        b.canvas.text(Pos::new(r, width + 2), name);
        result_sinks.push((Pos::new(r, width - 1), Dir::E));
    }
    b.scope(&d.body, &laid, origin, scope_id, &param_sources, &result_sinks);
    for (&(_, text), at) in beside.iter().zip(&laid.notes) {
        if let Some((row, col)) = *at {
            b.canvas.text(Pos::new(origin.row + row, origin.col + col), text);
        }
    }
    b.wire()?;
    // A comment runs to the first stroke, so text to the right of a note
    // on its row would join it. Such a note goes to the top of the body.
    let clash = |k: usize| {
        let Some((row, col)) = laid.notes[k] else { return false };
        let row = &b.canvas.chars[origin.row + row];
        let next = row.iter().skip(origin.col + col + char_width(beside[k].1)).find(|&&c| c != ' ');
        next.is_some_and(|&c| !shawline_shape::stroke::is_stroke_char(c))
    };
    if (0..beside.len()).any(&clash) {
        return definition(d, &to_top(all_notes, clash), spacing);
    }
    let rows = b
        .canvas
        .chars
        .iter()
        .map(|r| r.iter().collect::<String>().trim_end().to_owned())
        .collect();
    Ok(Drawn { rows, flush: b.flush })
}

impl Builder {
    /// Paints a scope's items and queues its wires. `params` are the first
    /// cells of its parameters' wires; `results` its results' approaches.
    fn scope(
        &mut self,
        scope: &Scope,
        laid: &Laid,
        origin: Pos,
        scope_id: usize,
        params: &[Pos],
        results: &[(Pos, Dir)],
    ) {
        let at = |row: usize, col: usize| Pos::new(origin.row + row, origin.col + col);
        // Where each item's output wires start, and its inputs' approaches.
        let mut outs: Vec<Vec<(Pos, Vec<Pos>)>> = Vec::new();
        let mut ins: Vec<Vec<(Pos, Dir)>> = Vec::new();
        for (item, place) in scope.items.iter().zip(&laid.items) {
            let p = at(place.row, place.col);
            let (o, i) = match (&item.kind, &place.shape) {
                (Kind::Call(word), Shape::Call { width, height }) => {
                    self.node_box(p, *width, *height, word, item.inputs, item.outputs);
                    let o = (0..item.outputs).map(|k| (Pos::new(p.row + 1 + k, p.col + width), vec![])).collect();
                    let i = (0..item.inputs).map(|k| (Pos::new(p.row + 1 + k, p.col - 1), Dir::E)).collect();
                    (o, i)
                }
                (Kind::Inline(word), Shape::Inline { word: w }) => {
                    self.canvas.put(p, '▶');
                    self.canvas.text(Pos::new(p.row, p.col + 2), word);
                    (vec![(Pos::new(p.row, p.col + w + 3), vec![])], vec![(Pos::new(p.row, p.col - 1), Dir::E)])
                }
                (Kind::Const(text, _), Shape::Const { width, .. }) => {
                    // `1 ─▶`: the text, a space, and the result's approach.
                    let p = match place.flush {
                        Some(r) => {
                            let p = Pos::new(results[r].0.row, results[r].0.col - 1 - width);
                            self.flush.push((p.row, p.col, *width));
                            p
                        }
                        None => p,
                    };
                    self.canvas.text(p, text);
                    (vec![(Pos::new(p.row, p.col + width + 1), vec![])], vec![])
                }
                (Kind::Switch(arms), Shape::Switch(s)) => self.switch(p, arms, s),
                _ => unreachable!("an item's shape matches its kind"),
            };
            outs.push(o);
            ins.push(i);
        }
        for net in &scope.nets {
            let id = self.next_net;
            self.next_net += 1;
            let (source, merges) = match net.from {
                End::Param(i) => (params[i], vec![]),
                End::Out(a, k) => outs[a][k].clone(),
                _ => unreachable!("a wire starts at a source"),
            };
            let sinks: Vec<(Pos, Dir)> = net
                .to
                .iter()
                .map(|t| match *t {
                    End::Result(i) => results[i],
                    End::In(b, k) => ins[b][k],
                    _ => unreachable!("a wire ends at a sink"),
                })
                .collect();
            // A constant right before its arrowhead is one cell of wire.
            if let End::Out(a, _) = net.from
                && (matches!(laid.items[a].shape, Shape::Const { attached: true, .. }) || laid.items[a].flush.is_some())
            {
                let cell = sinks[0].0;
                self.canvas.chars[cell.row][cell.col] = '─';
                self.canvas.occ[cell.row][cell.col] = Occ::Wire { net: id, dirs: E | W, forced: true };
                continue;
            }
            self.jobs.push(Job { net: id, scope: scope_id, source, merges, sinks });
        }
    }

    fn node_box(&mut self, p: Pos, width: usize, height: usize, word: &str, ins: usize, outs: usize) {
        let cv = &mut self.canvas;
        let (r0, c0, r1, c1) = (p.row, p.col, p.row + height - 1, p.col + width - 1);
        cv.put(Pos::new(r0, c0), '┌');
        cv.put(Pos::new(r0, c1), '┐');
        cv.put(Pos::new(r1, c0), '└');
        cv.put(Pos::new(r1, c1), '┘');
        for c in c0 + 1..c1 {
            cv.put(Pos::new(r0, c), '─');
            cv.put(Pos::new(r1, c), '─');
        }
        for r in r0 + 1..r1 {
            let k = r - r0 - 1;
            cv.put(Pos::new(r, c0), if k < ins { '▶' } else { '│' });
            cv.put(Pos::new(r, c1), if k < outs { '├' } else { '│' });
        }
        for r in r0 + 1..r1 {
            for c in c0 + 1..c1 {
                cv.put(Pos::new(r, c), ' ');
            }
        }
        for (i, ch) in word.chars().enumerate() {
            cv.put(Pos::new(r0 + 1, c0 + 2 + i), ch);
        }
    }

    /// Paints a switch at `p` and lays out its arms. Returns its outputs'
    /// wire starts (the last arm's, with the others merging) and its
    /// inputs' approaches.
    #[allow(clippy::type_complexity)]
    fn switch(
        &mut self,
        p: Pos,
        arms: &[crate::model::Arm],
        s: &SwitchShape,
    ) -> (Vec<(Pos, Vec<Pos>)>, Vec<(Pos, Dir)>) {
        let (r0, c0, r1, c1) = (p.row, p.col, p.row + s.height - 1, p.col + s.width);
        {
            let cv = &mut self.canvas;
            cv.put(Pos::new(r0, c0), '┌');
            cv.put(Pos::new(r0, c1), '┐');
            cv.put(Pos::new(r1, c0), '└');
            cv.put(Pos::new(r1, c1), '┘');
            for c in c0 + 1..c1 {
                cv.put(Pos::new(r0, c), '─');
                cv.put(Pos::new(r1, c), '─');
            }
            for r in r0 + 1..r1 {
                cv.put(Pos::new(r, c0), '│');
                cv.put(Pos::new(r, c1), '│');
            }
            if let Some((g, _)) = &arms[0].guard {
                let title = format!(" {g} ");
                for (i, ch) in title.chars().enumerate() {
                    cv.put(Pos::new(r0, c0 + 2 + i), ch);
                }
            }
            cv.put(Pos::new(r0, c0 + s.sel), '▼');
        }
        let mut ins = vec![(Pos::new(r0 - 1, c0 + s.sel), Dir::S)];
        for (a, (laid, &top)) in s.arms.iter().zip(&s.arm_tops).enumerate() {
            let h = laid.height.max(1);
            if a > 0 {
                let d = r0 + top - 1;
                let cv = &mut self.canvas;
                cv.put(Pos::new(d, c0), '├');
                cv.put(Pos::new(d, c1), '┤');
                for c in c0 + 1..c1 {
                    cv.put(Pos::new(d, c), '┄');
                }
                if let Some((g, _)) = &arms[a].guard {
                    let title = format!(" {g} ");
                    for (i, ch) in title.chars().enumerate() {
                        cv.put(Pos::new(d, c0 + 2 + i), ch);
                    }
                }
            }
            let id = self.next_scope;
            self.next_scope += 1;
            self.canvas.fill_scope(r0 + top, c0 + 1, r0 + top + h - 1, c1 - 1, id);
            let origin = Pos::new(r0 + top, c0);
            let mut params = Vec::new();
            for &r in &laid.param_rows {
                let row = origin.row + r;
                self.canvas.put(Pos::new(row, c0), '▶');
                params.push(Pos::new(row, c0 + 1));
                ins.push((Pos::new(row, c0 - 1), Dir::E));
            }
            let mut results = Vec::new();
            for &r in &laid.result_rows {
                let row = origin.row + r;
                self.canvas.put(Pos::new(row, c1), '▶');
                results.push((Pos::new(row, c1 - 1), Dir::E));
            }
            self.scope(&arms[a].scope, laid, origin, id, &params, &results);
        }
        let outs = (0..s.arms[0].result_rows.len())
            .map(|k| {
                let rows: Vec<usize> = s.result_rows(k);
                let main = Pos::new(r0 + *rows.last().expect("an arm"), c1 + 1);
                let merges = rows[..rows.len() - 1].iter().map(|&r| Pos::new(r0 + r, c1 + 1)).collect();
                (main, merges)
            })
            .collect();
        (outs, ins)
    }

    /// Routes every queued wire: straight ones first, then the rest by
    /// length.
    fn wire(&mut self) -> Result<(), Fault> {
        let mut jobs = std::mem::take(&mut self.jobs);
        // Reserve each wire's first cell and every arrowhead's approach.
        for j in &jobs {
            for &p in std::iter::once(&j.source).chain(&j.merges) {
                self.canvas.occ[p.row][p.col] = Occ::Wire { net: j.net, dirs: W, forced: true };
            }
            for &(p, d) in &j.sinks {
                self.canvas.occ[p.row][p.col] = Occ::Wire { net: j.net, dirs: bit(d), forced: true };
            }
        }
        let span = |j: &Job| -> (usize, usize) {
            let bent = j.sinks.iter().filter(|(p, _)| p.row != j.source.row).count() + j.merges.len();
            let len: usize = j.sinks.iter().map(|(p, _)| p.row.abs_diff(j.source.row) + p.col.abs_diff(j.source.col)).sum();
            (bent, len)
        };
        jobs.sort_by_key(|j| (span(j), j.net));
        // A wire that finds no path is ripped up with everything routed so
        // far, and the wiring starts again with it among the first. A
        // search gives up only at the budget's cap, on a canvas of over
        // 200 000 cells: one rip-up may shorten its route, but more would
        // repeat that cost for little chance.
        let reserved = self.canvas.occ.clone();
        let mut first: Vec<usize> = Vec::new();
        let mut gave_up = false;
        for attempt in 0.. {
            let order: Vec<usize> = first.iter().copied().chain((0..jobs.len()).filter(|k| !first.contains(k))).collect();
            let mut failed = None;
            for &k in &order {
                if let Err(fault) = self.route(&jobs[k]) {
                    failed = Some((k, fault));
                    break;
                }
            }
            match failed {
                None => break,
                Some((_, fault)) if attempt == RETRIES || (gave_up && matches!(fault, Fault::GaveUp)) => {
                    return Err(fault);
                }
                Some((k, fault)) => {
                    gave_up |= matches!(fault, Fault::GaveUp);
                    self.canvas.occ = reserved.clone();
                    first.retain(|&f| f != k);
                    first.insert(0, k);
                }
            }
        }
        for r in 0..self.canvas.rows() {
            for c in 0..self.canvas.cols() {
                match self.canvas.occ[r][c] {
                    Occ::Wire { dirs, .. } => self.canvas.chars[r][c] = glyph(dirs),
                    Occ::Cross => self.canvas.chars[r][c] = '┼',
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn route(&mut self, j: &Job) -> Result<(), Fault> {
        // A branch level with the source goes first, straight. Otherwise
        // the one that reaches farthest from the source's row goes first,
        // as a spine for the others to join. If the others can't join it,
        // the nearest goes first instead, and then the sinks in reverse.
        let level = |p: Pos, d: Dir| p.row == j.source.row && d == Dir::E;
        let mut far = j.sinks.clone();
        far.sort_by_key(|&(p, d)| {
            (!level(p, d), std::cmp::Reverse(p.row.abs_diff(j.source.row)), p.col.abs_diff(j.source.col), p.row, p.col)
        });
        let mut near = j.sinks.clone();
        near.sort_by_key(|&(p, d)| (!level(p, d), p.row.abs_diff(j.source.row), p.col.abs_diff(j.source.col), p.row, p.col));
        let mut back = far.clone();
        back.reverse();
        let saved = self.canvas.occ.clone();
        let mut fault = Fault::NoPath;
        for (i, sinks) in [far, near, back].iter().enumerate() {
            if i > 0 && sinks.len() < 2 {
                break;
            }
            match self.route_in(j, sinks) {
                Ok(()) => return Ok(()),
                // Another order would search as far again; the rip-up in
                // `wire` tries once more.
                Err(Fault::GaveUp) => {
                    self.canvas.occ = saved;
                    return Err(Fault::GaveUp);
                }
                Err(f) => {
                    self.canvas.occ = saved.clone();
                    fault = f;
                }
            }
        }
        Err(fault)
    }

    /// Routes `j`'s branches to its sinks in the order given.
    fn route_in(&mut self, j: &Job, sinks: &[(Pos, Dir)]) -> Result<(), Fault> {
        let mut have_trunk = false;
        for &(start, toward) in sinks {
            if start == j.source {
                self.add_dirs(start, j.net, W | bit(toward));
                have_trunk = true;
                continue;
            }
            let heading = toward.opposite();
            let to_source = !have_trunk;
            let ground =
                Ground { canvas: &self.canvas, net: j.net, scope: j.scope, trunk: to_source.then_some(j.source) };
            let start_at = Start { pos: start, heading: Some(heading), straight: true };
            let found = if to_source {
                toward_source(&ground, start_at, j.source)
            } else {
                search(&ground, start_at, &mut self.canvas.budget())
            }
            .inspect_err(|m| {
                let near: Vec<String> = [j.source, start]
                    .iter()
                    .flat_map(|&p| {
                        std::iter::once(p).chain(Dir::ALL.iter().filter_map(move |&d| p.step(d)))
                    })
                    .map(|q| format!("{q:?}={:?}/{}", self.canvas.occ[q.row][q.col], self.canvas.scope[q.row][q.col]))
                    .collect();
                self.canvas.dump(
                    &format!(
                        "{m:?} from {start:?} to the source at {:?}, net {} scope {} trunk {have_trunk}: {}",
                        j.source,
                        j.net,
                        j.scope,
                        near.join(" ")
                    ),
                    &[start, j.source],
                )
            })?;
            self.add_dirs(start, j.net, bit(toward));
            self.lay(&found.path, j.net);
            if to_source {
                self.add_dirs(j.source, j.net, W);
                have_trunk = true;
            }
        }
        for &m in &j.merges {
            let ground = Ground { canvas: &self.canvas, net: j.net, scope: j.scope, trunk: None };
            let found = search(&ground, Start { pos: m, heading: Some(Dir::E), straight: true }, &mut self.canvas.budget())?;
            self.add_dirs(m, j.net, W);
            self.lay(&found.path, j.net);
        }
        Ok(())
    }

    /// Marks a found path as wire, joining each cell to the next.
    fn lay(&mut self, path: &[Pos], net: usize) {
        for w in path.windows(2) {
            let d = shawline_route::toward(w[0], w[1]);
            self.add_dirs(w[0], net, bit(d));
            self.add_dirs(w[1], net, bit(d.opposite()));
        }
    }

    fn add_dirs(&mut self, p: Pos, net: usize, dirs: u8) {
        let occ = &mut self.canvas.occ[p.row][p.col];
        *occ = match *occ {
            Occ::Wire { net: n, dirs: d, forced } if n == net => Occ::Wire { net, dirs: d | dirs, forced },
            Occ::Wire { dirs: d, .. } if d == E | W || d == N | S => Occ::Cross,
            Occ::Cross => Occ::Cross,
            _ => Occ::Wire { net, dirs, forced: false },
        };
    }
}

/// The least budget for one wire's search (`Canvas::budget`).
const BUDGET: usize = 400_000;

/// The extra cost of a tee right beside another.
const CROWDED: u32 = 10;

/// How many times the wiring starts again after a wire finds no path.
const RETRIES: usize = 8;

/// The route from `start` back to `source`, `ground`'s only goal, by the
/// two-pass search. In the crate's tests the plain search runs beside it,
/// and wherever that finds a route or finds none, both must agree on it
/// and the two-pass search must spend no more.
fn toward_source(ground: &Ground<'_>, start: Start, source: Pos) -> Result<Found, Miss> {
    let budget = ground.canvas.budget();
    let mut left = budget;
    let found = search_toward(ground, start, source, &mut left);
    #[cfg(test)]
    {
        let mut plain_left = budget;
        let plain = search(ground, start, &mut plain_left);
        if plain != Err(Miss::GaveUp) {
            assert_eq!(found, plain, "the two-pass search left the plain one's route from {start:?} to {source:?}");
            assert!(left >= plain_left, "the two-pass search spent more from {start:?} to {source:?}");
            SHADOWED.with(|n| n.set(n.get() + 1));
        }
    }
    found
}

#[cfg(test)]
thread_local! {
    /// Searches back to a source that were checked against the plain search.
    pub(crate) static SHADOWED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Ground<'a> {
    canvas: &'a Canvas,
    net: usize,
    scope: usize,
    /// For the first branch, the source cell it must reach heading west;
    /// later branches join the wire with a tee.
    trunk: Option<Pos>,
}

impl Terrain for Ground<'_> {
    fn cell(&self, p: Pos) -> Cell {
        if p.row >= self.canvas.rows() || p.col >= self.canvas.cols() || self.canvas.scope[p.row][p.col] != self.scope {
            return Cell::Blocked;
        }
        match self.canvas.occ[p.row][p.col] {
            Occ::Free => Cell::Free,
            Occ::Wire { net, dirs, forced: false } if net != self.net => {
                if dirs == E | W {
                    Cell::Line(true)
                } else if dirs == N | S {
                    Cell::Line(false)
                } else {
                    Cell::Blocked
                }
            }
            _ => Cell::Blocked,
        }
    }

    fn extra(&self, p: Pos) -> u32 {
        let mut near = 0;
        for d in Dir::ALL {
            if let Some(q) = p.step(d)
                && q.row < self.canvas.rows()
                && q.col < self.canvas.cols()
                && self.canvas.occ[q.row][q.col] != Occ::Free
            {
                near += 1;
            }
        }
        CLEARANCE * near
    }

    fn goal(&self, p: Pos, heading: Dir) -> Option<u32> {
        if p.row >= self.canvas.rows() || p.col >= self.canvas.cols() {
            return None;
        }
        if let Some(src) = self.trunk {
            return (p == src && heading == Dir::W).then_some(CELL);
        }
        match self.canvas.occ[p.row][p.col] {
            Occ::Wire { net, dirs, forced: false } if net == self.net => {
                // A straight cell or a corner gains a third arm: a tee.
                // Beside another tee it reads as a crossing, so it costs
                // more there.
                let arm = bit(heading.opposite());
                if dirs.count_ones() == 2 && dirs & arm == 0 {
                    let crowded = Dir::ALL.iter().any(|&d| {
                        dirs & bit(d) != 0
                            && p.step(d).is_some_and(|q| {
                                q.row < self.canvas.rows()
                                    && q.col < self.canvas.cols()
                                    && matches!(self.canvas.occ[q.row][q.col],
                                        Occ::Wire { net, dirs: e, .. } if net == self.net && e.count_ones() >= 3)
                            })
                    });
                    Some(TEE + CELL + if crowded { CROWDED } else { 0 })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

}
