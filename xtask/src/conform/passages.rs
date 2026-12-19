// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match every reading to a distinct passage in the bilingual snapshot.

use std::{collections::BTreeMap, io, path::Path};

use crate::generate::sha256;
use crate::inventory::{PASSAGES, RULES};

use super::read_if_present;

pub(crate) const ROLES: &str = "docs/design/passage-roles.tsv";
const HTML: &str = "spec/snapshot/index.html";
const EDITION: &str = "cfb1def5bf1594d59080a26d8d03c2670bb3116490ab57ef6e131b166a7c832f";
const HEADER: &str = "address\tkind\tanchor\tfirst\tlast\tparent\trule\ten\tja";

struct Passage<'a> {
    key: [&'a str; 5],
    japanese: &'a str,
}

impl<'a> Passage<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let fields: Vec<_> = line.split('\t').collect();
        let &[address, kind, anchor, first, last, _, japanese, _] = fields.as_slice() else {
            return None;
        };
        Some(Self {
            key: [address, kind, anchor, first, last],
            japanese,
        })
    }

    fn roles<'b>(&self, reading: &'b str, parent: &str, rule: &str) -> Option<[&'b str; 2]> {
        let fields: Vec<_> = reading.split('\t').collect();
        let &[_, _, _, _, _, enclosing, assigned, en, ja] = fields.as_slice() else {
            return None;
        };
        (!fields.contains(&"")
            && fields.get(..5) == Some(&self.key)
            && (enclosing, assigned) == (parent, rule))
            .then_some([en, ja])
    }

    fn complete(&self, lines: &[&str], [en, ja]: [&str; 2]) -> bool {
        let [address, kind, _, first, last] = self.key;
        match kind {
            "paragraph" => {
                paragraph(lines, first, last).is_some_and(|[a, b]| spans(en, a) && spans(ja, b))
            },
            "english" => (en, ja) == ("reference", "-"),
            "japanese" => (en, ja) == ("-", "caption"),
            "note" | "item" | "example" => en == kind && ja == kind,
            "table" => {
                let tag = match address {
                    "3.1.9" => "alternative",
                    _ if address.starts_with("A.") => "class-map",
                    _ => "example",
                };
                en == tag && ja == tag
            },
            "figure" => {
                matches!(en, "illustration" | "comparison" | "counterexample")
                    && ja == if self.japanese == "-" { "-" } else { en }
            },
            _ => false,
        }
    }

    fn label(&self) -> String {
        let [address, kind, anchor, first, last] = self.key;
        format!("{address} {kind} {anchor} {first}-{last}")
    }
}

