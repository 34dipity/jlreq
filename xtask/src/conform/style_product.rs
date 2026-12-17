// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the exhaustive test's literal choices with the published inventory.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use syn::{Expr, Item, Lit};

pub(super) type Questions = BTreeMap<String, BTreeSet<String>>;

fn exclusions(question: &str, ordinal: &str) -> String {
    if question != "kinsoku.level" {
        return String::new();
    }
    [
        ("kinsoku.grouped_numeral_before_western", "breakable"),
        ("kinsoku.relaxation_mechanism", "reclassify"),
    ]
    .map(|(other, choice)| format!("very-strict|{other}|{choice}|{ordinal}"))
    .join(";")
}

pub(super) fn inventory(source: &str, path: &Path) -> io::Result<Questions> {
    let rows = super::inventory_rows(source, &["question", "permits", "excludes", "rule"], path)?;
    let mut questions = Questions::new();
    for row in rows {
        let [question, permits, excludes, ordinal] = row.as_slice() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "missing style answers",
            ));
        };
        let expected = exclusions(question, ordinal);
        if *excludes != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{question}: expected ordered exclusions {expected:?}, got {excludes:?}"),
            ));
        }
        let values: BTreeSet<_> = permits.split_whitespace().map(str::to_owned).collect();
        if values.is_empty()
            || values.len() != permits.split_whitespace().count()
            || questions.insert(question.clone(), values).is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{question}: empty or repeated style choice"),
            ));
        }
    }
    Ok(questions)
}

fn literal(expression: &Expr) -> Option<String> {
    let Expr::Lit(node) = expression else {
        return None;
    };
    let Lit::Str(text) = &node.lit else {
        return None;
    };
    Some(text.value())
}

fn answers(array: &syn::ExprArray) -> Option<Questions> {
    let mut map = Questions::new();
    for entry in &array.elems {
        let Expr::Tuple(pair) = entry else {
            return None;
        };
        let name = literal(pair.elems.first()?)?;
        let Expr::Reference(values) = pair.elems.last()? else {
            return None;
        };
        let Expr::Array(choices) = values.expr.as_ref() else {
            return None;
        };
        let set = choices
            .elems
            .iter()
            .map(literal)
            .collect::<Option<BTreeSet<_>>>()?;
        if pair.elems.len() != 2
            || choices.elems.is_empty()
            || set.len() != choices.elems.len()
            || map.insert(name, set).is_some()
        {
            return None;
        }
    }
    Some(map)
}

fn product(file: &syn::File) -> Option<Questions> {
    let module = file.items.iter().find_map(|item| {
        let Item::Mod(module) = item else {
            return None;
        };
        (module.ident == "tests").then_some(module)
    })?;
    let (_, items) = module.content.as_ref()?;
    let constant = items.iter().find_map(|item| {
        let Item::Const(constant) = item else {
            return None;
        };
        (constant.ident == "EVERY_ANSWER").then_some(constant)
    })?;
    let Expr::Array(array) = constant.expr.as_ref() else {
        return None;
    };
    answers(array)
}

pub(super) fn check(inventory: Option<&Questions>) -> Vec<String> {
    let Some(expected) = inventory else {
        return vec!["missing style question inventory".into()];
    };
    let source = include_str!("../../../crates/jlreq-core/src/style.rs");
    let file = match crate::syntax::parse_file(source) {
        Ok(file) => file,
        Err(error) => return vec![format!("cannot read style choices: {error}")],
    };
    let Some(mut measured) = product(&file) else {
        return vec!["invalid or duplicate question or answer in EVERY_ANSWER".into()];
    };
    let mut issues = Vec::new();
    for (question, choices) in expected {
        let actual = measured.remove(question);
        if actual.as_ref() != Some(choices) {
            issues.push(format!(
                "style product {question}: expected {choices:?}, got {actual:?}"
            ));
        }
    }
    issues.extend(
        measured
            .keys()
            .map(|question| format!("extra style question {question}")),
    );
    issues
}

#[cfg(test)]
mod tests {
    use super::{Path, inventory};

    #[test]
    fn equal_counts_cannot_hide_a_duplicate_answer_or_reversed_exclusion() {
        let path = Path::new(super::super::QUESTIONS_INVENTORY);
        let source = include_str!("../../../spec/derived/questions.tsv");
        let exclusions = "very-strict|kinsoku.grouped_numeral_before_western|breakable|50;very-strict|kinsoku.relaxation_mechanism|reclassify|50";
        let (first, second) = exclusions.split_once(';').expect("two exclusions");
        for changed in [
            source.replace(exclusions, &format!("{second};{first}")),
            source.replace(exclusions, first),
            source.replace("table-3 table-4 table-5", "table-3 table-4 table-5 table-5"),
            source.replace("ruby.overhang_indent\t", "ruby.overhang_kana\t"),
        ] {
            assert_ne!(changed, source);
            assert!(
                inventory(&changed, path).is_err(),
                "the style domain silently changed"
            );
        }
    }
}
