// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::ops::Range;

use icu_segmenter::LineSegmenter;
use icu_segmenter::options::LineBreakOptions;

use super::preparation::{ParagraphSegment, PreparedText};
use super::result::ranges_overlap;
use crate::document::DocumentConstruct;
use crate::{Alignment, Document, LayoutError, LayoutOptions};

/// Map a paragraph's UTF-8 byte positions back to the document without clipping either endpoint.
pub(crate) fn document_bytes(
    range: &Range<usize>,
    offset: usize,
) -> Result<Range<usize>, LayoutError> {
    offset
        .checked_add(range.start)
        .zip(offset.checked_add(range.end))
        .map(|(start, end)| start..end)
        .ok_or_else(|| super::bidi::invalid_state(range.clone()))
}

/// Recover both local endpoints of a construct in a paragraph.
pub(super) fn paragraph_bytes(
    range: &Range<usize>,
    offset: usize,
) -> Result<Range<usize>, LayoutError> {
    range
        .start
        .checked_sub(offset)
        .zip(range.end.checked_sub(offset))
        .map(|(start, end)| start..end)
        .ok_or_else(|| {
            LayoutError::invalid_document(
                "document.invalid-construct-range",
                Some(range.clone()),
                "a construct must start inside the paragraph",
            )
        })
}

pub(super) fn paragraph_segments(text: &str) -> Vec<ParagraphSegment> {
    crate::document::paragraph_ranges(text)
        .map(|content| ParagraphSegment { content })
        .collect()
}

pub(super) struct CollectedBreaks {
    pub(super) automatic: Vec<usize>,
    pub(super) explicit: Vec<jlreq_core::Break>,
}

