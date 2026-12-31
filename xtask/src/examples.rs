// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every documentation example compiles, and the runnable ones run.
//!
//! Rustdoc compiles the crate READMEs.
//! The example checks compile Rust code from the root README, both guides, and the design documents.
//! Runnable examples receive a fixture font.
//!
//! The `<!-- jlreq-example: NAME -->` marker gives a code block a shared name.
//! Every copy of a named example must match byte for byte.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;

use crate::process;
use crate::shared::{self, Gate, workspace_root};
use crate::write;

pub(crate) const GATE: Gate = Gate {
    name: "examples",
    purpose: "every documentation example compiles and the runnable ones run against the fixture font",
    reference: "docs/design/api-spine.md",
    run,
};

/// Files whose fences are compiled, and run unless marked `no_run`.
const SOURCES: &[&str] = &[
    "README.md",
    "docs/guide.md",
    "docs/guide.ja.md",
    "docs/design/tracing.md",
    "docs/design/geometry.md",
    "docs/design/invariants.md",
    "docs/design/api-spine.md",
];

/// Each reader guide and executable design document must include a runnable example.
const RUNNABLE_SOURCES: &[&str] = &[
    "README.md",
    "docs/guide.md",
    "docs/guide.ja.md",
    "docs/design/tracing.md",
    "docs/design/geometry.md",
    "docs/design/invariants.md",
];

/// Files participating in shared-fence identity checks.
/// The crate README is compiled by rustdoc already, so it is only cross-checked here.
const SYNC_SOURCES: &[&str] = &[
    "README.md",
    "docs/guide.md",
    "crates/jlreq/README.md",
    "crates/jlreq-core/README.md",
    "docs/guide.ja.md",
    "docs/design/tracing.md",
    "docs/design/geometry.md",
    "docs/design/invariants.md",
    "docs/design/api-spine.md",
    "docs/adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md",
];

/// Require every Rust fence in the repository to be one this gate sees.
///
/// The lists above are hand-maintained, and a hand-maintained list of files is a list that stops being complete the day someone documents something in a new one.
/// A Rust example nobody compiles is worse than no example: it is a promise, in the voice of the project,
/// that code which may no longer build does.
/// So every tracked Markdown file is scanned, and a Rust fence outside the declared sources is a violation naming the file rather than a silence.
///
/// `SYNC_SOURCES` is the widest of the three lists — every file whose fences are read at all — so it is the one a fence has to be in.
fn undeclared_fence_violations(root: &Path) -> io::Result<Vec<String>> {
    let mut violations = Vec::new();
    for relative in shared::tracked_markdown(root)? {
        if SYNC_SOURCES.contains(&relative.as_str()) {
            continue;
        }
        let text = fs::read_to_string(root.join(&relative))?;
        let count = text
            .lines()
            .filter(|line| line.trim_start().starts_with("```rust"))
            .count();
        if count > 0 {
            violations.push(format!(
                "{relative}: {count} Rust fence(s) no gate compiles; add the file to \
                 `SYNC_SOURCES` in xtask/src/examples.rs, or make the fence `text`"
            ));
        }
    }
    Ok(violations)
}

/// The marker naming the fence that follows it.
const NAME_MARKER_PREFIX: &str = "<!-- jlreq-example: ";
const NAME_MARKER_SUFFIX: &str = " -->";

const FIXTURE_WRITER: &str = "doc_example_fixture_font";

/// How a fence participates in the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Run,
    CompileOnly,
    Skip,
}

#[derive(Debug)]
struct Fence {
    file: &'static str,
    line: usize,
    name: String,
    body: String,
    mode: Mode,
}

