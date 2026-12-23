//! A seeded generator of random typed programs, for checking the layout on
//! sheets nobody drew.
//!
//! Lead-owned contract: the signatures and promises here.
//!
//! [`sheet`] returns a syntax tree, not a drawing: its geometry is made up,
//! and only the order it gives is meaningful (node words, and so evaluation
//! order; definitions in their order). Every sheet it returns:
//!
//! - lowers with `shawline_ir::lower` to a program and no errors (warnings
//!   such as `W001` are allowed);
//! - is typed: no instruction can fail with `R004`, whatever arm runs;
//! - terminates: definitions call only definitions later in the sheet, so
//!   there is no recursion, and `·𐑥𐑱𐑯` is the first definition;
//! - uses every kind of node the language has: boxed calls of primitives and
//!   of the sheet's definitions, inline nodes, number, text and `𐑯𐑦𐑤`
//!   constants, a boxed `𐑯𐑦𐑤`, fan-out, unused outputs, and switches with
//!   guards, a default arm or none, through-ports and several results,
//!   nested to the size's depth;
//! - may fail at run time (`R001`–`R003`, `R005`, `R006`), often at more than
//!   one node, which checks that an error's position maps back to the same
//!   node. Evaluation order itself is checked by `equiv::same_program`.
//!
//! The same seed and size always give the same sheet.

use shawline_grid::{Pos, Rect};
use shawline_syntax::ast::{
    Arm, Definition, Edge, Endpoint, Graph, Guard, Literal, Name, Node, NodeKind, PortDecl, Sheet,
    Switch,
};
use shawline_vm::builtin::EMPTY_LIST_NAME;
use shawline_vm::bytecode::Prim;

/// How large a generated sheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Definitions, `·𐑥𐑱𐑯` included. At least 1.
    pub definitions: usize,
    /// The most nodes in one scope, constants and inline nodes included.
    pub nodes: usize,
    /// How deeply switches nest. 0 means no switches.
    pub depth: usize,
}

impl Size {
    /// A typical sheet: what a person draws in Studio.
    pub const SMALL: Size = Size { definitions: 2, nodes: 8, depth: 1 };
    /// Larger than any corpus sheet.
    pub const LARGE: Size = Size { definitions: 4, nodes: 20, depth: 2 };
}

/// The sheet for `seed` at `size` (module docs).
pub fn sheet(seed: u64, size: Size) -> Sheet {
    let size = Size { definitions: size.definitions.max(1), nodes: size.nodes.max(1), ..size };
    let mut g = Gen::new(seed, size);
    let mut sheet = g.sheet();
    place(&mut sheet);
    sheet
}

const MAIN: &str = "𐑥𐑱𐑯";

/// The Shavian letters, U+10450 to U+1047F.
const LETTERS: std::ops::RangeInclusive<u32> = 0x10450..=0x1047F;

/// The deepest a value's type nests: `Pair(List(Int), Text)` is 3.
const MAX_TYPE_DEPTH: usize = 3;

/// A value's printed size is at most `a·X + c`, where `X` is the largest
/// printed size of its definition's arguments. Operations that would pass
/// these bounds are not generated, so no run grows a value exponentially
/// through a chain of definitions and nothing reaches `R008` or `R009`.
const MOST_A: u64 = 8;
const MOST_C: u64 = 400;

/// Every scope's evaluation is bounded by its node count, and the sheet's
/// node count by this many nodes per definition, so a sheet stays well under
/// the layout's `MAX_SHEET_NODES` (whatever the seed, give or take the few
/// constants a scope's results need).
const NODES_PER_DEFINITION: usize = 60;

/// SplitMix64: small, fast and good enough to pick shapes.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n`; `n` is at least 1.
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }

    /// Uniform in `lo..=hi`.
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo { lo } else { lo + self.below(hi - lo + 1) }
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }

    /// An index into `weights`, chosen in proportion to them.
    fn weighted(&mut self, weights: &[usize]) -> usize {
        let total: usize = weights.iter().sum();
        let mut roll = self.below(total);
        for (i, &w) in weights.iter().enumerate() {
            if roll < w {
                return i;
            }
            roll -= w;
        }
        weights.len() - 1
    }
}

/// The type of a value, tracked so that no generated operation can fail
/// with `R004`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ty {
    Int,
    Text,
    Pair(Box<Ty>, Box<Ty>),
    List(Box<Ty>),
}

impl Ty {
    fn depth(&self) -> usize {
        match self {
            Ty::Int | Ty::Text => 1,
            Ty::Pair(a, b) => 1 + a.depth().max(b.depth()),
            Ty::List(t) => 1 + t.depth(),
        }
    }

    /// The most nodes it takes to make a value of this type from nothing.
    fn cost(&self) -> usize {
        match self {
            Ty::Pair(a, b) => 1 + a.cost() + b.cost(),
            _ => 1,
        }
    }

    fn list(t: Ty) -> Ty {
        Ty::List(Box::new(t))
    }

    fn pair(a: Ty, b: Ty) -> Ty {
        Ty::Pair(Box::new(a), Box::new(b))
    }
}

/// An upper bound on a value's printed size: `a·X + c` (see [`MOST_A`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bound {
    a: u64,
    c: u64,
}

impl Bound {
    /// An integer, printed in at most 20 characters.
    const INT: Bound = Bound { a: 0, c: 20 };

    const fn constant(c: u64) -> Bound {
        Bound { a: 0, c }
    }

    fn plus(self, other: Bound, extra: u64) -> Bound {
        Bound { a: self.a.saturating_add(other.a), c: self.c.saturating_add(other.c).saturating_add(extra) }
    }

    fn max(self, other: Bound) -> Bound {
        Bound { a: self.a.max(other.a), c: self.c.max(other.c) }
    }

