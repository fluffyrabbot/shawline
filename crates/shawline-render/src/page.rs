//! A poster's page: where the title band, the drawing and the colophon go,
//! and the SVG that draws them (PLAN P12).
//!
//! Each part is laid out in its own glyph units and placed on the page, in
//! millimetres, by one `translate … scale` on its group. The title is drawn
//! a cell at a time like the grid, and its readings and the colophon with
//! the gloss skeletons, so the page has the drawing's pen throughout.

use std::fmt::Write;

use kurbo::{Affine, BezPath};
use shawline_glyph::{
    CELL_HEIGHT, CELL_WIDTH, GLOSS_HEIGHT, GLOSS_WIDTH, STROKE_WEIGHT, Skeleton, gloss_skeleton, skeleton,
};
use shawline_grid::Grid;
use shawline_shape::Diagram;

use crate::cells::{Fill, Ink, Stroke};
use crate::{GlossLayout, LEGIBLE_CELL_MM, MARGIN_MM, MAX_CELL_MM, Poster, draw, drawing, escape, row_pitch, source};

/// The harness definition, left out of the title when another name is there.
const MAIN: &str = "𐑥𐑱𐑯";
/// The widest a title cell is drawn: the drawing's own cap, so the title
/// never reads smaller than the sheet's words. It shrinks below this only to
/// fit the page.
const TITLE_CELL_MM: f64 = MAX_CELL_MM;
/// Space between two names on one title line, in glyph units: two cells.
const NAME_GAP: f64 = 2.0 * CELL_WIDTH;
/// Space between two title lines, in glyph units.
const LINE_GAP: f64 = CELL_HEIGHT / 4.0;
/// A title line: a row of names, and the gloss-high strip of readings under it.
const LINE_HEIGHT: f64 = CELL_HEIGHT + GLOSS_HEIGHT;
/// The tallest the title band may be, as a share of the page inside the
/// margins, so a sheet of many definitions still leaves room to draw it.
const BAND_SHARE: f64 = 0.25;
/// Clear space between the title band and the drawing.
const BAND_GAP_MM: f64 = 8.0;
/// The colophon's words before the language's name, a space included.
const COLOPHON: &str = "drawn in ";
/// The language's name, drawn as the title draws a definition's.
const SHAWLINE: &str = "𐑖𐑷𐑤𐑲𐑯";
/// The cell width of the name in the colophon: the legibility floor, so its
/// reading, half as large, can still be read. "drawn in" is drawn at twice
/// the gloss size, where its x-height and baseline are the name's.
const COLOPHON_CELL_MM: f64 = LEGIBLE_CELL_MM;
/// Clear space between the drawing and the colophon.
const COLOPHON_GAP_MM: f64 = 6.0;
/// Ink reaches half the pen's width beyond a stroke's centreline, so a
/// drawing's ink overhangs its cells by this much on every side, in glyph
/// units: a wire running out of the grid's edge ends in a round cap.
const OVERHANG: f64 = STROKE_WEIGHT / 2.0;

/// Where everything goes on one page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    /// Width and height in millimetres, as the page is turned.
    pub size: (f64, f64),
    pub band: Option<Band>,
    /// The drawing's top-left cell corner, in millimetres.
    pub origin: (f64, f64),
    /// Millimetres per cell width.
    pub cell: f64,
    /// The colophon's top-left corner, in millimetres.
    pub colophon: (f64, f64),
}

/// The title band, laid out in title glyph units from its top-left corner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Band {
    /// Millimetres per glyph unit.
    pub scale: f64,
    /// The band's top-left corner, in millimetres.
    pub origin: (f64, f64),
    /// Its height in millimetres.
    pub height: f64,
    pub names: Vec<Title>,
}

/// One name in the title band.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Title {
    /// The name with its namer dot.
    pub name: String,
    /// Its reading, or `None` if a character of it has no gloss skeleton.
    pub reading: Option<String>,
    /// The left edge and top of its block, in glyph units.
    pub at: (f64, f64),
    /// The block's width: the name's or the reading's, whichever is wider.
    pub width: f64,
}

