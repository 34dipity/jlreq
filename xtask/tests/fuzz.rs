// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fuzz workspace, held to the lint table the main workspace is held to.
//!
//! `fuzz/` is a workspace of its own, kept out of the root one because cargo-fuzz requires nightly (docs/design/generation.md), and that is why the root `[workspace.lints]` does not reach it.
//! `fuzz/Cargo.toml` carries the same entries as its own `[lints]`, and `just fuzz-clippy` holds every harness to them.
//! The root table is where a lint is promoted, so this compares the two tables rather than stating either one: an entry that changes in one and not in the other fails here.
//!
//! `xtask` has no TOML parser, so the reader here is written for the two manifests it reads, and refuses what it cannot read rather than guessing.
//! An entry is found wherever TOML lets it be written — under the table's header, under a sub-table's, or as a dotted key under a parent's — and its value is compared as written, less comments, trailing commas and the whitespace TOML does not read.

mod check_support;

use check_support::{ensure, ensure_eq};

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

/// A lint table: each entry's dotted key below the table, and its value as written, without comments, trailing commas or insignificant whitespace.
type LintTable = BTreeMap<String, String>;

#[derive(Debug, Default, PartialEq, Eq)]
struct ManifestError(String);

impl From<String> for ManifestError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for ManifestError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ManifestError {}

/// Where the table is in the root manifest.
const ROOT_TABLE: &[&str] = &["workspace", "lints"];

/// Where the table is in the fuzz manifest.
const FUZZ_TABLE: &[&str] = &["lints"];

/// The contents of a file, named relative to the repository root.
fn read(relative: &str) -> std::io::Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or_else(|| std::io::Error::other("`xtask` is not inside the repository"))?;
    fs::read_to_string(root.join(relative))
}

/// Every entry of the table at `table` in `manifest`, or the reason the manifest cannot be read.
fn lint_table(manifest: &str, table: &[&str]) -> Result<LintTable, ManifestError> {
    let table: Vec<String> = table.iter().map(|segment| (*segment).to_owned()).collect();
    let mut entries = LintTable::new();
    let mut header: Vec<String> = Vec::new();
    let mut statement = Statement::default();
    for (number, line) in (1_usize..).zip(manifest.lines()) {
        statement
            .read(line)
            .map_err(|reason| format!("line {number}: {reason}"))?;
        if !statement.open.is_empty() {
            continue;
        }
        let text = std::mem::take(&mut statement.text);
        let equals = statement.equals.take();
        if text.is_empty() {
            continue;
        }
        let Some(at) = equals else {
            let name = text
                .strip_prefix("[[")
                .and_then(|rest| rest.strip_suffix("]]"))
                .or_else(|| text.strip_prefix('[')?.strip_suffix(']'))
                .ok_or_else(|| {
                    format!("line {number}: `{text}` is neither a header nor a key and a value")
                })?;
            header = key_path(name).map_err(|reason| format!("line {number}: {reason}"))?;
            continue;
        };
        let (key, value) = text.split_at(at);
        let mut path = header.clone();
        path.extend(key_path(key).map_err(|reason| format!("line {number}: {reason}"))?);
        if path.len() <= table.len() && table.starts_with(&path) {
            return Err(format!(
                "line {number}: `{text}` writes the table inline, which this reader does not read"
            )
            .into());
        }
        if let Some(below) = path.strip_prefix(table.as_slice()) {
            let value = value.strip_prefix('=').unwrap_or(value).to_owned();
            if entries.insert(below.join("."), value).is_some() {
                return Err(
                    format!("line {number}: `{}` is written twice", below.join(".")).into(),
                );
            }
        }
    }
    if !statement.open.is_empty() {
        return Err("the manifest ends inside an array or an inline table".into());
    }
    Ok(entries)
}

