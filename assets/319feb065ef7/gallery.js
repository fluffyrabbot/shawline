// The gallery (PLAN P12): a dialog holding a card for each sheet in
// gallery.json, in its order. The drawings are made each time it opens, so
// they follow the theme and the Readings switch as they are then. A card is
// a button: Tab reaches it, and Enter, Space or a click opens its sheet as
// the picker would.

export class Gallery {
  /**
   * - `dialog` is the `<dialog>`, `list` its `<ul>` of cards and `status`
   *   where it says what is loading or what failed.
   * - `entries()` resolves to gallery.json's `{ sheet, line }` entries.
   * - `text(sheet)` resolves to a sheet's original text.
   * - `draw(text)` is that text's drawing as SVG markup, or undefined.
   * - `label(sheet)` names a sheet as the picker does.
   * - `open(sheet)` opens it as the picker would.
   */
  constructor({ dialog, list, status, entries, text, draw, label, open }) {
    Object.assign(this, { dialog, list, status, entries, text, draw, label, open });
    /** Counts openings, so a slow load never fills a later one. */
    this.openings = 0;
    // A click on the backdrop lands on the dialog itself, not its content.
    dialog.addEventListener("click", (e) => e.target === dialog && dialog.close());
  }

  async show() {
    const opening = ++this.openings;
    this.list.replaceChildren();
    this.status.textContent = "Loading…";
    this.dialog.showModal();
    let entries;
    let texts;
    try {
      entries = await this.entries();
      texts = await Promise.all(entries.map(({ sheet }) => this.text(sheet).catch(() => undefined)));
    } catch (e) {
      if (opening === this.openings) this.status.textContent = "The gallery didn’t load. Close it and try again.";
      console.error(e);
      return;
    }
    if (opening !== this.openings || !this.dialog.open) return;
    this.list.replaceChildren(...entries.map((entry, i) => this.card(entry, texts[i])));
    this.status.textContent = "";
    this.list.querySelector("button:not(:disabled)")?.focus();
  }

  card({ sheet, line }, text) {
    const item = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.className = "card";
    const drawing = document.createElement("span");
    drawing.className = "card-drawing";
    drawing.setAttribute("aria-hidden", "true");
    const svg = text === undefined ? undefined : this.draw(text);
    if (svg) drawing.innerHTML = svg;
    else drawing.textContent = text === undefined ? "This sheet didn’t load." : "This sheet can’t be drawn.";
    const name = document.createElement("span");
    name.className = "card-label";
    name.textContent = this.label(sheet);
    const said = document.createElement("span");
    said.className = "card-line";
    said.textContent = line;
    button.append(drawing, name, said);
    button.disabled = text === undefined;
    button.addEventListener("click", () => {
      this.dialog.close();
      this.open(sheet);
    });
    item.append(button);
    return item;
  }
}
