-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# The integer contract

`docs/design/conformance.md` states the arithmetic every engine computes with, Rust's among them, in four clauses:
a scalar that crosses the protocol boundary is an `i32`;
an intermediate sum, product or cost stays in an `i64` and is combined with checked or saturating arithmetic, never with an operator that wraps silently;
`/` and `%` truncate toward zero, so `-7 / 2` is `-3` and `-7 % 2` is `-1`;
and a subtraction of byte offsets stops at zero, as `usize::saturating_sub` does.
This module is that contract over the unbounded integers, with the width of a machine integer a parameter `w`, so what it says of `w` bits it says of `i32` at `w = 32` and of `i64` at `w = 64` at once.

The definitions are written from the contract's text and from how Rust computes the operations the text names, not from any engine.
`divTrunc` and `remTrunc` are division truncated toward zero, written as the text reads: the quotient of the magnitudes rounded down, signed by the signs of the operands, and the remainder of the magnitudes, signed by the dividend.
Rust's `/` and `%` panic at a zero divisor and at the least value of `w` bits divided by `-1`, so on `w`-bit operands the two cover every other input, and what they answer at those two is not the contract's.
`clampSigned` is saturation: a value past a bound of the `w`-bit range becomes that bound.
`wrapSigned` is what a machine of `w` bits holds after an operation, the exact result brought into the range by a multiple of `2^w`: the wraparound the contract forbids an engine to let happen silently.
`checkedAdd`, `checkedSub` and `checkedMul` are the checked operations as Rust computes them from the machine's overflowing ones, a wrapped result and a flag saying it overflowed, and `checkedDiv` and `checkedRem` test for the two inputs Rust's division panics at, as Rust's own do.
`satAdd` and `satSub` are the saturating operations as a machine computes them, from its wrapped result and the signs of the operands.
`satMul`, `satNeg` and `satAbs` are written as Rust writes them, from `checkedMul`, from `satSub` and from `satNeg`, so what ties them to the machine is those three.
`sumSat` is a sum accumulated with `satAdd`, and `usub` is the subtraction of byte offsets.

The theorems about them are the entries of `THEOREMS.toml` whose module is this one, each statement frozen there before its proof is written.
They state that the operations are what the contract says:
that the machine's wraparound lands in the range, a multiple of `2^w` away from the exact result, and keeps the exact result exactly when it is in range;
that a checked operation is the exact result when that is in range and the divisor is not zero, and nothing otherwise, except that `%` is nothing wherever `/` is, even at the least value and `-1`, where the remainder `0` is in range;
that saturating is clamping the exact result into the range, and that clamping into `w` bits and then into fewer is clamping into the fewer, so one saturating operation on `i64` narrowed to `i32` is its exact result clamped into `i32`;
that truncating division is the one pair of quotient and remainder whose remainder is smaller than the divisor and signed like the dividend;
and that a byte offset minus a byte offset is the difference or zero.
They quantify over every width and every integer, which is what a bounded proof about `i32` and `i64` cannot do.
A statement takes only the hypotheses its conclusion needs: without any one of them it is false at some small width and input.
So `satAdd_eq_clamp` holds at `w = 0` where `satSub_eq_clamp` does not, `divTrunc_mem` and `remTrunc_mem` bound the dividend alone, and `divTrunc_unique` asks no `b ≠ 0` of the divisor, which its bound on the remainder implies.
Each entry names a witness, a private theorem below whose proof is the theorem applied to one input its hypotheses hold of together, so the kernel has checked that the theorem is not vacuous.

The proofs read `2^(w-1)` as one quantity, at least one, and `2^w` at a positive width as twice it, so what each statement asks of the bounds is linear and `omega` decides it.
The wraparound is taken apart the same way: an exact result within `2^w` of the range wraps to itself, to itself less `2^w`, or to itself plus `2^w`, which is every case a sum or difference of two `w`-bit operands can reach.
Width zero, whose range is `-1` and `0` and whose wraparound is always `-1`, is its own case where a statement covers it.

Two Rust functions narrow an `i64` to an `i32` as `clampSigned 32` does: `clamp_i32` in `crates/jlreq-core/src/pipeline/placement.rs`, and `clamp` in `crates/jlreq-core/src/verify.rs`, which is the same narrowing written again in another layer.
The entries about `clampSigned` are divided between the two, and each names the vectors of its function, `clamp_i32.tsv` or `clamp.tsv`, which the oracle writes from `clampSigned 32` over the same `i64` inputs, so `xtask lean` requires a vector test beside each; one narrowing that replaced both would be the function every one of those entries names.
The other operations are Rust's own, its `/` and `%` and the checked and saturating methods of its integers, and no function of the crates wraps one, so their entries name no Rust function and no vectors: what ties each of those definitions to Rust is the behavior Rust documents, which it is written from.
-/

namespace Jlreq.Contract

/-- The least signed integer of `w` bits in two's complement, `-2^(w-1)`: `i32::MIN` at `w = 32` and `i64::MIN` at `w = 64`. -/
def signedMin (w : Nat) : Int :=
  -(2 ^ (w - 1))

/-- The greatest signed integer of `w` bits in two's complement, `2^(w-1) - 1`: `i32::MAX` at `w = 32` and `i64::MAX` at `w = 64`. -/
def signedMax (w : Nat) : Int :=
  2 ^ (w - 1) - 1

/-- `v` saturated into the signed integers of `w` bits: the bound it passes, or `v` itself when it passes neither. -/
def clampSigned (w : Nat) (v : Int) : Int :=
  max (signedMin w) (min (signedMax w) v)

/-- The quotient of `a` by `b` truncated toward zero, which is what Rust's `/` computes: the quotient of the magnitudes rounded down, negative when exactly one operand is.
On operands of `w` bits it covers every input but the two Rust's `/` panics at: `b = 0`, where it is `0`, and `a = signedMin w` with `b = -1`, where it is `2^(w-1)`, which no `w`-bit engine can hold.
Neither value is the contract's, so vectors computed with it leave both inputs out. -/
def divTrunc (a b : Int) : Int :=
  a.sign * b.sign * ((a.natAbs / b.natAbs : Nat) : Int)

/-- The remainder that goes with `divTrunc`, which is what Rust's `%` computes: the remainder of the magnitudes, with the sign of the dividend.
It covers the inputs `divTrunc` covers, because Rust's `%` panics where its `/` does: at `b = 0`, where it is `a`, and at `a = signedMin w` with `b = -1`, where it is `0`, the remainder of a quotient no `w`-bit engine can hold.
Neither value is the contract's, so vectors computed with it leave both inputs out. -/
def remTrunc (a b : Int) : Int :=
  a.sign * ((a.natAbs % b.natAbs : Nat) : Int)

/-- What a two's complement machine of `w` bits holds after an operation whose exact result is `v`: `v` brought into the `w`-bit range by adding a multiple of `2^w`, the wraparound the contract forbids an engine to let happen silently. -/
def wrapSigned (w : Nat) (v : Int) : Int :=
  Int.emod (v - signedMin w) (2 ^ w) + signedMin w

