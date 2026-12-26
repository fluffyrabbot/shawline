//! A traced run mapped back onto the drawing: which value each wire carried.
//!
//! The chain is wire → AST edge → IR value → bytecode instruction. An edge's
//! source is a scope parameter or a node output. A node is the IR
//! instruction with the same word position, and [`compile_mapped`] says
//! which bytecode instructions carry out each IR instruction, so a recorded
//! write names its IR value directly. Two kinds of value have no instruction
//! of their own and are derived instead:
//!
//! - a parameter is the first call's argument, or for a switch arm, the value
//!   the switch passed in;
//! - a switch output is the matching result of the arm the selector chose.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use shawline_grid::Pos;
use shawline_syntax::ast::{Endpoint, Graph, Literal, NodeKind, Sheet};
use shawline_vm::bytecode::{FuncId, Value};
use shawline_vm::{StepKind, Traced};

use crate::compile::{GuardSite, Path, compile_mapped, compile_traced};
use crate::ir::{self, Block, Op, Program};
use crate::lower::word;
use crate::trace::{SheetStep, SheetStepTrace, SheetTrace, UntakenArm};

/// Max characters printed for a guard or selector inside an untaken-arm reason.
const GUARD_SHOW_CHARS: usize = 32;

pub(crate) fn trace(sheet: &Sheet, program: &Program, steps: u64) -> SheetTrace {
    let (module, sites) = compile_mapped(program);
    let traced = shawline_vm::run_traced(&module, steps);
    let mut cx = Recorded::new(&traced, &sites);
    // R009 is found at main's final return, after everything has run.
    cx.complete = match &traced.error {
        None => !traced.stopped,
        Some(e) => e.code == "R009",
    };
    let mut wires = Vec::new();
    for (f, (def, func)) in sheet.definitions.iter().zip(&program.functions).enumerate() {
        let scope = Scope {
            func: f as u32,
            path: Rc::from([]),
            block: &func.body,
            parent: None,
        };
        cx.walk(&scope, &def.body, &mut wires);
    }
    wires.sort_by_key(|&(w, _)| w);
    wires.dedup_by_key(|&mut (w, _)| w);
    SheetTrace {
        wires,
        error: traced.error,
        stopped: traced.stopped,
    }
}

pub(crate) fn step_trace(
    sheet: &Sheet,
    program: &Program,
    steps: u64,
    max_events: usize,
) -> SheetStepTrace {
    let compiled = compile_traced(program);
    let vm_trace = shawline_vm::step_through(&compiled.module, steps, max_events);
    let index = DrawingIndex::build(sheet, program);
    let mut mapper = StepMapper::new(&index, &compiled.sites, &compiled.guards, max_events);
    mapper.start(program.main, !vm_trace.events.is_empty() || vm_trace.error.is_none());
    for event in &vm_trace.events {
        mapper.handle(event);
    }
    SheetStepTrace {
        events: mapper.events,
        steps: vm_trace.steps,
        error: vm_trace.error,
        stopped: vm_trace.stopped,
        truncated: mapper.truncated || vm_trace.truncated,
    }
}

/// Static lookup tables from IR scopes back to `Diagram::wires` indices and
/// switch metadata.
struct DrawingIndex {
    param_wires: HashMap<(FuncId, Path, u32), Vec<usize>>,
    out_wires: HashMap<(FuncId, Path, u32, u32), Vec<usize>>,
    switches: HashMap<(FuncId, Path, u32), SwitchMeta>,
}

struct SwitchMeta {
    at: Pos,
    guards: Vec<Option<Literal>>,
    arm_args: Vec<Vec<ir::Value>>,
    arm_results: Vec<Vec<ir::Value>>,
    outputs: u32,
}

impl DrawingIndex {
    fn build(sheet: &Sheet, program: &Program) -> Self {
        let mut index = Self {
            param_wires: HashMap::new(),
            out_wires: HashMap::new(),
            switches: HashMap::new(),
        };
        for (f, (def, func)) in sheet.definitions.iter().zip(&program.functions).enumerate() {
            index.walk(f as FuncId, &Rc::from([]), &func.body, &def.body);
        }
        index
    }

