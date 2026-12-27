// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The replay bundle is a round trip or it is nothing.
//!
//! A bundle exists so that a reporter can hand over a layout rather than describe one, and a field the writer forgets is a field the reader silently defaults — which produces a bundle that composes *something*, convincingly, and not the thing that was reported.
//! The fixture below is therefore built to carry every option, every span control, every paragraph override and every one of the nine typed constructs at once, so that a forgotten field fails here rather than in someone's issue.

mod boundary_support;
mod condition_support;
mod equality_support;
mod options_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;
use options_support::layout_options;
mod inequality_support;
use inequality_support::ensure_ne;

use std::error::Error;
use std::sync::Arc;

use jlreq::{
    Alignment, BaseDirection, DocumentBuilder, FontLibrary, FontSize, FontSlant, FontStyle,
    FontVariation, LayoutOptions, LineExtent, MetricsFrame, OpenTypeFeature, OpenTypeTag,
    ParagraphStyle, ResourceLimits, RubyKind, RubyRun, RubyScale, ScriptPosition, SpanStyle,
    TabAlignment, TabStop, TextRole, Widow, WritingMode, replay,
};

fn fonts() -> Result<FontLibrary, jlreq::LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Tinos", FontStyle::new(700, 75, FontSlant::Italic))
            .with_index(0),
    )?;
    Ok(fonts)
}

fn ensure(condition: bool, context: impl Into<String>) -> std::io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(std::io::Error::other(context.into()))
    }
}

/// Every option a bundle can carry, each set away from its default.
fn options() -> Result<LayoutOptions, jlreq::LayoutError> {
    Ok(layout_options(240.0, 16.0)?
        .with_writing_mode(WritingMode::VerticalRl)
        .with_alignment(Alignment::Justify)
        .with_base_direction(BaseDirection::RightToLeft)
        .with_line_gap(2.5)?
        .with_tab_width(7)?
        .with_first_line_indent(16.0)?
        .with_widow(Widow::MinimumClusters(3))
        .with_language("ja")?
        .with_ruby_scale(RubyScale::THIRD)
        .with_features([
            OpenTypeFeature::new(OpenTypeTag::try_new("kern")?, 1),
            OpenTypeFeature::new(OpenTypeTag::try_new("liga")?, 0),
        ])
        .with_variations([
            FontVariation::try_new(OpenTypeTag::try_new("wght")?, 700.0)?,
            FontVariation::try_new(OpenTypeTag::try_new("wdth")?, 87.5)?,
        ])
        .with_tab_stops([
            TabStop::try_new(40.0, TabAlignment::Start)?,
            TabStop::try_new(80.0, TabAlignment::Center)?,
            TabStop::try_new(120.0, TabAlignment::End)?,
            TabStop::try_new(160.0, TabAlignment::Character('。'))?,
        ])
        .with_limits(
            ResourceLimits::default()
                .with_max_input_bytes(4_096)
                .with_max_fonts(3)
                .with_max_font_bytes(9_000_000)
                .with_max_paragraphs(5)
                .with_max_runs(64)
                .with_max_glyphs(512)
                .with_max_constructs(32)
                .with_max_core_operations(500_000),
        )
        .with_style(
            jlreq::Style::builder()
                .answer("kinsoku.level", "loose")?
                .answer("adjustment.reduction_table", "table-5")?
                .answer("ruby.alignment", "katatsuki")?
                .answer("spacing.sentence_medial_dividing_mark", "quarter-em")?
                .build()?,
        ))
}

