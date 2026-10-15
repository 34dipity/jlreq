-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Remainder

/-!
# Distributing an amount over sites with ceilings

§3.8.3 and §3.8.4 reduce and expand the spaces of a line equally, in proportion to the character size, each space up to a limit of its own.
§3.8.3 (a) says what equally means: "The same width reduction is applied to all spaces on the target line at the same time."
In integer units an amount rarely divides that way, and `adjustment.remainder` answers where the units go that the division leaves over: from the inline start, or from the inline end.
`docs/decisions/proportional-distribution-remainder.md` publishes how this engine reads the two together, and the models below state that reading.

`cappedRoundRobin` is `capped_round_robin_into` in `crates/jlreq-core/src/pipeline/adjustment.rs`, an amount spread over sites of one size, each up to its ceiling.
It fills every site to one water level, the highest at which the sites hold no more than the amount, and hands the units left over, one each, to the sites whose ceilings stand above that level, in the order the remainder answer gives.
It takes the amount and the ceilings as the Rust function does, any integer each, and a negative one holds nothing, as `max(0)` makes it in Rust.
The level is found by halving, as the Rust function finds it, so the model answers as quickly on the largest `i64` it can be given.
The two agree while the ceilings above zero sum to no more than `i64::MAX`; past that the Rust function's sums saturate, and it can hand out more than the amount.

`distributeWeighted` is the reading `distribute_reduction_with_scratch` in the same file is held to: an amount over sites that each have a weight, the character size its share is in proportion to, and a ceiling.
Were units divisible, each site would hold its weight times one level, or its ceiling where that is less, at the one level at which the sites hold the amount, or everything their ceilings hold where that is less.
`weightedLevel` finds that level, a fraction, by filling the sites that reach their ceilings and spreading what is left over the others by weight.
Each site takes its share at that level rounded down, and the units that leaves over go one each to the sites whose share does not divide, in the order the remainder answer gives.
So every share is its exact share rounded down or up, a share that divides is taken exactly, and where every weight is the same the model is `cappedRoundRobin`.
A weight that is not positive counts as one, as `max(1)` makes it in Rust.
The Rust function computes this model directly: it spreads what a site at its ceiling leaves by weight and hands a unit left over only to a site whose share does not divide.
It returns no shares: it subtracts each, clamped to an `i32`, from the adjustment at its site's boundary, saturating, so two sites on one boundary show only their sum, and a site whose boundary lies outside the adjustments shows nothing.
Where every site has a boundary of its own inside adjustments that start at zero and every ceiling is an `i32` that is not negative, as every caller's is, each adjustment is its site's share in the model negated; no share exceeds its ceiling, so neither the clamp nor the subtraction saturates there.

`distribute_adjustment_with_scratch`, §3.8.4's expansion in the same file, is held to the same reading by the decision record, and departs from it in the same two places, but no statement here binds it yet.
A site it gives no limit fits the model only as a site whose ceiling is at least the amount.

`proportionalShares` is `proportional_shares` in `crates/jlreq-core/src/pipeline/placement.rs`, which spreads a ruby's surplus in the ratio §3.3.6 gives, with no ceiling: each weight's share of the total rounded down, and the units left over one each to the weights whose share does not divide, in the remainder answer's order.
A weight that is not positive takes nothing, as `max(0)` makes it in Rust, so where no weight is positive nothing is handed out.
It is the weighted distribution in which a positive weight's ceiling is the whole total and any other weight's ceiling is zero.
The Rust function computes this model directly and then clamps each share to an `i32`, so the two agree where every share fits one.

`apportion_phonetic_expansion`, §F.3's first step, divides in proportion as well, but `docs/decisions/ruby-distribution-and-rounding.md` reads how it rounds, and no model here is it.

`THEOREMS.toml` freezes what the models do over every amount and every number of sites: how many shares there are, that they hold the amount up to what the ceilings hold, that each lies between zero and its ceiling, how near each lies to the others or to its exact share, the order the units left over go in, that the round robin gives no site less when the amount grows and the weighted distribution no site more than a unit less, that those properties leave no other distribution, and how the models relate.
Every one of those statements is proved below, with no bound on the amount or on the number of sites, and none of them was false.
The proofs reason over the naturals the models compute in, and reach the frozen statements, which are over the integers, last; the sections below say how each part goes.
-/

namespace Jlreq.Distribute

/-- The units the ceilings `ceilings` hold when every site is filled to `level`: each holds its ceiling or the level, whichever is less. -/
def filled (level : Nat) (ceilings : List Nat) : Nat :=
  (ceilings.map fun ceiling => min ceiling level).sum

/-- The highest level from `low` to `high` at which the ceilings hold no more than `target`, when `low` is one such level, found by halving the range, at most `fuel` times. -/
def searchLevel (target : Nat) (ceilings : List Nat) : Nat → Nat → Nat → Nat
  | 0, low, _ => low
  | fuel + 1, low, high =>
    if low < high then
      let middle := low + (high - low + 1) / 2
      if filled middle ceilings ≤ target then searchLevel target ceilings fuel middle high
      else searchLevel target ceilings fuel low (middle - 1)
    else low

/-- The level every site is filled to before the units left over: the highest, up to the highest ceiling, at which the ceilings hold no more than `target`. -/
def waterLevel (target : Nat) (ceilings : List Nat) : Nat :=
  let top := ceilings.foldr max 0
  searchLevel target ceilings (top + 1) 0 top

/-- Every site filled to `level`, and `extra` units more, one each to the sites whose ceiling stands above the level, from the first such site on. -/
def handOut (level : Nat) : Nat → List Nat → List Nat
  | _, [] => []
  | extra, ceiling :: rest =>
    if 0 < extra ∧ level < ceiling then (level + 1) :: handOut level (extra - 1) rest
    else min ceiling level :: handOut level extra rest

/-- `target` units over the ceilings `ceilings`, from the first site on: every site filled to the water level, and the units left over one each to the sites above it, first to last. -/
def leadingRoundRobin (target : Nat) (ceilings : List Nat) : List Nat :=
  let level := waterLevel target ceilings
  handOut level (target - filled level ceilings) ceilings

/-- `capped_round_robin_into`: `amount` spread over sites of one size with the ceilings `ceilings`, the units left over in the order `remainder` gives, and no more than the ceilings hold. -/
def cappedRoundRobin (remainder : Remainder) (amount : Int) (ceilings : List Int) : List Int :=
  let held := ceilings.map Int.toNat
  let target := min amount.toNat held.sum
  match remainder with
  | .leading => (leadingRoundRobin target held).map Int.ofNat
  | .trailing => ((leadingRoundRobin target held.reverse).reverse).map Int.ofNat

/-- One site of a weighted distribution: a space of the line, as `ReductionSite` holds it in Rust. -/
structure Site where
  /-- The character size the site's share is in proportion to; one that is not positive counts as one. -/
  weight : Int
  /-- The most the site can take; one that is not positive takes nothing. -/
  ceiling : Int

/-- One site as the weighted distribution reads it. -/
structure Room where
  /-- The size its share is in proportion to, at least one. -/
  weight : Nat
  /-- The most it can hold. -/
  ceiling : Nat

/-- Whether `room` holds its ceiling at the level `p / q`: whether its ceiling is no more than its weight times the level, compared without a division. -/
def full (p q : Nat) (room : Room) : Bool :=
  room.ceiling * q ≤ p * room.weight

/-- The level `fuel` steps on from the level `p / q`: each step takes the rooms of `rooms` that are full at the level as holding their ceilings, and spreads what `target` leaves over the others by weight, which is the level `(target - their ceilings) / (the others' weights)`. -/
def settle (target : Nat) (rooms : List Room) : Nat → Nat → Nat → Nat × Nat
  | 0, p, q => (p, q)
  | fuel + 1, p, q =>
    settle target rooms fuel
      (target - ((rooms.filter (full p q)).map (·.ceiling)).sum)
      ((rooms.filter fun room => !full p q room).map (·.weight)).sum

/-- The level at which the rooms `rooms`, each holding its weight times the level or its ceiling where that is less, hold `target` between them, as a numerator and a denominator.
The first step spreads `target` over every weight; no step lowers the level, so the rooms full at it only grow, and one step more than there are rooms reaches the level at which they stop growing. -/
def weightedLevel (target : Nat) (rooms : List Room) : Nat × Nat :=
  settle target rooms (rooms.length + 1) target (rooms.map (·.weight)).sum

/-- The whole units `room` holds at the level `p / q`, rounded down: its ceiling where it is full, and its weight times the level where it is not. -/
def floorShare (p q : Nat) (room : Room) : Nat :=
  if full p q room then room.ceiling else p * room.weight / q

/-- Whether the share `room` holds at the level `p / q` is a whole number of units: it is full, or its weight times the level divides. -/
def divides (p q : Nat) (room : Room) : Bool :=
  full p q room || p * room.weight % q == 0

/-- The rooms `rooms` at the level `p / q`, each holding its share rounded down, and `extra` units more, one each to the rooms whose share does not divide, from the first such room on. -/
def roundUp (p q : Nat) : Nat → List Room → List Nat
  | _, [] => []
  | extra, room :: rest =>
    if 0 < extra ∧ divides p q room = false then (floorShare p q room + 1) :: roundUp p q (extra - 1) rest
    else floorShare p q room :: roundUp p q extra rest

/-- `target` units over the rooms `rooms`, from the first room on: each room's share at the weighted level rounded down, and the units that leaves over one each to the rooms whose share does not divide, first to last. -/
def leadingWeighted (target : Nat) (rooms : List Room) : List Nat :=
  let level := weightedLevel target rooms
  roundUp level.1 level.2 (target - (rooms.map (floorShare level.1 level.2)).sum) rooms

/-- `distribute_reduction_with_scratch`, as it is to compute: `amount` spread over `sites` in proportion to their weights, each up to its ceiling, each share rounded down or up, the units left over in the order `remainder` gives, and no more than the ceilings hold. -/
def distributeWeighted (remainder : Remainder) (amount : Int) (sites : List Site) : List Int :=
  let rooms := sites.map fun site =>
    ({ weight := (max site.weight 1).toNat, ceiling := site.ceiling.toNat } : Room)
  let target := min amount.toNat (rooms.map (·.ceiling)).sum
  match remainder with
  | .leading => (leadingWeighted target rooms).map Int.ofNat
  | .trailing => ((leadingWeighted target rooms.reverse).reverse).map Int.ofNat

/-- `total` units over weights that sum to `sum`, from the first weight on: each weight's share `total * weight / sum` rounded down, and `extra` units more, one each to the weights whose share does not divide. -/
def fractionsUp (total sum : Nat) : Nat → List Nat → List Nat
  | _, [] => []
  | extra, weight :: rest =>
    if 0 < extra ∧ total * weight % sum ≠ 0 then (total * weight / sum + 1) :: fractionsUp total sum (extra - 1) rest
    else total * weight / sum :: fractionsUp total sum extra rest

/-- `total` units over the weights `weights`, from the first weight on: each weight's share rounded down, and the units that leaves over one each to the weights whose share does not divide, first to last; every share is zero where the weights sum to zero. -/
def leadingProportional (total : Nat) (weights : List Nat) : List Nat :=
  let sum := weights.sum
  fractionsUp total sum (total - (weights.map fun weight => total * weight / sum).sum) weights

/-- `proportional_shares`, as it is to compute: `total` spread over `weights` in proportion to them, with no ceiling, each share rounded down or up, the units left over in the order `remainder` gives, and a weight that is not positive taking nothing. -/
def proportionalShares (remainder : Remainder) (total : Int) (weights : List Int) : List Int :=
  let held := weights.map Int.toNat
  match remainder with
  | .leading => (leadingProportional total.toNat held).map Int.ofNat
  | .trailing => ((leadingProportional total.toNat held.reverse).reverse).map Int.ofNat

/-!
## Lists read by index

The frozen statements read shares and sites with `getD`, which reads a default past a list's end, and the lemmas below read lists the same way.
A statement about the trailing end is one about the leading end read backwards, which `reverse_pointwise` and `reverse_pairwise` carry over.
-/

/-- A list read past its end reads the default. -/
private theorem getD_past {α : Type} (l : List α) (d : α) (i : Nat) (past : l.length ≤ i) :
    l.getD i d = d := by
  rw [List.getD_eq_getElem?_getD, List.getElem?_eq_none past]
  rfl

/-- A list read reversed at `i` is the list read at `length - 1 - i`. -/
private theorem getD_reverse {α : Type} (l : List α) (d : α) (i : Nat) (inside : i < l.length) :
    l.reverse.getD i d = l.getD (l.length - 1 - i) d := by
  rw [List.getD_eq_getElem?_getD, List.getElem?_reverse inside, ← List.getD_eq_getElem?_getD]

/-- A mapped list read at `i` is `f` of the list read there, where `f` takes the one default to the other. -/
private theorem getD_map {α β : Type} (f : α → β) (l : List α) (d : α) (e : β) (fits : f d = e) (i : Nat) :
    (l.map f).getD i e = f (l.getD i d) := by
  rw [← fits, List.getD_eq_getElem?_getD, List.getElem?_map, Option.getD_map,
    ← List.getD_eq_getElem?_getD]

/-- A mapped list read inside its length is `f` of the list read there, whatever the defaults. -/
private theorem getD_map_inside {α β : Type} (f : α → β) (l : List α) (d : α) (e : β) (i : Nat)
    (inside : i < l.length) : (l.map f).getD i e = f (l.getD i d) := by
  rw [List.getD_eq_getElem?_getD, List.getElem?_map, List.getElem?_eq_getElem inside, List.getD_eq_getElem?_getD,
    List.getElem?_eq_getElem inside]
  rfl

/-- A list read at `i` reads one of its members, or the default. -/
private theorem getD_mem {α : Type} (l : List α) (d : α) (i : Nat) : l.getD i d ∈ l ∨ l.getD i d = d := by
  by_cases inside : i < l.length
  · left
    rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem inside]
    exact List.getElem_mem inside
  · right
    exact getD_past l d i (by omega)

/-- A list read inside its length reads a member. -/
private theorem getD_mem_of_lt {α : Type} (l : List α) (d : α) (i : Nat) (inside : i < l.length) :
    l.getD i d ∈ l := by
  rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem inside]
  exact List.getElem_mem inside

/-- Two lists of one length that read the same at every index are the same list. -/
private theorem ext_getD {α : Type} (a b : List α) (d : α) (same : a.length = b.length)
    (each : ∀ i, a.getD i d = b.getD i d) : a = b := by
  apply List.ext_getElem same
  intro i inside other
  have := each i
  rw [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem inside, List.getD_eq_getElem?_getD,
    List.getElem?_eq_getElem other] at this
  exact this

/-- A property that holds of two lists of one length read at every index holds of them reversed. -/
private theorem reverse_pointwise {α β : Type} (a : List α) (b : List β) (da : α) (db : β)
    (P : α → β → Prop) (same : a.length = b.length) (each : ∀ k, P (a.getD k da) (b.getD k db))
    (i : Nat) : P (a.reverse.getD i da) (b.reverse.getD i db) := by
  by_cases inside : i < a.length
  · rw [getD_reverse a da i inside, getD_reverse b db i (same ▸ inside), ← same]
    exact each _
  · have past := each i
    rw [getD_past a da i (by omega), getD_past b db i (by omega)] at past
    rw [getD_past a.reverse da i (by simp; omega), getD_past b.reverse db i (by simp; omega)]
    exact past

/-- A property that holds of two lists of one length read at every two indices in order holds of them reversed read at every two in the other order. -/
private theorem reverse_pairwise {α β : Type} (a : List α) (b : List β) (da : α) (db : β)
    (Q : α → β → α → β → Prop) (same : a.length = b.length)
    (each : ∀ k l, k < l → l < a.length → Q (a.getD k da) (b.getD k db) (a.getD l da) (b.getD l db))
    (i j : Nat) (order : j < i) (inside : i < a.length) :
    Q (a.reverse.getD i da) (b.reverse.getD i db) (a.reverse.getD j da) (b.reverse.getD j db) := by
  rw [getD_reverse a da i inside, getD_reverse b db i (same ▸ inside),
    getD_reverse a da j (by omega), getD_reverse b db j (by omega), ← same]
  exact each _ _ (by omega) (by omega)

/-- A sum of naturals taken as integers is the sum of the integers. -/
private theorem sum_ofNat (l : List Nat) : (l.map Int.ofNat).sum = ((l.sum : Nat) : Int) := by
  induction l with
  | nil => rfl
  | cons x rest grown =>
    simp only [List.map_cons, List.sum_cons, grown, Int.ofNat_eq_natCast, Int.natCast_add]

/-- A sum of zeros is zero. -/
private theorem sum_map_zero {α : Type} (l : List α) : (l.map fun _ => (0 : Nat)).sum = 0 := by
  induction l with
  | nil => rfl
  | cons _ rest grown => rw [List.map_cons, List.sum_cons, grown]

/-- A sum of terms each times `k` is the sum times `k`. -/
private theorem sum_map_mul {α : Type} (l : List α) (f : α → Nat) (k : Nat) :
    (l.map fun x => f x * k).sum = (l.map f).sum * k := by
  induction l with
  | nil => simp
  | cons x rest grown => simp only [List.map_cons, List.sum_cons, grown, Nat.add_mul]

/-- A sum over the rooms reversed is the sum over the rooms. -/
private theorem sum_map_reverse {α : Type} (l : List α) (f : α → Nat) :
    (l.reverse.map f).sum = (l.map f).sum := by
  rw [List.map_reverse, List.sum_reverse]

/-- A sum is no more than another term by term larger. -/
private theorem sum_map_le {α : Type} (l : List α) (f g : α → Nat) (below : ∀ x ∈ l, f x ≤ g x) :
    (l.map f).sum ≤ (l.map g).sum := by
  induction l with
  | nil => exact Nat.le_refl 0
  | cons x rest grown =>
    rw [List.map_cons, List.map_cons, List.sum_cons, List.sum_cons]
    have head := below x (List.mem_cons_self ..)
    have tail := grown fun y member => below y (List.mem_cons_of_mem x member)
    omega

/-- A term of a sum is no more than the sum. -/
private theorem le_sum_of_mem {α : Type} (l : List α) (f : α → Nat) : ∀ x ∈ l, f x ≤ (l.map f).sum := by
  induction l with
  | nil => intro x member; cases member
  | cons first rest grown =>
    intro x member
    rw [List.map_cons, List.sum_cons]
    rcases List.mem_cons.mp member with same | deeper
    · rw [same]; omega
    · have := grown x deeper
      omega

/-- Terms each no more than another, whose sum is no less than the other's, are each equal to it. -/
private theorem eq_of_sum_le {α : Type} (l : List α) (f g : α → Nat) (below : ∀ x ∈ l, f x ≤ g x)
    (summed : (l.map g).sum ≤ (l.map f).sum) : ∀ x ∈ l, f x = g x := by
  induction l with
  | nil => intro x member; cases member
  | cons y rest grown =>
    rw [List.map_cons, List.map_cons, List.sum_cons, List.sum_cons] at summed
    have head := below y (List.mem_cons_self ..)
    have tail := sum_map_le rest f g fun z member => below z (List.mem_cons_of_mem y member)
    intro x member
    rcases List.mem_cons.mp member with same | deeper
    · rw [same]; omega
    · exact grown (fun z member => below z (List.mem_cons_of_mem y member)) (by omega) x deeper

/-- A sum of integers is no more than another of as many terms, each no less. -/
private theorem sum_le_of_getD (s t : List Int) (sized : s.length = t.length)
    (below : ∀ i < s.length, t.getD i 0 ≤ s.getD i 0) : t.sum ≤ s.sum := by
  induction s generalizing t with
  | nil =>
    cases t with
    | nil => exact Int.le_refl 0
    | cons _ _ => cases sized
  | cons x rest grown =>
    cases t with
    | nil => cases sized
    | cons y others =>
      rw [List.sum_cons, List.sum_cons]
      have head := below 0 (by simp)
      have tail := grown others (by simpa using sized) fun i inside => below (i + 1) (by simp; omega)
      simp only [List.getD_cons_zero] at head
      omega

