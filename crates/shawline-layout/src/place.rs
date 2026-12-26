//! Placement: where every box, constant and port of a scope goes.
//!
//! A scope is laid out in layers, left to right, as a layered (Sugiyama)
//! drawing: items take the layer after their latest source; a wire that
//! spans layers holds a row in each layer it passes (a dummy); each layer is
//! ordered to cross few wires; then rows are chosen to keep evaluation order
//! (SPEC §10) and to make wires straight, and columns to leave each channel
//! room for its jogs. A switch is laid out bottom up: its arms first, each
//! as a scope of its own, then the switch as one box in its parent.
//!
//! Coordinates are relative to the scope: column 0 is its left border
//! (a definition's or a switch's) and row 0 its first content row.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap, HashSet};

use crate::model::{End, Item, Kind, Scope};

/// How loosely to lay out. A retry widens it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spacing {
    /// Blank rows between items stacked in a layer.
    pub gap: usize,
    /// Columns per wire that jogs in a channel.
    pub track: usize,
    /// Columns every channel has.
    pub base: usize,
}

impl Spacing {
    pub const TIGHT: Spacing = Spacing { gap: 1, track: 2, base: 3 };

    pub fn wider(self) -> Spacing {
        Spacing { gap: self.gap + 1, track: self.track + 1, base: self.base + 1 }
    }
}

/// A laid-out scope.
#[derive(Clone, Debug)]
pub(crate) struct Laid {
    /// The column of its right border.
    pub width: usize,
    /// Content rows.
    pub height: usize,
    pub param_rows: Vec<usize>,
    pub result_rows: Vec<usize>,
    pub items: Vec<Place>,
    /// Where each note asked for went (row, column of its `※`), or `None`
    /// when it belongs at the top of the body.
    pub notes: Vec<Option<(usize, usize)>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Place {
    /// The top-left cell of the item: a box's corner, an inline node's
    /// arrowhead, a constant's first cell.
    pub row: usize,
    pub col: usize,
    pub shape: Shape,
    /// A constant whose one wire runs straight to result `.0`: it sits
    /// right before the result's arrowhead, wherever the border is drawn.
    pub flush: Option<usize>,
}

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    /// A node box, `width` and `height` in cells.
    Call { width: usize, height: usize },
    /// `▶ word `: the arrowhead, a space, the word and a space.
    Inline { word: usize },
    /// A constant's text, `width` cells. `attached` when it sits right
    /// before the one arrowhead it feeds, as `0 ─▶`.
    Const { width: usize, attached: bool },
    Switch(Box<SwitchShape>),
}

#[derive(Clone, Debug)]
pub(crate) struct SwitchShape {
    /// The column of its right border, from its left border.
    pub width: usize,
    /// Rows from its top border to its bottom border, both included.
    pub height: usize,
    /// The selector's column.
    pub sel: usize,
    /// Each arm's first interior row, from the top border.
    pub arm_tops: Vec<usize>,
    pub arms: Vec<Laid>,
}

impl SwitchShape {
    /// Rows of the input slots after the selector, arm by arm.
    pub fn through_rows(&self) -> Vec<usize> {
        self.arms.iter().zip(&self.arm_tops).flat_map(|(a, &t)| a.param_rows.iter().map(move |r| t + r)).collect()
    }

    /// Rows of result ordinal `k` in each arm.
    pub fn result_rows(&self, k: usize) -> Vec<usize> {
        self.arms.iter().zip(&self.arm_tops).map(|(a, &t)| t + a.result_rows[k]).collect()
    }
}

pub(crate) fn char_width(s: &str) -> usize {
    s.chars().count()
}

/// The shape an item takes, before it is placed.
fn shape(item: &Item, attached: bool, spacing: Spacing) -> Shape {
    match &item.kind {
        Kind::Call(word) => Shape::Call {
            width: char_width(word) + 4,
            height: item.inputs.max(item.outputs).max(1) + 2,
        },
        Kind::Inline(word) => Shape::Inline { word: char_width(word) },
        Kind::Const(text, _) => Shape::Const { width: char_width(text), attached },
        Kind::Switch(arms) => Shape::Switch(Box::new(switch(arms, spacing))),
    }
}

fn switch(arms: &[crate::model::Arm], spacing: Spacing) -> SwitchShape {
    let laid: Vec<Laid> = arms.iter().map(|a| scope(&a.scope, 1, spacing, &[])).collect();
    let guard = |i: usize| arms[i].guard.as_ref().map_or(0, |(g, _)| char_width(g));
    let sel = if arms[0].guard.is_some() { guard(0) + 6 } else { 3 };
    let mut width = sel + 3;
    for (i, a) in laid.iter().enumerate() {
        width = width.max(a.width);
        if i > 0 && arms[i].guard.is_some() {
            width = width.max(guard(i) + 6);
        }
    }
    let mut arm_tops = Vec::new();
    let mut row = 1;
    for a in &laid {
        arm_tops.push(row);
        row += a.height.max(1) + 1;
    }
    let mut laid = laid;
    for a in &mut laid {
        a.width = width;
    }
    SwitchShape { width, height: row + 1 - 1, sel, arm_tops, arms: laid }
}

impl Shape {
    fn height(&self) -> usize {
        match self {
            Shape::Call { height, .. } => *height,
            Shape::Switch(s) => s.height,
            _ => 1,
        }
    }

    /// Columns from the item's left cell to the first cell of its output
    /// wires.
    fn reach(&self) -> usize {
        match self {
            Shape::Call { width, .. } => *width,
            Shape::Inline { word } => word + 3,
            Shape::Const { width, .. } => width + 1,
            Shape::Switch(s) => s.width + 1,
        }
    }