    fn walk(&mut self, func: FuncId, path: &Path, block: &Block, graph: &Graph) {
        let insts: HashMap<Pos, u32> = block
            .insts
            .iter()
            .enumerate()
            .map(|(i, inst)| (inst.at, i as u32))
            .collect();
        let inst_of = |n: usize| insts[&word(&graph.nodes[n])];
        for edge in &graph.edges {
            match edge.from {
                Endpoint::Param(p) => {
                    self.param_wires
                        .entry((func, path.clone(), p))
                        .or_default()
                        .push(edge.wire);
                }
                Endpoint::Output(n, k) => {
                    self.out_wires
                        .entry((func, path.clone(), inst_of(n), k))
                        .or_default()
                        .push(edge.wire);
                }
                Endpoint::Result(_) | Endpoint::Input(..) => {}
            }
        }
        for (n, node) in graph.nodes.iter().enumerate() {
            let NodeKind::Switch(switch) = &node.kind else {
                continue;
            };
            let i = inst_of(n);
            let Op::Switch { arms, outputs, .. } = &block.insts[i as usize].op else {
                unreachable!("a switch node lowers to a switch");
            };
            let meta = SwitchMeta {
                at: block.insts[i as usize].at,
                guards: arms.iter().map(|a| a.guard.clone()).collect(),
                arm_args: arms.iter().map(|a| a.args.clone()).collect(),
                arm_results: arms.iter().map(|a| a.body.results.clone()).collect(),
                outputs: *outputs,
            };
            self.switches.insert((func, path.clone(), i), meta);
            for (a, (ast_arm, ir_arm)) in switch.arms.iter().zip(arms).enumerate() {
                let arm_path: Path = path.iter().copied().chain([(i, a as u32)]).collect();
                self.walk(func, &arm_path, &ir_arm.body, &ast_arm.body);
            }
        }
    }
}

struct OpenSwitch {
    arm_path: Path,
    switch_path: Path,
    inst: u32,
    results: Vec<ir::Value>,
    outputs: u32,
}

struct FrameState {
    func: FuncId,
    depth: usize,
    values: HashMap<(Path, ir::Value), Value>,
    pending_call: Option<(Path, u32, Pos)>,
    pending_guards: HashMap<(Path, u32), Vec<Option<String>>>,
    open_switches: Vec<OpenSwitch>,
}

struct PendingTail {
    depth: usize,
    func: FuncId,
    path: Path,
    inst: u32,
    at: Pos,
    open_switches: Vec<OpenSwitch>,
    values: HashMap<(Path, ir::Value), Value>,
}

struct StepMapper<'a> {
    index: &'a DrawingIndex,
    sites: &'a [Vec<Option<crate::compile::Site>>],
    guards: &'a HashMap<(u32, u32), GuardSite>,
    max_events: usize,
    events: Vec<SheetStep>,
    truncated: bool,
    frames: Vec<FrameState>,
    pending_tails: Vec<PendingTail>,
}

impl<'a> StepMapper<'a> {
    fn new(
        index: &'a DrawingIndex,
        sites: &'a [Vec<Option<crate::compile::Site>>],
        guards: &'a HashMap<(u32, u32), GuardSite>,
        max_events: usize,
    ) -> Self {
        Self {
            index,
            sites,
            guards,
            max_events,
            events: Vec::new(),
            truncated: false,
            frames: Vec::new(),
            pending_tails: Vec::new(),
        }
    }

    fn push(&mut self, event: SheetStep) {
        if self.events.len() < self.max_events {
            self.events.push(event);
        } else {
            self.truncated = true;
        }
    }

    fn start(&mut self, main: FuncId, emit_enter: bool) {
        self.frames.push(FrameState {
            func: main,
            depth: 0,
            values: HashMap::new(),
            pending_call: None,
            pending_guards: HashMap::new(),
            open_switches: Vec::new(),
        });
        if emit_enter {
            self.push(SheetStep::CallEnter {
                func: main,
                depth: 0,
                args: Vec::new(),
                tail: false,
            });
        }
    }

    fn emit_param_wires(&mut self, func: FuncId, path: &Path, args: &[Value]) {
        for (p, value) in args.iter().enumerate() {
            if let Some(wires) = self.index.param_wires.get(&(func, path.clone(), p as u32)) {
                for &wire in wires {
                    self.push(SheetStep::WireToken {
                        wire,
                        value: value.clone(),
                    });
                }
            }
        }
    }

    fn emit_out_wires(&mut self, func: FuncId, path: &Path, inst: u32, outputs: &[Value]) {
        for (k, value) in outputs.iter().enumerate() {
            if let Some(wires) = self
                .index
                .out_wires
                .get(&(func, path.clone(), inst, k as u32))
            {
                for &wire in wires {
                    self.push(SheetStep::WireToken {
                        wire,
                        value: value.clone(),
                    });
                }
            }
        }
    }