pub(super) fn collect_breaks(
    document: &Document,
    paragraph_range: &Range<usize>,
    source: &str,
    prepared: &PreparedText,
) -> Result<CollectedBreaks, LayoutError> {
    let prohibited = sorted_offsets_in_range(&document.prohibited_breaks, paragraph_range);
    let mandatory = sorted_offsets_in_range(&document.mandatory_breaks, paragraph_range);
    let discretionary = sorted_offsets_in_range(&document.discretionary_breaks, paragraph_range);
    let mut breaks = BTreeMap::new();
    let mut automatic = Vec::new();
    for offset in LineSegmenter::new_auto(LineBreakOptions::default()).segment_str(source) {
        let global = paragraph_range
            .start
            .checked_add(offset)
            .ok_or_else(|| super::bidi::invalid_state(paragraph_range.clone()))?;
        if automatic_break_allowed(
            offset,
            source.len(),
            BoundaryStatus {
                is_cluster_boundary: prepared.is_boundary(offset, source.len()),
                is_prohibited: prohibited.binary_search(&global).is_ok(),
            },
        ) {
            automatic.push(offset);
        }
    }
    for (offsets, strength) in [
        (discretionary, BreakStrength::Discretionary),
        (mandatory, BreakStrength::Mandatory),
    ] {
        for &global in offsets {
            let offset = global
                .checked_sub(paragraph_range.start)
                .ok_or_else(|| super::bidi::invalid_state(paragraph_range.clone()))?;
            if prepared.is_boundary(offset, source.len()) {
                breaks.insert(offset, strength);
            }
        }
    }
    synthesize_furiwake_splits(document, paragraph_range, prepared, &mut breaks)?;
    let explicit = breaks
        .into_iter()
        .map(|(offset, strength)| match strength {
            BreakStrength::Mandatory => jlreq_core::Break::mandatory(offset),
            BreakStrength::Discretionary => jlreq_core::Break::discretionary(offset),
        })
        .collect();
    Ok(CollectedBreaks {
        automatic,
        explicit,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BreakStrength {
    Discretionary,
    Mandatory,
}

/// Derive the `columns - 1` furiwake sublines the caller left implicit.
///
/// The core contract wants explicit split positions (JLReq §3.7.2 describes furiwake sublines as split where declared), so when the caller supplies none inside a furiwake range, the facade balances the range's shaped clusters across the requested columns — `count / columns` clusters per subline, earlier sublines taking the remainder — and inserts the resulting cluster-start offsets as mandatory breaks.
/// Any caller-supplied break strictly inside the range disables synthesis for that construct, and the core then validates the explicit count as before.
/// Ranges with fewer clusters than columns synthesize nothing; the core reports `input.furiwake-split-count` with the construct's range.
fn synthesize_furiwake_splits(
    document: &Document,
    paragraph_range: &Range<usize>,
    prepared: &PreparedText,
    breaks: &mut BTreeMap<usize, BreakStrength>,
) -> Result<(), LayoutError> {
    use std::ops::Bound::Excluded;
    for construct in &document.constructs {
        let DocumentConstruct::Furiwake { range, columns, .. } = construct else {
            continue;
        };
        if range.start < paragraph_range.start || range.end > paragraph_range.end {
            continue;
        }
        let local = paragraph_bytes(range, paragraph_range.start)?;
        let has_user_split = breaks
            .range((Excluded(local.start), Excluded(local.end)))
            .next()
            .is_some();
        if has_user_split {
            continue;
        }
        let window = prepared.cluster_range(&local);
        let count = window.len();
        let columns = usize::from(*columns);
        let (Some(base), Some(remainder)) =
            (count.checked_div(columns), count.checked_rem(columns))
        else {
            continue;
        };
        if base == 0 {
            continue;
        }
        let mut cursor = window.start;
        for lane in 1..columns {
            cursor = cursor
                .checked_add(base)
                .and_then(|end| end.checked_add(usize::from(lane <= remainder)))
                .ok_or_else(|| super::bidi::invalid_state(range.clone()))?;
            let cluster = prepared
                .clusters
                .get(cursor)
                .ok_or_else(|| super::bidi::invalid_state(range.clone()))?;
            breaks.insert(cluster.range.start, BreakStrength::Mandatory);
        }
    }
    Ok(())
}

fn sorted_offsets_in_range<'a>(offsets: &'a [usize], range: &Range<usize>) -> &'a [usize] {
    let start = offsets.partition_point(|offset| *offset < range.start);
    let tail = offsets.split_at(start).1;
    let count = tail.partition_point(|offset| *offset < range.end);
    tail.split_at(count).0
}

#[derive(Debug, Clone, Copy)]
struct BoundaryStatus {
    is_cluster_boundary: bool,
    is_prohibited: bool,
}

const fn automatic_break_allowed(offset: usize, source_len: usize, status: BoundaryStatus) -> bool {
    offset > 0 && offset < source_len && status.is_cluster_boundary && !status.is_prohibited
}

pub(super) fn collect_tab_stops(
    source: &str,
    options: &LayoutOptions,
    line_extent: jlreq_core::InlineExtent,
    explicit: &[crate::TabStop],
) -> Result<Vec<jlreq_core::TabStop>, LayoutError> {
    if !source.contains('\t') {
        return Ok(Vec::new());
    }
    if !explicit.is_empty() {
        return explicit.iter().map(|stop| stop.core()).collect();
    }
    let interval = crate::units::multiply_extent(
        options.font_size.inline_extent(),
        i32::from(options.tab_width),
    );
    let mut position = interval;
    let mut result = Vec::new();
    for _ in 0..options.limits.constructs {
        if position >= line_extent {
            break;
        }
        result.push(jlreq_core::TabStop::new(
            position,
            jlreq_core::TabAlignment::Start,
        )?);
        position = position.clamped_add(interval);
    }
    Ok(result)
}

/// The paragraph style whose range fully contains this paragraph, if any.
///
/// A style that overlaps a paragraph without containing it is rejected:
/// half a paragraph cannot take its own measure or alignment.
pub(super) fn paragraph_style_for<'a>(
    document: &'a Document,
    content: &Range<usize>,
) -> Result<Option<&'a crate::ParagraphStyle>, LayoutError> {
    for (range, style) in &document.paragraph_styles {
        if range.start > content.end {
            break;
        }

        if content.start >= content.end {
            let trailing_anchor =
                content.start == document.text.len() && range.end == content.start;
            if range.contains(&content.start) || trailing_anchor {
                return Ok(Some(style));
            }
            continue;
        }
        if !ranges_overlap(range, content) {
            continue;
        }
        if range.start <= content.start && content.end <= range.end {
            return Ok(Some(style));
        }
        return Err(LayoutError::invalid_document(
            "document.paragraph-style-splits-paragraph",
            Some(range.clone()),
            "a paragraph style must fully contain every paragraph it touches",
        ));
    }
    Ok(None)
}

