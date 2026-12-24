// The Shawline playground: an editor, a live drawing, diagnostics, and a
// Run button. All language work happens in the wasm package; this file only
// wires it to the page.
import init, {
  Doc, table, apply as applyEdit, cell_of_offset, offset_of_cell,
  Transliterator, annotate, reading, keys as keysOf, panic_message, port_names,
  encode as encodeLink, decode as decodeLink, link_text_limit, legible_cell_mm,
} from "./pkg/shawline_wasm.js";
import { Tour, TOUR_EXAMPLE } from "./tour.js";
import { Store, TOUR_SLOT, isYours, sheetLabel } from "./drafts.js";
import { Gallery } from "./gallery.js";
import { admitLink, linkTo, copiedNote, tooLongToShare, openedNote } from "./links.js";
import { PosterDialog, PAPERS } from "./poster.js";
import { Docs } from "./docs.js";
import { Flight } from "./flight.js";
import { Layer } from "./layer.js";
import {
  Studio, KEYS, SCRUB_PX, readView, badgeCell, anchorOf, sameTarget, keyOf, same, sourceAt, sinkAt, wireAt, boxAt,
  portSpot, switchLike, portCounts, BoxTool, Marquee, Ghost, partAt, partsIn,
} from "./studio.js";
import { Choices, offer, placing } from "./palette.js";
import {
  ZOOM_STEP, clampZoom, defaultZoom, fitZoom, zoomAbout, cellUnder, sheetExtent, sheetBox, undrawable,
  edgeScrollStep,
  EDGE_PX,
} from "./view.js";

// The page and its files are published apart (scripts/publish-pages), so a file
// built beside this module is found from the module, not from the page.
const asset = (path) => new URL(path, import.meta.url);
/** Runs, traces, layouts and fixes each have a worker of their own (worker.js). */
const spawn = () => new Worker(asset("worker.js"), { type: "module" });
const $ = (id) => document.getElementById(id);
const editor = $("editor");
const marks = $("marks");
const drawing = $("drawing");
const problems = $("problems");
const output = $("output");
const runButton = $("run");
const translit = $("translit");
const readings = $("readings");
const examples = $("examples");
const values = $("values");
const traceState = $("trace-status");
const statusLine = $("drawing-status");
const runState = $("run-state");
const drawingHead = runState.parentElement;
const runFoot = $("run-foot");
const resetButton = $("reset");
const removeSheetButton = $("remove-sheet");
const tour = new Tour($("tour"), () => showOverlays(), (text) => layer.message(text));
const RUN_LIMIT_MS = 10_000;
/** Wide enough for the panes side by side, each scrolling inside itself and
 * fitted to the window (style.css, PLAN P12.0). Narrower, they stack and
 * the page scrolls. */
const fitted = matchMedia("(min-width: 901px)");

/** The gloss layer (layer.js), made once the wasm package has loaded. */
let layer;

const store = new Store((() => {
  // Reading `localStorage` itself throws where storage is disabled.
  try {
    return localStorage;
  } catch {
    return null;
  }
})());
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

// Positions are cells, as in every Shawline dump, but the textarea counts
// UTF-16 units: wasm converts between them (`cell_of_offset`,
// `offset_of_cell`), byte-order mark and surrogate pairs included.

const isHigh = (unit) => unit >= 0xd800 && unit <= 0xdbff;
const isLow = (unit) => unit >= 0xdc00 && unit <= 0xdfff;

// A leading byte-order mark isn't a cell (shawline-grid skips it).
const BOM = "﻿";

/** The text's rows, without a leading byte-order mark. */
const rowsOf = (text) => (text.startsWith(BOM) ? text.slice(1) : text).split("\n");

/** Puts the caret at a cell, or selects the cell itself. */
function jumpTo({ row, col }, select = true) {
  const text = editor.value;
  const at = offset_of_cell(text, row, col);
  const end = select && at < text.length && text[at] !== "\n" ? offset_of_cell(text, row, col + 1) : at;
  editor.focus({ preventScroll: true });
  editor.setSelectionRange(at, end);
  const cell = parseFloat(getComputedStyle(editor).fontSize);
  const box = editor.parentElement;
  box.scrollLeft = Math.max(0, (col * cell) / 2 - box.clientWidth / 2);
  const behavior = reducedMotion.matches ? "auto" : "smooth";
  if (fitted.matches) {
    const top = row * cell;
    if (top < box.scrollTop || top > box.scrollTop + box.clientHeight - cell) {
      box.scrollTo({ top: Math.max(0, top - box.clientHeight / 3), behavior });
    }
    return;
  }
  const top = editor.getBoundingClientRect().top + row * cell;
  if (top < 0 || top > innerHeight - cell) scrollBy({ top: top - innerHeight / 3, behavior });
}

/** Replaces the selection, keeping the browser's undo history where it can. */
function insertText(text) {
  const done = text
    ? document.execCommand("insertText", false, text)
    : document.execCommand("delete");
  if (!done) {
    editor.setRangeText(text, editor.selectionStart, editor.selectionEnd, "end");
    changed();
  }
}

/**
 * Replaces the whole text as edits the browser can undo, touching only the
 * span that differs. Chrome's redo of an insert over a span ending at the
 * text's final newline drops the first inserted line, so such a span is
 * replaced short of that newline, which goes in a second step.
 */
function replaceAll(text) {
  const old = editor.value;
  const n = Math.min(old.length, text.length);
  let from = 0;
  while (from < n && old[from] === text[from]) from++;
  // Never split a Shavian letter's surrogate pair.
  if (from > 0 && isHigh(old.charCodeAt(from - 1))) from--;
  let kept = 0;
  while (kept < n - from && old[old.length - 1 - kept] === text[text.length - 1 - kept]) kept++;
  if (kept > 0 && isLow(old.charCodeAt(old.length - kept))) kept--;
  const to = old.length - kept;
  const insert = text.slice(from, text.length - kept);
  const trailing = insert && to > from && to === old.length && old.endsWith("\n");
  editor.focus({ preventScroll: true });
  editor.setSelectionRange(from, trailing ? to - 1 : to);
  replacing = true;
  if (insert || from !== to) insertText(insert);
  if (trailing) {
    editor.setSelectionRange(editor.value.length - 1, editor.value.length);
    insertText("");
  }
  replacing = false;
  if (editor.value !== old) changed();
}

// Transliteration (SPEC §13). Keys go through the wasm Transliterator, which
// says how many letters to take back and what to write instead: `t` shows
// 𐑑, then `h` turns it into 𐑔. Only word runs are transliterated, which
// matters for `v` alone: inside a word it is 𐑝, elsewhere the ▼ fallback.

let trans;
let keys;
let expectedCaret = -1;
let afterSeparator = false;

function settle() {
  trans?.reset();
  afterSeparator = false;
}

function inWord(at) {
  if (afterSeparator) return true;
  const text = editor.value;
  const cp = at >= 2 && isLow(text.charCodeAt(at - 1)) ? text.codePointAt(at - 2) : text.charCodeAt(at - 1);
  return (cp >= 0x10450 && cp <= 0x1047f) || cp === 0xb7;
}

editor.addEventListener("beforeinput", (e) => {
  const key = /^[A-Z]$/.test(e.data) ? e.data.toLowerCase() : e.data;
  const { selectionStart: start, selectionEnd: end } = editor;
  if (start !== expectedCaret || start !== end) settle();
  if (!translit.checked || e.inputType !== "insertText" || e.isComposing || !keys?.has(key) ||
      (key === "v" && !inWord(start))) {
    settle();
    return;
  }
  e.preventDefault();
  const edit = trans.push(key);
  afterSeparator = key === "/";
  let from = start;
  for (let i = 0; i < edit.delete; i++) from -= isLow(editor.value.charCodeAt(from - 1)) ? 2 : 1;
  editor.setSelectionRange(from, end);
  if (edit.insert || from !== end) insertText(edit.insert);
  expectedCaret = editor.selectionStart;
});

translit.addEventListener("change", () => {
  store.set("translit", translit.checked);
  settle();
});

/** One transliterator for the drawing's text fields, only one of which has focus at a time. */
let fieldTrans;

/**
 * Transliterates keys typed into one of the drawing's text fields (the
 * inspector's, or one opened in place) as the editor does, while the
 * switch is on, so a name is typed by its keys. A field holds one word, so
 * every key is inside it.
 */
function transliterating(input) {
  let expected = -1;
  input.addEventListener("focus", () => fieldTrans?.reset());
  input.addEventListener("beforeinput", (e) => {
    const key = /^[A-Z]$/.test(e.data) ? e.data.toLowerCase() : e.data;
    const { selectionStart: start, selectionEnd: end } = input;
    if (start !== expected || start !== end) fieldTrans?.reset();
    if (!fieldTrans || !translit.checked || e.inputType !== "insertText" || e.isComposing || !keys?.has(key)) {
      fieldTrans?.reset();
      return;
    }
    e.preventDefault();
    const edit = fieldTrans.push(key);
    let from = start;
    for (let i = 0; i < edit.delete; i++) from -= isLow(input.value.charCodeAt(from - 1)) ? 2 : 1;
    input.setRangeText(edit.insert, from, end, "end");
    expected = input.selectionStart;
  });
  return input;
}

// The gloss layer (PLAN P9): readings under every word and in messages, on
// by default. Holding Alt by itself flips it until Alt comes up; any other
// key ends that, so Option-typing never flashes it. Window listeners in the
// capture phase see every key, whatever has focus and whatever stops it.

readings.addEventListener("change", () => {
  store.set("readings", readings.checked);
  layer.set(readings.checked);
});
addEventListener("keydown", (e) => layer?.keydown(e), { capture: true });
addEventListener("keyup", (e) => layer?.keyup(e), { capture: true });
for (const type of ["pointerdown", "pointermove"]) addEventListener(type, (e) => layer?.pointer(e), { capture: true });
addEventListener("blur", () => layer?.cancel());
document.addEventListener("visibilitychange", () => layer?.cancel());

/**
 * Shows everything again as the layer now shows it: the drawing at its new
 * pitch, with whatever drag is under way, and every message.
 */
function relayer() {
  layer.resay(document);
  drawing.querySelectorAll(".refusal").forEach((n) => n.remove());
  if (drag?.view) drawSheet(drag.cut);
  else showDrawing();
  if (drag) {
    if (drag.kind === "wire" || drag.kind === "sink" || (drag.kind === "branch" && drag.view)) glow();
    if (drag.at && drag.kind === "box") showGhost();
    else if (drag.kind === "tool") showRect();
    else if (drag.kind === "marquee") showMarquee();
    else if (drag.at && ["wire", "sink", "branch"].includes(drag.kind)) showPath();
  }
  if (menu) {
    menu.show();
    placeMenu();
  }
  showInspector();
  // A peek or a turn of the switch is what the tour's first step asks for;
  // a peek counts once it is over.
  if (layer.peeking) tour.update(current());
  else tour.looked(current());
}

// Live checking and drawing, a beat after the last keystroke.

let refreshTimer;
let shown = [];
/** Whether an undo happened since the last refresh, for the tour. */
let undoPending = false;
let storageWarned = false;
/**
 * The editor's revision, counted up on every change to its text. Run's
 * output keeps the one it ran.
 */
let rev = 0;

const docs = new Docs((text) => new Doc(text));
/** The editor's revision, read once and shared by everything that asks. */
const doc = () => docs.get(editor.value);

/**
 * Set while `replaceAll` writes. A browser can send an `input` event for
 * each line of it, and they are one change.
 */
let replacing = false;

function changed() {
  if (replacing) return;
  rev++;
  const lines = editor.value.split("\n");
  // Not Math.max(...): a paste of some 100,000 lines overflows its arguments.
  const cols = lines.reduce((widest, l) => Math.max(widest, [...l].length), 0);
  editor.style.width = `${cols + 2}ch`;
  editor.style.height = `calc(${lines.length + 1}em + var(--pad))`;
  saveDraft();
  // An edit is the next action, so a refusal shown before it is stale.
  showStatus();
  withdrawRoom();
  layoutGhost?.leave();
  studio?.textChanged();
  showOutputAge();
  clearTimeout(refreshTimer);
  refreshTimer = setTimeout(refresh, 120);
}

function refresh() {
  // Reading and drawing run here, unbounded: a sheet that freezes the page
  // leaves the mark, and the next load opens the original instead.
  const marked = Boolean(slot) && store.markDrawing(slot);
  shown = doc().diagnostics();
  if (undoPending) tour.undone(current());
  else tour.update(current());
  undoPending = false;
  // A selection made on other text (an undo, typing) no longer names anything.
  if (studio && studio.selection && !studio.held && !selectionFits()) studio.select(null, { quiet: true });
  showProblems();
  showDrawing();
  scheduleTrace();
  if (isYours(slot)) {
    yoursTextLabels.set(slot, sheetLabel(doc().definition_names(), reading));
    // Renaming one sheet can number, or stop numbering, another.
    for (const [name, label] of yoursLabels()) {
      const option = optionOf(name);
      if (option) option.textContent = label;
    }
  }
  if (marked) store.unmarkDrawing();
}

/** Whether the selection still names something on the shown sheet. */
function selectionFits(target = studio.selection) {
  const view = current();
  if (target.kind === "parts") return target.parts.every((p) => selectionFits(p));
  if (target.kind === "box") {
    const { top, left, bottom, right } = target.box;
    return view.boxes.some((b) => b.top === top && b.left === left && b.bottom === bottom && b.right === right);
  }
  if (target.kind === "wire") {
    const wire = view.wires[target.wire.wire];
    return Boolean(wire) && same(wire.cells[0], target.wire.cells[0]) && wire.cells.length === target.wire.cells.length;
  }
  return sameTarget(studio.targetAt(anchorOf(target), view), target);
}

// Anything thrown and not caught (a Rust panic arrives as a bare
// RuntimeError) would otherwise leave a stale drawing and say nothing.
function showFailure(error) {
  let panic;
  try {
    panic = panic_message();
  } catch {
    // The package never loaded, so there was no panic to ask about.
  }
  const message = panic ?? String(error?.message ?? error);
  // Only what is in storage survives the reload.
  let kept = false;
  try {
    kept = slot !== null && editor.value === (store.draft(slot) ?? originals.get(baseOf(slot)));
  } catch {
    // The module stopped before declaring its slot, so nothing was saved.
  }
  const next = kept ? "Your text is saved; reload the page to continue."
    : "Copy your text before you reload the page: it isn’t saved.";
  statusLine.textContent = `Something went wrong inside Studio (${message}). ${next}`;
  statusLine.className = "drawing-status refused";
}
addEventListener("error", (e) => showFailure(e.error ?? e.message));
addEventListener("unhandledrejection", (e) => showFailure(e.reason));

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function showProblems() {
  const counts = {};
  shown.forEach((d) => (counts[d.severity] = (counts[d.severity] ?? 0) + 1));
  $("problem-count").textContent = Object.entries(counts)
    .map(([kind, n]) => `${n} ${kind}${n > 1 ? "s" : ""}`)
    .join(", ");

  // The rows wait for their Fix buttons, since one that came later would
  // move the rows below it and the drawing above. The wait is from the first
  // change not listed yet, so that typing on doesn't put it off.
  if (!shown.length || fixes.src === editor.value) showList();
  else {
    fixer.request({ kind: "repairs", src: editor.value, rev });
    listTimer ??= setTimeout(showList, FIXES_WAIT_MS);
  }
  marks.replaceChildren(
    ...shown.map((d, i) => {
      const mark = el("span", `mark ${d.severity}`);
      mark.dataset.i = i;
      mark.style.left = `${d.col}ch`;
      mark.style.top = `${d.row}em`;
      return mark;
    }),
  );
}

