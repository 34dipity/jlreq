// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the public surface that `docs/public-api.toml` promises.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use super::source::invalid;
use crate::shared::{array_header, before_comment, quoted_values};

/// The contract, as its messages name it.
pub(super) const FILE: &str = "docs/public-api.toml";

/// The names that each public module exports.
pub(super) type Modules = BTreeMap<String, BTreeSet<String>>;

/// The public enum that answers each question of the specification, and its number of answers.
pub(super) type Choices = BTreeMap<String, (String, usize)>;

/// The source text of each value in one table.
type Values<'a> = BTreeMap<&'a str, String>;

/// Every table under the headers `name`, or the keys above all headers for an empty name.
fn tables<'a>(text: &'a str, name: &str) -> Vec<Values<'a>> {
    let mut found = vec![("", Values::new())];
    let mut open = None;
    for line in text.lines().map(before_comment).map(str::trim) {
        if let Some(header) = array_header(line) {
            found.push((header, Values::new()));
            open = None;
        } else if let Some((_, values)) = found.last_mut()
            && let Some((key, part)) = open.map_or_else(
                || line.split_once('=').map(|(key, part)| (key.trim(), part)),
                |key| Some((key, line)),
            )
        {
            let value = values.entry(key).or_default();
            value.push_str(part);
            open = (value.contains('[') && !value.contains(']')).then_some(key);
        }
    }
    found.retain(|(header, _)| *header == name);
    found.into_iter().map(|(_, values)| values).collect()
}

fn strings(values: &Values<'_>, key: &str) -> Vec<String> {
    let text = values.get(key).map_or("", String::as_str);
    quoted_values(text).into_iter().map(str::to_owned).collect()
}

/// The modules of a contract, each listed once with at least one item.
pub(super) fn modules(text: &str) -> io::Result<Modules> {
    let mut modules = Modules::new();
    for values in tables(text, "module") {
        let (paths, items) = (strings(&values, "path"), strings(&values, "items"));
        let [path] = paths.as_slice() else {
            return Err(invalid("a `[[module]]` entry has no single `path`"));
        };
        if items.is_empty() {
            return Err(invalid(format!("the module `{path}` lists no items")));
        }
        if modules
            .insert(path.clone(), items.into_iter().collect())
            .is_some()
        {
            return Err(invalid(format!("the module `{path}` has two entries")));
        }
    }
    if modules.is_empty() {
        return Err(invalid("the contract lists no `[[module]]`"));
    }
    Ok(modules)
}

/// The traits that no adopter can implement.
pub(super) fn sealed(text: &str) -> Vec<String> {
    tables(text, "")
        .iter()
        .flat_map(|values| strings(values, "sealed"))
        .collect()
}

/// The answers of a contract, each question listed once.
pub(super) fn choices(text: &str) -> io::Result<Choices> {
    let mut choices = Choices::new();
    for values in tables(text, "style_choice") {
        let (questions, types) = (strings(&values, "question"), strings(&values, "type"));
        let count = values.get("count").map(|count| count.trim().parse());
        let ([question], [answers], Some(Ok(count))) = (&*questions, &*types, count) else {
            return Err(invalid(
                "a `[[style_choice]]` entry needs a `question`, a `type`, and a `count`",
            ));
        };
        if choices
            .insert(question.clone(), (answers.clone(), count))
            .is_some()
        {
            return Err(invalid(format!("the question `{question}` has two types")));
        }
    }
    if choices.is_empty() {
        return Err(invalid("the contract lists no `[[style_choice]]`"));
    }
    Ok(choices)
}

#[cfg(test)]
mod tests {
    use super::modules;

    #[test]
    fn a_module_lists_its_items_on_one_line_or_many() {
        let module =
            "[[module]]\npath = \"jlreq\" # the facade\nitems = [\n  \"Style\",\n  \"trace\",\n]\n";
        let others = "[[module]]\npath = \"jlreq::trace\"\nitems = [\"Trace\"]\n[[style_choice]]\n";
        let read = modules(&format!("closed = []\n{module}{others}")).expect("a contract");
        let counts: Vec<_> = read
            .iter()
            .map(|(path, items)| (path.as_str(), items.len()))
            .collect();
        assert_eq!(counts, [("jlreq", 2), ("jlreq::trace", 1)]);
        for broken in [
            "",
            "[[module]]\nitems = [\"Style\"]\n",
            "[[module]]\npath = \"jlreq\"\n",
            &module.repeat(2),
        ] {
            modules(broken).expect_err(broken);
        }
    }

    #[test]
    fn a_question_maps_to_one_counted_type() {
        let choice =
            "[[style_choice]]\nquestion = \"kinsoku.level\"\ntype = \"Level\"\ncount = 4\n";
        let text = format!("sealed = [\"jlreq_core::axis::Axis\"]\n{choice}");
        assert_eq!(super::sealed(&text), ["jlreq_core::axis::Axis"]);
        let read = super::choices(&text).expect("a contract");
        let recorded = ("Level".to_owned(), 4);
        assert_eq!(read.get("kinsoku.level"), Some(&recorded));
        for broken in [
            "",
            &choice.replace("count = 4\n", ""),
            &choice.replace('4', "\"four\""),
            &choice.repeat(2),
        ] {
            super::choices(broken).expect_err(broken);
        }
    }
}
