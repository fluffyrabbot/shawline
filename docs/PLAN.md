# Shawline implementation plan

How Shawline gets built: what is built in what order, who builds it, and how the work is verified. The language itself is defined in [SPEC.md](SPEC.md).

## Decisions

| Decision | Choice | Rationale |
|---|---|---|
| Implementation language | Rust | `char` is a whole code point (Shavian is outside the BMP); good tooling for the 2D lexer, LSP, WASM playground and font work. |
| Paradigm | Dataflow graph | The drawing carries the meaning: boxes are calls, wires are values. |
| Name | Shawline | Points at the Shavian alphabet. The `shawline-` crate prefix follows from it. |
| Execution | Bytecode VM (register-based) | Chosen up front. Its textual assembler also gives the VM an input that doesn't depend on any upstream crate. |
| Glyphs | Procedural stroke skeletons | One geometric source drives both the SVG renderer and the Shawline Mono font, so stroke weight and proportions always agree. |
| Formatter | Keeps the author's placement | Composition is the authored art; only local style is normalized (SPEC §11). `--relayout` and Tidy redraw on request (Automatic layout, below). |
| Source of truth | Grid text | Diffable, greppable and editable anywhere. Rendering is a view of the text, never what gets stored. |
| Character set | Closed repertoire, every character one cell wide | One font can cover everything, so alignment never depends on font fallback. |
| Verification | One golden corpus plus per-crate unit tests | A single oracle, checked once at each gate (see Orchestration). |
| Transliteration | Phonemic ASCII keys, no dictionary | Deterministic and license-free. A dictionary is an optional extra. |
| Reader | Programmers who take Shawline as an art piece or an art substrate, don't read Shavian, and learn it as a hobby | Chosen by the user. Surfaces explain the alphabet and the drawing's grammar, not programming. The pitch leads with mirrored letters naming duals (SPEC §1.2). Readings should teach toward reading unaided rather than stay a permanent translation. How a drawing looks and how it travels count as features. Studio is the front door, and the CLI and VS Code serve readers who stay. A hobbyist who is refused twice without a reason leaves, so every refusal names the rule of the drawing it enforces and a next step. |
| Teaching the alphabet | An English gloss layer, on by default, drawn beside the program but never part of it (P9). Readings are respellings, and the keys that type a word are taught where typing happens (Readings as respellings, below) | Every surface should teach Shavian to a newcomer. Because the layer is never source, turning it off costs fluent readers nothing. A reader learns sounds; only a typist needs `@`, `=` and `/`. |
| Phase order after P11 | Sharing (P12) before the toy (P13) | Chosen by the user (HISTORY.md, consolidation after P11). How a drawing travels is a feature for this reader, and today a link can't carry a reader's own drawing. Sharing needs no new oracle format, and challenges need a design pass first. |

## Architecture

```
.shaw text
  │ shawline-grid      closed repertoire → Grid of cells
  ▼
Grid
  │ shawline-shape     strokes → boxes, ports, dividers, wires, text runs
  ▼
Diagram  ──────────────► shawline-fmt     placement-preserving canonical form + lints
  │ shawline-syntax    + shawline-word (letter classes, primitives)
  ▼
AST (with positions)
  │ shawline-ir        name resolution, arity, switch lowering, checks
  ▼
IR ──► bytecode
  │ shawline-vm        register VM, heap frames, tail calls
  ▼
output

Grid ──► shawline-render (SVG) ◄── shawline-glyph (stroke skeletons) ──► shawline-font (TTF)
```

| Crate | Role | Built in | Contract file (lead-owned, read-only to agents) |
|---|---|---|---|
| `shawline-grid` | Repertoire, Grid, Pos/Dir/Rect, Diagnostic | P0 ✅ | the whole crate |
| `shawline-shape` | Stroke recognition | P0 seed ✅ → A1 | `src/wire.rs` (P1), `src/structure.rs` (P8) |
| `shawline-word` | Letter classes, mirrors, transliteration, readings | A2 → P9 | the signatures in `src/reading.rs` (P9) |
| `shawline-glyph` | Stroke skeletons, SVG paths, specimen sheet, gloss skeletons | A3 → P9 | the signatures in `src/gloss.rs` (P9) |
| `shawline-vm` | Bytecode VM and assembler | A4 | `src/bytecode.rs` (P1), `src/trace.rs` (P7) |
| `shawline-syntax` | Diagram → AST | B1 | `src/ast.rs` (P1) |
| `shawline-fmt` | Formatter and aesthetic lints | B2 | — |
| `shawline-render` | Grid → SVG, the gloss strip, geometry | B3 → P9 → P10 | `src/gloss.rs`, and the signatures of `render_with`, `glosses` and `row_pitch` in `src/lib.rs` (P9), `src/geometry.rs` (P10) |
| `shawline-font` | Shawline Mono TTF | B4 | — |
| `shawline-ir` | AST → IR → bytecode, checker | B5 | `src/ir.rs` (P1), `src/trace.rs` (P7) |
| `shawline-lsp` | Language server | C2 | — |
| `shawline-cli` | `shawline` binary over `shawline-doc` and `shawline-render` (no library since P8) | P0 ✅ → lead at each gate | — |
| `shawline-doc` | One revision of a sheet, each stage read once (`Doc`) | P8 (lead) | the whole crate |
| `shawline-edit` | Studio's checked edits, repairs and descriptions | P6 → P7 → P8 → P10 | the signatures in `src/lib.rs` |
| `shawline-wasm` | Studio's bindings: one `apply` for every edit, maps as queries, geometry | C3 → P10 | — |
| `shawline-share` | Links: a sheet's text to a URL fragment and back (SPEC §17) | P12 | the signatures in `src/lib.rs` (P12) |
| `shawline-corpus` | The oracle: stage registry and runner | P0 ✅ → lead | the whole crate |

