// Links (SPEC §17, PLAN P12): Share copies one, and an address holding one
// opens its text as a sheet of yours. The codec is the wasm package's
// (`encode`, `decode`); this module names the sheet a link opens as and
// keeps it, so the same link opened twice gives one sheet.

/** Hex digits of the text's SHA-256 that name a link's sheet. */
const HASH_DIGITS = 16;

/**
 * The slot a link holding `text` opens as: `yours-` and the first 16 hex
 * digits of the SHA-256 of its UTF-8 bytes. The same text always names the
 * same sheet, and "new", in a New sheet's id, isn't hex.
 */
export async function linkSlot(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  const hex = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
  return `yours-${hex.slice(0, HASH_DIGITS)}`;
}

/** The whole link to `fragment` from the page at `place` (a `Location`). */
export const linkTo = (place, fragment) => `${place.origin}${place.pathname}#${fragment}`;

/** What Share says once the link is on the clipboard. */
export const copiedNote = (link) => `Copied the link: ${link.length.toLocaleString("en-US")} characters.`;

/** What Share says when the sheet is longer than a link may carry. */
export const tooLongToShare = (limit) =>
  `This sheet is over ${limit / (1 << 20)} MiB, the most a link may carry. Share the sheet’s text as a file instead.`;

/** What opening a link says when storage refuses its sheet. */
export const STORAGE_REFUSED =
  "Couldn’t open the link: browser storage is full or off, so its sheet can’t be kept. Remove a sheet of yours, or allow storage, and open the link again.";

/** What opening a link says where the page can't hash (`crypto.subtle` is for secure pages only). */
export const NO_HASH =
  "Couldn’t open the link: this page isn’t on a secure address, so the browser won’t hash the sheet’s text to name it. Open the link from an https:// or localhost address.";

/** What opening a link says once its sheet is open. */
export const openedNote = (added) =>
  added ? "Opened the link as a sheet of yours, listed under Yours." : "This link’s sheet is already under Yours, and it opened as you left it.";

/**
 * Reads `fragment` (an address without its `#`) as a link and keeps its
 * text as a sheet of yours in `store`. `decode` is the wasm export.
 *
 * - `null`: it isn't a link, so it is a slot's name (`03-double`).
 * - `{ slot, added }`: the sheet to open. `added` is false when the link
 *   had been opened before; then the sheet keeps its edits.
 * - `{ refused, kind }`: nothing was kept or changed. `refused` is what
 *   to tell the reader, and `kind` the `LinkError` variant's name,
 *   `"storage"` when storage refused the text, or `"hash"` when the page
 *   can't hash it.
 */
export async function admitLink(store, fragment, decode) {
  const read = decode(fragment);
  if (!read.ok) return read.kind === "not-a-link" ? null : { refused: read.message, kind: read.kind };
  if (!globalThis.crypto?.subtle) return { refused: NO_HASH, kind: "hash" };
  const slot = await linkSlot(read.text);
  const kept = store.addSheet(slot, read.text);
  if (kept === null) return { refused: STORAGE_REFUSED, kind: "storage" };
  return { slot, added: kept === "added" };
}