pub(super) fn annotation_options(options: &LayoutOptions) -> LayoutOptions {
    ruby_annotation_options(options, crate::RubyScale::HALF)
}

/// The options `annotation_options` gives, at the size the caller declared the reading is set at.
///
/// A ruby annotation is shaped at its **block** em, because that is the size a renderer sets the face to; the inline em is then a condensation of those outlines, which `PreparedText::apply_declared_condensation` applies.
/// At [`RubyScale::HALF`](crate::RubyScale::HALF) the two are equal and this is `annotation_options`.
pub(super) fn ruby_annotation_options(
    options: &LayoutOptions,
    scale: crate::RubyScale,
) -> LayoutOptions {
    let mut result = options.clone();
    result.font_size = scale.resolve_block_positive(options.font_size);
    result.alignment = Alignment::Start;
    result
}

#[derive(Clone, Copy)]
pub(super) struct RubyRunSource<'a> {
    pub(super) kind: crate::RubyKind,
    pub(super) local_base: &'a Range<usize>,
    pub(super) paragraph_offset: usize,
    pub(super) declared: &'a [crate::RubyRun],
}

pub(super) fn ruby_runs(
    source: RubyRunSource<'_>,
    base: &PreparedText,
    annotation: &PreparedText,
    annotation_len: usize,
) -> Result<Vec<jlreq_core::RubyRun>, LayoutError> {
    let RubyRunSource {
        kind,
        local_base,
        paragraph_offset,
        declared,
    } = source;
    if !declared.is_empty() {
        return declared
            .iter()
            .map(|run| {
                Ok(jlreq_core::RubyRun::new(
                    paragraph_bytes(&run.base(), paragraph_offset)?,
                    run.annotation(),
                ))
            })
            .collect();
    }
    if kind != crate::RubyKind::Mono {
        return Ok(vec![jlreq_core::RubyRun::new(
            local_base.clone(),
            0..annotation_len,
        )]);
    }
    let base_clusters: Vec<_> = base
        .clusters
        .iter()
        .filter(|cluster| {
            local_base.start <= cluster.range.start && cluster.range.end <= local_base.end
        })
        .collect();
    if base_clusters.len() != annotation.clusters.len() || base_clusters.is_empty() {
        return Err(LayoutError::invalid_document(
            "document.mono-ruby-cluster-count",
            Some(document_bytes(local_base, paragraph_offset)?),
            "mono ruby needs one annotation cluster per base cluster",
        ));
    }
    Ok(base_clusters
        .iter()
        .zip(&annotation.clusters)
        .map(|(base_cluster, annotation_cluster)| {
            jlreq_core::RubyRun::new(base_cluster.range.clone(), annotation_cluster.range.clone())
        })
        .collect())
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use super::{
        BoundaryStatus, RubyRunSource, annotation_options, automatic_break_allowed, collect_breaks,
        collect_tab_stops, paragraph_segments, ruby_runs, sorted_offsets_in_range,
    };
    use crate::engine::fixtures::{cluster, fixture_fonts};
    use crate::engine::preparation::PreparedText;
    use crate::{Alignment, DocumentBuilder, LayoutOptions};

    #[test]
    fn paragraph_separators_keep_original_utf8_ranges() {
        let text = "a\r\nb\rc\nd\u{2028}e\u{2029}f";
        let ranges: Vec<_> = paragraph_segments(text)
            .into_iter()
            .map(|segment| segment.content)
            .collect();
        assert_eq!(ranges, [0..1, 3..4, 5..6, 7..8, 11..12, 15..16]);
        assert_eq!(
            paragraph_segments("\r\n")
                .into_iter()
                .map(|segment| segment.content)
                .collect::<Vec<_>>(),
            [0..0, 2..2]
        );
        let offsets = [0, 1, 3, 4, 6];
        assert_eq!(sorted_offsets_in_range(&offsets, &(1..4)), [1, 3]);
        assert!(sorted_offsets_in_range(&offsets, &(2..3)).is_empty());
    }

    #[test]
    fn automatic_and_explicit_break_filters_are_independent() {
        assert!(automatic_break_allowed(
            3,
            6,
            BoundaryStatus {
                is_cluster_boundary: true,
                is_prohibited: false,
            }
        ));
        assert!(!automatic_break_allowed(
            0,
            6,
            BoundaryStatus {
                is_cluster_boundary: true,
                is_prohibited: false,
            }
        ));
        assert!(!automatic_break_allowed(
            6,
            6,
            BoundaryStatus {
                is_cluster_boundary: true,
                is_prohibited: false,
            }
        ));
        assert!(!automatic_break_allowed(
            3,
            6,
            BoundaryStatus {
                is_cluster_boundary: false,
                is_prohibited: false,
            }
        ));
        assert!(!automatic_break_allowed(
            3,
            6,
            BoundaryStatus {
                is_cluster_boundary: true,
                is_prohibited: true,
            }
        ));

        let (_, id, _) = fixture_fonts();
        let source = "日本";
        let prepared = PreparedText {
            clusters: vec![cluster(0..3, &id), cluster(3..6, &id)],
            bidi: crate::engine::bidi::ParagraphLevels::empty(),
        };
        let plain = DocumentBuilder::new(source).build().unwrap();
        let breaks = collect_breaks(&plain, &(0..6), source, &prepared).unwrap();
        assert_eq!(breaks.automatic, [3]);
        assert!(breaks.explicit.is_empty());

        let mut prohibited = DocumentBuilder::new(source);
        prohibited.prohibit_break(3).unwrap();
        assert!(
            collect_breaks(&prohibited.build().unwrap(), &(0..6), source, &prepared,)
                .unwrap()
                .automatic
                .is_empty()
        );

        let mut mandatory = DocumentBuilder::new(source);
        mandatory.mandatory_break(3).unwrap();
        let mandatory_breaks =
            collect_breaks(&mandatory.build().unwrap(), &(0..6), source, &prepared).unwrap();
        assert_eq!(mandatory_breaks.automatic, [3]);
        assert_eq!(mandatory_breaks.explicit.len(), 1);
        assert!(mandatory_breaks.explicit[0].is_mandatory());
    }

    #[test]
    fn discretionary_breaks_are_lowered_between_allowed_and_mandatory() {
        let source = "廃線";
        let (_, font, _) = fixture_fonts();
        let prepared = PreparedText {
            clusters: vec![cluster(0..3, &font), cluster(3..6, &font)],
            bidi: crate::engine::bidi::ParagraphLevels::empty(),
        };

        let mut discretionary = DocumentBuilder::new(source);
        discretionary.discretionary_break(3).unwrap();
        let breaks =
            collect_breaks(&discretionary.build().unwrap(), &(0..6), source, &prepared).unwrap();
        let inserted = breaks
            .explicit
            .iter()
            .find(|candidate| candidate.offset() == 3)
            .unwrap();
        assert!(inserted.is_discretionary());
        assert!(!inserted.is_mandatory());

        let mut both = DocumentBuilder::new(source);
        both.discretionary_break(3).unwrap();
        both.mandatory_break(3).unwrap();
        let both_breaks =
            collect_breaks(&both.build().unwrap(), &(0..6), source, &prepared).unwrap();
        let both_inserted = both_breaks
            .explicit
            .iter()
            .find(|candidate| candidate.offset() == 3)
            .unwrap();
        assert!(both_inserted.is_mandatory());
    }

    #[test]
    fn tab_stops_and_annotation_options_honor_exact_boundaries() {
        let exact = LayoutOptions::try_new(64.0, 16.0)
            .unwrap()
            .with_tab_width(2)
            .unwrap();
        assert_eq!(
            collect_tab_stops("\t", &exact, exact.line_extent.inline_extent(), &[])
                .unwrap()
                .iter()
                .map(|stop| stop.position().units())
                .collect::<Vec<_>>(),
            [2048_i32]
        );
        let bounded = LayoutOptions::try_new(100.0, 16.0)
            .unwrap()
            .with_tab_width(2)
            .unwrap()
            .with_limits(crate::ResourceLimits::default().with_max_constructs(1));
        assert_eq!(
            collect_tab_stops("\t", &bounded, bounded.line_extent.inline_extent(), &[])
                .unwrap()
                .len(),
            1
        );
        assert!(
            collect_tab_stops("no tab", &bounded, bounded.line_extent.inline_extent(), &[],)
                .unwrap()
                .is_empty()
        );

        let explicit = [
            crate::TabStop::try_new(24.0, crate::TabAlignment::Character('.')).unwrap(),
            crate::TabStop::try_new(48.0, crate::TabAlignment::End).unwrap(),
        ];
        let stops =
            collect_tab_stops("\t", &exact, exact.line_extent.inline_extent(), &explicit).unwrap();
        assert_eq!(
            stops
                .iter()
                .map(|stop| (stop.position().units(), stop.alignment()))
                .collect::<Vec<_>>(),
            [
                (24_i32 * 64_i32, jlreq_core::TabAlignment::Character('.')),
                (48_i32 * 64_i32, jlreq_core::TabAlignment::End),
            ]
        );
        assert!(
            collect_tab_stops(
                "no tab",
                &exact,
                exact.line_extent.inline_extent(),
                &explicit,
            )
            .unwrap()
            .is_empty()
        );

        let source = LayoutOptions::try_new(101.0, 17.0)
            .unwrap()
            .with_alignment(Alignment::End);
        let annotation = annotation_options(&source);
        assert_eq!(annotation.font_size.raw(), 544_i32);
        assert_eq!(annotation.line_extent, source.line_extent);
        assert_eq!(annotation.alignment, Alignment::Start);
    }

    #[test]
    fn ruby_run_lowering_handles_declared_group_and_filtered_mono_runs() {
        let (_, id, _) = fixture_fonts();
        let base = PreparedText {
            clusters: vec![
                cluster(0..1, &id),
                cluster(1..2, &id),
                cluster(2..3, &id),
                cluster(3..4, &id),
                cluster(4..5, &id),
            ],
            bidi: crate::engine::bidi::ParagraphLevels::empty(),
        };
        let annotation = PreparedText {
            clusters: vec![cluster(0..1, &id), cluster(1..2, &id)],
            bidi: crate::engine::bidi::ParagraphLevels::empty(),
        };
        let declared = [crate::RubyRun::new(12..13, 0..1)];
        let runs = ruby_runs(
            RubyRunSource {
                kind: crate::RubyKind::Mono,
                local_base: &(2..3),
                paragraph_offset: 10,
                declared: &declared,
            },
            &base,
            &annotation,
            2,
        )
        .unwrap();
        assert_eq!(runs[0].base(), 2..3);
        assert_eq!(runs[0].annotation(), 0..1);

        let group = ruby_runs(
            RubyRunSource {
                kind: crate::RubyKind::Group,
                local_base: &(2..4),
                paragraph_offset: 0,
                declared: &[],
            },
            &base,
            &annotation,
            2,
        )
        .unwrap();
        assert_eq!(group.len(), 1);
        assert_eq!(group[0].base(), 2..4);
        assert_eq!(group[0].annotation(), 0..2);

        let mono = ruby_runs(
            RubyRunSource {
                kind: crate::RubyKind::Mono,
                local_base: &(2..4),
                paragraph_offset: 0,
                declared: &[],
            },
            &base,
            &annotation,
            2,
        )
        .unwrap();
        assert_eq!(mono.len(), 2);
        assert_eq!(mono[0].base(), 2..3);
        assert_eq!(mono[1].base(), 3..4);
    }
}
