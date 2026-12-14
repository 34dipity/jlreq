// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Canonical behavior-lock encoding and comparison.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

/// The environment variable that rewrites the lock instead of comparing against it.
pub(crate) const BLESS: &str = "JLREQ_BLESS";

/// How many differing item names a failure lists before it only counts the rest.
const LISTED: usize = 20;

#[derive(Debug)]
pub(crate) enum LockError {
    InvalidName(String),
    IncompleteBless(Vec<String>),
    Read { path: PathBuf, source: io::Error },
    Write { path: PathBuf, source: io::Error },
    MalformedLine { number: usize, line: String },
    DuplicateName { number: usize, name: String },
    NonCanonical(PathBuf),
    Changed(String),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName(name) => write!(
                formatter,
                "the item name {name:?} cannot be a lock line; a name is non-empty and has no whitespace"
            ),
            Self::IncompleteBless(skipped) => write!(
                formatter,
                "{BLESS}=1 was set on a run that did not examine every item ({}); bless inside the repository",
                skipped.join(", ")
            ),
            Self::Read { path, source } => {
                write!(
                    formatter,
                    "{}: {source}; run with {BLESS}=1 to write it",
                    path.display()
                )
            },
            Self::Write { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::MalformedLine { number, line } => {
                write!(
                    formatter,
                    "lock line {number} is not `name digest`: {line:?}"
                )
            },
            Self::DuplicateName { number, name } => {
                write!(formatter, "lock line {number} states {name} a second time")
            },
            Self::NonCanonical(path) => write!(
                formatter,
                "{} holds every digest but is not in its canonical form (one sorted `name digest` line per item); run with {BLESS}=1 to rewrite it",
                path.display()
            ),
            Self::Changed(report) => formatter.write_str(report),
        }
    }
}

impl std::error::Error for LockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } | Self::Write { source, .. } => Some(source),
            Self::InvalidName(_)
            | Self::IncompleteBless(_)
            | Self::MalformedLine { .. }
            | Self::DuplicateName { .. }
            | Self::NonCanonical(_)
            | Self::Changed(_) => None,
        }
    }
}

/// One item's observable behavior, as the canonical byte stream its digest is taken over.
#[derive(Debug, Default)]
pub(crate) struct Record {
    /// Every field written so far, each behind its one-byte kind.
    bytes: Vec<u8>,
}

impl Record {
    /// An empty record.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A field name, so that a digest cannot confuse one field with its neighbor.
    pub(crate) fn label(&mut self, name: &str) {
        self.bytes.push(b'L');
        self.write_text(name);
    }

    /// A string, length first.
    pub(crate) fn text(&mut self, value: &str) {
        self.bytes.push(b'S');
        self.write_text(value);
    }