    fn fits(self) -> bool {
        self.a <= MOST_A && self.c <= MOST_C
    }
}

/// A definition's signature, and how much its results can grow.
struct Plan {
    name: String,
    inputs: Vec<Ty>,
    outputs: Vec<Ty>,
    /// Each result is at most `a·X + c` for arguments at most `X`. Known
    /// once its body is generated; bodies are generated last to first.
    growth: Bound,
}

/// A value a scope can read.
#[derive(Clone, Debug)]
struct Val {
    ep: Endpoint,
    ty: Ty,
    bound: Bound,
    /// Made by a boxed node, so leaving it unused draws an unwired tee.
    boxed: bool,
}

/// A scope being generated.
struct Scope {
    nodes: Vec<Node>,
    /// Every wire's source and one of its sinks.
    uses: Vec<(Endpoint, Endpoint)>,
    vals: Vec<Val>,
    /// The most nodes this scope may hold right now.
    cap: usize,
    /// How much deeper switches may nest.
    depth: usize,
    /// The definition the scope belongs to: it calls only later ones.
    def: usize,
}

impl Scope {
    fn room(&self) -> bool {
        self.nodes.len() < self.cap
    }

    fn of(&self, ty: &Ty) -> Vec<usize> {
        (0..self.vals.len()).filter(|&i| self.vals[i].ty == *ty).collect()
    }

    fn used(&self, ep: Endpoint) -> bool {
        self.uses.iter().any(|&(from, _)| from == ep)
    }

    fn mark(&self) -> (usize, usize, usize) {
        (self.nodes.len(), self.uses.len(), self.vals.len())
    }

    fn rollback(&mut self, (nodes, uses, vals): (usize, usize, usize)) {
        self.nodes.truncate(nodes);
        self.uses.truncate(uses);
        self.vals.truncate(vals);
    }

    /// Adds a node reading `args` (in slot order) and giving `outs`.
    fn push(&mut self, kind: NodeKind, args: &[Val], outs: Vec<(Ty, Bound)>) -> usize {
        let id = self.nodes.len();
        let boxed = matches!(kind, NodeKind::Call(_) | NodeKind::Switch(_));
        let origin = Pos::new(0, 0);
        self.nodes.push(Node {
            kind,
            rect: Rect { top: 0, left: 0, bottom: 0, right: 0 },
            inputs: vec![origin; args.len()],
            outputs: vec![origin; outs.len()],
        });
        for (k, v) in args.iter().enumerate() {
            self.uses.push((v.ep, Endpoint::Input(id, k as u32)));
        }
        for (k, (ty, bound)) in outs.into_iter().enumerate() {
            self.vals.push(Val { ep: Endpoint::Output(id, k as u32), ty, bound, boxed });
        }
        id
    }
}

struct Gen {
    rng: Rng,
    size: Size,
    plans: Vec<Plan>,
    /// Nodes the sheet may still add beyond what its scopes' results need.
    left: usize,
}

fn name(text: impl Into<String>) -> Name {
    Name { text: text.into(), at: Pos::new(0, 0) }
}

impl Gen {
    fn new(seed: u64, size: Size) -> Gen {
        // Mix the size in, so SMALL and LARGE sheets of one seed differ.
        let mix = (size.definitions as u64) << 48 ^ (size.nodes as u64) << 24 ^ size.depth as u64;
        Gen {
            rng: Rng(seed ^ mix.wrapping_mul(0xD6E8_FEB8_6659_FD93)),
            size,
            plans: Vec::new(),
            left: NODES_PER_DEFINITION * size.definitions,
        }
    }

    fn sheet(&mut self) -> Sheet {
        let n = self.size.definitions;
        let mut names = vec![MAIN.to_owned()];
        while names.len() < n {
            let len = self.rng.range(2, 4);
            let word = self.word(len);
            if word != EMPTY_LIST_NAME && !names.contains(&word) {
                names.push(word);
            }
        }
        for (i, name) in names.into_iter().enumerate() {
            let inputs = if i == 0 { 0 } else { self.rng.range(0, 3) };
            let inputs = (0..inputs).map(|_| self.ty(2)).collect();
            let outputs = self.rng.range(1, 3).min(self.size.nodes);
            let outputs = self.result_types(outputs, self.size.nodes / 2);
            self.plans.push(Plan { name, inputs, outputs, growth: Bound::constant(0) });
        }
        // Last to first, so every callee's growth is known.
        let mut bodies = Vec::with_capacity(n);
        for i in (0..n).rev() {
            let params = self.plans[i].inputs.iter().map(|t| (t.clone(), Bound { a: 1, c: 0 })).collect();
            let results = self.plans[i].outputs.clone();
            let (body, bounds) = self.scope(params, &results, self.size.nodes, self.size.depth, i);
            self.plans[i].growth = bounds.into_iter().fold(Bound::constant(0), Bound::max);
            bodies.push(body);
        }
        bodies.reverse();
        let mut definitions = Vec::with_capacity(n);
        for (i, body) in bodies.into_iter().enumerate() {
            let (inputs, outputs) = (self.plans[i].inputs.len(), self.plans[i].outputs.len());
            definitions.push(Definition {
                name: name(self.plans[i].name.clone()),
                rect: Rect { top: 0, left: 0, bottom: 0, right: 0 },
                inputs: (0..inputs).map(|_| self.port()).collect(),
                outputs: (0..outputs).map(|_| self.port()).collect(),
                body,
            });
        }
        Sheet { definitions }
    }

    /// `len` Shavian letters.
    fn word(&mut self, len: usize) -> String {
        (0..len)
            .map(|_| {
                let code = *LETTERS.start() + self.rng.below(LETTERS.clone().count()) as u32;
                char::from_u32(code).expect("a Shavian letter")
            })
            .collect()
    }

