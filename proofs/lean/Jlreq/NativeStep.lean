-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Distribute
import Jlreq.NativeLevel

/-!
# One native weighted allocation transition

The expression describes the classification fold and the following state construction.
The input retains signed weights and the actual zip order.
The invariant is a precondition for one transition, not a claim that every caller establishes it.
-/

namespace Jlreq.NativeStep

open Jlreq.Contract

/-- The current level and its original unnormalized input slices. -/
structure Context where
  /-- The unchanged target amount. -/
  target : Nat
  /-- The current nonnegative numerator. -/
  numerator : Nat
  /-- The current nonnegative denominator. -/
  denominator : Nat
  /-- The original signed i32 weights. -/
  weights : List Int
  /-- The original nonnegative i64 capacities. -/
  capacities : List Int

/-- The native signed fields produced by state construction. -/
structure State where
  /-- The emitted target field. -/
  target : Int
  /-- The emitted numerator field. -/
  numerator : Int
  /-- The emitted denominator field. -/
  denominator : Int

/-- Scalar expressions inside the source fold closure. -/
inductive FoldScalar where
  /-- The current full-capacity accumulator. -/
  | full
  /-- The current open-weight accumulator. -/
  | open
  /-- An explicitly typed source literal. -/
  | literalI128 : Int → FoldScalar
  /-- A native expression in the current raw site and level. -/
  | siteScalar : Jlreq.NativeLevel.Scalar .i128 → FoldScalar
  /-- Signed i128 saturating addition. -/
  | satAdd : FoldScalar → FoldScalar → FoldScalar
  /-- Signed i128 saturating subtraction, retained for fault controls. -/
  | satSub : FoldScalar → FoldScalar → FoldScalar

/-- Scalar expressions in the state construction after the fold. -/
inductive SettleScalar where
  /-- The original target amount. -/
  | target
  /-- The fold's full-capacity total. -/
  | full
  /-- The fold's open-weight total. -/
  | open
  /-- An explicitly typed source literal. -/
  | literalI128 : Int → SettleScalar
  /-- Signed i128 saturating addition. -/
  | satAdd : SettleScalar → SettleScalar → SettleScalar
  /-- Signed i128 saturating subtraction. -/
  | satSub : SettleScalar → SettleScalar → SettleScalar

/-- The complete source-derived fold and following state constructor. -/
structure Expression where
  /-- The actual initial accumulator pair. -/
  seed : Int × Int
  /-- The comparison evaluated for each zipped raw site. -/
  condition : Jlreq.NativeLevel.Boolean
  /-- Both accumulator expressions in the full branch. -/
  whenFull : FoldScalar × FoldScalar
  /-- Both accumulator expressions in the open branch. -/
  whenOpen : FoldScalar × FoldScalar
  /-- The source target field expression. -/
  target : SettleScalar
  /-- The source numerator field expression. -/
  numerator : SettleScalar
  /-- The source denominator field expression. -/
  denominator : SettleScalar

/-- Bind the raw weight and capacity to their distinct scalar input roles. -/
def siteContext (context : Context) (site : Int × Int) : Jlreq.NativeLevel.Context :=
  ⟨site.2, site.1, context.numerator, context.denominator⟩

/-- Evaluate a fold scalar with the current accumulator and raw site. -/
def foldValue (context : Context) (site : Int × Int) (accumulator : Int × Int) : FoldScalar → Int
  | .full => accumulator.1
  | .open => accumulator.2
  | .literalI128 value => value
  | .siteScalar expression => Jlreq.NativeLevel.scalarValue expression (siteContext context site)
  | .satAdd first second => satAdd 128 (foldValue context site accumulator first)
      (foldValue context site accumulator second)
  | .satSub first second => satSub 128 (foldValue context site accumulator first)
      (foldValue context site accumulator second)

