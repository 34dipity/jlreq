// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{Inline, WideOffset};
use crate::paragraph::TabAlignment;

use super::ExpansionSite;

#[cfg(kani)]
mod kani_laws;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pipeline) enum TabAnchor {
    Unresolved,
    Resolved {
        alignment: TabAlignment,
        field_start: WideOffset<Inline>,
        target: WideOffset<Inline>,
        marker: Option<ObservedMarker>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pipeline) struct ObservedMarker {
    pub(in crate::pipeline) first: usize,
    pub(in crate::pipeline) position: WideOffset<Inline>,
    pub(in crate::pipeline) stop: WideOffset<Inline>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pipeline) enum ExpansionWindow {
    WholeLine,
    FromBoundary { first: usize },
}

impl ExpansionWindow {
    pub(in crate::pipeline) const fn intersect(self, additional: Self) -> Self {
        match (self, additional) {
            (Self::WholeLine, window) | (window, Self::WholeLine) => window,
            (Self::FromBoundary { first: current }, Self::FromBoundary { first: additional }) => {
                Self::FromBoundary {
                    first: if current >= additional {
                        current
                    } else {
                        additional
                    },
                }
            },
        }
    }

    pub(in crate::pipeline) fn for_last_tab(anchor: TabAnchor, next: usize) -> Self {
        match anchor {
            TabAnchor::Resolved {
                alignment: TabAlignment::Start,
                field_start,
                target,
                ..
            } if field_start == target => Self::FromBoundary { first: next },
            TabAnchor::Resolved {
                alignment: TabAlignment::Character(_),
                field_start,
                target,
                marker: Some(marker),
            } if field_start == target && marker.position == marker.stop => Self::FromBoundary {
                first: marker.first,
            },
            TabAnchor::Unresolved
            | TabAnchor::Resolved {
                alignment:
                    TabAlignment::Start
                    | TabAlignment::End
                    | TabAlignment::Center
                    | TabAlignment::Character(_),
                ..
            } => Self::WholeLine,
        }
    }

    pub(super) const fn project(self, boundary: usize, site: ExpansionSite) -> ExpansionSite {
        match self {
            Self::FromBoundary { first } if boundary < first => ExpansionSite::None,
            Self::WholeLine | Self::FromBoundary { .. } => site,
        }
    }
}
