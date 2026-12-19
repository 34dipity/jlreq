// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::super::{Candidate, CandidateEdge, CandidateLine, LineContext};
use super::{IllustrationPosition, InlineExtent, PagePosition, PageSlot, Path, Step};
use crate::model::WritingMode;
use crate::region::PageGrid;
use alloc::vec;
use alloc::vec::Vec;

fn with_picture(at: PagePosition) -> Path {
    let line = CandidateLine {
        edge: CandidateEdge { start: 0, end: 1 },
        context: LineContext {
            start: 0,
            end: 3,
            index: 0,
        },
        candidate: Candidate {
            offset: 3,
            mandatory: true,
            discretionary: false,
        },
        source_start: 0,
        is_last: true,
    };
    let step = Step {
        paragraph_index: 0,
        line,
        at: PageSlot {
            ordinal: 1,
            used: 0,
        },
        measure: InlineExtent::zero(),
        inset: InlineExtent::zero(),
        released: Vec::new(),
        heading: None,
        notes: Vec::new(),
        side_offsets: Vec::new(),
        tables: Vec::new(),
        pictures: vec![(0, at, IllustrationPosition::ColumnFoot)],
    };
    Path {
        steps: vec![step],
        ..Path::default()
    }
}

#[test]
fn equal_breaks_keep_the_earlier_illustration_in_both_orders() {
    for mode in WritingMode::ALL {
        for columns in [1_i32, 2_i32] {
            let grid = PageGrid::new(8, 4, 6, columns).expect("page");
            let at = |index| grid.position(mode, index, 3).expect("illustration");
            for pair in [[1, 0], [0, 1]] {
                let mut paths = Vec::new();
                for index in pair {
                    Path::keep(&mut paths, with_picture(at(index)));
                }
                assert_eq!(paths.len(), 1);
                assert_eq!(paths[0].steps[0].pictures[0].1, at(0));
            }
        }
    }
}
