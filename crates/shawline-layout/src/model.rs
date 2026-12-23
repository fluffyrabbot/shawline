//! A sheet's structure with its geometry dropped: what the layout draws.
//!
//! Each scope keeps its nodes ("items"), its wires as nets, and the
//! evaluation order the input's positions gave, turned into the pairwise
//! "comes first in row-major order" constraints a new drawing must keep
//! (SPEC §10).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use shawline_grid::Pos;
use shawline_syntax::ast::{Definition, Endpoint, Graph, Literal, Node, NodeKind, Sheet};

/// One definition to draw.
#[derive(Clone, Debug)]
pub(crate) struct Def {
    pub name: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub body: Scope,
}

/// A definition body or a switch arm.
#[derive(Clone, Debug)]
pub(crate) struct Scope {
    pub params: usize,
    pub results: usize,
    pub items: Vec<Item>,
    pub nets: Vec<Net>,
    /// Every item, in the order the input evaluates them (constants
    /// included, at their place in that order).
    pub order: Vec<usize>,
    /// `(a, b)`: in the drawing, `a`'s word must come before `b`'s in
    /// row-major order. `b` is never a constant.
    pub before: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub kind: Kind,
    pub inputs: usize,
    pub outputs: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    /// A boxed call: its word.
    Call(String),
    /// An inline node: its word.
    Inline(String),
    /// A constant: its text as drawn, delimiters included, and its value.
    Const(String, Literal),
    Switch(Vec<Arm>),
}