/// The segments of a dotted key, with the quotes of a quoted segment removed.
fn key_path(key: &str) -> Result<Vec<String>, ManifestError> {
    let mut segments = Vec::new();
    let mut segment = String::new();
    let mut quote: Option<char> = None;
    for character in key.chars() {
        match (quote, character) {
            (None, '.') => segments.push(std::mem::take(&mut segment)),
            (None, '"' | '\'') => quote = Some(character),
            (Some(delimiter), _) if character == delimiter => quote = None,
            (_, '\\') => {
                return Err(
                    format!("`{key}` has an escape, which this reader does not read").into(),
                );
            },
            _ => segment.push(character),
        }
    }
    segments.push(segment);
    if segments.iter().any(String::is_empty) {
        return Err(format!("`{key}` has an empty segment").into());
    }
    Ok(segments)
}

/// One header or one key and value, read a physical line at a time.
#[derive(Debug, Default)]
struct Statement {
    /// What has been read so far, without comments and without whitespace outside a string.
    text: String,
    /// Where in `text` the `=` between the key and the value is, once it has been read.
    equals: Option<usize>,
    /// The brackets and braces opened and not yet closed, innermost last.
    open: Vec<char>,
}

impl Statement {
    /// Read one more physical line into the statement.
    ///
    /// A string has to close on the line it opens on, which refuses TOML's multi-line strings rather than misreading them.
    fn read(&mut self, line: &str) -> Result<(), ManifestError> {
        let mut quote: Option<char> = None;
        let mut escaped = false;
        for character in line.chars() {
            if let Some(delimiter) = quote {
                self.text.push(character);
                if escaped {
                    escaped = false;
                } else if delimiter == '"' && character == '\\' {
                    escaped = true;
                } else if character == delimiter {
                    quote = None;
                }
                continue;
            }
            match character {
                '#' => break,
                '"' | '\'' => {
                    quote = Some(character);
                    self.text.push(character);
                },
                '=' if self.open.is_empty() && self.equals.is_none() => {
                    self.equals = Some(self.text.len());
                    self.text.push(character);
                },
                '[' | '{' if self.equals.is_some() => {
                    self.open.push(character);
                    self.text.push(character);
                },
                ']' | '}' if self.equals.is_some() => {
                    let opened = self.open.pop();
                    if opened != Some(if character == ']' { '[' } else { '{' }) {
                        return Err(
                            format!("`{character}` does not close what was opened last").into()
                        );
                    }
                    if self.text.ends_with(',') {
                        self.text.pop();
                    }
                    self.text.push(character);
                },
                _ if character.is_whitespace() => {},
                _ => self.text.push(character),
            }
        }
        if quote.is_some() {
            return Err("a string does not close on the line it opens on".into());
        }
        Ok(())
    }
}

/// Each entry the two tables disagree on, with what each side holds.
fn differences(root: &LintTable, fuzz: &LintTable) -> Vec<String> {
    let keys: BTreeSet<&String> = root.keys().chain(fuzz.keys()).collect();
    keys.into_iter()
        .filter_map(|key| {
            let held = root.get(key);
            let mirrored = fuzz.get(key);
            (held != mirrored).then(|| {
                format!(
                    "{key}: {} in Cargo.toml, {} in fuzz/Cargo.toml",
                    held.map_or("absent", String::as_str),
                    mirrored.map_or("absent", String::as_str)
                )
            })
        })
        .collect()
}

/// The fuzz workspace's `[lints]` is the root's `[workspace.lints]`, entry for entry.
#[test]
fn the_fuzz_workspace_is_held_to_the_root_lint_table() -> Result<(), Box<dyn Error>> {
    let root = lint_table(&read("Cargo.toml")?, ROOT_TABLE)?;
    let fuzz = lint_table(&read("fuzz/Cargo.toml")?, FUZZ_TABLE)?;
    ensure!(
        !root.is_empty(),
        "Cargo.toml has no [workspace.lints], so there is nothing to hold fuzz/ to"
    );
    let differing = differences(&root, &fuzz);
    ensure!(
        differing.is_empty(),
        "fuzz/Cargo.toml [lints] is not Cargo.toml [workspace.lints]; copy the root's entries over:\n{}",
        differing.join("\n")
    );
    Ok(())
}