impl Title {
    fn new(name: &str) -> Self {
        let reading = shawline_word::reading(name);
        let drawable = !reading.is_empty() && reading.chars().all(|c| gloss_skeleton(c).is_some());
        let name = format!("·{name}");
        let reading = drawable.then_some(reading);
        let width = (name.chars().count() as f64 * CELL_WIDTH).max(reading.as_deref().map_or(0.0, advance));
        Title { name, reading, at: (0.0, 0.0), width }
    }
}

/// The width of `text` in gloss characters, in glyph units.
fn advance(text: &str) -> f64 {
    text.chars().count() as f64 * GLOSS_WIDTH
}

/// The page `poster` is drawn on, for a grid `cols` by `rows` whose rows are
/// `pitch` glyph units apart: portrait, unless landscape gives a larger cell.
pub(crate) fn page(cols: usize, rows: usize, pitch: f64, poster: &Poster) -> Page {
    let (short, long) = poster.paper.size_mm();
    let portrait = turned((short, long), cols, rows, pitch, &poster.names);
    let landscape = turned((long, short), cols, rows, pitch, &poster.names);
    if landscape.cell > portrait.cell { landscape } else { portrait }
}

/// The page laid out at one size and orientation.
fn turned(size: (f64, f64), cols: usize, rows: usize, pitch: f64, names: &[String]) -> Page {
    let (width, height) = size;
    let inner = (width - 2.0 * MARGIN_MM, height - 2.0 * MARGIN_MM);
    let band = band(names, inner.0, inner.1 * BAND_SHARE);
    let top = band.as_ref().map_or(MARGIN_MM, |b| MARGIN_MM + b.height + BAND_GAP_MM);
    let colophon_scale = COLOPHON_CELL_MM / CELL_WIDTH;
    let colophon_height = LINE_HEIGHT * colophon_scale;
    let bottom = height - MARGIN_MM - colophon_height - COLOPHON_GAP_MM;

    // The drawing's ink, in glyph units, fitted into what is left.
    let ink = (cols as f64 * CELL_WIDTH + 2.0 * OVERHANG, rows as f64 * pitch + 2.0 * OVERHANG);
    let room = (inner.0, bottom - top);
    let scale = (MAX_CELL_MM / CELL_WIDTH).min(room.0 / ink.0).min(room.1 / ink.1);
    let origin = (
        MARGIN_MM + (room.0 - ink.0 * scale) / 2.0 + OVERHANG * scale,
        top + (room.1 - ink.1 * scale) / 2.0 + OVERHANG * scale,
    );
    let colophon_width = colophon().1 * colophon_scale;
    let colophon = ((width - colophon_width) / 2.0, height - MARGIN_MM - colophon_height);
    Page { size, band, origin, cell: scale * CELL_WIDTH, colophon }
}

/// The title band for `names` across `width` millimetres, no taller than
/// `limit`, or `None` when there is nothing to title.
fn band(names: &[String], width: f64, limit: f64) -> Option<Band> {
    let mut titles: Vec<Title> = names.iter().filter(|n| *n != MAIN).map(|n| Title::new(n)).collect();
    if titles.is_empty() {
        titles = names.iter().map(|n| Title::new(n)).collect();
    }
    let widest = titles.iter().map(|t| t.width).reduce(f64::max)?;
    let mut scale = (TITLE_CELL_MM / CELL_WIDTH).min(width / widest);
    // Wrapping depends on the scale, so shrink a tenth at a time until the
    // band fits. The last step is a thousandth of the first.
    for _ in 0..64 {
        let height = wrap(&mut titles, width / scale) * scale;
        if height <= limit {
            break;
        }
        scale *= 0.9;
    }
    let height = wrap(&mut titles, width / scale) * scale;
    Some(Band { scale, origin: (MARGIN_MM, MARGIN_MM), height, names: titles })
}

/// Places `titles` in lines no wider than `width` glyph units, each line
/// centred, and returns the height they take.
fn wrap(titles: &mut [Title], width: f64) -> f64 {
    let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (i, t) in titles.iter().enumerate() {
        if i > start && used + NAME_GAP + t.width > width {
            lines.push(start..i);
            start = i;
            used = 0.0;
        }
        let gap = if i > start { NAME_GAP } else { 0.0 };
        used += gap + t.width;
    }
    lines.push(start..titles.len());
    for (n, line) in lines.iter().enumerate() {
        let line = &mut titles[line.clone()];
        let length = line.iter().map(|t| t.width).sum::<f64>() + NAME_GAP * (line.len() - 1) as f64;
        let mut x = (width - length) / 2.0;
        for t in line {
            t.at = (x, n as f64 * (LINE_HEIGHT + LINE_GAP));
            x += t.width + NAME_GAP;
        }
    }
    lines.len() as f64 * LINE_HEIGHT + (lines.len() - 1) as f64 * LINE_GAP
}

