// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{Inline, WideExtent};

const PARITY_INCREMENT: i64 = 1;

#[cfg(kani)]
mod kani_laws;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pipeline) struct CenterGrowth {
    parity: WideExtent<Inline>,
    gap: WideExtent<Inline>,
}

impl CenterGrowth {
    pub(in crate::pipeline) fn new(
        anchor_extent: WideExtent<Inline>,
        gap: WideExtent<Inline>,
    ) -> Option<Self> {
        if anchor_extent < WideExtent::zero() || gap < WideExtent::zero() {
            None
        } else {
            let half = anchor_extent.half_trunc();
            Some(Self {
                parity: anchor_extent.clamped_sub(half.clamped_add(half)),
                gap,
            })
        }
    }

    pub(in crate::pipeline) fn spacing_for(self, need: i64) -> i64 {
        if need <= 0 {
            return need;
        }
        let preceding = WideExtent::<Inline>::from_wide(need)
            .clamped_sub(WideExtent::from_wide(PARITY_INCREMENT));
        let parity = self
            .parity
            .clamped_add(WideExtent::from_wide(PARITY_INCREMENT));
        let center = preceding.clamped_add(preceding).clamped_add(parity);
        let floor = WideExtent::from_wide(need).clamped_add(self.gap);
        center.min(floor).units()
    }

    pub(in crate::pipeline) const fn floor_spacing_for(self, need: i64) -> i64 {
        WideExtent::from_wide(need).clamped_add(self.gap).units()
    }
}