function problem(d, i) {
  const item = el("li", d.severity);
  item.dataset.i = i;
  // One-based, like the CLI's diagnostic report. The position is the row's
  // button, so the keyboard can jump too; its click is the row's.
  const where = `${d.row + 1}:${d.col + 1}`;
  const at = el("button", "pos", where);
  at.type = "button";
  at.setAttribute("aria-label", `Go to ${where}`);
  at.addEventListener("focus", () => highlight(i, true));
  at.addEventListener("blur", () => highlight(i, false));
  item.append(at, el("span", "code", d.code), layer.say(el("span", "message"), d.message));
  item.title = d.severity;
  item.addEventListener("click", () => jumpTo(d));
  item.addEventListener("mouseenter", () => highlight(i, true));
  item.addEventListener("mouseleave", () => highlight(i, false));
  return item;
}

// Ghost repairs (PLAN P10, Decisions: Repairs). A diagnostic with a known
// fix has a Fix button in its row, labelled as the repair says. Hovered or
// focused for a beat, it draws the repaired drawing as a ghost; pressed, it
// makes the repair as one undo step and then its follow-up. A click on the
// row still jumps to the cell.
//
// A fix is offered only when it works, so each is tried first. On a sheet of
// 250 nodes that can take half a second, so a worker does it.

const FIXES_LIMIT_MS = 20_000;
/** How long the list waits for its fixes before it is drawn without them. */
const FIXES_WAIT_MS = 2000;
let listTimer = null;
/** The last answer: the repairs a text is offered. */
let fixes = { src: null, repairs: [] };

const fixer = new Flight({
  spawn,
  limit: FIXES_LIMIT_MS,
  current: () => rev,
  // Without an answer, the list goes without Fix buttons.
  settle: (job, { repairs }) => {
    if (repairs) fixes = { src: job.src, repairs };
    showList();
  },
});

/** Draws the diagnostics' rows, with the Fix buttons the text is known to be offered. */
function showList() {
  clearTimeout(listTimer);
  listTimer = null;
  // A ghost drawn for the rows being replaced is for a text gone by.
  repairGhost?.leave();
  problems.replaceChildren(...(shown.length ? shown.map(problem) : [el("li", "clear", "Nothing to report.")]));
  // At most one repair per diagnostic, in diagnostic order.
  const offered = fixes.src === editor.value ? [...fixes.repairs] : [];
  shown.forEach((d, i) => {
    const at = offered.findIndex((r) => r.code === d.code && same(r.at, d));
    if (at >= 0) problems.children[i].append(fixButton(offered.splice(at, 1)[0], i));
  });
}

/** Made with the Studio, once the wasm package has loaded. */
let repairGhost = null;
/** Tidy's and Inline's ghost, made with the Studio. */
let layoutGhost = null;

function fixButton(repair, i) {
  const button = layer.say(el("button", "quiet fix"), repair.label);
  button.type = "button";
  const fix = repair.edit ? "Hover to see the fix drawn, press to make it" : "Press to start the fix";
  button.dataset.plainTitle = `${fix}. In the drawing, F fixes the diagnostic at the cursor.`;
  button.title = button.dataset.plainTitle;
  // Until a changed text's fixes are in, the button is for the text before.
  const fits = () => fixes.src === editor.value;
  // A repair that is all follow-up has no ghost, but takes another's away.
  const enter = () => (highlight(i, true), repairGhost.enter((done) => repair.edit && fits() && done(studio.trial(repair.edit))));
  const leave = () => (highlight(i, false), repairGhost.leave());
  button.addEventListener("pointerenter", enter);
  button.addEventListener("focus", enter);
  button.addEventListener("pointerleave", leave);
  button.addEventListener("blur", leave);
  button.addEventListener("click", (e) => {
    // The row's own click jumps to the cell in the text.
    e.stopPropagation();
    if (!fits()) return;
    repairGhost.leave();
    // A follow-up's keys (W's ] [ and Enter) are the drawing's.
    focusDrawing(false);
    studio.repair(repair);
  });
  return button;
}

function highlight(i, on) {
  document.querySelectorAll(`[data-i="${i}"]`).forEach((node) => node.classList.toggle("hot", on));
}

// Where cells sit (PLAN P10, Geometry and positions). wasm's `Geometry`
// owns cell sizes and the row pitch: `geo` at the drawing's zoom hit-tests
// pointer events, and `unit`, at zoom 1, places overlays. Overlays are drawn
// inside the rendered <svg>, in its own units, so `frame` carries `unit`'s
// pixels into them, read off the <svg>'s viewBox; a zoom then only resizes
// the <svg>.

let zoom = null;
let geo = null;
let unit = null;
let frame = { x: 0, y: 0, k: 1 };
/** The text the drawing shows. */
let drawn = null;

/**
 * Draws `src` at the drawing's zoom, glossed while the layer shows; false
 * when the text can't be read, and then the drawing and its geometry stay
 * as they were.
 */
function drawSheet(src) {
  const sheet = docs.get(src);
  const svg = sheet.render(document.documentElement.dataset.theme === "dark", layer.shown);
  if (svg === undefined) return false;
  // A new text has the room it needs past itself; what a drag reached
  // stays only while the text it reached over does.
  if (src !== drawn && !drag) reach = null;
  const kept = [...drawing.querySelectorAll(":scope > .keep")];
  drawing.innerHTML = svg;
  drawing.append(...kept);
  unit?.free();
  unit = sheet.geometry(layer.shown, 1);
  const view = drawing.querySelector("svg").viewBox.baseVal;
  const size = unit.size();
  frame = { x: view.x, y: view.y, k: view.width / size.width };
  zoom ??= defaultZoom(unit.cell_rect(0, 0, 0, 0, false, false).width);
  drawn = src;
  sizeDrawing();
  return true;
}

/**
 * The sheet the drawing offers past the text (view.js's `sheetExtent`), in
 * CSS pixels from the <svg>'s top-left corner: blank sheet to draw the
 * next box in, which hit-tests like any other.
 */
let sheet = { width: 0, height: 0 };
/** The farthest row and column a drag has reached, so the sheet grows ahead of it; null until one has. */
let reach = null;
/** Stretches the pane's scrolling to the sheet's width; its height is the pane's own. */
const sheetEnd = el("div", "sheet-end keep");
sheetEnd.setAttribute("aria-hidden", "true");
drawing.append(sheetEnd);
/** The least height of blank sheet the pane shows, in CSS pixels. */
const PANE_MIN_PX = 320;

/** Sizes the drawing for the zoom, and remakes the hit-testing geometry. */
function sizeDrawing() {
  const svg = drawing.querySelector("svg");
  if (!svg || drawn === null) return;
  geo?.free();
  geo = docs.get(drawn).geometry(layer.shown, zoom);
  const size = geo.size();
  Object.assign(svg.style, { width: `${size.width}px`, height: `${size.height}px` });
  fitSheet();
  $("zoom-level").textContent = `${Math.round(zoom * 100)}%`;
  if (menu) placeMenu();
  if (inline) placeInline();
  showArmHandle();
}

/** Stretches the pane to the sheet: the drawing at the zoom, out to what a drag reached, and room past both. */
function fitSheet() {
  // At least the pane on show: its width, and its height when fitted to the
  // window, or down to the window's foot when the page scrolls instead.
  const top = drawing.getBoundingClientRect().top + scrollY;
  const pane = fitted.matches
    ? { width: drawing.clientWidth, height: drawing.clientHeight }
    : { width: drawing.clientWidth, height: Math.max(PANE_MIN_PX, innerHeight - top - 16) };
  const far = reach && geo.cell_rect(reach.row, reach.col, reach.row, reach.col, true, false);
  const reached = far && { width: far.x + far.width, height: far.y + far.height };
  sheet = sheetExtent(geo.size(), geo.cell_rect(0, 0, 0, 0, true, false), pane, reached);
  // Fitted, the pane keeps its height and scrolls; otherwise it grows and
  // the page scrolls.
  drawing.style.minHeight = fitted.matches ? "" : `${sheet.height}px`;
  sheetEnd.style.height = fitted.matches ? `${sheet.height}px` : "";
  sheetEnd.style.width = `${sheet.width}px`;
}

/** Zooms to `next`, keeping the drawing's point under `pointer` (client pixels) still. */
function zoomTo(next, pointer) {
  next = clampZoom(next);
  if (!zoom || next === zoom) return;
  const host = drawing.getBoundingClientRect();
  const at = pointer
    ? { x: pointer.x - host.left, y: pointer.y - host.top }
    : { x: drawing.clientWidth / 2, y: drawing.clientHeight / 2 };
  const scroll = zoomAbout(zoom, next, { left: drawing.scrollLeft, top: drawing.scrollTop }, at);
  zoom = next;
  sizeDrawing();
  drawing.scrollLeft = scroll.left;
  drawing.scrollTop = scroll.top;
}

function zoomBy(how) {
  if (how === "fit") {
    if (!unit) return;
    zoomTo(fitZoom(unit.size(), { width: drawing.clientWidth, height: drawing.clientHeight }));
    // The pane scrolls past the sheet onto blank sheet, so a fitted sheet
    // is shown from its top-left corner, wherever the pane was.
    drawing.scrollLeft = 0;
    drawing.scrollTop = 0;
    return;
  }
  zoomTo(how === "in" ? zoom * ZOOM_STEP : zoom / ZOOM_STEP);
}

$("zoom-in").addEventListener("click", () => zoomBy("in"));
$("zoom-out").addEventListener("click", () => zoomBy("out"));
$("zoom-fit").addEventListener("click", () => zoomBy("fit"));

// Ctrl or Cmd with the wheel zooms about the pointer. A trackpad pinch
// arrives the same way, in small steps, and Safari's as gesture events; a
// mouse notch is capped so it zooms by under two-thirds.
drawing.addEventListener("wheel", (e) => {
  if (!(e.ctrlKey || e.metaKey)) return;
  e.preventDefault();
  zoomTo(zoom * Math.exp(-Math.max(-50, Math.min(50, e.deltaY)) * 0.01), { x: e.clientX, y: e.clientY });
}, { passive: false });
let pinched = null;
drawing.addEventListener("gesturestart", (e) => {
  e.preventDefault();
  pinched = zoom;
});
drawing.addEventListener("gesturechange", (e) => {
  e.preventDefault();
  if (pinched) zoomTo(pinched * e.scale, { x: e.clientX, y: e.clientY });
});
drawing.addEventListener("gestureend", () => (pinched = null));

/** Space held: a drag pans instead of editing. */
let spaceHeld = false;
drawing.addEventListener("keyup", (e) => {
  if (e.key === " ") spaceHeld = false;
  if (studio.keyup(e)) e.preventDefault();
});
drawing.addEventListener("blur", () => {
  spaceHeld = false;
  // A nudge whose key came up elsewhere still ends.
  if (studio.nudging) {
    studio.nudging = null;
    studio.release();
  }
});

/** Says, over the drawing, that it is the last one the text could draw (review item 27). */
const staleNote = el("p", "stale-note keep");
staleNote.hidden = true;
drawing.append(staleNote);

function showDrawing() {
  if (!drawSheet(studio?.text ?? editor.value)) {
    // Unreadable text (a tab, a stray character): keep the last drawing, faded.
    const svg = drawing.querySelector("svg");
    svg?.classList.add("stale");
    staleNote.textContent = undrawable(Boolean(svg));
    staleNote.hidden = false;
    return;
  }
  staleNote.hidden = true;
  const background = drawing.querySelector("svg > rect");
  if (!studio?.held) {
    // A diagnostic marks the cell it points at when that cell holds
    // something. A blank one, as `C005`'s 0:0 on an empty sheet, is the
    // sheet's and no cell's; the list below says it.
    background?.after(
      ...shown.flatMap((d, i) => {
        if (charAt(d) === " ") return [];
        const cell = cellRect(`cell ${d.severity}`, d);
        cell.dataset.i = i;
        return [cell];
      }),
    );
  }
  showWords();
  showOverlays();
}

/**
 * While the layer shows, every word says how it is read when hovered,
 * over the word and the strip under it: a gloss the strip had no room for
 * is still there.
 */
function showWords() {
  const svg = drawing.querySelector("svg");
  if (!layer.shown || !svg) return;
  const view = current();
  view.words ??= docs.get(view.src).glosses();
  const group = svgEl("g", "words");
  for (const { row, col, span, word, reading: sounds, keys: typed, gloss } of view.words) {
    const target = svgRect("", { top: row, left: col, bottom: row, right: col + span - 1, under: true });
    const title = svgEl("title");
    // The title is where a word is looked at closely, so it also teaches the
    // keys; the strip shows only how it sounds.
    const said = `${word} reads ${sounds}, typed ${typed}`;
    title.textContent = gloss ? `${said}: ${gloss}` : said;
    target.append(title);
    group.append(target);
  }
  svg.append(group);
}

/** The drawing's cell under a pointer event, or null off the sheet; past the text, blank sheet. */
function cellAt(e) {
  const svg = drawing.querySelector("svg");
  if (!svg || !geo) return null;
  return cellUnder(geo, e.clientX, e.clientY, sheetBox(svg.getBoundingClientRect(), sheet));
}

// The drawing as an editor (Studio Phases 1 and 2). Every gesture is one
// checked `Edit`, sent to wasm's `apply` through the Studio (studio.js) and
// applied through the textarea so undo works as it does for typing; a
// refused edit changes nothing and says why beside the cell it is about,
// and in the status line under the drawing.
//
// - Drag from a source (a node's ├, an input, a constant, an arm's input)
//   or from a wire: release on a free arrowhead to connect, or on blank
//   sheet to pick a node from the palette, placed there and wired in.
// - Drag from a free arrowhead to a source or a wire to connect, or onto
//   blank sheet to pick a source for it: a number, a text or a callee.
// - Drag a wired arrowhead away: its branch comes off. Release on a source
//   or a wire to rewire it there, anywhere else to leave it off.
// - Drag a node box by any of its cells to move it, and a definition or a
//   switch by its border or title; the ghost says at once whether the move
//   would be refused.
// - Click to select; click a source and then an arrowhead to connect them.
//   A selected number constant scrubs: drag its digits sideways.
// - Shift-click nodes, switches and constants to select several, or drag
//   round them on blank sheet (studio.js's Marquee); Make definition takes
//   the selection out into a new definition.
// - With the Box tool on, drag on blank sheet to draw a box (a definition
//   at top level, a switch inside one), and click a box's border to add a
//   port. A selected switch has a `+ arm` handle on its lower edge.
// - Double-click a straight stretch of wire to splice a 1→1 call into it.
// - The keyboard model is the Studio's: `?` lists every key.