    fn port(&mut self) -> PortDecl {
        let len = self.rng.range(1, 3);
        PortDecl { arrow: Pos::new(0, 0), name: name(self.word(len)) }
    }

    /// A random type at most `depth` deep.
    fn ty(&mut self, depth: usize) -> Ty {
        match self.rng.weighted(&[40, 25, 15, 20]) {
            2 if depth > 1 => Ty::list(self.ty(depth - 1)),
            3 if depth > 1 => Ty::pair(self.ty(depth - 1), self.ty(depth - 1)),
            1 => Ty::Text,
            _ => Ty::Int,
        }
    }

    /// `n` result types that together cost at most `budget` nodes to make
    /// from nothing, or `n` if that is more.
    fn result_types(&mut self, n: usize, budget: usize) -> Vec<Ty> {
        let budget = budget.max(n);
        let mut spent = 0;
        (0..n)
            .map(|i| {
                let t = self.ty(2);
                // Leave a node for each type still to come.
                let t = if spent + t.cost() + (n - 1 - i) <= budget { t } else { Ty::Int };
                spent += t.cost();
                t
            })
            .collect()
    }

    /// Generates one scope reading `params` and giving `results`.
    fn scope(
        &mut self,
        params: Vec<(Ty, Bound)>,
        results: &[Ty],
        cap: usize,
        depth: usize,
        def: usize,
    ) -> (Graph, Vec<Bound>) {
        let vals = params
            .into_iter()
            .enumerate()
            .map(|(i, (ty, bound))| Val { ep: Endpoint::Param(i as u32), ty, bound, boxed: false })
            .collect();
        let mut sc = Scope { nodes: Vec::new(), uses: Vec::new(), vals, cap, depth, def };
        let need = |sc: &Scope| -> usize {
            results.iter().map(|t| if sc.of(t).is_empty() { t.cost() } else { 0 }).sum()
        };
        let target = self.rng.range(1, cap).min(need(&sc) + self.left);
        let mut attempts = 0;
        loop {
            let reserved = need(&sc);
            if sc.nodes.len() + reserved >= target || attempts >= 4 * cap {
                break;
            }
            attempts += 1;
            let mark = sc.mark();
            sc.cap = cap.saturating_sub(reserved);
            let before = sc.nodes.len();
            let ok = self.step(&mut sc).is_some();
            sc.cap = cap;
            if ok {
                self.left = self.left.saturating_sub(sc.nodes.len() - before);
            } else {
                sc.rollback(mark);
            }
        }
        let mut outs = Vec::with_capacity(results.len());
        let mut bounds = Vec::with_capacity(results.len());
        for (j, ty) in results.iter().enumerate() {
            let v = self.result(&mut sc, ty);
            bounds.push(v.bound);
            outs.push((v.ep, Endpoint::Result(j as u32)));
        }
        sc.uses.extend(outs);
        (self.finish(sc), bounds)
    }

    /// A value for a scope's result: preferably the latest boxed output
    /// nobody reads yet, so the scope's work reaches its results.
    fn result(&mut self, sc: &mut Scope, ty: &Ty) -> Val {
        let of = sc.of(ty);
        let fresh = of.iter().rev().find(|&&i| sc.vals[i].boxed && !sc.used(sc.vals[i].ep));
        if let Some(&i) = fresh.filter(|_| self.rng.chance(80)) {
            return sc.vals[i].clone();
        }
        if !of.is_empty() {
            return sc.vals[*self.rng.pick(&of)].clone();
        }
        // The scope kept room for this (`need` in `scope`).
        self.make(sc, ty).expect("room reserved for the scope's results")
    }

    /// A new value of `ty` from constants and pairs alone, which are small
    /// enough to stay within the bounds whatever they make.
    fn make(&mut self, sc: &mut Scope, ty: &Ty) -> Option<Val> {
        match ty {
            Ty::Pair(a, b) => {
                let x = self.make(sc, a)?;
                let y = self.make(sc, b)?;
                self.pair_node(sc, x, y)
            }
            _ => self.constant(sc, ty),
        }
    }

    /// Adds one random piece of work to the scope. `None` leaves it to be
    /// rolled back.
    fn step(&mut self, sc: &mut Scope) -> Option<()> {
        let callable = sc.def + 1 < self.plans.len();
        let switches = sc.depth > 0;
        let weights = [55, if callable { 20 } else { 0 }, if switches { 14 } else { 0 }, 3, 8];
        match self.rng.weighted(&weights) {
            0 => self.prim_node(sc),
            1 => self.call_node(sc),
            2 => self.switch_node(sc),
            3 => {
                // A boxed 𐑯𐑦𐑤; nothing need read it.
                let t = self.ty(2);
                sc.room().then_some(())?;
                sc.push(NodeKind::Call(name(EMPTY_LIST_NAME)), &[], vec![(Ty::list(t), Bound::constant(2))]);
                Some(())
            }
            _ => {
                // A value fanned out to a pair of itself, or compared.
                let v = self.any(sc)?;
                let prim = if self.rng.chance(50) { Prim::Pair } else { Prim::Equal };
                self.boxed_prim(sc, prim, vec![v.clone(), v])
            }
        }
    }

    /// The value of some type the scope holds, or of a fresh one.
    fn some_type(&mut self, sc: &Scope, depth: usize) -> Ty {
        let held: Vec<&Ty> = sc.vals.iter().map(|v| &v.ty).filter(|t| t.depth() <= depth).collect();
        if !held.is_empty() && self.rng.chance(60) {
            return (*self.rng.pick(&held)).clone();
        }
        self.ty(depth.min(2))
    }