### Entry points

These signatures are fixed so Gate B can wire the pipeline without negotiation. Each owning agent implements its row.

| Crate | Entry points |
|---|---|
| `shawline-word` | `class(char) -> Option<LetterClass>`, `mirror(char) -> Option<char>`, `Transliterator` (incremental: `push(&mut self, key: char) -> Edit`); P9: `reading(&str) -> String`, `annotate(&str) -> String` |
| `shawline-glyph` | `skeleton(char) -> Option<Skeleton>`, `specimen() -> String` (SVG); P9: `gloss_skeleton(char) -> Option<Skeleton>` |
| `shawline-vm` | `run(&Module) -> Result<Vec<Value>, Diagnostic>`, `assemble(&str) -> Result<Module, Diagnostic>`, `disassemble(&Module) -> String` |
| `shawline-syntax` | `parse(&Grid, &Diagram) -> (Sheet, Vec<Diagnostic>)`, and `impl Display for Sheet` (the `.ast` dump: one fact per line) |
| `shawline-ir` | `lower(&Sheet) -> (Option<Program>, Vec<Diagnostic>)`, `compile(&Program) -> Module` |
| `shawline-fmt` | `format(&Grid, &Diagram) -> String`, `fix(&Grid, &Diagram) -> String` (P5: also moves slipped cells), `lint(&Grid, &Diagram) -> Vec<Diagnostic>` |
| `shawline-render` | `render(&Grid, Theme) -> String` (SVG); P9: `render_with(&Grid, &Diagram, Theme, Option<&GlossLayout>) -> String`, `glosses(&Grid, &Diagram, &Sheet) -> GlossLayout`, `row_pitch(bool) -> f64` |
| `shawline-font` | `build() -> Vec<u8>` (TTF) |

## Orchestration

### Principles

1. **One author builds the spine first.** The grid, the spec, the contract types and the corpus are written sequentially by the lead (the main session). Conceptual integrity comes from one mind, and parallel agents only start once their interfaces are frozen.
2. **Ownership is disjoint.** Each agent owns one crate, works in its own git worktree, and touches no file outside that crate. Merges at a gate are therefore conflict-free by construction.
3. **There is one oracle.** The golden corpus (`corpus/`, run by `shawline-corpus`) plus each crate's own unit tests is the only verification. Expected corpus files are written or blessed by the lead and never edited by agents.
4. **Checking happens at gates, not between agents.** The lead verifies once, at the gate that ends each wave: merge, `cargo test --workspace`, `cargo clippy`, and reading the newly blessed corpus diffs. Nothing in between.
5. **Problems go up, never sideways.** An agent that thinks a contract or a corpus expectation is wrong stops and reports, with a proposed diff. The lead decides. Agents never coordinate with each other.
6. **Humans judge taste.** The user reviews the specimen sheet (Gate A) and the gallery (P5). No agent is asked whether something looks good.

### Deliberately not done

These prevent the cross-verification churn that swarms tend to accumulate:

- No agent reviews, re-tests or "double-checks" another agent's work.
- There are no verifier or reviewer agents inside or between waves.
- Agents build no harness crates, no mocks of sibling crates and no snapshot frameworks. The corpus is the only snapshot mechanism.
- No intermediate-form parsers exist just for tests. Dumps (`.diagram`, `.ast`) are output-only. A stage that needs upstream input either builds it in its own unit tests or waits for the gate. The VM's `.shawasm` assembler is the one exception, and it ships as a product feature.
- No wave is re-run for review. A gate failure is fixed by the lead, or by one targeted fix agent briefed with the failing corpus case, and the oracle is then re-run once.
- The audit fleet runs once per milestone (P5), with at most two lenses, and the lead triages the findings. Fixes are never applied automatically.
- No agent, audit agents included, runs generated or mutated programs outside `scripts/capped` (see Mechanics).

### Verification budget

| Check | Who | When |
|---|---|---|
| Crate unit tests, sized to the crate's branching logic | Owning agent | While working |
| Corpus stage owned by the agent (reads results only) | Owning agent | While working |
| Blessing corpus expectations | Lead | P1, and at each gate after reading the diff |
| `cargo test --workspace`, `cargo clippy --workspace --all-targets` | Lead | At gates only |
| Aesthetic judgment | User | Gate A (specimen sheet), P5 (gallery) |
| Fleet audit, at most two lenses | One agent per lens | P5 only |
| Property test: formatter idempotence and meaning preservation | Lead adds it at Gate B | The only property suite |

### Mechanics

