-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Contract.Basic
import Jlreq.Remainder

/-!
# Ruby: centering, the group ratio, and §F.3's two steps

The arithmetic by which a ruby run spends the space its reading and its base characters do not share, over the natural numbers, in caller units.
Every quantity here is a length that is not negative: a difference taken the right way round, a surplus, a total, a share.

- `centerSplit` is §3.3.5's centering of a reading on its base character: of the difference between the two lengths, the part on the inline-start side and the part on the end side.
  `docs/decisions/ruby-distribution-and-rounding.md` gives the lower half of an odd difference to the start side, whatever `adjustment.remainder` answers, and `place_ruby_span` in `crates/jlreq-core/src/pipeline/placement.rs` places the reading so.
- `halve` splits an amount over two adjustment sites, with the odd unit on the side `adjustment.remainder` names: the space an overflowing mono reading opens on either side of its base (`ruby_span_overhang` in `crates/jlreq-core/src/pipeline/ruby.rs`), and one base character's assignment in §F.3's second step.
  `ruby_span_overhang` and `build_phonetic_jukugo_plan` compute the two sides as `half + odd` and `half` themselves and do not call `half_rounded_up`, which `ruby.rs` calls only for §3.3.8's allowance over a middle dot, half a ruby em.
  `halve_leading_halfRoundedUp`, whose entry names `half_rounded_up`, therefore states that the two computations give the same number, not how that function is used here, and the vectors of `half_rounded_up` carry, beside the model's half of each input that is not negative, the part `halve` puts first.
- `groupShares` is §3.3.6's distribution of a group run's surplus over the boundaries of `n` characters, `1 : 2 : … : 2 : 1` as JIS X 4051 specifies or flush at both ends.
  Where the reading is the longer, the characters are the base characters, which is what `base_distribution_plan` computes; where the base characters are the longer, they are the ruby characters, which is what the branch of `place_ruby_span` for a shorter reading computes.
  The theorems about it hold of both, and their entries name `base_distribution_plan`, except those about one ruby character, which only a shorter reading has: `groupShares_jis_single`'s and `groupShares_flush_single`'s name `place_ruby_span`.
  `groupShares_sum` and `groupShares_quota` hold wherever some boundary has a weight: under `jis` at every `n`, and under `flush` from two characters, since one ruby character under `flush` opens nothing.
  `groupShares_jis_single` states that one ruby character under `jis` puts the odd unit of a surplus on the side `adjustment.remainder` names, so under `leading` it puts the larger part of an odd surplus before the character, where `centerSplit`, which centers a mono reading, puts the smaller part: `centerSplit_overreaches_leading` states the difference.
  Its entry names `place_ruby_span`, which sets both of the readings it compares, and whose vectors hold each.
- `assign` is §F.3's first step, the total spacing of a jukugo compound assigned to its base characters in proportion to the length of their ruby, where only a base character with more than two ruby characters takes any (`apportion_phonetic_expansion`).
- `twoStep` is both steps, with the special cases §F.3 makes of a compound at the line head or the line end, and `gaps` the space it opens at each boundary of the compound (`build_phonetic_jukugo_plan`).
  Where one base character is at both, the two cases contradict each other, and it halves its assignment, as `docs/decisions/ruby-distribution-and-rounding.md` reads §F.3.
- `directGaps` is one reading of the alternative the decision record compares the two steps with, the total divided over the compound's boundaries in one division, which §F.3 does not define, with no rule for the line edges.
- `largestRemainder` divides a total by the largest remainders, a rule for the units left over that no Rust function follows, and over `boundaryWeights` it is a second reading of that division, which shows which of the comparisons with `directGaps` hold only of `directGaps`'s rule for the units left over.
- `edgeWeights` weighs the boundaries of a direct division that follows §F.3's rule for the line edges, and `twoStep_ne_direct_at_edge` compares the two steps with its exact shares, before any rule rounds them.

The units a division leaves over go one each to the positive-weight sites `positiveShares` reaches first from the end `Remainder` names, as `apportion_phonetic_expansion` does.

The models add and multiply without a bound, and the Rust functions do not.
`proportional_shares` and `apportion_phonetic_expansion` multiply and sum in `i128`, where the products and sums of values their public input types can hold are exact.
`proportional_shares` then clamps each share to `i32`, which changes no share of a total at most `i32::MAX`.
`build_phonetic_jukugo_plan` clamps each gap it returns to `i32`, and `ruby_span_overhang` each side, which changes no side of a surplus at most `2 ^ 32 - 2`.
`place_ruby_span` sets each ruby character at a position of its line, an `i32`.
Where no function reaches its bound, a model computes what its function computes.
No theorem states those bounds.
The vectors of each function keep within them, `Oracle.lean` computes them from the model its entries in `THEOREMS.toml` name, and the test beside the function requires it to answer every row as that model does.

`THEOREMS.toml` lists the theorems about these definitions, each with the statement it freezes.

The proofs rest on one characterization of `positiveShares`.
Over weights that are not all zero, `fromStart` gives the only list that spends the total, puts each share within one unit of its exact share `total * w / W`, exceeds that share only at a positive weight, and exceeds it at every positive weight before one where it does; the answer under `trailing` is that list over the reversed weights, reversed, so it exceeds the exact share at every positive weight after one where it does.
A share exceeds its exact share exactly when it took a unit left over, which is how the theorems about one site's share, `groupShares_quota`, `assign_near` and the four about which end the units left over favor, read off the characterization.
`groupShares_quota` holds strictly, where `assign_near` does not, because of the group weights: under `jis`, where an interior boundary's exact share is whole the whole shares leave at most one unit over, which the first boundary takes, and where an end's is whole every boundary's is; under `flush` every positive weight is the same, so one whole exact share makes them all whole.
`twoStep_eq_direct_of_even` shows that the halves of even assignments, summed at each boundary, satisfy the characterization over `boundaryWeights`: a boundary exceeds its exact share only beside a base character that exceeds its own, and every boundary with a weight before it, under `leading`, or after it, under `trailing`, lies beside base characters that reach theirs, one of which exceeds it.
The eight statements that exhibit an input, `assign_exceeds_quota`, `twoStep_ne_direct_at_edge`, `twoStep_eq_direct_with_odd`, `twoStep_differs_beside_even`, and the four that compare the two steps with `largestRemainder`, are existential, and each is proved by the input its documentation names, which the kernel evaluates.

Each theorem has a witness at the end of the module, a private theorem that applies it to one input its hypotheses hold of together, so none of them holds only because no input satisfies its hypotheses.
-/

namespace Jlreq.Ruby

/-- Where §3.3.5 centers a reading on its base character, as the two parts of `d`, the difference between their lengths: the part on the base character's inline-start side and the part on its end side.
Of an odd difference the start side takes the lower half, whatever `adjustment.remainder` answers, because a center is not an adjustment site.
The parts are how far the reading reaches past its base character when the reading is the longer, and how far inside it the reading starts and ends when the base character is. -/
def centerSplit (d : Nat) : Nat × Nat :=
  (d / 2, d - d / 2)

/-- `a` split over two sides equally, with the odd unit of an odd `a` on the side `rem` names: before the base character under `leading`, after it under `trailing`. -/
def halve (rem : Remainder) (a : Nat) : Nat × Nat :=
  match rem with
  | .leading => (a - a / 2, a / 2)
  | .trailing => (a / 2, a - a / 2)

/-- Each weight's whole share of `total`: `total * w / W` rounded down, where `W` is the sum of `weights`, and `0` for every weight when that sum is `0`. -/
def floors (total : Nat) (weights : List Nat) : List Nat :=
  weights.map fun w => total * w / weights.sum

/-- The whole shares of `pairs`, each a weight and its whole share, with one more unit on each of the first `left` whose weight is positive. -/
def bumpFront : Nat → List (Nat × Nat) → List Nat
  | _, [] => []
  | left, (w, f) :: rest =>
    if 0 < w ∧ 0 < left then (f + 1) :: bumpFront (left - 1) rest else f :: bumpFront left rest

/-- `total` divided over `weights` in proportion, with the units the whole shares leave over given one each to the positive weights from the first. -/
def fromStart (total : Nat) (weights : List Nat) : List Nat :=
  bumpFront (total - (floors total weights).sum) (weights.zip (floors total weights))

/-- `total` divided over `weights`, with leftover units assigned to positive weights from the end `rem` names, as `apportion_phonetic_expansion` does. -/
def positiveShares (total : Nat) (weights : List Nat) (rem : Remainder) : List Nat :=
  match rem with
  | .leading => fromStart total weights
  | .trailing => (fromStart total weights.reverse).reverse

/-- The two ways §3.3.6 distributes a group run's surplus over its base characters, `GroupRubyDistribution` in `crates/jlreq-core/src/style.rs`. -/
inductive Distribution where
  /-- JIS X 4051's: one unit before the first base character and after the last for every two between two of them (Figure 127). -/
  | jis
  /-- Both ends flush with the reading's, and the same space between every two base characters (Figure 128). -/
  | flush
  deriving DecidableEq

/-- The weight of each of the `n + 1` boundaries of a run over `n` base characters, from the one before the first to the one after the last: `1 : 2 : … : 2 : 1` under `jis`, and `0 : 1 : … : 1 : 0` under `flush`, whose ends take nothing. -/
def groupWeights (dist : Distribution) (n : Nat) : List Nat :=
  match dist with
  | .jis => 1 :: (List.replicate (n - 1) 2 ++ [1])
  | .flush => 0 :: (List.replicate (n - 1) 1 ++ [0])

/-- The space a group run opens at each of the `n + 1` boundaries of `n` characters to spend `surplus`, from the boundary before the first character to the one after the last.
Where the reading is the longer, the characters are the run's base characters and `surplus` is the length by which the reading exceeds them: `base_distribution_plan`'s `leading`, the gap after each base character but the last, and `trailing`, in that order.
Where the base characters are the longer, the characters are the ruby characters and `surplus` is the length by which the base characters exceed them: `place_ruby_span` builds the same weights over the ruby characters, sets the reading in from the base's start by the first share and its characters apart by the next `n - 1`, and leaves the last share after it.
Under `flush` one ruby character has no boundary with a weight, so it opens nothing and the whole surplus is left unapplied, as `docs/decisions/group-ruby-flush-single-character.md` reads it. -/
def groupShares (surplus n : Nat) (rem : Remainder) (dist : Distribution) : List Nat :=
  positiveShares surplus (groupWeights dist n) rem

/-- One base character of a jukugo compound as §F.3 weighs it: how many ruby characters it carries, and their length set solid. -/
structure Run where
  /-- The number of ruby characters the base character carries. -/
  count : Nat
  /-- The length of those ruby characters set solid. -/
  width : Nat
  deriving DecidableEq

/-- The weight §F.3's first step gives a base character: the length of its ruby set solid, and at least one unit, when it carries more than two ruby characters, and nothing otherwise, because only such a base character has its spacing expanded. -/
def Run.weight (run : Run) : Nat :=
  if 2 < run.count then max run.width 1 else 0

/-- §F.3's first step: `total`, the compound's inter-character spacing, assigned to its base characters in proportion to their weights, with the units left over one each to the qualifying base characters from the end `rem` names. -/
def assign (total : Nat) (runs : List Run) (rem : Remainder) : List Nat :=
  positiveShares total (runs.map Run.weight) rem

/-- Where a compound stands on its line, for §F.3's two special cases. -/
structure Edges where
  /-- The compound is at the line head, and its first base character is aligned with its ruby there. -/
  head : Bool
  /-- The compound is at the line end, and its last base character is aligned with its ruby there. -/
  tail : Bool

/-- §F.3's second step for the base character at index `i` of the `n` a compound has, assigned `a`: the space before it and the space after it.
A base character aligned at the line head takes all of `a` after it, one aligned at the line end all of it before, and any other halves it.
One that is both, the only base character of a compound that fills its line, halves it as well: §F.3's two cases put `a` on opposite sides of it there, and `docs/decisions/ruby-distribution-and-rounding.md` reads that neither holds. -/
def sidesAt (rem : Remainder) (edges : Edges) (n i a : Nat) : Nat × Nat :=
  match edges.head && i == 0, edges.tail && i + 1 == n with
  | true, false => (0, a)
  | false, true => (a, 0)
  | _, _ => halve rem a

/-- §F.3's two steps: the space before and the space after each base character of the compound, in order. -/
def twoStep (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) : List (Nat × Nat) :=
  (assign total runs rem).mapIdx fun i a => sidesAt rem edges runs.length i a

/-- `boundaries` with `a` added to the first of them, or `[a]` where there is none. -/
def addFirst (a : Nat) (boundaries : List Nat) : List Nat :=
  match boundaries with
  | [] => [a]
  | g :: rest => (a + g) :: rest

/-- The space at each boundary of a compound whose base characters open `sides` before and after them, from the boundary before the first to the one after the last: a boundary between two base characters holds the space after the first and the space before the second. -/
def gaps : List (Nat × Nat) → List Nat
  | [] => [0]
  | (before, after) :: rest => before :: addFirst after (gaps rest)

/-- The weight of each boundary of a compound in a direct division: half the weight of each base character beside it, doubled so that it is whole. -/
def boundaryWeights (runs : List Run) : List Nat :=
  gaps (runs.map fun run => (run.weight, run.weight))

/-- `total` divided over the compound's boundaries in one division, in proportion to `boundaryWeights`, with the units left over one each to the boundaries with a positive weight from the end `rem` names.
It is one reading of the direct division that `docs/decisions/ruby-distribution-and-rounding.md` compares §F.3's two steps with, which §F.3 does not define: a boundary weighs half of each base character beside it, the line edges change nothing, and the units left over follow `positiveShares`, which can give one to a boundary whose exact share is whole.
`twoStep_eq_direct_of_even`, `twoStep_eq_direct_single`, `twoStep_eq_direct_with_odd` and `twoStep_differs_beside_even` compare the two steps with this reading and no other.
`largestRemainder` over the same weights is a second reading, which differs from this one only in its rule for the units left over, and four theorems compare the two steps with it.
`twoStep_ne_largestRemainder_of_even` shows that under it even assignments away from the line edges do not make the two ways agree, where they make the two steps this reading, so `twoStep_eq_direct_of_even` holds of this reading's rule and not of every rule.
`twoStep_eq_largestRemainder_beside_even` shows that at `twoStep_differs_beside_even`'s input the two steps are the second reading, so the difference that theorem exhibits comes from this reading's rule.
`twoStep_differs_largestRemainder_beside_even` shows that under the second reading the two ways can differ at a boundary between two even assignments, where the two steps are this reading.
`twoStep_eq_largestRemainder_with_odd` shows that under it, as under this one, the two ways can agree where an assignment is odd. -/
def directGaps (total : Nat) (runs : List Run) (rem : Remainder) : List Nat :=
  positiveShares total (boundaryWeights runs) rem