    /// Any value the scope holds, or a new constant.
    fn any(&mut self, sc: &mut Scope) -> Option<Val> {
        if !sc.vals.is_empty() && self.rng.chance(85) {
            let i = self.prefer_fresh(sc, (0..sc.vals.len()).collect());
            return Some(sc.vals[i].clone());
        }
        let t = self.ty(2);
        self.obtain(sc, &t, 1)
    }

    /// One of `of`: half the time the latest that nobody reads yet.
    fn prefer_fresh(&mut self, sc: &Scope, of: Vec<usize>) -> usize {
        let fresh = of.iter().rev().find(|&&i| !sc.used(sc.vals[i].ep));
        match fresh {
            Some(&i) if self.rng.chance(50) => i,
            _ => *self.rng.pick(&of),
        }
    }

    /// A value of `ty`: one the scope holds, a new constant, or one made by
    /// an inline node (at most `inline` deep).
    fn obtain(&mut self, sc: &mut Scope, ty: &Ty, inline: usize) -> Option<Val> {
        let of = sc.of(ty);
        let roll = self.rng.below(100);
        if !of.is_empty() && roll < 60 {
            let i = self.prefer_fresh(sc, of);
            return Some(sc.vals[i].clone());
        }
        if inline > 0 && roll < 85 {
            let mark = sc.mark();
            match self.inline_node(sc, ty, inline - 1) {
                Some(v) => return Some(v),
                None => sc.rollback(mark),
            }
        }
        if !of.is_empty() && roll < 92 {
            return Some(sc.vals[*self.rng.pick(&of)].clone());
        }
        match ty {
            Ty::Pair(a, b) => {
                let x = self.obtain(sc, a, inline)?;
                let y = self.obtain(sc, b, inline)?;
                self.pair_node(sc, x, y)
            }
            _ => self.constant(sc, ty),
        }
    }

    fn pair_node(&mut self, sc: &mut Scope, x: Val, y: Val) -> Option<Val> {
        self.boxed_prim(sc, Prim::Pair, vec![x, y])?;
        sc.vals.last().cloned()
    }

    /// A constant of `ty`, which is not a pair. A list is `𐑯𐑦𐑤`, written as
    /// a constant or, now and then, boxed.
    fn constant(&mut self, sc: &mut Scope, ty: &Ty) -> Option<Val> {
        sc.room().then_some(())?;
        let (kind, bound) = match ty {
            Ty::Int => (NodeKind::Const(Literal::Int(self.int())), Bound::INT),
            Ty::Text => {
                let t = self.text();
                let bound = Bound::constant(t.chars().count() as u64 + 2);
                (NodeKind::Const(Literal::Text(t)), bound)
            }
            Ty::List(_) if self.rng.chance(20) => (NodeKind::Call(name(EMPTY_LIST_NAME)), Bound::constant(2)),
            Ty::List(_) => (NodeKind::Const(Literal::Nil), Bound::constant(2)),
            Ty::Pair(..) => return None,
        };
        sc.push(kind, &[], vec![(ty.clone(), bound)]);
        sc.vals.last().cloned()
    }

    /// Small numbers mostly, zero often enough to divide by, and now and
    /// then one large enough to overflow.
    fn int(&mut self) -> i64 {
        const POOL: [i64; 14] = [0, 1, 1, 2, 2, 3, 4, 5, 7, 10, 12, 42, 100, 1000];
        match self.rng.below(100) {
            0..4 => 3_037_000_500,
            4..6 => i64::MAX,
            _ => *self.rng.pick(&POOL),
        }
    }

    /// Letters, digits, namer dots and single inner spaces; or only digits,
    /// which `𐑠` reads; or too many digits for an Int.
    fn text(&mut self) -> String {
        match self.rng.below(100) {
            0..45 => self.rng.range(0, 999).to_string(),
            45..48 => "99999999999999999999".to_owned(),
            _ => {
                let n = self.rng.range(1, 5);
                let mut t = String::new();
                for i in 0..n {
                    let ch = match self.rng.below(100) {
                        0..8 => '·',
                        8..16 => char::from(b'0' + self.rng.below(10) as u8),
                        16..24 if i > 0 && i + 1 < n && !t.ends_with(' ') => ' ',
                        _ => self.word(1).chars().next().expect("a letter"),
                    };
                    t.push(ch);
                }
                t
            }
        }
    }

    /// An inline node giving `ty`: a 1→1 primitive or definition.
    fn inline_node(&mut self, sc: &mut Scope, ty: &Ty, inline: usize) -> Option<Val> {
        let mut options: Vec<(String, Ty, Option<usize>)> = Vec::new();
        match ty {
            Ty::Text => {
                options.push((Prim::Show.letter().to_string(), Ty::Int, None));
                options.push((Prim::Join.letter().to_string(), Ty::list(Ty::Text), None));
            }
            // Most texts aren't numbers, so reading one usually fails.
            Ty::Int if self.rng.chance(30) => options.push((Prim::Read.letter().to_string(), Ty::Text, None)),
            t if *t == Ty::list(Ty::Text) => options.push((Prim::Chop.letter().to_string(), Ty::Text, None)),
            _ => {}
        }
        for (j, plan) in self.plans.iter().enumerate().skip(sc.def + 1) {
            if plan.inputs.len() == 1 && plan.outputs == [ty.clone()] {
                options.push((plan.name.clone(), plan.inputs[0].clone(), Some(j)));
            }
        }
        if options.is_empty() {
            return None;
        }
        let (word, from, def) = options.swap_remove(self.rng.below(options.len()));
        let arg = self.obtain(sc, &from, inline)?;
        let bound = match def {
            Some(j) => self.called(j, std::slice::from_ref(&arg)),
            None => self.prim_bound(Prim::from_letter(word.chars().next()?)?, std::slice::from_ref(&arg)),
        };
        (bound.fits() && sc.room()).then_some(())?;
        sc.push(NodeKind::Inline(name(word)), &[arg], vec![(ty.clone(), bound)]);
        sc.vals.last().cloned()
    }

