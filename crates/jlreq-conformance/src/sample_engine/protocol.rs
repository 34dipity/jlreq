// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The protocol half of the sample engine: a request in, a `Paragraph` out, a `Layout` back to JSON.
//!
//! Three targets declare this file as a module of their own with `#[path]`, because `jlreq-conformance` is a binary-only product ([ROADMAP](../../../ROADMAP.md)) and a library target to share it through would publish it as API.
//! The sample engine answers requests with it.
//! `tests/suite_soundness.rs` composes every published case in process with it, which is the only way `jlreq_core::verify` can be asked about all of them, since the runner compares JSON and never holds a `Layout`.
//! `tests/behavior_lock.rs` reads every case with it, so a case means to the lock what it means to the published engine.
//!
//! A request is answered with a layout, with a refusal the protocol carries in band, or not at all, and [`Unanswered`] is what separates the last two.

use std::fmt;

use jlreq_core::{
    Alignment, BlockExtent, Break, Cluster, ClusterRole, CompositionLimits, Construct,
    CoordinateTransform, Frame, InlineExtent, Paragraph, Ruby, RubyKind, RubyRun, ScriptPosition,
    ShapedText, Size, Style, TabAlignment, TabStop, Widow, WritingMode,
    style::{
        AdjustmentPreference, AmbiguousContext, ExpansionOrder, GroupRubyDistribution,
        GroupedNumeralBeforeWestern, GroupedNumeralQualification, HangingPunctuation,
        InseparableKind, IterationMarkAtLineHead, JapaneseLatinExpansionCeiling, JukugoRubyLayout,
        KinsokuLevel, LineEndFullStopComma, LineEndPunctuation, LineHeadOpeningBracket,
        ReductionTable, RelaxationMechanism, Remainder, RubyAlignment, RubyOverhangIndent,
        RubyOverhangKana, SentenceMedialDividingMark, StyleBuilder, UnlistedCodePoint,
    },
};
use serde_json::{Map, Value, json};

/// Only a break inside a construct turns a builder error into an in-band refusal.
pub(crate) const IN_BAND_REFUSALS: [&str; 1] = ["input.break-inside-construct"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestError(String);

impl From<String> for RequestError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for RequestError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Why a request is answered with no layout.
#[derive(Debug)]
pub(crate) enum Unanswered {
    /// A refusal the protocol carries in band, as a `refusal` response naming its code and the range it refuses (`docs/design/conformance.md`, "Response model").
    Refused {
        /// The code for a refused break or a paragraph limit.
        code: &'static str,
        /// The byte range the refusal names.
        range: std::ops::Range<usize>,
    },
    /// A request that cannot be read, or that is invalid for any other reason, which ends the run with exit status 2.
    Invalid(RequestError),
}

impl From<String> for Unanswered {
    fn from(message: String) -> Self {
        Self::Invalid(message.into())
    }
}

impl From<RequestError> for Unanswered {
    fn from(error: RequestError) -> Self {
        Self::Invalid(error)
    }
}

/// What the builder's input error makes of a request: an in-band refusal when the protocol carries its code and it names a range, and an invalid request otherwise.
fn unanswered(error: &jlreq_core::InputError) -> Unanswered {
    match error.range() {
        Some(range) if IN_BAND_REFUSALS.contains(&error.code().as_str()) => Unanswered::Refused {
            code: error.code().as_str(),
            range,
        },
        Some(_) | None => Unanswered::Invalid(render_input_error(error).into()),
    }
}

/// The `refusal` response the protocol answers an in-band refusal with.
pub(crate) fn refusal_json(code: &str, range: &std::ops::Range<usize>) -> Value {
    json!({"refusal": {"code": code, "range": [range.start, range.end]}})
}

const fn paragraph_limit(constructs: usize, tab_stops: usize) -> Option<&'static str> {
    if constructs > CompositionLimits::DEFAULT_MAX_CONSTRUCTS {
        Some("compose.construct-limit")
    } else if tab_stops > CompositionLimits::DEFAULT_MAX_TAB_STOPS {
        Some("compose.tab-stop-limit")
    } else {
        None
    }
}

