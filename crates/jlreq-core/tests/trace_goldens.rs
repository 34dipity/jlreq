// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Committed decision traces, held byte for byte.
//!
//! The census compares engine responses during full verification.
//! A trace can detect a change in spacing rules, surcharge, or search depth even when the layout stays the same.
//! The Rust tests check identical traces on Linux, Windows, and macOS.
//!
//! Cargo builds the recorder when `JLREQ_BLESS=1` is set for the test command.
//! Run the test through Cargo so a change in the variable rebuilds the executable.
//! A golden that changes without a reason stated in the commit message is the finding, not the noise.

mod text_support;

use std::error::Error;
use std::fmt::{self, Write as _};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jlreq_core::trace::{Categories, Trace};

mod check_support;
mod trace_support;
use check_support::check;
mod equality_support;
use equality_support::check_eq;

use jlreq_core::{
    Break, Cluster, Construct, Frame, InputError, Paragraph, Ruby, RubyKind, RubyRun, ShapedText,
    Size, Style, TabAlignment, TabStop, Widow, WritingMode,
};
use trace_support as trace_diff;

/// The environment variable that rewrites the goldens instead of comparing them.
const BLESS: &str = "JLREQ_BLESS";

/// One recorded scenario: a name, a paragraph, and the policy it is set under.
struct Scenario {
    name: &'static str,
    /// What this case is here to hold, printed into the golden so a diff explains itself.
    intent: &'static str,
    paragraph: Paragraph,
    style: Style,
    categories: Categories,
}

fn shaped(source: &str, frame: Frame) -> Result<ShapedText, InputError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, jlreq_core::InlineExtent::from_units(1_000)));
    ShapedText::new(source, Size::square(1_000)?, frame, clusters)
}

fn every_boundary(source: &str) -> impl Iterator<Item = Break> + '_ {
    source
        .char_indices()
        .skip(1)
        .map(|(offset, _)| Break::allowed(offset))
}

fn plain(source: &str, extent: i32, mode: WritingMode) -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped(source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(extent),
    )
    .breaks(every_boundary(source))
    .writing_mode(mode)
    .build()
}