fn run(_arguments: &[String]) -> io::Result<Vec<String>> {
    let root = workspace_root()?;
    let mut violations = Vec::new();
    violations.extend(undeclared_fence_violations(&root)?);
    let mut fences = Vec::new();
    for file in SYNC_SOURCES {
        let text = fs::read_to_string(root.join(file))?;
        extract_fences(file, &text, &mut fences, &mut violations);
    }
    check_shared_identity(&fences, &mut violations);

    let checked: Vec<&Fence> = fences
        .iter()
        .filter(|fence| SOURCES.contains(&fence.file) && fence.mode != Mode::Skip)
        .collect();

    for file in RUNNABLE_SOURCES {
        if !checked
            .iter()
            .any(|fence| fence.file == *file && fence.mode == Mode::Run)
        {
            violations.push(format!(
                "{file}: no executable Rust example remains; each documented entry point must keep at least one program this gate runs"
            ));
        }
    }
    for fence in &checked {
        if !fence.body.contains("fn main") {
            violations.push(format!(
                "{}:{}: example `{}` is not a complete program (no `fn main`); \
                 documentation examples must show everything they need",
                fence.file, fence.line, fence.name
            ));
        }
    }

    let ExampleRuns { built, executed } = if violations.is_empty() && !checked.is_empty() {
        build_and_run(&root, &checked, &mut violations)?
    } else {
        ExampleRuns::default()
    };
    let shared = shared_names(&fences).len();
    println!(
        "examples: extracted {} Rust fence(s) from {} file(s); built {built}, executed {executed} \
         against the fixture font, verified {shared} shared fence name(s) identical",
        checked.len(),
        SOURCES.len(),
    );
    Ok(violations)
}

fn extract_fences(
    file: &'static str,
    text: &str,
    fences: &mut Vec<Fence>,
    violations: &mut Vec<String>,
) {
    let mut pending_name: Option<String> = None;
    let mut open: Option<(usize, Mode, String)> = None;
    let mut anonymous = 1_usize..;
    for (number, line) in (1_usize..).zip(text.lines()) {
        let trimmed = line.trim();
        if let Some((start, mode, body)) = open.take() {
            if trimmed == "```" {
                let Some(name) = pending_name
                    .take()
                    .or_else(|| anonymous.next().map(|n| format!("{file}-{n}")))
                else {
                    violations.push(format!("{file}:{start}: example number overflow"));
                    break;
                };

                let fence = Fence {
                    file,
                    line: start,
                    name,
                    body,
                    mode,
                };
                check_binary_name(&fence, fences, violations);
                fences.push(fence);
            } else {
                let mut body = body;
                if let Some(shown) = shown_line(line) {
                    body.push_str(shown);
                    body.push('\n');
                }
                open = Some((start, mode, body));
            }
            continue;
        }
        if let Some(info) = trimmed.strip_prefix("```") {
            open = Some((number, fence_mode(info), String::new()));
            continue;
        }
        let stripped = trimmed
            .strip_prefix(NAME_MARKER_PREFIX)
            .and_then(|rest| rest.strip_suffix(NAME_MARKER_SUFFIX));
        if let Some(name) = stripped {
            pending_name = Some(name.to_owned());
        } else if !trimmed.is_empty() {
            pending_name = None;
        }
    }
    if let Some((start, _, _)) = open {
        violations.push(format!("{file}:{start}: unterminated code fence"));
    }
}

fn check_binary_name(candidate: &Fence, fences: &[Fence], violations: &mut Vec<String>) {
    let Fence {
        file, line, name, ..
    } = candidate;
    let binary = binary_name(name);
    if binary == FIXTURE_WRITER {
        violations.push(format!(
            "{file}:{line}: example name `{name}` collides with the fixture font writer"
        ));
    }
    let collision = fences.iter().find(|other| {
        binary_name(&other.name) == binary
            && (other.file == candidate.file
                || other.name != candidate.name
                || other.body != candidate.body)
    });
    if let Some(other) = collision {
        violations.push(format!(
            "{file}:{line}: example name `{name}` collides with `{}` at {}:{}",
            other.name, other.file, other.line
        ));
    }
}