/-- Checked addition on `w` bits, as Rust's `checked_add` computes it from the machine's overflowing addition: nothing when the machine's flag says the addition overflowed, which it says when the operands share a sign and the wrapped sum does not, and the wrapped sum otherwise. -/
def checkedAdd (w : Nat) (a b : Int) : Option Int :=
  let sum := wrapSigned w (a + b)
  if (a < 0 ↔ b < 0) ∧ ¬(sum < 0 ↔ a < 0) then none else some sum

/-- Checked subtraction on `w` bits, as Rust's `checked_sub` computes it from the machine's overflowing subtraction: nothing when the machine's flag says the subtraction overflowed, which it says when the operands differ in sign and the wrapped difference does not share the sign of `a`, and the wrapped difference otherwise. -/
def checkedSub (w : Nat) (a b : Int) : Option Int :=
  let difference := wrapSigned w (a - b)
  if ¬(a < 0 ↔ b < 0) ∧ ¬(difference < 0 ↔ a < 0) then none else some difference

/-- Checked multiplication on `w` bits, as Rust's `checked_mul` computes it from the machine's overflowing multiplication.
The machine forms the product in twice the width, where the product of two `w`-bit operands is exact, and keeps its low `w` bits; its flag says the multiplication overflowed when those bits, read as a signed integer, are not the product.
The result is nothing then, and the wrapped product otherwise. -/
def checkedMul (w : Nat) (a b : Int) : Option Int :=
  let product := wrapSigned w (a * b)
  if product = a * b then some product else none

/-- Checked division on `w` bits, as Rust's `checked_div` computes it: nothing at the two inputs Rust's `/` panics at, a zero divisor and the least value divided by `-1`, and the truncated quotient otherwise. -/
def checkedDiv (w : Nat) (a b : Int) : Option Int :=
  if b = 0 ∨ (a = signedMin w ∧ b = -1) then none else some (divTrunc a b)

/-- The checked remainder on `w` bits, as Rust's `checked_rem` computes it: nothing at the two inputs Rust's `%` panics at, which are the ones its `/` panics at, and the truncated remainder otherwise. -/
def checkedRem (w : Nat) (a b : Int) : Option Int :=
  if b = 0 ∨ (a = signedMin w ∧ b = -1) then none else some (remTrunc a b)

/-- Saturating addition on `w` bits, as a machine that wraps computes it: the addition overflowed exactly when the operands share a sign and the wrapped sum does not, and then the result is the bound on the operands' side. -/
def satAdd (w : Nat) (a b : Int) : Int :=
  let sum := wrapSigned w (a + b)
  if (a < 0 ↔ b < 0) ∧ ¬(sum < 0 ↔ a < 0) then
    if a < 0 then signedMin w else signedMax w
  else
    sum

/-- Saturating subtraction on `w` bits, as a machine that wraps computes it: the subtraction overflowed exactly when the operands differ in sign and the wrapped difference does not share the sign of `a`, and then the result is the bound on `a`'s side. -/
def satSub (w : Nat) (a b : Int) : Int :=
  let difference := wrapSigned w (a - b)
  if ¬(a < 0 ↔ b < 0) ∧ ¬(difference < 0 ↔ a < 0) then
    if a < 0 then signedMin w else signedMax w
  else
    difference

/-- Saturating multiplication on `w` bits, as Rust's `saturating_mul` is written: the checked product, or, when there is none, the greatest value when the operands share a sign and the least when they do not. -/
def satMul (w : Nat) (a b : Int) : Int :=
  match checkedMul w a b with
  | some product => product
  | none => if (a < 0 ↔ b < 0) then signedMax w else signedMin w

/-- Saturating negation on `w` bits, as Rust's `saturating_neg` is written: a saturating subtraction from zero. -/
def satNeg (w : Nat) (a : Int) : Int :=
  satSub w 0 a

/-- The saturating absolute value on `w` bits, as Rust's `saturating_abs` is written: a negative value negated with `satNeg`, and any other value itself. -/
def satAbs (w : Nat) (a : Int) : Int :=
  if a < 0 then satNeg w a else a

/-- The sum of `xs` accumulated from zero, left to right, with `satAdd w` at every step, as a total of lengths is kept in the wider layer. -/
def sumSat (w : Nat) (xs : List Int) : Int :=
  xs.foldl (satAdd w) 0

/-- A byte offset minus a byte offset, stopping at zero as `usize::saturating_sub` does: the subtraction of natural numbers, which never goes below zero. -/
def usub (a b : Nat) : Nat :=
  a - b

/-- The magnitude `2^(w-1)` both bounds of the `w`-bit range are written with is at least one, so the range is never empty. -/
private theorem one_le_half (w : Nat) : 1 ≤ (2 : Int) ^ (w - 1) := by
  have := Int.pow_pos (n := 2) (m := w - 1) (by decide)
  omega

/-- At a positive width, `2^w` is twice `2^(w-1)`: the `w`-bit range holds `2^w` integers. -/
private theorem pow_eq_twice {w : Nat} (hw : 0 < w) : (2 : Int) ^ w = 2 * 2 ^ (w - 1) := by
  cases w with
  | zero => omega
  | succ k =>
    rw [Int.pow_succ, Nat.add_sub_cancel]
    omega

/-- `2^(w-1)` grows with the width, so a narrower range lies inside a wider one. -/
private theorem half_mono {n w : Nat} (h : n ≤ w) : (2 : Int) ^ (n - 1) ≤ 2 ^ (w - 1) := by
  have := Nat.pow_le_pow_right (n := 2) (by decide) (Nat.sub_le_sub_right h 1)
  exact_mod_cast this

/-- The sign of an integer is `-1`, `0` or `1` as the integer is negative, zero or positive. -/
private theorem sign_cases (a : Int) :
    (a < 0 ∧ a.sign = -1) ∨ (a = 0 ∧ a.sign = 0) ∨ (0 < a ∧ a.sign = 1) := by
  rcases Int.lt_trichotomy a 0 with h | h | h
  · exact Or.inl ⟨h, Int.sign_eq_neg_one_of_neg h⟩
  · exact Or.inr (Or.inl ⟨h, by rw [h]; rfl⟩)
  · exact Or.inr (Or.inr ⟨h, Int.sign_eq_one_of_pos h⟩)

/-- The bounds of `i32` and `i64` are the constants Rust names `i32::MIN`, `i32::MAX`, `i64::MIN` and `i64::MAX`. -/
theorem signed_bounds :
    signedMin 32 = -2147483648 ∧ signedMax 32 = 2147483647 ∧
      signedMin 64 = -9223372036854775808 ∧ signedMax 64 = 9223372036854775807 := by
  decide

/-- The clamp lands in the `w`-bit range, whatever it is given. -/
theorem clampSigned_mem (w : Nat) (v : Int) :
    signedMin w ≤ clampSigned w v ∧ clampSigned w v ≤ signedMax w := by
  have := one_le_half w
  unfold clampSigned signedMin signedMax
  omega

