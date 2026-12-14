// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every trace event that names a construct must cite the section that states it.
//!
//! [ADR 0013](../../../docs/adr/0013-rules-are-addressed-by-specification-address.md) makes an address the way this project cites a rule, and `xtask vocabulary` already holds every address the trace emits to one the specification actually numbers.
//! That catches an address that resolves to nothing.
//! It does not catch an address that resolves to the *wrong* rule, and three did: a warichu and a furiwake both cited §3.3.2, "Choice of Base Characters to be Annotated by Ruby", on the reasoning that they stack text onto sublines;
//! a tate-chu-yoko cited §3.2.4, the method for full-width Latin letters.
//! The conformance suite had §3.4.1, §3.7.2 and §3.2.5 the whole time, so the trace's own projection was the half that disagreed — and nothing compared them.
//!
//! This is that comparison, and it is mechanical: a fact that names a construct cites a rule whose own name in `spec/derived/rules.tsv` names that construct.
//! The rule names are the specification's own headings, generated from the vendored snapshot and digest-pinned, so this test reads the document rather than a second copy of an opinion about it.
//!
//! A diagnostic is held the same way, and it is the half an adopter and every reference engine read, because the conformance protocol carries a diagnostic's address and does not carry the trace.
//! `layout.widow` cited §3.1.9, the space after a closing bracket, a full stop or a comma at the line end, while the trace's `widow.pass` cited §3.5.4 for the decision the diagnostic reports; the suite had written the wrong address into its expectation, and both reference engines had copied it from there.
//! Every code the core reports is declared once with its address, `docs/error-codes.md` states that address to adopters, and the tests below hold every diagnostic to both and to the heading of the section it cites.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

mod check_support;
use check_support::check;
mod equality_support;
use equality_support::check_eq;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jlreq_core::trace::{Categories, Trace};
use jlreq_core::{
    Break, Cluster, ComposeError, Construct, Diagnostic, FlowLine, Frame, InputError, Paragraph,
    RegionPlan, Ruby, RubyKind, RubyRun, ShapedText, Size, Style, Widow, WritingMode, flow,
};

/// One trace kind, and a word the rule it cites must contain.
///
/// The word is the specification's own romanization, upper-cased the way `spec/derived/rules.tsv` renders a heading.
/// A kind absent from this table is one whose subject is not a named construct — a search decision, a boundary, a ladder rung — and those are left to `xtask vocabulary`'s existence check.
const CONSTRUCT_KINDS: [(&str, &str); 8] = [
    ("warichu.block", "WARICHU"),
    ("furiwake.block", "FURIWAKE"),
    ("tcy.group", "TATE_CHU_YOKO"),
    ("jidori.run", "JIDORI"),
    ("ruby.plan", "RUBY"),
    ("ruby.overhang", "RUBY"),
    ("ornament.emphasis", "EMPHASIS"),
    ("ornament.script", "SUPERSCRIPT"),
];

/// Whether the derived specification data is reachable from here.
///
/// It is not when this crate is a published `.crate` archive: `scripts/verify-crates.sh` extracts each package and runs its whole suite, and `spec/derived/` lives at the workspace root, outside every package.
/// The subject of this test is that data, so where it is absent there is nothing to check.
///
/// Nothing hides behind the silence.
/// `xtask derive --check` re-reads the vendored snapshot and fails on a changed byte, and it runs in the repository where the data always exists — so in the only place this check can be lost, a different gate has already failed.
fn derived_data_is_present() -> bool {
    fs::metadata(workspace_root().join("spec/derived/rules.tsv"))
        .is_ok_and(|metadata| metadata.is_file())
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Every inventoried rule address, with the specification's own heading for it.
fn rule_names() -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let source = fs::read_to_string(workspace_root().join("spec/derived/rules.tsv"))?;
    Ok(source
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let mut cells = line.split('\t');
            let address = cells.next()?;
            let name = cells.next()?;
            (address != "address").then(|| (address.to_owned(), name.to_owned()))
        })
        .collect())
}

fn shaped(source: &str, frame: Frame) -> Result<ShapedText, InputError> {
    let clusters = source.char_indices().map(|(start, character)| {
        Cluster::new(
            start..start.saturating_add(character.len_utf8()),
            jlreq_core::InlineExtent::from_units(1_000),
        )
    });
    ShapedText::new(source, Size::square(1_000)?, frame, clusters)
}