    /// The row of input slot `k`, from the item's top. A switch's selector
    /// (slot 0) is reached from two rows above its top.
    fn in_row(&self, k: usize) -> isize {
        match self {
            Shape::Call { .. } => 1 + k as isize,
            Shape::Switch(s) => {
                if k == 0 {
                    -2
                } else {
                    s.through_rows()[k - 1] as isize
                }
            }
            _ => 0,
        }
    }

    fn out_row(&self, k: usize) -> isize {
        match self {
            Shape::Call { .. } => 1 + k as isize,
            Shape::Switch(s) => *s.result_rows(k).last().expect("a switch has an arm") as isize,
            _ => 0,
        }
    }

    /// The row of the item's word (where evaluation order reads it).
    fn word_row(&self) -> isize {
        match self {
            Shape::Call { .. } => 1,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum V {
    Param(usize),
    Result(usize),
    Item(usize),
    /// A row held for net `.0` in a layer it passes.
    Dummy(usize),
    /// Note `.0`'s row, right above the node it describes.
    Note(usize),
}

struct Vert {
    v: V,
    layer: usize,
    height: usize,
    /// Its place in evaluation order, for ordering and ties.
    key: f64,
    is_switch: bool,
    /// For a switch under its selector's source: that source's vertex.
    under: Option<usize>,
}

/// One stretch of wire between neighbouring layers, as rows offset from
/// two vertices' tops.
#[derive(Clone, Copy, Debug)]
struct Seg {
    net: usize,
    a: usize,
    a_off: isize,
    b: usize,
    b_off: isize,
    weight: i64,
}

/// A constraint: `top[b] >= top[a] + w`.
#[derive(Clone, Copy, Debug)]
struct Gap {
    a: usize,
    b: usize,
    w: isize,
}

/// Lays out `scope`. `param_reach` is the column where its parameters'
/// wires start. Each note `(item, width)` gets a row of its own right
/// above that item, unless the item is a switch, whose selector comes
/// down from above.
pub(crate) fn scope(scope: &Scope, param_reach: usize, spacing: Spacing, notes: &[(usize, usize)]) -> Laid {
    let n = scope.items.len();
    // Constants that sit right before the one arrowhead they feed.
    let mut attached: Vec<Option<(usize, usize)>> = vec![None; n];
    for net in &scope.nets {
        if let End::Out(c, _) = net.from
            && scope.items[c].is_const()
            && let [End::In(b, k)] = net.to[..]
            && !(matches!(scope.items[b].kind, Kind::Switch(_)) && k == 0)
        {
            attached[c] = Some((b, k));
        }
    }
    let mut shapes: Vec<Shape> =
        scope.items.iter().enumerate().map(|(i, it)| shape(it, attached[i].is_some(), spacing)).collect();
    let rank: Vec<f64> = {
        let mut r = vec![0.0; n];
        for (i, &a) in scope.order.iter().enumerate() {
            r[a] = i as f64;
        }
        r
    };

    // Layers: parameters in 0, items from 1 by their longest path, results
    // last. An attached constant sits in its consumer's channel, so it
    // pushes nothing right. A switch whose selector comes from an item, and
    // whose other inputs all come from earlier layers, sits in that item's
    // layer below it, so the selector drops straight into its ▼.
    let succ = crate::model::successors(n, &scope.nets);
    let mut feeds: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut to_result = vec![false; n];
    for net in &scope.nets {
        if let End::Out(a, _) = net.from
            && attached[a].is_none()
        {
            for t in &net.to {
                match *t {
                    End::In(b, k) => feeds[b].push((a, k)),
                    End::Result(_) => to_result[a] = true,
                    _ => {}
                }
            }
        }
    }
    let is_switch = |a: usize| matches!(shapes[a], Shape::Switch(_));
    let mut layer = vec![1usize; n];
    let mut under: Vec<Option<usize>> = vec![None; n];
    for &b in &scope.order {
        if attached[b].is_some() {
            continue;
        }
        let mut other = 1;
        let mut sel = None;
        for &(a, k) in &feeds[b] {
            if k == 0 && is_switch(b) {
                sel = Some(a);
            } else {
                other = other.max(layer[a] + 1);
            }
        }
        layer[b] = match sel {
            Some(a) if other <= layer[a] => {
                under[b] = Some(a);
                layer[a]
            }
            Some(a) => other.max(layer[a] + 1),
            None => other,
        };
    }
    let mut last = (0..n).filter(|&a| attached[a].is_none()).map(|a| layer[a]).max().unwrap_or(0) + 1;
    // Sources move right, to just before their first consumer.
    for a in (0..n).rev() {
        if attached[a].is_some() || !feeds[a].is_empty() || under.contains(&Some(a)) {
            continue;
        }
        let first = succ[a].iter().map(|&b| layer[b]).chain(to_result[a].then_some(last)).min();
        if let Some(m) = first {
            layer[a] = layer[a].max(m.saturating_sub(1)).max(1);
        }
    }
    last = (0..n).filter(|&a| attached[a].is_none()).map(|a| layer[a]).max().unwrap_or(0) + 1;

    let mut verts: Vec<Vert> = Vec::new();
    let mut vid_param = Vec::new();
    for p in 0..scope.params {
        vid_param.push(verts.len());
        verts.push(Vert { v: V::Param(p), layer: 0, height: 1, key: p as f64, is_switch: false, under: None });
    }
    let mut vid_item = vec![usize::MAX; n];
    for a in 0..n {
        if attached[a].is_none() {
            vid_item[a] = verts.len();
            verts.push(Vert {
                v: V::Item(a),
                layer: layer[a],
                height: shapes[a].height(),
                key: rank[a],
                is_switch: matches!(shapes[a], Shape::Switch(_)),
                under: None,
            });
        }
    }
    // Notes on one node stack right above it, in their order.
    let mut note_vid: Vec<Option<usize>> = vec![None; notes.len()];
    let mut chains: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, &(item, _)) in notes.iter().enumerate() {
        let t = attached[item].map_or(item, |(b, _)| b);
        if matches!(shapes[t], Shape::Switch(_)) {
            continue;
        }
        note_vid[k] = Some(verts.len());
        chains.entry(vid_item[t]).or_default().push(verts.len());
        verts.push(Vert { v: V::Note(k), layer: layer[t], height: 1, key: rank[t] - 0.25, is_switch: false, under: None });
    }
    let ties: Vec<(usize, usize)> = chains
        .iter()
        .flat_map(|(&t, c)| c.windows(2).map(|w| (w[0], w[1])).chain(c.last().map(|&l| (l, t))))
        .collect();
    let mut vid_result = Vec::new();
    for r in 0..scope.results {
        vid_result.push(verts.len());
        verts.push(Vert { v: V::Result(r), layer: last, height: 1, key: r as f64, is_switch: false, under: None });
    }

    // Segments, with a dummy in every layer a net passes.
    let mut segs: Vec<Seg> = Vec::new();
    for (ni, net) in scope.nets.iter().enumerate() {
        let (src, src_off, src_layer, src_key) = match net.from {
            End::Param(p) => (vid_param[p], 0, 0, -1.0 + p as f64 * 0.01),
            End::Out(a, k) => {
                if attached[a].is_some() {
                    continue;
                }
                (vid_item[a], shapes[a].out_row(k), layer[a], rank[a])
            }
            _ => continue,
        };
        let sinks: Vec<(usize, isize, usize)> = net
            .to
            .iter()
            .map(|t| match *t {
                End::Result(r) => (vid_result[r], 0, last),
                End::In(b, k) => (vid_item[b], shapes[b].in_row(k), layer[b]),
                _ => unreachable!("a sink is a result or an input"),
            })
            .collect();
        let far = sinks.iter().map(|s| s.2).max().unwrap_or(src_layer);
        let mut chain = vec![(src, src_off)];
        for l in src_layer + 1..far {
            let d = verts.len();
            verts.push(Vert { v: V::Dummy(ni), layer: l, height: 1, key: src_key + 0.5, is_switch: false, under: None });
            let (pa, po) = *chain.last().expect("the chain starts at the source");
            segs.push(Seg { net: ni, a: pa, a_off: po, b: d, b_off: 0, weight: 1 });
            chain.push((d, 0));
        }
        for (b, b_off, l) in sinks {
            // A selector from the switch's own layer weighs nothing: it
            // comes down from above, never straight across.
            let (pa, po) = chain[l.saturating_sub(src_layer + 1)];
            // A parameter lines up with the first node it feeds rather than
            // with a long wire, so inputs stay near the top.
            let weight = if l == src_layer {
                0
            } else if src_layer == 0 && l == 1 && matches!(verts[b].v, V::Item(_)) {
                2
            } else {
                1
            };
            segs.push(Seg { net: ni, a: pa, a_off: po, b, b_off, weight });
        }
    }

    let layers_n = last + 1;
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); layers_n];
    for (i, v) in verts.iter().enumerate() {
        layers[v.layer].push(i);
    }
    for l in &mut layers {
        l.sort_by(|&a, &b| verts[a].key.total_cmp(&verts[b].key));
    }