/-- Two lists of integers of one length and one sum, the first no less than the second at each index, are the same list. -/
private theorem eq_of_getD_le (s t : List Int) (sized : s.length = t.length) (summed : s.sum = t.sum)
    (below : ∀ i < s.length, t.getD i 0 ≤ s.getD i 0) : s = t := by
  induction s generalizing t with
  | nil =>
    cases t with
    | nil => rfl
    | cons _ _ => cases sized
  | cons x rest grown =>
    cases t with
    | nil => cases sized
    | cons y others =>
      rw [List.sum_cons, List.sum_cons] at summed
      have head := below 0 (by simp)
      have later : ∀ i < rest.length, others.getD i 0 ≤ rest.getD i 0 :=
        fun i inside => below (i + 1) (by simp; omega)
      have tail := sum_le_of_getD rest others (by simpa using sized) later
      simp only [List.getD_cons_zero] at head
      rw [show x = y by omega, grown others (by simpa using sized) (by omega) later]

/-- Of two lists of integers of one length and one sum, where the first is less than the second at an index, the second is less than the first at another. -/
private theorem exists_above (s t : List Int) (sized : s.length = t.length) (summed : s.sum = t.sum)
    (i : Nat) (short : s.getD i 0 < t.getD i 0) :
    ∃ j < s.length, t.getD j 0 < s.getD j 0 := by
  refine Classical.byContradiction fun none => ?_
  have below : ∀ j < t.length, s.getD j 0 ≤ t.getD j 0 := fun j bound =>
    Int.not_lt.mp fun above => none ⟨j, by omega, above⟩
  have same := eq_of_getD_le t s sized.symm summed.symm below
  rw [same] at short
  exact Int.lt_irrefl _ short

/-- Where one integer is less than another and both lie within a unit of a third over `q`, the third over `q` lies strictly between them. -/
private theorem between (a b e q : Int) (positive : 0 < q) (lower : a < b)
    (first : (a - 1) * q < e ∧ e < (a + 1) * q) (second : (b - 1) * q < e ∧ e < (b + 1) * q) :
    a * q < e ∧ e < b * q := by
  have step : (a + 1) * q ≤ b * q := Int.mul_le_mul_of_nonneg_right (by omega) (by omega)
  rw [Int.add_mul, Int.one_mul] at step first
  rw [Int.sub_mul, Int.one_mul] at second
  omega

/-!
## Handing units out one each

`handOut`, `roundUp` and `fractionsUp` hand units out one way: every site its base, and one unit more to each of the first sites that may take one, as many sites as there are units.
`bump` is that way, and each of the three is `bump` over bases of its own.
-/

/-- `extra` units over sites each of a base and whether it may take one unit more: every site its base, and one unit more to each of the first `extra` sites that may take one. -/
private def bump : Nat → List (Nat × Bool) → List Nat
  | _, [] => []
  | extra, site :: rest =>
    if 0 < extra ∧ site.2 = true then (site.1 + 1) :: bump (extra - 1) rest
    else site.1 :: bump extra rest

/-- `bump` gives every site a share. -/
private theorem bump_length (extra : Nat) (sites : List (Nat × Bool)) :
    (bump extra sites).length = sites.length := by
  induction sites generalizing extra with
  | nil => rfl
  | cons site rest grown =>
    unfold bump
    split <;> simp [grown]

/-- With no unit to hand out, `bump` gives every site its base. -/
private theorem bump_zero (sites : List (Nat × Bool)) : bump 0 sites = sites.map (·.1) := by
  induction sites with
  | nil => rfl
  | cons site rest grown =>
    unfold bump
    simp [grown]

/-- `bump` hands out the bases and as many units as it has, up to the sites that may take one. -/
private theorem bump_sum (extra : Nat) (sites : List (Nat × Bool)) :
    (bump extra sites).sum = (sites.map (·.1)).sum + min extra (sites.filter (·.2)).length := by
  induction sites generalizing extra with
  | nil => simp [bump]
  | cons site rest grown =>
    obtain ⟨base, spare⟩ := site
    unfold bump
    cases spare with
    | false =>
      simp only [Bool.false_eq_true, and_false, ite_false, List.sum_cons, List.map_cons, List.filter_cons,
        grown]
      omega
    | true =>
      by_cases some : 0 < extra
      · simp only [some, and_self, ite_true, List.sum_cons, List.map_cons, List.filter_cons, grown,
          List.length_cons]
        omega
      · simp only [some, false_and, ite_false, List.sum_cons, List.map_cons, List.filter_cons, grown,
          ite_true, List.length_cons]
        omega

/-- Every share `bump` gives is its site's base, or one unit more to a site that may take one. -/
private theorem bump_each (extra : Nat) (sites : List (Nat × Bool)) (i : Nat) :
    (bump extra sites).getD i 0 = (sites.getD i (0, false)).1 ∨
      ((bump extra sites).getD i 0 = (sites.getD i (0, false)).1 + 1 ∧ (sites.getD i (0, false)).2 = true) := by
  induction sites generalizing extra i with
  | nil => left; rfl
  | cons site rest grown =>
    unfold bump
    split
    · rename_i taken
      cases i with
      | zero => right; exact ⟨rfl, taken.2⟩
      | succ i => simpa using grown (extra - 1) i
    · cases i with
      | zero => left; rfl
      | succ i => simpa using grown extra i

/-- A site that may take a unit and does not has no site after it take one. -/
private theorem bump_order (extra : Nat) (sites : List (Nat × Bool)) (i j : Nat) (order : i < j)
    (spare : (sites.getD i (0, false)).2 = true)
    (later : (bump extra sites).getD j 0 = (sites.getD j (0, false)).1 + 1) :
    (bump extra sites).getD i 0 = (sites.getD i (0, false)).1 + 1 := by
  induction sites generalizing extra i j with
  | nil =>
    simp [bump] at later
  | cons site rest grown =>
    cases j with
    | zero => omega
    | succ j =>
      cases i with
      | zero =>
        simp only [List.getD_cons_zero] at spare ⊢
        unfold bump at later ⊢
        by_cases some : 0 < extra
        · simp [some, spare]
        · have none : extra = 0 := by omega
          subst none
          simp only [Nat.lt_irrefl, false_and, ite_false, List.getD_cons_succ, bump_zero] at later
          rw [getD_map (·.1) rest (0, false) 0 rfl j] at later
          omega
      | succ i =>
        simp only [List.getD_cons_succ] at spare later ⊢
        unfold bump at later ⊢
        split
        · rename_i taken
          simp only [taken, and_self, ite_true, List.getD_cons_succ] at later ⊢
          exact grown (extra - 1) i j (by omega) spare later
        · rename_i kept
          simp only [kept, ite_false, List.getD_cons_succ] at later ⊢
          exact grown extra i j (by omega) spare later

/-- More units to hand out take no share down. -/
private theorem bump_mono (extra more : Nat) (sites : List (Nat × Bool)) (grows : extra ≤ more) (i : Nat) :
    (bump extra sites).getD i 0 ≤ (bump more sites).getD i 0 := by
  induction sites generalizing extra more i with
  | nil => exact Nat.le_refl 0
  | cons site rest grown =>
    unfold bump
    by_cases first : 0 < extra ∧ site.2 = true
    · have second : 0 < more ∧ site.2 = true := ⟨by omega, first.2⟩
      simp only [first, second, and_self, ite_true]
      cases i with
      | zero => exact Nat.le_refl _
      | succ i => exact grown (extra - 1) (more - 1) (by omega) i
    · simp only [first, ite_false]
      by_cases second : 0 < more ∧ site.2 = true
      · simp only [second]
        cases i with
        | zero => exact Nat.le_succ _
        | succ i =>
          have none : ¬0 < extra := fun some => first ⟨some, second.2⟩
          exact grown extra (more - 1) (by omega) i
      · simp only [second, ite_false]
        cases i with
        | zero => exact Nat.le_refl _
        | succ i => exact grown extra more grows i

/-- With no site that may take a unit, `bump` hands out none, however many it has. -/
private theorem bump_none (extra : Nat) (sites : List (Nat × Bool)) (none : ∀ site ∈ sites, site.2 = false) :
    bump extra sites = bump 0 sites := by
  induction sites generalizing extra with
  | nil => rfl
  | cons site rest grown =>
    have closed := none site (List.mem_cons_self ..)
    have later := fun more => grown more fun other member => none other (List.mem_cons_of_mem _ member)
    unfold bump
    simp only [closed, Bool.false_eq_true, and_false, ite_false, later extra, later 0]

/-!
## The capped round robin

The water level is the highest level, up to the highest ceiling, at which the ceilings hold no more than the amount, and the halving finds it within the steps it is given.
So the units it leaves over are no more than the sites whose ceilings stand above it, and each of those sites takes at most one.
Every share is the level, or its ceiling where that is less, or one unit more than the level, and the units more go to the sites above the level in order.
`cappedRoundRobin_unique` goes by one argument, which `distributeWeighted_unique` repeats: two lists of one length and one sum that differ are lower at one index and higher at another, and the properties the statement names leave neither index room to be so.
-/

/-- `handOut` is `bump` over each ceiling's share at the level and whether it stands above the level. -/
private theorem handOut_eq (level extra : Nat) (ceilings : List Nat) :
    handOut level extra ceilings =
      bump extra (ceilings.map fun ceiling => (min ceiling level, decide (level < ceiling))) := by
  induction ceilings generalizing extra with
  | nil => rfl
  | cons ceiling rest grown =>
    unfold handOut bump
    by_cases above : level < ceiling
    · by_cases some : 0 < extra
      · simp only [some, above, and_self, ite_true, List.map_cons, decide_true, grown]
        rw [Nat.min_eq_right (by omega)]
      · simp only [some, false_and, ite_false, List.map_cons, grown]
    · simp only [above, and_false, ite_false, List.map_cons, decide_false, Bool.false_eq_true, grown]

/-- `filled` over one ceiling more. -/
private theorem filled_cons (level ceiling : Nat) (rest : List Nat) :
    filled level (ceiling :: rest) = min ceiling level + filled level rest := by
  simp [filled]

/-- Filling to a higher level holds no fewer units. -/
private theorem filled_mono (low high : Nat) (ceilings : List Nat) (order : low ≤ high) :
    filled low ceilings ≤ filled high ceilings := by
  induction ceilings with
  | nil => exact Nat.le_refl 0
  | cons ceiling rest grown =>
    rw [filled_cons, filled_cons]
    omega

/-- One level more holds a unit more for each ceiling above the level. -/
private theorem filled_succ (level : Nat) (ceilings : List Nat) :
    filled (level + 1) ceilings = filled level ceilings +
      ((ceilings.map fun ceiling => (min ceiling level, decide (level < ceiling))).filter (·.2)).length := by
  induction ceilings with
  | nil => rfl
  | cons ceiling rest grown =>
    rw [filled_cons, filled_cons, grown, List.map_cons, List.filter_cons]
    by_cases above : level < ceiling
    · simp only [above, decide_true, ite_true, List.length_cons]
      omega
    · simp only [above, decide_false, Bool.false_eq_true, ite_false]
      omega

/-- No level holds more than the ceilings. -/
private theorem filled_le_sum (level : Nat) (ceilings : List Nat) : filled level ceilings ≤ ceilings.sum := by
  induction ceilings with
  | nil => exact Nat.le_refl 0
  | cons ceiling rest grown =>
    rw [filled_cons, List.sum_cons]
    omega

/-- A level no ceiling stands above holds the ceilings. -/
private theorem filled_full (level : Nat) (ceilings : List Nat) (above : ∀ ceiling ∈ ceilings, ceiling ≤ level) :
    filled level ceilings = ceilings.sum := by
  induction ceilings with
  | nil => rfl
  | cons ceiling rest grown =>
    rw [filled_cons, List.sum_cons, grown fun other member => above other (List.mem_cons_of_mem _ member)]
    have := above ceiling (List.mem_cons_self ..)
    omega

/-- The highest ceiling is no lower than any. -/
private theorem le_top (ceilings : List Nat) : ∀ ceiling ∈ ceilings, ceiling ≤ ceilings.foldr max 0 := by
  induction ceilings with
  | nil => intro ceiling member; cases member
  | cons first rest grown =>
    intro ceiling member
    rw [List.foldr_cons]
    rcases List.mem_cons.mp member with same | deeper
    · rw [same]; omega
    · have := grown ceiling deeper
      omega

/-- The halving answers a level from `low` to `high` that holds no more than `target`, and either `high` or one below a level that holds more. -/
private theorem searchLevel_spec (target : Nat) (ceilings : List Nat) (fuel low high : Nat)
    (order : low ≤ high) (enough : high - low ≤ fuel) (holds : filled low ceilings ≤ target) :
    low ≤ searchLevel target ceilings fuel low high ∧ searchLevel target ceilings fuel low high ≤ high ∧
      filled (searchLevel target ceilings fuel low high) ceilings ≤ target ∧
      (searchLevel target ceilings fuel low high = high ∨
        target < filled (searchLevel target ceilings fuel low high + 1) ceilings) := by
  induction fuel generalizing low high with
  | zero =>
    have same : low = high := by omega
    subst same
    exact ⟨Nat.le_refl _, Nat.le_refl _, holds, Or.inl rfl⟩
  | succ fuel deeper =>
    unfold searchLevel
    by_cases wide : low < high
    · simp only [wide, ite_true]
      by_cases fits : filled (low + (high - low + 1) / 2) ceilings ≤ target
      · simp only [fits, ite_true]
        have := deeper (low + (high - low + 1) / 2) high (by omega) (by omega) fits
        omega
      · simp only [fits, ite_false]
        have found := deeper low (low + (high - low + 1) / 2 - 1) (by omega) (by omega) holds
        refine ⟨found.1, by omega, found.2.2.1, Or.inr ?_⟩
        rcases found.2.2.2 with last | above
        · rw [last, show low + (high - low + 1) / 2 - 1 + 1 = low + (high - low + 1) / 2 by omega]
          omega
        · exact above
    · simp only [wide, ite_false]
      exact ⟨Nat.le_refl _, by omega, holds, Or.inl (by omega)⟩

/-- The water level is at most the highest ceiling and holds no more than `target`, and either it is the highest ceiling or one level more holds more than `target`. -/
private theorem waterLevel_spec (target : Nat) (ceilings : List Nat) :
    waterLevel target ceilings ≤ ceilings.foldr max 0 ∧ filled (waterLevel target ceilings) ceilings ≤ target ∧
      (waterLevel target ceilings = ceilings.foldr max 0 ∨
        target < filled (waterLevel target ceilings + 1) ceilings) := by
  have zero : filled 0 ceilings = 0 := by
    induction ceilings with
    | nil => rfl
    | cons ceiling rest grown => rw [filled_cons, grown]; omega
  have found := searchLevel_spec target ceilings (ceilings.foldr max 0 + 1) 0 (ceilings.foldr max 0)
    (Nat.zero_le _) (by omega) (by omega)
  exact ⟨found.2.1, found.2.2⟩

/-- Where `target` is no more than the ceilings hold, the units the water level leaves over are no more than the sites above it. -/
private theorem waterLevel_extra (target : Nat) (ceilings : List Nat) (within : target ≤ ceilings.sum) :
    target - filled (waterLevel target ceilings) ceilings ≤
      ((ceilings.map fun ceiling => (min ceiling (waterLevel target ceilings),
        decide (waterLevel target ceilings < ceiling))).filter (·.2)).length := by
  have spec := waterLevel_spec target ceilings
  rcases spec.2.2 with top | above
  · rw [top, filled_full _ ceilings (le_top ceilings)]
    omega
  · rw [filled_succ] at above
    omega

/-- `leadingRoundRobin` is `bump` over each ceiling's share at the water level. -/
private theorem leadingRoundRobin_eq (target : Nat) (ceilings : List Nat) :
    leadingRoundRobin target ceilings =
      bump (target - filled (waterLevel target ceilings) ceilings)
        (ceilings.map fun ceiling => (min ceiling (waterLevel target ceilings),
          decide (waterLevel target ceilings < ceiling))) := by
  unfold leadingRoundRobin
  rw [handOut_eq]

/-- Every share of `leadingRoundRobin` is its ceiling's share at the water level, or one unit more to a ceiling above the level. -/
private theorem leadingRoundRobin_each (target : Nat) (ceilings : List Nat) (i : Nat) :
    (leadingRoundRobin target ceilings).getD i 0 = min (ceilings.getD i 0) (waterLevel target ceilings) ∨
      ((leadingRoundRobin target ceilings).getD i 0 = waterLevel target ceilings + 1 ∧
        waterLevel target ceilings < ceilings.getD i 0) := by
  rw [leadingRoundRobin_eq]
  have site := getD_map (fun ceiling => (min ceiling (waterLevel target ceilings),
    decide (waterLevel target ceilings < ceiling))) ceilings 0 (0, false) (by simp) i
  rcases bump_each (target - filled (waterLevel target ceilings) ceilings) _ i with base | more
  · left
    rw [base, site]
  · right
    rw [site] at more
    simp only [decide_eq_true_eq] at more
    rw [more.1]
    omega

/-- `leadingRoundRobin` gives every site a share. -/
private theorem leadingRoundRobin_length (target : Nat) (ceilings : List Nat) :
    (leadingRoundRobin target ceilings).length = ceilings.length := by
  rw [leadingRoundRobin_eq, bump_length, List.length_map]

/-- `leadingRoundRobin` hands out `target`, where the ceilings hold that much. -/
private theorem leadingRoundRobin_sum (target : Nat) (ceilings : List Nat) (within : target ≤ ceilings.sum) :
    (leadingRoundRobin target ceilings).sum = target := by
  rw [leadingRoundRobin_eq, bump_sum, List.map_map]
  have extra := waterLevel_extra target ceilings within
  have base := (waterLevel_spec target ceilings).2.1
  have same : (ceilings.map ((·.1) ∘ fun ceiling => (min ceiling (waterLevel target ceilings),
      decide (waterLevel target ceilings < ceiling)))).sum = filled (waterLevel target ceilings) ceilings := rfl
  rw [same]
  omega

/-- A site `leadingRoundRobin` leaves below its ceiling comes after no site the units left over pass by: a site before another holds less than it only at its ceiling. -/
private theorem leadingRoundRobin_order (target : Nat) (ceilings : List Nat) (i j : Nat) (order : i < j)
    (short : (leadingRoundRobin target ceilings).getD i 0 < (leadingRoundRobin target ceilings).getD j 0) :
    (leadingRoundRobin target ceilings).getD i 0 = ceilings.getD i 0 := by
  have first := leadingRoundRobin_each target ceilings i
  have second := leadingRoundRobin_each target ceilings j
  refine Classical.byContradiction fun below => ?_
  rcases first with base | more
  · have spare : waterLevel target ceilings < ceilings.getD i 0 := by omega
    have raised : (leadingRoundRobin target ceilings).getD j 0 = waterLevel target ceilings + 1 := by omega
    have reach : waterLevel target ceilings ≤ ceilings.getD j 0 := by omega
    have map := fun k => getD_map (fun ceiling => (min ceiling (waterLevel target ceilings),
      decide (waterLevel target ceilings < ceiling))) ceilings 0 (0, false) (by simp) k
    rw [leadingRoundRobin_eq] at base raised
    have bumped := bump_order (target - filled (waterLevel target ceilings) ceilings) _ i j order
      (by rw [map i]; simpa using spare) (by rw [raised, map j]; simp only []; omega)
    rw [map i] at bumped
    simp only at bumped
    omega
  · omega

/-- A site `leadingRoundRobin` holds below its ceiling holds at least the water level, and no site holds more than a unit above it. -/
private theorem leadingRoundRobin_level (target : Nat) (ceilings : List Nat) (i : Nat) :
    (leadingRoundRobin target ceilings).getD i 0 ≤ waterLevel target ceilings + 1 ∧
      ((leadingRoundRobin target ceilings).getD i 0 < ceilings.getD i 0 →
        waterLevel target ceilings ≤ (leadingRoundRobin target ceilings).getD i 0) := by
  rcases leadingRoundRobin_each target ceilings i with base | more <;> omega

/-- No share of `leadingRoundRobin` is above its ceiling. -/
private theorem leadingRoundRobin_bound (target : Nat) (ceilings : List Nat) (i : Nat) :
    (leadingRoundRobin target ceilings).getD i 0 ≤ ceilings.getD i 0 := by
  rcases leadingRoundRobin_each target ceilings i with base | more <;> omega