fn admit_paragraph(paragraph: Paragraph) -> Result<Paragraph, Unanswered> {
    if let Some(code) = paragraph_limit(paragraph.constructs().len(), paragraph.tab_stops().len()) {
        return Err(Unanswered::Refused {
            code,
            range: 0..paragraph.text().source().len(),
        });
    }
    Ok(paragraph)
}

/// Read a request into the paragraph and style it states, or say why it is answered with no layout.
///
/// The paragraph is built last, after the style is read, so a request whose style is invalid is invalid whatever else it states, and the builder's own refusal of a break inside a construct comes after every other check it makes.
pub(crate) fn parse_request(value: &Value) -> Result<(Paragraph, Style), Unanswered> {
    let request = object(value, "request")?;
    let text = parse_shaped_text(value)?;
    let line_extent = integer(request, "line_extent")?;
    let mut builder = Paragraph::builder(text, InlineExtent::from_units(line_extent));

    if let Some(values) = request.get("breaks") {
        let mut breaks = Vec::new();
        for element in array(values, "breaks")? {
            let entry = object(element, "break")?;
            let offset = usize_integer(entry, "offset")?;
            let opportunity = match string(entry, "kind")? {
                "allowed" => Break::allowed(offset),
                "mandatory" => Break::mandatory(offset),
                "discretionary" => Break::discretionary(offset),
                other => return Err(format!("unknown break kind {other:?}").into()),
            };
            breaks.push(opportunity);
        }
        builder = builder.breaks(breaks);
    }
    if let Some(values) = request.get("constructs") {
        let mut constructs = Vec::new();
        for element in array(values, "constructs")? {
            constructs.push(parse_construct(element)?);
        }
        builder = builder.constructs(constructs);
    }
    if let Some(values) = request.get("tab_stops") {
        let mut stops = Vec::new();
        for element in array(values, "tab_stops")? {
            let stop = object(element, "tab stop")?;
            let alignment = match string(stop, "alignment")? {
                "start" => TabAlignment::Start,
                "center" => TabAlignment::Center,
                "end" => TabAlignment::End,
                "character" => {
                    let character = one_char(string(stop, "character")?, "tab character")?;
                    TabAlignment::Character(character)
                },
                other => return Err(format!("unknown tab alignment {other:?}").into()),
            };
            let position = InlineExtent::from_units(integer(stop, "position")?);
            let tab_stop =
                TabStop::new(position, alignment).map_err(|error| render_input_error(&error))?;
            stops.push(tab_stop);
        }
        builder = builder.tab_stops(stops);
    }
    if let Some(indent) = request.get("first_line_indent").and_then(Value::as_i64) {
        builder = builder.first_line_indent(InlineExtent::from_units(to_i32(
            indent,
            "first_line_indent",
        )?));
    }
    if let Some(alignment) = request.get("alignment").and_then(Value::as_str) {
        builder = builder.alignment(match alignment {
            "start" => Alignment::Start,
            "center" => Alignment::Center,
            "end" => Alignment::End,
            "justify" => Alignment::Justify,
            other => return Err(format!("unknown alignment {other:?}").into()),
        });
    }
    if let Some(minimum) = request
        .get("widow_minimum_clusters")
        .and_then(Value::as_u64)
    {
        builder = builder
            .widow(Widow::MinimumClusters(u16::try_from(minimum).map_err(
                |error| format!("widow minimum is too large: {error}"),
            )?));
    }
    if let Some(mode) = request.get("writing_mode").and_then(Value::as_str) {
        builder = builder.writing_mode(parse_writing_mode(mode)?);
    }
    let style = request
        .get("style")
        .map_or_else(|| Ok(Style::default()), parse_style)?;
    let paragraph = builder.build().map_err(|error| unanswered(&error))?;
    Ok((admit_paragraph(paragraph)?, style))
}