    fn close_switches_for(&mut self, next_path: Option<&Path>) {
        let mut to_emit = Vec::new();
        if let Some(frame) = self.frames.last_mut() {
            while let Some(open) = frame.open_switches.last() {
                let stays_inside = next_path.is_some_and(|p| p.starts_with(&open.arm_path));
                if stays_inside {
                    break;
                }
                let open = frame.open_switches.pop().expect("checked non-empty");
                let outs: Vec<Value> = (0..open.outputs)
                    .filter_map(|k| {
                        let v = open.results.get(k as usize)?;
                        let value = frame.values.get(&(open.arm_path.clone(), *v))?.clone();
                        frame.values.insert(
                            (open.switch_path.clone(), ir::Value::Out { inst: open.inst, output: k }),
                            value.clone(),
                        );
                        Some(value)
                    })
                    .collect();
                to_emit.push((frame.func, open.switch_path, open.inst, outs));
            }
        }
        for (func, path, inst, outs) in to_emit {
            self.emit_out_wires(func, &path, inst, &outs);
        }
    }

    fn handle(&mut self, event: &shawline_vm::StepEvent) {
        let site = self
            .sites
            .get(event.func as usize)
            .and_then(|s| s.get(event.instr as usize))
            .and_then(Option::as_ref);
        match &event.kind {
            StepKind::Const { value, .. } => {
                if let Some(site) = site {
                    self.close_switches_for(Some(&site.path));
                    if let Some(frame) = self.frames.last_mut() {
                        frame.values.insert(
                            (site.path.clone(), ir::Value::Out { inst: site.inst, output: 0 }),
                            value.clone(),
                        );
                    }
                    let outs = std::slice::from_ref(value);
                    self.push(SheetStep::NodeEval {
                        func: event.func,
                        at: event.at,
                        outputs: outs.to_vec(),
                    });
                    self.emit_out_wires(event.func, &site.path, site.inst, outs);
                }
            }
            StepKind::Prim { outputs, .. } => {
                if let Some(site) = site {
                    self.close_switches_for(Some(&site.path));
                    if let Some(frame) = self.frames.last_mut() {
                        for (k, value) in outputs.iter().enumerate() {
                            frame.values.insert(
                                (
                                    site.path.clone(),
                                    ir::Value::Out {
                                        inst: site.inst,
                                        output: k as u32,
                                    },
                                ),
                                value.clone(),
                            );
                        }
                    }
                    self.push(SheetStep::NodeEval {
                        func: event.func,
                        at: event.at,
                        outputs: outputs.clone(),
                    });
                    self.emit_out_wires(event.func, &site.path, site.inst, outputs);
                }
            }
            StepKind::Call { callee, args } => {
                if let Some(site) = site {
                    self.close_switches_for(Some(&site.path));
                    if let Some(frame) = self.frames.last_mut() {
                        frame.pending_call = Some((site.path.clone(), site.inst, event.at));
                    }
                }
                let depth = self.frames.len();
                let root: Path = Rc::from([]);
                let mut values = HashMap::new();
                for (p, v) in args.iter().enumerate() {
                    values.insert((root.clone(), ir::Value::Param(p as u32)), v.clone());
                }
                self.frames.push(FrameState {
                    func: *callee,
                    depth,
                    values,
                    pending_call: None,
                    pending_guards: HashMap::new(),
                    open_switches: Vec::new(),
                });
                self.push(SheetStep::CallEnter {
                    func: *callee,
                    depth,
                    args: args.clone(),
                    tail: false,
                });
                self.emit_param_wires(*callee, &root, args);
            }
            StepKind::TailCall { callee, args } => {
                let mut saved_switches = Vec::new();
                let mut saved_values = HashMap::new();
                if let Some(site) = site {
                    self.close_switches_for(Some(&site.path));
                    if let Some(frame) = self.frames.last_mut() {
                        saved_switches = std::mem::take(&mut frame.open_switches);
                        saved_values = std::mem::take(&mut frame.values);
                    }
                    self.pending_tails.push(PendingTail {
                        depth: event.depth,
                        func: event.func,
                        path: site.path.clone(),
                        inst: site.inst,
                        at: event.at,
                        open_switches: saved_switches,
                        values: saved_values,
                    });
                }
                let root: Path = Rc::from([]);
                let mut values = HashMap::new();
                for (p, v) in args.iter().enumerate() {
                    values.insert((root.clone(), ir::Value::Param(p as u32)), v.clone());
                }
                if let Some(frame) = self.frames.last_mut() {
                    *frame = FrameState {
                        func: *callee,
                        depth: event.depth,
                        values,
                        pending_call: None,
                        pending_guards: HashMap::new(),
                        open_switches: Vec::new(),
                    };
                }
                self.push(SheetStep::CallEnter {
                    func: *callee,
                    depth: event.depth,
                    args: args.clone(),
                    tail: true,
                });
                self.emit_param_wires(*callee, &root, args);
            }
            StepKind::Return { results, caller } => {
                self.close_switches_for(None);
                let depth = self.frames.pop().map_or(event.depth, |f| f.depth);
                self.push(SheetStep::CallReturn {
                    func: event.func,
                    depth,
                    results: results.clone(),
                });
                // Unwind any tail calls recorded at this frame depth.
                while let Some(tail) = self.pending_tails.last()
                    && tail.depth == depth
                {
                    let mut tail = self.pending_tails.pop().expect("checked non-empty");
                    for (k, value) in results.iter().enumerate() {
                        tail.values.insert(
                            (
                                tail.path.clone(),
                                ir::Value::Out {
                                    inst: tail.inst,
                                    output: k as u32,
                                },
                            ),
                            value.clone(),
                        );
                    }
                    self.push(SheetStep::NodeEval {
                        func: tail.func,
                        at: tail.at,
                        outputs: results.clone(),
                    });
                    self.emit_out_wires(tail.func, &tail.path, tail.inst, results);
                    for open in tail.open_switches.into_iter().rev() {
                        let outs: Vec<Value> = (0..open.outputs)
                            .filter_map(|k| {
                                let v = open.results.get(k as usize)?;
                                tail.values.get(&(open.arm_path.clone(), *v)).cloned()
                            })
                            .collect();
                        self.emit_out_wires(tail.func, &open.switch_path, open.inst, &outs);
                    }
                }
                if caller.is_some()
                    && let Some(frame) = self.frames.last_mut()
                    && let Some((path, inst, at)) = frame.pending_call.take()
                {
                    let caller_func = frame.func;
                    for (k, value) in results.iter().enumerate() {
                        frame.values.insert(
                            (path.clone(), ir::Value::Out { inst, output: k as u32 }),
                            value.clone(),
                        );
                    }
                    self.push(SheetStep::NodeEval {
                        func: caller_func,
                        at,
                        outputs: results.clone(),
                    });
                    self.emit_out_wires(caller_func, &path, inst, results);
                }
            }
            StepKind::Guard {
                selector,
                matched,
                reason,
                ..
            } => {
                let Some(guard_site) = self.guards.get(&(event.func, event.instr)) else {
                    return;
                };
                self.close_switches_for(Some(&guard_site.path));
                let Some(meta) =
                    self.index
                        .switches
                        .get(&(event.func, guard_site.path.clone(), guard_site.inst))
                else {
                    return;
                };
                let key = (guard_site.path.clone(), guard_site.inst);
                let recorded = {
                    let Some(frame) = self.frames.last_mut() else {
                        return;
                    };
                    let entry = frame
                        .pending_guards
                        .entry(key.clone())
                        .or_insert_with(|| vec![None; meta.guards.len()]);
                    entry[guard_site.arm] = reason.clone();
                    entry.clone()
                };
                let all_guards_tested = !*matched
                    && meta.guards[guard_site.arm + 1..]
                        .iter()
                        .all(Option::is_none);
                if !*matched && !all_guards_tested {
                    return;
                }
                if let Some(frame) = self.frames.last_mut() {
                    frame.pending_guards.remove(&key);
                }
                let taken = if *matched {
                    Some(guard_site.arm)
                } else if guard_site.arm + 1 < meta.guards.len() {
                    Some(guard_site.arm + 1)
                } else {
                    None
                };
                let untaken = build_untaken(meta, selector, taken, &recorded);
                self.push(SheetStep::SwitchEval {
                    func: event.func,
                    at: meta.at,
                    selector: selector.clone(),
                    taken,
                    untaken,
                });
                if let Some(arm_idx) = taken {
                    let arm_path: Path = guard_site
                        .path
                        .iter()
                        .copied()
                        .chain([(guard_site.inst, arm_idx as u32)])
                        .collect();
                    let arm_args: Vec<Value> = {
                        let Some(frame) = self.frames.last_mut() else {
                            return;
                        };
                        let args: Vec<Value> = meta.arm_args[arm_idx]
                            .iter()
                            .filter_map(|v| frame.values.get(&(guard_site.path.clone(), *v)).cloned())
                            .collect();
                        for (p, v) in args.iter().enumerate() {
                            frame.values.insert(
                                (arm_path.clone(), ir::Value::Param(p as u32)),
                                v.clone(),
                            );
                        }
                        frame.open_switches.push(OpenSwitch {
                            arm_path: arm_path.clone(),
                            switch_path: guard_site.path.clone(),
                            inst: guard_site.inst,
                            results: meta.arm_results[arm_idx].clone(),
                            outputs: meta.outputs,
                        });
                        args
                    };
                    self.emit_param_wires(event.func, &arm_path, &arm_args);
                }
            }
            StepKind::Move { .. } | StepKind::Jump { .. } | StepKind::NoMatch => {}
        }
    }
}

