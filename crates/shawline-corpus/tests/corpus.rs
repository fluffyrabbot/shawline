use std::{env, fs};

use shawline_corpus::{STAGES, programs_with_files, root};
use shawline_doc::Doc;

#[test]
fn corpus() {
    let bless = env::var("SHAWLINE_BLESS").unwrap_or_default();
    let blessing = |stage: &str| bless.split(',').any(|b| b == stage || b == "all");
    let mut failures = Vec::new();
    let mut checked = 0;

    let (programs, files) = programs_with_files(&root());
    for program in programs {
        let src = fs::read_to_string(&program).unwrap();
        let doc = Doc::new(&src);
        let check_path = program.with_extension("check");
        let check_stored = files.contains(&check_path).then(|| fs::read_to_string(&check_path).ok()).flatten();
        for stage in STAGES {
            let expected_path = program.with_extension(stage.name);
            let stored = if stage.name == "check" {
                check_stored.clone()
            } else if files.contains(&expected_path) {
                fs::read_to_string(&expected_path).ok()
            } else {
                None
            };
            if blessing(stage.name) {
                if stored.is_some() || !stage.selective {
                    fs::write(&expected_path, (stage.run_doc)(&doc)).unwrap();
                }
                continue;
            }
            let expected = stored.or_else(|| {
                if stage.name == "fmt.shaw" {
                    check_stored.as_deref().and_then(|c| c.is_empty().then(|| src.clone()))
                } else {
                    stage.fallback.and_then(|f| f(&program, &src))
                }
            });
            let Some(expected) = expected else { continue };
            checked += 1;
            let actual = (stage.run_doc)(&doc);
            if actual != expected {
                let name = expected_path.file_name().unwrap().to_string_lossy();
                failures.push(format!("── {name}\nexpected:\n{expected}\nactual:\n{actual}"));
            }
        }
    }

    assert!(checked > 0 || !bless.is_empty(), "no corpus expectations found under {:?}", root());
    assert!(
        failures.is_empty(),
        "{} of {checked} corpus checks failed\n\n{}",
        failures.len(),
        failures.join("\n")
    );
}