    /// The bound on a 1→1 or 2→1 primitive's first output.
    fn prim_bound(&self, prim: Prim, args: &[Val]) -> Bound {
        let b = |k: usize| args.get(k).map_or(Bound::constant(0), |v: &Val| v.bound);
        match prim {
            Prim::Pair => b(0).plus(b(1), 3),
            Prim::Prepend => b(0).plus(b(1), 1),
            Prim::Chop => Bound { a: b(0).a.saturating_mul(3), c: b(0).c.saturating_mul(3).saturating_add(2) },
            Prim::Join | Prim::Unpair | Prim::Split => b(0),
            Prim::Show => Bound::constant(22),
            _ => Bound::INT,
        }
    }

    /// The bound on definition `j`'s results, given `args`.
    fn called(&self, j: usize, args: &[Val]) -> Bound {
        let g = self.plans[j].growth;
        let x = args.iter().fold(Bound::constant(0), |m, v| m.max(v.bound));
        Bound { a: g.a.saturating_mul(x.a), c: g.a.saturating_mul(x.c).saturating_add(g.c) }
    }

    /// A boxed primitive on values of the types it needs.
    fn prim_node(&mut self, sc: &mut Scope) -> Option<()> {
        use Prim::*;
        let weights = [6, 6, 5, 5, 6, 5, 6, 6, 6, 4, 5, 4, 3, 3, 5, 3, 4, 4];
        let prim = Prim::ALL[self.rng.weighted(&weights)];
        let args = match prim {
            Add | Sub | Mul | Div | Less | Greater | Min | Max => {
                vec![self.obtain(sc, &Ty::Int, 1)?, self.obtain(sc, &Ty::Int, 1)?]
            }
            Equal | NotEqual => {
                let t = self.some_type(sc, MAX_TYPE_DEPTH);
                vec![self.obtain(sc, &t, 1)?, self.obtain(sc, &t, 1)?]
            }
            Pair => vec![self.any(sc)?, self.any(sc)?],
            Unpair => {
                let pairs: Vec<Ty> =
                    sc.vals.iter().map(|v| v.ty.clone()).filter(|t| matches!(t, Ty::Pair(..))).collect();
                let t = if pairs.is_empty() {
                    Ty::pair(self.ty(2), self.ty(2))
                } else {
                    self.rng.pick(&pairs).clone()
                };
                vec![self.obtain(sc, &t, 1)?]
            }
            Prepend => {
                let t = self.some_type(sc, MAX_TYPE_DEPTH - 1);
                vec![self.obtain(sc, &t, 1)?, self.obtain(sc, &Ty::list(t), 1)?]
            }
            Split => {
                let lists: Vec<Ty> =
                    sc.vals.iter().map(|v| v.ty.clone()).filter(|t| matches!(t, Ty::List(_))).collect();
                let t = if lists.is_empty() || self.rng.chance(30) {
                    Ty::list(self.ty(2))
                } else {
                    self.rng.pick(&lists).clone()
                };
                vec![self.obtain(sc, &t, 1)?]
            }
            Show => vec![self.obtain(sc, &Ty::Int, 1)?],
            Read | Chop => vec![self.obtain(sc, &Ty::Text, 1)?],
            Join => vec![self.obtain(sc, &Ty::list(Ty::Text), 1)?],
        };
        self.boxed_prim(sc, prim, args)
    }

    /// A boxed node of `prim` reading `args`, if its results stay within
    /// the bounds and the scope has room.
    fn boxed_prim(&mut self, sc: &mut Scope, prim: Prim, args: Vec<Val>) -> Option<()> {
        let ty = |k: usize| args[k].ty.clone();
        let bound = self.prim_bound(prim, &args);
        let outs = match prim {
            Prim::Pair => {
                let t = Ty::pair(ty(0), ty(1));
                (t.depth() <= MAX_TYPE_DEPTH).then_some(())?;
                vec![(t, bound)]
            }
            Prim::Unpair => match ty(0) {
                Ty::Pair(a, b) => vec![(*a, bound), (*b, bound)],
                _ => return None,
            },
            Prim::Prepend => vec![(ty(1), bound)],
            Prim::Split => match ty(0) {
                Ty::List(t) => vec![((*t).clone(), bound), (Ty::List(t), bound)],
                _ => return None,
            },
            Prim::Show | Prim::Join => vec![(Ty::Text, bound)],
            Prim::Chop => vec![(Ty::list(Ty::Text), bound)],
            _ => vec![(Ty::Int, bound)],
        };
        (bound.fits() && sc.room()).then_some(())?;
        sc.push(NodeKind::Call(name(prim.letter().to_string())), &args, outs);
        Some(())
    }

    /// A boxed call of a later definition.
    fn call_node(&mut self, sc: &mut Scope) -> Option<()> {
        let j = self.rng.range(sc.def + 1, self.plans.len() - 1);
        let inputs = self.plans[j].inputs.clone();
        let args = inputs.iter().map(|t| self.obtain(sc, t, 1)).collect::<Option<Vec<_>>>()?;
        let bound = self.called(j, &args);
        (bound.fits() && sc.room()).then_some(())?;
        let outs = self.plans[j].outputs.iter().map(|t| (t.clone(), bound)).collect();
        sc.push(NodeKind::Call(name(self.plans[j].name.clone())), &args, outs);
        Some(())
    }