/-- The clamp leaves a value of the `w`-bit range as it is. -/
theorem clampSigned_of_mem (w : Nat) (v : Int) (lo : signedMin w ≤ v) (hi : v ≤ signedMax w) :
    clampSigned w v = v := by
  unfold clampSigned
  omega

/-- The clamp is a value of the `w`-bit range nearest to what it is given: no value of the range is closer. -/
theorem clampSigned_nearest (w : Nat) (v x : Int) (lo : signedMin w ≤ x) (hi : x ≤ signedMax w) :
    (clampSigned w v - v).natAbs ≤ (x - v).natAbs := by
  unfold clampSigned
  omega

/-- Clamping twice is clamping once. -/
theorem clampSigned_idem (w : Nat) (v : Int) : clampSigned w (clampSigned w v) = clampSigned w v := by
  have := one_le_half w
  unfold clampSigned signedMin signedMax
  omega

/-- The clamp keeps the order of what it is given. -/
theorem clampSigned_mono (w : Nat) (a b : Int) (h : a ≤ b) : clampSigned w a ≤ clampSigned w b := by
  unfold clampSigned
  omega

/-- Clamping into `w` bits and then into `n ≤ w` bits is clamping into `n` bits, so an `i64` result narrowed to `i32` is its exact value clamped into `i32`. -/
theorem clampSigned_clampSigned_of_le (n w : Nat) (h : n ≤ w) (v : Int) :
    clampSigned n (clampSigned w v) = clampSigned n v := by
  have := one_le_half n
  have := half_mono h
  unfold clampSigned signedMin signedMax
  omega

/-- `divTrunc` and `remTrunc` are Lean's `Int.tdiv` and `Int.tmod`, the division that rounds toward zero, on every input. -/
theorem divTrunc_eq_tdiv (a b : Int) : divTrunc a b = a.tdiv b ∧ remTrunc a b = a.tmod b := by
  unfold divTrunc remTrunc
  rcases a with ⟨_ | m⟩ | m <;> rcases b with ⟨_ | n⟩ | n <;>
    simp only [Int.tdiv, Int.tmod, Int.sign, Int.natAbs, Int.ofNat_eq_natCast, Nat.zero_div, Nat.zero_mod] <;>
    omega

/-- The divisor times the quotient, plus the remainder, is the dividend. -/
theorem divTrunc_add_remTrunc (a b : Int) : b * divTrunc a b + remTrunc a b = a := by
  obtain ⟨q, r⟩ := divTrunc_eq_tdiv a b
  rw [q, r]
  exact Int.mul_tdiv_add_tmod a b

/-- The remainder is smaller than the divisor in magnitude. -/
theorem remTrunc_natAbs_lt (a b : Int) (hb : b ≠ 0) : (remTrunc a b).natAbs < b.natAbs := by
  have := Nat.mod_lt a.natAbs (y := b.natAbs) (by omega)
  unfold remTrunc
  rcases sign_cases a with ⟨_, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e] <;> omega

/-- The remainder is zero or has the sign of the dividend. -/
theorem remTrunc_sign (a b : Int) : remTrunc a b = 0 ∨ (remTrunc a b).sign = a.sign := by
  unfold remTrunc
  rcases sign_cases a with ⟨_, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e]
  · by_cases hr : a.natAbs % b.natAbs = 0
    · left
      omega
    · right
      exact Int.sign_eq_neg_one_of_neg (by omega)
  · left
    omega
  · by_cases hr : a.natAbs % b.natAbs = 0
    · left
      omega
    · right
      exact Int.sign_eq_one_of_pos (by omega)

/-- A value that is zero or has the sign of `a` lies on `a`'s side of zero. -/
private theorem side_of_sign {r a : Int} (h : r = 0 ∨ r.sign = a.sign) : (0 ≤ a → 0 ≤ r) ∧ (a ≤ 0 → r ≤ 0) := by
  rcases h with h | h
  · omega
  · rcases sign_cases r with ⟨_, er⟩ | ⟨_, er⟩ | ⟨_, er⟩ <;>
      rcases sign_cases a with ⟨_, ea⟩ | ⟨_, ea⟩ | ⟨_, ea⟩ <;> rw [er, ea] at h <;> omega

/-- Truncating division is the only quotient and remainder that make up the dividend with a remainder smaller than the divisor and signed like the dividend. -/
theorem divTrunc_unique (a b q r : Int) (hd : b * q + r = a) (hr : r.natAbs < b.natAbs)
    (hs : r = 0 ∨ r.sign = a.sign) : q = divTrunc a b ∧ r = remTrunc a b := by
  have hd' := divTrunc_add_remTrunc a b
  have hr' := remTrunc_natAbs_lt a b (by omega)
  have s := side_of_sign hs
  have s' := side_of_sign (remTrunc_sign a b)
  have hk : b * (q - divTrunc a b) = remTrunc a b - r := by
    rw [Int.mul_sub]
    omega
  have hlt : (b * (q - divTrunc a b)).natAbs < b.natAbs := by
    rw [hk]
    omega
  rw [Int.natAbs_mul] at hlt
  have hz : (q - divTrunc a b).natAbs = 0 := by
    rcases Nat.eq_zero_or_pos (q - divTrunc a b).natAbs with h | h
    · exact h
    · exact absurd hlt (Nat.not_lt.mpr (Nat.le_mul_of_pos_right _ h))
  have hq : q = divTrunc a b := by omega
  rw [hq] at hd
  exact ⟨hq, by omega⟩

/-- The contract's own example: `-7 / 2` is `-3` and `-7 % 2` is `-1`. -/
theorem divTrunc_neg_seven_two : divTrunc (-7) 2 = -3 ∧ remTrunc (-7) 2 = -1 := by
  decide

/-- On `w`-bit operands the quotient is in the `w`-bit range, except for the least value divided by `-1`. -/
theorem divTrunc_mem (w : Nat) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w)
    (h : a ≠ signedMin w ∨ b ≠ -1) : signedMin w ≤ divTrunc a b ∧ divTrunc a b ≤ signedMax w := by
  have := one_le_half w
  unfold signedMin signedMax at *
  unfold divTrunc
  have d1 : a.natAbs / b.natAbs ≤ a.natAbs := Nat.div_le_self _ _
  have d2 : b.natAbs < 2 ∨ a.natAbs / b.natAbs ≤ a.natAbs / 2 := by
    rcases Nat.lt_or_ge b.natAbs 2 with hb | hb
    · exact Or.inl hb
    · exact Or.inr (Nat.div_le_div_left hb (by decide))
  have d3 : b.natAbs ≠ 1 ∨ a.natAbs / b.natAbs = a.natAbs := by
    rcases Decidable.em (b.natAbs = 1) with hb | hb
    · exact Or.inr (by rw [hb, Nat.div_one])
    · exact Or.inl hb
  generalize a.natAbs / b.natAbs = d at *
  rcases sign_cases a with ⟨_, ea⟩ | ⟨_, ea⟩ | ⟨_, ea⟩ <;>
    rcases sign_cases b with ⟨_, eb⟩ | ⟨_, eb⟩ | ⟨_, eb⟩ <;> rw [ea, eb] <;> omega