/// A document holding every span control, every paragraph override and all nine constructs.
///
/// The offsets are the byte offsets of the segments named beside them, and the two paragraphs are separated by a real newline because a paragraph style must fully contain every paragraph it touches — which is a fact about the text, not about the breaks.
fn document() -> Result<jlreq::Document, jlreq::LayoutError> {
    let text = "東京都割注の中身振分け段\n圏点圏点合印上付き下付き字取り12\t数式の後";
    let mut builder = DocumentBuilder::new(text);
    builder.span(
        0..24,
        SpanStyle::plain()
            .with_families(["Noto Sans JP", "Tinos"])
            .with_font_style(FontStyle::new(700, 75, FontSlant::Italic))
            .with_font_size(FontSize::try_new(18.0)?)
            .with_language("ja-JP")?
            .with_role(TextRole::Plain)
            .with_frame(MetricsFrame::FullEm)
            .with_scale(jlreq::GlyphScale::try_new(0.9, 1.0)?)
            .with_features([
                OpenTypeFeature::new(OpenTypeTag::try_new("palt")?, 1),
                OpenTypeFeature::new(OpenTypeTag::try_new("vkrn")?, 0),
            ])
            .with_variations([
                FontVariation::try_new(OpenTypeTag::try_new("wght")?, 350.0)?,
                FontVariation::try_new(OpenTypeTag::try_new("wdth")?, 112.5)?,
            ]),
    )?;
    builder.span(
        82..84,
        SpanStyle::plain().with_role(TextRole::GroupedNumeral),
    )?;
    builder.mandatory_break(36)?;
    builder.discretionary_break(24)?;
    builder.prohibit_break(9)?;
    builder.paragraph_style(
        0..36,
        ParagraphStyle::new()
            .with_line_extent(LineExtent::try_new(200.0)?)
            .with_alignment(Alignment::Center)
            .with_first_line_indent(8.0)?
            .with_widow(Widow::MinimumClusters(2))
            .with_tab_stops([
                TabStop::try_new(30.0, TabAlignment::Character(','))?,
                TabStop::try_new(60.0, TabAlignment::End)?,
            ])
            .with_style(
                jlreq::Style::builder()
                    .answer("kinsoku.level", "very-loose")?
                    .answer("ruby.overhang_kana", "none")?
                    .build()?,
            ),
    )?;

    builder.paragraph_style(
        37..text.len(),
        ParagraphStyle::new()
            .with_widow(Widow::Allow)
            .with_tab_stops([]),
    )?;

    builder.ruby(
        0..9,
        "とうきょうと",
        jlreq::RubyOptions::new(RubyKind::Mono)
            .with_runs([
                RubyRun::new(0..3, 0..6),
                RubyRun::new(3..6, 6..12),
                RubyRun::new(6..9, 12..18),
            ])
            .with_scale(RubyScale::try_new(0.4, 0.5)?),
    )?;
    builder.warichu(9..24)?;
    builder.furiwake(24..36, 3, 1.5)?;
    builder.emphasis_dots(37..49, '﹅')?;
    builder.reference_mark(49..55, "※")?;
    builder.script(55..64, "ちゅう", ScriptPosition::Superscript)?;
    builder.script(64..73, "した", ScriptPosition::Subscript)?;
    builder.jidori(73..82, 4)?;
    builder.tate_chu_yoko(82..84)?;
    builder.formula(85..91)?;
    builder.build()
}

#[test]
fn a_bundle_carries_every_field_of_the_layout_it_replays() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = options()?;
    let document = document()?;

    let written = replay::write(&document, &options, &fonts);
    let bundle = replay::read(&written)?;
    ensure_eq!(
        bundle.document(),
        &document,
        "the document did not survive the round trip"
    );

    let mut plain = DocumentBuilder::new("東京都");
    plain.ruby(
        0..9,
        "とうきょうと",
        jlreq::RubyOptions::new(RubyKind::Group).with_runs([RubyRun::new(0..9, 0..18)]),
    )?;
    let plain = plain.build()?;
    let plain_written = replay::write(&plain, &options, &fonts);
    ensure!(
        !plain_written.contains("inline-scale"),
        "a ruby with no scale of its own states none: {plain_written}"
    );
    ensure_eq!(replay::read(&plain_written)?.document(), &plain);

    let max_26_6: i32 = 8_388_607 * 64;
    ensure!(written.contains("wght:22400"), "{written}");
    ensure!(
        replay::read(&written.replace("wght:22400", &format!("wght:{max_26_6}"))).is_ok(),
        "the limit must be accepted"
    );
    {
        let Err(refused) =
            replay::read(&written.replace("wght:22400", &format!("wght:{}", max_26_6 + 1)))
        else {
            return Err("one unit past what 26.6 can hold is refused".into());
        };
        ensure_eq!(refused.code(), "option.variation");
    }

    ensure!(written.contains(" tab-stops=stated"), "{written}");
    let Err(refused) = replay::read(&written.replace(" tab-stops=stated", " tab-stops=whatever"))
    else {
        return Err("a field with a value the format does not define is refused".into());
    };
    ensure_eq!(refused.code(), "replay.unknown-field");
    ensure_eq!(
        bundle.options(),
        &options,
        "the options did not survive the round trip"
    );

    let again = replay::write(bundle.document(), bundle.options(), &fonts);
    ensure_eq!(
        again,
        written,
        "the format is not stable under a round trip"
    );

    let original = jlreq::layout_document(&document, &fonts, options)?;
    let replayed = bundle.replay(&fonts)?;
    ensure_eq!(replayed, original, "the replayed layout is a different one");
    Ok(())
}

