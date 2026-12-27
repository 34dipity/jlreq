// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[cfg(kani)]
mod kani_laws;

pub(crate) fn charged_search_transitions(
    observed: usize,
    amount: usize,
    limit: usize,
) -> Result<usize, ComposeError> {
    let next = observed.checked_add(amount).ok_or_else(|| {
        ComposeError::new(CompositionResource::SearchTransitions, limit, usize::MAX)
    })?;
    if next > limit {
        return Err(ComposeError::new(
            CompositionResource::SearchTransitions,
            limit,
            next,
        ));
    }
    Ok(next)
}

/// A finite resource consumed while composing a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompositionResource {
    /// Shaped clusters in the paragraph.
    Clusters,
    /// Caller-visible break candidates, including the implicit paragraph end.
    BreakCandidates,
    /// Inline constructs in the paragraph.
    Constructs,
    /// Tab stops available to each line.
    TabStops,
    /// Dynamic-programming transitions and special-element inspections.
    SearchTransitions,
}

impl CompositionResource {
    const fn error_code(self) -> &'static str {
        match self {
            Self::Clusters => "compose.cluster-limit",
            Self::BreakCandidates => "compose.break-candidate-limit",
            Self::Constructs => "compose.construct-limit",
            Self::TabStops => "compose.tab-stop-limit",
            Self::SearchTransitions => "compose.transition-limit",
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Clusters => "cluster limit exceeded",
            Self::BreakCandidates => "break-candidate limit exceeded",
            Self::Constructs => "construct limit exceeded",
            Self::TabStops => "tab-stop limit exceeded",
            Self::SearchTransitions => "composition search transition limit exceeded",
        }
    }
}

/// Deterministic resource limits for one composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompositionLimits {
    clusters: usize,
    break_candidates: usize,
    constructs: usize,
    tab_stops: usize,
    search_transitions: usize,
}

impl CompositionLimits {
    /// The default maximum number of shaped clusters.
    pub const DEFAULT_MAX_CLUSTERS: usize = 65_536;
    /// The default maximum number of break candidates.
    pub const DEFAULT_MAX_BREAK_CANDIDATES: usize = 65_536;
    /// The default maximum number of inline constructs.
    pub const DEFAULT_MAX_CONSTRUCTS: usize = 4_096;
    /// The default maximum number of tab stops.
    pub const DEFAULT_MAX_TAB_STOPS: usize = 4_096;
    /// The default maximum number of search transitions and special inspections.
    pub const DEFAULT_MAX_SEARCH_TRANSITIONS: usize = 8_000_000;

    /// The release defaults as a value usable in constants.
    pub const DEFAULT: Self = Self {
        clusters: Self::DEFAULT_MAX_CLUSTERS,
        break_candidates: Self::DEFAULT_MAX_BREAK_CANDIDATES,
        constructs: Self::DEFAULT_MAX_CONSTRUCTS,
        tab_stops: Self::DEFAULT_MAX_TAB_STOPS,
        search_transitions: Self::DEFAULT_MAX_SEARCH_TRANSITIONS,
    };

    /// The shaped-cluster limit.
    #[must_use]
    pub const fn max_clusters(self) -> usize {
        self.clusters
    }

    /// The break-candidate limit.
    #[must_use]
    pub const fn max_break_candidates(self) -> usize {
        self.break_candidates
    }

    /// The inline-construct limit.
    #[must_use]
    pub const fn max_constructs(self) -> usize {
        self.constructs
    }

    /// The tab-stop limit.
    #[must_use]
    pub const fn max_tab_stops(self) -> usize {
        self.tab_stops
    }

    /// The composition-search work limit.
    #[must_use]
    pub const fn max_search_transitions(self) -> usize {
        self.search_transitions
    }

    /// Add actual search work to a shared budget with this limit.
    ///
    /// # Errors
    ///
    /// [`ComposeError::ResourceLimit`] when the exact sum exceeds the inclusive limit or overflows.
    /// The refusal reports the sum clamped to [`usize::MAX`] on overflow.
    pub fn charge_search_transitions(
        self,
        observed: usize,
        amount: usize,
    ) -> Result<usize, ComposeError> {
        charged_search_transitions(observed, amount, self.search_transitions)
    }

    /// Return limits with a different shaped-cluster maximum.
    #[must_use]
    pub const fn with_max_clusters(mut self, maximum: usize) -> Self {
        self.clusters = maximum;
        self
    }

    /// Return limits with a different break-candidate maximum.
    #[must_use]
    pub const fn with_max_break_candidates(mut self, maximum: usize) -> Self {
        self.break_candidates = maximum;
        self
    }

    /// Return limits with a different inline-construct maximum.
    #[must_use]
    pub const fn with_max_constructs(mut self, maximum: usize) -> Self {
        self.constructs = maximum;
        self
    }

    /// Return limits with a different tab-stop maximum.
    #[must_use]
    pub const fn with_max_tab_stops(mut self, maximum: usize) -> Self {
        self.tab_stops = maximum;
        self
    }

    /// Return limits with a different composition-search work maximum.
    #[must_use]
    pub const fn with_max_search_transitions(mut self, maximum: usize) -> Self {
        self.search_transitions = maximum;
        self
    }
}

impl Default for CompositionLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A failed composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ComposeError {
    /// A declared resource limit was exceeded.
    #[non_exhaustive]
    ResourceLimit {
        /// The exhausted resource.
        resource: CompositionResource,
        /// The configured inclusive limit.
        limit: usize,
        /// The required or observed amount, clamped to `usize::MAX` on counter overflow.
        observed: usize,
    },
    /// An internal invariant failed.
    Invariant(InvariantId),
}

