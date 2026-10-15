-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# The search for the total a compound is opened by

§F.3 states the space a jukugo compound is opened by as a formula whose terms are facts about the layout that space produces, so the formula cannot be evaluated in the order it is written.
`docs/decisions/ruby-distribution-and-rounding.md` reads it as the least total at which the compound fits, and says the engine finds that total by bisection.
`phonetic_jukugo_plan` in `crates/jlreq-core/src/pipeline/ruby.rs` searches the totals from zero to `maximum_expansion`, the widest one a reading can need, through `search_phonetic_expansion`, which asks of each total it tries whether `build_phonetic_jukugo_plan` builds a plan at it and answers the plan built at the total it answers.

`bisect p lo hi` is that search over the integers from `lo` to `hi`, of a predicate `p` that answers whether the compound fits at a total; `phonetic_jukugo_plan` runs it with `lo` zero and `hi` its `maximum_expansion`, which is never negative.
It asks about `lo` first, and answers `lo` where `p` holds there.
Otherwise it asks about `hi`, and answers `none` where `p` does not hold there either.
Otherwise it halves `[lo + 1, hi]` until one point is left: it asks about the middle, rounded down, and keeps the lower half with the middle where `p` holds and the upper half without it where `p` does not.
`probes p lo hi` lists every point it asks `p` about, in the order it asks.
Where the interval is one point at which `p` does not hold, it asks about that point twice, as the Rust search asks about zero twice where `maximum_expansion` is zero.
The recursion is on the interval's width, `hi - lo`, which every step at least halves, and the kernel checks that it ends; `probes_length` says how soon.

The Rust search builds a plan at each point `probes` lists, in the same order, and reaches the same answer.
Beyond that it differs from the model in three ways, none of which changes the answer.
It builds the plan once more at its answer, unless the answer is `lo` or `hi`, whose plans it kept: that is a point it has already asked about, so `probes_within` covers it, and it builds at most one plan more than `probes_length` counts questions.
It answers `hi` should a step leave the interval as it was, which no step does, since every step at least halves the interval's width.
Its arithmetic saturates at the bounds of `i64`, and none of it reaches them, since every total it computes lies between zero and `maximum_expansion`.
Lean's `/` on `Int` rounds toward negative infinity where Rust's rounds toward zero; the two agree here, because the search divides only a width that is not negative.

A predicate rises over `[lo, hi]` when holding at a point of the interval makes it hold at every later point of the interval: `∀ a b : Int, lo ≤ a → a ≤ b → b ≤ hi → p a = true → p b = true`.
`THEOREMS.toml` freezes eight theorems about these definitions, each stated for every predicate and every interval, with no bound on either, and ties each to `search_phonetic_expansion`.
The test beside it hands it each predicate of the vectors the oracle writes from `bisect` and `probes`, and requires it to answer as `bisect` does after asking about the points `probes` lists, in order, and then about its answer once more unless that is `lo` or `hi`.

- `bisect_sound`: an answer lies in the interval and `p` holds at it, whatever `p` is.
- `bisect_edge`: an answer is the interval's first point or one at which `p` does not hold one unit before, whatever `p` is, so on a predicate that does not rise the search still answers a point where `p` starts to hold.
- `bisect_least`: on a predicate that rises over the interval, an answer is at or before every point from `lo` on at which `p` holds.
- `bisect_none`: on a predicate that rises over the interval, `none` means `p` holds at no point of it.
- `bisect_none_ends`: over an interval that is not empty, `none` means `p` holds at neither `lo` nor `hi`, whatever `p` is, so `none` says that much even of a predicate that does not rise.
- `probes_within`: every point the search asks about lies in the interval, so `p` is never asked about a total outside the range it was given.
- `probes_length`: over an interval no wider than `2 ^ k`, that is one where `hi - lo ≤ 2 ^ k`, the search asks at most `k + 2` times: once about `lo`, once about `hi`, and at most `k` times while it halves the `hi - lo` points of `[lo + 1, hi]`.
- `probes_decide`: a predicate that agrees with `p` at every point `p` was asked about takes the search through the same points to the same answer, so the answer depends on those points alone and `probes_length` bounds every question it takes.