fn build_untaken(
    meta: &SwitchMeta,
    selector: &Value,
    taken: Option<usize>,
    recorded: &[Option<String>],
) -> Vec<UntakenArm> {
    let sel_shown = shawline_vm::show(selector, GUARD_SHOW_CHARS);
    meta.guards
        .iter()
        .enumerate()
        .filter(|(a, _)| Some(*a) != taken)
        .map(|(a, guard)| {
            let printed = guard.as_ref().map(|g| {
                shawline_vm::show(&literal(g), GUARD_SHOW_CHARS)
            });
            let reason = if let Some(r) = recorded.get(a).and_then(|r| r.clone()) {
                r
            } else if let Some(g) = guard
                && !shawline_vm::equal(&literal(g), selector)
            {
                let g_shown = shawline_vm::show(&literal(g), GUARD_SHOW_CHARS);
                format!("guard {g_shown}, selector {sel_shown}")
            } else if let Some(chosen) = taken {
                format!("earlier arm {chosen} matched, selector {sel_shown}")
            } else {
                format!("no guard matched selector {sel_shown}")
            };
            UntakenArm {
                arm: a,
                guard: printed,
                reason,
            }
        })
        .collect()
}

/// A scope that ran during its definition's first call: a body, or the arm a
/// switch chose.
struct Scope<'a> {
    func: u32,
    path: Path,
    block: &'a Block,
    /// For an arm: the enclosing scope and the values the switch passes in.
    parent: Option<(&'a Scope<'a>, &'a [ir::Value])>,
}

