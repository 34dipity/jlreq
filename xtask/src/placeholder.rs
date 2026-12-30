// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `placeholder` gate.
//!
//! Rejects `todo!`, `unimplemented!`, `#[allow(` and `#[expect(` in the sources of the layout core.
//! The hole it closes is measured rather than theoretical: a function body of `todo!()` draws no diagnostic from rustc or Clippy under this workspace's configuration,
//! so an unwritten answer compiles, formats, lints and ships.
//! Every other gate here asks whether the code says the right thing; this one asks whether it says anything at all.
//!
//! The second half is the first non-negotiable rule in `CONTRIBUTING.md` — no `allow` and no `ignore` — which until now was held by review alone.
//! A suppression is caught wherever the attribute path is written, `cfg_attr` included, because what matters is the silenced finding rather than its spelling.
//!
//! Comments and literals are blanked before the scan, so prose naming a forbidden construct is not one and a string holding `"todo!()"` is data.
//! Blanking keeps the line breaks, so a finding names the line it is written on.
//!
//! See `docs/design/api-spine.md` and `CONTRIBUTING.md`.

use std::fs;
use std::io;

use crate::shared::{self, Gate};

/// The `placeholder` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "placeholder",
    purpose: concat!(
        "the layout core contains no unwritten body ",
        "and no suppressed lint"
    ),
    reference: "docs/design/api-spine.md and CONTRIBUTING.md",
    run,
};

fn run(_arguments: &[String]) -> io::Result<Vec<String>> {
    check()
}

/// Inspect the core even when the repository contains no other Rust sources.
pub(crate) fn check() -> io::Result<Vec<String>> {
    report(survey()?)
}

fn report(survey: Survey) -> io::Result<Vec<String>> {
    if survey.crates == 0 || survey.files == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the core lint check found no sources",
        ));
    }
    println!(
        "lints: examined {} source file(s) in {} core crate(s)",
        survey.files, survey.crates
    );
    Ok(survey.violations)
}

/// Why a deferred body may not appear in the layout core.
const DEFERRED: &str = "a rule is written or it is absent, never deferred; rustc and Clippy \
                        report nothing for an unwritten body, so it passes every other gate \
                        here";

/// Why a suppressed lint may not appear in the layout core.
const SUPPRESSED: &str = "every gate is strict on purpose; make the code pass instead of \
                          silencing the finding, or change the shared configuration and say \
                          why (CONTRIBUTING.md)";

/// One construct the layout core may not contain.
///
/// The same shape serves both halves of the gate: a macro name looked for ahead of a delimiter, and an attribute path looked for inside an attribute.
#[derive(Debug)]
struct Forbidden {
    /// The identifier to look for, matched as a whole token.
    token: &'static str,
    /// How the report names the construct, as a noun phrase.
    construct: &'static str,
    /// Why the layout core may not contain it.
    because: &'static str,
}

/// The macros that stand in for an answer that was never written.
const PLACEHOLDERS: &[Forbidden] = &[
    Forbidden {
        token: "todo",
        construct: "a `todo!` body",
        because: DEFERRED,
    },
    Forbidden {
        token: "unimplemented",
        construct: "an `unimplemented!` body",
        because: DEFERRED,
    },
];

/// The attribute paths that turn a finding off.
const SUPPRESSIONS: &[Forbidden] = &[
    Forbidden {
        token: "allow",
        construct: "an `allow` attribute",
        because: SUPPRESSED,
    },
    Forbidden {
        token: "expect",
        construct: "an `expect` attribute",
        because: SUPPRESSED,
    },
];

/// One forbidden construct, located in the source it was written in.
#[derive(Debug, PartialEq, Eq)]
struct Finding {
    /// The one-based line the construct is written on.
    line: usize,
    /// How the report names the construct.
    construct: &'static str,
    /// Why the layout core may not contain it.
    because: &'static str,
}

/// What one run of the gate looked at and what it objected to.
#[derive(Debug)]
struct Survey {
    /// How many core crates were read.
    crates: usize,
    /// How many source files were read.
    files: usize,
    /// One message per violation, in the order the sources were read.
    violations: Vec<String>,
}