/// The poster's SVG.
pub(crate) fn svg(grid: &Grid, diagram: &Diagram, glosses: Option<&GlossLayout>, poster: &Poster) -> String {
    let page = page(grid.width(), grid.height(), row_pitch(glosses.is_some()), poster);
    let theme = poster.theme;
    let (width, height) = page.size;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" role="img">"#,
        w = decimal(width),
        h = decimal(height),
    );
    out.push('\n');
    let _ = writeln!(out, "<desc>{}</desc>", escape(&source(grid)));
    let _ = writeln!(
        out,
        r#"<rect x="0" y="0" width="{}" height="{}" fill="{}"/>"#,
        decimal(width),
        decimal(height),
        theme.background
    );
    if let Some(band) = &page.band {
        let (strokes, fills) = title(&band.names, Ink::Text);
        draw(&mut out, &group("poster-title", band.origin, band.scale), &strokes, &fills, theme);
    }
    let (strokes, fills) = drawing(grid, diagram, glosses);
    draw(&mut out, &group("poster-drawing", page.origin, page.cell / CELL_WIDTH), &strokes, &fills, theme);
    let (name, _) = colophon();
    let (mut strokes, mut fills) = gloss_line(COLOPHON, (0.0, 0.0), 2.0);
    let (s, f) = title(std::slice::from_ref(&name), Ink::Comment);
    strokes.extend(s);
    fills.extend(f);
    let scale = COLOPHON_CELL_MM / CELL_WIDTH;
    draw(&mut out, &group("poster-colophon", page.colophon, scale), &strokes, &fills, theme);
    out.push_str("</svg>\n");
    out
}

/// A group's `id` and its placement on the page.
fn group(id: &str, (x, y): (f64, f64), scale: f64) -> String {
    format!(
        r#" id="{id}" transform="translate({} {}) scale({})""#,
        decimal(x),
        decimal(y),
        // Fine enough that the widest drawing lands within a micrometre.
        (scale * 1e9).round() / 1e9
    )
}

/// The colophon in its own glyph units, a name cell wide each: the name
/// placed after "drawn in", and the width of the whole line.
fn colophon() -> (Title, f64) {
    let mut name = Title::new(SHAWLINE);
    name.at = (2.0 * advance(COLOPHON), 0.0);
    let width = name.at.0 + name.width;
    (name, width)
}

/// Names in `ink`, each reading centred beneath its name in the comment ink.
fn title(titles: &[Title], ink: Ink) -> (Vec<Stroke>, Vec<Fill>) {
    let (mut strokes, mut fills) = (Vec::new(), Vec::new());
    for t in titles {
        let (x, y) = t.at;
        let left = x + (t.width - t.name.chars().count() as f64 * CELL_WIDTH) / 2.0;
        for (i, ch) in t.name.chars().enumerate() {
            if let Some(s) = skeleton(ch) {
                let at = Affine::translate((left + i as f64 * CELL_WIDTH, y));
                place(&mut strokes, &mut fills, &s.transformed(at), ink);
            }
        }
        if let Some(reading) = &t.reading {
            let left = x + (t.width - advance(reading)) / 2.0;
            let (s, f) = gloss_line(reading, (left, y + CELL_HEIGHT), 1.0);
            strokes.extend(s);
            fills.extend(f);
        }
    }
    (strokes, fills)
}

/// `text` in gloss characters `size` times their own, from `at`, in the
/// comment ink. A character with no skeleton, a space say, leaves its
/// advance blank.
fn gloss_line(text: &str, (x, y): (f64, f64), size: f64) -> (Vec<Stroke>, Vec<Fill>) {
    let (mut strokes, mut fills) = (Vec::new(), Vec::new());
    for (i, ch) in text.chars().enumerate() {
        if let Some(s) = gloss_skeleton(ch) {
            let at = Affine::translate((x + i as f64 * GLOSS_WIDTH * size, y)) * Affine::scale(size);
            place(&mut strokes, &mut fills, &s.transformed(at), Ink::Comment);
        }
    }
    (strokes, fills)
}