/-- The least value of `w` bits divided by `-1` is one past the greatest, which no `w`-bit integer holds. -/
theorem divTrunc_min_neg_one (w : Nat) : divTrunc (signedMin w) (-1) = signedMax w + 1 := by
  have := one_le_half w
  unfold divTrunc signedMin signedMax
  rw [Int.sign_eq_neg_one_of_neg (a := -(2 ^ (w - 1))) (by omega), Int.natAbs_neg, Int.natAbs_neg,
    Int.natAbs_one, Nat.div_one]
  have : (-1 : Int).sign = -1 := rfl
  rw [this]
  omega

/-- On a `w`-bit dividend the remainder is in the `w`-bit range, whatever the divisor. -/
theorem remTrunc_mem (w : Nat) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w) :
    signedMin w ≤ remTrunc a b ∧ remTrunc a b ≤ signedMax w := by
  have := one_le_half w
  have := Nat.mod_le a.natAbs b.natAbs
  unfold signedMin signedMax at *
  unfold remTrunc
  rcases sign_cases a with ⟨_, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e] <;> omega

/-- `wrapSigned` as `%` writes it, which is `Int.emod`. -/
private theorem wrapSigned_def (w : Nat) (v : Int) :
    wrapSigned w v = (v - signedMin w) % 2 ^ w + signedMin w :=
  rfl

/-- The wraparound lands in the `w`-bit range, whatever the exact result. -/
theorem wrapSigned_mem (w : Nat) (v : Int) : signedMin w ≤ wrapSigned w v ∧ wrapSigned w v ≤ signedMax w := by
  have hp := one_le_half w
  have hpos : (0 : Int) < 2 ^ w := Int.pow_pos (by decide)
  have h1 := Int.emod_nonneg (v - signedMin w) (b := 2 ^ w) (by omega)
  have h2 := Int.emod_lt_of_pos (v - signedMin w) hpos
  have ht : (2 : Int) ^ w ≤ 2 * 2 ^ (w - 1) := by
    rcases Nat.eq_zero_or_pos w with hw | hw
    · subst hw
      decide
    · rw [pow_eq_twice hw]
      omega
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  rw [wrapSigned_def]
  omega

/-- The wraparound is a multiple of `2^w` away from the exact result. -/
theorem wrapSigned_emod (w : Nat) (v : Int) : Int.emod (wrapSigned w v) (2 ^ w) = Int.emod v (2 ^ w) := by
  show wrapSigned w v % 2 ^ w = v % 2 ^ w
  rw [wrapSigned_def, Int.emod_add_emod, Int.sub_add_cancel]

/-- At a positive width the wraparound keeps the exact result exactly when it is in the `w`-bit range. -/
theorem wrapSigned_eq_self_iff (w : Nat) (hw : 0 < w) (v : Int) :
    wrapSigned w v = v ↔ signedMin w ≤ v ∧ v ≤ signedMax w := by
  constructor
  · intro h
    rw [← h]
    exact wrapSigned_mem w v
  · rintro ⟨lo, hi⟩
    have ht := pow_eq_twice hw
    have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
    have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
    rw [wrapSigned_def, Int.emod_eq_of_lt (by omega) (by omega)]
    omega

/-- A multiple of `2^w` added to the exact result does not change what a `w`-bit machine holds. -/
private theorem wrapSigned_add_mul (w : Nat) (v k : Int) : wrapSigned w (v + 2 ^ w * k) = wrapSigned w v := by
  rw [wrapSigned_def, wrapSigned_def, show v + 2 ^ w * k - signedMin w = v - signedMin w + 2 ^ w * k by omega,
    Int.add_mul_emod_self_left]

/-- At a positive width, an exact result a multiple of `2^w` brings into the range wraps to that value. -/
private theorem wrapSigned_eq_of {w : Nat} (hw : 0 < w) (v k : Int) (lo : signedMin w ≤ v + 2 ^ w * k)
    (hi : v + 2 ^ w * k ≤ signedMax w) : wrapSigned w v = v + 2 ^ w * k := by
  rw [← wrapSigned_add_mul w v k]
  exact (wrapSigned_eq_self_iff w hw _).mpr ⟨lo, hi⟩

/-- At a positive width, an exact result within `2^w` of the range wraps to itself when it is in the range, to itself less `2^w` above it, and to itself plus `2^w` below it. -/
private theorem wrapSigned_near {w : Nat} (hw : 0 < w) (v : Int) (lo : signedMin w - 2 ^ w ≤ v)
    (hi : v ≤ signedMax w + 2 ^ w) :
    (signedMin w ≤ v ∧ v ≤ signedMax w ∧ wrapSigned w v = v) ∨
      (signedMax w < v ∧ wrapSigned w v = v - 2 ^ w) ∨
      (v < signedMin w ∧ wrapSigned w v = v + 2 ^ w) := by
  have ht := pow_eq_twice hw
  have hp := one_le_half w
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  by_cases h1 : v < signedMin w
  · refine Or.inr (Or.inr ⟨h1, ?_⟩)
    rw [wrapSigned_eq_of hw v 1 (by omega) (by omega)]
    omega
  · by_cases h2 : signedMax w < v
    · refine Or.inr (Or.inl ⟨h2, ?_⟩)
      rw [wrapSigned_eq_of hw v (-1) (by omega) (by omega)]
      omega
    · exact Or.inl ⟨by omega, by omega, (wrapSigned_eq_self_iff w hw v).mpr ⟨by omega, by omega⟩⟩

/-- At width zero the range is `-1` and `0`, and the wraparound is always `-1`. -/
private theorem wrapSigned_zero (v : Int) : wrapSigned 0 v = -1 := by
  rw [wrapSigned_def, show (2 : Int) ^ 0 = 1 from rfl, Int.emod_one]
  rfl

/-- Checked addition is the exact sum when it is in the `w`-bit range, and nothing otherwise. -/
theorem checkedAdd_eq_ite (w : Nat) (hw : 0 < w) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w)
    (b_lo : signedMin w ≤ b) (b_hi : b ≤ signedMax w) :
    checkedAdd w a b = if signedMin w ≤ a + b ∧ a + b ≤ signedMax w then some (a + b) else none := by
  have ht := pow_eq_twice hw
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold checkedAdd
  dsimp only
  rcases wrapSigned_near hw (a + b) (by omega) (by omega) with ⟨_, _, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e] <;>
    split <;> split <;> (try simp only [Decidable.iff_iff_and_or_not_and_not] at *) <;>
    first | rfl | (exfalso; omega) | (congr 1; omega)

/-- Checked subtraction is the exact difference when it is in the `w`-bit range, and nothing otherwise. -/
theorem checkedSub_eq_ite (w : Nat) (hw : 0 < w) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w)
    (b_lo : signedMin w ≤ b) (b_hi : b ≤ signedMax w) :
    checkedSub w a b = if signedMin w ≤ a - b ∧ a - b ≤ signedMax w then some (a - b) else none := by
  have ht := pow_eq_twice hw
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold checkedSub
  dsimp only
  rcases wrapSigned_near hw (a - b) (by omega) (by omega) with ⟨_, _, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e] <;>
    split <;> split <;> (try simp only [Decidable.iff_iff_and_or_not_and_not] at *) <;>
    first | rfl | (exfalso; omega) | (congr 1; omega)