    // Same-layer pairs evaluation order fixes: the first above the second.
    let vert_of = |a: usize| -> usize {
        match attached[a] {
            Some((b, _)) => vid_item[b],
            None => vid_item[a],
        }
    };
    for b in 0..n {
        if let Some(a) = under[b] {
            verts[vid_item[b]].under = Some(vid_item[a]);
        }
    }
    let mut above: HashSet<(usize, usize)> = ties.iter().copied().collect();
    for b in 0..n {
        if let Some(a) = under[b] {
            above.insert((vid_item[a], vid_item[b]));
        }
    }
    let before = crate::model::constraints(&scope.items, &scope.nets, &scope.order);
    for &(a, b) in &before {
        let (va, vb) = (vert_of(a), vert_of(b));
        if va != vb && verts[va].layer == verts[vb].layer {
            above.insert((va, vb));
        }
    }

    let ordered = order(&verts, &segs, layers.clone(), &above);
    // Notes go right above their nodes whatever the sweeps did, and a
    // switch right under its selector's source where that can be met.
    let seat = |layers: &[Vec<usize>], switches: bool| -> Vec<Vec<usize>> {
        layers
            .iter()
            .map(|l| {
                let mut rest: Vec<usize> = l.iter().copied().filter(|&v| !matches!(verts[v].v, V::Note(_))).collect();
                if switches {
                    for v in rest.clone() {
                        if let Some(p) = verts[v].under {
                            rest.retain(|&u| u != v);
                            let at = rest.iter().position(|&u| u == p).map_or(rest.len(), |i| i + 1);
                            rest.insert(at, v);
                        }
                    }
                }
                rest.iter().flat_map(|v| chains.get(v).into_iter().flatten().copied().chain([*v])).collect()
            })
            .collect()
    };
    let candidates = [seat(&ordered, true), seat(&ordered, false), seat(&layers, true), seat(&layers, false)];
    let mut tops = None;
    for candidate in candidates {
        let gaps = constraints(&verts, &candidate, &segs, &before, &shapes, &attached, &vert_of, spacing, &ties);
        if let Some(t) = solve(verts.len(), &gaps) {
            let straight =
                segs.iter().all(|s| s.weight <= 0 || t[s.a] as isize + s.a_off == t[s.b] as isize + s.b_off);
            let t = if straight {
                t
            } else {
                let t = compact(align(t, &gaps, &segs, verts.len()), &gaps, &segs, verts.len());
                let heights: Vec<usize> = verts.iter().map(|v| v.height).collect();
                settle(t, &gaps, &segs, &heights)
            };
            tops = Some((t, candidate));
            break;
        }
        // The last order (by evaluation order) is always solvable.
    }
    let (tops, layers) = tops.expect("ordering layers by evaluation order is always solvable");
    // A switch under its selector's source turns the selector down to the
    // right of everything from that source to the switch.
    for b in 0..n {
        let Some(p) = under[b] else { continue };
        let l = &layers[layer[b]];
        let (i, j) = (l.iter().position(|&v| v == vid_item[p]), l.iter().position(|&v| v == vid_item[b]));
        let (Some(i), Some(j)) = (i, j) else { continue };
        let need = l[i..j]
            .iter()
            .map(|&v| match verts[v].v {
                V::Item(a) => shapes[a].reach() + 1,
                V::Note(k) => notes[k].1 + 1,
                _ => 0,
            })
            .max()
            .unwrap_or(0);
        if let Shape::Switch(sw) = &mut shapes[b] {
            sw.sel = sw.sel.max(need);
            sw.width = sw.width.max(sw.sel + 3);
            for arm in &mut sw.arms {
                arm.width = sw.width;
            }
        }
    }
    if std::env::var_os("SHAWLINE_LAYOUT_DEBUG").is_some() {
        for (i, v) in verts.iter().enumerate() {
            eprintln!("vert {i} {:?} layer {} top {} height {}", v.v, v.layer, tops[i], v.height);
        }
        for s in &segs {
            eprintln!("seg net {} {}+{} -> {}+{} w{}", s.net, s.a, s.a_off, s.b, s.b_off, s.weight);
        }
    }

