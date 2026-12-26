//! Inline: a call replaced by the body of the definition it calls, the
//! inverse of Studio's Extract. The caller is laid out afresh, since the
//! body rarely fits where the call was; every other definition keeps its
//! drawing.

use shawline_doc::Doc;
use shawline_grid::{Pos, Rect};
use shawline_syntax::ast::{
    self, Definition, Edge, Endpoint, Graph, Guard, Name, Node, NodeKind, PortDecl, Sheet,
};

use crate::model::{self, Arm, Def, End, Item, Kind, Net, Scope};
use crate::{Refusal, RefusalKind};

/// Where a node sits: its definition, the switch arms down to its scope
/// (`(switch item, arm)` pairs), and its index there.
struct Path {
    def: usize,
    arms: Vec<(usize, usize)>,
    item: usize,
}

fn target(reason: &str) -> Refusal {
    Refusal { kind: RefusalKind::Target, reason: reason.to_owned() }
}

/// Finds the call whose box or word holds `at`.
fn find(sheet: &Sheet, at: Pos) -> Option<Path> {
    fn walk(g: &Graph, at: Pos, arms: &mut Vec<(usize, usize)>) -> Option<usize> {
        for (i, n) in g.nodes.iter().enumerate() {
            match &n.kind {
                NodeKind::Call(_) | NodeKind::Inline(_) if n.rect.contains(at) => return Some(i),
                NodeKind::Switch(sw) if n.rect.contains(at) => {
                    for (a, arm) in sw.arms.iter().enumerate() {
                        arms.push((i, a));
                        if let Some(found) = walk(&arm.body, at, arms) {
                            return Some(found);
                        }
                        arms.pop();
                    }
                }
                _ => {}
            }
        }
        None
    }
    for (d, def) in sheet.definitions.iter().enumerate() {
        if def.rect.contains(at) {
            let mut arms = Vec::new();
            return walk(&def.body, at, &mut arms).map(|item| Path { def: d, arms, item });
        }
    }
    None
}

fn scope_ref<'a>(def: &'a Def, arms: &[(usize, usize)]) -> &'a Scope {
    let mut scope = &def.body;
    for &(item, arm) in arms {
        let Kind::Switch(list) = &scope.items[item].kind else { unreachable!("the path names a switch") };
        scope = &list[arm].scope;
    }
    scope
}

fn scope_at<'a>(def: &'a mut Def, arms: &[(usize, usize)]) -> &'a mut Scope {
    let mut scope = &mut def.body;
    for &(item, arm) in arms {
        let Kind::Switch(list) = &mut scope.items[item].kind else { unreachable!("the path names a switch") };
        scope = &mut list[arm].scope;
    }
    scope
}

