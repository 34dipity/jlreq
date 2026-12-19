-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.RegularWork

/-!
# Costs of measured lines

A missing width consumes the full overrun allowance.
Each engine combines a rounded shortfall with charges for the chosen boundary.
The two searches use the same widths even when the final line carries a widow penalty.
-/

namespace Jlreq.Wire

/-- OCaml checks the remaining room before adding two nonnegative fees. -/
def feeSum (a b : Nat) : Nat :=
  if (a : Int) > (lineCeiling : Int) - b then lineCeiling else a + b

/-- The signed guard stops at the same ceiling as the common sum. -/
theorem fee_sum (a b : Nat) : feeSum a b = lineSum .ocaml a b := by
  rw [line_sum]
  unfold feeSum
  split <;> omega

/-- A unit over the remaining room reaches the ceiling. -/
private theorem fee_sum_witness : feeSum 4 (lineCeiling - 3) = lineSum .ocaml 4 (lineCeiling - 3) :=
  fee_sum 4 (lineCeiling - 3)

/-- Rust saturates a machine product and OCaml checks the quotient before multiplication.
The remaining bounded products use exact integers. -/
def lineProduct (reader : SavedReader) (a b : Nat) : Nat :=
  match reader with
  | .rust => min (min (a * b) 18446744073709551615) lineCeiling
  | .ocaml => if b ≠ 0 ∧ a > lineCeiling / b then lineCeiling else a * b
  | _ => min (a * b) lineCeiling

/-- Both machine guards preserve the product up to the protocol limit. -/
theorem line_product (reader : SavedReader) (a b : Nat) :
    lineProduct reader a b = min (a * b) lineCeiling := by
  cases reader <;> try rfl
  · simp [lineProduct,lineCeiling]
  · by_cases zero : b = 0
    · simp [zero,lineProduct]
    have safe := Nat.le_div_iff_mul_le (x := a) (y := lineCeiling) (k := b) (by omega)
    simp only [lineProduct,zero,ne_eq,not_false_eq_true,true_and]
    split <;> omega

/-- The example product exceeds even the unsigned machine bound. -/
private theorem line_product_witness :
    lineProduct .ocaml lineCeiling 8 = min (lineCeiling * 8) lineCeiling :=
  line_product .ocaml lineCeiling 8

/-- A count outside the unsigned range still contributes nothing at a zero rate. -/
def feeRepeat (count rate : Nat) : Nat :=
  if count ≤ 18446744073709551615 then lineProduct .rust count rate
  else if rate = 0 then 0 else lineCeiling

/-- The conversion fallback preserves the bounded product. -/
theorem fee_repeat (count rate : Nat) :
    feeRepeat count rate = min (count * rate) lineCeiling := by
  unfold feeRepeat
  split
  · exact line_product _ _ _
  split
  · rename_i zero
    simp [zero]
  · have lower : count * 1 ≤ count * rate := Nat.mul_le_mul_left _ (by omega)
    unfold lineCeiling
    omega

/-- The first count beyond the unsigned range reaches the fallback. -/
private theorem fee_repeat_witness :
    feeRepeat 18446744073709551616 51840000 = min (18446744073709551616 * 51840000) lineCeiling :=
  fee_repeat 18446744073709551616 51840000

/-- Rust subtracts the reduced width in signed 64-bit units.
An unmeasurable tab uses the largest signed width. -/
def feeDelta (available : Nat) (width : Option Int) : Int :=
  max (-9223372036854775808) (min 9223372036854775807
    ((available : Int) - width.getD 9223372036854775807))

/-- A missing width ranks with an overrun at the component ceiling. -/
def exactOverrun (available : Nat) (width : Option Int) : Nat :=
  match width with
  | none => lineCeiling
  | some width => min (width - available).toNat lineCeiling

