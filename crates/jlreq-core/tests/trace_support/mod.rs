// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

/// One rendered event, split into the three things a diff compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TraceEvent {
    /// The ordinal the renderer printed, which is position rather than identity.
    pub(crate) ordinal: usize,
    /// The family name, `space.boundary` and the like.
    pub(crate) kind: String,
    /// The site column: the line, the clusters and the bytes.
    pub(crate) site: String,
    /// Everything after the site, fields and rule address together.
    pub(crate) fields: String,
}

/// A parsed trace: its header line and its events.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Trace {
    /// The `jlreq.trace/1 …` line, or the document trace's own header.
    pub(crate) header: String,
    /// The comment lines a golden carries above the header.
    pub(crate) intent: Vec<String>,
    /// The events, in the order they were recorded.
    pub(crate) events: Vec<TraceEvent>,
}

/// Read a rendered trace, golden header comments included.
///
/// Deliberately total: a line this cannot parse becomes an event with an empty kind rather than an error, because a reader used only to *explain* a difference must never turn one difference into two.
#[must_use]
pub(crate) fn parse(rendered: &str) -> Trace {
    let mut trace = Trace::default();
    for line in rendered.lines() {
        if let Some(comment) = line.strip_prefix("# ") {
            trace.intent.push(String::from(comment));
            continue;
        }
        if line.starts_with("jlreq.trace/") {
            trace.header = String::from(line);
            continue;
        }
        let Some((ordinal, rest)) = line.split_once(' ') else {
            continue;
        };
        let Ok(ordinal) = ordinal.trim().parse::<usize>() else {
            continue;
        };
        let rest = rest.trim_start();

        let (paragraph, rest) = match rest.split_once(' ') {
            Some((first, tail)) if first.starts_with('P') && first.len() == 3 => {
                (Some(first), tail.trim_start())
            },
            _ => (None, rest),
        };
        let (kind, tail) = rest.split_once(' ').unwrap_or((rest, ""));
        let tail = tail.trim_start();

        let mut columns = tail.split_whitespace();
        let site: Vec<&str> = columns.by_ref().take(3).collect();
        let consumed = site.join(" ");
        let fields = tail
            .split_once(&consumed)
            .map(|(_, remaining)| remaining.trim().to_owned())
            .unwrap_or_default();
        trace.events.push(TraceEvent {
            ordinal,
            kind: kind.to_owned(),
            site: match paragraph {
                Some(paragraph) => format!("{paragraph} {consumed}"),
                None => consumed,
            },
            fields,
        });
    }
    trace
}

/// What changed between two rendered traces, as a reader would want it said.
///
/// Empty when they are byte-identical apart from whitespace the parser normalizes.
#[must_use]
pub(crate) fn explain(stored: &str, observed: &str) -> Vec<String> {
    let before = parse(stored);
    let after = parse(observed);
    let mut findings = Vec::new();
    if before.header != after.header {
        findings.push(format!(
            "the header moved: `{before}` → `{after}`",
            before = before.header,
            after = after.header
        ));
    }

    let mut kinds: Vec<String> = before
        .events
        .iter()
        .chain(after.events.iter())
        .map(|event| event.kind.clone())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    for kind in kinds {
        let mine: Vec<&TraceEvent> = before.events.iter().filter(|e| e.kind == kind).collect();
        let theirs: Vec<&TraceEvent> = after.events.iter().filter(|e| e.kind == kind).collect();
        if mine.len() != theirs.len() {
            findings.push(format!(
                "{kind}: {before} event(s) → {after}",
                before = mine.len(),
                after = theirs.len()
            ));
            continue;
        }

        for (one, other) in mine.iter().zip(theirs.iter()) {
            if one.site != other.site {
                findings.push(format!(
                    "{kind}: the site moved: `{before}` → `{after}`",
                    before = one.site,
                    after = other.site
                ));
                break;
            }
            if one.fields != other.fields {
                findings.push(format!(
                    "{kind} at {site}: `{before}` → `{after}`",
                    site = one.site,
                    before = one.fields,
                    after = other.fields
                ));
                break;
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::{explain, parse};

    /// The reader reads what the renderer writes, in both of the two shapes it writes.
    ///
    /// The core prints `NNNN kind site fields`; the facade prints a paragraph column between the ordinal and the kind.
    /// A reader that understood only one would report a difference in every event of the other, which is worse than reporting none.
    #[test]
    fn both_rendered_shapes_read_back() {
        {
            let core = "jlreq.trace/1 events=1 categories=0x0001 truncated=0\n\
                    0000 space.boundary           L00 c0 b0..3 before=19 after=19 applied=0 \
                    B.1@cl-19,cl-19\n";
            let read = parse(core);
            assert_eq!(read.events.len(), 1);
            assert_eq!(read.events[0].kind, "space.boundary");
            assert_eq!(read.events[0].site, "L00 c0 b0..3");
            assert!(read.events[0].fields.starts_with("before=19"));
        }

        {
            let facade = "jlreq.trace/1 document events=1 facade=0x0001 core=0x0000 truncated=0\n\
                      0000 P00 text.breaks              b0..12 opportunities=3\n";
            let read = parse(facade);
            assert_eq!(read.events.len(), 1);
            assert_eq!(read.events[0].kind, "text.breaks");
            assert!(read.events[0].site.starts_with("P00 "));
        }
    }

    /// A golden's own header comments are kept, and are not read as events.
    #[test]
    fn the_intent_lines_are_not_events() {
        let read = parse("# horizontal-plain\n# the ordinary case\n# lines=2 diagnostics=0\n");
        assert_eq!(read.events.len(), 0);
        assert_eq!(read.intent.len(), 3);
    }

    #[test]
    fn an_unchanged_trace_explains_nothing() {
        let rendered = "jlreq.trace/1 events=1 categories=0x0001 truncated=0\n\
                        0000 line.fit                 L00 c0..2 b0..6 last=1 avail=2000\n";
        assert_eq!(explain(rendered, rendered), Vec::<String>::new());
    }

    /// The three shapes a difference takes, each said in its own words.
    #[test]
    fn a_field_a_site_and_a_count_each_read_differently() {
        let one = "jlreq.trace/1 events=1 categories=0x0001 truncated=0\n\
                   0000 line.fit                 L00 c0..2 b0..6 last=1 avail=2000\n";
        let field = "jlreq.trace/1 events=1 categories=0x0001 truncated=0\n\
                     0000 line.fit                 L00 c0..2 b0..6 last=1 avail=2500\n";
        let site = "jlreq.trace/1 events=1 categories=0x0001 truncated=0\n\
                    0000 line.fit                 L01 c0..2 b0..6 last=1 avail=2000\n";
        let count = "jlreq.trace/1 events=2 categories=0x0001 truncated=0\n\
                     0000 line.fit                 L00 c0..2 b0..6 last=1 avail=2000\n\
                     0001 line.fit                 L01 c2..4 b6..12 last=0 avail=2000\n";

        {
            let found = explain(one, field);
            assert!(
                found.iter().any(|line| line.contains("avail=2000` → `")),
                "{found:?}"
            );
        }
        {
            let found = explain(one, site);
            assert!(
                found.iter().any(|line| line.contains("the site moved")),
                "{found:?}"
            );
        }
        {
            let found = explain(one, count);
            assert!(
                found.iter().any(|line| line.contains("1 event(s) → 2")),
                "{found:?}"
            );
            assert!(
                found.iter().any(|line| line.contains("the header moved")),
                "the event count is in the header too: {found:?}"
            );
        }
    }
}