/// The SHA-256 of `font_test_data::NOTO_SANS_JP_CFF`, stated rather than recomputed.
///
/// A test that asked this crate for the digest and compared it with this crate's own answer would agree with itself whatever the answer was.
/// The digest identifies `NotoSansJP-Regular.subset.otf` from `font-test-data 0.10.1`.
const NOTO_SANS_JP_CFF_SHA256: [u8; 32] = [
    0xd3, 0xca, 0x35, 0xb7, 0x08, 0x36, 0x7b, 0xfc, 0xbd, 0xa2, 0x88, 0x04, 0x8f, 0xcd, 0x64, 0x83,
    0xe6, 0x09, 0xd6, 0x18, 0x51, 0x1a, 0x91, 0x3e, 0xce, 0x34, 0xf4, 0x27, 0x8e, 0x93, 0xa2, 0x58,
];

#[test]
fn every_escape_the_format_defines_survives_the_round_trip() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    let awkward = "a\"b\\c\nd\re\tf";
    let document = DocumentBuilder::new(awkward).build()?;

    let written = replay::write(&document, &options, &fonts);
    ensure!(
        written.contains("text \"a\\\"b\\\\c\\nd\\re\\tf\""),
        "{written}"
    );
    ensure_eq!(
        written
            .lines()
            .filter(|line| line.starts_with("text "))
            .count(),
        1,
        "{written}"
    );

    let bundle = replay::read(&written)?;
    ensure_eq!(bundle.document().text(), awkward, "every escape came back");

    let mut spanned = DocumentBuilder::new("ab");
    spanned.span(
        0..2,
        SpanStyle::plain()
            .with_families([awkward, "Tinos"])
            .with_font_size(FontSize::try_new(18.0)?),
    )?;
    let spanned = spanned.build()?;
    let read_back = replay::read(&replay::write(&spanned, &options, &fonts))?;
    let (_, style) = read_back
        .document()
        .spans()
        .next()
        .ok_or("the span came back")?;
    ensure_eq!(
        style.families(),
        [awkward, "Tinos"],
        "a family name carries every escape too"
    );
    Ok(())
}

#[test]
fn a_bundle_says_which_faces_it_was_written_from() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    let builder = DocumentBuilder::new("日本語");
    let document = builder.build()?;
    let bundle = replay::read(&replay::write(&document, &options, &fonts))?;

    ensure_eq!(bundle.faces().len(), 2);
    ensure_eq!(bundle.faces()[0].family(), "Noto Sans JP");
    ensure_eq!(bundle.faces()[1].style().weight(), 700);
    ensure_eq!(bundle.faces()[1].style().slant(), FontSlant::Italic);
    ensure_eq!(
        bundle.faces()[0].byte_length(),
        font_test_data::NOTO_SANS_JP_CFF.len()
    );
    ensure!(bundle.mismatched_faces(&fonts).is_empty());

    let mut other = FontLibrary::new();
    other.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    other.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Tinos", FontStyle::new(700, 75, FontSlant::Italic))
            .with_index(0),
    )?;
    let missing = bundle.mismatched_faces(&other);
    ensure_eq!(missing.len(), 1);
    ensure_eq!(missing[0].family(), "Noto Sans JP");

    ensure_eq!(bundle.mismatched_faces(&FontLibrary::new()).len(), 2);

    let mut renamed = FontLibrary::new();
    renamed.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new(
            "Not What It Was Called",
            FontStyle::new(300, 125, FontSlant::Oblique),
        )
        .with_index(0),
    )?;
    ensure_eq!(
        bundle.mismatched_faces(&renamed).len(),
        2,
        "identical bytes under another family and style are another face"
    );

    let mut collection = FontLibrary::new();
    collection.register_face(
        Arc::<[u8]>::from(font_test_data::ttc::TTC),
        jlreq::FontFaceOptions::new("Fixture TTC", FontStyle::NORMAL).with_index(1),
    )?;
    let from_collection = replay::read(&replay::write(
        &DocumentBuilder::new("A").build()?,
        &options,
        &collection,
    ))?;
    ensure_eq!(from_collection.faces()[0].face_index(), 1);
    ensure!(from_collection.mismatched_faces(&collection).is_empty());

    ensure_eq!(bundle.faces()[0].face_index(), 0);
    ensure_eq!(
        bundle.faces()[0].digest(),
        NOTO_SANS_JP_CFF_SHA256,
        "the record carries the digest of the bytes it was written from"
    );
    ensure_ne!(
        bundle.faces()[0].digest(),
        bundle.faces()[1].digest(),
        "two faces over different bytes do not share a digest"
    );
    Ok(())
}