/// One paragraph holding every construct whose trace event names one.
fn every_construct() -> Result<Paragraph, InputError> {
    let source = "本文注解図表番号ル圏上";
    Paragraph::builder(
        shaped(source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(60_000),
    )
    .constructs([
        Construct::warichu(0..6),
        Construct::furiwake(6..12, 2, jlreq_core::BlockExtent::from_units(100)),
        Construct::tate_chu_yoko(12..18),
        Construct::jidori(18..24, 4),
        Construct::ruby(Ruby::new(
            RubyKind::Mono,
            24..27,
            shaped("るび", Frame::FullEm)?,
            [RubyRun::new(24..27, 0..6)],
        )?),
        Construct::emphasis_dots(27..30, '\u{fe45}'),
        Construct::script(30..33, shaped("2", Frame::Proportional)?),
    ])
    .breaks([
        Break::allowed(6),
        Break::allowed(9),
        Break::allowed(12),
        Break::allowed(18),
        Break::allowed(24),
        Break::allowed(27),
        Break::allowed(30),
    ])
    .writing_mode(WritingMode::VerticalRl)
    .build()
}

#[test]
fn a_construct_event_cites_the_section_that_states_that_construct() -> Result<(), Box<dyn Error>> {
    if !derived_data_is_present() {
        return Ok(());
    }
    let names = rule_names()?;
    let paragraph = every_construct()?;
    let mut trace = Trace::with_categories(Categories::ALL);
    let _composed = jlreq_core::compose_traced(&paragraph, &Style::default(), &mut trace);
    check!(!trace.is_truncated());

    let mut checked = Vec::new();
    for event in trace.events() {
        let Some((kind, word)) = CONSTRUCT_KINDS
            .iter()
            .find(|(kind, _)| *kind == event.kind())
        else {
            continue;
        };
        let address = event
            .jlreq()
            .map(|address| address.to_string())
            .unwrap_or_default();
        let heading = names.get(&address).cloned().unwrap_or_else(String::new);
        check!(
            heading.contains(word),
            "`{kind}` cites §{address}, whose heading is `{heading}`; a trace event that \
             names a construct cites the section that states that construct (ADR 0013)"
        );
        checked.push(*kind);
    }
    checked.sort_unstable();
    checked.dedup();
    let mut wanted: Vec<&str> = CONSTRUCT_KINDS.iter().map(|(kind, _)| *kind).collect();
    wanted.sort_unstable();
    check_eq!(
        checked,
        wanted,
        "the fixture no longer reaches every construct event this test checks, so an \
         address could move without being compared"
    );
    Ok(())
}

/// A reference mark cites the section that states it, which the inventory does not list.
///
/// §4.2.3 "The Processing of the Reference Mark" is a section of the document rather than a rule of the conformance inventory, so it is resolved against `spec/derived/anchors.tsv` the way `xtask vocabulary` resolves every trace address.
#[test]
fn the_reference_mark_event_cites_its_own_section() -> Result<(), Box<dyn Error>> {
    if !derived_data_is_present() {
        return Ok(());
    }
    let source = fs::read_to_string(workspace_root().join("spec/derived/anchors.tsv"))?;
    let heading = source
        .lines()
        .find_map(|line| {
            let mut cells = line.split('\t');
            let address = cells.next()?;
            let _anchor = cells.next()?;
            let english = cells.next()?;
            (address == "4.2.3").then(|| english.to_owned())
        })
        .unwrap_or_default();
    check!(
        heading.to_ascii_uppercase().contains("REFERENCE MARK"),
        "§4.2.3 is `{heading}`, which is not where a reference mark is stated"
    );
    Ok(())
}

/// One diagnostic code, and a word the heading of the rule it cites must contain, or `None` where it cites no rule.
///
/// The word is the specification's own, upper-cased the way `spec/derived/rules.tsv` renders a heading, and it names what the code reports rather than where the composer happened to notice it.
/// The two block-axis codes cite nothing, because cutting lines into regions answers no sentence of JLReq (ADR 0034).
/// `docs/error-codes.md` lists every code this crate reports and `xtask repository` holds that list to the source in both directions.
/// So a new code reaches that list, `a_diagnostic_cites_the_one_address_the_reference_publishes` fails until the fixture reaches the code, and `a_diagnostic_cites_the_section_that_states_its_rule` fails until it has a row here.
const DIAGNOSTIC_RULES: [(&str, Option<&str>); 5] = [
    ("layout.overfull", Some("LINE_ADJUSTMENT")),
    ("layout.widow", Some("WIDOW")),
    (
        "layout.frame-contradicts-advance",
        Some("POSITIONING_OF_PUNCTUATION_MARKS"),
    ),
    ("layout.region-overfull", None),
    ("layout.regions-exhausted", None),
];

/// `layout.invalid-option` is the facade's, and it shares this crate's `layout.` namespace.
const FACADE_LAYOUT_CODE: &str = "layout.invalid-option";

/// Every layout diagnostic row `docs/error-codes.md` publishes for this crate, as its code and its JLReq cell.
///
/// The cell is `§3.5.4` for an address and `none` for no rule; `a_diagnostic_cites_the_one_address_the_reference_publishes` reads it.
fn published_rows(table: &str) -> Vec<(String, String)> {
    table
        .lines()
        .filter(|line| line.starts_with("| `layout."))
        .filter_map(|line| {
            let mut cells = line.split('|').map(str::trim).skip(1);
            let code = cells.next()?.trim_matches('`');
            let cell = cells.next()?;
            (code != FACADE_LAYOUT_CODE).then(|| (code.to_owned(), cell.to_owned()))
        })
        .collect()
}

#[test]
fn only_the_diagnostic_table_assigns_layout_rule_addresses() {
    let table = concat!(
        "## Composition errors\n\n",
        "| `layout.line-does-not-fit` | A page error. |\n",
        "| `layout.table-does-not-fit` | A table error. |\n",
        "## Layout diagnostics\n\n",
        "| `layout.widow` | §3.5.4 | A short line. |\n",
        "| `layout.unknown` | none | An unrecognized code. |\n",
        "## Other errors\n\n",
        "| `layout.invalid-option` | An option error. |\n",
    );
    assert_eq!(
        published_rows(table),
        [
            ("layout.widow".to_owned(), "§3.5.4".to_owned()),
            ("layout.unknown".to_owned(), "none".to_owned()),
        ]
    );
}

/// The inputs that reach every diagnostic this crate reports, each the smallest that reaches its code.
///
/// They are the inputs `tests/error_reachability.rs` witnesses the codes with: two ideographs on a measure of one, one cluster under a widow minimum of two, and a comma on the ideographic frame at an advance of 400, composed; and three lines of 1,000 flowed into regions of 500 and into a single region of 1,000.
struct Witnesses {
    /// The paragraphs that reach `layout.overfull`, `layout.widow` and `layout.frame-contradicts-advance`.
    paragraphs: [Paragraph; 3],
    /// The run the two plans flow.
    run: [FlowLine; 3],
    /// The plans that reach `layout.region-overfull` and `layout.regions-exhausted`.
    plans: [RegionPlan; 2],
}

/// Build every witness.
fn witnesses() -> Result<Witnesses, InputError> {
    Ok(Witnesses {
        paragraphs: [
            Paragraph::builder(
                shaped("日本", Frame::FullEm)?,
                jlreq_core::InlineExtent::from_units(1_000),
            )
            .build()?,
            Paragraph::builder(
                shaped("日", Frame::FullEm)?,
                jlreq_core::InlineExtent::from_units(4_000),
            )
            .widow(Widow::MinimumClusters(2))
            .build()?,
            Paragraph::builder(
                ShapedText::new(
                    "、",
                    Size::square(1_000)?,
                    Frame::FullEm,
                    [Cluster::new(
                        0..3,
                        jlreq_core::InlineExtent::from_units(400),
                    )],
                )?,
                jlreq_core::InlineExtent::from_units(4_000),
            )
            .build()?,
        ],
        run: [
            FlowLine::new(0..3, jlreq_core::BlockExtent::from_units(1_000), 0)?,
            FlowLine::new(3..6, jlreq_core::BlockExtent::from_units(1_000), 0)?,
            FlowLine::new(6..9, jlreq_core::BlockExtent::from_units(1_000), 0)?,
        ],
        plans: [
            RegionPlan::builder(jlreq_core::BlockExtent::from_units(500)).build()?,
            RegionPlan::builder(jlreq_core::BlockExtent::from_units(1_000))
                .count(1)
                .build()?,
        ],
    })
}

/// Every diagnostic the witnesses reach, in the order they are listed.
fn every_diagnostic(witnesses: &Witnesses) -> Result<Vec<Diagnostic>, ComposeError> {
    let style = Style::default();
    let mut found = Vec::new();
    for paragraph in &witnesses.paragraphs {
        found.extend_from_slice(jlreq_core::compose(paragraph, &style)?.diagnostics());
    }
    for plan in &witnesses.plans {
        found.extend_from_slice(flow(&witnesses.run, plan)?.diagnostics());
    }
    Ok(found)
}

/// What is wrong with the address one diagnostic cites, if anything.
fn misaddressed(diagnostic: &Diagnostic, names: &BTreeMap<String, String>) -> Option<String> {
    let code = diagnostic.code();
    let Some((_, word)) = DIAGNOSTIC_RULES.iter().find(|(known, _)| *known == code) else {
        return Some(format!(
            "`{code}` has no row in DIAGNOSTIC_RULES; add it with the word the heading of the \
             rule it reports contains, or `None` if no sentence of JLReq states one"
        ));
    };
    match (diagnostic.jlreq(), word) {
        (None, None) => None,
        (Some(address), None) => Some(format!(
            "`{code}` cites §{address}, but no sentence of JLReq states what it reports"
        )),
        (None, Some(word)) => Some(format!(
            "`{code}` cites nothing, but the rule it reports is a section whose heading names \
             {word}"
        )),
        (Some(address), Some(word)) => {
            let address = address.to_string();
            let heading = names.get(&address).map_or("", String::as_str);
            (!heading.contains(word)).then(|| {
                format!(
                    "`{code}` cites §{address}, whose heading is `{heading}`; a diagnostic \
                     cites the section that states the rule it reports, whose heading names \
                     {word} (ADR 0013)"
                )
            })
        },
    }
}

#[test]
fn a_diagnostic_cites_the_section_that_states_its_rule() -> Result<(), Box<dyn Error>> {
    if !derived_data_is_present() {
        return Ok(());
    }
    let names = rule_names()?;
    let diagnostics = every_diagnostic(&witnesses()?)?;
    let wrong: Vec<String> = diagnostics
        .iter()
        .filter_map(|diagnostic| misaddressed(diagnostic, &names))
        .collect();
    if !wrong.is_empty() {
        return Err(format!(
            "{count} diagnostic(s) cite the wrong rule:\n{report}",
            count = wrong.len(),
            report = wrong.join("\n")
        )
        .into());
    }

    let reached: BTreeSet<&str> = diagnostics.iter().map(Diagnostic::code).collect();
    let tabled: BTreeSet<&str> = DIAGNOSTIC_RULES.iter().map(|(code, _)| *code).collect();
    if reached != tabled {
        return Err(format!(
            "the fixture reaches {reached:?} and DIAGNOSTIC_RULES holds {tabled:?}, so an \
             address could move without being compared"
        )
        .into());
    }
    Ok(())
}

#[test]
fn a_diagnostic_cites_the_one_address_the_reference_publishes() -> Result<(), Box<dyn Error>> {
    let table = match fs::read_to_string(workspace_root().join("docs/error-codes.md")) {
        Ok(table) => table,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let mut stated: BTreeMap<String, BTreeSet<Option<String>>> = BTreeMap::new();
    for (code, cell) in published_rows(&table) {
        let address = match cell.as_str() {
            "none" => None,
            cited => Some(
                cited
                    .strip_prefix('§')
                    .ok_or_else(|| format!("`{code}` states `{cited}`, not `§x.y` or `none`"))?
                    .to_owned(),
            ),
        };
        stated.insert(code, BTreeSet::from([address]));
    }
    let mut cited: BTreeMap<String, BTreeSet<Option<String>>> = BTreeMap::new();
    for diagnostic in every_diagnostic(&witnesses()?)? {
        cited
            .entry(diagnostic.code().to_owned())
            .or_default()
            .insert(diagnostic.jlreq().map(|address| address.to_string()));
    }
    if cited != stated {
        return Err(format!(
            "every layout diagnostic cites one address, the one docs/error-codes.md publishes \
             for its code, and the fixture reaches every code published there; the fixture \
             cites {cited:?} and the reference publishes {stated:?}"
        )
        .into());
    }
    Ok(())
}
