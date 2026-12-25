// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the public surface that `docs/public-api.toml` promises.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use super::source::invalid;
use crate::shared::{array_header, before_comment, quoted_values};

/// The names that each public module exports.
pub(super) type Modules = BTreeMap<String, BTreeSet<String>>;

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
}
