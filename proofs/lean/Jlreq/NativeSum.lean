-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Native capacity and normalized weight sum refinement

The typed expression language describes the capacity and initial normalized weight sum initializers.
The source translator must generate each expression from its actual Rust initializer.
The machine evaluator records overflow as failure instead of silently assuming mathematical addition.
This module does not establish the remaining allocator loops or their callers.
-/

namespace Jlreq.NativeSum

/-- The scalar types admitted by the sum initializer translations. -/
inductive ScalarType where
  /-- An immutable reference to an i32 weight. -/
  | refI32
  /-- An i32 weight or normalization constant. -/
  | i32
  /-- An immutable reference to an i64 capacity. -/
  | refI64
  /-- An i64 value read through that reference. -/
  | i64
  /-- An i128 value obtained by widening. -/
  | i128

/-- A typed scalar expression in the iterator's bound element. -/
inductive Scalar : ScalarType → Type where
  /-- The weight reference bound by its map closure. -/
  | weight : Scalar .refI32
  /-- Reading the referenced i32 value. -/
  | deref32 : Scalar .refI32 → Scalar .i32
  /-- An i32 literal whose native range is checked by the source translator. -/
  | literalI32 : Int → Scalar .i32
  /-- The maximum of two i32 expressions. -/
  | maxI32 : Scalar .i32 → Scalar .i32 → Scalar .i32
  /-- The exact widening conversion from i32 to i128. -/
  | widen32 : Scalar .i32 → Scalar .i128
  /-- The reference bound by the map closure. -/
  | capacity : Scalar .refI64
  /-- Reading the referenced i64 value. -/
  | deref : Scalar .refI64 → Scalar .i64
  /-- An i64 literal whose native range is checked by the source translator. -/
  | literalI64 : Int → Scalar .i64
  /-- The exact widening conversion from i64 to i128. -/
  | widen : Scalar .i64 → Scalar .i128

/-- Evaluate an admitted scalar expression at one iterator element. -/
def scalarValue {kind : ScalarType} (expression : Scalar kind) (element : Int) : Int :=
  match expression with
  | .weight => element
  | .deref32 reference => scalarValue reference element
  | .literalI32 value => value
  | .maxI32 first second => max (scalarValue first element) (scalarValue second element)
  | .widen32 value => scalarValue value element
  | .capacity => element
  | .deref reference => scalarValue reference element
  | .literalI64 value => value
  | .widen value => scalarValue value element

/-- The source of the immutable iterator, including an empty source for rejection controls. -/
inductive Input where
  /-- Every element of the actual weights parameter. -/
  | weights
  /-- Every element of the actual capacities parameter. -/
  | capacities
  /-- No elements, used to demonstrate a semantically incorrect translation. -/
  | empty

/-- A sum of a typed map over the selected immutable input. -/
structure Expression where
  /-- The iterator's source. -/
  input : Input
  /-- The map closure's i128 result. -/
  element : Scalar .i128

/-- Select the actual parameter named by the iterator without identifying distinct input roles. -/
def selectedInput (input : Input) (capacities weights : List Int) : List Int :=
  match input with
  | .weights => weights
  | .capacities => capacities
  | .empty => []

/-- Supply the capacity parameter while leaving the distinct weights parameter empty. -/
def inputValues (input : Input) (capacities : List Int) : List Int :=
  selectedInput input capacities []

/-- Evaluate the actual mapped expression before summation. -/
def values (expression : Expression) (capacities : List Int) : List Int :=
  (inputValues expression.input capacities).map (scalarValue expression.element)

/-- Supply the weights parameter and evaluate the generated map over its selected input. -/
def weightValues (expression : Expression) (weights : List Int) : List Int :=
  (selectedInput expression.input [] weights).map (scalarValue expression.element)

/-- Evaluate the expression with mathematical integer summation. -/
def mathematical (expression : Expression) (capacities : List Int) : Int :=
  (values expression capacities).sum

/-- Evaluate a weight sum expression with mathematical integer summation. -/
def mathematicalWeights (expression : Expression) (weights : List Int) : Int :=
  (weightValues expression weights).sum

