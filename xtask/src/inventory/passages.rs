// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Locate statements and their enclosing examples in the numbered JLReq sections.

use std::collections::BTreeSet;
use std::ops::Range;

use super::{
    Derivation, Locale, SNAPSHOT, SpecificationError, Tag, attribute, between, headings, locale_of,
    only, row, span_of, tags,
};

pub(crate) const PASSAGES: Derivation = Derivation {
    sources: &[SNAPSHOT],
    reader: &["xtask/src/inventory.rs", "xtask/src/inventory/passages.rs"],
    output: "spec/derived/passages.tsv",
    caption: "Source lines for chapters 2 through 4 and appendices A through F in the JLReq snapshot.",
    read: passages,
};

const SCOPE: [&str; 9] = ["2", "3", "4", "A", "B", "C", "D", "E", "F"];

/// Counts in the August 2020 edition, including shared examples and the split citation.
const COUNTS: [(&str, usize); 8] = [
    ("paragraph", 1297),
    ("example", 23),
    ("item", 665),
    ("note", 285),
    ("table", 35),
    ("figure", 333),
    ("english", 1),
    ("japanese", 1),
];

const UNPAIRED_NOTE: &str = "n146";
const ENGLISH_CAPTION: [usize; 3] = [41, 42, 275];
const PICTURE_PAIR: usize = 64;

struct Passage<'a> {
    kind: &'static str,
    anchor: &'a str,
    bytes: Range<usize>,
    english: Option<usize>,
    japanese: Option<usize>,
    figure: Option<usize>,
}

impl<'a> Passage<'a> {
    const fn new(kind: &'static str, anchor: &'a str, bytes: Range<usize>) -> Self {
        Self {
            kind,
            anchor,
            bytes,
            english: None,
            japanese: None,
            figure: None,
        }
    }

    fn render(&self, address: &str, lines: &[usize]) -> Result<String, SpecificationError> {
        let number = |byte: usize| lines.partition_point(|start| *start <= byte).to_string();
        let language = |offset: Option<usize>| offset.map_or_else(|| "-".to_owned(), number);
        row(&[
            address,
            self.kind,
            self.anchor,
            &number(self.bytes.start),
            &number(self.bytes.end.checked_sub(1).ok_or("empty range")?),
            &language(self.english),
            &language(self.japanese),
            &self
                .figure
                .map_or_else(|| "-".to_owned(), |n| n.to_string()),
        ])
    }
}

fn add(base: usize, offset: usize) -> Result<usize, SpecificationError> {
    base.checked_add(offset)
        .ok_or_else(|| "passage offset overflow".into())
}

fn closing(body: &str, opening: Tag<'_>) -> Result<usize, SpecificationError> {
    let mut depth = 1usize;
    for tag in tags(body.get(opening.end..).ok_or("opening outside section")?) {
        if tag.name != opening.name {
            continue;
        }
        if tag.closing {
            depth = depth.checked_sub(1).ok_or("unexpected closing tag")?;
        } else {
            depth = add(depth, 1)?;
        }
        if depth == 0 {
            return add(opening.end, tag.end);
        }
    }
    Err(format!("unclosed {}", opening.name).into())
}

fn caption(fragment: &str, start: usize, locale: Locale) -> Result<usize, SpecificationError> {
    let marker = span_of(locale);
    let (head, text) = fragment.split_once(&marker).ok_or("missing caption")?;
    let (title, rest) = text.split_once("</span>").ok_or("open caption")?;
    if title.trim().is_empty() || rest.contains(&marker) {
        return Err("empty or repeated figure caption".into());
    }
    add(start, head.len())
}

fn illustration(
    passage: &mut Passage<'_>,
    fragment: &str,
    number: usize,
) -> Result<(), SpecificationError> {
    let (images, title) = fragment
        .split_once("<figcaption")
        .ok_or("missing figure caption")?;
    let label = between(title, "<bdi class=\"figno\">", "</bdi>").ok_or("missing figure number")?;
    if label != number.to_string() {
        return Err(format!("expected figure {number}, read {label}").into());
    }
    let copies = if number == PICTURE_PAIR { 2 } else { 1 };
    let pictures = tags(images).filter(|tag| tag.name == "img" && !tag.closing);
    let expected = Locale::BOTH
        .into_iter()
        .flat_map(|locale| std::iter::repeat_n(Some(locale), copies));
    if !pictures
        .map(|image| locale_of(image.attributes))
        .eq(expected)
    {
        return Err(format!("incomplete image set for figure {number}").into());
    }
    let start = add(
        passage.bytes.start,
        fragment
            .len()
            .checked_sub(title.len())
            .ok_or("caption offset")?,
    )?;
    passage.english = Some(caption(title, start, Locale::English)?);
    if ENGLISH_CAPTION.contains(&number) {
        if title.contains(&span_of(Locale::Japanese)) {
            return Err(format!("unexpected second caption of figure {number}").into());
        }
    } else {
        passage.japanese = Some(caption(title, start, Locale::Japanese)?);
    }
    passage.figure = Some(number);
    Ok(())
}

