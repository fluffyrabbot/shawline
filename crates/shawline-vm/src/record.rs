//! What a traced run remembers: the writes of each function's first
//! activation, and its step budget.
//!
//! Recorded values keep their cells alive, so a traced run can count more
//! live cells than [`crate::run`] would and reach `R008` sooner. Only a value
//! a first activation saw can be kept, so it takes a sheet that builds and
//! drops millions of cells early to notice.

use shawline_grid::Pos;

use crate::bytecode::{FuncId, Module, Value};
use crate::show::show;
use crate::trace::{StepEvent, StepKind, StepTrace, Traced, TracedOutput};

/// Max characters printed for a guard or selector inside an untaken-arm reason,
/// keeping step events bounded even for huge shared DAGs.
const GUARD_SHOW_CHARS: usize = 32;

/// Recording state for [`crate::vm::dispatch`]. An untraced run holds the
/// default, which is never touched.
#[derive(Default)]
pub(crate) struct Recorder {
    /// Instructions left to execute.
    steps: u64,
    /// Which functions have started an activation.
    seen: Vec<bool>,
    /// One per live frame: whether its current activation is its function's
    /// first. A tail call starts a new activation in the same frame.
    first: Vec<bool>,
    /// Tail calls made by first activations, as `(depth, func, instr)`. Their
    /// outputs are the results their frame eventually returns. Each first
    /// activation makes at most one, so this stays as short as the module.
    pending: Vec<(usize, FuncId, u32)>,
    pub traced: Traced,
}

impl Recorder {
    pub(crate) fn new(steps: u64) -> Recorder {
        Recorder { steps, ..Recorder::default() }
    }

    /// `main` starts its first activation with no arguments.
    pub(crate) fn start(&mut self, module: &Module) {
        self.seen = vec![false; module.functions.len()];
        self.call(module.main, &[]);
    }

    /// Spends a step, or reports that none are left.
    #[inline]
    pub(crate) fn tick(&mut self) -> bool {
        if self.steps == 0 {
            return false;
        }
        self.steps -= 1;
        true
    }

    /// Instruction `instr` of `func`, running in the top frame, wrote `value`.
    #[inline]
    pub(crate) fn write(&mut self, func: FuncId, instr: usize, output: u16, value: &Value) {
        if self.top() {
            self.record(func, instr, output, value);
        }
    }

    /// A new frame starts an activation of `func`.
    pub(crate) fn call(&mut self, func: FuncId, args: &[Value]) {
        let first = self.enter(func, args);
        self.first.push(first);
    }

    /// The frame at `depth`, running instruction `instr` of `from`, becomes
    /// an activation of `func`.
    pub(crate) fn tail(&mut self, depth: usize, from: FuncId, instr: usize, func: FuncId, args: &[Value]) {
        if self.top() {
            self.pending.push((depth, from, instr as u32));
        }
        let first = self.enter(func, args);
        *self.first.last_mut().expect("a running frame") = first;
    }

    /// The frame at `depth` returned `results`, into the caller's `Call` at
    /// `caller` if there is one.
    pub(crate) fn ret(&mut self, depth: usize, results: &[Value], caller: Option<(FuncId, usize)>) {
        while let Some(&(d, func, instr)) = self.pending.last()
            && d == depth
        {
            self.pending.pop();
            for (k, v) in results.iter().enumerate() {
                self.record(func, instr as usize, k as u16, v);
            }
        }
        self.first.pop();
        if let Some((func, instr)) = caller
            && self.top()
        {
            for (k, v) in results.iter().enumerate() {
                self.record(func, instr, k as u16, v);
            }
        }
    }

    fn top(&self) -> bool {
        self.first.last().copied().unwrap_or(false)
    }

    /// Marks `func` seen, keeping its arguments if this is its first
    /// activation.
    fn enter(&mut self, func: FuncId, args: &[Value]) -> bool {
        let seen = &mut self.seen[func as usize];
        let first = !*seen;
        *seen = true;
        if first {
            self.traced.calls.push((func, args.to_vec()));
        }
        first
    }

    fn record(&mut self, func: FuncId, instr: usize, output: u16, value: &Value) {
        self.traced.outputs.push(TracedOutput { func, instr: instr as u32, output, value: value.clone() });
    }
}

/// Step-by-step recording state for [`crate::vm::dispatch`]. An unstepped run
/// holds the default, which is never touched.
#[derive(Default)]
pub(crate) struct StepRecorder {
    steps_left: u64,
    max_events: usize,
    pub trace: StepTrace,
}

impl StepRecorder {
    pub(crate) fn new(steps: u64, max_events: usize) -> StepRecorder {
        StepRecorder { steps_left: steps, max_events, trace: StepTrace::default() }
    }

    /// Spends a step and advances the executed step count, or reports that no
    /// steps remain.
    #[inline]
    pub(crate) fn tick(&mut self) -> bool {
        if self.steps_left == 0 {
            return false;
        }
        self.steps_left -= 1;
        true
    }