#[test]
fn replay_identity_detects_a_changed_primary_without_preventing_replay()
-> Result<(), Box<dyn Error>> {
    let mut fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    let document = DocumentBuilder::new("\u{10ffff}").build()?;
    let original = jlreq::layout_document(&document, &fonts, options.clone())?;
    let bundle = replay::read(&replay::write(&document, &options, &fonts))?;
    ensure(
        bundle.matches_fonts(&fonts),
        "the captured primary must match",
    )?;

    let second = fonts.fonts().get(1).ok_or("second face")?.id().clone();
    fonts.set_primary(&second)?;
    ensure(
        !bundle.matches_fonts(&fonts),
        "a changed primary must mismatch",
    )?;
    ensure(
        !bundle.mismatched_faces(&fonts).is_empty(),
        "the primary mismatch needs an explanation",
    )?;
    let replayed = bundle.replay(&fonts)?;
    ensure(
        original != replayed,
        "deliberate replay must use the changed primary",
    )?;
    ensure(
        replayed.glyphs().all(|glyph| glyph.font_id() == &second),
        "every fallback glyph must use the changed primary",
    )?;

    let changed = replay::read(&replay::write(&document, &options, &fonts))?;
    ensure(
        changed.matches_fonts(&fonts),
        "recapturing the primary must match",
    )?;
    ensure(
        changed.mismatched_faces(&fonts).is_empty(),
        "a matching primary has no face mismatch",
    )?;
    Ok(())
}

#[test]
fn replay_identity_detects_changed_fallback_priority() -> Result<(), Box<dyn Error>> {
    let mut fonts = fonts()?;
    let extra = fonts.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Alternate", FontStyle::NORMAL).with_index(0),
    )?;
    let options = layout_options(240.0, 16.0)?;
    let document = DocumentBuilder::new("A").build()?;
    let bundle = replay::read(&replay::write(&document, &options, &fonts))?;
    fonts.set_fallback_order([&extra])?;
    ensure(
        !bundle.matches_fonts(&fonts),
        "a changed fallback order must mismatch",
    )?;
    ensure(
        !bundle.mismatched_faces(&fonts).is_empty(),
        "the fallback mismatch needs an explanation",
    )?;
    let changed = replay::read(&replay::write(&document, &options, &fonts))?;
    ensure(
        changed.matches_fonts(&fonts),
        "recapturing fallback priority must match",
    )?;
    Ok(())
}