/// One source line of a fence as rustdoc renders and compiles it.
///
/// rustdoc hides a line beginning `# ` (or consisting of `#` alone) from the reader and still compiles it, and treats a leading `##` as an escaped `#`.
/// A gate that claims to read a fence the way rustdoc does has to do the same, or every fence written in the house style of the crate documentation fails to compile here for a reason a reader of the document cannot see.
///
/// Returning `None` would hide the line from the compiler too, which is the one thing rustdoc does not do; the hidden line is part of the program.
fn shown_line(line: &str) -> Option<&str> {
    let rest = line.trim_start();
    if rest.starts_with("##") {
        return rest.strip_prefix('#');
    }
    if rest == "#" {
        return Some("");
    }
    if let Some(after) = rest.strip_prefix("# ") {
        return Some(after);
    }
    Some(line)
}

/// Read the fence info string the way rustdoc does: tokens split on whitespace and commas.
fn fence_mode(info: &str) -> Mode {
    let tokens: Vec<&str> = info
        .split(|character: char| character.is_whitespace() || character == ',')
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.first() != Some(&"rust") {
        return Mode::Skip;
    }
    if tokens.contains(&"ignore") {
        Mode::Skip
    } else if tokens.contains(&"no_run") {
        Mode::CompileOnly
    } else {
        Mode::Run
    }
}

fn shared_names(fences: &[Fence]) -> BTreeMap<&str, Vec<&Fence>> {
    let mut by_name: BTreeMap<&str, Vec<&Fence>> = BTreeMap::new();
    for fence in fences {
        by_name.entry(fence.name.as_str()).or_default().push(fence);
    }
    by_name.retain(|_, group| group.len() > 1);
    by_name
}

fn check_shared_identity(fences: &[Fence], violations: &mut Vec<String>) {
    for (name, group) in shared_names(fences) {
        let Some(first) = group.first() else {
            continue;
        };
        for other in group.iter().skip(1) {
            if other.body != first.body {
                violations.push(format!(
                    "shared example `{name}` differs between {}:{} and {}:{}; \
                     the copies must stay byte-identical",
                    first.file, first.line, other.file, other.line
                ));
            }
        }
    }
}

#[derive(Default)]
struct ExampleRuns {
    built: usize,
    executed: usize,
}

fn write_example_sources(scratch: &Path, checked: &[&Fence]) -> io::Result<()> {
    let sources = scratch.join("src").join("bin");

    write::emptied_directory(&sources)?;

    write::file(
        &scratch.join("Cargo.toml"),
        b"# Generated by `cargo run -p xtask -- examples`; not committed.\n\
         [package]\n\
         name = \"doc-examples\"\n\
         version = \"0.0.0\"\n\
         edition = \"2024\"\n\
         publish = false\n\n\
         [workspace]\n\n\
         [dependencies]\n\
         jlreq = { path = \"../../crates/jlreq\" }\n\
         jlreq-core = { path = \"../../crates/jlreq-core\" }\n\
         font-test-data = \"=0.10.1\"\n",
    )?;
    write::file(
        &sources.join(format!("{FIXTURE_WRITER}.rs")),
        b"fn main() -> Result<(), std::io::Error> {\n\
             let path = std::env::args().nth(1).expect(\"destination path\");\n\
             std::fs::write(path, font_test_data::NOTO_SANS_JP_CFF)\n\
         }\n",
    )?;
    for fence in checked {
        write::file(
            &sources.join(format!("{}.rs", binary_name(&fence.name))),
            fence.body.as_bytes(),
        )?;
    }
    Ok(())
}