/-- Checked multiplication is the exact product when it is in the `w`-bit range, and nothing otherwise, whatever the operands. -/
theorem checkedMul_eq_ite (w : Nat) (hw : 0 < w) (a b : Int) :
    checkedMul w a b = if signedMin w ≤ a * b ∧ a * b ≤ signedMax w then some (a * b) else none := by
  unfold checkedMul
  dsimp only
  by_cases h : signedMin w ≤ a * b ∧ a * b ≤ signedMax w
  · rw [ite_eq_left h, ite_eq_left ((wrapSigned_eq_self_iff w hw _).mpr h), (wrapSigned_eq_self_iff w hw _).mpr h]
  · rw [ite_eq_right h, ite_eq_right (fun e => h ((wrapSigned_eq_self_iff w hw _).mp e))]

/-- On a `w`-bit dividend, the inputs Rust's division panics at are the zero divisor and the ones whose quotient leaves the range. -/
private theorem panics_iff (w : Nat) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w) :
    (b = 0 ∨ (a = signedMin w ∧ b = -1)) ↔
      ¬(b ≠ 0 ∧ signedMin w ≤ divTrunc a b ∧ divTrunc a b ≤ signedMax w) := by
  have hm := divTrunc_mem w a b a_lo a_hi
  constructor
  · rintro (hb | ⟨ha, hb⟩) ⟨hb', _, hi⟩
    · exact hb' hb
    · rw [ha, hb, divTrunc_min_neg_one] at hi
      omega
  · intro h
    by_cases hb : b = 0
    · exact Or.inl hb
    · by_cases hx : a = signedMin w ∧ b = -1
      · exact Or.inr hx
      · exact absurd ⟨hb, hm (Decidable.not_and_iff_not_or_not.mp hx)⟩ h

/-- Checked division on a `w`-bit dividend is the truncated quotient when the divisor is not zero and the quotient is in the range, and nothing otherwise. -/
theorem checkedDiv_eq_ite (w : Nat) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w) :
    checkedDiv w a b = if b ≠ 0 ∧ signedMin w ≤ divTrunc a b ∧ divTrunc a b ≤ signedMax w then some (divTrunc a b) else none := by
  unfold checkedDiv
  by_cases hc : b = 0 ∨ (a = signedMin w ∧ b = -1)
  · rw [ite_eq_left hc, ite_eq_right ((panics_iff w a b a_lo a_hi).mp hc)]
  · rw [ite_eq_right hc, ite_eq_left (Decidable.of_not_not (fun n => hc ((panics_iff w a b a_lo a_hi).mpr n)))]

/-- The checked remainder on a `w`-bit dividend is the truncated remainder where checked division has a quotient, and nothing wherever it has none, even at the least value and `-1`, where the remainder `0` is in range. -/
theorem checkedRem_eq_ite (w : Nat) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w) :
    checkedRem w a b = if b ≠ 0 ∧ signedMin w ≤ divTrunc a b ∧ divTrunc a b ≤ signedMax w then some (remTrunc a b) else none := by
  unfold checkedRem
  by_cases hc : b = 0 ∨ (a = signedMin w ∧ b = -1)
  · rw [ite_eq_left hc, ite_eq_right ((panics_iff w a b a_lo a_hi).mp hc)]
  · rw [ite_eq_right hc, ite_eq_left (Decidable.of_not_not (fun n => hc ((panics_iff w a b a_lo a_hi).mpr n)))]

/-- Saturating addition on `w`-bit operands is the exact sum clamped into the range, at every width, zero included. -/
theorem satAdd_eq_clamp (w : Nat) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w)
    (b_lo : signedMin w ≤ b) (b_hi : b ≤ signedMax w) : satAdd w a b = clampSigned w (a + b) := by
  have hp := one_le_half w
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold satAdd clampSigned
  dsimp only
  rcases Nat.eq_zero_or_pos w with hw | hw
  · subst hw
    have z1 : signedMin 0 = -1 := rfl
    have z2 : signedMax 0 = 0 := rfl
    rw [wrapSigned_zero]
    split <;> (try split) <;> (try simp only [Decidable.iff_iff_and_or_not_and_not] at *) <;> omega
  · have ht := pow_eq_twice hw
    rcases wrapSigned_near hw (a + b) (by omega) (by omega) with ⟨_, _, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e] <;>
      split <;> (try split) <;> (try simp only [Decidable.iff_iff_and_or_not_and_not] at *) <;> omega

/-- Saturating subtraction on `w`-bit operands is the exact difference clamped into the range. -/
theorem satSub_eq_clamp (w : Nat) (hw : 0 < w) (a b : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w)
    (b_lo : signedMin w ≤ b) (b_hi : b ≤ signedMax w) : satSub w a b = clampSigned w (a - b) := by
  have ht := pow_eq_twice hw
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold satSub clampSigned
  dsimp only
  rcases wrapSigned_near hw (a - b) (by omega) (by omega) with ⟨_, _, e⟩ | ⟨_, e⟩ | ⟨_, e⟩ <;> rw [e] <;>
    split <;> (try split) <;> (try simp only [Decidable.iff_iff_and_or_not_and_not] at *) <;> omega

/-- A product is not negative when its factors are negative together or neither is, and not positive when exactly one is. -/
private theorem mul_side (a b : Int) :
    ((a < 0 ↔ b < 0) → 0 ≤ a * b) ∧ (¬(a < 0 ↔ b < 0) → a * b ≤ 0) := by
  rcases Int.lt_or_le a 0 with ha | ha <;> rcases Int.lt_or_le b 0 with hb | hb
  · exact ⟨fun _ => Int.mul_nonneg_of_nonpos_of_nonpos (by omega) (by omega),
      fun h => absurd (iff_of_true ha hb) h⟩
  · exact ⟨fun h => absurd (h.mp ha) (by omega), fun _ => Int.mul_nonpos_of_nonpos_of_nonneg (by omega) hb⟩
  · exact ⟨fun h => absurd (h.mpr hb) (by omega), fun _ => Int.mul_nonpos_of_nonneg_of_nonpos ha (by omega)⟩
  · exact ⟨fun _ => Int.mul_nonneg ha hb, fun h => absurd (iff_of_false (by omega) (by omega)) h⟩

/-- Saturating multiplication is the exact product clamped into the `w`-bit range, whatever the operands. -/
theorem satMul_eq_clamp (w : Nat) (hw : 0 < w) (a b : Int) : satMul w a b = clampSigned w (a * b) := by
  have hp := one_le_half w
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold satMul
  rw [checkedMul_eq_ite w hw a b]
  unfold clampSigned
  by_cases h : signedMin w ≤ a * b ∧ a * b ≤ signedMax w
  · rw [ite_eq_left h]
    dsimp only
    omega
  · rw [ite_eq_right h]
    dsimp only
    have hs := mul_side a b
    by_cases hc : (a < 0 ↔ b < 0)
    · rw [ite_eq_left hc]
      have := hs.1 hc
      omega
    · rw [ite_eq_right hc]
      have := hs.2 hc
      omega

