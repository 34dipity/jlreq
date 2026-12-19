// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Replay the reviewed Rust parser corpus through the production source reader.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use quote::ToTokens as _;
use xtask::lints::Source;

const PATH: &str = "reviewed/source.rs";
const CORPUS: &str = "../fuzz/corpus/rust_source";
const BOM_SEED: &str = "bom-and-shebang.rs.in";

fn fingerprint(item: &syn::Item) -> (&str, String) {
    if let syn::Item::Const(constant) = item {
        ("const", constant.ident.to_string())
    } else if let syn::Item::Fn(function) = item {
        ("fn", function.sig.ident.to_string())
    } else if let syn::Item::Impl(_) = item {
        ("impl", String::new())
    } else if let syn::Item::Mod(module) = item {
        ("mod", module.ident.to_string())
    } else if let syn::Item::Struct(structure) = item {
        ("struct", structure.ident.to_string())
    } else {
        ("other", String::new())
    }
}

#[test]
fn the_reviewed_rust_source_corpus_replays_and_round_trips() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expectations = reviewed_expectations();
    replay_corpus(root, &expectations)
}

type ExpectedItem<'a> = (&'a str, &'a str);
type ExpectedSource<'a> = (&'a str, bool, &'a [ExpectedItem<'a>]);

fn reviewed_expectations() -> Vec<ExpectedSource<'static>> {
    let mut expectations = vec![
        (BOM_SEED, true, &[("fn", "from_shebang")][..]),
        (
            "comments-and-literals.rs.in",
            true,
            &[("const", "RAW"), ("fn", "literal")][..],
        ),
        (
            "generic-and-groups.rs.in",
            true,
            &[("struct", "Pair"), ("impl", ""), ("mod", "nested")][..],
        ),
        ("invalid-structure.rs.in", false, &[][..]),
        ("unterminated-literal.rs.in", false, &[][..]),
        (
            "unicode.rs.in",
            true,
            &[("const", "UNICODE"), ("fn", "r#match")][..],
        ),
        (
            "style_answer_helpers.rs.txt",
            true,
            &[
                ("other", ""),
                ("struct", "Style"),
                ("struct", "StyleBuilder"),
                ("struct", "StyleError"),
                ("impl", ""),
                ("impl", ""),
                ("impl", ""),
            ][..],
        ),
    ];
    expectations.extend(native_expectations());
    expectations
}

fn native_expectations() -> Vec<ExpectedSource<'static>> {
    vec![
        (
            "native_sum.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_sum_zero.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_sum_unsupported.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_weights.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_weights_zero.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_weights_wrong_input.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_ceiling.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_ceiling_strict.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_ceiling_unsupported.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_step.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_step_sub.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
        (
            "native_step_unsupported.rs.txt",
            true,
            &[("struct", "WeightedLevel"), ("impl", "")][..],
        ),
    ]
}

