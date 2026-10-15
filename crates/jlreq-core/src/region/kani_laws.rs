// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    FlowLine, Node, NodeId, RegionSlot, SearchProblem, SearchStorage, best_node, break_penalty,
    consumed, fill_prefix, lowest_start, search,
};
use crate::axis::{BlockExtent, ExactBlockExtent, block_extent};

const BREAK: u128 = 1_000_000_000;
const OVERFULL: u128 = 1_000_000_000_000;
const FIRST_BREAK_MASK: u8 = 1;
const SECOND_BREAK_MASK: u8 = 2;
const BOTH_BREAKS_MASK: u8 = 3;
const FIRST_BREAK_LINE: usize = 1;
const SECOND_BREAK_LINE: usize = 2;
const BOUNDED_LINE_COUNT: usize = 3;

#[derive(Clone, Copy)]
struct Model {
    offered: [BlockExtent; 2],
    gap: BlockExtent,
    orphan: u16,
    widow: u16,
}

impl Model {
    fn new(offered: [i32; 2], gap: i32, orphan: u16, widow: u16) -> Self {
        Self {
            offered: offered.map(block_extent),
            gap: block_extent(gap),
            orphan,
            widow,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate {
    mask: u8,
    cost: u128,
}

impl Candidate {
    fn precedes(self, other: Self) -> bool {
        (self.cost, last_start(self.mask)) < (other.cost, last_start(other.mask))
    }
}

#[derive(Clone, Copy)]
struct Costs {
    whole: Option<u128>,
    first: Option<u128>,
    second: Option<u128>,
}

struct BoundedGraph {
    nodes: [Option<Node>; 7],
    layer_starts: [usize; 5],
    layers: usize,
    current: [Option<Node>; 2],
    current_len: usize,
}

struct BoundedProblem<'a> {
    lines: &'a [FlowLine],
    model: Model,
    prefix: [ExactBlockExtent; 4],
}

impl<'a> BoundedProblem<'a> {
    fn new(lines: &'a [FlowLine], model: Model) -> Self {
        let mut prefix = [ExactBlockExtent::zero(); 4];
        fill_prefix(lines, &mut prefix);
        Self {
            lines,
            model,
            prefix,
        }
    }
}

impl SearchProblem for BoundedProblem<'_> {
    fn line_count(&self) -> usize {
        self.lines.len()
    }

    fn last_slot(&self) -> RegionSlot {
        RegionSlot(1)
    }

    fn transition_budget(&self) -> usize {
        usize::MAX
    }

    fn lowest_start(&self, end: usize) -> usize {
        lowest_start(self.lines, end)
    }

    fn break_penalty(&self, end: usize) -> u128 {
        break_penalty(self.lines, self.model.orphan, self.model.widow, end)
    }

    fn consumed(&self, start: usize, end: usize) -> ExactBlockExtent {
        consumed(&self.prefix, start, end, self.model.gap)
    }

    fn offered(&self, slot: RegionSlot) -> ExactBlockExtent {
        let fallback = self
            .model
            .offered
            .last()
            .copied()
            .unwrap_or_else(BlockExtent::zero);
        ExactBlockExtent::from_extent(self.model.offered.get(slot.0).copied().unwrap_or(fallback))
    }
}

impl SearchStorage for BoundedGraph {
    fn with_root(root: Node) -> Self {
        let mut nodes = [None; 7];
        nodes[0] = Some(root);
        let mut layer_starts = [0; 5];
        layer_starts[1] = 1;
        Self {
            nodes,
            layer_starts,
            layers: 1,
            current: [None; 2],
            current_len: 0,
        }
    }

    fn layer_len(&self, line: usize) -> usize {
        if line >= self.layers {
            return 0;
        }
        self.layer_starts[line + 1] - self.layer_starts[line]
    }

    fn source(&self, line: usize, offset: usize) -> Option<(NodeId, Node)> {
        if offset >= self.layer_len(line) {
            return None;
        }
        let id = self.layer_starts[line] + offset;
        self.nodes[id].map(|node| (NodeId(id), node))
    }

    fn node(&self, id: NodeId) -> Option<Node> {
        self.nodes.get(id.0).copied().flatten()
    }

    fn begin_layer(&mut self) {
        self.current = [None; 2];
        self.current_len = 0;
    }

    fn keep(&mut self, candidate: Node) {
        let mut at = 0;
        while at < self.current_len {
            let Some(current) = self.current[at] else {
                return;
            };
            if current.slot == candidate.slot {
                if candidate.cost < current.cost {
                    self.current[at] = Some(candidate);
                }
                return;
            }
            at += 1;
        }
        assert!(self.current_len < self.current.len());
        self.current[self.current_len] = Some(candidate);
        self.current_len += 1;
    }

