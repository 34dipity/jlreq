-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Halving a caller unit

`half_rounded_up` in `crates/jlreq-core/src/pipeline/ruby.rs` halves a length with `(value / 2).saturating_add(value % 2)`.
Rust's `/` and `%` on a signed integer truncate toward zero, which Lean spells `Int.tdiv` and `Int.tmod`; Lean's own `/` and `%` on `Int` are Euclidean and would be another function.
`halfRoundedUp` is that expression over the unbounded integers, with an ordinary addition in place of the saturating one.

Two theorems say what the function is.
`halfRoundedUp_ceil` states that on a length that is not negative it is the ceiling of half, which is what its name promises.
`halfRoundedUp_i32` states that on every `i32` the result stays within `2^30` of zero, so the saturating addition in Rust never saturates, and the model computes what the Rust function computes on every input it can be given.
The vectors in `vectors/half_rounded_up.tsv` are this model evaluated over fixed inputs, and a test beside the Rust function reads them.
-/

namespace Jlreq.Contract

/-- Half of `v`, with an odd unit rounded away from zero: `v / 2 + v % 2` under Rust's truncating division. -/
def halfRoundedUp (v : Int) : Int :=
  v.tdiv 2 + v.tmod 2

/-- On a length that is not negative, `halfRoundedUp` is the ceiling of half: twice it is the length itself or one more. -/
theorem halfRoundedUp_ceil (v : Int) (h : 0 ≤ v) :
    v ≤ 2 * halfRoundedUp v ∧ 2 * halfRoundedUp v ≤ v + 1 := by
  unfold halfRoundedUp
  rw [Int.tdiv_eq_ediv_of_nonneg h, Int.tmod_eq_emod_of_nonneg h]
  omega

/-- On every `i32`, `halfRoundedUp` stays within `2^30` of zero, so the saturating addition the Rust function makes never saturates. -/
theorem halfRoundedUp_i32 (v : Int) (lo : -2147483648 ≤ v) (hi : v ≤ 2147483647) :
    -1073741824 ≤ halfRoundedUp v ∧ halfRoundedUp v ≤ 1073741824 := by
  unfold halfRoundedUp
  rw [Int.tdiv_eq_ediv, Int.tmod_eq_emod]
  have two : Int.sign 2 = 1 := rfl
  have abs : Int.natAbs 2 = 2 := rfl
  rw [two, abs]
  split <;> omega

/-- `halfRoundedUp_ceil` applied to a length its hypothesis holds of, so the theorem is not vacuous. -/
private theorem halfRoundedUp_ceil_witness :
    0 ≤ 2 * halfRoundedUp 0 ∧ 2 * halfRoundedUp 0 ≤ 0 + 1 :=
  halfRoundedUp_ceil 0 (Int.le_refl 0)

/-- `halfRoundedUp_i32` applied to an integer its hypotheses hold of together, so the theorem is not vacuous. -/
private theorem halfRoundedUp_i32_witness :
    -1073741824 ≤ halfRoundedUp 0 ∧ halfRoundedUp 0 ≤ 1073741824 :=
  halfRoundedUp_i32 0 (by omega) (by omega)

end Jlreq.Contract