#[test]
fn replay_identity_binds_registration_order_and_cardinality() -> Result<(), Box<dyn Error>> {
    let options = layout_options(240.0, 16.0)?;
    let document = DocumentBuilder::new("A").build()?;
    let expected = fonts()?;
    let bundle = replay::read(&replay::write(&document, &options, &expected))?;
    let mut reordered = FontLibrary::new();
    for resource in expected.fonts().iter().rev() {
        reordered.register_face(
            Arc::<[u8]>::from(resource.bytes()),
            jlreq::FontFaceOptions::new(resource.family(), resource.style())
                .with_index(resource.face_index()),
        )?;
    }
    ensure(
        !bundle.matches_fonts(&reordered),
        "reordered registrations must mismatch",
    )?;
    ensure(
        !bundle.mismatched_faces(&reordered).is_empty(),
        "reordered faces need an explanation",
    )?;

    let mut extra = fonts()?;
    extra.register_font(Arc::<[u8]>::from(font_test_data::TINOS_SUBSET))?;
    ensure(
        !bundle.matches_fonts(&extra),
        "extra registrations must mismatch",
    )?;
    ensure(
        !bundle.mismatched_faces(&extra).is_empty(),
        "extra registrations mark captured faces",
    )?;

    let empty = FontLibrary::new();
    let no_faces = replay::read(&replay::write(&document, &options, &empty))?;
    ensure(no_faces.matches_fonts(&empty), "empty libraries must match")?;
    ensure(
        !no_faces.matches_fonts(&expected),
        "an empty capture must reject a nonempty library",
    )?;
    ensure(
        no_faces.mismatched_faces(&expected).is_empty(),
        "an empty capture cannot name mismatched faces",
    )?;

    let mut duplicates = FontLibrary::new();
    duplicates.register_font(Arc::<[u8]>::from(font_test_data::TINOS_SUBSET))?;
    let one = replay::read(&replay::write(&document, &options, &duplicates))?;
    duplicates.register_font(Arc::<[u8]>::from(font_test_data::TINOS_SUBSET))?;
    let two = replay::read(&replay::write(&document, &options, &duplicates))?;
    ensure(
        !one.matches_fonts(&duplicates),
        "duplicate registrations change cardinality",
    )?;
    ensure(
        two.matches_fonts(&duplicates),
        "captured duplicate registrations must match",
    )?;
    let mut only_one = FontLibrary::new();
    only_one.register_font(Arc::<[u8]>::from(font_test_data::TINOS_SUBSET))?;
    ensure(
        !two.matches_fonts(&only_one),
        "a missing duplicate must mismatch",
    )?;
    ensure(
        !two.mismatched_faces(&only_one).is_empty(),
        "the missing duplicate needs an explanation",
    )?;
    Ok(())
}