    /// An unsigned integer, at 64 bits whatever its Rust type.
    pub(crate) fn unsigned(&mut self, value: u64) {
        self.bytes.push(b'U');
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// A signed integer, at 64 bits whatever its Rust type.
    pub(crate) fn signed(&mut self, value: i64) {
        self.bytes.push(b'I');
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// A count, a byte offset or an ordinal.
    pub(crate) fn count(&mut self, value: usize) {
        self.unsigned(match u64::try_from(value) {
            Ok(count) => count,
            Err(_) => u64::MAX,
        });
    }

    /// A truth value, which is also how an optional field says whether it is present.
    pub(crate) fn flag(&mut self, value: bool) {
        self.bytes.push(b'B');
        self.bytes.push(u8::from(value));
    }

    /// A half-open byte range.
    pub(crate) fn range(&mut self, value: Range<usize>) {
        self.bytes.push(b'R');
        self.count(value.start);
        self.count(value.end);
    }

    /// The digest of everything written, as lowercase hexadecimal, which is all a finished record is for.
    pub(crate) fn digest(self) -> String {
        hex(&Sha256::digest(&self.bytes))
    }

    /// The bytes of a string behind their length.
    fn write_text(&mut self, value: &str) {
        let length = match u64::try_from(value.len()) {
            Ok(length) => length,
            Err(_) => u64::MAX,
        };
        self.bytes.extend_from_slice(&length.to_le_bytes());
        self.bytes.extend_from_slice(value.as_bytes());
    }
}

/// Everything a core layout states: every line, every placement, every attachment and trim, every diagnostic, and the layout's own `Display`.
pub(crate) fn core_layout(record: &mut Record, layout: &jlreq_core::Layout) {
    record.label("layout");
    record.count(layout.lines().len());
    for line in layout.lines() {
        record.label("line");
        record.range(line.range());
        record.signed(i64::from(line.inline_origin().units()));
        record.signed(i64::from(line.block_origin().units()));
        record.signed(i64::from(line.inline_extent().units()));
        record.signed(i64::from(line.block_extent().units()));
        record.count(line.clusters().len());
        for placement in line.clusters() {
            placement_origin(record, placement.origin());
            record.range(placement.range());
            record.signed(i64::from(placement.inline().units()));
            record.signed(i64::from(placement.block().units()));
            record.signed(i64::from(placement.advance().units()));
            size(record, placement.size());
            record.text(frame_name(placement.frame()));
            record.text(writing_mode_name(placement.writing_mode()));
            record.text(transform_name(placement.transform()));
            record.text(&placement.to_string());
        }
        record.count(line.attachments().len());
        for attachment in line.attachments() {
            record.label("attachment");
            record.count(attachment.construct());
            record.range(attachment.range());
            record.signed(i64::from(attachment.inline().units()));
            record.signed(i64::from(attachment.block().units()));
            record.signed(i64::from(attachment.advance().units()));
            size(record, attachment.size());
            record.text(writing_mode_name(attachment.writing_mode()));
            record.text(transform_name(attachment.transform()));
            record.flag(attachment.symbol().is_some());
            if let Some(symbol) = attachment.symbol() {
                record.unsigned(u64::from(u32::from(symbol)));
            }
            record.text(&attachment.to_string());
        }
        record.count(line.trims().len());
        for trim in line.trims() {
            record.label("trim");
            record.count(trim.cluster());
            record.signed(i64::from(trim.amount().units()));
            record.text(trim_side_name(trim.side()));
            record.text(&trim.jlreq().to_string());
        }
        record.text(&line.to_string());
    }
    record.count(layout.diagnostics().len());
    for diagnostic in layout.diagnostics() {
        core_diagnostic(record, diagnostic);
    }
    record.text(&layout.to_string());
}

/// One core diagnostic, including its own rendering.
///
/// A diagnostic that cites no rule writes its address as the empty string, which no address is, so one that cites a rule writes the bytes it always wrote.
pub(crate) fn core_diagnostic(record: &mut Record, diagnostic: &jlreq_core::Diagnostic) {
    record.label("diagnostic");
    record.text(diagnostic.code());
    record.text(severity_name(diagnostic.severity()));
    optional_range(record, diagnostic.range());
    record.text(
        &diagnostic
            .jlreq()
            .map(|address| address.to_string())
            .unwrap_or_default(),
    );
    record.text(&diagnostic.to_string());
}

/// A composition the core refused: which resource ran out, where the limit stood and what was asked of it.
pub(crate) fn core_refusal(record: &mut Record, error: &jlreq_core::ComposeError) {
    record.label("refused");
    record.text(error.code());
    if let Some((resource, limit, observed)) = error.resource_limit() {
        record.text(resource_name(resource));
        record.count(limit);
        record.count(observed);
    } else {
        record.text("invariant");
        record.count(0);
        record.count(0);
    }
    record.text(&error.to_string());
}

/// An optional byte range, with its presence written first.
pub(crate) fn optional_range(record: &mut Record, value: Option<Range<usize>>) {
    record.flag(value.is_some());
    if let Some(range) = value {
        record.range(range);
    }
}

/// Where a placed cluster came from.
fn placement_origin(record: &mut Record, origin: jlreq_core::PlacementOrigin) {
    match origin {
        jlreq_core::PlacementOrigin::Cluster(ordinal) => {
            record.label("cluster");
            record.count(ordinal);
        },
        jlreq_core::PlacementOrigin::Construct(ordinal) => {
            record.label("construct");
            record.count(ordinal);
        },
        _ => record.label("unknown-origin"),
    }
}

/// A two-axis size.
fn size(record: &mut Record, value: jlreq_core::Size) {
    record.signed(i64::from(value.inline().units()));
    record.signed(i64::from(value.block().units()));
}

/// A metric frame, by a name that does not move when the variant is renamed.
const fn frame_name(frame: jlreq_core::Frame) -> &'static str {
    match frame {
        jlreq_core::Frame::FullEm => "full-em",
        jlreq_core::Frame::Proportional => "proportional",
        jlreq_core::Frame::HalfEm => "half-em",
        _ => "unknown-frame",
    }
}

/// A writing mode, by a name that does not move when the variant is renamed.
pub(crate) const fn writing_mode_name(mode: jlreq_core::WritingMode) -> &'static str {
    match mode {
        jlreq_core::WritingMode::HorizontalTb => "horizontal-tb",
        jlreq_core::WritingMode::VerticalRl => "vertical-rl",
        _ => "unknown-writing-mode",
    }
}