/-- `total` divided over `weights` in proportion by the largest remainders.
Each weight takes its whole share, `total * w / W` where `W` is the sum of the weights, and a positive weight takes one unit more where fewer weights come before it than the units the whole shares leave over.
A weight comes before another where its exact share, `total * w` over `W`, has the larger fractional part, `total * w % W` over `W`, or the same fractional part and it is nearer the end `rem` names.
No Rust function computes it: over `boundaryWeights` it is the second reading of a direct division, which the documentation of `directGaps` compares with the first. -/
def largestRemainder (total : Nat) (weights : List Nat) (rem : Remainder) : List Nat :=
  let part := fun (i : Nat) => total * weights.getD i 0 % weights.sum
  let ahead := fun (j i : Nat) => match rem with
    | .leading => decide (part i < part j) || (part j == part i && decide (j < i))
    | .trailing => decide (part i < part j) || (part j == part i && decide (i < j))
  let left := total - (floors total weights).sum
  (floors total weights).mapIdx fun i f =>
    if 0 < weights.getD i 0 ∧ ((List.range weights.length).countP fun j => ahead j i) < left then f + 1 else f

/-- The weight of each boundary of a compound in a direct division that follows §F.3's rule for the line edges, from the boundary before the first base character to the one after the last.
Each base character's weight is doubled, so that half of it is whole, and split over its two sides as the second step splits an assignment: all of it after a base character aligned at the line head, all of it before one aligned at the line end, and half on each side of any other; a boundary between two base characters holds what both give it.
Halving an even amount does not depend on `Remainder`, so the `leading` it passes to `sidesAt` changes nothing, and away from the line edges it is `boundaryWeights`.
The exact share of a boundary of weight `w` is `total * w` over the sum of the weights, and `twoStep_ne_direct_at_edge` compares the two steps with those shares, before any rule for the units left over rounds them. -/
def edgeWeights (runs : List Run) (edges : Edges) : List Nat :=
  gaps (runs.mapIdx fun i run => sidesAt .leading edges runs.length i (2 * run.weight))

/-- §3.3.5's centering splits a difference into the two parts that sum to it and differ by at most one, the lower on the inline-start side. -/
theorem centerSplit_iff (d l r : Nat) : centerSplit d = (l, r) ↔ l + r = d ∧ l ≤ r ∧ r ≤ l + 1 := by
  simp only [centerSplit, Prod.mk.injEq]
  omega

/-- Under `leading`, `halve` splits an amount into the two parts that sum to it and differ by at most one, the larger before the base character. -/
theorem halve_leading_iff (a b c : Nat) : halve .leading a = (b, c) ↔ b + c = a ∧ c ≤ b ∧ b ≤ c + 1 := by
  simp only [halve, Prod.mk.injEq]
  omega

/-- Under `trailing`, `halve` gives the two sides `leading` gives, swapped. -/
theorem halve_trailing_swap (a : Nat) : halve .trailing a = (halve .leading a).swap :=
  rfl

/-- The side `halve` gives the odd unit under `leading` is the half of the amount rounded up that `half_rounded_up` computes. -/
theorem halve_leading_halfRoundedUp (a : Nat) : ((halve .leading a).1 : Int) = Jlreq.Contract.halfRoundedUp a := by
  simp only [halve, Jlreq.Contract.halfRoundedUp]
  rw [Int.tdiv_eq_ediv_of_nonneg (by omega), Int.tmod_eq_emod_of_nonneg (by omega)]
  omega

/-- Of an odd difference, the centering puts one unit less before the base character and one unit more after it than `halve` under `leading` does, and of an even one the same amounts. -/
theorem centerSplit_overreaches_leading (d : Nat) :
    (centerSplit d).1 + d % 2 = (halve .leading d).1 ∧ (centerSplit d).2 = (halve .leading d).2 + d % 2 := by
  simp only [centerSplit, halve]
  omega

/-- `bumpFront` gives one share for each pair it is given. -/
private theorem bumpFront_length : ∀ (left : Nat) (pairs : List (Nat × Nat)), (bumpFront left pairs).length = pairs.length
  | _, [] => rfl
  | left, (w, f) :: rest => by
    rw [bumpFront]
    split <;> simp [bumpFront_length]

/-- A share `bumpFront` gives a weight `w` over the whole shares `g` is `g w` or one more, and one more only where `w` is positive. -/
private theorem bumpFront_elem (g : Nat → Nat) (ws : List Nat) :
    ∀ (left i w x : Nat), ws[i]? = some w → (bumpFront left (ws.zip (ws.map g)))[i]? = some x →
      g w ≤ x ∧ x ≤ g w + 1 ∧ (g w < x → 0 < w) := by
  induction ws with
  | nil => intro left i w x found; simp at found
  | cons u ws ih =>
    intro left i w x found shared
    rw [List.map_cons, List.zip_cons_cons, bumpFront] at shared
    cases i with
    | zero =>
      rw [List.getElem?_cons_zero, Option.some.injEq] at found
      subst found
      split at shared <;> simp only [List.getElem?_cons_zero, Option.some.injEq] at shared <;> omega
    | succ i =>
      rw [List.getElem?_cons_succ] at found
      split at shared <;> rw [List.getElem?_cons_succ] at shared
      · exact ih _ i w x found shared
      · exact ih _ i w x found shared

/-- With no unit left over, `bumpFront` gives every weight its whole share. -/
private theorem bumpFront_zero (g : Nat → Nat) (ws : List Nat) : bumpFront 0 (ws.zip (ws.map g)) = ws.map g := by
  induction ws with
  | nil => rfl
  | cons u ws ih =>
    rw [List.map_cons, List.zip_cons_cons, bumpFront, ih]
    simp

/-- `bumpFront` adds one unit to the whole shares for each positive weight, until the units left over run out. -/
private theorem bumpFront_sum (g : Nat → Nat) (ws : List Nat) :
    ∀ left, (bumpFront left (ws.zip (ws.map g))).sum = (ws.map g).sum + min left (ws.countP (fun w => 0 < w)) := by
  induction ws with
  | nil => intro left; simp [bumpFront]
  | cons u ws ih =>
    intro left
    rw [List.map_cons, List.zip_cons_cons, bumpFront]
    split
    · rw [List.sum_cons, ih, List.sum_cons, List.countP_cons]
      simp only [decide_eq_true_eq]
      split <;> omega
    · rw [List.sum_cons, ih, List.sum_cons, List.countP_cons]
      simp only [decide_eq_true_eq]
      split <;> omega

/-- Where `bumpFront` gives a weight a unit left over, it gives one to every positive weight before it. -/
private theorem bumpFront_prefix (g : Nat → Nat) (ws : List Nat) :
    ∀ (left i j w v x y : Nat), i < j → ws[i]? = some w → ws[j]? = some v →
      (bumpFront left (ws.zip (ws.map g)))[i]? = some x → (bumpFront left (ws.zip (ws.map g)))[j]? = some y →
      0 < w → g v < y → g w < x := by
  induction ws with
  | nil => intro left i j w v x y _ found; simp at found
  | cons u ws ih =>
    intro left i j w v x y before found_i found_j shared_i shared_j positive above
    obtain ⟨j, rfl⟩ : ∃ k, j = k + 1 := ⟨j - 1, by omega⟩
    rw [List.getElem?_cons_succ] at found_j
    rw [List.map_cons, List.zip_cons_cons, bumpFront] at shared_i shared_j
    cases i with
    | zero =>
      rw [List.getElem?_cons_zero, Option.some.injEq] at found_i
      subst found_i
      by_cases bumped : 0 < u ∧ 0 < left
      · simp only [bumped, and_self, ↓reduceIte, List.getElem?_cons_zero, Option.some.injEq] at shared_i
        omega
      · have none : left = 0 := by omega
        subst none
        simp only [bumped, ↓reduceIte, List.getElem?_cons_succ, bumpFront_zero, List.getElem?_map, found_j] at shared_j
        simp only [Option.map_some, Option.some.injEq] at shared_j
        omega
    | succ i =>
      rw [List.getElem?_cons_succ] at found_i
      split at shared_i <;> split at shared_j <;>
        simp only [List.getElem?_cons_succ] at shared_i shared_j <;>
        first
        | exact ih _ i j w v x y (by omega) found_i found_j shared_i shared_j positive above
        | contradiction

/-- A weight `bumpFront` gives a unit left over has fewer positive weights before it than there were units left over. -/
private theorem bumpFront_pos (g : Nat → Nat) (ws : List Nat) :
    ∀ (left i w x : Nat), ws[i]? = some w → (bumpFront left (ws.zip (ws.map g)))[i]? = some x → g w < x →
      (ws.take i).countP (fun w => 0 < w) < left := by
  induction ws with
  | nil => intro left i w x found; simp at found
  | cons u ws ih =>
    intro left i w x found shared above
    rw [List.map_cons, List.zip_cons_cons, bumpFront] at shared
    cases i with
    | zero =>
      rw [List.getElem?_cons_zero, Option.some.injEq] at found
      subst found
      split at shared <;> simp only [List.getElem?_cons_zero, Option.some.injEq] at shared <;> simp <;> omega
    | succ i =>
      rw [List.getElem?_cons_succ] at found
      rw [List.take_succ_cons, List.countP_cons]
      simp only [decide_eq_true_eq]
      split at shared <;> rw [List.getElem?_cons_succ] at shared
      · have := ih _ i w x found shared above
        split <;> omega
      · have := ih _ i w x found shared above
        split <;> omega


/-- Of two lists of one length, the one whose every element is at most the other's at the same index has the smaller sum. -/
private theorem sum_le_of_getElem? : ∀ (as bs : List Nat), as.length = bs.length →
    (∀ (i a b : Nat), as[i]? = some a → bs[i]? = some b → a ≤ b) → as.sum ≤ bs.sum
  | [], [], _, _ => Nat.le_refl 0
  | [], _ :: _, same, _ => by simp at same
  | _ :: _, [], same, _ => by simp at same
  | a :: as, b :: bs, same, each => by
    have head := each 0 a b rfl rfl
    have tail := sum_le_of_getElem? as bs (by simpa using same) fun i a b found_a found_b =>
      each (i + 1) a b found_a found_b
    rw [List.sum_cons, List.sum_cons]
    omega

