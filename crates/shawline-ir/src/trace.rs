//! Values on wires: a traced run mapped back onto the drawing, for Studio's
//! live value badges (PLAN P7), and bounded step-through events aligned with
//! SPEC §10 evaluation order (PLAN P13).
//!
//! Lead-owned contract: the types and signatures here are frozen; agent T
//! implements behind them.

use shawline_grid::{Diagnostic, Pos};
use shawline_syntax::ast::Sheet;
use shawline_vm::bytecode::{FuncId, Value};

use crate::ir::Program;

/// The value each wire carried, as far as the run got.
#[derive(Clone, Debug, Default)]
pub struct SheetTrace {
    /// `(wire, value)` pairs: `wire` indexes `Diagram::wires`, as
    /// `ast::Edge::wire` does. Each wire carries the value its source
    /// produced during the first call of its definition. A definition's
    /// parameter wires carry the arguments that first call received.
    /// Sorted by wire, at most one entry per wire. A wire is missing only
    /// when its source never ran: an untaken switch arm, a definition never
    /// called, or a run that stopped first.
    pub wires: Vec<(usize, Value)>,
    /// The runtime error that ended the run, as `run` would report it.
    pub error: Option<Diagnostic>,
    /// The run used up its step budget before finishing.
    pub stopped: bool,
}

/// An arm of a switch that did not run, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UntakenArm {
    /// Zero-based arm index (top to bottom).
    pub arm: usize,
    /// The arm's guard printed, or `None` for the default arm.
    pub guard: Option<String>,
    /// Human-readable reason, e.g. `"guard 1, selector 0"`.
    pub reason: String,
}

/// One drawing-level step-through event in SPEC §10 evaluation order.
#[derive(Clone, Debug)]
pub enum SheetStep {
    /// A token carrying `value` moved along `Diagram::wires[wire]`.
    WireToken { wire: usize, value: Value },
    /// The node, constant, or call at `at` evaluated.
    NodeEval { func: FuncId, at: Pos, outputs: Vec<Value> },
    /// A definition activation began (`tail` is true when reusing its frame).
    CallEnter {
        func: FuncId,
        depth: usize,
        args: Vec<Value>,
        tail: bool,
    },
    /// A definition activation returned.
    CallReturn {
        func: FuncId,
        depth: usize,
        results: Vec<Value>,
    },
    /// A switch evaluated its selector, selecting `taken` (if any) and
    /// skipping every arm in `untaken` with an explicit reason.
    SwitchEval {
        func: FuncId,
        at: Pos,
        selector: Value,
        taken: Option<usize>,
        untaken: Vec<UntakenArm>,
    },
}

/// A bounded step-through trace mapped back onto a sheet's drawing.
#[derive(Clone, Debug, Default)]
pub struct SheetStepTrace {
    /// Drawing-level events in execution order (at most `max_events`).
    pub events: Vec<SheetStep>,
    /// Total VM instructions executed before finishing, faulting, or stopping.
    pub steps: u64,
    /// The runtime error that ended the run, as `run` would report it.
    pub error: Option<Diagnostic>,
    /// The run exhausted its `steps` budget before finishing.
    pub stopped: bool,
    /// More than `max_events` events occurred, so `events` was capped.
    pub truncated: bool,
}

/// Compiles `program`, runs it traced for at most `steps` instructions, and
/// maps the recorded values onto `sheet`'s wires. `program` must be what
/// [`crate::lower`] made from `sheet`.
pub fn trace(sheet: &Sheet, program: &Program, steps: u64) -> SheetTrace {
    crate::wires::trace(sheet, program, steps)
}

/// Compiles `program`, runs it with bounded step-through tracing for at most
/// `steps` VM instructions, and maps events onto `sheet`'s drawing (at most
/// `max_events` events). `program` must be what [`crate::lower`] made from
/// `sheet`.
pub fn step_trace(
    sheet: &Sheet,
    program: &Program,
    steps: u64,
    max_events: usize,
) -> SheetStepTrace {
    crate::wires::step_trace(sheet, program, steps, max_events)
}