/-- Rust branches on conversion to an unsigned delta.
OCaml tests the sentinel before measuring the excess. -/
def componentOverrun (reader : SavedReader) (available : Nat) (width : Option Int) : Nat :=
  match reader with
  | .rust =>
    let delta := feeDelta available width
    if 0 ≤ delta then 0 else min delta.natAbs lineCeiling
  | .ocaml =>
    let value := width.getD 9223372036854775807
    if value = 9223372036854775807 then lineCeiling
    else if value ≤ available then 0 else min (value - available).toNat lineCeiling
  | .haskell =>
    match width with
    | none => min (2^62) lineCeiling
    | some value => min (max 0 (value - available)).toNat lineCeiling
  | .racket =>
    match width with
    | none => lineCeiling
    | some value => if value ≤ available then 0 else min (value - available).toNat lineCeiling
  | .spec => exactOverrun available width

/-- Signed saturation and both encodings of measurement failure preserve the first component. -/
theorem component_overrun (reader : SavedReader) (available : Nat) (width : Option Int)
    (fit : available ≤ 2147483647) :
    componentOverrun reader available width = exactOverrun available width := by
  cases reader <;> cases width <;>
    simp only [componentOverrun,exactOverrun,lineCeiling,Option.getD] <;>
    try rfl
  all_goals repeat' split
  all_goals first | omega | (simp only [feeDelta,Option.getD] at * <;> omega)

/-- A missing width at the largest legal measure uses the Rust sentinel. -/
private theorem component_overrun_witness :
    componentOverrun .rust 2147483647 none = exactOverrun 2147483647 none :=
  component_overrun .rust 2147483647 none (by decide)

/-- The normalized shortfall stops at one thousand ems. -/
def shortUnits (available : Nat) (width : Option Int) (em : Nat) : Nat :=
  match width with
  | none => 0
  | some width => min (available - width).toNat (1000 * em)

/-- The clipped difference and the missing-width sentinel give the exact bounded miss. -/
theorem short_units (available : Nat) (width : Option Int) (em : Nat)
    (fit : available ≤ 2147483647) (small : em ≤ 2147483647) :
    min (feeDelta available width).toNat (em * 1000) = shortUnits available width em := by
  cases width <;> simp only [feeDelta,shortUnits,Option.getD] <;> omega

/-- The smallest signed width reaches the shortfall ceiling. -/
private theorem short_units_witness :
    min (feeDelta 100 (some (-9223372036854775808))).toNat (8 * 1000) =
      shortUnits 100 (some (-9223372036854775808)) 8 :=
  short_units 100 (some (-9223372036854775808)) 8 (by decide) (by decide)

/-- An em contains 720 parts.
Adding one em to the doubled numerator rounds a tie up. -/
def roundedParts (miss em : Nat) : Nat :=
  (1440 * miss + em) / (2 * em)

/-- A bounded shortfall rounds to at most 720,000 parts.
The exact numerator fits a signed OCaml integer. -/
theorem rounded_parts (miss em : Nat) (positive : 0 < em) (small : em ≤ 2147483647)
    (bounded : miss ≤ 1000 * em) :
    roundedParts miss em ≤ 720000 ∧ 1440 * miss + em ≤ lineCeiling := by
  refine ⟨Nat.le_of_lt_succ ?_, by unfold lineCeiling; omega⟩
  unfold roundedParts
  rw [Nat.div_lt_iff_lt_mul (by omega)]
  omega

/-- A miss of one thousand ems fits at the largest em size. -/
private theorem rounded_parts_witness :
    roundedParts 2147483647000 2147483647 ≤ 720000 ∧
      1440 * 2147483647000 + 2147483647 ≤ lineCeiling :=
  rounded_parts 2147483647000 2147483647 (by decide) (by decide) (by decide)

/-- A zero shortfall never rounds up. -/
private theorem zero_miss (em : Nat) (positive : 0 < em) : roundedParts 0 em = 0 := by
  unfold roundedParts
  apply Nat.div_eq_of_lt
  omega