/-- More units give no site of `leadingRoundRobin` less. -/
private theorem leadingRoundRobin_mono (target more : Nat) (ceilings : List Nat) (grows : target ≤ more)
    (i : Nat) :
    (leadingRoundRobin target ceilings).getD i 0 ≤ (leadingRoundRobin more ceilings).getD i 0 := by
  have low := waterLevel_spec target ceilings
  have high := waterLevel_spec more ceilings
  have rises : waterLevel target ceilings ≤ waterLevel more ceilings := by
    refine Classical.byContradiction fun falls => ?_
    have := filled_mono (waterLevel more ceilings + 1) (waterLevel target ceilings) ceilings (by omega)
    omega
  by_cases same : waterLevel target ceilings = waterLevel more ceilings
  · rw [leadingRoundRobin_eq, leadingRoundRobin_eq more, ← same]
    exact bump_mono _ _ _ (by omega) i
  · have first := leadingRoundRobin_each target ceilings i
    have second := leadingRoundRobin_each more ceilings i
    omega

/-- `cappedRoundRobin` over naturals: `target` units over the ceilings `ceilings`, the units left over in the order `remainder` gives. -/
private def roundRobin (remainder : Remainder) (target : Nat) (ceilings : List Nat) : List Nat :=
  match remainder with
  | .leading => leadingRoundRobin target ceilings
  | .trailing => (leadingRoundRobin target ceilings.reverse).reverse

/-- `roundRobin` gives every site a share. -/
private theorem roundRobin_length (remainder : Remainder) (target : Nat) (ceilings : List Nat) :
    (roundRobin remainder target ceilings).length = ceilings.length := by
  cases remainder
  · exact leadingRoundRobin_length target ceilings
  · simp only [roundRobin, List.length_reverse, leadingRoundRobin_length]

/-- `roundRobin` hands out `target`, where the ceilings hold that much. -/
private theorem roundRobin_sum (remainder : Remainder) (target : Nat) (ceilings : List Nat)
    (within : target ≤ ceilings.sum) : (roundRobin remainder target ceilings).sum = target := by
  cases remainder
  · exact leadingRoundRobin_sum target ceilings within
  · simp only [roundRobin, List.sum_reverse]
    exact leadingRoundRobin_sum target ceilings.reverse (by rw [List.sum_reverse]; exact within)

/-- No share of `roundRobin` is above its ceiling. -/
private theorem roundRobin_bound (remainder : Remainder) (target : Nat) (ceilings : List Nat) (i : Nat) :
    (roundRobin remainder target ceilings).getD i 0 ≤ ceilings.getD i 0 := by
  cases remainder
  · exact leadingRoundRobin_bound target ceilings i
  · have each := reverse_pointwise (leadingRoundRobin target ceilings.reverse) ceilings.reverse 0 0
      (fun share ceiling => share ≤ ceiling) (by rw [leadingRoundRobin_length])
      (leadingRoundRobin_bound target ceilings.reverse) i
    rw [List.reverse_reverse] at each
    exact each

/-- There is a level that every share of `roundRobin` is at most a unit above, and that every share below its ceiling is at least. -/
private theorem roundRobin_level (remainder : Remainder) (target : Nat) (ceilings : List Nat) :
    ∃ level : Nat, ∀ i : Nat, (roundRobin remainder target ceilings).getD i 0 ≤ level + 1 ∧
      ((roundRobin remainder target ceilings).getD i 0 < ceilings.getD i 0 →
        level ≤ (roundRobin remainder target ceilings).getD i 0) := by
  cases remainder
  · exact ⟨_, leadingRoundRobin_level target ceilings⟩
  · refine ⟨waterLevel target ceilings.reverse, fun i => ?_⟩
    have each := reverse_pointwise (leadingRoundRobin target ceilings.reverse) ceilings.reverse 0 0
      (fun share ceiling => share ≤ waterLevel target ceilings.reverse + 1 ∧
        (share < ceiling → waterLevel target ceilings.reverse ≤ share))
      (by rw [leadingRoundRobin_length]) (leadingRoundRobin_level target ceilings.reverse) i
    rw [List.reverse_reverse] at each
    exact each

/-- A site `roundRobin` reaches before another and leaves holding less than it is at its ceiling. -/
private theorem roundRobin_order (remainder : Remainder) (target : Nat) (ceilings : List Nat) (i j : Nat)
    (first : remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i)
    (short : (roundRobin remainder target ceilings).getD i 0 < (roundRobin remainder target ceilings).getD j 0) :
    (roundRobin remainder target ceilings).getD i 0 = ceilings.getD i 0 := by
  cases remainder
  · have order : i < j := by simpa using first
    exact leadingRoundRobin_order target ceilings i j order short
  · have order : j < i := by simpa using first
    by_cases inside : i < ceilings.length
    · have each := reverse_pairwise (leadingRoundRobin target ceilings.reverse) ceilings.reverse 0 0
        (fun early ceiling late _ => early < late → early = ceiling) (by rw [leadingRoundRobin_length])
        (fun k l before _ => leadingRoundRobin_order target ceilings.reverse k l before) i j order
        (by rw [leadingRoundRobin_length, List.length_reverse]; exact inside)
      rw [List.reverse_reverse] at each
      exact each short
    · have past : (roundRobin .trailing target ceilings).getD i 0 = 0 :=
        getD_past _ 0 i (by rw [roundRobin_length]; omega)
      rw [past, getD_past ceilings 0 i (by omega)]

/-- More units give no site of `roundRobin` less. -/
private theorem roundRobin_mono (remainder : Remainder) (target more : Nat) (ceilings : List Nat)
    (grows : target ≤ more) (i : Nat) :
    (roundRobin remainder target ceilings).getD i 0 ≤ (roundRobin remainder more ceilings).getD i 0 := by
  cases remainder
  · exact leadingRoundRobin_mono target more ceilings grows i
  · exact reverse_pointwise (leadingRoundRobin target ceilings.reverse) (leadingRoundRobin more ceilings.reverse)
      0 0 (fun low high => low ≤ high) (by rw [leadingRoundRobin_length, leadingRoundRobin_length])
      (leadingRoundRobin_mono target more ceilings.reverse grows) i

/-- `cappedRoundRobin` is `roundRobin` over the ceilings as naturals, taken as integers. -/
private theorem cappedRoundRobin_eq (remainder : Remainder) (amount : Int) (ceilings : List Int) :
    cappedRoundRobin remainder amount ceilings =
      (roundRobin remainder (min amount.toNat (ceilings.map Int.toNat).sum) (ceilings.map Int.toNat)).map
        Int.ofNat := by
  cases remainder <;> rfl

/-- A share of `cappedRoundRobin` is the share of `roundRobin`, taken as an integer. -/
private theorem cappedRoundRobin_getD (remainder : Remainder) (amount : Int) (ceilings : List Int) (i : Nat) :
    (cappedRoundRobin remainder amount ceilings).getD i 0 =
      (((roundRobin remainder (min amount.toNat (ceilings.map Int.toNat).sum)
        (ceilings.map Int.toNat)).getD i 0 : Nat) : Int) := by
  rw [cappedRoundRobin_eq, getD_map Int.ofNat _ 0 0 rfl]
  rfl

/-- A ceiling that is not positive holds nothing: it is the ceiling as a natural. -/
private theorem ceiling_getD (ceilings : List Int) (i : Nat) :
    max (ceilings.getD i 0) 0 = (((ceilings.map Int.toNat).getD i 0 : Nat) : Int) := by
  rw [getD_map Int.toNat ceilings 0 0 rfl]
  omega

/-- What the ceilings hold is the sum of the ceilings as naturals. -/
private theorem ceilings_sum (ceilings : List Int) :
    (ceilings.map fun ceiling => max ceiling 0).sum = (((ceilings.map Int.toNat).sum : Nat) : Int) := by
  induction ceilings with
  | nil => rfl
  | cons ceiling rest grown =>
    simp only [List.map_cons, List.sum_cons, grown]
    omega

/-- `cappedRoundRobin` gives each site one share. -/
theorem cappedRoundRobin_length (remainder : Remainder) (amount : Int) (ceilings : List Int) :
    (cappedRoundRobin remainder amount ceilings).length = ceilings.length := by
  rw [cappedRoundRobin_eq, List.length_map, roundRobin_length, List.length_map]

/-- `cappedRoundRobin` hands out the amount, where it is not negative, up to what the ceilings that are positive hold. -/
theorem cappedRoundRobin_sum (remainder : Remainder) (amount : Int) (ceilings : List Int) :
    (cappedRoundRobin remainder amount ceilings).sum =
      min (max amount 0) (ceilings.map fun ceiling => max ceiling 0).sum := by
  rw [cappedRoundRobin_eq, sum_ofNat, roundRobin_sum _ _ _ (Nat.min_le_right _ _), ceilings_sum]
  omega

/-- Every share of `cappedRoundRobin` lies between zero and its site's ceiling, or zero where the ceiling is not positive. -/
theorem cappedRoundRobin_bounds (remainder : Remainder) (amount : Int) (ceilings : List Int) (i : Nat) :
    0 ≤ (cappedRoundRobin remainder amount ceilings).getD i 0 ∧
      (cappedRoundRobin remainder amount ceilings).getD i 0 ≤ max (ceilings.getD i 0) 0 := by
  rw [cappedRoundRobin_getD, ceiling_getD]
  exact ⟨Int.natCast_nonneg _, Int.ofNat_le.mpr (roundRobin_bound _ _ _ i)⟩

/-- A site `cappedRoundRobin` leaves below its ceiling holds at most a unit less than any other site. -/
theorem cappedRoundRobin_fair (remainder : Remainder) (amount : Int) (ceilings : List Int) (i j : Nat)
    (room : (cappedRoundRobin remainder amount ceilings).getD i 0 < max (ceilings.getD i 0) 0) :
    (cappedRoundRobin remainder amount ceilings).getD j 0 ≤
      (cappedRoundRobin remainder amount ceilings).getD i 0 + 1 := by
  rw [cappedRoundRobin_getD, ceiling_getD] at room
  rw [cappedRoundRobin_getD, cappedRoundRobin_getD]
  have room' := Int.ofNat_lt.mp room
  obtain ⟨level, each⟩ := roundRobin_level remainder (min amount.toNat (ceilings.map Int.toNat).sum)
    (ceilings.map Int.toNat)
  have atI := each i
  have atJ := each j
  omega

/-- A site `cappedRoundRobin` reaches before another, in the order `remainder` gives, and leaves holding less than it is at its ceiling. -/
theorem cappedRoundRobin_order (remainder : Remainder) (amount : Int) (ceilings : List Int) (i j : Nat)
    (first : remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i)
    (short : (cappedRoundRobin remainder amount ceilings).getD i 0 <
      (cappedRoundRobin remainder amount ceilings).getD j 0) :
    (cappedRoundRobin remainder amount ceilings).getD i 0 = max (ceilings.getD i 0) 0 := by
  rw [cappedRoundRobin_getD, cappedRoundRobin_getD] at short
  rw [cappedRoundRobin_getD, ceiling_getD]
  exact congrArg _ (roundRobin_order remainder _ _ i j first (Int.ofNat_lt.mp short))

/-- A larger amount gives no site of `cappedRoundRobin` less. -/
theorem cappedRoundRobin_monotone (remainder : Remainder) (amount more : Int) (ceilings : List Int) (i : Nat)
    (grows : amount ≤ more) :
    (cappedRoundRobin remainder amount ceilings).getD i 0 ≤
      (cappedRoundRobin remainder more ceilings).getD i 0 := by
  rw [cappedRoundRobin_getD, cappedRoundRobin_getD]
  exact Int.ofNat_le.mpr (roundRobin_mono remainder _ _ _ (by omega) i)

/-- Only `cappedRoundRobin` gives each site a share, hands out what it does, keeps every share between zero and its ceiling, leaves a site below its ceiling at most a unit below any other, and leaves a site the remainder answer reaches first below a later one only at its ceiling. -/
theorem cappedRoundRobin_unique (remainder : Remainder) (amount : Int) (ceilings shares : List Int)
    (sized : shares.length = ceilings.length)
    (conserved : shares.sum = min (max amount 0) (ceilings.map fun ceiling => max ceiling 0).sum)
    (bounded : ∀ i < shares.length, 0 ≤ shares.getD i 0 ∧ shares.getD i 0 ≤ max (ceilings.getD i 0) 0)
    (fair : ∀ i < shares.length, ∀ j < shares.length,
      shares.getD i 0 < max (ceilings.getD i 0) 0 → shares.getD j 0 ≤ shares.getD i 0 + 1)
    (ordered : ∀ i < shares.length, ∀ j < shares.length,
      (remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i) →
        shares.getD i 0 < shares.getD j 0 → shares.getD i 0 = max (ceilings.getD i 0) 0) :
    shares = cappedRoundRobin remainder amount ceilings := by
  have length : shares.length = (cappedRoundRobin remainder amount ceilings).length := by
    rw [cappedRoundRobin_length, sized]
  have summed : shares.sum = (cappedRoundRobin remainder amount ceilings).sum := by
    rw [cappedRoundRobin_sum, conserved]
  refine eq_of_getD_le shares _ length summed fun i inside => Int.not_lt.mp fun above => ?_
  obtain ⟨j, bound, below⟩ := exists_above shares _ length summed i above
  have roomI := (cappedRoundRobin_bounds remainder amount ceilings i).2
  have roomJ := (bounded j bound).2
  have fairS := fair i inside j bound (by omega)
  have fairT := cappedRoundRobin_fair remainder amount ceilings j i (by omega)
  have boundI := (bounded i inside).1
  rcases Nat.lt_or_ge i j with before | after
  · cases remainder
    · have := ordered i inside j bound (Or.inl ⟨rfl, before⟩) (by omega)
      omega
    · have := cappedRoundRobin_order .trailing amount ceilings j i (Or.inr ⟨rfl, before⟩) (by omega)
      omega
  · have different : j ≠ i := by
      intro same
      rw [same] at below
      omega
    cases remainder
    · have := cappedRoundRobin_order .leading amount ceilings j i (Or.inl ⟨rfl, by omega⟩) (by omega)
      omega
    · have := ordered i inside j bound (Or.inr ⟨rfl, by omega⟩) (by omega)
      omega

/-!
## The weighted level

A level `p / q` at which the rooms hold no more than `target` stays so for every step of `settle`, which rises to the level at which the rooms full at the old level hold their ceilings and the others spread the rest by weight.
A room full at the old level is full at the new one, so each step either adds a room to those full or reaches a level the next step keeps.
There are only so many rooms, so the steps `weightedLevel` takes reach a level the next step keeps, and at it the rooms hold `target` exactly.
The one exception is a level with no denominator, which the steps reach only once every room is full and the ceilings hold no more than `target`.
-/

/-- The share `room` holds at the level `p / q`, times `q`: its ceiling times `q`, or its weight times `p` where that is less. -/
private def scaled (p q : Nat) (room : Room) : Nat :=
  min (room.ceiling * q) (p * room.weight)

/-- The level one step of `settle` takes the level `p / q` to, as a numerator and a denominator. -/
private def step (target : Nat) (rooms : List Room) (p q : Nat) : Nat × Nat :=
  (target - ((rooms.filter (full p q)).map (·.ceiling)).sum,
    ((rooms.filter fun room => !full p q room).map (·.weight)).sum)

/-- What `settle` keeps from step to step: the rooms hold no more than `target` at the level `p / q`, and the denominator is zero only once the ceilings hold no more than `target`. -/
private def Below (target : Nat) (rooms : List Room) (p q : Nat) : Prop :=
  (rooms.map (scaled p q)).sum ≤ target * q ∧ (q = 0 → (rooms.map (·.ceiling)).sum ≤ target)

/-- Whether a room is full is whether its ceiling times the denominator is at most its weight times the numerator. -/
private theorem full_iff (p q : Nat) (room : Room) :
    full p q room = true ↔ room.ceiling * q ≤ p * room.weight := by
  simp [full]

/-- The rooms hold at the level `p / q` the ceilings of those full at it times `q`, and the weights of the others times `p`. -/
private theorem scaled_split (p q : Nat) (rooms : List Room) :
    (rooms.map (scaled p q)).sum = ((rooms.filter (full p q)).map (·.ceiling)).sum * q +
      p * ((rooms.filter fun room => !full p q room).map (·.weight)).sum := by
  induction rooms with
  | nil => simp
  | cons room rest grown =>
    rw [List.map_cons, List.sum_cons, grown, List.filter_cons, List.filter_cons]
    by_cases fits : room.ceiling * q ≤ p * room.weight
    · have yes : full p q room = true := (full_iff p q room).mpr fits
      simp only [yes, ite_true, Bool.not_true, Bool.false_eq_true, ite_false, List.map_cons, List.sum_cons,
        Nat.add_mul, scaled, Nat.min_eq_left fits]
      omega
    · have no : full p q room = false := by
        cases known : full p q room
        · rfl
        · exact absurd ((full_iff p q room).mp known) fits
      simp only [no, Bool.false_eq_true, ite_false, Bool.not_false, ite_true, List.map_cons, List.sum_cons,
        Nat.mul_add, scaled, Nat.min_eq_right (Nat.le_of_lt (Nat.lt_of_not_le fits))]
      omega

/-- The rooms hold at the level `p / q` no more than the ceilings of any of them times `q` and the weights of the others times `p`. -/
private theorem scaled_le_split (p q : Nat) (rooms : List Room) (chosen : Room → Bool) :
    (rooms.map (scaled p q)).sum ≤ ((rooms.filter chosen).map (·.ceiling)).sum * q +
      p * ((rooms.filter fun room => !chosen room).map (·.weight)).sum := by
  induction rooms with
  | nil => simp
  | cons room rest grown =>
    rw [List.map_cons, List.sum_cons, List.filter_cons, List.filter_cons]
    have least : scaled p q room ≤ room.ceiling * q ∧ scaled p q room ≤ p * room.weight :=
      ⟨Nat.min_le_left _ _, Nat.min_le_right _ _⟩
    cases picked : chosen room
    · simp only [Bool.false_eq_true, ite_false, Bool.not_false, ite_true, List.map_cons, List.sum_cons,
        Nat.mul_add]
      omega
    · simp only [ite_true, Bool.not_true, Bool.false_eq_true, ite_false, List.map_cons, List.sum_cons,
        Nat.add_mul]
      omega

/-- Where every weight is positive, weights of no room sum to zero only when every room is chosen. -/
private theorem all_chosen (rooms : List Room) (chosen : Room → Bool) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (none : ((rooms.filter fun room => !chosen room).map (·.weight)).sum = 0) :
    ∀ room ∈ rooms, chosen room = true := by
  induction rooms with
  | nil => intro room member; cases member
  | cons first rest grown =>
    rw [List.filter_cons] at none
    intro room member
    cases picked : chosen first
    · simp only [picked, Bool.not_false, ite_true, List.map_cons, List.sum_cons] at none
      have := positive first (List.mem_cons_self ..)
      omega
    · simp only [picked, Bool.not_true, Bool.false_eq_true, ite_false] at none
      rcases List.mem_cons.mp member with same | deeper
      · rw [same]; exact picked
      · exact grown (fun other inner => positive other (List.mem_cons_of_mem _ inner)) none room deeper

