// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hold the typed `Style` to the questions that the specification leaves open.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use super::contract::{self, Choices};
use super::source::invalid;
use crate::generate::read_table;

/// The questions of the specification, as its derived table records them.
pub(super) const FILE: &str = "spec/derived/questions.tsv";
/// The module that publishes the answers.
pub(super) const STYLE: &str = "jlreq_core::style";

/// The names of the answers to each question, in their recorded order.
pub(super) type Questions = BTreeMap<String, Vec<String>>;

/// Read each question with the names of its answers.
pub(super) fn questions(text: &str) -> io::Result<Questions> {
    let table = read_table(FILE.to_owned(), text).map_err(io::Error::other)?;
    let column = |name: &str| {
        let found = table.columns.iter().position(|column| column == name);
        found.ok_or_else(|| invalid(format!("{FILE} has no `{name}` column")))
    };
    let (question, permits) = (column("question")?, column("permits")?);
    let read = table.records.iter().map(|record| {
        let field = |at: usize| record.fields.get(at).map_or("", String::as_str);
        let answers = field(permits).split_whitespace().map(str::to_owned);
        (field(question).to_owned(), answers.collect())
    });
    Ok(read.collect())
}

/// Report each question that no exported enum answers with the recorded count.
pub(super) fn mapping(
    choices: &Choices,
    questions: &Questions,
    exported: &BTreeSet<String>,
) -> Vec<String> {
    let mut violations = Vec::new();
    let mut names = BTreeSet::new();
    for (question, (name, count)) in choices {
        let entry = format!("{} answers `{question}` with `{name}`", contract::FILE);
        if !names.insert(name) {
            violations.push(format!("{entry}, which answers another question"));
        }
        if !exported.contains(name) {
            violations.push(format!("{entry}, which {STYLE} doesn't export"));
        }
        let recorded = questions.get(question).map_or(0, Vec::len);
        if recorded != *count {
            violations.push(format!(
                "{entry} and counts {count} answers, but {FILE} records {recorded}"
            ));
        }
    }
    for question in questions.keys().filter(|key| !choices.contains_key(*key)) {
        violations.push(format!("{} doesn't answer `{question}`", contract::FILE));
    }
    violations
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_question_has_one_exported_enum_that_counts_its_answers() {
        let text = "question\tconstant\tpermits\nkinsoku.level\tKINSOKU_LEVEL\tloose strict\n";
        let questions = super::questions(text).expect("a table");
        let exported = ["Level".to_owned()].into();
        let mapping = |choices: &[(&str, &str, usize)]| {
            let choices = choices
                .iter()
                .map(|&(question, name, count)| (question.to_owned(), (name.to_owned(), count)))
                .collect();
            super::mapping(&choices, &questions, &exported)
        };
        assert_eq!(mapping(&[("kinsoku.level", "Level", 2)]), [""; 0]);
        for wrong in [
            &[][..],
            &[("kinsoku.level", "Level", 3)],
            &[("kinsoku.level", "Depth", 2)],
            &[("kinsoku.level", "Level", 2), ("kinsoku.depth", "Level", 2)],
        ] {
            assert!(!mapping(wrong).is_empty(), "{wrong:?}");
        }
    }
}
