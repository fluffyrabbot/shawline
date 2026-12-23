//! The layout's oracle: is a drawing's program the input's program?
//!
//! Lead-owned contract: the signatures and promises here.
//!
//! [`same_program`] compares two [`Program`]s with every position erased. It
//! sees the wiring (which value feeds which argument), port order (argument
//! and result order of every function, instruction and arm) and evaluation
//! order (the order of instructions in each block), and nothing else.
//!
//! Constants are compared by value where they are used, never by their place
//! in a block: a constant can't fail, so where it sits in the evaluation
//! order is invisible to a run, and it is the one thing a layout may change.
//! Formally, each block is normalized by deleting its `Const` instructions,
//! replacing every use of one by its literal, and renumbering the rest;
//! two programs are the same when their normalized forms are equal.
//!
//! [`same_run`] runs two programs and compares what a reader sees: the
//! output, or the error's code and the instruction it points at, named by
//! its path (function, then instruction indices through switch arms) in the
//! normalized form. It is the `.out` comparison with positions mapped, since
//! `.out` files record positions.

use shawline_grid::Pos;
use shawline_ir::ir::{Block, Op, Program, Value};
use shawline_syntax::ast::Literal;
use shawline_vm::bytecode::Prim;

/// `Ok` when `a` and `b` are the same program with positions erased (module
/// docs); otherwise a sentence naming the first difference found, such as
/// `·𐑨𐑚𐑕: instruction 2 reads output 0 of instruction 1, not parameter 0`.
pub fn same_program(a: &Program, b: &Program) -> Result<(), String> {
    // Each sentence says what `b` does, then, after "not", what `a` does:
    // `b` is the drawing being checked against `a`.
    if a.functions.len() != b.functions.len() {
        return Err(format!(
            "the program has {} definitions, not {}",
            b.functions.len(),
            a.functions.len()
        ));
    }
    for (i, (fa, fb)) in a.functions.iter().zip(&b.functions).enumerate() {
        if fa.name != fb.name {
            return Err(format!("definition {i} is ·{}, not ·{}", fb.name, fa.name));
        }
    }
    if a.main != b.main {
        return Err(format!("·𐑥𐑱𐑯 is definition {}, not {}", b.main, a.main));
    }
    let names = Names { a, b };
    for (fa, fb) in a.functions.iter().zip(&b.functions) {
        let context = format!("·{}: ", fa.name);
        compare_block(&normalize(&fa.body), &normalize(&fb.body), &context, &names)?;
    }
    Ok(())
}

/// What a run of a program shows a reader, positions mapped to paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Main's outputs, printed as `shawline run` prints them, one per line.
    Printed(String),
    /// A runtime error: its code, and the path of the instruction it points
    /// at (`None` when it points at no instruction, as `R009` points at
    /// main's namer dot).
    Failed { code: String, at: Option<Vec<u32>> },
}

/// Runs `program` (compiled with `shawline_ir::compile`) under the VM's
/// limits and reports its [`Outcome`].
pub fn outcome(program: &Program) -> Outcome {
    let module = shawline_ir::compile(program);
    match shawline_vm::run(&module) {
        Ok(values) => Outcome::Printed(values.iter().map(|v| format!("{v}\n")).collect()),
        Err(e) => Outcome::Failed { code: e.code.to_string(), at: path_of(program, e.at) },
    }
}

/// `Ok` when running `a` and `b` gives the same [`Outcome`]; otherwise a
/// sentence giving both.
pub fn same_run(a: &Program, b: &Program) -> Result<(), String> {
    let (x, y) = (outcome(a), outcome(b));
    if x == y { Ok(()) } else { Err(format!("runs differ: {x:?} against {y:?}")) }
}

/// The path, in the normalized numbering, of the first instruction (function
/// by function, depth first) that is not a constant and points at `at`.
fn path_of(program: &Program, at: Pos) -> Option<Vec<u32>> {
    program.functions.iter().enumerate().find_map(|(f, function)| {
        let mut path = vec![f as u32];
        find_in(&function.body, at, &mut path).then_some(path)
    })
}

