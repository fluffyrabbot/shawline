//! Draws posters of corpus programs for the user to look at.
//!
//! `cargo run -p shawline-render --example posters -- <out-dir> [a4|a3|letter] [<name>…]`
//!
//! Writes `<name>.poster.svg` (light) and `<name>.poster.dark.svg` with
//! readings, and a PNG of each at 150 dpi. The names default to `01-hello`
//! and `11-even-odd`.

use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};
use shawline_grid::Grid;
use shawline_render::{Paper, Poster, Theme, cell_mm, glosses, poster};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("usage: posters <out-dir> [a4|a3|letter] [<name>…]")?);
    let mut rest: Vec<String> = args.collect();
    let paper = match rest.first().map(String::as_str) {
        Some("a4") => Paper::A4,
        Some("a3") => Paper::A3,
        Some("letter") => Paper::Letter,
        _ => {
            rest.insert(0, String::new());
            Paper::A4
        }
    };
    rest.remove(0);
    if rest.is_empty() {
        rest = vec!["01-hello".into(), "11-even-odd".into()];
    }
    std::fs::create_dir_all(&out)?;

    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    for name in rest {
        let grid = Grid::parse(&std::fs::read_to_string(corpus.join(format!("{name}.shaw")))?)
            .map_err(|_| format!("{name} has grid errors"))?;
        let diagram = shawline_shape::recognize(&grid);
        let (sheet, _) = shawline_syntax::parse(&grid, &diagram);
        let layout = glosses(&grid, &diagram, &sheet);
        // As `Doc::definition_names` gives them.
        let names: Vec<String> = sheet.definitions.iter().map(|d| d.name.text.clone()).collect();
        for (theme, suffix) in [(Theme::LIGHT, ""), (Theme::DARK, ".dark")] {
            let options = Poster { theme, paper, names: names.clone() };
            let svg = poster(&grid, &diagram, Some(&layout), &options);
            let file = out.join(format!("{name}.poster{suffix}.svg"));
            std::fs::write(&file, &svg)?;
            rasterize(&svg, &file.with_extension("png"))?;
        }
        let options = Poster { theme: Theme::LIGHT, paper, names };
        println!("{name}: {:.3} mm per cell", cell_mm(&grid, true, &options));
    }
    Ok(())
}

/// Rasterizes at 150 dpi: usvg reads millimetres at 96 px per inch.
fn rasterize(svg: &str, to: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let zoom = 150.0 / 96.0;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())?;
    let size = tree.size().to_int_size().scale_by(zoom).ok_or("bad zoom")?;
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("empty page")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(zoom, zoom), &mut pixmap.as_mut());
    pixmap.save_png(to)?;
    Ok(())
}
