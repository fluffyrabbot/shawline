//! `shawline`: the command-line front end.

use std::io::{BufWriter, Write};
use std::process::ExitCode;
use std::{env, fs, io};

use shawline_doc::Doc;
use shawline_grid::{Diagnostic, Severity};
use shawline_render::{Paper, Poster, Theme};

/// Where Studio is published (PLAN P12, Hosting): a link opens there.
const STUDIO_URL: &str = "https://fluffyrabbot.github.io/shawline/";

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "Shawline, ·𐑖𐑷𐑤𐑲𐑯 (shawlien): a dataflow language you draw.

usage: shawline <command> [flags] <file.shaw>
       shawline --help
       shawline --version

commands:
  check      report diagnostics
  run        check, then run ·𐑥𐑱𐑯 (mayn), the main definition, and print its
             outputs
  fmt        print the canonical form (--fix: also move slipped border cells
             home; --relayout: draw the sheet afresh by automatic layout,
             keeping its program; --write: rewrite the file in place)
  render     print an SVG drawing with each word's reading in a strip under
             its row (--dark: the dark theme)
  poster     print the drawing as an SVG poster on a paper page, titled with
             its definitions' names (--paper a4, a3 or letter, A4 if not
             given; --dark: the dark theme)
  link       print a link that opens the sheet's text in Studio, exactly as
             the file holds it

dumps:
  diagram    print the recognized diagram
  ast        print the syntax tree
  asm        print the compiled bytecode as .shawasm

flags:
  --plain    leave out the readings, in messages and in the drawing
  --help     print this help (-h)
  --version  print the version (-V)

example:
  shawline run corpus/03-double.shaw

Messages follow each Shavian word with its reading, how it sounds, as in
·𐑥𐑱𐑯 (mayn). The language is described in docs/SPEC.md.
";

const COMMANDS: [&str; 9] = ["check", "run", "fmt", "render", "poster", "link", "diagram", "ast", "asm"];

