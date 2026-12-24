// Runs programs off the main thread, so a program that never stops can be
// cut off without freezing the page. The same worker, as a second instance,
// traces sheets for the drawing's value badges, as a third works out Tidy and
// Inline, which take a second or more on the largest sheets, and as a fourth
// tries the fixes a sheet is offered.
//
// A request is `{ kind, src, rev }`, where `kind` is "run", "trace",
// "repairs" or "layout", which also has the `edit` to make. The page's
// memory isn't shared, so it sends the text rather than its Doc. The result
// echoes `kind` and `rev`, the editor revision it describes.
import init, { Doc, apply, run, trace } from "./pkg/shawline_wasm.js";

const ready = init();

/**
 * Past this much wasm memory a layout says its worker is `spent`, and the
 * page ends it (flight.js). The heaviest sheets pass it every time, which
 * costs only the loading of another worker.
 */
const SPENT_BYTES = 64 * 2 ** 20;

/**
 * Tidy's or Inline's answer: `{ ok: true, text, tidied }`, or `apply`'s
 * refusal. The map stays behind, since a redrawn sheet's finds nothing
 * (studio.js, `REDRAWN`).
 */
function layout(src, edit) {
  const sheet = new Doc(src);
  const result = apply(sheet, edit);
  sheet.free();
  if (!result.ok) return result;
  const answer = { ok: true, text: result.doc.text, tidied: result.tidied };
  result.map?.free();
  result.doc.free();
  return answer;
}

/** The fixes offered for the sheet's diagnostics (`Doc.repairs`). */
function repairs(src) {
  const sheet = new Doc(src);
  const list = sheet.repairs();
  sheet.free();
  return list;
}

onmessage = async ({ data: { kind, src, edit, rev } }) => {
  // A panic traps the module, and a module that didn't load can't run
  // anything; the page retires this worker on `failed`.
  try {
    const { memory } = await ready;
    const started = performance.now();
    // A layout's answer is held apart, since a refusal has a `kind` of its own.
    const result = kind === "layout" ? { answer: layout(src, edit), spent: memory.buffer.byteLength > SPENT_BYTES }
      : kind === "repairs" ? { repairs: repairs(src) }
      : kind === "trace" ? trace(src)
      : run(src);
    postMessage({ ...result, kind, rev, ms: performance.now() - started });
  } catch (e) {
    postMessage({ failed: String(e), kind, rev });
  }
};