fn replay_corpus(root: &Path, expectations: &[ExpectedSource<'_>]) -> io::Result<()> {
    let expected: BTreeSet<&str> = expectations.iter().map(|(name, _, _)| *name).collect();
    let present: BTreeSet<String> = fs::read_dir(root.join(CORPUS))?
        .map(|entry| {
            entry?.file_name().into_string().map_err(|name| {
                io::Error::other(format!(
                    "reviewed corpus name is not UTF-8: {}",
                    name.to_str().unwrap_or("<non-UTF-8>")
                ))
            })
        })
        .collect::<io::Result<_>>()?;
    check(
        present.iter().map(String::as_str).collect::<BTreeSet<_>>() == expected,
        CORPUS,
        "reviewed file inventory changed",
    )?;

    for &expected_source in expectations {
        let (name, _, _) = expected_source;
        let text = fs::read_to_string(root.join(CORPUS).join(name))?;
        replay_source(&text, expected_source)?;
        let marked = xtask::syntax::shebang_with_byte_order_mark(&text);
        check(
            name != BOM_SEED || marked.is_some(),
            name,
            "the byte order mark seed must produce a marked shebang source",
        )?;
        if let Some(marked) = marked {
            check(
                marked.strip_prefix('\u{feff}') == Some(text.as_str()),
                name,
                "BOM variant changed the shebang source bytes",
            )?;
            replay_source(&marked, expected_source)?;
            check(
                xtask::syntax::parse_file(&marked).map_err(io::Error::other)?
                    == xtask::syntax::parse_file(&text).map_err(io::Error::other)?,
                name,
                "BOM variant changed the native AST",
            )?;
        }
    }
    Ok(())
}

fn replay_source(text: &str, expected_source: ExpectedSource<'_>) -> io::Result<()> {
    let (name, accepted, expected_items) = expected_source;
    let parsed = Source::parse(PATH, text.to_owned());
    check(parsed.is_ok() == accepted, name, "unexpected parse outcome")?;
    let Ok(source) = parsed else {
        return Ok(());
    };
    check(source.path == PATH, name, "the caller's path changed")?;
    check(source.text == text, name, "the caller's bytes changed")?;
    check(
        source.syntax == xtask::syntax::parse_file(text).map_err(io::Error::other)?,
        name,
        "the native AST changed",
    )?;
    let items: Vec<(&str, String)> = source.syntax.items.iter().map(fingerprint).collect();
    let held: Vec<(&str, &str)> = items
        .iter()
        .map(|(kind, ident)| (*kind, ident.as_str()))
        .collect();
    check(
        held == expected_items,
        name,
        "the reviewed structure changed",
    )?;
    let tokens = source.syntax.to_token_stream().to_string();
    let rendered = source
        .syntax
        .shebang
        .as_ref()
        .map_or_else(|| tokens.clone(), |shebang| format!("{shebang}\n{tokens}"));
    let round_trip = Source::parse(PATH, rendered).map_err(io::Error::other)?;
    check(source.syntax == round_trip.syntax, name, "the AST changed")?;
    check_style_helpers(&source.text, &round_trip.text, name)?;
    let ranges = xtask::syntax::token_ranges(&tokens)
        .map_err(|error| io::Error::other(error.to_string()))?;
    check(!ranges.is_empty(), name, "the source has no tokens")?;
    check(
        ranges
            .iter()
            .all(|range| tokens.get(range.clone()).is_some()),
        name,
        "a token range falls outside UTF-8 boundaries",
    )?;
    Ok(())
}

fn check_style_helpers(source: &str, printed: &str, name: &str) -> io::Result<()> {
    for (expanded, round_trip) in xtask::expand_style_answer_helpers(source)
        .into_iter()
        .zip(xtask::expand_style_answer_helpers(printed))
    {
        let native = xtask::syntax::parse_file(&expanded).map_err(io::Error::other)?;
        let reparsed = xtask::syntax::parse_file(&round_trip).map_err(io::Error::other)?;
        check(
            native == reparsed,
            name,
            "printing changed the Style helper projection",
        )?;
        if name == "style_answer_helpers.rs.txt" {
            check(
                expanded != source,
                name,
                "the reviewed Style helper route was not expanded",
            )?;
        }
    }
    Ok(())
}

fn check(holds: bool, name: &str, message: &str) -> io::Result<()> {
    if holds {
        Ok(())
    } else {
        Err(io::Error::other(format!("{name}: {message}")))
    }
}

#[test]
fn the_reviewed_native_sum_corpus_preserves_translation_and_rejection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, expected) in [
        (
            "native_sum.rs.txt",
            Some("\u{27e8}.capacities, .widen (.deref .capacity)\u{27e9}"),
        ),
        (
            "native_sum_zero.rs.txt",
            Some("\u{27e8}.capacities, .widen (.literalI64 (0))\u{27e9}"),
        ),
        ("native_sum_unsupported.rs.txt", None),
    ] {
        let source =
            fs::read_to_string(root.join(CORPUS).join(name)).expect("reviewed input is readable");
        let translated = xtask::native_sum::translation::translate(&source);
        let expression = match &translated {
            Ok(value) => Some(value.lean_expression()),
            Err(_) => None,
        };
        assert_eq!(expression.as_deref(), expected, "{name}");
        let syntax = xtask::syntax::parse_file(&source).expect("reviewed input parses");
        let rendered = syntax.to_token_stream().to_string();
        assert_eq!(
            translated,
            xtask::native_sum::translation::translate(&rendered),
            "{name}: printing changed semantics"
        );
    }
}