const SVG = "http://www.w3.org/2000/svg";
const LOCKED = "This wire can't be edited by mouse yet; edit the text.";

let dragged = false;
let pressed = null;
let drag = null;
let menu = null;
/** The Studio (studio.js), made once the wasm package has loaded. */
let studio = null;

const viewOf = (src) => docs.view(src, readView);
const current = () => viewOf(studio?.text ?? editor.value);

const sourceOf = (at, view = current()) => sourceAt(view, at);
const sinkOf = (at, view = current()) => sinkAt(view, at);
const wireOf = (at, view = current()) => wireAt(view, at);
/** A wire runs through the cell, but none the mouse can edit. */
const lockedAt = (at) => (current().byCell.get(keyOf(at))?.length ?? 0) > 0 && !wireOf(at);
const charAt = ({ row, col }) => [...(rowsOf(studio?.text ?? editor.value)[row] ?? "")][col] ?? " ";

drawing.addEventListener("click", (e) => {
  // The click that ends a drag isn't a request for the caret.
  if (dragged) return void (dragged = false);
  const at = cellAt(e);
  // Pressed on one cell and let go on another isn't a click on either.
  if (!at || !same(at, pressed)) return;
  // Shift-click adds a part to the selection or takes it away, for Make definition.
  if (e.shiftKey) {
    studio.toggle(partAt(current(), at));
    focusDrawing(false);
    return;
  }
  const target = studio.targetAt(at);
  const chosen = studio.selection;
  // A source and then an arrowhead, or the other way round, connect.
  const sink = target && (target.kind === "sink" ? target.sink : null);
  if (chosen?.kind === "source" && sink && sink.scope === chosen.source.scope) {
    return void studio.connect(chosen.source, sink);
  }
  if (chosen?.kind === "sink" && target?.kind === "source" && target.source.scope === chosen.sink.scope) {
    return void studio.connect(target.source, chosen.sink);
  }
  if (target && !(target.kind === "box" && lockedAt(at))) {
    studio.select(target);
    focusDrawing(false);
    return;
  }
  studio.select(null);
  studio.cursor = at;
  showOverlays();
  // On a character (a locked wire, a border) the caret goes to it, since
  // the text is where it can be edited. A click on blank sheet only
  // deselects, so focus stays here and Delete can't reach the text.
  if (charAt(at) !== " ") jumpTo(at, false);
  else focusDrawing(false);
});

const cellOf = ({ row, col }) => ({ row, col });

/** Opens the palette a double-click or a long press asks for at `at`, if any, and says whether it did. */
function paletteAt(at) {
  // A straight stretch of wire takes a 1→1 call spliced into it.
  const inline = studio.inlineAt(at);
  const box = boxAt(current(), at);
  if (!inline && (charAt(at) !== " " || !box || box.kind === "node")) return false;
  openMenu(at, { mode: inline ? "inline" : "place" });
  return true;
}

drawing.addEventListener("dblclick", (e) => {
  const at = cellAt(e);
  if (at) paletteAt(at);
});

// Touch has no double-click: a finger held still for HOLD_MS opens the
// palette where a double-click would, dropping whatever drag the press began.
const HOLD_MS = 500;
const HOLD_SLOP_PX = 8;
/** The pending long press: its timer and where the finger went down. */
let hold = null;

function clearHold() {
  if (hold) clearTimeout(hold.timer);
  hold = null;
}

function startHold(e, at) {
  clearHold();
  const timer = setTimeout(() => {
    hold = null;
    if (drag?.moved) return;
    endDrag();
    // The lift that follows isn't a click.
    if (paletteAt(at)) dragged = true;
  }, HOLD_MS);
  hold = { timer, x: e.clientX, y: e.clientY, pointerId: e.pointerId };
}

drawing.addEventListener("pointerup", clearHold);
drawing.addEventListener("pointercancel", clearHold);

// The Box tool (PLAN P10, Gesture details: Drawing boxes; studio.js's
// BoxTool): while it is on, a drag on blank sheet draws a box and a click
// on a box's border adds a port. Escape or the button turns it off; `B`
// draws a box from the keyboard either way.

/** Made with the Studio, once the wasm package has loaded. */
let boxTool = null;
/** The marquee (studio.js's Marquee), made with the Studio: with the Box tool off, a drag on blank sheet selects. */
let marquee = null;
const boxButton = $("box-tool");

function setBoxTool(on) {
  boxTool.on = on;
  boxButton.setAttribute("aria-pressed", String(on));
  drawing.classList.toggle("box-tool", on);
  if (on) showStatus("Box tool: drag on blank sheet to draw a box, click a border to add a port. Escape stops.", "hint");
  else showStatus();
}

boxButton.addEventListener("click", () => {
  if (!boxTool) return;
  setBoxTool(!boxTool.on);
  focusDrawing(false);
});

function svgEl(tag, className, attrs = {}) {
  const node = document.createElementNS(SVG, tag);
  Object.entries(attrs).forEach(([k, v]) => node.setAttribute(k, v));
  if (className) node.setAttribute("class", className);
  return node;
}

/** A cell rectangle's area in the <svg>'s units; `under` and `over` carry it through the strips beside it. */
function areaOf({ top, left, bottom, right, under = false, over = false }) {
  const a = unit.cell_rect(top, left, bottom, right, Boolean(under), Boolean(over));
  return { x: frame.x + a.x * frame.k, y: frame.y + a.y * frame.k, width: a.width * frame.k, height: a.height * frame.k };
}

function svgRect(className, r) {
  return svgEl("rect", className, { ...areaOf(r), rx: 90 });
}

const cellRect = (className, { row, col, down }, span = 1) =>
  svgRect(className, { top: row, left: col, bottom: row, right: col + span - 1, under: down });
/** A cell's centre in the <svg>'s units. */
const pointOf = ({ row, col }) => {
  const { x, y } = unit.cell_centre(row, col);
  return { x: frame.x + x * frame.k, y: frame.y + y * frame.k };
};
const centre = (at) => {
  const { x, y } = pointOf(at);
  return `${x},${y}`;
};

/**
 * Cells as rectangles, one per straight run, so an outline reads as one.
 * A one-column run reaches through the gloss strip to the cells it joins
 * above and below (`down` on a cell says it joins the cell under it).
 */
function runs(cells) {
  const across = [];
  for (const { row, col } of cells) {
    const last = across[across.length - 1];
    if (last && last.top === row && last.right + 1 === col) last.right = col;
    else across.push({ top: row, left: col, bottom: row, right: col });
  }
  const out = [];
  for (const r of across) {
    const above = r.left === r.right && out.find((o) => o.left === r.left && o.right === r.left && o.bottom + 1 === r.top);
    if (above) above.bottom = r.top;
    else out.push(r);
  }
  const down = new Set(cells.filter((c) => c.down).map(keyOf));
  for (const r of out) {
    if (r.left !== r.right) continue;
    r.under = down.has(keyOf({ row: r.bottom, col: r.left }));
    r.over = down.has(keyOf({ row: r.top - 1, col: r.left }));
  }
  return out;
}

/** Whether `node` lies wholly in the drawing pane's view and the window's,
 * clear of the bands where a held drag scrolls the pane. */
function inView(node) {
  const r = node.getBoundingClientRect();
  const pane = drawing.getBoundingClientRect();
  const top = Math.max(pane.top, 0) + EDGE_PX;
  const bottom = Math.min(pane.top + drawing.clientHeight, innerHeight) - EDGE_PX;
  return r.top >= top && r.bottom <= bottom && r.left >= pane.left + EDGE_PX && r.right <= pane.left + drawing.clientWidth - EDGE_PX;
}

/** Scrolls `node` to the middle of the drawing's height, the pane's when
 * fitted and the window's when stacked, and sideways only as far as clears
 * the edge bands. Nothing else on the page moves. */
function bringIntoView(node) {
  const r = node.getBoundingClientRect();
  const pane = drawing.getBoundingClientRect();
  const middle = (r.top + r.bottom) / 2;
  if (fitted.matches) drawing.scrollTop += middle - (pane.top + drawing.clientHeight / 2);
  else scrollBy(0, middle - innerHeight / 2);
  const left = pane.left + EDGE_PX;
  const right = pane.left + drawing.clientWidth - EDGE_PX;
  if (r.left < left) drawing.scrollLeft -= left - r.left;
  else if (r.right > right) drawing.scrollLeft += r.right - right;
}

/** The tour's rings last brought into view, as JSON: undefined until the
 * first are drawn, which are left where the page opens. */
let ringsShown;

/** The tour's rings, the cursor, the selection, `W`'s glowing ends and the
 * value badges, drawn again over every fresh drawing. */
function showOverlays() {
  const svg = drawing.querySelector("svg");
  // A detached branch is being dragged over a sheet that isn't the text yet.
  if (!svg || drag?.view || !unit) return;
  svg.querySelectorAll(".overlay:not(.badges)").forEach((n) => n.remove());
  if (!studio?.held) {
    const rings = tour.rings();
    const beacons = rings.map((r) => svgRect("overlay beacon", r));
    svg.append(...beacons);
    // A step's rings come into view once, when they change, so a step
    // never points at cells scrolled out of sight.
    const key = JSON.stringify(rings);
    if (key !== ringsShown) {
      // Centred rather than nearest: a ring left at the pane's edge sits in
      // the band where a drag scrolls the pane, so the drag the step asks
      // for would slide the sheet from under it.
      if (ringsShown !== undefined && beacons[0] && !inView(beacons[0])) bringIntoView(beacons[0]);
      ringsShown = key;
    }
  }
  const selected = studio?.selection;
  if (studio?.cursor && drawing.matches(":focus") && !selected) svg.append(cellRect("overlay cursor", studio.cursor));
  if (selected?.kind === "box") svg.append(svgRect("overlay selected", selected.box));
  if (selected?.kind === "wire") {
    const group = svgEl("g", "overlay selected-wire");
    // Each cell reaches through the strip to the cell it joins below.
    selected.wire.cells.forEach((c) => group.append(cellRect("", c)));
    svg.append(group);
  }
  if (selected?.kind === "branch") {
    const group = svgEl("g", "overlay selected-branch");
    group.append(...runs(selected.cells).map((r) => svgRect("", r)), cellRect("head", selected.sink));
    svg.append(group);
  }
  if (selected?.kind === "source" || selected?.kind === "text") {
    const scrub = studio.scrubbable ? " scrub" : "";
    svg.append(cellRect(`overlay selected-text${scrub}`, selected.at, selected.at.span));
  }
  if (selected?.kind === "sink") svg.append(cellRect("overlay selected-text", selected.sink));
  if (selected?.kind === "arm") {
    const { box, divider } = selected;
    svg.append(svgRect("overlay selected", { top: divider, left: box.left, bottom: divider, right: box.right }));
  }
  if (selected?.kind === "parts") {
    svg.append(...selected.parts.map((p) => partShape(p.kind === "box" ? "overlay selected" : "overlay selected-text", p)));
  }
  // `B`'s box, or `S`'s rectangle with the parts it would select, from its
  // first corner to the cursor.
  const sketched = studio?.sketched;
  if (sketched && studio.sketch.mode === "select") {
    const group = svgEl("g", "overlay marquee");
    group.append(svgRect("sweep", sketched), ...partsIn(current(), sketched).map((p) => partShape("swept", p)));
    svg.append(group);
  } else if (sketched) svg.append(svgRect("overlay ghost", sketched));
  if (studio?.wiring) {
    const { ends } = studio.wiring;
    const end = studio.end;
    svg.append(...ends.map((s) => cellRect(same(s, end) ? "overlay glow chosen" : "overlay glow", s, s.span ?? 1)));
    const from = studio.wiring.from;
    const anchor = from.kind === "source" ? from.source : from.sink;
    const found = docs.get(current().src).preview(from.kind !== "source", anchor.row, anchor.col, end.row, end.col);
    svg.append(svgEl("polyline", found ? "overlay wire-preview" : "overlay wire-preview loose", {
      points: (found ? found.path : [anchor, end]).map(centre).join(" "),
    }));
  }
  showBadges(svg);
}

/** Selection changed in the Studio: draw it, say it, and show it in the inspector. */
function selectionChanged() {
  if (drawn !== (studio.text)) showDrawing();
  else showOverlays();
  live.textContent = studio.describe();
  showInspector();
  showArmHandle();
  const svg = drawing.querySelector("svg");
  svg?.classList.toggle("can-scrub", studio.scrubbable);
}

let armHandle = null;

/** `+ arm` on a selected switch's lower edge: one `add_arm` (the Studio's `A`). */
function showArmHandle() {
  armHandle?.remove();
  armHandle = null;
  const target = studio?.selection;
  if (target?.kind !== "box" || !switchLike(target.box) || studio.held || !geo) return;
  const { box } = target;
  const button = el("button", "arm-handle keep", "+ arm");
  button.type = "button";
  button.title = "Add an arm below (A)";
  button.addEventListener("pointerdown", (e) => e.stopPropagation());
  button.addEventListener("click", (e) => {
    e.stopPropagation();
    focusDrawing(false);
    studio.addArm(box);
  });
  place(button, { row: box.bottom, col: Math.floor((box.left + box.right) / 2) });
  drawing.append(button);
  armHandle = button;
}

/**
 * Focuses the drawing with its ring only when `ring` says so. Focus moved
 * by script would otherwise inherit the editor's ring, and a mouse user
 * would see one after every click.
 */
function focusDrawing(ring) {
  drawing.focus({ preventScroll: true, focusVisible: ring });
}

/** Says something about the drawing until the next action: a refusal, or
 * what the selection is. Empty clears it. */
function showStatus(text = "", kind = "") {
  layer.say(statusLine, text);
  statusLine.className = kind ? `drawing-status ${kind}` : "drawing-status";
}

function showGhost() {
  const { box, dr, dc } = drag;
  drag.ghost?.remove();
  const at = { top: box.top + dr, left: box.left + dc, bottom: box.bottom + dr, right: box.right + dc };
  const blocked = drag.verdict ? " refused" : "";
  drag.ghost = (dr || dc) && at.top >= 0 && at.left >= 0 ? svgRect(`ghost${blocked}`, at) : null;
  if (drag.ghost) drawing.querySelector("svg")?.append(drag.ghost);
}

/**
 * A live verdict on a box drag: a trial move for each cell the pointer
 * reaches. The ghost is tinted, and the status says why, while the move
 * would be refused.
 */