    /// Records `kind` at the current tick and advances [`StepTrace::steps`].
    /// When `max_events` is already reached, marks [`StepTrace::truncated`]
    /// instead of growing `events`.
    pub(crate) fn emit(&mut self, depth: usize, func: FuncId, instr: usize, at: Pos, kind: StepKind) {
        let step = self.trace.steps;
        self.trace.steps += 1;
        if self.trace.events.len() < self.max_events {
            self.trace.events.push(StepEvent {
                step,
                depth,
                func,
                instr: instr as u32,
                at,
                kind,
            });
        } else {
            self.trace.truncated = true;
        }
    }

    /// Formats the explicit untaken-arm reason for a failed guard check, with
    /// values clipped so huge shared DAGs stay bounded.
    pub(crate) fn guard_reason(guard: &Value, selector: &Value) -> String {
        format!(
            "guard {}, selector {}",
            show(guard, GUARD_SHOW_CHARS),
            show(selector, GUARD_SHOW_CHARS)
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::bytecode::Value;
    use crate::{StepKind, StopReason, Traced, assemble, equal, run, run_traced, step_through};

    /// `down(n)` recurses n times below main, then returns 0.
    const DOWN: &str = "
fn 𐑛𐑬𐑯 params 1 results 1 registers 2
  const k0 0
  const k1 1
  jne r0 k0 2
  ret r0 1
  const r1 k1
  prim 𐑚 r0 r0,r1
  call 𐑛𐑬𐑯 r0 1 r1 at 6:2
  ret r1 1
end
fn 𐑥𐑱𐑯 params 0 results 1 registers 1
  const k0 N
  const r0 k0
  call 𐑛𐑬𐑯 r0 1 r0
  ret r0 1
end
main 𐑥𐑱𐑯
";

    /// `count(n, acc)` tail-calls itself n times.
    const COUNT: &str = "
fn 𐑒𐑬𐑯𐑑 params 2 results 1 registers 3
  const k0 0
  const k1 1
  jne r0 k0 2
  ret r1 1
  const r2 k1
  prim 𐑚 r0 r0,r2
  prim 𐑐 r1 r1,r2
  tail 𐑒𐑬𐑯𐑑 r0 2
end
fn 𐑥𐑱𐑯 params 0 results 1 registers 3
  const k0 N
  const k1 0
  const r0 k0
  const r1 k1
  call 𐑒𐑬𐑯𐑑 r0 2 r2
  ret r2 1
end
main 𐑥𐑱𐑯
";

    fn traced(src: &str, n: u64, steps: u64) -> Traced {
        run_traced(&assemble(&src.replace(" N", &format!(" {n}"))).unwrap(), steps)
    }

    fn written(t: &Traced, func: u32, instr: u32) -> Vec<String> {
        let at = t.outputs.iter().filter(|o| (o.func, o.instr) == (func, instr));
        at.map(|o| format!("{}={}", o.output, o.value)).collect()
    }

    #[test]
    fn only_the_first_activation_is_recorded() {
        let t = traced(DOWN, 50, u64::MAX);
        assert_eq!(t.results, Some(vec![Value::Int(0)]));
        let calls: Vec<String> = t.calls.iter().map(|(f, a)| format!("{f}{a:?}")).collect();
        assert_eq!(calls, ["1[]", "0[Int(50)]"]);
        // The first activation's subtraction and the call it made, once each.
        assert_eq!(written(&t, 0, 3), ["0=49"]);
        assert_eq!(written(&t, 0, 4), ["0=0"]);
        assert_eq!(written(&t, 1, 1), ["0=0"]);
        // As few outputs as for a single level.
        assert_eq!(traced(DOWN, 50_000, u64::MAX).outputs.len(), t.outputs.len());
    }

    #[test]
    fn a_tail_call_outputs_its_frames_results() {
        let t = traced(COUNT, 1000, u64::MAX);
        assert_eq!(written(&t, 0, 5), ["0=1000"]);
        assert_eq!(written(&t, 1, 2), ["0=1000"]);
    }

    #[test]
    fn the_step_budget_stops_cleanly() {
        let t = traced(COUNT, 1_000_000, 1000);
        assert!(t.stopped && t.error.is_none() && t.results.is_none());
        assert_eq!(t.calls.len(), 2);
        assert_eq!(written(&t, 0, 3), ["0=999999"]);
        // Main's 3 up to the call, 5 per pass, 2 for the last and main's return.
        let exact = 3 + 5 * 10 + 2 + 1;
        assert!(traced(COUNT, 10, exact).results.is_some());
        assert!(traced(COUNT, 10, exact - 1).stopped);
    }

    #[test]
    fn errors_match_run() {
        let src = DOWN.replace(" N", " 1000000");
        let module = assemble(&src).unwrap();
        let (want, got) = (run(&module).unwrap_err(), run_traced(&module, u64::MAX).error.unwrap());
        assert_eq!((got.code, got.at), (want.code, want.at));
        assert_eq!(got.code, "R007");
    }

    #[test]
    fn step_through_records_guard_reasons_and_calls() {
        let src = "
fn 𐑐𐑦𐑒 params 1 results 1 registers 2
  const k0 1
  const k1 0
  const k2 10
  const k3 20
  jne r0 k0 3
  const r1 k2
  jump 7
  jne r0 k1 6
  const r1 k3
  jump 7
  nomatch at 4:2
  ret r1 1
end
fn 𐑥𐑱𐑯 params 0 results 1 registers 1
  const k0 0
  const r0 k0
  call 𐑐𐑦𐑒 r0 1 r0
  ret r0 1
end
main 𐑥𐑱𐑯
";
        let module = assemble(src).unwrap();
        let trace = step_through(&module, 100, 100);
        assert!(!trace.stopped && !trace.truncated && trace.error.is_none());
        assert_eq!(trace.results, Some(vec![Value::Int(20)]));

        let guards: Vec<_> = trace
            .events
            .iter()
            .filter_map(|e| match &e.kind {
                StepKind::Guard { selector, guard, matched, reason } => {
                    Some((selector.clone(), guard.clone(), *matched, reason.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(guards.len(), 2);
        assert!(equal(&guards[0].0, &Value::Int(0)) && equal(&guards[0].1, &Value::Int(1)));
        assert!(!guards[0].2);
        assert_eq!(guards[0].3.as_deref(), Some("guard 1, selector 0"));
        assert!(guards[1].2);
        assert_eq!(guards[1].3, None);

        let depths: Vec<_> = trace
            .events
            .iter()
            .filter_map(|e| match &e.kind {
                StepKind::Call { callee, .. } => Some(("call", e.depth, *callee)),
                StepKind::Return { caller, .. } => {
                    Some(("ret", e.depth, caller.map_or(99, |(f, _)| f)))
                }
                _ => None,
            })
            .collect();
        assert_eq!(depths, [("call", 0, 0), ("ret", 1, 1), ("ret", 0, 99)]);

        // Deterministic replay produces the exact same sequence and step count.
        let again = step_through(&module, 100, 100);
        assert_eq!(again.steps, trace.steps);
        assert_eq!(again.events.len(), trace.events.len());
    }

    #[test]
    fn step_through_keeps_tail_call_depth_flat_and_caps_loops() {
        let src = "
fn 𐑤𐑵𐑐 params 1 results 1 registers 2
  const k0 1
  const r1 k0
  prim 𐑐 r0 r0,r1
  tail 𐑤𐑵𐑐 r0 1
end
fn 𐑥𐑱𐑯 params 0 results 1 registers 1
  const k0 0
  const r0 k0
  call 𐑤𐑵𐑐 r0 1 r0
  ret r0 1
end
main 𐑥𐑱𐑯
";
        let module = assemble(src).unwrap();
        let trace = step_through(&module, 40, 12);
        assert!(trace.stopped);
        assert_eq!(trace.stop_reason, Some(StopReason::StepLimit));
        assert!(trace.truncated);
        assert_eq!(trace.events.len(), 12);
        assert_eq!(trace.steps, 40);
        assert!(trace.results.is_none() && trace.error.is_none());
        let tail_depths: Vec<_> = trace
            .events
            .iter()
            .filter_map(|e| matches!(e.kind, StepKind::TailCall { .. }).then_some(e.depth))
            .collect();
        assert!(!tail_depths.is_empty());
        assert!(tail_depths.iter().all(|&d| d == 1));
    }

    #[test]
    fn step_through_reports_nomatch_and_matches_runtime_errors() {
        let nomatch_src = "
fn 𐑥𐑱𐑯 params 0 results 1 registers 1
  const k0 5
  const k1 1
  const r0 k0
  jne r0 k1 3
  ret r0 1
  nomatch at 4:3
end
main 𐑥𐑱𐑯
";
        let module = assemble(nomatch_src).unwrap();
        let trace = step_through(&module, 100, 100);
        let want = run(&module).unwrap_err();
        let got = trace.error.unwrap();
        assert_eq!((got.code, got.at), (want.code, want.at));
        assert_eq!(got.code, "R005");
        assert!(matches!(trace.events.last().unwrap().kind, StepKind::NoMatch));
    }

    #[test]
    fn step_through_records_two_output_primitives_and_zero_event_cap() {
        let src = "
fn 𐑥𐑱𐑯 params 0 results 2 registers 2
  const k0 (3 7)
  const r0 k0
  prim 𐑜 r0,r1 r0
  ret r0 2
end
main 𐑥𐑱𐑯
";
        let module = assemble(src).unwrap();
        let trace = step_through(&module, 100, 100);
        assert_eq!(trace.results, Some(vec![Value::Int(3), Value::Int(7)]));
        let outputs = trace
            .events
            .iter()
            .find_map(|e| match &e.kind {
                StepKind::Prim { outputs, .. } => Some(outputs.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(outputs, vec![Value::Int(3), Value::Int(7)]);

        let capped = step_through(&module, 100, 0);
        assert!(capped.events.is_empty());
        assert!(capped.truncated);
        assert_eq!(capped.results, Some(vec![Value::Int(3), Value::Int(7)]));
    }
}