fn parse_shaped_text(value: &Value) -> Result<ShapedText, RequestError> {
    let shaped = object(value, "shaped text")?;
    let source = string(shaped, "source")?;
    let size = parse_size(
        shaped
            .get("size")
            .ok_or_else(|| "size is required".to_owned())?,
    )?;
    let frame = parse_frame(string(shaped, "frame")?)?;
    let mut clusters = Vec::new();
    for element in array(
        shaped
            .get("clusters")
            .ok_or_else(|| "clusters are required".to_owned())?,
        "clusters",
    )? {
        let entry = object(element, "cluster")?;
        let range = parse_range(
            entry
                .get("range")
                .ok_or_else(|| "cluster range is required".to_owned())?,
        )?;
        let mut cluster = Cluster::new(range, InlineExtent::from_units(integer(entry, "advance")?));
        if let Some(cluster_size) = entry.get("size") {
            cluster = cluster.with_size(parse_size(cluster_size)?);
        }
        if let Some(cluster_frame) = entry.get("frame").and_then(Value::as_str) {
            cluster = cluster.with_frame(parse_frame(cluster_frame)?);
        }
        if let Some(role) = entry.get("role").and_then(Value::as_str) {
            cluster = cluster.with_role(match role {
                "text" => ClusterRole::Text,
                "decimal-point" => ClusterRole::DecimalPoint,
                "digit-group-separator" => ClusterRole::DigitGroupSeparator,
                "sentence-medial" => ClusterRole::SentenceMedial,
                "sentence-terminator" => ClusterRole::SentenceTerminator,
                "grouped-numeral" => ClusterRole::GroupedNumeral,
                "unit-symbol" => ClusterRole::UnitSymbol,
                "quantity-symbol" => ClusterRole::QuantitySymbol,
                "formula" => ClusterRole::Formula,
                "warichu-bracket" => ClusterRole::WarichuBracket,
                other => return Err(format!("unknown cluster role {other:?}").into()),
            });
        }
        clusters.push(cluster);
    }
    Ok(ShapedText::new(source, size, frame, clusters)
        .map_err(|error| render_input_error(&error))?)
}

fn script_position(entry: &Map<String, Value>) -> Result<ScriptPosition, RequestError> {
    let field = entry
        .get("position")
        .map(|side| side.as_str().ok_or("script position must be a string"))
        .transpose()?;
    script_side(field)
        .map_err(|InvalidScriptPosition| RequestError::from("invalid script position"))
}

struct InvalidScriptPosition;

fn script_side(side: Option<&str>) -> Result<ScriptPosition, InvalidScriptPosition> {
    match side {
        None => Ok(ScriptPosition::Superscript),
        Some(value) => match value {
            "superscript" => Ok(ScriptPosition::Superscript),
            "subscript" => Ok(ScriptPosition::Subscript),
            _ => Err(InvalidScriptPosition),
        },
    }
}

fn parse_construct(value: &Value) -> Result<Construct, RequestError> {
    let entry = object(value, "construct")?;
    let kind = string(entry, "kind")?;
    let range = || {
        parse_range(
            entry
                .get("range")
                .ok_or_else(|| "construct range is required".to_owned())?,
        )
    };
    match kind {
        "ruby" => {
            let base = range()?;
            let ruby_kind = match string(entry, "ruby_kind")? {
                "mono" => RubyKind::Mono,
                "group" => RubyKind::Group,
                "jukugo" => RubyKind::Jukugo,
                other => return Err(format!("unknown ruby kind {other:?}").into()),
            };
            let annotation = parse_shaped_text(
                entry
                    .get("annotation")
                    .ok_or_else(|| "ruby annotation is required".to_owned())?,
            )?;
            let mut runs = Vec::new();
            for element in array(
                entry
                    .get("runs")
                    .ok_or_else(|| "ruby runs are required".to_owned())?,
                "ruby runs",
            )? {
                let run = object(element, "ruby run")?;
                runs.push(RubyRun::new(
                    parse_range(
                        run.get("base")
                            .ok_or_else(|| "ruby run base is required".to_owned())?,
                    )?,
                    parse_range(
                        run.get("annotation")
                            .ok_or_else(|| "ruby run annotation is required".to_owned())?,
                    )?,
                ));
            }
            let ruby = Ruby::new(ruby_kind, base, annotation, runs)
                .map_err(|error| render_input_error(&error))?;
            Ok(Construct::ruby(ruby))
        },
        "tate-chu-yoko" => Ok(Construct::tate_chu_yoko(range()?)),
        "emphasis-dots" => Ok(Construct::emphasis_dots(
            range()?,
            one_char(string(entry, "mark")?, "emphasis mark")?,
        )),
        "warichu" => Ok(Construct::warichu(range()?)),
        "furiwake" => Ok(Construct::furiwake(
            range()?,
            u16_integer(entry, "columns")?,
            BlockExtent::from_units(integer(entry, "line_gap")?),
        )),
        "jidori" => Ok(Construct::jidori(range()?, u16_integer(entry, "cells")?)),
        "reference-mark" => Ok(Construct::reference_mark(
            range()?,
            parse_shaped_text(
                entry
                    .get("annotation")
                    .ok_or_else(|| "reference-mark annotation is required".to_owned())?,
            )?,
        )),
        "script" => Ok(Construct::script_at(
            range()?,
            parse_shaped_text(
                entry
                    .get("annotation")
                    .ok_or_else(|| "script annotation is required".to_owned())?,
            )?,
            script_position(entry)?,
        )),
        "formula" => Ok(Construct::formula(range()?)),
        other => Err(format!("unknown construct kind {other:?}").into()),
    }
}

