// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hold the typed `Style` to the questions that the specification leaves open.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use super::contract::{self, Choices};
use super::source::invalid;
use super::{Direction, answers};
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
        let Some(recorded) = questions.get(question).map(Vec::len) else {
            violations.push(format!("{entry}, but {FILE} doesn't record the question"));
            continue;
        };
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

/// Read the answers that the method under `signature` publishes for each question.
///
/// A quoted name that holds a `.` opens a question, and each match arm after it quotes one answer.
fn published(source: &str, signature: &str, direction: Direction) -> Questions {
    let source = answers::expand(source, direction);
    let method = source
        .split_once(signature)
        .map_or("", |(_, method)| method);
    let body = method
        .split_once("\n    }")
        .map_or(method, |(body, _)| body);
    let quoted = |text: &str| text.split('"').nth(1).map(str::to_owned);
    let mut table = Questions::new();
    let mut question = String::new();
    for line in body.lines() {
        let arm = line.split_once("=>");
        let opening = quoted(arm.map_or(line, |(pattern, _)| pattern));
        if let Some(path) = opening.filter(|name| name.contains('.')) {
            question.clone_from(&path);
            table.entry(path).or_default();
        } else if let Some((pattern, value)) = arm
            && let Some(answers) = table.get_mut(&question)
        {
            answers.extend(quoted(match direction {
                Direction::Writes => value,
                Direction::Reads => pattern,
            }));
        }
    }
    table
}

/// Report each question whose published answers differ from the recorded ones.
pub(super) fn names(source: &str, questions: &Questions) -> Vec<String> {
    let mut violations = Vec::new();
    for direction in Direction::BOTH {
        let (method, signature) = direction.method();
        let published = published(source, signature, direction);
        let paths: BTreeSet<_> = published.keys().chain(questions.keys()).collect();
        for path in paths {
            let (found, recorded) = (published.get(path), questions.get(path));
            if found != recorded {
                violations.push(format!(
                    "`{method}` answers `{path}` with {found:?}, but {FILE} records {recorded:?}"
                ));
            }
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_question_has_one_exported_enum_that_counts_its_answers() {
        let text = concat!(
            "question\tconstant\tpermits\n",
            "kinsoku.level\tLEVEL\tloose strict\n"
        );
        let questions = super::questions(text).expect("a table");
        let exported = ["Depth", "Level"].map(str::to_owned).into();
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
            &[("kinsoku.level", "Width", 2)],
            &[("kinsoku.level", "Level", 2), ("kinsoku.depth", "Level", 2)],
            &[("kinsoku.level", "Level", 2), ("kinsoku.depth", "Depth", 0)],
        ] {
            assert_ne!(mapping(wrong), [""; 0], "{wrong:?}");
        }
    }
}