They do not establish that the engine's total is the least total the decision record reads §F.3 as.
That follows from `bisect_least` and `bisect_none` only under two premises about the engine's own predicate, which no theorem states: that it rises over `[0, maximum_expansion]`, and that a compound which fits at any total fits at `maximum_expansion`.
The first may be false.
`apportion_phonetic_expansion` rounds each run's share of the total down and hands the units left over out in run order, so a run's share can fall as the total rises: under `Remainder::Leading`, four runs of more than two ruby characters, whose readings are 100, 100, 200 and 200 units wide, are given 1, 1, 0 and 0 units of a total of 2, and 1, 0, 1 and 1 of a total of 3.
Until both premises are proved, or the engine or the decision record changes, what holds of the engine's answer is `bisect_sound`, `bisect_edge` and `bisect_none_ends`.
A total it answers is one the compound fits at, and is zero or one unit past a total the compound does not fit at.
Its `none` says only that the compound fits at neither zero nor `maximum_expansion`, which `bisect_none_ends` gives because `maximum_expansion` is never negative, so the interval is never empty.

The lemmas about `narrow` go by the induction its own recursion gives, `narrow.induct`, but for its count of questions, which goes by induction on `k`, and the theorems go through the four cases of `run`, one lemma each.
The private theorems at the end of this module apply each of the eight to one input its hypotheses hold of together, so none of them is vacuous.
Three examples beside them show more than that: that `bisect_none_ends` applies to a predicate `bisect_none` does not, that the bound of `probes_length` is reached, and that the two predicates `probes_decide` is applied to differ.
-/

namespace Jlreq.Bisect

/-- The halving inside `[lo, hi]`, once `p hi` is known to hold: the point it narrows the interval to, and every point it asks `p` about, in order.
Each step asks about the middle, rounded down, and keeps `[lo, middle]` where `p` holds there and `[middle + 1, hi]` where it does not.
It is the loop of `search_phonetic_expansion`, with `lo` its `lower` and `hi` its `upper`. -/
def narrow (p : Int → Bool) (lo hi : Int) : Int × List Int :=
  if lo < hi then
    let middle := lo + (hi - lo) / 2
    let rest := if p middle then narrow p lo middle else narrow p (middle + 1) hi
    (rest.1, middle :: rest.2)
  else
    (lo, [])
termination_by (hi - lo).toNat

/-- The search over `[lo, hi]`: its answer, and every point it asks `p` about, in order.
It answers `none` over an empty interval without asking.
Otherwise it asks about `lo` and answers `lo` where `p` holds there, then asks about `hi` and answers `none` where `p` does not hold there, and otherwise answers the point `narrow` reaches over `[lo + 1, hi]`. -/
def run (p : Int → Bool) (lo hi : Int) : Option Int × List Int :=
  if lo ≤ hi then
    if p lo then
      (some lo, [lo])
    else if p hi then
      let found := narrow p (lo + 1) hi
      (some found.1, lo :: hi :: found.2)
    else
      (none, [lo, hi])
  else
    (none, [])

/-- The search's answer over `[lo, hi]`: a point at which `p` holds, or `none`, which over an interval that is not empty means that `p` holds at neither end.
Where `p` rises over the interval, the point is the least at which `p` holds, and `none` means that it holds at no point of the interval. -/
def bisect (p : Int → Bool) (lo hi : Int) : Option Int :=
  (run p lo hi).1

/-- Every point the search over `[lo, hi]` asks `p` about, in the order it asks. -/
def probes (p : Int → Bool) (lo hi : Int) : List Int :=
  (run p lo hi).2

/-- Over an interval of one point or none, `narrow` asks nothing and answers `lo`. -/
private theorem narrow_stop (p : Int → Bool) (lo hi : Int) (flat : ¬lo < hi) :
    narrow p lo hi = (lo, []) := by
  rw [narrow.eq_1 p lo hi]
  simp [flat]