function judgeMove() {
  const { box, dr, dc } = drag;
  drag.verdict = null;
  if (dr || dc) {
    const trial = applyEdit(doc(), { kind: "move", corner: { row: box.top, col: box.left }, dr, dc });
    if (trial.ok) {
      trial.map?.free();
      trial.doc.free();
    } else drag.verdict = trial;
  }
  if (drag.verdict) showStatus(drag.verdict.reason, "refused");
  else showStatus();
}

/** Takes the drag's preview away, as when the pointer leaves the sheet. */
function hidePreview() {
  drag.ghost?.remove();
  drag.path?.remove();
  drag.ghost = drag.path = null;
}

/** Ends the drag without committing it, and puts back a detached branch. */
function endDrag() {
  if (!drag) return;
  const { view, pointerId, kind } = drag;
  hidePreview();
  drag.marks?.forEach((n) => n.remove());
  drag = null;
  drawing.classList.remove("dragging", "wiring", "panning", "drawing-box", "selecting");
  if (drawing.hasPointerCapture(pointerId)) drawing.releasePointerCapture(pointerId);
  if (kind === "scrub") studio.drop();
  if (kind === "tool") boxTool.cancel();
  if (kind === "marquee") marquee.cancel();
  if (view) showDrawing();
}

/** Shows a refusal's reason by the cell it is about, for a moment, and in
 * the status line until the next action. `under` is what is offered by
 * that cell (the Make room button), which the reason goes below rather
 * than over. */
function refuse({ row, col, reason }, under = null) {
  showStatus(reason, "refused");
  const svg = drawing.querySelector("svg");
  if (!svg) return;
  const cell = cellRect("refused", { row, col });
  svg.append(cell);
  const tip = layer.say(el("div", "refusal"), reason);
  place(tip, { row: row + 1, col });
  if (under) tip.style.top = `${under.offsetTop + under.offsetHeight}px`;
  drawing.append(tip);
  setTimeout(() => (tip.remove(), cell.remove()), 2800);
}

// Make room (PLAN P10, Decisions: No room). A refusal whose remedy is
// `make-room` is retried at once as `make_room`; only if that succeeds is
// Make room offered, by the refused cell, with the roomier sheet drawn as
// a ghost. One click writes it as one undo step.

let room = null;

/** A refused edit: said by its cell, and Make room offered when it would help. `then` is the gesture's follow-up. */
function refused(refusal, edit, then = null) {
  const button = offerRoom(refusal, edit, then);
  refuse(button ? { ...refusal, reason: withRoom(refusal.reason) } : refusal, button);
}

/** A reason with Make room added as its last remedy. Reasons never name
 * Make room themselves (PLAN P12.0): only the page knows it is offered. */
function withRoom(reason) {
  return reason.includes("; ") ? `${reason}, or Make room` : `${reason}; try Make room`;
}

/** Offers Make room by a refused edit's cell when it would help, and returns its button, or null. */
function offerRoom(refusal, edit, then) {
  if (refusal.remedy !== "make-room" || !edit || studio.held || drag) return null;
  withdrawRoom();
  const base = studio.text;
  const roomed = applyEdit(docs.get(base), { kind: "make_room", edit });
  if (!roomed.ok) return null;
  const ghost = sheetGhost(roomed.doc);
  const button = el("button", "make-room keep", "Make room");
  button.type = "button";
  const added = roomed.inserted.map((i) => `${i.count} ${i.axis}${i.count > 1 ? "s" : ""}`).join(" and ");
  button.title = added ? `Insert ${added} so this fits` : "Insert room so this fits";
  button.addEventListener("pointerdown", (e) => e.stopPropagation());
  button.addEventListener("pointerenter", () => ghost.classList.add("shown"));
  button.addEventListener("pointerleave", () => ghost.classList.remove("shown"));
  button.addEventListener("focus", () => ghost.classList.add("shown"));
  button.addEventListener("blur", () => ghost.classList.remove("shown"));
  button.addEventListener("click", (e) => {
    e.stopPropagation();
    const offer = room;
    room = null;
    ghost.remove();
    button.remove();
    if (offer.base !== studio.text) return void offer.result.map?.free();
    focusDrawing(false);
    studio.commit(studio.settle(offer.result), offer.base, offer.then);
  });
  place(button, { row: refusal.row + 1, col: refusal.col });
  drawing.append(ghost, button);
  room = { base, result: roomed, ghost, button, then };
  return button;
}

/**
 * Another revision's drawing, laid over the drawing at its zoom as a
 * ghost: the sheet Make room or a repair would leave. It shows once given
 * the class `shown`.
 */
function sheetGhost(other) {
  const ghost = el("div", "sheet-ghost keep");
  ghost.innerHTML = other.render(document.documentElement.dataset.theme === "dark", layer.shown) ?? "";
  const g = other.geometry(layer.shown, zoom);
  const svg = ghost.querySelector("svg");
  const size = g?.size();
  g?.free();
  if (svg && size) Object.assign(svg.style, { width: `${size.width}px`, height: `${size.height}px` });
  const own = drawing.querySelector("svg");
  ghost.style.left = `${own?.offsetLeft ?? 0}px`;
  ghost.style.top = `${own?.offsetTop ?? 0}px`;
  return ghost;
}

/** Takes back an offer of room: the next action makes it stale. */
function withdrawRoom() {
  if (!room) return;
  room.ghost.remove();
  room.button.remove();
  room.result.map?.free();
  room.result.doc.free();
  room = null;
}

/** A cell's top-left corner in viewport pixels. */
function clientOf({ row, col }) {
  const svg = drawing.querySelector("svg");
  const box = svg.getBoundingClientRect();
  const { x, y } = geo.cell_rect(row, col, row, col, false, false);
  return { x: x + box.left, y: y + box.top };
}

/** Positions an HTML element inside #drawing at a cell's top-left corner. */
function place(node, at) {
  const { x, y } = clientOf(at);
  const host = drawing.getBoundingClientRect();
  node.style.left = `${x - host.left + drawing.scrollLeft}px`;
  node.style.top = `${y - host.top + drawing.scrollTop}px`;
}

/**
 * Replaces the whole text through the editor, so it can be undone like
 * typing, and puts the caret at `caret`.
 */
function replaceText(text, caret) {
  const scroll = { x: scrollX, y: scrollY };
  const pane = editor.parentElement;
  const inPane = { left: pane.scrollLeft, top: pane.scrollTop };
  replaceAll(text);
  settle();
  const at = offset_of_cell(editor.value, caret.row, caret.col);
  editor.setSelectionRange(at, at);
  scrollTo(scroll.x, scroll.y);
  pane.scrollTo(inPane);
  clearTimeout(refreshTimer);
  refresh();
}

/** Writes a drawing edit's text as one undo step, keeping the caret's cell. */
function writeText(text) {
  const ring = drawing.matches(":focus-visible");
  replaceText(text, cell_of_offset(editor.value, editor.selectionStart));
  focusDrawing(ring);
}

// Dragging.

drawing.addEventListener("pointerdown", (e) => {
  // One drag at a time: a second finger is ignored.
  if (drag) return;
  const panning = e.button === 1 || (e.button === 0 && spaceHeld);
  if (e.button !== 0 && !panning) return;
  // A drag isn't always followed by a click, so its flag mustn't outlive
  // it and swallow the next real click.
  dragged = false;
  lastMove = null;
  cancelAnimationFrame(edging);
  edging = 0;
  closeMenu();
  closeInline();
  withdrawRoom();
  showStatus();
  if (panning) {
    e.preventDefault();
    drawing.setPointerCapture(e.pointerId);
    drag = { kind: "pan", pointerId: e.pointerId, x: e.clientX, y: e.clientY, left: drawing.scrollLeft, top: drawing.scrollTop };
    drawing.classList.add("panning");
    return;
  }
  const at = cellAt(e);
  pressed = at;
  if (!at) return;
  if (e.pointerType === "touch") startHold(e, at);
  // The Box tool takes a press on plain border, or on blank sheet.
  if (boxTool.down(e)) {
    e.preventDefault();
    focusDrawing(false);
    drawing.setPointerCapture(e.pointerId);
    drag = { kind: "tool", start: at, at, pointerId: e.pointerId, ghost: null };
    drawing.classList.add("drawing-box");
    return;
  }
  const view = current();
  const chosen = studio.selection;
  let start = null;
  // A selected number constant scrubs; an unselected one starts a wire.
  if (studio.scrubbable && chosen.at.row === at.row && at.col >= chosen.at.col && at.col < chosen.at.col + chosen.at.span) {
    if (studio.scrubStart()) start = { kind: "scrub", x: e.clientX };
  }
  const source = !start && sourceOf(at, view);
  const sink = !start && !source && sinkOf(at, view);
  const wire = !start && !source && !sink && wireOf(at, view);
  if (start) {
    // Chosen above.
  } else if (source) start = { kind: "wire", from: cellOf(source), scope: source.scope };
  else if (sink && !sink.wired) start = { kind: "sink", sink, scope: sink.scope };
  else if (sink) {
    // The branch comes off once the pointer leaves the arrowhead; a refusal
    // (its wire isn't editable) is better said on the press.
    const cut = applyEdit(doc(), { kind: "disconnect", at: cellOf(sink) });
    if (!cut.ok) return void refuse(cut);
    cut.map?.free();
    // Kept as the second revision: the drawing shows it once the branch is off.
    start = { kind: "branch", sink, scope: sink.scope, cut: docs.seed(cut.doc) };
  } else if (wire) {
    const from = sourceOf(wire.source, view) ?? wire.source;
    start = { kind: "wire", from: cellOf(from), scope: from.scope };
  } else if (lockedAt(at)) {
    return void refuse({ ...at, reason: LOCKED });
  } else if (e.pointerType !== "touch" && marquee.down(e)) {
    start = { kind: "marquee", ghost: null };
  } else {
    const box = boxAt(view, at);
    if (box) start = { kind: "box", box, dr: 0, dc: 0, ghost: null, verdict: null };
  }
  if (!start && e.pointerType === "touch") {
    // A finger on blank sheet scrolls the pane, as it would anywhere else;
    // the drawing takes no browser panning (style.css), so it pans here.
    drawing.setPointerCapture(e.pointerId);
    drag = { kind: "pan", pointerId: e.pointerId, x: e.clientX, y: e.clientY, left: drawing.scrollLeft, top: drawing.scrollTop };
    return;
  }
  if (!start) return;
  e.preventDefault();
  // preventDefault keeps focus where it was; Escape must reach the drawing.
  focusDrawing(false);
  drawing.setPointerCapture(e.pointerId);
  drag = { ...start, start: at, at, pointerId: e.pointerId, moved: false };
  const look = { box: "dragging", scrub: "dragging", marquee: "selecting" };
  drawing.classList.add(look[drag.kind] ?? "wiring");
  if (drag.kind === "wire" || drag.kind === "sink") glow();
});

/**
 * The box a Box tool drag would draw, with its live verdict, as on a box
 * move: the ghost tinted and the reason said while it would be refused.
 */
function showRect() {
  drag.ghost?.remove();
  drag.ghost = null;
  const rect = boxTool.rect;
  if (!rect) return;
  const { verdict } = boxTool.drag;
  drag.ghost = svgRect(`ghost${verdict ? " refused" : ""}`, rect);
  drawing.querySelector("svg")?.append(drag.ghost);
  showStatus(verdict?.reason ?? "", verdict ? "refused" : "");
}

/** A part's outline, with `className`: a box's rectangle, or a text's cells. */
const partShape = (className, part) =>
  part.kind === "box" ? svgRect(className, part.box) : cellRect(className, part.at, part.at.span);

/** The rectangle a marquee drag sweeps, with the parts it would select outlined. */
function showMarquee() {
  drag.ghost?.remove();
  drag.ghost = null;
  const rect = marquee.rect;
  if (!rect) return;
  drag.ghost = svgEl("g", "marquee");
  drag.ghost.append(svgRect("sweep", rect), ...marquee.drag.parts.map((p) => partShape("swept", p)));
  drawing.querySelector("svg")?.append(drag.ghost);
}

/** Lights up where the drag can end: free sinks for a source, sources for a sink. */
function glow() {
  const svg = drawing.querySelector("svg");
  const { sources, sinks } = drag.view ?? current();
  const marks =
    drag.kind === "wire"
      ? sinks.filter((s) => !s.wired && s.scope === drag.scope).map((s) => cellRect("glow", s))
      : sources.filter((s) => s.scope === drag.scope).map((s) => cellRect("glow", s, s.span));
  svg?.append(...marks);
  drag.marks = marks;
}

/** Takes the dragged branch off: the drawing shows the sheet without it
 * until the drag ends. */
function detach() {
  drag.marks?.forEach((n) => n.remove());
  drag.view = viewOf(drag.cut);
  drawSheet(drag.cut);
  glow();
}

/** The source a drag from an arrowhead would connect to, under the pointer. */
function sourceUnder(at, view = current()) {
  const source = sourceOf(at, view);
  if (source) return source;
  const wire = wireOf(at, view);
  return wire && (sourceOf(wire.source, view) ?? wire.source);
}

/** The path `connect` would draw for the drag (wasm's `Preview`), or a loose line. */
function showPath() {
  const svg = drawing.querySelector("svg");
  if (!svg) return;
  const view = drag.view ?? current();
  const { at } = drag;
  const sheet = docs.get(view.src);
  let anchor;
  let found;
  if (drag.kind === "wire") {
    anchor = drag.from;
    const sink = sinkOf(at, view);
    const to = sink && !sink.wired && sink.scope === drag.scope ? sink : at;
    found = !same(to, anchor) && sheet.preview(false, anchor.row, anchor.col, to.row, to.col);
  } else {
    anchor = drag.sink;
    const source = sourceUnder(at, view);
    const to = source && source.scope === drag.scope ? source : at;
    found = sheet.preview(true, anchor.row, anchor.col, to.row, to.col);
  }
  drag.path?.remove();
  drag.path = svgEl("polyline", found ? "wire-preview" : "wire-preview loose", {
    points: (found ? found.path : [anchor, at]).map(centre).join(" "),
  });
  svg.append(drag.path);
}

// A drag held near the edge of the pane on show scrolls it, the page down
// and up and the pane across, and the sheet grows ahead of the drag, so a
// box, a wire or a marquee reaches past what the pane shows (PLAN P10,
// wave 2's gate). As the pane scrolls under a still pointer, the drag's
// last move is replayed, since the cell under it changed.

/** The drag's last pointer move, replayed as the pane scrolls under it. */
let lastMove = null;
/** The frame the edge scroll waits for, or 0 while it is still. */
let edging = 0;

/** Notes a drag's move: its reach, which grows the sheet, and the edge scroll it may start. */
function follow(e) {
  lastMove = { clientX: e.clientX, clientY: e.clientY, pointerId: e.pointerId, shiftKey: e.shiftKey };
  const at = cellAt(e);
  if (at && (!reach || at.row > reach.row || at.col > reach.col)) {
    reach = { row: Math.max(at.row, reach?.row ?? 0), col: Math.max(at.col, reach?.col ?? 0) };
    fitSheet();
  }
  if (!edging) edging = requestAnimationFrame(edgeScroll);
}

