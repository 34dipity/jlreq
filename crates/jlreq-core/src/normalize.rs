// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{string::String, vec::Vec};

use crate::arith::ByteOffset;
use crate::model::{Cluster, Frame, InputError, InputErrorCode, ShapedText, Size};
use crate::spec;

#[cfg(kani)]
mod kani_laws;

impl ShapedText {
    /// Validate and own a source string and its shaped cluster sequence.
    ///
    /// # Errors
    ///
    /// [`InputErrorCode::UncoveredText`] when a non-empty source carries no clusters.
    /// [`InputErrorCode::ClusterOutOfRange`] when clusters arrive for an empty source.
    /// The same code covers a cluster range that is empty or outside the source.
    /// [`InputErrorCode::InvalidUtf8Boundary`] when an endpoint is not a UTF-8 boundary.
    /// [`InputErrorCode::OverlappingClusters`] when a cluster starts before its place.
    /// [`InputErrorCode::UncoveredText`] when the clusters leave a gap or stop early.
    /// [`InputErrorCode::NegativeAdvance`] when a cluster states a negative advance.
    /// A non-proportional cluster may cover one Appendix A key or one Appendix A pair.
    /// [`InputErrorCode::ClusterCoversMultipleKeys`] names one that covers more.
    pub fn new<S, I>(source: S, size: Size, frame: Frame, clusters: I) -> Result<Self, InputError>
    where
        S: Into<String>,
        I: IntoIterator<Item = Cluster>,
    {
        let source = source.into();
        let clusters: Vec<_> = clusters.into_iter().collect();
        validate_clusters(&source, frame, &clusters)?;
        Ok(Self {
            source,
            size,
            frame,
            clusters,
        })
    }

    pub(crate) fn cluster_boundary(&self, at: usize) -> bool {
        let shaped_boundary = at == 0
            || at == self.source.len()
            || self
                .clusters
                .binary_search_by_key(&at, |cluster| cluster.range().start)
                .is_ok();
        shaped_boundary && !splits_appendix_pair(&self.source, at)
    }

    pub(crate) fn cluster_ordinal(&self, at: usize) -> Option<usize> {
        if at == self.source.len() {
            return Some(self.clusters.len());
        }
        match self
            .clusters
            .binary_search_by_key(&at, |cluster| cluster.range().start)
        {
            Ok(ordinal) => Some(ordinal),
            Err(_) => None,
        }
    }
}

fn validate_clusters(
    source: &str,
    default_frame: Frame,
    clusters: &[Cluster],
) -> Result<(), InputError> {
    validate_cluster_presence(source, clusters)?;

    let source_end = ByteOffset::new(source.len());
    let mut cursor = ByteOffset::new(0);
    for cluster in clusters {
        let range = cluster.range();
        let start = ByteOffset::new(range.start);
        let end = ByteOffset::new(range.end);
        if end.distance_from(start) == 0 || end > source_end {
            return Err(InputError::new(
                InputErrorCode::ClusterOutOfRange,
                Some(range),
                "a cluster range is empty or outside the source",
            ));
        }
        if !source.is_char_boundary(range.start) || !source.is_char_boundary(range.end) {
            return Err(InputError::new(
                InputErrorCode::InvalidUtf8Boundary,
                Some(range),
                "a cluster endpoint is not a UTF-8 code-point boundary",
            ));
        }
        match start.cmp(&cursor) {
            core::cmp::Ordering::Less => {
                return Err(InputError::new(
                    InputErrorCode::OverlappingClusters,
                    Some(range),
                    "clusters must cover the source exactly once in source order",
                ));
            },
            core::cmp::Ordering::Greater => {
                return Err(InputError::new(
                    InputErrorCode::UncoveredText,
                    Some(range),
                    "clusters must cover the source exactly once in source order",
                ));
            },
            core::cmp::Ordering::Equal => {},
        }
        if cluster.advance_units() < 0_i32 {
            return Err(InputError::new(
                InputErrorCode::NegativeAdvance,
                Some(range),
                "a shaped advance cannot be negative",
            ));
        }
        let piece = &source[range.clone()];
        if cluster.frame_override().unwrap_or(default_frame) != Frame::Proportional
            && covers_multiple_keys(piece)
        {
            return Err(InputError::new(
                InputErrorCode::ClusterCoversMultipleKeys,
                Some(range),
                "a non-proportional shaped cluster may cover only one Appendix A key",
            ));
        }
        cursor = end;
    }
    if cursor != source_end {
        return Err(InputError::new(
            InputErrorCode::UncoveredText,
            Some(cursor.get()..source_end.get()),
            "clusters must cover the source exactly once",
        ));
    }
    Ok(())
}

fn validate_cluster_presence(source: &str, clusters: &[Cluster]) -> Result<(), InputError> {
    if source.is_empty() && !clusters.is_empty() {
        return Err(InputError::new(
            InputErrorCode::ClusterOutOfRange,
            clusters.first().map(Cluster::range),
            "an empty source cannot contain shaped clusters",
        ));
    }
    if !source.is_empty() && clusters.is_empty() {
        return Err(InputError::new(
            InputErrorCode::UncoveredText,
            Some(0..source.len()),
            "non-empty source text must be covered by shaped clusters",
        ));
    }
    Ok(())
}