/// Read every core source and record both the extent of the scan and its findings.
///
/// Build output is skipped: a crate-local `target` directory holds generated sources that nobody can fix, and a finding a contributor cannot act on is worse than no finding.
fn survey() -> io::Result<Survey> {
    let core = shared::core_crates()?;
    let mut survey = Survey {
        crates: core.len(),
        files: 0,
        violations: Vec::new(),
    };
    for each in &core {
        let build_output = each.directory.join("target");
        for source in shared::rust_sources(&each.directory)? {
            if source.starts_with(&build_output) {
                continue;
            }
            survey.files = survey
                .files
                .checked_add(1)
                .ok_or_else(|| io::Error::other("source file count overflow"))?;
            let name = shared::repository_path(&source, &each.directory)?;
            for finding in findings(&fs::read_to_string(&source)?)? {
                survey.violations.push(message(&each.name, &name, &finding));
            }
        }
    }
    Ok(survey)
}

/// Word one finding as the line the gate prints.
///
/// Written once, and here rather than inline, so that the sentence a contributor reads is a thing this module tests rather than a thing it happens to produce.
fn message(crate_name: &str, source: &str, finding: &Finding) -> String {
    format!(
        "{crate_name}: {source}:{line} has {construct}; {because}",
        line = finding.line,
        construct = finding.construct,
        because = finding.because
    )
}

/// Every forbidden construct in one source file, in line order.
fn findings(source: &str) -> io::Result<Vec<Finding>> {
    let code = crate::syntax::code_skeleton(source)?;
    let mut found = placeholder_findings(&code);
    found.extend(suppression_findings(&code));
    found.sort_by_key(|finding| finding.line);
    Ok(found)
}

/// Find the placeholder macros: a whole-token name, `!`, and an opening delimiter.
///
/// The delimiter is what separates `todo!()` from a variable compared with `todo != 0`, and requiring the `!` to touch the name is what separates it from a variable named `todo`.
fn placeholder_findings(code: &str) -> Vec<Finding> {
    let mut found = Vec::new();
    for forbidden in PLACEHOLDERS {
        for (offset, after) in token_occurrences(code, forbidden.token) {
            if is_macro_invocation(after) {
                found.push(Finding {
                    line: line_of(code, offset),
                    construct: forbidden.construct,
                    because: forbidden.because,
                });
            }
        }
    }
    found
}

/// Find the suppression attributes, at any depth inside an attribute.
///
/// Searching the whole body of the attribute rather than only its head is what makes `#[cfg_attr(test, allow(dead_code))]` a finding, and confining the search to an attribute body is what keeps `value.expect("present")` from being one.
fn suppression_findings(code: &str) -> Vec<Finding> {
    let mut found = Vec::new();
    for (hash, _) in code.match_indices('#') {
        let Some(open) = attribute_body_start(code, hash) else {
            continue;
        };
        let Some(close) = matching_bracket(code, open) else {
            continue;
        };
        let Some(start) = open.checked_add(1) else {
            continue;
        };
        let body = code.get(start..close).unwrap_or_default();
        for forbidden in SUPPRESSIONS {
            for (offset, after) in token_occurrences(body, forbidden.token) {
                if after.trim_start().starts_with('(') {
                    let Some(position) = start.checked_add(offset) else {
                        continue;
                    };
                    found.push(Finding {
                        line: line_of(code, position),
                        construct: forbidden.construct,
                        because: forbidden.because,
                    });
                }
            }
        }
    }
    found
}

/// The byte offset of every occurrence of `needle` in `code` that is a whole token.
///
/// A token boundary on both sides, so `todo_later` and `retodo` are their own names, while `core::todo` still names the macro.
fn token_occurrences<'a>(code: &'a str, needle: &str) -> Vec<(usize, &'a str)> {
    code.match_indices(needle)
        .filter_map(|(offset, _)| {
            let (before, tail) = code.split_at_checked(offset)?;
            let after = tail.strip_prefix(needle)?;
            (!before.chars().next_back().is_some_and(is_identifier_char)
                && !after.chars().next().is_some_and(is_identifier_char))
            .then_some((offset, after))
        })
        .collect()
}