/** One frame of the edge scroll: while the pointer is in an edge's band and the pane can still scroll that way. */
function edgeScroll() {
  edging = 0;
  if (!drag || !lastMove || drag.kind === "pan" || drag.kind === "scrub") return;
  const r = drawing.getBoundingClientRect();
  const shown = {
    left: r.left + drawing.clientLeft,
    right: r.left + drawing.clientLeft + drawing.clientWidth,
    top: Math.max(r.top, 0),
    bottom: Math.min(r.bottom, innerHeight),
  };
  const { dx, dy } = edgeScrollStep({ x: lastMove.clientX, y: lastMove.clientY }, shown);
  const vertical = fitted.matches ? drawing : document.scrollingElement;
  const before = { x: drawing.scrollLeft, y: vertical.scrollTop };
  if (dx) drawing.scrollLeft += dx;
  if (dy) vertical.scrollTop += dy;
  if (drawing.scrollLeft === before.x && vertical.scrollTop === before.y) return;
  edging = requestAnimationFrame(edgeScroll);
  moved(lastMove);
}

// A scroll of the page or the pane during a drag, by the edge or the wheel,
// moves the sheet under the pointer.
for (const target of [window, drawing]) {
  target.addEventListener("scroll", () => {
    if (lastMove && drag && drag.kind !== "pan" && drag.kind !== "scrub") moved(lastMove);
  }, { passive: true });
}

drawing.addEventListener("pointermove", moved);

/** A pointer move over the drawing: a drag under way follows it, and otherwise the cursor says what a press would do. */
function moved(e) {
  if (hold && e.pointerId === hold.pointerId && Math.hypot(e.clientX - hold.x, e.clientY - hold.y) > HOLD_SLOP_PX) clearHold();
  if (drag?.kind === "pan") {
    drawing.scrollLeft = drag.left - (e.clientX - drag.x);
    drawing.scrollTop = drag.top - (e.clientY - drag.y);
    // A pan that went somewhere isn't a click where it ends.
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > HOLD_SLOP_PX) dragged = true;
    return;
  }
  if (drag?.kind === "scrub") {
    if (e.pointerId === drag.pointerId) {
      drag.moved ||= Math.abs(e.clientX - drag.x) >= SCRUB_PX;
      studio.scrubMove(e.clientX - drag.x, e.shiftKey);
    }
    return;
  }
  if (drag && e.pointerId === drag.pointerId) follow(e);
  if (drag?.kind === "tool") {
    if (boxTool.move(e)) showRect();
    return;
  }
  if (drag?.kind === "marquee") {
    if (marquee.move(e)) {
      drag.moved = true;
      showMarquee();
    }
    return;
  }
  const at = cellAt(e);
  if (!drag) {
    const svg = drawing.querySelector("svg");
    const chosen = studio.selection;
    const border = at && boxTool.on && portSpot(current(), at);
    const blank = at && boxTool.on && !border && charAt(at) === " ";
    const tool = border || blank;
    const scrub = at && !tool && studio.scrubbable && chosen.at.row === at.row && at.col >= chosen.at.col && at.col < chosen.at.col + chosen.at.span;
    const sink = at && !tool && sinkOf(at);
    const over = at && !tool && !scrub && (sourceOf(at) || sink?.wired === false || wireOf(at));
    const locked = at && !tool && !over && !sink && lockedAt(at);
    // Blank sheet outside a node box is the marquee's, not a move's.
    const sweep = at && !tool && !scrub && !over && !sink && !locked && marquee.takes(at);
    svg?.classList.toggle("over-border", Boolean(border));
    svg?.classList.toggle("over-scrub", Boolean(scrub));
    svg?.classList.toggle("over-source", Boolean(over));
    svg?.classList.toggle("over-sink", Boolean(sink?.wired));
    svg?.classList.toggle("over-locked", Boolean(locked));
    svg?.classList.toggle("over-box", Boolean(at && !tool && !scrub && !over && !sink && !locked && !sweep && boxAt(current(), at)));
    return;
  }
  if (e.pointerId !== drag.pointerId) return;
  if (!at) {
    // Letting go off the sheet cancels, so the preview goes.
    if (drag.at) hidePreview();
    drag.at = null;
    return;
  }
  if (same(at, drag.at)) return;
  drag.at = at;
  drag.moved ||= !same(at, drag.start);
  if (drag.kind === "branch" && drag.moved && !drag.view) detach();
  if (drag.kind === "box") {
    Object.assign(drag, { dr: at.row - drag.start.row, dc: at.col - drag.start.col });
    judgeMove();
    showGhost();
  } else {
    showPath();
  }
}

drawing.addEventListener("pointerup", (e) => {
  if (!drag || e.pointerId !== drag.pointerId) return;
  const finished = drag;
  if (finished.kind === "pan") return void endDrag();
  if (finished.kind === "scrub") {
    drag = null;
    drawing.classList.remove("dragging");
    if (drawing.hasPointerCapture(finished.pointerId)) drawing.releasePointerCapture(finished.pointerId);
    dragged = finished.moved;
    return void studio.scrubEnd();
  }
  if (finished.kind === "tool") {
    // Taken before endDrag, which would drop the press. A press on blank
    // sheet let go where it began is a click, which the click handler takes.
    drag = null;
    finished.ghost?.remove();
    drawing.classList.remove("drawing-box");
    if (drawing.hasPointerCapture(finished.pointerId)) drawing.releasePointerCapture(finished.pointerId);
    showStatus();
    dragged = boxTool.up(e) !== "click";
    return;
  }
  if (finished.kind === "marquee") {
    // As for the Box tool: a press let go where it began is a click.
    drag = null;
    finished.ghost?.remove();
    drawing.classList.remove("selecting");
    if (drawing.hasPointerCapture(finished.pointerId)) drawing.releasePointerCapture(finished.pointerId);
    dragged = marquee.up(e) !== "click";
    return;
  }
  const at = cellAt(e);
  endDrag();
  // Off the sheet, or back where it started: nothing. A press that never
  // moved is a click, which selects.
  if (!at || same(at, finished.start)) return void (dragged ||= finished.moved || !at);
  dragged = true;
  if (finished.kind === "box") {
    studio.edit({ kind: "move", corner: { row: finished.box.top, col: finished.box.left }, dr: finished.dr, dc: finished.dc });
  } else if (finished.kind === "branch") {
    // One edit either way: off, or off and onto the new source.
    const { cut, sink } = finished;
    const source = sourceUnder(at, viewOf(cut));
    if (!source) {
      if (studio.edit({ kind: "disconnect", at: cellOf(sink) })) showStatus("Branch removed. Undo puts it back.");
      return;
    }
    studio.edit({ kind: "rewire", from: cellOf(source), to: cellOf(sink) });
  } else if (finished.kind === "sink") {
    const source = sourceUnder(at);
    if (source) return void studio.edit({ kind: "connect", from: cellOf(source), to: cellOf(finished.sink) });
    // On blank sheet: a source to feed it (Decisions: Constants by mouse).
    if (charAt(at) === " " && boxAt(current(), at)) return void openMenu(at, { mode: "source", to: finished.sink });
    refuse({ ...at, reason: "Drop on a source or a wire to connect this arrowhead, or on blank sheet for a new source." });
  } else {
    const { from } = finished;
    const sink = sinkOf(at);
    const wire = wireOf(at);
    if (sink) studio.edit({ kind: "connect", from, to: cellOf(sink) });
    else if (wire) {
      const reason = same(wire.source, from) || same(sourceOf(wire.source), sourceOf(from))
        ? "This wire already carries that value. Drop on an arrowhead to add a branch."
        : "That wire has a source of its own. Drop on a free arrowhead.";
      refuse({ ...at, reason });
    } else if (charAt(at) === " ") openMenu(at, { mode: "feed", from });
    else refuse({ ...at, reason: "Drop on a free arrowhead to connect, or on blank sheet for a new node." });
  }
});

drawing.addEventListener("pointercancel", endDrag);
drawing.addEventListener("lostpointercapture", (e) => drag?.pointerId === e.pointerId && endDrag());

drawing.addEventListener("keydown", (e) => {
  const mod = e.metaKey || e.ctrlKey;
  // Ctrl or ⌘ + Enter runs from the drawing too, as Run's title says.
  if (mod && e.key === "Enter") {
    e.preventDefault();
    runProgram();
    return;
  }
  if (mod && e.key.toLowerCase() === "z") {
    // The drawing has no history of its own: undo is the editor's. A Tidy
    // or Inline still waiting is the last thing asked for, so it goes first.
    e.preventDefault();
    if (!e.shiftKey && studio.stopLayout()) return;
    endDrag();
    studio.drop();
    const ring = drawing.matches(":focus-visible");
    editor.focus({ preventScroll: true });
    document.execCommand(e.shiftKey ? "redo" : "undo");
    focusDrawing(ring);
    return;
  }
  if (e.key === " ") {
    spaceHeld = true;
    e.preventDefault();
    return;
  }
  if (e.key === "Escape") {
    // The release that follows a cancelled drag isn't a click.
    const cancelled = Boolean(drag);
    if (drag) dragged = true;
    endDrag();
    if (helpShown()) return void (e.preventDefault(), toggleHelp(false));
    if (menu) return void (e.preventDefault(), closeMenu());
    if (cancelled) return void (e.preventDefault(), showStatus());
    if (boxTool.on && !studio.sketch && !studio.wiring) return void (e.preventDefault(), setBoxTool(false));
  }
  if (drag) return;
  if (studio.keydown(e)) e.preventDefault();
});

drawing.addEventListener("focus", () => {
  // The cursor shows while the drawing has focus.
  studio.cursor ??= { row: 0, col: 0 };
  showOverlays();
  live.textContent = studio.describe();
});

// The `?` overlay: every key the drawing takes.

function helpShown() {
  return !$("keys-help").hidden;
}

function toggleHelp(on = !helpShown()) {
  const help = $("keys-help");
  if (on && !help.childElementCount) {
    const list = el("dl");
    for (const [k, what] of KEYS) list.append(el("dt", "", k), el("dd", "", what));
    const close = el("button", "quiet", "Close");
    close.type = "button";
    close.addEventListener("click", () => toggleHelp(false));
    help.append(el("h3", "", "Keys in the drawing"), list, close);
  }
  help.hidden = !on;
  if (!on) focusDrawing(true);
}

$("help").addEventListener("click", () => toggleHelp());

// The inspector (PLAN P10, Decisions: Inspector): the selection described
// as editor hover describes it, with a field for its text that commits one
// `set_text`. Enter on a selected text opens the same field in place.

const inspector = $("inspector");
const live = $("drawing-live");

/** A description's Markdown as HTML: paragraphs, bold and code spans only. */
function markdown(text) {
  const out = [];
  for (const para of text.split(/\n\n+/)) {
    const p = el("p");
    for (const [i, piece] of para.split(/(\*\*[^*]+\*\*|`[^`]+`)/).entries()) {
      if (i % 2 === 0) p.append(piece);
      else if (piece.startsWith("**")) p.append(el("strong", "", piece.slice(2, -2)));
      else p.append(el("code", "", piece.slice(1, -1)));
    }
    out.push(p);
  }
  return out;
}

function showInspector() {
  if (!studio) return;
  const target = studio.selection;
  if (!target) {
    inspector.replaceChildren(el("p", "hint", "Select something with a click, or with ] and [, to see what it is."));
    return;
  }
  const parts = [layer.say(el("p", "what"), studio.describe(target))];
  const view = current();
  const box = target.kind === "box" || target.kind === "arm" ? target.box : null;
  const word = target.kind === "arm" ? target.guard
    : box ? (box.word ?? box.title ?? view.texts.find((t) => t.kind === "word" && t.row >= box.top && t.row <= box.bottom && t.col >= box.left && t.col <= box.right))
    : target.at;
  const said = word && docs.get(view.src).describe(word.row, word.col, layer.shown);
  if (said) parts.push(...markdown(said.text));
  // A text's field: a number, a name, a node's word, a guard.
  const editable = studio.editable(target);
  if (editable) parts.push(textField(editable));
  // A node's port counts, each stepped by one `set_ports`.
  if (target.kind === "box" && box.kind === "node" && box.word) {
    const { inputs, outputs } = portCounts(box);
    parts.push(
      stepper("Inputs", inputs, (n) => studio.setPorts(box, n, outputs)),
      stepper("Outputs", outputs, (n) => studio.setPorts(box, inputs, n)),
    );
  }
  // Delete's work as a button, since a finger has no Delete key; and nodes,
  // switches and constants can be taken out into a definition.
  if (studio.extraction) parts.push(extractField());
  else {
    const actions = [];
    if (studio.removal(target)) actions.push(removeButton());
    if (studio.parts.length) actions.push(extractButton());
    const call = studio.callOf(target);
    if (call) actions.push(inlineButton(call));
    if (actions.length) {
      const row = el("div", "actions");
      row.append(...actions);
      parts.push(row);
    }
  }
  // A rebuild mustn't drop focus from the field: after a keyboard gesture
  // the edit's redraw comes after its name field was opened and focused.
  const typing = inspector.contains(document.activeElement) && document.activeElement.matches(".field input")
    ? document.activeElement
    : null;
  // An Inline button taken away while hovered never hears the pointer leave.
  if (inspector.querySelector(".inline-call:hover, .inline-call:focus")) layoutGhost?.leave();
  inspector.replaceChildren(...parts);
  const field = typing && inspector.querySelector(".field input");
  if (field) {
    field.focus({ preventScroll: true });
    field.setSelectionRange(typing.selectionStart, typing.selectionEnd);
  }
}

/** Remove: Delete and Backspace do the same. */
function removeButton() {
  const button = el("button", "quiet remove", "Remove");
  button.type = "button";
  button.title = "Take the selection out of the drawing (Delete)";
  button.addEventListener("click", () => {
    studio.remove();
    focusDrawing(false);
  });
  return button;
}

/** Inline, for a selected call of a definition on the sheet: `N` does the same. */
function inlineButton({ at, name }) {
  const button = el("button", "quiet inline-call", "Inline");
  button.type = "button";
  button.title = `Put the body of ·${name} in this node's place, laying out what calls it afresh. Hover to see it drawn (N)`;
  layoutButton(button, { kind: "inline", at }, () => {
    studio.inline();
    focusDrawing(false);
  });
  return button;
}

/** Make definition, before its name is asked for: `M` does the same. */
function extractButton() {
  const button = el("button", "quiet make-definition", "Make definition…");
  button.type = "button";
  button.title = "Take the selection out into a new definition below the sheet, and call it here (M)";
  button.addEventListener("click", () => studio.startExtract());
  return button;
}

/**
 * Make definition's name field, holding a free name: Enter or Make takes
 * the selection out into a definition of that name, as one edit, and
 * Escape puts the field away. A refused name stays to be corrected.
 */
function extractField() {
  const row = el("div", "extract");
  const label = el("label", "field");
  const input = transliterating(el("input"));
  input.value = studio.extraction.name;
  input.setAttribute("aria-label", "The new definition's name");
  const make = el("button", "quiet", "Make");
  make.type = "button";
  const commit = () => {
    studio.extraction.name = input.value;
    studio.extract(input.value);
  };
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") commit();
    if (e.key === "Escape") {
      studio.extraction = null;
      showInspector();
      focusDrawing(true);
    }
  });
  make.addEventListener("click", commit);
  label.append(el("span", "name", "Name"), input);
  row.append(label, make);
  return row;
}

/** Opens Make definition's name field, focused with its name selected, so typing replaces it. */
function focusExtract() {
  showInspector();
  const input = inspector.querySelector(".extract input");
  input?.focus({ preventScroll: true });
  input?.select();
}

/** The inspector's field for a text, committing one `set_text` on Enter or when it is left. */
function textField(target) {
  const { text } = target;
  const label = el("label", "field");
  const input = transliterating(el("input"));
  input.value = text.content;
  const kind = text.kind === "number" ? "Number" : text.kind === "word" ? "Name" : "Text";
  input.setAttribute("aria-label", kind);
  const name = el("span", text.kind === "number" ? "name scrub" : "name", kind);
  if (text.kind === "number") {
    name.title = "Drag sideways to change it; Shift for steps of ten";
    scrubbing(name);
  }
  // Enter commits, and the blur that follows mustn't commit again. A
  // refused value stays in the field to be corrected, and Enter tries it
  // again once it has changed.
  let tried = text.content;
  const commit = () => {
    if (input.value === tried) return;
    tried = input.value;
    commitText(target, input.value);
  };
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    // Escape, or Enter on the text as it stands, leaves the field for the
    // drawing, as a commit does, so the keyboard never stays stranded here.
    if (e.key === "Enter" && input.value === text.content) return void focusDrawing(true);
    if (e.key === "Enter") commit();
    if (e.key === "Escape") {
      input.value = text.content;
      focusDrawing(true);
    }
  });
  input.addEventListener("change", commit);
  label.append(name, input);
  return label;
}