    // Columns.
    let jogs = |l: usize| -> usize {
        let mut nets: HashSet<usize> = HashSet::new();
        for s in &segs {
            if verts[s.b].layer == l && verts[s.a].layer != l {
                let ra = tops[s.a] as isize + s.a_off;
                let rb = tops[s.b] as isize + s.b_off;
                if ra != rb {
                    nets.insert(s.net);
                }
            }
        }
        nets.len()
    };
    let mut x = vec![0usize; layers_n];
    let mut reach = vec![0usize; layers_n];
    reach[0] = param_reach;
    for l in 1..layers_n {
        let consts = layers[l]
            .iter()
            .filter_map(|&v| match verts[v].v {
                V::Item(b) => Some(b),
                _ => None,
            })
            .flat_map(|b| (0..n).filter(|&c| attached[c].is_some_and(|(t, _)| t == b)).collect::<Vec<_>>())
            .map(|c| shapes[c].reach() + 1)
            .max()
            .unwrap_or(0);
        // A channel no wire bends in needs only a cell and the arrowhead,
        // unless a switch's arms merge in it.
        let merges = layers[l - 1].iter().any(|&v| matches!(verts[v].v, V::Item(a) if matches!(&shapes[a], Shape::Switch(sw) if sw.arms.len() > 1)));
        let jogged = jogs(l);
        let mut base = if jogged == 0 && !merges {
            if l == last { 3 } else { 2 }
        } else if l == last {
            spacing.base + 1
        } else {
            spacing.base
        };
        // An unused output keeps clear of the next box, so it doesn't read
        // as a broken wire.
        let unused = layers[l - 1].iter().any(|&v| match verts[v].v {
            V::Item(a) => (0..scope.items[a].outputs).any(|k| !scope.nets.iter().any(|net| net.from == End::Out(a, k))),
            _ => false,
        });
        if unused {
            base = base.max(4);
        }
        let tracks = spacing.track * jogged;
        let channel = (base + tracks).max(if consts > 0 { consts + 3 + tracks } else { 0 });
        x[l] = reach[l - 1] + channel;
        if l == 1 && scope.params == 0 {
            // Nothing comes in from the border: start two cells in, past a
            // constant's room.
            x[l] = 2 + consts;
        }
        // A free constant by the border reaches from there (below).
        let by_border = l == 1 && scope.params == 0;
        reach[l] = x[l]
            + layers[l]
                .iter()
                .map(|&v| match verts[v].v {
                    V::Item(a) if by_border && matches!(shapes[a], Shape::Const { .. }) => {
                        (2 + shapes[a].reach()).saturating_sub(x[l])
                    }
                    V::Item(a) => shapes[a].reach(),
                    // A free constant's note is drawn over it, by the border.
                    V::Note(k)
                        if by_border && attached[notes[k].0].is_none() && matches!(shapes[notes[k].0], Shape::Const { .. }) =>
                    {
                        (2 + notes[k].1 + 1).saturating_sub(x[l])
                    }
                    V::Note(k) => notes[k].1 + 1,
                    _ => 0,
                })
                .max()
                .unwrap_or(0);
    }
    let width = x[last];

    let height = verts
        .iter()
        .enumerate()
        .map(|(i, v)| match v.v {
            V::Dummy(_) | V::Param(_) | V::Result(_) | V::Note(_) => tops[i] + 1,
            _ => tops[i] + v.height,
        })
        .max()
        .unwrap_or(0);