/-- Saturating negation of a `w`-bit value is its negation clamped into the range. -/
theorem satNeg_eq_clamp (w : Nat) (hw : 0 < w) (a : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w) :
    satNeg w a = clampSigned w (-a) := by
  have hp := one_le_half w
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold satNeg
  rw [satSub_eq_clamp w hw 0 a (by omega) (by omega) a_lo a_hi, Int.zero_sub]

/-- The saturating absolute value of a `w`-bit value is its magnitude clamped into the range, at every width, zero included. -/
theorem satAbs_eq_clamp (w : Nat) (a : Int) (a_lo : signedMin w ≤ a) (a_hi : a ≤ signedMax w) :
    satAbs w a = clampSigned w a.natAbs := by
  have hp := one_le_half w
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  unfold satAbs
  split
  · rcases Nat.eq_zero_or_pos w with hw | hw
    · subst hw
      have z1 : signedMin 0 = -1 := rfl
      have z2 : signedMax 0 = 0 := rfl
      unfold satNeg satSub clampSigned
      dsimp only
      rw [wrapSigned_zero]
      split <;> (try split) <;> (try simp only [Decidable.iff_iff_and_or_not_and_not] at *) <;> omega
    · rw [satNeg_eq_clamp w hw a a_lo a_hi]
      congr 1
      omega
  · rw [clampSigned_of_mem w _ (by omega) (by omega)]
    omega

/-- Operands of `w - 1` bits never saturate an addition or a subtraction on `w` bits. -/
theorem satAdd_satSub_exact (w : Nat) (hw : 2 ≤ w) (a b : Int) (a_lo : signedMin (w - 1) ≤ a)
    (a_hi : a ≤ signedMax (w - 1)) (b_lo : signedMin (w - 1) ≤ b) (b_hi : b ≤ signedMax (w - 1)) :
    satAdd w a b = a + b ∧ satSub w a b = a - b := by
  have hq := one_le_half (w - 1)
  have ht := pow_eq_twice (w := w - 1) (by omega)
  have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
  have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
  have f1 : signedMin (w - 1) = -(2 ^ (w - 1 - 1)) := rfl
  have f2 : signedMax (w - 1) = 2 ^ (w - 1 - 1) - 1 := rfl
  rw [satAdd_eq_clamp w a b (by omega) (by omega) (by omega) (by omega),
    satSub_eq_clamp w (by omega) a b (by omega) (by omega) (by omega) (by omega),
    clampSigned_of_mem w (a + b) (by omega) (by omega), clampSigned_of_mem w (a - b) (by omega) (by omega)]
  exact ⟨rfl, rfl⟩

/-- A product of two `n`-bit operands is exact on `2n` bits: it never saturates. -/
theorem satMul_double_exact (n : Nat) (hn : 0 < n) (a b : Int) (a_lo : signedMin n ≤ a) (a_hi : a ≤ signedMax n)
    (b_lo : signedMin n ≤ b) (b_hi : b ≤ signedMax n) : satMul (2 * n) a b = a * b := by
  have hp := one_le_half n
  have e1 : signedMin n = -(2 ^ (n - 1)) := rfl
  have e2 : signedMax n = 2 ^ (n - 1) - 1 := rfl
  have f1 : signedMin (2 * n) = -(2 ^ (2 * n - 1)) := rfl
  have f2 : signedMax (2 * n) = 2 ^ (2 * n - 1) - 1 := rfl
  have e : (2 : Int) ^ (2 * n - 1) = 2 * (2 ^ (n - 1) * 2 ^ (n - 1)) := by
    rw [show 2 * n - 1 = (n - 1 + (n - 1)) + 1 by omega, Int.pow_succ, Int.pow_add]
    omega
  have h1 : (a * b).natAbs ≤ ((2 : Int) ^ (n - 1) * 2 ^ (n - 1)).natAbs := by
    rw [Int.natAbs_mul, Int.natAbs_mul]
    exact Nat.mul_le_mul (by omega) (by omega)
  have h2 : 0 < (2 : Int) ^ (n - 1) * 2 ^ (n - 1) := Int.mul_pos (by omega) (by omega)
  rw [satMul_eq_clamp (2 * n) (by omega) a b, clampSigned_of_mem (2 * n) (a * b) (by omega) (by omega)]

/-- Folding `satAdd w` over `xs` from `acc` is exact when `acc` lies within `bound` of zero, every element lies in `-p .. p - 1`, and `bound` grown by `p` for each element stays within `2^(w-1)`, so no partial sum leaves the `w`-bit range. -/
private theorem foldl_satAdd_exact (w : Nat) (p : Int) (hp : 1 ≤ p) :
    ∀ (xs : List Int) (acc bound : Int), -bound ≤ acc → acc ≤ bound →
      bound + (xs.length : Int) * p ≤ 2 ^ (w - 1) → (∀ x ∈ xs, -p ≤ x ∧ x ≤ p - 1) →
      xs.foldl (satAdd w) acc = acc + xs.sum
  | [], acc, _, _, _, _, _ => by
    rw [List.foldl_nil, List.sum_nil, Int.add_zero]
  | x :: xs, acc, bound, lo, hi, room, hxs => by
    have hx := hxs x (List.mem_cons_self ..)
    have e : ((x :: xs).length : Int) * p = (xs.length : Int) * p + p := by
      rw [List.length_cons, Int.natCast_add, Int.add_mul, Int.natCast_one, Int.one_mul]
    have hl : 0 ≤ (xs.length : Int) * p := Int.mul_nonneg (by omega) (by omega)
    have e1 : signedMin w = -(2 ^ (w - 1)) := rfl
    have e2 : signedMax w = 2 ^ (w - 1) - 1 := rfl
    have step : satAdd w acc x = acc + x := by
      rw [satAdd_eq_clamp w acc x (by omega) (by omega) (by omega) (by omega),
        clampSigned_of_mem w (acc + x) (by omega) (by omega)]
    rw [List.foldl_cons, step,
      foldl_satAdd_exact w p hp xs (acc + x) (bound + p) (by omega) (by omega) (by omega)
        (fun y hy => hxs y (List.mem_cons_of_mem x hy)),
      List.sum_cons]
    omega

/-- A sum of at most `2^(w-n)` values of `n` bits, accumulated with saturating addition on `w` bits, is exact: it never saturates. -/
theorem sumSat_exact (n w : Nat) (hn : 0 < n) (hnw : n ≤ w) (xs : List Int) (hlen : xs.length ≤ 2 ^ (w - n))
    (hxs : ∀ x ∈ xs, signedMin n ≤ x ∧ x ≤ signedMax n) : sumSat w xs = xs.sum := by
  have hp := one_le_half n
  have hc : (xs.length : Int) ≤ (2 : Int) ^ (w - n) := by exact_mod_cast hlen
  have hm : (xs.length : Int) * 2 ^ (n - 1) ≤ 2 ^ (w - n) * 2 ^ (n - 1) :=
    Int.mul_le_mul_of_nonneg_right hc (by omega)
  have hw : (2 : Int) ^ (w - n) * 2 ^ (n - 1) = 2 ^ (w - 1) := by
    rw [← Int.pow_add, show w - n + (n - 1) = w - 1 by omega]
  unfold sumSat
  rw [foldl_satAdd_exact w (2 ^ (n - 1)) hp xs 0 0 (by omega) (by omega) (by omega) hxs, Int.zero_add]

