// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Distinguish positive checks from control cases in the published examples.

use super::{Case, Json, observations::span};

struct Pair {
    boundary: i64,
    end: i64,
    first: i64,
    natural: i64,
    measure: i64,
}

fn leading_pair(input: &Json) -> Option<Pair> {
    let [first, second, ..] = input.get("clusters")?.as_array()? else {
        return None;
    };
    let width = first.get("advance")?.as_integer()?;
    Some(Pair {
        boundary: span(first)?.1,
        end: span(second)?.1,
        first: width,
        natural: width.checked_add(second.get("advance")?.as_integer()?)?,
        measure: input.get("line_extent")?.as_integer()?,
    })
}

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
    let pair = leading_pair(input)?;
    let Ok(stop) = usize::try_from(pair.end) else {
        return None;
    };
    if !matches!(source.get(..stop)?, "——" | "e\u{301}e\u{301}") {
        return None;
    }
    let offer = input.get("breaks")?.as_array()?.first()?;
    let line = case.expected()?.1.get("lines")?.as_array()?.first()?;
    (offer.get("offset")?.as_integer()? == pair.boundary
        && offer.get("kind")?.as_text()? == "allowed"
        && pair.first <= pair.measure
        && pair.measure < pair.natural
        && span(line)?.1 >= pair.end)
        .then_some("3.1.10")
}

/// Section 3.1.11 keeps the bases of a jukugo together during justification.
fn prohibited_expansion(case: &Case) -> Option<&'static str> {
    let input = case.supplied()?;
    let [ruby] = input.get("constructs")?.as_array()? else {
        return None;
    };
    let pair = leading_pair(input)?;
    let [line, _, ..] = case.expected()?.1.get("lines")?.as_array()? else {
        return None;
    };
    (ruby.get("ruby_kind")?.as_text()? == "jukugo"
        && span(ruby)? == (0, pair.end)
        && span(line)? == span(ruby)?
        && input.get("alignment")?.as_text()? == "justify"
        && pair.measure > pair.natural
        && line.get("inline_extent")?.as_integer()? == pair.natural)
        .then_some("3.1.11")
}
