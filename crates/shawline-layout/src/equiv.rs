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

use shawline_ir::ir::Program;

/// `Ok` when `a` and `b` are the same program with positions erased (module
/// docs); otherwise a sentence naming the first difference found, such as
/// `·𐑨𐑚𐑕: instruction 2 reads output 0 of instruction 1, not parameter 0`.
pub fn same_program(a: &Program, b: &Program) -> Result<(), String> {
    let _ = (a, b);
    todo!("checker: same_program")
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
    let _ = program;
    todo!("checker: outcome")
}

/// `Ok` when running `a` and `b` gives the same [`Outcome`]; otherwise a
/// sentence giving both.
pub fn same_run(a: &Program, b: &Program) -> Result<(), String> {
    let (x, y) = (outcome(a), outcome(b));
    if x == y { Ok(()) } else { Err(format!("runs differ: {x:?} against {y:?}")) }
}