/// A stable composition invariant identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[repr(usize)]
pub enum InvariantId {
    /// The search graph has no origin node.
    SearchOriginMissing,
    /// A shaped cluster does not name a nonempty UTF-8 source range.
    ClusterSourceInvalid,
    /// A required inline reservation exceeds the supported wide coordinate range.
    InlineReservationOverflow,
}

impl InvariantId {
    /// Return the stable identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SearchOriginMissing => "search.origin-missing",
            Self::ClusterSourceInvalid => "text.cluster-source-invalid",
            Self::InlineReservationOverflow => "geometry.inline-reservation-overflow",
        }
    }
}

impl ComposeError {
    pub(crate) const fn new(resource: CompositionResource, limit: usize, observed: usize) -> Self {
        Self::ResourceLimit {
            resource,
            limit,
            observed,
        }
    }

    pub(crate) const fn invariant(id: InvariantId) -> Self {
        Self::Invariant(id)
    }

    /// A stable, language-independent error code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ResourceLimit { resource, .. } => resource.error_code(),
            Self::Invariant(_) => "compose.invariant",
        }
    }

    /// Explain the failure without the limit counts or invariant identifier.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::ResourceLimit { resource, .. } => resource.description(),
            Self::Invariant(_) => "composition invariant failed",
        }
    }

    /// Return the resource limit failure, if any.
    #[must_use]
    pub const fn resource_limit(self) -> Option<(CompositionResource, usize, usize)> {
        match self {
            Self::ResourceLimit {
                resource,
                limit,
                observed,
            } => Some((resource, limit, observed)),
            Self::Invariant(_) => None,
        }
    }
}

/// Say which limit stopped composition **and by how much**.
///
/// The two numbers are the whole of the actionable content: a caller reading "too many break candidates" cannot tell whether to raise the limit by ten or by ten thousand.
/// [`LayoutError::ResourceLimit`](https://docs.rs/jlreq) already states both, and the two error types are read side by side.
impl core::fmt::Display for ComposeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = self.message();
        match self {
            Self::ResourceLimit {
                limit, observed, ..
            } => write!(formatter, "{message}: limit {limit}, observed {observed}"),
            Self::Invariant(id) => write!(formatter, "{message}: {}", id.as_str()),
        }
    }
}

impl core::error::Error for ComposeError {}

#[cfg(test)]
mod tests {
    use super::{
        ComposeError, CompositionLimits, CompositionResource, InvariantId,
        charged_search_transitions,
    };
    use alloc::format;

    #[test]
    fn transition_charges_preserve_exact_limits_and_reject_overflow() {
        for (observed, amount, limit, expected) in [
            (0, 0, 0, Ok(0)),
            (0, 1, 1, Ok(1)),
            (1, 0, 1, Ok(1)),
            (usize::MAX, 0, usize::MAX, Ok(usize::MAX)),
            (1, 1, 1, Err((1, 2))),
            (1, 0, 0, Err((0, 1))),
            (usize::MAX, 1, usize::MAX, Err((usize::MAX, usize::MAX))),
            (
                usize::MAX,
                usize::MAX,
                usize::MAX,
                Err((usize::MAX, usize::MAX)),
            ),
        ] {
            let expected = expected.map_err(|(refused_limit, refused_observed)| {
                ComposeError::new(
                    CompositionResource::SearchTransitions,
                    refused_limit,
                    refused_observed,
                )
            });
            assert_eq!(
                charged_search_transitions(observed, amount, limit),
                expected
            );
            assert_eq!(
                CompositionLimits::DEFAULT
                    .with_max_search_transitions(limit)
                    .charge_search_transitions(observed, amount),
                expected,
            );
        }
    }

    #[test]
    fn every_resource_has_a_stable_code_description_and_display() {
        let cases = [
            (
                CompositionResource::Clusters,
                "compose.cluster-limit",
                "cluster limit exceeded",
            ),
            (
                CompositionResource::BreakCandidates,
                "compose.break-candidate-limit",
                "break-candidate limit exceeded",
            ),
            (
                CompositionResource::Constructs,
                "compose.construct-limit",
                "construct limit exceeded",
            ),
            (
                CompositionResource::TabStops,
                "compose.tab-stop-limit",
                "tab-stop limit exceeded",
            ),
            (
                CompositionResource::SearchTransitions,
                "compose.transition-limit",
                "composition search transition limit exceeded",
            ),
        ];
        for (resource, code, message) in cases {
            let error = ComposeError::new(resource, 13, 17);
            assert_eq!(error.code(), code);
            assert_eq!(error.message(), message);
            assert_eq!(resource.description(), message);
            assert_eq!(
                format!("{error}"),
                format!("{message}: limit 13, observed 17")
            );
            assert_eq!(error.resource_limit(), Some((resource, 13, 17)));
        }
    }

    #[test]
    fn invariant_has_no_resource_fields() {
        for (id, identifier) in [
            (InvariantId::SearchOriginMissing, "search.origin-missing"),
            (
                InvariantId::ClusterSourceInvalid,
                "text.cluster-source-invalid",
            ),
            (
                InvariantId::InlineReservationOverflow,
                "geometry.inline-reservation-overflow",
            ),
        ] {
            let error = ComposeError::invariant(id);
            let copied = error;
            assert_eq!(copied, error);
            assert_eq!(id.as_str(), identifier);
            assert_eq!(error.code(), "compose.invariant");
            assert_eq!(error.message(), "composition invariant failed");
            assert_eq!(error.resource_limit(), None);
            assert_eq!(
                format!("{error}"),
                format!("composition invariant failed: {identifier}")
            );
        }
        assert_eq!(size_of::<InvariantId>(), size_of::<usize>());
    }
}