/-- Every nonnegative Rust delta passes through three bounded multiplications and one addition. -/
def rustParts (delta : Int) (base : Nat) : Nat :=
  if delta < 0 then 0 else
    let em := max base 1
    let miss := min delta.toNat (lineProduct .rust em 1000)
    let numerator := lineSum .rust (lineProduct .rust miss (720 * 2)) em
    let denominator := lineProduct .rust em 2
    if denominator = 0 then 0 else numerator / denominator

/-- Positive em sizes make the division total and every guarded product exact. -/
theorem rust_parts (delta : Int) (em : Nat) (positive : 0 < em) (small : em ≤ 2147483647) :
    rustParts delta em = roundedParts (min delta.toNat (em * 1000)) em := by
  unfold rustParts
  split
  · rw [show delta.toNat = 0 by omega,Nat.min_eq_left (by omega),zero_miss _ positive]
  · simp only [Nat.max_eq_left positive,line_product,line_sum,lineCeiling]
    have clip : min (em * 1000) 4611686018427387903 = em * 1000 := by omega
    rw [clip]
    let miss := min delta.toNat (em * 1000)
    have bound : miss ≤ 1000 * em := by unfold miss; omega
    have scaled : min (miss * (720 * 2)) 4611686018427387903 = 1440 * miss := by
      rw [Nat.mul_comm miss,show 720 * 2 = 1440 by decide]
      omega
    have added : min (1440 * miss + em) 4611686018427387903 = 1440 * miss + em := by omega
    have twice : min (em * 2) 4611686018427387903 = 2 * em := by omega
    rw [scaled,added,twice,ite_eq_right (by omega)]
    rfl

/-- A miss of one unit is exactly half a part. -/
private theorem rust_parts_witness :
    rustParts 1 1440 = roundedParts (min (1 : Int).toNat (1440 * 1000)) 1440 :=
  rust_parts 1 1440 (by decide) (by decide)

/-- OCaml and Racket skip the division for a zero miss.
Haskell and the specification use the exact quotient even for a missing width. -/
def componentParts (reader : SavedReader) (available : Nat) (width : Option Int) (em : Nat) : Nat :=
  match reader with
  | .rust => rustParts (feeDelta available width) em
  | .ocaml =>
    let measured := width.getD 9223372036854775807
    if (available : Int) ≤ measured then 0 else
      roundedParts (min (feeDelta available width).toNat (em * 1000)) em
  | .racket =>
    match width with
    | none => 0
    | some value =>
      if (available : Int) ≤ value then 0 else
        let missed := min ((available : Int) - value).toNat (1000 * em)
        (2 * 720 * missed + em) / (2 * em)
  | .haskell | .spec => roundedParts (shortUnits available width em) em

/-- Every measured or missing line yields the same normalized parts. -/
theorem component_parts (reader : SavedReader) (measure : Nat) (width : Option Int) (em : Nat)
    (fit : measure ≤ 2147483647) (positive : 0 < em) (small : em ≤ 2147483647) :
    componentParts reader measure width em = roundedParts (shortUnits measure width em) em := by
  cases reader <;> try rfl
  · exact (rust_parts _ _ positive small).trans (congrArg (fun n => roundedParts n em)
      (short_units measure width em fit small))
  · simp only [componentParts,short_units _ _ _ fit small]
    split
    · have clear : shortUnits measure width em = 0 := by
        cases width <;> simp only [shortUnits,Option.getD] at * <;> omega
      rw [clear,zero_miss em positive]
    · rfl
  · cases width with
    | none => exact (zero_miss _ positive).symm
    | some value =>
      simp only [componentParts,shortUnits]
      split
      · rw [show min ((measure : Int) - value).toNat (1000 * em) = 0 by omega,zero_miss _ positive]
      · rfl