impl<'a> Scope<'a> {
    fn arm(&'a self, switch: u32, a: usize, arm: &'a ir::Arm) -> Scope<'a> {
        Scope {
            func: self.func,
            path: self
                .path
                .iter()
                .copied()
                .chain([(switch, a as u32)])
                .collect(),
            block: &arm.body,
            parent: Some((self, &arm.args)),
        }
    }
}

/// Where a recorded write landed: function, block, instruction, output.
type Key = (u32, Path, u32, u32);

struct Recorded {
    /// The first value each IR instruction output took in its function's
    /// first activation.
    values: HashMap<Key, Value>,
    /// Each called function's first arguments.
    args: HashMap<u32, Vec<Value>>,
    /// Functions whose first activation ended in a recorded tail call, and so
    /// ran to its end.
    finished: Vec<bool>,
    /// The run finished, so every scope that started also ended.
    complete: bool,
    /// The arm each switch chose, by `(func, path, inst)`.
    chosen: RefCell<HashMap<(u32, Path, u32), Option<usize>>>,
}

impl Recorded {
    fn new(traced: &Traced, sites: &[Vec<Option<crate::compile::Site>>]) -> Recorded {
        let mut values = HashMap::new();
        let mut finished = vec![false; sites.len()];
        for out in &traced.outputs {
            let Some(site) = &sites[out.func as usize][out.instr as usize] else {
                continue;
            };
            finished[out.func as usize] |= site.tail;
            let key = (
                out.func,
                site.path.clone(),
                site.inst,
                u32::from(out.output),
            );
            values.entry(key).or_insert_with(|| out.value.clone());
        }
        Recorded {
            values,
            args: traced.calls.iter().cloned().collect(),
            finished,
            complete: false,
            chosen: RefCell::default(),
        }
    }

    /// Records the value of every wire in `graph`, the drawing of `scope`,
    /// and of the arms that ran inside it.
    fn walk(&self, scope: &Scope, graph: &Graph, wires: &mut Vec<(usize, Value)>) {
        let insts: HashMap<Pos, u32> = scope
            .block
            .insts
            .iter()
            .enumerate()
            .map(|(i, inst)| (inst.at, i as u32))
            .collect();
        let inst = |n: usize| insts[&word(&graph.nodes[n])];
        for edge in &graph.edges {
            let v = match edge.from {
                Endpoint::Param(i) => ir::Value::Param(i),
                Endpoint::Output(n, k) => ir::Value::Out {
                    inst: inst(n),
                    output: k,
                },
                Endpoint::Result(_) | Endpoint::Input(..) => continue,
            };
            if let Some(value) = self.value(scope, v) {
                wires.push((edge.wire, value));
            }
        }
        for (n, node) in graph.nodes.iter().enumerate() {
            let NodeKind::Switch(switch) = &node.kind else {
                continue;
            };
            let i = inst(n);
            let Op::Switch { arms, .. } = &scope.block.insts[i as usize].op else {
                unreachable!("a switch node lowers to a switch");
            };
            if let Some(a) = self.choice(scope, i) {
                self.walk(&scope.arm(i, a, &arms[a]), &switch.arms[a].body, wires);
            }
        }
    }