/-- Where `p` holds at the middle, `narrow` asks about it and goes on over the lower half with the middle. -/
private theorem narrow_left (p : Int → Bool) (lo hi : Int) (wide : lo < hi)
    (holds : p (lo + (hi - lo) / 2) = true) :
    narrow p lo hi =
      ((narrow p lo (lo + (hi - lo) / 2)).1,
        (lo + (hi - lo) / 2) :: (narrow p lo (lo + (hi - lo) / 2)).2) := by
  rw [narrow.eq_1 p lo hi]
  simp [wide, holds]

/-- Where `p` does not hold at the middle, `narrow` asks about it and goes on over the upper half without it. -/
private theorem narrow_right (p : Int → Bool) (lo hi : Int) (wide : lo < hi)
    (fails : p (lo + (hi - lo) / 2) = false) :
    narrow p lo hi =
      ((narrow p (lo + (hi - lo) / 2 + 1) hi).1,
        (lo + (hi - lo) / 2) :: (narrow p (lo + (hi - lo) / 2 + 1) hi).2) := by
  rw [narrow.eq_1 p lo hi]
  simp [wide, fails]

/-- Every point `narrow` asks about lies in the interval it narrows. -/
private theorem narrow_within (p : Int → Bool) (lo hi x : Int) (asked : x ∈ (narrow p lo hi).2) :
    lo ≤ x ∧ x ≤ hi := by
  induction lo, hi using narrow.induct p with
  | case1 lo hi wide middle left right =>
    simp only [middle] at left right
    cases holds : p (lo + (hi - lo) / 2) with
    | true =>
      rw [narrow_left p lo hi wide holds] at asked
      rcases List.mem_cons.mp asked with same | deeper
      · omega
      · have := left deeper
        omega
    | false =>
      rw [narrow_right p lo hi wide holds] at asked
      rcases List.mem_cons.mp asked with same | deeper
      · omega
      · have := right deeper
        omega
  | case2 lo hi flat =>
    rw [narrow_stop p lo hi flat] at asked
    cases asked

/-- Over an interval that is not empty, the point `narrow` reaches lies in it. -/
private theorem narrow_range (p : Int → Bool) (lo hi : Int) (order : lo ≤ hi) :
    lo ≤ (narrow p lo hi).1 ∧ (narrow p lo hi).1 ≤ hi := by
  induction lo, hi using narrow.induct p with
  | case1 lo hi wide middle left right =>
    simp only [middle] at left right
    cases holds : p (lo + (hi - lo) / 2) with
    | true =>
      rw [narrow_left p lo hi wide holds]
      have := left (by omega)
      omega
    | false =>
      rw [narrow_right p lo hi wide holds]
      have := right (by omega)
      omega
  | case2 lo hi flat =>
    rw [narrow_stop p lo hi flat]
    omega

/-- Where `p` holds at the interval's last point, it holds at the point `narrow` reaches, since every step keeps a half whose last point `p` holds at. -/
private theorem narrow_holds (p : Int → Bool) (lo hi : Int) (order : lo ≤ hi) (last : p hi = true) :
    p (narrow p lo hi).1 = true := by
  induction lo, hi using narrow.induct p with
  | case1 lo hi wide middle left right =>
    simp only [middle] at left right
    cases holds : p (lo + (hi - lo) / 2) with
    | true =>
      rw [narrow_left p lo hi wide holds]
      exact left (by omega) holds
    | false =>
      rw [narrow_right p lo hi wide holds]
      exact right (by omega) last
  | case2 lo hi flat =>
    rw [narrow_stop p lo hi flat]
    have same : lo = hi := by omega
    rw [same]
    exact last

