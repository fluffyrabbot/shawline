# Shawline build history

The record of every finished phase: its decisions, its waves and what each gate found. It moved here from [PLAN.md](PLAN.md) on 2026-10-31, unchanged apart from the chop and join entry, which had no record. PLAN.md holds where the project stands and what comes next.

## Phases

The critical path runs **P1 → A1 (wires) → B1 (syntax) → Gate B → C**. The glyph → render/font track and the VM run alongside it, off the critical path.

```
P0 spine ✅ ─► P1 spec+contracts ✅ ─► Wave A ✅ ─────────► Gate A ✅ ─► Wave B ✅ ───────► Gate B ✅ ─► Wave C ✅ ─► Gate C ✅ ─► P5
             (lead)               A1 shape-wires                B1 syntax                   C2 lsp
                                  A2 word                       B2 fmt                      C3 playground
                                  A3 glyph                      B3 render                   C4 vscode
                                  A4 vm                         B4 font                     (lead: cli)
                                                                B5 ir
```

### P0: Spine scaffold (lead) ✅

- [x] Cargo workspace with all 13 crates. Lints forbid `unsafe`. No external dependencies yet.
- [x] `shawline-grid`: the closed repertoire, Grid, Pos/Dir/Rect, byte offsets, Diagnostic.
- [x] `shawline-shape` seed: the stroke connectivity table with ASCII joint resolution, box recognition (titles, ports, dividers, nesting, overlap diagnostics), text runs, and the stable `.diagram` dump.
- [x] `shawline-corpus`: the stage registry, runner, and `SHAWLINE_BLESS`.
- [x] `shawline` CLI: `check` and `diagram`, with caret diagnostics.
- [x] Seed corpus: canonical double, its ASCII twin (identical diagram), the abs switch, and two negative cases.

### P1: Spec freeze and contracts (lead, sequential) ✅

Done by one mind, because this is where conceptual integrity is set.

- [x] SPEC v1: how text meets wires (adjacency across spaces on one row), the source/sink role of every wire end, the touching rule (canonical strokes may run side by side), the output format, diagnostic codes with fixed positions, and `.shawasm`.
- [x] `shawline-grid`: diagnostics carry stable codes (`Diagnostic { at, code, message }`); the corpus checks codes and positions, never wording.
- [x] `shawline-shape/src/wire.rs`: `Wire`, `WireEnd`, `EndKind` and the `.wires` dump (a separate stage, so `.diagram` stays stable). Guard gaps in dividers (`├┄ 1 ┄┤`) are recognized.
- [x] `shawline-syntax/src/ast.rs`: Sheet, Definition, Node (call, inline, constant, switch), Arm, Guard, Literal, and Edge/Endpoint (one edge per wire), with geometry on every item.
- [x] `shawline-ir/src/ir.rs`: Program, Function, and Block in SSA form; Op is Const, Prim, Call or Switch (arms see only their through-ports).
- [x] `shawline-vm/src/bytecode.rs`: register machine `Instr`, `Prim` (the letter, arity and mirror table: the single source for primitives), `Value` with its output `Display`, the source map, and the `.shawasm` grammar.
- [x] Corpus v1, 27 programs: hello, arithmetic, double (and its ASCII twin), abs, inline chains, pairs with a crossing, lists, factorial (and its ASCII twin), list length, 100 000-deep tail recursion, mutual recursion, guards (and text results), fan-out, 3 runtime errors and 9 static errors. Expectations: `.diagram` (blessed from the reviewed seed recognizer), `.wires`, `.out` and `.check` (hand-written), `.fmt.shaw` for the ASCII twins. The `.wires` files come from a scratch reference tracer written independently of A1, then hand-checked on six programs.
- [x] Gate P1: contracts compile; clippy is clean; the corpus is green except `.wires`, which A1 owns.

### Wave A: Leaves (4 agents in parallel) ✅

| Agent | Owns | Delivers | Oracle |
|---|---|---|---|
| **A1** shape-wires | `shawline-shape` (not `wire.rs`) | Wire tracing per the `wire.rs` contract: components, crossings (one wire per axis), tees, end classification; ASCII parity (twins must dump identically); `S010`/`S011`. | Corpus `.wires`, with `.diagram` staying green |
| **A2** word | `shawline-word` | Letter table, classes and `mirror()`; the phonemic ASCII transliteration table, plus an incremental transliterator for the LSP; a license check on the ReadLex lexicon, reported with a recommendation. Primitives are not A2's: they live in `bytecode.rs`. | Unit tests against the SPEC §4 table |
| **A3** glyph | `shawline-glyph` | A skeleton model (kurbo paths on a 600×1200-unit cell, with x-height, ascender and descender for the short, tall and deep classes); all 48 letters, with partners derived by the true rotation or reflection; every stroke character drawn edge-to-edge so lines join across cells; digits, marks, namer dot; `specimen.svg` and a PNG preview for self-inspection. | Self-inspection of the PNG, then the user at Gate A |
| **A4** vm | `shawline-vm` (not `bytecode.rs`) | The dispatch loop, values, heap-allocated frames, tail calls, runtime errors mapped to source positions; `.shawasm` assembler and disassembler; a 100k-deep recursion test. | Crate tests driven by `.shawasm` programs |

**Gate A (lead) ✅:** merge four branches; run workspace tests and clippy; the `.diagram` and `.wires` stages must be fully green. The user reviews `specimen.svg`. The lead copies the transliteration table into SPEC §13 and commits.

- [x] Four branches merged without conflicts. All 54 corpus checks green, 58 crate tests green, clippy clean.
- [x] Contract fixes from the reports. `wire.rs`: tie order for wires starting at a shared crossing. `bytecode.rs`: comma form of `prim` in the example, unused prim slots are 0, pair/list constants, use `shawline_vm::equal` rather than `==` on `Value`. SPEC §14: `S011` scope, `R001` for oversized reads, `A001`.
- [x] SPEC §13: transliteration table, `=` for the namer dot, and transliteration only inside word runs (resolves the clash between `v` and `▼`). ReadLex (MIT) adopted as an optional language-server dictionary.
- [x] The user reviewed `crates/shawline-glyph/specimen.svg` and passed it.
- [x] SPEC §14 gains `Y017` (number literal too large for an Int), closing a gap B1 would otherwise have hit.

### Wave B: Middle (5 agents in parallel) ✅

| Agent | Owns | Delivers | Oracle |
|---|---|---|---|
| **B1** syntax | `shawline-syntax` (not `ast.rs`) | Diagram + words → AST; every `Y` diagnostic at its SPEC §14 position; the `.ast` dump. | One crate test comparing its `Y` codes with the `Y` lines of every corpus `.check`; `.ast` blessed by the lead after reading |
| **B2** fmt | `shawline-fmt` | The placement-preserving formatter over Grid + Diagram (SPEC §11) and the lint table (SPEC §12). | Corpus `.fmt.shaw` |
| **B3** render | `shawline-render` | Grid → SVG from glyph skeletons; light and dark themes; no dependence on installed fonts. | PNG self-inspection; `.svg` corpus for 3 programs |
| **B4** font | `shawline-font` | Shawline Mono TTF built from skeletons (kurbo stroke expansion → `write-fonts`); metrics with no line gap so box drawing joins; read-back validation. | Read-back plus a rasterized test string |
| **B5** ir | `shawline-ir` (not `ir.rs`) | AST → IR (name resolution, arity, switch lowering, cycle detection); `C` and `W` diagnostics; IR → bytecode, including tail-call detection. | Unit tests on hand-built ASTs; corpus `.check` and `.out` come online at the gate |

**Gate B (lead) ✅:** merge; wire `shawline run` and `shawline fmt`; register the corpus stages `ast`, `check`, `out`, `fmt.shaw` and `svg`. A program with an empty `.check` and no `.fmt.shaw` must format to itself. Add the formatter property test; fix integration seams personally. The whole corpus must be green. Commit.

- [x] Five branches merged; only `Cargo.lock` overlapped, and it merged automatically.
- [x] The pipeline lives in the `shawline_cli` library and is shared by the binary and the corpus. The CLI gains `run`, `fmt`, `render [--dark]` and `ast`.
- [x] Corpus stages `ast`, `check`, `out`, `fmt.shaw` (falling back to the program itself when its `.check` is empty) and `svg` (selective: `01-hello`, `04-abs`, `06-pair`) are registered. First integration: every `.out` and `.check` matched with no seam fixes. B1 and B5 met only through `ast.rs`.
- [x] `.ast` dumps blessed after reading `03`, `04`, `06` and `12` against their drawings; `.svg` blessed after viewing the light and dark renders.
- [x] Gate decisions:
  - `Y018` (square box at top level) is reported by syntax and left alone by fmt, with a new negative case `99-square-top`.
  - `L003` is now more than 4 bends.
  - SPEC §11 rule 6 becomes `fmt --fix` (P5).
  - Font arrowheads carry the border through them.
  - SPEC §10 tail calls require "in the same order".
  - SPEC §14 rewords `Y005`/`Y016`, adds positions for `C004`/`Y008`/`Y014`/`Y015`/`Y018`, and runs the checker only on structurally clean sheets.

### Wave C: Surfaces (3 agents in parallel, plus the lead) ✅

| Agent | Delivers |
|---|---|
| **lead** | CLI polish (`run`, `fmt`, `check`, `render`, `asm`), `miette` diagnostics, release build. |
| **C2** lsp | Diagnostics, formatting, semantic tokens, on-type transliteration, hover showing arity and the mirror partner. |
| **C3** playground | A `wasm-bindgen` build of the pipeline; a static page with a grid editor in Shawline Mono (as a webfont), live SVG and run output. |
| **C4** vscode | A VS Code extension: LSP client, bundled font and setup instructions, a transliteration toggle. |

**Gate C (lead) ✅:** merge; smoke-test the playground in the browser pane and the extension in an editor; commit.

- [x] Three branches merged; `Cargo.lock` conflicted once and was regenerated.
- [x] Lead's share: `shawline asm` (compiled bytecode as `.shawasm`) and `shawline fmt --write`. `miette` was dropped: the caret diagnostics already land on the right cell because every character is one cell wide.
- [x] Gate fix: `/v` starts a word with 𐑝 in the language server, matching the playground (SPEC §13). Without it a word beginning with 𐑝 couldn't be typed.
- [x] One check run:
  - 161 Rust tests and clippy (host and `wasm32`) clean.
  - `playground/build.sh` and its 7 Node checks pass.
  - The `.vsix` compiles and packages (377 KB).
- [x] Playground seen in the browser pane: source and drawing side by side, Run gives `08-factorial`'s output in 2 ms, `/vow` gives 𐑝𐑬.
- [ ] The extension inside VS Code: the `code` CLI isn't on this machine, so installing the `.vsix` is the user's step.
- Decided: no custom `semanticTokenColors`. The server uses standard token types (`function`, `parameter`, `number`, `string`, `enumMember`, `comment`), which every theme already colours.

### P5: Aesthetic and correctness gate (once) ✅

- The user reviews the gallery (every corpus program rendered in the playground). Lint thresholds and canonical spacing get tuned from that review.
- One audit pass, with lenses picked via the `agent-fleet` skill (at most two; likely `dijkstra-correctness-auditor` on VM/IR and `data-integrity-architect` on formatter round-trips). The lead triages and batches the fixes.
- A jitter corpus: the canonical programs with random one-cell perturbations must format back to their canonical form.
- `shawline fmt --fix`: repairs ragged boxes, which plain formatting must leave alone (SPEC §11 rule 6).

Progress:
- [x] Jitter corpus (`crates/shawline-corpus/tests/jitter.rs`): 15 canonical programs × 24 seeds. Perturbations are glyph swaps to ASCII (never the `+ . '` joints), trailing spaces, doubled blank lines, text gaps filled with wire (rule 4), and one-cell wire bumps (rule 5, wire cells only). All 360 format back exactly. The test asserts that bumps and fills actually fired, so it can't pass vacuously.
- [x] Incident and fix: the formatter-integrity audit agent built a scratch fuzzer that also *ran* random mutants. A mutant whose base case was never reached recursed without bound, because the VM's heap frames had no limit. It peaked at 46 GB, and macOS froze. Fixes:
  - the VM caps calls at 1 000 000 frames and 16 M live registers, stopping with the new `R007` (SPEC §10, §14);
  - corpus case `83-runaway`;
  - `scripts/capped` and the rule above for every agent.
- [x] VM/IR audit (`jackson-counterexample-auditor`), re-run under the cap.
  - **No miscompile** in about 310 000 programs differentially fuzzed against a reference interpreter.
  - **Ten defects**, triaged into SPEC (`Y019`, a reserved `𐑯𐑦𐑤`, a defined runtime-error order, `R008` heap and `R009` output limits) and fixed by agent V. New cases: `14-nil-box`, `84-heap-runaway` and `static/01`–`02`.
  - **The lead added `I001`:** `check` guarantees a program whenever there are no errors, so the CLI and playground can't panic.
  - **Deviation accepted:** `·𐑥𐑱𐑯`'s own calls are never tail calls.
  - **Lesson:** the lead ran case 84 through a stale prebuilt binary, uncapped, and it reached 5.1 GB. The rule now requires `cargo run` under `scripts/capped`.
- [x] Formatter audit (`data-integrity-architect`), re-run under the cap.
  - All 18 earlier fuzzed candidates were false positives. Across about 400 000 inputs, meaning, determinism and text integrity held.
  - Five findings were fixed by agent F:
    - corners keep their roundedness (SPEC §11 rules 1–2);
    - the phases run to a fixpoint (two idempotence bugs);
    - each blank-line edit is verified separately;
    - the fingerprint gains box style and syntax codes.
  - The lead made `fmt --write` atomic and added `fmt_mutations` (seeded mutants, never run).
- [x] Design for `fmt --fix`, recorded in SPEC §3 (near boxes), §11 rule 6 and §14 (`S012`), with cases in `corpus/fix/`. While designing it, it turned out that one slipped border cell made the whole box unrecognizable and produced 24 cascading diagnostics, none at the cause. Near boxes therefore become an error-recovery feature of the shape stage: the box is still recognized, its slipped cells are recorded, and the user gets one `S012` at the slipped cell. `fmt --fix` then moves recorded slips into place.
- [x] Wave P5 (after audit triage). The formatter keeps a single writer.
  - **F**, one agent owning `shawline-shape` (outside `wire.rs`) and `shawline-fmt`, does three things: near-box recognition (slips recorded on `BoxShape`, excluded from wire tracing, `S012`), `fix` and `fmt --fix`, and the confirmed formatter audit findings.
  - **V** fixes the confirmed VM/IR findings in `shawline-vm`/`shawline-ir`, if there are any.
  - The lead then registers the `fix.shaw` stage, blesses the `fix/` dumps after reading them, and runs the gate.
- [x] `fmt --fix` and P5 gate.
  - Agent F built near boxes (`BoxShape::slips`, `S012`) and `shawline_fmt::fix`. The lead added `shawline fmt --fix` and the `fix.shaw` stage, and reworded `S012` to give a direction instead of a zero-based coordinate.
  - Proof of the recovery: each near box's wires and syntax tree are identical to its intact original.
  - Gate: 195 tests, clippy clean, playground build and Node checks green, all under `scripts/capped`.
- [x] Gallery review: the user passed every corpus program's render (light and dark), the near-box before/after pairs and the font sample. No lint thresholds changed. **P5 closed.**

### P6: Shawline Studio spike (after P5 closes) ✅