/-- A byte offset minus a byte offset is their difference, or zero where that would be negative. -/
theorem usub_eq_max (a b : Nat) : (usub a b : Int) = max 0 ((a : Int) - (b : Int)) := by
  unfold usub
  omega

/-- A byte offset minus another is never past the first. -/
theorem usub_le (a b : Nat) : usub a b ≤ a :=
  Nat.sub_le a b

/-- `signed_bounds`, which takes no argument, as its own witness: the kernel has checked the four constants. -/
private theorem signed_bounds_witness :
    signedMin 32 = -2147483648 ∧ signedMax 32 = 2147483647 ∧
      signedMin 64 = -9223372036854775808 ∧ signedMax 64 = 9223372036854775807 :=
  signed_bounds

/-- `clampSigned_mem` applied to an `i64` above the `i32` range, so the theorem is not vacuous. -/
private theorem clampSigned_mem_witness :
    signedMin 32 ≤ clampSigned 32 1099511627776 ∧ clampSigned 32 1099511627776 ≤ signedMax 32 :=
  clampSigned_mem 32 1099511627776

/-- `clampSigned_of_mem` applied to an `i32` its hypotheses hold of, so the theorem is not vacuous. -/
private theorem clampSigned_of_mem_witness : clampSigned 32 (-7) = -7 :=
  clampSigned_of_mem 32 (-7) (by decide) (by decide)

/-- `clampSigned_nearest` applied to the greatest `i64` and the `i32` zero, so the theorem is not vacuous. -/
private theorem clampSigned_nearest_witness :
    (clampSigned 32 (signedMax 64) - signedMax 64).natAbs ≤ (0 - signedMax 64).natAbs :=
  clampSigned_nearest 32 (signedMax 64) 0 (by decide) (by decide)

/-- `clampSigned_idem` applied to the least `i64`, so the theorem is not vacuous. -/
private theorem clampSigned_idem_witness :
    clampSigned 32 (clampSigned 32 (signedMin 64)) = clampSigned 32 (signedMin 64) :=
  clampSigned_idem 32 (signedMin 64)

/-- `clampSigned_mono` applied to an `i32` and an `i64` above the `i32` range, so the theorem is not vacuous. -/
private theorem clampSigned_mono_witness : clampSigned 32 (-5) ≤ clampSigned 32 1099511627776 :=
  clampSigned_mono 32 (-5) 1099511627776 (by decide)

/-- `clampSigned_clampSigned_of_le` applied to `i32` inside `i64` and the value past the greatest `i64`, so the theorem is not vacuous. -/
private theorem clampSigned_clampSigned_of_le_witness :
    clampSigned 32 (clampSigned 64 (signedMax 64 + 1)) = clampSigned 32 (signedMax 64 + 1) :=
  clampSigned_clampSigned_of_le 32 64 (by decide) (signedMax 64 + 1)

/-- `divTrunc_add_remTrunc` applied to the contract's own `-7` and `2`, so the theorem is not vacuous. -/
private theorem divTrunc_add_remTrunc_witness : 2 * divTrunc (-7) 2 + remTrunc (-7) 2 = -7 :=
  divTrunc_add_remTrunc (-7) 2

/-- `remTrunc_natAbs_lt` applied to `-7` and `2`, so the theorem is not vacuous. -/
private theorem remTrunc_natAbs_lt_witness : (remTrunc (-7) 2).natAbs < (2 : Int).natAbs :=
  remTrunc_natAbs_lt (-7) 2 (by decide)

/-- `remTrunc_sign` applied to `-7` and `2`, so the theorem is not vacuous. -/
private theorem remTrunc_sign_witness : remTrunc (-7) 2 = 0 ∨ (remTrunc (-7) 2).sign = (-7 : Int).sign :=
  remTrunc_sign (-7) 2

/-- `divTrunc_unique` applied to the contract's `-7 / 2 = -3` and `-7 % 2 = -1`, so the theorem is not vacuous. -/
private theorem divTrunc_unique_witness : -3 = divTrunc (-7) 2 ∧ -1 = remTrunc (-7) 2 :=
  divTrunc_unique (-7) 2 (-3) (-1) (by decide) (by decide) (by decide)

/-- `divTrunc_eq_tdiv` applied to `-7` and `2`, so the theorem is not vacuous. -/
private theorem divTrunc_eq_tdiv_witness :
    divTrunc (-7) 2 = (-7 : Int).tdiv 2 ∧ remTrunc (-7) 2 = (-7 : Int).tmod 2 :=
  divTrunc_eq_tdiv (-7) 2

/-- `divTrunc_neg_seven_two`, which takes no argument, as its own witness: the kernel has checked the contract's example. -/
private theorem divTrunc_neg_seven_two_witness : divTrunc (-7) 2 = -3 ∧ remTrunc (-7) 2 = -1 :=
  divTrunc_neg_seven_two

/-- `divTrunc_mem` applied to the least `i64` divided by `-2`, so the theorem is not vacuous. -/
private theorem divTrunc_mem_witness :
    signedMin 64 ≤ divTrunc (signedMin 64) (-2) ∧ divTrunc (signedMin 64) (-2) ≤ signedMax 64 :=
  divTrunc_mem 64 (signedMin 64) (-2) (Int.le_refl _) (by decide) (Or.inr (by decide))

/-- `divTrunc_min_neg_one` applied to `i64`, so the theorem is not vacuous. -/
private theorem divTrunc_min_neg_one_witness : divTrunc (signedMin 64) (-1) = signedMax 64 + 1 :=
  divTrunc_min_neg_one 64

/-- `remTrunc_mem` applied to the least `i64` and the greatest, so the theorem is not vacuous. -/
private theorem remTrunc_mem_witness :
    signedMin 64 ≤ remTrunc (signedMin 64) (signedMax 64) ∧ remTrunc (signedMin 64) (signedMax 64) ≤ signedMax 64 :=
  remTrunc_mem 64 (signedMin 64) (signedMax 64) (Int.le_refl _) (by decide)

/-- `wrapSigned_mem` applied to `i64` and the value past its greatest, so the theorem is not vacuous. -/
private theorem wrapSigned_mem_witness :
    signedMin 64 ≤ wrapSigned 64 (signedMax 64 + 1) ∧ wrapSigned 64 (signedMax 64 + 1) ≤ signedMax 64 :=
  wrapSigned_mem 64 (signedMax 64 + 1)

/-- `wrapSigned_emod` applied to `i32` and the greatest `i64`, so the theorem is not vacuous. -/
private theorem wrapSigned_emod_witness :
    Int.emod (wrapSigned 32 (signedMax 64)) (2 ^ 32) = Int.emod (signedMax 64) (2 ^ 32) :=
  wrapSigned_emod 32 (signedMax 64)