/-- Where `p` does not hold one unit before the interval, it does not hold one unit before the point `narrow` reaches, since every step keeps a half that `p` does not hold one unit before. -/
private theorem narrow_edge (p : Int → Bool) (lo hi : Int) (before : p (lo - 1) = false) :
    p ((narrow p lo hi).1 - 1) = false := by
  induction lo, hi using narrow.induct p with
  | case1 lo hi wide middle left right =>
    simp only [middle] at left right
    cases holds : p (lo + (hi - lo) / 2) with
    | true =>
      rw [narrow_left p lo hi wide holds]
      exact left before
    | false =>
      rw [narrow_right p lo hi wide holds]
      have back : lo + (hi - lo) / 2 + 1 - 1 = lo + (hi - lo) / 2 := by omega
      exact right (by rw [back]; exact holds)
  | case2 lo hi flat =>
    rw [narrow_stop p lo hi flat]
    exact before

/-- On a predicate that rises over the interval, the point `narrow` reaches is at or before every point from `lo` on at which `p` holds, since the upper half it keeps where `p` does not hold at the middle leaves out no such point. -/
private theorem narrow_least (p : Int → Bool) (lo hi s : Int)
    (rising : ∀ a b : Int, lo ≤ a → a ≤ b → b ≤ hi → p a = true → p b = true)
    (start : lo ≤ s) (fits : p s = true) :
    (narrow p lo hi).1 ≤ s := by
  induction lo, hi using narrow.induct p with
  | case1 lo hi wide middle left right =>
    simp only [middle] at left right
    cases holds : p (lo + (hi - lo) / 2) with
    | true =>
      rw [narrow_left p lo hi wide holds]
      exact left (fun a b low ordered high => rising a b low ordered (by omega)) start
    | false =>
      rw [narrow_right p lo hi wide holds]
      have past : lo + (hi - lo) / 2 + 1 ≤ s := by
        by_cases early : s ≤ lo + (hi - lo) / 2
        · have := rising s (lo + (hi - lo) / 2) start early (by omega) fits
          rw [holds] at this
          cases this
        · omega
      exact right (fun a b low ordered high => rising a b (by omega) ordered high) past
  | case2 lo hi flat =>
    rw [narrow_stop p lo hi flat]
    exact start

/-- Over an interval of fewer than `2 ^ k` points, one where `hi - lo < 2 ^ k`, `narrow` asks at most `k` times, since each half it keeps has fewer than `2 ^ (k - 1)` points. -/
private theorem narrow_length (p : Int → Bool) (k : Nat) (lo hi : Int) (width : hi - lo < 2 ^ k) :
    (narrow p lo hi).2.length ≤ k := by
  induction k generalizing lo hi with
  | zero =>
    rw [narrow_stop p lo hi (by rw [Int.pow_zero] at width; omega)]
    simp
  | succ k deeper =>
    rw [Int.pow_succ] at width
    by_cases wide : lo < hi
    · cases holds : p (lo + (hi - lo) / 2) with
      | true =>
        rw [narrow_left p lo hi wide holds]
        have := deeper lo (lo + (hi - lo) / 2) (by omega)
        simp only [List.length_cons]
        omega
      | false =>
        rw [narrow_right p lo hi wide holds]
        have := deeper (lo + (hi - lo) / 2 + 1) hi (by omega)
        simp only [List.length_cons]
        omega
    · rw [narrow_stop p lo hi wide]
      simp

/-- A predicate that agrees with `p` at every point `narrow` asks `p` about takes `narrow` through the same points to the same point. -/
private theorem narrow_decide (p q : Int → Bool) (lo hi : Int)
    (agree : ∀ x : Int, x ∈ (narrow p lo hi).2 → q x = p x) :
    narrow q lo hi = narrow p lo hi := by
  induction lo, hi using narrow.induct p with
  | case1 lo hi wide middle left right =>
    simp only [middle] at left right
    cases holds : p (lo + (hi - lo) / 2) with
    | true =>
      rw [narrow_left p lo hi wide holds] at agree ⊢
      have same : q (lo + (hi - lo) / 2) = true := by
        rw [agree _ (List.mem_cons_self ..)]
        exact holds
      rw [narrow_left q lo hi wide same]
      rw [left (fun x asked => agree x (List.mem_cons_of_mem _ asked))]
    | false =>
      rw [narrow_right p lo hi wide holds] at agree ⊢
      have same : q (lo + (hi - lo) / 2) = false := by
        rw [agree _ (List.mem_cons_self ..)]
        exact holds
      rw [narrow_right q lo hi wide same]
      rw [right (fun x asked => agree x (List.mem_cons_of_mem _ asked))]
  | case2 lo hi flat =>
    rw [narrow_stop p lo hi flat, narrow_stop q lo hi flat]

