-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# The audit's canary

Three theorems the audit must reject: two for the axioms their proofs rest on, and one for what it states.
`just lean-selftest` builds this library and requires `jlreq-audit Canary` to exit 1 and to name each, for its own reason.
-/

namespace Canary

/-- A theorem left unfinished: its proof rests on `sorryAx`. -/
theorem unfinished : 1 + 1 = 2 := by
  sorry

/-- A theorem the compiler decides: its proof rests on an axiom `native_decide` generates, which no warning announces. -/
theorem compiled : 2 + 2 = 4 := by
  native_decide

/-- A theorem whose conclusion holds a hypothesis no number satisfies: its proof rests on no axiom the audit refuses, and its second half is vacuous, which a witness applying it to a number does not show. -/
theorem hypothetical (n : Nat) : n = n ∧ (n < 0 → n = 1) :=
  ⟨rfl, fun below => absurd below (Nat.not_lt_zero n)⟩

end Canary
