// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Distinguish positive checks from control cases in the published examples.

use super::{Case, observations::span};

pub(super) fn credited(case: &Case) -> Vec<&str> {
    let mut credits = case.rules();
    credits.retain(|rule| !matches!(*rule, "3.1.10" | "3.1.11"));
    credits.extend(prohibited_break(case));
    credits.extend(prohibited_expansion(case));
    credits
}

/// Section 3.1.10 covers a double dash and letters within a word.
/// An allowed break tests the prohibition only if the pair overflows together.
fn prohibited_break(case: &Case) -> Option<&'static str> {
    let input = case.supplied()?;
    let source = input.get("source")?.as_text()?;
    let [first, second, ..] = input.get("clusters")?.as_array()? else {
        return None;
    };
    let boundary = span(first)?.1;
    let end = span(second)?.1;
    let Ok(stop) = usize::try_from(end) else {
        return None;
    };
    let pair = source.get(..stop)?;
    if !matches!(pair, "——" | "e\u{301}e\u{301}") {
        return None;
    }
    let width = first.get("advance")?.as_integer()?;
    let both = width.checked_add(second.get("advance")?.as_integer()?)?;
    let limit = input.get("line_extent")?.as_integer()?;
    let offer = input.get("breaks")?.as_array()?.first()?;
    let line = case.expected()?.1.get("lines")?.as_array()?.first()?;
    (offer.get("offset")?.as_integer()? == boundary
        && offer.get("kind")?.as_text()? == "allowed"
        && width <= limit
        && limit < both
        && span(line)?.1 >= end)
        .then_some("3.1.10")
}

/// Section 3.1.11 keeps the bases of a jukugo together during justification.
fn prohibited_expansion(case: &Case) -> Option<&'static str> {
    let input = case.supplied()?;
    let [ruby] = input.get("constructs")?.as_array()? else {
        return None;
    };
    let [first, second, ..] = input.get("clusters")?.as_array()? else {
        return None;
    };
    let [line, _, ..] = case.expected()?.1.get("lines")?.as_array()? else {
        return None;
    };
    let natural = first
        .get("advance")?
        .as_integer()?
        .checked_add(second.get("advance")?.as_integer()?)?;
    (ruby.get("ruby_kind")?.as_text()? == "jukugo"
        && span(ruby)? == (0, span(second)?.1)
        && span(line)? == span(ruby)?
        && input.get("alignment")?.as_text()? == "justify"
        && input.get("line_extent")?.as_integer()? > natural
        && line.get("inline_extent")?.as_integer()? == natural)
        .then_some("3.1.11")
}