fn paragraph(
    passage: &mut Passage<'_>,
    text: &str,
    opening: Tag<'_>,
) -> Result<(), SpecificationError> {
    let Some(language) = locale_of(opening.attributes) else {
        passage.kind = "example";
        return Ok(());
    };
    if language != Locale::English || attribute(opening.attributes, "lang") != Some("en") {
        return Err("unexpected paragraph language".into());
    }
    passage.english = Some(passage.bytes.start);
    if passage.anchor == UNPAIRED_NOTE {
        if !text
            .get(passage.bytes.clone())
            .is_some_and(|s| s.contains("JIS X 4051 4.21 Tab Setting"))
        {
            return Err("the English tab setting citation changed".into());
        }
        passage.kind = "english";
        return Ok(());
    }
    let tail = text.get(passage.bytes.end..).ok_or("incomplete pair")?;
    let next = tags(tail).next().ok_or("missing Japanese paragraph")?;
    if next.name != "p"
        || next.closing
        || locale_of(next.attributes) != Some(Locale::Japanese)
        || attribute(next.attributes, "lang") != Some("ja")
        || !tail.get(..next.start).is_some_and(|s| s.trim().is_empty())
    {
        return Err(format!("missing Japanese paragraph under {}", passage.anchor).into());
    }
    passage.japanese = Some(add(passage.bytes.end, next.start)?);
    passage.bytes.end = add(passage.bytes.end, closing(tail, next)?)?;
    Ok(())
}

fn kind(tag: Tag<'_>, anchor: &str) -> Option<&'static str> {
    match tag.name {
        "li" => Some("item"),
        "div" if attribute(tag.attributes, "role") == Some("note") => Some("note"),
        "table" => Some("table"),
        "figure" => Some("figure"),
        "p" => Some("paragraph"),
        "span"
            if anchor == UNPAIRED_NOTE && locale_of(tag.attributes) == Some(Locale::Japanese) =>
        {
            Some("japanese")
        },
        _ => None,
    }
}

struct Index {
    starts: Vec<usize>,
    anchors: BTreeSet<String>,
    counts: std::collections::BTreeMap<&'static str, usize>,
    output: String,
}

impl Index {
    fn record(&mut self, address: &str, entry: &Passage<'_>) -> Result<(), SpecificationError> {
        let count = self.counts.entry(entry.kind).or_default();
        *count = add(*count, 1)?;
        if matches!(entry.kind, "note" | "item" | "figure")
            && !self.anchors.insert(entry.anchor.to_owned())
        {
            return Err(format!("duplicate source anchor {}", entry.anchor).into());
        }
        self.output.push_str(&entry.render(address, &self.starts)?);
        Ok(())
    }

    fn section(
        &mut self,
        html: &str,
        heading: &super::Heading,
        address: &str,
    ) -> Result<(), SpecificationError> {
        let (start, end) = heading.body;
        let body = html.get(start..end).ok_or("missing section body")?;
        let mut parents = vec![(end, heading.anchor.as_str())];
        let mut consumed = start;
        for tag in tags(body).filter(|tag| !tag.closing) {
            let first = add(start, tag.start)?;
            if first < consumed {
                continue;
            }
            while parents.last().is_some_and(|(limit, _)| *limit <= first) {
                parents.pop();
            }
            let &(limit, parent) = parents.last().ok_or("missing section")?;
            let Some(name) = kind(tag, parent) else {
                continue;
            };
            let anchor = if matches!(name, "note" | "item" | "figure") {
                attribute(tag.attributes, "id")
                    .filter(|id| !id.is_empty())
                    .ok_or("missing source anchor")?
            } else {
                parent
            };
            let stop = add(start, closing(body, tag)?)?;
            let mut entry = Passage::new(name, anchor, first..stop);
            let fragment = html.get(first..stop).ok_or("passage outside section")?;
            match name {
                "paragraph" => paragraph(&mut entry, html, tag)?,
                "japanese" => {
                    if !fragment.contains("タブ処理の機能を使用して配置した例") {
                        return Err("the Japanese caption in the tab setting note changed".into());
                    }
                    entry.japanese = Some(first);
                },
                "figure" => illustration(
                    &mut entry,
                    fragment,
                    add(self.counts.get("figure").copied().unwrap_or(0), 1)?,
                )?,
                _ => parents.push((stop, anchor)),
            }
            if entry.bytes.end > limit {
                return Err(format!("passage crosses {parent}").into());
            }
            if matches!(name, "paragraph" | "figure" | "japanese") {
                consumed = entry.bytes.end;
            }
            self.record(address, &entry)?;
        }
        Ok(())
    }
}

fn passages(sources: &[String]) -> Result<String, SpecificationError> {
    let html = only(sources)?;
    let mut starts = vec![0];
    for (offset, _) in html.match_indices('\n') {
        starts.push(add(offset, 1)?);
    }
    let mut index = Index {
        starts,
        counts: std::collections::BTreeMap::new(),
        anchors: BTreeSet::new(),
        output: String::from("address\tkind\tanchor\tfirst\tlast\ten\tja\tfigure\n"),
    };
    for heading in &headings(html)? {
        let Some(address) = heading.address.as_deref() else {
            continue;
        };
        let chapter = address.split('.').next().ok_or("missing chapter")?;
        if SCOPE.contains(&chapter) {
            index.section(html, heading, address)?;
        }
    }
    for (name, expected) in COUNTS {
        let count = index.counts.get(name).copied().unwrap_or(0);
        if count != expected {
            return Err(format!("expected {expected} rows of kind {name}, read {count}").into());
        }
    }
    Ok(index.output)
}
