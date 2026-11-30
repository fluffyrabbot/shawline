// What the playground keeps in localStorage, under `shawline.`. Every
// example has a draft of its own, and so does the tour, so opening an
// example or starting the tour never overwrites edits made to another. A
// draft equal to its original is dropped, so having one means "edited".
// Your sheets are slots too, with no original (below).
//
// Storage can be full, disabled or missing: every call degrades to doing
// nothing rather than throwing, so typing never breaks.

/** The tour's slot: a draft of its example kept apart from the example's own. */
export const TOUR_SLOT = "tour";

// Your sheets (SPEC §16) are slots with no original: a sheet's text is its
// draft, always kept, and `yours` lists them in the order they were made.
// Every id starts `yours-`. A New sheet is `yours-new-<n>`, with `n` counted
// up in storage and never reused, so a removed sheet's id never names
// another. A sheet opened from a link is `yours-<hex digits of a hash of
// its text>` (links.js); "new" isn't hex, so the two can't collide.

const YOURS = "yours-";

/** Whether `slot` is one of your sheets rather than an example or the tour. */
export const isYours = (slot) => typeof slot === "string" && slot.startsWith(YOURS);

/**
 * A sheet of yours as the picker and the gallery name it: its first
 * definition's name with its namer dot and reading (`·𐑛𐑳𐑚𐑩𐑤 dubəl`),
 * or "Untitled sheet". `names` is `Doc.definition_names()` and `reading`
 * the wasm export.
 */
export function sheetLabel(names, reading) {
  if (names.length === 0) return "Untitled sheet";
  const word = `·${names[0]}`;
  return `${word} ${reading(word)}`;
}

export class Store {
  /** `storage` is a `Storage` (or anything with its three methods), or null. */
  constructor(storage) {
    this.storage = storage;
  }

  get(key) {
    try {
      return this.storage?.getItem(`shawline.${key}`) ?? null;
    } catch {
      return null;
    }
  }

  /** Writes a key; false when storage refused it. */
  set(key, value) {
    try {
      this.storage.setItem(`shawline.${key}`, String(value));
      return true;
    } catch {
      return false;
    }
  }

  remove(key) {
    try {
      this.storage.removeItem(`shawline.${key}`);
      return true;
    } catch {
      return false;
    }
  }

  /** The saved text of an example, the tour or a sheet of yours, or null when it has none. */
  draft(slot) {
    return this.get(`draft.${slot}`);
  }

  /**
   * Saves `text` as the slot's draft, or drops the draft when `text` is
   * the original. Without an original (it didn't load, or the slot is a
   * sheet of yours) the text is kept.
   * False when storage refused.
   */
  saveDraft(slot, text, original) {
    return text === original ? this.remove(`draft.${slot}`) : this.set(`draft.${slot}`, text);
  }

  /** Your sheets' slots, oldest first. */
  yours() {
    try {
      const list = JSON.parse(this.get("yours") ?? "[]");
      return Array.isArray(list) ? list.filter(isYours) : [];
    } catch {
      return [];
    }
  }

  /**
   * Makes an empty sheet of yours and returns its slot, or null when
   * storage refused, in which case nothing was kept.
   */
  newSheet() {
    const list = this.yours();
    let n = Math.max(1, Number.parseInt(this.get("yours.next") ?? "1", 10) || 1);
    // A counter that was lost or fell behind the list never hands out a listed id.
    while (list.includes(`${YOURS}new-${n}`)) n++;
    const slot = `${YOURS}new-${n}`;
    if (!this.set("yours.next", n + 1) || !this.set(`draft.${slot}`, "")) return null;
    if (this.set("yours", JSON.stringify([...list, slot]))) return slot;
    this.remove(`draft.${slot}`);
    return null;
  }

  /**
   * Lists `slot`, a sheet of yours, holding `text`, as opening a link
   * does. A sheet already listed keeps its own text, edits included:
   * "existing". Otherwise "added", or null when storage refused, in which
   * case nothing was kept.
   */
  addSheet(slot, text) {
    if (!isYours(slot)) throw new Error(`${slot} isn't a sheet of yours`);
    const list = this.yours();
    const listed = list.includes(slot);
    if (listed && this.draft(slot) !== null) return "existing";
    if (!this.set(`draft.${slot}`, text)) return null;
    if (listed || this.set("yours", JSON.stringify([...list, slot]))) return "added";
    this.remove(`draft.${slot}`);
    return null;
  }

  /**
   * Removes a sheet of yours: its text, anything set aside for it and its
   * place in the list. Examples and the tour are never touched. False when
   * storage refused, and then the sheet is still listed.
   */
  removeSheet(slot) {
    if (!isYours(slot)) return false;
    if (!this.set("yours", JSON.stringify(this.yours().filter((s) => s !== slot)))) return false;
    this.remove(`draft.${slot}`);
    this.remove(`stopped.${slot}`);
    return true;
  }

  /**
   * Records that `slot`'s text is being drawn, until `unmarkDrawing`. A
   * mark still there when the page loads means the last page stopped while
   * drawing it (a freeze or a crash), so its draft could stop this one too.
   */
  markDrawing(slot) {
    return this.set("drawing", slot);
  }

  unmarkDrawing() {
    this.remove("drawing");
  }

  /**
   * Clears a mark left by the last page and moves that slot's draft aside,
   * so opening the slot gives its original. Returns the slot, or null when
   * nothing was set aside.
   */
  setAsideStopped() {
    const slot = this.get("drawing");
    this.unmarkDrawing();
    const draft = slot === null ? null : this.draft(slot);
    if (draft === null || !this.set(`stopped.${slot}`, draft)) return null;
    this.remove(`draft.${slot}`);
    return slot;
  }

  /** The draft set aside for `slot`, or null when there is none. */
  stopped(slot) {
    return this.get(`stopped.${slot}`);
  }

  /** Makes a set-aside draft the slot's draft again; false when it can't. */
  restoreStopped(slot) {
    const text = this.stopped(slot);
    if (text === null || !this.set(`draft.${slot}`, text)) return false;
    this.remove(`stopped.${slot}`);
    return true;
  }

  /**
   * Moves the one sheet saved before drafts existed (`source`, with the
   * example it came from) into that example's draft. An existing draft
   * wins, and the old key stays until the move has succeeded.
   */
  migrate(names) {
    const source = this.get("source");
    const example = this.get("example");
    if (source === null || !names.includes(example)) return;
    if (this.draft(example) === null && !this.set(`draft.${example}`, source)) return;
    this.remove("source");
  }
}