fn build_and_run(
    root: &Path,
    checked: &[&Fence],
    violations: &mut Vec<String>,
) -> io::Result<ExampleRuns> {
    let mut runs = ExampleRuns::default();
    let scratch = root.join("target").join("doc-examples");
    write_example_sources(&scratch, checked)?;

    let target_dir = root.join("target").join("doc-examples-target");
    let manifest = scratch.join("Cargo.toml");
    let compilation = process::cargo(
        root,
        &[
            OsStr::new("build"),
            OsStr::new("--bins"),
            OsStr::new("--quiet"),
            OsStr::new("--manifest-path"),
            manifest.as_os_str(),
        ],
        &[("CARGO_TARGET_DIR", target_dir.as_os_str())],
    )?;
    if !compilation.succeeded() {
        violations.push(format!(
            "the documentation examples do not compile:\n{}",
            compilation.stderr_text()?
        ));
        return Ok(runs);
    }
    runs.built = checked.len();

    let fixture = scratch.join("NotoSansJP-fixture.otf");
    let binaries = target_dir.join("debug");
    let suffix = std::env::consts::EXE_SUFFIX;
    let writer = binaries.join(format!("{FIXTURE_WRITER}{suffix}"));
    let wrote = process::program(&writer, &[fixture.as_os_str()])?;
    if !wrote.succeeded() {
        violations.push(format!(
            "the fixture font could not be written:\n{}",
            wrote.stderr_text()?
        ));
        return Ok(runs);
    }

    for fence in checked {
        if fence.mode != Mode::Run {
            continue;
        }
        let program = binaries.join(format!("{}{suffix}", binary_name(&fence.name)));
        let output = process::program(&program, &[fixture.as_os_str()])?;
        if output.succeeded() {
            runs.executed = runs
                .executed
                .checked_add(1)
                .ok_or_else(|| io::Error::other("too many examples"))?;
        } else {
            violations.push(format!(
                "{}:{}: example `{}` failed at runtime:\n{}",
                fence.file,
                fence.line,
                fence.name,
                output.stderr_text()?
            ));
        }
    }
    Ok(runs)
}