    /// A switch: a selector, guarded arms with or without a default, values
    /// passed in through its left border and results out through its right.
    fn switch_node(&mut self, sc: &mut Scope) -> Option<()> {
        let selector = match self.rng.below(100) {
            0..50 => self.obtain(sc, &Ty::Int, 1)?,
            50..70 => self.obtain(sc, &Ty::Text, 1)?,
            70..85 => {
                let t = self.ty(2);
                self.obtain(sc, &Ty::list(t), 1)?
            }
            _ => self.any(sc)?,
        };
        let arms = self.rng.range(1, 3);
        let default = self.rng.chance(if arms == 1 { 30 } else { 70 });
        let mut guards: Vec<Literal> = Vec::new();
        while guards.len() < arms - usize::from(default) {
            let g = self.guard(&selector.ty);
            if guards.contains(&g) {
                // Only one guard can match a list, so the rest are numbers.
                guards.push(Literal::Int(guards.len() as i64 + 100));
            } else {
                guards.push(g);
            }
        }
        let outputs = self.rng.range(1, 3);
        let budget = self.size.nodes / 2;
        let held: Vec<Ty> = sc.vals.iter().map(|v| v.ty.clone()).collect();
        let mut types = self.result_types(outputs, budget);
        for t in &mut types {
            if !held.is_empty() && self.rng.chance(50) {
                let h = self.rng.pick(&held).clone();
                if h.cost() <= t.cost() {
                    *t = h;
                }
            }
        }
        let need: usize = types.iter().map(Ty::cost).sum();
        let mut args = vec![selector];
        let mut built = Vec::with_capacity(arms);
        let mut bound = Bound::constant(0);
        for k in 0..arms {
            let mut params = Vec::new();
            for _ in 0..self.rng.range(0, 3) {
                let v = if self.rng.chance(50) {
                    let t = self.rng.pick(&types).clone();
                    self.obtain(sc, &t, 1)?
                } else {
                    self.any(sc)?
                };
                params.push(v);
            }
            let cap = self.rng.range(1, self.size.nodes).min(self.left / 4 + 1).max(need).min(self.size.nodes);
            let inner = params.iter().map(|v| (v.ty.clone(), v.bound)).collect();
            let (body, bounds) = self.scope(inner, &types, cap, sc.depth - 1, sc.def);
            bound = bounds.into_iter().fold(bound, Bound::max);
            let origin = Pos::new(0, 0);
            built.push(Arm {
                guard: guards.get(k).map(|g| Guard { value: g.clone(), at: origin }),
                rows: (0, 0),
                params: vec![origin; params.len()],
                results: vec![origin; types.len()],
                body,
            });
            args.extend(params);
        }
        sc.room().then_some(())?;
        let outs = types.into_iter().map(|t| (t, bound)).collect();
        let switch = Switch { selector: Pos::new(0, 0), arms: built };
        sc.push(NodeKind::Switch(switch), &args, outs);
        Some(())
    }

    /// A guard that a value of `ty` could equal, mostly.
    fn guard(&mut self, ty: &Ty) -> Literal {
        match ty {
            Ty::Int => Literal::Int(*self.rng.pick(&[0, 1, 1, 2, 3, 7, 42])),
            Ty::Text => Literal::Text(self.text()),
            Ty::List(_) => Literal::Nil,
            Ty::Pair(..) => Literal::Int(self.rng.range(0, 3) as i64),
        }
    }

    /// Shuffles the scope's nodes a little against their dependency order,
    /// so positions and evaluation order disagree now and then, and turns
    /// its uses into edges.
    fn finish(&mut self, sc: Scope) -> Graph {
        let n = sc.nodes.len();
        let mut keys: Vec<(usize, usize)> = (0..n)
            .map(|i| {
                let jitter = if self.rng.chance(25) { self.rng.range(0, 12) } else { 6 };
                (4 * i + jitter, i)
            })
            .collect();
        keys.sort_unstable();
        let mut renumber = vec![0; n];
        for (new, &(_, old)) in keys.iter().enumerate() {
            renumber[old] = new;
        }
        let mut slots: Vec<Option<Node>> = sc.nodes.into_iter().map(Some).collect();
        let nodes = keys.iter().map(|&(_, old)| slots[old].take().expect("each node once")).collect();
        let map = |ep: Endpoint| match ep {
            Endpoint::Input(a, k) => Endpoint::Input(renumber[a], k),
            Endpoint::Output(a, k) => Endpoint::Output(renumber[a], k),
            other => other,
        };
        let mut edges: Vec<Edge> = Vec::new();
        for (from, to) in sc.uses {
            let (from, to) = (map(from), map(to));
            match edges.iter_mut().find(|e| e.from == from) {
                Some(e) => e.to.push(to),
                None => edges.push(Edge { wire: 0, from, to: vec![to] }),
            }
        }
        for e in &mut edges {
            e.to.sort_unstable();
        }
        Graph { nodes, edges }
    }
}

/// Gives the sheet made-up geometry: every word, arrowhead, selector, guard
/// and namer dot its own cell, rows in the order of definitions and of each
/// scope's nodes, so the row-major order of node words is the nodes' order.
pub(crate) fn place(sheet: &mut Sheet) {
    let mut p = Placer { row: 0, wire: 0 };
    for d in &mut sheet.definitions {
        let top = p.row;
        d.name.at = Pos::new(top, 3);
        p.row += 1;
        for (i, port) in d.inputs.iter_mut().enumerate() {
            port.arrow = Pos::new(p.row + i, 0);
            port.name.at = Pos::new(p.row + i, 2);
        }
        for (i, port) in d.outputs.iter_mut().enumerate() {
            port.arrow = Pos::new(p.row + i, RIGHT);
            port.name.at = Pos::new(p.row + i, RIGHT + 2);
        }
        p.row += d.inputs.len().max(d.outputs.len());
        p.graph(&mut d.body, 4);
        d.rect = Rect { top, left: 0, bottom: p.row, right: RIGHT };
        p.row += 2;
    }
}

/// The made-up right border of every definition.
const RIGHT: usize = 400;