fn find_in(block: &Block, at: Pos, path: &mut Vec<u32>) -> bool {
    let kept = block.insts.iter().filter(|inst| !matches!(inst.op, Op::Const(_)));
    for (i, inst) in kept.enumerate() {
        path.push(i as u32);
        if inst.at == at {
            return true;
        }
        if let Op::Switch { arms, .. } = &inst.op {
            for (k, arm) in arms.iter().enumerate() {
                path.push(k as u32);
                if find_in(&arm.body, at, path) {
                    return true;
                }
                path.pop();
            }
        }
        path.pop();
    }
    false
}

/// An operand once constants are folded into their uses.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Operand {
    Param(u32),
    Out { inst: u32, output: u32 },
    Lit(Literal),
}

/// A block with its constants deleted and the rest renumbered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Normal {
    params: u32,
    insts: Vec<NormalOp>,
    results: Vec<Operand>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum NormalOp {
    Prim { prim: Prim, args: Vec<Operand> },
    Call { func: u32, args: Vec<Operand> },
    Switch { selector: Operand, arms: Vec<NormalArm>, outputs: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NormalArm {
    guard: Option<Literal>,
    args: Vec<Operand>,
    body: Normal,
}

/// Deletes `block`'s constants, replacing every use of one by its literal,
/// and renumbers the instructions left, recursing into switch arms.
fn normalize(block: &Block) -> Normal {
    let mut literal: Vec<Option<&Literal>> = Vec::with_capacity(block.insts.len());
    let mut renumbered = Vec::with_capacity(block.insts.len());
    let mut kept = 0u32;
    for inst in &block.insts {
        match &inst.op {
            Op::Const(lit) => {
                literal.push(Some(lit));
                renumbered.push(u32::MAX);
            }
            _ => {
                literal.push(None);
                renumbered.push(kept);
                kept += 1;
            }
        }
    }
    let operand = |v: &Value| match *v {
        Value::Param(i) => Operand::Param(i),
        Value::Out { inst, output } => match literal.get(inst as usize) {
            Some(Some(lit)) => Operand::Lit((*lit).clone()),
            // An operand past the block stays out of range, so it still
            // differs from any well-formed one.
            Some(None) => Operand::Out { inst: renumbered[inst as usize], output },
            None => Operand::Out { inst: u32::MAX, output },
        },
    };
    let operands = |vs: &[Value]| vs.iter().map(operand).collect::<Vec<_>>();
    let insts = block
        .insts
        .iter()
        .filter_map(|inst| match &inst.op {
            Op::Const(_) => None,
            Op::Prim { prim, args } => Some(NormalOp::Prim { prim: *prim, args: operands(args) }),
            Op::Call { func, args } => Some(NormalOp::Call { func: *func, args: operands(args) }),
            Op::Switch { selector, arms, outputs } => Some(NormalOp::Switch {
                selector: operand(selector),
                arms: arms
                    .iter()
                    .map(|arm| NormalArm {
                        guard: arm.guard.clone(),
                        args: operands(&arm.args),
                        body: normalize(&arm.body),
                    })
                    .collect(),
                outputs: *outputs,
            }),
        })
        .collect();
    Normal { params: block.params, insts, results: operands(&block.results) }
}

/// The two programs, for naming the functions their calls reach.
struct Names<'p> {
    a: &'p Program,
    b: &'p Program,
}

/// Compares two normalized blocks; `context` prefixes every sentence and
/// names the block (`·𐑨𐑚𐑕: instruction 3 arm 1: `).
fn compare_block(a: &Normal, b: &Normal, context: &str, names: &Names) -> Result<(), String> {
    if a.params != b.params {
        return Err(format!(
            "{context}takes {}, not {}",
            count(b.params as usize, "parameter"),
            a.params
        ));
    }
    for (i, (x, y)) in a.insts.iter().zip(&b.insts).enumerate() {
        compare_op(x, y, i, context, names)?;
    }
    if a.insts.len() != b.insts.len() {
        return Err(format!(
            "{context}has {} besides constants, not {}",
            count(b.insts.len(), "instruction"),
            a.insts.len()
        ));
    }
    if a.results.len() != b.results.len() {
        return Err(format!(
            "{context}gives {}, not {}",
            count(b.results.len(), "result"),
            a.results.len()
        ));
    }
    for (j, (x, y)) in a.results.iter().zip(&b.results).enumerate() {
        if x != y {
            return Err(format!("{context}result {j} is {}, not {}", operand(y), operand(x)));
        }
    }
    Ok(())
}

fn compare_op(a: &NormalOp, b: &NormalOp, i: usize, context: &str, names: &Names) -> Result<(), String> {
    let here = format!("{context}instruction {i}");
    let args = |x: &[Operand], y: &[Operand]| -> Result<(), String> {
        if x.len() != y.len() {
            return Err(format!("{here} takes {}, not {}", count(y.len(), "argument"), x.len()));
        }
        for (k, (p, q)) in x.iter().zip(y).enumerate() {
            if p != q {
                return Err(format!("{here} reads {} as argument {k}, not {}", operand(q), operand(p)));
            }
        }
        Ok(())
    };
    match (a, b) {
        (NormalOp::Prim { prim: p, args: x }, NormalOp::Prim { prim: q, args: y }) if p == q => {
            args(x, y)
        }
        (NormalOp::Call { func: f, args: x }, NormalOp::Call { func: g, args: y }) if f == g => {
            args(x, y)
        }
        (
            NormalOp::Switch { selector: s, arms: x, outputs: m },
            NormalOp::Switch { selector: t, arms: y, outputs: n },
        ) => {
            if s != t {
                return Err(format!("{here} switches on {}, not {}", operand(t), operand(s)));
            }
            if m != n {
                return Err(format!("{here} gives {}, not {m}", count(*n as usize, "result")));
            }
            if x.len() != y.len() {
                return Err(format!("{here} has {}, not {}", count(y.len(), "arm"), x.len()));
            }
            for (k, (p, q)) in x.iter().zip(y).enumerate() {
                if p.guard != q.guard {
                    return Err(format!(
                        "{here} arm {k} has {}, not {}",
                        guard(q.guard.as_ref()),
                        guard(p.guard.as_ref())
                    ));
                }
                let arm = format!("{here} arm {k}");
                if p.args.len() != q.args.len() {
                    return Err(format!(
                        "{arm} takes {}, not {}",
                        count(q.args.len(), "through-port"),
                        p.args.len()
                    ));
                }
                for (j, (u, v)) in p.args.iter().zip(&q.args).enumerate() {
                    if u != v {
                        return Err(format!(
                            "{arm} reads {} at through-port {j}, not {}",
                            operand(v),
                            operand(u)
                        ));
                    }
                }
                compare_block(&p.body, &q.body, &format!("{arm}: "), names)?;
            }
            Ok(())
        }
        _ => Err(format!("{here} is {}, not {}", op(b, names.b), op(a, names.a))),
    }
}

fn op(op: &NormalOp, program: &Program) -> String {
    match op {
        NormalOp::Prim { prim, .. } => format!("the primitive {}", prim.letter()),
        NormalOp::Call { func, .. } => match program.functions.get(*func as usize) {
            Some(f) => format!("a call of ·{}", f.name),
            None => format!("a call of definition {func}"),
        },
        NormalOp::Switch { .. } => "a switch".to_owned(),
    }
}

fn operand(v: &Operand) -> String {
    match v {
        Operand::Param(i) => format!("parameter {i}"),
        Operand::Out { inst, output } => format!("output {output} of instruction {inst}"),
        Operand::Lit(lit) => format!("the constant {}", literal(lit)),
    }
}

fn guard(g: Option<&Literal>) -> String {
    match g {
        Some(lit) => format!("the guard {}", literal(lit)),
        None => "no guard".to_owned(),
    }
}

/// A literal as the sheet writes it.
fn literal(lit: &Literal) -> String {
    match lit {
        Literal::Int(n) => n.to_string(),
        Literal::Text(t) => format!("«{t}»"),
        Literal::Nil => shawline_vm::builtin::EMPTY_LIST_NAME.to_owned(),
    }
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

#[cfg(test)]
mod tests {
    use shawline_ir::ir::{Arm, Function, Inst};

    use super::*;

    const MAIN: &str = "𐑥𐑱𐑯";

    fn at(row: usize) -> Pos {
        Pos::new(row, 4)
    }

    fn konst(n: i64, row: usize) -> Inst {
        Inst { op: Op::Const(Literal::Int(n)), at: at(row) }
    }

    fn prim(prim: Prim, args: &[Value], row: usize) -> Inst {
        Inst { op: Op::Prim { prim, args: args.to_vec() }, at: at(row) }
    }

    fn out(inst: u32) -> Value {
        Value::Out { inst, output: 0 }
    }

    fn main(insts: Vec<Inst>, results: Vec<Value>) -> Program {
        let body = Block { params: 0, insts, results };
        Program { functions: vec![Function { name: MAIN.to_owned(), body, at: Pos::new(0, 3) }], main: 0 }
    }

    /// `(3 𐑐 4) 𐑑 5`, its constants first.
    fn sum_times() -> Program {
        main(
            vec![
                konst(3, 1),
                konst(4, 2),
                prim(Prim::Add, &[out(0), out(1)], 3),
                konst(5, 4),
                prim(Prim::Mul, &[out(2), out(3)], 5),
            ],
            vec![out(4)],
        )
    }

    #[test]
    fn moving_a_constant_is_the_same_program() {
        let a = sum_times();
        let b = main(
            vec![
                konst(5, 9),
                konst(4, 8),
                konst(3, 7),
                prim(Prim::Add, &[out(2), out(1)], 6),
                prim(Prim::Mul, &[out(3), out(0)], 5),
            ],
            vec![out(4)],
        );
        assert_eq!(same_program(&a, &b), Ok(()));
        assert_eq!(same_run(&a, &b), Ok(()));
        assert_eq!(outcome(&a), Outcome::Printed("35\n".to_owned()));
    }

    #[test]
    fn a_constant_is_compared_by_value() {
        let a = sum_times();
        let mut b = sum_times();
        b.functions[0].body.insts[3] = konst(6, 4);
        let e = same_program(&a, &b).unwrap_err();
        assert_eq!(e, "·𐑥𐑱𐑯: instruction 1 reads the constant 6 as argument 1, not the constant 5");
    }

    /// `1 𐑐 2` and `1 𐑚 2`, in the given order, printed in the same order.
    fn add_and_sub(add_first: bool) -> Program {
        let (add, sub) = (prim(Prim::Add, &[out(0), out(1)], 5), prim(Prim::Sub, &[out(0), out(1)], 6));
        let (insts, results) = if add_first {
            (vec![konst(1, 1), konst(2, 2), add, sub], vec![out(2), out(3)])
        } else {
            (vec![konst(1, 1), konst(2, 2), sub, add], vec![out(3), out(2)])
        };
        main(insts, results)
    }

    #[test]
    fn swapping_independent_primitives_is_a_different_program() {
        let (a, b) = (add_and_sub(true), add_and_sub(false));
        let e = same_program(&a, &b).unwrap_err();
        assert_eq!(e, "·𐑥𐑱𐑯: instruction 0 is the primitive 𐑚, not the primitive 𐑐");
        // A run can't tell, which is why the order is checked statically.
        assert_eq!(same_run(&a, &b), Ok(()));
    }

    #[test]
    fn rewiring_an_argument_is_a_different_program() {
        let a = add_and_sub(true);
        let mut b = add_and_sub(true);
        b.functions[0].body.insts[3] = prim(Prim::Sub, &[out(1), out(0)], 6);
        let e = same_program(&a, &b).unwrap_err();
        assert_eq!(e, "·𐑥𐑱𐑯: instruction 1 reads the constant 2 as argument 0, not the constant 1");
        assert!(same_run(&a, &b).is_err());
        // From a parameter to an instruction's output.
        let f = |args: &[Value]| {
            let insts = vec![prim(Prim::Show, &[Value::Param(0)], 1), prim(Prim::Pair, args, 2)];
            Block { params: 1, insts, results: vec![out(1)] }
        };
        let mut a = add_and_sub(true);
        let helper = |body| Function { name: "𐑨𐑚𐑕".to_owned(), body, at: Pos::new(20, 3) };
        a.functions.push(helper(f(&[Value::Param(0), out(0)])));
        let mut b = add_and_sub(true);
        b.functions.push(helper(f(&[out(0), out(0)])));
        let e = same_program(&a, &b).unwrap_err();
        assert_eq!(e, "·𐑨𐑚𐑕: instruction 1 reads output 0 of instruction 0 as argument 0, not parameter 0");
    }

    #[test]
    fn swapping_two_results_is_a_different_program() {
        let a = add_and_sub(true);
        let mut b = add_and_sub(true);
        b.functions[0].body.results.reverse();
        let e = same_program(&a, &b).unwrap_err();
        assert_eq!(e, "·𐑥𐑱𐑯: result 0 is output 0 of instruction 1, not output 0 of instruction 0");
        assert_eq!(
            (outcome(&a), outcome(&b)),
            (Outcome::Printed("3\n-1\n".to_owned()), Outcome::Printed("-1\n3\n".to_owned()))
        );
        assert!(same_run(&a, &b).is_err());
    }

    /// A switch on 1 whose one arm divides 5 by 0, in an order that puts the
    /// division's constants first or last and the division at `row`.
    fn failing_arm(constants_first: bool, row: usize) -> Program {
        let div = |x, y| prim(Prim::Div, &[out(x), out(y)], row);
        let insts = if constants_first {
            vec![konst(5, 30), konst(0, 31), div(0, 1)]
        } else {
            vec![konst(0, 31), konst(5, 30), div(1, 0)]
        };
        let arm = Arm {
            guard: Some(Literal::Int(1)),
            args: vec![out(0)],
            body: Block { params: 1, insts, results: vec![out(2)] },
        };
        let selector = konst(1, 10);
        let switch = Inst { op: Op::Switch { selector: out(0), arms: vec![arm], outputs: 1 }, at: at(11) };
        let first = prim(Prim::Show, &[out(0)], 12);
        main(vec![selector, first, switch], vec![out(2), out(1)])
    }

    #[test]
    fn a_run_error_maps_to_the_same_path_in_both_orders() {
        let (a, b) = (failing_arm(true, 40), failing_arm(false, 50));
        assert_eq!(same_program(&a, &b), Ok(()));
        let failed = Outcome::Failed { code: "R002".to_owned(), at: Some(vec![0, 1, 0, 0]) };
        assert_eq!(outcome(&a), failed);
        assert_eq!(outcome(&b), failed);
        assert_eq!(same_run(&a, &b), Ok(()));
    }

    #[test]
    fn an_error_at_no_instruction_has_no_path() {
        let mut p = add_and_sub(true);
        p.functions[0].body.insts[2].at = Pos::new(0, 3);
        assert_eq!(path_of(&p, Pos::new(0, 3)), Some(vec![0, 0]));
        assert_eq!(path_of(&p, Pos::new(99, 99)), None);
        // A constant can't fail, so it is never the instruction found.
        assert_eq!(path_of(&p, at(1)), None);
    }

    #[test]
    fn guards_and_arm_bodies_are_compared() {
        let a = failing_arm(true, 40);
        let mut b = failing_arm(true, 40);
        let Op::Switch { arms, .. } = &mut b.functions[0].body.insts[2].op else { unreachable!() };
        arms[0].guard = None;
        assert_eq!(
            same_program(&a, &b).unwrap_err(),
            "·𐑥𐑱𐑯: instruction 1 arm 0 has no guard, not the guard 1"
        );
        let mut c = failing_arm(true, 40);
        let Op::Switch { arms, .. } = &mut c.functions[0].body.insts[2].op else { unreachable!() };
        arms[0].body.insts[2] = prim(Prim::Mul, &[out(0), out(1)], 40);
        assert_eq!(
            same_program(&a, &c).unwrap_err(),
            "·𐑥𐑱𐑯: instruction 1 arm 0: instruction 0 is the primitive 𐑑, not the primitive 𐑛"
        );
    }
}