/-- Over an empty interval, the search asks nothing and answers `none`. -/
private theorem run_empty (p : Int → Bool) (lo hi : Int) (empty : hi < lo) :
    run p lo hi = (none, []) := by
  unfold run
  simp only [show ¬lo ≤ hi by omega, ↓reduceIte]

/-- Where `p` holds at `lo`, the search asks about `lo` alone and answers it. -/
private theorem run_first (p : Int → Bool) (lo hi : Int) (order : lo ≤ hi) (first : p lo = true) :
    run p lo hi = (some lo, [lo]) := by
  unfold run
  simp only [order, first, ↓reduceIte]

/-- Where `p` holds at `hi` and not at `lo`, the search asks about both and answers the point `narrow` reaches over `[lo + 1, hi]`. -/
private theorem run_last (p : Int → Bool) (lo hi : Int) (order : lo ≤ hi) (first : p lo = false)
    (last : p hi = true) :
    run p lo hi = (some (narrow p (lo + 1) hi).1, lo :: hi :: (narrow p (lo + 1) hi).2) := by
  unfold run
  simp only [order, first, last, ↓reduceIte, Bool.false_eq_true]

/-- Where `p` holds at neither end, the search asks about both and answers `none`. -/
private theorem run_neither (p : Int → Bool) (lo hi : Int) (order : lo ≤ hi) (first : p lo = false)
    (last : p hi = false) :
    run p lo hi = (none, [lo, hi]) := by
  unfold run
  simp only [order, first, last, ↓reduceIte, Bool.false_eq_true]

/-- A search that answers answers `lo`, where `p` holds there, or the point `narrow` reaches over `[lo + 1, hi]`, where `p` holds at `hi` and not at `lo`, which makes the interval wider than one point. -/
private theorem answered (p : Int → Bool) (lo hi t : Int) (found : bisect p lo hi = some t) :
    (lo ≤ hi ∧ p lo = true ∧ t = lo) ∨
      (lo < hi ∧ p lo = false ∧ p hi = true ∧ t = (narrow p (lo + 1) hi).1) := by
  unfold bisect at found
  by_cases order : lo ≤ hi
  · cases first : p lo with
    | true =>
      rw [run_first p lo hi order first] at found
      exact Or.inl ⟨order, rfl, (Option.some.inj found).symm⟩
    | false =>
      cases last : p hi with
      | true =>
        rw [run_last p lo hi order first last] at found
        have wide : lo < hi := by
          by_cases same : lo = hi
          · rw [same, last] at first
            cases first
          · omega
        exact Or.inr ⟨wide, rfl, rfl, (Option.some.inj found).symm⟩
      | false =>
        rw [run_neither p lo hi order first last] at found
        cases found
  · rw [run_empty p lo hi (by omega)] at found
    cases found

/-- A search that answers `none` has an empty interval, or one at neither end of which `p` holds. -/
private theorem unanswered (p : Int → Bool) (lo hi : Int) (missing : bisect p lo hi = none) :
    hi < lo ∨ (p lo = false ∧ p hi = false) := by
  unfold bisect at missing
  by_cases order : lo ≤ hi
  · cases first : p lo with
    | true =>
      rw [run_first p lo hi order first] at missing
      cases missing
    | false =>
      cases last : p hi with
      | true =>
        rw [run_last p lo hi order first last] at missing
        cases missing
      | false => exact Or.inr ⟨rfl, rfl⟩
  · exact Or.inl (by omega)