pub(crate) fn parse_style(value: &Value) -> Result<Style, RequestError> {
    if let Some(profile) = value.as_str() {
        return profile_style(profile);
    }
    let settings = object(value, "style")?;
    let mut builder = settings
        .get("profile")
        .and_then(Value::as_str)
        .map_or_else(
            || Ok(Style::builder()),
            |profile| Ok::<_, RequestError>(profile_style(profile)?.to_builder()),
        )?;

    for (name, setting_value) in settings {
        if name == "profile" {
            continue;
        }
        let setting = setting_value
            .as_str()
            .ok_or_else(|| format!("style setting {name:?} must be a string"))?;
        builder = apply_style_setting(builder, name, setting)?;
    }
    Ok(builder.build().map_err(render_style_error)?)
}

fn apply_style_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    match name.split_once('.').map(|(section, _)| section) {
        Some("kinsoku") => kinsoku_setting(builder, name, setting),
        Some("adjustment") => adjustment_setting(builder, name, setting),
        Some("spacing") => spacing_setting(builder, name, setting),
        Some("ruby") => ruby_setting(builder, name, setting),
        Some("classification") => classification_setting(builder, name, setting),
        Some(_) | None => Err(format!("unknown style setting {name:?}").into()),
    }
}

fn kinsoku_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    Ok(match name {
        "kinsoku.level" => builder.kinsoku_level(choice(
            name,
            setting,
            &[
                ("very-loose", KinsokuLevel::VeryLoose),
                ("loose", KinsokuLevel::Loose),
                ("strict", KinsokuLevel::Strict),
                ("very-strict", KinsokuLevel::VeryStrict),
            ],
        )?),
        "kinsoku.iteration_mark_at_line_head" => builder.iteration_mark_at_line_head(choice(
            name,
            setting,
            &[
                ("prohibited", IterationMarkAtLineHead::Prohibited),
                ("permitted", IterationMarkAtLineHead::Permitted),
                ("replaced", IterationMarkAtLineHead::Replaced),
            ],
        )?),
        "kinsoku.grouped_numeral_before_western" => builder.grouped_numeral_before_western(choice(
            name,
            setting,
            &[
                ("breakable", GroupedNumeralBeforeWestern::Breakable),
                ("unbreakable", GroupedNumeralBeforeWestern::Unbreakable),
            ],
        )?),
        "kinsoku.relaxation_mechanism" => builder.relaxation_mechanism(choice(
            name,
            setting,
            &[
                ("reclassify", RelaxationMechanism::Reclassify),
                ("matrix", RelaxationMechanism::Matrix),
            ],
        )?),
        other => return Err(format!("unknown style setting {other:?}").into()),
    })
}

fn spacing_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    Ok(match name {
        "spacing.line_end_punctuation" => builder.line_end_punctuation(choice(
            name,
            setting,
            &[
                ("half-em", LineEndPunctuation::HalfEm),
                ("solid", LineEndPunctuation::Solid),
            ],
        )?),
        "spacing.line_end_full_stop_comma" => builder.line_end_full_stop_comma(choice(
            name,
            setting,
            &[
                ("preferred", LineEndFullStopComma::Preferred),
                ("jis", LineEndFullStopComma::Jis),
            ],
        )?),
        "spacing.line_head_opening_bracket" => builder.line_head_opening_bracket(choice(
            name,
            setting,
            &[
                ("pattern-1", LineHeadOpeningBracket::Pattern1),
                ("pattern-2", LineHeadOpeningBracket::Pattern2),
                ("pattern-3", LineHeadOpeningBracket::Pattern3),
            ],
        )?),
        "spacing.inseparable_kind" => builder.inseparable_kind(choice(
            name,
            setting,
            &[
                ("mark-family", InseparableKind::MarkFamily),
                ("member", InseparableKind::Member),
            ],
        )?),
        "spacing.sentence_medial_dividing_mark" => builder.sentence_medial_dividing_mark(choice(
            name,
            setting,
            &[
                ("solid", SentenceMedialDividingMark::Solid),
                ("quarter-em", SentenceMedialDividingMark::QuarterEm),
            ],
        )?),
        other => return Err(format!("unknown style setting {other:?}").into()),
    })
}