    let mut items: Vec<Place> = Vec::with_capacity(n);
    for (a, sh) in shapes.iter().enumerate() {
        let (row, col) = match attached[a] {
            // With nothing coming in from the border, a free constant starts
            // where attached ones do, by the border.
            None if layer[a] == 1 && scope.params == 0 && matches!(sh, Shape::Const { .. }) => {
                (tops[vid_item[a]], 2)
            }
            None => (tops[vid_item[a]], x[layer[a]]),
            Some((b, k)) => {
                let vb = vid_item[b];
                let row = (tops[vb] as isize + shapes[b].in_row(k)) as usize;
                let Shape::Const { width, .. } = sh else { unreachable!("only constants attach") };
                (row, x[layer[b]] - 2 - width)
            }
        };
        // A constant feeding only a result on its own row moves up to the
        // border when no wire bends in the last channel to cross its way,
        // unless a comment above it would then describe another node.
        let to: Option<&[End]> = scope.nets.iter().find(|net| net.from == End::Out(a, 0)).map(|net| net.to.as_slice());
        let noted = notes.iter().any(|&(i, _)| i == a);
        let flush = match (sh, attached[a], to) {
            (Shape::Const { .. }, None, Some([End::Result(r)]))
                if !noted && layer[a] + 1 == last && jogs(last) == 0 && tops[vid_result[*r]] == row =>
            {
                Some(*r)
            }
            _ => None,
        };
        items.push(Place { row, col, shape: sh.clone(), flush });
    }
    // Over the node's own column, so a reader finds it right below.
    let notes = note_vid
        .iter()
        .zip(notes)
        .map(|(v, &(item, _))| v.map(|v| (tops[v], items[attached[item].map_or(item, |(b, _)| b)].col)))
        .collect();
    Laid {
        width,
        height,
        param_rows: vid_param.iter().map(|&v| tops[v]).collect(),
        result_rows: vid_result.iter().map(|&v| tops[v]).collect(),
        items,
        notes,
    }
}

/// Orders each layer to cross few wires: barycentre sweeps, keeping the
/// evaluation order's same-layer pairs and the fixed port order of the
/// first and last layers. Returns the best order seen.
fn order(verts: &[Vert], segs: &[Seg], mut layers: Vec<Vec<usize>>, above: &HashSet<(usize, usize)>) -> Vec<Vec<usize>> {
    let last = layers.len() - 1;
    let between = between(verts, segs, layers.len());
    let crossings = |layers: &[Vec<usize>]| {
        let idx = places(verts.len(), layers);
        between.iter().map(|list| crossed(&idx, list)).sum::<usize>()
    };
    let mut best = layers.clone();
    let mut best_cross = crossings(&layers);
    if best_cross == 0 {
        return best;
    }
    let mut layer_above: Vec<Vec<(usize, usize)>> = vec![Vec::new(); layers.len()];
    for &(u, v) in above {
        debug_assert_eq!(verts[u].layer, verts[v].layer);
        layer_above[verts[u].layer].push((u, v));
    }
    let mut pos = vec![f64::NAN; verts.len()];
    let mut sum = vec![0.0; verts.len()];
    let mut cnt = vec![0.0; verts.len()];
    let mut key = vec![0.0; verts.len()];
    let mut local = vec![usize::MAX; verts.len()];
    for round in 0..8 {
        let down = round % 2 == 0;
        for step in 1..last {
            let l = if down { step } else { last - step };
            let nb = if down { l - 1 } else { l + 1 };
            for (i, &v) in layers[nb].iter().enumerate() {
                pos[v] = i as f64;
            }
            for (i, &v) in layers[l].iter().enumerate() {
                sum[v] = 0.0;
                cnt[v] = 0.0;
                key[v] = i as f64;
            }
            let seg_list = if down { &between[l] } else { &between[l + 1] };
            for &s in seg_list {
                let (me, other, other_off) = if down { (s.b, s.a, s.a_off) } else { (s.a, s.b, s.b_off) };
                debug_assert_eq!(verts[me].layer, l);
                if !pos[other].is_nan() {
                    let height = verts[other].height.max(1) as f64 + 1.0;
                    sum[me] += pos[other] + (other_off.max(0) as f64) / height;
                    cnt[me] += 1.0;
                }
            }
            let len = layers[l].len().max(1) as f64;
            let nb_len = layers[nb].len().max(1) as f64;
            for &v in &layers[l] {
                if cnt[v] > 0.0 {
                    key[v] = sum[v] / cnt[v] * len / nb_len;
                }
            }
            layers[l] = constrained_sort(&layers[l], &key, &layer_above[l], &mut local);
            for &v in &layers[nb] {
                pos[v] = f64::NAN;
            }
        }
        let c = crossings(&layers);
        if c < best_cross {
            best_cross = c;
            best = layers.clone();
            if best_cross == 0 {
                return best;
            }
        }
    }
    transpose(verts.len(), &between, &mut best, above);
    best
}

/// Swaps neighbours within a layer while that removes crossings with the
/// layers either side, keeping every pair in `above` in order.
fn transpose(verts: usize, between: &[Vec<&Seg>], layers: &mut [Vec<usize>], above: &HashSet<(usize, usize)>) {
    let n = layers.len();
    if n < 3 {
        return;
    }
    let mut idx = places(verts, layers);
    for _ in 0..4 {
        let mut better = false;
        for l in 1..n - 1 {
            for i in 0..layers[l].len().saturating_sub(1) {
                let (u, v) = (layers[l][i], layers[l][i + 1]);
                if above.contains(&(u, v)) {
                    continue;
                }
                let was = crossed(&idx, &between[l]) + crossed(&idx, &between[l + 1]);
                idx.swap(u, v);
                let now = crossed(&idx, &between[l]) + crossed(&idx, &between[l + 1]);
                if now < was {
                    layers[l].swap(i, i + 1);
                    better = true;
                } else {
                    idx.swap(u, v);
                }
            }
        }
        if !better {
            break;
        }
    }
}

