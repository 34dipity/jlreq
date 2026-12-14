// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Composer, NOTHING, Node, UNREACHED};

fn origin() -> Node {
    Node {
        cost: NOTHING,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    }
}

#[test]
fn backtracking_never_fabricates_a_line_for_an_unreached_endpoint() {
    let mut work = Composer::new();
    work.nodes.extend([
        origin(),
        Node {
            cost: UNREACHED,
            ..origin()
        },
    ]);
    work.backtrack();
    assert!(work.chosen.is_empty());
}

#[test]
fn backtracking_rejects_a_predecessor_outside_the_search_graph() {
    let mut work = Composer::new();
    work.nodes.extend([
        origin(),
        Node {
            previous: usize::MAX,
            line_count: 1,
            ..origin()
        },
    ]);
    work.backtrack();
    assert!(work.chosen.is_empty());
}
