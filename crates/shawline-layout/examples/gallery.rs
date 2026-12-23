//! The layout gallery: every valid corpus and example sheet as drawn by
//! hand and as automatic layout draws it, side by side, plus sheets the
//! generator made, for a person to judge.
//!
//! `cargo run -p shawline-layout --example gallery -- <out-dir> [--png] [--generated N]`
//!
//! Writes `<name>.before.svg`, `<name>.after.svg` and `<name>.after.shaw`
//! for each sheet, `gen-<seed>.svg` and `.shaw` for the first N generated
//! sheets (default 12), and `index.html`, which shows each pair with its
//! scores. Sheets are drawn with their readings, as Studio and `shawline
//! render` show them; `--plain` leaves the readings out. `--png` also writes
//! a PNG of every SVG at 2× for reviewers.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};
use shawline_doc::Doc;
use shawline_grid::Grid;
use shawline_layout::generate::{self, Size};
use shawline_layout::score::{Score, score};
use shawline_render::{Theme, glosses, render, render_with};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("usage: gallery <out-dir> [--png] [--generated N]")?);
    let rest: Vec<String> = args.collect();
    let png = rest.iter().any(|a| a == "--png");
    let plain = rest.iter().any(|a| a == "--plain");
    let generated: u64 = rest
        .iter()
        .position(|a| a == "--generated")
        .and_then(|i| rest.get(i + 1))
        .map(|n| n.parse())
        .transpose()?
        .unwrap_or(12);
    std::fs::create_dir_all(&out)?;

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sheets: Vec<PathBuf> = Vec::new();
    for dir in ["corpus", "examples"] {
        for entry in std::fs::read_dir(root.join(dir))? {
            let path = entry?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.ends_with(".shaw") && !name.ends_with(".fmt.shaw") {
                sheets.push(path);
            }
        }
    }
    sheets.sort();

    let mut html = String::from(HEAD);
    let mut rows = String::new();
    let (mut laid, mut refused) = (0, 0);
    let (mut before_total, mut after_total) = (Score::default(), Score::default());
    for path in &sheets {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or("bad file name")?;
        let text = std::fs::read_to_string(path)?;
        let doc = Doc::new(text.as_str());
        if doc.has_errors() {
            continue;
        }
        let before = svg(&text, plain);
        write(&out, &format!("{stem}.before.svg"), &before, png)?;
        let b = score(&doc).unwrap_or_default();
        match shawline_layout::relayout(&doc) {
            Ok(after_text) => {
                laid += 1;
                // Totals compare only sheets both sides have.
                add(&mut before_total, &b);
                let after = svg(&after_text, plain);
                write(&out, &format!("{stem}.after.svg"), &after, png)?;
                std::fs::write(out.join(format!("{stem}.after.shaw")), &after_text)?;
                let a = score(&Doc::new(after_text.as_str())).unwrap_or_default();
                add(&mut after_total, &a);
                writeln!(
                    rows,
                    "<section><h2>{stem}</h2><div class=pair><figure><img src=\"{stem}.before.svg\"><figcaption>by hand · {}</figcaption></figure>\
                     <figure><img src=\"{stem}.after.svg\"><figcaption>automatic · {}</figcaption></figure></div></section>",
                    line(&b),
                    line(&a)
                )?;
            }
            Err(r) => {
                refused += 1;
                writeln!(
                    rows,
                    "<section><h2>{stem}</h2><div class=pair><figure><img src=\"{stem}.before.svg\"><figcaption>by hand · {}</figcaption></figure>\
                     <figure class=refused><figcaption>refused ({}): {}</figcaption></figure></div></section>",
                    line(&b),
                    r.kind.name(),
                    r.reason
                )?;
            }
        }
        println!("{stem}");
    }
    write!(
        html,
        "<p>{laid} sheets laid out, {refused} refused. Totals by hand: {}. Automatic: {}.</p>\n{rows}",
        total(&before_total),
        total(&after_total)
    )?;

    html.push_str("<h1>Generated sheets</h1>\n");
    for seed in 0..generated {
        let size = if seed % 3 == 2 { Size::LARGE } else { Size::SMALL };
        let sheet = generate::sheet(seed, size);
        match shawline_layout::draw(&sheet, &[]) {
            Ok(text) => {
                let name = format!("gen-{seed}");
                write(&out, &format!("{name}.svg"), &svg(&text, plain), png)?;
                std::fs::write(out.join(format!("{name}.shaw")), &text)?;
                let s = score(&Doc::new(text.as_str())).unwrap_or_default();
                writeln!(
                    html,
                    "<section><h2>{name}</h2><figure><img src=\"{name}.svg\"><figcaption>{}</figcaption></figure></section>",
                    line(&s)
                )?;
            }
            Err(r) => writeln!(html, "<section><h2>gen-{seed}</h2><p>refused ({}): {}</p></section>", r.kind.name(), r.reason)?,
        }
    }
    html.push_str("</body></html>\n");
    std::fs::write(out.join("index.html"), html)?;
    println!("wrote {}", out.join("index.html").display());
    Ok(())
}

fn svg(text: &str, plain: bool) -> String {
    let doc = Doc::new(text);
    match doc.analysis() {
        Ok((grid, diagram, sheet)) if !plain => {
            render_with(grid, diagram, Theme::LIGHT, Some(&glosses(grid, diagram, sheet)))
        }
        _ => match Grid::parse(text) {
            Ok(grid) => render(&grid, Theme::LIGHT),
            Err(_) => String::from("<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
        },
    }
}

fn add(total: &mut Score, s: &Score) {
    total.area += s.area;
    total.bends += s.bends;
    total.crossings += s.crossings;
    total.lints += s.lints;
    total.wire_cells += s.wire_cells;
    total.worst_bends = total.worst_bends.max(s.worst_bends);
}

fn line(s: &Score) -> String {
    format!(
        "{}×{} cells, {}",
        s.cols,
        s.rows,
        total(s)
    )
}

/// A score without its size, which doesn't add up across sheets.
fn total(s: &Score) -> String {
    format!(
        "area {}, {} wire cells, {} bends (worst path {}), {} crossings, {} lints",
        s.area, s.wire_cells, s.bends, s.worst_bends, s.crossings, s.lints
    )
}

fn write(out: &Path, name: &str, svg: &str, png: bool) -> Result<(), Box<dyn std::error::Error>> {
    let file = out.join(name);
    std::fs::write(&file, svg)?;
    if png {
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default())?;
        let size = tree.size().to_int_size().scale_by(2.0).ok_or("bad zoom")?;
        let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("empty drawing")?;
        resvg::render(&tree, tiny_skia::Transform::from_scale(2.0, 2.0), &mut pixmap.as_mut());
        pixmap.save_png(file.with_extension("png"))?;
    }
    Ok(())
}

const HEAD: &str = "<!doctype html><html><head><meta charset=utf-8><title>Shawline layout gallery</title>\
<style>body{font-family:system-ui;margin:2rem;background:#fafaf7;color:#222}section{margin:2rem 0}\
.pair{display:flex;gap:2rem;align-items:flex-start;flex-wrap:wrap}figure{margin:0}img{max-width:46vw;border:1px solid #ddd;background:#fff}\
figcaption{font-size:.85rem;color:#555;margin-top:.3rem}.refused figcaption{color:#a33}</style></head><body>\
<h1>Shawline: drawn by hand, and by automatic layout</h1>\
<p>Left: the sheet as its author drew it. Right: <code>shawline fmt --relayout</code>. The program is the same; only the drawing differs.</p>\n";
