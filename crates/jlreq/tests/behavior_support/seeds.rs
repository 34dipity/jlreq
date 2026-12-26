// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The committed fuzz seeds, each decoded the way its harness decodes it and recorded as one lock item.
//!
//! A seed is a byte string that means nothing until a harness reads it, so the reading is transcribed here from `fuzz/fuzz_targets/`, target by target.
//! Where a harness asserts a property, this records the values the property is about instead, since the lock's question is whether the answer moved and not whether it is sound.
//! The seeds live outside every published crate, so this module runs only inside the repository.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use jlreq::{
    BaseDirection, DocumentBuilder, FontLibrary, LayoutEngine, LayoutOptions, ParagraphStyle,
    ResourceLimits, SpanStyle, TabAlignment, TabStop, Widow, WritingMode, replay,
};
use jlreq_core::trace::{Categories, Trace};
use jlreq_core::{
    Alignment, Break, Cluster, Composer, CompositionLimits, Construct, FlowLine, Frame, InputError,
    Paragraph, RegionPlan, Ruby, RubyKind, RubyRun, ShapedText, Size, Style,
    TabStop as CoreTabStop,
};

use crate::bytes::byte_text;
use crate::facade;
use crate::lock::{self, Record};
use crate::options_support::layout_options;
use crate::{BehaviorError, Corpus};

/// A seed's reading: its bytes in, its record out.
type Decoder = fn(&[u8]) -> Result<Record, BehaviorError>;

/// The harnesses whose seeds are locked, each with the decoder transcribed from it.
const HARNESSES: [(&str, Decoder); 4] = [
    ("composition", composition),
    ("high_level_layout", high_level_layout),
    ("region_flow", region_flow),
    ("replay_bundle", replay_bundle),
];

/// Every seed of every locked harness, named `seed/<harness>/<file>`.
pub(crate) fn collect(corpus: &mut Corpus, fuzz: &Path) -> Result<(), BehaviorError> {
    for (harness, decode) in HARNESSES {
        let directory = fuzz.join("seeds").join(harness);
        let mut seeds = Vec::new();
        for entry in fs::read_dir(&directory)
            .map_err(|error| format!("{path}: {error}", path = directory.display()))?
        {
            let path = entry?.path();
            if fs::metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| format!("{path} is not named in UTF-8", path = path.display()))?
                    .to_owned();
                seeds.push((name, path));
            }
        }
        if seeds.is_empty() {
            return Err(format!(
                "{path} holds no seed; the lock cannot state what the harness answers",
                path = directory.display()
            )
            .into());
        }
        for (name, path) in seeds {
            let bytes = fs::read(&path)?;
            corpus.item(format!("seed/{harness}/{name}"), decode(&bytes)?)?;
        }
    }
    Ok(())
}

/// A core input refusal: its code, its message and its rendering.
fn input_error(record: &mut Record, error: &InputError) {
    record.label("input-error");
    record.text(error.code().as_str());
    record.text(error.message());
    record.text(&error.to_string());
}

/// The byte at `index`, wrapping, as `fuzz_targets/composition.rs` reads it.
fn byte(data: &[u8], index: usize) -> u8 {
    data.get(index.checked_rem(data.len()).unwrap_or(0))
        .copied()
        .unwrap_or(0)
}

/// A shaped annotation of half-em clusters.
fn annotation(source: &str) -> Result<ShapedText, InputError> {
    let clusters = crate::scenarios::character_ranges(source)
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(500)));
    ShapedText::new(source, Size::square(500)?, Frame::FullEm, clusters)
}

/// The one construct a structured composition seed places on its first cluster.
fn structure(selector: u8, base_end: usize) -> Result<Construct, InputError> {
    let range = 0..base_end;
    Ok(match selector % 9 {
        0 => {
            let reading = annotation("かな")?;
            let run = RubyRun::new(range.clone(), 0..reading.source().len());
            Construct::ruby(Ruby::new(RubyKind::Group, range, reading, [run])?)
        },
        1 => Construct::tate_chu_yoko(range),
        2 => Construct::emphasis_dots(range, '・'),
        3 => Construct::warichu(range),
        4 => Construct::furiwake(range, 1, jlreq_core::BlockExtent::zero()),
        5 => Construct::jidori(range, 2),
        6 => Construct::reference_mark(range, annotation("※")?),
        7 => Construct::script(range, annotation("注")?),
        _ => Construct::formula(range),
    })
}

