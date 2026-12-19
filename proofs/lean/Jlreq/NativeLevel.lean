-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Contract.Int

/-!
# Native weighted ceiling comparison refinement

The typed expressions represent the actual scalar operations of the ceiling predicate.
The source translator must supply the expression from the Rust helper.
The numerator range is an explicit leaf precondition whose preservation by allocator iterations remains separate.
-/

namespace Jlreq.NativeLevel

open Jlreq.Contract

/-- The named native inputs to the weighted ceiling predicate. -/
structure Context where
  /-- The capacity argument, stored in signed i64. -/
  capacity : Int
  /-- The weight argument, stored in signed i32. -/
  weight : Int
  /-- The numerator field, restricted here to the full signed i64 range. -/
  numerator : Int
  /-- The denominator field, with its full signed i128 range. -/
  denominator : Int

/-- The native scalar widths distinguished by the source expression. -/
inductive ScalarType where
  /-- A signed i32 weight or normalization literal. -/
  | i32
  /-- A signed i64 capacity. -/
  | i64
  /-- A signed i128 field, widened value, or product. -/
  | i128

/-- Typed scalar operations, preserving arguments and field identities. -/
inductive Scalar : ScalarType → Type where
  /-- The capacity argument. -/
  | capacity : Scalar .i64
  /-- The weight argument. -/
  | weight : Scalar .i32
  /-- The numerator field. -/
  | numerator : Scalar .i128
  /-- The denominator field. -/
  | denominator : Scalar .i128
  /-- A literal whose i32 range is checked by the source translator. -/
  | literalI32 : Int → Scalar .i32
  /-- Maximum in the i32 carrier. -/
  | max32 : Scalar .i32 → Scalar .i32 → Scalar .i32
  /-- Exact widening of an i64 value. -/
  | widen64 : Scalar .i64 → Scalar .i128
  /-- Exact widening of an i32 value. -/
  | widen32 : Scalar .i32 → Scalar .i128
  /-- Saturating multiplication in the signed i128 carrier. -/
  | satMul : Scalar .i128 → Scalar .i128 → Scalar .i128

/-- Evaluate scalar operations using the existing signed machine multiplication model. -/
def scalarValue {kind : ScalarType} (expression : Scalar kind) (context : Context) : Int :=
  match expression with
  | .capacity => context.capacity
  | .weight => context.weight
  | .numerator => context.numerator
  | .denominator => context.denominator
  | .literalI32 value => value
  | .max32 first second => max (scalarValue first context) (scalarValue second context)
  | .widen64 value => scalarValue value context
  | .widen32 value => scalarValue value context
  | .satMul first second => satMul 128 (scalarValue first context) (scalarValue second context)

/-- The source comparison operator over two i128 expressions. -/
inductive Boolean where
  /-- The actual non-strict ceiling comparison. -/
  | lessEqual : Scalar .i128 → Scalar .i128 → Boolean
  /-- A strict comparison retained for semantic fault controls. -/
  | less : Scalar .i128 → Scalar .i128 → Boolean

/-- Evaluate the actual comparison and its scalar operands. -/
def evaluate (expression : Boolean) (context : Context) : Bool :=
  match expression with
  | .lessEqual first second => decide (scalarValue first context ≤ scalarValue second context)
  | .less first second => decide (scalarValue first context < scalarValue second context)

/-- The full native leaf domain, including negative numerators and signed i128 denominators. -/
def admitted (context : Context) : Prop :=
  signedMin 64 ≤ context.capacity ∧ context.capacity ≤ signedMax 64 ∧
    signedMin 32 ≤ context.weight ∧ context.weight ≤ signedMax 32 ∧
    signedMin 64 ≤ context.numerator ∧ context.numerator ≤ signedMax 64 ∧
    signedMin 128 ≤ context.denominator ∧ context.denominator ≤ signedMax 128

/-- The independent mathematical ceiling predicate without saturation. -/
def expected (context : Context) : Bool :=
  decide (context.capacity * context.denominator ≤ context.numerator * max context.weight 1)