#[derive(Clone, Copy)]
struct OrdKey(f64);

impl PartialEq for OrdKey {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0).is_eq()
    }
}

impl Eq for OrdKey {}

impl PartialOrd for OrdKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrdKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// Sorts `layer` by `key`, keeping every same-layer pair in `edges` in order.
fn constrained_sort(layer: &[usize], key: &[f64], edges: &[(usize, usize)], local: &mut [usize]) -> Vec<usize> {
    if layer.len() < 2 {
        return layer.to_vec();
    }
    if edges.is_empty() {
        let mut out = layer.to_vec();
        out.sort_by(|&a, &b| key[a].total_cmp(&key[b]).then(a.cmp(&b)));
        return out;
    }
    for (i, &v) in layer.iter().enumerate() {
        local[v] = i;
    }
    let k = layer.len();
    let mut indeg = vec![0usize; k];
    let mut succ = vec![Vec::new(); k];
    for &(u, v) in edges {
        let (lu, lv) = (local[u], local[v]);
        debug_assert!(lu < k && lv < k);
        indeg[lv] += 1;
        succ[lu].push(lv);
    }
    let mut done = vec![false; k];
    let mut ready: BinaryHeap<Reverse<(OrdKey, usize, usize)>> = (0..k)
        .filter(|&i| indeg[i] == 0)
        .map(|i| Reverse((OrdKey(key[layer[i]]), layer[i], i)))
        .collect();
    let mut out = Vec::with_capacity(k);
    let mut next_unplaced = 0usize;
    while out.len() < k {
        let i = match ready.pop() {
            Some(Reverse((_, _, i))) => {
                if done[i] {
                    continue;
                }
                i
            }
            None => {
                while done[next_unplaced] {
                    next_unplaced += 1;
                }
                next_unplaced
            }
        };
        done[i] = true;
        out.push(layer[i]);
        for &j in &succ[i] {
            if !done[j] {
                indeg[j] -= 1;
                if indeg[j] == 0 {
                    ready.push(Reverse((OrdKey(key[layer[j]]), layer[j], j)));
                }
            }
        }
    }
    for &v in layer {
        local[v] = usize::MAX;
    }
    out
}

/// The segments between layers l-1 and l, by l.
fn between<'a>(verts: &[Vert], segs: &'a [Seg], layers: usize) -> Vec<Vec<&'a Seg>> {
    let mut between = vec![Vec::new(); layers];
    for s in segs.iter().filter(|s| verts[s.a].layer != verts[s.b].layer) {
        between[verts[s.b].layer].push(s);
    }
    between
}

/// Each of `verts` vertices' place in its layer.
fn places(verts: usize, layers: &[Vec<usize>]) -> Vec<usize> {
    let mut idx = vec![0; verts];
    for l in layers {
        for (i, &v) in l.iter().enumerate() {
            idx[v] = i;
        }
    }
    idx
}

/// Pairs of `list`'s segments, between the same two layers, that cross
/// with vertices at `idx`.
fn crossed(idx: &[usize], list: &[&Seg]) -> usize {
    let at = |s: &Seg| (idx[s.a] as f64 + s.a_off.max(0) as f64 * 0.01, idx[s.b] as f64 + s.b_off.max(0) as f64 * 0.01);
    let mut c = 0;
    for i in 0..list.len() {
        let a = at(list[i]);
        for t in &list[i + 1..] {
            let b = at(t);
            if (a.0 - b.0) * (a.1 - b.1) < 0.0 {
                c += 1;
            }
        }
    }
    c
}

#[allow(clippy::too_many_arguments)]
fn constraints(
    verts: &[Vert],
    layers: &[Vec<usize>],
    segs: &[Seg],
    before: &[(usize, usize)],
    shapes: &[Shape],
    attached: &[Option<(usize, usize)>],
    vert_of: &dyn Fn(usize) -> usize,
    spacing: Spacing,
    ties: &[(usize, usize)],
) -> Vec<Gap> {
    // A note sits on the row right above its node.
    let mut gaps: Vec<Gap> = ties.iter().flat_map(|&(a, b)| [Gap { a, b, w: 1 }, Gap { a: b, b: a, w: -1 }]).collect();
    for l in layers {
        for w in l.windows(2) {
            let (a, b) = (w[0], w[1]);
            if ties.contains(&(a, b)) {
                continue;
            }
            // Ports on a border may sit on consecutive rows.
            let ports = matches!((verts[a].v, verts[b].v), (V::Result(_), V::Result(_)) | (V::Param(_), V::Param(_)));
            // A wire on the top or bottom edge of a stack runs right along
            // the box next to it, as the router would draw it anyway.
            let edge = (matches!(verts[b].v, V::Dummy(_)) && l.last() == Some(&b) && matches!(verts[a].v, V::Item(_)))
                || (matches!(verts[a].v, V::Dummy(_)) && l.first() == Some(&a) && matches!(verts[b].v, V::Item(_)));
            let mut gap = if ports || edge { 0 } else { spacing.gap };
            if verts[b].is_switch && verts[b].under != Some(a) {
                gap += 2;
            }
            gaps.push(Gap { a, b, w: (verts[a].height + gap) as isize });
        }
    }
    // Evaluation order: the first word comes first in row-major order.
    let off = |a: usize| -> isize {
        match attached[a] {
            Some((b, k)) => shapes[b].in_row(k),
            None => shapes[a].word_row(),
        }
    };
    for &(a, b) in before {
        let (va, vb) = (vert_of(a), vert_of(b));
        if va == vb {
            continue;
        }
        let ka = (verts[va].layer, attached[a].is_none());
        let kb = (verts[vb].layer, true);
        let delta = if ka < kb { 0 } else { 1 };
        gaps.push(Gap { a: va, b: vb, w: off(a) - off(b) + delta });
    }
    // A selector's wire comes down from at least two rows above.
    for s in segs {
        if s.b_off == -2 && verts[s.b].is_switch {
            gaps.push(Gap { a: s.a, b: s.b, w: s.a_off + 2 });
        }
    }
    gaps
}