/-- An answer lies in the interval, and `p` holds at it, whatever `p` is. -/
theorem bisect_sound (p : Int → Bool) (lo hi t : Int) (found : bisect p lo hi = some t) :
    lo ≤ t ∧ t ≤ hi ∧ p t = true := by
  rcases answered p lo hi t found with ⟨order, first, rfl⟩ | ⟨wide, _, last, rfl⟩
  · exact ⟨Int.le_refl _, order, first⟩
  · have := narrow_range p (lo + 1) hi (by omega)
    exact ⟨by omega, by omega, narrow_holds p (lo + 1) hi (by omega) last⟩

/-- An answer is the interval's first point or one at which `p` does not hold one unit before, whatever `p` is. -/
theorem bisect_edge (p : Int → Bool) (lo hi t : Int) (found : bisect p lo hi = some t) :
    t = lo ∨ p (t - 1) = false := by
  rcases answered p lo hi t found with ⟨_, _, rfl⟩ | ⟨_, first, _, rfl⟩
  · exact Or.inl rfl
  · have back : lo + 1 - 1 = lo := by omega
    exact Or.inr (narrow_edge p (lo + 1) hi (by rw [back]; exact first))

/-- On a predicate that rises over the interval, an answer is at or before every point from `lo` on at which `p` holds. -/
theorem bisect_least (p : Int → Bool) (lo hi t s : Int)
    (rising : ∀ a b : Int, lo ≤ a → a ≤ b → b ≤ hi → p a = true → p b = true)
    (found : bisect p lo hi = some t) (start : lo ≤ s) (fits : p s = true) :
    t ≤ s := by
  rcases answered p lo hi t found with ⟨_, _, rfl⟩ | ⟨_, first, _, rfl⟩
  · exact start
  · have later : lo + 1 ≤ s := by
      by_cases same : s = lo
      · rw [same, first] at fits
        cases fits
      · omega
    exact narrow_least p (lo + 1) hi s
      (fun a b low ordered high => rising a b (by omega) ordered high) later fits

/-- On a predicate that rises over the interval, the search answers `none` only when `p` holds at no point of it. -/
theorem bisect_none (p : Int → Bool) (lo hi s : Int)
    (rising : ∀ a b : Int, lo ≤ a → a ≤ b → b ≤ hi → p a = true → p b = true)
    (missing : bisect p lo hi = none) (start : lo ≤ s) (stop : s ≤ hi) :
    p s = false := by
  rcases unanswered p lo hi missing with empty | ⟨_, last⟩
  · omega
  · cases fits : p s with
    | false => rfl
    | true =>
      have := rising s hi start stop (Int.le_refl hi) fits
      rw [last] at this
      cases this

/-- Over an interval that is not empty, the search answers `none` only when `p` holds at neither end, whatever `p` is. -/
theorem bisect_none_ends (p : Int → Bool) (lo hi : Int) (missing : bisect p lo hi = none)
    (nonempty : lo ≤ hi) : p lo = false ∧ p hi = false := by
  rcases unanswered p lo hi missing with empty | ends
  · omega
  · exact ends

/-- Every point the search asks `p` about lies in the interval. -/
theorem probes_within (p : Int → Bool) (lo hi x : Int) (asked : x ∈ probes p lo hi) :
    lo ≤ x ∧ x ≤ hi := by
  unfold probes at asked
  by_cases order : lo ≤ hi
  · cases first : p lo with
    | true =>
      rw [run_first p lo hi order first] at asked
      rw [List.mem_singleton.mp asked]
      exact ⟨Int.le_refl lo, order⟩
    | false =>
      cases last : p hi with
      | true =>
        rw [run_last p lo hi order first last] at asked
        rcases List.mem_cons.mp asked with same | asked
        · omega
        rcases List.mem_cons.mp asked with same | deeper
        · omega
        have := narrow_within p (lo + 1) hi x deeper
        omega
      | false =>
        rw [run_neither p lo hi order first last] at asked
        rcases List.mem_cons.mp asked with same | asked
        · omega
        rw [List.mem_singleton.mp asked]
        exact ⟨order, Int.le_refl hi⟩
  · rw [run_empty p lo hi (by omega)] at asked
    cases asked