/-- Evaluate one actual branch, preserving both old accumulator values during its construction. -/
def foldUpdate (expression : Expression) (context : Context)
    (accumulator : Int × Int) (site : Int × Int) : Int × Int :=
  let branch := if Jlreq.NativeLevel.evaluate expression.condition (siteContext context site)
    then expression.whenFull else expression.whenOpen
  (foldValue context site accumulator branch.1, foldValue context site accumulator branch.2)

/-- Evaluate the signed state-construction arithmetic. -/
def settleValue (context : Context) (totals : Int × Int) : SettleScalar → Int
  | .target => context.target
  | .full => totals.1
  | .open => totals.2
  | .literalI128 value => value
  | .satAdd first second => satAdd 128 (settleValue context totals first) (settleValue context totals second)
  | .satSub first second => satSub 128 (settleValue context totals first) (settleValue context totals second)

/-- Evaluate the actual minimum-length zip and left fold before constructing all three fields. -/
def evaluate (expression : Expression) (context : Context) : State :=
  let totals := (context.weights.zip context.capacities).foldl (foldUpdate expression context) expression.seed
  ⟨settleValue context totals expression.target, settleValue context totals expression.numerator,
    settleValue context totals expression.denominator⟩

/-- Normalize one actual raw site into the mathematical room domain. -/
def room (site : Int × Int) : Jlreq.Distribute.Room :=
  ⟨(max site.1 1).toNat, site.2.toNat⟩

/-- The mathematical rooms corresponding to the actual zipped inputs. -/
def rooms (context : Context) : List Jlreq.Distribute.Room :=
  (context.weights.zip context.capacities).map room

/-- The independent mathematical state transition. -/
def expected (context : Context) : State :=
  let result := Jlreq.Distribute.levelStep context.target (rooms context) context.numerator context.denominator
  ⟨context.target, result.1, result.2⟩

/-- Carry the produced fields into the next level while retaining the original input slices. -/
def next (context : Context) (state : State) : Context :=
  { context with
    target := state.target.toNat
    numerator := state.numerator.toNat
    denominator := state.denominator.toNat }

/-- Native input ranges and the mathematical level invariant required for one iteration. -/
def admitted (context : Context) : Prop :=
  context.weights.length = context.capacities.length ∧
    context.weights.length ≤ 18446744073709551615 ∧
    (∀ weight ∈ context.weights, -2147483648 ≤ weight ∧ weight ≤ 2147483647) ∧
    (∀ capacity ∈ context.capacities, 0 ≤ capacity ∧ capacity ≤ 9223372036854775807) ∧
    context.target ≤ 9223372036854775807 ∧ context.numerator ≤ 9223372036854775807 ∧
    context.denominator ≤ 170141183460469231731687303715884105727 ∧
    Jlreq.Distribute.levelBelow context.target (rooms context) context.numerator context.denominator

/-- The exact operations performed by the production fold and settled-state constructor. -/
def intendedExpr : Expression :=
  ⟨(0, 0), Jlreq.NativeLevel.intendedExpr,
    (.satAdd .full (.siteScalar (.widen64 .capacity)), .open),
    (.full, .satAdd .open (.siteScalar (.widen32 (.max32 .weight (.literalI32 1))))),
    .target, .satSub .target .full, .open⟩

/-- The source ranges for one raw zipped site. -/
private def siteAdmitted (site : Int × Int) : Prop :=
  -2147483648 ≤ site.1 ∧ site.1 ≤ 2147483647 ∧
    0 ≤ site.2 ∧ site.2 ≤ 9223372036854775807

/-- The normalized site's integer values retain the actual nonnegative capacity and normalized weight. -/
private theorem room_values (site : Int × Int) (valid : siteAdmitted site) :
    ((room site).ceiling : Int) = site.2 ∧ ((room site).weight : Int) = max site.1 1 := by
  dsimp only [room]
  rcases valid with ⟨_, _, nonnegative, _⟩
  omega