/-- The maximum signed i128 value. -/
def maximum : Int := 170141183460469231731687303715884105727

/-- Whether an integer fits the signed i128 carrier. -/
def fits (value : Int) : Prop := -maximum - 1 ≤ value ∧ value ≤ maximum

/-- Sum from an accumulator, recording any intermediate i128 overflow as failure. -/
def machineFrom : List Int → Int → Option Int
  | [], accumulator => some accumulator
  | value :: rest, accumulator =>
    if -maximum - 1 ≤ accumulator + value ∧ accumulator + value ≤ maximum then
      machineFrom rest (accumulator + value)
    else none

/-- Every accumulator reached by left-to-right summation fits i128. -/
def intermediatesFit : List Int → Int → Prop
  | [], accumulator => fits accumulator
  | value :: rest, accumulator =>
    fits accumulator ∧ intermediatesFit rest (accumulator + value)

/-- Evaluate the generated map and sum with explicit machine addition failure. -/
def machine (expression : Expression) (capacities : List Int) : Option Int :=
  machineFrom (values expression capacities) 0

/-- Evaluate a generated weight map and sum with explicit machine addition failure. -/
def machineWeights (expression : Expression) (weights : List Int) : Option Int :=
  machineFrom (weightValues expression weights) 0

/-- Every signed i64 slice on targets with at most 64-bit usize. -/
def admitted (capacities : List Int) : Prop :=
  capacities.length ≤ 18446744073709551615 ∧
    ∀ capacity ∈ capacities,
      -9223372036854775808 ≤ capacity ∧ capacity ≤ 9223372036854775807

/-- The expression corresponding to widening and summing every capacity. -/
def held : Expression := ⟨.capacities, .widen (.deref .capacity)⟩

/-- The remaining signed i64 count bounds every intermediate accumulator. -/
private theorem machineFrom_exact (capacities : List Int) (accumulator : Int)
    (bounded : ∀ capacity ∈ capacities,
      -9223372036854775808 ≤ capacity ∧ capacity ≤ 9223372036854775807)
    (lower : -maximum - 1 ≤
      accumulator + (capacities.length : Int) * (-9223372036854775808))
    (upper : accumulator + (capacities.length : Int) * 9223372036854775807 ≤ maximum) :
    machineFrom capacities accumulator = some (accumulator + capacities.sum) ∧
      intermediatesFit capacities accumulator := by
  induction capacities generalizing accumulator with
  | nil =>
    have fit : fits accumulator := by
      simp only [List.length_nil, Int.natCast_zero, Int.zero_mul, Int.add_zero] at lower upper
      exact ⟨lower, upper⟩
    simp only [List.sum_nil, Int.add_zero]
    exact ⟨rfl, fit⟩
  | cons capacity rest grown =>
    have first := bounded capacity (by simp)
    have tail : ∀ value ∈ rest,
        -9223372036854775808 ≤ value ∧ value ≤ 9223372036854775807 :=
      fun value member => bounded value (by simp [member])
    simp only [List.length_cons, Int.natCast_add, Int.natCast_one] at lower upper
    have fit : fits accumulator := by
      unfold fits maximum at *
      omega
    have nextFit : fits (accumulator + capacity) := by
      unfold fits maximum at *
      omega
    have next := grown (accumulator + capacity) tail (by omega) (by omega)
    constructor
    · simp only [machineFrom]
      split
      · simpa only [List.sum_cons, Int.add_assoc] using next.1
      · contradiction
    · exact ⟨fit, next.2⟩

/-- The native held expression equals the mathematical capacity total without any intermediate overflow. -/
theorem held_exact (capacities : List Int) (valid : admitted capacities) :
    machine held capacities = some capacities.sum ∧
      mathematical held capacities = capacities.sum ∧
      intermediatesFit (values held capacities) 0 := by
  have count : (capacities.length : Int) ≤ 18446744073709551615 := by
    exact Int.ofNat_le.mpr valid.1
  have exactSum := machineFrom_exact capacities 0 valid.2
    (by unfold maximum; omega) (by unfold maximum; omega)
  have mapped : values held capacities = capacities := by
    simp [values, held, inputValues, selectedInput, scalarValue]
  unfold machine mathematical
  rw [mapped]
  exact ⟨by simpa using exactSum.1, rfl, exactSum.2⟩