#[test]
fn the_reviewed_weight_corpus_preserves_normalization_and_input_selection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, expected) in [
        (
            "native_weights.rs.txt",
            Some(
                "\u{27e8}.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 (1)))\u{27e9}",
            ),
        ),
        (
            "native_weights_zero.rs.txt",
            Some(
                "\u{27e8}.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 (0)))\u{27e9}",
            ),
        ),
        ("native_weights_wrong_input.rs.txt", None),
    ] {
        let source =
            fs::read_to_string(root.join(CORPUS).join(name)).expect("reviewed input is readable");
        let translated = xtask::native_sum::translation::translate_denominator(&source);
        let expression = match &translated {
            Ok(value) => Some(value.lean_expression()),
            Err(_) => None,
        };
        assert_eq!(expression.as_deref(), expected, "{name}");
        let syntax = xtask::syntax::parse_file(&source).expect("reviewed input parses");
        assert_eq!(
            translated,
            xtask::native_sum::translation::translate_denominator(
                &syntax.to_token_stream().to_string()
            ),
            "{name}: printing changed normalization"
        );
    }
}

#[test]
fn the_reviewed_ceiling_corpus_preserves_comparison_and_rejection() {
    const OPERANDS: &str = "(.satMul (.widen64 .capacity) (.denominator)) (.satMul (.numerator) (.widen32 (.max32 (.weight) (.literalI32 (1)))))";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, operator) in [
        ("native_ceiling.rs.txt", Some(".lessEqual")),
        ("native_ceiling_strict.rs.txt", Some(".less")),
        ("native_ceiling_unsupported.rs.txt", None),
    ] {
        let source =
            fs::read_to_string(root.join(CORPUS).join(name)).expect("reviewed input is readable");
        let translated = xtask::native_sum::comparison::translate(&source);
        let expression = match &translated {
            Ok(value) => Some(value.lean_expression()),
            Err(_) => None,
        };
        let expected = operator.map(|operator| format!("{operator} {OPERANDS}"));
        assert_eq!(expression, expected, "{name}");
        let syntax = xtask::syntax::parse_file(&source).expect("reviewed input parses");
        assert_eq!(
            translated,
            xtask::native_sum::comparison::translate(&syntax.to_token_stream().to_string()),
            "{name}: printing changed the comparison"
        );
    }
}

#[test]
fn the_reviewed_step_corpus_preserves_faults_and_rejection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let normal_source = fs::read_to_string(root.join(CORPUS).join("native_step.rs.txt"))
        .expect("the reviewed transition is readable");
    let altered_source = fs::read_to_string(root.join(CORPUS).join("native_step_sub.rs.txt"))
        .expect("the reviewed fault is readable");
    let normal = xtask::native_sum::step::translate(&normal_source)
        .expect("the reviewed transition is supported");
    let altered = xtask::native_sum::step::translate(&altered_source)
        .expect("the reviewed subtraction fault remains supported");
    assert_ne!(normal, altered);
    assert_ne!(normal.lean_expression(), altered.lean_expression());

    let unsupported_source =
        fs::read_to_string(root.join(CORPUS).join("native_step_unsupported.rs.txt"))
            .expect("the reviewed unsupported operation is readable");
    let error = xtask::native_sum::step::translate(&unsupported_source)
        .expect_err("wrapping arithmetic is outside the transition fragment");
    assert_eq!(
        error,
        xtask::native_sum::translation::TranslationError::Unsupported(
            "unsupported saturating operation"
        )
    );
    for source in [&normal_source, &altered_source, &unsupported_source] {
        let syntax = xtask::syntax::parse_file(source).expect("the reviewed transition parses");
        assert_eq!(
            xtask::native_sum::step::translate(source),
            xtask::native_sum::step::translate(&syntax.to_token_stream().to_string()),
            "printing changed the source-derived transition"
        );
    }
}