/// The profile a composition seed selects.
const fn style(selector: u8) -> Style {
    match selector % 5 {
        0 => Style::jlreq_2020(),
        1 => Style::book_2020(),
        2 => Style::magazine_2020(),
        3 => Style::newspaper_2020(),
        _ => Style::jis_reading_2020(),
    }
}

/// The paragraph a composition seed builds, or the refusal building it met.
fn composition_paragraph(data: &[u8]) -> Result<Result<Paragraph, InputError>, InputError> {
    let repeated = (0..=byte(data, 1) % 64).len();
    let source = match byte(data, 0) % 4 {
        0 => "日本Latin、組版。".repeat(repeated),
        1 => "12\t34".to_owned(),
        2 => byte_text(data),
        _ => "零幅病的入力".repeat(repeated),
    };
    let advance = composition_advance(byte(data, 2));
    let clusters: Vec<Cluster> = crate::scenarios::character_ranges(&source)
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(advance)))
        .collect();
    let base_end = clusters.first().map_or(0, |cluster| cluster.range().end);
    let text = ShapedText::new(
        source.clone(),
        Size::square(match byte(data, 3) % 3 {
            0 => 1,
            1 => 1_000,
            _ => i32::MAX,
        })?,
        if byte(data, 4) & 1 == 0 {
            Frame::FullEm
        } else {
            Frame::Proportional
        },
        clusters,
    )?;
    let use_structure = byte(data, 5) & 1 != 0;
    let breaks = composition_breaks(&source, data);
    let constructs = if use_structure {
        vec![structure(byte(data, 6), base_end)?]
    } else {
        Vec::new()
    };
    let tabs = if source.contains('\t') {
        vec![CoreTabStop::new(
            jlreq_core::InlineExtent::from_units(2_000),
            TabAlignment::Character('.'),
        )?]
    } else {
        Vec::new()
    };
    Ok(Paragraph::builder(
        text,
        jlreq_core::InlineExtent::from_units(match byte(data, 7) % 4 {
            0 => 1,
            1 => 1_000,
            2 => 20_000,
            _ => i32::MAX,
        }),
    )
    .breaks(breaks)
    .constructs(constructs)
    .tab_stops(tabs)
    .first_line_indent(jlreq_core::InlineExtent::from_units(
        if byte(data, 8) & 1 == 0 { 0 } else { i32::MAX },
    ))
    .alignment(match byte(data, 9) % 4 {
        0 => Alignment::Start,
        1 => Alignment::Center,
        2 => Alignment::End,
        _ => Alignment::Justify,
    })
    .widow(Widow::MinimumClusters(u16::from(byte(data, 10))))
    .writing_mode(if byte(data, 11) & 1 == 0 {
        WritingMode::HorizontalTb
    } else {
        WritingMode::VerticalRl
    })
    .build())
}

fn composition_breaks(source: &str, data: &[u8]) -> Vec<Break> {
    if byte(data, 5) & 1 != 0 {
        return Vec::new();
    }
    source
        .char_indices()
        .skip(1)
        .map(|(offset, _)| {
            if byte(data, offset).is_multiple_of(17) {
                Break::mandatory(offset)
            } else if byte(data, offset) & 1 == 0 {
                Break::allowed(offset)
            } else {
                Break::discretionary(offset)
            }
        })
        .collect()
}

const fn composition_advance(selector: u8) -> i32 {
    match selector % 5 {
        0 => 0,
        1 => 1,
        2 => 500,
        3 => 1_000,
        _ => i32::MAX,
    }
}