fn ruby_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    Ok(match name {
        "ruby.overhang_kana" => builder.ruby_overhang_kana(choice(
            name,
            setting,
            &[
                ("kana", RubyOverhangKana::Kana),
                ("jis", RubyOverhangKana::Jis),
                ("any", RubyOverhangKana::Any),
                ("none", RubyOverhangKana::None),
            ],
        )?),
        "ruby.overhang_indent" => builder.ruby_overhang_indent(choice(
            name,
            setting,
            &[
                ("permitted", RubyOverhangIndent::Permitted),
                ("prohibited", RubyOverhangIndent::Prohibited),
            ],
        )?),
        "ruby.alignment" => builder.ruby_alignment(choice(
            name,
            setting,
            &[
                ("nakatsuki", RubyAlignment::Nakatsuki),
                ("katatsuki", RubyAlignment::Katatsuki),
            ],
        )?),
        "ruby.group_distribution" => builder.group_ruby_distribution(choice(
            name,
            setting,
            &[
                ("jis", GroupRubyDistribution::Jis),
                ("flush", GroupRubyDistribution::Flush),
            ],
        )?),
        "ruby.jukugo_layout" => builder.jukugo_ruby_layout(choice(
            name,
            setting,
            &[
                ("group", JukugoRubyLayout::Group),
                ("phonetic", JukugoRubyLayout::Phonetic),
            ],
        )?),
        other => return Err(format!("unknown style setting {other:?}").into()),
    })
}

fn adjustment_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    Ok(match name {
        "adjustment.reduction_table" => builder.reduction_table(choice(
            name,
            setting,
            &[
                ("table-3", ReductionTable::Table3),
                ("table-4", ReductionTable::Table4),
                ("table-5", ReductionTable::Table5),
            ],
        )?),
        "adjustment.hanging_punctuation" => builder.hanging_punctuation(choice(
            name,
            setting,
            &[
                ("none", HangingPunctuation::None),
                ("hanging", HangingPunctuation::Hanging),
            ],
        )?),
        "adjustment.japanese_latin_expansion_ceiling" => {
            builder.japanese_latin_expansion_ceiling(choice(
                name,
                setting,
                &[
                    ("half-em", JapaneseLatinExpansionCeiling::HalfEm),
                    ("third-em", JapaneseLatinExpansionCeiling::ThirdEm),
                    ("rigid", JapaneseLatinExpansionCeiling::Rigid),
                ],
            )?)
        },
        "adjustment.expansion_order" => builder.expansion_order(choice(
            name,
            setting,
            &[
                ("jis", ExpansionOrder::Jis),
                ("implementation", ExpansionOrder::Implementation),
            ],
        )?),
        "adjustment.preference" => builder.adjustment_preference(choice(
            name,
            setting,
            &[
                ("least-adjustment", AdjustmentPreference::LeastAdjustment),
                ("even-texture", AdjustmentPreference::EvenTexture),
            ],
        )?),
        "adjustment.remainder" => builder.remainder(choice(
            name,
            setting,
            &[
                ("leading", Remainder::Leading),
                ("trailing", Remainder::Trailing),
            ],
        )?),
        other => return Err(format!("unknown style setting {other:?}").into()),
    })
}