/-- A nonempty input witnesses exact accumulation across both signed i64 endpoints. -/
private theorem held_exact_witness :
    machine held [-9223372036854775808, 9223372036854775807] =
        some ([-9223372036854775808, 9223372036854775807] : List Int).sum ∧
      mathematical held [-9223372036854775808, 9223372036854775807] =
        ([-9223372036854775808, 9223372036854775807] : List Int).sum ∧
      intermediatesFit (values held [-9223372036854775808, 9223372036854775807]) 0 :=
  held_exact [-9223372036854775808, 9223372036854775807] (by simp [admitted])

/-- Replacing every input value with zero violates conservation on an admitted nonempty input. -/
theorem zero_map_rejected :
    admitted [1] ∧
      machine ⟨.capacities, .widen (.literalI64 0)⟩ [1] ≠ some ([1] : List Int).sum := by
  simp [admitted, machine, values, inputValues, selectedInput, scalarValue, machineFrom, maximum]

/-- The zero-map control computes a different total on one positive capacity. -/
private theorem zero_map_rejected_witness :
    admitted [1] ∧
      machine ⟨.capacities, .widen (.literalI64 0)⟩ [1] ≠ some ([1] : List Int).sum :=
  zero_map_rejected

/-- Every signed i32 weight slice on targets with at most 64-bit usize. -/
def weightsAdmitted (weights : List Int) : Prop :=
  weights.length ≤ 18446744073709551615 ∧
    ∀ weight ∈ weights, -2147483648 ≤ weight ∧ weight ≤ 2147483647

/-- The independent mathematical normalization of the original weights. -/
def normalizedWeights (weights : List Int) : List Int :=
  weights.map (fun weight => max weight 1)

/-- The typed expression corresponding to the source's initial denominator. -/
def normalizedWeightsExpr : Expression :=
  ⟨.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 1))⟩

/-- Normalized native weights lie in the already proved signed i64 sum domain. -/
private theorem normalized_admitted (weights : List Int) (valid : weightsAdmitted weights) :
    admitted (normalizedWeights weights) := by
  constructor
  · simpa [normalizedWeights] using valid.1
  · intro value member
    change value ∈ weights.map (fun weight => max weight 1) at member
    obtain ⟨weight, inWeights, rfl⟩ := List.mem_map.mp member
    have bound := valid.2 weight inWeights
    omega

/-- Normalization contributes between one and i32 MAX per input weight. -/
private theorem normalized_bounds (weights : List Int)
    (bounded : ∀ weight ∈ weights, -2147483648 ≤ weight ∧ weight ≤ 2147483647) :
    (weights.length : Int) ≤ (normalizedWeights weights).sum ∧
      (normalizedWeights weights).sum ≤ (weights.length : Int) * 2147483647 := by
  induction weights with
  | nil => simp [normalizedWeights]
  | cons weight rest grown =>
    have first := bounded weight (by simp)
    have tail := grown (fun value member => bounded value (by simp [member]))
    simp only [normalizedWeights, List.map_cons, List.sum_cons, List.length_cons,
      Int.natCast_add, Int.natCast_one] at *
    omega

