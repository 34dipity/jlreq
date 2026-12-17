// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the exhaustive test's literal choices with the published inventory.

use std::collections::{BTreeMap, BTreeSet};

use syn::{Expr, Item, Lit};

type Questions = BTreeMap<String, BTreeSet<String>>;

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
    let module = file.items.iter().find_map(|item| match item {
        Item::Mod(module) if module.ident == "tests" => Some(module),
        _ => None,
    })?;
    let (_, items) = module.content.as_ref()?;
    let constant = items.iter().find_map(|item| match item {
        Item::Const(constant) if constant.ident == "EVERY_ANSWER" => Some(constant),
        _ => None,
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