/// `caller` with item `call` replaced by `callee`'s body, and where each
/// item of the two went: `(scope, caller items, callee items)`, `None` for
/// the call and for constants left with no wire.
fn splice(caller: &Scope, call: usize, callee: &Scope) -> (Scope, Vec<Option<usize>>, Vec<Option<usize>>) {
    let base = caller.items.len() - 1;
    let old = |i: usize| if i < call { i } else { i - 1 };
    let new = |i: usize| base + i;
    // What feeds each of the call's inputs, and who reads each output.
    let mut reads: Vec<Vec<End>> = vec![Vec::new(); caller.items[call].outputs];
    for net in &caller.nets {
        if let End::Out(a, k) = net.from
            && a == call
        {
            reads[k].extend(net.to.iter().copied());
        }
    }
    let outer = |e: End| -> End {
        match e {
            End::In(b, k) => End::In(old(b), k),
            End::Out(a, k) => End::Out(old(a), k),
            other => other,
        }
    };
    // A callee sink, as sinks of the new scope.
    let sinks_of = |e: End| -> Vec<End> {
        match e {
            End::In(b, k) => vec![End::In(new(b), k)],
            End::Result(j) => reads[j].iter().map(|&t| outer(t)).collect(),
            _ => unreachable!("a sink"),
        }
    };
    let mut nets: Vec<Net> = Vec::new();
    for net in &caller.nets {
        if matches!(net.from, End::Out(a, _) if a == call) {
            continue;
        }
        let mut to = Vec::new();
        for &t in &net.to {
            match t {
                End::In(b, k) if b == call => {
                    for cn in callee.nets.iter().filter(|cn| cn.from == End::Param(k)) {
                        for &ct in &cn.to {
                            to.extend(sinks_of(ct));
                        }
                    }
                }
                other => to.push(outer(other)),
            }
        }
        nets.push(Net { from: outer(net.from), to });
    }
    for cn in &callee.nets {
        let End::Out(a, k) = cn.from else { continue };
        let to: Vec<End> = cn.to.iter().flat_map(|&t| sinks_of(t)).collect();
        nets.push(Net { from: End::Out(new(a), k), to });
    }
    let mut items: Vec<Item> = caller.items.iter().enumerate().filter(|&(i, _)| i != call).map(|(_, it)| it.clone()).collect();
    items.extend(callee.items.iter().cloned());
    let mut order: Vec<usize> = Vec::new();
    for &a in &caller.order {
        if a == call {
            order.extend(callee.order.iter().map(|&b| new(b)));
        } else {
            order.push(old(a));
        }
    }
    // A wire left with no sink goes; so does a constant left with no wire.
    // An inline node needs a wire out, so one left without becomes a box.
    for net in &mut nets {
        net.to.sort();
        net.to.dedup();
    }
    let dropped: Vec<End> = nets.iter().filter(|n| n.to.is_empty()).map(|n| n.from).collect();
    nets.retain(|n| !n.to.is_empty());
    let mut gone: Vec<usize> = Vec::new();
    for from in dropped {
        // An output may run along two wires; one of them left keeps it.
        if let End::Out(a, _) = from
            && !nets.iter().any(|n| n.from == from)
        {
            match &items[a].kind {
                Kind::Const(..) => gone.push(a),
                Kind::Inline(w) => items[a].kind = Kind::Call(w.clone()),
                _ => {}
            }
        }
    }
    gone.sort_unstable();
    gone.dedup();
    let keep: Vec<usize> = (0..items.len()).filter(|i| !gone.contains(i)).collect();
    let map = |i: usize| keep.binary_search(&i).ok();
    let re = |e: End| match e {
        End::In(b, k) => End::In(map(b).expect("a kept item"), k),
        End::Out(a, k) => End::Out(map(a).expect("a kept item"), k),
        other => other,
    };
    let nets: Vec<Net> = nets.into_iter().map(|n| Net { from: re(n.from), to: n.to.into_iter().map(re).collect() }).collect();
    let items: Vec<Item> = keep.iter().map(|&i| items[i].clone()).collect();
    let order: Vec<usize> = order.into_iter().filter_map(map).collect();
    let callers = (0..caller.items.len()).map(|i| if i == call { None } else { map(old(i)) }).collect();
    let callees = (0..callee.items.len()).map(|b| map(new(b))).collect();
    (Scope { params: caller.params, results: caller.results, items, nets, order }, callers, callees)
}

/// Replaces the call at `at` (any cell of its box, or its word, in the
/// canonical text of `doc`) with the body of the definition it calls, lays
/// out the caller afresh, and removes the definition when nothing calls it
/// any more and it isn't `·𐑥𐑱𐑯`. Comments stay: those in the caller and in
/// a removed definition beside the node they describe, and those beside
/// either box on lines of their own.
pub fn inline(doc: &Doc, at: Pos) -> Result<String, Refusal> {
    inline_doc(doc, at).map(|d| d.text().to_owned())
}