/** A labelled count with − and + buttons, each calling `set(n)` with the new count. */
function stepper(label, n, set) {
  const row = el("div", "stepper");
  const fewer = el("button", "quiet", "−");
  const more = el("button", "quiet", "+");
  const word = label.toLowerCase();
  for (const [button, by, says] of [[fewer, -1, `One fewer ${word.slice(0, -1)}`], [more, 1, `One more ${word.slice(0, -1)}`]]) {
    button.type = "button";
    button.setAttribute("aria-label", says);
    button.title = says;
    button.addEventListener("click", () => set(n + by));
  }
  fewer.disabled = n === 0;
  row.append(el("span", "name", label), fewer, el("span", "count", String(n)), more);
  return row;
}

/** One `set_text` for a text's new content, from the inspector or in place. */
function commitText(target, content) {
  closeInline();
  studio.retext(target, content);
}

/** Opens the inspector's field on a text an edit just drew, focused, so typing renames it. */
function nameField() {
  showInspector();
  const input = inspector.querySelector(".field input");
  if (!input) return;
  input.focus({ preventScroll: true });
  input.select();
}

/** The inspector's number scrubs as the constant does: drag it sideways. */
function scrubbing(handle) {
  handle.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !studio.scrubStart()) return;
    e.preventDefault();
    handle.setPointerCapture(e.pointerId);
    const x = e.clientX;
    const move = (m) => studio.scrubMove(m.clientX - x, m.shiftKey);
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      studio.scrubEnd();
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  });
}

let inline = null;

/** Enter on a selected text: a field over its cells, committing one `set_text`. */
function editInline(target) {
  closeInline();
  const input = transliterating(el("input", "inline-text keep"));
  input.value = target.text.content;
  input.setAttribute("aria-label", "Edit the text");
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") commitText(target, input.value);
    if (e.key === "Escape") closeInline();
  });
  input.addEventListener("blur", () => setTimeout(closeInline));
  inline = { input, target };
  drawing.append(input);
  placeInline();
  input.focus({ preventScroll: true });
  input.select();
}

function placeInline() {
  const { input, target } = inline;
  place(input, target.at);
  const r = geo.cell_rect(target.at.row, target.at.col, target.at.row, target.at.col + Math.max(target.at.span, 4) - 1, false, false);
  Object.assign(input.style, { width: `${r.width}px`, height: `${r.height}px`, fontSize: `${r.height * 0.6}px` });
}

function closeInline() {
  if (!inline) return;
  const { input } = inline;
  inline = null;
  const had = input === document.activeElement;
  input.remove();
  if (had) focusDrawing(true);
}

// The context palette (palette.js): a combobox of what to place where a
// drag ended, or at the cursor. Arrow keys move through it, Enter picks,
// and a query matches meaning, letters, reading or keys.

function closeMenu() {
  // Focus in a removed palette would fall to the page, out of Escape's reach.
  if (menu?.contains(document.activeElement)) focusDrawing(false);
  menu?.remove();
  menu = null;
}

/**
 * Opens the palette at `at`. `mode` is `"feed"` with the dragged source
 * `from`, `"source"` with the unwired arrowhead `to` to feed, `"inline"`
 * on a wire to splice a call into, or `"place"` with neither.
 */
function openMenu(at, { mode, from = null, to = null }) {
  closeMenu();
  const callees = docs.get(current().src).palette(from?.row, from?.col);
  // Every word can be found by how it sounds or how it is typed, shown or not.
  callees.forEach((c) => ((c.reading = reading(c.word)), (c.keys = keysOf(c.word))));
  const choices = new Choices(offer(callees, mode));
  menu = el("div", "palette");
  const filter = el("input");
  const prompts = { feed: "Feed it into…", source: "Feed the arrowhead from…", inline: "Splice into the wire…" };
  filter.placeholder = prompts[mode] ?? "Place…";
  filter.setAttribute("role", "combobox");
  filter.setAttribute("aria-expanded", "true");
  filter.setAttribute("aria-autocomplete", "list");
  filter.setAttribute("aria-controls", "palette-list");
  filter.setAttribute("aria-label", "Filter by meaning, letters, reading or keys");
  const list = el("ul");
  list.id = "palette-list";
  list.setAttribute("role", "listbox");
  menu.append(filter, list);

  const pick = (c) => {
    closeMenu();
    focusDrawing(false);
    placeChoice(c, at, { mode, from, to });
  };

  const show = () => {
    list.replaceChildren(
      ...choices.items.map((c, i) => {
        const item = el("li");
        item.id = `palette-${i}`;
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", String(i === choices.index));
        if (i === choices.index) item.classList.add("chosen");
        const arity = c.kind === "node" ? `${c.inputs}→${c.outputs}` : "";
        const word = el("span", "word", c.word);
        if (layer.shown && c.reading) word.append(el("span", "reading", c.reading));
        const gloss = layer.message(c.gloss);
        item.append(word, el("span", "gloss", gloss), el("span", "arity", arity));
        if (c.mirror) item.append(el("span", "mirror", `⇄ ${c.mirror}`));
        item.title = c.mirror ? `${gloss}; its mirror ${layer.message(c.mirror)} is the dual` : gloss;
        item.addEventListener("pointerdown", (e) => e.stopPropagation());
        item.addEventListener("click", (e) => {
          e.stopPropagation();
          pick(c);
        });
        return item;
      }),
    );
    if (choices.chosen) {
      filter.setAttribute("aria-activedescendant", `palette-${choices.index}`);
      list.children[choices.index]?.scrollIntoView({ block: "nearest" });
    } else filter.removeAttribute("aria-activedescendant");
  };
  filter.addEventListener("input", () => {
    choices.filter(filter.value);
    show();
  });
  filter.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Tab") return closeMenu();
    const answer = choices.key(e.key);
    if (answer) e.preventDefault();
    if (answer === "close") closeMenu();
    else if (answer === "pick") pick(choices.chosen);
    else if (answer === "move") show();
  });
  menu.addEventListener("pointerdown", (e) => e.stopPropagation());
  menu.addEventListener("click", (e) => e.stopPropagation());
  show();
  // A flip of the layer shows the list again and moves it with its cell.
  Object.assign(menu, { at, show });
  document.body.append(menu);
  placeMenu();
  // After the click that ends the drag, which would take focus back.
  setTimeout(() => filter.focus({ preventScroll: true }));
}

/** Places a palette pick as one edit. */
function placeChoice(c, at, how) {
  studio.pick(placing(c, at, how));
}

/**
 * Fixed over the page rather than inside the drawing's scroll box, which
 * would clip it: below the drop point, or above it when there's no room.
 */
function placeMenu() {
  const { at } = menu;
  const below = clientOf({ row: at.row + 1, col: at.col });
  const above = clientOf(at).y - menu.offsetHeight - 8;
  const room = below.y + menu.offsetHeight + 8 <= innerHeight;
  // The page's width, not innerWidth, which anything too wide would stretch.
  const width = document.documentElement.clientWidth;
  menu.style.left = `${Math.max(8, Math.min(below.x, width - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, room || above < 8 ? below.y : above)}px`;
}

document.addEventListener("pointerdown", (e) => {
  if (menu && !menu.contains(e.target)) closeMenu();
});
// A fixed palette would drift from its drop point as the page scrolls.
addEventListener("scroll", (e) => menu && !menu.contains(e.target) && closeMenu(), { capture: true, passive: true });

// Live value badges: after each edit, a beat later, the sheet is traced off
// the main thread and each wire shows the value it carried during the first
// call of its definition. A held preview (a scrub, a nudge) is traced at
// once. Until a text's values arrive, the last ones stay, dimmed, on the
// wires the edit kept. Tracing is optional: if it fails or isn't available,
// the drawing has no badges, and the status beside the Values switch says
// why.

const TRACE_LIMIT_MS = 4000;
const FIRST_CALL = "Each wire shows the value it carried during the first call of its definition.";

let traceTimer;
/** The last trace: the text it traced, and its values. */
let traced = { src: null, values: [] };
let badges = null;
/** Counts trace requests; a result for any but the latest is dropped. */
let traceAsked = 0;

// One trace at a time. A result for a text since edited is dropped: the
// newer text's trace is waiting, or is about to be asked for.
const tracer = new Flight({
  spawn,
  limit: TRACE_LIMIT_MS,
  current: () => traceAsked,
  settle: (job, outcome) => {
    if (outcome.broken !== undefined) {
      traced = { src: null, values: [] };
      showTrace("unavailable", `The values couldn’t be worked out${outcome.broken ? `: ${outcome.broken}` : ""}.`);
    } else if (outcome.timedOut) {
      traced = { src: job.src, values: [] };
      showTrace("unavailable", `Working out the values took longer than ${TRACE_LIMIT_MS / 1000} s, so it was stopped.`);
    } else {
      traced = { src: job.src, values: outcome.failed ? [] : outcome.wires };
      showTraced(outcome);
    }
    showOverlays();
  },
});

/** Says how the last trace went, with a jump to a runtime error. */
function showTraced({ failed, error, stopped }) {
  if (failed) return showTrace("unavailable", `The values couldn’t be worked out: ${failed}`);
  // A static error means the sheet couldn't run at all; runtime codes are R.
  if (error && !error.code.startsWith("R")) return showTrace("unavailable", "The sheet has errors, so it can’t run.");
  if (error) return showTrace("runtime error", `${error.code}: ${error.message}. Wires after it have no value.`, error);
  if (stopped) return showTrace("stopped at step budget", "The run hit its step budget, so wires it hadn’t reached have no value.");
  showTrace("complete");
}

function showTrace(state, detail = "", at = null) {
  const title = [FIRST_CALL, detail].filter(Boolean).join(" ");
  layer.say(traceState, title, { title: true });
  if (at) {
    // One-based, like the diagnostics.
    const jump = el("button", "link", `runtime error ${at.row + 1}:${at.col + 1}`);
    jump.type = "button";
    layer.say(jump, `${title} Click to show where it failed.`, { title: true });
    jump.addEventListener("click", () => jumpTo(at));
    traceState.replaceChildren(jump);
  } else {
    traceState.replaceChildren(state);
  }
  placeRunState();
}

/** Sets `--above`, main's top on the page, which style.css fits main under. */
function placeMain() {
  const top = document.querySelector("main").getBoundingClientRect().top + scrollY;
  document.documentElement.style.setProperty("--above", `${Math.round(top)}px`);
}

/** Hides the drawing pane's hint whenever it would be cut: a hint cut to
 * "Dra…" teaches nothing (PLAN P12.0). Hidden by visibility, so it keeps
 * its width and can be measured again. */
function placeHint() {
  const hint = drawingHead.querySelector(".hint-line");
  if (hint) hint.classList.toggle("cut", hint.scrollWidth > hint.clientWidth + 1);
}

/** Puts the trace status and the Values switch in the drawing pane's head
 *  while it has room for them, and under the drawing when it hasn't, so no
 *  control lies past the pane's edge. The head keeps one row, level with the
 *  text pane's. */
function placeRunState() {
  // Moving a node drops its focus, so a switch being used stays put.
  if (runState.contains(document.activeElement)) return;
  const inHead = runState.parentElement === drawingHead;
  if (!inHead) drawingHead.append(runState);
  if (drawingHead.scrollWidth > drawingHead.clientWidth) runFoot.append(runState);
}

const untraceable = () => !values.checked || shown.some((d) => d.severity === "error");

function scheduleTrace() {
  clearTimeout(traceTimer);
  if (untraceable()) return requestTrace();
  showTrace("computing…");
  traceTimer = setTimeout(requestTrace, 250);
}

function requestTrace(src = studio?.text ?? editor.value) {
  clearTimeout(traceTimer);
  if (untraceable()) {
    traced = { src, values: [] };
    // Nothing asked for before is wanted now, not even the trace in flight.
    tracer.cancel();
    if (values.checked) showTrace("unavailable", "The sheet has errors, so it can’t run.");
    else showTrace("");
    return showOverlays();
  }
  showTrace("computing…");
  tracer.request({ kind: "trace", src, rev: ++traceAsked });
}

/** Carries the last values through an edit's map, onto the wires it kept. */
function carryValues(map) {
  traced = {
    src: traced.src,
    values: traced.values.flatMap(({ wire, value }) => {
      const to = map.map_wire(wire);
      return to === undefined ? [] : [{ wire: to, value }];
    }),
  };
}

