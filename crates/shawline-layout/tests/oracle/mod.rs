//! Inline's oracle, written on the IR so it shares nothing with the layout:
//! a call replaced by its callee's block, as SPEC §16 describes Inline.

use shawline_doc::Doc;
use shawline_grid::Pos;
use shawline_ir::ir::{Arm, Block, Inst, Op, Program, Value};
use shawline_shape::TextKind;
use shawline_syntax::ast::{Graph, NodeKind};

/// Every call of a definition on the sheet in `doc`: its definition's index
/// and its word's cell, where the IR points at it.
pub fn calls(doc: &Doc) -> Vec<(usize, Pos)> {
    fn walk(g: &Graph, names: &[String], def: usize, out: &mut Vec<(usize, Pos)>) {
        for n in &g.nodes {
            match &n.kind {
                NodeKind::Call(w) | NodeKind::Inline(w) if names.contains(&w.text) => out.push((def, w.at)),
                NodeKind::Switch(sw) => sw.arms.iter().for_each(|a| walk(&a.body, names, def, out)),
                _ => {}
            }
        }
    }
    let Ok((_, _, sheet)) = doc.analysis() else { return Vec::new() };
    let names: Vec<String> = sheet.definitions.iter().map(|d| d.name.text.clone()).collect();
    let mut out = Vec::new();
    for (i, d) in sheet.definitions.iter().enumerate() {
        walk(&d.body, &names, i, &mut out);
    }
    out
}

/// `program` with the call whose word is at `at`, in function `f`, replaced
/// by its callee's block; the callee goes when nothing calls it any more
/// and it is neither main nor `f`.
pub fn inlined(program: &Program, f: usize, at: Pos) -> Program {
    let mut out = program.clone();
    let mut callee = None;
    assert!(replace(&mut out.functions[f].body, at, program, &mut callee), "no call at {at}");
    let callee = callee.expect("a call");
    let called = out.functions.iter().any(|func| calls_in(&func.body, callee));
    if !called && callee != out.main && callee as usize != f {
        out.functions.remove(callee as usize);
        if out.main > callee {
            out.main -= 1;
        }
        for func in &mut out.functions {
            renumber(&mut func.body, callee);
        }
    }
    out
}

/// Replaces the call at `at` in `block` or its arms; `true` when found.
fn replace(block: &mut Block, at: Pos, program: &Program, callee: &mut Option<u32>) -> bool {
    for c in 0..block.insts.len() {
        if block.insts[c].at == at
            && let Op::Call { func, args } = &block.insts[c].op
        {
            *callee = Some(*func);
            let body = &program.functions[*func as usize].body;
            let args = args.clone();
            let n = body.insts.len() as u32;
            let c = c as u32;
            // A value of the callee, as a value of `block`.
            let inner = |v: Value| match v {
                Value::Param(k) => args[k as usize],
                Value::Out { inst, output } => Value::Out { inst: c + inst, output },
            };
            let results: Vec<Value> = body.results.iter().map(|&v| inner(v)).collect();
            // A value of `block`, after the call's place is taken.
            let outer = |v: Value| match v {
                Value::Out { inst, output } if inst == c => results[output as usize],
                Value::Out { inst, output } if inst > c => Value::Out { inst: inst - 1 + n, output },
                v => v,
            };
            let spliced: Vec<Inst> = body.insts.iter().map(|i| map_inst(i, &inner)).collect();
            let rest: Vec<Inst> = block.insts[c as usize + 1..].iter().map(|i| map_inst(i, &outer)).collect();
            block.insts.truncate(c as usize);
            block.insts.extend(spliced);
            block.insts.extend(rest);
            block.results = block.results.iter().map(|&v| outer(v)).collect();
            return true;
        }
        if let Op::Switch { arms, .. } = &mut block.insts[c].op {
            for arm in arms {
                if replace(&mut arm.body, at, program, callee) {
                    return true;
                }
            }
        }
    }
    false
}

/// `inst` with the operands it reads in its own block mapped by `f`. An
/// arm's body reads its own parameters, so it is left alone.
fn map_inst(inst: &Inst, f: &dyn Fn(Value) -> Value) -> Inst {
    let op = match &inst.op {
        Op::Const(lit) => Op::Const(lit.clone()),
        Op::Prim { prim, args } => Op::Prim { prim: *prim, args: args.iter().map(|&v| f(v)).collect() },
        Op::Call { func, args } => Op::Call { func: *func, args: args.iter().map(|&v| f(v)).collect() },
        Op::Switch { selector, arms, outputs } => Op::Switch {
            selector: f(*selector),
            arms: arms
                .iter()
                .map(|a| Arm { guard: a.guard.clone(), args: a.args.iter().map(|&v| f(v)).collect(), body: a.body.clone() })
                .collect(),
            outputs: *outputs,
        },
    };
    Inst { op, at: inst.at }
}

fn calls_in(block: &Block, func: u32) -> bool {
    block.insts.iter().any(|i| match &i.op {
        Op::Call { func: g, .. } => *g == func,
        Op::Switch { arms, .. } => arms.iter().any(|a| calls_in(&a.body, func)),
        _ => false,
    })
}

/// Renumbers calls past the removed function `gone`.
fn renumber(block: &mut Block, gone: u32) {
    for inst in &mut block.insts {
        match &mut inst.op {
            Op::Call { func, .. } if *func > gone => *func -= 1,
            Op::Switch { arms, .. } => arms.iter_mut().for_each(|a| renumber(&mut a.body, gone)),
            _ => {}
        }
    }
}

/// Everything wrong with inlining the call at `word` in definition `def`
/// of the canonical sheet in `doc`: the result must be drawn (no refusal),
/// keep every comment, and be the oracle's program.
pub fn check_inline(doc: &Doc, def: usize, word: Pos) -> Result<(), String> {
    let input = doc.program().ok_or("the sheet has no program")?;
    let text = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shawline_layout::inline(doc, word)))
        .map_err(|_| "inline panicked".to_owned())?
        .map_err(|r| format!("refused ({}): {}", r.kind.name(), r.reason))?;
    let out = Doc::new(text.as_str());
    let output = out.program().ok_or("the result has no program")?;
    if comment_texts(&out) != comment_texts(doc) {
        return Err(format!("the comments changed: {:?} became {:?}", comment_texts(doc), comment_texts(&out)));
    }
    shawline_layout::equiv::same_program(&inlined(input, def, word), output)
}

/// The texts of the comments on the sheet in `doc`, sorted.
fn comment_texts(doc: &Doc) -> Vec<String> {
    let Ok((_, diagram, _)) = doc.analysis() else { return Vec::new() };
    let mut texts: Vec<String> =
        diagram.texts.iter().filter(|t| t.kind == TextKind::Comment).map(|t| t.content.trim_end().to_owned()).collect();
    texts.sort();
    texts
}