fn splits_appendix_pair(source: &str, at: usize) -> bool {
    if !source.is_char_boundary(at) {
        return false;
    }
    let Some(before) = source[..at].chars().next_back() else {
        return false;
    };
    let Some(after) = source[at..].chars().next() else {
        return false;
    };
    spec::is_pair(before, after)
}

fn covers_multiple_keys(piece: &str) -> bool {
    let mut characters = piece.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    let Some(second) = characters.next() else {
        return false;
    };
    characters.next().is_some() || !spec::is_pair(first, second)
}

#[cfg(test)]
mod tests {
    use super::{
        Cluster, Frame, InputErrorCode, ShapedText, Size, covers_multiple_keys,
        splits_appendix_pair,
    };

    fn size() -> Size {
        Size::square(1_000).expect("positive size")
    }

    #[test]
    fn shaped_boundaries_include_endpoints_but_not_appendix_pair_splits() {
        let text = ShapedText::new(
            "ab",
            size(),
            Frame::Proportional,
            [
                Cluster::new(0..1, crate::axis::InlineExtent::from_units(500)),
                Cluster::new(1..2, crate::axis::InlineExtent::from_units(500)),
            ],
        )
        .expect("valid text");
        assert!(text.cluster_boundary(0));
        assert!(text.cluster_boundary(1));
        assert!(text.cluster_boundary(2));
        assert!(!text.cluster_boundary(3));

        let pair = "\u{02e5}\u{02e9}";
        let split = '\u{02e5}'.len_utf8();
        let paired = ShapedText::new(
            pair,
            size(),
            Frame::Proportional,
            [
                Cluster::new(0..split, crate::axis::InlineExtent::from_units(500)),
                Cluster::new(
                    split..pair.len(),
                    crate::axis::InlineExtent::from_units(500),
                ),
            ],
        )
        .expect("proportional pair may be separately shaped");
        assert!(!paired.cluster_boundary(split));
    }

    #[test]
    fn cluster_validation_distinguishes_range_and_advance_boundaries() {
        let empty = ShapedText::new(
            "a",
            size(),
            Frame::FullEm,
            [Cluster::new(0..0, crate::axis::InlineExtent::from_units(0))],
        )
        .expect_err("empty cluster range");
        assert_eq!(empty.code(), InputErrorCode::ClusterOutOfRange);

        let outside = ShapedText::new(
            "a",
            size(),
            Frame::FullEm,
            [Cluster::new(0..2, crate::axis::InlineExtent::from_units(0))],
        )
        .expect_err("outside cluster range");
        assert_eq!(outside.code(), InputErrorCode::ClusterOutOfRange);

        let negative = ShapedText::new(
            "a",
            size(),
            Frame::FullEm,
            [Cluster::new(
                0..1,
                crate::axis::InlineExtent::from_units(-1),
            )],
        )
        .expect_err("negative advance");
        assert_eq!(negative.code(), InputErrorCode::NegativeAdvance);
        assert!(
            ShapedText::new(
                "a",
                size(),
                Frame::FullEm,
                [Cluster::new(0..1, crate::axis::InlineExtent::from_units(0))]
            )
            .is_ok(),
            "zero advance is valid"
        );

        let overlap = ShapedText::new(
            "abc",
            size(),
            Frame::Proportional,
            [
                Cluster::new(0..2, crate::axis::InlineExtent::from_units(1)),
                Cluster::new(1..3, crate::axis::InlineExtent::from_units(1)),
            ],
        )
        .expect_err("overlapping clusters");
        assert_eq!(overlap.code(), InputErrorCode::OverlappingClusters);
        let gap = ShapedText::new(
            "abc",
            size(),
            Frame::Proportional,
            [
                Cluster::new(0..1, crate::axis::InlineExtent::from_units(1)),
                Cluster::new(2..3, crate::axis::InlineExtent::from_units(1)),
            ],
        )
        .expect_err("uncovered text between clusters");
        assert_eq!(gap.code(), InputErrorCode::UncoveredText);
    }

    #[test]
    fn appendix_pair_helpers_cover_all_guard_edges() {
        let pair = "\u{02e5}\u{02e9}";
        let split = '\u{02e5}'.len_utf8();
        assert!(!covers_multiple_keys(pair));
        assert!(!covers_multiple_keys(""));
        assert!(!covers_multiple_keys("a"));
        assert!(covers_multiple_keys("ab"));
        assert!(covers_multiple_keys("abc"));
        assert!(splits_appendix_pair(pair, split));
        assert!(!splits_appendix_pair(pair, 0));
        assert!(!splits_appendix_pair(pair, pair.len()));
        assert!(!splits_appendix_pair("é", 1));
    }
}