/// `fuzz_targets/composition.rs`: one paragraph composed under the seed's limits and profile, and its full trace when it is small enough for the harness to take one.
fn composition(data: &[u8]) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    if data.is_empty() {
        record.label("empty");
        return Ok(record);
    }
    let paragraph = match composition_paragraph(data)? {
        Ok(paragraph) => paragraph,
        Err(error) => {
            input_error(&mut record, &error);
            return Ok(record);
        },
    };
    let limits = if byte(data, 12) & 1 == 0 {
        CompositionLimits::default()
    } else {
        CompositionLimits::default().with_max_search_transitions(usize::from(byte(data, 13)))
    };
    let mut composer = Composer::with_limits(limits);
    let chosen = style(byte(data, 14));
    match composer.compose(&paragraph, &chosen) {
        Ok(layout) => {
            lock::core_layout(&mut record, &layout);
            if paragraph.text().clusters().len() <= 24 {
                let mut trace = Trace::with_categories(Categories::ALL);
                let traced = composer.compose_traced(&paragraph, &chosen, &mut trace);
                record.flag(traced.is_ok());
                record.text(&trace.to_string());
            }
        },
        Err(error) => lock::core_refusal(&mut record, &error),
    }
    Ok(record)
}

/// The options a high-level seed's first eight bytes select, or the refusal they meet.
fn high_level_options(controls: &[u8], text: &str) -> Result<LayoutOptions, jlreq::LayoutError> {
    let byte = |index: usize| controls.get(index).copied().unwrap_or_default();
    let line_extent = match byte(0) % 5 {
        0 => f32::NAN,
        1 => f32::INFINITY,
        2 => 0.0,
        3 => 1.0,
        _ => f32::from(byte(1)).mul_add(8.0, 16.0),
    };
    let font_size = match byte(2) % 4 {
        0 => f32::NEG_INFINITY,
        1 => 0.0,
        2 => 1.0,
        _ => f32::from(byte(3)).mul_add(0.25, 4.0),
    };
    let options = layout_options(line_extent, font_size)?
        .with_writing_mode(if byte(4) & 1 == 0 {
            WritingMode::HorizontalTb
        } else {
            WritingMode::VerticalRl
        })
        .with_base_direction(match byte(5) % 3 {
            0 => BaseDirection::Auto,
            1 => BaseDirection::LeftToRight,
            _ => BaseDirection::RightToLeft,
        })
        .with_limits(
            ResourceLimits::default()
                .with_max_input_bytes(text.len().max(16 * 1024))
                .with_max_fonts(4)
                .with_max_font_bytes(2 * 1024 * 1024)
                .with_max_paragraphs(512)
                .with_max_runs(16 * 1024)
                .with_max_glyphs(64 * 1024)
                .with_max_constructs(512)
                .with_max_core_operations(250_000),
        );
    let options = match options
        .with_widow(if byte(6) & 1 == 0 {
            Widow::Allow
        } else {
            Widow::MinimumClusters(u16::from(byte(6)))
        })
        .with_first_line_indent(f32::from(byte(7) % 32))
    {
        Ok(options) => options,
        Err(_) => layout_options(64.0, 8.0)?,
    };
    Ok(
        match TabStop::try_new(
            f32::from(byte(5)).mul_add(4.0, 1.0),
            TabAlignment::Character('.'),
        ) {
            Ok(stop) => options.with_tab_stops([stop]),
            Err(_) => options,
        },
    )
}