/-- Each normalized room has a positive weight bounded by i32 MAX and a native nonnegative capacity. -/
private theorem room_bounds (site : Int × Int) (valid : siteAdmitted site) :
    0 < (room site).weight ∧ (room site).weight ≤ 2147483647 ∧
      (room site).ceiling ≤ 9223372036854775807 := by
  have values := room_values site valid
  rcases valid with ⟨_, upper, _, capacityUpper⟩
  omega

/-- The verified scalar comparison agrees with the mathematical room classifier. -/
private theorem classification_exact (context : Context) (site : Int × Int)
    (valid : siteAdmitted site) (numerator : context.numerator ≤ 9223372036854775807)
    (denominator : context.denominator ≤ 170141183460469231731687303715884105727) :
    Jlreq.NativeLevel.evaluate Jlreq.NativeLevel.intendedExpr (siteContext context site) =
      Jlreq.Distribute.full context.numerator context.denominator (room site) := by
  have scalarAdmitted : Jlreq.NativeLevel.admitted (siteContext context site) := by
    simp only [Jlreq.NativeLevel.admitted, siteContext, signedMin, signedMax]
    rcases valid with ⟨wl, wu, cl, cu⟩
    omega
  have values := room_values site valid
  rw [Jlreq.NativeLevel.holds_ceiling_exact _ scalarAdmitted]
  dsimp only [Jlreq.NativeLevel.expected, Jlreq.Distribute.full, siteContext]
  simp only [← values.1, ← values.2, ← Int.natCast_mul, Int.ofNat_le]

/-- The mathematical branch totals for a remaining suffix of raw sites. -/
private def totals (context : Context) (sites : List (Int × Int)) : Nat × Nat :=
  (((sites.map room).filter (Jlreq.Distribute.full context.numerator context.denominator)).map
      (·.ceiling) |>.sum,
    ((sites.map room).filter (fun item => !Jlreq.Distribute.full context.numerator context.denominator item)).map
      (·.weight) |>.sum)

/-- A nonnegative bounded addition is the actual native saturating addition. -/
private theorem add_exact (a b : Nat)
    (bound : a + b ≤ 170141183460469231731687303715884105727) :
    satAdd 128 (a : Int) (b : Int) = ((a + b : Nat) : Int) := by
  have lo : signedMin 128 = -170141183460469231731687303715884105728 := by decide
  have hi : signedMax 128 = 170141183460469231731687303715884105727 := by decide
  rw [satAdd_eq_clamp 128 _ _ (by omega) (by omega) (by omega) (by omega)]
  rw [clampSigned_of_mem _ _ (by omega) (by omega)]
  simp