struct Placer {
    row: usize,
    wire: usize,
}

impl Placer {
    fn graph(&mut self, g: &mut Graph, col: usize) {
        for node in &mut g.nodes {
            let r = self.row;
            match &mut node.kind {
                NodeKind::Call(name) => {
                    let h = node.inputs.len().max(node.outputs.len()).max(1);
                    name.at = Pos::new(r, col + 2);
                    let right = col + 3 + name.text.chars().count();
                    set_rows(&mut node.inputs, r, col);
                    set_rows(&mut node.outputs, r, right);
                    node.rect = Rect { top: r, left: col, bottom: r + h - 1, right };
                    self.row += h;
                }
                NodeKind::Inline(name) => {
                    let start = col + 3;
                    let end = start + name.text.chars().count();
                    name.at = Pos::new(r, start);
                    node.inputs = vec![Pos::new(r, col + 1)];
                    node.outputs = vec![Pos::new(r, end + 1)];
                    node.rect = Rect { top: r, left: start, bottom: r, right: end - 1 };
                    self.row += 1;
                }
                NodeKind::Const(lit) => {
                    let width = match lit {
                        Literal::Int(n) => n.to_string().len(),
                        Literal::Text(t) => t.chars().count() + 2,
                        Literal::Nil => EMPTY_LIST_NAME.chars().count(),
                    };
                    node.rect = Rect { top: r, left: col, bottom: r, right: col + width - 1 };
                    node.outputs = vec![Pos::new(r, col + width + 1)];
                    self.row += 1;
                }
                NodeKind::Switch(sw) => {
                    let right = RIGHT - 2 - col;
                    sw.selector = Pos::new(r, col + 6);
                    let mut inputs = vec![sw.selector];
                    self.row += 1;
                    for (k, arm) in sw.arms.iter_mut().enumerate() {
                        let head = if k == 0 { r } else { self.row };
                        if k > 0 {
                            self.row += 1;
                        }
                        if let Some(g) = &mut arm.guard {
                            g.at = Pos::new(head, col + 2);
                        }
                        let start = self.row;
                        set_rows(&mut arm.params, start, col);
                        set_rows(&mut arm.results, start, right);
                        inputs.extend(&arm.params);
                        self.row += arm.params.len().max(arm.results.len());
                        self.graph(&mut arm.body, col + 2);
                        self.row = self.row.max(start + 1);
                        arm.rows = (start, self.row);
                    }
                    node.inputs = inputs;
                    node.outputs = sw.arms.first().map(|a| a.results.clone()).unwrap_or_default();
                    node.rect = Rect { top: r, left: col, bottom: self.row, right };
                    self.row += 1;
                }
            }
        }
        for e in &mut g.edges {
            e.wire = self.wire;
            self.wire += 1;
        }
    }
}