/-- `bumpFront` gives the only list that gives each weight its whole share or one more, one more only to a positive weight and to every positive weight before one that takes it, and `left` more than the whole shares in all. -/
private theorem bumpFront_unique (g : Nat → Nat) (ws : List Nat) :
    ∀ (xs : List Nat) (left : Nat), xs.length = ws.length →
      (∀ (i w x : Nat), ws[i]? = some w → xs[i]? = some x → g w ≤ x ∧ x ≤ g w + 1 ∧ (g w < x → 0 < w)) →
      (∀ (i j w v x y : Nat), i < j → ws[i]? = some w → ws[j]? = some v → xs[i]? = some x → xs[j]? = some y →
        0 < w → g v < y → g w < x) →
      xs.sum = (ws.map g).sum + left → bumpFront left (ws.zip (ws.map g)) = xs := by
  induction ws with
  | nil =>
    intro xs left same _ _ _
    cases xs with
    | nil => rfl
    | cons _ _ => simp at same
  | cons u ws ih =>
    intro xs left same each closed total
    cases xs with
    | nil => simp at same
    | cons x xs =>
    have same' : xs.length = ws.length := by simpa using same
    have head := each 0 u x rfl rfl
    have each' : ∀ (i w x' : Nat), ws[i]? = some w → xs[i]? = some x' → g w ≤ x' ∧ x' ≤ g w + 1 ∧ (g w < x' → 0 < w) :=
      fun i w x' found shared => each (i + 1) w x' found shared
    have closed' : ∀ (i j w v x' y : Nat), i < j → ws[i]? = some w → ws[j]? = some v → xs[i]? = some x' → xs[j]? = some y →
        0 < w → g v < y → g w < x' :=
      fun i j w v x' y before found_i found_j shared_i shared_j =>
        closed (i + 1) (j + 1) w v x' y (by omega) found_i found_j shared_i shared_j
    have floor := sum_le_of_getElem? (ws.map g) xs (by simpa using same'.symm) fun i a b found shared => by
      rw [List.getElem?_map] at found
      cases found' : ws[i]? with
      | none => rw [found'] at found; simp at found
      | some w =>
        rw [found'] at found
        simp only [Option.map_some, Option.some.injEq] at found
        subst found
        exact (each' i w b found' shared).1
    rw [List.sum_cons, List.map_cons, List.sum_cons] at total
    rw [List.map_cons, List.zip_cons_cons, bumpFront]
    by_cases bumped : 0 < u ∧ 0 < left
    · simp only [bumped, and_self, ↓reduceIte]
      have up : g u < x := by
        refine Decidable.byContradiction fun flat => ?_
        have rest := sum_le_of_getElem? xs (ws.map g) (by simpa using same') fun i a b shared found => by
          rw [List.getElem?_map] at found
          cases found' : ws[i]? with
          | none => rw [found'] at found; simp at found
          | some w =>
            rw [found'] at found
            simp only [Option.map_some, Option.some.injEq] at found
            subst found
            refine Decidable.byContradiction fun over => ?_
            exact flat (closed 0 (i + 1) u w x a (by omega) rfl found' rfl shared bumped.1 (by omega))
        omega
      rw [ih xs (left - 1) same' each' closed' (by omega)]
      congr 1
      omega
    · simp only [bumped, ↓reduceIte]
      have flat : x = g u := by
        by_cases positive : 0 < u
        · omega
        · have := head.2.2
          omega
      rw [ih xs left same' each' closed' (by omega), flat]


/-- The whole shares of `t` over the divisor `D`, times `D`, and their remainders make up `t` times the sum of the weights. -/
private theorem floors_rems (t D : Nat) (ws : List Nat) :
    D * (ws.map fun w => t * w / D).sum + (ws.map fun w => t * w % D).sum = t * ws.sum := by
  induction ws with
  | nil => simp
  | cons w ws ih =>
    simp only [List.map_cons, List.sum_cons, Nat.mul_add]
    have := Nat.div_add_mod (t * w) D
    omega

/-- A remainder that is not zero is less than the divisor, so the remainders fall short of the divisor times their number by at least that number. -/
private theorem rems_bound (t D : Nat) (pos : 0 < D) (ws : List Nat) :
    (ws.map fun w => t * w % D).sum + ws.countP (fun w => 0 < t * w % D) ≤
      D * ws.countP (fun w => 0 < t * w % D) := by
  induction ws with
  | nil => simp
  | cons w ws ih =>
    simp only [List.map_cons, List.sum_cons, List.countP_cons]
    have := Nat.mod_lt (t * w) pos
    by_cases whole : t * w % D = 0
    · simp only [whole, Nat.lt_irrefl, decide_false, Bool.false_eq_true, ↓reduceIte, Nat.add_zero]
      omega
    · have some : 0 < t * w % D := Nat.pos_of_ne_zero whole
      simp only [some, decide_true, ↓reduceIte, Nat.mul_add, Nat.mul_one]
      omega

/-- The whole shares of `t` never exceed it, and the units they leave over are none, or fewer than the weights whose exact shares are not whole. -/
private theorem leftover (t : Nat) (ws : List Nat) (pos : 0 < ws.sum) :
    (floors t ws).sum ≤ t ∧
      (t - (floors t ws).sum = 0 ∨ t - (floors t ws).sum < ws.countP (fun w => 0 < t * w % ws.sum)) := by
  have identity := floors_rems t ws.sum ws
  have bound := rems_bound t ws.sum pos ws
  have comm := Nat.mul_comm t ws.sum
  have sub := Nat.mul_sub ws.sum t (floors t ws).sum
  unfold floors at sub ⊢
  have le : (ws.map fun w => t * w / ws.sum).sum ≤ t := by
    apply Nat.le_of_mul_le_mul_left _ pos
    omega
  refine ⟨le, ?_⟩
  by_cases none : ws.countP (fun w => 0 < t * w % ws.sum) = 0
  · left
    rw [none, Nat.mul_zero] at bound
    have zero : ws.sum * (t - (ws.map fun w => t * w / ws.sum).sum) = 0 := by omega
    rcases Nat.mul_eq_zero.mp zero with h | h
    · omega
    · exact h
  · right
    apply Nat.lt_of_mul_lt_mul_left (a := ws.sum)
    omega

/-- A share is more than the whole share `t * w / W` exactly when it exceeds the exact share, `W * x` against `t * w`. -/
private theorem exceeds_iff {t w W x : Nat} (pos : 0 < W) : t * w / W < x ↔ t * w < W * x := by
  rw [Nat.div_lt_iff_lt_mul pos, Nat.mul_comm x W]

/-- A share reaches the whole share `t * w / W` exactly when it is more than the exact share less one. -/
private theorem reaches_iff {t w W x : Nat} (pos : 0 < W) : t * w / W ≤ x ↔ t * w < W * x + W := by
  rw [← Nat.lt_succ_iff, Nat.div_lt_iff_lt_mul pos, Nat.succ_mul, Nat.mul_comm x W]

/-- A share is at most one more than the whole share `t * w / W` exactly when it is at most one more than the exact share. -/
private theorem within_iff {t w W x : Nat} (pos : 0 < W) : x ≤ t * w / W + 1 ↔ W * x ≤ t * w + W := by
  have low := Nat.mul_div_le (t * w) W
  have high := Nat.lt_mul_div_succ (t * w) pos
  constructor
  · intro h
    have := Nat.mul_le_mul_left W h
    rw [Nat.mul_add, Nat.mul_one] at this
    omega
  · intro h
    refine Decidable.byContradiction fun over => ?_
    have := Nat.mul_le_mul_left W (show t * w / W + 2 ≤ x by omega)
    rw [Nat.mul_add] at this high
    omega

/-- `fromStart` gives one share for each weight. -/
private theorem fromStart_length (t : Nat) (ws : List Nat) : (fromStart t ws).length = ws.length := by
  simp [fromStart, bumpFront_length, floors]

/-- Over weights that are not all zero, `fromStart` spends the whole total. -/
private theorem fromStart_sum (t : Nat) (ws : List Nat) (pos : 0 < ws.sum) : (fromStart t ws).sum = t := by
  have left := leftover t ws pos
  have fewer : ws.countP (fun w => 0 < t * w % ws.sum) ≤ ws.countP (fun w => 0 < w) :=
    List.countP_mono_left fun w _ rem => by
      simp only [decide_eq_true_eq] at rem ⊢
      refine Nat.pos_of_ne_zero fun zero => ?_
      rw [zero, Nat.mul_zero, Nat.zero_mod] at rem
      exact Nat.lt_irrefl 0 rem
  unfold fromStart
  unfold floors at left ⊢
  rw [bumpFront_sum]
  omega

/-- `fromStart` gives a weight of zero nothing. -/
private theorem fromStart_zero (t : Nat) (ws : List Nat) (i x : Nat) (found : ws[i]? = some 0)
    (shared : (fromStart t ws)[i]? = some x) : x = 0 := by
  have := bumpFront_elem (fun w => t * w / ws.sum) ws _ i 0 x found shared
  simp only [Nat.mul_zero, Nat.zero_div] at this
  omega

/-- Each share `fromStart` gives lies within one unit of its exact share, and exceeds it only where the weight is positive. -/
private theorem fromStart_fits (t : Nat) (ws : List Nat) (pos : 0 < ws.sum) (i w x : Nat) (found : ws[i]? = some w)
    (shared : (fromStart t ws)[i]? = some x) :
    t * w < ws.sum * x + ws.sum ∧ ws.sum * x ≤ t * w + ws.sum ∧ (t * w < ws.sum * x → 0 < w) := by
  have := bumpFront_elem (fun w => t * w / ws.sum) ws _ i w x found shared
  rw [reaches_iff pos, within_iff pos, exceeds_iff pos] at this
  exact this

/-- Where `fromStart` gives a weight more than its exact share, it gives every positive weight before it more than its own. -/
private theorem fromStart_closed (t : Nat) (ws : List Nat) (i j w v x y : Nat) (before : i < j)
    (found_i : ws[i]? = some w) (found_j : ws[j]? = some v) (shared_i : (fromStart t ws)[i]? = some x)
    (shared_j : (fromStart t ws)[j]? = some y) (positive : 0 < w) (above : t * v < ws.sum * y) :
    t * w < ws.sum * x := by
  have pos : 0 < ws.sum := Nat.pos_of_ne_zero fun zero => by rw [zero, Nat.zero_mul] at above; omega
  have := bumpFront_prefix (fun w => t * w / ws.sum) ws _ i j w v x y before found_i found_j shared_i shared_j positive
  rw [exceeds_iff pos, exceeds_iff pos] at this
  exact this above

/-- A weight `fromStart` gives more than its exact share has fewer positive weights before it than the units the whole shares leave over. -/
private theorem fromStart_count (t : Nat) (ws : List Nat) (pos : 0 < ws.sum) (i w x : Nat) (found : ws[i]? = some w)
    (shared : (fromStart t ws)[i]? = some x) (above : t * w < ws.sum * x) :
    (ws.take i).countP (fun w => 0 < w) < t - (floors t ws).sum := by
  have := bumpFront_pos (fun w => t * w / ws.sum) ws _ i w x found shared
  rw [exceeds_iff pos] at this
  exact this above

/-- Over weights that are not all zero, `fromStart` gives the only list that sums to the total, puts each share within one unit of its exact share, exceeds it only at a positive weight, and exceeds it at every positive weight before one where it does. -/
private theorem fromStart_unique (t : Nat) (ws xs : List Nat) (pos : 0 < ws.sum) (same : xs.length = ws.length)
    (fits : ∀ (i w x : Nat), ws[i]? = some w → xs[i]? = some x →
      t * w < ws.sum * x + ws.sum ∧ ws.sum * x ≤ t * w + ws.sum ∧ (t * w < ws.sum * x → 0 < w))
    (closed : ∀ (i j w v x y : Nat), i < j → ws[i]? = some w → ws[j]? = some v → xs[i]? = some x →
      xs[j]? = some y → 0 < w → t * v < ws.sum * y → t * w < ws.sum * x)
    (total : xs.sum = t) : fromStart t ws = xs := by
  have each : ∀ (i w x : Nat), ws[i]? = some w → xs[i]? = some x →
      t * w / ws.sum ≤ x ∧ x ≤ t * w / ws.sum + 1 ∧ (t * w / ws.sum < x → 0 < w) := by
    intro i w x found shared
    rw [reaches_iff pos, within_iff pos, exceeds_iff pos]
    exact fits i w x found shared
  have floor := sum_le_of_getElem? (floors t ws) xs (by simp [floors, same]) fun i a b found shared => by
    unfold floors at found
    rw [List.getElem?_map] at found
    cases found' : ws[i]? with
    | none => rw [found'] at found; simp at found
    | some w =>
      rw [found'] at found
      simp only [Option.map_some, Option.some.injEq] at found
      subst found
      exact (each i w b found' shared).1
  unfold fromStart
  unfold floors at floor ⊢
  refine bumpFront_unique (fun w => t * w / ws.sum) ws xs _ same each ?_ (by omega)
  intro i j w v x y before found_i found_j shared_i shared_j positive above
  rw [exceeds_iff pos] at above ⊢
  exact closed i j w v x y before found_i found_j shared_i shared_j positive above


/-- An element of a reversed list is the element of the list at the mirrored index. -/
private theorem reverse_some {l : List Nat} {i a : Nat} (found : l.reverse[i]? = some a) :
    i < l.length ∧ l[l.length - 1 - i]? = some a := by
  have inside : i < l.length := by
    refine Decidable.byContradiction fun outside => ?_
    rw [List.getElem?_eq_none (by rw [List.length_reverse]; omega)] at found
    cases found
  exact ⟨inside, by rw [← List.getElem?_reverse inside]; exact found⟩

/-- The reversed list holds at the mirrored index what the list holds at the index. -/
private theorem reverse_flip {l : List Nat} {i : Nat} (inside : i < l.length) :
    l.reverse[l.length - 1 - i]? = l[i]? := by
  rw [List.getElem?_reverse (by omega)]
  congr 1
  omega

/-- `positiveShares` gives one share for each weight. -/
private theorem positiveShares_length (t : Nat) (ws : List Nat) (rem : Remainder) : (positiveShares t ws rem).length = ws.length := by
  cases rem <;> simp [positiveShares, fromStart_length]

/-- Over weights that are not all zero, `positiveShares` spends the whole total. -/
private theorem positiveShares_sum (t : Nat) (ws : List Nat) (rem : Remainder) (pos : 0 < ws.sum) :
    (positiveShares t ws rem).sum = t := by
  cases rem with
  | leading => exact fromStart_sum t ws pos
  | trailing =>
    rw [positiveShares, List.sum_reverse]
    exact fromStart_sum t ws.reverse (by rw [List.sum_reverse]; exact pos)

/-- A share `positiveShares` gives under `trailing` is the share `fromStart` gives the reversed weights at the mirrored index, whose weight is the same. -/
private theorem positiveShares_trailing_site {t : Nat} {ws : List Nat} {i x : Nat} (shared : (positiveShares t ws .trailing)[i]? = some x) :
    i < ws.length ∧ (fromStart t ws.reverse)[ws.length - 1 - i]? = some x ∧
      ws.reverse[ws.length - 1 - i]? = ws[i]? := by
  unfold positiveShares at shared
  obtain ⟨inside, found⟩ := reverse_some shared
  rw [fromStart_length, List.length_reverse] at inside found
  exact ⟨inside, found, reverse_flip inside⟩

/-- Each share `positiveShares` gives lies within one unit of its exact share, and exceeds it only where the weight is positive. -/
private theorem positiveShares_fits (t : Nat) (ws : List Nat) (rem : Remainder) (pos : 0 < ws.sum) (i w x : Nat)
    (found : ws[i]? = some w) (shared : (positiveShares t ws rem)[i]? = some x) :
    t * w < ws.sum * x + ws.sum ∧ ws.sum * x ≤ t * w + ws.sum ∧ (t * w < ws.sum * x → 0 < w) := by
  cases rem with
  | leading => exact fromStart_fits t ws pos i w x found shared
  | trailing =>
    obtain ⟨_, shared', flip⟩ := positiveShares_trailing_site shared
    have := fromStart_fits t ws.reverse (by rw [List.sum_reverse]; exact pos) _ w x (by rw [flip]; exact found) shared'
    rw [List.sum_reverse] at this
    exact this

/-- `positiveShares` gives a weight of zero nothing. -/
private theorem positiveShares_zero (t : Nat) (ws : List Nat) (rem : Remainder) (i x : Nat) (found : ws[i]? = some 0)
    (shared : (positiveShares t ws rem)[i]? = some x) : x = 0 := by
  cases rem with
  | leading => exact fromStart_zero t ws i x found shared
  | trailing =>
    obtain ⟨_, shared', flip⟩ := positiveShares_trailing_site shared
    exact fromStart_zero t ws.reverse _ x (by rw [flip]; exact found) shared'

/-- Where `positiveShares` under `trailing` gives a weight more than its exact share, it gives every positive weight after it more than its own. -/
private theorem positiveShares_trailing_closed (t : Nat) (ws : List Nat) (i j w v x y : Nat) (before : i < j)
    (found_i : ws[i]? = some w) (found_j : ws[j]? = some v) (shared_i : (positiveShares t ws .trailing)[i]? = some x)
    (shared_j : (positiveShares t ws .trailing)[j]? = some y) (positive : 0 < v) (above : t * w < ws.sum * x) :
    t * v < ws.sum * y := by
  obtain ⟨inside_i, shared_i', flip_i⟩ := positiveShares_trailing_site shared_i
  obtain ⟨inside_j, shared_j', flip_j⟩ := positiveShares_trailing_site shared_j
  have := fromStart_closed t ws.reverse (ws.length - 1 - j) (ws.length - 1 - i) v w y x (by omega)
    (by rw [flip_j]; exact found_j) (by rw [flip_i]; exact found_i) shared_j' shared_i' positive
    (by rw [List.sum_reverse]; exact above)
  rw [List.sum_reverse] at this
  exact this

/-- Over weights that are not all zero, `positiveShares` under `trailing` gives the only list that sums to the total, puts each share within one unit of its exact share, exceeds it only at a positive weight, and exceeds it at every positive weight after one where it does. -/
private theorem positiveShares_trailing_unique (t : Nat) (ws xs : List Nat) (pos : 0 < ws.sum) (same : xs.length = ws.length)
    (fits : ∀ (i w x : Nat), ws[i]? = some w → xs[i]? = some x →
      t * w < ws.sum * x + ws.sum ∧ ws.sum * x ≤ t * w + ws.sum ∧ (t * w < ws.sum * x → 0 < w))
    (closed : ∀ (i j w v x y : Nat), i < j → ws[i]? = some w → ws[j]? = some v → xs[i]? = some x →
      xs[j]? = some y → 0 < v → t * w < ws.sum * x → t * v < ws.sum * y)
    (total : xs.sum = t) : positiveShares t ws .trailing = xs := by
  unfold positiveShares
  rw [fromStart_unique t ws.reverse xs.reverse (by rw [List.sum_reverse]; exact pos) (by simp [same]) ?_ ?_
    (by rw [List.sum_reverse]; exact total), List.reverse_reverse]
  · intro i w x found shared
    obtain ⟨_, found'⟩ := reverse_some found
    obtain ⟨_, shared'⟩ := reverse_some shared
    rw [same] at shared'
    rw [List.sum_reverse]
    exact fits _ w x found' shared'
  · intro i j w v x y before found_i found_j shared_i shared_j positive above
    obtain ⟨inside_i, found_i'⟩ := reverse_some found_i
    obtain ⟨inside_j, found_j'⟩ := reverse_some found_j
    obtain ⟨_, shared_i'⟩ := reverse_some shared_i
    obtain ⟨_, shared_j'⟩ := reverse_some shared_j
    rw [same] at shared_i' shared_j'
    rw [List.sum_reverse] at above ⊢
    exact closed (ws.length - 1 - j) (ws.length - 1 - i) v w y x (by omega) found_j' found_i' shared_j' shared_i'
      positive above

/-- Where every exact share is whole, `fromStart` gives each weight its exact share. -/
private theorem fromStart_whole (t : Nat) (ws : List Nat) (pos : 0 < ws.sum) (whole : ∀ w ∈ ws, t * w % ws.sum = 0) :
    fromStart t ws = floors t ws := by
  have left := leftover t ws pos
  have none : ws.countP (fun w => 0 < t * w % ws.sum) = 0 :=
    List.countP_eq_zero.mpr fun w held => by rw [whole w held]; simp
  rw [none] at left
  have zero : t - (floors t ws).sum = 0 := by omega
  unfold fromStart
  rw [zero]
  exact bumpFront_zero _ ws

/-- Where every exact share is whole, `positiveShares` gives each weight its exact share, from either end. -/
private theorem positiveShares_whole (t : Nat) (ws : List Nat) (rem : Remainder) (pos : 0 < ws.sum)
    (whole : ∀ w ∈ ws, t * w % ws.sum = 0) : positiveShares t ws rem = floors t ws := by
  cases rem with
  | leading => exact fromStart_whole t ws pos whole
  | trailing =>
    unfold positiveShares
    rw [fromStart_whole t ws.reverse (by rw [List.sum_reverse]; exact pos)
      (fun w held => by rw [List.sum_reverse]; exact whole w (List.mem_reverse.mp held))]
    simp [floors, List.map_reverse]

/-- A list that holds a positive number has a positive sum. -/
private theorem sum_pos_of_mem {ws : List Nat} {w : Nat} (held : w ∈ ws) (positive : 0 < w) : 0 < ws.sum := by
  induction ws with
  | nil => cases held
  | cons u ws ih =>
    rw [List.sum_cons]
    rcases List.mem_cons.mp held with same | later
    · omega
    · have := ih later
      omega


/-- The weights of a group run's boundaries read the same from either end. -/
private theorem groupWeights_reverse (dist : Distribution) (n : Nat) :
    (groupWeights dist n).reverse = groupWeights dist n := by
  cases dist <;> simp [groupWeights, List.reverse_replicate]

/-- Some boundary of a group run has a weight, under `jis` at every `n` and under `flush` from two characters. -/
private theorem groupWeights_pos (dist : Distribution) (n : Nat) (weighted : 2 ≤ n ∨ dist = .jis) :
    0 < (groupWeights dist n).sum := by
  cases dist with
  | jis => simp [groupWeights]; omega
  | flush =>
    simp only [reduceCtorEq, or_false] at weighted
    simp [groupWeights]
    omega

/-- Wherever some boundary has a weight, a group run's boundaries spend its whole surplus. -/
theorem groupShares_sum (surplus n : Nat) (rem : Remainder) (dist : Distribution) (weighted : 2 ≤ n ∨ dist = .jis) :
    (groupShares surplus n rem dist).sum = surplus :=
  positiveShares_sum surplus _ rem (groupWeights_pos dist n weighted)

/-- A group run over at least one character opens a space at each of its `n + 1` boundaries. -/
theorem groupShares_length (surplus n : Nat) (rem : Remainder) (dist : Distribution) (positive : 0 < n) :
    (groupShares surplus n rem dist).length = n + 1 := by
  rw [groupShares, positiveShares_length]
  cases dist <;> simp [groupWeights] <;> omega

/-- The units left over from the end give a group run's boundaries the shares they take from the start, in reverse order. -/
theorem groupShares_mirror (surplus n : Nat) (dist : Distribution) :
    groupShares surplus n .trailing dist = (groupShares surplus n .leading dist).reverse := by
  simp only [groupShares, positiveShares, groupWeights_reverse]

/-- Where a boundary of a group run has a positive weight and a whole exact share, the whole shares leave over no more units than there are positive weights before it, so it takes none of them. -/
private theorem group_whole (surplus n : Nat) (dist : Distribution) (weighted : 2 ≤ n ∨ dist = .jis) (i w : Nat)
    (weight : (groupWeights dist n)[i]? = some w) (positive : 0 < w)
    (whole : surplus * w % (groupWeights dist n).sum = 0) :
    surplus - (floors surplus (groupWeights dist n)).sum ≤ ((groupWeights dist n).take i).countP (fun w => 0 < w) := by
  have left := (leftover surplus (groupWeights dist n) (groupWeights_pos dist n weighted)).2
  have held := List.mem_of_getElem? weight
  generalize (groupWeights dist n).sum = W at left whole
  generalize surplus - (floors surplus (groupWeights dist n)).sum = L at left ⊢
  cases dist with
  | jis =>
    simp only [groupWeights, List.mem_cons, List.mem_append, List.mem_replicate, List.not_mem_nil, or_false] at held
    have two : surplus * 2 % W = 0 := by
      rcases held with one | ⟨_, two⟩ | one
      · subst one
        rw [Nat.mul_one] at whole
        rw [Nat.mul_mod, whole, Nat.zero_mul, Nat.zero_mod]
      · subst two
        exact whole
      · subst one
        rw [Nat.mul_one] at whole
        rw [Nat.mul_mod, whole, Nat.zero_mul, Nat.zero_mod]
    simp only [groupWeights, List.countP_cons, List.countP_append, List.countP_replicate, two, Nat.lt_irrefl,
      decide_false, Bool.false_eq_true, ↓reduceIte, List.countP_nil] at left
    cases i with
    | zero =>
      simp only [groupWeights, List.getElem?_cons_zero, Option.some.injEq] at weight
      subst weight
      rw [Nat.mul_one] at whole
      simp only [Nat.mul_one, whole, Nat.lt_irrefl, decide_false, Bool.false_eq_true, ↓reduceIte] at left
      omega
    | succ i =>
      simp only [groupWeights, List.take_succ_cons, List.countP_cons]
      split at left <;> simp <;> omega
  | flush =>
    simp only [groupWeights, List.mem_cons, List.mem_append, List.mem_replicate, List.not_mem_nil, or_false] at held
    have one : w = 1 := by omega
    subst one
    rw [Nat.mul_one] at whole
    simp only [groupWeights, List.countP_cons, List.countP_append, List.countP_replicate, Nat.mul_one, Nat.mul_zero,
      Nat.zero_mod, whole, Nat.lt_irrefl, decide_false, Bool.false_eq_true, ↓reduceIte, List.countP_nil] at left
    omega

/-- `groupShares_quota` from the start, where the units left over go to the first boundaries. -/
private theorem group_quota_leading (surplus n : Nat) (dist : Distribution) (weighted : 2 ≤ n ∨ dist = .jis)
    (i w x : Nat) (weight : (groupWeights dist n)[i]? = some w)
    (share : (fromStart surplus (groupWeights dist n))[i]? = some x) :
    (groupWeights dist n).sum * x < surplus * w + (groupWeights dist n).sum ∧
      surplus * w < (groupWeights dist n).sum * x + (groupWeights dist n).sum := by
  have pos := groupWeights_pos dist n weighted
  have fits := fromStart_fits surplus _ pos i w x weight share
  refine ⟨?_, fits.1⟩
  by_cases bumped : surplus * w < (groupWeights dist n).sum * x
  · have count := fromStart_count surplus _ pos i w x weight share bumped
    refine Decidable.byContradiction fun over => ?_
    have exact : surplus * w = (groupWeights dist n).sum * (x - 1) := by
      rw [Nat.mul_sub_one]
      omega
    have whole : surplus * w % (groupWeights dist n).sum = 0 := by
      rw [exact, Nat.mul_mod_right]
    have := group_whole surplus n dist weighted i w weight (fits.2.2 bumped) whole
    omega
  · omega

/-- Every boundary of a group run takes less than one unit more or less than its exact share: its exact share rounded down or up, and never one more than a whole exact share. -/
theorem groupShares_quota (surplus n : Nat) (rem : Remainder) (dist : Distribution) (weighted : 2 ≤ n ∨ dist = .jis)
    (i w x : Nat) (weight : (groupWeights dist n)[i]? = some w) (share : (groupShares surplus n rem dist)[i]? = some x) :
    (groupWeights dist n).sum * x < surplus * w + (groupWeights dist n).sum ∧
      surplus * w < (groupWeights dist n).sum * x + (groupWeights dist n).sum := by
  cases rem with
  | leading => exact group_quota_leading surplus n dist weighted i w x weight share
  | trailing =>
    rw [groupShares_mirror] at share
    obtain ⟨inside, share'⟩ := reverse_some share
    rw [groupShares, positiveShares, fromStart_length] at inside share'
    have flip := reverse_flip inside
    rw [groupWeights_reverse, weight] at flip
    exact group_quota_leading surplus n dist weighted _ w x flip share'

/-- Under `leading`, a boundary with a weight takes more than its exact share wherever a later boundary does. -/
theorem groupShares_leading_prefix (surplus n : Nat) (dist : Distribution) (i j : Nat) (before : i < j) (w v x y : Nat)
    (weight_first : (groupWeights dist n)[i]? = some w) (weight_second : (groupWeights dist n)[j]? = some v)
    (positive : 0 < w) (share_first : (groupShares surplus n .leading dist)[i]? = some x)
    (share_second : (groupShares surplus n .leading dist)[j]? = some y)
    (above : surplus * v < (groupWeights dist n).sum * y) : surplus * w < (groupWeights dist n).sum * x :=
  fromStart_closed surplus _ i j w v x y before weight_first weight_second share_first share_second positive above

/-- Under `trailing`, a boundary with a weight takes more than its exact share wherever an earlier boundary does. -/
theorem groupShares_trailing_suffix (surplus n : Nat) (dist : Distribution) (i j : Nat) (before : i < j) (w v x y : Nat)
    (weight_first : (groupWeights dist n)[i]? = some w) (weight_second : (groupWeights dist n)[j]? = some v)
    (positive : 0 < v) (share_first : (groupShares surplus n .trailing dist)[i]? = some x)
    (share_second : (groupShares surplus n .trailing dist)[j]? = some y)
    (above : surplus * w < (groupWeights dist n).sum * x) : surplus * v < (groupWeights dist n).sum * y :=
  positiveShares_trailing_closed surplus _ i j w v x y before weight_first weight_second share_first share_second positive above


/-- Under `jis`, a surplus that twice the number of characters divides opens exactly the ratio `1 : 2 : … : 2 : 1`. -/
theorem groupShares_jis_exact (surplus n : Nat) (rem : Remainder) (divides : 2 * n ∣ surplus) :
    groupShares surplus n rem .jis = surplus / (2 * n) :: (List.replicate (n - 1) (surplus / n) ++ [surplus / (2 * n)]) := by
  cases n with
  | zero =>
    rw [Nat.eq_zero_of_zero_dvd divides]
    cases rem <;> decide
  | succ m =>
    have total : (groupWeights .jis (m + 1)).sum = 2 * (m + 1) := by
      simp [groupWeights]
      omega
    unfold groupShares
    rw [positiveShares_whole surplus _ rem (by rw [total]; omega) fun w _ => by
      rw [total]
      exact Nat.mod_eq_zero_of_dvd (Nat.dvd_mul_right_of_dvd divides w)]
    unfold floors
    rw [total]
    simp only [groupWeights, List.map_cons, List.map_append, List.map_replicate, List.map_nil, Nat.mul_one,
      Nat.add_sub_cancel]
    rw [Nat.mul_comm 2 (m + 1), Nat.mul_div_mul_right _ _ (by omega : 0 < 2)]

/-- Under `flush`, a surplus that one less than the number of characters divides opens nothing at the ends and the same space between every two characters. -/
theorem groupShares_flush_exact (surplus n : Nat) (rem : Remainder) (divides : n - 1 ∣ surplus) :
    groupShares surplus n rem .flush = 0 :: (List.replicate (n - 1) (surplus / (n - 1)) ++ [0]) := by
  by_cases few : n ≤ 1
  · rw [show n - 1 = 0 by omega] at divides ⊢
    rw [Nat.eq_zero_of_zero_dvd divides]
    have zero_or_one : n = 0 ∨ n = 1 := by omega
    rcases zero_or_one with rfl | rfl <;> cases rem <;> decide
  · have total : (groupWeights .flush n).sum = n - 1 := by
      simp [groupWeights]
    unfold groupShares
    rw [positiveShares_whole surplus _ rem (by rw [total]; omega) fun w _ => by
      rw [total]
      exact Nat.mod_eq_zero_of_dvd (Nat.dvd_mul_right_of_dvd divides w)]
    unfold floors
    rw [total]
    simp only [groupWeights, List.map_cons, List.map_append, List.map_replicate, List.map_nil, Nat.mul_one,
      Nat.mul_zero, Nat.zero_div]

/-- Two equal positive weights share a total as `halve` splits it, the odd unit on the side `rem` names. -/
private theorem positiveShares_pair (t w : Nat) (rem : Remainder) (positive : 0 < w) :
    positiveShares t [w, w] rem = [(halve rem t).1, (halve rem t).2] := by
  have half : t * w / (w + w) = t / 2 := by
    rw [show w + w = 2 * w by omega, Nat.mul_div_mul_right _ _ positive]
  cases rem <;>
    simp only [positiveShares, fromStart, floors, List.reverse_cons, List.reverse_nil, List.nil_append, List.cons_append,
      List.map_cons, List.map_nil, List.sum_cons, List.sum_nil, Nat.add_zero, half, List.zip_cons_cons, List.zip_nil_right,
      bumpFront, halve] <;>
    repeat' split
  all_goals simp only [List.reverse_cons, List.reverse_nil, List.nil_append, List.cons_append, List.cons.injEq,
    and_true, true_and]
  all_goals omega

/-- One ruby character under `jis` halves the surplus, with the odd unit on the side `adjustment.remainder` names. -/
theorem groupShares_jis_single (surplus : Nat) (rem : Remainder) :
    groupShares surplus 1 rem .jis = [(halve rem surplus).1, (halve rem surplus).2] :=
  positiveShares_pair surplus 1 rem (by omega)

/-- One ruby character under `flush` opens nothing. -/
theorem groupShares_flush_single (surplus : Nat) (rem : Remainder) : groupShares surplus 1 rem .flush = [0, 0] := by
  cases rem <;> simp [groupShares, positiveShares, groupWeights, fromStart, floors, bumpFront]


/-- A base character with more than two ruby characters weighs at least one unit. -/
private theorem weight_pos {run : Run} (expands : 2 < run.count) : 0 < run.weight := by
  unfold Run.weight
  simp only [expands, ↓reduceIte]
  exact Nat.lt_of_lt_of_le (by omega) (Nat.le_max_right _ _)

/-- A base character with at most two ruby characters weighs nothing. -/
private theorem weight_zero {run : Run} (few : run.count ≤ 2) : run.weight = 0 := by
  unfold Run.weight
  simp only [show ¬2 < run.count by omega, ↓reduceIte]

/-- The weight at an index of a compound's weights is the weight of the base character at that index. -/
private theorem weight_found {runs : List Run} {i : Nat} {run : Run} (found : runs[i]? = some run) :
    (runs.map Run.weight)[i]? = some run.weight := by
  rw [List.getElem?_map, found]
  rfl

/-- A compound with a base character of more than two ruby characters has weights whose sum is positive. -/
private theorem weights_pos {runs : List Run} (expands : ∃ run ∈ runs, 2 < run.count) : 0 < (runs.map Run.weight).sum := by
  obtain ⟨run, held, many⟩ := expands
  exact sum_pos_of_mem (List.mem_map_of_mem held) (weight_pos many)

/-- Where a base character carries more than two ruby characters, §F.3's first step assigns the whole spacing. -/
theorem assign_sum (total : Nat) (runs : List Run) (rem : Remainder) (expands : ∃ run ∈ runs, 2 < run.count) :
    (assign total runs rem).sum = total :=
  positiveShares_sum total _ rem (weights_pos expands)

/-- §F.3's first step assigns each base character an amount. -/
theorem assign_length (total : Nat) (runs : List Run) (rem : Remainder) : (assign total runs rem).length = runs.length := by
  rw [assign, positiveShares_length, List.length_map]

/-- §F.3's first step assigns nothing to a base character with at most two ruby characters. -/
theorem assign_unqualified (total : Nat) (runs : List Run) (rem : Remainder) (i : Nat) (run : Run)
    (found : runs[i]? = some run) (few : run.count ≤ 2) : (assign total runs rem)[i]? = some 0 := by
  have inside : i < (assign total runs rem).length := by
    rw [assign_length]
    exact (List.getElem?_eq_some_iff.mp found).1
  rw [List.getElem?_eq_getElem inside]
  congr 1
  refine positiveShares_zero total _ rem i _ ?_ (List.getElem?_eq_getElem inside)
  rw [weight_found found, weight_zero few]

/-- §F.3's first step assigns a qualifying base character less than one unit under its exact share and at most one unit over it. -/
theorem assign_near (total : Nat) (runs : List Run) (rem : Remainder) (i : Nat) (run : Run)
    (found : runs[i]? = some run) (expands : 2 < run.count) (a : Nat) (assigned : (assign total runs rem)[i]? = some a) :
    (runs.map Run.weight).sum * a ≤ total * run.weight + (runs.map Run.weight).sum ∧
      total * run.weight < (runs.map Run.weight).sum * a + (runs.map Run.weight).sum := by
  have fits := positiveShares_fits total _ rem (weights_pos ⟨run, List.mem_of_getElem? found, expands⟩) i _ a
    (weight_found found) assigned
  exact ⟨fits.2.1, fits.1⟩

/-- Under `leading`, a qualifying base character is assigned more than its exact share wherever a later one is. -/
theorem assign_leading_prefix (total : Nat) (runs : List Run) (i j : Nat) (before : i < j) (first second : Run)
    (found_first : runs[i]? = some first) (found_second : runs[j]? = some second) (expands : 2 < first.count)
    (a b : Nat) (assigned_first : (assign total runs .leading)[i]? = some a)
    (assigned_second : (assign total runs .leading)[j]? = some b)
    (above : total * second.weight < (runs.map Run.weight).sum * b) : total * first.weight < (runs.map Run.weight).sum * a :=
  fromStart_closed total _ i j _ _ a b before (weight_found found_first) (weight_found found_second) assigned_first
    assigned_second (weight_pos expands) above

/-- Under `trailing`, a qualifying base character is assigned more than its exact share wherever an earlier one is. -/
theorem assign_trailing_suffix (total : Nat) (runs : List Run) (i j : Nat) (before : i < j) (first second : Run)
    (found_first : runs[i]? = some first) (found_second : runs[j]? = some second) (expands : 2 < second.count)
    (a b : Nat) (assigned_first : (assign total runs .trailing)[i]? = some a)
    (assigned_second : (assign total runs .trailing)[j]? = some b)
    (above : total * first.weight < (runs.map Run.weight).sum * a) : total * second.weight < (runs.map Run.weight).sum * b :=
  positiveShares_trailing_closed total _ i j _ _ a b before (weight_found found_first) (weight_found found_second) assigned_first
    assigned_second (weight_pos expands) above

/-- The first step can assign a base character a whole unit more than its exact share: of a total of 2 over weights 2, 1 and 1 from the start, the first base character has an exact share of 1, which is whole, and is assigned 2. -/
theorem assign_exceeds_quota :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (i : Nat) (run : Run) (a : Nat),
      runs[i]? = some run ∧ 2 < run.count ∧ (assign total runs rem)[i]? = some a ∧
        (runs.map Run.weight).sum * a = total * run.weight + (runs.map Run.weight).sum :=
  ⟨2, [⟨3, 2⟩, ⟨3, 1⟩, ⟨3, 1⟩], .leading, 0, ⟨3, 2⟩, 2, by decide⟩

/-- The two sides of a base character in the second step hold its whole assignment. -/
private theorem sidesAt_sum (rem : Remainder) (edges : Edges) (n i a : Nat) :
    (sidesAt rem edges n i a).1 + (sidesAt rem edges n i a).2 = a := by
  unfold sidesAt
  split <;> (try cases rem) <;> simp [halve] <;> omega

/-- §F.3's second step splits each base character's assignment into the two sides without losing or adding any. -/
theorem twoStep_conserves (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) :
    (twoStep total runs rem edges).map (fun sides => sides.1 + sides.2) = assign total runs rem := by
  apply List.ext_getElem?
  intro i
  rw [List.getElem?_map, twoStep, List.getElem?_mapIdx]
  cases (assign total runs rem)[i]? with
  | none => rfl
  | some a => simp only [Option.map_some, sidesAt_sum]

/-- `addFirst` adds its amount to the sum of the boundaries. -/
private theorem addFirst_sum (a : Nat) (boundaries : List Nat) : (addFirst a boundaries).sum = a + boundaries.sum := by
  cases boundaries <;> simp [addFirst] <;> omega

/-- The boundaries of a compound hold everything its base characters open on either side. -/
private theorem gaps_sum : ∀ (sides : List (Nat × Nat)), (gaps sides).sum = (sides.map fun s => s.1 + s.2).sum
  | [] => rfl
  | (before, after) :: rest => by
    rw [gaps, List.sum_cons, addFirst_sum, gaps_sum rest, List.map_cons, List.sum_cons]
    omega

/-- Where a base character carries more than two ruby characters, the boundaries of a compound hold the whole spacing. -/
theorem twoStep_gaps_sum (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges)
    (expands : ∃ run ∈ runs, 2 < run.count) : (gaps (twoStep total runs rem edges)).sum = total := by
  rw [gaps_sum, twoStep_conserves, assign_sum total runs rem expands]

/-- At the line head, the first base character opens its whole assignment after it, unless the compound is at the line end as well and has no other base character. -/
theorem twoStep_head (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) (head : edges.head = true)
    (apart : edges.tail = false ∨ 2 ≤ runs.length) :
    (twoStep total runs rem edges).head? = (assign total runs rem).head?.map (fun a => (0, a)) := by
  rw [List.head?_eq_getElem?, List.head?_eq_getElem?, twoStep, List.getElem?_mapIdx]
  cases (assign total runs rem)[0]? with
  | none => rfl
  | some a =>
    have second : (edges.tail && 0 + 1 == runs.length) = false := by
      rcases apart with alone | many
      · rw [alone, Bool.false_and]
      · simp only [Nat.zero_add, Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq]
        omega
    simp only [Option.map_some, sidesAt, head, beq_self_eq_true, Bool.and_self, second]

/-- At the line end, the last base character opens its whole assignment before it, unless the compound is at the line head as well and has no other base character. -/
theorem twoStep_tail (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) (tail : edges.tail = true)
    (apart : edges.head = false ∨ 2 ≤ runs.length) :
    (twoStep total runs rem edges).getLast? = (assign total runs rem).getLast?.map (fun a => (a, 0)) := by
  rw [List.getLast?_eq_getElem?, List.getLast?_eq_getElem?, twoStep, List.getElem?_mapIdx, List.length_mapIdx,
    assign_length]
  cases found : (assign total runs rem)[runs.length - 1]? with
  | none => rfl
  | some a =>
    have inside : 0 < runs.length := by
      refine Nat.pos_of_ne_zero fun zero => ?_
      have len := assign_length total runs rem
      rw [List.getElem?_eq_none (by omega)] at found
      cases found
    have first : (edges.head && runs.length - 1 == 0) = false := by
      rcases apart with alone | many
      · rw [alone, Bool.false_and]
      · simp only [Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq]
        omega
    have last : (runs.length - 1 + 1 == runs.length) = true := by
      simp only [beq_iff_eq]
      omega
    simp only [Option.map_some, sidesAt, tail, first, last, Bool.true_and]

/-- A base character at neither line edge, or at both, halves its assignment, with the odd unit on the side `adjustment.remainder` names. -/
theorem twoStep_halves (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) (i : Nat)
    (plain : (edges.head && i == 0) = (edges.tail && i + 1 == runs.length)) :
    (twoStep total runs rem edges)[i]? = (assign total runs rem)[i]?.map (halve rem) := by
  rw [twoStep, List.getElem?_mapIdx]
  congr 1
  funext a
  unfold sidesAt
  revert plain
  cases (edges.head && i == 0) <;> cases (edges.tail && i + 1 == runs.length) <;> simp


/-- At a line edge, even assignments do not make the two steps a division of the total that follows §F.3's edge rule: a total of 8 over four base characters of weights 1, 1, 2 and 2 at the line end assigns 2 to each, and the two steps open 1, 2, 2, 3 and 0, while the boundary before the last base character, weighed 6 of 12 by `edgeWeights`, has an exact share of 4. -/
theorem twoStep_ne_direct_at_edge :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) (halves : List Nat) (k g w e : Nat),
      (edges.head = true ∨ edges.tail = true) ∧ assign total runs rem = halves.map (fun half => 2 * half) ∧
        0 ∉ halves ∧ (gaps (twoStep total runs rem edges))[k]? = some g ∧ (edgeWeights runs edges)[k]? = some w ∧
          total * w = (edgeWeights runs edges).sum * e ∧ g ≠ e :=
  ⟨8, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 2⟩, ⟨3, 2⟩], .leading, ⟨false, true⟩, [1, 1, 1, 1], 3, 3, 6, 4, by decide⟩

/-- The two steps can equal `directGaps` where an assignment is odd: a total of 3 over two qualifying base characters of weights 1 and 2 assigns them 1 and 2, and both ways open 1, 1 and 1. -/
theorem twoStep_eq_direct_with_odd :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a b : Nat),
      2 < first.count ∧ 2 < second.count ∧ assign total [first, second] rem = [a, b] ∧ 0 < a ∧ 0 < b ∧
        gaps (twoStep total [first, second] rem ⟨false, false⟩) = directGaps total [first, second] rem ∧
          (a % 2 = 1 ∨ b % 2 = 1) :=
  ⟨3, ⟨3, 1⟩, ⟨3, 2⟩, .leading, 1, 2, by decide⟩

/-- The two steps can differ from `directGaps` at a boundary beside an even assignment: a total of 3 over two qualifying base characters of weights 1 and 2 from the end assigns them 1 and 2, and the boundary after the second takes 1 in two steps and 2 in one, although its exact share, 1, is whole. -/
theorem twoStep_differs_beside_even :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a : Nat),
      2 < first.count ∧ 2 < second.count ∧ (assign total [first, second] rem).getLast? = some a ∧ 0 < a ∧
        a % 2 = 0 ∧
          (gaps (twoStep total [first, second] rem ⟨false, false⟩)).getLast? ≠
            (directGaps total [first, second] rem).getLast? :=
  ⟨3, ⟨3, 1⟩, ⟨3, 2⟩, .trailing, 2, by decide⟩

/-- Over one base character the two steps open what `directGaps` opens, whatever the parity of its assignment. -/
theorem twoStep_eq_direct_single (total : Nat) (run : Run) (rem : Remainder) :
    gaps (twoStep total [run] rem ⟨false, false⟩) = directGaps total [run] rem := by
  have bounds : boundaryWeights [run] = [run.weight, run.weight] := by
    simp [boundaryWeights, gaps, addFirst]
  unfold directGaps
  rw [bounds]
  by_cases positive : 0 < run.weight
  · have assigned : assign total [run] rem = [total] := by
      unfold assign
      rw [positiveShares_whole total _ rem (by simp; omega) fun w held => by
        simp only [List.map_cons, List.map_nil, List.mem_singleton] at held
        subst held
        simp]
      simp [floors, Nat.mul_div_cancel _ positive]
    rw [positiveShares_pair total run.weight rem positive]
    simp [twoStep, assigned, gaps, addFirst, sidesAt]
  · have zero : run.weight = 0 := by omega
    cases rem <;> simp [twoStep, assign, positiveShares, fromStart, floors, bumpFront, zero, gaps, addFirst, sidesAt, halve]

/-- Away from the line edges, even assignments make the two steps `directGaps` and not a division by the largest remainders: a total of 8 over four base characters of weights 1, 1, 2 and 2 from the start assigns 2 to each, and the two steps and `directGaps` open 1, 2, 2, 2 and 1, while `largestRemainder` over `boundaryWeights`, 1, 2, 3, 4 and 2, whose exact shares have the fractional parts 2/3, 1/3, 0, 2/3 and 1/3, gives its two units left over to the first boundary and the fourth and opens 1, 1, 2, 3 and 1. -/
theorem twoStep_ne_largestRemainder_of_even :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (halves : List Nat),
      assign total runs rem = halves.map (fun half => 2 * half) ∧ 0 ∉ halves ∧
        gaps (twoStep total runs rem ⟨false, false⟩) = directGaps total runs rem ∧
          gaps (twoStep total runs rem ⟨false, false⟩) ≠ largestRemainder total (boundaryWeights runs) rem :=
  ⟨8, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 2⟩, ⟨3, 2⟩], .leading, [1, 1, 1, 1], by decide⟩

/-- Where the two steps differ from `directGaps` beside an even assignment, the rule for the units left over can be all that differs: at `twoStep_differs_beside_even`'s input, a total of 3 over two base characters of weights 1 and 2 from the end, assigned 1 and 2, the two steps open 0, 2 and 1 and `directGaps` 0, 1 and 2, while `largestRemainder` over `boundaryWeights`, 1, 3 and 2, whose exact shares have the fractional parts 1/2, 1/2 and 0, gives its unit left over to the middle boundary, the nearer the end of the two, and opens 0, 2 and 1. -/
theorem twoStep_eq_largestRemainder_beside_even :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a : Nat),
      2 < first.count ∧ 2 < second.count ∧ (assign total [first, second] rem).getLast? = some a ∧ 0 < a ∧
        a % 2 = 0 ∧
          (gaps (twoStep total [first, second] rem ⟨false, false⟩)).getLast? ≠
            (directGaps total [first, second] rem).getLast? ∧
          gaps (twoStep total [first, second] rem ⟨false, false⟩) =
            largestRemainder total (boundaryWeights [first, second]) rem :=
  ⟨3, ⟨3, 1⟩, ⟨3, 2⟩, .trailing, 2, by decide⟩

/-- The two steps can differ from a division by the largest remainders at a boundary between two even assignments, where they are `directGaps`: a total of 7 over three base characters of weights 1, 1 and 2 from the end assigns 1, 2 and 4, and the two steps and `directGaps` open 0, 2, 3 and 2, while `largestRemainder` over `boundaryWeights`, 1, 2, 3 and 2, whose exact shares have the fractional parts 7/8, 3/4, 5/8 and 3/4, gives its three units left over to every boundary but the third and opens 1, 2, 2 and 2, a unit less at the boundary between the second base character and the third. -/
theorem twoStep_differs_largestRemainder_beside_even :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (k a b g d : Nat),
      (assign total runs rem)[k]? = some a ∧ (assign total runs rem)[k + 1]? = some b ∧ 0 < a ∧ 0 < b ∧
        a % 2 = 0 ∧ b % 2 = 0 ∧ (gaps (twoStep total runs rem ⟨false, false⟩))[k + 1]? = some g ∧
          (largestRemainder total (boundaryWeights runs) rem)[k + 1]? = some d ∧ g ≠ d ∧
            gaps (twoStep total runs rem ⟨false, false⟩) = directGaps total runs rem :=
  ⟨7, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 2⟩], .trailing, 1, 2, 4, 3, 2, by decide⟩

/-- The two steps can equal a division by the largest remainders where an assignment is odd: at `twoStep_eq_direct_with_odd`'s input, a total of 3 over two base characters of weights 1 and 2 from the start, assigned 1 and 2, `largestRemainder` over `boundaryWeights`, 1, 3 and 2, whose exact shares have the fractional parts 1/2, 1/2 and 0, gives its unit left over to the first boundary, the nearer the start of the two, and opens 1, 1 and 1, as the two steps do. -/
theorem twoStep_eq_largestRemainder_with_odd :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a b : Nat),
      2 < first.count ∧ 2 < second.count ∧ assign total [first, second] rem = [a, b] ∧ 0 < a ∧ 0 < b ∧
        gaps (twoStep total [first, second] rem ⟨false, false⟩) =
          largestRemainder total (boundaryWeights [first, second]) rem ∧
          (a % 2 = 1 ∨ b % 2 = 1) :=
  ⟨3, ⟨3, 1⟩, ⟨3, 2⟩, .leading, 1, 2, by decide⟩


/-- The space at each boundary is the space after the base character before it and the space before the one after it, with nothing past either end. -/
private theorem gaps_zipWith : ∀ (sides : List (Nat × Nat)),
    gaps sides = List.zipWith (· + ·) (0 :: sides.map Prod.snd) (sides.map Prod.fst ++ [0])
  | [] => rfl
  | (before, after) :: rest => by
    rw [gaps, gaps_zipWith rest]
    cases rest with
    | nil => simp [addFirst]
    | cons next rest => simp [addFirst]

/-- The list padded with zero at both ends holds zero at index `0`, and the list's element at `i - 1` at any other index `i`, zero past the end. -/
private theorem padded_eq (l : List Nat) (i : Nat) :
    ((0 :: l ++ [0])[i]?).getD 0 = if i = 0 then 0 else (l[i - 1]?).getD 0 := by
  cases i with
  | zero => simp
  | succ k =>
    simp only [List.cons_append, List.getElem?_cons_succ, Nat.add_one_ne_zero, ↓reduceIte, Nat.add_sub_cancel,
      List.getElem?_append]
    split
    · rfl
    · rw [List.getElem?_eq_none (l := l) (by omega), List.getElem?_singleton]
      split <;> rfl

/-- The boundary at index `j` of a list padded with zero at both ends sums its elements at `j` and `j + 1`. -/
private theorem padded_zipWith (l : List Nat) (j v : Nat)
    (found : (List.zipWith (· + ·) (0 :: l) (l ++ [0]))[j]? = some v) :
    j ≤ l.length ∧ v = ((0 :: l ++ [0])[j]?).getD 0 + ((0 :: l ++ [0])[j + 1]?).getD 0 := by
  rw [List.getElem?_zipWith] at found
  have inside : j ≤ l.length := by
    refine Decidable.byContradiction fun outside => ?_
    rw [List.getElem?_eq_none (l := 0 :: l) (by simp; omega)] at found
    cases found
  refine ⟨inside, ?_⟩
  have first : (0 :: l)[j]? = some (((0 :: l ++ [0])[j]?).getD 0) := by
    rw [List.getElem?_append_left (by simp; omega), List.getElem?_eq_getElem (by simp; omega)]
    rfl
  have second : (l ++ [0])[j]? = some (((0 :: l ++ [0])[j + 1]?).getD 0) := by
    rw [List.cons_append, List.getElem?_cons_succ, List.getElem?_eq_getElem (by simp; omega)]
    rfl
  rw [first, second] at found
  simp only [Option.some.injEq] at found
  exact found.symm

/-- At an index of two lists of one length padded with zero at both ends, both hold zero, or both hold the elements at one index of the lists. -/
private theorem padded_cases (ws xs : List Nat) (same : xs.length = ws.length) (i : Nat) :
    (((0 :: ws ++ [0])[i]?).getD 0 = 0 ∧ ((0 :: xs ++ [0])[i]?).getD 0 = 0) ∨
      ∃ k w x, ws[k]? = some w ∧ xs[k]? = some x ∧
        ((0 :: ws ++ [0])[i]?).getD 0 = w ∧ ((0 :: xs ++ [0])[i]?).getD 0 = x ∧ i = k + 1 := by
  rw [padded_eq, padded_eq]
  cases i with
  | zero => exact Or.inl ⟨rfl, rfl⟩
  | succ k =>
    simp only [Nat.add_one_ne_zero, ↓reduceIte, Nat.add_sub_cancel]
    by_cases inside : k < ws.length
    · refine Or.inr ⟨k, ws[k], xs[k]'(by omega), List.getElem?_eq_getElem inside,
        List.getElem?_eq_getElem (by omega), ?_, ?_, rfl⟩
      · rw [List.getElem?_eq_getElem inside]; rfl
      · rw [List.getElem?_eq_getElem (by omega)]; rfl
    · left
      rw [List.getElem?_eq_none (by omega), List.getElem?_eq_none (by omega)]
      exact ⟨rfl, rfl⟩

/-- Halving each element of a list and padding it with zero is padding it and halving each element. -/
private theorem padded_half (l : List Nat) (i : Nat) :
    ((0 :: l.map (· / 2) ++ [0])[i]?).getD 0 = ((0 :: l ++ [0])[i]?).getD 0 / 2 := by
  rw [padded_eq, padded_eq]
  split
  · rfl
  · rw [List.getElem?_map]
    cases l[i - 1]? <;> rfl

/-- Twice `W` times the halves of two even numbers is `W` times the two numbers. -/
private theorem doubled (W a b : Nat) (even_a : a % 2 = 0) (even_b : b % 2 = 0) :
    (W + W) * (a / 2 + b / 2) = W * a + W * b := by
  have ha : W * a = W * (a / 2) + W * (a / 2) := by
    rw [← Nat.mul_add]
    congr 1
    omega
  have hb : W * b = W * (b / 2) + W * (b / 2) := by
    rw [← Nat.mul_add]
    congr 1
    omega
  rw [Nat.add_mul, Nat.mul_add]
  omega

/-- A boundary between two base characters whose assignments are even and lie within one unit of their exact shares over `W` takes, from the two halves beside it, a share within one unit of its exact share over `W + W`, which exceeds it only where the boundary has a weight. -/
private theorem boundary_fits (t W w₁ w₂ a₁ a₂ : Nat)
    (fits₁ : t * w₁ < W * a₁ + W ∧ W * a₁ ≤ t * w₁ + W ∧ (t * w₁ < W * a₁ → 0 < w₁))
    (fits₂ : t * w₂ < W * a₂ + W ∧ W * a₂ ≤ t * w₂ + W ∧ (t * w₂ < W * a₂ → 0 < w₂))
    (even₁ : a₁ % 2 = 0) (even₂ : a₂ % 2 = 0) :
    t * (w₁ + w₂) < (W + W) * (a₁ / 2 + a₂ / 2) + (W + W) ∧
      (W + W) * (a₁ / 2 + a₂ / 2) ≤ t * (w₁ + w₂) + (W + W) ∧
        (t * (w₁ + w₂) < (W + W) * (a₁ / 2 + a₂ / 2) → 0 < w₁ + w₂) := by
  rw [doubled W a₁ a₂ even₁ even₂, Nat.mul_add]
  refine ⟨by omega, by omega, fun above => ?_⟩
  by_cases first : t * w₁ < W * a₁
  · have := fits₁.2.2 first
    omega
  · have := fits₂.2.2 (by omega)
    omega

/-- Where the assignments take a unit more to every positive weight before one that exceeds its exact share, every base character up to one that exceeds it takes at least its exact share, and more where it has a weight. -/
private theorem below_bumped (t W : Nat) (wE aE : Nat → Nat)
    (closed : ∀ d c, d < c → 0 < wE d → t * wE c < W * aE c → t * wE d < W * aE d)
    (c : Nat) (bumped : t * wE c < W * aE c) (d : Nat) (le : d ≤ c) :
    t * wE d ≤ W * aE d ∧ (0 < wE d → t * wE d < W * aE d) := by
  by_cases same : d = c
  · subst same
    exact ⟨Nat.le_of_lt bumped, fun _ => bumped⟩
  · by_cases positive : 0 < wE d
    · have := closed d c (by omega) positive bumped
      exact ⟨Nat.le_of_lt this, fun _ => this⟩
    · have zero : t * wE d = 0 := by rw [show wE d = 0 by omega, Nat.mul_zero]
      exact ⟨by omega, fun p => absurd p positive⟩

/-- Where the assignments take a unit more to every positive weight after one that exceeds its exact share, every base character from one that exceeds it on takes at least its exact share, and more where it has a weight. -/
private theorem above_bumped (t W : Nat) (wE aE : Nat → Nat)
    (closed : ∀ d c, d < c → 0 < wE c → t * wE d < W * aE d → t * wE c < W * aE c)
    (c : Nat) (bumped : t * wE c < W * aE c) (d : Nat) (ge : c ≤ d) :
    t * wE d ≤ W * aE d ∧ (0 < wE d → t * wE d < W * aE d) := by
  by_cases same : d = c
  · subst same
    exact ⟨Nat.le_of_lt bumped, fun _ => bumped⟩
  · by_cases positive : 0 < wE d
    · have := closed c d (by omega) positive bumped
      exact ⟨Nat.le_of_lt this, fun _ => this⟩
    · have zero : t * wE d = 0 := by rw [show wE d = 0 by omega, Nat.mul_zero]
      exact ⟨by omega, fun p => absurd p positive⟩

/-- A boundary that exceeds its exact share lies beside a base character that exceeds its own, so a boundary with a weight before it lies beside base characters that all reach theirs, one of them beyond it, and exceeds its exact share too. -/
private theorem boundary_closed_leading (t W : Nat) (wE aE : Nat → Nat)
    (closed : ∀ d c, d < c → 0 < wE d → t * wE c < W * aE c → t * wE d < W * aE d)
    (even : ∀ i, aE i % 2 = 0) (i j : Nat) (before : i < j) (positive : 0 < wE i + wE (i + 1))
    (above : t * (wE j + wE (j + 1)) < (W + W) * (aE j / 2 + aE (j + 1) / 2)) :
    t * (wE i + wE (i + 1)) < (W + W) * (aE i / 2 + aE (i + 1) / 2) := by
  rw [doubled W _ _ (even _) (even _), Nat.mul_add] at above ⊢
  obtain ⟨c, bumped, late⟩ : ∃ c, t * wE c < W * aE c ∧ i + 1 ≤ c := by
    by_cases first : t * wE j < W * aE j
    · exact ⟨j, first, by omega⟩
    · exact ⟨j + 1, by omega, by omega⟩
  have low := below_bumped t W wE aE closed c bumped i (by omega)
  have high := below_bumped t W wE aE closed c bumped (i + 1) late
  by_cases first : 0 < wE i
  · have := low.2 first
    omega
  · have := high.2 (by omega)
    omega

/-- A boundary that exceeds its exact share lies beside a base character that exceeds its own, so a boundary with a weight after it lies beside base characters that all reach theirs, one of them beyond it, and exceeds its exact share too. -/
private theorem boundary_closed_trailing (t W : Nat) (wE aE : Nat → Nat)
    (closed : ∀ d c, d < c → 0 < wE c → t * wE d < W * aE d → t * wE c < W * aE c)
    (even : ∀ i, aE i % 2 = 0) (i j : Nat) (before : i < j) (positive : 0 < wE j + wE (j + 1))
    (above : t * (wE i + wE (i + 1)) < (W + W) * (aE i / 2 + aE (i + 1) / 2)) :
    t * (wE j + wE (j + 1)) < (W + W) * (aE j / 2 + aE (j + 1) / 2) := by
  rw [doubled W _ _ (even _) (even _), Nat.mul_add] at above ⊢
  obtain ⟨c, bumped, early⟩ : ∃ c, t * wE c < W * aE c ∧ c ≤ j := by
    by_cases first : t * wE i < W * aE i
    · exact ⟨i, first, by omega⟩
    · exact ⟨i + 1, by omega, by omega⟩
  have low := above_bumped t W wE aE closed c bumped j early
  have high := above_bumped t W wE aE closed c bumped (j + 1) (by omega)
  by_cases first : 0 < wE j
  · have := low.2 first
    omega
  · have := high.2 (by omega)
    omega


/-- The sum of each weight counted twice is the sum of the weights twice. -/
private theorem sum_map_double (runs : List Run) :
    (runs.map fun run => run.weight + run.weight).sum = (runs.map Run.weight).sum + (runs.map Run.weight).sum := by
  induction runs with
  | nil => rfl
  | cons run runs ih =>
    simp only [List.map_cons, List.sum_cons, ih]
    omega

/-- Where every assignment is even, the halves of the assignments summed at each boundary are the one division of the total over the boundaries, since they satisfy what characterizes it. -/
private theorem halves_direct (t : Nat) (ws : List Nat) (rem : Remainder) (even : ∀ a ∈ positiveShares t ws rem, a % 2 = 0)
    (conserved : (List.zipWith (· + ·) (0 :: (positiveShares t ws rem).map (· / 2)) ((positiveShares t ws rem).map (· / 2) ++ [0])).sum =
      (positiveShares t ws rem).sum)
    (doubled_sum : (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum = ws.sum + ws.sum) :
    List.zipWith (· + ·) (0 :: (positiveShares t ws rem).map (· / 2)) ((positiveShares t ws rem).map (· / 2) ++ [0]) =
      positiveShares t (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])) rem := by
  have same := positiveShares_length t ws rem
  have evenE : ∀ (i : Nat), ((0 :: positiveShares t ws rem ++ [0])[i]?).getD 0 % 2 = 0 := by
    intro i
    rcases padded_cases ws (positiveShares t ws rem) same i with ⟨_, ha⟩ | ⟨k, w, x, _, fx, _, ha, _⟩
    · rw [ha]
    · rw [ha]
      exact even x (List.mem_of_getElem? fx)
  have lengths : (List.zipWith (· + ·) (0 :: (positiveShares t ws rem).map (· / 2))
      ((positiveShares t ws rem).map (· / 2) ++ [0])).length = (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).length := by
    simp [same]
  by_cases pos : 0 < ws.sum
  · have fitsE : ∀ (i : Nat), t * ((0 :: ws ++ [0])[i]?).getD 0 < ws.sum * ((0 :: positiveShares t ws rem ++ [0])[i]?).getD 0 + ws.sum ∧
        ws.sum * ((0 :: positiveShares t ws rem ++ [0])[i]?).getD 0 ≤ t * ((0 :: ws ++ [0])[i]?).getD 0 + ws.sum ∧
          (t * ((0 :: ws ++ [0])[i]?).getD 0 < ws.sum * ((0 :: positiveShares t ws rem ++ [0])[i]?).getD 0 →
            0 < ((0 :: ws ++ [0])[i]?).getD 0) := by
      intro i
      rcases padded_cases ws (positiveShares t ws rem) same i with ⟨hw, ha⟩ | ⟨k, w, x, fw, fx, hw, ha, _⟩
      · rw [hw, ha, Nat.mul_zero, Nat.mul_zero]
        exact ⟨by omega, by omega, fun h => absurd h (Nat.lt_irrefl 0)⟩
      · rw [hw, ha]
        exact positiveShares_fits t ws rem pos k w x fw fx
    have boundaryE : ∀ (j v z : Nat), (List.zipWith (· + ·) (0 :: ws) (ws ++ [0]))[j]? = some v →
        (List.zipWith (· + ·) (0 :: (positiveShares t ws rem).map (· / 2)) ((positiveShares t ws rem).map (· / 2) ++ [0]))[j]? = some z →
          v = ((0 :: ws ++ [0])[j]?).getD 0 + ((0 :: ws ++ [0])[j + 1]?).getD 0 ∧
            z = ((0 :: positiveShares t ws rem ++ [0])[j]?).getD 0 / 2 + ((0 :: positiveShares t ws rem ++ [0])[j + 1]?).getD 0 / 2 := by
      intro j v z fv fz
      obtain ⟨_, hv⟩ := padded_zipWith ws j v fv
      obtain ⟨_, hz⟩ := padded_zipWith _ j z fz
      rw [padded_half, padded_half] at hz
      exact ⟨hv, hz⟩
    have fitsB : ∀ (j v z : Nat), (List.zipWith (· + ·) (0 :: ws) (ws ++ [0]))[j]? = some v →
        (List.zipWith (· + ·) (0 :: (positiveShares t ws rem).map (· / 2)) ((positiveShares t ws rem).map (· / 2) ++ [0]))[j]? = some z →
          t * v < (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum * z + (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum ∧
            (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum * z ≤ t * v + (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum ∧
              (t * v < (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum * z → 0 < v) := by
      intro j v z fv fz
      obtain ⟨hv, hz⟩ := boundaryE j v z fv fz
      rw [doubled_sum, hv, hz]
      exact boundary_fits t ws.sum _ _ _ _ (fitsE j) (fitsE (j + 1)) (evenE j) (evenE (j + 1))
    have total : (List.zipWith (· + ·) (0 :: (positiveShares t ws rem).map (· / 2))
        ((positiveShares t ws rem).map (· / 2) ++ [0])).sum = t := by
      rw [conserved, positiveShares_sum t ws rem pos]
    have bpos : 0 < (List.zipWith (· + ·) (0 :: ws) (ws ++ [0])).sum := by
      rw [doubled_sum]
      omega
    cases rem with
    | leading =>
      have closedE : ∀ (d c : Nat), d < c → 0 < ((0 :: ws ++ [0])[d]?).getD 0 →
          t * ((0 :: ws ++ [0])[c]?).getD 0 < ws.sum * ((0 :: positiveShares t ws .leading ++ [0])[c]?).getD 0 →
            t * ((0 :: ws ++ [0])[d]?).getD 0 < ws.sum * ((0 :: positiveShares t ws .leading ++ [0])[d]?).getD 0 := by
        intro d c before positive bumped
        rcases padded_cases ws (positiveShares t ws .leading) same d with ⟨hw, _⟩ | ⟨k, w, x, fw, fx, hw, ha, hd⟩
        · rw [hw] at positive
          exact absurd positive (Nat.lt_irrefl 0)
        · rcases padded_cases ws (positiveShares t ws .leading) same c with ⟨hw', ha'⟩ | ⟨k', w', x', fw', fx', hw', ha', hc⟩
          · rw [hw', ha', Nat.mul_zero, Nat.mul_zero] at bumped
            exact absurd bumped (Nat.lt_irrefl 0)
          · rw [hw, ha]
            rw [hw', ha'] at bumped
            rw [hw] at positive
            exact fromStart_closed t ws k k' w w' x x' (by omega) fw fw' fx fx' positive bumped
      symm
      refine fromStart_unique t _ _ bpos lengths fitsB ?_ total
      intro i j w v x y before fi fj si sj positive above
      obtain ⟨hw, hx⟩ := boundaryE i w x fi si
      obtain ⟨hv, hy⟩ := boundaryE j v y fj sj
      rw [hw] at positive
      rw [doubled_sum, hv, hy] at above
      rw [doubled_sum, hw, hx]
      exact boundary_closed_leading t ws.sum _ _ closedE evenE i j before positive above
    | trailing =>
      have closedE : ∀ (d c : Nat), d < c → 0 < ((0 :: ws ++ [0])[c]?).getD 0 →
          t * ((0 :: ws ++ [0])[d]?).getD 0 < ws.sum * ((0 :: positiveShares t ws .trailing ++ [0])[d]?).getD 0 →
            t * ((0 :: ws ++ [0])[c]?).getD 0 < ws.sum * ((0 :: positiveShares t ws .trailing ++ [0])[c]?).getD 0 := by
        intro d c before positive bumped
        rcases padded_cases ws (positiveShares t ws .trailing) same c with ⟨hw, _⟩ | ⟨k, w, x, fw, fx, hw, ha, hc⟩
        · rw [hw] at positive
          exact absurd positive (Nat.lt_irrefl 0)
        · rcases padded_cases ws (positiveShares t ws .trailing) same d with ⟨hw', ha'⟩ | ⟨k', w', x', fw', fx', hw', ha', hd⟩
          · rw [hw', ha', Nat.mul_zero, Nat.mul_zero] at bumped
            exact absurd bumped (Nat.lt_irrefl 0)
          · rw [hw, ha]
            rw [hw', ha'] at bumped
            rw [hw] at positive
            exact positiveShares_trailing_closed t ws k' k w' w x' x (by omega) fw' fw fx' fx positive bumped
      symm
      refine positiveShares_trailing_unique t _ _ bpos lengths fitsB ?_ total
      intro i j w v x y before fi fj si sj positive above
      obtain ⟨hw, hx⟩ := boundaryE i w x fi si
      obtain ⟨hv, hy⟩ := boundaryE j v y fj sj
      rw [hv] at positive
      rw [doubled_sum, hw, hx] at above
      rw [doubled_sum, hv, hy]
      exact boundary_closed_trailing t ws.sum _ _ closedE evenE i j before positive above
  · have zeros : ∀ (i : Nat), ((0 :: ws ++ [0])[i]?).getD 0 = 0 ∧ ((0 :: positiveShares t ws rem ++ [0])[i]?).getD 0 = 0 := by
      intro i
      rcases padded_cases ws (positiveShares t ws rem) same i with ⟨hw, ha⟩ | ⟨k, w, x, fw, fx, hw, ha, _⟩
      · exact ⟨hw, ha⟩
      · have zero : w = 0 := List.sum_eq_zero_iff_forall_eq_nat.mp (by omega) w (List.mem_of_getElem? fw)
        subst zero
        exact ⟨hw, by rw [ha]; exact positiveShares_zero t ws rem k x fw fx⟩
    apply List.ext_getElem (by rw [lengths, positiveShares_length])
    intro j inside_y inside_s
    have fv := List.getElem?_eq_getElem (l := List.zipWith (· + ·) (0 :: ws) (ws ++ [0])) (i := j)
      (by rw [← lengths]; exact inside_y)
    obtain ⟨_, hv⟩ := padded_zipWith ws j _ fv
    obtain ⟨_, hz⟩ := padded_zipWith _ j _ (List.getElem?_eq_getElem inside_y)
    rw [padded_half, padded_half, (zeros j).2, (zeros (j + 1)).2] at hz
    rw [(zeros j).1, (zeros (j + 1)).1] at hv
    rw [hz, positiveShares_zero t _ rem j _ (by rw [fv, hv]) (List.getElem?_eq_getElem inside_s)]

/-- Away from the line edges, where every assignment is even, the two steps open at each boundary what `directGaps` opens there. -/
theorem twoStep_eq_direct_of_even (total : Nat) (runs : List Run) (rem : Remainder)
    (even : ∀ a ∈ assign total runs rem, a % 2 = 0) :
    gaps (twoStep total runs rem ⟨false, false⟩) = directGaps total runs rem := by
  have halves : twoStep total runs rem ⟨false, false⟩ = (assign total runs rem).map fun a => (a / 2, a / 2) := by
    apply List.ext_getElem?
    intro i
    rw [twoStep, List.getElem?_mapIdx, List.getElem?_map]
    cases found : (assign total runs rem)[i]? with
    | none => rfl
    | some a =>
      have := even a (List.mem_of_getElem? found)
      simp only [Option.map_some, Option.some.injEq]
      show halve rem a = (a / 2, a / 2)
      cases rem <;> simp only [halve, Prod.mk.injEq, and_true, true_and] <;> omega
  have conserved : (gaps (twoStep total runs rem ⟨false, false⟩)).sum = (assign total runs rem).sum := by
    rw [gaps_sum, twoStep_conserves]
  have doubled_sum : (boundaryWeights runs).sum = (runs.map Run.weight).sum + (runs.map Run.weight).sum := by
    rw [boundaryWeights, gaps_sum, List.map_map]
    exact sum_map_double runs
  have lhs : gaps (twoStep total runs rem ⟨false, false⟩) =
      List.zipWith (· + ·) (0 :: (assign total runs rem).map (· / 2)) ((assign total runs rem).map (· / 2) ++ [0]) := by
    rw [halves, gaps_zipWith, List.map_map, List.map_map]
    rfl
  have rhs : boundaryWeights runs = List.zipWith (· + ·) (0 :: runs.map Run.weight) (runs.map Run.weight ++ [0]) := by
    rw [boundaryWeights, gaps_zipWith, List.map_map, List.map_map]
    rfl
  unfold directGaps
  rw [lhs] at conserved
  rw [rhs] at doubled_sum
  rw [lhs, rhs]
  clear lhs rhs halves
  unfold assign at *
  generalize runs.map Run.weight = ws at *
  exact halves_direct total ws rem even conserved doubled_sum

/-- `centerSplit_iff` at a difference of 665, as in `docs/decisions/ruby-distribution-and-rounding.md`, which it centers as 332 before the base character and 333 after. -/
private theorem centerSplit_iff_witness : centerSplit 665 = (332, 333) ↔ 332 + 333 = 665 ∧ 332 ≤ 333 ∧ 333 ≤ 332 + 1 :=
  centerSplit_iff 665 332 333

/-- `halve_leading_iff` at 665, which `leading` splits as 333 before and 332 after. -/
private theorem halve_leading_iff_witness : halve .leading 665 = (333, 332) ↔ 333 + 332 = 665 ∧ 332 ≤ 333 ∧ 333 ≤ 332 + 1 :=
  halve_leading_iff 665 333 332

/-- `halve_trailing_swap` at 665. -/
private theorem halve_trailing_swap_witness : halve .trailing 665 = (halve .leading 665).swap :=
  halve_trailing_swap 665

/-- `halve_leading_halfRoundedUp` at 665. -/
private theorem halve_leading_halfRoundedUp_witness :
    ((halve .leading 665).1 : Int) = Jlreq.Contract.halfRoundedUp 665 :=
  halve_leading_halfRoundedUp 665

/-- `centerSplit_overreaches_leading` at 665, which is odd. -/
private theorem centerSplit_overreaches_leading_witness :
    (centerSplit 665).1 + 665 % 2 = (halve .leading 665).1 ∧ (centerSplit 665).2 = (halve .leading 665).2 + 665 % 2 :=
  centerSplit_overreaches_leading 665

/-- `groupShares_sum` at a surplus of 7 over three base characters, which are at least two, under `jis`. -/
private theorem groupShares_sum_witness : (groupShares 7 3 .leading .jis).sum = 7 :=
  groupShares_sum 7 3 .leading .jis (by decide)

/-- `groupShares_length` at a surplus of 7 over three base characters, which are at least one. -/
private theorem groupShares_length_witness : (groupShares 7 3 .leading .jis).length = 3 + 1 :=
  groupShares_length 7 3 .leading .jis (by decide)

/-- `groupShares_mirror` at a surplus of 7 over three base characters. -/
private theorem groupShares_mirror_witness :
    groupShares 7 3 .trailing .jis = (groupShares 7 3 .leading .jis).reverse :=
  groupShares_mirror 7 3 .jis

/-- `groupShares_quota` at the first interior boundary of three base characters sharing 7, where the weight is 2 and the share 2. -/
private theorem groupShares_quota_witness :
    (groupWeights .jis 3).sum * 2 < 7 * 2 + (groupWeights .jis 3).sum ∧
      7 * 2 < (groupWeights .jis 3).sum * 2 + (groupWeights .jis 3).sum :=
  groupShares_quota 7 3 .leading .jis (by decide) 1 2 2 (by decide) (by decide)

/-- `groupShares_leading_prefix` at a surplus of 5 over three base characters, which the boundaries share as 1, 2, 2 and 0: the third boundary takes more than its exact share of 5 * 2 / 6, and so does the first, before it, of 5 * 1 / 6. -/
private theorem groupShares_leading_prefix_witness : 5 * 1 < (groupWeights .jis 3).sum * 1 :=
  groupShares_leading_prefix 5 3 .jis 0 2 (by decide) 1 2 1 2 (by decide) (by decide) (by decide) (by decide)
    (by decide) (by decide)

/-- `groupShares_trailing_suffix` at the same surplus from the end, which the boundaries share as 0, 2, 2 and 1: the second boundary takes more than its exact share of 5 * 2 / 6, and so does the last, after it, of 5 * 1 / 6. -/
private theorem groupShares_trailing_suffix_witness : 5 * 1 < (groupWeights .jis 3).sum * 1 :=
  groupShares_trailing_suffix 5 3 .jis 1 3 (by decide) 2 1 2 1 (by decide) (by decide) (by decide) (by decide)
    (by decide) (by decide)

/-- `groupShares_jis_exact` at a surplus of 12 over three base characters, which twice three divides. -/
private theorem groupShares_jis_exact_witness :
    groupShares 12 3 .leading .jis = 12 / (2 * 3) :: (List.replicate (3 - 1) (12 / 3) ++ [12 / (2 * 3)]) :=
  groupShares_jis_exact 12 3 .leading (by decide)

/-- `groupShares_flush_exact` at a surplus of 12 over three base characters, which three less one divides. -/
private theorem groupShares_flush_exact_witness :
    groupShares 12 3 .leading .flush = 0 :: (List.replicate (3 - 1) (12 / (3 - 1)) ++ [0]) :=
  groupShares_flush_exact 12 3 .leading (by decide)

/-- `groupShares_jis_single` at a surplus of 5 under one ruby character, which opens 3 before it and 2 after. -/
private theorem groupShares_jis_single_witness :
    groupShares 5 1 .leading .jis = [(halve .leading 5).1, (halve .leading 5).2] :=
  groupShares_jis_single 5 .leading

/-- `groupShares_flush_single` at a surplus of 5 under one ruby character. -/
private theorem groupShares_flush_single_witness : groupShares 5 1 .leading .flush = [0, 0] :=
  groupShares_flush_single 5 .leading

/-- `assign_sum` at a total of 5 over a compound of two base characters, the first of which carries three ruby characters. -/
private theorem assign_sum_witness : (assign 5 [⟨3, 3⟩, ⟨2, 2⟩] .leading).sum = 5 :=
  assign_sum 5 [⟨3, 3⟩, ⟨2, 2⟩] .leading (by decide)

/-- `assign_length` at that compound. -/
private theorem assign_length_witness : (assign 5 [⟨3, 3⟩, ⟨2, 2⟩] .leading).length = [Run.mk 3 3, Run.mk 2 2].length :=
  assign_length 5 [⟨3, 3⟩, ⟨2, 2⟩] .leading

/-- `assign_unqualified` at the second base character of that compound, which carries two ruby characters. -/
private theorem assign_unqualified_witness : (assign 5 [⟨3, 3⟩, ⟨2, 2⟩] .leading)[1]? = some 0 :=
  assign_unqualified 5 [⟨3, 3⟩, ⟨2, 2⟩] .leading 1 ⟨2, 2⟩ (by decide) (by decide)

/-- `assign_near` at the first base character of a compound whose three share 5 by weights 3, 2 and 2, which is assigned 3. -/
private theorem assign_near_witness :
    ([Run.mk 3 3, Run.mk 4 2, Run.mk 3 2].map Run.weight).sum * 3 ≤
        5 * (Run.mk 3 3).weight + ([Run.mk 3 3, Run.mk 4 2, Run.mk 3 2].map Run.weight).sum ∧
      5 * (Run.mk 3 3).weight <
        ([Run.mk 3 3, Run.mk 4 2, Run.mk 3 2].map Run.weight).sum * 3 +
          ([Run.mk 3 3, Run.mk 4 2, Run.mk 3 2].map Run.weight).sum :=
  assign_near 5 [⟨3, 3⟩, ⟨4, 2⟩, ⟨3, 2⟩] .leading 0 ⟨3, 3⟩ (by decide) (by decide) 3 (by decide)

/-- `assign_leading_prefix` at a total of 6 over weights 2, 2 and 3, assigned 2, 2 and 2: the second base character takes more than its exact share of 6 * 2 / 7, and so does the first, before it. -/
private theorem assign_leading_prefix_witness :
    6 * (Run.mk 3 2).weight < ([Run.mk 3 2, Run.mk 3 2, Run.mk 4 3].map Run.weight).sum * 2 :=
  assign_leading_prefix 6 [⟨3, 2⟩, ⟨3, 2⟩, ⟨4, 3⟩] 0 1 (by decide) ⟨3, 2⟩ ⟨3, 2⟩ (by decide) (by decide) (by decide) 2 2
    (by decide) (by decide) (by decide)

/-- `assign_trailing_suffix` at the same compound from the end, assigned 1, 2 and 3: the second base character takes more than its exact share of 6 * 2 / 7, and so does the third, after it, of 6 * 3 / 7. -/
private theorem assign_trailing_suffix_witness :
    6 * (Run.mk 4 3).weight < ([Run.mk 3 2, Run.mk 3 2, Run.mk 4 3].map Run.weight).sum * 3 :=
  assign_trailing_suffix 6 [⟨3, 2⟩, ⟨3, 2⟩, ⟨4, 3⟩] 1 2 (by decide) ⟨3, 2⟩ ⟨4, 3⟩ (by decide) (by decide) (by decide) 2 3
    (by decide) (by decide) (by decide)

/-- `assign_exceeds_quota`, which takes no argument, so its statement is its own instance. -/
private theorem assign_exceeds_quota_witness :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (i : Nat) (run : Run) (a : Nat),
      runs[i]? = some run ∧ 2 < run.count ∧ (assign total runs rem)[i]? = some a ∧
        (runs.map Run.weight).sum * a = total * run.weight + (runs.map Run.weight).sum :=
  assign_exceeds_quota

/-- `twoStep_conserves` at a total of 7 over three qualifying base characters at the line head. -/
private theorem twoStep_conserves_witness :
    (twoStep 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, false⟩).map (fun sides => sides.1 + sides.2) =
      assign 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading :=
  twoStep_conserves 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, false⟩

/-- `twoStep_gaps_sum` at a total of 7 over three base characters, the compound filling its line. -/
private theorem twoStep_gaps_sum_witness : (gaps (twoStep 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, true⟩)).sum = 7 :=
  twoStep_gaps_sum 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, true⟩ (by decide)

/-- `twoStep_head` at a total of 7 over three base characters, the compound at the line head only. -/
private theorem twoStep_head_witness :
    (twoStep 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, false⟩).head? =
      (assign 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading).head?.map (fun a => (0, a)) :=
  twoStep_head 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, false⟩ rfl (by decide)

/-- `twoStep_tail` at a total of 7 over three base characters, the compound at the line end only. -/
private theorem twoStep_tail_witness :
    (twoStep 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨false, true⟩).getLast? =
      (assign 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading).getLast?.map (fun a => (a, 0)) :=
  twoStep_tail 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨false, true⟩ rfl (by decide)

/-- `twoStep_halves` at the middle base character of three, the compound filling its line. -/
private theorem twoStep_halves_witness :
    (twoStep 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, true⟩)[1]? =
      (assign 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading)[1]?.map (halve .leading) :=
  twoStep_halves 7 [⟨3, 3⟩, ⟨3, 3⟩, ⟨4, 4⟩] .leading ⟨true, true⟩ 1 (by decide)

/-- `twoStep_eq_direct_of_even` at a total of 4 over two qualifying base characters of weights 1 and 2, where both divisions round.
The two steps assign 2 and 2, which are even only because the first base character takes the unit left over, and the one division takes whole shares of 0, 2 and 1 and gives its unit left over to the first boundary, so both ways open 1, 2 and 1. -/
private theorem twoStep_eq_direct_of_even_witness :
    gaps (twoStep 4 [⟨3, 1⟩, ⟨3, 2⟩] .leading ⟨false, false⟩) = directGaps 4 [⟨3, 1⟩, ⟨3, 2⟩] .leading :=
  twoStep_eq_direct_of_even 4 [⟨3, 1⟩, ⟨3, 2⟩] .leading (by decide)

/-- `twoStep_ne_direct_at_edge`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_ne_direct_at_edge_witness :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (edges : Edges) (halves : List Nat) (k g w e : Nat),
      (edges.head = true ∨ edges.tail = true) ∧ assign total runs rem = halves.map (fun half => 2 * half) ∧
        0 ∉ halves ∧ (gaps (twoStep total runs rem edges))[k]? = some g ∧ (edgeWeights runs edges)[k]? = some w ∧
          total * w = (edgeWeights runs edges).sum * e ∧ g ≠ e :=
  twoStep_ne_direct_at_edge

/-- `twoStep_eq_direct_single` at a total of 5 over one qualifying base character, whose assignment is odd. -/
private theorem twoStep_eq_direct_single_witness :
    gaps (twoStep 5 [⟨3, 3⟩] .leading ⟨false, false⟩) = directGaps 5 [⟨3, 3⟩] .leading :=
  twoStep_eq_direct_single 5 ⟨3, 3⟩ .leading

/-- `twoStep_eq_direct_with_odd`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_eq_direct_with_odd_witness :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a b : Nat),
      2 < first.count ∧ 2 < second.count ∧ assign total [first, second] rem = [a, b] ∧ 0 < a ∧ 0 < b ∧
        gaps (twoStep total [first, second] rem ⟨false, false⟩) = directGaps total [first, second] rem ∧
          (a % 2 = 1 ∨ b % 2 = 1) :=
  twoStep_eq_direct_with_odd

/-- `twoStep_differs_beside_even`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_differs_beside_even_witness :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a : Nat),
      2 < first.count ∧ 2 < second.count ∧ (assign total [first, second] rem).getLast? = some a ∧ 0 < a ∧
        a % 2 = 0 ∧
          (gaps (twoStep total [first, second] rem ⟨false, false⟩)).getLast? ≠
            (directGaps total [first, second] rem).getLast? :=
  twoStep_differs_beside_even

/-- `twoStep_ne_largestRemainder_of_even`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_ne_largestRemainder_of_even_witness :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (halves : List Nat),
      assign total runs rem = halves.map (fun half => 2 * half) ∧ 0 ∉ halves ∧
        gaps (twoStep total runs rem ⟨false, false⟩) = directGaps total runs rem ∧
          gaps (twoStep total runs rem ⟨false, false⟩) ≠ largestRemainder total (boundaryWeights runs) rem :=
  twoStep_ne_largestRemainder_of_even

/-- `twoStep_eq_largestRemainder_beside_even`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_eq_largestRemainder_beside_even_witness :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a : Nat),
      2 < first.count ∧ 2 < second.count ∧ (assign total [first, second] rem).getLast? = some a ∧ 0 < a ∧
        a % 2 = 0 ∧
          (gaps (twoStep total [first, second] rem ⟨false, false⟩)).getLast? ≠
            (directGaps total [first, second] rem).getLast? ∧
          gaps (twoStep total [first, second] rem ⟨false, false⟩) =
            largestRemainder total (boundaryWeights [first, second]) rem :=
  twoStep_eq_largestRemainder_beside_even

/-- `twoStep_differs_largestRemainder_beside_even`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_differs_largestRemainder_beside_even_witness :
    ∃ (total : Nat) (runs : List Run) (rem : Remainder) (k a b g d : Nat),
      (assign total runs rem)[k]? = some a ∧ (assign total runs rem)[k + 1]? = some b ∧ 0 < a ∧ 0 < b ∧
        a % 2 = 0 ∧ b % 2 = 0 ∧ (gaps (twoStep total runs rem ⟨false, false⟩))[k + 1]? = some g ∧
          (largestRemainder total (boundaryWeights runs) rem)[k + 1]? = some d ∧ g ≠ d ∧
            gaps (twoStep total runs rem ⟨false, false⟩) = directGaps total runs rem :=
  twoStep_differs_largestRemainder_beside_even

/-- `twoStep_eq_largestRemainder_with_odd`, which takes no argument, so its statement is its own instance. -/
private theorem twoStep_eq_largestRemainder_with_odd_witness :
    ∃ (total : Nat) (first second : Run) (rem : Remainder) (a b : Nat),
      2 < first.count ∧ 2 < second.count ∧ assign total [first, second] rem = [a, b] ∧ 0 < a ∧ 0 < b ∧
        gaps (twoStep total [first, second] rem ⟨false, false⟩) =
          largestRemainder total (boundaryWeights [first, second]) rem ∧
          (a % 2 = 1 ∨ b % 2 = 1) :=
  twoStep_eq_largestRemainder_with_odd

end Jlreq.Ruby