/-- The fractional miss falls just below a half. -/
private theorem component_parts_witness :
    componentParts .racket 9 (some 8) 1441 = roundedParts (shortUnits 9 (some 8) 1441) 1441 :=
  component_parts .racket 9 (some 8) 1441 (by decide) (by decide) (by decide)

/-- The preference affects only nonterminal lines. -/
def partWeight (last even : Bool) : Nat :=
  if last then 1 else if even then 200 else 100

/-- Rust weights the square on the right.
Haskell uses an exact product and OCaml omits the unit weight. -/
def componentBadness (reader : SavedReader) (parts : Nat) (last even : Bool) : Nat :=
  let weight := partWeight last even
  let square := lineProduct reader parts parts
  match reader with
  | .rust => lineProduct .rust square weight
  | .ocaml => if last then square else lineProduct .ocaml weight square
  | .racket => lineProduct .racket weight square
  | .haskell => weight * parts * parts
  | .spec => weight * (parts * parts)

/-- No multiplication of the actual shortfall or its square can saturate. -/
theorem component_badness (reader : SavedReader) (parts : Nat) (last even : Bool)
    (bound : parts ≤ 720000) :
    componentBadness reader parts last even = partWeight last even * (parts * parts) ∧
      partWeight last even * (parts * parts) ≤ lineCeiling := by
  have square := Nat.mul_le_mul bound bound
  have weight : partWeight last even ≤ 200 := by cases last <;> cases even <;> decide
  have full : partWeight last even * (parts * parts) ≤ lineCeiling :=
    Nat.le_trans (Nat.mul_le_mul weight square) (by decide)
  have safe : parts * parts ≤ lineCeiling := Nat.le_trans square (by decide)
  refine ⟨?_,full⟩
  cases reader <;> simp only [componentBadness,line_product,Nat.min_eq_left safe]
  · rw [Nat.mul_comm,Nat.min_eq_left full]
  · exact Nat.mul_assoc _ _ _
  · split
    · rename_i terminal
      simp [partWeight,terminal]
    · exact Nat.min_eq_left full
  · exact Nat.min_eq_left full

/-- The largest nonterminal weight applies to a fully capped miss. -/
private theorem component_badness_witness :
    componentBadness .rust 720000 false true = partWeight false true * (720000 * 720000) ∧
      partWeight false true * (720000 * 720000) ≤ lineCeiling :=
  component_badness .rust 720000 false true (by decide)

/-- The common total clips only the sum of all five charges. -/
def exactFee (bad disc war formula widow : Nat) : Nat :=
  min (bad + disc + war + formula + widow) lineCeiling

/-- Each search groups the same five charges according to its caller. -/
def feeTotal (reader : SavedReader) (bad disc war formula widow : Nat) : Nat :=
  match reader with
  | .rust =>
    let charges := lineSum .rust (lineSum .rust disc war) (lineSum .rust formula widow)
    lineSum .rust bad charges
  | .ocaml =>
    let charges := feeSum (feeSum (feeSum disc war) formula) widow
    feeSum bad charges
  | .racket =>
    let charged := lineSum .racket (lineSum .racket disc war) formula
    lineSum .racket (lineSum .racket bad charged) widow
  | .haskell => min (bad + disc + war + formula + widow) (2^62 - 1)
  | .spec => exactFee bad disc war formula widow

/-- Intermediate saturation preserves the second component even when two fees reach the ceiling. -/
theorem fee_total (reader : SavedReader) (badness disc war formula widow : Nat) :
    feeTotal reader badness disc war formula widow = exactFee badness disc war formula widow := by
  cases reader <;> simp only [feeTotal,exactFee,fee_sum,line_sum] <;> first | rfl | omega

/-- A saturated charge is still a reachable price. -/
private theorem fee_total_witness :
    feeTotal .ocaml 1 0 lineCeiling 5184000000 lineCeiling = exactFee 1 0 lineCeiling 5184000000 lineCeiling :=
  fee_total .ocaml 1 0 lineCeiling 5184000000 lineCeiling