function showBadges(svg) {
  const view = current();
  if (values.checked && badges?.group.parentNode === svg && badges.trace === traced && badges.src === view.src) {
    // Keep the badges above overlays redrawn for the selection.
    svg.append(badges.group);
    return;
  }
  badges?.group.remove();
  badges = null;
  if (!values.checked || !traced.values.length) return;

  // Until this text's values arrive, the last ones show dimmed.
  const group = svgEl("g", traced.src === view.src ? "overlay badges" : "overlay badges stale");
  badges = { group, trace: traced, src: view.src };
  svg.append(group);
  for (const { wire, value } of traced.values) {
    const w = view.wires[wire];
    if (!w) continue;
    const badge = svgEl("g", "badge");
    const label = svgEl("text", "", {
      ...pointOf(badgeCell(view, w.cells)),
      "text-anchor": "middle",
      "dominant-baseline": "central",
    });
    label.textContent = value;
    const title = svgEl("title");
    title.textContent = value;
    badge.append(title, label);
    group.append(badge);
    const box = label.getBBox();
    const pad = { x: 140, y: 40 };
    badge.prepend(svgEl("rect", "", {
      x: box.x - pad.x, y: box.y - pad.y,
      width: box.width + 2 * pad.x, height: box.height + 2 * pad.y,
      rx: (box.height + 2 * pad.y) / 2,
    }));
  }
}

values.addEventListener("change", () => {
  store.set("values", values.checked);
  requestTrace();
});

document.addEventListener("selectionchange", () => {
  if (document.activeElement !== editor) return;
  const { row, col } = cell_of_offset(editor.value, editor.selectionStart);
  $("cursor").textContent = `${row + 1}:${col + 1}`;
});

// Running happens in a worker, so a program that never stops can be cut off.
// Its output keeps the revision it ran; once the text moves on, the output
// is dimmed and says so, and its error no longer links into the text.

const runner = new Flight({
  spawn,
  limit: RUN_LIMIT_MS,
  settle: finish,
});
/** The revision the output shows the run of, or null when it shows none. */
let outputRev = null;
let outputMs = "";

function setRunning(on) {
  runButton.textContent = on ? "Stop" : "Run";
  runButton.classList.toggle("running", on);
  showOutputAge();
}

/** Says, beside the output, whether it is running, took how long, or describes an earlier text. */
function showOutputAge() {
  const stale = outputRev !== null && outputRev !== rev;
  output.classList.toggle("stale", stale);
  const link = output.querySelector("button.failure");
  if (link) {
    link.disabled = stale;
    link.title = stale ? "From an earlier version of the text, so it no longer points into it" : "Show where it failed";
  }
  $("output-meta").textContent = runner.busy
    ? "running…"
    : [outputMs, stale && "from an earlier version"].filter(Boolean).join(" · ");
}

/** Shows a message in place of output. */
function say(text, className = "hint") {
  outputRev = null;
  outputMs = "";
  output.replaceChildren(layer.say(el("span", className), text));
  showOutputAge();
}

function runProgram() {
  if (runner.busy) return stop("Stopped.");
  runner.request({ kind: "run", src: editor.value, rev });
  setRunning(true);
  // Stacked, Output is under the drawing; fitted, it is always on screen.
  if (!fitted.matches) output.closest(".pane").scrollIntoView({ block: "nearest", behavior: reducedMotion.matches ? "auto" : "smooth" });
}

function finish(job, result) {
  setRunning(false);
  if (result.timedOut) return say(`Stopped after ${RUN_LIMIT_MS / 1000} seconds.`);
  if (result.broken !== undefined) {
    return say(`The runner failed${result.broken ? ` (${result.broken})` : ""}. Run starts a fresh one.`, "failure");
  }
  if (result.failed) return say(`The runner crashed (${result.failed}). It has been restarted.`, "failure");
  if (result.error) {
    // The wasm text is zero-based, as in every dump; the page counts from
    // one, like the diagnostics and the CLI's report.
    const { at } = result;
    const text = at ? `error ${at.row + 1}:${at.col + 1} ${at.code}: ${at.message}` : result.error;
    if (at) {
      const failure = layer.say(el("button", "failure"), text);
      failure.type = "button";
      failure.addEventListener("click", () => jumpTo(at));
      output.replaceChildren(failure);
    } else {
      output.replaceChildren(layer.say(el("span", "failure"), text));
    }
  } else if (result.diagnostics.some((d) => d.severity === "error")) {
    say("The sheet has errors, so it can’t run yet. See Diagnostics.");
  } else if (!result.outputs.length) {
    say("·𐑥𐑱𐑯 has no outputs.");
  } else {
    output.textContent = result.outputs.join("\n");
    if (job.rev === rev) tour.ran(current());
  }
  outputRev = job.rev;
  outputMs = `${result.ms < 1 ? "under 1" : Math.round(result.ms)} ms`;
  showOutputAge();
}

function stop(message) {
  runner.stop();
  setRunning(false);
  say(message);
}

runButton.addEventListener("click", runProgram);
editor.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
    e.preventDefault();
    runProgram();
  }
});

// Format, theme, examples.

let noteTimer;
/** Characters past which a note takes a row of its own, so that it doesn't squeeze or move the buttons. */
const LONG_NOTE = 50;
function note(text) {
  const shown = $("note");
  shown.textContent = text;
  shown.classList.toggle("long", text.length > LONG_NOTE);
  clearTimeout(noteTimer);
  // Long enough to read: a refusal says its cause and a next step.
  noteTimer = setTimeout(() => {
    shown.textContent = "";
    shown.classList.remove("long");
  }, Math.max(2500, text.length * 60));
}

/** Clears `words` from the status line and the note, wherever they are still the last thing said. */
function unsay(words) {
  if (statusLine.dataset.plain === words) showStatus();
  if ($("note").textContent === words) note("");
}

$("format").addEventListener("click", () => {
  const formatted = doc().formatted();
  if (formatted === undefined) return note("Fix the character errors first.");
  if (formatted === editor.value) return note("Already canonical.");
  const caret = cell_of_offset(editor.value, editor.selectionStart);
  replaceAll(formatted);
  settle();
  jumpTo(caret, false);
  note("Formatted.");
});

// Tidy and Inline (automatic layout): hovered or focused for a beat, the
// button draws the sheet its edit would leave as a ghost, as a Fix button
// does; pressed, it makes the edit as one undo step. Both are worked out on
// a worker, since the largest sheets take a second or more, and ending the
// worker is what stops one. What a press does until its answer comes is
// studio.js's.

/** Far past the slowest sheet inside the layout's own limits, on a slow phone. The reader can stop one sooner. */
const LAYOUT_LIMIT_MS = 60_000;

const layouts = new Flight({
  spawn,
  limit: LAYOUT_LIMIT_MS,
  settle: (job, { answer, timedOut, failed, broken }) => {
    // An idle worker that broke: the next layout starts a fresh one.
    if (!job) return;
    if (answer) return studio.answered(answer);
    if (timedOut) return studio.answered({ failed: `took longer than ${LAYOUT_LIMIT_MS / 1000} s, so it was stopped. The sheet is as it was.` });
    const why = failed ?? broken;
    studio.answered({ failed: `failed${why ? ` (${why})` : ""}. The sheet is as it was. Try again.` });
  },
});

/**
 * How many keys, presses and clicks there have been, anywhere on the page.
 * A Tidy or Inline goes in by itself only when there was none since it was
 * pressed. A modifier alone or a key's repeats are nothing new, and nor are
 * pointer moves and the wheel: a trackpad still coasting when T is pressed
 * mustn't hold a small sheet's Tidy back. A finger that scrolls does count:
 * it goes down as any press does, and a write could stop the page under it.
 */
let acts = 0;
const MODIFIERS = ["Alt", "AltGraph", "CapsLock", "Control", "Meta", "Shift"];
for (const type of ["keydown", "pointerdown", "click"]) {
  addEventListener(type, (e) => {
    if (!e.repeat && !MODIFIERS.includes(e.key)) acts++;
  }, { capture: true });
}

/**
 * Makes `button` Tidy's or Inline's: a ghost of `edit` while hovered or
 * focused, and on a click `press()`, or the end of its own press once it
 * reads Stop.
 */
function layoutButton(button, edit, press) {
  const enter = () => layoutGhost?.enter((done) => studio.layout(edit, done));
  const leave = () => layoutGhost?.leave();
  button.addEventListener("pointerenter", enter);
  button.addEventListener("focus", enter);
  button.addEventListener("pointerleave", leave);
  button.addEventListener("blur", leave);
  Object.assign(button.dataset, { layout: JSON.stringify(edit), label: button.textContent });
  labelLayout(button);
  // Enter held down would press it, stop it and press it again.
  button.addEventListener("keydown", (e) => e.repeat && e.key === "Enter" && e.preventDefault());
  // A press is for what the button read as it went down: the answer can come
  // before it is let go, and a press on Stop mustn't put the drawing in. Any
  // other click, by Enter or a screen reader, is for what the button reads now.
  let down = null;
  const goesDown = () => (down = { acts, stops: readsStop(button) });
  button.addEventListener("pointerdown", goesDown);
  button.addEventListener("keydown", (e) => e.key === " " && !e.repeat && goesDown());
  button.addEventListener("click", () => {
    leave();
    if (down?.acts === acts - 1 ? down.stops : readsStop(button)) studio.stopLayout();
    else press();
  });
}

const readsStop = (button) => studio?.working === button.dataset.layout;

function labelLayout(button) {
  // The words change within their text node: WebKit sends no click for a
  // press whose node was replaced meanwhile.
  button.firstChild.data = readsStop(button) ? "Stop" : button.dataset.label;
}

layoutButton($("tidy"), { kind: "tidy" }, () => studio?.tidy({ beside: true }));