/// `fuzz_targets/high_level_layout.rs`: the text laid out with the valid face, the typed document the harness builds from it laid out and written as a bundle, and the seed itself offered as a font.
fn high_level_layout(data: &[u8]) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    let controls = data.get(..8).unwrap_or(data);
    let body = data.get(controls.len()..).unwrap_or_default();
    let text = byte_text(body.get(..body.len().min(16 * 1024)).unwrap_or_default());
    let byte = |index: usize| controls.get(index).copied().unwrap_or_default();
    let options = match high_level_options(controls, &text) {
        Ok(options) => options,
        Err(error) => {
            facade::error(&mut record, &error);
            return Ok(record);
        },
    };

    let mut valid_fonts = FontLibrary::new();
    let registered = valid_fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF));
    record.flag(registered.is_ok());
    if registered.is_ok() {
        let mut engine = LayoutEngine::new();
        facade::outcome(
            &mut record,
            &engine.layout(&text, &valid_fonts, options.clone()),
        )?;

        let mut builder = DocumentBuilder::new(text.as_str());
        let half = text.len() / 2;
        for accepted in [
            builder
                .span(0..half.max(1), SpanStyle::plain().with_family("Fuzz"))
                .is_ok(),
            builder
                .paragraph_style(
                    0..text.len().max(1),
                    ParagraphStyle::new().with_alignment(Alignment::Center),
                )
                .is_ok(),
            builder
                .furiwake(
                    0..half.max(1),
                    u16::from(byte(0) % 3)
                        .checked_add(2)
                        .ok_or("invalid split count")?,
                    0.5,
                )
                .is_ok(),
            builder.discretionary_break(usize::from(byte(4))).is_ok(),
        ] {
            record.flag(accepted);
        }
        match builder.build() {
            Ok(document) => {
                facade::outcome(
                    &mut record,
                    &engine.layout_document(&document, &valid_fonts, options.clone()),
                )?;
                record.text(&replay::write(&document, &options, &valid_fonts));
            },
            Err(error) => facade::error(&mut record, &error),
        }
    }

    let mut arbitrary_fonts = FontLibrary::new();
    match arbitrary_fonts.register_font(Arc::<[u8]>::from(data)) {
        Ok(_) => facade::outcome(
            &mut record,
            &jlreq::layout(&text, &arbitrary_fonts, options),
        )?,
        Err(error) => facade::error(&mut record, &error),
    }
    Ok(record)
}

fn line_depth(value: u8) -> Result<jlreq_core::BlockExtent, BehaviorError> {
    i32::from(value)
        .checked_mul(16)
        .and_then(|v| v.checked_add(1))
        .map(jlreq_core::BlockExtent::from_units)
        .ok_or_else(|| BehaviorError::from("flow depth overflow"))
}

/// `fuzz_targets/region_flow.rs`: a run of lines flowed through the plan the seed describes.
fn region_flow(data: &[u8]) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    let byte = |index: usize| data.get(index).copied().unwrap_or_default();
    let plan = RegionPlan::builder(line_depth(byte(0))?)
        .line_gap(jlreq_core::BlockExtent::from_units(i32::from(byte(1) % 32)))
        .orphan(u16::from(byte(2) % 5))
        .widow(u16::from(byte(3) % 5))
        .extents(
            data.get(4..)
                .and_then(|slice| slice.get(..usize::from(byte(4) % 4)))
                .unwrap_or_default()
                .iter()
                .copied()
                .map(line_depth)
                .collect::<Result<Vec<_>, _>>()?,
        );
    let plan = if byte(5) & 1 == 0 {
        plan
    } else {
        plan.count(
            usize::from(byte(6))
                .checked_add(1)
                .ok_or("flow count overflow")?,
        )
    };
    let plan = match plan.build() {
        Ok(plan) => plan,
        Err(error) => {
            input_error(&mut record, &error);
            return Ok(record);
        },
    };

    let body = data.get(8..).unwrap_or_default();
    let mut run = Vec::new();
    let mut paragraph = 0_usize;
    for (at, chunk) in body.chunks(2).take(512).enumerate() {
        let extent = i32::from(chunk.first().copied().unwrap_or_default())
            .checked_mul(8)
            .ok_or("extent overflow")?;
        let control = chunk.get(1).copied().unwrap_or_default();
        if control & 0x40 != 0 {
            paragraph = paragraph.checked_add(1).ok_or("paragraph overflow")?;
        }
        let start = at.checked_mul(3).ok_or("line offset overflow")?;
        match FlowLine::new(
            start..start.checked_add(3).ok_or("invalid line end")?,
            jlreq_core::BlockExtent::from_units(extent),
            paragraph,
        ) {
            Ok(line) => run.push(if control & 0x80 == 0 {
                line
            } else {
                line.starting_a_region()
            }),
            Err(error) => input_error(&mut record, &error),
        }
    }

    record.label("flow");
    record.count(run.len());
    match jlreq_core::flow(&run, &plan) {
        Ok(flowed) => {
            record.count(flowed.regions().len());
            for region in flowed.regions() {
                record.range(region.lines());
                record.signed(i64::from(region.block_extent().units()));
                record.signed(i64::from(region.offered().units()));
            }
            record.range(flowed.placed());
            record.count(flowed.diagnostics().len());
            for diagnostic in flowed.diagnostics() {
                lock::core_diagnostic(&mut record, diagnostic);
            }
        },
        Err(error) => lock::core_refusal(&mut record, &error),
    }
    Ok(record)
}