/-- Over an interval no wider than `2 ^ k`, the search asks `p` at most `k + 2` times. -/
theorem probes_length (p : Int → Bool) (lo hi : Int) (k : Nat) (width : hi - lo ≤ 2 ^ k) :
    (probes p lo hi).length ≤ k + 2 := by
  unfold probes
  by_cases order : lo ≤ hi
  · cases first : p lo with
    | true =>
      rw [run_first p lo hi order first]
      simp only [List.length_singleton]
      omega
    | false =>
      cases last : p hi with
      | true =>
        rw [run_last p lo hi order first last]
        have := narrow_length p k (lo + 1) hi (by omega)
        simp only [List.length_cons]
        omega
      | false =>
        rw [run_neither p lo hi order first last]
        simp only [List.length_cons, List.length_nil]
        omega
  · rw [run_empty p lo hi (by omega)]
    simp only [List.length_nil]
    omega

/-- A predicate that agrees with `p` at every point the search asks `p` about takes the search through the same points to the same answer. -/
private theorem run_decide (p q : Int → Bool) (lo hi : Int)
    (agree : ∀ x : Int, x ∈ probes p lo hi → q x = p x) :
    run q lo hi = run p lo hi := by
  unfold probes at agree
  by_cases order : lo ≤ hi
  · cases first : p lo with
    | true =>
      rw [run_first p lo hi order first] at agree ⊢
      have same : q lo = true := by
        rw [agree lo (List.mem_singleton_self lo)]
        exact first
      rw [run_first q lo hi order same]
    | false =>
      cases last : p hi with
      | true =>
        rw [run_last p lo hi order first last] at agree ⊢
        have head : q lo = false := by
          rw [agree lo (List.mem_cons_self ..)]
          exact first
        have same : q hi = true := by
          rw [agree hi (List.mem_cons_of_mem _ (List.mem_cons_self ..))]
          exact last
        rw [run_last q lo hi order head same]
        rw [narrow_decide p q (lo + 1) hi
          (fun x asked => agree x (List.mem_cons_of_mem _ (List.mem_cons_of_mem _ asked)))]
      | false =>
        rw [run_neither p lo hi order first last] at agree ⊢
        have head : q lo = false := by
          rw [agree lo (List.mem_cons_self ..)]
          exact first
        have same : q hi = false := by
          rw [agree hi (List.mem_cons_of_mem _ (List.mem_cons_self ..))]
          exact last
        rw [run_neither q lo hi order head same]
  · rw [run_empty p lo hi (by omega), run_empty q lo hi (by omega)]

/-- A predicate that agrees with `p` at every point the search asks `p` about takes it through the same points to the same answer. -/
theorem probes_decide (p q : Int → Bool) (lo hi : Int)
    (agree : ∀ x : Int, x ∈ probes p lo hi → q x = p x) :
    bisect q lo hi = bisect p lo hi ∧ probes q lo hi = probes p lo hi := by
  have same := run_decide p q lo hi agree
  exact ⟨congrArg Prod.fst same, congrArg Prod.snd same⟩

/-- `bisect_sound` applied to a search that answers, of a predicate that holds from 3 on, over `[0, 10]`, so the theorem is not vacuous. -/
private theorem bisect_sound_witness :
    (0 : Int) ≤ 3 ∧ (3 : Int) ≤ 10 ∧ decide ((3 : Int) ≤ 3) = true :=
  bisect_sound (fun total => decide (3 ≤ total)) 0 10 3 (by simp [bisect, run, narrow])

/-- `bisect_edge` applied to the search of `bisect_sound_witness`, so the theorem is not vacuous. -/
private theorem bisect_edge_witness :
    (3 : Int) = 0 ∨ decide ((3 : Int) ≤ 3 - 1) = false :=
  bisect_edge (fun total => decide (3 ≤ total)) 0 10 3 (by simp [bisect, run, narrow])

/-- `bisect_least` applied to a rising predicate, its answer, and a later point it holds at, so the theorem is not vacuous. -/
private theorem bisect_least_witness :
    (3 : Int) ≤ 5 :=
  bisect_least (fun total => decide (3 ≤ total)) 0 10 3 5
    (by intro a b _ ordered _ holds; simp at holds ⊢; omega)
    (by simp [bisect, run, narrow]) (by omega) (by decide)