#[test]
fn the_fuzz_target_compiles_the_shared_document_protocol() {
    let source = read("fuzz/fuzz_targets/protocol_parser.rs").expect("protocol harness");
    let target = xtask::syntax::parse_file(&source).expect("Rust harness");
    let path = syn::parse_str::<syn::Meta>(
        r#"path = "../../crates/jlreq-conformance/src/protocol/mod.rs""#,
    )
    .expect("shared protocol");
    assert!(target.items.iter().any(|item| {
        matches!(item, syn::Item::Mod(module) if module.ident == "protocol"
            && module.content.is_none() && module.attrs.iter().any(|attr| attr.meta == path))
    }));
}

/// Clippy checks the included protocol modules against the Rust version that builds them.
#[test]
fn the_protocol_harness_preserves_the_conformance_crates_msrv() -> Result<(), Box<dyn Error>> {
    let package = lint_table(&read("crates/jlreq-conformance/Cargo.toml")?, &["package"])?;
    ensure_eq!(
        package.get("rust-version.workspace").map(String::as_str),
        Some("true")
    );
    let root = lint_table(&read("Cargo.toml")?, &["workspace", "package"])?;
    let version = root
        .get("rust-version")
        .ok_or("missing workspace Rust version")?;
    let msrv = syn::parse_str::<syn::Meta>(&format!("clippy::msrv = {version}"))?;
    let target = xtask::syntax::parse_file(&read("fuzz/fuzz_targets/protocol_parser.rs")?)?;
    for name in ["protocol", "strict_json", "validation"] {
        let checked = target.items.iter().any(|item| {
            let syn::Item::Mod(module) = item else {
                return false;
            };
            module.ident == name && module.attrs.iter().any(|attr| attr.meta == msrv)
        });
        ensure!(
            checked,
            "protocol_parser must lint {name} with Rust {version}"
        );
    }
    Ok(())
}

#[derive(Default)]
struct DecoderCalls(BTreeSet<Vec<String>>);

impl syn::visit::Visit<'_> for DecoderCalls {
    fn visit_expr_call(&mut self, call: &syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func {
            self.0.insert(
                path.path
                    .segments
                    .iter()
                    .map(|part| part.ident.to_string())
                    .collect(),
            );
        }
        syn::visit::visit_expr_call(self, call);
    }
}