fn ruby_trace_paragraph() -> Result<Paragraph, InputError> {
    let ruby_source = "日本語組版";
    Paragraph::builder(
        shaped(ruby_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(2_000),
    )
    .constructs([Construct::ruby(Ruby::new(
        RubyKind::Mono,
        0..3,
        shaped("にほ", Frame::FullEm)?,
        [RubyRun::new(0..3, 0..6)],
    )?)])
    .breaks(every_boundary(ruby_source))
    .build()
}

fn classification_trace_paragraph() -> Result<Paragraph, InputError> {
    let classification_source = "日、本語ルビ";
    Paragraph::builder(
        shaped(classification_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .constructs([Construct::ruby(Ruby::new(
        RubyKind::Mono,
        12..18,
        shaped("るび", Frame::FullEm)?,
        [RubyRun::new(12..15, 0..3), RubyRun::new(15..18, 3..6)],
    )?)])
    .breaks([
        Break::allowed(3),
        Break::allowed(6),
        Break::allowed(9),
        Break::allowed(12),
    ])
    .build()
}

fn warichu_trace_paragraph() -> Result<Paragraph, InputError> {
    let warichu_source = "本文（注記）本文";
    Paragraph::builder(
        shaped(warichu_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::warichu(6..18)])
    .breaks([
        Break::allowed(3),
        Break::allowed(6),
        Break::allowed(18),
        Break::allowed(21),
    ])
    .build()
}

fn furiwake_trace_paragraph() -> Result<Paragraph, InputError> {
    let furiwake_source = "前振分ける文字後";
    Paragraph::builder(
        shaped(furiwake_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::furiwake(
        3..21,
        2,
        jlreq_core::BlockExtent::from_units(100),
    )])
    .breaks([Break::allowed(3), Break::allowed(12), Break::allowed(21)])
    .build()
}

fn tcy_trace_paragraph() -> Result<Paragraph, InputError> {
    let tcy_source = "第12章";
    Paragraph::builder(
        shaped(tcy_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::tate_chu_yoko(3..5)])
    .writing_mode(WritingMode::VerticalRl)
    .breaks([Break::allowed(3), Break::allowed(5)])
    .build()
}

fn tab_trace_paragraph() -> Result<Paragraph, InputError> {
    let tab_source = "前\t後\t末";
    Paragraph::builder(
        shaped(tab_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .tab_stops([
        TabStop::new(
            jlreq_core::InlineExtent::from_units(3_000),
            TabAlignment::Start,
        )?,
        TabStop::new(
            jlreq_core::InlineExtent::from_units(7_000),
            TabAlignment::End,
        )?,
    ])
    .breaks(every_boundary(tab_source))
    .build()
}

fn widow_trace_paragraph() -> Result<Paragraph, InputError> {
    let widow_source = "日本語組版処理の要件を読む";
    Paragraph::builder(
        shaped(widow_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(4_000),
    )
    .breaks(every_boundary(widow_source))
    .widow(Widow::MinimumClusters(3))
    .build()
}

fn ornament_trace_paragraph() -> Result<Paragraph, InputError> {
    let ornament_source = "圏点合印上付";
    Paragraph::builder(
        shaped(ornament_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .constructs([
        Construct::emphasis_dots(0..6, '\u{fe45}'),
        Construct::reference_mark(6..12, shaped("注", Frame::FullEm)?),
        Construct::script(12..18, shaped("2", Frame::Proportional)?),
    ])
    .breaks([Break::allowed(6), Break::allowed(12)])
    .build()
}

fn jidori_trace_paragraph() -> Result<Paragraph, InputError> {
    let jidori_source = "前中央後";
    Paragraph::builder(
        shaped(jidori_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .constructs([Construct::jidori(3..9, 4)])
    .breaks([Break::allowed(3), Break::allowed(9)])
    .build()
}

fn plain_corpus() -> Result<Vec<Scenario>, InputError> {
    Ok(vec![
        Scenario {
            name: "horizontal-plain",
            intent: "the ordinary case: an even paragraph broken to fit a narrow measure",
            paragraph: plain("日本語組版処理の要件", 3_000, WritingMode::HorizontalTb)?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "vertical-plain",
            intent: "the same text set vertically, which must reach the same decisions",
            paragraph: plain("日本語組版処理の要件", 3_000, WritingMode::VerticalRl)?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "single-line",
            intent: "a measure wide enough that the search never rejects a candidate",
            paragraph: plain("日本語組版", 60_000, WritingMode::HorizontalTb)?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "punctuation-mojikumi",
            intent: "the five half-width punctuation classes, where Table 1 supplies the space",
            paragraph: plain("日、本。語（版）字", 2_500, WritingMode::HorizontalTb)?,
            style: Style::book_2020(),
            categories: Categories::DEFAULT.with(Categories::SPACING),
        },
        Scenario {
            name: "kinsoku-refusal",
            intent: "a closing bracket at a boundary, which kinsoku refuses as a break",
            paragraph: plain("あ（い）う（え）お", 2_000, WritingMode::HorizontalTb)?,
            style: Style::default(),
            categories: Categories::DEFAULT.with(Categories::KINSOKU),
        },
        Scenario {
            name: "search-candidates",
            intent: "every pair the search weighed, including the ones it charged and dropped",
            paragraph: plain("日本語組版処理", 2_000, WritingMode::HorizontalTb)?,
            style: Style::default(),
            categories: Categories::ALL,
        },
        Scenario {
            name: "mixed-script",
            intent: "a Japanese/Western boundary, where the expansion opportunity lives",
            paragraph: plain("和文Latin和文", 2_500, WritingMode::HorizontalTb)?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "hanging-punctuation",
            intent: "a comma at a line end under the book profile, which hangs it past the measure",
            paragraph: plain(
                "あいう、えおか、きくけ、こ",
                3_000,
                WritingMode::HorizontalTb,
            )?,
            style: Style::book_2020(),
            categories: Categories::DEFAULT,
        },
    ])
}

fn annotated_corpus() -> Result<Vec<Scenario>, InputError> {
    Ok(vec![
        Scenario {
            name: "mono-ruby",
            intent: "a construct on the line, which stops the indexed fast measurement",
            paragraph: ruby_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "warichu",
            intent: "a warichu block, whose two sublines are cut inside one line's advance",
            paragraph: warichu_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "furiwake",
            intent: "a furiwake block, whose text is dealt across declared columns",
            paragraph: furiwake_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT,
        },
        Scenario {
            name: "tate-chu-yoko",
            intent: "digits set upright inside vertical writing, which rotate their neighbors",
            paragraph: tcy_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT.with(Categories::PLACE_CLUSTERS),
        },
        Scenario {
            name: "classification",
            intent: "what class each occurrence composes under, and what a construct overrode",
            paragraph: classification_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::CLASSIFY.with(Categories::TRIM),
        },
        Scenario {
            name: "tab-stops",
            intent: "two tab signs, one reaching a start stop and one an end stop",
            paragraph: tab_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT.with(Categories::TABS),
        },
        Scenario {
            name: "widow",
            intent: "a last line under the caller's minimum, bought by shortening the line before",
            paragraph: widow_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT.with(Categories::WIDOW),
        },
        Scenario {
            name: "ornaments",
            intent: "emphasis dots, a reference mark and a superscript on one line",
            paragraph: ornament_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT.with(Categories::ORNAMENT),
        },
        Scenario {
            name: "jidori",
            intent: "a run set to more cells than it occupies, and where the room went",
            paragraph: jidori_trace_paragraph()?,
            style: Style::default(),
            categories: Categories::DEFAULT.with(Categories::JIDORI),
        },
    ])
}

/// The recorded corpus.
///
/// Each case is here because it reaches a decision the others do not.
/// Adding a case is cheap and adds coverage; removing one removes a guard, so say why in the commit.
fn corpus() -> Result<Vec<Scenario>, InputError> {
    let mut scenarios = plain_corpus()?;
    scenarios.extend(annotated_corpus()?);
    Ok(scenarios)
}

/// The fixture writer exists only in an update build of the trace test.
mod recording {
    use std::fs;
    use std::io::{self, Write as _};
    use std::path::Path;

    pub(super) struct Recorder<'a>(&'a Path);

    impl<'a> Recorder<'a> {
        pub(super) fn requested(directory: &'a Path) -> io::Result<Option<Self>> {
            if option_env!("JLREQ_BLESS").is_none() {
                return Ok(None);
            }
            match fs::DirBuilder::new().recursive(false).create(directory) {
                Ok(()) => {},
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if !fs::symlink_metadata(directory)?.is_dir() {
                        return Err(error);
                    }
                },
                Err(error) => return Err(error),
            }
            Ok(Some(Self(directory)))
        }

        pub(super) fn record(&self, name: &str, rendered: &str) -> io::Result<()> {
            let path = self.0.join(name);
            fs::File::options()
                .write(true)
                .create(true)
                .truncate(true)
                .open(path)?
                .write_all(rendered.as_bytes())
        }
    }
}

fn goldens_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("goldens")
}

/// Render one scenario, header and all, exactly as it is stored.
///
/// The header states the outcome as well as the reasoning, so a golden that changes tells the reader immediately whether the answer moved with it or only the route to it.
fn render(scenario: &Scenario) -> Result<String, fmt::Error> {
    let mut trace = Trace::with_categories(scenario.categories);
    let outcome = jlreq_core::compose_traced(&scenario.paragraph, &scenario.style, &mut trace);

    let mut rendered = String::new();
    writeln!(rendered, "# {name}", name = scenario.name)?;
    writeln!(rendered, "# {intent}", intent = scenario.intent)?;
    match outcome {
        Ok(layout) => writeln!(
            rendered,
            "# lines={lines} diagnostics={diagnostics}",
            lines = layout.lines().len(),
            diagnostics = layout.diagnostics().len()
        )?,
        Err(error) => {
            if let Some((resource, limit, observed)) = error.resource_limit() {
                writeln!(
                    rendered,
                    "# refused resource={resource:?} limit={limit} observed={observed}"
                )?;
            } else {
                writeln!(rendered, "# refused code={}", error.code())?;
            }
        },
    }
    write!(rendered, "{trace}")?;
    Ok(rendered)
}

#[test]
fn every_recorded_trace_matches_its_golden() -> Result<(), Box<dyn Error>> {
    let directory = goldens_directory();
    let recorder = recording::Recorder::requested(&directory)?;
    let mut differences = Vec::new();
    let mut expected_names = Vec::new();
    for scenario in corpus()? {
        let name = format!("{}.txt", scenario.name);
        let rendered = render(&scenario)?;
        if let Some(writer) = &recorder {
            writer.record(&name, &rendered)?;
            continue;
        }
        let path = directory.join(&name);
        expected_names.push(name);
        match fs::read_to_string(&path) {
            Ok(stored) if stored == rendered => {},
            Ok(stored) => differences.push(format!(
                "{name}: the recorded trace changed\n{explained}\n--- stored\n{stored}--- \
                 observed\n{rendered}",
                name = scenario.name,
                explained = trace_diff::explain(&stored, &rendered)
                    .iter()
                    .map(|finding| format!("  {finding}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )),
            Err(error) => differences.push(format!(
                "{name}: {} could not be read ({error})",
                path.display(),
                name = scenario.name,
            )),
        }
    }

    if recorder.is_none() {
        let mut stray = Vec::new();
        for entry in fs::read_dir(&directory)? {
            let name = entry?.file_name().into_string().map_err(|name| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("a golden name is not UTF-8: {name:?}"),
                )
            })?;
            if !expected_names.contains(&name) {
                stray.push(name);
            }
        }
        stray.sort();
        for name in stray {
            differences.push(format!("{name}: no scenario records this golden any more"));
        }
    }

    check!(
        differences.is_empty(),
        "{count} recorded trace(s) no longer match. A layout change that moves one is the \
         finding, not the noise: read the diff, and if it is intended re-run with \
         {BLESS}=1 and say why in the commit message.\n\n{report}",
        count = differences.len(),
        report = differences.join("\n"),
    );
    Ok(())
}

/// The corpus must keep reaching the decisions it was assembled to reach.
///
/// Without this, a scenario could quietly stop exercising its family — a narrowed measure,
/// a construct that no longer lowers — and the golden would keep passing while guarding nothing.
#[test]
fn the_corpus_still_reaches_every_family_it_names() -> Result<(), Box<dyn Error>> {
    let mut seen = Vec::new();
    for scenario in corpus()? {
        let mut trace = Trace::with_categories(scenario.categories);
        jlreq_core::compose_traced(&scenario.paragraph, &scenario.style, &mut trace)?;
        check!(
            !trace.is_truncated(),
            "{}: the recorded trace hit its ceiling, so the golden is incomplete",
            scenario.name
        );
        for event in trace.events() {
            if !seen.contains(&event.kind()) {
                seen.push(event.kind());
            }
        }
    }
    seen.sort_unstable();

    check_eq!(
        seen,
        [
            "classify.cluster",
            "expand.residual",
            "expand.site",
            "expand.stage",
            "furiwake.block",
            "hang.line-end",
            "jidori.run",
            "line.finished",
            "line.fit",
            "ornament.emphasis",
            "ornament.reference-mark",
            "ornament.script",
            "place.cluster",
            "prepare.paragraph",
            "reduce.site",
            "reduce.stage",
            "ruby.overhang",
            "ruby.plan",
            "search.bound-stop",
            "search.candidate",
            "search.chosen",
            "search.refused-candidate",
            "space.boundary",
            "tab.stop",
            "tcy.group",
            "trim.frame",
            "warichu.block",
            "widow.pass",
        ],
        "the corpus no longer reaches the families it was assembled for"
    );
    Ok(())
}

/// The corpus was assembled to make the composer's reasoning branch, which makes it the widest set of composed layouts in the crate — every kinsoku level, both writing modes,
/// hanging punctuation, ruby, warichu, furiwake, and tate-chu-yoko.
/// Holding every one of them against [`jlreq_core::verify`] costs nothing here and gives each invariant far more witnesses than its own unit tests can.
#[test]
fn every_scenario_composes_a_sound_layout() -> Result<(), Box<dyn Error>> {
    for scenario in corpus()? {
        let Ok(layout) = jlreq_core::compose(&scenario.paragraph, &scenario.style) else {
            continue;
        };
        let report = jlreq_core::verify::inspect(&layout, &scenario.paragraph);
        check!(report.is_sound(), "{}: {report}", scenario.name);
    }
    Ok(())
}

/// Recording must not change the answer, on the same corpus the goldens are cut from.
#[test]
fn recording_does_not_change_the_layout_of_any_recorded_scenario() -> Result<(), Box<dyn Error>> {
    for scenario in corpus()? {
        let mut trace = Trace::with_categories(Categories::ALL);
        let plain_result = jlreq_core::compose(&scenario.paragraph, &scenario.style);
        let traced_result =
            jlreq_core::compose_traced(&scenario.paragraph, &scenario.style, &mut trace);
        check_eq!(
            plain_result,
            traced_result,
            "{}: recording changed the answer",
            scenario.name
        );
    }
    Ok(())
}