/-- The expression corresponding to the production helper's operations and argument roles. -/
def intendedExpr : Boolean :=
  .lessEqual (.satMul (.widen64 .capacity) .denominator)
    (.satMul .numerator (.widen32 (.max32 .weight (.literalI32 1))))

/-- A threshold below the upper saturation endpoint preserves the non-strict comparison. -/
private theorem clamp_le_iff (value threshold : Int)
    (lower : signedMin 128 ≤ threshold) (upper : threshold < signedMax 128) :
    clampSigned 128 value ≤ threshold ↔ value ≤ threshold := by
  unfold clampSigned
  omega

/-- The normalized weight times a signed i64 numerator lies strictly inside i128. -/
private theorem threshold_bounds (context : Context) (valid : admitted context) :
    signedMin 128 ≤ context.numerator * max context.weight 1 ∧
      context.numerator * max context.weight 1 < signedMax 128 := by
  rcases valid with ⟨_, _, _, weightUpper, numeratorLower, numeratorUpper, _, _⟩
  have nonnegative : 0 ≤ max context.weight 1 := by omega
  have lower := Int.mul_le_mul_of_nonneg_right numeratorLower nonnegative
  have upper := Int.mul_le_mul_of_nonneg_right numeratorUpper nonnegative
  unfold signedMin signedMax at *
  omega

/-- The actual saturated comparison equals the mathematical predicate on every admitted native input. -/
theorem holds_ceiling_exact (context : Context) (valid : admitted context) :
    evaluate intendedExpr context = expected context := by
  have threshold := threshold_bounds context valid
  simp only [evaluate, intendedExpr, scalarValue, expected]
  simp only [satMul_eq_clamp 128 (by decide)]
  simp only [clampSigned_of_mem 128 _ threshold.1 (by omega)]
  simp only [clamp_le_iff _ _ threshold.1 threshold.2]

/-- An exact equality witnesses the inclusive comparison boundary. -/
private theorem holds_ceiling_exact_witness :
    evaluate intendedExpr ⟨1, 1, 1, 1⟩ = expected ⟨1, 1, 1, 1⟩ :=
  holds_ceiling_exact ⟨1, 1, 1, 1⟩ (by simp [admitted, signedMin, signedMax])

/-- A left product beyond i128 MAX witnesses preservation under upper saturation. -/
private theorem holds_ceiling_exact_upper_witness :
    evaluate intendedExpr ⟨signedMax 64, signedMax 32, signedMax 64, signedMax 128⟩ =
      expected ⟨signedMax 64, signedMax 32, signedMax 64, signedMax 128⟩ :=
  holds_ceiling_exact ⟨signedMax 64, signedMax 32, signedMax 64, signedMax 128⟩
    (by simp [admitted, signedMin, signedMax])

/-- A left product below i128 MIN witnesses preservation with a negative numerator. -/
private theorem holds_ceiling_exact_lower_witness :
    evaluate intendedExpr ⟨signedMin 64, signedMax 32, signedMin 64, signedMax 128⟩ =
      expected ⟨signedMin 64, signedMax 32, signedMin 64, signedMax 128⟩ :=
  holds_ceiling_exact ⟨signedMin 64, signedMax 32, signedMin 64, signedMax 128⟩
    (by simp [admitted, signedMin, signedMax])

/-- Both saturation witnesses have mathematical products outside the i128 carrier. -/
private theorem witness_products_overflow :
    signedMax 128 < signedMax 64 * signedMax 128 ∧
      signedMin 64 * signedMax 128 < signedMin 128 := by
  decide

/-- Replacing the inclusive comparison with a strict comparison changes its equality case. -/
private theorem strict_comparison_rejected :
    admitted ⟨1, 1, 1, 1⟩ ∧
      evaluate (.less (.satMul (.widen64 .capacity) .denominator)
        (.satMul .numerator (.widen32 (.max32 .weight (.literalI32 1))))) ⟨1, 1, 1, 1⟩ ≠
        expected ⟨1, 1, 1, 1⟩ := by
  constructor
  · simp [admitted, signedMin, signedMax]
  · simp only [evaluate, scalarValue, expected]
    decide

end Jlreq.NativeLevel