/// Whether the text following an identifier turns it into a macro invocation.
fn is_macro_invocation(after: &str) -> bool {
    let Some(rest) = after.strip_prefix('!') else {
        return false;
    };
    rest.trim_start().starts_with(['(', '[', '{'])
}

/// The offset of the `[` opening an attribute that starts at the `#` at `hash`.
///
/// Accepts the inner form `#![..]` as well as the outer one, because an inner attribute at the crate root is the widest suppression there is.
fn attribute_body_start(code: &str, hash: usize) -> Option<usize> {
    let after = code.get(hash.checked_add(1)?..)?.trim_start();
    let after = after.strip_prefix('!').unwrap_or(after).trim_start();
    if !after.starts_with('[') {
        return None;
    }
    code.len().checked_sub(after.len())
}

/// The offset of the `]` closing the `[` at `open`.
fn matching_bracket(code: &str, open: usize) -> Option<usize> {
    let mut depth: usize = 0;
    for (offset, character) in code.get(open..)?.char_indices() {
        match character {
            '[' => depth = depth.checked_add(1)?,
            ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return open.checked_add(offset);
                }
            },
            _ => {},
        }
    }
    None
}

/// The one-based line a byte offset falls on.
fn line_of(code: &str, offset: usize) -> usize {
    code.get(..offset).unwrap_or(code).split('\n').count()
}

/// Whether a character can appear inside an identifier.
fn is_identifier_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
mod tests {
    use super::{message, survey};
    use crate::syntax::fixture_code as without_prose;

    fn findings(source: &str) -> Vec<super::Finding> {
        super::findings(source).expect("the fixture lexes")
    }