/-- `bisect_none` applied to a rising predicate that holds nowhere in the interval, and a point of it, so the theorem is not vacuous. -/
private theorem bisect_none_witness :
    decide ((11 : Int) ≤ 5) = false :=
  bisect_none (fun total => decide (11 ≤ total)) 0 10 5
    (by intro a b _ ordered _ holds; simp at holds ⊢; omega)
    (by simp [bisect, run]) (by omega) (by omega)

/-- `bisect_none_ends` applied to a search that answers `none` over an interval that is not empty, of a predicate that holds at 5 alone, so the theorem is not vacuous. -/
private theorem bisect_none_ends_witness :
    ((0 : Int) == 5) = false ∧ ((10 : Int) == 5) = false :=
  bisect_none_ends (fun total => total == 5) 0 10 (by simp [bisect, run]) (by omega)

/-- `probes_within` applied to a point the search asks about, so the theorem is not vacuous. -/
private theorem probes_within_witness :
    (0 : Int) ≤ 5 ∧ (5 : Int) ≤ 10 :=
  probes_within (fun total => decide (3 ≤ total)) 0 10 5 (by simp [probes, run, narrow])

/-- `probes_length` applied to an interval exactly `2 ^ 4` wide, the widest the hypothesis admits for `k = 4`, so the theorem is not vacuous. -/
private theorem probes_length_witness :
    (probes (fun total => decide (16 ≤ total)) 0 16).length ≤ 4 + 2 :=
  probes_length (fun total => decide (16 ≤ total)) 0 16 4 (by decide)

/-- The hypothesis of `probes_decide` holds of a predicate that holds from 3 on and one that differs from it only at 7, a point the search over `[0, 10]` never asks about. -/
private theorem probes_decide_agree (x : Int)
    (asked : x ∈ probes (fun total => decide (3 ≤ total)) 0 10) :
    (fun total => decide (3 ≤ total) && total != 7) x = (fun total => decide (3 ≤ total)) x := by
  simp [probes, run, narrow] at asked
  rcases asked with rfl | rfl | rfl | rfl | rfl <;> decide

/-- `probes_decide` applied to the two predicates of `probes_decide_agree`, so the theorem is not vacuous. -/
private theorem probes_decide_witness :
    bisect (fun total => decide (3 ≤ total) && total != 7) 0 10 =
        bisect (fun total => decide (3 ≤ total)) 0 10 ∧
      probes (fun total => decide (3 ≤ total) && total != 7) 0 10 =
        probes (fun total => decide (3 ≤ total)) 0 10 :=
  probes_decide (fun total => decide (3 ≤ total)) (fun total => decide (3 ≤ total) && total != 7) 0 10
    probes_decide_agree

/-- `bisect_none_ends` says something `bisect_none` does not: the search answers `none` over `[0, 10]` of a predicate that holds at 5 and not at 10, which does not rise over the interval. -/
example : ∃ (p : Int → Bool) (lo hi : Int),
    bisect p lo hi = none ∧ lo ≤ hi ∧ p 5 = true :=
  ⟨fun total => total == 5, 0, 10, by simp [bisect, run], by omega, by decide⟩

/-- The bound of `probes_length` is reached: over an interval exactly `2 ^ 4` wide, this search asks `4 + 2` times. -/
example : ∃ (p : Int → Bool) (lo hi : Int) (k : Nat),
    hi - lo ≤ 2 ^ k ∧ (probes p lo hi).length = k + 2 :=
  ⟨fun total => decide (16 ≤ total), 0, 16, 4, by decide, by simp [probes, run, narrow]⟩

/-- The two predicates `probes_decide_witness` applies `probes_decide` to differ, at a point the search never asks about. -/
example : (fun total : Int => decide (3 ≤ total) && total != 7) 7 ≠ (fun total : Int => decide (3 ≤ total)) 7 := by
  decide

end Jlreq.Bisect
