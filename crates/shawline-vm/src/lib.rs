//! The bytecode virtual machine and its textual assembler/disassembler.
//!
//! Contract: `bytecode.rs`, written by the lead at Gate P1 and read-only to
//! agents. Built in Wave A (agent A4). See `docs/HISTORY.md`.

mod asm;
pub mod builtin;
pub mod bytecode;
mod record;
mod show;
pub mod trace;
mod value;
mod verify;
mod vm;

pub use asm::{assemble, disassemble};
pub use trace::{
    MAX_TRACE_EVENTS, StepEvent, StepKind, StepTrace, StopReason, Traced, TracedOutput,
    run_traced, show, step_through,
};
pub use value::equal;
pub use vm::{MAX_CELLS, MAX_FRAMES, MAX_OUTPUT, MAX_REGISTERS, run};

/// The code for malformed bytecode or `.shawasm`, which SPEC §14 leaves
/// unassigned: `A` for assembler.
pub const MALFORMED: shawline_grid::Code = "A001";