// Escape ends a waiting Tidy or Inline from anywhere, since pressing Tidy
// can leave focus on its button. So does undo: the first one ends the press,
// and the next takes back an edit.
addEventListener("keydown", (e) => {
  const undo = (e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "z";
  if (e.key !== "Escape" && !undo) return;
  if (e.defaultPrevented || e.isComposing || document.querySelector("dialog[open]")) return;
  if (studio?.stopLayout()) e.preventDefault();
});

$("theme").addEventListener("click", () => {
  const theme = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  document.documentElement.dataset.theme = theme;
  store.set("theme", theme);
  showDrawing();
});

/** `03-double` as the picker shows it: `03 · double`. */
function label(name) {
  const [, number, rest] = name.match(/^(\d+)-(.*)$/) ?? [, "", name];
  return `${number ? `${number} · ` : ""}${rest.replace(/-ascii$/, " (ASCII)").replaceAll("-", " ")}`;
}

// The editor holds one slot at a time: an example's draft, the tour's, or
// a sheet of yours (drafts.js). Every keystroke saves into it, and opening a
// slot replaces the text as one undoable edit, so nothing typed is ever
// lost: it is in its slot's draft, and an undo brings it back. Removing a
// sheet of yours is the one thing that can't be undone, so it asks first.

let slot = null;
const originals = new Map();
/** Each slot opening, so an undo past one returns to the slot it left. */
const opened = [];
let opening = 0;
/** The examples in the picker's order (examples/index.json), and whether they loaded. */
let names = [];
let listed = true;
/** The picker's value for New sheet, which is no slot. */
const NEW_SHEET = "new-sheet";

const baseOf = (name) => (name === TOUR_SLOT ? TOUR_EXAMPLE : name);
const known = (name) => names.includes(name) || store.yours().includes(name);
const optionOf = (name) => [...examples.options].find((o) => o.value === name);

/** A slot as the picker and the gallery name it. */
function slotLabel(name, edited = false) {
  if (isYours(name)) return yoursLabels().get(name) ?? yoursLabel(store.draft(name) ?? "");
  return `${name === TOUR_SLOT ? `Tour · ${label(TOUR_EXAMPLE)}` : label(name)}${edited ? " · edited" : ""}`;
}

/** Each sheet of yours's label as its text gives it, kept so relabelling parses nothing. */
const yoursTextLabels = new Map();

/**
 * Your sheets' labels in list order. A label two sheets share (the same
 * link opened, changed and shared again; two New sheets) is numbered from
 * the second, "· 2", so the picker tells them apart.
 */
function yoursLabels() {
  const seen = new Map();
  return new Map(store.yours().map((name) => {
    if (!yoursTextLabels.has(name)) {
      yoursTextLabels.set(name, yoursLabel(name === slot ? editor.value : store.draft(name) ?? ""));
    }
    const base = yoursTextLabels.get(name);
    const count = (seen.get(base) ?? 0) + 1;
    seen.set(base, count);
    return [name, count === 1 ? base : `${base} · ${count}`];
  }));
}

/** A sheet of yours named by its text (`sheetLabel`). */
function yoursLabel(text) {
  if (text === editor.value) return sheetLabel(doc().definition_names(), reading);
  const read = new Doc(text);
  try {
    return sheetLabel(read.definition_names(), reading);
  } finally {
    read.free();
  }
}

/**
 * Fills the picker: the examples, then your sheets under Yours with New
 * sheet last. The tour's slot is there too, hidden, to name it while open.
 */
function listSheets() {
  const open = slot ?? store.get("example");
  const examplesGroup = document.createElement("optgroup");
  examplesGroup.label = "Examples";
  examplesGroup.append(...names.map((name) => new Option(slotLabel(name, store.draft(name) !== null), name)));
  if (!listed) {
    // The picker still names what is open, and says why it holds nothing else.
    const failed = new Option("Examples didn’t load", "");
    failed.disabled = true;
    examplesGroup.append(failed);
    if (open && open !== TOUR_SLOT && !isYours(open)) {
      examplesGroup.append(new Option(slotLabel(open, store.draft(open) !== null), open));
    }
  }
  const yoursGroup = document.createElement("optgroup");
  yoursGroup.label = "Yours";
  // Read afresh: a draft can change while its sheet isn't open (one set
  // aside, then restored).
  yoursTextLabels.clear();
  const labels = yoursLabels();
  yoursGroup.append(...store.yours().map((name) => new Option(labels.get(name), name)), new Option("New sheet", NEW_SHEET));
  const tourOption = new Option(slotLabel(TOUR_SLOT), TOUR_SLOT);
  tourOption.hidden = true;
  examples.replaceChildren(examplesGroup, yoursGroup, tourOption);
  if (slot !== null) examples.value = slot;
}

async function fetchOk(url, as = "text") {
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${url}: ${r.status} ${r.statusText}`);
  return r[as]();
}

async function originalOf(name) {
  if (!originals.has(name)) originals.set(name, await fetchOk(asset(`examples/${name}.shaw`)));
  return originals.get(name);
}

function saveDraft() {
  if (!slot) return;
  if (store.saveDraft(slot, editor.value, originals.get(baseOf(slot)))) {
    storageWarned = false;
  } else if (!storageWarned) {
    storageWarned = true;
    // Said once, so after whatever else this edit says in the note.
    queueMicrotask(() => note("Couldn’t save a draft: browser storage is full or off. Edits last until you leave."));
  }
  showEdited();
}

/**
 * Shows whether the slot differs from its original, by the picker, and
 * offers Reset for an edited example or Remove sheet for a sheet of yours.
 * A sheet of yours is named by `refresh` instead, from the revision it reads.
 */
function showEdited() {
  const yours = isYours(slot);
  const base = slot && baseOf(slot);
  const edited = Boolean(slot) && !yours &&
    (originals.has(base) ? editor.value !== originals.get(base) : store.draft(slot) !== null);
  resetButton.hidden = !edited;
  removeSheetButton.hidden = !yours;
  const option = !yours && optionOf(slot);
  if (option) option.textContent = slotLabel(slot, edited);
}

/**
 * Makes `next` the slot the editor saves into, without touching the text.
 * The editor is read-only until the first slot, since text typed with no
 * slot to save into would be lost when the first sheet arrives.
 */
function enter(next) {
  if (next !== TOUR_SLOT) tour.stop();
  // Not left to `changed`: a sheet with the same text changes nothing.
  studio?.stopLayout(null);
  if (slot === null) {
    editor.readOnly = false;
    $("note").textContent = "";
  }
  slot = next;
  store.set("example", next);
  examples.value = next;
  nameSlot();
  showEdited();
}

/** Puts the open slot's name in the address, so a reload returns to it. */
function nameSlot() {
  // The tour has no address of its own: a reload returns to it by `example`.
  history.replaceState(null, "", slot === TOUR_SLOT ? location.pathname + location.search : `#${slot}`);
}

/**
 * Opens a slot: its draft, or with `fresh` (or no draft) its example's
 * original. A sheet of yours has no original, and opens empty without a
 * draft. `initial` sets the text with no undo step: the page's first text,
 * or the one after a sheet is removed. False when the text couldn't be
 * loaded; then nothing changes.
 */
async function openSlot(next, { fresh = false, initial = false } = {}) {
  const gen = ++opening;
  const yours = isYours(next);
  const original = yours ? "" : await originalOf(baseOf(next)).catch(() => undefined);
  if (gen !== opening) return false;
  const draft = fresh ? null : store.draft(next);
  const text = draft ?? original;
  if (text === undefined) {
    note(`Couldn’t load ${label(baseOf(next))}.`);
    examples.value = slot ?? "";
    return false;
  }
  const from = { slot, text: editor.value };
  enter(next);
  say("Run the program to see what ·𐑥𐑱𐑯 returns.");
  if (initial) {
    editor.value = text;
    settle();
    changed();
  } else {
    const back = document.activeElement;
    const ring = back?.matches(":focus-visible");
    replaceText(text, { row: 0, col: 0 });
    // Only a real edit leaves an undo step to follow back.
    if (from.text !== text) opened.push({ from, to: { slot: next, text } });
    if (opened.length > 50) opened.shift();
    // Arrowing through the picker must keep working.
    if (back && back !== document.body) back.focus({ preventScroll: true, focusVisible: ring });
  }
  if (draft !== null && !yours) note("Your draft is back. Reset loads the original.");
  return true;
}

/**
 * Follows an undo or redo across a slot opening: the text is then the
 * other slot's, so the editor must save into that slot again.
 */
function followHistory(inputType) {
  const undo = inputType === "historyUndo";
  if (!undo && inputType !== "historyRedo") return;
  for (let i = opened.length - 1; i >= 0; i--) {
    const [here, there] = undo ? [opened[i].to, opened[i].from] : [opened[i].from, opened[i].to];
    if (here.slot === slot && there.text === editor.value) {
      if (there.slot !== slot) enter(there.slot);
      return;
    }
  }
}

editor.addEventListener("input", (e) => {
  followHistory(e.inputType);
  if (e.inputType === "historyUndo") undoPending = true;
  changed();
});

examples.addEventListener("change", () => (examples.value === NEW_SHEET ? newSheet() : openSlot(examples.value)));

async function newSheet() {
  const made = store.newSheet();
  if (made === null) {
    examples.value = slot ?? "";
    note("Couldn’t make a sheet: browser storage is full or off.");
    return;
  }
  listSheets();
  if (await openSlot(made)) note("New sheet, listed under Yours.");
}

const removeDialog = $("remove-dialog");
removeSheetButton.addEventListener("click", () => {
  $("remove-question").textContent = `Remove ${slotLabel(slot)}? Its text can’t be brought back.`;
  removeDialog.returnValue = "";
  removeDialog.showModal();
});
removeDialog.addEventListener("close", async () => {
  if (removeDialog.returnValue !== "remove" || !isYours(slot)) return;
  const gone = slot;
  const named = slotLabel(gone);
  // Opened first, so nothing typed meanwhile saves into the removed sheet.
  if (!(await openSlot(names[0] ?? TOUR_EXAMPLE, { initial: true }))) return;
  if (!store.removeSheet(gone)) {
    note("Couldn’t remove the sheet: browser storage refused.");
    return;
  }
  for (let i = opened.length - 1; i >= 0; i--) {
    if (opened[i].from.slot === gone || opened[i].to.slot === gone) opened.splice(i, 1);
  }
  listSheets();
  examples.focus();
  note(`Removed ${named}.`);
});

resetButton.addEventListener("click", async () => {
  if (!(await openSlot(slot, { fresh: true }))) return;
  editor.focus({ preventScroll: true });
  note("Original loaded. Undo brings your edits back.");
});

// Links (links.js). Share copies one for the open sheet, whatever it is;
// an address holding one opens its text as a sheet of yours. The address
// bar names the open slot either way, so a reload reopens the sheet.

$("share").addEventListener("click", async () => {
  const text = editor.value;
  const limit = link_text_limit();
  if (new TextEncoder().encode(text).length > limit) return note(tooLongToShare(limit));
  const link = linkTo(location, encodeLink(text));
  try {
    await navigator.clipboard.writeText(link);
  } catch {
    // Refused, or no clipboard here at all: the link is still what is shared.
    $("share-why").textContent =
      `The browser didn’t allow copying to the clipboard, so the link wasn’t copied. It is ${link.length.toLocaleString("en-US")} characters long.`;
    const field = $("share-link");
    field.value = link;
    $("share-dialog").showModal();
    field.focus();
    field.select();
    return;
  }
  note(copiedNote(link));
});

/**
 * Opens the address `name` (without its `#`) if it holds a link: its
 * sheet of yours, made the first time and reopened with its edits after.
 * A link that can't be read opens nothing and says why; the open sheet
 * stays, and so does its name in the address. False when `name` isn't a
 * link but a slot's name.
 */
async function openLink(name) {
  const link = await admitLink(store, name, decodeLink);
  if (link === null) return false;
  if (link.refused) {
    // Before the first slot opens there is no name to put back.
    if (slot !== null) nameSlot();
    note(link.refused);
    return true;
  }
  listSheets();
  if (link.slot === slot) nameSlot();
  else if (!(await openSlot(link.slot))) return true;
  note(openedNote(link.added));
  return true;
}

async function startTour(initial = false) {
  if (await openSlot(TOUR_SLOT, { fresh: true, initial })) tour.start(current());
}

$("tour-start").addEventListener("click", () => startTour());

/** The gallery (gallery.js), made once the wasm package has loaded. */
let gallery;
/** gallery.json's entries, fetched when the gallery first opens. */
let galleryEntries = null;
$("gallery-open").addEventListener("click", () => gallery?.show());
$("gallery-close").addEventListener("click", () => $("gallery").close());

/** The Poster dialog (poster.js), made once the wasm package has loaded. */
let poster;
$("poster-open").addEventListener("click", () => poster?.show());
$("poster-close").addEventListener("click", () => $("poster").close());

async function main() {
  try {
    await init();
  } catch (e) {
    // Nothing works without the package, so say so where a reader looks
    // first, rather than leave the page looking ready.
    const why = `Studio couldn’t load its WebAssembly (${e?.message ?? e}). Reload the page to try again.`;
    drawing.replaceChildren(el("p", "hint", why));
    output.replaceChildren(el("span", "failure", why));
    $("note").textContent = "Didn’t load.";
    runButton.disabled = true;
    $("format").disabled = true;
    $("tidy").disabled = true;
    for (const id of ["gallery-open", "share", "poster-open"]) $(id).disabled = true;
    console.error(e);
    return;
  }
  readings.checked = store.get("readings") !== "false";
  layer = new Layer({ on: readings.checked, annotate, changed: relayer });
  studio = new Studio({
    apply: applyEdit,
    text: () => editor.value,
    write: writeText,
    doc: (text) => docs.get(text),
    view: viewOf,
    seed: (d) => docs.seed(d),
    layout: (src, edit) => layouts.request({ kind: "layout", src, edit, rev }),
    stopLayout: () => layouts.stop(),
    repairs: (text) => (text === fixes.src ? fixes.repairs : docs.get(text).repairs()),
    acts: () => acts,
    workingChanged: () => document.querySelectorAll("[data-layout]").forEach(labelLayout),
    refused,
    status: showStatus,
    statusTaken: () => boxTool.on || drag?.kind === "box",
    note,
    unsay,
    changed: selectionChanged,
    mapped: carryValues,
    previewed: (text) => requestTrace(text),
    palette: (at, mode, to) => {
      if (mode === "inline") return void openMenu(at, { mode });
      if (mode === "source") return void openMenu(at, { mode, to });
      const box = boxAt(current(), at);
      if (!box || box.kind === "node") return void showStatus("/ opens the palette on blank sheet inside a definition, or on a wire: move the cursor there.", "hint");
      openMenu(at, { mode: "place" });
    },
    editText: editInline,
    name: nameField,
    extracting: focusExtract,
    help: () => toggleHelp(),
    zoom: zoomBy,
    gloss: () => layer.shown,
    portNames: port_names(),
  });
  boxTool = new BoxTool(studio, cellAt);
  marquee = new Marquee(studio, cellAt, boxTool);
  let ghost = null;
  const show = (text) => {
    ghost?.remove();
    ghost = sheetGhost(docs.get(text));
    ghost.classList.add("shown");
    drawing.append(ghost);
  };
  const hide = () => {
    ghost?.remove();
    ghost = null;
  };
  repairGhost = new Ghost({ show, hide });
  layoutGhost = new Ghost({ show, hide });
  showInspector();
  // The page's own Shavian, marked in index.html, shows its readings too.
  layer.resay(document);
  trans = new Transliterator();
  fieldTrans = new Transliterator();
  const entries = table();
  keys = new Set(["/", ...entries.flatMap(([k]) => [...k])]);
  $("keys").replaceChildren(
    ...entries.map(([k, letter, name]) => {
      const item = el("li");
      item.append(el("span", "letter", letter), el("span", "keys", k), el("span", "name", name));
      return item;
    }),
  );
  translit.checked = store.get("translit") !== "false";
  values.checked = store.get("values") !== "false";
  // The head's width follows the window's; the run state doesn't change it.
  new ResizeObserver(() => (placeRunState(), placeHint())).observe(drawingHead);
  // Fitted, main fills the window under what is above it: the header and
  // the tour, which come and go and wrap.
  const above = new ResizeObserver(placeMain);
  for (const node of [document.querySelector("header"), $("tour")]) above.observe(node);
  // Before the first drawing there is no geometry to fit.
  // A resized pane can hide the tour's rings, so they're brought back; the
  // first report is the pane's opening size, not a resize.
  let paneHeight = null;
  new ResizeObserver(() => {
    const resized = paneHeight !== null && paneHeight !== drawing.clientHeight;
    paneHeight = drawing.clientHeight;
    if (!fitted.matches || !geo) return;
    fitSheet();
    if (!resized || ringsShown === undefined) return;
    ringsShown = null;
    showOverlays();
  }).observe(drawing);
  fitted.addEventListener("change", () => (placeMain(), geo && fitSheet()));
  // A placement skipped while the switch had focus happens when focus leaves.
  runState.addEventListener("focusout", () => setTimeout(placeRunState));
  runner.warm();
  layouts.warm();
  fixer.warm();

  try {
    names = await fetchOk(asset("examples/index.json"), "json");
  } catch {
    listed = false;
  }
  store.migrate(names);
  const stopped = store.setAsideStopped();
  const last = store.get("example");
  listSheets();
  addEventListener("hashchange", async () => {
    const name = location.hash.slice(1);
    if (!(await openLink(name)) && name !== slot && known(name)) openSlot(name);
  });
  gallery = new Gallery({
    dialog: $("gallery"),
    list: $("gallery-cards"),
    status: $("gallery-note"),
    entries: () => (galleryEntries ??= fetchOk(asset("gallery.json"), "json").catch((e) => {
      galleryEntries = null;
      throw e;
    })),
    text: originalOf,
    draw: (text) => {
      const read = new Doc(text);
      try {
        return read.render(document.documentElement.dataset.theme === "dark", readings.checked);
      } finally {
        read.free();
      }
    },
    label: (name) => slotLabel(name, store.draft(name) !== null),
    open: (name) => openSlot(name),
  });
  const papers = [...document.querySelectorAll('#poster input[name="paper"]')];
  poster = new PosterDialog({
    dialog: $("poster"),
    papers,
    preview: $("poster-preview"),
    status: $("poster-note"),
    download: $("poster-download"),
    print: $("poster-print"),
    make: (paper) => {
      const dark = document.documentElement.dataset.theme === "dark";
      const gloss = readings.checked;
      const svg = doc().poster(paper, dark, gloss);
      if (svg === undefined) return undefined;
      return { svg, cell: doc().poster_cell_mm(paper, gloss), a3: doc().poster_cell_mm("a3", gloss) };
    },
    legible: legible_cell_mm(),
    slot: () => slot,
    chose: (paper) => store.set("paper", paper),
  });
  const paper = store.get("paper");
  if (PAPERS.some(([id]) => id === paper)) poster.paper = paper;

  // An address opens its link's sheet, its example, with the draft if there
  // is one, or its sheet of yours; otherwise the slot open last time. A
  // first visit starts the tour. A link that can't be read leaves the
  // address to the slot that opens instead, and says why once it has.
  const linked = location.hash.slice(1);
  const link = await admitLink(store, linked, decodeLink);
  if (link?.slot) {
    listSheets();
    await openSlot(link.slot, { initial: true });
  } else if (link === null && known(linked)) await openSlot(linked, { initial: true });
  else if (last === TOUR_SLOT || known(last) || (last && store.draft(last) !== null)) {
    await openSlot(last, { initial: true });
  } else {
    await startTour(true);
  }
  if (!listed) note("Couldn’t load the list of examples.");
  if (link?.slot) note(openedNote(link.added));
  if (link?.refused) note(link.refused);
  if (stopped !== null) offerStopped(stopped);
}

/**
 * Says that `stopped`'s draft stopped the last page while it was being
 * drawn, and offers it back: to open anyway, or to download and inspect.
 */
function offerStopped(stopped) {
  const text = store.stopped(stopped);
  if (text === null) return;
  const open = el("button", "", "Open the draft anyway");
  open.type = "button";
  open.addEventListener("click", async () => {
    if (store.restoreStopped(stopped)) await openSlot(stopped);
  });
  const download = el("a", "", "download it");
  download.href = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
  download.download = `${baseOf(stopped)}.shaw`;
  say(isYours(stopped)
    ? `The page stopped while drawing your sheet ${yoursLabel(text)}, so it opened empty. `
    : `The page stopped while drawing your draft of ${label(baseOf(stopped))}, so the original is open. `);
  output.append(open, " or ", download, ".");
}

main();