/-- The actual fold preserves exact branch totals and cannot saturate under its remaining-length budgets. -/
private theorem fold_exact (context : Context)
    (numerator : context.numerator ≤ 9223372036854775807)
    (denominator : context.denominator ≤ 170141183460469231731687303715884105727)
    (sites : List (Int × Int)) (valid : ∀ site ∈ sites, siteAdmitted site)
    (a b : Nat)
    (capacityBudget : a + sites.length * 9223372036854775807 ≤ 170141183460469231731687303715884105727)
    (weightBudget : b + sites.length * 2147483647 ≤ 170141183460469231731687303715884105727) :
    sites.foldl (foldUpdate intendedExpr context) ((a : Int), (b : Int)) =
      (((a + (totals context sites).1 : Nat) : Int), ((b + (totals context sites).2 : Nat) : Int)) := by
  induction sites generalizing a b with
  | nil => simp [totals]
  | cons site rest induction =>
    have siteValid := valid site (by simp)
    have bounds := room_bounds site siteValid
    have values := room_values site siteValid
    have restValid : ∀ site ∈ rest, siteAdmitted site := by
      intro item member
      exact valid item (by simp [member])
    have classification := classification_exact context site siteValid numerator denominator
    simp only [List.length_cons] at capacityBudget weightBudget
    cases branch : Jlreq.Distribute.full context.numerator context.denominator (room site) with
    | false =>
      have selected : Jlreq.NativeLevel.evaluate intendedExpr.condition (siteContext context site) = false :=
        classification.trans branch
      have update : foldUpdate intendedExpr context ((a : Int), (b : Int)) site =
          ((a : Int), ((b + (room site).weight : Nat) : Int)) := by
        simp only [foldUpdate, selected, Bool.false_eq_true, ↓reduceIte]
        dsimp only [intendedExpr, foldValue, Jlreq.NativeLevel.scalarValue, siteContext]
        rw [← values.2]
        exact congrArg (fun value => ((a : Int), value)) (add_exact b (room site).weight (by omega))
      have cb : a + rest.length * 9223372036854775807 ≤ 170141183460469231731687303715884105727 := by
        exact Nat.le_trans (Nat.add_le_add_left (Nat.mul_le_mul_right _ (Nat.le_succ _)) a) capacityBudget
      have wb : b + (room site).weight + rest.length * 2147483647 ≤ 170141183460469231731687303715884105727 := by omega
      simp only [List.foldl_cons]
      rw [update, induction restValid a (b + (room site).weight) cb wb]
      simp [totals, branch, Nat.add_assoc]
    | true =>
      have selected : Jlreq.NativeLevel.evaluate intendedExpr.condition (siteContext context site) = true :=
        classification.trans branch
      have update : foldUpdate intendedExpr context ((a : Int), (b : Int)) site =
          (((a + (room site).ceiling : Nat) : Int), (b : Int)) := by
        simp only [foldUpdate, selected, ↓reduceIte]
        dsimp only [intendedExpr, foldValue, Jlreq.NativeLevel.scalarValue, siteContext]
        rw [← values.1]
        exact congrArg (fun value => (value, (b : Int))) (add_exact a (room site).ceiling (by omega))
      have cb : a + (room site).ceiling + rest.length * 9223372036854775807 ≤ 170141183460469231731687303715884105727 := by omega
      have wb : b + rest.length * 2147483647 ≤ 170141183460469231731687303715884105727 := by
        exact Nat.le_trans (Nat.add_le_add_left (Nat.mul_le_mul_right _ (Nat.le_succ _)) b) weightBudget
      simp only [List.foldl_cons]
      rw [update, induction restValid (a + (room site).ceiling) b cb wb]
      simp [totals, branch, Nat.add_assoc]

/-- The open branch total has the native slice-length bound independently of classification. -/
private theorem open_bound (context : Context) (sites : List (Int × Int))
    (valid : ∀ site ∈ sites, siteAdmitted site) :
    (totals context sites).2 ≤ sites.length * 2147483647 := by
  induction sites with
  | nil => simp [totals]
  | cons site rest induction =>
    have bounds := room_bounds site (valid site (by simp))
    have tail := induction (by intro item member; exact valid item (by simp [member]))
    cases branch : Jlreq.Distribute.full context.numerator context.denominator (room site) with
    | false =>
      simp [totals, branch] at tail ⊢
      calc
        _ ≤ 2147483647 + rest.length * 2147483647 := Nat.add_le_add bounds.2.1 tail
        _ = (rest.length + 1) * 2147483647 := by rw [Nat.add_mul]; simp [Nat.add_comm]
    | true =>
      simp [totals, branch] at tail ⊢
      exact Nat.le_trans tail (Nat.mul_le_mul_right _ (Nat.le_succ _))

/-- Native validity is preserved by selecting a pair from the actual zip. -/
private theorem zipped_valid (context : Context) (valid : admitted context) :
    ∀ site ∈ context.weights.zip context.capacities, siteAdmitted site := by
  intro site member
  have members := List.of_mem_zip member
  have weight := valid.2.2.1 site.1 members.1
  have capacity := valid.2.2.2.1 site.2 members.2
  exact ⟨weight.1, weight.2, capacity.1, capacity.2⟩

