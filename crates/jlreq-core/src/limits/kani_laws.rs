// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
fn transition_charges_match_exact_sums_and_preserve_progress() {
    let observed = kani::any::<usize>();
    let amount = kani::any::<usize>();
    let limit = kani::any::<usize>();
    let widened = (
        u128::try_from(observed),
        u128::try_from(amount),
        u128::try_from(limit),
        u128::try_from(usize::MAX),
    );
    kani::assert(
        widened.0.is_ok() && widened.1.is_ok() && widened.2.is_ok() && widened.3.is_ok(),
        "jlreq-law-assertion:native-transition-counts-fit-the-wide-oracle",
    );
    let (Ok(before), Ok(charge), Ok(bound), Ok(maximum)) = widened else {
        return;
    };
    let exact = before + charge;
    let result = super::CompositionLimits::DEFAULT
        .with_max_search_transitions(limit)
        .charge_search_transitions(observed, amount);
    kani::assert(
        result.is_ok() == (exact <= bound),
        "jlreq-law-assertion:transition-admission-is-the-inclusive-exact-limit",
    );
    match result {
        Ok(next) => {
            kani::assert(
                u128::try_from(next) == Ok(exact),
                "jlreq-law-assertion:successful-transition-charge-is-exact",
            );
            kani::assert(
                amount == 0 || next > observed,
                "jlreq-law-assertion:positive-transition-charge-strictly-progresses",
            );
        },
        Err(error) => kani::assert(
            error
                .resource_limit()
                .is_some_and(|(resource, stated, required)| {
                    resource == super::CompositionResource::SearchTransitions
                        && stated == limit
                        && u128::try_from(required) == Ok(exact.min(maximum))
                }),
            "jlreq-law-assertion:transition-refusal-preserves-resource-and-bounded-observation",
        ),
    }
    kani::cover!(
        amount == 0 && observed == limit && result.is_ok(),
        "jlreq-law-branch:zero-charge-at-inclusive-limit"
    );
    kani::cover!(
        observed < limit && amount > 0 && exact == bound && result.is_ok(),
        "jlreq-law-branch:positive-charge-reaches-exact-limit"
    );
    kani::cover!(
        observed == usize::MAX && amount == 0 && limit == usize::MAX && result.is_ok(),
        "jlreq-law-branch:maximum-native-limit-is-admitted"
    );
    kani::cover!(
        exact > maximum && limit == usize::MAX && result.is_err(),
        "jlreq-law-branch:overflow-refused-even-with-maximum-limit"
    );
    kani::cover!(
        exact > bound && exact <= maximum && result.is_err(),
        "jlreq-law-branch:representable-over-limit-charge-is-refused"
    );
    kani::cover!(
        amount == 0 && observed > limit && result.is_err(),
        "jlreq-law-branch:zero-charge-refuses-an-already-excessive-state"
    );
    kani::cover!(true, "jlreq-law-reached");
}