/// A placement transform, by a name that does not move when the variant is renamed.
const fn transform_name(transform: jlreq_core::CoordinateTransform) -> &'static str {
    match transform {
        jlreq_core::CoordinateTransform::Identity => "identity",
        jlreq_core::CoordinateTransform::RotateClockwise => "rotate-clockwise",
        jlreq_core::CoordinateTransform::TateChuYoko => "tate-chu-yoko",
        _ => "unknown-transform",
    }
}

/// The side of a cluster a trim came off.
pub(crate) const fn trim_side_name(side: jlreq_core::TrimSide) -> &'static str {
    match side {
        jlreq_core::TrimSide::Before => "before",
        jlreq_core::TrimSide::After => "after",
        _ => "unknown-side",
    }
}

/// A diagnostic's severity, by a name that does not move when the variant is renamed.
const fn severity_name(severity: jlreq_core::Severity) -> &'static str {
    match severity {
        jlreq_core::Severity::Info => "info",
        jlreq_core::Severity::Warning => "warning",
        jlreq_core::Severity::Error => "error",
        _ => "unknown-severity",
    }
}

/// The resource a refused composition ran out of.
const fn resource_name(resource: jlreq_core::CompositionResource) -> &'static str {
    match resource {
        jlreq_core::CompositionResource::Clusters => "clusters",
        jlreq_core::CompositionResource::BreakCandidates => "break-candidates",
        jlreq_core::CompositionResource::Constructs => "constructs",
        jlreq_core::CompositionResource::TabStops => "tab-stops",
        jlreq_core::CompositionResource::SearchTransitions => "search-transitions",
        _ => "unknown-resource",
    }
}