#[test]
fn legacy_face_records_mean_default_font_selection_and_rendering() -> Result<(), Box<dyn Error>> {
    let mut fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    let document = DocumentBuilder::new("A").build()?;
    let written = replay::write(&document, &options, &fonts);
    let legacy = written
        .lines()
        .map(|line| {
            if line.starts_with("face ") {
                line.split_once(" primary=")
                    .map_or(line, |(prefix, _)| prefix)
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let bundle = replay::read(&legacy)?;
    ensure(
        bundle.matches_fonts(&fonts),
        "legacy records retain default font state",
    )?;
    ensure(
        bundle.replay(&fonts)? == jlreq::layout_document(&document, &fonts, options)?,
        "legacy records must reproduce a default library",
    )?;
    let second = fonts.fonts().get(1).ok_or("second face")?.id().clone();
    fonts.set_primary(&second)?;
    ensure(
        !bundle.matches_fonts(&fonts),
        "legacy defaults must detect a changed primary",
    )?;
    Ok(())
}

#[test]
fn replay_refuses_invalid_font_state_and_repeated_face_fields() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    let document = DocumentBuilder::new("A").build()?;
    let written = replay::write(&document, &options, &fonts);
    let face = written
        .lines()
        .find(|line| line.starts_with("face "))
        .and_then(|line| line.split_once(" primary=").map(|(prefix, _)| prefix))
        .ok_or("face record")?;
    let prefix = "jlreq.replay/1\ntext \"A\"\noption line-extent=15360 font-size=1024\n";
    for (fields, expected_code) in [
        ("primary=false", "replay.malformed-record"),
        ("primary=true primary=true", "replay.malformed-record"),
        ("primary=yes", "replay.malformed-record"),
        ("fallback=1", "replay.malformed-record"),
        ("fallback=-1", "replay.malformed-record"),
        ("embolden=yes", "replay.malformed-record"),
        ("skew=5760", "option.synthetic-skew"),
        ("skew=-5760", "option.synthetic-skew"),
        ("skew=2147483647", "option.synthetic-skew"),
        ("skew=-2147483648", "option.synthetic-skew"),
        (
            "variations=77676874:1,77676874:2",
            "replay.malformed-record",
        ),
        ("variations=7767687x:1", "replay.malformed-record"),
        ("variations=7767:1", "replay.malformed-record"),
        ("variations=61206263:1", "option.tag"),
        ("variations=77676874:-2147483648", "option.variation"),
        (
            "variations=77676874:1 variations=77676874:2",
            "replay.malformed-record",
        ),
    ] {
        let key = fields.split_once('=').ok_or("font setting")?.0;
        let settings = ["primary=true", "fallback=0", "embolden=false", "skew=0"]
            .into_iter()
            .filter(|setting| setting.split('=').next() != Some(key))
            .chain([fields])
            .collect::<Vec<_>>()
            .join(" ");
        let error = match replay::read(&format!("{prefix}{face} {settings}\n")) {
            Err(error) => error,
            Ok(_) => return Err(format!("invalid font state was accepted: {fields}").into()),
        };
        ensure(
            error.code() == expected_code,
            format!("{fields}: expected {expected_code}, got {}", error.code()),
        )?;
    }
    let first = "primary=true fallback=0 embolden=false skew=0";
    for fields in [
        "primary=true fallback=1 embolden=false skew=0",
        "primary=false fallback=0 embolden=false skew=0",
    ] {
        let error = match replay::read(&format!("{prefix}{face} {first}\n{face} {fields}\n")) {
            Err(error) => error,
            Ok(_) => return Err(format!("invalid selection state was accepted: {fields}").into()),
        };
        ensure(
            error.code() == "replay.malformed-record",
            format!(
                "invalid selection state returned {}: {fields}",
                error.code()
            ),
        )?;
    }
    Ok(())
}

#[test]
fn replay_refuses_the_minimum_signed_variation_without_panicking() {
    let input = concat!(
        "jlreq.replay/1\n",
        "text \"A\"\n",
        "option line-extent=15360 font-size=1024\n",
        "variation wght=-2147483648\n",
    );
    let error = replay::read(input).expect_err("an out-of-range variation must return an error");
    assert_eq!(error.code(), "option.variation");
}

#[test]
fn a_bundle_is_readable_and_its_comments_are_ignored() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = layout_options(240.0, 16.0)?;
    let mut builder = DocumentBuilder::new("本当ですか？\nそうです。");
    builder.mandatory_break(18)?;
    let document = builder.build()?;
    let written = replay::write(&document, &options, &fonts);

    ensure!(
        written.contains("text \"本当ですか？\\nそうです。\""),
        "{written}"
    );

    ensure!(
        written.contains("\npolicy kinsoku.level=strict\n"),
        "{written}"
    );

    let annotated = written.replace("\ntext ", "\n# this is what the reporter saw\n\ntext ");
    ensure_eq!(replay::read(&annotated)?, replay::read(&written)?);

    Ok(())
}

/// A reported document, reduced to the thing that was reported.
///
/// The bundle below is what an issue actually looks like: several paragraphs, spans nobody needs, constructs nobody needs, and a style stating a dozen things of which one matters.
/// The predicate is the one a maintainer would write — "is the diagnostic still there?"
/// —
/// and the shrinker's whole job is to hand back the smallest document that still answers yes, so that reading it is reading the defect rather than hunting for it.
#[test]
fn a_reported_layout_reduces_to_the_line_that_reported_it() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let options = options()?;
    let document = document()?;
    let bundle = replay::read(&replay::write(&document, &options, &fonts))?;

    let reported = |held: &replay::Bundle| {
        held.document()
            .constructs()
            .any(|construct| matches!(construct, jlreq::InlineConstruct::Warichu { .. }))
            && held
                .replay(&fonts)
                .is_ok_and(|layout| layout.lines().len() >= 2)
    };
    ensure!(reported(&bundle), "the fixture is the case being reduced");

    let shrunk = replay::shrink_within(&bundle, 1_000, reported);
    let small = shrunk.bundle();
    ensure!(reported(small), "a reduced repro still reproduces");
    ensure!(
        shrunk.kept() > 0,
        "nothing was reduced at all: {} tried over {} round(s)",
        shrunk.tried(),
        shrunk.rounds()
    );
    ensure!(
        !shrunk.is_exhausted(),
        "the stated budget did not reach a fixed point: {} tried",
        shrunk.tried()
    );

    ensure_eq!(
        Some(shrunk.rounds()),
        shrunk.kept().checked_add(1),
        "{} keep(s) over {} pass(es)",
        shrunk.kept(),
        shrunk.rounds()
    );
    ensure!(
        shrunk.tried() >= shrunk.kept(),
        "every keep was tried first"
    );

    ensure!(
        small.document().text().len() < document.text().len(),
        "text: {} -> {}",
        document.text().len(),
        small.document().text().len()
    );
    ensure_eq!(
        small.document().construct_count(),
        1,
        "everything but the construct the predicate named is gone"
    );
    ensure_eq!(
        small.document().spans().count(),
        0,
        "a span the report does not depend on is not part of the report"
    );
    ensure!(
        replay::write(small.document(), small.options(), &fonts).len()
            < replay::write(&document, &options, &fonts).len(),
        "the bundle a reporter would hand back is not smaller"
    );

    let again = replay::read(&replay::write(small.document(), small.options(), &fonts))?;
    ensure_eq!(again.document(), small.document());
    ensure_eq!(again.options(), small.options());
    Ok(())
}

