// The Poster dialog (PLAN P12): the open sheet drawn on a paper page,
// previewed, saved as SVG or printed. The page is the wasm package's
// (`Doc.poster`), an SVG sized in millimetres, so Print hands the browser
// that page alone at its size and the print dialog makes any PDF.

/** The papers a poster is on, as `Doc.poster` names them and as the dialog labels them. */
export const PAPERS = [["a4", "A4"], ["a3", "A3"], ["letter", "Letter"]];

const paperName = (paper) => PAPERS.find(([id]) => id === paper)?.[1] ?? paper;

/** What the dialog says for a sheet with grid errors, which has no poster. */
export const NO_POSTER =
  "This sheet has grid errors, so it can’t be drawn as a poster. Fix the grid first: Diagnostics lists the errors.";

/** The file Download SVG saves the slot's poster as. */
export const posterFileName = (slot) => `${slot}.poster.svg`;

/**
 * The page's `{ width, height }` in millimetres, from the poster's own
 * `<svg>` tag, which sets them in mm.
 */
export function pageSize(svg) {
  const tag = svg.slice(0, svg.indexOf(">"));
  const mm = (name) => {
    const found = tag.match(new RegExp(`\\s${name}="([0-9.]+)mm"`));
    if (!found) throw new Error(`the poster's <svg> has no ${name} in mm`);
    return Number(found[1]);
  };
  return { width: mm("width"), height: mm("height") };
}

/**
 * The document Print prints: the poster alone, on a page of its own size
 * with no margin, so the browser's dialog prints it (or saves a PDF) as
 * the paper it was drawn for.
 */
export function printPage(svg) {
  const { width, height } = pageSize(svg);
  return `<!doctype html><style>@page { size: ${width}mm ${height}mm; margin: 0 } ` +
    `body { margin: 0; print-color-adjust: exact } svg { display: block }</style>${svg}`;
}

/** One decimal, rounded down, so a cell just under the line never reads as on it. */
const millimetres = (mm) => (Math.floor(mm * 10) / 10).toFixed(1);

/**
 * What the dialog says when a cell is `cell` mm wide on `paper`: nothing
 * at or above `legible` mm, and otherwise that the letters will be hard to
 * read, suggesting A3 at its `a3` mm unless A3 is already chosen.
 */
export function smallLettersNote(cell, paper, legible, a3) {
  if (cell >= legible) return "";
  const said = `On ${paperName(paper)} the letters will be about ${millimetres(cell)} mm wide, under ${legible} mm, and hard to read.`;
  return paper === "a3"
    ? `${said} A3 is the largest paper Studio offers. It still prints.`
    : `${said} On A3 they are about ${millimetres(a3)} mm. It still prints.`;
}

export class PosterDialog {
  /**
   * - `dialog` is the `<dialog>`; `papers` its radio inputs, one per
   *   paper, valued as in `PAPERS`; `preview` where the page is shown;
   *   `status` where the dialog says what is wrong; `download` and
   *   `print` its two buttons.
   * - `make(paper)` draws the open sheet on `paper` in Studio's theme and
   *   Readings setting, as `{ svg, cell, a3 }`: the SVG, its cell width in
   *   mm, and the cell width on A3. `undefined` when the sheet has grid
   *   errors.
   * - `legible` is the cell width in mm below which letters are hard to
   *   read (`legible_cell_mm`).
   * - `slot()` names the open slot, for the file name.
   * - `chose(paper)` keeps the reader's paper for next time.
   */
  constructor({ dialog, papers, preview, status, download, print, make, legible, slot, chose }) {
    Object.assign(this, { dialog, papers, preview, status, download, print, make, legible, slot, chose });
    this.svg = null;
    for (const input of papers) {
      input.addEventListener("change", () => {
        this.chose(input.value);
        this.draw();
      });
    }
    download.addEventListener("click", () => this.save());
    print.addEventListener("click", () => this.printPoster());
    // A click on the backdrop lands on the dialog itself, not its content.
    dialog.addEventListener("click", (e) => e.target === dialog && dialog.close());
  }

  get paper() {
    return this.papers.find((input) => input.checked)?.value ?? PAPERS[0][0];
  }

  set paper(value) {
    for (const input of this.papers) input.checked = input.value === value;
  }

  show() {
    this.dialog.showModal();
    this.draw();
    (this.svg ? this.papers.find((input) => input.checked) : this.dialog.querySelector(".dialog-close"))?.focus();
  }

  draw() {
    const paper = this.paper;
    const made = this.make(paper);
    this.svg = made?.svg ?? null;
    for (const control of [...this.papers, this.download, this.print]) control.disabled = !made;
    if (!made) {
      this.preview.replaceChildren();
      this.preview.style.aspectRatio = "";
      this.status.textContent = NO_POSTER;
      return;
    }
    const { width, height } = pageSize(made.svg);
    this.preview.style.aspectRatio = `${width} / ${height}`;
    this.preview.innerHTML = made.svg;
    this.status.textContent = smallLettersNote(made.cell, paper, this.legible, made.a3);
  }

  save() {
    const url = URL.createObjectURL(new Blob([this.svg], { type: "image/svg+xml" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = posterFileName(this.slot());
    link.click();
    // Revoked later, not at once: some browsers start the download after the click returns.
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  }

  /** Prints from a hidden frame holding the poster alone, so no window opens. */
  printPoster() {
    document.querySelector("iframe.print-frame")?.remove();
    const frame = document.createElement("iframe");
    frame.className = "print-frame";
    frame.tabIndex = -1;
    frame.setAttribute("aria-hidden", "true");
    frame.addEventListener("load", () => {
      const page = frame.contentWindow;
      page.addEventListener("afterprint", () => frame.remove(), { once: true });
      page.focus();
      page.print();
    }, { once: true });
    frame.srcdoc = printPage(this.svg);
    document.body.append(frame);
  }
}