/// `fuzz_targets/replay_bundle.rs`: the bundle read, written back, and shrunk under the harness's structural predicate.
fn replay_bundle(data: &[u8]) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    let text = byte_text(data);
    let bundle = match replay::read(&text) {
        Ok(bundle) => bundle,
        Err(error) => {
            facade::error(&mut record, &error);
            return Ok(record);
        },
    };
    let fonts = crate::scenarios::fixture_fonts()?;
    facade::bundle(&mut record, &bundle, &fonts)?;
    let wanted = |held: &replay::Bundle| !held.document().text().is_empty();
    record.flag(wanted(&bundle));
    if wanted(&bundle) {
        let shrunk = replay::shrink_within(&bundle, 64, wanted);
        record.count(shrunk.tried());
        record.count(shrunk.kept());
        record.count(shrunk.rounds());
        record.flag(shrunk.is_exhausted());
        facade::bundle(&mut record, shrunk.bundle(), &fonts)?;
    }
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::{BehaviorError, Composer, CompositionLimits, byte, composition_paragraph, style};

    #[test]
    fn the_basic_layout_seed_rejects_only_the_line_extent() -> Result<(), BehaviorError> {
        if crate::packaged() {
            return Ok(());
        }
        let seed =
            std::fs::read(crate::manifest().join("../../fuzz/seeds/high_level_layout/basic"))?;
        let Err(error) = jlreq::LineExtent::try_new(f32::NAN) else {
            return Err("the line extent accepts NaN".into());
        };
        let mut expected = crate::Record::new();
        crate::facade::error(&mut expected, &error);
        if error.code() != "option.line-extent"
            || super::high_level_layout(&seed)?.digest() != expected.digest()
        {
            return Err("the seed must record only the line extent error".into());
        }
        Ok(())
    }

    /// The composition harness timed out on this input in run 51833924634.
    #[test]
    fn captured_ruby_beside_a_tab_fits_the_seed_budget() -> Result<(), BehaviorError> {
        let captured = [
            0xe9, 0x9b, 0xb6, 0x1a, 0xe9, 0x9b, 0x51, 0x7a, 0x18, 0x68, 0x7a, 0x49, 0x18, 0x65,
            0x84, 0xe5, 0xb9, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfb, 0xff, 0xe5,
            0x85,
        ];
        let paragraph = composition_paragraph(&captured)??;
        let profile = style(byte(&captured, 14));
        if !crate::packaged() {
            let path =
                crate::manifest().join("../../fuzz/seeds/composition/ruby-on-a-line-with-a-tab");
            let seed = std::fs::read(path)?;
            if composition_paragraph(&seed)?? != paragraph || style(byte(&seed, 14)) != profile {
                return Err("the seed changed the captured paragraph or style"
                    .to_owned()
                    .into());
            }
            if byte(&seed, 12) & 1 == 0 || byte(&seed, 13) != 100 {
                return Err("the seed changed the search budget".to_owned().into());
            }
        }
        let limits = CompositionLimits::default().with_max_search_transitions(100);
        let layout = Composer::with_limits(limits).compose(&paragraph, &profile)?;
        let report = jlreq_core::verify::inspect(&layout, &paragraph);
        if !report.is_sound() {
            return Err(format!("the captured paragraph has an unsound layout: {report}").into());
        }
        Ok(())
    }
}