    /// The value `v` took in `scope`, if it was computed.
    fn value(&self, scope: &Scope, v: ir::Value) -> Option<Value> {
        match v {
            ir::Value::Param(i) => match scope.parent {
                None => self.args.get(&scope.func)?.get(i as usize).cloned(),
                Some((outer, args)) => self.value(outer, args[i as usize]),
            },
            ir::Value::Out { inst, output } => match &scope.block.insts[inst as usize].op {
                Op::Switch { arms, .. } => {
                    let a = self.choice(scope, inst)?;
                    let arm = scope.arm(inst, a, &arms[a]);
                    self.value(&arm, arms[a].body.results[output as usize])
                }
                _ => {
                    let key = (scope.func, scope.path.clone(), inst, output);
                    self.values.get(&key).cloned()
                }
            },
        }
    }

    /// The arm the switch at `inst` ran, if it ran: the first whose guard
    /// equals the selector, else the default.
    fn choice(&self, scope: &Scope, inst: u32) -> Option<usize> {
        let key = (scope.func, scope.path.clone(), inst);
        if let Some(&known) = self.chosen.borrow().get(&key) {
            return known;
        }
        let Op::Switch { selector, arms, .. } = &scope.block.insts[inst as usize].op else {
            unreachable!("only switches choose");
        };
        let choice = self.value(scope, *selector).and_then(|sel| {
            let a = arms.iter().position(|arm| {
                arm.guard
                    .as_ref()
                    .is_none_or(|g| shawline_vm::equal(&literal(g), &sel))
            })?;
            self.reached(scope, inst).then_some(a)
        });
        self.chosen.borrow_mut().insert(key, choice);
        choice
    }

    /// Whether the run got as far as the switch at `inst` of `scope`, which
    /// is known to have started. A run that halted early reached it only if
    /// something inside or after it was recorded. Within an activation code
    /// runs forward and in IR order, except that a tail call runs last, and
    /// its outputs are recorded only once its frame returns.
    fn reached(&self, scope: &Scope, inst: u32) -> bool {
        if self.complete || self.finished[scope.func as usize] {
            return true;
        }
        let here: Vec<(u32, u32)> = scope.path.iter().copied().chain([(inst, 0)]).collect();
        self.values.keys().any(|(func, path, at, _)| {
            if *func != scope.func {
                return false;
            }
            // Compare positions level by level: the first level where the
            // two differ decides which came first.
            for (level, &(pivot, arm)) in here.iter().enumerate() {
                let theirs = path.get(level).map(|&(i, _)| i).unwrap_or(*at);
                let inside = path.get(level).is_some_and(|&(_, a)| a == arm);
                if theirs != pivot {
                    return theirs > pivot;
                }
                if level + 1 == here.len() {
                    // At the switch itself: anything recorded in one of its
                    // arms ran inside it.
                    return path.len() > level;
                }
                if !inside {
                    return false;
                }
            }
            false
        })
    }
}

fn literal(lit: &Literal) -> Value {
    match lit {
        Literal::Int(n) => Value::Int(*n),
        Literal::Text(t) => Value::Text(Rc::from(t.as_str())),
        Literal::Nil => Value::List(None),
    }
}

#[cfg(test)]
mod tests {
    use shawline_grid::Grid;
    use shawline_syntax::ast::{Definition, Endpoint, Graph, NodeKind, Sheet};

    use crate::trace::SheetTrace;

    fn traced(src: &str) -> (Sheet, SheetTrace) {
        let grid = Grid::parse(src).unwrap();
        let diagram = shawline_shape::recognize(&grid);
        let (sheet, diags) = shawline_syntax::parse(&grid, &diagram);
        assert!(
            diagram.diagnostics.is_empty() && diags.is_empty(),
            "{diags:?}"
        );
        let program = crate::lower(&sheet).0.expect("a valid program");
        let trace = crate::trace(&sheet, &program, 1_000_000);
        assert!(trace.error.is_none() && !trace.stopped);
        (sheet, trace)
    }