fn classification_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    Ok(match name {
        "classification.unlisted_code_point" => builder.unlisted_code_point(choice(
            name,
            setting,
            &[
                ("by-frame", UnlistedCodePoint::ByFrame),
                ("ideographic", UnlistedCodePoint::Ideographic),
            ],
        )?),
        "classification.ambiguous_context" => builder.ambiguous_context(choice(
            name,
            setting,
            &[
                ("lowest-class", AmbiguousContext::LowestClass),
                ("highest-class", AmbiguousContext::HighestClass),
            ],
        )?),
        "classification.grouped_numeral_qualification" => {
            builder.grouped_numeral_qualification(choice(
                name,
                setting,
                &[
                    ("by-width", GroupedNumeralQualification::ByWidth),
                    ("by-role", GroupedNumeralQualification::ByRole),
                ],
            )?)
        },
        other => return Err(format!("unknown style setting {other:?}").into()),
    })
}

pub(crate) fn profile_style(profile: &str) -> Result<Style, RequestError> {
    match profile {
        "jlreq-2020" => Ok(Style::jlreq_2020()),
        "book-2020" => Ok(Style::book_2020()),
        "magazine-2020" => Ok(Style::magazine_2020()),
        "newspaper-2020" => Ok(Style::newspaper_2020()),
        "jis-reading-2020" => Ok(Style::jis_reading_2020()),
        other => Err(format!("unknown style profile {other:?}").into()),
    }
}

fn choice<T: Copy>(name: &str, value: &str, choices: &[(&str, T)]) -> Result<T, RequestError> {
    Ok(choices
        .iter()
        .find_map(|(candidate, choice)| (*candidate == value).then_some(*choice))
        .ok_or_else(|| format!("unknown value {value:?} for style setting {name:?}"))?)
}