- **Prerequisite:** the repo has a commit, because worktrees branch from `HEAD`. The lead commits at the end of P0 and at every gate.
- **Spawning:** a wave launches in a single message: one `Agent` call per brief, `isolation: "worktree"`, background, general-purpose agents. An agent may instead run through the `codex-call` skill with the same brief. At most 5 agents run at once; more agents would mean more seams than crates.
- **Done means:** the agent's own crate tests are green, clippy is clean for its crate, its own corpus stage passes where it has one, and the work is committed on its branch. It ends with a report of at most 200 words covering what landed, any friction with the contract, and any deviations from the brief.
- **After a gate:** the lead deletes each landed agent's branch and worktree, so no branch outlives the gate that merged it.
- **Contract change mid-wave:** if a change blocks an agent, the lead edits the contract on `main`, commits, and tells the affected agents (`SendMessage`) to rebase. Otherwise the change waits for the gate.
- **Resource caps:** every brief, audit briefs included, says to run generated or mutated programs (fuzzers, property loops, scratch harnesses) under `scripts/capped`, which kills the whole process tree past 2 GB or 120 s, and to keep such loops finite. macOS has no working `ulimit -v`.
- **Dependencies:** an agent may add crates.io dependencies to its own crate only. These are pre-approved: `kurbo` (glyph, font), `write-fonts`/`read-fonts` (font), `resvg`/`tiny-skia` (dev-only previews), `tower-lsp`/`tokio` (lsp), `wasm-bindgen` (playground), `miette` (cli). Anything else is mentioned in the report. Accepted at gates: `skrifa` (font, dev-only), `lsp-server`/`lsp-types` (lsp: maintained, and synchronous, so a typed key's edit always arrives before its transliteration request), `js-sys` (wasm, without its default features).

### Agent brief template

```
You are building <crate> for Shawline, a dataflow language whose source is a
drawing. Read CLAUDE.md, docs/SPEC.md §<sections>, and docs/PLAN.md "Orchestration".

Own: crates/<crate>/ except <contract file>. Touch nothing else.
Contracts (read-only): <files>. If one is wrong, stop and report a proposed diff.
Inputs available now: <what upstream exists>.
Deliver: <bullets>.
Your oracle: `cargo test -p <crate>` and corpus stage `<stage>`
(`cargo test -p shawline-corpus`; failures in other stages are expected, ignore them).
Do not edit corpus expectations, add harness crates, or review other crates.
Done = tests + clippy green for your crate, committed on your branch, ≤200-word report.
```

## Where it stands (2026-11-30)

P0 to P11 are finished, P10 included: it closed on the lead's gate record, and the user's by-hand pass moved to P12's gate. P12.0, the front door, is finished too: licenses, a README that draws its sheet, Studio fitted to the window and published at <https://fluffyrabbot.github.io/shawline/>. Every finished phase, with its decisions and gate record, is in [HISTORY.md](HISTORY.md); "Consolidation after P11" records how this plan's direction was chosen, and the last entry is P12's wave 2.

- **The language** works end to end: recognition, checking, the VM, the formatter, the SVG renderer, Shawline Mono, the language server and the VS Code extension, which also runs in untrusted folders. `𐑗` chop and `𐑡` join are the first mirror pair added since v1.
- **Studio**'s edits rebuild every valid corpus program from an empty sheet (`studio_build`), and the whole language can be drawn by mouse, keyboard or finger. Studio makes room on request, places constants and switches, extracts definitions, and offers a repair for each of the 18 codes that has one.
- **Sharing:** links encode and decode (`shawline-share`, and `shawline link` in the CLI), posters draw (`shawline poster`, two blessed in `corpus/`), and Studio has your sheets, the gallery, Share, opening links, and the Poster dialog, all published. P12's gate waits on the user's pass (below).
- **Checks on `273d5f2`:** 455 workspace tests pass. Clippy is clean on host and wasm, and the playground passes its 129 Node checks.
- **Repository:** `main`, level with `origin/main`, and `gh-pages`, which only `scripts/publish-pages` writes. No other branches or worktrees.

```
P0–P11 ✅ ─► P12.0 Front door ✅ ─► P12 Sharing (waves 1 and 2 ✅; the user's pass next) ─► P13 the toy layer
```

## Next

### P12: Sharing, how a drawing travels

**Goal:** a reader draws a sheet in Studio, sends it as a link or prints it as a poster, and whoever opens the link sees the same drawing, ready to edit. The parts come from the [Shawline Studio doc](https://claude.ai/code/artifact/923d6730-3f54-4722-8a46-ea15abf1dd1f)'s Phase 3 roadmap: share as a link, posters, and a remix gallery.

**What exists today** (`61e9ff0`):
- **Links name examples.** `#03-double` opens that example's slot (`app.js`: `enter` and the `hashchange` listener). The slots are the 19 corpus examples and the tour, each with a draft in browser storage (`drafts.js`). There is no blank sheet, and no way to open text that isn't an example except by pasting it over one.
- **Studio is hosted** at <https://fluffyrabbot.github.io/shawline/> since P12.0, published by `scripts/publish-pages`.
- **Drawings export, posters don't.** `shawline render` and `Doc.render` make a standalone SVG at 15 × 30 px per cell with a margin, readings optional. It has no title and no paper size.
- **`examples/` isn't in Studio.** `build.sh` copies corpus programs only, so `gray-code.shaw` can't be opened there.
- **Measured links** (raw DEFLATE, then base64url): 248 characters for the median corpus program, 454 for the largest (`09-length`), and 1,048 for `gray-code`. Unencoded, `gray-code`'s text is 31,824 characters percent-encoded.
- **Measured posters** (A4, 15 mm margins, a title band, no readings): a cell is 10.4 mm wide for `01-hello`, 2.4 mm for `11-even-odd` and 1.2 mm for `gray-code`.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Hosting | GitHub Pages at `https://fluffyrabbot.github.io/shawline/`, from a `gh-pages` branch that `scripts/publish-pages` writes from a local `playground/build.sh` and pushes. Studio's files sit under `assets/<content hash>/` and the page names them, so a cached page never mixes two builds; the previous publish's assets stay one more round for pages still cached. After the push the script waits for Pages to serve the new page and runs `scripts/check-pages` on it. No GitHub Actions. `gh-pages` holds only the published build and is never developed on (project CLAUDE.md) | Chosen by the user. Free and static, and a link lives as long as the repository does. |
| Link format | `v1.` and then the base64url (no padding) of the raw DEFLATE of the sheet's UTF-8 bytes, byte-order mark included, at most 1 MiB decoded. SPEC §17 | Measured above: short enough to paste anywhere. Byte for byte, so the drawing arrives as the author placed it, errors included. The version lets a later format sit beside this one. The limit keeps a hostile link from inflating to gigabytes. |
| One implementation | A new crate, `shawline-share`: `encode(&str) -> String` and `decode(&str) -> Result<String, LinkError>`, with `miniz_oxide` for DEFLATE and base64url written out. Studio reaches it through wasm, and the CLI through `shawline link <file>`, which prints the Pages URL with the fragment | One encoder for every surface, checked by one corpus stage. The browser's `CompressionStream` would be JavaScript only, and asynchronous. A reader who stays in the CLI or VS Code can share too. |
| A link that can't be read | Opens nothing and overwrites nothing. The note names the cause and a next step: a newer version ("This link was made in a newer format (v2) than this Shawline reads. Open it with the latest Shawline, or ask for the sheet’s text."), a damaged payload ("This link is damaged: part of it is missing or changed. Ask for the link again, or for the sheet’s text."), or one too large. The messages are `LinkError`'s, the same in Studio and the CLI, so they name no surface | Every refusal names its rule and a next step (Decisions, Reader). |
| Your sheets | A new kind of slot beside the examples. **New sheet** in the picker opens an empty one. An opened link becomes a sheet of its own, named by a hash of its text, so the same link opened again reopens it, edits included. The picker lists them under **Yours**, each labelled by its first definition's name and reading (`·𐑛𐑳𐑚𐑩𐑤 dubəl`), or "Untitled sheet". **Remove sheet**, with a confirmation, takes Reset's place for them. Example slots don't change | Chosen by the user. Sharing your own drawing needs a place for it that isn't an edited example. |
| The link and the address bar | **Share** copies the link and says how long it is. The address bar keeps naming the open slot (`#03-double`, `#yours-…`), so a reload returns to it. Once a `#v1.` link has opened, the address becomes its sheet's slot | Sharing is a deliberate act, and a reload keeps the draft model it has today. An address that tracked every edit would also mean a 1,000-character address bar while drawing. |
| Clipboard refused | The link shows in a selected field, with "Copy it from here" | Clipboard access can be refused, and the link is still the thing being shared. |
| Poster | `shawline_render::poster(&Grid, &Diagram, Option<&GlossLayout>, &Poster) -> String`, the analysis passed in as `render_with` takes it, and `cell_mm(&Grid, glossed, &Poster)`: an SVG whose width and height are in mm, for A4, A3 or Letter, in whichever orientation gives the larger cell. 15 mm margins. A title band at the top holds each definition's name drawn by the glyph pen with its reading beneath, and a colophon at the foot says "drawn in ·𐑖𐑷𐑤𐑲𐑯", the name drawn by the glyph pen with its reading beneath (chosen by the user at the wave 1 gate: the reading hand has no capitals). The drawing is scaled to fit, at most 8 mm per cell width, in the given theme, with readings or without | Chosen by the user. The glyph pen keeps the poster font-free and in the renderer's hand. The cap keeps `01-hello` from turning into a billboard. |
| The poster's title | The caller passes the names, `Doc::definition_names()` (lead, `shawline-doc`), in sheet order. The poster draws each with its namer dot and its reading (`shawline_word::reading`) beneath, leaving out `𐑥𐑱𐑯` unless it is the only one | The sheet is parsed once, by `Doc`. `𐑥𐑱𐑯` is the harness on most sheets, not what the sheet is about. |
| PDF | No PDF library. Studio's **Print** opens the poster alone with a matching `@page` size, and the browser's dialog saves a PDF. The CLI writes SVG only | Chosen by the user with the paper page. An SVG sized in mm prints exactly. |
| Too small to read | Below 2 mm per cell, the Poster dialog says the letters will be hard to read and suggests A3. It still exports | `gray-code` comes out at 1.2 mm on A4. |
| Gallery | **Gallery** opens a grid of cards. Each shows its drawing, rendered when the gallery opens in the current theme and Readings setting, its label, and one line on what it does. One click opens it as the picker would. The picker stays | Chosen by the user. |
| Gallery content | `playground/gallery.json`, in teaching order: each valid corpus program by number, then `examples/`, as `{ "sheet": "03-double", "line": "…" }`. The lead writes the lines. `build.sh` copies `examples/*.shaw` beside the corpus programs | The corpus is lead-owned, and a comment row in a corpus sheet would move every position in every stage. The lines are reader-facing writing, which is the lead's. |
| Words | SPEC §16 gains **link**, **poster**, **gallery** and **your sheets** | One word per concept on every surface. |

**The oracle, written first by the lead:**
- SPEC §17, the link format, and the §16 words (landed with this design);
- `shawline-share` with its signatures, `LinkError` and doc comments, and its bodies left `todo!()`;
- `corpus/links/`: fixed links for `01-hello`, `09-length`, `11-even-odd` and `gray-code`, three edge cases (empty, exactly 1 MiB, a byte-order mark with CRLF) and eleven refusals, encoded independently of `shawline-share` (Python's `zlib`). `shawline-corpus/tests/links.rs` checks that each opens as its sheet byte for byte or fails with the error its name gives, and that every corpus program and every `examples/` sheet survives `decode(encode(text))`. A link made today must open in every later version;
- `shawline-render/src/poster.rs` with `Poster`, `Paper`, the three sizes in millimetres, and the signatures of `poster` and `cell_mm`. A `poster.svg` stage (A4, light, with readings), registered now. Its files for `01-hello` and `11-even-odd` are created and blessed at the wave 1 gate, after the user has looked at the posters (Principle 6). Until then no file exists, so the stage never runs an unwritten body;
- `Doc::definition_names()`;
- `playground/gallery.json`, with every line written.

**Contracts landed** ✅ (2026-11-22). `shawline-share` and `poster.rs` hold signatures with `todo!()` bodies, and `Doc::definition_names` is written and tested. Every fixture was checked against a strict reference decoder written from SPEC §17. Until S lands, `tests/links.rs` is the one failing test in the workspace, as expected. S, R and W1 can start.

**Wave 1: the pieces** ✅ (three agents at once; the gate record is in HISTORY.md):
- **S** owns `shawline-share`: the codec, its errors and their messages, and unit tests for damaged, truncated, oversized and unknown-version links. Oracle: `cargo test -p shawline-share` and `cargo test -p shawline-corpus --test links`.
- **R** owns `shawline-render`: `poster`. Unit tests check page sizes, orientation, the cell cap, and that the title band, the drawing and the colophon don't overlap. `resvg` previews of the two corpus posters, light and dark, go into the report for the gate.
- **W1** owns `shawline-wasm` and `playground/`: your sheets (New sheet, the Yours group, labels, Remove sheet, storage in `drafts.js`), the gallery from `gallery.json`, and `examples/` in `build.sh`. Node checks: every gallery entry opens, your sheets survive a reload, and removing one leaves the examples' drafts alone.

**Wave 1 gate** ✅ (lead): merge; `shawline link` and `shawline poster [--dark] [--plain] [--paper a4|a3|letter]` in the CLI; the user looks at the two posters before `poster.svg` is blessed; Studio republished with `scripts/publish-pages`.

**Wave 2: Studio shares** ✅ (one agent; the gate record is in HISTORY.md):
- **W2** owns `shawline-wasm` and `playground/`: wasm exports for `encode`, `decode`, `poster` and `definition_names`; Share and its clipboard fallback; opening a `#v1.` link into your sheets, with the three refusals; the Poster dialog (paper, the too-small warning, Download SVG and Print). Node checks: every `corpus/links/` fixture opens as a sheet of yours, and the same link twice gives one sheet.

**Gate** (P12's): workspace tests and clippy on host and wasm, the Node checks, and Studio at 320 px and 1,024 px for every new control. Then the lead publishes to Pages, opens the live Studio in the browser pane, and opens there a link made by the local CLI; that much is done (HISTORY.md, "P12 wave 2"). Then the user's pass, which is also the first playtest of everything since P10:
1. build `03-double` with the keyboard alone, and it runs 42;
2. repair each of the 18 codes in the repair table, twelve in one click and six through "Fix…";
3. extract a node and its constant from `11-even-odd`'s default arm, and the output stays 0 and 1;
4. draw a definition with the Box tool;
5. in VS Code, point at `{ } Shawline` in the status bar and read the server's state, then apply the quick fix on `unused-input.shaw`'s warning, and the warning goes;
6. draw a sheet of your own, share it as a link, open the link in another browser, and print it as a poster.

Faults found in 1 to 5 are fixed in P12 if they're small, and otherwise go to the backlog with their steps.

### Automatic layout: Tidy, `fmt --relayout` and Inline (lead, before P13)

**Goal:** from a program's graph to a clean canonical drawing. `shawline fmt --relayout` redraws a sheet, Studio's **Tidy** does the same as one undo step with a preview, and **Inline** is the inverse of Make definition (`Edit::Extract`). Chosen by the user on 22 December, to run overnight ahead of P13, which stays as planned.

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Where it lives | A new crate, `shawline-layout`, over the AST: `relayout(&Doc)`, `inline(&Doc, Pos)` and `draw(&Sheet, &[Comment])`. The router moved out of `shawline-edit` into `shawline-route`, which both use | Layout draws directly rather than replaying Studio's edits, so `shawline-edit` can call it (Tidy, Inline) without a cycle. One router keeps wires looking the same whoever draws them. |
| Algorithm | Layered (Sugiyama): parameters in layer 0, each item one layer right of its latest source, a source with no inputs pulled up to just before its first consumer (a result counts), results last. A switch whose other inputs come from earlier layers sits in its selector source's layer, right under it, so the selector drops straight into the ▼. A wire that spans layers holds a row in each (a dummy). Barycentre sweeps order each layer; rows come from difference constraints solved by Bellman-Ford, then wires are straightened by moving closed sets of rows, the drawing is compacted upward, and sets of rows settle toward the wires they bend to. Columns give each channel room for its jogs, and a channel nobody bends in is two cells. Switches are laid out bottom-up, each arm as a scope of its own. A constant with one arrowhead sits right before it (`0 ─▶`) | The standard method for dataflow drawings, and every step is deterministic. |
| Evaluation order | Kept exactly. Every pair whose order SPEC §10's tie-break decides becomes a constraint on row-major word positions: the item taken must come before every other item ready then, and so must each constant it is the first consumer of. If the crossing-minimised order can't meet them, the layers are ordered by evaluation order, which always can | Which runtime error a run reports first follows evaluation order (SPEC §10), so a drawing that reorders nodes changes the program. P13's step-through shows the order. |
| What "the same program" means | `equiv::same_program`: the IR compared with every position erased, wire by wire, port by port and in evaluation order, with constants folded into their uses. A runtime error compares by its code and the node it maps to, since `.out` files record positions | Constants are placed by layout, and their place is invisible to the program. |
| Checks before a drawing is returned | The drawing goes through the formatter, which straightens any wire the router took around a border's clearance. Then it must have no errors, be canonical (`fmt` leaves it as it is), be the same program, keep every word, port name and node's form in evaluation order, and keep every comment. Otherwise a wider spacing is tried, twice, and then the sheet is refused as a fault. A wire that finds no path rips up the definition's wiring and is routed first, up to eight times, and then loosens only its own definition | Layout never hands back a drawing it hasn't checked. The formatter is the definition of canonical, so its straightening is the last step rather than a second router. |
| Nothing of where it was drawn | Each definition is renumbered before it is laid out: items in evaluation order, each constant right before its first consumer, one wire per source. So laying out a drawing again gives the same drawing, and Tidy on a tidy sheet says so | Found by the audit: ties broken by where the input's nodes were made Tidy twice give two drawings. |
| Lints | Held to L001–L006 on corpus and example sheets. Generated sheets are held to zero errors, canonical form and the same program only | Some random programs can't meet the bends and crossings thresholds in any drawing. |
| Tight wires | Left alone (the Backlog row stays). The router is shared, not changed | Chosen by the user earlier (`docs/PLAN.md` Backlog). |
| The corpus | Not rewritten. Hand-drawn sheets stay as drawn; the layout is judged against them in the gallery | Composition is the authored art (Decisions, Formatter). |
| Comments | A comment between definitions stays above the definition below it, and one beside a definition's box stays above that definition. A comment inside a definition gets a row of its own right above the node nearest it in the hand drawing, or the top of the body when that node is a switch, whose selector comes down from above, or when text to its right on its row would join it. Rows of comments in one column are one block, describing the node right below its last row; a block two or more rows above every node is at the top of the body | A comment describes what it sits beside, and reads back the same way, so relayout is a fixed point. Corpus sheets have no comments inside definitions, so unit tests and the generated sweep (which adds comments) cover it. |
| Inline | Works on the canonical form of the sheet, the cell carried over from the text shown. It splices the called body into the caller's graph, redraws only the caller with the layout, and removes the called definition when nothing else calls it (never `·𐑥𐑱𐑯`). Comments go with their nodes; those beside a redrawn box go on lines of their own. An inline node left with no wire out becomes a box. Refused on a primitive or anything that isn't a call of a definition on the sheet, when another definition shares the rows it replaces (the caller's, or those of the definition it removes), or when the caller would pass the limits. Checked against an oracle that substitutes the body in the IR | A body rarely fits where its node was, so the caller is redrawn; the rest of the sheet keeps its placement. |
| Off the main thread | Beside the workers that run and trace, Studio has one for Tidy and Inline and one for the fixes a sheet is offered. The fixes are tried after each pause in typing, and the list of diagnostics waits for them, two seconds at most, so that its buttons come with its rows. Tidy and Inline are worked out one at a time. The text and the edit go in, and the new text or the refusal comes back. The map stays behind, since a redrawn sheet's map finds no part. Stop, Escape, undo, a changed text or another sheet ends the job by ending its worker. A new drawing goes in by itself only when the reader has pressed no key and clicked nothing since asking. Otherwise it is kept and said to be ready, and the next press puts it in at once. A changed text drops it | A layout of the largest sheets takes a second or more, and trying their fixes half a second after every pause in typing. A wasm call on the page can't be interrupted. Ending the worker also gives its memory back, which a page never does. A drawing that lands in the middle of something else is worse than a second press. The write stays on the page: on 252 nodes about 0.3 s in Chrome and 1.6 s in WebKit, mostly the browser's own undoable insertion. |
| Visual review | Agents look at rendered before/after sheets, name the ugly ones and say why, and the engine is improved from that. The user judges last, from the gallery | Chosen by the user for this campaign, over Principle 6's rule that no agent is asked about looks. |

**Limits.** 48 nodes in a definition or arm, 400 in a sheet, switches 6 deep (`shawline-layout/src/lib.rs`). The refusal names the limit and the definition: past a definition's limits it suggests Make definition, past the sheet's total, moving definitions to another sheet. Inline holds only the caller, the one definition it draws, to the limits, so it works on a sheet past the total.

### P13: Studio Phase 3, the toy layer

**Goal,** from the Studio doc's roadmap: a first-time player solves three challenges without help.

**What exists today** (`58ef1f5`):
- **Links and posters exist** (`shawline-share`, SPEC §17). A sheet's UTF-8 text travels byte for byte in a `#v1.` fragment, and `playground/` already loads sheets from JSON (`gallery.json`).
- **Lints and routing metrics exist** (`shawline-fmt::lint`, `L001`–`L006`; bends and crossings are already counted by the linter).
- **Tracing exists** (`shawline-vm/src/trace.rs`, `shawline-ir/src/trace.rs`, `Doc::trace`). `run_traced` records first-activation values for Studio's live value badges, and `step_through` / `step_trace` (below) add full SPEC §10 step-by-step execution events, switch untaken-arm reasons, and bounded step/event caps.
- **No challenge format or unlock state exists yet.** Studio opens examples, `gallery.json`, and `yours-…` sheets in browser storage (`drafts.js`).

**Decisions.**

| Decision | Choice | Rationale |
|---|---|---|
| Storage location | A new root directory, `challenges/`, with `challenges/LICENSE` (CC BY 4.0, matching `corpus/` and `examples/`). `corpus/` stays strictly the language oracle | Challenges carry starter sheets, locked harnesses, test tables, unlock rules, and histogram baselines. Keeping them out of `corpus/` avoids polluting language stages while letting a dedicated test check every challenge's reference solution against its test table. |
| Challenge file format | Pairs of `challenges/<nn>-<slug>.shaw` (the canonical starter sheet with the locked `·𐑥𐑱𐑯` harness and an empty target definition box) and `challenges/<nn>-<slug>.json`: `{ id, title, prompt, definition, inputs, outputs, unlock_after, allowed, tests: [{ inputs, expected }], reference, step_cap, histograms }` (`histograms` optional baseline buckets). `challenges/index.json` lists teaching order | The starter `.shaw` stays valid grid text that opens in Studio, the CLI, and VS Code unchanged, and JSON matches `playground/gallery.json` with zero new workspace dependencies for Studio. Values in `tests` use SPEC §9's printed form and compare with `shawline_vm::equal`. |
| Locked `·𐑥𐑱𐑯` harness and fixed ports | The starter sheet contains `·𐑥𐑱𐑯` and the target definition box with fixed title, rounded border, input port arrowheads/names, and output port arrowheads/names. Before grading, the grader checks that `·𐑥𐑱𐑯`'s structure and the target definition's signature (name, input/output port order and names) match the starter sheet, and that only primitives in `allowed` (plus `𐑯𐑦𐑤`, literals, switches, and helper definitions) are used. Studio rejects edits outside the target definition's interior | Editing only the interior keeps the puzzle about dataflow design, not rewriting the test harness. Checking structure rather than character offsets lets players widen or grow the target definition cleanly with `make_room` without breaking the lock. |
| Input / expected-output test table | Each row in `tests` substitutes its `inputs` as constants on `·𐑥𐑱𐑯`'s wires into the target definition, runs the resulting module under `shawline_vm::step_through` with `step_cap`, and compares outputs top to bottom with `shawline_vm::equal`. A runtime error fails that row and reports its code and position | Structural equality avoids derived `==` stack overflow on long lists (SPEC §9). Instantiating `·𐑥𐑱𐑯` per row reuses the ordinary VM and checker with no special-case calling convention. |
| Three scoring histograms | Scored only after every test row passes, shown as raw counts beside bucketed histograms (never a letter grade): (1) **cells used** — non-space, non-comment cells inside the target definition's interior (borders and locked harness excluded); (2) **VM steps** — total `StepTrace::steps` executed across all test rows; (3) **beauty** — tuple `(lints, bends, crossings)` inside the target definition, counted from `shawline-fmt`'s `L001`–`L006` warnings, wire bends between source and arrowhead, and `┼` crossings. The primary histogram plots `lints + bends + crossings` and displays the three-part breakdown beside it | Every metric is already measured by the linter, router, or VM (Risks, below). Excluding comments keeps documentation free; reporting raw counts beside histograms lets players trade cells, speed, and cleanliness against each other. |
| Mirror-pair unlock progression | Play starts with `𐑐` (add) alone (plus `𐑯𐑦𐑤`, literals, switches, and helper definitions). Each solved challenge unlocks the next primitive or mirror pair across all 9 SPEC §9 pairs, with the first three solvable by a brand-new player without help: (1) `01-double` (`𐑐`) → unlocks `𐑚` (sub), completing `𐑐`/`𐑚`; (2) `02-difference` (`𐑐`, `𐑚`) → unlocks `𐑑`/`𐑛` (mul/div); (3) `03-remainder` (`𐑐`, `𐑚`, `𐑑`, `𐑛`) → unlocks `𐑤`/`𐑮` (less/more) and `𐑦`/`𐑰` (same/differ); (4) `04-clamp` → unlocks `𐑥`/`𐑯` (min/max) and `𐑟`/`𐑕` (cons/uncons); (5) `05-reverse-list` → unlocks `𐑒`/`𐑜` (pair/unpair); (6) `06-sum-evens` → unlocks `𐑗`/`𐑡` (chop/join); (7) `07-palindrome` → unlocks `𐑖`/`𐑠` (show/read). Progress stays in browser storage beside `drafts.js`; **Sandbox** keeps all 18 primitives unlocked outside challenge mode | Shape follows meaning becomes the progression, and every challenge is solvable strictly inside its unlocked set (for example, `02-difference` needs no `𐑤`, unlike `abs`). Players can always experiment freely in Sandbox or jump between solved sheets. |
| Challenge transport as a P12 link | Built-in challenges open at `#challenge-<id>` (mirroring `#03-double`). A player's starter sheet or solution travels verbatim as a standard `#v1.` P12 link (SPEC §17, unchanged). Sharing a custom challenge bundle (starter sheet + locked harness + test table + allowed set) reserves `#v2.` beside `v1.` — raw DEFLATE + base64url of a UTF-8 JSON manifest whose `sheet` field holds exact `.shaw` text, subject to the same 1 MiB decoded cap | Keeps `v1.` immutable and 100% compatible with existing sheets and CLI `shawline link` (SPEC §17). A `#v1.` link always opens in Studio even without challenge mode; `#v2.` travels cleanly without a server when user-authored challenges land. |
| Step-through trace contract | `shawline-vm/src/trace.rs` exposes `step_through(&Module, steps, max_events) -> StepTrace` (`StepEvent`, `StepKind`, `StopReason`, `MAX_TRACE_EVENTS`) alongside `run_traced`, executing in exact SPEC §10 evaluation order (keeping `depth` flat on `TailCall`, recording `Guard` checks with explicit untaken-arm reasons such as `"guard 1, selector 0"`, and stopping deterministically at `steps` and capping `events` at `max_events` with `truncated`). `shawline-ir/src/trace.rs` exposes `step_trace(&Sheet, &Program, steps, max_events) -> SheetStepTrace` (`SheetStep::{WireToken, NodeEval, CallEnter, CallReturn, SwitchEval}`, `UntakenArm`) alongside `SheetTrace`, and `shawline-doc` exposes `Doc::step_trace` | Existing live value badges (`run_traced` / `SheetTrace` / `Doc::trace`) stay intact and zero-cost when off. Step-through animates tokens along `Diagram::wires`, lights nodes as they run, shows constant stack depth on tail calls, and dims untaken switch arms labelled with why (SPEC §10). |
| Bounded determinism | `steps` bounds VM instructions executed (`stopped: true`, `stop_reason: Some(StopReason::StepLimit)`), `max_events` bounds recorded events (`truncated: true`), and `Limits::SPEC` (`R007`–`R009`) remains enforced on every step. Guard values in untaken-arm reasons are formatted through `show(v, 32)` | Cyclic or non-terminating programs and huge shared DAGs can never hang or OOM Studio's worker or a grader run. |

**Oracle first (when P13 implementation starts):**
- Step-through trace contract landed in `shawline-vm`, `shawline-ir`, and `shawline-doc` (done with this design pass).
- `challenges/LICENSE`, `challenges/index.json`, and the initial three challenges (`01-double`, `02-difference`, `03-remainder`) plus `04`–`07` with reference solutions verified by a capped test runner (`scripts/capped`) that runs every challenge's reference solution against its test table and confirms it uses only `allowed` primitives.
- `shawline-share` keeps `v1.` unchanged and adds `v2.` manifest codec only when custom challenge sharing starts (wave 3).
- Studio adds: challenge picker & unlock persistence, locked harness editing guard, three-histogram result panel, and step-through playback controls driven by `Doc::step_trace` in the trace worker.

**Waves:**
- **Wave 1 (challenges + grader):** `challenges/` pack (01–03 first, then 04–07) and pure-Rust grading helper (signature/harness check, `step_through` test runner, cells/steps/beauty scorer) with capped unit tests.
- **Wave 2 (Studio toy UI + step-through):** wasm binding for `step_trace`, step-through animation (wire tokens, active node highlight, dimmed untaken switch arms with reason labels), challenge mode UI (locked harness, unlock progression, three histograms), and `#challenge-<id>` routing.
- **Wave 3 (optional custom challenges):** `#v2.` link codec in `shawline-share` (SPEC §17) and authoring/export UI.

**Gate:** a first-time player solves `01`–`03` without help; every reference solution passes every test row strictly within its `allowed` set under `scripts/capped`; a non-terminating player sheet stops cleanly at `step_cap` with `stopped: true` and zero hang; workspace tests, clippy (host + wasm), and Node checks pass.

## Backlog

Not scheduled. Each was found or set aside at a gate. HISTORY.md has the context.

| Item | Why it waits |
|---|---|
| The router's tight wires (`│0`, a re-routed wire hugging a moved node) | The user chose to keep them, since changing the router rewrites many corpus files. Automatic layout shares the router and leaves them as they are. |
| Dragging a wire's segments or bends, the knife, free typing on the canvas, copying as text | Outside Phase 2's chosen scope. The text pane covers free typing. |
| Sound, off by default: each primitive has a soft tone, with mirror pairs a fixed interval apart, so a running program is faintly audible | Moved out of Phase 3 by the user (HISTORY.md, consolidation after P11). It needs step-through's timing (P13). |
| A text outline of the drawing for screen readers | The drawing has a role and a name but no text equivalent of its boxes and wires. Its own design question, after touch. |
| One position search in `shawline-edit` (done: `search::first_fit`) | Unified across `make_room`, `place_connected`, and `feed`. |
| A constant that grows leftwards can end up against a border (`│21`) | Canonical, only tight. |
| "An arm starts at a cell of a switch's left border" after a successful `+ arm` | Seen once at the wave 2 gate and never reproduced. Record the steps if it comes back. |
| CLI messages that name a next step (done: `G003` Latin runs, `C005`, `--version`, `--help`) | Landed across `shawline-grid`, `shawline-ir`, and `shawline-cli`. |
| Words that drift from SPEC §16: the extension's `shawline.gloss` setting (§16 says readings), three names for the typing switch across Studio, the extension and its status item, "program" where §16 says sheet | Found by the polish audit (P12.0, HISTORY.md). Renaming a setting needs a migration for anyone who set it. |
| Releases: one version across the workspace (`0.0.1`) and the extension (`0.1.0`), tags, a changelog drawn from HISTORY.md, the extension on the Marketplace and Open VSX with the language server bundled per platform | Found by the polish audit (P12.0, HISTORY.md). Studio is the front door, and a published extension needs per-platform server builds. |
| Room for the drawing at 1,024 × 768 with the tour open: the header and the tour take 270 px, and the run state and inspector line under the drawing another 70 px, leaving the drawing about 200 px | Found at P12.0's gate. Larger windows have room. A one-row header or a tour folded into the drawing pane's head is a layout decision of its own. |
| More primitives | The remaining single letters are reserved, and each pair is assigned as a pair (SPEC §9). |
| An English → Shavian dictionary | An optional extra beside the keys (Decisions). |

## Risks

| Risk | Mitigation |
|---|---|
| Editor line spacing leaves gaps in box drawing | The font has no line gap, with ascender + descender equal to the cell height; the docs recommend line-height 1.0. The SVG renderer is unaffected. |
| Terminals and editors fall back to other fonts for Shavian, breaking the grid | The closed repertoire means Shawline Mono covers everything; setup docs say to set it for `.shaw` files. |
| ASCII joints (`+ . '`) join an unrelated neighbouring stroke | SPEC §3: keep ASCII joints one cell from strokes they shouldn't meet. Canonical glyphs can't mis-join, and the formatter converts sketches to canonical form. |
| A large sheet makes a link too long for some places it's pasted | Measured: 1,048 characters for `gray-code`, the largest sheet there is. Share says each link's length, and pasting the text itself always works. |
| An old link stops opening | The fragment carries its version, a new version is added beside `v1` and never replaces it (SPEC §17), and the `link` stage's fixed links must keep decoding. |
| A published Studio goes stale behind `main`, or a publish breaks it | `scripts/publish-pages` is run at each gate that changes Studio. Every publish ends with `scripts/check-pages`, which opens the live Studio in headless Chrome at 1,024 and 320 px and runs `03-double`, and the gate's smoke test opens the live site by hand. |
| `write-fonts` API churn | Pin the version. Fallback: emit a UFO and build it with `fontmake`. |
| Glosses crowd the drawing | Readings in glyphs half a cell wide are usually narrower than their word. A gloss that doesn't fit is dropped rather than squeezed in (P9), and the layer turns off with one switch. |
| No suitably licensed English → Shavian lexicon | v1 transliteration needs no dictionary (SPEC §13). |
| A challenge's beauty score feels arbitrary | It counts only what the linter and router already measure (lint warnings, bends, crossings), shown as a histogram beside other solutions rather than as a grade. |
| Making room moves the author's work | Only on request, as one undo step, and only by whole rows and columns, which keep every relative placement. |
| Tail-call detection through switch arms | Defined in SPEC §10; B5 tests it directly and A4 tests constant-stack execution from `.shawasm`. |