/// Like [`inline`], returning the verified canonical [`Doc`].
pub fn inline_doc(doc: &Doc, at: Pos) -> Result<Doc, Refusal> {
    let invalid = || Refusal {
        kind: RefusalKind::Invalid,
        reason: "This sheet has errors, so nothing can be inlined. Fix the errors first.".to_owned(),
    };
    if doc.has_errors() {
        return Err(invalid());
    }
    let doc = doc.canonical().ok_or_else(invalid)?;
    let (grid, diagram, sheet) = doc.analysis().map_err(|_| invalid())?;
    let path = find(sheet, at).ok_or_else(|| target("Inline works on a node that calls a definition on this sheet. Select one of those nodes."))?;
    let raw = crate::raw(grid, diagram);
    let mut defs = model::defs(sheet, &raw);
    let name = match &scope_ref(&defs[path.def], &path.arms).items[path.item].kind {
        Kind::Call(w) | Kind::Inline(w) => w.clone(),
        _ => unreachable!("find returns calls"),
    };
    let callee = defs
        .iter()
        .position(|d| d.name == name)
        .ok_or_else(|| {
            target(&format!(
                "{name} is a primitive, so there is no drawing to put in its place. Inline works on a node that calls a definition on this sheet."
            ))
        })?;
    let (spliced, callers, callees) = splice(scope_ref(&defs[path.def], &path.arms), path.item, &defs[callee].body);
    let first = defs[callee].body.order.iter().find_map(|&b| callees[b]);
    *scope_at(&mut defs[path.def], &path.arms) = spliced;
    let still_called = defs.iter().any(|d| calls(&d.body, &name));
    let remove = !still_called && name != "𐑥𐑱𐑯" && callee != path.def;
    let caller = &defs[path.def];
    // Only the caller is drawn afresh, so only it is held to the limits.
    if let Some(why) = crate::too_large(std::slice::from_ref(caller), false) {
        return Err(Refusal {
            kind: RefusalKind::TooLarge,
            reason: format!("Inlining this call would make the result too large to lay out: {why}"),
        });
    }

    // Whole lines are replaced, so no other definition may share them.
    let rows = |d: usize| sheet.definitions[d].rect.top..=sheet.definitions[d].rect.bottom;
    let replaced: Vec<usize> = if remove { vec![path.def, callee] } else { vec![path.def] };
    let shares = |d: usize, e: usize| rows(d).start() <= rows(e).end() && rows(e).start() <= rows(d).end();
    if let Some(&r) = replaced.iter().find(|&&r| (0..sheet.definitions.len()).any(|d| d != r && shares(d, r))) {
        let whose = if r == path.def { "the caller's lines" } else { "the lines of the definition it removes" };
        return Err(Refusal {
            kind: RefusalKind::Unsupported,
            reason: format!(
                "Inline redraws {whose}, and another definition shares them. Put the definitions one under another first (Tidy does)."
            ),
        });
    }

    // The expected program: the sheet with the caller replaced, lowered.
    let mut expected = Sheet { definitions: Vec::new() };
    for (i, d) in sheet.definitions.iter().enumerate() {
        if remove && i == callee {
            continue;
        }
        expected.definitions.push(if i == path.def { fake_def(caller, 1_000_000) } else { d.clone() });
    }
    let (program, diags) = shawline_ir::lower(&expected);
    let program = match program {
        Some(p) if !diags.iter().any(|d| d.severity() == shawline_grid::Severity::Error) => p,
        _ => {
            return Err(Refusal {
                kind: RefusalKind::Failed,
                reason: "Inlining this call wouldn't give a valid sheet, so nothing changed. This is a fault in Shawline, not in the sheet: please report the sheet.".to_owned(),
            });
        }
    };

    // Where each comment goes. A node's index is renumbered when the call
    // is at the top of the caller's body; a comment on the call goes to the
    // first node of the body put in its place.
    let comments = crate::located(grid, diagram, sheet);
    let top = path.arms.is_empty();
    let mut notes: Vec<(Option<usize>, &str)> = Vec::new();
    let mut beside: Vec<Vec<&str>> = vec![Vec::new(); sheet.definitions.len()];
    for (at, c) in &comments {
        match c.place {
            crate::Place::Inside { def, node } if def == path.def => {
                let node = if top { node.and_then(|n| if n == path.item { first } else { callers[n] }) } else { node };
                notes.push((node, c.text.as_str()));
            }
            crate::Place::Inside { def, node } if remove && def == callee => {
                notes.push((if top { node.and_then(|n| callees[n]) } else { None }, c.text.as_str()));
            }
            crate::Place::Before(d) if replaced.contains(&d) && rows(d).contains(&at.row) => {
                beside[d].push(c.text.as_str());
            }
            _ => {}
        }
    }
    let lines: Vec<&str> = doc.text().lines().collect();
    let expect = crate::Expected {
        program: &program,
        words: crate::words(defs.iter().enumerate().filter(|&(i, _)| !(remove && i == callee)).map(|(_, d)| d)),
        comments: comments.iter().map(|(_, c)| c.text.clone()).collect(),
    };
    crate::settle(&expect, "Inline couldn't draw the result", |spacing| {
        let drawn = crate::draw::loosened(caller, &notes, spacing)?;
        // Comments beside a replaced box go on lines of their own; the
        // formatter then drops the doubled blank lines a removal leaves.
        let own = |d: usize| beside[d].iter().map(|t| (*t).to_owned());
        let mut edits: Vec<(usize, usize, Vec<String>)> = vec![(
            *rows(path.def).start(),
            *rows(path.def).end(),
            own(path.def).chain(drawn.rows).collect(),
        )];
        if remove {
            edits.push((*rows(callee).start(), *rows(callee).end(), own(callee).collect()));
        }
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        let mut out: Vec<String> = lines.iter().map(|s| (*s).to_owned()).collect();
        for (top, bottom, rows) in edits {
            out.splice(top..=bottom, rows);
        }
        let mut text = out.join("\n");
        text.push('\n');
        Ok(text)
    })
}