/// A predicate nothing satisfies leaves the bundle exactly as it was.
#[test]
fn a_reduction_nothing_accepts_changes_nothing() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let bundle = replay::read(&replay::write(&document()?, &options()?, &fonts))?;
    let shrunk = replay::shrink(&bundle, |_| false);
    ensure_eq!(shrunk.bundle(), &bundle);
    ensure_eq!(shrunk.kept(), 0);
    ensure!(shrunk.tried() > 0, "candidates were offered");
    ensure!(!shrunk.is_exhausted());

    let none = replay::shrink_within(&bundle, 0, |_| true);
    ensure_eq!(none.bundle(), &bundle);
    ensure_eq!(none.tried(), 0);
    ensure!(none.is_exhausted());
    Ok(())
}

#[test]
fn a_budget_stops_at_the_first_untried_reduction() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let mut interrupted = std::collections::BTreeSet::new();
    let pair = DocumentBuilder::new("日b").build()?;
    let plain = layout_options(240.0, 16.0)?.with_alignment(Alignment::Start);
    let original = replay::read(&replay::write(&pair, &plain, &fonts))?;
    let sequences = [
        (None, ["", "b", "日"].as_slice()),
        (Some(""), [""].as_slice()),
        (Some("b"), ["", "b", ""].as_slice()),
        (Some("日"), ["", "b", "日", ""].as_slice()),
    ];
    for budget in (0..=5).chain([usize::MAX - 1, usize::MAX]) {
        for (accepted, sequence) in sequences {
            let mut offered = Vec::new();
            let small = replay::shrink_within(&original, budget, |candidate| {
                let text = candidate.document().text();
                offered.push(text.to_owned());
                Some(text) == accepted
            });
            let expected = sequence.iter().take(budget).copied().collect::<Vec<_>>();
            let kept = accepted.filter(|text| expected.contains(text));
            ensure_eq!(offered, expected, "budget {budget}, accept {accepted:?}");
            ensure_eq!(small.bundle().document().text(), kept.unwrap_or("日b"));
            ensure_eq!(small.tried(), expected.len());
            ensure_eq!(small.kept(), usize::from(kept.is_some()));
            ensure_eq!(small.rounds(), if kept.is_some() { 2 } else { 1 });
            ensure_eq!(small.is_exhausted(), budget < sequence.len());
            if accepted.is_none() && small.is_exhausted() {
                ensure!(interrupted.insert(small.tried()));
            }
        }
    }
    for calls in 0..3 {
        ensure!(
            interrupted.contains(&calls),
            "unchecked rejection count {calls}"
        );
    }
    Ok(())
}

/// A predicate everything satisfies reduces to the smallest document there is.
#[test]
fn a_predicate_everything_satisfies_reduces_to_almost_nothing() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let bundle = replay::read(&replay::write(&document()?, &options()?, &fonts))?;
    let shrunk = replay::shrink(&bundle, |_| true);
    let small = shrunk.bundle();
    ensure!(
        small.document().text().chars().count() <= 1,
        "a predicate with no content left {:?}",
        small.document().text()
    );
    ensure_eq!(small.document().construct_count(), 0);
    ensure_eq!(small.document().spans().count(), 0);
    ensure_eq!(small.document().mandatory_breaks().len(), 0);
    ensure_eq!(small.options().style(), &jlreq::Style::default());
    ensure_eq!(small.options().language(), "und");
    ensure!(small.options().features().is_empty());
    ensure!(small.options().tab_stops().is_empty());
    Ok(())
}