    /// The constructs a fixture is found to contain, in line order.
    fn constructs(source: &str) -> Vec<&'static str> {
        findings(source)
            .into_iter()
            .map(|finding| finding.construct)
            .collect()
    }

    /// The lines a fixture's findings sit on, in order.
    fn lines(source: &str) -> Vec<usize> {
        findings(source)
            .into_iter()
            .map(|finding| finding.line)
            .collect()
    }

    #[test]
    fn an_unwritten_body_is_a_violation() {
        let source = "pub fn advance() -> Em {\n    todo!()\n}\n";
        assert_eq!(constructs(source), ["a `todo!` body"]);
        assert_eq!(lines(source), [2]);
    }

    #[test]
    fn an_unimplemented_body_is_a_violation() {
        let source = "pub fn advance() -> Em {\n    unimplemented!(\"M1\")\n}\n";
        assert_eq!(constructs(source), ["an `unimplemented!` body"]);
        assert_eq!(lines(source), [2]);
    }

    #[test]
    fn a_placeholder_is_found_behind_any_delimiter_and_behind_a_path() {
        assert_eq!(constructs("todo![];"), ["a `todo!` body"]);
        assert_eq!(constructs("todo! {};"), ["a `todo!` body"]);
        assert_eq!(constructs("core::todo!();"), ["a `todo!` body"]);
    }

    #[test]
    fn prose_naming_a_forbidden_construct_is_not_a_violation() {
        let source = concat!(
            "//! A class is never left as todo!() or #[allow(dead_code)].\n",
            "/// Callers reaching for todo!() should read CONTRIBUTING.md.\n",
            "pub fn advance() {} // not #[expect(clippy::pedantic)] either\n"
        );
        assert!(
            constructs(source).is_empty(),
            "found {:?}",
            findings(source)
        );
    }

    #[test]
    fn a_block_comment_naming_a_forbidden_construct_is_not_a_violation() {
        let source = concat!(
            "/* todo!() */\n",
            "/* outer /* nested todo!() */ still a comment #[allow(x)] */\n",
            "pub fn advance() {}\n"
        );
        assert!(
            constructs(source).is_empty(),
            "found {:?}",
            findings(source)
        );
    }

    #[test]
    fn a_literal_naming_a_forbidden_construct_is_not_a_violation() {
        assert_eq!(
            constructs("const M: &str = \"todo!()\";"),
            Vec::<&str>::new()
        );
        assert_eq!(
            constructs("const M: &str = r#\"#[allow(x)] todo!()\"#;"),
            Vec::<&str>::new()
        );
        assert_eq!(
            constructs("const M: &str = \"a \\\" todo!() b\";"),
            Vec::<&str>::new()
        );
        assert_eq!(
            constructs("const M: &[u8] = br\"todo!()\";"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn code_around_stripped_prose_is_still_checked() {
        let source = "/* note */ todo!(); // and a note after it\n";
        assert_eq!(constructs(source), ["a `todo!` body"]);
        assert_eq!(lines(source), [1]);
    }

    #[test]
    fn stripping_prose_does_not_join_the_tokens_either_side_of_it() {
        let source = "to/* split */do!();";
        let code = without_prose(source);
        assert_eq!(code.len(), source.len(), "blanked, not removed: {code:?}");
        assert!(!code.contains("todo"), "{code:?}");
        assert_eq!(constructs(source), Vec::<&str>::new());
    }

    #[test]
    fn literal_prefixes_are_not_identifiers_and_code_keeps_its_byte_offsets() {
        let source =
            "b'x' br#\"/*\"# c\"a\" cr#\"//\"# \"日本語\"\n/** 文 */ pub fn visible<'a>() {}";
        let code = without_prose(source);
        assert_eq!(code.split_whitespace().next(), Some("pub"));
        assert_eq!(code.find("visible"), source.find("visible"));
        assert_eq!(code.lines().count(), source.lines().count());
        assert!(code.contains("visible<'a>"));
    }

    #[test]
    fn blanking_keeps_every_line_break() {
        let source = "/*\n a\n b\n*/\nlet text = \"x\ny\";\n";
        assert_eq!(
            without_prose(source).lines().count(),
            source.lines().count()
        );
    }

    #[test]
    fn an_allow_attribute_is_a_violation() {
        let source = "#[allow(dead_code)]\npub fn advance() {}\n";
        assert_eq!(constructs(source), ["an `allow` attribute"]);
        assert_eq!(lines(source), [1]);
    }

    #[test]
    fn an_expect_attribute_is_a_violation() {
        let source = "#[expect(clippy::pedantic)]\npub fn advance() {}\n";
        assert_eq!(constructs(source), ["an `expect` attribute"]);
    }

    #[test]
    fn an_inner_attribute_suppression_is_a_violation() {
        assert_eq!(
            constructs("#![allow(missing_docs)]\n"),
            ["an `allow` attribute"]
        );
        assert_eq!(
            constructs("# ! [ allow(missing_docs) ]\n"),
            ["an `allow` attribute"]
        );
    }

    #[test]
    fn a_suppression_wrapped_in_cfg_attr_is_a_violation() {
        let source = "#[cfg_attr(test, allow(dead_code))]\npub fn advance() {}\n";
        assert_eq!(constructs(source), ["an `allow` attribute"]);
    }

    #[test]
    fn an_attribute_spanning_lines_is_reported_where_the_suppression_is_written() {
        let source = "#[\n    allow(dead_code)\n]\npub fn advance() {}\n";
        assert_eq!(lines(source), [2]);
    }

    #[test]
    fn an_ordinary_attribute_is_not_a_violation() {
        let source = concat!(
            "#[derive(Debug, Clone, Copy)]\n",
            "#[non_exhaustive]\n",
            "#[must_use]\n",
            "#[cfg(test)]\n",
            "#[should_panic(expected = \"allow\")]\n",
            "#[doc(alias = \"expect(\")]\n",
            "pub struct Em(i32);\n"
        );
        assert!(
            constructs(source).is_empty(),
            "found {:?}",
            findings(source)
        );
    }

    #[test]
    fn a_method_named_expect_is_not_an_attribute() {
        let source = "let value = candidate.expect(\"present\");\nlet other = allow(x);\n";
        assert!(
            constructs(source).is_empty(),
            "found {:?}",
            findings(source)
        );
    }

    #[test]
    fn an_identifier_containing_a_forbidden_name_is_not_a_violation() {
        let source = concat!(
            "let todo_count = 0;\n",
            "let retodo = 0;\n",
            "not_todo!();\n",
            "todo_later!();\n",
            "unimplemented_yet!();\n"
        );
        assert!(
            constructs(source).is_empty(),
            "found {:?}",
            findings(source)
        );
    }

    #[test]
    fn a_comparison_is_not_a_macro_call() {
        assert_eq!(constructs("if todo != 0 {}"), Vec::<&str>::new());
        assert_eq!(constructs("if todo!= 0 {}"), Vec::<&str>::new());
        assert_eq!(constructs("let flag = !todo;"), Vec::<&str>::new());
    }

    #[test]
    fn a_character_literal_holding_a_quote_does_not_hide_the_code_after_it() {
        let source = "let quote = '\"';\ntodo!();\n";
        assert_eq!(constructs(source), ["a `todo!` body"]);
        assert_eq!(lines(source), [2]);
    }

    #[test]
    fn an_escaped_character_literal_does_not_hide_the_code_after_it() {
        let source = "let tick = '\\'';\nlet nul = '\\u{0}';\ntodo!();\n";
        assert_eq!(lines(source), [3]);
    }

    #[test]
    fn a_lifetime_is_not_a_character_literal() {
        let source = "pub fn name<'a>(text: &'a str) -> &'a str {\n    todo!()\n}\n";
        assert_eq!(constructs(source), ["a `todo!` body"]);
        assert_eq!(lines(source), [2]);
    }

    #[test]
    fn every_violation_is_reported_and_in_line_order() {
        let source = concat!(
            "#[allow(dead_code)]\n",
            "pub fn one() -> Em {\n",
            "    todo!()\n",
            "}\n",
            "#[expect(clippy::pedantic)]\n",
            "pub fn two() -> Em {\n",
            "    unimplemented!()\n",
            "}\n"
        );
        assert_eq!(
            constructs(source),
            [
                "an `allow` attribute",
                "a `todo!` body",
                "an `expect` attribute",
                "an `unimplemented!` body",
            ]
        );
        assert_eq!(lines(source), [1, 3, 5, 7]);
    }

    #[test]
    fn a_clean_source_is_not_a_violation() {
        let source = concat!(
            "//! A class determination.\n",
            "#![no_std]\n",
            "\n",
            "/// The advance of one em.\n",
            "pub const fn advance() -> i32 {\n",
            "    1\n",
            "}\n"
        );
        assert!(
            constructs(source).is_empty(),
            "found {:?}",
            findings(source)
        );
    }

    #[test]
    fn a_violation_names_the_crate_the_file_the_line_and_the_reason() {
        let source = "pub fn advance() -> Em {\n    todo!()\n}\n";
        let finding = findings(source).pop().expect("the body is unwritten");
        let reported = message("jlreq-line", "src/adjust.rs", &finding);
        assert!(
            reported.starts_with("jlreq-line: src/adjust.rs:2 has a `todo!` body; "),
            "{reported}"
        );
        assert!(reported.contains("never deferred"), "{reported}");
    }

    #[test]
    fn the_core_scan_must_read_sources_before_reporting_success() {
        for (crates, files) in [(0, 0), (1, 0)] {
            let empty = super::Survey {
                crates,
                files,
                violations: Vec::new(),
            };
            let error = super::report(empty).expect_err("no sources");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        }
        let checked = super::Survey {
            crates: 1,
            files: 2,
            violations: vec![String::from("unfinished function")],
        };
        assert_eq!(
            super::report(checked).expect("two sources"),
            ["unfinished function"]
        );
    }

    #[test]
    fn the_gate_reads_the_core_and_finds_nothing_to_object_to() {
        let survey = survey().expect("the workspace manifest and sources are readable");
        assert!(survey.crates > 0, "the core has crates to examine");
        assert!(
            survey.files > 0,
            "the core has sources to examine; a gate that reads nothing proves nothing"
        );
        assert!(
            survey.violations.is_empty(),
            "run `just lints`: {violations:?}",
            violations = survey.violations
        );
    }
}
