// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reject duplicate engines before generating requests or comparing answers.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use super::invalid;
use crate::generate::sha256;

pub(super) type Engine<'a> = (&'a str, &'a str);

pub(super) fn parse(arguments: &[String]) -> io::Result<Vec<Engine<'_>>> {
    if arguments.len() < 2 {
        return Err(invalid("the census needs at least two engines".to_owned()));
    }
    let mut labels = BTreeSet::new();
    let mut digests = BTreeMap::new();
    let mut engines = Vec::new();
    for argument in arguments {
        let Some((label, executable)) = argument.split_once('=') else {
            return Err(invalid(format!(
                "expected LABEL=EXECUTABLE, got {argument}"
            )));
        };
        if label.is_empty()
            || !label.bytes().all(|byte| byte.is_ascii_alphanumeric())
            || executable.is_empty()
        {
            return Err(invalid(format!("invalid engine argument {argument}")));
        }
        if !labels.insert(label.to_ascii_lowercase()) {
            return Err(invalid(format!("two engines are labeled {label}")));
        }
        let bytes = std::fs::read(executable)
            .map_err(|error| io::Error::new(error.kind(), format!("{executable}: {error}")))?;
        if bytes.is_empty() {
            return Err(invalid(format!("empty executable {executable}")));
        }
        if let Some(first) = digests.insert(sha256(&bytes), label) {
            return Err(invalid(format!("{label} duplicates {first}")));
        }
        engines.push((label, executable));
    }
    Ok(engines)
}

pub(super) fn selection(file: &str) -> io::Result<Vec<String>> {
    let contents = std::fs::read_to_string(file)
        .map_err(|error| io::Error::new(error.kind(), format!("{file}: {error}")))?;
    contents
        .lines()
        .map(|line| {
            let Some((recipe, engine)) = line.split_once(' ') else {
                return Err(invalid(format!("{file}: expected RECIPE LABEL=EXECUTABLE")));
            };
            if recipe.is_empty() || recipe.contains(char::is_whitespace) {
                return Err(invalid(format!("{file}: invalid build recipe {recipe:?}")));
            }
            Ok(engine.to_owned())
        })
        .collect()
}
