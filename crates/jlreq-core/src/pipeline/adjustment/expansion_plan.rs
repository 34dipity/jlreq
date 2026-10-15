// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::center_growth::CenterGrowth;
use super::{ExpansionSite, ExpansionWindow};
use crate::axis::{Inline, WideExtent, WideOffset};

const STRICT_STOP_MARGIN: i64 = 1;
const FIRST_RESIDUAL_STAGE: u8 = 2;
const LAST_RESIDUAL_STAGE: u8 = 3;

#[cfg(kani)]
mod kani_laws;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExpansionResponse {
    Linear,
    Center {
        growth: CenterGrowth,
        prefix: Option<PrefixExpansion>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pipeline) struct PrefixExpansion {
    first: usize,
    end: usize,
    limit: WideExtent<Inline>,
}

impl PrefixExpansion {
    pub(in crate::pipeline) fn new(
        first: usize,
        end: usize,
        cursor: WideOffset<Inline>,
        stop: WideOffset<Inline>,
    ) -> Option<Self> {
        (first < end && cursor < stop).then(|| Self {
            first,
            end,
            limit: cursor
                .extent_to(stop)
                .clamped_sub(WideExtent::from_wide(STRICT_STOP_MARGIN)),
        })
    }

    const fn intersect(self, window: ExpansionWindow) -> Option<Self> {
        let first = match window {
            ExpansionWindow::WholeLine => self.first,
            ExpansionWindow::FromBoundary { first } => {
                if first > self.first {
                    first
                } else {
                    self.first
                }
            },
        };
        if first < self.end {
            Some(Self { first, ..self })
        } else {
            None
        }
    }

    pub(in crate::pipeline) const fn project(
        self,
        boundary: usize,
        site: ExpansionSite,
    ) -> ExpansionSite {
        if boundary >= self.first && boundary < self.end {
            site
        } else {
            ExpansionSite::None
        }
    }

    const fn capacity(self) -> i64 {
        self.limit.units()
    }
}

const fn restrict_prefix(
    prefix: Option<PrefixExpansion>,
    window: ExpansionWindow,
) -> Option<PrefixExpansion> {
    match prefix {
        Some(prefix) => prefix.intersect(window),
        None => None,
    }
}

pub(in crate::pipeline) struct ExpansionAllocation {
    pub(in crate::pipeline) suffix: i64,
    pub(in crate::pipeline) prefix: Option<(PrefixExpansion, i64)>,
}

fn site_capacity(site: ExpansionSite) -> i64 {
    match site {
        ExpansionSite::None => 0,
        ExpansionSite::Site {
            bounded, residual, ..
        } => {
            if residual
                || bounded.is_some_and(|(_, stage)| {
                    (FIRST_RESIDUAL_STAGE..=LAST_RESIDUAL_STAGE).contains(&stage)
                })
            {
                i64::from(i32::MAX)
            } else {
                bounded
                    .filter(|(_, stage)| *stage == 1)
                    .map_or(0_i64, |(cap, _)| i64::from(cap.max(0_i32)))
            }
        },
    }
}

fn site_capacity_sum(
    sites: &[ExpansionSite],
    project: impl Fn(usize, ExpansionSite) -> ExpansionSite,
) -> i64 {
    sites
        .iter()
        .enumerate()
        .fold(WideExtent::<Inline>::zero(), |sum, (boundary, site)| {
            sum.clamped_add(WideExtent::from_wide(site_capacity(project(
                boundary, *site,
            ))))
        })
        .units()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pipeline) struct ExpansionPlan {
    window: ExpansionWindow,
    hard_window: ExpansionWindow,
    response: ExpansionResponse,
}

impl ExpansionPlan {
    pub(in crate::pipeline) const fn linear(window: ExpansionWindow) -> Self {
        Self {
            window,
            hard_window: window,
            response: ExpansionResponse::Linear,
        }
    }

    pub(in crate::pipeline) const fn centered(next: usize, growth: CenterGrowth) -> Self {
        Self::centered_with_prefix(next, growth, None)
    }

    pub(in crate::pipeline) const fn centered_with_prefix(
        next: usize,
        growth: CenterGrowth,
        prefix: Option<PrefixExpansion>,
    ) -> Self {
        Self {
            window: ExpansionWindow::FromBoundary { first: next },
            hard_window: ExpansionWindow::WholeLine,
            response: ExpansionResponse::Center {
                growth,
                prefix: match prefix {
                    Some(prefix) if prefix.end <= next => Some(prefix),
                    Some(_) | None => None,
                },
            },
        }
    }

    pub(in crate::pipeline) const fn intersect(self, additional: Self) -> Self {
        Self {
            window: self.window.intersect(additional.window),
            hard_window: self.hard_window.intersect(additional.hard_window),
            response: match additional.response {
                ExpansionResponse::Linear => match self.response {
                    ExpansionResponse::Linear => ExpansionResponse::Linear,
                    ExpansionResponse::Center { growth, prefix } => ExpansionResponse::Center {
                        growth,
                        prefix: restrict_prefix(prefix, additional.hard_window),
                    },
                },
                ExpansionResponse::Center { growth, prefix } => ExpansionResponse::Center {
                    growth,
                    prefix: restrict_prefix(prefix, self.hard_window),
                },
            },
        }
    }

    pub(in crate::pipeline) const fn project(
        self,
        boundary: usize,
        site: ExpansionSite,
    ) -> ExpansionSite {
        self.window.project(boundary, site)
    }

    pub(in crate::pipeline) fn spacing_for(self, need: i64) -> i64 {
        match self.response {
            ExpansionResponse::Linear => need,
            ExpansionResponse::Center { growth, .. } => growth.spacing_for(need),
        }
    }

    pub(in crate::pipeline) const fn fixed_field_first(self) -> Option<usize> {
        match (self.window, self.response) {
            (ExpansionWindow::FromBoundary { first }, ExpansionResponse::Linear) => Some(first),
            (ExpansionWindow::WholeLine, _) | (_, ExpansionResponse::Center { .. }) => None,
        }
    }

    pub(in crate::pipeline) fn allocation_for(
        self,
        need: i64,
        sites: &[ExpansionSite],
    ) -> ExpansionAllocation {
        let spacing = self.spacing_for(need);
        let ExpansionResponse::Center {
            growth,
            prefix: Some(prefix),
        } = self.response
        else {
            return ExpansionAllocation {
                suffix: spacing,
                prefix: None,
            };
        };
        let suffix_capacity =
            site_capacity_sum(sites, |boundary, site| self.project(boundary, site));
        if need <= 0 || suffix_capacity >= spacing {
            return ExpansionAllocation {
                suffix: spacing,
                prefix: None,
            };
        }
        let prefix_capacity =
            site_capacity_sum(sites, |boundary, site| prefix.project(boundary, site))
                .min(prefix.capacity());
        let total = growth.floor_spacing_for(need);
        ExpansionAllocation {
            suffix: suffix_capacity,
            prefix: Some((
                prefix,
                WideExtent::<Inline>::from_wide(total)
                    .clamped_sub(WideExtent::from_wide(suffix_capacity))
                    .min(WideExtent::from_wide(prefix_capacity))
                    .units(),
            )),
        }
    }
}