/// The smallest tops meeting every gap, or `None` if they conflict.
fn solve(n: usize, gaps: &[Gap]) -> Option<Vec<usize>> {
    let mut top = vec![0isize; n];
    for round in 0..=n + 1 {
        let mut changed = false;
        for g in gaps {
            let want = top[g.a] + g.w;
            if top[g.b] < want {
                top[g.b] = want;
                changed = true;
            }
        }
        if !changed {
            let min = top.iter().copied().min().unwrap_or(0);
            return Some(top.into_iter().map(|t| (t - min) as usize).collect());
        }
        if round == n + 1 {
            return None;
        }
    }
    None
}

/// Straightens wires: moves a vertex with everything below it (or above
/// it) whenever that lines up more wire than it bends, until nothing helps.
fn align(top: Vec<usize>, gaps: &[Gap], segs: &[Seg], n: usize) -> Vec<usize> {
    let mut top: Vec<isize> = top.into_iter().map(|t| t as isize).collect();
    let mut succ = vec![Vec::new(); n];
    let mut pred = vec![Vec::new(); n];
    for g in gaps {
        succ[g.a].push(g.b);
        pred[g.b].push(g.a);
    }
    let closure = |start: usize, next: &Vec<Vec<usize>>| -> Vec<bool> {
        let mut seen = vec![false; n];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(v) = stack.pop() {
            for &w in &next[v] {
                if !seen[w] {
                    seen[w] = true;
                    stack.push(w);
                }
            }
        }
        seen
    };
    // Rows may go above the first while straightening; they are shifted
    // back at the end.
    let row = |top: &[isize], v: usize, off: isize| top[v] + off;
    // Everything joined to `v` by straight wire, and whatever must move
    // with that to keep every gap: a chain moves as one.
    let adj = adjacency(segs, n);
    let closure_of = |top: &[isize], v: usize, next: &Vec<Vec<usize>>| -> Vec<bool> {
        let mut seen = vec![false; n];
        seen[v] = true;
        let mut stack = vec![v];
        while let Some(u) = stack.pop() {
            for &i in &adj[u] {
                let s = &segs[i];
                let w = if s.a == u { s.b } else { s.a };
                if !seen[w] && row(top, s.a, s.a_off) == row(top, s.b, s.b_off) {
                    seen[w] = true;
                    stack.push(w);
                }
            }
            for &w in &next[u] {
                if !seen[w] {
                    seen[w] = true;
                    stack.push(w);
                }
            }
        }
        seen
    };
    for _ in 0..200 {
        let mut best: Option<(i64, Vec<bool>, isize)> = None;
        for v in 0..n {
            let mut deltas: Vec<isize> = adj[v]
                .iter()
                .map(|&i| {
                    let s = &segs[i];
                    if s.a == v {
                        row(&top, s.b, s.b_off) - row(&top, v, s.a_off)
                    } else {
                        row(&top, s.a, s.a_off) - row(&top, v, s.b_off)
                    }
                })
                .filter(|&d| d != 0)
                .collect();
            deltas.sort_unstable();
            deltas.dedup();
            if deltas.is_empty() {
                continue;
            }
            let sets = [closure(v, &succ), closure(v, &pred), closure_of(&top, v, &succ), closure_of(&top, v, &pred)];
            for d in deltas {
                for set in if d > 0 { [&sets[0], &sets[2]] } else { [&sets[1], &sets[3]] } {
                let gain: i64 = segs
                    .iter()
                    .filter(|s| set[s.a] != set[s.b])
                    .map(|s| {
                        let before = (row(&top, s.a, s.a_off) - row(&top, s.b, s.b_off)).abs();
                        let (da, db) = (if set[s.a] { d } else { 0 }, if set[s.b] { d } else { 0 });
                        let after = (row(&top, s.a, s.a_off) + da - row(&top, s.b, s.b_off) - db).abs();
                        s.weight * ((before != 0) as i64 - (after != 0) as i64) * 4
                            + (before - after) as i64 * s.weight
                    })
                    .sum();
                let moved = set.iter().filter(|&&x| x).count() as i64;
                let score = gain * 8 - moved.min(8) - d.abs() as i64;
                if gain > 0 && best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, set.clone(), d));
                }
                }
            }
        }
        let Some((_, set, d)) = best else { break };
        for u in 0..n {
            if set[u] {
                top[u] += d;
            }
        }
    }
    let min = top.iter().copied().min().unwrap_or(0);
    top.into_iter().map(|t| (t - min) as usize).collect()
}