/-- `wrapSigned_eq_self_iff` applied to `i64` and its least value, so the theorem is not vacuous. -/
private theorem wrapSigned_eq_self_iff_witness :
    wrapSigned 64 (signedMin 64) = signedMin 64 ↔ signedMin 64 ≤ signedMin 64 ∧ signedMin 64 ≤ signedMax 64 :=
  wrapSigned_eq_self_iff 64 (by decide) (signedMin 64)

/-- `checkedAdd_eq_ite` applied to the greatest `i64` plus one, so the theorem is not vacuous. -/
private theorem checkedAdd_eq_ite_witness :
    checkedAdd 64 (signedMax 64) 1 =
      if signedMin 64 ≤ signedMax 64 + 1 ∧ signedMax 64 + 1 ≤ signedMax 64 then some (signedMax 64 + 1) else none :=
  checkedAdd_eq_ite 64 (by decide) (signedMax 64) 1 (by decide) (Int.le_refl _) (by decide) (by decide)

/-- `checkedSub_eq_ite` applied to the least `i64` minus one, so the theorem is not vacuous. -/
private theorem checkedSub_eq_ite_witness :
    checkedSub 64 (signedMin 64) 1 =
      if signedMin 64 ≤ signedMin 64 - 1 ∧ signedMin 64 - 1 ≤ signedMax 64 then some (signedMin 64 - 1) else none :=
  checkedSub_eq_ite 64 (by decide) (signedMin 64) 1 (Int.le_refl _) (by decide) (by decide) (by decide)

/-- `checkedMul_eq_ite` applied to the least `i64` times `-1`, so the theorem is not vacuous. -/
private theorem checkedMul_eq_ite_witness :
    checkedMul 64 (signedMin 64) (-1) =
      if signedMin 64 ≤ signedMin 64 * -1 ∧ signedMin 64 * -1 ≤ signedMax 64 then some (signedMin 64 * -1) else none :=
  checkedMul_eq_ite 64 (by decide) (signedMin 64) (-1)

/-- `checkedDiv_eq_ite` applied to the least `i64` divided by `-1`, so the theorem is not vacuous. -/
private theorem checkedDiv_eq_ite_witness :
    checkedDiv 64 (signedMin 64) (-1) =
      if (-1 : Int) ≠ 0 ∧ signedMin 64 ≤ divTrunc (signedMin 64) (-1) ∧ divTrunc (signedMin 64) (-1) ≤ signedMax 64 then
        some (divTrunc (signedMin 64) (-1))
      else
        none :=
  checkedDiv_eq_ite 64 (signedMin 64) (-1) (Int.le_refl _) (by decide)

/-- `checkedRem_eq_ite` applied to the least `i64` and `-1`, where the remainder would be in range and there is none, so the theorem is not vacuous. -/
private theorem checkedRem_eq_ite_witness :
    checkedRem 64 (signedMin 64) (-1) =
      if (-1 : Int) ≠ 0 ∧ signedMin 64 ≤ divTrunc (signedMin 64) (-1) ∧ divTrunc (signedMin 64) (-1) ≤ signedMax 64 then
        some (remTrunc (signedMin 64) (-1))
      else
        none :=
  checkedRem_eq_ite 64 (signedMin 64) (-1) (Int.le_refl _) (by decide)

/-- `satAdd_eq_clamp` applied to the greatest `i64` plus one, so the theorem is not vacuous. -/
private theorem satAdd_eq_clamp_witness : satAdd 64 (signedMax 64) 1 = clampSigned 64 (signedMax 64 + 1) :=
  satAdd_eq_clamp 64 (signedMax 64) 1 (by decide) (Int.le_refl _) (by decide) (by decide)

/-- `satSub_eq_clamp` applied to the least `i64` minus one, so the theorem is not vacuous. -/
private theorem satSub_eq_clamp_witness : satSub 64 (signedMin 64) 1 = clampSigned 64 (signedMin 64 - 1) :=
  satSub_eq_clamp 64 (by decide) (signedMin 64) 1 (Int.le_refl _) (by decide) (by decide) (by decide)

/-- `satMul_eq_clamp` applied to the least `i64` times `-1`, so the theorem is not vacuous. -/
private theorem satMul_eq_clamp_witness : satMul 64 (signedMin 64) (-1) = clampSigned 64 (signedMin 64 * -1) :=
  satMul_eq_clamp 64 (by decide) (signedMin 64) (-1)

/-- `satNeg_eq_clamp` applied to the least `i64`, so the theorem is not vacuous. -/
private theorem satNeg_eq_clamp_witness : satNeg 64 (signedMin 64) = clampSigned 64 (-signedMin 64) :=
  satNeg_eq_clamp 64 (by decide) (signedMin 64) (Int.le_refl _) (by decide)

/-- `satAbs_eq_clamp` applied to the least `i64`, so the theorem is not vacuous. -/
private theorem satAbs_eq_clamp_witness : satAbs 64 (signedMin 64) = clampSigned 64 (signedMin 64).natAbs :=
  satAbs_eq_clamp 64 (signedMin 64) (Int.le_refl _) (by decide)

/-- `satAdd_satSub_exact` applied to `i32` and the bounds of the 31-bit range, so the theorem is not vacuous. -/
private theorem satAdd_satSub_exact_witness :
    satAdd 32 (signedMax 31) (signedMin 31) = signedMax 31 + signedMin 31 ∧
      satSub 32 (signedMax 31) (signedMin 31) = signedMax 31 - signedMin 31 :=
  satAdd_satSub_exact 32 (by decide) (signedMax 31) (signedMin 31) (by decide) (by decide) (by decide) (by decide)

/-- `satMul_double_exact` applied to the least `i32` squared, so the theorem is not vacuous. -/
private theorem satMul_double_exact_witness :
    satMul (2 * 32) (signedMin 32) (signedMin 32) = signedMin 32 * signedMin 32 :=
  satMul_double_exact 32 (by decide) (signedMin 32) (signedMin 32) (Int.le_refl _) (by decide) (Int.le_refl _)
    (by decide)

/-- `sumSat_exact` applied to three `i32` bounds summed on `i64`, so the theorem is not vacuous. -/
private theorem sumSat_exact_witness :
    sumSat 64 [signedMax 32, signedMax 32, signedMin 32] = [signedMax 32, signedMax 32, signedMin 32].sum :=
  sumSat_exact 32 64 (by decide) (by decide) [signedMax 32, signedMax 32, signedMin 32] (by decide) (by decide)

/-- `usub_eq_max` applied to an offset before another, so the theorem is not vacuous. -/
private theorem usub_eq_max_witness : (usub 3 5 : Int) = max 0 ((3 : Int) - (5 : Int)) :=
  usub_eq_max 3 5

/-- `usub_le` applied to an offset past another, so the theorem is not vacuous. -/
private theorem usub_le_witness : usub 5 3 ≤ 5 :=
  usub_le 5 3

end Jlreq.Contract