The interaction model for a visual editor is designed in the [Shawline Studio doc](https://claude.ai/code/artifact/923d6730-3f54-4722-8a46-ea15abf1dd1f). It calls for a grid-native drag-and-drop editor whose every gesture is one checked edit to the `.shaw` text. Its first step, approved by the user, is a spike that proves the model before any UI is built around it:

- [x] Lead: the `shawline-edit` contract (`move_box`, `route`, `Refusal`; checked-edit semantics on the signatures) and the gate test `crates/shawline-corpus/tests/edit_moves.rs`. The gate is red until the spike lands.
- [x] `crates/shawline-edit`, a new crate for wasm: a best-first router over free cells, costed by bends, crossings and clearance, with a search budget. Plus the move gesture, which moves a box and re-routes only the wire stretches that must change. Every edit is validated with the formatter's recognize-and-fingerprint check.
- [x] Wired into the existing playground: drag a box on the drawing, watch its wires follow.
- [x] Spike gate: every node box in the corpus's valid programs can be moved one cell in each direction, and the result keeps every corpus check, or is refused with a reason.
  - Agent E: of 236 moves, 200 succeed and 36 (15%) are refused with reasons. The most common reason is a box crossing into another switch arm.
  - Router weights, in half-cells: cell 2, bend 6, crossing 60, neighbouring stroke 1, new tee 4. Budget: 40 000 expansions.
  - Gate run: 211 tests, clippy clean on host and wasm, playground build and its 8 Node checks green, all under `scripts/capped`.
  - Lead's own trial in the browser with real mouse drags:
    - dragging `𐑐` in `03-double` three cells right re-routes its wires and keeps the author's tee;
    - undo restores the original;
    - dragging it into the border is refused with "the box would leave its definition" shown beside it.
  - The grid-native model is proven, and Studio Phase 1 can build on it.

### P7: Studio Phase 1, hands on ✅

**Goal.** Whole programs editable mostly by mouse: wire by dragging, a context palette, and live value badges. It builds on P6's router and checked edits, and follows Phase 1 of the [Shawline Studio doc](https://claude.ai/code/artifact/923d6730-3f54-4722-8a46-ea15abf1dd1f).

**In scope:**
- **Wire by dragging.** Press on a source and drag. The router previews the path live and compatible sinks glow. What happens on release depends on where:
  - on a sink: connect;
  - on an existing wire: join it as a fan-out with a tee;
  - on empty canvas: open the context palette.
- **Context palette.** Primitives (with their SPEC §9 meaning and mirror partner) and definitions (with their port names), filtered to callees with a free input. Picking one places the node where the drag ended and wires it in.
- **Delete a node** (the `Delete` key), with its wires.
- **Live value badges.** Every wire shows the value it carried during the first call of its definition, refreshed after each edit.

**Out of scope, for Phase 2 or later:** placing constants by mouse (typing covers them), drawing switches and their arms, re-wiring a switch's merged outputs, inserting rows and columns, extracting definitions, and scrubbing.

**Contracts.** The lead writes these first; they are frozen for the wave.
- **Naming endpoints by cell:**
  - A source is named by its cell: a node's output tee, a definition input's arrowhead, a constant's first cell, or an arm's left through-port.
  - A sink is named by its arrowhead.
  - A switch's merged-output wire isn't editable in Phase 1; any edit to it is refused with that reason.
- **`shawline-edit`.** Every function is a checked edit that returns new canonical text or a `Refusal` (P6 semantics):

| Function | Semantics |
|---|---|
| `connect(src, from, to)` | Adds sink `to` to source `from`'s wire, creating the wire or joining the existing one with a tee. The edge set becomes the old set plus that pair, and nothing else changes. |
| `remove_wire(src, at)` | Removes the whole wire through cell `at`, with every branch. |
| `disconnect(src, to)` | Removes only the branch reaching sink `to`, back to its tee, and turns a tee left with two arms back into a plain stroke. Split from `remove_wire` when the contract was written: one function whose effect depended on which cell was clicked would have made the gates ambiguous. |
| `place_node(src, corner, word, inputs, outputs)` | A canonical node box with the given ports, inside a definition. Refused if it would overlap something or leave the definition. |
| `remove_node(src, corner)` | Removes the box, the wires it sources, and the branches into its inputs. |
| `palette(src, from: Option<Pos>) -> Vec<Candidate>` | `Candidate { word, inputs, outputs, gloss, mirror }`. Primitives first, then definitions, in a fixed order. With `from`, only candidates with at least one input. |

- **Trace:**
  - `shawline_vm::run_traced(&Module, steps) -> Traced` records the outputs of every instruction during the first activation of each function. When it runs out of `steps` it stops cleanly, with `stopped: true` rather than an error code.
  - `shawline_vm::show(&Value, max_chars)` prints a value in the SPEC §9 format, shortened with `…`.
  - `shawline_ir::trace(&Sheet, &Program, steps) -> SheetTrace { wires: Vec<(usize, Value)>, error, stopped }` maps those outputs to `Diagram` wire indices. A definition's parameter wires take the values its first call received.
  - `shawline_cli::trace(src)` is the lead's glue for the CLI and playground.

- [x] Lead: contracts written (`shawline-edit` P7 section, `shawline-vm/src/trace.rs`, `shawline-ir/src/trace.rs`, `shawline_cli::trace`), and the gates in `crates/shawline-corpus/tests/studio.rs`. All three gates are red until the wave lands.

**Construction.** One wave, two agents, disjoint:
- **W** owns `shawline-edit` (behind the contract), the `shawline-wasm` exports and the playground UI: dragging wires, the palette, `Delete`, and badges. W builds the badges last. If T hasn't merged by then, the lead resumes W after the gate merges T, for a short second round.
- **T** owns `run_traced` and `show` in `shawline-vm`, and `trace` in `shawline-ir`.

**Gate tests.** The lead writes these in `shawline-corpus` before the wave, so the agents can't adjust their own oracle:
- **`studio_rewire`.** For each valid corpus program:
  - remove every wire except switch-output wires;
  - reconnect each original (source, sink) pair, sinks in row-major order;
  - a program whose connects all succeed must keep its diagnostic codes, its output and its edge set, and be canonical;
  - at most one program in five may end with a refusal, and every refusal has a reason.
- **`studio_rebuild`.** For each node box in each valid program:
  - `palette` offers the node's word with its arity;
  - `remove_node`, then `place_node` at the original corner, then reconnect the node's original edges;
  - the same requirements apply, with at most a fifth of nodes refused.
- **`studio_trace`.** For each valid program:
  - every wire in `·𐑥𐑱𐑯` has a value;
  - the values reaching `·𐑥𐑱𐑯`'s outputs print exactly the `.out` lines;
  - runtime-error programs report the `.out` error;
  - every valid program traces to completion within 5 s in a debug build (budget `TRACE_STEPS` = 5 000 000). A runtime-error program may instead stop at the budget.
  - Lead decision at merge: T proposed raising the budget to 30M so `84-heap-runaway` (about 25M steps) reaches its error. The budget stays 5M, because a runaway would otherwise freeze the badges for about 4 s per edit.
  - Known effect: recorded values keep their cells alive, so a traced run can hit `R008` slightly sooner than `run`.
- **By hand**, first the lead and then the user, in the playground:
  - wire `03-double` from scratch by dragging;
  - add a node by dropping a wire on empty canvas;
  - delete a node and undo;
  - watch the badges change after each edit.

**Gate (done).**

- **Agent T, tracing:**
  - `run` and `run_traced` share one dispatch loop. Untraced speed is unchanged: 1147→1161 ms on a 30M-iteration loop and 42.9→41.3 ms on 1M-deep recursion, both noise.
  - Instruction outputs map to wires through a private `compile_mapped`.
- **Agent W, editing:** the six edits, plus UI helpers outside the contract (`endpoints`, `preview`, `wire_sources`). `studio_rewire`: 16 programs, 0 refused. `studio_rebuild`: 57 nodes, 0 refused.
- **Gate run:** 240 tests, clippy clean on host and wasm, playground build (536 KB wasm) and its Node checks green, all under `scripts/capped`.
- **Lead's trial,** with synthetic pointer events through the UI's own handlers, because the browser pane wasn't on screen. On `03-double`:
  - delete `main`'s node;
  - drag from `21` to empty space, which opens the palette (primitives with gloss, arity and mirror; `𐑯𐑦𐑤` correctly absent);
  - pick `𐑛𐑳𐑚𐑩𐑤`, then drag its output to `main`'s output;
  - result: no diagnostics, Run prints `42`, badges read `21`/`42`, undo reverts.
- W had already tried the same flow with real mouse drags.
- **Follow-up (Phase 2 polish):** a node placed from the palette lands with its input one row off the source, so its wire jogs (`21 ┘` into `┌─▶`). Placing the node so its first input lines up with the source's row would keep the wire straight.
  - Done after the gate: a drop within two rows of the source snaps level with it first, and falls back to the drop row.
- **First-run tour, after the gate.** The user's own trial found no obvious first move, because every wire in `03-double` is already connected. Changes:
  - A first visit with no link opens `03-double` with a six-step tour (`playground/tour.js`): cut and redraw `·𐑥𐑱𐑯`'s output, delete its node, add one back from the palette, wire it, Run.
  - Each step rings the cells to press. It advances when the sheet shows the step done, not on clicks, so undo and alternative routes still work. The header's Tour button restarts it.
  - Its Node check walks the six steps through the wasm edits.
  - The trial with real mouse input found two UI bugs, both fixed:
    - a drag that no click followed swallowed the next real click;
    - the palette was clipped inside the drawing's scroll box. It is now a fixed overlay that opens above the drop point when there's no room below, and closes on scroll.

**Gate honesty.** The roadmap's Phase 1 gate says "every corpus program can be built with the mouse alone". Rewire plus rebuild covers every wire and every node box. Constants are still typed and switches still drawn by hand, both deferred to Phase 2.

### Review after P7: UX and architecture

Two read-only Codex audits, one on UX (checked against WAI, MDN, Blender and Unreal conventions) and one on architecture, gave 33 findings. The lead merged them into 30 items in six batches, reproducing the worst three in the browser and checking the rest in the code. One claim was dropped: muted text measures 4.74:1 (light) and 4.93:1 (dark), which passes AA.

**Batch 1 landed** (two sessions, disjoint files):
- **Playground** (`playground/` only):
  - every example and the tour keep their own draft, so switching examples no longer destroys edits, and Reset restores the original;
  - dragging a wired arrowhead away disconnects that branch, and Delete on a selected arrowhead calls `disconnect`;
  - the trace status shows complete, stopped at the budget, runtime error or unavailable;
  - a palette drop places nothing unless its wire connects;
  - drags track their pointer, and releasing off the sheet or pressing Escape cancels;
  - refusals persist in a status line;
  - focus rings and reduced motion are respected;
  - runtime errors show one-based;
  - worker, fetch and storage failures are handled;
  - also fixed: Chrome's redo dropped a line from whole-text replacements, and the tour lost `21` once main moved.
- **`shawline-edit`:**
  - targets resolve on the text as given and carry over to the canonical sheet by identity (`canon.rs`). Before this, a leading or doubled blank line made every edit below it miss;
  - one router budget covers a whole edit, and running out is refused as "gave up";
  - a definition can't be moved past the sheet's reachable area.
- **`shawline-lsp`:** positions past a line's end are computed arithmetically.

**Gate.** `studio_rewire` and `studio_rebuild` also start from one jittered copy of each program (`shawline_corpus::jitter`), and must end exactly as the canonical start does. On `099b8ed`'s `shawline-edit`, seed 0 fails both with the bug's own refusals. One seed rather than three keeps the studio tests at about 26 s.
- 250 tests, all under `scripts/capped`.
- Clippy clean on host and wasm.
- The playground build (540 875-byte wasm) and its 28 Node checks are green.
- By hand in the browser: drafts survive a switch, and a real drag disconnects one branch and undoes.

**Batch 2 landed: hardening.**
- **`C007`.** A sheet whose definition needed more than 65,535 registers passed `check` and then panicked in codegen. The checker now bounds every frame (SPEC §14, §15), and the generated test `limits.rs` covers 65,535 and 65,536 inputs.
- **Both suspected quadratic paths were real** (release builds, under `scripts/capped`):
  - near-box recognition on a 256×256 corner grid went from killed at 2 GB to 237 ms and 19 MB; each corner now walks only to the first stroke a border can't hold;
  - the cycle check on a 30,000-node chain went from 1.0 GB to 4 ms; it is now an iterative Tarjan pass.
  
  Both are tested against the old algorithms on thousands of seeded inputs, and diagnostics are unchanged.
- **Gate:** 259 tests, clippy clean on host and wasm, and the playground build (546 865-byte wasm) with 28 Node checks green.
- **Found, not fixed:** box parent and overlap checks are quadratic in the number of boxes (3.9 s at 65,536 boxes), and the CLI's diagnostic printer rescans the source for each diagnostic.

**Next, in order:**
1. **Document spine** ✅. See P8 below.
2. **Gloss layer** ✅. See P9 below.
3. **Readings as respellings** ✅ (below). It landed before onboarding, whose tour teaches both readings and keys.
4. **Onboarding** ✅ (batch 6, items 28–30, scoped to the reader in Decisions). It runs as its own session and merges before P10's wave 1 agents start, because both touch the playground.
   - **The tour** tracks undo, and its first step shows why the alphabet is Shavian: 𐑐 adds and its mirror 𐑚 subtracts, so a pair of opposite operations is a pair of mirrored letters.
   - **One word per concept.** The place a wire starts, the arrowhead it ends at, the two views of a program and the values shown on wires each get one user-facing word. They are recorded in a terminology section of SPEC and used identically in the tour, hints, the status line and refusals (`index.html`, `tour.js`, `app.js`). The P10 terms that will become labels (through-port, merged output, selector, arm) are settled in the same section.
   - **Shavian in the page's own text has its reading:** "Run main (·𐑥𐑱𐑯)", the brand name, and the CLI's help.
   - **The README** names the reader, says why Shavian, gives the current status, and lists prerequisites. Studio comes first, the CLI next, VS Code last.
   - **VS Code** shows the server's status, and **the CLI** gets `--help`.

   **Landed.**
   - SPEC §16, Terminology: text and drawing, source, arrowhead, branch, value, reading, keys, definition, node and sheet, and for P10's labels selector, arm, through-port and merged output. Studio's Source pane is now Text, since source names where a wire starts. Two `shawline-edit` refusals said "output tee" and "switch port", and now use the same words.
   - The tour has 8 steps. The first, answered by Next, shows 𐑐 (p) and its mirror 𐑚 (b) as add and subtract. The palette step teaches keys: type `dub` to find 𐑛𐑳𐑚𐑩𐑤. An undo (the editor's `historyUndo`) back to the text a step started on returns to that step, and redo moves forward through the usual checks. Only an undo goes back, because redrawing the cut wire by hand gives back the text the cut started on.
   - Readings use the format of `annotate`, `·𐑥𐑱𐑯 (mayn)`, rather than this item's "Run main (·𐑥𐑱𐑯)", so the page reads like its messages. The page's own Shavian (the brand, Run's title, the output hint, the typing help) is marked `data-plain` in `index.html` and follows the Readings switch like every message. The CLI's help writes its readings in.
   - The CLI: `--help`, `-h` and `help` print the help on stdout and exit 0. A bad command line names what was wrong before the help.
   - VS Code: a language status item shows the server starting, running, stopped, not found or failed to start, and clicking it restarts the server or opens `shawline.serverPath`.
   - **Gate:** 314 workspace tests pass under `scripts/capped`. Clippy is clean on host and wasm. The playground build (551,005-byte wasm) and its 49 Node checks pass, two of them new: the first step, and undo and redo. The extension's `tsc` build is green. By hand in Studio, the tour was walked to Done, with a real ⌘Z stepping back from 4 to 3 and ⌘⇧Z forward again. The static readings were checked with Readings on and off. The status item wasn't checked in an editor, and the committed `.vsix` wasn't rebuilt.
5. **Studio Phase 2** (P10 below), with the other two batches folded in:
   - batch 4 (keyboard and semantic selection, the palette combobox, zoom and pan, the inspector) opens its wave 1;
   - batch 5 (repair in place, richer diagnostics, transliteration parity) closes its wave 3.

### P8: Document spine (before Studio Phase 2) ✅

**Goal.** Each text revision is read once, and every consumer shares that one reading: the CLI, the corpus, the language server, the playground and the edits. Edits return the revision they already checked. They refuse with a kind the UI can act on, and stop re-deriving facts that recognition already has. In wave 2, the three "did this edit change only what it meant to" checks become one structural comparison.

**What exists today** (`8d99495`):
- **One playground refresh reads the same text six times:** `check`, `endpoints`, `wires`, `wire_sources`, `boxes` and `render`.
- **Every preview cell formats the sheet again.** Every edit parses its input twice, given and canonical, and its result twice.
- **`shawline-edit` and `shawline-lsp` depend on `shawline-cli`** for its pipeline functions, which brings render, glyph and kurbo into both.
- **Run output carries no revision.** Edit the text after Run and the output still describes the old sheet, and its error link points into the new text.
- **Editing re-infers which axis of a crossing a wire owns** (`Model::own_mask`), although the tracer already knew. A wire that crosses itself owns both axes, so removing it leaves one axis behind.
- **Three fingerprints encode the same structure separately:** `fmt::verify::Fingerprint`, `edit::check::Print` for moves, and `edit::model::Print` for wiring.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Where the reading lives | A new crate `shawline-doc`, lead-owned like the old pipeline glue in `shawline_cli` | Edit, LSP, wasm and the corpus need the reading without the renderer. `shawline-cli` becomes a binary over `shawline-doc` and `shawline-render`. |
| How stages are computed | `Doc` is immutable. Each stage is computed on first use and kept (`std::cell::OnceCell`) | `boxes` needs only the diagram and `check` needs everything, so nothing is computed that isn't asked for. Every consumer is single-threaded. |
| What an edit returns | The `Doc` it checked | Its result is already parsed to verify the edit, so the refresh after an edit reads nothing again. |
| Compound edits | Composition over immutable `Doc`s. `place_node` returns the new node's port cells | A refused step leaves the caller holding the original, which makes compound edits atomic without a transaction mechanism. The returned ports let the next step name the new node without guessing coordinates. |
| Refusal kinds | `Refusal { at, kind, reason }`, where `kind` is one of `Unreadable`, `Target`, `Unsupported`, `Blocked`, `GaveUp` or `Changed` | The UI picks a remedy by kind: Phase 2 offers row and column insertion on `Blocked`. The corpus checks kinds and cells, never wording, as it does for diagnostics. |
| Crossing ownership | `Wire::links`: for each cell, the directions in which it joins this wire. It is not dumped | It falls out of the tracer's existing nodes. `.wires` stays byte-identical, so nothing is re-blessed. |
| Wasm memory | `Doc` is a wasm-bindgen class. The playground caches at most two (the editor's, and a dragged branch's detached view) and calls `free()` when evicting | It is explicit and bounded, and needs no reliance on the GC's finalization timing. |
| Preview off the main thread | No. Measure first | With a cached reading, a preview costs one route search under a fixed budget. If p95 on the largest corpus sheet exceeds 16 ms, a worker comes later. |
| Stale Run output | Dimmed, labelled "from an earlier version", with the error link disabled | The last result stays readable, but nothing points into text it doesn't describe. |
| The oracle for edit behaviour | A blessed `.studio` dump per valid program, captured from `main` before the refactor | The one-in-five refusal allowance can hide a regression; a dump diff can't. |

**Oracle first** (lead, before any refactor):
- **Corpus stage `studio`:** one `.studio` dump per valid program. Each line is one fact, in the gates' order:
  - `rewire SRC -> SINK ok|refused AT`
  - `rebuild CORNER WORD ok|refused AT`
  - `move CORNER N|E|S|W ok|refused AT`
  
  It is blessed from `8d99495` as the baseline. When wave 1 adds kinds, it is re-blessed after reading a diff in which only the `refused` lines gain a kind.
- **Gate `studio_sequences`:** a fixed multi-step sequence per valid program, run on the canonical text and on one jittered copy. It removes a wire, reconnects it, removes a node, places it again, connects it and moves it. Every intermediate result must:
  - be canonical;
  - have exactly the edge set the step declares;
  - keep the diagnostic codes the step allows.
- **Regression test:** a fan-out whose branch crosses another branch of the same wire. `remove_wire` must leave no stroke. It is written first and fails on `8d99495`.

Oracle baseline (done):
- **Shared sequences.** `shawline_corpus::studio` holds the rewire, rebuild and move sequences. The `studio` stage and the Studio gates now walk the same steps.
- **The `.studio` baseline.** It covers all 17 valid programs, 863 lines, blessed from `8d99495`'s edit code.
  - On 03-double, both the rewire and the 𐑐 rebuild end on the original text's hash.
  - It records 37 refusals: 36 moves, the same count P6's spike recorded, and the case below.
- **New corpus program `15-fanout-cross`.** One wire fans out and its branches cross, so the wire owns both axes of `4:6`.
  - Its `.wires` lists the crossing once, in one wire.
  - Its baseline records `remove_wire 2:4 refused 2:4`.
  - The regression test `removing_a_wire_that_crosses_itself_leaves_no_stroke` fails today with "it would change what another wire connects". It is `#[ignore]`d until wave 1.
- **`studio_sequences`.** It checks 117 intermediate states over 17 programs, and 16 sequences run to the end; `15-fanout-cross` stops at its first step. The only codes gained mid-sequence are `Y019` and `Y012`, so those two are the whole allowance. A jittered start must produce the same texts and be refused at the same step.
- **Gate:** 260 tests (one ignored), clippy clean on host and wasm, and the playground build with 28 Node checks green. The playground's example list gains `15-fanout-cross`.

**Wave 1 contracts** (lead):
- **`shawline-doc`.** Contract and implementation, since it is the old glue moved:
  - `Doc::new(text)`, `text()`;
  - `grid() -> Result<&Grid, &[Diagnostic]>`, `diagram()`, `sheet()`;
  - `diagnostics()` (all static diagnostics, sorted: today's `check`), `has_errors()`;
  - `program()`, `module()` (compiled once);
  - `run() -> Option<Result<Vec<Value>, Diagnostic>>`, `trace(steps)`;
  - `formatted()`, `fixed()`, and `canonical() -> Option<&Doc>`, which is itself when the text is already canonical.
  
  The corpus, CLI and LSP move to it, and `shawline-cli`'s library loses its pipeline functions.
- **`Wire::links`** in `wire.rs`, filled by the tracer.
- **`shawline-edit` signatures:**
  - every edit takes `&Doc`;
  - `move_box`, `connect`, `remove_wire`, `disconnect` and `remove_node` return `Result<Doc, Refusal>`;
  - `place_node` returns `Result<Placed { doc, inputs, outputs }, Refusal>`;
  - `palette`, `endpoints`, `preview`, `wire_sources` and `route` read a `&Doc`;
  - `RefusalKind` is added.
  
  The lead lands these with thin adapters over the current internals, so the contracts compile and stay green from the first commit.

Wave 1 contracts (done):
- **`shawline-doc`** holds the old glue, and `shawline-cli` is a binary only, so nothing depends on it. The corpus, the CLI, the language server (one `Doc` per document version) and the wasm crate read through it.
  - `run()` runs again on each call rather than keeping its result, and `trace(steps)` is `None` when there is no program; the errors are in `diagnostics()`.
  - The canonical revision of an untidy text is seeded as its own canonical form, because the formatter is idempotent. A check of canonical form must therefore format a fresh `Doc::new(text)`, and every gate now does.
- **`Wire::links`** is the OR of the tracer's node masks per cell. Two tracer tests cover a crossing's single axis and a self-crossing wire's both axes. Every `.wires` file is unchanged.
- **`shawline-edit`** takes and returns `Doc`s through adapters.
  - `RefusalKind::name()` (`unreadable`, `target`, `unsupported`, `blocked`, `gave-up`, `changed`) is the one spelling for the dump and for JS, so neither matches on variants.
  - Until E sets kinds, `Refusal::new` fills `Changed`.
  - The `Placed` adapter reports the ports of the one box that the input's canonical form lacks.
  - The crate's own tests reach the new API through a text shim in `tests.rs`.
- **Proof the adapters change nothing.** Every `.studio` dump is byte-identical without re-blessing. 267 tests pass, with one ignored, which still fails under `--ignored` with the same refusal. Clippy is clean on host and wasm, and the playground build (554,946-byte wasm) and its 28 Node checks are green.

**Wave 1 construction.** Two agents with disjoint files:
- **E** owns `shawline-edit`:
  - its internals read the `Doc`, and its canonical form is `doc.canonical()`, so nothing parses its input again;
  - every refusal site sets a kind;
  - `own_mask` gives way to `Wire::links`;
  - `Placed` reports the new ports;
  - the adapters are removed.
- **W** owns `shawline-wasm` and `playground/`:
  - the `Doc` class, with the playground's two-entry cache seeded by every edit's returned `Doc`;
  - `rev` on every worker request and result;
  - one trace in flight plus one replaceable pending request, with the kill timer belonging to the job in flight;
  - stale Run output, as decided above;
  - the palette's place-and-connect composed in Rust through `Placed`.
  
  W works against the lead's adapters, so it doesn't wait for E.

**Wave 1 gate:**
- The workspace tests, the `.studio` dumps re-blessed with kinds, and `studio_sequences` pass.
- Clippy is clean on host and wasm.
- The playground build and its Node checks pass, all under `scripts/capped`.
- No crate except `shawline-cli` depends on `shawline-cli`, and its library exports no pipeline function.
- The self-crossing regression test passes.
- **By hand:** time a refresh and a 20-cell preview drag on the largest corpus sheet, before and after, and record it here. Then edit during a long Run and see the output dim.

Wave 1 gate (done). E (`92e202a`) and W (`2fe35c9`) merged without conflicts.
- **E, `shawline-edit`:**
  - edits borrow the `Doc`'s grid, diagram and canonical revision, and each returns the revision it checked, formatted afresh;
  - a kind is set at every refusal site; the reason-to-kind table is in the P8 notes;
  - `Wire::links` replaces `own_mask`, and `Placed` reports the ports it drew;
  - the crate no longer depends on `shawline-fmt`.
  
  Judgment calls accepted:
  - look-alike wires on untidy text are `unreadable`;
  - a corner in no box is `target`, but a node sticking out of its definition is `blocked`;
  - a constant with no blank cell after it is `blocked`;
  - too many ports and a wire looping back into its own box are `unsupported`.
  
  New: a result that formats differently a second time is refused as `changed`; nothing in the corpus reaches it.
- **W, `shawline-wasm` and `playground/`:**
  - a `Doc` class, whose methods replace the text-taking exports; `run` and `trace` still take text, because the workers can't share wasm memory;
  - `docs.js`, the two-entry cache;
  - `flight.js`, which runs worker jobs one at a time, each with its `rev` and its own kill timer;
  - stale Run output;
  - `place_and_connect`, composed in Rust through `Placed`.
- **Re-blessed `.studio`:** a refusal reads `refused KIND AT`. The diff was read before keeping it:
  - the 36 refused moves gain `blocked`, with their cells unchanged;
  - `15-fanout-cross`'s rewire now runs to its end. It ends on the same fan-out drawn without the self-crossing, a different text but the same program.
  
  The regression test is no longer ignored and passes.
- **Gate:**
  - 271 tests;
  - clippy clean on host and wasm;
  - the playground build (554,475-byte wasm) and 37 Node checks green.
  
  `cargo metadata` shows no crate depends on `shawline-cli`, which has no library.
- **Timing,** median / p95 in ms, release build. Both builds were loaded into one page and timed interleaved. A refresh reads diagnostics, endpoints, wires, boxes and the drawing; a preview drag is 20 cells along a blank row.

  | Sheet | Refresh `59952d2` | Refresh, new text | Refresh, after an edit | Preview `59952d2` | Preview |
  |---|---|---|---|---|---|
  | `11-even-odd` | 3.1 / 3.9 | 2.3 / 2.5 | 2.0 / 2.2 | 3.0 / 3.3 | 0.3 / 0.5 |
  | `09-length` | 2.3 / 2.4 | 1.8 / 1.9 | 1.5 / 1.7 | 2.2 / 2.6 | 0.3 / 0.6 |

  The browser pane was hidden, so a background page's timers could drift; one early run read 7 ms for a refresh. The same calls in Node agree with the table:
  - `11-even-odd`: refresh 3.5 → 2.5 (2.2 after an edit), preview 3.7 → 0.34;
  - `09-length`: refresh 2.6 → 1.9 (1.7 after an edit), preview 2.8 → 0.32.
  
  The preview's p95 stays under 1 ms, so no worker is needed.
- **Stale Run, by hand:** Run on `84-heap-runaway`, with an edit 0.3 s in. The result arrived dimmed (opacity 0.45) and labelled "1757 ms · from an earlier version", and its `R008` link was a disabled button. The console showed no errors.

**Wave 2: one structural comparison.**
- **Lead contract:** `shawline-shape/src/structure.rs`, a `Structure::of(&Grid, &Diagram)` that ignores where things sit. It records:
  - boxes: style, titled, slips, parent, ports with what each meets, guarded dividers;
  - texts: kind, content, owner, title and divider flags;
  - wires: as sorted term lists;
  - shape codes;
  - plus `Mapping`, which relabels box and text indices.
- **How each check uses it:** a formatting step expects equality. A move or a row/column insertion also expects equality after relabelling, because positions are not part of the structure. A wiring edit expects the old structure plus the graph change it declares.
- **F** moves `fmt::verify` to it; **E** moves `edit::check` and `edit::model`'s `Print` to it. Both old fingerprint types are deleted.
- **Gate:** every existing gate stays green, including jitter, `fmt_mutations`, the formatter property test, `studio`, `edit_moves` and `studio_sequences`. `grep` finds no second fingerprint type.

Wave 2 contract (done): `shawline-shape/src/structure.rs`, lead-owned, with 12 unit tests.
- **What it records:**
  - **boxes:** style, title, slips, parent, ports (side, kind, direction, what an arrowhead meets) and guarded dividers;
  - **texts:** kind, content, owner, and the boxes they title or guard;
  - **wires:** sorted term lists, each term a facing and what it meets (a port by box and port index, or a free arrowhead, a loose end or a blocked stroke, with what lies across);
  - **shape codes,** without `S012` and `S010`: each box counts its own slips, and each wire names its own blocked ends.
- **`Mapping` relabels box and text indices.** `Mapping::by_place` builds one from where a step should have put each box and text. Relabelling drops what maps to nothing:
  - a wire loses its terms at a dropped box;
  - a wire left with fewer than two terms goes, as when a node is removed;
  - a reference across a dropped text becomes `Nothing`.
- **One comparison, `expect(found, routing)`,** reports the first part that differs (boxes, texts, wires or codes). Wiring edits declare their graph change with `connect`, `remove_wire` and `disconnect`. A wire that no term names alone, such as one of two look-alike stray strokes, is read with `Structure::wire` and declared removed with `remove_part`.
- **Deviations from the design above**, each decided while writing it:
  - **Wires keep tee and crossing counts, and `Routing` says how far a step may change them.** `Kept` is for formatting and insertion. `Rerouted` lets crossings change, because today's move check ignores them and a re-routed stretch may cross a wire the old one didn't. `Ignored` is for wiring edits. Without this, moving the move check onto the structure would refuse moves that pass today.
  - **Texts name the box they title or guard,** rather than carrying flags. The formatter's net already compared these by index, so flags would weaken it.
  - **Syntax codes stay outside the structure,** because `shawline-shape` sits upstream of syntax. The formatter compares them beside it, as before.

Wave 2 gate (done). F (`2c23150`) and E (`d1d09ad`) merged without conflicts.
- **F, `shawline-fmt`:**
  - the safety net is `Structure` at `Routing::Kept`, with the syntax codes compared beside it as a sorted list;
  - a repair expects the structure with that box's slips at 0.
- **E, `shawline-edit`:**
  - a move relabels the input's structure by place and expects the result at `Rerouted`;
  - each wiring edit declares its change and expects the result at `Ignored`, its old diagram mapped by unchanged places, so a stray move still fails;
  - `place_node` inserts the expected box and word at their row-major indices.
  
  Each `Part` keeps the reason its old check gave, so no `.studio` line changed.
- **Contract changes at the gate,** both proposed by E with diffs:
  - **`S010` left out of the codes.** The tracer emits one per blocked end, and each is already an `End::Blocked` term, so the formatter's net is exactly as strict. Without the change, removing a stroke that runs into another was refused as a changed diagnostic. The new crate test `a_stroke_that_runs_into_another_can_be_removed` fails with `S010` put back.
  - **`Structure::wire` and `remove_part`.** These replace `Model::part`, a private copy of how the structure reads a wire. Its consistency test moved into `structure.rs`, which now also checks a look-alike pair and blocked ends.
- **Gate:**
  - 284 tests;
  - clippy clean on host and wasm;
  - the playground build (533,837-byte wasm, down from 554,475 now the duplicate checks are gone) and its 37 Node checks green;
  - no corpus file re-blessed;
  - `fmt` and `fmt --fix` give byte-identical output to `7c71b4e` on all 37 corpus programs;
  - no `Fingerprint`, `Print`, `BoxPrint`, `TextPrint`, `WirePrint`, `EndPrint` or `Target` type is left in any crate.
- **P8 closed.**

**Then Phase 2**, starting with inserting rows and columns. With wave 2 in place, insertion is a mapping that leaves structure equal, and needs no new check.

### P9: Gloss layer (after P8, before Studio Phase 2) ✅

**Goal.** Every surface teaches the Shavian alphabet to a newcomer. English sits beside the drawing, on by default, and one toggle turns it off. The rule that keeps it minimal: **English goes in the margin, never in the grid.** A gloss is never source text, never takes up a column, and never changes a program's meaning. SPEC §2's closed repertoire and one-cell rule hold exactly as before.

**What exists today:**
- **Primitive meanings are written out three times.** There is `gloss()` in `shawline-edit/src/wiring.rs` for the palette, `meaning()` in `shawline-lsp/src/analysis.rs` for hover, and SPEC §9's table.
- **Transliteration goes one way.** `shawline-word` turns keys into letters. Nothing turns a word back into its keys.
- **Nothing outside the palette shows any English** for a word on the sheet. Hover shows arity and the mirror partner, but not how a word is read.
- **The renderer draws only the repertoire.** Every glyph is a path from `shawline-glyph`, and the SVG needs no fonts.

**Two tiers, both exact.**
1. **The reading** of a word is the keys you would type to produce it. `·𐑥𐑱𐑯` reads `=mayn`, `𐑣𐑧𐑤𐑴` reads `heloh`, and `𐑑𐑣` reads `t/h`. Shavian is phonemic, so for most words the reading already tells you the word. It also teaches typing.
2. **The gloss** of a primitive is its English name: 𐑐 `add`, 𐑚 `sub`. Each pair of duals is named as a pair, so the strip teaches the mirror principle (SPEC §1.2) wherever a primitive appears.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Where English appears | Only in a view layer: the SVG strip, hover, the palette, and diagnostic messages. It never appears in `.shaw` text or any dump except `.gloss` | The source of truth stays Shavian. With the layer off, every output is byte-identical to today's. |
| What a reading is | `shawline_word::reading(word)`, the inverse of `transliterate`. It inserts `/` only where the longest match would read otherwise (`t/h`, `a/y`, a leading `/v`), and writes the namer dot as `=` | There is one form to learn, and it is exactly what you type. A round-trip test makes it exact: `transliterate(reading(w)) == w`. |
| Meanings for user-defined words | None. User words show their reading only, and ReadLex is not bundled | Chosen by the user. A phonemic reading already conveys the word. A lexicon would add wasm size and homophone ambiguity, and a learning aid that is sometimes wrong teaches distrust. |
| Primitive names | One table in the contract: `Prim::gloss()`, at most 6 lowercase letters, and `Prim::meaning()`, SPEC §9's phrase. Both private copies are deleted | The short names are what the strip shows and what the palette lists. The phrase goes in hover. |
| The short names | add/sub, mul/div, pair/unpair, cons/uncons, less/more, same/differ, min/max, show/read, and later chop/join | Each mirror pair reads as a pair. At most 6 letters at half a cell each fits the 3-cell interior of a node box. |
| What the strip shows per word | A primitive's node word shows its gloss. Every other Shavian word shows its reading, including names, ports, words inside `«»` text, and comments. Numbers show nothing | A primitive's letter is a sign rather than a word. Its key (`p`) teaches typing but says nothing about what the node does. Hover shows both. |
| Layout | With glosses on, a strip half a cell high opens under every row. Glosses sit in the strip, centred under their word, in Latin glyphs half a cell wide, drawn in the comment ink. Vertical strokes continue through the strip | The grid opens to make room for English and closes again when the layer is off. Nothing is ever drawn over a stroke. |
| A gloss that doesn't fit | A gloss is shown only if it lies entirely within its strip's free run (bounded by vertical strokes) and is at least one gloss character away from any gloss already placed in row-major order. Otherwise it is dropped from the strip, and hover still has it | Glosses are never truncated, shifted or drawn over a stroke. Each gate records how many were dropped, and placement is revisited if many are. |
| Gloss glyphs | Lowercase `a`–`z`, `@`, `=` and `/` as procedural skeletons in `shawline-glyph`. They are not added to Shawline Mono | One geometric source keeps the stroke weight consistent, and the SVG still needs no fonts. Editors never draw a gloss, so the font doesn't need these glyphs. |
| Renderer API | `render(grid, theme)` is unchanged and plain. New: `render_with(grid, Options { theme, gloss })`, `glosses(grid) -> Vec<Gloss>`, and `row_pitch(gloss) -> f64` | The corpus `svg` stage and its blessed files are unaffected. The playground computes hit-testing from the pitch rather than from a hard-coded `CELL_H`. |
| Diagnostics | `shawline_word::annotate(message)` appends `(reading)` after each Shavian run, as in `𐑥𐑱𐑯 (mayn)`. It is applied where messages are printed (the CLI, the LSP, wasm `check`), not where they are written | No message site changes, and the corpus checks codes rather than wording. |
| Editors | Hover gains a `Reading:` line for every word. There are no inlay hints and no CodeLens | Inlay hints shift columns and would break the drawing. The Studio is where the alphabet is taught. |
| The default and the toggle | On everywhere. The playground has a "Readings" checkbox, kept in `store`. The CLI has `--plain` on `check`, `run` and `render`. The LSP has the setting `shawline.gloss`, which defaults to true | This is what the thesis asks for: guardrails by default, one switch to turn them off. |
| Peek | In the playground, holding Alt by itself flips the layer until Alt is released. Pressing any other key cancels the peek | Readers learn to read without glosses by checking only when unsure. Only a lone Alt counts, so Option-typing on macOS doesn't flash the layer. |
| The `.gloss` dump | A new corpus stage with one line per Shavian word in row-major order: `ROW:COL WORD READING [GLOSS] shown\|dropped` | Readings, glosses and placement are checked facts, in house dump style. The lead blesses it after reading every line. |
| Order relative to Phase 2 | Before | Every Phase 2 overlay is written against the pitch-aware coordinates from the start. |

**Contracts** (lead):
- `Prim::gloss()` and `Prim::meaning()` in `shawline-vm/src/bytecode.rs`. The lead switches the palette and hover call sites to them and deletes both private copies. Palette and hover output stays the same except for the new short names.
- Signatures, with thin first implementations: `shawline_word::reading` and `annotate`, and `shawline_render::{Options, Gloss, render_with, glosses, row_pitch}`.
- Corpus stage `gloss` (`glosses` behind the `Display` impl of `Gloss`), and gate `gloss_clear`: for each valid program, no shown gloss overlaps a stroke, its strip's bounds, or another gloss.
- SPEC §13 gains a "Reading" paragraph, and §9's primitive table gains the short-name column.
- The CLI's `--plain` flag, its annotated diagnostics, and its glossed `render`.

Contracts (done):
- **`Prim::gloss()` and `Prim::meaning()`** are in `bytecode.rs`, and the palette's and hover's private copies are gone. Hover reads exactly as before. The palette shows the short names, and one Node check that pinned "subtract" now reads `sub`. A new `shawline-vm` test keeps SPEC §9's table, which gains the short-name column, in step with both methods.
- **Signatures, each with a thin first body:**
  - `shawline_word::{reading, annotate}` in `src/reading.rs`. `reading` joins each letter's key and never inserts `/`; `annotate` returns its input.
  - `shawline_glyph::{gloss_skeleton, GLOSS_WIDTH, GLOSS_HEIGHT, GLOSS_CHARS}` in `src/gloss.rs`, where every character is drawn as an x-height box.
  - `shawline_render::{Options, Gloss, render_with, glosses, row_pitch}`. `Options` and `Gloss` (with its `Display`) are in `src/gloss.rs`.
    - `render(grid, theme)` is now `render_with(grid, Options { theme, gloss: false })`.
    - With `gloss`, rows sit `row_pitch(true)` = 1800 glyph units apart, so W works against the real pitch from the start. Vertical strokes still break at the strip and no gloss is drawn yet.
    - `glosses` finds the words, readings and short names, and drops every gloss.
- **Corpus:**
  - the selective stage `gloss`, which has no files until the gate;
  - the gate `gloss_clear`, with a bite test on `03-double` that breaks each rule once;
  - the `.gloss` row in `corpus/README.md`.
- **SPEC:** §13 gains "Reading", and §9 gains the short-name column.
- **CLI:**
  - `render` is glossed by default;
  - every printed diagnostic and runtime error message goes through `annotate`;
  - `--plain` turns both off.
- **Decisions taken while writing the contracts:**

  | Decision | Choice | Rationale |
  |---|---|---|
  | Coverage of the short names | PLAN's 16 names cover the 16 `Prim` variants exactly. `𐑯𐑦𐑤` gets none | It is a literal (`Literal::Nil`), not a `Prim`, and its reading `nil` already names it. The palette keeps "empty list". |
  | What counts as a word | A maximal run of Shavian letters, namer dots and digits that isn't all digits, found by scanning rows | This is SPEC §4's word, read inside `«»` and comments as well, with numbers left out as decided. |
  | Which word is a primitive's | A boxed or inline call whose name is one primitive letter, read from the syntax tree | A port named `𐑯` is not the primitive `𐑯` (SPEC §4), and only the parser knows inline nodes. `shawline-render` now depends on `shawline-syntax`, `shawline-vm` and `shawline-word`. |
  | Units of `Gloss::span` | Columns from the grid's left edge, as `(left, right)` | This is how the gate checks placement. The dump says only `shown` or `dropped`, so tuning the scale changes no line unless a gloss drops. |
  | Blocked column | A box's side running through the strip, or the cell above connecting south or the cell below connecting north | A border runs through stacked port arrowheads, which connect only westward in the stroke table, so the cells alone would miss it (`03-double`'s 𐑐 node). |
  | What `gloss_clear` checks | Shown glosses are centred on their word, lie within `0..width`, cover no blocked column, and keep one advance apart in each strip. The advance is read from each span | It reads strokes from the diagram rather than the renderer, and it still holds if the gloss scale is tuned. |
  | Strip under the last row | Yes. A glossed drawing is `rows × pitch` tall plus its margins | Every row gets a strip, so the pitch is uniform and hit-testing is a single division. |
  | `--plain` scope | Accepted by every command | Every command can print a diagnostic. PLAN named the three where English shows most. |

- **Proof the contracts change nothing:**
  - 288 tests pass (284, plus two in `shawline-vm` and two in `gloss_clear`), and no corpus file was re-blessed;
  - `shawline render --plain` is byte-identical to `38862bf`'s `render` on all 37 corpus programs, the three blessed `.svg` files included;
  - clippy is clean on host and wasm;
  - the playground build (535,273-byte wasm) and its 37 Node checks are green.

**Construction.** Four agents, with disjoint files:
- **K** owns `shawline-word`: `reading` and `annotate`, plus the round-trip test over every pair of letters and a finite set of seeded random words (run under `scripts/capped`).
- **G** owns `shawline-glyph`: the gloss skeletons, at half the width and height of the Shavian letters, and a specimen sheet.
- **R** owns `shawline-render`: the strip, gloss placement, `row_pitch`, and drawing glosses through G's skeletons. It works against the contract's stub skeletons, so it doesn't wait for G.
- **W** owns `shawline-wasm` and `playground/`: the Readings toggle, peek, pitch-aware coordinates for every overlay and hit test, annotated messages, and a tour step that introduces the layer.
- The LSP changes (the hover reading line, `annotate`, and `shawline.gloss`) are small enough to go to whichever agent finishes first, as its own crate assignment.

**Gate:**
- The workspace tests pass. Every existing `.svg` is byte-identical without re-blessing. `.gloss` is blessed. `gloss_clear` and the round-trip test pass.
- Clippy is clean on host and wasm. The playground build and its Node checks pass, plus new checks that toggling the layer and peeking leave the editor text unchanged. Everything runs under `scripts/capped`.
- The number of dropped glosses across the corpus is recorded here.
- **By hand:** screenshots of `01-hello` and the largest corpus sheet, glossed and plain, in light and dark. The layer passes if it reads as annotation and never as clutter. If it doesn't, the strip height and gloss scale are tuned here.

Gate (done). K (`673695c`), G (`01140bd`), R (`460211e`) and W (`5b96f85`) merged without conflicts, each branch touching only its own crate.
- **K, `shawline-word`:**
  - `reading` puts a `/` only where the longest match from one of the two keys before would run past that key's end, as late as possible (`𐑨𐑦𐑮` reads `ai/r`);
  - `annotate` follows each run of Shavian letters and namer dots with its reading;
  - the tests cover every word of up to three letters (120,099), 5,000 seeded random words, and the minimality of every `/`.
  
  Accepted deviation: a run of namer dots alone gets no reading, since `Y001`'s message uses the dot as punctuation ("one ·-word").
- **G, `shawline-glyph`:**
  - a monoline geometric lowercase for `a`–`z`, `@`, `=` and `/`, with bowls drawn as ellipses;
  - `d`, `p`, `q` and `u` are derived by transform;
  - the `@` ring's right side doubles as the inner `a`'s stem;
  - the specimen gains the gloss alphabet and a sample strip, and the tracked `specimen.svg` is regenerated.
- **R, `shawline-render`:**
  - a line bridges a strip only where the plain drawing joins strokes across that row boundary in a blocked column, so box sides and wires stay one chained path;
  - placement follows `Gloss::span`, counting covered columns the way `gloss_clear` does;
  - the gloss box is centred in the strip, 93 units clear of both rows' ink;
  - `STRIP` and `GLOSS_SCALE` are named constants.
- **W, `shawline-wasm` and `playground/`:**
  - `layer.js` holds the switch, the peek and each pitch's cell geometry, and `CELL_H` is gone;
  - wasm passes messages through as written and exports `annotate`, `reading` and `row_pitch`, plus `Doc.render(dark, gloss)` and `Doc.glosses`. The page annotates only while the layer shows, so a flip never needs a second reading or a second run;
  - the tour opens with a reading step.
  
  Accepted beyond the brief:
  - the peek waits 250 ms of lone Alt before it flips, so Option-typing never flashes the layer;
  - the palette shows readings and searches by them;
  - wire cells carry a `down` flag, so a selected wire's highlight runs on through the strips.
- **Lead diffs:**
  - `reading.rs`'s contract header loses its "thin first versions" note, as K proposed;
  - `gloss_clear` fails when a valid program has no `.gloss`. Moving one aside makes it fail.
- **`.gloss` blessed** for the 17 valid programs after reading all 176 lines. Every reading round-trips, for example `@/rithm@tik` and `faktori/@l`. Every primitive node carries its short name, and port names such as `15-fanout-cross`'s `𐑚` carry only their reading. **Dropped glosses across the corpus: 0.**
- **Gate:**
  - 309 tests;
  - clippy clean on host and wasm;
  - the playground build (548,447-byte wasm, up from 535,273) and 45 Node checks green, the 8 new ones covering toggle and peek leaving the text unchanged, hit-testing at each pitch, and plain messages with the layer off;
  - every `.svg` byte-identical without re-blessing, and `render --plain` byte-identical to `38862bf` on all 37 corpus programs.
- **By hand:** `01-hello` and the first definition of `11-even-odd`, glossed and plain, light and dark, rasterized with `resvg`. Strokes run unbroken through every strip. The user judged the layer to read as annotation, not clutter, so the strip (half a cell) and the gloss scale (half a letter) stay as they are.
- **The LSP piece** went to K, the first agent done, as its own crate assignment.

LSP gate (done). K's `17ec32c` merged without conflicts, touching only `shawline-lsp` and `editors/vscode`.
- **Hover:** every Shavian word gets a `Reading:` line, read off the grid, so port names, words in `«»` and comment words count, as do unknown names and `𐑯𐑦𐑤`, which had no hover before. A primitive's line adds its short name (``Reading: `p` · add``). Call words and titles keep their description above it.
- **Diagnostics:** published messages go through `annotate`.
- **`shawline.gloss`:**
  - a boolean, default true, declared in the extension's `package.json` and sent as `initializationOptions`;
  - a change is pushed as `workspace/didChangeConfiguration`, and the server then republishes every open document's diagnostics;
  - with it off, hover is exactly as before P9 and messages are plain.
  
  There are no inlay hints and no CodeLens.
- **Gate:**
  - 312 tests, the three new ones covering hover on every kind of word, the setting off from the start, and the setting changed while running;
  - clippy clean on host and wasm;
  - the extension's `tsc` build green;
  - the playground build (548,447-byte wasm, unchanged) and its 45 Node checks green.
- **P9 closed.**

### Review after P9: UX and the backend behind it

Five read-only audits (interaction mechanics, product legibility, conceptual integrity, information hiding, error handling) looked at Studio, the CLI and the language server, and at how `shawline-edit`, `shawline-doc` and the wasm layer shape them. The lead traced each finding used here in the code and reproduced the fixed ones in the browser.

**Landed** (`playground/` and `shawline-wasm`):
- `boxes()` names switches, so pressing a switch moves the switch, not its definition;
- a click on blank sheet only deselects, and focus stays on the drawing. Before, it moved focus into the text, where Delete then edited the source;
- dropping a dragged arrowhead on blank sheet says the branch was removed, and that Undo puts it back;
- a sheet whose drawing never finished is set aside on the next load, which opens the original and offers the draft back or as a download. Before, a sheet that froze the page froze every reload;
- uncaught errors and wasm panics show in the status line, with the panic's message (`panic_message`);
- a leading byte-order mark no longer shifts row 0's columns, and a paste of some 100,000 lines no longer overflows `Math.max`'s arguments.
- **Gate:** the playground's 47 Node checks, clippy on host and wasm, and each fix by hand in the browser.

**Folded into P10:** refusal remedies, edits on untidy text, box kinds, compound gestures as `Edit` variants, wires in `Edited.map`, whole previews, geometry and positions, one severity and one description, Make room's offer, the scrub's preview and badges, the keyboard model's Tab, Enter and key repeat, and the repair `Followup`.

**Found, not fixed:**
- the CLI prints `run` errors zero-based (SPEC §9) and `check` one-based;
- the language server has no panic containment or logging, and ignores `$/cancelRequest`;
- touch: no `touch-action`, and the palette opens only by double-click;
- the drawing has no role, name or text outline for screen readers;
- a drag doesn't scroll the pane at its edges;
- no surface named a reader. The reader is now in Decisions, and batch 6 carries the consequences: why Shavian, one word per concept (the place a wire starts was a tee, a source, a notch and an output tee), and the P10 label terms;
- readings of words other than primitives are written in typing notation (`·𐑛𐑳𐑚𐑩𐑤` reads `=dub@l`), which the reader has to learn before it helps. Planned as its own step: Readings as respellings, below.

### Readings as respellings (after the review after P9, before onboarding) ✅

**Goal.** A reading says how a word sounds, in letters an English reader already knows. The keys that type a word stay exact and are taught where typing happens. `·𐑛𐑳𐑚𐑩𐑤` reads `dubəl` and is typed `=dub@l`.

**What exists today.** `shawline_word::reading` returns the keys, and every surface shows them as the reading: the gloss strip, `.gloss`, editor hover, diagnostics through `annotate`, the Studio palette and the drawing's hover title. The keys already follow English pronunciation respellings (SPEC §13), so most readings need no change. Three symbols exist only for the typist: `@` for the schwa, `=` for the namer dot, and `/` to keep two keys apart. 43 of the corpus's 176 `.gloss` lines contain one.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Scope of the respelling | A reading is the keys with three changes: 𐑩 reads `ə` (so 𐑼 reads `ər` and 𐑾 reads `iə`), the namer dot reads nothing, and a `-` replaces `/` | One table to learn, not two. The other 45 keys already read as English respellings (`ie` as in pie, `ew` as in few, `dh` and `uu` as in dictionary respellings). |
| Not attempted | Syllable breaks, stress marks, and context-dependent spellings (`eye` alone but `y` after a consonant) | Shavian marks neither syllables nor stress, so any choice would be a guess. Context rules break the one-letter, one-spelling correspondence a learner relies on. |
| Where a `-` goes | Between two letters whose respellings would otherwise read as a third letter's, found by the same longest-match test `reading` uses for `/` today, against the respelling table: `𐑑𐑣` reads `t-h`, `𐑨𐑘` reads `a-y`, `𐑩𐑮` reads `ə-r`. A word starting with 𐑝 needs none | A reading must still name one word: reading the respelling back by longest match gives the word, without its namer dot. The leading `/v` exists only for the transliterator's `▼` fallback. |
| The namer dot | Not read. `·𐑥𐑱𐑯` and `𐑥𐑱𐑯` both read `mayn` | The dot marks a definition's name in the drawing, where it is already visible. It has no sound. |
| Contract | `reading(word)` returns the respelling. A new `keys(word)` returns what `reading` returns today, with the same exactness (`transliterate(&keys(w)) == w`). `annotate` uses `reading`. `shawline_render::Gloss` gains `keys: String` beside `reading`. Its `Display`, the `.gloss` line, keeps its format and prints the respelling | The name follows the meaning: a reading is how a word is read, and keys are what types it. The `.gloss` format doesn't change, so only values are re-blessed. |
| Gloss glyphs | `ə` and `-` join `GLOSS_CHARS`. `ə` is `e` turned 180° (`ROTATE`), as the gloss letters derive turned and mirrored forms. `@`, `=` and `/` leave it, since no reading draws them | The strip draws only readings and primitive names. |
| Where keys are taught | Wherever a word is typed or looked up by typing. Editor hover: `Reading: dubəl · Type: =dub@l`, with the primitive's name after, as today. The drawing's hover title: `𐑛𐑳𐑚𐑩𐑤 reads dubəl, typed dub@l`. The Studio palette shows each entry's reading, and search matches the word, its reading, its keys or its meaning. The key panel in Studio's footer lists each letter with its keys and its SPEC §13 example word (`𐑐 p peep`). P10's inspector shows the keys of the selected text beside its field. The tour (batch 6) teaches the keys at the step where the user first types a word. Diagnostics and the gloss strip carry the reading only | Learning to read and learning to type are different moments. The strip and messages are read; the hover, the palette, the key panel and the inspector are where a user is about to type. |

**Work** (the lead alone; it is one contract change across six crates, too small to split):
- **`shawline-word`:** `reading` and `keys` as above. The unit tests keep `keys`' exactness checks, including every word of up to three letters, and add the same checks for `reading` against the respelling table: every word of up to three letters reads back to itself (namer dots aside), and every `-` is needed.
- **`shawline-glyph`:** `ə` and `-` in `GLOSS_CHARS`. The specimen shows them.
- **`shawline-render`:** `Gloss.keys`. The strip fits the respelling.
- **`shawline-lsp`:** the hover line above. **`shawline-cli`:** nothing, since `annotate` changes underneath it.
- **`shawline-wasm` and `playground/`:** `keys` exported and on each gloss, then the hover title, palette search and key panel. The palette shows the reading as before.
- **SPEC §13:** the Reading paragraph says what a reading is and what keys are, and the table gains a Reads column filled only for 𐑩, 𐑼, 𐑾 and the namer dot.

**Gate:**
- the workspace tests pass, and clippy is clean on host and wasm;
- **re-bless `gloss`** after a script checks the diff: each changed line's reading equals its old reading with `@` turned into `ə`, `=` and a leading `/` dropped, and every other `/` turned into `-`. The respelling table merges letters exactly where the key table does, so no separator appears or disappears. A `shown` flag may only go from hidden to shown, since no respelling is longer than its keys;
- `gloss_clear` passes, so no newly shown gloss collides;
- the playground's Node checks pass, updated for the new readings and with new checks for keys on each gloss and palette search by keys;
- **by hand:** `03-double` and `11-even-odd` in Studio at both row pitches, the `ə` glyph beside `e` in the specimen, and a VS Code hover on `·𐑛𐑳𐑚𐑩𐑤`.

**Landed.**
- The `gloss` re-bless changed 43 readings, each exactly by the rewrite, and no `shown` flag.
- The workspace tests pass, including the exhaustive three-letter check for both readings and keys.
- A new test ties both SPEC §13 tables, and each letter's name, to the code. SPEC said such a test existed, but none did.
- Clippy is clean on host and wasm, and the playground's 47 Node checks pass.
- Checked by hand in Studio:
  - `03-double` and `11-even-odd` with Readings on and off;
  - the hover titles, for example `𐑰𐑝𐑩𐑯 reads eevən, typed eev@n`;
  - palette search, which finds `𐑛𐑳𐑚𐑩𐑤` by `dub@` or `dubə`;
  - the key panel;
  - `ə` drawn large beside `e`.
- The VS Code hover is covered by the language server's tests, not checked in the editor.
- Two departures from the plan:
  - SPEC lists the four changed letters in a table of their own, not in a mostly empty column of the key table;
  - the key panel needed each letter's name in code, so `shawline_word::letter_name` exists, and wasm's `table()` returns `[keys, letter, name]`.

### P10: Studio Phase 2, forgiving ✅

**Goal.** Studio forgives. When there's no room, the editor can make room. Every corpus program can be built from an empty sheet with the mouse or the keyboard alone. Every diagnostic with a known fix offers that fix in one click.
- This makes P7's gate honest: constants and switches are still typed today.
- It meets the Studio doc's Phase 2 gate: "every fix one click".
- Review batches 4 and 5 are folded in. Batch 6 runs on its own first.

**What exists today** (`4cb7e36`):
- **Edits:** `move_box`, `connect`, `remove_wire`, `disconnect`, `place_node` and `remove_node`. Each takes a `Doc` and returns either the `Doc` it checked or a `Refusal` with a kind. The corpus's `Step` (`shawline-corpus/src/studio.rs`) is the only list of edits as data.
- **No room is a dead end.** All 36 refusals in the `.studio` dumps are moves refused as `blocked`.
  - `RefusalKind::Blocked`'s doc comment says that inserting rows or columns may help, but nothing can insert them.
  - `structure.rs` already describes insertion: a relabelling through `Mapping::by_place` that keeps `Routing::Kept`.
- **Two kinds of wire are refused as unsupported:** a switch's merged outputs ("can't be wired by mouse yet"), and any wire touching an inline node.
- **Constants and switches are typed.** A drag can start from an unwired arrowhead, but releasing it on blank canvas is refused ("Drop on a source or a wire"). Switches appear in 7 of the 17 valid programs and inline nodes in two (`05-inline` and `13-fanout`), so P7's mouse-only gate covered only wires and node boxes.
- **Keyboard and view:**
  - the drawing handles only undo, Delete and Escape;
  - the palette filters by meaning, letter or reading, Enter takes the first match, and arrow keys do nothing;
  - there's no zoom, no pan and no inspector.
- **Selection:** `app.js` ties the selection to the text it was made on, so any edit drops it.
- **Repair:** `Doc::fixed()` (P5's `fmt --fix`) exists, but wasm doesn't export it and the language server has no code actions. Hover text is built inside `shawline-lsp/src/analysis.rs`, so Studio can't show it.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Scope | PLAN's six, in three waves: rows and columns, constants, switch outputs and inline nodes, drawing switches and definitions, extracting a definition, and scrubbing. Ghost repairs are added | Chosen by the user. Definitions and inline nodes join the list because building every corpus program from empty needs them. |
| Step-through runs | Phase 3 | Chosen by the user. Nothing in Phase 2 needs them, and they are a VM trace feature with their own UI. |
| Order with the review batches | Batch 4's keyboard and selection model opens wave 1. Batch 5's repairs close wave 3. Batch 6 runs first in its own session | Chosen by the user. Extraction needs multiple selection, and Studio principle 8 asks for a keyboard path for every new gesture, so the model comes first. Batch 6 edits `playground/tour.js`, which W1 also edits. |
| No room | A refusal whose remedy is `MakeRoom` offers **Make room**. The page computes `make_room` when the refusal arrives, and shows the button by the refused cell only if it succeeds, with the shifted layout drawn as a ghost. One click applies it as one undo step. Inserting and deleting a row or column are also explicit commands | Chosen by the user. Nothing grows unless the user asks (Studio principle 6), and the retry is checked like any other edit. Offering only what will succeed, where the drop failed, keeps the button from being a second refusal (review after P9). |
| Where rows and columns go | A row is inserted or deleted only between a top-level box's top and bottom borders. A column is inserted or deleted only across the rows of the top-level box that holds it, so other definitions stay where they are | SPEC §11 rule 7 allows exactly one blank line between top-level items, so a row between them can't be canonical. Definitions are stacked in the corpus, never side by side, and `place_definition` keeps it so. |
| How a cut stretches | The inserted cell continues any stroke that joins across the cut (`─`, `┄` or `│`), and is blank elsewhere. A cut never splits text. Where it would fall in the gap between a text and the stroke it meets, it moves to the stroke's side of the gap. Deleting is the exact inverse, refused where a cell is neither blank nor a plain stretch of stroke | Strokes stretch like a spreadsheet's borders (Studio doc). Spacing stays canonical, so the result needs no tidying. |
| How room is found | `make_room(doc, &Edit)` tries candidates in a fixed order: first growing the parent by exactly what a move overshoots, then 1 to 3 rows or columns at the refusal's cell. It makes at most 12 attempts, each a checked compound edit, and the first that succeeds wins. It re-addresses the `Edit`'s cells through each insertion's `Mapping`. `Roomed { edited, inserted }` publishes only the outcome, `inserted` as `{ axis, index, count }`; the order and the budget stay private, and neither appears in a reason or a `.studio` line | It is deterministic and bounded, like the router's budget. The list lets the UI show what was added. A published search order would be frozen by the blessed dumps. |
| Edits as data | `shawline_edit::Edit` has one variant per edit, and `apply(doc, &Edit)`. Its `Display` is the `.studio` step syntax. It replaces the corpus's `Step`. Compound gestures are variants too, applied in Rust: `Rewire` (a branch off one source and onto another), `PlaceConnected` (today's wasm `place_and_connect`, with the palette's corner offset, row snap and retries that `app.js` does now) and `MakeRoom`. The page sends one `Edit` per gesture | Make room and repairs both need an edit they can hold and replay. One enum names edits the same way in the dumps, the gates and the UI. Today gestures are composed in wasm, in JS and (planned) in `make_room`, each with its own atomicity and refusal priority (review after P9). |
| Selection across edits | Every edit returns `Edited { doc, map, tidied }`. `map` is P8's `Mapping` from the old diagram's boxes, texts and wires to the new one's. Wasm exposes it as queries (`map_box`, `map_text`, `map_wire`, `map_cell`), never as the table. `Placed` gains `map` too. A query `branch(doc, sink) -> Vec<Pos>` gives the cells `disconnect` would clear | The check already builds this mapping, and `Structure` keys wires by their terms. The page maps its selection through it instead of re-deriving geometry in JS, the duplicated editing logic the Studio doc rejected. Without wires, branch selection would stay the text diff in `selectBranch`. |
| Text edits | `set_text(doc, at, content)`, `place_text(doc, at, content)` and `remove_text(doc, at)`. A constant grows or shrinks at its left end, so its wire stays put. A name, title, guard or comment grows or shrinks at its right end. A text keeps its role: a constant stays a literal, a name a word, and a title a `·`-word | One edit covers constants, scrubbing, renaming ports and titles, guards, and comments. Growing away from the wire leaves the wire untouched. |
| Placing text | `place_text` refuses a text that would meet a stroke across spaces, so a new constant is stray (`Y012`) until a `connect` wires it. `remove_text` removes a stray text or a comment, or a constant together with its wire, as `remove_node` does for a node. It refuses names, titles and guards | Wiring stays one edit, `connect`, whatever the source is. |
| Constants by mouse | Release a drag from an unwired arrowhead on blank canvas and a palette of sources opens. It lists Number, Text and `𐑯𐑦𐑤` first, then callees with an output. The pick is placed and wired as one edit. The palette opened on blank canvas without a drag also offers those three | This is Unreal Blueprints' convention in both directions: Phase 1 drags from sources, this drags from sinks. |
| Scrubbing | Click a number constant to select it, then drag its digits sideways. A selected constant shows a sideways-arrow cursor and a scrub outline, so the mode is visible. Each 8 px is one step, Shift makes a step 10, and the value stays between 0 and the largest Int. The inspector's number field scrubs the same way. Each step edits a preview revision held like a branch drag's `drag.view`, and the textarea is written once, on release, as one undo step. The trace follows the latest preview immediately, without the 250 ms debounce, and badges keep their last values, dimmed, until the new ones arrive. If a step is refused for lack of room for another digit, the value stops at the last one that fit. Selection survives the commit through `map` | Chosen by the user. An unselected constant still starts a wire, so the two drags never clash. Today every edit bumps the revision and hides all badges until a trace lands, so a scrub would never show them (review after P9). |
| Keyboard | A cell cursor, `[` and `]` to select, arrow keys to nudge, Enter to edit, `W` to wire, `/` for the palette, and a `?` overlay listing every key (details below). Tab leaves the drawing. Clicking a source and then a sink also connects with the mouse | Studio principle 8 and review item 21, with the Studio doc's "arrow keys nudge the selection". Tab kept for the page, so the drawing is no keyboard trap (WCAG 2.1.2); Enter and `W` split, since a constant is both text and a source. |
| Palette | A combobox: arrow keys move through the list, Enter picks the highlighted entry, and search matches meaning, letters or reading (P9) | Review item 22. |
| Zoom and pan | Ctrl or Cmd with the scroll wheel, or a pinch, zooms about the pointer, from 50% to 400%. A Fit command fits the sheet. The default zoom never shrinks a cell below 16 px, so wide sheets scroll | Review item 23. Hit-testing is still a division, now by zoom times pitch (P9's `layer.js`). |
| Inspector | A panel describing the selection in the same words as editor hover. It has a field for the selection's text (constant, name, title or guard), and each field commits one `set_text` | Review item 24. Hover and Studio share one description, `shawline_edit::describe`, moved there from `shawline-lsp`. |
| Inline nodes | `place_inline` splices a 1→1 call into a straight stretch of wire, and removing the node joins the wire up again (details below) | An inline node exists only on a wire, so it is placed onto one. |
| Switch outputs | A switch's merged output is a source, named by its first arm's right through-port at that ordinal. Connecting from it routes each arm's port at that ordinal into one merge, and from there to the sink. The merge goes when its last sink does | One cell names the whole merged output, as P7 names every other source. |
| Drawing boxes | One edit per Box-tool gesture: an empty box first, then ports and arms added at border cells (details below) | The build gate can then replay any corpus program's geometry exactly, and `C002`'s repair is `set_ports`. |
| Extracting a definition | `extract` moves a pick into a new definition below the sheet and leaves a call node in its place (details below) | It is the only automatic layout in Studio (Studio doc). It lays out nothing the author drew, since the pick keeps its own composition. |
| Inline, the inverse | Not in Phase 2 | Chosen by the user. It would have to lay a whole body out inside the caller, where there is rarely room, so it waits for Tidy and `--relayout`. |
| Repairs | `repairs(doc) -> Vec<Repair { at, code, label, edit, then }>`, where `edit` is an `Option<Edit>` and `then` a `Followup`: `None`, `NameField(at)` or `DrawWire(at)`. A repair with a follow-up is labelled "Fix…", since it isn't one click. Each diagnostic row has a Fix button; hovering or focusing it, after 150 ms, draws the repaired drawing as a ghost overlay, and pressing it applies. A click on the row still jumps to the cell. The language server offers the repairs that have an `edit` as quick fixes and ignores `then`. The code-to-repair table stays inside `shawline-edit`. The table below is the contract | Studio principle 5 and the Studio doc's Phase 2 gate. One table serves Studio and editors, since the Studio doc already has the language server calling the same crate. `Name` and `Wire` as edit actions would publish UI gestures in a core type that the language server can't apply. |
| Richer messages | Review item 26: which input is wrong, expected against actual counts, and a cycle's path. Wording only, in wave 3 | The corpus checks codes and positions, so no expectation changes. |
| Refusal remedies | `Refusal` gains `remedy: Option<Remedy>`, where `Remedy` is `MakeRoom` or `Format`. `Blocked` splits by remedy: `NoRoom` (inserting room helps) against `Edge` and `Spacing` (it can't). The page acts on `remedy`, never on a kind's name or a reason's words. Every reason names only gestures that exist, and the reasons that state an internal rule ("it would change the sheet's diagnostics", "formatting would undo this move") say what to try instead | Today `kind` reaches the page and is never read, and reasons offer "make room" before it exists. Keeping the inference in Rust keeps one mind on what helps (review after P9). |
| Edits on untidy text | An edit on text that isn't canonical still succeeds, on the canonical sheet. `Edited.tidied` says so, and the page applies the formatted text first as its own undo step, with the status "Formatted the sheet to edit it", then the edit. `move_box`'s doc comment says "nothing else moves" holds on a canonical sheet | P7's jitter gates require editing untidy text. Today the first gesture on an ASCII or sketched sheet rewrites every character in one undo step, unannounced (review after P9). |
| Box kinds | `shawline_edit::BoxKind` (`Definition`, `Switch`, `Node`) becomes public with `box_kind(doc, corner)`. Wasm's `boxes()` reports it and classifies nothing itself | Wasm copied `Model::kind` and left switches out until the review after P9, so pressing a switch dragged its definition. |
| Previews | `preview` returns `Preview { path, joins_wire }` with the whole polyline `connect` would draw, ends included. A drag anchored on an unwired sink is a separate variant, not a second meaning of the same call | `app.js` stitches the sink and the source tail back on today, using what it knows about fan-out tees. |
| Geometry and positions | `shawline-render` exports a `Geometry` per drawing: `cell_at(x, y)`, `cell_rect(rect)`, `cell_centre(at)` and `size`, at a given zoom. `row_pitch` and `CELL_W` leave JS. The offset-to-cell conversion in `shawline-lsp/src/position.rs` moves into `shawline-doc`, with the encoding as a parameter; wasm exposes `cell_of_offset` and `offset_of_cell` in UTF-16, and the page's `offsetOf` and `posOf` go | Zoom divides by zoom times pitch, so geometry must have one owner. The language server converts positions correctly (BOM, surrogates); the page had its own copy, which miscounted a leading BOM until the review after P9. |
| One severity, one description | `Diagnostic::severity() -> Severity` (`Error`, `Warning`, `Lint`) in `shawline-grid` is used by the CLI, the language server (`Lint` as `Hint`), wasm and the page. `describe` also gives the palette's gloss and the drawing's hover title | Severity is read from a code's first letter in five places that disagree, and one word has three descriptions today. |
| Not in Phase 2 | Step-through runs (Phase 3), Inline, free typing on the canvas (the text pane does it), dragging a wire's segments or bends, the knife, copying as text, and Tidy | Each is outside the chosen scope, and none blocks a gate. |

**Gesture details.**
- **Keyboard:**
  - the drawing keeps a cell cursor while it has focus;
  - `]` and `[` select the next and previous object in row-major order, and Tab and Shift+Tab leave the drawing;
  - arrow keys nudge a selected node (`move_box`) and otherwise move the cursor. A held key moves by its repeats but commits one undo step when released, and a refused nudge shows the refusal by the box, as a drag does;
  - Enter edits a selected text in place. `W` starts a connection from a selected source or sink: `]` and `[` then pick among the glowing ends, and Enter commits;
  - `/` opens the palette at the cursor, and Escape clears the selection, then the cursor;
  - every other gesture has a key, listed in a `?` overlay;
  - a live region reads out the description of the selection.
- **Inline nodes:**
  - `place_inline(doc, at, word)` splices a 1→1 call into the straight stretch of wire through `at`;
  - `remove_node` on its word splices it out and joins the wire up again;
  - its output is a source named by its word's first cell, and its input arrowhead is a sink that always has its wire;
  - double-clicking a straight stretch of wire opens the palette of 1→1 callees.
- **Drawing boxes:**
  - `place_definition(doc, rect, name)` and `place_switch(doc, rect, guard)` draw an empty box. A definition must share no rows with another top-level item;
  - `add_port(doc, at, name)` adds a port at a border cell: a definition's named input or output, a node's port, or a switch's selector or through-port;
  - `add_arm(doc, at, guard)` draws a divider;
  - `set_ports(doc, corner, inputs, outputs)` resizes a node and keeps its wires by port index. Renaming a node resizes it the same way;
  - `remove_port`, `remove_arm` and `remove_box` undo these.
- **Extracting a definition,** `extract(doc, picks, name)`:
  - the pick is node boxes, inline nodes and constants, all in one scope. A switch can only be picked whole;
  - the pick moves into a new definition, placed one blank line below the sheet, and keeps its relative placement;
  - each wire into the pick becomes an input, one per source. Each wire out of it becomes an output, one per source inside. Both are ordered row-major by their first cell;
  - a port takes the name of the definition input it comes from, and otherwise 𐑨, 𐑚, 𐑒, … in order;
  - a call node takes the pick's top-left corner, and its wires are re-routed the way a move re-routes them.

**Repairs** (wave 3's contract; any code not listed has no known fix in Phase 2 and gets a richer message instead):

| Code | Repair | Edit or follow-up |
|---|---|---|
| `S012` | Move the slipped cell home | `Edit::Fix` (`Doc::fixed`) |
| `Y003` | Connect to the nearest free sink in scope, or remove the wire, with the constant that feeds it if one does; the label says which | `Connect`, `RemoveWire` or `RemoveText` |
| `Y004` | Remove the dangling wire, with the constant that feeds it if one does | `RemoveWire` or `RemoveText` |
| `Y009`, `Y013`, `C004` | Name it (the inspector field opens) | `NameField` |
| `Y012` | Wire a literal when an unwired arrowhead in its scope can take it; otherwise remove the stray text | `DrawWire`, or `RemoveText` |
| `Y019` | Wire it: a connection starts from the arrowhead | `DrawWire` |
| `Y001` | Add the namer dot | `SetText` |
| `Y014`, `Y015`, `Y018` | Square or round its corners | `Restyle` |
| `C001` | "Did you mean …?" with the known name nearest by edit distance, offered only at distance 1 and only when that name is unique. Shavian words are 2 to 4 letters, so distance 2 matches nearly anything | `SetText` |
| `C002` | Match the callee's ports; "Fix…" when it adds an input, which is then wired | `SetPorts`, then `DrawWire` when it adds an arrowhead |
| `C005` | Add `·𐑥𐑱𐑯` below the sheet | `PlaceDefinition` |
| `C006` | Remove main's inputs | `RemovePort` |
| `W001` | Fix…: add a default arm with its through-ports, then wire its value | `AddDefaultArm`, then `DrawWire` |
| `W002` | Remove the unused input | `RemovePort` |

**Oracle first** (lead, before wave 1):
- **`Edit` and `apply`** move into `shawline-edit`'s contract, and the corpus's `Step` is removed. Every `.studio` file must stay byte-identical without re-blessing.
- **`Edited { doc, map }`,** with adapters building the maps by place: unchanged places for wiring edits, and the shifted box for a move. `studio_sequences` checks that every successful step's map sends each kept box and text where the step says.
- **New `.studio` sections.** The stubs refuse as `unsupported`, so the first bless records that. Each gate re-blesses after reading the diff.
  - `room`: each blocked move, retried with `make_room`;
  - `insert`: for each definition, a row before its bottom border, a column at its right border, and a row and a column through its middle, each one deleted again;
  - `retext`: each number constant gets +1, then ×10, then is set back.
- **Gate `studio_room`:**
  - inserting and then deleting, or retexting and then setting back, returns the original text exactly;
  - every success is canonical, keeps the codes and the output, and matches the original structure relabelled by the shift at `Routing::Kept` (for retext, with that one text's content changed);
  - a `make_room` success leaves the moved box where the move asked, relative to its parent.
- **Gate `studio_build`, with a `build` section in `.studio`.** Each valid program is rebuilt from an empty sheet, in this order:
  - top-level comments;
  - each definition: `place_definition` at its rectangle, then `add_port` for each port;
  - inside each definition, boxes in row-major order: `place_node` at a node's corner, or `place_switch` at a switch's rectangle followed by `add_port` for its selector and through-ports and `add_arm` for each divider;
  - constants and comments inside boxes, with `place_text`;
  - every connection, sinks in row-major order;
  - inline nodes last. Each inline node's wire is first connected straight through, then the node is placed on it.
  
  Every intermediate state must be canonical. It may gain only codes from an allowance list, measured on the first run as `WHILE_UNWIRED` was. The final sheet must have the original's codes, output and wiring. The gate stays red until wave 2.

**Oracle first landed** ✅:
- **Decisions made while landing it:**
  - `Insertion { axis, at, count }` names a cell, not just an index, because a column insertion spans only the rows of the top-level box that holds it. `Roomed.inserted` lists `Insertion`s.
  - The new edits return `Edited`. The six P7 edits still return `Doc` (wasm calls them), and `apply` wraps them through the adapters in `shawline-edit/src/mapped.rs`. Wave 1's contract switches them to `Edited`.
  - `Edited.map` starts from the input's canonical revision, which every edit draws on. With `tidied` (wave 1), the page applies the formatted text first, so its selection is in those indices already.
  - Phases in `build` run sheet-wide, each in row-major order: comments, then definitions with their ports, then boxes, then texts, then connections, then inline nodes. A switch's merged output is connected from its first arm's right through-port. An inline chain is connected from its first source to its final sinks, and its nodes are placed afterwards.
- **Gate:**
  - every earlier `.studio` line is byte-identical, and the bless only appended the `room`, `insert`, `retext` and `build` sections (282 lines over 17 files);
  - `studio_sequences` now checks every success's map, including that a removed node loses exactly its box and word. The check fails if the move adapter is replaced by the unchanged-places one;
  - `studio_room` runs 199 sequences, every one refused `unsupported` for now;
  - `studio_build` is `#[ignore]`d until wave 2, and with `--ignored` it fails at each program's first step.

**Wave 1: room, text and the keyboard model.**
- **Contracts (lead):**
  - `Edit` and `Edited`, as above;
  - stubs for `insert`, `delete`, `make_room` (returning `Roomed { edited, inserted }`), `set_text`, `place_text` and `remove_text`;
  - `describe`, moved verbatim from `shawline-lsp`'s hover. The language server calls it, and its hover output stays byte-identical;
  - `preview` returns `Preview`, with a variant for a drag anchored on an unwired sink;
  - `Remedy` and the split of `Blocked`; `Edited.tidied`; `BoxKind` and `box_kind`; `branch`; the `Rewire` and `PlaceConnected` variants;
  - `Diagnostic::severity()` in `shawline-grid`; the position conversion moved into `shawline-doc`; `Geometry` in `shawline-render`.
- **E1** owns `shawline-edit`: the six new edits, exact maps for every edit (wires included), previews from a sink, `branch`, `Rewire`, `PlaceConnected`, and refusal reasons rewritten to name a next step.
- **W1** owns `shawline-wasm` and `playground/`.
  - It builds these first, against today's edits: the keyboard model, selection carried through maps, the palette combobox, zoom, pan and Fit through `Geometry`, the inspector, the `?` overlay, and a live verdict on box drags (a trial `move_box` per cell change, the ghost tinted and the reason in the status line while it would be refused). It deletes the page's own copies: `offsetOf` and `posOf`, the branch text diff, the preview stitching, the palette's retry, and severity by first letter.
  - It builds these last: Make room, constants by mouse, scrubbing, and the insert and delete commands. They get a short second round once E1 merges, as W's badges did after T in P7.
- **Gate:**
  - the workspace tests pass;
  - `.studio` is re-blessed after reading the diff. Only the `room`, `insert` and `retext` lines may change, from `refused unsupported` to their outcomes;
  - `studio_room` passes;
  - clippy is clean on host and wasm;
  - the playground build and its Node checks pass, with new checks for:
    - a keyboard-only rewire of `03-double`;
    - a palette pick made with the arrow keys;
    - hit-testing at three zooms and both pitches;
    - a scrub committing one undo step;
    - a selection surviving a move, an insertion and a retext;
    - a branch selection surviving a move;
    - a first edit on `03-double-ascii` leaving two undo steps, the format and the edit;
    - Tab leaving the drawing from any selection;
  - **by hand:** Make room on a blocked move in the browser, and scrubbing `03-double`'s `21` with the badges following;
  - **timing:** the p95 of a scrub step (edit and refresh) on `11-even-odd` is recorded here. Over 16 ms, scrubbing moves to a worker.

**Wave 1 contracts landed** ✅. E1 and W1 can start.
- **Decisions made while landing them:**
  - `RefusalKind::Blocked` carries a `Blockage` (`NoRoom`, `Edge`, `Spacing`), and all three are named `blocked` in dumps, so the split changes no `.studio` line. Every existing refusal is `NoRoom` until E1 classifies it. `Refusal::new` sets `remedy` from the kind (`MakeRoom` for `NoRoom`), and an edit may set it otherwise.
  - The six P7 edits return `Edited`, and `Placed` carries `map` and `tidied`. Their maps come from the adapters in `mapped.rs`, which E1 replaces with exact maps.
  - `Mapping` gains `wires`. `by_place` maps a wire to the one with the same cells, and `map_wires` takes a cell shift. A re-routed wire maps to `None` until E1's maps are exact. Structure ignores wires.
  - `preview(doc, Anchor, to) -> Option<Preview>`. `Anchor::Source` returns today's path (ends not yet included, `joins_wire` always false), and `Anchor::Sink` returns `None`. E1 fills in both.
  - `Edit::Rewire { from, to }` and `Edit::PlaceConnected { at, word, inputs, outputs, from }`, where `at` is the cell the wire was dropped on and the edit chooses the corner. Both are stubs refusing as `unsupported`.
  - `branch` reads the cells `disconnect` would clear off its result. That is exact on canonical text, and E1 may replace it.
  - `describe(doc, at, gloss) -> Option<Description { at, width, text }>`, where `text` is Markdown. The language server's hover over every cell of every corpus program, with and without gloss, is byte-identical to before (4,833 hovers). Semantic tokens keep their own primitive test.
  - `shawline_doc::position` holds the conversions in units of an `Encoding` (`Utf32`, `Utf16`), plus `offset_of_cell` and `cell_of_offset` over the whole text for the page. The language server wraps them in `lsp_types`.
  - `Diagnostic::severity()` returns `Severity::{Error, Warning, Lint}`. The language server now sends lints as hints.
  - `Geometry::new(grid, gloss, scale)` takes `scale` in shown units per glyph unit, with the zoom multiplied in. Its points are measured from the drawing's top-left corner, margin included. It has `size`, `cell_at`, `cell_rect(rect, under, over) -> Area` and `cell_centre`.
- **Gate:** the workspace tests pass with no `.studio` change, clippy is clean on host and wasm, and the playground build and its Node checks pass.

**Wave 1 gate** ✅. E1 and W1 both merged by fast-forward, with one second round each for `Feed`.
- **Contract added at the gate:** `Edit::Feed { to, source: NewSource }` and `feed`, which places a constant or node and wires it into an unwired arrowhead as one edit. W1 had chained `place_text` and `connect`, but `place_text` rightly refuses a constant in front of an arrowhead. A constant goes on the arrowhead's row as `21 ───▶`, trying wire lengths 3, 2, 1, 4, 5 and 6.
- **Gate fixes:**
  - `studio_room` compares an ASCII twin's round trips with its canonical text, since edits return canonical text.
  - Two W1 checks had wrong expectations. A preview starts at the source's own cell (an input's name, not its arrowhead). After an insertion the cursor follows the selected box, so the check moves it back before deleting the row.
  - A held nudge refused at its last step now offers that step again on release, so Make room appears after a keyboard nudge as it does after a drag. A new Node check covers it.
- **`.studio`:** re-blessed after reading the diff. Only `room`, `insert`, `retext` and `build` lines changed:
  - 112 inserts and 112 deletes ok, every delete restoring the original;
  - 153 retexts ok;
  - 11 of 36 `make_room` ok, the rest still `blocked`;
  - in `build`, the first `place_text` is now ok in 16 files, with `place_definition` refused `unsupported` after it. That is expected until wave 2.
- **Decisions recorded from the agents:**
  - `Edge` also covers a parent's top or left side, a divider above, and landing on something above or to the left, because inserting room there can't help.
  - `make_room` also tries "just past the box" for moves down or right.
  - `place_text` outside a definition on untidy text refuses with `Format`.
  - W1 added keys: `R` and `C` insert a row or column, and with Shift delete one; `+`, `−` and `0` zoom; Space-drag pans.
- **Checks:**
  - the workspace tests pass, clippy is clean on host and wasm, and all 68 Node checks pass with none skipped;
  - `studio_room` passes, with 388 successful steps over 199 sequences.
- **By hand, in the browser:**
  - Make room after dragging `03-double`'s 𐑐 node past its definition: the button sits by the refused cell, and one click widened the definition by two columns and kept the node selected;
  - scrubbing `03-double`'s `21` to `29`: the values followed in both definitions (58), and one undo brought back `21`;
  - no console errors.
- **Timing:** the p95 of a scrub step on `11-even-odd` (edit, trace and render) is 6.4 ms in Node over 200 steps, with a maximum of 26.8 ms. That is under 16 ms, so scrubbing stays on the main thread.
- **Found, not fixed:**
  - the refusal tip covers the Make room button until it fades (2.8 s);
  - after `make_room move 12:18 1 0` on `04-abs`, the re-routed wires hug the moved node (`0 ┐┌───┐┌──▶`). This is the move router's routing, not new in this wave;
  - `place_connected` retries rows, while `feed` retries wire lengths. Both search positions in private, as `make_room` does.

**Wave 2: the whole language by mouse.**
- **Contracts (lead):**
  - `place_definition`, `place_switch`, `add_port`, `remove_port`, `add_arm`, `remove_arm`, `remove_box`, `set_ports` and `place_inline`;
  - `set_text` on node words;
  - the P7 contract's two unsupported kinds of wire are lifted, with the semantics above;
  - `studio_build`'s allowance list.
- **E2** owns `shawline-edit`: those edits, plus merged outputs and the wires around inline nodes.
- **W2** owns `shawline-wasm` and `playground/`:
  - the Box tool: drag a rectangle at top level for a definition, or inside one for a switch;
  - clicking a border adds a port, and its name field opens;
  - the `+ arm` handle on a switch's lower edge;
  - port-count steppers in the inspector;
  - placing an inline node by double-click;
  - renaming a node.
- **Gate:** `studio_build` passes on all 17 valid programs, and its `.studio` lines are blessed after reading. **By hand:** build `04-abs` from an empty sheet with the mouse.

**Wave 2 contracts landed** ✅. E2 and W2 can start.
- **Decisions made while landing them:**
  - `Edit` gains `RemovePort(at)`, `RemoveArm(at)`, `RemoveBox(corner)` and `SetPorts { corner, inputs, outputs }`, written `remove_port`, `remove_arm`, `remove_box` and `set_ports` in `.studio`. All nine wave 2 edits are stubs refusing as `unsupported`, so no dump line changed.
  - The drawing edits are checked by structure, not by codes: the result is canonical, and its structure is the input's with exactly the named parts added or removed. A drawing in progress has unwired arrowheads and stray constants, so its codes must be free to change.
  - `place_definition` keeps `rect`'s size and columns, and goes one blank line below the top-level items that end above `rect.top`. Items below it move down by whole rows. `rect` is kept exactly when it is already canonical, as it is in the build. It is refused as `Blocked(Spacing)` only when `rect.top` lies on another item's rows. Its `name` is given without the namer dot, as `build` passes it.
  - A definition's port needs a name, so `add_port` never makes `Y009`. `add_port` on a node's border is `set_ports` with one more port on that side, as PLAN lists a node's port among `add_port`'s cells.
  - `remove_arm` and `remove_box` take everything inside, so one Delete removes any selected box or arm, as `remove_node` does for a node. A removed definition's calls stay, diagnosed `C001`.
  - A merged output is drawn as a stub east from each arm's port at that ordinal, joined on one vertical run with tees, and one wire on to the sink, as the corpus draws it.
  - An edit that would leave an inline node without its input wire, or without its last output branch, is refused as `Target`, naming the node; `remove_node` on its word splices it out first. PLAN fixes that the input always has its wire, and the output side follows, since an inline node is recognized only between an arrowhead and a continuing wire. Refusing removes nothing the author didn't name. No dump line depends on this, so the by-hand gates may revisit it.
  - `set_text` on a node's word redraws the box at `place_node`'s width for the new word and keeps its ports. A different arity shows as `C002`, whose repair is `set_ports`.
  - `RefusalKind::Unsupported` now covers only a word that isn't Shavian, or an edit whose wave hasn't landed.
- **`WHILE_BUILDING`:** `C005`, `W002`, `Y002`, `Y011`, `Y012`, `Y016` and `Y019`. The edits don't exist yet, so this was measured by painting each program's own cells in build order, step by step, and reading the codes. One `Y003` came from painting a crossing with only one of its wires, and was left out. It is measured again on the real run at the gate.
- **Gate:** the workspace tests pass with no `.studio` change, and clippy is clean on host and wasm. `studio_build` stays ignored until the wave 2 gate.

**Wave 2 gate** ✅. E2 and W2 both merged by fast-forward. W2 had two more rounds: its checks were updated for the lifted wires, and the pane gained blank sheet past the text.
- **Decisions made at the gate:**
  - `build` connects each inline chain before the branches that fan out beside it (E2's proposal). In `13-fanout` the router's tee for 7's other branches left a corner where 𐑖's arrowhead must go. Connected first, the chain's stretch stays straight for its nodes, and the branches tee off it.
  - `make_room` re-addresses a cell that names a place (`add_arm`'s row, where a box or text is drawn) as a place: an insertion at that cell leaves it on the new blank row. Only cells that name a part follow the part. W2 found that otherwise Make room could never succeed for `add_arm`.
  - `place_text` lets a constant wait in front of a node's arrowhead or tee, stray (`Y012`) until a `connect`, because the build places constants before connections. This supersedes the wave 1 gate's remark that it rightly refuses one; `feed` stays one edit.
  - The drawing offers blank sheet past the text: at least the visible pane, plus 8 rows and 16 columns. Without it the mouse couldn't start a box on an empty sheet, whose drawing was one cell.
- **`.studio`:** re-blessed after reading the diff. Every line before `build` is byte-identical in all 17 files. The 17 `place_definition … refused unsupported` lines became 444 `ok` steps, with no refusal.
- **`WHILE_BUILDING`:** confirmed. The real run gains exactly the seven codes the painted measurement found.
- **Checks:** 360 workspace tests, with `studio_build` un-ignored and building all 17 programs. Clippy is clean on host and wasm, and all 90 Node checks pass with none skipped.
- **By hand, in Chrome at 1024×768:** `04-abs` was built from an empty sheet with the mouse. It took Box tool drags for both definitions and the switch, and border clicks for every port. Names were typed into the field each port opens. Then `+ arm`, the double-click palette for each node, and drags from each unwired arrowhead onto blank sheet for the constants, valued in the inspector. Last, a drag for each wire, the merged output included. The result has no diagnostics, prints 7 and 5 as `04-abs.out` does, and is canonical. The merged output is drawn as the corpus draws it (`▶──┐` over `▶──┴────▶ 𐑬`). No console errors.
- **Fixed at the gate** (`playground/`):
  - after a refused commit, the inspector's text field ignored every later Enter. Now a refused value stays to be corrected, and Enter tries it again once it has changed;
  - the drawing's status line is sticky over the pane's lower rows. After the first click of a double-click selected something, it took the second click, so the palette never opened there. It now lets pointer events through;
  - Fit kept the pane's scroll, which hid the sheet's left edge once the pane scrolled onto blank sheet. It now shows the sheet from its top-left corner.
- **Found, not fixed:**
  - blank sheet reaches only 8 rows past the text or the visible pane, and a drag doesn't scroll the pane, so a definition taller than that is drawn zoomed out. Main was drawn at 55%;
  - the router runs a new wire tight against a constant (`│0`), as it hugs a moved node;
  - once after `+ arm` succeeded, the status said "an arm starts at a cell of a switch's left border". It wasn't reproduced.

**Wave 3: extract and repair.**
- **Contracts (lead):**
  - `extract`, returning `Extracted { edited, definition, call }`;
  - `restyle(doc, corner, rounded)`;
  - `repairs`, with `Repair`, `Followup` and the table above;
  - the corpus stage `repair`: one line per offered repair, in the form `ROW:COL CODE EDIT ok DIGEST` or `… refused KIND AT`;
  - new negative cases under `corpus/static/` for the table's codes the corpus lacks: `Y001`, `Y004`, `Y009`, `Y012`, `Y014`, `Y015`, `C004`, `C006`, `W001` and `W002`;
  - an `extract` section in `.studio`, extracting every node box on its own.
- **E3** owns `shawline-edit`: `extract`, `restyle` and `repairs`.
- **W3** owns `shawline-wasm` and `playground/`:
  - multiple selection, by Shift-click and marquee, and Make definition;
  - ghost repairs: a Fix button per diagnostic, previewed on hover or focus, applied on press;
  - the faded drawing labelled "last valid drawing" (review item 27).
- **L** owns `shawline-lsp` and `editors/vscode`: code actions from `repairs`, and review item 27's VS Code part (uppercase keys, and a convert action for pasted phonemic text).
- **I** owns the messages of `shawline-ir` and `shawline-syntax`: review item 26.
- **Gate (Phase 2's gate):**
  - every code in the table offers its repair on its corpus case, in Studio and as an LSP quick fix. Applying the repair clears that diagnostic without adding an error;
  - every single-node extraction in `.studio` keeps the program's codes and output, or is refused with a kind;
  - every earlier gate stays green;
  - **by hand, the lead and then the user:**
    - build `04-abs` from an empty sheet with the mouse;
    - build `03-double` with the keyboard alone;
    - fix one case of each repairable code in one click;
    - extract a definition from `11-even-odd`.

**Wave 3 contracts landed** ✅. E3, W3, L and I can start.
- **Decisions made while landing them:**
  - `W001`'s repair, chosen by the user: "Fix…" adds a default arm with a right through-port at each result ordinal, each joined to its merge, then starts a wire from the arm's first port (`Edit::AddDefaultArm`, then `DrawWire`). A plain `AddArm` can't pass the gate, since a new arm with no results is `Y011`. So a repair may add the codes its follow-up resolves (`Y019` for `DrawWire`), and no other error.
  - `Edit` gains `Extract { picks, name }`, `Restyle { corner, rounded }`, `Fix(at)` and `AddDefaultArm(corner)`, written `extract NAME AT…`, `restyle AT rounded|square`, `fix AT` and `add_default_arm AT`. Each is a stub refusing as `unsupported`, and `repairs` offers nothing yet.
  - `Fix` names the slip its repair is offered for, though it moves every slip home, as `fmt --fix` does.
  - A dangling wire fed by a constant is removed with its constant (`RemoveText`) in `Y003`'s and `Y004`'s repairs. Removing only the wire would leave the constant stray (`Y012`). `97-dangling` is such a case.
  - At most one repair per diagnostic, so each row has one Fix button. `Y012` wires a literal (`DrawWire`) and removes any other stray text. `C006` offers one `RemovePort` at a time.
  - `set_text` at an unnamed port's arrowhead writes its name. That is the commit of `Y009`'s `NameField`.
  - `PORT_NAMES` (𐑨, 𐑚, 𐑒, …: the letters typed by one key each, in the keys' alphabetical order) moves into `shawline-edit`, so `extract` and the Box tool name ports from one list.
  - The `repair` stage writes a line for each offered repair, `ROW:COL CODE EDIT ok DIGEST` or `… refused KIND AT`. A repair that is all follow-up is just `ROW:COL CODE`, and either form ends `then FOLLOWUP ROW:COL` when it has one. `.repair` is kept for the 26 programs with static diagnostics.
  - The `extract` section of `.studio` extracts each node box on its own into a definition named `𐑐𐑸𐑑` ("part"), which no corpus program uses.
  - Eleven cases under `corpus/static/` (`03` to `13`) cover `Y001`, `Y004`, `Y009`, `Y012`, `Y014`, `Y015`, `C004`, `C006`, `W001`, `W002` and `C001`. Each is canonical and has exactly its code, with these companions: `Y004` comes with the `Y003` of the same wire, `C006` with the `W002` of the same input, and `Y015` with its lint. `C001` needed a case because `95-unknown`'s 𐑓𐑵 is two edits from every name.
  - The gate tests `repairs` (every table code offered on a case, and each edit clears its code) and `studio_extract` (every single-node extraction keeps the codes and output, or is refused with a kind other than `unsupported`) are ignored until the wave 3 gate.
- **Gate:** `.studio` changed only by appending an `extract` section to the 15 programs with node boxes, each line refused `unsupported` at its node's corner. The other stages' files changed only by the new cases' own. The workspace tests pass, and clippy is clean on host and wasm.

**Wave 3 gate, Phase 2's gate** ✅ (the lead's half; the user's by-hand pass follows). E3, I, L and W3 all merged by fast-forward. L and W3 had a second round on E3's work.
- **Contract changes at the gate:**
  - a follow-up's cell is on the sheet its edit leaves (W3's proposal): `W001`'s new port exists only after its edit;
  - E3's choices, accepted:
    - `repairs` offers a repair only when its edit clears its code without adding an error, so a Fix button never leads to a refusal;
    - removing an unused input also drops that argument from the calls that match, so `W002`'s repair leaves no `C002`;
    - `C002`'s repair is "Fix…" when it adds an input, which it then wires;
    - `connect` from a dangling end extends that wire, which is `Y003`'s first choice;
    - a pick of several parts gets its call's wires routed afresh.
- **Decisions recorded from the agents:**
  - Make definition asks for the name first, since renaming afterwards would leave the call as `C001`. Its default skips `𐑥𐑱𐑯`.
  - A drag on blank sheet with the Box tool off is a marquee, so a definition or switch moves by its border or title.
  - `W` on an arrowhead with no source in reach opens the palette of sources.
  - Messages share one wording through `shawline_syntax::message`, and `Y005` and `Y006` got richer too.
  - The language server reads a typed capital as its lowercase key, and Convert keys to Shavian does the same.
- **`.studio`:** the `extract` sections were re-blessed after reading. 57 extractions succeed and 2 are refused: `07-list` 4:32 is `blocked`, and Make room fixes it; `09-length` 22:20 is `changed`, because inputs in first-cell order would cross. None is refused `unsupported`, and every line before `extract` is byte-identical.
- **`.repair`:** 20 dumps were blessed, each read against the table.
- **Checks:**
  - 412 workspace tests, with `repairs` and `studio_extract` un-ignored, and clippy clean on host and wasm;
  - 112 Node checks with none skipped, 44 language-server tests with none ignored, and a green extension build.
- **By hand, in Chrome at 1024×768:**
  - `03-double` built with the keyboard alone: Tab into the drawing, then `B`, `P`, `/`, `]` and `[`, `W` and Enter. Names were typed into the fields those gestures open. It runs 42.
  - Each of the 18 codes in the table was repaired in Studio. Twelve took one click: `S012`, `Y001`, `Y003`, `Y004`, `Y012`, `Y014`, `Y015`, `Y018`, `C001`, `C005`, `C006` and `W002`. Six took "Fix…" and a follow-up: `Y009`, `Y013` and `C004` named in the field, `Y019` wired, `C002` wired after Make room, and `W001` fed a Text constant. Each left no diagnostics.
  - In `11-even-odd`, a node and its constant were extracted from the default arm as `·𐑛𐑧𐑒`, and the output stayed 0 and 1.
  - The Box tool still draws a definition by mouse after the marquee change. The full mouse build was the wave 2 gate's.
- **Fixed at the gate:**
  - `shawline-edit`: `Y012` offered "wire it" when no arrowhead could take the literal, which led nowhere. It now offers removal in that case. The new unit test covers both, and `static/06`'s `.repair` was re-blessed;
  - `playground/`:
    - after `B` … Enter or `P`, the name field lost focus to the page, because the inspector's rebuild replaced the focused field. A rebuild now keeps focus and selection;
    - Escape, or Enter on an unchanged name, left focus in the field. Both now return to the drawing;
    - Ctrl or ⌘ + Enter ran only from the text pane. It now runs from the drawing too, and `?` lists it;
    - `W` offered a node's own output first for its input. That wire is a cycle (`connect` makes it, and `C003` follows), and it kept the palette of sources from opening when it was the only source. Ends are now tried, and one that would be refused for anything but room, or would add a cycle, isn't offered.
- **Found, not fixed:**
  - extracting an inline node or a lone constant is usually refused `NoRoom`, because the call's top border lands on the wire's row;
  - a constant that grows leftwards can end up against a border (`│21`). That is canonical, but tight.
- **Still to do:** the user's by-hand pass of the same four items.

**Before the user's pass: three found faults fixed** ✅. The user chose to fix the faults that lie in the path of the four by-hand checks first. The router's tight wires stay, since changing them would rewrite many corpus files.
- **A drag reaches past the pane** (wave 2's gate: blank sheet only 8 rows past the text, and a drag that doesn't scroll):
  - a drag held in the 40 px band along an edge of the pane on show scrolls it, up to 20 px a frame and faster nearer the edge: the page down and up, and the pane across (`view.js`'s `edgeScrollStep`);
  - the sheet's room is taken past the farthest cell a drag has reached as well as past the text (`sheetExtent`'s `reach`), so it grows ahead of the drag;
  - as the pane scrolls under a still pointer, by the edge or the wheel, the drag's last move is replayed, so the Box tool's rectangle, a marquee, a wire's path and a moved box's ghost follow the sheet.
- **The refusal tip no longer covers Make room** (wave 1's gate): when Make room is offered, the reason goes below its button rather than over it, and the button stays by the refused cell.
- **Extracting an inline node or a constant** (wave 3's gate: usually refused `NoRoom`). Of the 66 constants and inline nodes in the valid corpus programs, 3 extracted before, and 20 more with Make room. Now 25 do, and the other 41 with Make room:
  - a lone inline node or constant first gives way to its call in its own row. The call is drawn over it, with its ports on that row, the inline node's arrowhead becoming the call's input and the output wire running on from its tee. That is the only way past an inline node it feeds, whose arrowhead can't lose its wire (`disconnect` refuses it, and formatting joins a bare one to whatever is left of it on the row);
  - otherwise the call goes in the pick's corner when it fits, as before, and then in the nearest clear spot of the pick's scope, at most 12 tried, nearest first to where its first port would be on the pick's top row;
  - clearing a pick erases its outputs' wires before cutting its inputs, since an inline node with its input cut is a stray word, whose wire can't be found;
  - Make room is told of the call in the row, with its output wire's first cell in the span, so its columns go inside that wire and stretch it. For an extract it also tries the columns and rows together, the call being both wider and taller than its pick.
- **Checks:**
  - 415 workspace tests: new unit tests for the call in the row, the nearest clear spot, and every constant and inline node of `02-arith`, `04-abs`, `05-inline` and `11-even-odd` extracted at most after Make room, keeping its codes and output;
  - clippy is clean on host and wasm, and 113 Node checks pass with none skipped;
  - no corpus file changed: `.studio`'s `extract` section picks node boxes only.
- **By hand, in the browser pane at 1024×768:**
  - with the Box tool, a drag held at the window's foot drew a definition 33 rows tall. The page scrolled 18 px a frame, and the sheet grew ahead of the drag. A marquee held at the pane's right edge scrolled it across. The pane was hidden, so the browser ran no animation frames, and they were stepped by hand;
  - dragging `03-double`'s 𐑐 node 9 columns right put the Make room button at 460–488 px and the reason below it from 490 px;
  - in `05-inline`, Make definition on 𐑖 was refused for room, Make room offered "Insert 1 column", and one click made `·𐑯𐑿` with its call in the chain's row. It prints 40, as `05-inline.out` does. No console errors.

**Closed** (2026-11-22, by the user's choice): P10 closes on the lead's wave 3 gate record, which ran the same four by-hand checks. The user's own pass, with the VS Code check P11 left, moved to P12's gate as its first playtest (PLAN.md), so it no longer holds the next phase back.

**After P10: `𐑗` chop and `𐑡` join** ✅. The first new mirror pair since v1 (SPEC §9). `𐑗` turns a text into the list of its one-letter texts, and `𐑡` joins a list of texts into one. Every text made while running counts one per letter toward `R008`, and both primitives check the limit before they allocate, so a loop that doubles a text stops instead of exhausting memory. `16-chop-join` is their corpus case. `examples/gray-code.shaw`, the first sheet outside the corpus, builds the reflected binary Gray code and spells each code as one word with `𐑡`.

**After P10: fan-out near the source** ✅. `build` couldn't rebuild a branch that carries inline nodes when the source's wire already ran on past it (`16-chop-join`'s first drawing, `17-inline-fanout`). The router teed a new branch off next to the sink, which left it no straight run for the nodes.
- **Decisions:**
  - the router prefers a new tee two strokes along the source's wire (`TEE_AT`, as the corpus draws `──┬`), and charges 1.5 cells (`LATE`) for each cell it lies from there. That is more than a branch cell costs, so a branch leaves its wire as near the source as open ground allows;
  - `build` places each inline chain's nodes right after the chain connects, before the next chain. A chain whose first nodes are already placed connects from the last of them, by its word.
- **Checks:** `studio_build` rebuilds both cases. In the `.studio` dumps only digests moved, apart from the reordered `build` steps of `05-inline` and `13-fanout`, which end on the same sheets; no step changed outcome. Rewiring every wire from scratch now redraws 11 of the 17 earlier programs exactly as drawn, against 6 before.

### P11: Loose ends (lead) ✅

**Goal.** Close the faults that earlier gates found and left, so P12 starts on a clean base. Each item comes from a "Found, not fixed" list in HISTORY.md and was checked against `db15f90`. The items touch disjoint crates, so they can land as separate commits in any order.

| Item | Decision | Rationale |
|---|---|---|
| `shawline run` prints a runtime error's position zero-based, and `check` one-based | `run` prints `path:ROW:COL: CODE message` one-based, the way `check` does. The corpus `.out` files keep `error ROW:COL CODE` zero-based, and SPEC §9 says which is which | Positions are one-based in user-facing CLI output (CLAUDE.md). The corpus writes `.out` itself (`shawline-corpus/src/lib.rs`), so nothing is re-blessed. |
| The CLI's diagnostic printer rescans the source for each diagnostic | Split the source into lines once per file | Quadratic in diagnostics on a large broken sheet. |
| The language server has no panic containment or logging, and ignores `$/cancelRequest` | Catch a panic per request and answer it with an error. Log through `window/logMessage`. A cancelled request still waiting is answered `RequestCancelled` | Nothing catches a panic today, so one failing request ends the server, and VS Code shows only that it stopped. |
| Box parent and overlap checks are quadratic in the number of boxes (3.9 s at 65,536 boxes) | A sweep over boxes sorted by top row, tested against the current check on seeded inputs, as P7's batch 2 did for near-box recognition | Same method and the same oracle as the two quadratic fixes already landed. |
| Touch: no `touch-action`, and the palette opens only by double-click | `touch-action: none` on the drawing, so a drag draws rather than scrolls. A long press opens the palette where a double-click does | Studio is the front door (Decisions), and a tablet reader currently can't draw. |
| The VS Code status item was never checked in an editor, and the `.vsix` dates from 2026-10-17 while the extension changed on 2026-10-30 | Rebuild the `.vsix`. In VS Code, check the status item, a hover on `·𐑛𐑳𐑚𐑩𐑤` and one repair as a quick fix | The README tells readers to install that `.vsix`. |

**Gate:** workspace tests and clippy on host and wasm, the playground's Node checks, Studio at 320 px and 1024 px wide in the browser for the touch change, and the VS Code check above.

**Landed** (2026-10-31, `8b0a49c`–`62cd045`, one commit per item):
- **CLI:** `run` reports a runtime error with the same one-based printer as `check`, source line and caret included, and SPEC §9 says the corpus `.out` files stay zero-based. The printer splits the source once, skips a byte-order mark, and writes through one buffered, locked stderr.
- **Language server:** each message runs inside `catch_unwind`. A panicking request is answered `InternalError`, the panic is logged through `window/logMessage`, and any half-typed key is reset. Before each message the loop queues everything already arrived, and a request whose `$/cancelRequest` is in that queue is answered `RequestCanceled` without running. `onTypeFormatting` is never skipped, since the transliterator follows every key. A cancellation that arrives after its request has run can't help, because the server is synchronous.
- **Boxes:** a sweep down the rows finds the pairs of boxes that share a cell, and gives both the parents and `S001`. Measuring showed the parser had the same all-pairs overlap test in its box classification, plus a scan of every text per box for node words, titles and guards. It now uses `shawline_shape::overlapping` and indexes texts by box once. A seeded test checks the sweep against the all-pairs checks on 3,000 scattered rectangle sets and 1,000 drawn jumbles.
  - `shawline check` on a 512 × 512 sheet of 65,536 two-by-two boxes (release, `scripts/capped`): 6.1 s before, 2.8 s after the sweep and the parser's indexes, and 0.47 s with the buffered printer.
- **Touch:** the drawing has `touch-action: none`. A finger drags wires, boxes and arrowheads as the mouse does. On blank sheet it pans the pane instead of starting a marquee. Held still for 500 ms, it opens the palette wherever a double-click would. The Box tool still draws with a finger.
- **Narrow screens, found on the way:** at 320 px the drawing pane's head pushed the page to 601 px, which also stretched `innerWidth` and pushed the palette off screen. Below 900 px the pane heads and the example row now wrap, the palette is at most the screen's width less 16 px, and it is clamped to the page's width.
- **VS Code:** the `.vsix` was rebuilt (`npm run package`, 222 files) and its `tsc` build is green.

**Gate:**
- 422 workspace tests pass with none ignored, three of them new;
- clippy is clean on host and on `wasm32-unknown-unknown`;
- the playground build (869,148-byte wasm) passes its 113 Node checks;
- in the browser pane at 320 px, with touch pointer events dispatched to the drawing:
  - a drag on blank sheet scrolled the pane 100 px with no marquee;
  - a tap opened nothing;
  - a 650 ms hold in `03-double`'s first definition opened the palette (Number, Text, `𐑯𐑦𐑤` first), which fit between 8 and 312 px;
  - a hold that moved 30 px opened nothing;
  - none of the 20 examples made the page wider than 320 px, with Reset shown or hidden;
- at 1024 px, a mouse double-click opened the same palette.

**In VS Code** (1.139, after the gate, with the user's go-ahead): `shawline-lsp` was installed with `cargo install` and the `.vsix` with `code --install-extension`. Two sheets copied to the git-ignored `review/vscode-check` were opened there, and the user agreed to trust that folder, since in Restricted Mode VS Code turned the extension off (fixed after P11, below).
- semantic colouring came on, so the server was running;
- `unused-input.shaw` showed one warning, whose message carries its reading ("the second input of ·𐑒𐑰𐑐 (keep), 𐑚 (b), is unused"), and its row in Problems offered fixes. The fix menu is a native pop-up, which background control closes at once, so it wasn't read or applied there;
- the status item and the hover open on hover, which click-only control can't do. The installed binary was driven over stdio instead, with the requests VS Code sends: the hover on `·𐑛𐑳𐑚𐑩𐑤` gives its arity, ports, `Reading: dubəl · Type: =dub@l`; the quick fix is "Remove the unused input 𐑚", preferred; and `shutdown` then `exit` ends the server with status 0.

**Not checked:**
- the status item's text, and applying the quick fix in the editor (left to the user's pass);
- a real finger on a real device. Synthetic touch events can't reach the browser's own gestures, such as the callout `-webkit-touch-callout` suppresses.

**Found, not fixed:** at 1024 px the drawing pane's head needs about 580 px in a 440 px pane, so the Values switch lies past the window's right edge on every example. This was already true before P11. Wrapping that head would put the two panes out of line, so it waits for a layout decision. Fixed in the consolidation after P11, below.

**After P11: the extension in untrusted folders** ✅. VS Code turned the whole extension off in a folder the user hadn't trusted, because `package.json` declared no `untrustedWorkspaces` capability, so a downloaded sheet opened as Plain Text with no hint why.
- **Decisions:**
  - the extension declares `"supported": "limited"`, with `shawline.serverPath` in `restrictedConfigurations`, so an untrusted folder's own setting is ignored;
  - a relative `serverPath`, such as `target/debug/shawline-lsp`, is resolved against the workspace folder. In an untrusted folder the extension doesn't start the server, and its status item says why and offers Manage Trust;
  - relative `PATH` entries are skipped everywhere, since they would be looked up from wherever the editor started;
  - granting trust restarts the server, so the folder's own settings then apply.
- **Checks:** the extension's `tsc` build is green, and the `.vsix` was rebuilt and reinstalled. In VS Code, a copy of `static/12-unused-input` in a new, untrusted `/tmp` folder opened as Shawline in Restricted Mode, with the server's colouring and its one warning. The relative-path refusal wasn't exercised, since that would mean changing the user's own VS Code settings.

### Consolidation after P11 (lead) ✅

**Goal.** One direction and no loose threads before the next phase, three weeks after P11 (2026-11-22, on `2c684da`).

| Decision | Choice | Rationale |
|---|---|---|
| P10's by-hand pass | Close P10 on the lead's wave 3 gate record. The user's pass becomes the first playtest at P12's gate | Chosen by the user. The lead ran the same four checks at the gate, and the pass had held P12 back since 2026-10-31. |
| What comes next | P12 is sharing: a share link holding the sheet's own text, posters and a remix gallery. P13 is the toy: challenges, mirror unlocks and step-through runs. Sound goes to the backlog | Chosen by the user. A share link could only name a corpus example, so nobody could send a drawing of their own, and how a drawing travels is a feature for this reader (PLAN.md, Decisions). Sharing needs no new oracle format, while challenges need a design pass. |
| The drawing pane's head with no room | The trace status and the Values switch move under the drawing whenever the head overflows, and back when it has room | Chosen by the user, after a measurement showed the first choice, hiding the hint line, would save nothing: the hint already shrank to 0 px. Both controls describe the last run, and the head keeps one row level with the text pane's. |
| Leftover branches | The 12 `claude/*` branches and their one worktree are deleted | Chosen by the user. Eleven were merged; the twelfth (`angry-murdock`, batch 6) had landed in another form as `4dbaa61` and `a9b22ec`. |

**Landed** (`db04614`, then this record and PLAN.md's new direction):
- **The run state:** the measured range was 901 to about 1,315 px wide, not 900 to 1,150 as recorded: the head needs 581 px and had 440 at 1,024 px and 557 at 1,280 px. A `ResizeObserver` on the head, and each new trace state, re-place the run state. A switch with focus isn't moved, since moving a node drops its focus; the placement happens when focus leaves. At 900 px and below the head wraps as before, and the run state stays in it.
- `.DS_Store` is ignored.
- PLAN.md's mechanics name `codex-call` for delegating a brief to Codex, in place of two skills that no longer exist, and the lead now deletes each landed agent's branch and worktree after its gate.

**Checks:**
- 422 workspace tests pass with none ignored, and clippy is clean on host;
- the playground builds (869,148-byte wasm) and passes its 113 Node checks;
- in the browser pane: at 1,024, 1,280 and 1,440 px the head doesn't overflow and stays level with the text pane's, with the run state under the drawing at the first two and in the head at the third, and it moves both ways on resizing. At 320 px the page stays 320 px wide. Values still toggles its badges from under the drawing. No console errors.

**Not checked:** the move on focus leaving was checked by dispatching `focusout`, since the browser pane's page never has window focus (`document.hasFocus()` is false), so the browser sends it no focus events.

### P12.0: Front door (lead, before P12's wave 1) ✅

**Goal:** a stranger who lands on the README can try Studio in one click, may remix what they find, and sees the result of their first Run without scrolling. Sharing multiplies whatever a newcomer lands on, so this comes before wave 1.

**Found by the polish audit** (2026-11-24, on `a7e0c9d`, Studio checked by hand in the browser pane):
- **No way in without a toolchain.** Studio isn't hosted, so trying it takes a clone, rustup, the wasm target, `wasm-bindgen-cli` 0.2.126 built from source, `build.sh` and a local server.
- **No license.** The repository is public with no `LICENSE`, and `editors/vscode/package.json` says `UNLICENSED`. The gallery would invite remixes nobody may make.
- **The README's drawing breaks on GitHub.** Its code block is drawn in GitHub's font and line height, so the box drawing gaps and the node box doesn't join.
- **Run shows nothing on screen.** The drawing pane is 1,280 px tall at any window size, so Output and Diagnostics start at about 1,750 px at both 1,024 × 768 and 1,440 × 900. "See Diagnostics" points two screens down.
- **The tour can strand its reader.** At step 6, a node dropped mid-way into the blank space to the right of `21` was placed flush against `𐑬`'s arrowhead, so step 7's wire was refused: "the cell before this arrowhead is taken; move what's there or try Make room".
- **A refusal names a button that isn't there.** That reason (`shawline-edit/src/wiring.rs`), and the other "try Make room" reasons in `retext.rs` and `drawing.rs`, always name Make room, while Studio offers it only when the retried `make_room` succeeds and no drag is held (`app.js`, `offerRoom`). No button showed in the case above.
- **The drawing pane's hint** is cut to "Dra…" at 1,024 px and below.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Licenses | Code `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`, and `license` in the workspace and extension manifests). Shawline Mono under the SIL Open Font License 1.1 (`crates/shawline-font/OFL.txt`, named in the font's own name table). Corpus and example sheets, and sheets in the gallery, under CC BY 4.0 (`corpus/LICENSE`, `examples/LICENSE`) | Chosen by the user. The Rust norm for code, the font norm for a font, and an attribution license for art meant to be remixed. |
| Studio's layout | Fit to the window: the Text and Drawing panes fill the height left under the header and scroll inside themselves, and Output and Diagnostics dock in a strip under them that is always visible. Below 900 px the panes stack as today, and Run scrolls Output into view | Chosen by the user. The result of a Run, or the reason it can't run, is the first thing a newcomer looks for. A link opened in P12 lands on this layout. |
| Order | P12.0 lands, is published, and is checked before wave 1 starts. Wave 1's briefs are unchanged | Chosen by the user. Pages then exists before sharing needs it. |
| Publishing | `scripts/publish-pages` is written now rather than at wave 1's gate, and publishes today's Studio to `https://fluffyrabbot.github.io/shawline/`. The README opens with a "Try it in your browser" link there | The hosting decision is already made (P12, Hosting). The script only moves earlier. |
| The README's drawing | An SVG made by `shawline render` from `corpus/03-double.shaw`, light and dark through `<picture>` with `prefers-color-scheme`, kept in `docs/images/` and linking to Studio. The text form follows it in a collapsed `<details>` for readers who want to copy it | The renderer exists to draw the sheet faithfully, and the README is the first drawing a stranger sees. |
| The tour's node | A node placed by feeding a source into blank space keeps at least one free cell before the next arrowhead or border to its right, shifting left within the box when the drop point leaves less. A Node check walks the tour with drops across the whole blank span | The tour's happy path must not end in a refusal. |
| Naming Make room | A refusal's reason never names Make room. Studio adds "or Make room" to the shown reason only when it shows the button | The reason comes from `shawline-edit`, which can't know whether Studio's retry will succeed. |
| The cut hint | Hidden whenever it wouldn't fit whole | A truncated hint teaches nothing. |
| Favicon and link card | Not here: P12 adds them with Share, since they matter when a link travels | Keeps P12.0 to the front door. |
| CLI messages | Not here: to the backlog (below) | The CLI serves readers who stay, and Studio is the front door. |

**Gate:** workspace tests and clippy on host and wasm; the playground's Node checks, with the tour walk; Studio at 320, 1,024 × 768 and 1,440 × 900, where Run's result is on screen without scrolling at the two larger sizes; the README viewed on GitHub; the published Studio opened in the browser pane and its tour walked to the end.

**Landed** (2026-11-24, `7e34a2a`–`22c25e5`, one commit per item):
- **Licenses** (`7e34a2a`): `LICENSE-MIT` and `LICENSE-APACHE` at the root, `license` and `repository` in the workspace and in every crate. `crates/shawline-font/OFL.txt`, and the font's name table carries its copyright, the OFL notice and the license's URL, checked by `readback.rs`. `corpus/LICENSE` and `examples/LICENSE` give CC BY 4.0; the corpus runner reads only `.shaw` files, so neither is a sheet. The extension's `npm run package` now writes the three texts into its `LICENSE` and drops `--skip-license`.
- **README** (`54ff6fa`): "Try it in your browser" under the first paragraph, then `docs/images/double-light.svg` and `double-dark.svg` (`shawline render` of `03-double`) through `<picture>`, linking to `#03-double` in Studio. The whole sheet as text follows in `<details>`. A License section closes it.
- **The tour's node** (`442092b`): `place_connected` checks that every output tee of the placed node has a blank cell to its right. When one hasn't, it tries the same node one column left, and keeps the flush placement only if that fails, so the cost is one extra placement at most. A test rebuilds tour steps 5 to 7 on `03-double` and fails without the change.
- **Naming Make room** (`e188ec8`): the 30 refusal reasons in `shawline-edit` that named Make room now name a step that works anywhere ("try a spot further in", "move what's beside it", "try a shorter move"). Studio's `withRoom` adds ", or Make room" when it shows the button. The language server uses the same reasons, so VS Code no longer names a button it hasn't got. The drawing pane's hint gets `.cut`, hidden by visibility, when it would be truncated.
- **Fit to the window** (`ec34e74`, then `8607058` and `22c25e5` from the gate):
  - Above 900 px, `main` is as tall as the window under the header, through `--above`, which `placeMain` measures. Its rows are `minmax(0, 1fr) fit-content(28%)`. Each pane is a column, and the editor and the drawing scroll inside themselves.
  - `fitSheet` keeps the drawing's height and stretches `.sheet-end` instead.
  - The edge scroll moves the pane rather than the page.
  - `jumpTo` scrolls the editor's own box, and `replaceText` keeps that box's scroll.
  - At 900 px and below, nothing changes except that Run scrolls Output into view.
  - The chrome above the panes is tighter there: body 24 px, header margin 24 px, tour margin −8 px and 20 px.
  - A Node check drops the tour's node on every blank cell right of 21 and wires it to `𐑬`.
- **Tour rings** (`ec34e74`, `8607058`, `22c25e5`): when a step's rings change, or the pane is resized during the tour, the first ring is brought to the middle of the pane, or of the window when stacked, unless it already lies clear of the edge bands (`EDGE_PX`). The rings drawn as the page opens stay where they are. On a phone, the step's words get a row of their own.
- **Publishing** (`8a59b79`): `scripts/publish-pages` refuses a dirty tree and runs `build.sh`. It copies `dist/` without `node/`, adds `.nojekyll`, writes the tree with `git add -f` into a temporary index and `commit-tree` onto `origin/gh-pages`, and pushes. `gh-pages` is never checked out. `--dry-run DIR` writes the site only. Pushing the branch turned Pages on by itself (legacy build, from `gh-pages` at `/`).

**Gate:**
- **Tests:** 424 workspace tests pass. The only failures are the four in `shawline-corpus/tests/links.rs`, which wait for wave 1's codec, as P12's contracts expect.
- **Clippy** is clean on host and on `wasm32-unknown-unknown`.
- **The playground** builds (869,849-byte wasm) and passes 114 Node checks, the drop span among them.
- **In the browser pane, against the local build:**
  - at 1,024 × 768 the tour was walked to the end by mouse, step 6's drop included, and Run showed 42 at y = 708 with the page unscrolled;
  - at 1,440 × 900, Output sits at 841 to 867;
  - at 320 × 640 the page stays 320 px wide, Run scrolled to Output (42), and step 3's ring lands mid-window.
- **The README on GitHub** shows the SVG and the link, and GitHub names both licenses in the README's tabs.
- **The published Studio** (`https://fluffyrabbot.github.io/shawline/`, built from `22c25e5`) loads with no console errors and serves the wasm as `application/wasm`.

  There, at 1,024 × 768, the tour was walked to the end by mouse: step 3's and step 6's rings landed mid-pane, step 6's drop left room for step 7's wire, and Run showed 42 with no scrolling.

**Not checked:**
- a real phone;
- VS Code with the rewritten reasons. The reasons are the same strings the language server sends, and the edit crate's 97 tests pass.

**Found:**
- **Fixed in this phase:**
  - the first resize report re-scrolled the drawing on opening, past the title (`8607058`);
  - rings brought into view as "nearest" sat in the drag band, so step 6's drag slid the sheet away (`22c25e5`);
  - an empty status line that collapsed made the drawing jump when a status appeared, so its room stays reserved.
- **To the backlog:**
  - At 1,024 × 768 with the tour open, the drawing pane is about 200 px tall. The header and the tour take 270 px, and the run state and inspector line under the drawing take 70 px.
  - GitHub Pages lets browsers cache each file for 10 minutes, so a returning reader can run an old `app.js` for that long after a publish. Fixed by versioned assets (Publishing hardened, below).

### Publishing hardened (lead, after P12.0) ✅

**Goal:** a publish can't leave a reader running one build's `app.js` beside another's wasm, and every publish proves the live Studio works.

- **Versioned assets** (`8c2cab7`): `build.sh` builds Studio's files into `dist/assets/<hash>/`, where the hash is the first 12 hex digits of a SHA-256 over the files' own hashes, and writes `dist/index.html` from `playground/index.html` with `{{assets}}` replaced. `app.js` finds `worker.js` and `examples/` from `import.meta.url`, not from the page. Two builds of one tree gave the same hash.
- **Publishing** (`4f0f106`): `scripts/publish-pages` copies the previous publish's `assets/<hash>/` into the new tree, so a page cached for up to 10 minutes still finds its files. After the push, it waits for Pages to serve a page naming the new hash, then runs `scripts/check-pages` on the live site.
- **`scripts/check-pages <url-or-directory>`** (`4f0f106`): Node, with no dependencies. It drives headless Chrome over the DevTools protocol, and it serves a directory itself from 127.0.0.1. At 1,024 and at 320 px, each in a fresh browser context, it opens `#03-double` and checks five things: no uncaught exception, console error or failed request (the Run worker's included); a picker that lists the examples; a drawing; Shawline Mono loaded; and 42 in Output after Run.

**Gate:**
- **The playground's Node checks:** all 114 pass.
- **In the browser pane, against the local build:** every request went to `assets/912201e4c371/`, Run showed 42 with no console errors, and at 320 px the page stays 320 px wide.
- **`check-pages`:**
  - passed against the flat build, the versioned build and the live site;
  - failed 8 of 10 checks against a build with its wasm deleted, naming the missing file;
  - failed against a worker that imports a missing module, naming that module.
- **The published Studio** (`gh-pages` `c61f28a`, built from `4f0f106`) holds only `index.html`, `.nojekyll` and `assets/912201e4c371/`, and passed all 10 checks live. The wasm is served as `application/wasm` with `max-age=600`.

**Not carried over:** the flat files of the last publish before this one. A page of that publish still cached in a browser could not find its files for up to 10 minutes.

### Astra audit and Studio fixes (lead, after P12.0) ✅

**The audit** (2026-11-30, on `9fc8729`): Codex `gpt-6.2-astra` at high effort, read-only, on architecture, optimization and UX. Its timings are warm Node medians with the published wasm. It found the crate graph broadly as PLAN describes, and eight findings, four of them Studio's:
- The tour asks for Delete twice, and a phone has no key for it.
- Text typed before the first sheet loads is overwritten by it.
- A diagnostic can't be reached with the keyboard.
- When the wasm doesn't load, Studio says only that something went wrong, and that your text is saved, which isn't true. Found by `check-pages` with the wasm deleted.

The other findings, which are rendering's re-parse, `box_kind`, the formatter's phases, value badges and `𐑯𐑦𐑤`'s descriptions, went to the backlog with their timings.

**Fixed:**
- **Remove** (`9d3bcf8`): the inspector offers Remove whenever Delete would remove the selection, beside Make definition…. The tour's wire and node steps name it.
- **Startup** (`b88dc01`):
  - The editor is read-only, and the Text pane says Loading…, until `enter` opens the first slot.
  - If `init` fails, the drawing and Output give the reason, Run and Format are disabled, and the error goes to the console. Nothing is rethrown.
  - `showFailure` says the text is saved only when the editor holds what storage holds, and otherwise says to copy it before reloading.
- **Diagnostics** (`dc08a7f`): each row's position is a button labelled "Go to row:col". Its click is the row's, and focusing it lights the mark as hovering does.

**Gate:**
- **The playground's Node checks:** all 114 pass.
- **In the browser pane:**
  - With the wasm deleted: the message showed in the drawing and Output, Run and Format were disabled, and the page stayed 320 px wide at 320 px.
  - At 320 px with touch, from empty storage: the editor was writable once the tour opened. Step 3 was finished by tapping the wire and then Remove, and step 5 by tapping the node and then Remove.
  - Focusing 9:1's position and pressing Enter selected the `?` there, in the editor.
- **`check-pages`:** passed against the local build and against the live site (`gh-pages` `26584e7`, built from `dc08a7f`), which keeps `assets/912201e4c371/` beside the new `assets/50cc0f92f328/`.

**Not checked:** a real phone; a screen reader reading the position buttons.

### The audit's backlog, implemented by Codex (lead, after P12.0) ✅

**How:** Codex `gpt-6.2-sol` at medium effort, briefed with the five backlog rows the Astra audit left (above). It made one commit per item on `main` and did not push; the lead reviewed each diff and reran the checks. No corpus expectation changed. Timings are warm medians of 60 runs on `gray-code` through the wasm Node package, before → after.

- **Box kinds** (`d026150`): `box_kind(&BoxShape) -> BoxKind` classifies a box from its own shape. `Doc.boxes()` no longer rebuilds the editing model per box, and the binding's `unwrap_or(BoxKind::Node)` is gone. 3.38 → 0.28 ms.
- **Formatter** (`4b2f8e2`):
  - A phase with no edits reuses the last recognition.
  - `format` returns at once when the first pass leaves the text as it was.
  - Blank-line layout is verified only when it changes something.
  - Measured 12.06 → 0.48 ms.
- **Rendering from `Doc`'s analysis** (`1f98940`):
  - `Doc::analysis()` returns the cached grid, diagram and syntax tree.
  - The contracts are now `render_with(&Grid, &Diagram, Theme, Option<&GlossLayout>)` and `glosses(&Grid, &Diagram, &Sheet) -> GlossLayout`, and `Options` is gone. PLAN's contract table says so.
  - The wasm `Doc` keeps one `GlossLayout` per revision for both the drawing and its hover targets.
  - The glossed render plus hover targets went from 10.58 to 7.31 ms.
- **Value badges** (`55937fc`):
  - `readView` keeps each row's characters, and `badgeCell` reads them.
  - The badge layer is kept while only the selection changes.
  - A Node check covers `badgeCell`.
  - Anchors went from 2.15 to 0.01 ms.
- **Built-in names** (`2f8fc4f`):
  - `shawline_vm::builtin::Builtin` (`Primitive(Prim)` or `EmptyList`) is the one classification used by the checker, the palette, hover, the editing model, the gloss strip and the language server's tokens.
  - Hover on a boxed `𐑯𐑦𐑤` now says "empty list · 0→1" with readings on or off.
  - The language server marks it as `nil`.

**Gate:**
- **Workspace tests:** 429 pass. The only failures are the four in `tests/links.rs`, which wait for the codec.
- **Clippy** is clean on host and on `wasm32-unknown-unknown`.
- **The playground** passes all 115 Node checks, and `check-pages` passed against the local build.
- **In the browser pane:**
  - On `14-nil-box`, selecting the boxed `𐑯𐑦𐑤` showed "empty list · 0→1" at 1,024 px with Readings on, and at 320 px with them off. The page stayed 320 px wide.
  - The badge layer was the same element through several selection changes.
- **The published Studio** (`gh-pages` `8bd22af`, built from `2f8fc4f`, `assets/9a2218df0e63/` beside `assets/50cc0f92f328/`) passed all 10 `check-pages` checks live.

### P12 wave 1: the pieces ✅

**How:** three agents at once, each in its own worktree with its own crates: S (`shawline-share`), R (`shawline-render`) and W1 (`shawline-wasm` and `playground/`). The lead landed them on `main` by rebase, added the CLI commands, and blessed the posters after the user looked at them.

- **S, the link codec** (`b90791c`):
  - `encode` and `decode` are written: raw DEFLATE through `miniz_oxide`, and a strict base64url written out by hand. Inflating stops one byte past `MAX_TEXT`, so an oversized link costs at most 1 MiB.
  - All 18 `corpus/links/` fixtures pass, and so does every corpus program and `examples/` sheet through `decode(encode(text))`.
  - The messages name no surface, because the CLI and Studio show the same ones. PLAN's "newer Studio … Open it at fluffyrabbot.github.io/shawline" became "a newer format (v2) than this Shawline reads. Open it with the latest Shawline, or ask for the sheet's text."
  - Leading zeros name the same version, so `v01.` reads as `v1.`. A version too large for `u32` is `UnknownVersion(u32::MAX)`. SPEC §17 leaves both open.
- **R, posters** (`6061e1c`, `3189bd9`, `c6adf7b`):
  - `poster` lays out the title band, the drawing and the colophon on the paper turned to give the larger cell. `cell_mm` reports that layout's cell, and a test checks it against the cell the poster draws.
  - The poster shares the drawing code with `render_with`. Its tests cover page sizes, orientation, the 8 mm cap, and that the three parts don't overlap.
  - `examples/posters.rs` writes light and dark previews with PNGs through `resvg`, for the gate.
  - On A4 with readings, the cell is 7.785 mm for `01-hello` and 1.516 mm for `11-even-odd`. The second is under the 2 mm legibility line, so wave 2's Poster dialog will warn about it.
- **The colophon** (`c6adf7b`): the user looked at the light and dark previews and chose "drawn in ·𐑖𐑷𐑤𐑲𐑯" with the name's reading beneath, because the reading hand has no capitals. The name is drawn as the title draws a definition's, at 2 mm cells. "drawn in" is drawn at twice the gloss size, so it shares the name's x-height and baseline.
- **W1, your sheets and the gallery** (`d96e313`, `5d7beab`):
  - **New sheet** in the picker makes `yours-new-<n>`. `n` counts up in storage and is never reused, so a removed sheet's id never names another. Wave 2's link sheets will be `yours-<hex hash>`, and "new" isn't hex, so the two can't collide.
  - Yours lists them by first definition name and reading, or "Untitled sheet". **Remove sheet** asks first, then opens the first example.
  - **Gallery** draws a card for every entry in `gallery.json`, in the current theme and Readings setting. `build.sh` copies `examples/*.shaw` and `gallery.json` into the assets.
  - Node checks cover every gallery entry, a reload, and that removing a sheet leaves the examples' drafts alone.
  - Where W1 departed from the brief:
    - The picker's label is now "Sheet", since it lists more than examples.
    - `examples/` sheets such as `gray-code` are in the picker too, after the corpus as in the gallery.
    - A removal can't be undone, and the confirmation says so: the sheet has no original to fall back on.
  - The wasm `Doc` gained `definition_names` (`d96e313`).
- **The lead's gate work:**
  - **CLI** (`05b9ecd`):
    - `shawline link <file>` prints the Studio URL with the sheet's `v1` fragment, from the file's bytes as they are, errors included.
    - `shawline poster [--dark] [--plain] [--paper a4|a3|letter]` prints the poster, titled with `Doc::definition_names`. `--paper` is the CLI's first flag that takes a value.
  - **Posters blessed** (`4395fdb`): `corpus/01-hello.poster.svg` and `corpus/11-even-odd.poster.svg`. The CLI's poster for each is identical to its blessed file.
  - **Header** (`e7b6498`): with a sheet of yours open at 1,024 px, Remove sheet pushed the theme button 18 px past the right edge. The controls row now wraps at every width.

**Gate:**
- **Workspace tests:** 455 pass, `tests/links.rs` included. Clippy is clean on host and on `wasm32-unknown-unknown`.
- **The playground** passes all 120 Node checks. `check-pages` passed all 10 checks against the local build (`assets/1d1a7f79f578/`).
- **In the browser pane:**
  - At 1,024 px: the gallery opened and moved by keyboard; New sheet made a sheet that kept its label across a reload; Remove sheet's confirmation focused Keep, and confirming it removed the sheet and its draft and opened `01-hello` with "Removed Untitled sheet." No control went past the right edge.
  - At 320 px: the page stayed 320 px wide with Remove sheet showing. The gallery's 21 cards and the confirmation fit the width, and removal worked the same way.
- **The published Studio** (`gh-pages` `5f5f86d`, built from `e7b6498`, `assets/1d1a7f79f578/` beside `assets/9a2218df0e63/`) passed all 10 `check-pages` checks live.

### P12 wave 2: Studio shares ✅

**How:** one agent, W2, in its own worktree, owning `shawline-wasm` and `playground/`. The lead fast-forwarded its two commits onto `main`, fixed one fault found in the browser, and published.

- **wasm** (`606df86`):
  - New exports: `encode`, `decode`, `link_text_limit`, `legible_cell_mm`, `Doc.poster(paper, dark, gloss)` and `Doc.poster_cell_mm(paper, gloss)`, built from `Doc::analysis()` and the binding's cached gloss layout.
  - `decode` returns `{ ok, text }`, or `{ ok: false, kind, message }` with `version` for an unknown one. The `kind` names match the fixtures' file names.
  - `Doc.poster("a4", false, true)` gives the blessed `poster.svg` files exactly.
  - The wasm grew from 871,595 to 915,541 bytes, mostly for DEFLATE.
- **Studio** (`1d03189`): `links.js`, `poster.js` and `Store.addSheet`, with Share and Poster beside Remove sheet in the header.
  - **Share:** copies the open sheet's link and says how many characters long it is. If the clipboard refuses, a dialog shows the link selected under "Copy it from here".
  - **Opening a link:** at load or on `hashchange`, the text becomes `yours-` plus the first 16 hex digits of its SHA-256. A second opening finds the sheet and keeps its text. `replaceState` then names the slot in the address.
  - **A link that can't be read:** the note shows `LinkError`'s message. Nothing opens, and storage is unchanged.
  - **The Poster dialog:**
    - It offers A4, A3 or Letter, and remembers the choice.
    - It previews the poster in Studio's theme and Readings setting.
    - Below 2 mm per cell it warns, and gives the size on A3.
    - Download SVG saves `<slot>.poster.svg`. Print prints from a hidden frame holding only the SVG under a matching `@page`.
    - A sheet with grid errors gets an explanation and disabled controls.
  - **Node checks** (129, up from 120): every `corpus/links/` fixture opens byte for byte or is refused with its kind, leaving storage unchanged. The same link twice gives one sheet that keeps its edits, a link sheet can be removed, and the poster's page size and print page are checked.
  - **Where W2 departed from the brief:**
    - `build.sh` copies the two new scripts.
    - Share refuses a sheet over 1 MiB rather than make a link that can't open.
    - A page without `crypto.subtle` refuses a link with its own message. Browsers provide it only on https or localhost.
    - A note over 60 characters takes its own row in the Text pane's header and stays up longer.
    - `.gallery-head` became `.dialog-head`, shared with the Poster dialog.
- **Fixed by the lead** (`273d5f2`):
  - Opening a link, changing the sheet and sharing it again gave two sheets the picker labelled alike, as two New sheets already were. A label two sheets share is now numbered from the second ("· 2"), from labels kept per sheet, so relabelling while typing parses nothing.
  - A reopened link's note said "with your edits" when there were none. It now says the sheet "opened as you left it".

**Gate:**
- **Workspace tests:** 455 pass. Clippy is clean on host and on `wasm32-unknown-unknown`.
- **The playground** passes all 129 Node checks. `check-pages` passed all 10 checks against the local build.
- **In the browser pane at 1,024 px:**
  - **A CLI link** (`shawline link corpus/11-even-odd.shaw`, 448 characters) opened by `hashchange` as `#yours-6bfde27592d243a9`, its text byte for byte, and that id matched a SHA-256 taken in the page.
  - **Reopening:** opening the link again, by `hashchange` and by a full load after an edit, kept the edit and said so.
  - **Refusals:** `#v2.AwA`, `#v1.AwA=` and `#v1.@@` each showed their message, left storage unchanged, and put the open sheet's name back in the address.
  - **Share:** the pane refused the clipboard, so the fallback dialog showed the 498-character link selected. With the clipboard allowed, the note said "Copied the link: 498 characters.", and that link opened as a second sheet with the edited text.
  - **Poster:** on that sheet, A4 warned of 1.4 mm letters and named 2.2 mm on A3. A3 cleared the warning and was remembered. Download named `yours-b6dfd2c1ef3759c5.poster.svg`, intercepted rather than saved. The print page's rule was `@page { size: 297mm 420mm; margin: 0 }`. A sheet with grid errors got the explanation, with every control disabled and focus on Close.
  - **Labels:** after the fix, the two sheets read "·𐑰𐑝𐑩𐑯 eevən" and "·𐑰𐑝𐑩𐑯 eevən · 2". Renaming the second's definition relabelled it as typed, and undo numbered it again.
- **At 320 px:** nothing went past the right edge: the page, a long note, the Share dialog and the Poster dialog. The A3 preview kept the paper's shape (278 × 392 px). There were no console errors.
- **The published Studio** (`gh-pages` `45c91ae`, built from `273d5f2`, `assets/ce2a20b32b3b/` beside `assets/1d1a7f79f578/`) passed all 10 `check-pages` checks live. In the browser pane, the CLI's own link (`https://fluffyrabbot.github.io/shawline/#v1.…`) opened there as `#yours-6bfde27592d243a9`, the id it had locally, with `11-even-odd`'s text byte for byte. Its Poster dialog warned of 1.5 mm letters on A4.
- **Not checked:** Print's own dialog, which the pane can't drive, and a real clipboard outside the pane.
