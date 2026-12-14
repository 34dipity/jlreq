-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Distribute

/-!
# Proportional expansion in JLReq §3.8.4

The Japanese and Latin boundary at stage two can grow to one third of an em.
The caller selects the size associated with the spacing in Table 1.
-/

namespace Jlreq.Expansion

/-- Resolve 240 units of a 720-unit em using the quotient and the nonzero remainder. -/
def third (size : Nat) : Nat :=
  size * 240 / 720 + if size * 240 % 720 = 0 then 0 else 1

/-- Every admitted size fits the native product and result widths.
The result is the least whole unit at or above one third of the size. -/
theorem third_ceiling (size : Nat) (admitted : size ≤ 2147483647) :
    size * 240 ≤ 18446744073709551615 ∧ third size ≤ 715827883 ∧
      size ≤ third size * 3 ∧ third size * 3 < size + 3 := by
  unfold third
  split <;> omega

/-- Adding two to the size before division would overflow at the native maximum. -/
private theorem third_ceiling_witness :
    2147483647 * 240 ≤ 18446744073709551615 ∧ third 2147483647 ≤ 715827883 ∧
      2147483647 ≤ third 2147483647 * 3 ∧ third 2147483647 * 3 < 2147483647 + 3 :=
  third_ceiling 2147483647 (by decide)

end Jlreq.Expansion