/// A glyph's pieces in one ink. They join nothing, so every end is free.
fn place(strokes: &mut Vec<Stroke>, fills: &mut Vec<Fill>, s: &Skeleton, ink: Ink) {
    let stroke = |path: &BezPath| Stroke { path: path.clone(), ink, on_edge: [false; 2] };
    strokes.extend(s.strokes.iter().map(stroke));
    fills.extend(s.fills.iter().map(|path| Fill { path: path.clone(), ink }));
}

/// A length in millimetres, to a tenth of a micrometre.
fn decimal(v: f64) -> String {
    format!("{}", (v * 1e4).round() / 1e4 + 0.0)
}

#[cfg(test)]
mod tests {
    use resvg::usvg;

    use super::*;
    use crate::{Paper, Theme, cell_mm, glosses, poster};

    const HELLO: &str = include_str!("../../../corpus/01-hello.shaw");
    const EVEN_ODD: &str = include_str!("../../../corpus/11-even-odd.shaw");
    const EVEN_ODD_NAMES: &[&str] = &["𐑰𐑝𐑩𐑯", "𐑪𐑛", "𐑥𐑱𐑯"];
    const PAPERS: [Paper; 3] = [Paper::A4, Paper::A3, Paper::Letter];

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    fn options(paper: Paper, list: &[&str]) -> Poster {
        Poster { theme: Theme::LIGHT, paper, names: names(list) }
    }

    /// The poster of `src`, with readings or without.
    fn draw(src: &str, glossed: bool, options: &Poster) -> String {
        let grid = Grid::parse(src).expect("test source is in the repertoire");
        let diagram = shawline_shape::recognize(&grid);
        let (sheet, _) = shawline_syntax::parse(&grid, &diagram);
        let layout = glosses(&grid, &diagram, &sheet);
        poster(&grid, &diagram, glossed.then_some(&layout), options)
    }