/// Puts `slots` on consecutive rows from `row`, in column `col`.
fn set_rows(slots: &mut [Pos], row: usize, col: usize) {
    for (i, s) in slots.iter_mut().enumerate() {
        *s = Pos::new(row + i, col);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use shawline_ir::ir::Program;

    use super::*;
    use crate::equiv::{Outcome, outcome};

    const SEEDS: u64 = 500;
    const SIZES: [Size; 2] = [Size::SMALL, Size::LARGE];

    fn lowered(seed: u64, size: Size) -> Program {
        let s = sheet(seed, size);
        let (program, diags) = shawline_ir::lower(&s);
        let errors: Vec<_> = diags.iter().filter(|d| !d.is_warning()).collect();
        assert!(errors.is_empty(), "seed {seed} at {size:?}: {errors:?}");
        program.unwrap_or_else(|| panic!("seed {seed} at {size:?}: no program"))
    }

    fn is_name(text: &str) -> bool {
        !text.is_empty() && text.chars().all(|ch| LETTERS.contains(&u32::from(ch)))
    }

    /// Checks one scope's promises and returns how deeply switches nest in it.
    fn check_scope(g: &Graph, size: Size, seen: &mut BTreeSet<Pos>, at: &str) -> usize {
        let claim = |seen: &mut BTreeSet<Pos>, p: Pos| assert!(seen.insert(p), "{at}: {p} given twice");
        assert!(g.nodes.len() <= size.nodes, "{at}: {} nodes", g.nodes.len());
        let mut deepest = 0;
        for (i, node) in g.nodes.iter().enumerate() {
            match &node.kind {
                NodeKind::Call(name) | NodeKind::Inline(name) => {
                    assert!(is_name(&name.text), "{at}: node word {:?}", name.text);
                    claim(seen, name.at);
                }
                NodeKind::Const(lit) => {
                    if let Literal::Text(t) = lit {
                        let ok = |ch: char| ch == '·' || ch == ' ' || ch.is_ascii_digit() || is_name(&ch.to_string());
                        assert!(t.chars().all(ok), "{at}: text «{t}»");
                    }
                    claim(seen, Pos::new(node.rect.top, node.rect.left));
                }
                NodeKind::Switch(sw) => {
                    for (k, arm) in sw.arms.iter().enumerate() {
                        if let Some(guard) = &arm.guard {
                            claim(seen, guard.at);
                        }
                        arm.results.iter().for_each(|&p| claim(seen, p));
                        let inner = format!("{at} node {i} arm {k}");
                        deepest = deepest.max(1 + check_scope(&arm.body, size, seen, &inner));
                    }
                    let defaults = sw.arms.iter().filter(|a| a.guard.is_none()).count();
                    assert!(defaults <= 1 && sw.arms.iter().rev().skip(1).all(|a| a.guard.is_some()));
                }
            }
            node.inputs.iter().for_each(|&p| claim(seen, p));
        }
        deepest
    }

    #[test]
    fn every_sheet_lowers_and_keeps_its_promises() {
        for size in SIZES {
            for seed in 0..SEEDS {
                lowered(seed, size);
                let s = sheet(seed, size);
                assert_eq!(s.definitions.len(), size.definitions);
                let main = &s.definitions[0];
                assert_eq!(main.name.text, MAIN);
                assert!(main.inputs.is_empty() && !main.outputs.is_empty());
                let mut seen = BTreeSet::new();
                for d in &s.definitions {
                    let at = format!("seed {seed} ·{}", d.name.text);
                    assert!(is_name(&d.name.text) && d.name.text.chars().count() >= 2, "{at}");
                    assert_ne!(d.name.text, EMPTY_LIST_NAME, "{at}");
                    assert!(seen.insert(d.name.at), "{at}");
                    for port in d.inputs.iter().chain(&d.outputs) {
                        assert!(is_name(&port.name.text), "{at}");
                        assert!(seen.insert(port.arrow) && seen.insert(port.name.at), "{at}");
                    }
                    let depth = check_scope(&d.body, size, &mut seen, &at);
                    assert!(depth <= size.depth, "{at}: switches nest {depth} deep");
                }
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_sheet() {
        for seed in [0, 1, 7, 499, u64::MAX] {
            for size in SIZES {
                assert_eq!(sheet(seed, size), sheet(seed, size));
            }
            assert_ne!(sheet(seed, Size::SMALL), sheet(seed.wrapping_add(1), Size::SMALL));
        }
    }

    /// The kinds of node and wiring a sheet shows, by name.
    fn kinds(s: &Sheet, found: &mut BTreeMap<&'static str, usize>) {
        let defs: BTreeSet<&str> = s.definitions.iter().map(|d| d.name.text.as_str()).collect();
        fn walk(g: &Graph, depth: usize, defs: &BTreeSet<&str>, found: &mut BTreeMap<&'static str, usize>) {
            fn note(found: &mut BTreeMap<&'static str, usize>, kind: &'static str) {
                *found.entry(kind).or_default() += 1;
            }
            for e in &g.edges {
                if e.to.len() > 1 {
                    note(found, "fan-out");
                }
            }
            for (i, node) in g.nodes.iter().enumerate() {
                let unread = (0..node.outputs.len() as u32)
                    .any(|k| !g.edges.iter().any(|e| e.from == Endpoint::Output(i, k)));
                if unread {
                    note(found, "unused output");
                }
                match &node.kind {
                    NodeKind::Call(n) if n.text == EMPTY_LIST_NAME => note(found, "boxed 𐑯𐑦𐑤"),
                    NodeKind::Call(n) if defs.contains(n.text.as_str()) => note(found, "call of a definition"),
                    NodeKind::Call(_) => note(found, "call of a primitive"),
                    NodeKind::Inline(n) if defs.contains(n.text.as_str()) => note(found, "inline definition"),
                    NodeKind::Inline(_) => note(found, "inline primitive"),
                    NodeKind::Const(Literal::Int(_)) => note(found, "number constant"),
                    NodeKind::Const(Literal::Text(_)) => note(found, "text constant"),
                    NodeKind::Const(Literal::Nil) => note(found, "𐑯𐑦𐑤 constant"),
                    NodeKind::Switch(sw) => {
                        note(found, "switch");
                        if depth == 1 {
                            note(found, "switch nested in an arm");
                        }
                        if sw.arms.iter().any(|a| a.guard.is_some()) {
                            note(found, "guard");
                        }
                        if sw.arms.last().is_some_and(|a| a.guard.is_none()) {
                            note(found, "default arm");
                        } else {
                            note(found, "no default arm");
                        }
                        if sw.arms.iter().any(|a| !a.params.is_empty()) {
                            note(found, "through-port");
                        }
                        if node.outputs.len() > 1 {
                            note(found, "several results");
                        }
                        for arm in &sw.arms {
                            walk(&arm.body, depth + 1, defs, found);
                        }
                    }
                }
            }
        }
        for d in &s.definitions {
            walk(&d.body, 0, &defs, found);
        }
    }

    /// Runs every sheet: no run fails with `R004` (or a limit), every kind of
    /// node appears, and so does every runtime error the generator promises.
    /// Run it under `scripts/capped`.
    #[test]
    fn runs_are_typed_and_every_kind_appears() {
        let mut found = BTreeMap::new();
        let mut codes: BTreeMap<String, usize> = BTreeMap::new();
        for size in SIZES {
            for seed in 0..SEEDS {
                kinds(&sheet(seed, size), &mut found);
                let code = match outcome(&lowered(seed, size)) {
                    Outcome::Printed(_) => "printed".to_owned(),
                    Outcome::Failed { code, .. } => code,
                };
                for bad in ["R004", "R007", "R008", "R009"] {
                    assert_ne!(code, bad, "seed {seed} at {size:?}");
                }
                *codes.entry(code).or_default() += 1;
            }
        }
        eprintln!("outcomes over seeds 0..{SEEDS}, both sizes: {codes:?}");
        eprintln!("kinds: {found:?}");
        for code in ["printed", "R001", "R002", "R003", "R005", "R006"] {
            assert!(codes.contains_key(code), "no run gives {code}: {codes:?}");
        }
        let every = [
            "call of a primitive",
            "call of a definition",
            "inline primitive",
            "inline definition",
            "number constant",
            "text constant",
            "𐑯𐑦𐑤 constant",
            "boxed 𐑯𐑦𐑤",
            "fan-out",
            "unused output",
            "switch",
            "switch nested in an arm",
            "guard",
            "default arm",
            "no default arm",
            "through-port",
            "several results",
        ];
        for kind in every {
            assert!(found.contains_key(kind), "no sheet has a {kind}: {found:?}");
        }
    }
}