    fn def<'a>(sheet: &'a Sheet, name: &str) -> &'a Definition {
        sheet
            .definitions
            .iter()
            .find(|d| d.name.text == name)
            .unwrap()
    }

    /// The printed value on the wire leaving `from` in `graph`, if any.
    fn on(trace: &SheetTrace, graph: &Graph, from: Endpoint) -> Option<String> {
        let wire = graph
            .edges
            .iter()
            .find(|e| e.from == from)
            .expect("a wire from there")
            .wire;
        trace
            .wires
            .iter()
            .find(|(w, _)| *w == wire)
            .map(|(_, v)| v.to_string())
    }

    fn switch(graph: &Graph) -> usize {
        graph
            .nodes
            .iter()
            .position(|n| matches!(n.kind, NodeKind::Switch(_)))
            .unwrap()
    }

    fn arms(graph: &Graph) -> Vec<&Graph> {
        let NodeKind::Switch(s) = &graph.nodes[switch(graph)].kind else {
            unreachable!()
        };
        s.arms.iter().map(|a| &a.body).collect()
    }

    /// A switch in tail position returns from inside its arms; its output
    /// wire still carries the taken arm's result, and the untaken arm's
    /// wires carry nothing.
    #[test]
    fn tail_switch_output_is_the_taken_arms_result() {
        let (sheet, trace) = traced(include_str!("../../../corpus/04-abs.shaw"));
        let abs = &def(&sheet, "𐑨𐑚𐑕").body;
        // The first call is `0 - 7`.
        assert_eq!(on(&trace, abs, Endpoint::Param(0)).as_deref(), Some("-7"));
        assert_eq!(
            on(&trace, abs, Endpoint::Output(switch(abs), 0)).as_deref(),
            Some("7")
        );
        let [kept, negated] = arms(abs)[..] else {
            panic!("two arms")
        };
        assert_eq!(on(&trace, kept, Endpoint::Param(0)), None);
        assert_eq!(
            on(&trace, negated, Endpoint::Param(0)).as_deref(),
            Some("-7")
        );
    }

    /// A switch whose output feeds another node joins its arms' results.
    #[test]
    fn join_switch_output_is_the_taken_arms_result() {
        let src = "\
╭─ ·𐑯𐑱𐑥 ──────────────────────────╮
│                                 │
▶ 𐑯 ─────┐                        │
│        │                        │
│ ┌─ 1 ──▼────────┐               │
│ │ 10 ───────────▶──┐            │
│ ├┄ 2 ┄┄┄┄┄┄┄┄┄┄┄┤  │            │
│ │ 20 ───────────▶──┤            │
│ ├┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┤  │            │
│ │ 30 ───────────▶──┴──▶ 𐑖 ──────▶ 𐑬
│ └───────────────┘               │
│                                 │
╰─────────────────────────────────╯

╭─ ·𐑥𐑱𐑯 ──────────────╮
│                     │
│        ┌─────┐      │
│   2 ───▶ 𐑯𐑱𐑥 ├──────▶ 𐑢𐑳𐑯
│        └─────┘      │
│                     │
│        ┌─────┐      │
│   9 ───▶ 𐑯𐑱𐑥 ├──────▶ 𐑑𐑵
│        └─────┘      │
│                     │
╰─────────────────────╯
";
        let (sheet, trace) = traced(src);
        let num = &def(&sheet, "𐑯𐑱𐑥").body;
        assert_eq!(
            on(&trace, num, Endpoint::Output(switch(num), 0)).as_deref(),
            Some("20")
        );
        let shown = num
            .nodes
            .iter()
            .position(|n| matches!(n.kind, NodeKind::Inline(_)))
            .unwrap();
        assert_eq!(
            on(&trace, num, Endpoint::Output(shown, 0)).as_deref(),
            Some("20")
        );
        let carried: Vec<_> = arms(num)
            .iter()
            .map(|a| on(&trace, a, Endpoint::Output(0, 0)))
            .collect();
        assert_eq!(carried, [None, Some("20".into()), None]);
        let main = &def(&sheet, "𐑥𐑱𐑯").body;
        let calls = main
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| matches!(n.kind, NodeKind::Call(_)));
        let results: Vec<_> = calls
            .map(|(i, _)| on(&trace, main, Endpoint::Output(i, 0)))
            .collect();
        assert_eq!(results, [Some("20".into()), Some("30".into())]);
    }

    /// Only the first call is shown: the recursive call's wire carries
    /// `9!`, the value that call returned to the first one.
    #[test]
    fn recursion_shows_the_first_call() {
        let (sheet, trace) = traced(include_str!("../../../corpus/08-factorial.shaw"));
        let fact = &def(&sheet, "𐑓𐑨𐑒𐑑").body;
        assert_eq!(on(&trace, fact, Endpoint::Param(0)).as_deref(), Some("10"));
        let out = on(&trace, fact, Endpoint::Output(switch(fact), 0));
        assert_eq!(out.as_deref(), Some("3628800"));
        let step = arms(fact)[1];
        let call = step
            .nodes
            .iter()
            .position(|n| matches!(&n.kind, NodeKind::Call(w) if w.text == "𐑓𐑨𐑒𐑑"));
        assert_eq!(
            on(&trace, step, Endpoint::Output(call.unwrap(), 0)).as_deref(),
            Some("362880")
        );
    }

    #[test]
    fn step_trace_reports_untaken_arm_reasons_and_wire_tokens() {
        let src = include_str!("../../../corpus/04-abs.shaw");
        let grid = Grid::parse(src).unwrap();
        let diagram = shawline_shape::recognize(&grid);
        let (sheet, diags) = shawline_syntax::parse(&grid, &diagram);
        assert!(diagram.diagnostics.is_empty() && diags.is_empty(), "{diags:?}");
        let program = crate::lower(&sheet).0.expect("a valid program");
        let trace = crate::step_trace(&sheet, &program, 10_000, 10_000);
        assert!(!trace.stopped && !trace.truncated && trace.error.is_none());

        let switch_evals: Vec<_> = trace
            .events
            .iter()
            .filter_map(|e| match e {
                crate::SheetStep::SwitchEval {
                    taken, untaken, selector, ..
                } => Some((selector.to_string(), *taken, untaken.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(switch_evals.len(), 2);
        // First call: abs(-7) -> selector 1 skips guard 0, takes default arm 1.
        assert_eq!(switch_evals[0].0, "1");
        assert_eq!(switch_evals[0].1, Some(1));
        assert_eq!(switch_evals[0].2.len(), 1);
        assert_eq!(switch_evals[0].2[0].arm, 0);
        assert_eq!(switch_evals[0].2[0].guard.as_deref(), Some("0"));
        assert_eq!(switch_evals[0].2[0].reason, "guard 0, selector 1");
        // Second call: abs(5) -> selector 0 matches guard 0, skips default arm 1.
        assert_eq!(switch_evals[1].0, "0");
        assert_eq!(switch_evals[1].1, Some(0));
        assert_eq!(switch_evals[1].2.len(), 1);
        assert_eq!(switch_evals[1].2[0].arm, 1);
        assert_eq!(switch_evals[1].2[0].guard, None);
        assert_eq!(switch_evals[1].2[0].reason, "earlier arm 0 matched, selector 0");

        // Switch output wire carries each call's taken-arm result (`7`, then `5`).
        let abs = &def(&sheet, "𐑨𐑚𐑕").body;
        let out_wire = abs
            .edges
            .iter()
            .find(|e| e.from == Endpoint::Output(switch(abs), 0))
            .unwrap()
            .wire;
        let carried: Vec<String> = trace
            .events
            .iter()
            .filter_map(|e| match e {
                crate::SheetStep::WireToken { wire, value } if *wire == out_wire => {
                    Some(value.to_string())
                }
                _ => None,
            })
            .collect();
        assert_eq!(carried, ["7", "5"]);
    }

    #[test]
    fn step_trace_explains_earlier_arm_matching_and_bounds_runaway() {
        let src = "\
╭─ ·𐑯𐑱𐑥 ──────────────────────────╮
│                                 │
▶ 𐑯 ─────┐                        │
│        │                        │
│ ┌─ 1 ──▼────────┐               │
│ │ 10 ───────────▶──┐            │
│ ├┄ 2 ┄┄┄┄┄┄┄┄┄┄┄┤  │            │
│ │ 20 ───────────▶──┤            │
│ ├┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┤  │            │
│ │ 30 ───────────▶──┴──▶ 𐑖 ──────▶ 𐑬
│ └───────────────┘               │
│                                 │
╰─────────────────────────────────╯

╭─ ·𐑥𐑱𐑯 ──────────────╮
│                     │
│        ┌─────┐      │
│   2 ───▶ 𐑯𐑱𐑥 ├──────▶ 𐑢𐑳𐑯
│        └─────┘      │
│                     │
╰─────────────────────╯
";
        let grid = Grid::parse(src).unwrap();
        let diagram = shawline_shape::recognize(&grid);
        let (sheet, _) = shawline_syntax::parse(&grid, &diagram);
        let program = crate::lower(&sheet).0.unwrap();
        let trace = crate::step_trace(&sheet, &program, 10_000, 10_000);
        let untaken = trace
            .events
            .iter()
            .find_map(|e| match e {
                crate::SheetStep::SwitchEval { taken, untaken, .. } => {
                    assert_eq!(*taken, Some(1));
                    Some(untaken.clone())
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(untaken.len(), 2);
        assert_eq!(untaken[0].reason, "guard 1, selector 2");
        assert_eq!(untaken[1].reason, "earlier arm 1 matched, selector 2");

        let runaway_src = include_str!("../../../corpus/83-runaway.shaw");
        let rgrid = Grid::parse(runaway_src).unwrap();
        let rdiag = shawline_shape::recognize(&rgrid);
        let (rsheet, _) = shawline_syntax::parse(&rgrid, &rdiag);
        let rprog = crate::lower(&rsheet).0.unwrap();
        let capped = crate::step_trace(&rsheet, &rprog, 50, 20);
        assert!(capped.stopped);
        assert!(capped.truncated);
        assert_eq!(capped.events.len(), 20);
        assert_eq!(capped.steps, 50);
    }
}
