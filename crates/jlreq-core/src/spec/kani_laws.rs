// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::model::Frame;

use super::{CLASS_COUNT, ClassSet, FULL_EM_TRIM_CLASSES, class_bit, full_em_trim_weights, keep};

#[kani::proof]
fn class_sets_obey_set_and_narrowing_laws() {
    let set = ClassSet::from_bits(kani::any());
    let filter = ClassSet::from_bits(kani::any());
    let first_class = kani::any::<u8>();
    let second_class = kani::any::<u8>();
    kani::assume(1 <= first_class && first_class <= CLASS_COUNT);
    kani::assume(1 <= second_class && second_class <= CLASS_COUNT);

    kani::assert(
        set.insert(first_class).insert(first_class) == set.insert(first_class),
        "jlreq-law-assertion:class-insertion-is-idempotent",
    );
    kani::assert(
        set.insert(first_class).insert(second_class)
            == set.insert(second_class).insert(first_class),
        "jlreq-law-assertion:class-insertion-is-commutative",
    );

    let intersection = set.intersect(filter);
    let narrowed = keep(set, intersection);
    kani::assert(
        !intersection.is_empty() || narrowed == set,
        "jlreq-law-assertion:empty-narrowing-keeps-the-original-set",
    );
    kani::assert(
        intersection.is_empty() || narrowed == intersection,
        "jlreq-law-assertion:nonempty-narrowing-keeps-the-intersection",
    );
    kani::assert(
        set.is_empty() || !narrowed.is_empty(),
        "jlreq-law-assertion:narrowing-a-nonempty-class-set-stays-nonempty",
    );

    let first = set.first();
    let last = set.last();
    kani::assert(
        first.is_none_or(|class| 1 <= class && class <= CLASS_COUNT && set.contains(class)),
        "jlreq-law-assertion:first-class-is-a-valid-member",
    );
    kani::assert(
        last.is_none_or(|class| 1 <= class && class <= CLASS_COUNT && set.contains(class)),
        "jlreq-law-assertion:last-class-is-a-valid-member",
    );
    kani::assert(
        set.is_empty() == first.is_none() && set.is_empty() == last.is_none(),
        "jlreq-law-assertion:class-extrema-exist-exactly-for-nonempty-sets",
    );

    let arbitrary_class = kani::any::<u8>();
    kani::assert(
        (1 <= arbitrary_class && arbitrary_class <= CLASS_COUNT) || class_bit(arbitrary_class) == 0,
        "jlreq-law-assertion:invalid-classes-have-no-bit",
    );

    kani::cover!(set.is_empty(), "jlreq-law-branch:empty-class-set");
    kani::cover!(!set.is_empty(), "jlreq-law-branch:nonempty-class-set");
    kani::cover!(
        intersection.is_empty() && !set.is_empty(),
        "jlreq-law-branch:narrowing-would-empty-the-set"
    );
    kani::cover!(
        !intersection.is_empty() && intersection != set,
        "jlreq-law-branch:narrowing-keeps-a-proper-subset"
    );
    kani::cover!(
        first_class != second_class,
        "jlreq-law-branch:two-distinct-classes"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn literal_nul_never_matches_a_single_scalar_key() {
    let first: char = kani::any();
    let second: Option<char> = kani::any();
    let key = super::occurrence_key(first, second);
    let expected = match second {
        None => Some([u32::from(first), 0]),
        Some('\0') => None,
        Some(other) => Some([u32::from(first), u32::from(other)]),
    };
    kani::assert(
        key == expected,
        "jlreq-law-assertion:exact-key-or-literal-nul",
    );
    let frame = match kani::any::<u8>() {
        0 => Frame::FullEm,
        1 => Frame::HalfEm,
        _ => Frame::Proportional,
    };
    let by_frame: bool = kani::any();
    let policy = if by_frame {
        super::UnlistedCodePoint::ByFrame
    } else {
        super::UnlistedCodePoint::Ideographic
    };
    let class = super::unlisted_class(frame, policy);
    kani::assert(
        class
            == if by_frame && frame == Frame::Proportional {
                27
            } else {
                19
            },
        "jlreq-law-assertion:exact-unlisted-class",
    );
    kani::cover!(second.is_none(), "jlreq-law-branch:absent-second-scalar");
    kani::cover!(
        second.is_some_and(|c| c != '\0'),
        "jlreq-law-branch:two-ordinary-scalars"
    );
    kani::cover!(
        key.is_none() && class == 27,
        "jlreq-law-branch:literal-nul-by-frame"
    );
    kani::cover!(
        key.is_none() && class == 19,
        "jlreq-law-branch:literal-nul-ideograph"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn full_em_trim_weights_have_a_closed_domain() {
    let class = kani::any::<u8>();
    let frame_choice = kani::any::<u8>();
    kani::assume(frame_choice <= 2);
    let frame = match frame_choice {
        0 => Frame::FullEm,
        1 => Frame::HalfEm,
        _ => Frame::Proportional,
    };
    let weights = full_em_trim_weights(class, frame);
    let expected = match (frame, class) {
        (Frame::FullEm, 1) => Some((1, 0)),
        (Frame::FullEm, 2 | 6 | 7) => Some((0, 1)),
        (Frame::FullEm, 5) => Some((1, 1)),
        _ => None,
    };

    kani::assert(
        weights == expected,
        "jlreq-law-assertion:full-em-trim-weights-match-the-closed-table",
    );
    kani::assert(
        weights.is_some() == (frame == Frame::FullEm && FULL_EM_TRIM_CLASSES.contains(class)),
        "jlreq-law-assertion:full-em-trim-exists-only-for-five-classes",
    );
    kani::cover!(class == 1, "jlreq-law-branch:opening-bracket-trim");
    kani::cover!(class == 2, "jlreq-law-branch:closing-bracket-trim");
    kani::cover!(class == 5, "jlreq-law-branch:middle-dot-trim");
    kani::cover!(class == 6, "jlreq-law-branch:full-stop-trim");
    kani::cover!(class == 7, "jlreq-law-branch:comma-trim");
    kani::cover!(
        frame == Frame::FullEm && !FULL_EM_TRIM_CLASSES.contains(class),
        "jlreq-law-branch:full-em-class-without-trim"
    );
    kani::cover!(frame == Frame::HalfEm, "jlreq-law-branch:half-em-frame");
    kani::cover!(
        frame == Frame::Proportional,
        "jlreq-law-branch:proportional-frame"
    );
    kani::cover!(true, "jlreq-law-reached");
}