fn binary_name(name: &str) -> String {
    let mut result = String::from("doc_example_");
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            result.push(character.to_ascii_lowercase());
        } else {
            result.push('_');
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use super::{
        Fence, Mode, SOURCES, SYNC_SOURCES, binary_name, check_shared_identity, extract_fences,
        fence_mode, run, shared_names, shown_line, workspace_root,
    };

    fn extract(text: &str) -> (Vec<Fence>, Vec<String>) {
        let mut fences = Vec::new();
        let mut violations = Vec::new();
        extract_fences("README.md", text, &mut fences, &mut violations);
        (fences, violations)
    }

    #[test]
    fn core_readme_runs_in_the_crate_documentation() {
        let root = workspace_root().expect("the workspace root exists");
        let core = root.join("crates/jlreq-core");
        let source = fs::read_to_string(core.join("src/lib.rs")).expect("read the core crate root");
        let file = crate::syntax::parse_file(&source).expect("parse the core crate root");
        let includes_readme = file.attrs.iter().any(|attr| {
            let syn::Meta::NameValue(pair) = &attr.meta else {
                return false;
            };
            let syn::Expr::Macro(value) = &pair.value else {
                return false;
            };
            pair.path.is_ident("doc")
                && value.mac.path.is_ident("include_str")
                && value
                    .mac
                    .parse_body::<syn::LitStr>()
                    .is_ok_and(|path| path.value() == "../README.md")
        });
        assert!(includes_readme);

        let readme = fs::read_to_string(core.join("README.md")).expect("read the core README");
        let (examples, violations) = extract(&readme);
        assert_eq!(violations, Vec::<String>::new());
        assert!(examples.iter().any(|example| example.mode == Mode::Run));
    }

    #[test]
    fn hidden_lines_are_compiled_and_an_escaped_hash_is_source() {
        assert_eq!(shown_line("# fn main() {}"), Some("fn main() {}"));
        assert_eq!(shown_line("#"), Some(""));
        assert_eq!(shown_line("    # let x = 1;"), Some("let x = 1;"));

        assert_eq!(shown_line("##[derive(Debug)]"), Some("#[derive(Debug)]"));

        assert_eq!(shown_line("#[derive(Debug)]"), Some("#[derive(Debug)]"));
        assert_eq!(shown_line("let x = 1;"), Some("let x = 1;"));
    }

    #[test]
    fn fence_modes_read_the_info_string_like_rustdoc() {
        assert_eq!(fence_mode("rust"), Mode::Run);
        assert_eq!(fence_mode("rust no_run"), Mode::CompileOnly);
        assert_eq!(fence_mode("rust,no_run"), Mode::CompileOnly);
        assert_eq!(fence_mode("rust ignore"), Mode::Skip);
        assert_eq!(fence_mode("rust,ignore,no_run"), Mode::Skip);
        assert_eq!(fence_mode("sh"), Mode::Skip);
        assert_eq!(fence_mode("toml"), Mode::Skip);
        assert_eq!(fence_mode(""), Mode::Skip);
        assert_eq!(fence_mode("text rust"), Mode::Skip);
    }

    #[test]
    fn extraction_names_bodies_and_modes_are_exact() {
        let text = "\
intro

<!-- jlreq-example: quickstart -->
```rust
fn main() {}
```

prose between resets the marker

<!-- jlreq-example: unused -->

```rust no_run
fn main() { let _ = 1; }
```

```sh
cargo add --path ../jlreq/crates/jlreq
```
";
        let (fences, violations) = extract(text);
        assert!(violations.is_empty(), "{violations:?}");
        assert_eq!(fences.len(), 3);
        assert_eq!(fences[0].name, "quickstart");
        assert_eq!(fences[0].mode, Mode::Run);
        assert_eq!(fences[0].body, "fn main() {}\n");
        assert_eq!(fences[0].line, 4);
        assert_eq!(
            fences[1].name, "unused",
            "a blank-line gap keeps the marker"
        );
        assert_eq!(fences[1].mode, Mode::CompileOnly);
        assert_eq!(fences[2].mode, Mode::Skip);
    }

    #[test]
    fn malformed_inputs_are_reported_not_ignored() {
        {
            let (_, violations) = extract("```rust\nfn main() {}\n");
            assert_eq!(violations.len(), 1);
            assert!(violations[0].contains("unterminated"));
        }

        {
            let duplicated = "\
<!-- jlreq-example: twice -->
```rust
fn main() {}
```
<!-- jlreq-example: twice -->
```rust
fn main() {}
```
";
            let (fences, violations) = extract(duplicated);
            assert_eq!(fences.len(), 2);
            assert_eq!(violations.len(), 1);
            assert!(violations[0].contains("collides with"), "{violations:?}");
        }
    }

    #[test]
    fn generated_binary_names_cannot_shadow_the_fixture_writer() {
        for name in ["fixture_font", "Fixture-Font"] {
            let source = format!("<!-- jlreq-example: {name} -->\n```rust\nfn main() {{}}\n```\n");
            let (_, violations) = extract(&source);
            assert_eq!(violations.len(), 1, "{name}: {violations:?}");
            assert!(violations[0].contains("fixture font"), "{violations:?}");
        }
    }

    #[test]
    fn only_identical_copies_in_distinct_files_can_share_a_binary() {
        let source = "<!-- jlreq-example: guide.ja-1 -->\n```rust\nfn main() {}\n```\n";
        let (mut fences, mut violations) = extract(source);
        extract_fences("docs/guide.md", source, &mut fences, &mut violations);
        assert!(violations.is_empty(), "{violations:?}");

        for (file, name) in [
            ("docs/guide.md", "guide.ja-1"),
            ("docs/guide.ja.md", "guide-ja-1"),
        ] {
            let copy = source.replace("guide.ja-1", name);
            extract_fences(file, &copy, &mut fences, &mut violations);
            assert_eq!(violations.len(), 1, "{file}: {violations:?}");
            assert!(violations[0].contains("collides with"), "{violations:?}");
            violations.clear();
        }
    }

    #[test]
    fn shared_fences_must_stay_byte_identical() {
        let mut fences = Vec::new();
        let mut violations = Vec::new();
        extract_fences(
            "README.md",
            "<!-- jlreq-example: shared -->\n```rust\nfn main() {}\n```\n",
            &mut fences,
            &mut violations,
        );
        extract_fences(
            "docs/guide.ja.md",
            "<!-- jlreq-example: shared -->\n```rust no_run\nfn main() {}\n```\n",
            &mut fences,
            &mut violations,
        );
        check_shared_identity(&fences, &mut violations);
        assert!(
            violations.is_empty(),
            "info strings may differ: {violations:?}"
        );

        let mut divergent = Vec::new();
        extract_fences(
            "crates/jlreq/README.md",
            "<!-- jlreq-example: shared -->\n```rust\nfn main() { let _ = 2; }\n```\n",
            &mut divergent,
            &mut violations,
        );
        fences.append(&mut divergent);
        check_shared_identity(&fences, &mut violations);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("shared example `shared` differs"));
    }

    #[test]
    fn binary_names_are_sanitized_and_prefixed() {
        assert_eq!(binary_name("quickstart"), "doc_example_quickstart");
        assert_eq!(binary_name("guide.ja-1"), "doc_example_guide_ja_1");
    }

    #[test]
    fn documentation_inventory_preserves_examples_and_shared_partners() {
        let root = workspace_root().expect("the workspace root exists");
        let mut fences = Vec::new();
        let mut violations = Vec::new();
        for file in SYNC_SOURCES {
            let text = fs::read_to_string(root.join(file)).expect("the example source is readable");
            extract_fences(file, &text, &mut fences, &mut violations);
        }
        check_shared_identity(&fences, &mut violations);
        assert_eq!(violations, Vec::<String>::new());

        let checked: Vec<&Fence> = fences
            .iter()
            .filter(|fence| SOURCES.contains(&fence.file) && fence.mode != Mode::Skip)
            .collect();
        assert_eq!(checked.len(), 23);
        assert_eq!(
            checked
                .iter()
                .filter(|fence| fence.mode == Mode::Run)
                .count(),
            12
        );
        assert_eq!(
            checked
                .iter()
                .filter(|fence| fence.file == "README.md" && fence.mode == Mode::Run)
                .count(),
            1
        );

        let partners: BTreeMap<&str, Vec<&str>> = shared_names(&fences)
            .into_iter()
            .map(|(name, group)| {
                let mut files: Vec<&str> = group.iter().map(|fence| fence.file).collect();
                files.sort_unstable();
                (name, files)
            })
            .collect();
        assert_eq!(
            partners,
            BTreeMap::from([
                ("baseline", vec!["docs/guide.ja.md", "docs/guide.md"]),
                ("document", vec!["crates/jlreq/README.md", "docs/guide.md"]),
                (
                    "quickstart",
                    vec!["crates/jlreq/README.md", "docs/guide.md"]
                ),
            ])
        );
    }

    #[test]
    fn the_gate_holds_over_this_repository() {
        assert_eq!(run(&[]).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn both_guides_cover_the_same_topics_and_add_the_local_crate() {
        fn topics(guide: &str) -> Vec<&str> {
            guide
                .lines()
                .filter_map(|line| line.strip_prefix("## "))
                .collect()
        }
        let root = workspace_root().expect("locate the source checkout");
        let read = |file: &str| fs::read_to_string(root.join(file)).expect("read the guide");
        let english = read("docs/guide.md");
        let japanese = read("docs/guide.ja.md");
        let sections = [
            ("Work from source", "ソースから使う"),
            ("Quick start", "最短の利用手順"),
            ("Coordinate system", "座標系"),
            ("Composition policy", "組版方針"),
            (
                "Fonts, fallback, vertical text, and bidi",
                "フォント、フォールバック、縦書き、双方向テキスト",
            ),
            (
                "Typed documents and all nine inline constructs",
                "型付き文書と9種類の行内構造",
            ),
            ("Compose pages", "ページの組版"),
            ("Low-level composition", "低水準の組版"),
            ("Conformance and development", "適合性と開発"),
            ("License", "ライセンス"),
        ];
        assert_eq!(topics(&english), sections.map(|(title, _)| title));
        assert_eq!(topics(&japanese), sections.map(|(_, title)| title));

        for doc in [english, japanese, read("crates/jlreq/README.md")] {
            let commands = doc
                .lines()
                .filter(|line| line.starts_with("cargo add "))
                .collect::<Vec<_>>();
            assert_eq!(
                commands,
                [
                    "cargo add --path ../jlreq/crates/jlreq",
                    "cargo add --path ../jlreq/crates/jlreq --features system-fonts",
                ]
            );
        }
    }
}