/-- Combine the charges already determined by the boundary with the measured width. -/
def edgeCost (reader : SavedReader) (available : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow : Nat) : Nat × Nat :=
  let parts := componentParts reader available width em
  let bad := componentBadness reader parts last even
  (componentOverrun reader available width,feeTotal reader bad disc war formula widow)

/-- The reference cost uses exact arithmetic with one bound per component. -/
def exactEdge (available : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow : Nat) : Nat × Nat :=
  let parts := roundedParts (shortUnits available width em) em
  (exactOverrun available width,exactFee (partWeight last even * (parts * parts)) disc war formula widow)

/-- Every candidate with the same measurement and fees has the reference cost. -/
theorem edge_cost (reader : SavedReader) (available : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow : Nat)
    (fit : available ≤ 2147483647) (positive : 0 < em) (small : em ≤ 2147483647) :
    edgeCost reader available width em last even disc war formula widow =
      exactEdge available width em last even disc war formula widow := by
  have limited : shortUnits available width em ≤ 1000 * em := by
    cases width <;> simp only [shortUnits] <;> omega
  have cap := (rounded_parts _ _ positive small limited).1
  simp only [edgeCost,exactEdge,component_overrun _ _ _ fit,component_parts _ _ _ _ fit positive small,
    (component_badness reader _ last even cap).1,fee_total]

/-- An operator and a discretionary opportunity can charge the same measured line. -/
private theorem edge_cost_witness :
    edgeCost .haskell 88 (some 8) 8 false false 5184000 0 5184000000 0 =
      exactEdge 88 (some 8) 8 false false 5184000 0 5184000000 0 :=
  edge_cost .haskell 88 (some 8) 8 false false 5184000 0 5184000000 0 (by decide) (by decide) (by decide)

/-- Only the capped value of each fee can affect the final price. -/
theorem exact_edge (available : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow war' widow' : Nat)
    (notes : min war lineCeiling = min war' lineCeiling)
    (short : min widow lineCeiling = min widow' lineCeiling) :
    exactEdge available width em last even disc war formula widow =
      exactEdge available width em last even disc war' formula widow' := by
  simp only [exactEdge,Prod.mk.injEq,true_and,exactFee]
  omega

/-- Capping each charge before adding the badness also preserves the price. -/
private theorem exact_edge_witness :
    exactEdge 96 (some 90) 8 true true 0 (lineCeiling+4) 0 (lineCeiling+7) =
      exactEdge 96 (some 90) 8 true true 0 lineCeiling 0 lineCeiling :=
  exact_edge 96 (some 90) 8 true true 0 (lineCeiling+4) 0 (lineCeiling+7)
    lineCeiling lineCeiling (by decide) (by decide)

/-- A lower bound for the reduced width supplies the pruning premise.
Failure to measure needs no width premise. -/
theorem edge_floor (reader : SavedReader) (available low : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow : Nat)
    (fit : available ≤ 2147483647) (minimum : ∀ w, width = some w → (low : Int) ≤ w) :
    floorCost low available ≤ (edgeCost reader available width em last even disc war formula widow).1 := by
  simp only [edgeCost,component_overrun _ _ _ fit,floorCost]
  cases width with
  | none => exact Nat.min_le_right _ _
  | some w =>
    have safe := minimum w rfl
    simp only [exactOverrun]
    omega

/-- A line can exceed its measure by exactly the safe lower bound. -/
private theorem edge_floor_witness :
    floorCost 10 8 ≤ (edgeCost .ocaml 8 (some 10) 8 false false 0 0 0 0).1 :=
  edge_floor .ocaml 8 10 (some 10) 8 false false 0 0 0 0 (by decide)
    (by intro w eq; cases eq; exact Int.le_refl 10)

end Jlreq.Wire