/-- One step of `settle` keeps `Below`, and every room full at the level is full at the next. -/
private theorem step_spec (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (p q : Nat) (below : Below target rooms p q) :
    Below target rooms (step target rooms p q).1 (step target rooms p q).2 ∧
      ∀ room, full p q room = true → full (step target rooms p q).1 (step target rooms p q).2 room = true := by
  have split := scaled_split p q rooms
  unfold step
  simp only []
  by_cases zero : q = 0
  · subst zero
    have allFull : ∀ room ∈ rooms, full p 0 room = true := fun room _ => by
      rw [full_iff]; simp
    have none : ((rooms.filter fun room => !full p 0 room).map (·.weight)).sum = 0 := by
      rw [List.filter_eq_nil_iff.mpr (fun room member => by simp [allFull room member])]
      rfl
    rw [none]
    refine ⟨⟨?_, fun _ => below.2 rfl⟩, fun room _ => by rw [full_iff]; simp⟩
    simp only [Nat.mul_zero]
    have zeroed : ∀ room ∈ rooms, scaled (target - ((rooms.filter (full p 0)).map (·.ceiling)).sum) 0 room = 0 :=
      fun room _ => by simp [scaled]
    rw [List.map_congr_left zeroed, sum_map_zero]
    exact Nat.le_refl 0
  · have positiveQ : 0 < q := Nat.pos_of_ne_zero zero
    generalize held : ((rooms.filter (full p q)).map (·.ceiling)).sum = heldSum at split
    generalize rest : ((rooms.filter fun room => !full p q room).map (·.weight)).sum = restSum at split
    have fitsHeld : heldSum ≤ target := by
      have := below.1
      have : heldSum * q ≤ target * q := by omega
      exact Nat.le_of_mul_le_mul_right this positiveQ
    have rises : p * restSum ≤ (target - heldSum) * q := by
      rw [Nat.sub_mul]
      have := below.1
      omega
    refine ⟨⟨?_, ?_⟩, ?_⟩
    · have bound := scaled_le_split (target - heldSum) restSum rooms (full p q)
      rw [held, rest] at bound
      have total : heldSum * restSum + (target - heldSum) * restSum = target * restSum := by
        rw [← Nat.add_mul, Nat.add_sub_cancel' fitsHeld]
      omega
    · intro nothing
      have chosen := all_chosen rooms (full p q) positive (by rw [rest]; exact nothing)
      rw [List.filter_eq_self.mpr chosen] at held
      rw [← held] at fitsHeld
      exact fitsHeld
    · intro room fits
      rw [full_iff] at fits ⊢
      apply Nat.le_of_mul_le_mul_right _ positiveQ
      calc room.ceiling * restSum * q = room.ceiling * q * restSum := by
            rw [Nat.mul_assoc, Nat.mul_comm restSum q, ← Nat.mul_assoc]
        _ ≤ p * room.weight * restSum := Nat.mul_le_mul_right _ fits
        _ = p * restSum * room.weight := by
            rw [Nat.mul_assoc, Nat.mul_comm room.weight restSum, ← Nat.mul_assoc]
        _ ≤ (target - heldSum) * q * room.weight := Nat.mul_le_mul_right _ rises
        _ = (target - heldSum) * room.weight * q := by
            rw [Nat.mul_assoc, Nat.mul_comm q room.weight, ← Nat.mul_assoc]

/-- The existing water-level invariant exposed for native transition refinements. -/
def levelBelow (target : Nat) (rooms : List Room) (p q : Nat) : Prop :=
  Below target rooms p q

/-- The existing water-level transition exposed without changing its arithmetic. -/
def levelStep (target : Nat) (rooms : List Room) (p q : Nat) : Nat × Nat :=
  step target rooms p q

/-- The capacity held by precisely the rooms classified as full at this level. -/
def fullCapacity (rooms : List Room) (p q : Nat) : Nat :=
  ((rooms.filter (full p q)).map (·.ceiling)).sum

/-- The invariant bounds the full total, makes subtraction exact, and survives the next transition. -/
theorem level_step_bounded (target : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (p q : Nat)
    (below : levelBelow target rooms p q) :
    fullCapacity rooms p q ≤ target ∧
      (levelStep target rooms p q).1 + fullCapacity rooms p q = target ∧
      (levelStep target rooms p q).1 ≤ target ∧
      levelBelow target rooms (levelStep target rooms p q).1 (levelStep target rooms p q).2 := by
  change Below target rooms p q at below
  have capacityBound : fullCapacity rooms p q ≤ target := by
    by_cases zero : q = 0
    · subst q
      have allFull : ∀ room ∈ rooms, full p 0 room = true := by
        intro room _
        rw [full_iff]
        simp
      have selected : rooms.filter (full p 0) = rooms := List.filter_eq_self.mpr allFull
      simpa only [fullCapacity, selected] using below.2 rfl
    · have split := scaled_split p q rooms
      have bound := below.1
      have multiplied : fullCapacity rooms p q * q ≤ target * q := by
        unfold fullCapacity
        omega
      exact Nat.le_of_mul_le_mul_right multiplied (by omega)
  have preserved := (step_spec target rooms positive p q below).1
  refine ⟨capacityBound, ?_, ?_, preserved⟩
  · change target - fullCapacity rooms p q + fullCapacity rooms p q = target
    omega
  · change target - fullCapacity rooms p q ≤ target
    omega

/-- A room full before the transition remains full afterward. -/
theorem level_step_preserves_full (target : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (p q : Nat)
    (below : levelBelow target rooms p q) (room : Room) (wasFull : full p q room = true) :
    full (levelStep target rooms p q).1 (levelStep target rooms p q).2 room = true :=
  (step_spec target rooms positive p q below).2 room wasFull

/-- A nonempty list with both a full room and an open room witnesses the transition bounds. -/
private theorem level_step_bounded_witness :
    fullCapacity [⟨1, 1⟩, ⟨1, 5⟩] 4 2 ≤ 4 ∧
      (levelStep 4 [⟨1, 1⟩, ⟨1, 5⟩] 4 2).1 + fullCapacity [⟨1, 1⟩, ⟨1, 5⟩] 4 2 = 4 ∧
      (levelStep 4 [⟨1, 1⟩, ⟨1, 5⟩] 4 2).1 ≤ 4 ∧
      levelBelow 4 [⟨1, 1⟩, ⟨1, 5⟩]
        (levelStep 4 [⟨1, 1⟩, ⟨1, 5⟩] 4 2).1 (levelStep 4 [⟨1, 1⟩, ⟨1, 5⟩] 4 2).2 :=
  level_step_bounded 4 [⟨1, 1⟩, ⟨1, 5⟩] (by simp) 4 2 (by unfold levelBelow Below; decide)

/-- The all-full zero-denominator boundary also witnesses the transition bounds. -/
private theorem level_step_bounded_zero_witness :
    fullCapacity [⟨1, 1⟩, ⟨1, 5⟩] 0 0 ≤ 6 ∧
      (levelStep 6 [⟨1, 1⟩, ⟨1, 5⟩] 0 0).1 + fullCapacity [⟨1, 1⟩, ⟨1, 5⟩] 0 0 = 6 ∧
      (levelStep 6 [⟨1, 1⟩, ⟨1, 5⟩] 0 0).1 ≤ 6 ∧
      levelBelow 6 [⟨1, 1⟩, ⟨1, 5⟩]
        (levelStep 6 [⟨1, 1⟩, ⟨1, 5⟩] 0 0).1 (levelStep 6 [⟨1, 1⟩, ⟨1, 5⟩] 0 0).2 :=
  level_step_bounded 6 [⟨1, 1⟩, ⟨1, 5⟩] (by simp) 0 0 (by unfold levelBelow Below; decide)

/-- A full room beside an open room witnesses preservation of fullness. -/
private theorem level_step_preserves_full_witness :
    full (levelStep 4 [⟨1, 1⟩, ⟨1, 5⟩] 4 2).1
      (levelStep 4 [⟨1, 1⟩, ⟨1, 5⟩] 4 2).2 ⟨1, 1⟩ = true :=
  level_step_preserves_full 4 [⟨1, 1⟩, ⟨1, 5⟩] (by simp) 4 2
    (by unfold levelBelow Below; decide) ⟨1, 1⟩ (by decide)

/-- The zero-denominator boundary witnesses preservation of an already full room. -/
private theorem level_step_preserves_full_zero_witness :
    full (levelStep 6 [⟨1, 1⟩, ⟨1, 5⟩] 0 0).1
      (levelStep 6 [⟨1, 1⟩, ⟨1, 5⟩] 0 0).2 ⟨1, 5⟩ = true :=
  level_step_preserves_full 6 [⟨1, 1⟩, ⟨1, 5⟩] (by simp) 0 0
    (by unfold levelBelow Below; decide) ⟨1, 5⟩ (by decide)

/-- Where `g` holds of every member `f` holds of, and of one it does not, `g` holds of more members than `f`. -/
private theorem filter_length_lt {α : Type} (l : List α) (f g : α → Bool)
    (wider : ∀ x ∈ l, f x = true → g x = true) (gained : ∃ x ∈ l, g x = true ∧ f x = false) :
    (l.filter f).length < (l.filter g).length := by
  have le : ∀ l : List α, (∀ x ∈ l, f x = true → g x = true) → (l.filter f).length ≤ (l.filter g).length := by
    intro l
    induction l with
    | nil => intro _; exact Nat.le_refl 0
    | cons x rest grown =>
      intro wider
      have tail := grown fun y member => wider y (List.mem_cons_of_mem x member)
      rw [List.filter_cons, List.filter_cons]
      cases picked : f x
      · cases other : g x <;> simp only [Bool.false_eq_true, ite_false, ite_true, List.length_cons] <;> omega
      · have := wider x (List.mem_cons_self ..) picked
        simp only [this, ite_true, List.length_cons]
        omega
  induction l with
  | nil => obtain ⟨_, member, _⟩ := gained; cases member
  | cons x rest grown =>
    have tail := le rest fun y member => wider y (List.mem_cons_of_mem x member)
    rw [List.filter_cons, List.filter_cons]
    obtain ⟨y, member, yes, no⟩ := gained
    rcases List.mem_cons.mp member with same | deeper
    · subst same
      simp only [yes, no, Bool.false_eq_true, ite_false, ite_true, List.length_cons]
      omega
    · have more := grown (fun z inner => wider z (List.mem_cons_of_mem x inner)) ⟨y, deeper, yes, no⟩
      cases picked : f x
      · cases other : g x <;> simp only [Bool.false_eq_true, ite_false, ite_true, List.length_cons] <;> omega
      · have := wider x (List.mem_cons_self ..) picked
        simp only [this, ite_true, List.length_cons]
        omega

/-- `settle` at a level `step` keeps stays there. -/
private theorem settle_fixed (target : Nat) (rooms : List Room) (fuel p q : Nat)
    (fixed : step target rooms p q = (p, q)) : settle target rooms fuel p q = (p, q) := by
  induction fuel with
  | zero => rfl
  | succ fuel grown =>
    have first : (step target rooms p q).1 = p := by rw [fixed]
    have second : (step target rooms p q).2 = q := by rw [fixed]
    change settle target rooms fuel (step target rooms p q).1 (step target rooms p q).2 = (p, q)
    rw [first, second, grown]

/-- A step from two levels at which the same rooms are full goes to the same level. -/
private theorem step_congr (target : Nat) (rooms : List Room) (p q p' q' : Nat)
    (same : ∀ room ∈ rooms, full p' q' room = full p q room) :
    step target rooms p' q' = step target rooms p q := by
  unfold step
  rw [List.filter_congr same,
    List.filter_congr (p := fun room => !full p' q' room) (fun room member => by rw [same room member])]

/-- With enough steps left, `settle` reaches a level `step` keeps, and keeps what `step` keeps on the way: each step either keeps the level or adds a room to those full at it, and there are only so many rooms. -/
private theorem settle_spec (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (fuel p q : Nat) (below : Below target rooms p q)
    (enough : rooms.length + 1 ≤ fuel + (rooms.filter (full p q)).length) :
    Below target rooms (settle target rooms fuel p q).1 (settle target rooms fuel p q).2 ∧
      step target rooms (settle target rooms fuel p q).1 (settle target rooms fuel p q).2 =
        settle target rooms fuel p q := by
  induction fuel generalizing p q with
  | zero =>
    have := List.length_filter_le (full p q) rooms
    omega
  | succ fuel grown =>
    change Below target rooms
        (settle target rooms fuel (step target rooms p q).1 (step target rooms p q).2).1
        (settle target rooms fuel (step target rooms p q).1 (step target rooms p q).2).2 ∧
      step target rooms
          (settle target rooms fuel (step target rooms p q).1 (step target rooms p q).2).1
          (settle target rooms fuel (step target rooms p q).1 (step target rooms p q).2).2 =
        settle target rooms fuel (step target rooms p q).1 (step target rooms p q).2
    have next := step_spec target rooms positive p q below
    by_cases same : ∀ room ∈ rooms,
        full (step target rooms p q).1 (step target rooms p q).2 room = full p q room
    · have kept : step target rooms (step target rooms p q).1 (step target rooms p q).2 =
          ((step target rooms p q).1, (step target rooms p q).2) :=
        step_congr target rooms p q _ _ same
      rw [settle_fixed target rooms fuel _ _ kept]
      exact ⟨next.1, kept⟩
    · have gained : ∃ room ∈ rooms,
          full (step target rooms p q).1 (step target rooms p q).2 room = true ∧ full p q room = false := by
        refine Classical.byContradiction fun none => same fun room member => ?_
        cases now : full p q room
        · cases later : full (step target rooms p q).1 (step target rooms p q).2 room
          · rfl
          · exact absurd ⟨room, member, later, now⟩ none
        · exact next.2 room now
      have more := filter_length_lt rooms (full p q) (full (step target rooms p q).1 (step target rooms p q).2)
        (fun room _ => next.2 room) gained
      exact grown _ _ next.1 (by omega)

/-- The level `weightedLevel` finds is one `step` keeps, and the rooms hold no more than `target` at it. -/
private theorem weightedLevel_spec (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight) :
    Below target rooms (weightedLevel target rooms).1 (weightedLevel target rooms).2 ∧
      step target rooms (weightedLevel target rooms).1 (weightedLevel target rooms).2 = weightedLevel target rooms := by
  have start : Below target rooms target (rooms.map (·.weight)).sum := by
    constructor
    · have each := sum_map_le rooms (scaled target (rooms.map (·.weight)).sum) (fun room => target * room.weight)
        fun room _ => Nat.min_le_right _ _
      have spread : (rooms.map fun room => target * room.weight).sum = target * (rooms.map (·.weight)).sum := by
        rw [Nat.mul_comm, ← sum_map_mul]
        simp only [Nat.mul_comm]
      omega
    · intro none
      have empty : rooms = [] := by
        cases rooms with
        | nil => rfl
        | cons first rest =>
          have := positive first (List.mem_cons_self ..)
          simp only [List.map_cons, List.sum_cons] at none
          omega
      subst empty
      exact Nat.zero_le _
  exact settle_spec target rooms positive (rooms.length + 1) _ _ start (by omega)

/-- Where the level `weightedLevel` finds has a denominator, the rooms hold `target` at it exactly. -/
private theorem weightedLevel_exact (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (denominator : 0 < (weightedLevel target rooms).2) :
    (rooms.map (scaled (weightedLevel target rooms).1 (weightedLevel target rooms).2)).sum =
      target * (weightedLevel target rooms).2 := by
  have spec := weightedLevel_spec target rooms positive
  generalize level : weightedLevel target rooms = found at spec denominator ⊢
  obtain ⟨p, q⟩ := found
  simp only [] at spec denominator ⊢
  have split := scaled_split p q rooms
  have first : (step target rooms p q).1 = p := by rw [spec.2]
  have second : (step target rooms p q).2 = q := by rw [spec.2]
  unfold step at first second
  simp only [] at first second
  generalize held : ((rooms.filter (full p q)).map (·.ceiling)).sum = heldSum at split first
  rw [second] at split
  have below := spec.1.1
  have fitsHeld : heldSum ≤ target := by
    have : heldSum * q ≤ target * q := by omega
    exact Nat.le_of_mul_le_mul_right this denominator
  rw [split, ← first, Nat.mul_comm (target - heldSum) q, Nat.mul_comm heldSum q, ← Nat.mul_add,
    Nat.add_sub_cancel' fitsHeld, Nat.mul_comm]

/-- Where the level `weightedLevel` finds has no denominator, the ceilings hold no more than `target`. -/
private theorem weightedLevel_zero (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (zero : (weightedLevel target rooms).2 = 0) : (rooms.map (·.ceiling)).sum ≤ target :=
  (weightedLevel_spec target rooms positive).1.2 zero

/-!
## Rounding at a level

At a level at which the rooms hold `target`, each room's share rounded down is at most its share, and the units that rounding leaves over are no more than the rooms whose share does not divide.
So `rounded` hands out `target`, and every share lies within a unit of its room's share.
Two levels at which the rooms hold one amount give every room the same share, and a level at which they hold more gives no room less, so what holds at one such level holds at every other.
-/

/-- A room's share rounded down, times `q`, is at most its share times `q`. -/
private theorem floorShare_le (p q : Nat) (room : Room) :
    floorShare p q room * q ≤ scaled p q room := by
  unfold floorShare scaled
  by_cases fits : room.ceiling * q ≤ p * room.weight
  · simp only [(full_iff p q room).mpr fits, ite_true]
    omega
  · have no : full p q room = false := by
      cases known : full p q room
      · rfl
      · exact absurd ((full_iff p q room).mp known) fits
    simp only [no, Bool.false_eq_true, ite_false]
    have := Nat.div_mul_le_self (p * room.weight) q
    omega

/-- A room's share times `q` is less than its share rounded down, and one unit more, times `q`. -/
private theorem lt_floorShare (p q : Nat) (room : Room) (positive : 0 < q) :
    scaled p q room < floorShare p q room * q + q := by
  unfold floorShare scaled
  by_cases fits : room.ceiling * q ≤ p * room.weight
  · simp only [(full_iff p q room).mpr fits, ite_true]
    omega
  · have no : full p q room = false := by
      cases known : full p q room
      · rfl
      · exact absurd ((full_iff p q room).mp known) fits
    simp only [no, Bool.false_eq_true, ite_false]
    have := Nat.lt_div_mul_add (a := p * room.weight) positive
    omega

/-- A share that divides is its share rounded down, and one that does not is more. -/
private theorem floorShare_divides (p q : Nat) (room : Room) :
    (divides p q room = true → floorShare p q room * q = scaled p q room) ∧
      (divides p q room = false → floorShare p q room * q < scaled p q room) := by
  unfold divides floorShare scaled
  have parts := Nat.div_add_mod (p * room.weight) q
  by_cases fits : room.ceiling * q ≤ p * room.weight
  · simp only [(full_iff p q room).mpr fits, ite_true, Bool.true_or, Bool.true_eq_false, false_implies,
      and_true]
    omega
  · have no : full p q room = false := by
      cases known : full p q room
      · rfl
      · exact absurd ((full_iff p q room).mp known) fits
    simp only [no, Bool.false_or, Bool.false_eq_true, ite_false, beq_iff_eq, beq_eq_false_iff_ne, ne_eq]
    rw [Nat.mul_comm (p * room.weight / q) q]
    constructor <;> intro rest <;> omega

/-- A room's share rounded down is at most its ceiling, and one that does not divide is below it. -/
private theorem floorShare_ceiling (p q : Nat) (room : Room) :
    floorShare p q room ≤ room.ceiling ∧ (divides p q room = false → floorShare p q room + 1 ≤ room.ceiling) := by
  unfold divides floorShare
  by_cases fits : room.ceiling * q ≤ p * room.weight
  · simp only [(full_iff p q room).mpr fits, ite_true, Bool.true_or, Bool.true_eq_false, false_implies,
      and_true]
    omega
  · have no : full p q room = false := by
      cases known : full p q room
      · rfl
      · exact absurd ((full_iff p q room).mp known) fits
    simp only [no, Bool.false_eq_true, ite_false, Bool.false_or]
    have positive : 0 < q := by
      cases q with
      | zero => simp at fits
      | succ q => exact Nat.succ_pos q
    have below : p * room.weight / q < room.ceiling := (Nat.div_lt_iff_lt_mul positive).mpr (by omega)
    constructor
    · omega
    · intro _; omega

/-- At a level with no denominator every room is full, holds its ceiling, and divides. -/
private theorem floorShare_zero (p : Nat) (room : Room) :
    floorShare p 0 room = room.ceiling ∧ divides p 0 room = true := by
  have yes : full p 0 room = true := by rw [full_iff]; simp
  simp [floorShare, divides, yes]

/-- The room a list of rooms reads past its end, `⟨1, 0⟩`, holds nothing rounded down at any level, and takes no unit more. -/
private theorem floorShare_default (p q : Nat) :
    (floorShare p q ⟨1, 0⟩, !divides p q ⟨1, 0⟩) = (0, false) := by
  have yes : full p q ⟨1, 0⟩ = true := by rw [full_iff]; simp
  simp [floorShare, divides, yes]

/-- `roundUp` is `bump` over each room's share rounded down and whether it does not divide. -/
private theorem roundUp_eq (p q extra : Nat) (rooms : List Room) :
    roundUp p q extra rooms = bump extra (rooms.map fun room => (floorShare p q room, !divides p q room)) := by
  induction rooms generalizing extra with
  | nil => rfl
  | cons room rest grown =>
    unfold roundUp bump
    cases known : divides p q room <;> simp [known, grown]

/-- No ceiling is more than the ceilings hold together. -/
private theorem ceiling_le_sum (rooms : List Room) : ∀ room ∈ rooms, room.ceiling ≤ (rooms.map (·.ceiling)).sum :=
  le_sum_of_mem rooms (·.ceiling)

/-- The shares rounded down, times `q`, are at most the shares times `q`. -/
private theorem floor_sum_le (p q : Nat) (rooms : List Room) :
    (rooms.map (floorShare p q)).sum * q ≤ (rooms.map (scaled p q)).sum := by
  rw [← sum_map_mul]
  exact sum_map_le rooms _ _ fun room _ => floorShare_le p q room

/-- The shares times `q` are at most the shares rounded down and a unit for each share that does not divide, times `q`. -/
private theorem scaled_sum_le (p q : Nat) (rooms : List Room) (positive : 0 < q) :
    (rooms.map (scaled p q)).sum ≤
      ((rooms.map (floorShare p q)).sum +
        ((rooms.map fun room => (floorShare p q room, !divides p q room)).filter (·.2)).length) * q := by
  induction rooms with
  | nil => simp
  | cons room rest grown =>
    have parts := floorShare_divides p q room
    have above := lt_floorShare p q room positive
    rw [List.map_cons, List.sum_cons, List.map_cons, List.sum_cons, List.map_cons, List.filter_cons]
    cases known : divides p q room
    · simp only [Bool.not_false, ite_true, List.length_cons, Nat.add_mul, Nat.one_mul]
      simp only [Nat.add_mul] at grown
      omega
    · have := parts.1 known
      simp only [Bool.not_true, Bool.false_eq_true, ite_false, Nat.add_mul]
      simp only [Nat.add_mul] at grown
      omega

/-- A share that is its room's share rounded down, or one unit more where that does not divide, lies within a unit of the room's share. -/
private theorem within_of_each (p q : Nat) (room : Room) (share : Nat) (positive : 0 < q)
    (each : share = floorShare p q room ∨ (share = floorShare p q room + 1 ∧ divides p q room = false)) :
    share * q < scaled p q room + q ∧ scaled p q room < share * q + q := by
  have low := floorShare_le p q room
  have high := lt_floorShare p q room positive
  have parts := floorShare_divides p q room
  rcases each with base | more
  · subst base
    omega
  · have := parts.2 more.2
    rw [more.1, Nat.add_mul, Nat.one_mul]
    omega

/-- The level at which a share times `q` is compared with a room's share times `q` can be any at which the rooms hold `target`: the rooms' shares at two such levels are in the same proportion. -/
private theorem scaled_cross (p q p' q' : Nat) (room : Room) (order : p * q' ≤ p' * q) :
    scaled p q room * q' ≤ scaled p' q' room * q := by
  unfold scaled
  rw [← Nat.mul_min_mul_right, ← Nat.mul_min_mul_right]
  have one : room.ceiling * q * q' = room.ceiling * q' * q := by
    rw [Nat.mul_assoc, Nat.mul_comm q q', ← Nat.mul_assoc]
  have two : p * room.weight * q' ≤ p' * room.weight * q := by
    calc p * room.weight * q' = p * q' * room.weight := by
          rw [Nat.mul_assoc, Nat.mul_comm room.weight q', ← Nat.mul_assoc]
      _ ≤ p' * q * room.weight := Nat.mul_le_mul_right _ order
      _ = p' * room.weight * q := by rw [Nat.mul_assoc, Nat.mul_comm q room.weight, ← Nat.mul_assoc]
  omega

/-- At two levels at which the rooms hold one amount, every room holds the same share. -/
private theorem exact_unique (target : Nat) (rooms : List Room) (p q p' q' : Nat)
    (first : (rooms.map (scaled p q)).sum = target * q) (second : (rooms.map (scaled p' q')).sum = target * q') :
    ∀ room ∈ rooms, scaled p q room * q' = scaled p' q' room * q := by
  have sums : (rooms.map fun room => scaled p q room * q').sum = (rooms.map fun room => scaled p' q' room * q).sum := by
    rw [sum_map_mul, sum_map_mul, first, second, Nat.mul_assoc, Nat.mul_assoc, Nat.mul_comm q q']
  rcases Nat.le_total (p * q') (p' * q) with low | high
  · exact eq_of_sum_le rooms _ _ (fun room _ => scaled_cross p q p' q' room low) (by omega)
  · intro room member
    exact (eq_of_sum_le rooms _ _ (fun room _ => scaled_cross p' q' p q room high) (by omega) room member).symm

/-- At a level at which the rooms hold more, no room holds less. -/
private theorem exact_mono (target more : Nat) (rooms : List Room) (p q p' q' : Nat) (grows : target ≤ more)
    (first : (rooms.map (scaled p q)).sum = target * q) (second : (rooms.map (scaled p' q')).sum = more * q') :
    ∀ room ∈ rooms, scaled p q room * q' ≤ scaled p' q' room * q := by
  rcases Nat.le_total (p * q') (p' * q) with low | high
  · exact fun room _ => scaled_cross p q p' q' room low
  · have sums : (rooms.map fun room => scaled p q room * q').sum ≤
        (rooms.map fun room => scaled p' q' room * q).sum := by
      rw [sum_map_mul, sum_map_mul, first, second, Nat.mul_assoc, Nat.mul_assoc, Nat.mul_comm q q']
      exact Nat.mul_le_mul_right _ grows
    intro room member
    exact Nat.le_of_eq (eq_of_sum_le rooms _ _ (fun room _ => scaled_cross p' q' p q room high) sums room
      member).symm

/-- `target` units over the rooms `rooms` at the level `p / q`, from the first room on: each room's share rounded down, and the units that leaves over one each to the rooms whose share does not divide. -/
private def rounded (p q target : Nat) (rooms : List Room) : List Nat :=
  roundUp p q (target - (rooms.map (floorShare p q)).sum) rooms

/-- `rounded` is `bump` over each room's share rounded down and whether it does not divide. -/
private theorem rounded_eq (p q target : Nat) (rooms : List Room) :
    rounded p q target rooms = bump (target - (rooms.map (floorShare p q)).sum)
      (rooms.map fun room => (floorShare p q room, !divides p q room)) :=
  roundUp_eq p q _ rooms

/-- `rounded` gives every room a share. -/
private theorem rounded_length (p q target : Nat) (rooms : List Room) :
    (rounded p q target rooms).length = rooms.length := by
  rw [rounded_eq, bump_length, List.length_map]

/-- The rooms as `bump` reads them at the level `p / q`, read at `i`, are the room read at `i`. -/
private theorem rounded_site (p q : Nat) (rooms : List Room) (i : Nat) :
    (rooms.map fun room => (floorShare p q room, !divides p q room)).getD i (0, false) =
      (floorShare p q (rooms.getD i ⟨1, 0⟩), !divides p q (rooms.getD i ⟨1, 0⟩)) :=
  getD_map _ rooms ⟨1, 0⟩ (0, false) (floorShare_default p q) i

/-- Every share of `rounded` is its room's share rounded down, or one unit more to a room whose share does not divide. -/
private theorem rounded_each (p q target : Nat) (rooms : List Room) (i : Nat) :
    (rounded p q target rooms).getD i 0 = floorShare p q (rooms.getD i ⟨1, 0⟩) ∨
      ((rounded p q target rooms).getD i 0 = floorShare p q (rooms.getD i ⟨1, 0⟩) + 1 ∧
        divides p q (rooms.getD i ⟨1, 0⟩) = false) := by
  rw [rounded_eq]
  rcases bump_each _ _ i with base | more
  · left
    rw [base, rounded_site]
  · right
    rw [rounded_site] at more
    simpa using more

/-- A share of `rounded` that does not divide and is not raised has no share after it raised. -/
private theorem rounded_raised (p q target : Nat) (rooms : List Room) (i j : Nat) (order : i < j)
    (spare : divides p q (rooms.getD i ⟨1, 0⟩) = false)
    (later : (rounded p q target rooms).getD j 0 = floorShare p q (rooms.getD j ⟨1, 0⟩) + 1) :
    (rounded p q target rooms).getD i 0 = floorShare p q (rooms.getD i ⟨1, 0⟩) + 1 := by
  rw [rounded_eq] at later ⊢
  have raised := bump_order (target - (rooms.map (floorShare p q)).sum)
    (rooms.map fun room => (floorShare p q room, !divides p q room)) i j order
    (by rw [rounded_site p q rooms i]; simp only [spare, Bool.not_false])
    (by rw [later, rounded_site p q rooms j])
  rw [raised, rounded_site p q rooms i]

/-- No share of `rounded` is above its room's ceiling. -/
private theorem rounded_bound (p q target : Nat) (rooms : List Room) (i : Nat) :
    (rounded p q target rooms).getD i 0 ≤ (rooms.getD i ⟨1, 0⟩).ceiling := by
  have bound := floorShare_ceiling p q (rooms.getD i ⟨1, 0⟩)
  rcases rounded_each p q target rooms i with base | more
  · omega
  · have := bound.2 more.2
    omega

/-- At a level at which the rooms hold `target`, `rounded` hands out `target`. -/
private theorem rounded_sum (p q target : Nat) (rooms : List Room) (positive : 0 < q)
    (exact : (rooms.map (scaled p q)).sum = target * q) : (rounded p q target rooms).sum = target := by
  rw [rounded_eq, bump_sum, List.map_map]
  have base : (rooms.map ((·.1) ∘ fun room => (floorShare p q room, !divides p q room))).sum =
      (rooms.map (floorShare p q)).sum := rfl
  rw [base]
  have low := floor_sum_le p q rooms
  have high := scaled_sum_le p q rooms positive
  rw [exact] at low high
  have fits : (rooms.map (floorShare p q)).sum ≤ target := Nat.le_of_mul_le_mul_right low positive
  have enough : target ≤ (rooms.map (floorShare p q)).sum +
      ((rooms.map fun room => (floorShare p q room, !divides p q room)).filter (·.2)).length :=
    Nat.le_of_mul_le_mul_right high positive
  omega

/-- Every share of `rounded` lies within a unit of its room's share. -/
private theorem rounded_within (p q target : Nat) (rooms : List Room) (positive : 0 < q) (i : Nat) :
    (rounded p q target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩) + q ∧
      scaled p q (rooms.getD i ⟨1, 0⟩) < (rounded p q target rooms).getD i 0 * q + q :=
  within_of_each p q _ _ positive (rounded_each p q target rooms i)

/-- A share of `rounded` below its room's share has no share after it above its own room's share. -/
private theorem rounded_order (p q target : Nat) (rooms : List Room) (i j : Nat) (order : i < j)
    (short : (rounded p q target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩)) :
    (rounded p q target rooms).getD j 0 * q ≤ scaled p q (rooms.getD j ⟨1, 0⟩) := by
  by_cases none : q = 0
  · subst none
    simp [scaled] at short
  · have positive : 0 < q := Nat.pos_of_ne_zero none
    have high := lt_floorShare p q (rooms.getD i ⟨1, 0⟩) positive
    have parts := floorShare_divides p q (rooms.getD i ⟨1, 0⟩)
    have base : (rounded p q target rooms).getD i 0 = floorShare p q (rooms.getD i ⟨1, 0⟩) := by
      rcases rounded_each p q target rooms i with base | more
      · exact base
      · rw [more.1, Nat.add_mul, Nat.one_mul] at short
        omega
    have spare : divides p q (rooms.getD i ⟨1, 0⟩) = false := by
      cases known : divides p q (rooms.getD i ⟨1, 0⟩)
      · rfl
      · have := parts.1 known
        rw [base] at short
        omega
    have baseJ : (rounded p q target rooms).getD j 0 = floorShare p q (rooms.getD j ⟨1, 0⟩) := by
      rcases rounded_each p q target rooms j with base' | more
      · exact base'
      · have := rounded_raised p q target rooms i j order spare more.1
        omega
    rw [baseJ]
    exact floorShare_le p q _

/-!
## The weighted distribution over rooms

`leadingWeighted` is `rounded` at the weighted level, and `weighted` is it from the end the remainder answer names.
-/

/-- `leadingWeighted` is `rounded` at the weighted level. -/
private theorem leadingWeighted_eq (target : Nat) (rooms : List Room) :
    leadingWeighted target rooms =
      rounded (weightedLevel target rooms).1 (weightedLevel target rooms).2 target rooms :=
  rfl

/-- `leadingWeighted` gives every room a share. -/
private theorem leadingWeighted_length (target : Nat) (rooms : List Room) :
    (leadingWeighted target rooms).length = rooms.length := by
  rw [leadingWeighted_eq, rounded_length]

/-- No share of `leadingWeighted` is above its room's ceiling. -/
private theorem leadingWeighted_bound (target : Nat) (rooms : List Room) (i : Nat) :
    (leadingWeighted target rooms).getD i 0 ≤ (rooms.getD i ⟨1, 0⟩).ceiling := by
  rw [leadingWeighted_eq]
  exact rounded_bound _ _ _ _ i

/-- Where the weighted level has no denominator, `leadingWeighted` gives every room its ceiling. -/
private theorem leadingWeighted_full (target : Nat) (rooms : List Room) (zero : (weightedLevel target rooms).2 = 0)
    (i : Nat) : (leadingWeighted target rooms).getD i 0 = (rooms.getD i ⟨1, 0⟩).ceiling := by
  rw [leadingWeighted_eq]
  rcases rounded_each (weightedLevel target rooms).1 (weightedLevel target rooms).2 target rooms i with base | more
  · rw [base, zero, (floorShare_zero _ _).1]
  · rw [zero, (floorShare_zero _ _).2] at more
    cases more.2

/-- `leadingWeighted` hands out `target`, where the ceilings hold that much. -/
private theorem leadingWeighted_sum (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (within : target ≤ (rooms.map (·.ceiling)).sum) : (leadingWeighted target rooms).sum = target := by
  by_cases none : (weightedLevel target rooms).2 = 0
  · have held := weightedLevel_zero target rooms positive none
    have whole : leadingWeighted target rooms = rooms.map (·.ceiling) :=
      ext_getD _ _ 0 (by rw [leadingWeighted_length, List.length_map]) fun k => by
        rw [leadingWeighted_full target rooms none k, getD_map (·.ceiling) rooms ⟨1, 0⟩ 0 rfl k]
    rw [whole]
    omega
  · rw [leadingWeighted_eq]
    exact rounded_sum _ _ _ _ (Nat.pos_of_ne_zero none) (weightedLevel_exact target rooms positive
      (Nat.pos_of_ne_zero none))

/-- There is a level at which the rooms hold `target` and every share of `leadingWeighted` lies within a unit of its room's share. -/
private theorem leadingWeighted_proportional (target : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (within : target ≤ (rooms.map (·.ceiling)).sum) :
    ∃ p q : Nat, 0 < q ∧ (rooms.map (scaled p q)).sum = target * q ∧
      ∀ i, (leadingWeighted target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩) + q ∧
        scaled p q (rooms.getD i ⟨1, 0⟩) < (leadingWeighted target rooms).getD i 0 * q + q := by
  by_cases none : (weightedLevel target rooms).2 = 0
  · have held := weightedLevel_zero target rooms positive none
    have whole : ∀ room, room ∈ rooms ∨ room = ⟨1, 0⟩ → scaled (rooms.map (·.ceiling)).sum 1 room = room.ceiling := by
      intro room known
      rcases known with member | default
      · have below := ceiling_le_sum rooms room member
        have : (rooms.map (·.ceiling)).sum ≤ (rooms.map (·.ceiling)).sum * room.weight :=
          Nat.le_mul_of_pos_right _ (positive room member)
        simp only [scaled, Nat.mul_one]
        omega
      · rw [default]
        simp [scaled]
    refine ⟨(rooms.map (·.ceiling)).sum, 1, Nat.one_pos, ?_, fun i => ?_⟩
    · rw [List.map_congr_left fun room member => whole room (Or.inl member)]
      show (rooms.map (·.ceiling)).sum = target * 1
      omega
    · rw [leadingWeighted_full target rooms none i, whole _ (getD_mem rooms ⟨1, 0⟩ i)]
      omega
  · refine ⟨_, _, Nat.pos_of_ne_zero none, weightedLevel_exact target rooms positive (Nat.pos_of_ne_zero none),
      fun i => ?_⟩
    rw [leadingWeighted_eq]
    exact rounded_within _ _ _ _ (Nat.pos_of_ne_zero none) i

/-- At any level at which the rooms hold `target`, a share of `leadingWeighted` below its room's share has no share after it above its own room's share. -/
private theorem leadingWeighted_order (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (p q : Nat) (exact : (rooms.map (scaled p q)).sum = target * q) (i j : Nat) (order : i < j)
    (inside : j < rooms.length)
    (short : (leadingWeighted target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩)) :
    (leadingWeighted target rooms).getD j 0 * q ≤ scaled p q (rooms.getD j ⟨1, 0⟩) := by
  have memberI := getD_mem_of_lt rooms ⟨1, 0⟩ i (by omega)
  have memberJ := getD_mem_of_lt rooms ⟨1, 0⟩ j inside
  by_cases none : (weightedLevel target rooms).2 = 0
  · have held := weightedLevel_zero target rooms positive none
    have whole := eq_of_sum_le rooms (scaled p q) (fun room => room.ceiling * q)
      (fun room _ => Nat.min_le_left _ _) (by rw [sum_map_mul, exact]; exact Nat.mul_le_mul_right _ held)
    rw [leadingWeighted_full target rooms none i, whole _ memberI] at short
    exact absurd short (Nat.lt_irrefl _)
  · have positive' : 0 < (weightedLevel target rooms).2 := Nat.pos_of_ne_zero none
    have same := exact_unique target rooms p q _ _ exact (weightedLevel_exact target rooms positive positive')
    have sameI := same _ memberI
    have sameJ := same _ memberJ
    rw [leadingWeighted_eq] at short ⊢
    generalize (weightedLevel target rooms).1 = p' at sameI sameJ short ⊢
    generalize (weightedLevel target rooms).2 = q' at sameI sameJ short positive' ⊢
    have shortModel : (rounded p' q' target rooms).getD i 0 * q' < scaled p' q' (rooms.getD i ⟨1, 0⟩) := by
      apply Nat.lt_of_mul_lt_mul_right (a := q)
      calc (rounded p' q' target rooms).getD i 0 * q' * q = (rounded p' q' target rooms).getD i 0 * q * q' := by
            rw [Nat.mul_assoc, Nat.mul_comm q' q, ← Nat.mul_assoc]
        _ < scaled p q (rooms.getD i ⟨1, 0⟩) * q' := Nat.mul_lt_mul_of_pos_right short positive'
        _ = scaled p' q' (rooms.getD i ⟨1, 0⟩) * q := sameI
    have model := rounded_order p' q' target rooms i j order shortModel
    apply Nat.le_of_mul_le_mul_right _ positive'
    calc (rounded p' q' target rooms).getD j 0 * q * q' = (rounded p' q' target rooms).getD j 0 * q' * q := by
          rw [Nat.mul_assoc, Nat.mul_comm q q', ← Nat.mul_assoc]
      _ ≤ scaled p' q' (rooms.getD j ⟨1, 0⟩) * q := Nat.mul_le_mul_right _ model
      _ = scaled p q (rooms.getD j ⟨1, 0⟩) * q' := sameJ.symm

/-- At any level at which the rooms hold `target`, every share of `leadingWeighted` lies within a unit of its room's share. -/
private theorem leadingWeighted_within (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (within : target ≤ (rooms.map (·.ceiling)).sum) (p q : Nat) (denominator : 0 < q)
    (exact : (rooms.map (scaled p q)).sum = target * q) (i : Nat) :
    (leadingWeighted target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩) + q ∧
      scaled p q (rooms.getD i ⟨1, 0⟩) < (leadingWeighted target rooms).getD i 0 * q + q := by
  by_cases inside : i < rooms.length
  · obtain ⟨p', q', positive', model, near⟩ := leadingWeighted_proportional target rooms positive within
    have same := exact_unique target rooms p q p' q' exact model _ (getD_mem_of_lt rooms ⟨1, 0⟩ i inside)
    have close := near i
    generalize (leadingWeighted target rooms).getD i 0 = share at close ⊢
    generalize scaled p q (rooms.getD i ⟨1, 0⟩) = mine at same ⊢
    generalize scaled p' q' (rooms.getD i ⟨1, 0⟩) = theirs at same close
    constructor
    · apply Nat.lt_of_mul_lt_mul_right (a := q')
      have := Nat.mul_lt_mul_of_pos_right close.1 denominator
      rw [Nat.add_mul] at this ⊢
      have swap : share * q * q' = share * q' * q := by rw [Nat.mul_assoc, Nat.mul_comm q q', ← Nat.mul_assoc]
      rw [Nat.mul_comm q q'] at *
      omega
    · apply Nat.lt_of_mul_lt_mul_right (a := q')
      have := Nat.mul_lt_mul_of_pos_right close.2 denominator
      rw [Nat.add_mul] at this ⊢
      have swap : share * q * q' = share * q' * q := by rw [Nat.mul_assoc, Nat.mul_comm q q', ← Nat.mul_assoc]
      rw [Nat.mul_comm q q'] at *
      omega
  · rw [getD_past _ 0 i (by rw [leadingWeighted_length]; omega), getD_past rooms ⟨1, 0⟩ i (by omega)]
    simp only [scaled, Nat.zero_mul, Nat.mul_one]
    omega

/-- `distributeWeighted` over rooms: `target` units over the rooms `rooms`, the units left over in the order `remainder` gives. -/
private def weighted (remainder : Remainder) (target : Nat) (rooms : List Room) : List Nat :=
  match remainder with
  | .leading => leadingWeighted target rooms
  | .trailing => (leadingWeighted target rooms.reverse).reverse

/-- The rooms reversed have positive weights where the rooms do. -/
private theorem positive_reverse (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight) :
    ∀ room ∈ rooms.reverse, 0 < room.weight :=
  fun room member => positive room (List.mem_reverse.mp member)

/-- `weighted` gives every room a share. -/
private theorem weighted_length (remainder : Remainder) (target : Nat) (rooms : List Room) :
    (weighted remainder target rooms).length = rooms.length := by
  cases remainder
  · exact leadingWeighted_length target rooms
  · simp only [weighted, List.length_reverse, leadingWeighted_length]

/-- `weighted` hands out `target`, where the ceilings hold that much. -/
private theorem weighted_sum (remainder : Remainder) (target : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (within : target ≤ (rooms.map (·.ceiling)).sum) :
    (weighted remainder target rooms).sum = target := by
  cases remainder
  · exact leadingWeighted_sum target rooms positive within
  · simp only [weighted, List.sum_reverse]
    exact leadingWeighted_sum target rooms.reverse (positive_reverse rooms positive)
      (by rw [sum_map_reverse]; exact within)

/-- No share of `weighted` is above its room's ceiling. -/
private theorem weighted_bound (remainder : Remainder) (target : Nat) (rooms : List Room) (i : Nat) :
    (weighted remainder target rooms).getD i 0 ≤ (rooms.getD i ⟨1, 0⟩).ceiling := by
  cases remainder
  · exact leadingWeighted_bound target rooms i
  · have each := reverse_pointwise (leadingWeighted target rooms.reverse) rooms.reverse 0 ⟨1, 0⟩
      (fun share room => share ≤ room.ceiling) (by rw [leadingWeighted_length])
      (leadingWeighted_bound target rooms.reverse) i
    rw [List.reverse_reverse] at each
    exact each

/-- At any level at which the rooms hold `target`, every share of `weighted` lies within a unit of its room's share. -/
private theorem weighted_within (remainder : Remainder) (target : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (within : target ≤ (rooms.map (·.ceiling)).sum)
    (p q : Nat) (denominator : 0 < q) (exact : (rooms.map (scaled p q)).sum = target * q) (i : Nat) :
    (weighted remainder target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩) + q ∧
      scaled p q (rooms.getD i ⟨1, 0⟩) < (weighted remainder target rooms).getD i 0 * q + q := by
  cases remainder
  · exact leadingWeighted_within target rooms positive within p q denominator exact i
  · have each := reverse_pointwise (leadingWeighted target rooms.reverse) rooms.reverse 0 ⟨1, 0⟩
      (fun share room => share * q < scaled p q room + q ∧ scaled p q room < share * q + q)
      (by rw [leadingWeighted_length])
      (leadingWeighted_within target rooms.reverse (positive_reverse rooms positive)
        (by rw [sum_map_reverse]; exact within) p q denominator (by rw [sum_map_reverse]; exact exact)) i
    rw [List.reverse_reverse] at each
    exact each

/-- There is a level at which the rooms hold `target`. -/
private theorem weighted_level (target : Nat) (rooms : List Room) (positive : ∀ room ∈ rooms, 0 < room.weight)
    (within : target ≤ (rooms.map (·.ceiling)).sum) :
    ∃ p q : Nat, 0 < q ∧ (rooms.map (scaled p q)).sum = target * q := by
  obtain ⟨p, q, denominator, exact, _⟩ := leadingWeighted_proportional target rooms positive within
  exact ⟨p, q, denominator, exact⟩

/-- At any level at which the rooms hold `target`, a share of `weighted` below its room's share has no share the remainder answer reaches after it above its own room's share. -/
private theorem weighted_order (remainder : Remainder) (target : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (p q : Nat) (exact : (rooms.map (scaled p q)).sum = target * q)
    (i j : Nat) (first : remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i)
    (short : (weighted remainder target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩)) :
    (weighted remainder target rooms).getD j 0 * q ≤ scaled p q (rooms.getD j ⟨1, 0⟩) := by
  by_cases insideJ : j < rooms.length
  · by_cases insideI : i < rooms.length
    · cases remainder
      · have order : i < j := by simpa using first
        exact leadingWeighted_order target rooms positive p q exact i j order insideJ short
      · have order : j < i := by simpa using first
        have each := reverse_pairwise (leadingWeighted target rooms.reverse) rooms.reverse 0 ⟨1, 0⟩
          (fun early room late other => early * q < scaled p q room → late * q ≤ scaled p q other)
          (by rw [leadingWeighted_length])
          (fun k l before inside => leadingWeighted_order target rooms.reverse (positive_reverse rooms positive)
            p q (by rw [sum_map_reverse]; exact exact) k l before
            (by rw [List.length_reverse]; rw [leadingWeighted_length, List.length_reverse] at inside; exact inside))
          i j order (by rw [leadingWeighted_length, List.length_reverse]; exact insideI)
        rw [List.reverse_reverse] at each
        exact each short
    · rw [getD_past _ 0 i (by rw [weighted_length]; omega), getD_past rooms ⟨1, 0⟩ i (by omega)] at short
      simp [scaled] at short
  · rw [getD_past _ 0 j (by rw [weighted_length]; omega)]
    simp

/-- A larger `target` takes no share of `weighted` down by more than a unit. -/
private theorem weighted_mono (remainder : Remainder) (target more : Nat) (rooms : List Room)
    (positive : ∀ room ∈ rooms, 0 < room.weight) (grows : target ≤ more)
    (within : more ≤ (rooms.map (·.ceiling)).sum) (i : Nat) :
    (weighted remainder target rooms).getD i 0 ≤ (weighted remainder more rooms).getD i 0 + 1 := by
  by_cases inside : i < rooms.length
  · obtain ⟨p, q, denominator, exact⟩ := weighted_level target rooms positive (by omega)
    obtain ⟨p', q', denominator', exact'⟩ := weighted_level more rooms positive within
    have low := (weighted_within remainder target rooms positive (by omega) p q denominator exact i).1
    have high := (weighted_within remainder more rooms positive within p' q' denominator' exact' i).2
    have cross := exact_mono target more rooms p q p' q' grows exact exact' _
      (getD_mem_of_lt rooms ⟨1, 0⟩ i inside)
    generalize (weighted remainder target rooms).getD i 0 = share at low ⊢
    generalize (weighted remainder more rooms).getD i 0 = share' at high ⊢
    generalize scaled p q (rooms.getD i ⟨1, 0⟩) = mine at low cross
    generalize scaled p' q' (rooms.getD i ⟨1, 0⟩) = theirs at high cross
    have one := Nat.mul_lt_mul_of_pos_right low denominator'
    have two := Nat.mul_lt_mul_of_pos_right high denominator
    rw [Nat.add_mul] at one two
    have left : share * q * q' = share * (q * q') := Nat.mul_assoc _ _ _
    have right : share' * q' * q = share' * (q * q') := by rw [Nat.mul_assoc, Nat.mul_comm q' q]
    rw [left] at one
    rw [right, Nat.mul_comm q' q] at two
    have bound : share * (q * q') < (share' + 2) * (q * q') := by
      rw [Nat.add_mul]
      omega
    have := Nat.lt_of_mul_lt_mul_right bound
    omega
  · rw [getD_past _ 0 i (by rw [weighted_length]; omega)]
    exact Nat.zero_le _

/-!
## The weighted distribution over integers

A site is a room once its weight is at least one and its ceiling at least zero, and the frozen statements are the lemmas about rooms taken as integers.
`distributeWeighted_unique` goes by the argument `cappedRoundRobin_unique` does.
`distributeWeighted_equal` goes through `cappedRoundRobin_unique`: at one weight, the weighted distribution has every property that singles the round robin out.
-/

/-- One site as the weighted distribution reads it: its weight at least one and its ceiling at least zero, as naturals. -/
private def toRoom (site : Site) : Room :=
  { weight := (max site.weight 1).toNat, ceiling := site.ceiling.toNat }

/-- `distributeWeighted` is `weighted` over the sites as rooms, taken as integers. -/
private theorem distributeWeighted_eq (remainder : Remainder) (amount : Int) (sites : List Site) :
    distributeWeighted remainder amount sites =
      (weighted remainder (min amount.toNat ((sites.map toRoom).map (·.ceiling)).sum) (sites.map toRoom)).map
        Int.ofNat := by
  cases remainder <;> rfl

/-- Every site's room has a positive weight. -/
private theorem toRoom_positive (sites : List Site) : ∀ room ∈ sites.map toRoom, 0 < room.weight := by
  intro room member
  obtain ⟨site, _, same⟩ := List.mem_map.mp member
  rw [← same]
  simp only [toRoom]
  omega

/-- The rooms read at `i` are the room of the site read at `i`. -/
private theorem room_getD (sites : List Site) (i : Nat) :
    (sites.map toRoom).getD i ⟨1, 0⟩ = toRoom (sites.getD i ⟨1, 0⟩) :=
  getD_map toRoom sites ⟨1, 0⟩ ⟨1, 0⟩ rfl i

/-- A share of `distributeWeighted` is the share of `weighted`, taken as an integer. -/
private theorem distributeWeighted_getD (remainder : Remainder) (amount : Int) (sites : List Site) (i : Nat) :
    (distributeWeighted remainder amount sites).getD i 0 =
      (((weighted remainder (min amount.toNat ((sites.map toRoom).map (·.ceiling)).sum)
        (sites.map toRoom)).getD i 0 : Nat) : Int) := by
  rw [distributeWeighted_eq, getD_map Int.ofNat _ 0 0 rfl]
  rfl

/-- A site's ceiling, where it is positive, is its room's. -/
private theorem ceiling_int (site : Site) : max site.ceiling 0 = ((toRoom site).ceiling : Int) := by
  simp only [toRoom]
  omega

/-- A site's share at the level `p / q`, times `q`, is its room's. -/
private theorem scaled_int (p q : Nat) (site : Site) :
    min (max site.ceiling 0 * (q : Int)) ((p : Int) * max site.weight 1) = ((scaled p q (toRoom site) : Nat) : Int) := by
  have weight : max site.weight 1 = ((toRoom site).weight : Int) := by
    simp only [toRoom]
    omega
  rw [ceiling_int, weight, ← Int.natCast_mul, ← Int.natCast_mul]
  simp only [scaled]
  omega

/-- The sites' shares at the level `p / q`, times `q`, sum to the rooms'. -/
private theorem scaled_int_sum (p q : Nat) (sites : List Site) :
    (sites.map fun site => min (max site.ceiling 0 * (q : Int)) ((p : Int) * max site.weight 1)).sum =
      (((sites.map toRoom).map (scaled p q)).sum : Int) := by
  induction sites with
  | nil => rfl
  | cons site rest grown =>
    rw [List.map_cons, List.sum_cons, grown, scaled_int, List.map_cons, List.map_cons, List.sum_cons,
      Int.natCast_add]

/-- What the sites hold between them is the amount, up to what their ceilings hold, as the rooms read it. -/
private theorem target_int (amount : Int) (sites : List Site) :
    min (max amount 0) (sites.map fun site => max site.ceiling 0).sum =
      ((min amount.toNat ((sites.map toRoom).map (·.ceiling)).sum : Nat) : Int) := by
  have held : (sites.map fun site => max site.ceiling 0).sum =
      ((((sites.map toRoom).map (·.ceiling)).sum : Nat) : Int) := by
    induction sites with
    | nil => rfl
    | cons site rest grown =>
      rw [List.map_cons, List.sum_cons, grown, ceiling_int, List.map_cons, List.map_cons, List.sum_cons,
        Int.natCast_add]
  rw [held]
  omega

/-- At any level at which the sites hold what `distributeWeighted` hands out, every share lies within a unit of its site's share. -/
private theorem distributeWeighted_within (remainder : Remainder) (amount : Int) (sites : List Site) (p q : Int)
    (nonnegative : 0 ≤ p) (positive : 0 < q)
    (conserving : (sites.map fun site => min (max site.ceiling 0 * q) (p * max site.weight 1)).sum =
      min (max amount 0) (sites.map fun site => max site.ceiling 0).sum * q) (i : Nat) :
    ((distributeWeighted remainder amount sites).getD i 0 - 1) * q <
        min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) ∧
      min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) <
        ((distributeWeighted remainder amount sites).getD i 0 + 1) * q := by
  obtain ⟨on, same⟩ : ∃ on : Nat, p = on := ⟨p.toNat, by omega⟩
  obtain ⟨qn, again⟩ : ∃ qn : Nat, q = qn := ⟨q.toNat, by omega⟩
  subst same again
  rw [scaled_int_sum, target_int, ← Int.natCast_mul] at conserving
  have exact := Int.ofNat.inj conserving
  have near := weighted_within remainder _ _ (toRoom_positive sites) (Nat.min_le_right _ _) on qn
    (by omega) exact i
  rw [distributeWeighted_getD, scaled_int, ← room_getD, Int.sub_mul, Int.add_mul, Int.one_mul, ← Int.natCast_mul]
  omega

/-- `distributeWeighted` gives each site one share. -/
theorem distributeWeighted_length (remainder : Remainder) (amount : Int) (sites : List Site) :
    (distributeWeighted remainder amount sites).length = sites.length := by
  rw [distributeWeighted_eq, List.length_map, weighted_length, List.length_map]

/-- `distributeWeighted` hands out the amount, where it is not negative, up to what the ceilings that are positive hold. -/
theorem distributeWeighted_sum (remainder : Remainder) (amount : Int) (sites : List Site) :
    (distributeWeighted remainder amount sites).sum =
      min (max amount 0) (sites.map fun site => max site.ceiling 0).sum := by
  rw [distributeWeighted_eq, sum_ofNat, weighted_sum _ _ _ (toRoom_positive sites) (Nat.min_le_right _ _), target_int]

/-- Every share of `distributeWeighted` lies between zero and its site's ceiling, or zero where the ceiling is not positive. -/
theorem distributeWeighted_bounds (remainder : Remainder) (amount : Int) (sites : List Site) (i : Nat) :
    0 ≤ (distributeWeighted remainder amount sites).getD i 0 ∧
      (distributeWeighted remainder amount sites).getD i 0 ≤ max (sites.getD i ⟨1, 0⟩).ceiling 0 := by
  rw [distributeWeighted_getD, ceiling_int, ← room_getD]
  exact ⟨Int.natCast_nonneg _, Int.ofNat_le.mpr (weighted_bound _ _ _ i)⟩

/-- There is a level at which the sites' exact shares hold what `distributeWeighted` hands out, and every share lies within a unit of its site's exact share there. -/
theorem distributeWeighted_proportional (remainder : Remainder) (amount : Int) (sites : List Site) :
    ∃ p q : Int, 0 ≤ p ∧ 0 < q ∧
      (sites.map fun site => min (max site.ceiling 0 * q) (p * max site.weight 1)).sum =
        min (max amount 0) (sites.map fun site => max site.ceiling 0).sum * q ∧
      ∀ i : Nat,
        ((distributeWeighted remainder amount sites).getD i 0 - 1) * q <
            min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) ∧
          min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) <
            ((distributeWeighted remainder amount sites).getD i 0 + 1) * q := by
  obtain ⟨p, q, denominator, exact⟩ := weighted_level _ (sites.map toRoom) (toRoom_positive sites)
    (Nat.min_le_right _ _)
  have conserving : (sites.map fun site => min (max site.ceiling 0 * (q : Int)) ((p : Int) * max site.weight 1)).sum =
      min (max amount 0) (sites.map fun site => max site.ceiling 0).sum * (q : Int) := by
    rw [scaled_int_sum, target_int, exact, Int.natCast_mul]
  exact ⟨p, q, Int.natCast_nonneg _, by omega, conserving,
    distributeWeighted_within remainder amount sites p q (Int.natCast_nonneg _) (by omega) conserving⟩

/-- At any level at which the sites' exact shares hold what `distributeWeighted` hands out, a share below its site's exact share has no share the remainder answer reaches after it above its own site's exact share. -/
theorem distributeWeighted_order (remainder : Remainder) (amount : Int) (sites : List Site)
    (p q : Int) (nonnegative : 0 ≤ p) (positive : 0 < q)
    (conserving : (sites.map fun site => min (max site.ceiling 0 * q) (p * max site.weight 1)).sum =
      min (max amount 0) (sites.map fun site => max site.ceiling 0).sum * q)
    (i j : Nat) (first : remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i)
    (short : (distributeWeighted remainder amount sites).getD i 0 * q <
      min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1)) :
    (distributeWeighted remainder amount sites).getD j 0 * q ≤
      min (max (sites.getD j ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD j ⟨1, 0⟩).weight 1) := by
  obtain ⟨on, same⟩ : ∃ on : Nat, p = on := ⟨p.toNat, by omega⟩
  obtain ⟨qn, again⟩ : ∃ qn : Nat, q = qn := ⟨q.toNat, by omega⟩
  subst same again
  rw [scaled_int_sum, target_int, ← Int.natCast_mul] at conserving
  rw [distributeWeighted_getD, scaled_int, ← room_getD, ← Int.natCast_mul] at short ⊢
  exact Int.ofNat_le.mpr (weighted_order remainder _ _ (toRoom_positive sites) on qn (Int.ofNat.inj conserving)
    i j first (Int.ofNat_lt.mp short))

/-- Only `distributeWeighted` gives each site a share, hands out what it does, keeps every share within a unit of its site's exact share at a level at which the exact shares hold that, and leaves a share below its exact share only where no share the remainder answer reaches after it is above its own. -/
theorem distributeWeighted_unique (remainder : Remainder) (amount : Int) (sites : List Site) (shares : List Int)
    (sized : shares.length = sites.length)
    (conserved : shares.sum = min (max amount 0) (sites.map fun site => max site.ceiling 0).sum)
    (p q : Int) (nonnegative : 0 ≤ p) (positive : 0 < q)
    (conserving : (sites.map fun site => min (max site.ceiling 0 * q) (p * max site.weight 1)).sum =
      min (max amount 0) (sites.map fun site => max site.ceiling 0).sum * q)
    (proportional : ∀ i < shares.length,
      (shares.getD i 0 - 1) * q <
          min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) ∧
        min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) <
          (shares.getD i 0 + 1) * q)
    (ordered : ∀ i < shares.length, ∀ j < shares.length,
      (remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i) →
        shares.getD i 0 * q < min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD i ⟨1, 0⟩).weight 1) →
          shares.getD j 0 * q ≤ min (max (sites.getD j ⟨1, 0⟩).ceiling 0 * q) (p * max (sites.getD j ⟨1, 0⟩).weight 1)) :
    shares = distributeWeighted remainder amount sites := by
  have length : shares.length = (distributeWeighted remainder amount sites).length := by
    rw [distributeWeighted_length, sized]
  have summed : shares.sum = (distributeWeighted remainder amount sites).sum := by
    rw [distributeWeighted_sum, conserved]
  have near := distributeWeighted_within remainder amount sites p q nonnegative positive conserving
  refine eq_of_getD_le shares _ length summed fun i inside => Int.not_lt.mp fun above => ?_
  obtain ⟨j, bound, below⟩ := exists_above shares _ length summed i above
  have atI := between _ _ _ q positive above (proportional i inside) (near i)
  have atJ := between _ _ _ q positive below (near j) (proportional j bound)
  rcases Nat.lt_or_ge i j with before | after
  · cases remainder
    · have := ordered i inside j bound (Or.inl ⟨rfl, before⟩) atI.1
      omega
    · have := distributeWeighted_order .trailing amount sites p q nonnegative positive conserving j i
        (Or.inr ⟨rfl, before⟩) atJ.1
      omega
  · have different : j ≠ i := by
      intro same
      rw [same] at below
      omega
    cases remainder
    · have := distributeWeighted_order .leading amount sites p q nonnegative positive conserving j i
        (Or.inl ⟨rfl, by omega⟩) atJ.1
      omega
    · have := ordered i inside j bound (Or.inr ⟨rfl, by omega⟩) atI.1
      omega

/-- A larger amount takes no share of `distributeWeighted` down by more than a unit. -/
theorem distributeWeighted_monotone_within_one (remainder : Remainder) (amount more : Int) (sites : List Site)
    (i : Nat) (grows : amount ≤ more) :
    (distributeWeighted remainder amount sites).getD i 0 ≤
      (distributeWeighted remainder more sites).getD i 0 + 1 := by
  rw [distributeWeighted_getD, distributeWeighted_getD]
  have := weighted_mono remainder _ _ (sites.map toRoom) (toRoom_positive sites)
    (show min amount.toNat ((sites.map toRoom).map (·.ceiling)).sum ≤
      min more.toNat ((sites.map toRoom).map (·.ceiling)).sum by omega) (Nat.min_le_right _ _) i
  omega

/-- Where every site has the one weight, `distributeWeighted` is `cappedRoundRobin`. -/
theorem distributeWeighted_equal (remainder : Remainder) (amount weight : Int) (ceilings : List Int) :
    distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩) =
      cappedRoundRobin remainder amount ceilings := by
  have ceilingAt : ∀ i < ceilings.length,
      ((ceilings.map fun ceiling => (⟨weight, ceiling⟩ : Site)).getD i ⟨1, 0⟩).ceiling = ceilings.getD i 0 :=
    fun i inside => by rw [getD_map_inside _ ceilings 0 _ i inside]
  have weightAt : ∀ i < ceilings.length,
      ((ceilings.map fun ceiling => (⟨weight, ceiling⟩ : Site)).getD i ⟨1, 0⟩).weight = weight :=
    fun i inside => by rw [getD_map_inside _ ceilings 0 _ i inside]
  have length : (distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).length =
      ceilings.length := by
    rw [distributeWeighted_length, List.length_map]
  obtain ⟨p, q, nonnegative, positive, conserving, near⟩ :=
    distributeWeighted_proportional remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)
  have cancel : ∀ a b : Int, a * q < b * q → a < b := fun a b less =>
    Int.lt_of_mul_lt_mul_right less (Int.le_of_lt positive)
  have unfilled : ∀ i < ceilings.length,
      (distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD i 0 <
        max (ceilings.getD i 0) 0 → p * max weight 1 < max (ceilings.getD i 0) 0 * q := by
    intro i inside room
    have atI := near i
    rw [ceilingAt i inside, weightAt i inside] at atI
    refine Int.not_le.mp fun full => ?_
    have := cancel _ _ (show max (ceilings.getD i 0) 0 * q <
      ((distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD i 0 + 1) * q by
        omega)
    omega
  apply cappedRoundRobin_unique
  · rw [length]
  · rw [distributeWeighted_sum, List.map_map]
    rfl
  · intro i inside
    have bounds := distributeWeighted_bounds remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩) i
    rw [ceilingAt i (by omega)] at bounds
    exact bounds
  · intro i insideI j insideJ room
    have spare := unfilled i (by omega) room
    have atI := near i
    have atJ := near j
    rw [ceilingAt i (by omega), weightAt i (by omega)] at atI
    rw [ceilingAt j (by omega), weightAt j (by omega)] at atJ
    have := cancel _ _ (show ((distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD
      j 0 - 1) * q < ((distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD
        i 0 + 1) * q by omega)
    omega
  · intro i insideI j insideJ first less
    have bounds := distributeWeighted_bounds remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩) i
    rw [ceilingAt i (by omega)] at bounds
    refine Classical.byContradiction fun different => ?_
    have spare := unfilled i (by omega) (by omega)
    have atI := near i
    have atJ := near j
    rw [ceilingAt i (by omega), weightAt i (by omega)] at atI
    rw [ceilingAt j (by omega), weightAt j (by omega)] at atJ
    have order := distributeWeighted_order remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩) p q
      nonnegative positive conserving i j first
    rw [ceilingAt i (by omega), weightAt i (by omega), ceilingAt j (by omega), weightAt j (by omega)] at order
    by_cases short : (distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD i 0 * q <
        p * max weight 1
    · have := order (by omega)
      have := cancel _ _ (show (distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD
        j 0 * q < ((distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD
          i 0 + 1) * q by omega)
      omega
    · have := cancel _ _ (show ((distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD
        j 0 - 1) * q < (distributeWeighted remainder amount (ceilings.map fun ceiling => ⟨weight, ceiling⟩)).getD
          i 0 * q by omega)
      omega

/-!
## The ruby's proportional shares

`fractionsUp` is `roundUp` at the level `total / sum`, or `total / 1` where the weights sum to zero, over rooms in which a positive weight may hold the whole total and any other weight holds nothing.
The rooms hold at that level what the weighted distribution hands out, so `proportionalShares` has every property `distributeWeighted_unique` names, and is `distributeWeighted` over those rooms.
-/

/-- The room a weight of `proportionalShares` is to the weighted distribution: a positive weight may hold the whole total, and any other nothing. -/
private theorem portion_room (total weight : Int) :
    toRoom ⟨weight, if 0 < weight then max total 0 else 0⟩ =
      if 0 < weight then ⟨weight.toNat, total.toNat⟩ else ⟨1, 0⟩ := by
  by_cases positive : 0 < weight
  · simp only [toRoom, positive, ite_true, Room.mk.injEq]
    omega
  · simp only [toRoom, positive, ite_false, Room.mk.injEq]
    omega

/-- At the level `total / sum`, or `total / 1` where `sum` is zero, a weight's room holds the weight's share `total * weight / sum` rounded down, and does not divide exactly where that share does not. -/
private theorem portion_floor (total weight : Int) (sum : Nat) (fits : weight.toNat ≤ sum) :
    floorShare total.toNat (max sum 1) (toRoom ⟨weight, if 0 < weight then max total 0 else 0⟩) =
        total.toNat * weight.toNat / sum ∧
      (!divides total.toNat (max sum 1) (toRoom ⟨weight, if 0 < weight then max total 0 else 0⟩)) =
        decide (total.toNat * weight.toNat % sum ≠ 0) := by
  rw [portion_room]
  by_cases positive : 0 < weight
  · simp only [positive, ite_true]
    have whole : max sum 1 = sum := by omega
    rw [whole]
    have sumPositive : 0 < sum := by omega
    unfold floorShare divides
    by_cases fitsAll : total.toNat * sum ≤ total.toNat * weight.toNat
    · have yes : full total.toNat sum ⟨weight.toNat, total.toNat⟩ = true := (full_iff _ _ _).mpr fitsAll
      simp only [yes, ite_true, Bool.true_or, Bool.not_true]
      by_cases zero : total.toNat = 0
      · simp [zero]
      · have : sum ≤ weight.toNat := Nat.le_of_mul_le_mul_left fitsAll (Nat.pos_of_ne_zero zero)
        have same : weight.toNat = sum := by omega
        rw [same, Nat.mul_div_cancel _ sumPositive, Nat.mul_mod_left]
        simp
    · have no : full total.toNat sum ⟨weight.toNat, total.toNat⟩ = false := by
        cases known : full total.toNat sum ⟨weight.toNat, total.toNat⟩
        · rfl
        · exact absurd ((full_iff _ _ _).mp known) fitsAll
      simp only [no, Bool.false_eq_true, ite_false, Bool.false_or, true_and]
      cases known : total.toNat * weight.toNat % sum == 0 <;> simp_all
  · simp only [positive, ite_false]
    have zero : weight.toNat = 0 := by omega
    have yes : full total.toNat (max sum 1) ⟨1, 0⟩ = true := (full_iff _ _ _).mpr (by simp)
    simp [floorShare, divides, yes, zero]

/-- `fractionsUp` is `roundUp` over the weights' rooms at the level `total / sum`, or `total / 1` where `sum` is zero. -/
private theorem fractionsUp_eq (total : Int) (sum extra : Nat) (weights : List Int)
    (fits : ∀ weight ∈ weights, weight.toNat ≤ sum) :
    fractionsUp total.toNat sum extra (weights.map Int.toNat) =
      roundUp total.toNat (max sum 1) extra
        ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom) := by
  induction weights generalizing extra with
  | nil => rfl
  | cons weight rest grown =>
    have parts := portion_floor total weight sum (fits weight (List.mem_cons_self ..))
    have later := fun more => grown more fun other member => fits other (List.mem_cons_of_mem _ member)
    simp only [List.map_cons]
    unfold fractionsUp roundUp
    rw [parts.1]
    have same : divides total.toNat (max sum 1) (toRoom ⟨weight, if 0 < weight then max total 0 else 0⟩) = false ↔
        total.toNat * weight.toNat % sum ≠ 0 := by
      have := parts.2
      cases known : divides total.toNat (max sum 1) (toRoom ⟨weight, if 0 < weight then max total 0 else 0⟩) <;>
        simp_all
    by_cases take : 0 < extra ∧ total.toNat * weight.toNat % sum ≠ 0
    · rw [ite_eq_left take, ite_eq_left ⟨take.1, same.mpr take.2⟩, later]
    · rw [ite_eq_right take, ite_eq_right fun both => take ⟨both.1, same.mp both.2⟩, later]

/-- `rounded` from the end `remainder` names: over the rooms as they stand from the inline start, and over them reversed, the shares reversed back, from the inline end. -/
private def roundedIn (remainder : Remainder) (p q target : Nat) (rooms : List Room) : List Nat :=
  match remainder with
  | .leading => rounded p q target rooms
  | .trailing => (rounded p q target rooms.reverse).reverse

/-- `roundedIn` gives every room a share. -/
private theorem roundedIn_length (remainder : Remainder) (p q target : Nat) (rooms : List Room) :
    (roundedIn remainder p q target rooms).length = rooms.length := by
  cases remainder
  · exact rounded_length p q target rooms
  · simp only [roundedIn, List.length_reverse, rounded_length]

/-- At a level at which the rooms hold `target`, `roundedIn` hands out `target`. -/
private theorem roundedIn_sum (remainder : Remainder) (p q target : Nat) (rooms : List Room) (positive : 0 < q)
    (exact : (rooms.map (scaled p q)).sum = target * q) : (roundedIn remainder p q target rooms).sum = target := by
  cases remainder
  · exact rounded_sum p q target rooms positive exact
  · simp only [roundedIn, List.sum_reverse]
    exact rounded_sum p q target rooms.reverse positive (by rw [sum_map_reverse]; exact exact)

/-- Every share of `roundedIn` lies within a unit of its room's share. -/
private theorem roundedIn_within (remainder : Remainder) (p q target : Nat) (rooms : List Room) (positive : 0 < q)
    (i : Nat) :
    (roundedIn remainder p q target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩) + q ∧
      scaled p q (rooms.getD i ⟨1, 0⟩) < (roundedIn remainder p q target rooms).getD i 0 * q + q := by
  cases remainder
  · exact rounded_within p q target rooms positive i
  · have each := reverse_pointwise (rounded p q target rooms.reverse) rooms.reverse 0 ⟨1, 0⟩
      (fun share room => share * q < scaled p q room + q ∧ scaled p q room < share * q + q)
      (by rw [rounded_length]) (rounded_within p q target rooms.reverse positive) i
    rw [List.reverse_reverse] at each
    exact each

/-- A share of `roundedIn` below its room's share has no share the remainder answer reaches after it above its own room's share. -/
private theorem roundedIn_order (remainder : Remainder) (p q target : Nat) (rooms : List Room) (i j : Nat)
    (first : remainder = .leading ∧ i < j ∨ remainder = .trailing ∧ j < i)
    (short : (roundedIn remainder p q target rooms).getD i 0 * q < scaled p q (rooms.getD i ⟨1, 0⟩)) :
    (roundedIn remainder p q target rooms).getD j 0 * q ≤ scaled p q (rooms.getD j ⟨1, 0⟩) := by
  cases remainder
  · have order : i < j := by simpa using first
    exact rounded_order p q target rooms i j order short
  · have order : j < i := by simpa using first
    by_cases inside : i < rooms.length
    · have each := reverse_pairwise (rounded p q target rooms.reverse) rooms.reverse 0 ⟨1, 0⟩
        (fun early room late other => early * q < scaled p q room → late * q ≤ scaled p q other)
        (by rw [rounded_length]) (fun k l before _ => rounded_order p q target rooms.reverse k l before) i j order
        (by rw [rounded_length, List.length_reverse]; exact inside)
      rw [List.reverse_reverse] at each
      exact each short
    · rw [getD_past _ 0 i (by rw [roundedIn_length]; omega), getD_past rooms ⟨1, 0⟩ i (by omega)] at short
      simp [scaled] at short

/-- At the level `total / sum`, or `total / 1` where `sum` is zero, a weight's room holds `total * weight / sum`: its share times the denominator is `total` times the weight. -/
private theorem portion_scaled (total weight : Int) (sum : Nat) (fits : weight.toNat ≤ sum) :
    scaled total.toNat (max sum 1) (toRoom ⟨weight, if 0 < weight then max total 0 else 0⟩) =
      total.toNat * weight.toNat := by
  rw [portion_room]
  by_cases positive : 0 < weight
  · simp only [positive, ite_true, scaled]
    rw [show max sum 1 = sum by omega]
    have := Nat.mul_le_mul_left total.toNat fits
    rw [Nat.mul_comm total.toNat sum] at *
    omega
  · simp only [positive, ite_false, scaled]
    rw [show weight.toNat = 0 by omega]
    simp

/-- The rooms of weights none of which is positive hold nothing, and the rooms of weights one of which is hold at least the total. -/
private theorem portion_ceilings (total : Int) (weights : List Int) :
    ((weights.map Int.toNat).sum = 0 →
        (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom).map
          (·.ceiling)).sum = 0) ∧
      (0 < (weights.map Int.toNat).sum →
        total.toNat ≤ (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
          toRoom).map (·.ceiling)).sum) := by
  induction weights with
  | nil => simp
  | cons weight rest grown =>
    simp only [List.map_cons, List.sum_cons]
    rw [portion_room]
    by_cases positive : 0 < weight
    · simp only [positive, ite_true]
      constructor
      · intro none
        omega
      · intro _
        omega
    · simp only [positive, ite_false]
      have zero : weight.toNat = 0 := by omega
      rw [zero]
      constructor
      · intro none
        have := grown.1 (by omega)
        omega
      · intro some
        have := grown.2 (by omega)
        omega

/-- The rooms of the weights hold at the level `total / sum`, or `total / 1` where the weights sum to zero, what the weighted distribution hands out: the total where a weight is positive, and nothing where none is. -/
private theorem portion_exact (total : Int) (weights : List Int) :
    (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom).map
        (scaled total.toNat (max (weights.map Int.toNat).sum 1))).sum =
      min total.toNat (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
        toRoom).map (·.ceiling)).sum * max (weights.map Int.toNat).sum 1 := by
  have fits : ∀ weight ∈ weights, weight.toNat ≤ (weights.map Int.toNat).sum :=
    fun weight member => le_sum_of_mem weights Int.toNat weight member
  have ceilings := portion_ceilings total weights
  have held : ∀ ws : List Int, (∀ weight ∈ ws, weight.toNat ≤ (weights.map Int.toNat).sum) →
      (((ws.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom).map
        (scaled total.toNat (max (weights.map Int.toNat).sum 1))).sum = total.toNat * (ws.map Int.toNat).sum := by
    intro ws
    induction ws with
    | nil => intro _; simp
    | cons weight rest grown =>
      intro bounded
      simp only [List.map_cons, List.sum_cons]
      rw [portion_scaled total weight _ (bounded weight (List.mem_cons_self ..)),
        grown fun other member => bounded other (List.mem_cons_of_mem _ member), Nat.mul_add]
  rw [held weights fits]
  generalize (weights.map Int.toNat).sum = sum at ceilings ⊢
  generalize (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
    toRoom).map (·.ceiling)).sum = held at ceilings ⊢
  by_cases none : sum = 0
  · rw [none, ceilings.1 none]
    simp
  · rw [Nat.min_eq_left (ceilings.2 (by omega)), show max sum 1 = sum by omega]

/-- `leadingProportional` over the weights as naturals is `rounded` at the level `total / sum`, or `total / 1` where the weights sum to zero, over the weights' rooms, handing out what the weighted distribution does. -/
private theorem leadingProportional_eq (total : Int) (weights : List Int) :
    leadingProportional total.toNat (weights.map Int.toNat) =
      rounded total.toNat (max (weights.map Int.toNat).sum 1)
        (min total.toNat (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
          toRoom).map (·.ceiling)).sum)
        ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom) := by
  have fits : ∀ weight ∈ weights, weight.toNat ≤ (weights.map Int.toNat).sum :=
    fun weight member => le_sum_of_mem weights Int.toNat weight member
  have floors : ((weights.map Int.toNat).map fun weight => total.toNat * weight / (weights.map Int.toNat).sum) =
      ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom).map
        (floorShare total.toNat (max (weights.map Int.toNat).sum 1)) := by
    simp only [List.map_map]
    exact List.map_congr_left fun weight member => (portion_floor total weight _ (fits weight member)).1.symm
  unfold leadingProportional rounded
  simp only []
  rw [floors, fractionsUp_eq total _ _ weights fits]
  have ceilings := portion_ceilings total weights
  by_cases none : (weights.map Int.toNat).sum = 0
  · have closed : ∀ site ∈ ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
        toRoom).map (fun room => (floorShare total.toNat (max (weights.map Int.toNat).sum 1) room,
          !divides total.toNat (max (weights.map Int.toNat).sum 1) room)), site.2 = false := by
      intro site member
      simp only [List.map_map, List.mem_map] at member
      obtain ⟨weight, inside, same⟩ := member
      rw [← same]
      have := (portion_floor total weight _ (fits weight inside)).2
      have zero : weight.toNat = 0 := by
        have := fits weight inside
        omega
      simp only [Function.comp_apply] at this ⊢
      rw [this, none, zero]
      simp
    rw [roundUp_eq, roundUp_eq]
    exact (bump_none _ _ closed).trans (bump_none _ _ closed).symm
  · rw [Nat.min_eq_left (ceilings.2 (by omega))]

/-- `proportionalShares` is `roundedIn` over the weights' rooms, taken as integers. -/
private theorem proportionalShares_eq (remainder : Remainder) (total : Int) (weights : List Int) :
    proportionalShares remainder total weights =
      (roundedIn remainder total.toNat (max (weights.map Int.toNat).sum 1)
        (min total.toNat (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
          toRoom).map (·.ceiling)).sum)
        ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom)).map
          Int.ofNat := by
  cases remainder
  · show (leadingProportional total.toNat (weights.map Int.toNat)).map Int.ofNat = _
    rw [leadingProportional_eq]
    rfl
  · show ((leadingProportional total.toNat (weights.map Int.toNat).reverse).reverse).map Int.ofNat = _
    have reversed := leadingProportional_eq total weights.reverse
    simp only [List.map_reverse, List.sum_reverse] at reversed
    rw [reversed]
    rfl

/-- `proportionalShares` is the weighted distribution in which a positive weight may hold the whole total and any other weight nothing. -/
theorem proportionalShares_weighted (remainder : Remainder) (total : Int) (weights : List Int) :
    proportionalShares remainder total weights =
      distributeWeighted remainder total (weights.map fun weight => ⟨weight, if 0 < weight then max total 0 else 0⟩) := by
  have shares := proportionalShares_eq remainder total weights
  have exact := portion_exact total weights
  have positive : 0 < max (weights.map Int.toNat).sum 1 := by omega
  have getD : ∀ i, (proportionalShares remainder total weights).getD i 0 =
      (((roundedIn remainder total.toNat (max (weights.map Int.toNat).sum 1)
        (min total.toNat (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
          toRoom).map (·.ceiling)).sum)
        ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom)).getD i 0 :
          Nat) : Int) := fun i => by
    rw [shares, getD_map Int.ofNat _ 0 0 rfl]
    rfl
  refine distributeWeighted_unique remainder total _ _ ?_ ?_ (total.toNat : Int)
    (max (weights.map Int.toNat).sum 1 : Nat) (Int.natCast_nonneg _) (by omega) ?_ ?_ ?_
  · rw [shares, List.length_map, roundedIn_length, List.length_map]
  · rw [shares, sum_ofNat, roundedIn_sum _ _ _ _ _ positive exact, target_int]
  · rw [scaled_int_sum, target_int, exact, Int.natCast_mul]
  · intro i _
    have near := roundedIn_within remainder total.toNat (max (weights.map Int.toNat).sum 1)
      (min total.toNat (((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map
        toRoom).map (·.ceiling)).sum)
      ((weights.map fun weight => (⟨weight, if 0 < weight then max total 0 else 0⟩ : Site)).map toRoom) positive i
    rw [getD, scaled_int, ← room_getD, Int.sub_mul, Int.add_mul, Int.one_mul, ← Int.natCast_mul]
    omega
  · intro i _ j _ first short
    rw [getD, scaled_int, ← room_getD, ← Int.natCast_mul] at short
    rw [getD, scaled_int, ← room_getD, ← Int.natCast_mul]
    exact Int.ofNat_le.mpr (roundedIn_order remainder _ _ _ _ i j first (Int.ofNat_lt.mp short))

/-!
## Witnesses and examples

Each private theorem below applies an exported theorem to an input its hypotheses hold of together, so none of them is vacuous.
The examples after them show what the witnesses do not: the trailing end, the decision record's table, and the values the models take.
-/

/-- `cappedRoundRobin_length` applied to five units over the ceilings `2, 3, 3`, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_length_witness :
    (cappedRoundRobin .leading 5 [2, 3, 3]).length = [2, 3, 3].length :=
  cappedRoundRobin_length .leading 5 [2, 3, 3]

/-- `cappedRoundRobin_sum` applied to five units over the ceilings `2, 3, 3`, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_sum_witness :
    (cappedRoundRobin .leading 5 [2, 3, 3]).sum = min (max 5 0) ([2, 3, 3].map fun ceiling => max ceiling 0).sum :=
  cappedRoundRobin_sum .leading 5 [2, 3, 3]

/-- `cappedRoundRobin_bounds` applied to the third site of five units over the ceilings `2, 3, 3`, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_bounds_witness :
    0 ≤ (cappedRoundRobin .leading 5 [2, 3, 3]).getD 2 0 ∧
      (cappedRoundRobin .leading 5 [2, 3, 3]).getD 2 0 ≤ max ([2, 3, 3].getD 2 0) 0 :=
  cappedRoundRobin_bounds .leading 5 [2, 3, 3] 2

/-- `cappedRoundRobin_fair` applied to five units over the ceilings `2, 3, 3`, which leave the third site below its ceiling, and to the first site, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_fair_witness :
    (cappedRoundRobin .leading 5 [2, 3, 3]).getD 0 0 ≤ (cappedRoundRobin .leading 5 [2, 3, 3]).getD 2 0 + 1 :=
  cappedRoundRobin_fair .leading 5 [2, 3, 3] 2 0 (by decide)

/-- `cappedRoundRobin_order` applied to four units over the ceilings `1, 3, 3` from the leading site, which leave the first site below the second, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_order_witness :
    (cappedRoundRobin .leading 4 [1, 3, 3]).getD 0 0 = max ([1, 3, 3].getD 0 0) 0 :=
  cappedRoundRobin_order .leading 4 [1, 3, 3] 0 1 (Or.inl ⟨rfl, by decide⟩) (by decide)

/-- `cappedRoundRobin_monotone` applied to four and then five units over the ceilings `1, 3, 3`, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_monotone_witness :
    (cappedRoundRobin .leading 4 [1, 3, 3]).getD 1 0 ≤ (cappedRoundRobin .leading 5 [1, 3, 3]).getD 1 0 :=
  cappedRoundRobin_monotone .leading 4 5 [1, 3, 3] 1 (by decide)

/-- `cappedRoundRobin_unique` applied to the shares `2, 2, 1` of five units over the ceilings `2, 3, 3` from the leading site, which have every property it names, so the theorem is not vacuous. -/
private theorem cappedRoundRobin_unique_witness :
    [2, 2, 1] = cappedRoundRobin .leading 5 [2, 3, 3] :=
  cappedRoundRobin_unique .leading 5 [2, 3, 3] [2, 2, 1] (by decide) (by decide) (by decide) (by decide)
    (by decide)

/-- `distributeWeighted_length` applied to five units over sites of weights `1` and `3`, so the theorem is not vacuous. -/
private theorem distributeWeighted_length_witness :
    (distributeWeighted .leading 5 [⟨1, 100⟩, ⟨3, 100⟩]).length = [(⟨1, 100⟩ : Site), ⟨3, 100⟩].length :=
  distributeWeighted_length .leading 5 [⟨1, 100⟩, ⟨3, 100⟩]

/-- `distributeWeighted_sum` applied to five units over sites of weights `1` and `3`, so the theorem is not vacuous. -/
private theorem distributeWeighted_sum_witness :
    (distributeWeighted .leading 5 [⟨1, 100⟩, ⟨3, 100⟩]).sum =
      min (max 5 0) ([(⟨1, 100⟩ : Site), ⟨3, 100⟩].map fun site => max site.ceiling 0).sum :=
  distributeWeighted_sum .leading 5 [⟨1, 100⟩, ⟨3, 100⟩]

/-- `distributeWeighted_bounds` applied to the second site of five units over sites of weights `1` and `3`, so the theorem is not vacuous. -/
private theorem distributeWeighted_bounds_witness :
    0 ≤ (distributeWeighted .leading 5 [⟨1, 100⟩, ⟨3, 100⟩]).getD 1 0 ∧
      (distributeWeighted .leading 5 [⟨1, 100⟩, ⟨3, 100⟩]).getD 1 0 ≤
        max ([(⟨1, 100⟩ : Site), ⟨3, 100⟩].getD 1 ⟨1, 0⟩).ceiling 0 :=
  distributeWeighted_bounds .leading 5 [⟨1, 100⟩, ⟨3, 100⟩] 1

/-- `distributeWeighted_proportional` applied to forty-one units over sites of weights `1, 1, 2` with the ceilings `1, 100, 100`, so the theorem is not vacuous. -/
private theorem distributeWeighted_proportional_witness :
    ∃ p q : Int, 0 ≤ p ∧ 0 < q ∧
      ([(⟨1, 1⟩ : Site), ⟨1, 100⟩, ⟨2, 100⟩].map fun site => min (max site.ceiling 0 * q) (p * max site.weight 1)).sum =
        min (max 41 0) ([(⟨1, 1⟩ : Site), ⟨1, 100⟩, ⟨2, 100⟩].map fun site => max site.ceiling 0).sum * q ∧
      ∀ i : Nat,
        ((distributeWeighted .leading 41 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩]).getD i 0 - 1) * q <
            min (max ([(⟨1, 1⟩ : Site), ⟨1, 100⟩, ⟨2, 100⟩].getD i ⟨1, 0⟩).ceiling 0 * q)
              (p * max ([(⟨1, 1⟩ : Site), ⟨1, 100⟩, ⟨2, 100⟩].getD i ⟨1, 0⟩).weight 1) ∧
          min (max ([(⟨1, 1⟩ : Site), ⟨1, 100⟩, ⟨2, 100⟩].getD i ⟨1, 0⟩).ceiling 0 * q)
              (p * max ([(⟨1, 1⟩ : Site), ⟨1, 100⟩, ⟨2, 100⟩].getD i ⟨1, 0⟩).weight 1) <
            ((distributeWeighted .leading 41 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩]).getD i 0 + 1) * q :=
  distributeWeighted_proportional .leading 41 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩]

/-- `distributeWeighted_order` applied to two units over sites of weights `1, 1, 1, 2`, at the level `2 / 5` at which they hold them, where the third site is left below its exact share, and to the fourth, so the theorem is not vacuous. -/
private theorem distributeWeighted_order_witness :
    (distributeWeighted .leading 2 [⟨1, 100⟩, ⟨1, 100⟩, ⟨1, 100⟩, ⟨2, 100⟩]).getD 3 0 * 5 ≤
      min (max ([(⟨1, 100⟩ : Site), ⟨1, 100⟩, ⟨1, 100⟩, ⟨2, 100⟩].getD 3 ⟨1, 0⟩).ceiling 0 * 5)
        (2 * max ([(⟨1, 100⟩ : Site), ⟨1, 100⟩, ⟨1, 100⟩, ⟨2, 100⟩].getD 3 ⟨1, 0⟩).weight 1) :=
  distributeWeighted_order .leading 2 [⟨1, 100⟩, ⟨1, 100⟩, ⟨1, 100⟩, ⟨2, 100⟩] 2 5 (by decide) (by decide)
    (by decide) 2 3 (Or.inl ⟨rfl, by decide⟩) (by decide)

/-- `distributeWeighted_unique` applied to the shares `1, 14, 26` of forty-one units over sites of weights `1, 1, 2` with the ceilings `1, 100, 100`, at the level `40 / 3`, from the leading site, so the theorem is not vacuous. -/
private theorem distributeWeighted_unique_witness :
    [1, 14, 26] = distributeWeighted .leading 41 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩] :=
  distributeWeighted_unique .leading 41 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩] [1, 14, 26] (by decide) (by decide) 40 3
    (by decide) (by decide) (by decide) (by decide) (by decide)

/-- `distributeWeighted_monotone_within_one` applied to two and then three units over sites of weights `3, 1, 3`, at the second site, where it is tight, so the theorem is not vacuous. -/
private theorem distributeWeighted_monotone_within_one_witness :
    (distributeWeighted .leading 2 [⟨3, 100⟩, ⟨1, 100⟩, ⟨3, 100⟩]).getD 1 0 ≤
      (distributeWeighted .leading 3 [⟨3, 100⟩, ⟨1, 100⟩, ⟨3, 100⟩]).getD 1 0 + 1 :=
  distributeWeighted_monotone_within_one .leading 2 3 [⟨3, 100⟩, ⟨1, 100⟩, ⟨3, 100⟩] 1 (by decide)

/-- `distributeWeighted_equal` applied to five units over three sites of weight `2` with the ceilings `2, 3, 3`, so the theorem is not vacuous. -/
private theorem distributeWeighted_equal_witness :
    distributeWeighted .leading 5 ([2, 3, 3].map fun ceiling => ⟨2, ceiling⟩) = cappedRoundRobin .leading 5 [2, 3, 3] :=
  distributeWeighted_equal .leading 5 2 [2, 3, 3]

/-- `proportionalShares_weighted` applied to a ruby's `1 : 2 : 2 : 1` over seven units, so the theorem is not vacuous. -/
private theorem proportionalShares_weighted_witness :
    proportionalShares .leading 7 [1, 2, 2, 1] =
      distributeWeighted .leading 7 ([1, 2, 2, 1].map fun weight => ⟨weight, if 0 < weight then max 7 0 else 0⟩) :=
  proportionalShares_weighted .leading 7 [1, 2, 2, 1]

/-- `cappedRoundRobin_order` from the trailing site: four units over the ceilings `3, 3, 1` leave the third site below the second, which the trailing answer reaches after it, and full. -/
example :
    cappedRoundRobin .trailing 4 [3, 3, 1] = [1, 2, 1] ∧
      (Remainder.trailing = .leading ∧ 2 < 1 ∨ Remainder.trailing = .trailing ∧ 1 < 2) ∧
      (cappedRoundRobin .trailing 4 [3, 3, 1]).getD 2 0 < (cappedRoundRobin .trailing 4 [3, 3, 1]).getD 1 0 ∧
      (cappedRoundRobin .trailing 4 [3, 3, 1]).getD 2 0 = max ([3, 3, 1].getD 2 0) 0 := by
  decide

/-- `cappedRoundRobin_unique` from the trailing site: the shares `1, 2, 2` of five units over the ceilings `2, 3, 3`, the units left over given from the inline end. -/
example :
    let shares : List Int := [1, 2, 2]
    let ceilings : List Int := [2, 3, 3]
    shares.length = ceilings.length ∧
      shares.sum = min (max 5 0) (ceilings.map fun ceiling => max ceiling 0).sum ∧
      (∀ i < shares.length, 0 ≤ shares.getD i 0 ∧ shares.getD i 0 ≤ max (ceilings.getD i 0) 0) ∧
      (∀ i < shares.length, ∀ j < shares.length,
        shares.getD i 0 < max (ceilings.getD i 0) 0 → shares.getD j 0 ≤ shares.getD i 0 + 1) ∧
      (∀ i < shares.length, ∀ j < shares.length,
        (Remainder.trailing = .leading ∧ i < j ∨ Remainder.trailing = .trailing ∧ j < i) →
          shares.getD i 0 < shares.getD j 0 → shares.getD i 0 = max (ceilings.getD i 0) 0) ∧
      shares = cappedRoundRobin .trailing 5 ceilings := by
  decide

/-- The remainder answer at work on a line of two sizes: five units over sites of weights `1` and `3` have the exact shares `5 / 4` and `15 / 4`, and the one unit their floors leave over goes to the first site from the leading end and to the second from the trailing end. -/
example :
    distributeWeighted .leading 5 [⟨1, 100⟩, ⟨3, 100⟩] = [2, 3] ∧
      distributeWeighted .trailing 5 [⟨1, 100⟩, ⟨3, 100⟩] = [1, 4] := by
  decide

/-- A share that divides is taken exactly: six units over sites of weights `2, 1, 1` have the exact shares `3, 3 / 2, 3 / 2`, and the unit left over goes to a site whose share does not divide. -/
example :
    distributeWeighted .leading 6 [⟨2, 100⟩, ⟨1, 100⟩, ⟨1, 100⟩] = [3, 2, 1] ∧
      distributeWeighted .trailing 6 [⟨2, 100⟩, ⟨1, 100⟩, ⟨1, 100⟩] = [3, 1, 2] := by
  decide

/-- A site at its ceiling leaves the rest to the others by weight: forty units over sites of weights `1, 1, 2` with the ceilings `1, 100, 100` fill the first site and give the others `13` and `26`, the level `39 / 3`. -/
example :
    distributeWeighted .leading 40 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩] = [1, 13, 26] ∧
      weightedLevel 40 [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩] = (39, 3) := by
  decide

/-- `distributeWeighted_proportional` at forty-one units over sites of weights `1, 1, 2` with the ceilings `1, 100, 100`: at the level `40 / 3` the exact shares `1, 40 / 3, 80 / 3` take the forty-one units, and every share lies within a unit of its own, from either end. -/
example :
    let sites : List Site := [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩]
    distributeWeighted .leading 41 sites = [1, 14, 26] ∧
      distributeWeighted .trailing 41 sites = [1, 13, 27] ∧
      (0 : Int) ≤ 40 ∧ (0 : Int) < 3 ∧
      (sites.map fun site => min (max site.ceiling 0 * 3) (40 * max site.weight 1)).sum =
        min (max 41 0) (sites.map fun site => max site.ceiling 0).sum * 3 ∧
      ∀ i < sites.length + 1, ∀ remainder ∈ [Remainder.leading, .trailing],
        ((distributeWeighted remainder 41 sites).getD i 0 - 1) * 3 <
            min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * 3) (40 * max (sites.getD i ⟨1, 0⟩).weight 1) ∧
          min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * 3) (40 * max (sites.getD i ⟨1, 0⟩).weight 1) <
            ((distributeWeighted remainder 41 sites).getD i 0 + 1) * 3 := by
  decide

/-- `distributeWeighted_order` from the trailing site: two units over sites of weights `2, 1, 1, 1`, where the second site, left below its exact share, comes before the first in the trailing answer's order, and the first is not above its own. -/
example :
    let sites : List Site := [⟨2, 100⟩, ⟨1, 100⟩, ⟨1, 100⟩, ⟨1, 100⟩]
    distributeWeighted .trailing 2 sites = [0, 0, 1, 1] ∧
      (0 : Int) ≤ 2 ∧ (0 : Int) < 5 ∧
      (sites.map fun site => min (max site.ceiling 0 * 5) (2 * max site.weight 1)).sum =
        min (max 2 0) (sites.map fun site => max site.ceiling 0).sum * 5 ∧
      (Remainder.trailing = .leading ∧ 1 < 0 ∨ Remainder.trailing = .trailing ∧ 0 < 1) ∧
      (distributeWeighted .trailing 2 sites).getD 1 0 * 5 <
        min (max (sites.getD 1 ⟨1, 0⟩).ceiling 0 * 5) (2 * max (sites.getD 1 ⟨1, 0⟩).weight 1) ∧
      (distributeWeighted .trailing 2 sites).getD 0 0 * 5 ≤
        min (max (sites.getD 0 ⟨1, 0⟩).ceiling 0 * 5) (2 * max (sites.getD 0 ⟨1, 0⟩).weight 1) := by
  decide

/-- `distributeWeighted_unique` from the trailing site: the shares `1, 13, 27` of the same forty-one units, the unit left over given from the inline end. -/
example :
    let sites : List Site := [⟨1, 1⟩, ⟨1, 100⟩, ⟨2, 100⟩]
    let shares : List Int := [1, 13, 27]
    shares.length = sites.length ∧
      shares.sum = min (max 41 0) (sites.map fun site => max site.ceiling 0).sum ∧
      (0 : Int) ≤ 40 ∧ (0 : Int) < 3 ∧
      (sites.map fun site => min (max site.ceiling 0 * 3) (40 * max site.weight 1)).sum =
        min (max 41 0) (sites.map fun site => max site.ceiling 0).sum * 3 ∧
      (∀ i < shares.length,
        (shares.getD i 0 - 1) * 3 < min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * 3) (40 * max (sites.getD i ⟨1, 0⟩).weight 1) ∧
          min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * 3) (40 * max (sites.getD i ⟨1, 0⟩).weight 1) < (shares.getD i 0 + 1) * 3) ∧
      (∀ i < shares.length, ∀ j < shares.length,
        (Remainder.trailing = .leading ∧ i < j ∨ Remainder.trailing = .trailing ∧ j < i) →
          shares.getD i 0 * 3 < min (max (sites.getD i ⟨1, 0⟩).ceiling 0 * 3) (40 * max (sites.getD i ⟨1, 0⟩).weight 1) →
            shares.getD j 0 * 3 ≤ min (max (sites.getD j ⟨1, 0⟩).ceiling 0 * 3) (40 * max (sites.getD j ⟨1, 0⟩).weight 1)) ∧
      shares = distributeWeighted .trailing 41 sites := by
  decide

/-- `distributeWeighted_monotone_within_one` at an input its hypothesis holds of, where it is tight: two and then three units over sites of weights `3, 1, 3`, where the second site falls from one unit to none from either end, though its exact share grows from `2 / 7` to `3 / 7`. -/
example :
    let sites : List Site := [⟨3, 100⟩, ⟨1, 100⟩, ⟨3, 100⟩]
    distributeWeighted .leading 2 sites = [1, 1, 0] ∧
      distributeWeighted .leading 3 sites = [2, 0, 1] ∧
      distributeWeighted .trailing 2 sites = [0, 1, 1] ∧
      distributeWeighted .trailing 3 sites = [1, 0, 2] ∧
      (2 : Int) ≤ 3 ∧
      ∀ remainder ∈ [Remainder.leading, .trailing],
        (distributeWeighted remainder 2 sites).getD 1 0 ≤ (distributeWeighted remainder 3 sites).getD 1 0 + 1 := by
  decide

/-- `distributeWeighted_equal` at five units over three sites of weight `2` with the ceilings `2, 3, 3`, from either end. -/
example :
    distributeWeighted .leading 5 ([2, 3, 3].map fun ceiling => ⟨2, ceiling⟩) =
        cappedRoundRobin .leading 5 [2, 3, 3] ∧
      distributeWeighted .trailing 5 ([2, 3, 3].map fun ceiling => ⟨2, ceiling⟩) =
        cappedRoundRobin .trailing 5 [2, 3, 3] := by
  decide

/-- `proportionalShares_weighted` at a ruby's `1 : 2 : 2 : 1` over seven units, and at a weight that is not positive, which takes nothing and no unit left over. -/
example :
    proportionalShares .leading 7 [1, 2, 2, 1] = [2, 2, 2, 1] ∧
      proportionalShares .leading 7 [1, 2, 2, 1] =
        distributeWeighted .leading 7 ([1, 2, 2, 1].map fun weight => ⟨weight, if 0 < weight then max 7 0 else 0⟩) ∧
      proportionalShares .trailing 1 [0, 1, 1] = [0, 0, 1] ∧
      proportionalShares .trailing 1 [0, 1, 1] =
        distributeWeighted .trailing 1 ([0, 1, 1].map fun weight => ⟨weight, if 0 < weight then max 1 0 else 0⟩) := by
  decide

/-- Where no weight is positive, `proportionalShares` hands nothing out, as the weighted distribution does over ceilings of zero. -/
example :
    proportionalShares .leading 5 [0, -1] = [0, 0] ∧
      proportionalShares .leading 5 [0, -1] =
        distributeWeighted .leading 5 ([0, -1].map fun weight => ⟨weight, if 0 < weight then max 5 0 else 0⟩) := by
  decide

end Jlreq.Distribute