/-- The actual normalized weight expression sums exactly with every intermediate inside i128. -/
theorem denominator_exact (weights : List Int) (valid : weightsAdmitted weights) :
    machineWeights normalizedWeightsExpr weights = some (normalizedWeights weights).sum ∧
      mathematicalWeights normalizedWeightsExpr weights = (normalizedWeights weights).sum ∧
      intermediatesFit (weightValues normalizedWeightsExpr weights) 0 := by
  have exactSum := held_exact (normalizedWeights weights) (normalized_admitted weights valid)
  have capacityMap : values held (normalizedWeights weights) = normalizedWeights weights := by
    simp [values, held, inputValues, selectedInput, scalarValue]
  have weightMap : weightValues normalizedWeightsExpr weights = normalizedWeights weights := by
    simp [weightValues, normalizedWeightsExpr, selectedInput, scalarValue, normalizedWeights]
  unfold machine at exactSum
  rw [capacityMap] at exactSum
  unfold machineWeights mathematicalWeights
  rw [weightMap]
  exact ⟨exactSum.1, rfl, exactSum.2.2⟩

/-- The initial denominator is bounded by the slice length and is zero precisely for an empty slice. -/
theorem denominator_bounds (weights : List Int) (valid : weightsAdmitted weights) :
    (weights.length : Int) ≤ mathematicalWeights normalizedWeightsExpr weights ∧
      mathematicalWeights normalizedWeightsExpr weights ≤ (weights.length : Int) * 2147483647 ∧
      mathematicalWeights normalizedWeightsExpr weights < 2 ^ 95 ∧
      (mathematicalWeights normalizedWeightsExpr weights = 0 ↔ weights = []) := by
  have bounds := normalized_bounds weights valid.2
  have count : (weights.length : Int) ≤ 18446744073709551615 :=
    Int.ofNat_le.mpr valid.1
  rw [(denominator_exact weights valid).2.1]
  refine ⟨bounds.1, bounds.2, ?_, ?_⟩
  · omega
  · constructor
    · intro zero
      cases weights with
      | nil => rfl
      | cons weight rest => simp only [List.length_cons, Int.natCast_add, Int.natCast_one] at bounds; omega
    · intro empty
      subst weights
      simp [normalizedWeights]

/-- Negative, zero, and maximum weights jointly witness the exact denominator contract. -/
private theorem denominator_exact_witness :
    machineWeights normalizedWeightsExpr [-2147483648, 0, 2147483647] =
        some (normalizedWeights [-2147483648, 0, 2147483647]).sum ∧
      mathematicalWeights normalizedWeightsExpr [-2147483648, 0, 2147483647] =
        (normalizedWeights [-2147483648, 0, 2147483647]).sum ∧
      intermediatesFit (weightValues normalizedWeightsExpr [-2147483648, 0, 2147483647]) 0 :=
  denominator_exact [-2147483648, 0, 2147483647] (by simp [weightsAdmitted])

/-- A mixed signed slice witnesses the denominator bounds and its nonempty zero exclusion. -/
private theorem denominator_bounds_witness :
    ([-2147483648, 0, 2147483647].length : Int) ≤
        mathematicalWeights normalizedWeightsExpr [-2147483648, 0, 2147483647] ∧
      mathematicalWeights normalizedWeightsExpr [-2147483648, 0, 2147483647] ≤
        ([-2147483648, 0, 2147483647].length : Int) * 2147483647 ∧
      mathematicalWeights normalizedWeightsExpr [-2147483648, 0, 2147483647] < 2 ^ 95 ∧
      (mathematicalWeights normalizedWeightsExpr [-2147483648, 0, 2147483647] = 0 ↔
        [-2147483648, 0, 2147483647] = []) :=
  denominator_bounds [-2147483648, 0, 2147483647] (by simp [weightsAdmitted])

/-- Zero normalization changes the denominator on an admitted zero weight. -/
private theorem zero_normalization_rejected :
    weightsAdmitted [0] ∧
      machineWeights ⟨.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 0))⟩ [0] ≠
        some (normalizedWeights [0]).sum := by
  simp [weightsAdmitted, machineWeights, weightValues, selectedInput, scalarValue,
    normalizedWeights, machineFrom, maximum]
  omega

/-- Selecting capacities does not silently substitute the weights parameter. -/
private theorem wrong_weight_input_rejected :
    machineWeights held [0] ≠ some (normalizedWeights [0]).sum := by
  simp [machineWeights, weightValues, held, selectedInput, normalizedWeights, machineFrom]
  omega

end Jlreq.NativeSum