/// Hold every observed digest to the committed lock, or rewrite the lock under `JLREQ_BLESS`.
///
/// An item whose name starts with one of `unexamined` was not computed in this run, and its committed line is neither compared nor required.
/// That is how the facade half runs from a packaged archive, which carries none of the repository-level corpus.
/// Blessing from such a run is refused, since it would drop those lines.
///
/// On a mismatch the error names the first items that differ, in each of the three ways an item can: its digest moved, it is no longer produced, or it is new.
pub(crate) fn hold(
    path: &Path,
    observed: &BTreeMap<String, String>,
    unexamined: &[&str],
) -> Result<String, LockError> {
    if let Some(name) = observed
        .keys()
        .find(|name| name.is_empty() || name.contains(char::is_whitespace))
    {
        return Err(LockError::InvalidName(name.clone()));
    }
    let rendered = render(observed);
    #[expect(
        clippy::disallowed_methods,
        reason = "The lock runner reads the request to replace a complete lock."
    )]
    let update = std::env::var_os(BLESS).is_some();
    if update {
        if !unexamined.is_empty() {
            return Err(LockError::IncompleteBless(
                unexamined.iter().map(|item| (*item).to_owned()).collect(),
            ));
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "The lock runner writes only after checking that every item was examined."
        )]
        fs::write(path, rendered.as_bytes()).map_err(|source| LockError::Write {
            path: path.to_owned(),
            source,
        })?;
        return Ok(format!("{count} item(s) blessed", count = observed.len()));
    }

    let stored = fs::read_to_string(path).map_err(|source| LockError::Read {
        path: path.to_owned(),
        source,
    })?;
    let kept: String = stored
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !unexamined.iter().any(|prefix| line.starts_with(prefix)))
        .fold(String::new(), |mut kept, line| {
            kept.push_str(line);
            kept.push('\n');
            kept
        });
    let skipped = stored
        .lines()
        .filter(|line| unexamined.iter().any(|prefix| line.starts_with(prefix)))
        .count();
    let committed = parse(&kept)?;

    let mut moved = Vec::new();
    let mut gone = Vec::new();
    let mut added = Vec::new();
    for (name, digest) in &committed {
        match observed.get(name) {
            Some(now) if now == digest => {},
            Some(_) => moved.push(name.as_str()),
            None => gone.push(name.as_str()),
        }
    }
    for name in observed.keys() {
        if !committed.contains_key(name) {
            added.push(name.as_str());
        }
    }
    if moved.is_empty() && gone.is_empty() && added.is_empty() {
        if kept != rendered {
            return Err(LockError::NonCanonical(path.to_owned()));
        }
        return Ok(format!(
            "{count} item(s) held, {skipped} committed item(s) not examined",
            count = observed.len()
        ));
    }

    Err(changed_lock(&moved, &gone, &added))
}

fn changed_lock(moved: &[&str], gone: &[&str], added: &[&str]) -> LockError {
    let mut report = format!(
        "the behavior lock moved: {moved} item(s) changed, {gone} no longer produced, {added} new.\n\
         Every digest is a function of the corpus and the code alone, so an item that moved is a change in what the library does.\n\
         Read what changed, state why in the commit message, and run with {BLESS}=1 to adopt it.\n",
        moved = moved.len(),
        gone = gone.len(),
        added = added.len(),
    );
    for (heading, names) in [
        ("changed", moved),
        ("no longer produced", gone),
        ("new", added),
    ] {
        for name in names.iter().take(LISTED) {
            report.push_str("  ");
            report.push_str(heading);
            report.push_str(": ");
            report.push_str(name);
            report.push('\n');
        }
        if let Some(rest) = names.get(LISTED..)
            && !rest.is_empty()
        {
            report.push_str("  ");
            report.push_str(heading);
            report.push_str(": and ");
            report.push_str(&rest.len().to_string());
            report.push_str(" more\n");
        }
    }
    LockError::Changed(report)
}

/// The lock as it is committed: one `name digest` line per item, sorted by name.
fn render(observed: &BTreeMap<String, String>) -> String {
    let mut rendered = String::new();
    for (name, digest) in observed {
        rendered.push_str(name);
        rendered.push(' ');
        rendered.push_str(digest);
        rendered.push('\n');
    }
    rendered
}

/// Read committed lock lines back, refusing a line that is not `name digest` and a name stated twice.
fn parse(text: &str) -> Result<BTreeMap<String, String>, LockError> {
    let mut committed = BTreeMap::new();
    for (number, line) in (1..).zip(text.lines()) {
        let Some((name, digest)) = line.split_once(' ') else {
            return Err(LockError::MalformedLine {
                number,
                line: line.to_owned(),
            });
        };
        if committed
            .insert(name.to_owned(), digest.to_owned())
            .is_some()
        {
            return Err(LockError::DuplicateName {
                number,
                name: name.to_owned(),
            });
        }
    }
    Ok(committed)
}

/// Lowercase hexadecimal, two digits per byte.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
    }
    out
}
