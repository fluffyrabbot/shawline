//! Tracing: the values a run computes, for Studio's live value badges
//! (PLAN P7), and bounded step-through events in SPEC §10 evaluation order
//! (PLAN P13).
//!
//! Lead-owned contract: the types and signatures here are frozen; agent T
//! implements behind them, adding private modules as needed.

use shawline_grid::{Diagnostic, Pos};

use crate::bytecode::{FuncId, Label, Module, Prim, Value};
use crate::record::{Recorder, StepRecorder};
use crate::vm::{Halt, Limits, dispatch};

/// Default cap on recorded step events for [`step_through`], keeping memory
/// bounded even when a caller supplies a large step budget.
pub const MAX_TRACE_EVENTS: usize = 100_000;

/// One value an instruction wrote during the first activation of its
/// function.
#[derive(Clone, Debug)]
pub struct TracedOutput {
    pub func: FuncId,
    /// An index into that function's `code`.
    pub instr: u32,
    /// Which of the instruction's outputs: 0 for most, 0 or 1 for the
    /// two-output primitives, the result ordinal for a call.
    pub output: u16,
    pub value: Value,
}

/// A traced run. Compare its values with [`crate::equal`], never `==`.
#[derive(Clone, Debug, Default)]
pub struct Traced {
    /// Every output written during the first activation of each function,
    /// in execution order. Later activations aren't recorded, so a deep
    /// recursion costs no more to trace than a shallow one.
    pub outputs: Vec<TracedOutput>,
    /// The arguments each function's first activation received, in the order
    /// the functions were first called.
    pub calls: Vec<(FuncId, Vec<Value>)>,
    /// `main`'s results, when the run finished.
    pub results: Option<Vec<Value>>,
    /// The runtime error that ended the run, with the code and position
    /// [`crate::run`] would report.
    pub error: Option<Diagnostic>,
    /// The run used up its `steps` before finishing. Not an error: a live
    /// editor shows what was computed so far.
    pub stopped: bool,
}

/// Why a [`StepTrace`] stopped before `main` returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The run exhausted its `steps` instruction budget.
    StepLimit,
}

/// One executed VM step in SPEC §10 evaluation order.
#[derive(Clone, Debug)]
pub struct StepEvent {
    /// Zero-based VM instruction tick.
    pub step: u64,
    /// Call stack depth below `main` (0 inside `main`; flat across tail calls).
    pub depth: usize,
    pub func: FuncId,
    /// Index into that function's `code`.
    pub instr: u32,
    /// Source cell from that instruction's span.
    pub at: Pos,
    pub kind: StepKind,
}

/// What happened during a [`StepEvent`].
#[derive(Clone, Debug)]
pub enum StepKind {
    /// Loaded a constant value.
    Const { output: u16, value: Value },
    /// Moved a value between registers.
    Move { value: Value },
    /// Evaluated a primitive on `inputs`, producing `outputs`.
    Prim { prim: Prim, inputs: Vec<Value>, outputs: Vec<Value> },
    /// Entered `callee` in a new frame with `args`.
    Call { callee: FuncId, args: Vec<Value> },
    /// Replaced the current frame with `callee` and `args` (constant stack).
    TailCall { callee: FuncId, args: Vec<Value> },
    /// Returned `results` from the current activation to `caller` (`None` for
    /// `main`).
    Return { results: Vec<Value>, caller: Option<(FuncId, u32)> },
    /// Tested a switch arm's guard against the selector. When `!matched`,
    /// `reason` states why the arm was skipped (for example
    /// `"guard 1, selector 0"`).
    Guard {
        selector: Value,
        guard: Value,
        matched: bool,
        reason: Option<String>,
    },
    /// Jumped unconditionally (for example past remaining switch arms once an
    /// earlier arm matched).
    Jump { target: Label },
    /// No switch arm matched and there was no default arm (`R005`).
    NoMatch,
}

/// A bounded step-through trace of `main` in SPEC §10 evaluation order.
/// Compare its values with [`crate::equal`], never `==`.
#[derive(Clone, Debug, Default)]
pub struct StepTrace {
    /// Recorded steps in execution order (at most `max_events`).
    pub events: Vec<StepEvent>,
    /// Total VM instructions executed before finishing, faulting, or stopping.
    pub steps: u64,
    /// `main`'s results, when the run finished.
    pub results: Option<Vec<Value>>,
    /// The runtime error that ended the run, with the code and position
    /// [`crate::run`] would report.
    pub error: Option<Diagnostic>,
    /// The run exhausted its `steps` budget before finishing.
    pub stopped: bool,
    /// Why execution stopped early, when `stopped` is true.
    pub stop_reason: Option<StopReason>,
    /// More than `max_events` steps occurred, so `events` was capped.
    pub truncated: bool,
}

/// Runs `main` exactly as [`crate::run`] does, with the same limits and
/// errors, recording as it goes, and executes at most `steps` instructions.
pub fn run_traced(module: &Module, steps: u64) -> Traced {
    let mut rec = Recorder::new(steps);
    let mut step_rec = StepRecorder::default();
    match dispatch::<true, false>(module, Limits::SPEC, &mut rec, &mut step_rec) {
        Ok((results, _)) => rec.traced.results = Some(results),
        Err(Halt::Error(e)) => rec.traced.error = Some(e),
        Err(Halt::Stopped) => rec.traced.stopped = true,
    }
    rec.traced
}

/// Runs `main` under SPEC §10 limits, recording step-by-step execution events
/// in evaluation order. Executes at most `steps` instructions and records at
/// most `max_events` events so non-terminating programs cannot hang or OOM.
pub fn step_through(module: &Module, steps: u64, max_events: usize) -> StepTrace {
    let mut rec = Recorder::default();
    let mut step_rec = StepRecorder::new(steps, max_events);
    match dispatch::<false, true>(module, Limits::SPEC, &mut rec, &mut step_rec) {
        Ok((results, _)) => step_rec.trace.results = Some(results),
        Err(Halt::Error(e)) => step_rec.trace.error = Some(e),
        Err(Halt::Stopped) => {
            step_rec.trace.stopped = true;
            step_rec.trace.stop_reason = Some(StopReason::StepLimit);
        }
    }
    step_rec.trace
}

/// `value` printed as SPEC §9 prints it, cut to at most `max_chars`
/// characters, the last of which is `…` when it was cut. Never builds the
/// whole printed form, so a vast shared value is as cheap as a small one.
pub fn show(value: &Value, max_chars: usize) -> String {
    crate::show::show(value, max_chars)
}