fn calls(scope: &Scope, name: &str) -> bool {
    scope.items.iter().any(|i| match &i.kind {
        Kind::Call(w) | Kind::Inline(w) => w == name,
        Kind::Switch(arms) => arms.iter().any(|a| calls(&a.scope, name)),
        Kind::Const(..) => false,
    })
}

/// A syntax tree for `d` whose geometry is made up: each scope's words
/// come in its evaluation order, from row `row` down.
pub(crate) fn fake_def(d: &Def, row: usize) -> Definition {
    let mut next = row;
    let mut at = || {
        next += 1;
        Pos::new(next, 0)
    };
    let name = Name { text: d.name.clone(), at: at() };
    let inputs = d.inputs.iter().map(|n| PortDecl { arrow: at(), name: Name { text: n.clone(), at: at() } }).collect();
    let outputs = d.outputs.iter().map(|n| PortDecl { arrow: at(), name: Name { text: n.clone(), at: at() } }).collect();
    let body = fake_graph(&d.body, &mut at);
    let rect = Rect { top: row, left: 0, bottom: next + 1, right: 10 };
    Definition { name, rect, inputs, outputs, body }
}

fn fake_graph(scope: &Scope, at: &mut dyn FnMut() -> Pos) -> Graph {
    let mut words = vec![Pos::new(0, 0); scope.items.len()];
    for &i in &scope.order {
        words[i] = at();
    }
    let nodes = scope
        .items
        .iter()
        .zip(&words)
        .map(|(item, &w)| {
            let mut slots = |n: usize| (0..n).map(|_| at()).collect::<Vec<Pos>>();
            let inputs = slots(item.inputs);
            let outputs = slots(item.outputs);
            let kind = match &item.kind {
                Kind::Call(t) => NodeKind::Call(Name { text: t.clone(), at: w }),
                Kind::Inline(t) => NodeKind::Inline(Name { text: t.clone(), at: w }),
                Kind::Const(_, lit) => NodeKind::Const(lit.clone()),
                Kind::Switch(arms) => NodeKind::Switch(ast::Switch {
                    selector: w,
                    arms: arms.iter().map(|a| fake_arm(a, at)).collect(),
                }),
            };
            Node { kind, rect: Rect { top: w.row, left: w.col, bottom: w.row, right: w.col }, inputs, outputs }
        })
        .collect();
    let edges = scope
        .nets
        .iter()
        .enumerate()
        .map(|(i, n)| Edge { wire: i, from: endpoint(n.from), to: n.to.iter().map(|&t| endpoint(t)).collect() })
        .collect();
    Graph { nodes, edges }
}

fn fake_arm(a: &Arm, at: &mut dyn FnMut() -> Pos) -> ast::Arm {
    let guard = a.guard.as_ref().map(|(_, lit)| Guard { value: lit.clone(), at: at() });
    let params = (0..a.scope.params).map(|_| at()).collect();
    let results = (0..a.scope.results).map(|_| at()).collect();
    let body = fake_graph(&a.scope, at);
    ast::Arm { guard, rows: (0, 0), params, results, body }
}

fn endpoint(e: End) -> Endpoint {
    match e {
        End::Param(i) => Endpoint::Param(i as u32),
        End::Result(i) => Endpoint::Result(i as u32),
        End::In(n, k) => Endpoint::Input(n, k as u32),
        End::Out(n, k) => Endpoint::Output(n, k as u32),
    }
}