/// The flags that take a value, as `--paper a3`.
const VALUED: [&str; 1] = ["--paper"];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") || args.first().is_some_and(|a| a == "help") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("shawline {VERSION}");
        return ExitCode::SUCCESS;
    }
    let mut flags: Vec<&str> = Vec::new();
    let mut values: Vec<(&str, &str)> = Vec::new();
    let mut rest: Vec<&str> = Vec::new();
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        if VALUED.contains(&word) {
            let Some(value) = words.next() else {
                return usage(&format!("`{word}` needs a value"));
            };
            values.push((word, value));
        } else if word.starts_with("--") {
            flags.push(word);
        } else {
            rest.push(word);
        }
    }
    let flag = |name: &str| flags.contains(&name);
    let [command, path] = rest.as_slice() else {
        return usage("expected a command and one file");
    };
    if !COMMANDS.contains(command) {
        return usage(&format!("unknown command `{command}`"));
    }
    let allowed: &[&str] = match *command {
        "fmt" => &["--write", "--fix", "--relayout", "--plain"],
        "render" => &["--dark", "--plain"],
        "poster" => &["--dark", "--plain", "--paper"],
        "link" => &[],
        _ => &["--plain"],
    };
    let mut given = flags.iter().copied().chain(values.iter().map(|(name, _)| *name));
    if let Some(unknown) = given.find(|f| !allowed.contains(f)) {
        return usage(&format!("`{command}` takes no flag `{unknown}`"));
    }
    let paper = match values.iter().find(|(name, _)| *name == "--paper").map(|(_, value)| *value) {
        None | Some("a4") => Paper::A4,
        Some("a3") => Paper::A3,
        Some("letter") => Paper::Letter,
        Some(other) => return usage(&format!("`--paper` is a4, a3 or letter, not `{other}`")),
    };
    let src = match fs::read_to_string(path) {
        Ok(src) => src,
        Err(e) => {
            eprintln!("shawline: {path}: {e}");
            return ExitCode::from(2);
        }
    };
    // A link carries the text byte for byte, errors included (SPEC §17),
    // so it needs nothing from the grid.
    if *command == "link" {
        println!("{STUDIO_URL}#{}", shawline_share::encode(&src));
        return ExitCode::SUCCESS;
    }
    let plain = flag("--plain");
    let message = |m: &str| if plain { m.to_owned() } else { shawline_word::annotate(m) };
    // Split once, not per diagnostic: a broken sheet can report thousands.
    // A byte-order mark is not a cell (SPEC §2), so it can't shift row 0.
    let lines: Vec<&str> = src.strip_prefix('\u{feff}').unwrap_or(&src).lines().collect();
    let report_all = |diagnostics: &[Diagnostic]| {
        let mut err = BufWriter::new(io::stderr().lock());
        for d in diagnostics {
            report(&mut err, path, &lines, d, &message(&d.message));
        }
        ExitCode::FAILURE
    };

    let doc = Doc::new(src.as_str());
    let grid = match doc.grid() {
        Ok(grid) => grid,
        Err(errors) => return report_all(errors),
    };

    match *command {
        "fmt" => {
            if flag("--fix") && flag("--relayout") {
                return usage("`--fix` and `--relayout` don't combine: relayout needs a sheet without errors");
            }
            // On the grid, formatting always succeeds; relayout can refuse.
            let text = if flag("--relayout") {
                match shawline_layout::relayout(&doc) {
                    Ok(text) => text,
                    Err(refusal) if refusal.kind == shawline_layout::RefusalKind::Invalid => {
                        eprintln!("shawline: {path}: {}", message(&refusal.reason));
                        let errors: Vec<Diagnostic> =
                            doc.diagnostics().iter().filter(|d| d.severity() == Severity::Error).cloned().collect();
                        return report_all(&errors);
                    }
                    Err(refusal) => {
                        eprintln!("shawline: {path}: {}", message(&refusal.reason));
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                if flag("--fix") { doc.fixed() } else { doc.formatted() }.unwrap_or_default().to_owned()
            };
            if !flag("--write") {
                print!("{text}");
            } else if text != src
                && let Err(e) = replace(path, &text)
            {
                eprintln!("shawline: {path}: {e}");
                return ExitCode::FAILURE;
            }
        }
        "render" => {
            let theme = if flag("--dark") { Theme::DARK } else { Theme::LIGHT };
            let svg = if plain {
                shawline_render::render(grid, theme)
            } else {
                let (grid, diagram, sheet) = match doc.analysis() {
                    Ok(analysis) => analysis,
                    Err(errors) => return report_all(errors),
                };
                let layout = shawline_render::glosses(grid, diagram, sheet);
                shawline_render::render_with(grid, diagram, theme, Some(&layout))
            };
            print!("{svg}");
        }
        "poster" => {
            let (grid, diagram, sheet) = match doc.analysis() {
                Ok(analysis) => analysis,
                Err(errors) => return report_all(errors),
            };
            let layout = (!plain).then(|| shawline_render::glosses(grid, diagram, sheet));
            let theme = if flag("--dark") { Theme::DARK } else { Theme::LIGHT };
            let poster = Poster { theme, paper, names: doc.definition_names() };
            print!("{}", shawline_render::poster(grid, diagram, layout.as_ref(), &poster));
        }
        _ => {
            match *command {
                "diagram" => print!("{}", doc.diagram().expect("on the grid")),
                "ast" => print!("{}", doc.sheet().expect("on the grid")),
                _ => {}
            }
            report_all(doc.diagnostics());
            // A sheet without errors always has a module.
            let Some(module) = doc.module() else {
                return ExitCode::FAILURE;
            };
            if *command == "asm" {
                print!("{}", shawline_vm::disassemble(module));
            }
            if *command == "run" {
                match shawline_vm::run(module) {
                    Ok(values) => values.iter().for_each(|v| println!("{v}")),
                    Err(e) => {
                        // SPEC §9: nothing on stdout, and the same form as `check`.
                        report(&mut io::stderr().lock(), path, &lines, &e, &message(&e.message));
                        return ExitCode::FAILURE;
                    }
                }
            }
        }
    }
    ExitCode::SUCCESS
}

/// Says what was wrong with the command line, then prints the help.
fn usage(problem: &str) -> ExitCode {
    eprint!("shawline: {problem}\n\n{HELP}");
    ExitCode::from(2)
}

/// Writes `text` over `path` without ever leaving it half-written: the new
/// text goes to a sibling file first, which then replaces the original.
fn replace(path: &str, text: &str) -> std::io::Result<()> {
    let target = std::path::Path::new(path);
    let name = target.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let temp = target.with_file_name(format!(".{name}.shawline-tmp"));
    fs::write(&temp, text)?;
    fs::rename(&temp, target).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}

/// Prints `d` with `message`, its source line and a caret. Every repertoire
/// character is one cell wide, so the caret lines up in Shawline Mono.
fn report(err: &mut impl Write, path: &str, lines: &[&str], d: &Diagnostic, message: &str) {
    // A closed stderr leaves nothing to tell.
    let _ = writeln!(err, "{path}:{}:{}: {} {message}", d.at.row + 1, d.at.col + 1, d.code);
    if let Some(line) = lines.get(d.at.row) {
        let _ = writeln!(err, "  {line}\n  {}^", " ".repeat(d.at.col));
    }
}