/-- Every room selected from the actual input has positive normalized weight. -/
private theorem rooms_positive (context : Context) (valid : admitted context) :
    ∀ item ∈ rooms context, 0 < item.weight := by
  intro item member
  obtain ⟨site, source, equality⟩ := List.mem_map.mp member
  subst item
  exact (room_bounds site (zipped_valid context valid site source)).1

/-- Subtracting the classified full total is exact once the invariant proves it does not exceed target. -/
private theorem subtract_exact (target full : Nat)
    (targetBound : target ≤ 9223372036854775807) (fullBound : full ≤ target) :
    satSub 128 (target : Int) (full : Int) = ((target - full : Nat) : Int) := by
  have lo : signedMin 128 = -170141183460469231731687303715884105728 := by decide
  have hi : signedMax 128 = 170141183460469231731687303715884105727 := by decide
  rw [satSub_eq_clamp 128 (by decide) _ _ (by omega) (by omega) (by omega) (by omega)]
  rw [clampSigned_of_mem _ _ (by omega) (by omega)]
  omega

/-- The actual branch fold and state constructor equal the independent mathematical step. -/
private theorem evaluate_exact (context : Context) (valid : admitted context) :
    evaluate intendedExpr context = expected context := by
  have lengthBound : (context.weights.zip context.capacities).length ≤ 18446744073709551615 := by
    simp only [List.length_zip]
    exact Nat.le_trans (Nat.min_le_left _ _) valid.2.1
  have folded := fold_exact context valid.2.2.2.2.2.1 valid.2.2.2.2.2.2.1
    (context.weights.zip context.capacities) (zipped_valid context valid) 0 0 (by omega) (by omega)
  simp only [Nat.zero_add, Int.natCast_zero] at folded
  have stepBounds := Jlreq.Distribute.level_step_bounded context.target (rooms context)
    (rooms_positive context valid) context.numerator context.denominator valid.2.2.2.2.2.2.2
  have fullBound : (totals context (context.weights.zip context.capacities)).1 ≤ context.target :=
    stepBounds.1
  have subtraction := subtract_exact context.target _ valid.2.2.2.2.1 fullBound
  unfold evaluate
  change (let result := (context.weights.zip context.capacities).foldl (foldUpdate intendedExpr context) (0, 0)
    ; State.mk context.target (satSub 128 context.target result.1) result.2) = expected context
  rw [folded]
  dsimp only
  rw [subtraction]
  rfl

/-- The source-derived iteration equals the mathematical step and preserves the complete admitted invariant. -/
theorem step_exact_preserves (context : Context) (valid : admitted context) :
    evaluate intendedExpr context = expected context ∧
      admitted (next context (evaluate intendedExpr context)) := by
  have equality := evaluate_exact context valid
  refine ⟨equality, ?_⟩
  rw [equality]
  have bounds := Jlreq.Distribute.level_step_bounded context.target (rooms context)
    (rooms_positive context valid) context.numerator context.denominator valid.2.2.2.2.2.2.2
  have openBound := open_bound context (context.weights.zip context.capacities) (zipped_valid context valid)
  have lengthBound : (context.weights.zip context.capacities).length ≤ 18446744073709551615 := by
    simp only [List.length_zip]
    exact Nat.le_trans (Nat.min_le_left _ _) valid.2.1
  have denominatorBound :
      (Jlreq.Distribute.levelStep context.target (rooms context) context.numerator context.denominator).2 ≤
        170141183460469231731687303715884105727 := by
    change (totals context (context.weights.zip context.capacities)).2 ≤ _
    omega
  simp only [next, expected, Int.toNat_natCast, admitted]
  exact ⟨valid.1, valid.2.1, valid.2.2.1, valid.2.2.2.1, valid.2.2.2.2.1,
    Nat.le_trans bounds.2.2.1 valid.2.2.2.2.1, denominatorBound, bounds.2.2.2⟩