#[derive(Clone, Debug)]
pub(crate) struct Arm {
    /// The guard's text as drawn and its value, or `None` for the default
    /// arm.
    pub guard: Option<(String, Literal)>,
    pub scope: Scope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum End {
    Param(usize),
    Result(usize),
    In(usize, usize),
    Out(usize, usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Net {
    pub from: End,
    pub to: Vec<End>,
}

impl Item {
    pub fn is_const(&self) -> bool {
        matches!(self.kind, Kind::Const(..))
    }
}

/// How a literal's text is found: from the drawing, or written afresh.
pub(crate) type Raw<'a> = &'a dyn Fn(Pos, &Literal) -> String;

/// The text a literal is written as when there is no drawing to copy.
pub(crate) fn literal_text(lit: &Literal) -> String {
    match lit {
        Literal::Int(n) => n.to_string(),
        Literal::Text(t) => format!("«{t}»"),
        Literal::Nil => "𐑯𐑦𐑤".to_owned(),
    }
}

pub(crate) fn defs(sheet: &Sheet, raw: Raw<'_>) -> Vec<Def> {
    sheet.definitions.iter().map(|d| def(d, raw)).collect()
}

fn def(d: &Definition, raw: Raw<'_>) -> Def {
    Def {
        name: d.name.text.clone(),
        inputs: d.inputs.iter().map(|p| p.name.text.clone()).collect(),
        outputs: d.outputs.iter().map(|p| p.name.text.clone()).collect(),
        body: scope(&d.body, d.inputs.len(), d.outputs.len(), raw),
    }
}

fn end(e: Endpoint) -> End {
    match e {
        Endpoint::Param(i) => End::Param(i as usize),
        Endpoint::Result(i) => End::Result(i as usize),
        Endpoint::Input(n, k) => End::In(n, k as usize),
        Endpoint::Output(n, k) => End::Out(n, k as usize),
    }
}

/// Where `lower` takes a node's place in evaluation order from.
fn word(node: &Node) -> Pos {
    match &node.kind {
        NodeKind::Call(name) | NodeKind::Inline(name) => name.at,
        NodeKind::Switch(sw) => sw.selector,
        NodeKind::Const(_) => Pos::new(node.rect.top, node.rect.left),
    }
}

fn scope(g: &Graph, params: usize, results: usize, raw: Raw<'_>) -> Scope {
    let items: Vec<Item> = g
        .nodes
        .iter()
        .map(|n| Item {
            kind: match &n.kind {
                NodeKind::Call(name) => Kind::Call(name.text.clone()),
                NodeKind::Inline(name) => Kind::Inline(name.text.clone()),
                NodeKind::Const(lit) => Kind::Const(raw(Pos::new(n.rect.top, n.rect.left), lit), lit.clone()),
                NodeKind::Switch(sw) => Kind::Switch(
                    sw.arms
                        .iter()
                        .map(|a| Arm {
                            guard: a.guard.as_ref().map(|g| (raw(g.at, &g.value), g.value.clone())),
                            scope: scope(&a.body, a.params.len(), a.results.len(), raw),
                        })
                        .collect(),
                ),
            },
            inputs: n.inputs.len(),
            outputs: n.outputs.len(),
        })
        .collect();
    let nets: Vec<Net> = g
        .edges
        .iter()
        .map(|e| {
            let mut to: Vec<End> = e.to.iter().map(|&t| end(t)).collect();
            to.sort();
            Net { from: end(e.from), to }
        })
        .collect();
    let words: Vec<Pos> = g.nodes.iter().map(word).collect();
    let order = kahn(items.len(), &nets, |a| (words[a], a));
    let before = constraints(&items, &nets, &order);
    Scope { params, results, items, nets, order, before }
}

/// `d` renumbered so that nothing of where it was drawn is left (its arms
/// too), and each top-level item's new number. A layout drawn from it is
/// the same whatever drawing it was read from.
pub(crate) fn canonical_def(d: &Def) -> (Def, Vec<usize>) {
    let (body, perm) = canonical(&d.body);
    (Def { body, ..d.clone() }, perm)
}

/// `scope` with items in evaluation order, each constant right before its
/// first consumer (by the input it feeds there), and one net per source in
/// order of source; and each item's new number.
fn canonical(scope: &Scope) -> (Scope, Vec<usize>) {
    let n = scope.items.len();
    let mut rank = vec![0; n];
    for (i, &a) in scope.order.iter().enumerate() {
        rank[a] = i;
    }
    // A constant's place: its first consumer's rank and the input fed, or
    // past every item, by the result it feeds.
    let mut first: Vec<(usize, usize)> = vec![(usize::MAX, usize::MAX); n];
    for net in &scope.nets {
        if let End::Out(c, _) = net.from
            && scope.items[c].is_const()
        {
            for &t in &net.to {
                let place = match t {
                    End::In(b, k) => (rank[b], k),
                    End::Result(r) => (usize::MAX, r),
                    _ => continue,
                };
                first[c] = first[c].min(place);
            }
        }
    }
    let text = |c: usize| match &scope.items[c].kind {
        Kind::Const(t, _) => t.as_str(),
        _ => "",
    };
    let mut consts: Vec<usize> = (0..n).filter(|&c| scope.items[c].is_const()).collect();
    consts.sort_by(|&a, &b| first[a].cmp(&first[b]).then_with(|| text(a).cmp(text(b))));
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut next = consts.iter().peekable();
    for &a in scope.order.iter().filter(|&&a| !scope.items[a].is_const()) {
        while let Some(&&c) = next.peek()
            && first[c].0 <= rank[a]
        {
            order.push(c);
            next.next();
        }
        order.push(a);
    }
    order.extend(next);
    let mut perm = vec![0; n];
    for (i, &a) in order.iter().enumerate() {
        perm[a] = i;
    }
    let re = |e: End| match e {
        End::In(b, k) => End::In(perm[b], k),
        End::Out(a, k) => End::Out(perm[a], k),
        other => other,
    };
    let items: Vec<Item> = order
        .iter()
        .map(|&a| {
            let mut item = scope.items[a].clone();
            if let Kind::Switch(arms) = &mut item.kind {
                for arm in arms {
                    arm.scope = canonical(&arm.scope).0;
                }
            }
            item
        })
        .collect();
    let mut joined: std::collections::BTreeMap<End, Vec<End>> = std::collections::BTreeMap::new();
    for net in &scope.nets {
        joined.entry(re(net.from)).or_default().extend(net.to.iter().map(|&t| re(t)));
    }
    let nets: Vec<Net> = joined
        .into_iter()
        .map(|(from, mut to)| {
            to.sort();
            to.dedup();
            Net { from, to }
        })
        .collect();
    let order: Vec<usize> = (0..n).collect();
    let before = constraints(&items, &nets, &order);
    (Scope { params: scope.params, results: scope.results, items, nets, order, before }, perm)
}

/// Item-to-item successor lists.
pub(crate) fn successors(n: usize, nets: &[Net]) -> Vec<Vec<usize>> {
    let mut succ = vec![Vec::new(); n];
    for net in nets {
        if let End::Out(a, _) = net.from {
            for t in &net.to {
                if let End::In(b, _) = *t {
                    succ[a].push(b);
                }
            }
        }
    }
    succ
}

/// Dependency order, ties broken by the smallest `key` (SPEC §10).
pub(crate) fn kahn<K: Ord>(n: usize, nets: &[Net], key: impl Fn(usize) -> K) -> Vec<usize> {
    let succ = successors(n, nets);
    let mut indegree = vec![0usize; n];
    for s in &succ {
        for &b in s {
            indegree[b] += 1;
        }
    }
    let mut ready: BinaryHeap<_> = (0..n).filter(|&a| indegree[a] == 0).map(|a| Reverse((key(a), a))).collect();
    let mut order = Vec::with_capacity(n);
    while let Some(Reverse((_, a))) = ready.pop() {
        order.push(a);
        for &b in &succ[a] {
            indegree[b] -= 1;
            if indegree[b] == 0 {
                ready.push(Reverse((key(b), b)));
            }
        }
    }
    order
}

/// The pairs a drawing must keep in row-major order so that `lower` gives
/// `order` again.
///
/// Run the order over the items that aren't constants, as if every constant
/// were already evaluated. At each step the item taken must come before
/// every other item ready then, and so must each constant that feeds it
/// first: a constant taken late would hold its item back. A constant taken
/// early changes nothing, so nothing else constrains constants.
pub(crate) fn constraints(items: &[Item], nets: &[Net], order: &[usize]) -> Vec<(usize, usize)> {
    let n = items.len();
    let succ = successors(n, nets);
    let mut preds = vec![Vec::new(); n];
    for (a, s) in succ.iter().enumerate() {
        for &b in s {
            preds[b].push(a);
        }
    }
    let live: Vec<usize> = order.iter().copied().filter(|&a| !items[a].is_const()).collect();
    let mut done = vec![false; n];
    for a in 0..n {
        done[a] = items[a].is_const();
    }
    // The constant feeding each item that is that constant's first consumer.
    let mut first_fed: Vec<Vec<usize>> = vec![Vec::new(); n];
    let rank: Vec<usize> = {
        let mut r = vec![usize::MAX; n];
        for (i, &a) in live.iter().enumerate() {
            r[a] = i;
        }
        r
    };
    for (c, s) in succ.iter().enumerate() {
        if items[c].is_const()
            && let Some(&first) = s.iter().filter(|&&b| !items[b].is_const()).min_by_key(|&&b| rank[b])
        {
            first_fed[first].push(c);
        }
    }
    let mut out = Vec::new();
    for &a in &live {
        let ready: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&m| m != a && !done[m] && preds[m].iter().all(|&p| done[p]))
            .collect();
        for &m in &ready {
            out.push((a, m));
            for &c in &first_fed[a] {
                out.push((c, m));
            }
        }
        done[a] = true;
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Every item a scope holds, arms included.
pub(crate) fn count(scope: &Scope) -> usize {
    scope.items.len()
        + scope
            .items
            .iter()
            .map(|i| match &i.kind {
                Kind::Switch(arms) => arms.iter().map(|a| count(&a.scope)).sum(),
                _ => 0,
            })
            .sum::<usize>()
}

/// How deeply switches nest in a scope.
pub(crate) fn depth(scope: &Scope) -> usize {
    scope
        .items
        .iter()
        .map(|i| match &i.kind {
            Kind::Switch(arms) => 1 + arms.iter().map(|a| depth(&a.scope)).max().unwrap_or(0),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// The largest scope, arms included.
pub(crate) fn widest(scope: &Scope) -> usize {
    scope.items.len().max(
        scope
            .items
            .iter()
            .map(|i| match &i.kind {
                Kind::Switch(arms) => arms.iter().map(|a| widest(&a.scope)).max().unwrap_or(0),
                _ => 0,
            })
            .max()
            .unwrap_or(0),
    )
}