fn missing_decoder_calls(
    target: &str,
    module: &str,
    functions: &[&str],
) -> std::io::Result<Vec<String>> {
    let mut missing = Vec::new();
    let root = "crates/jlreq/tests/behavior_support";
    let harness = format!("fuzz/fuzz_targets/{target}.rs");
    let link = format!(r#"#[path = "../../{root}/{module}.rs"] mod {module};"#);
    let parsed_target =
        xtask::syntax::parse_file(&read(&harness)?).map_err(std::io::Error::other)?;
    let item = syn::parse_str(&link).map_err(std::io::Error::other)?;
    if !parsed_target.items.contains(&item) {
        missing.push(format!("{harness} must use {module}"));
    }
    let seeds = format!("{root}/seeds.rs");
    let parsed_seeds = xtask::syntax::parse_file(&read(&seeds)?).map_err(std::io::Error::other)?;
    for (path, parsed) in [(harness, parsed_target), (seeds, parsed_seeds)] {
        let mut calls = DecoderCalls::default();
        syn::visit::Visit::visit_file(&mut calls, &parsed);
        for function in functions {
            if !calls
                .0
                .contains([module.to_owned(), (*function).to_owned()].as_slice())
            {
                missing.push(format!("{path} must call {module}::{function}"));
            }
        }
    }
    Ok(missing)
}

#[test]
fn replay_seeds_share_the_reader_and_shrink_predicate() {
    let missing = missing_decoder_calls(
        "replay_bundle",
        "replay_input",
        &["read", "wanted", "shrink"],
    )
    .expect("the harness and lock source");
    assert_eq!(missing, [""; 0]);
}

#[test]
fn flow_seeds_share_the_plan_and_lines() {
    let missing = missing_decoder_calls("region_flow", "flow_input", &["plan", "lines"])
        .expect("the harness and lock source");
    assert_eq!(missing, [""; 0]);
}

#[test]
fn layout_seeds_share_the_text_options_and_document() {
    let missing = missing_decoder_calls(
        "high_level_layout",
        "layout_input",
        &["split", "options", "indent", "stop", "document"],
    )
    .expect("the harness and lock source");
    assert_eq!(missing, [""; 0]);
}

/// The compiler refuses an unused import, so these items show that the harness wraps its input and lays out text.
#[test]
fn composition_seeds_share_the_construct_style_and_limits() {
    let missing = missing_decoder_calls(
        "composition",
        "composition_input",
        &["structure", "style", "limits"],
    )
    .expect("the harness and lock source");
    assert_eq!(missing, [""; 0]);
}

#[test]
fn composition_seeds_share_the_cluster_boundaries_and_advances() {
    let missing = missing_decoder_calls("composition", "composition_input", &["shaped"])
        .expect("the harness and lock source");
    assert_eq!(missing, [""; 0]);
}

#[test]
fn composition_seeds_share_the_paragraph_builder() {
    let missing = missing_decoder_calls("composition", "composition_input", &["paragraph"])
        .expect("the harness and lock source");
    assert_eq!(missing, [""; 0]);
}

#[test]
fn the_font_harness_shapes_the_fonts_of_a_native_test() {
    let harness = read("fuzz/fuzz_targets/font_name_table.rs").expect("the harness");
    let harness = xtask::syntax::parse_file(&harness).expect("a Rust file");
    let missing: Vec<_> = [
        "#[path = \"../../crates/jlreq/tests/font_support/mod.rs\"] mod font_support;",
        "use font_support::{layouts, wrapped};",
    ]
    .into_iter()
    .filter(|shared| {
        let item = syn::parse_str(shared).expect("an item");
        !harness.items.contains(&item)
    })
    .collect();
    assert_eq!(missing, [""; 0]);
}

/// An entry is found however TOML lets it be written, and its value is read as TOML reads it.
#[test]
fn an_entry_is_found_under_every_form_of_its_key() -> Result<(), Box<dyn Error>> {
    let manifest = "\
[workspace]
members = [\"a\"] # [workspace.lints.rust]
lints.rustdoc.dotted = \"warn\"

[workspace.lints.clippy]
plain = \"warn\"   # a comment, then whitespace TOML does not read
\"quoted\" = { level = \"warn\", priority = -1 }

[workspace.lints.rust]
spread = { level = \"warn\", check-cfg = [
  \"cfg(docsrs)\", # one
  \"cfg(kani)\",
] }

[workspace.lints.rust.nested]
level = \"deny\"

[profile.dev.package.\"*\"]
debug = false
";
    let found = lint_table(manifest, ROOT_TABLE)?;
    let expected: LintTable = [
        ("rustdoc.dotted", "\"warn\""),
        ("clippy.plain", "\"warn\""),
        ("clippy.quoted", "{level=\"warn\",priority=-1}"),
        (
            "rust.spread",
            "{level=\"warn\",check-cfg=[\"cfg(docsrs)\",\"cfg(kani)\"]}",
        ),
        ("rust.nested.level", "\"deny\""),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect();
    ensure_eq!(found, expected);
    Ok(())
}

/// A lint the root promotes and the fuzz manifest does not is a difference, and so is one only the fuzz manifest has.
#[test]
fn a_promotion_on_one_side_only_is_a_difference() -> Result<(), Box<dyn Error>> {
    let root = lint_table(
        "[workspace.lints.clippy]\nunwrap_used = \"deny\"\npanic = \"warn\"\n",
        ROOT_TABLE,
    )?;
    let fuzz = lint_table(
        "[lints]\nworkspace = true\n[lints.clippy]\nunwrap_used = \"warn\"\npanic = \"warn\"\n",
        FUZZ_TABLE,
    )?;
    ensure_eq!(
        differences(&root, &fuzz),
        [
            "clippy.unwrap_used: \"deny\" in Cargo.toml, \"warn\" in fuzz/Cargo.toml",
            "workspace: absent in Cargo.toml, true in fuzz/Cargo.toml",
        ]
    );
    Ok(())
}

/// What the reader cannot read is refused, never skipped, because a skipped entry is one this comparison would not see.
#[test]
fn what_the_reader_cannot_read_is_refused() {
    for (manifest, table, reason) in [
        (
            "[workspace]\nlints = { rust = { unsafe_code = \"forbid\" } }\n",
            ROOT_TABLE,
            "line 2: `lints={rust={unsafe_code=\"forbid\"}}` writes the table inline",
        ),
        (
            "workspace = { lints = {} }\n",
            ROOT_TABLE,
            "line 1: `workspace={lints={}}` writes the table inline",
        ),
        (
            "[lints.rust]\nnote = \"\"\"\nforbid\n\"\"\"\n",
            FUZZ_TABLE,
            "line 2: a string does not close on the line it opens on",
        ),
        (
            "[lints.rust]\nlist = [\"a\",\n",
            FUZZ_TABLE,
            "the manifest ends inside an array or an inline table",
        ),
        (
            "[lints.rust]\nlist = [\"a\"}\n",
            FUZZ_TABLE,
            "line 2: `}` does not close what was opened last",
        ),
        (
            "[lints.rust]\nunsafe_code\n",
            FUZZ_TABLE,
            "line 2: `unsafe_code` is neither a header nor a key and a value",
        ),
        (
            "[lints.\"ru\\u0073t\"]\nunsafe_code = \"forbid\"\n",
            FUZZ_TABLE,
            "line 1: `lints.\"ru\\u0073t\"` has an escape",
        ),
        (
            "[lints.rust]\nunsafe_code = \"forbid\"\nunsafe_code = \"deny\"\n",
            FUZZ_TABLE,
            "line 3: `rust.unsafe_code` is written twice",
        ),
        (
            "[lints..rust]\nunsafe_code = \"forbid\"\n",
            FUZZ_TABLE,
            "line 1: `lints..rust` has an empty segment",
        ),
    ] {
        let refusal = lint_table(manifest, table).expect_err("the manifest is invalid");
        assert!(
            refusal.0.starts_with(reason),
            "{manifest}\nwas refused with `{refusal}`, not `{reason}`"
        );
    }
}

fn fuzz_plan(arguments: &[&str]) -> std::io::Result<String> {
    let plan = xtask::command(std::ffi::OsStr::new("just"), &[])
        .args(["--color", "never", "--dry-run"])
        .args(arguments)
        .output()?;
    let commands = String::from_utf8(plan.stderr).map_err(std::io::Error::other)?;
    if plan.status.success() {
        Ok(commands)
    } else {
        Err(std::io::Error::other(commands))
    }
}

#[test]
fn reviewed_inputs_seed_both_fuzz_commands() {
    for target in ["rust_source", "workflow", "high_level_layout"] {
        let copy = format!("cp fuzz/seeds/{target}/* target/fuzz-corpus/{target}/");
        for plan in [
            fuzz_plan(&["_fuzz-target", target, "30"]).expect("the fuzz recipe"),
            fuzz_plan(&["fuzz-cmin", target]).expect("the fuzz recipe"),
        ] {
            let sources = plan
                .lines()
                .filter(|line| line.starts_with("cp "))
                .collect::<Vec<_>>();
            assert_eq!(sources, [copy.as_str()]);
        }
    }
}

#[test]
fn the_layout_check_runs_only_the_layout_target_for_fifteen_minutes() {
    assert_eq!(
        fuzz_plan(&["fuzz-layout"]).expect("the fuzz recipe").trim(),
        "just _fuzz-target high_level_layout 900"
    );
    let plan = fuzz_plan(&["_fuzz-target", "high_level_layout", "900"]).expect("the fuzz recipe");
    let command = plan.lines().last().expect("a Cargo command");
    assert!(command.starts_with(&format!(
        "cargo +{} fuzz run high_level_layout ",
        xtask::MIRI_TOOLCHAIN
    )));
    assert!(command.ends_with(" -- -max_total_time=900 -timeout=10"));
}