/-- The nonempty mixed full/open state establishes the invariant independently. -/
private theorem mixed_admitted : admitted ⟨4, 4, 2, [1, 1], [1, 5]⟩ := by
  refine ⟨rfl, by decide, ?_, ?_, by decide, by decide, by decide, ?_⟩
  · simp
  · simp
  · change min (1 * 2) (4 * 1) + (min (5 * 2) (4 * 1) + 0) ≤ 4 * 2 ∧
      (2 = 0 → 1 + (5 + 0) ≤ 4)
    decide

/-- The zero-denominator boundary establishes the invariant with all capacity held. -/
private theorem zero_admitted : admitted ⟨6, 0, 0, [-1, 0], [1, 5]⟩ := by
  refine ⟨rfl, by decide, ?_, ?_, by decide, by decide, by decide, ?_⟩
  · simp
  · simp
  · change min (1 * 0) (0 * 1) + (min (5 * 0) (0 * 1) + 0) ≤ 6 * 0 ∧
      (0 = 0 → 1 + (5 + 0) ≤ 6)
    decide

/-- The nonzero-denominator all-full boundary establishes the invariant independently. -/
private theorem full_admitted : admitted ⟨6, 6, 1, [1, 1], [1, 5]⟩ := by
  refine ⟨rfl, by decide, ?_, ?_, by decide, by decide, by decide, ?_⟩
  · simp
  · simp
  · change min (1 * 1) (6 * 1) + (min (5 * 1) (6 * 1) + 0) ≤ 6 * 1 ∧
      (1 = 0 → 1 + (5 + 0) ≤ 6)
    decide

/-- The checked transition applies to a nonempty mixture of full and open sites. -/
private theorem step_exact_preserves_witness :
    evaluate intendedExpr ⟨4, 4, 2, [1, 1], [1, 5]⟩ = expected ⟨4, 4, 2, [1, 1], [1, 5]⟩ ∧
      admitted (next ⟨4, 4, 2, [1, 1], [1, 5]⟩ (evaluate intendedExpr ⟨4, 4, 2, [1, 1], [1, 5]⟩)) :=
  step_exact_preserves ⟨4, 4, 2, [1, 1], [1, 5]⟩ mixed_admitted

/-- The checked transition also applies at zero denominator with negative and zero raw weights. -/
private theorem step_exact_preserves_zero_witness :
    evaluate intendedExpr ⟨6, 0, 0, [-1, 0], [1, 5]⟩ = expected ⟨6, 0, 0, [-1, 0], [1, 5]⟩ ∧
      admitted (next ⟨6, 0, 0, [-1, 0], [1, 5]⟩ (evaluate intendedExpr ⟨6, 0, 0, [-1, 0], [1, 5]⟩)) :=
  step_exact_preserves ⟨6, 0, 0, [-1, 0], [1, 5]⟩ zero_admitted

/-- The checked transition reaches zero numerator and denominator when every site is full. -/
private theorem step_exact_preserves_full_witness :
    evaluate intendedExpr ⟨6, 6, 1, [1, 1], [1, 5]⟩ = expected ⟨6, 6, 1, [1, 1], [1, 5]⟩ ∧
      admitted (next ⟨6, 6, 1, [1, 1], [1, 5]⟩ (evaluate intendedExpr ⟨6, 6, 1, [1, 1], [1, 5]⟩)) :=
  step_exact_preserves ⟨6, 6, 1, [1, 1], [1, 5]⟩ full_admitted

/-- Replacing the full branch addition with subtraction changes the actual evaluated result. -/
private theorem subtraction_fault_detected :
    (evaluate { intendedExpr with whenFull := (.satSub .full (.siteScalar (.widen64 .capacity)), .open) }
      ⟨4, 4, 2, [1, 1], [1, 5]⟩).numerator ≠
        (expected ⟨4, 4, 2, [1, 1], [1, 5]⟩).numerator := by
  decide

end Jlreq.NativeStep