fn rows(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

pub(super) fn check(root: &Path) -> io::Result<Vec<String>> {
    let Some(index) = read_if_present(&root.join(PASSAGES.output))? else {
        return Ok(vec![format!(
            "missing passage inventory {}",
            PASSAGES.output
        )]);
    };
    let Some(roles) = read_if_present(&root.join(ROLES))? else {
        return Ok(vec![format!("missing passage roles {ROLES}")]);
    };
    let snapshot = read_if_present(&root.join(HTML))?;
    let mut errors = compare(&index, &roles, snapshot.as_deref());
    let Some(html) = snapshot else {
        errors.push(format!("missing snapshot {HTML}"));
        return Ok(errors);
    };
    if sha256(html.as_bytes()) != EDITION {
        errors.push(format!("{HTML} changed since the review of {ROLES}"));
        return Ok(errors);
    }
    let Some(statements) = read_if_present(&root.join(RULES.output))? else {
        errors.push(format!("missing inventory {}", RULES.output));
        return Ok(errors);
    };
    errors.extend(inventory_errors(
        std::slice::from_ref(&html),
        &index,
        &statements,
    ));
    Ok(errors)
}

fn paragraph(lines: &[&str], first: &str, last: &str) -> Option<[usize; 2]> {
    let (Ok(start), Ok(end)) = (first.parse::<usize>(), last.parse::<usize>()) else {
        return None;
    };
    let fragment = lines.get(start.checked_sub(1)?..end)?.join(" ");
    let mut parts = fragment.split("</p>");
    let (_, english) = parts.next()?.split_once("<p ")?;
    Some([length(&format!("<p {english}")), length(parts.next()?)])
}

fn length(markup: &str) -> usize {
    let mut tag = false;
    markup
        .chars()
        .filter(|&c| match c {
            '<' => {
                tag = true;
                false
            },
            '>' => {
                tag = false;
                false
            },
            _ => !tag,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .count()
}

fn spans(reading: &str, total: usize) -> bool {
    let mut start = 0;
    for entry in reading.split(' ') {
        let Some((role, offset)) = entry.split_once('@') else {
            return false;
        };
        if !matches!(
            role,
            "context"
                | "outcome"
                | "alternative"
                | "condition"
                | "example"
                | "exception"
                | "preference"
                | "definition"
                | "reason"
                | "reference"
                | "list"
                | "formula"
                | "unspecified"
                | "history"
                | "instruction"
                | "notation"
        ) {
            return false;
        }
        let Ok(end) = offset.parse::<usize>() else {
            return false;
        };
        if end <= start || end > total || end.to_string() != offset {
            return false;
        }
        start = end;
    }
    start == total
}

fn inventory_errors(snapshot: &[String], index: &str, rules: &str) -> Vec<String> {
    [(PASSAGES, index), (RULES, rules)]
        .into_iter()
        .filter_map(|(inventory, actual)| {
            let path = inventory.output;
            match (inventory.read)(snapshot) {
                Ok(expected) if rows(actual).eq(rows(&expected)) => None,
                Ok(_) => Some(format!("{path} differs from {HTML}")),
                Err(error) => Some(format!("cannot read {path} from {HTML}: {error}")),
            }
        })
        .collect()
}

#[derive(Default)]
struct Outline<'a> {
    parents: Vec<(&'a str, usize, String)>,
    numbers: BTreeMap<&'a str, usize>,
}

impl<'a> Outline<'a> {
    fn context(&mut self, passage: &Passage<'a>) -> io::Result<(&'a str, String)> {
        let [address, kind, _, first, last] = passage.key;
        let end = last
            .parse::<usize>()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        while self
            .parents
            .last()
            .is_some_and(|(_, limit, _)| end > *limit)
        {
            self.parents.pop();
        }
        let (parent, rule) = if let Some((line, _, name)) = self.parents.last() {
            (*line, name.clone())
        } else {
            ("-", self.top_level(address, kind)?)
        };
        if matches!(kind, "note" | "item" | "table") {
            self.parents.push((first, end, rule.clone()));
        }
        Ok((parent, rule))
    }

    fn top_level(&mut self, address: &'a str, kind: &str) -> io::Result<String> {
        if matches!(address, "B.2" | "C.2" | "D.2" | "E.2") && kind == "item" {
            let number = self.numbers.entry(address).or_default();
            *number = number
                .checked_add(1)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "too many notes"))?;
            return Ok(format!("{address}#{number}"));
        }
        Ok(match address {
            "B.1" => "B",
            "C.1" => "C",
            "E.1" => "E",
            _ if address.starts_with(['2', '4', 'A']) => "-",
            _ => address,
        }
        .to_owned())
    }
}

fn compare(index: &str, roles: &str, snapshot: Option<&str>) -> Vec<String> {
    let lines = snapshot.map(|html| html.lines().collect::<Vec<_>>());
    let mut errors = Vec::new();
    let mut outline = Outline::default();
    let mut readings = rows(roles);
    if readings.next() != Some(HEADER) {
        errors.push(format!("{ROLES} has an invalid header"));
    }
    for record in rows(index).skip(1) {
        let Some(passage) = Passage::parse(record) else {
            errors.push(format!("malformed passage {record}"));
            continue;
        };
        let (parent, rule) = match outline.context(&passage) {
            Ok(pair) => pair,
            Err(reason) => {
                errors.push(format!("{reason} in {record}"));
                continue;
            },
        };
        let Some(tags) = readings
            .next()
            .and_then(|reading| passage.roles(reading, parent, &rule))
        else {
            errors.push(format!("unclassified passage {}", passage.label()));
            continue;
        };
        if lines
            .as_ref()
            .is_some_and(|source| !passage.complete(source, tags))
        {
            errors.push(format!(
                "incomplete roles for {}: {tags:?}",
                passage.label()
            ));
        }
    }
    if let Some(extra) = readings.next() {
        errors.push(format!("extra passage reading {extra}"));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::{PASSAGES, ROLES, compare};
    use std::fs;

    fn readings() -> (String, String) {
        let root = crate::shared::workspace_root().expect("workspace");
        (
            fs::read_to_string(root.join(PASSAGES.output)).expect("inventory"),
            fs::read_to_string(root.join(ROLES)).expect("roles"),
        )
    }

    #[test]
    fn unchanged_anchors_do_not_hide_an_edit_to_the_source_or_an_inventory() {
        let root = crate::shared::workspace_root().expect("workspace");
        let (index, readings) = readings();
        let source = "spec/snapshot/index.html";
        let html = fs::read_to_string(root.join(source)).expect("snapshot");
        let inventory = crate::inventory::RULES.output;
        let rules = fs::read_to_string(root.join(inventory)).expect("rule inventory");
        let scratch = crate::write::Scratch::new(
            "stale-passages",
            &[
                (source, &html),
                (PASSAGES.output, &index),
                (ROLES, &readings),
                (inventory, &rules),
            ],
        )
        .expect("copy");
        let inspect = || super::check(scratch.path()).expect("read");
        assert_eq!(inspect(), Vec::<String>::new());
        for (path, input, original, edited) in [
            (source, &html, "Japanese letters\n", "Japanese symbols\n"),
            (
                source,
                &html,
                "日本語組版に使用する",
                "日本語組版に指定する",
            ),
            (
                PASSAGES.output,
                &index,
                "1037\t1034\t1037",
                "1037\t1034\t1036",
            ),
            (
                inventory,
                &rules,
                "3.1.1\tDIFFERENCES",
                "3.1.1\tDISTINCTIONS",
            ),
        ] {
            let changed = input.replacen(original, edited, 1);
            assert_ne!(*input, changed);
            let file = scratch.path().join(path);
            crate::write::file(&file, changed.as_bytes()).expect("edit");
            let errors = inspect();
            assert!(!errors.is_empty(), "accepted {edited} in {path}");
            crate::write::file(&file, input.as_bytes()).expect("restore");
        }
    }

    #[test]
    fn each_language_needs_a_complete_partition_into_known_roles() {
        let root = crate::shared::workspace_root().expect("workspace");
        let (index, readings) = readings();
        let html = fs::read_to_string(root.join(super::HTML)).expect("snapshot");
        let rules = fs::read_to_string(root.join(super::RULES.output)).expect("inventory");
        let scratch = crate::write::Scratch::new(
            "passage-extents",
            &[
                (super::HTML, &html),
                (PASSAGES.output, &index),
                (super::RULES.output, &rules),
                (ROLES, &readings),
            ],
        )
        .expect("copy");
        let inspect = || super::check(scratch.path()).expect("read");
        assert_eq!(inspect(), Vec::<String>::new());
        for (original, edited) in [
            ("context@153\tcontext@68", "context@152\tcontext@68"),
            ("context@153\tcontext@68", "context@153\tcontext@69"),
            ("context@153", "unknown@153"),
            ("context@153", "context@80 condition@80 example@153"),
            ("context@153", "context@80 outcome@40 example@153"),
            ("context@153", "context"),
            ("context@68", "-"),
            ("note\tnote", "example\texample"),
            ("illustration\tillustration", "illustration\t-"),
            ("reference\t-", "reference\tcaption"),
            ("class-map\tclass-map", "illustration\tillustration"),
        ] {
            let changed = readings.replacen(original, edited, 1);
            assert_ne!(readings, changed);
            crate::write::file(&scratch.path().join(ROLES), changed.as_bytes()).expect("edit");
            let errors = inspect();
            assert!(!errors.is_empty(), "accepted {edited}");
        }
    }

    #[test]
    fn a_nested_paragraph_inherits_its_nearest_parent_and_numbered_rule() {
        let (index, readings) = readings();
        assert_eq!(compare(&index, &readings, None), Vec::<String>::new());
        for (original, edited) in [
            ("2840\t2841\t2839", "2840\t2841\t2835"),
            ("23143\t23144\t23142\tB.2#1", "23143\t23144\t23142\tB.2#2"),
        ] {
            let changed = readings.replacen(original, edited, 1);
            assert_ne!(readings, changed);
            assert!(
                !compare(&index, &changed, None).is_empty(),
                "accepted {edited}"
            );
        }
    }
}