    fn finish_layer(&mut self) {
        let mut end = self.layer_starts[self.layers];
        let mut at = 0;
        while at < self.current_len {
            assert!(end < self.nodes.len());
            self.nodes[end] = self.current[at];
            end += 1;
            at += 1;
        }
        self.layers += 1;
        assert!(self.layers < self.layer_starts.len());
        self.layer_starts[self.layers] = end;
    }
}

impl Costs {
    fn of(lines: &[FlowLine], model: Model) -> Self {
        Self {
            whole: cost(lines, model, 0),
            first: cost(lines, model, FIRST_BREAK_MASK),
            second: cost(lines, model, SECOND_BREAK_MASK),
        }
    }

    fn best(self) -> Option<Candidate> {
        let mut best = None;
        if let Some(cost) = self.whole {
            best = preceding(best, Candidate { mask: 0, cost });
        }
        if let Some(cost) = self.first {
            best = preceding(
                best,
                Candidate {
                    mask: FIRST_BREAK_MASK,
                    cost,
                },
            );
        }
        if let Some(cost) = self.second {
            best = preceding(
                best,
                Candidate {
                    mask: SECOND_BREAK_MASK,
                    cost,
                },
            );
        }
        best
    }
}

fn preceding(current: Option<Candidate>, candidate: Candidate) -> Option<Candidate> {
    match current {
        Some(current) if !candidate.precedes(current) => Some(current),
        _ => Some(candidate),
    }
}

fn costs_less(first: Option<u128>, second: Option<u128>) -> bool {
    matches!((first, second), (Some(first), Some(second)) if first < second)
}

fn costs_tie(first: Option<u128>, second: Option<u128>) -> bool {
    matches!((first, second), (Some(first), Some(second)) if first == second)
}

fn last_start(mask: u8) -> usize {
    if mask & SECOND_BREAK_MASK != 0 {
        SECOND_BREAK_LINE
    } else {
        usize::from(mask & FIRST_BREAK_MASK)
    }
}

fn allowed_mask(length: usize) -> Option<u8> {
    match length {
        0 | 1 => Some(0),
        SECOND_BREAK_LINE => Some(FIRST_BREAK_MASK),
        BOUNDED_LINE_COUNT => Some(BOTH_BREAKS_MASK),
        _ => None,
    }
}

fn breaks_at(mask: u8, at: usize) -> bool {
    match at {
        FIRST_BREAK_LINE => mask & FIRST_BREAK_MASK != 0,
        SECOND_BREAK_LINE => mask & SECOND_BREAK_MASK != 0,
        _ => false,
    }
}

fn break_cost(lines: &[FlowLine], model: Model, at: usize) -> u128 {
    let Some(previous) = at.checked_sub(1).and_then(|index| lines.get(index)) else {
        return 0;
    };
    let Some(next) = lines.get(at) else {
        return 0;
    };
    if next.starts_region || previous.paragraph != next.paragraph {
        return 0;
    }
    let mut head = 0;
    let mut index = at;
    while let Some(previous_index) = index.checked_sub(1) {
        let Some(line) = lines.get(previous_index) else {
            break;
        };
        if line.paragraph != previous.paragraph {
            break;
        }
        head += 1;
        index = previous_index;
    }
    let mut tail = 0;
    let mut index = at;
    while let Some(line) = lines.get(index) {
        if line.paragraph != next.paragraph {
            break;
        }
        tail += 1;
        let Some(next_index) = index.checked_add(1) else {
            break;
        };
        index = next_index;
    }
    BREAK * u128::from(head < usize::from(model.orphan))
        + BREAK * u128::from(tail < usize::from(model.widow))
}

fn cost(lines: &[FlowLine], model: Model, mask: u8) -> Option<u128> {
    let allowed = allowed_mask(lines.len())?;
    if mask & !allowed != 0 || mask.count_ones() > 1 {
        return None;
    }
    let mut prefix = [ExactBlockExtent::zero(); 4];
    fill_prefix(lines, &mut prefix);
    let mut total = 0;
    let mut start = 0;
    let mut region = 0;
    for end in 1..=lines.len() {
        if end != lines.len() && !breaks_at(mask, end) {
            continue;
        }
        let length = end.checked_sub(start)?;
        let mut at = start;
        while at < end {
            let line = lines.get(at)?;
            if at != start && line.starts_region {
                return None;
            }
            at = at.checked_add(1)?;
        }
        let consumed = consumed(&prefix, start, end, model.gap);
        let offered = ExactBlockExtent::from_extent(*model.offered.get(region)?);
        if consumed > offered {
            if length > 1 {
                return None;
            }
            total += OVERFULL;
        } else if end != lines.len() {
            total += offered.squared_nonnegative_difference(consumed);
        }
        total += break_cost(lines, model, end);
        start = end;
        region += 1;
    }
    Some(total)
}

fn actual(graph: &BoundedGraph, length: usize) -> Option<u8> {
    let (_, mut node) = best_node(graph, length)?;
    if node.end != length {
        return None;
    }
    let mut mask = 0;
    loop {
        if node.end == 0 {
            return Some(mask);
        }
        if node.end != length {
            mask |= match node.end {
                FIRST_BREAK_LINE => FIRST_BREAK_MASK,
                SECOND_BREAK_LINE => SECOND_BREAK_MASK,
                _ => return None,
            };
        }
        node = graph.node(node.previous?)?;
    }
}

fn line(units: i32, paragraph: usize, starts_region: bool) -> FlowLine {
    FlowLine {
        range: 0..0,
        block_extent: block_extent(units),
        paragraph,
        starts_region,
    }
}

fn compare(
    lines: &[FlowLine],
    model: Model,
    expected: Option<Candidate>,
) -> (bool, Option<u8>, Option<Candidate>) {
    let problem = BoundedProblem::new(lines, model);
    match search::<BoundedGraph, _>(&problem) {
        Ok(graph) => (true, actual(&graph, lines.len()), expected),
        Err(_) => (false, None, expected),
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn three_line_region_geometry_matches_two_region_brute_force() {
    let first = i32::from(kani::any::<u8>() & 3);
    let second = i32::from(kani::any::<u8>() & 3);
    let third = i32::from(kani::any::<u8>() & 3);
    let gap = i32::from(kani::any::<u8>() & 1);
    let lines = [
        line(first, 0, false),
        line(second, 1, false),
        line(third, 0, false),
    ];
    let after_first = kani::any();
    let slack = [
        i32::from(kani::any::<bool>()),
        i32::from(kani::any::<bool>()),
    ];
    let offered = if after_first {
        [
            first.max(1) + slack[0],
            (second + third + gap).max(1) + slack[1],
        ]
    } else {
        [
            (first + second + gap).max(1) + slack[0],
            third.max(1) + slack[1],
        ]
    };
    let model = Model::new(offered, gap, 1, 1);
    let costs = Costs::of(&lines, model);
    let expected = costs.best();
    let (succeeded, actual, expected) = compare(&lines, model, expected);

    kani::assert(
        succeeded,
        "jlreq-law-assertion:three-line-region-geometry-stays-within-budget",
    );
    kani::assert(
        actual == expected.map(|candidate| candidate.mask),
        "jlreq-law-assertion:three-line-region-geometry-matches-brute-force",
    );
    kani::cover!(actual == Some(0), "jlreq-law-branch:geometry-one-region");
    kani::cover!(
        actual == Some(1),
        "jlreq-law-branch:geometry-first-boundary"
    );
    kani::cover!(
        actual == Some(2),
        "jlreq-law-branch:geometry-second-boundary"
    );
    kani::cover!(
        costs_tie(costs.first, costs.second) && actual == Some(1),
        "jlreq-law-branch:geometry-earlier-boundary-wins-tie"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn three_line_region_break_rules_match_two_region_brute_force() {
    let second_paragraph = usize::from(!kani::any::<bool>());
    let third_paragraph = if kani::any() { second_paragraph } else { 2 };
    let lines = [
        line(1, 0, false),
        line(0, second_paragraph, false),
        line(2, third_paragraph, false),
    ];
    let model = Model::new(
        [2, 2],
        i32::from(kani::any::<u8>() & 1),
        u16::from(kani::any::<u8>() & 1) + 1,
        u16::from(kani::any::<u8>() & 1) + 1,
    );
    let costs = Costs::of(&lines, model);
    let expected = costs.best();
    let (succeeded, actual, expected) = compare(&lines, model, expected);

    kani::assert(
        break_penalty(&lines, model.orphan, model.widow, 1) == break_cost(&lines, model, 1)
            && break_penalty(&lines, model.orphan, model.widow, 2) == break_cost(&lines, model, 2),
        "jlreq-law-assertion:region-break-penalties-match-independent-model",
    );
    kani::assert(
        succeeded,
        "jlreq-law-assertion:three-line-region-breaks-stay-within-budget",
    );
    kani::assert(
        actual == expected.map(|candidate| candidate.mask),
        "jlreq-law-assertion:three-line-region-breaks-match-brute-force",
    );
    kani::cover!(
        costs_less(costs.first, costs.second) && actual == Some(1),
        "jlreq-law-branch:first-break-costs-less"
    );
    kani::cover!(
        costs_less(costs.second, costs.first) && actual == Some(2),
        "jlreq-law-branch:second-break-costs-less"
    );
    kani::cover!(
        costs_tie(costs.first, costs.second) && actual == Some(1),
        "jlreq-law-branch:break-tie-goes-to-earlier-boundary"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn forced_region_boundaries_match_two_region_brute_force() {
    let after_first = [line(1, 0, false), line(0, 0, true), line(2, 0, false)];
    let after_second = [line(1, 0, false), line(0, 0, false), line(2, 0, true)];
    let model = Model::new([2, 2], 0, 2, 2);
    let first_expected = Costs::of(&after_first, model).best();
    let (first_succeeded, first_actual, first_expected) =
        compare(&after_first, model, first_expected);
    let second_expected = Costs::of(&after_second, model).best();
    let (second_succeeded, second_actual, second_expected) =
        compare(&after_second, model, second_expected);

    kani::assert(
        first_succeeded && second_succeeded,
        "jlreq-law-assertion:forced-region-boundaries-stay-within-budget",
    );
    kani::assert(
        first_actual == first_expected.map(|candidate| candidate.mask)
            && second_actual == second_expected.map(|candidate| candidate.mask),
        "jlreq-law-assertion:forced-region-boundaries-match-brute-force",
    );
    kani::assert(
        break_penalty(&after_first, model.orphan, model.widow, 1) == 0
            && break_penalty(&after_second, model.orphan, model.widow, 2) == 0,
        "jlreq-law-assertion:forced-region-boundaries-have-no-avoidable-penalty",
    );
    kani::cover!(
        first_actual == Some(1),
        "jlreq-law-branch:forced-boundary-after-first-line"
    );
    kani::cover!(
        second_actual == Some(2),
        "jlreq-law-branch:forced-boundary-after-second-line"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn two_line_region_runs_match_two_region_brute_force() {
    let first_extent = i32::from(kani::any::<u8>() & 3);
    let lines = [
        line(first_extent, 0, false),
        line(i32::from(kani::any::<u8>() & 3), 1, false),
    ];
    let first_offer = i32::from(kani::any::<u8>() & 3) + 1;
    let model = Model::new([first_offer, i32::from(kani::any::<u8>() & 3) + 1], 0, 1, 1);
    let expected = Costs::of(&lines, model).best();
    let (succeeded, actual, expected) = compare(&lines, model, expected);

    kani::assert(
        succeeded,
        "jlreq-law-assertion:two-line-region-runs-stay-within-budget",
    );
    kani::assert(
        actual == expected.map(|candidate| candidate.mask),
        "jlreq-law-assertion:two-line-region-runs-match-brute-force",
    );
    kani::cover!(
        actual == Some(0),
        "jlreq-law-branch:two-line-run-one-region"
    );
    kani::cover!(
        actual == Some(1),
        "jlreq-law-branch:two-line-run-two-regions"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn one_line_region_runs_match_brute_force() {
    let extent = i32::from(kani::any::<u8>() & 3);
    let offer = i32::from(kani::any::<u8>() & 3) + 1;
    let lines = [line(extent, 0, false)];
    let model = Model::new([offer, offer], 0, 1, 1);
    let expected = Costs::of(&lines, model).best();
    let (succeeded, actual, expected) = compare(&lines, model, expected);

    kani::assert(
        succeeded && actual == expected.map(|candidate| candidate.mask),
        "jlreq-law-assertion:one-line-region-runs-match-brute-force",
    );
    kani::cover!(
        extent <= offer && actual == Some(0),
        "jlreq-law-branch:one-line-run-fits"
    );
    kani::cover!(
        extent > offer && actual == Some(0),
        "jlreq-law-branch:one-line-run-keeps-overfull-line"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn empty_region_run_matches_brute_force() {
    let lines = [];
    let model = Model::new([1, 1], 0, 1, 1);
    let expected = Costs::of(&lines, model).best();
    let (succeeded, actual, expected) = compare(&lines, model, expected);

    kani::assert(
        succeeded && actual == expected.map(|candidate| candidate.mask),
        "jlreq-law-assertion:empty-region-run-matches-brute-force",
    );
    kani::cover!(actual == Some(0), "jlreq-law-branch:empty-region-run");
    kani::cover!(true, "jlreq-law-reached");
}