/// Closes the gaps straightening leaves: moves each vertex up, with every
/// vertex straight wire joins it to and everything that must stay below
/// them, as far as the gaps allow without bending one more wire.
/// Moves each set of rows joined by straight wires toward the rows its
/// bent wires come from, when that shortens them without bending more or
/// growing the drawing. A result left above its source comes back down to
/// it.
fn settle(top: Vec<usize>, gaps: &[Gap], segs: &[Seg], heights: &[usize]) -> Vec<usize> {
    let n = heights.len();
    let mut top: Vec<isize> = top.into_iter().map(|t| t as isize).collect();
    let adj = adjacency(segs, n);
    let at = |top: &[isize], s: &Seg| (top[s.a] + s.a_off, top[s.b] + s.b_off);
    let floor = top.iter().copied().min().unwrap_or(0);
    let ceiling = (0..n).map(|v| top[v] + heights[v] as isize).max().unwrap_or(0);
    for _ in 0..20 {
        let mut moved = false;
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&v| (std::cmp::Reverse(top[v]), v));
        for v in order {
            let mut set = vec![false; n];
            set[v] = true;
            let mut stack = vec![v];
            while let Some(u) = stack.pop() {
                for &i in &adj[u] {
                    let s = &segs[i];
                    let w = if s.a == u { s.b } else { s.a };
                    let (a, b) = at(&top, s);
                    if a == b && !set[w] {
                        set[w] = true;
                        stack.push(w);
                    }
                }
            }
            let members: Vec<usize> = (0..n).filter(|&u| set[u]).collect();
            let lo = members.iter().map(|&u| top[u]).min().unwrap_or(0);
            let hi = members.iter().map(|&u| top[u] + heights[u] as isize).max().unwrap_or(0);
            // How far the set may move down (+) or up (-).
            let down = gaps
                .iter()
                .filter(|g| set[g.a] && !set[g.b])
                .map(|g| top[g.b] - top[g.a] - g.w)
                .min()
                .unwrap_or(isize::MAX)
                .min(ceiling - hi);
            let up = gaps
                .iter()
                .filter(|g| !set[g.a] && set[g.b])
                .map(|g| top[g.b] - top[g.a] - g.w)
                .min()
                .unwrap_or(isize::MAX)
                .min(lo - floor);
            // Length is piecewise linear in the shift, so the best shift
            // straightens some wire with one end in the set, or is a bound.
            // Because `set` is closed over all straight segments, shifting it
            // uniformly never bends a straight segment.
            let boundary: Vec<&Seg> = segs.iter().filter(|s| s.weight > 0 && set[s.a] != set[s.b]).collect();
            let mut shifts: Vec<isize> = boundary
                .iter()
                .map(|s| {
                    let (a, b) = at(&top, s);
                    if set[s.a] { b - a } else { a - b }
                })
                .chain([down, -up])
                .filter(|&d| d != 0 && d <= down && -d <= up)
                .collect();
            shifts.sort_by_key(|d| (d.abs(), *d));
            shifts.dedup();
            let mut best: Option<(isize, isize)> = None;
            for d in shifts {
                let delta: isize = boundary
                    .iter()
                    .map(|s| {
                        let (a, b) = at(&top, s);
                        let (da, db) = (if set[s.a] { d } else { 0 }, if set[s.b] { d } else { 0 });
                        (a + da - b - db).abs() - (a - b).abs()
                    })
                    .sum();
                if delta < 0 && best.is_none_or(|(best_delta, _)| delta < best_delta) {
                    best = Some((delta, d));
                }
            }
            if let Some((_, d)) = best {
                for &u in &members {
                    top[u] += d;
                }
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let min = top.iter().copied().min().unwrap_or(0);
    top.into_iter().map(|t| (t - min) as usize).collect()
}

fn compact(top: Vec<usize>, gaps: &[Gap], segs: &[Seg], n: usize) -> Vec<usize> {
    let mut top: Vec<isize> = top.into_iter().map(|t| t as isize).collect();
    let mut succ = vec![Vec::new(); n];
    for g in gaps {
        succ[g.a].push(g.b);
    }
    let adj = adjacency(segs, n);
    let group = |top: &[isize], v: usize| -> Vec<bool> {
        let mut seen = vec![false; n];
        seen[v] = true;
        let mut stack = vec![v];
        while let Some(u) = stack.pop() {
            let straight = adj[u].iter().filter_map(|&i| {
                let s = &segs[i];
                let w = if s.a == u { s.b } else { s.a };
                (top[s.a] + s.a_off == top[s.b] + s.b_off).then_some(w)
            });
            for w in straight.chain(succ[u].iter().copied()) {
                if !seen[w] {
                    seen[w] = true;
                    stack.push(w);
                }
            }
        }
        seen
    };
    for _ in 0..20 {
        let floor = top.iter().copied().min().unwrap_or(0);
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&v| (top[v], v));
        let mut moved = false;
        for v in order {
            let set = group(&top, v);
            let slack = gaps
                .iter()
                .filter(|g| !set[g.a] && set[g.b])
                .map(|g| top[g.b] - top[g.a] - g.w)
                .min()
                .unwrap_or(isize::MAX)
                .min((0..n).filter(|&u| set[u]).map(|u| top[u] - floor).min().unwrap_or(0));
            if slack <= 0 {
                continue;
            }
            // `set` is closed over all straight segments, so shifting it up
            // by `slack` keeps every straight segment straight.
            for u in 0..n {
                if set[u] {
                    top[u] -= slack;
                }
            }
            moved = true;
        }
        if !moved {
            break;
        }
    }
    let min = top.iter().copied().min().unwrap_or(0);
    top.into_iter().map(|t| (t - min) as usize).collect()
}

/// Each vertex's segments, by index.
fn adjacency(segs: &[Seg], n: usize) -> Vec<Vec<usize>> {
    let mut adj = vec![Vec::new(); n];
    for (i, s) in segs.iter().enumerate() {
        adj[s.a].push(i);
        adj[s.b].push(i);
    }
    adj
}