pub(crate) fn layout_json(layout: &jlreq_core::Layout) -> Value {
    json!({
        "lines": layout.lines().iter().map(|line| json!({
            "range": [line.range().start, line.range().end],
            "inline_origin": line.inline_origin().units(),
            "block_origin": line.block_origin().units(),
            "inline_extent": line.inline_extent().units(),
            "block_extent": line.block_extent().units(),
            "clusters": line.clusters().iter().map(|placement| json!({
                "origin": match placement.origin() {
                    jlreq_core::PlacementOrigin::Cluster(ordinal) => json!({"cluster": ordinal}),
                    jlreq_core::PlacementOrigin::Construct(ordinal) => json!({"construct": ordinal}),
                    _ => json!({"unknown": true}),
                },
                "range": [placement.range().start, placement.range().end],
                "inline": placement.inline().units(),
                "block": placement.block().units(),
                "advance": placement.advance().units(),
                "size": size_json(placement.size()),
                "frame": frame_name(placement.frame()),
                "writing_mode": writing_mode_name(placement.writing_mode()),
                "transform": transform_name(placement.transform()),
            })).collect::<Vec<_>>(),
            "attachments": line.attachments().iter().map(|attachment| json!({
                "construct": attachment.construct(),
                "range": [attachment.range().start, attachment.range().end],
                "inline": attachment.inline().units(),
                "block": attachment.block().units(),
                "advance": attachment.advance().units(),
                "size": size_json(attachment.size()),
                "writing_mode": writing_mode_name(attachment.writing_mode()),
                "transform": transform_name(attachment.transform()),
                "symbol": attachment.symbol().map(|symbol| symbol.to_string()),
            })).collect::<Vec<_>>(),
            "trims": line.trims().iter().map(|trim| json!({
                "cluster": trim.cluster(),
                "amount": trim.amount().units(),
                "side": match trim.side() {
                    jlreq_core::TrimSide::Before => Some("before"),
                    jlreq_core::TrimSide::After => Some("after"),
                    _ => None,
                }.unwrap_or("after"),
                "rule": trim.jlreq().to_string(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "diagnostics": layout.diagnostics().iter().map(|diagnostic| json!({
            "code": diagnostic.code(),
            "severity": match diagnostic.severity() {
                jlreq_core::Severity::Info => "info",
                jlreq_core::Severity::Warning => "warning",
                jlreq_core::Severity::Error => "error",
                _ => "unknown",
            },
            "range": diagnostic.range().map(|range| [range.start, range.end]),
            "jlreq": diagnostic.jlreq().map(|address| address.to_string()),
        })).collect::<Vec<_>>(),
    })
}

fn size_json(size: Size) -> Value {
    json!({"inline": size.inline().units(), "block": size.block().units()})
}

const fn frame_name(frame: Frame) -> &'static str {
    match frame {
        Frame::FullEm => "full-em",
        Frame::Proportional => "proportional",
        Frame::HalfEm => "half-em",
        _ => "unknown",
    }
}

const fn writing_mode_name(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
        _ => "unknown",
    }
}

const fn transform_name(transform: CoordinateTransform) -> &'static str {
    match transform {
        CoordinateTransform::Identity => "identity",
        CoordinateTransform::RotateClockwise => "rotate-clockwise",
        CoordinateTransform::TateChuYoko => "tate-chu-yoko",
        _ => "unknown",
    }
}

fn parse_size(value: &Value) -> Result<Size, RequestError> {
    let size = object(value, "size")?;
    Ok(Size::new(
        InlineExtent::from_units(integer(size, "inline")?),
        BlockExtent::from_units(integer(size, "block")?),
    )
    .map_err(|error| render_input_error(&error))?)
}

fn render_input_error(error: &jlreq_core::InputError) -> String {
    format!("{}: {}", error.code(), error.message())
}

pub(crate) fn render_style_error(error: jlreq_core::style::StyleError) -> String {
    format!("{}: {}", error.code(), error.message())
}

fn parse_frame(frame: &str) -> Result<Frame, RequestError> {
    match frame {
        "full-em" => Ok(Frame::FullEm),
        "proportional" => Ok(Frame::Proportional),
        "half-em" => Ok(Frame::HalfEm),
        other => Err(format!("unknown frame {other:?}").into()),
    }
}

fn parse_writing_mode(mode: &str) -> Result<WritingMode, RequestError> {
    match mode {
        "horizontal-tb" => Ok(WritingMode::HorizontalTb),
        "vertical-rl" => Ok(WritingMode::VerticalRl),
        other => Err(format!("unknown writing mode {other:?}").into()),
    }
}

fn parse_range(value: &Value) -> Result<std::ops::Range<usize>, RequestError> {
    let values = array(value, "range")?;
    let [start, end] = values else {
        return Err("a range must contain exactly two offsets".into());
    };
    let start = start
        .as_u64()
        .ok_or_else(|| "range start must be a non-negative integer".to_owned())?;
    let end = end
        .as_u64()
        .ok_or_else(|| "range end must be a non-negative integer".to_owned())?;
    Ok(
        usize::try_from(start).map_err(|error| format!("range start is too large: {error}"))?
            ..usize::try_from(end).map_err(|error| format!("range end is too large: {error}"))?,
    )
}

pub(crate) fn object<'a>(
    value: &'a Value,
    name: &str,
) -> Result<&'a Map<String, Value>, RequestError> {
    Ok(value
        .as_object()
        .ok_or_else(|| format!("{name} must be an object"))?)
}

fn array<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], RequestError> {
    Ok(value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{name} must be an array"))?)
}

pub(crate) fn string<'a>(
    object: &'a Map<String, Value>,
    name: &str,
) -> Result<&'a str, RequestError> {
    Ok(object
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{name} must be a string"))?)
}

fn integer(object: &Map<String, Value>, name: &str) -> Result<i32, RequestError> {
    let value = object
        .get(name)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("{name} must be an integer"))?;
    to_i32(value, name)
}

fn usize_integer(object: &Map<String, Value>, name: &str) -> Result<usize, RequestError> {
    let value = object
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{name} must be a non-negative integer"))?;
    Ok(usize::try_from(value).map_err(|error| format!("{name} is too large: {error}"))?)
}

fn u16_integer(object: &Map<String, Value>, name: &str) -> Result<u16, RequestError> {
    let value = object
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{name} must be a non-negative integer"))?;
    Ok(u16::try_from(value).map_err(|error| format!("{name} is too large: {error}"))?)
}

fn to_i32(value: i64, name: &str) -> Result<i32, RequestError> {
    Ok(i32::try_from(value).map_err(|error| format!("{name} is outside i32: {error}"))?)
}

fn one_char(value: &str, name: &str) -> Result<char, RequestError> {
    let mut characters = value.chars();
    let character = characters
        .next()
        .ok_or_else(|| format!("{name} is empty"))?;
    if characters.next().is_some() {
        return Err(format!("{name} must contain one Unicode scalar").into());
    }
    Ok(character)
}