    /// The page's width and height in millimetres, from its `<svg>` tag.
    fn size(svg: &str) -> (f64, f64) {
        let attribute = |name: &str| -> f64 {
            let rest = &svg[svg.find(&format!(r#" {name}=""#)).expect("present") + name.len() + 3..];
            rest[..rest.find("mm").expect("in mm")].parse().expect("a number")
        };
        (attribute("width"), attribute("height"))
    }

    /// A poster as resvg reads it, and its millimetres per pixel.
    fn tree(svg: &str) -> (usvg::Tree, f64) {
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("valid SVG");
        let per_px = size(svg).0 / tree.size().width() as f64;
        (tree, per_px)
    }

    /// The ink of one part of the page as (left, top, right, bottom) in
    /// millimetres, or `None` if the page doesn't have it.
    fn ink(tree: &usvg::Tree, per_px: f64, id: &str) -> Option<[f64; 4]> {
        let r = tree.node_by_id(id)?.abs_stroke_bounding_box();
        Some([r.left(), r.top(), r.right(), r.bottom()].map(|v| v as f64 * per_px))
    }

    #[test]
    fn the_page_is_the_paper_turned_to_give_the_larger_cell() {
        let wide = "─".repeat(120);
        let tall = "│\n".repeat(120);
        for paper in PAPERS {
            let (short, long) = paper.size_mm();
            let o = options(paper, &[]);
            let sheets = [("𐑐", (short, long)), (tall.as_str(), (short, long)), (wide.as_str(), (long, short))];
            for (src, page) in sheets {
                let svg = draw(src, false, &o);
                assert_eq!(size(&svg), page, "{paper:?}");
                let (w, h) = (decimal(page.0), decimal(page.1));
                assert!(svg.contains(&format!(r#"viewBox="0 0 {w} {h}""#)), "{paper:?}");
                let background = Theme::LIGHT.background;
                let fill = format!(r#"<rect x="0" y="0" width="{w}" height="{h}" fill="{background}"/>"#);
                assert!(svg.contains(&fill), "the background fills the page");
            }
            // Landscape gives the wide line the larger cell.
            let grid = Grid::parse(&wide).unwrap();
            let portrait = turned((short, long), grid.width(), grid.height(), CELL_HEIGHT, &[]);
            assert!(cell_mm(&grid, false, &o) > portrait.cell);
        }
        // `01-hello` plain is 23 columns by 7 rows: 7.8 mm cells upright on
        // A4, and the cap turned. With readings its rows are half as tall
        // again, and upright wins.
        let a4 = options(Paper::A4, &["𐑥𐑱𐑯"]);
        assert_eq!(size(&draw(HELLO, false, &a4)), (297.0, 210.0));
        assert_eq!(size(&draw(HELLO, true, &a4)), (210.0, 297.0));
        // At the cap both ways, the page stays upright.
        assert_eq!(size(&draw(HELLO, false, &options(Paper::A3, &[]))), (297.0, 420.0));
    }

    #[test]
    fn a_small_sheet_is_drawn_no_larger_than_the_cap() {
        for paper in PAPERS {
            for glossed in [false, true] {
                let grid = Grid::parse("𐑐 ─▶ 𐑑").unwrap();
                assert_eq!(cell_mm(&grid, glossed, &options(paper, &["𐑥𐑱𐑯"])), MAX_CELL_MM);
            }
        }
        let grid = Grid::parse(HELLO).unwrap();
        assert_eq!(cell_mm(&grid, false, &options(Paper::A4, &["𐑥𐑱𐑯"])), MAX_CELL_MM);
        let grid = Grid::parse(EVEN_ODD).unwrap();
        assert!(cell_mm(&grid, true, &options(Paper::A4, EVEN_ODD_NAMES)) < MAX_CELL_MM);
    }

    #[test]
    fn title_drawing_and_colophon_keep_apart_inside_the_margins() {
        for (src, list) in [(HELLO, &["𐑥𐑱𐑯"][..]), (EVEN_ODD, EVEN_ODD_NAMES)] {
            for paper in PAPERS {
                for glossed in [false, true] {
                    let svg = draw(src, glossed, &options(paper, list));
                    let (width, height) = size(&svg);
                    let (tree, per_px) = tree(&svg);
                    let parts: Vec<[f64; 4]> = ["poster-title", "poster-drawing", "poster-colophon"]
                        .iter()
                        .map(|id| ink(&tree, per_px, id).unwrap_or_else(|| panic!("{id} missing")))
                        .collect();
                    for &[left, top, right, bottom] in &parts {
                        let inside = left >= MARGIN_MM
                            && top >= MARGIN_MM
                            && right <= width - MARGIN_MM
                            && bottom <= height - MARGIN_MM;
                        assert!(inside, "{paper:?} {glossed}: {parts:?} on {width} × {height}");
                    }
                    for pair in parts.windows(2) {
                        assert!(pair[0][3] < pair[1][1], "{paper:?} {glossed}: {parts:?} overlap");
                    }
                }
            }
        }
    }

    #[test]
    fn a_sheet_without_names_has_no_band() {
        let svg = draw(EVEN_ODD, true, &options(Paper::A4, &[]));
        assert!(!svg.contains("poster-title"));
        let (tree, per_px) = tree(&svg);
        let drawing = ink(&tree, per_px, "poster-drawing").unwrap();
        // The first row's ink stops short of its cell's top.
        assert!(drawing[1] < MARGIN_MM + 2.0, "the drawing starts at the top margin: {drawing:?}");
        let grid = Grid::parse(EVEN_ODD).unwrap();
        let titled = options(Paper::A4, &["𐑰𐑝𐑩𐑯"]);
        assert!(cell_mm(&grid, true, &options(Paper::A4, &[])) > cell_mm(&grid, true, &titled));
    }

    #[test]
    fn the_title_leaves_out_main_unless_it_is_alone() {
        let titled = |list: &[&str]| -> Vec<String> {
            let band = band(&names(list), 180.0, 60.0);
            band.map(|b| b.names.into_iter().map(|t| t.name).collect()).unwrap_or_default()
        };
        assert_eq!(titled(EVEN_ODD_NAMES), ["·𐑰𐑝𐑩𐑯", "·𐑪𐑛"]);
        assert_eq!(titled(&["𐑥𐑱𐑯", "𐑛𐑳𐑚𐑩𐑤"]), ["·𐑛𐑳𐑚𐑩𐑤"]);
        assert_eq!(titled(&["𐑥𐑱𐑯"]), ["·𐑥𐑱𐑯"]);
        assert!(titled(&[]).is_empty());

        let band = band(&names(&["𐑛𐑳𐑚𐑩𐑤"]), 180.0, 60.0).unwrap();
        assert_eq!(band.names[0].reading.as_deref(), Some("dubəl"));
        assert_eq!(band.scale, TITLE_CELL_MM / CELL_WIDTH);
    }

    #[test]
    fn many_names_wrap_and_shrink_to_their_share_of_the_page() {
        let letters = "𐑐𐑑𐑒𐑓𐑔𐑕";
        let list: Vec<String> =
            (0..40).map(|i| letters.chars().cycle().skip(i % 6).take(4 + i % 9).collect()).collect();
        let band = band(&list, 180.0, 60.0).unwrap();
        assert!(band.height <= 60.0, "{}", band.height);
        assert!(band.names.iter().any(|t| t.at.1 > 0.0), "more than one line");
        for t in &band.names {
            assert!(t.at.0 >= 0.0 && (t.at.0 + t.width) * band.scale <= 180.0 + 1e-9, "{t:?}");
        }
    }

    #[test]
    fn cell_mm_is_the_cell_the_poster_draws() {
        for (src, list) in [(HELLO, &["𐑥𐑱𐑯"][..]), (EVEN_ODD, EVEN_ODD_NAMES), (EVEN_ODD, &[][..])] {
            let grid = Grid::parse(src).unwrap();
            for paper in PAPERS {
                for glossed in [false, true] {
                    let o = options(paper, list);
                    let svg = draw(src, glossed, &o);
                    let (tree, per_px) = tree(&svg);
                    let drawing = tree.node_by_id("poster-drawing").expect("a drawing");
                    let drawn = drawing.abs_transform().sx as f64 * per_px * CELL_WIDTH;
                    let cell = cell_mm(&grid, glossed, &o);
                    assert!((drawn - cell).abs() < 1e-4, "{paper:?} {glossed}: drawn {drawn}, cell_mm {cell}");
                }
            }
        }
    }

    #[test]
    fn the_colophon_names_shawline_with_its_reading_in_the_comment_ink() {
        let (name, width) = colophon();
        assert_eq!(name.name, "·𐑖𐑷𐑤𐑲𐑯");
        assert_eq!(name.reading.as_deref(), Some("shawlien"));
        assert_eq!(width, 2.0 * advance(COLOPHON) + name.width);

        let svg = draw(HELLO, true, &options(Paper::A4, &["𐑥𐑱𐑯"]));
        let group = &svg[svg.find(r#"id="poster-colophon""#).unwrap()..];
        let group = &group[..group.find("</g>").unwrap()];
        let comment = Theme::LIGHT.comment.to_string();
        let inks: Vec<&str> = group.split(r#"stroke=""#).skip(1).map(|rest| &rest[..7]).collect();
        assert!(!inks.is_empty() && inks.iter().all(|&ink| ink == comment), "{inks:?}");

        // One line centred at the foot, two lines tall under the name.
        let (tree, per_px) = tree(&svg);
        let [left, _, right, bottom] = ink(&tree, per_px, "poster-colophon").unwrap();
        assert!(((left + right) / 2.0 - 105.0).abs() < 1.0, "{left} {right}");
        assert!(bottom <= 297.0 - MARGIN_MM && bottom > 297.0 - MARGIN_MM - 1.0, "{bottom}");
    }

    #[test]
    fn the_page_needs_no_fonts_and_carries_its_source() {
        let svg = draw("«𐑐» ─▶ 𐑑\n", true, &options(Paper::A4, &["𐑐"]));
        assert!(!svg.contains("<text"));
        assert!(svg.contains("<desc>«𐑐» ─▶ 𐑑</desc>"));
        let dark = draw(HELLO, false, &Poster { theme: Theme::DARK, ..options(Paper::A4, &[]) });
        assert!(dark.contains(&format!(r#"fill="{}""#, Theme::DARK.background)));
        assert!(dark.contains(&format!(r#"stroke="{}""#, Theme::DARK.comment)), "the colophon's ink");
    }
}
