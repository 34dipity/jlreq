-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Appendix

/-!
# Line composition

The premises describe the text before placement.
The conclusions constrain the visible result without consulting engine output.
Each statement names its JLReq address in the theorem catalogue.
-/

namespace Jlreq.LineComposition

/-- The four lists of C.3, in order of increasing strictness. -/
inductive Level where
  /-- Newspapers. -/
  | veryLoose
  /-- Magazines. -/
  | loose
  /-- The default for general publications. -/
  | strict
  /-- No exceptions to Table 2. -/
  | veryStrict
  deriving DecidableEq

/-- The common prohibitions in C.3 and the warichu brackets in §§3.1.7 and 3.1.8 take precedence over the lists. -/
def protectedPair (a b : Nat) : Bool :=
  Jlreq.Appendix.cannotEnd a || [2, 6, 7, 29].contains b

/-- The matrix convention lifts a prohibition directly.
The other convention consults Table 2 again under C.2 notes 1 through 3. -/
def listed (level : Level) (matrix permit : Bool) (c key : Nat) : Bool :=
  let kana := c == 10 || c == 11
  let strict := matrix && (kana || (permit && c == 9 && key == 0x3005))
  match level with
  | .veryStrict => false
  | .strict => strict
  | .loose => strict || c == 3 || (c == 5 && [0x30FB, 0xFF65].contains key) ||
      (c == 13 && [0x25, 0xFF05].contains key)
  | .veryLoose => [3, 4, 5, 9, 12, 13].contains c || (matrix && kana)

/-- Whether C.3 alone grants an exception before the Table 2 lookup.
The two class numbers are the actual roles of the occurrences.
The keys identify individual characters, with zero standing for an absent key.
The caller supplies the choice of what counts as one kind under E.2 note 4. -/
def exception (level : Level) (matrix permit sameKind : Bool) (a b x y : Nat) : Bool :=
  let pair := match level with
    | .veryLoose => sameKind
    | .loose => x == y && [0x2025, 0x2026].contains x
    | _ => false
  !protectedPair a b &&
    (listed level matrix permit a x || listed level matrix permit b y ||
     (decide (a = 8 ∧ b = 8) && pair))

/-- Only cl-08 pairs at `veryLoose` depend on the choice of kind. -/
theorem same_kind_scope (level : Level) (matrix permit : Bool) (a b x y : Nat) :
    (exception level matrix permit true a b x y ≠ exception level matrix permit false a b x y) ↔
      level = .veryLoose ∧ a = 8 ∧ b = 8 := by
  cases level
  · by_cases first : a = 8
    · subst a
      by_cases second : b = 8
      · subst b
        simp [exception, protectedPair, Jlreq.Appendix.cannotEnd, listed]
      · simp [exception, second]
    · simp [exception, first]
  all_goals simp [exception]

/-- In an unhyphenated Western word C.2 note 12 rules out a break.
No C.3 list makes an exception, including for two occurrences of the same text. -/
theorem western_word (level : Level) (matrix permit sameKind : Bool) (x y : Nat) :
    Jlreq.Appendix.tableTwo 27 27 = .joined ∧
    exception level matrix permit sameKind 27 27 x y = false := by
  refine ⟨by decide, ?_⟩
  cases level <;> simp [exception, listed]

/-- Opening and closing prohibitions hold for every neighboring class. -/
theorem common_priority (level : Level) (matrix permit sameKind : Bool) (a b x y : Nat)
    (held : a = 1 ∨ a = 28 ∨ b = 2 ∨ b = 6 ∨ b = 7 ∨ b = 29) :
    exception level matrix permit sameKind a b x y = false := by
  rcases held with h|h|h|h|h|h <;> simp [exception, protectedPair, Jlreq.Appendix.cannotEnd, h]

/-- The two halves of a vertical kana repeat mark can have one kind. -/
private theorem same_kind_scope_witness :
    (exception .veryLoose false false true 8 8 0x3033 0x3035 ≠
      exception .veryLoose false false false 8 8 0x3033 0x3035) ↔
      Level.veryLoose = .veryLoose ∧ 8 = 8 ∧ 8 = 8 :=
  same_kind_scope .veryLoose false false 8 8 0x3033 0x3035

/-- Even the repetition of the same Western letter gives no exception. -/
private theorem western_word_witness :
    Jlreq.Appendix.tableTwo 27 27 = .joined ∧
    exception .veryLoose false false true 27 27 97 97 = false :=
  western_word .veryLoose false false true 97 97

/-- Both members are explicitly named in C.3 at different priorities. -/
private theorem common_priority_witness :
    exception .veryLoose true true false 1 3 0x300C 0x2010 = false :=
  common_priority .veryLoose true true false 1 3 0x300C 0x2010 (by decide)

/-- B.2 note 14 distinguishes allowing a mark from substituting its base. -/
inductive Iteration where
  /-- Adjust the line to keep the mark off the head. -/
  | prohibited
  /-- Keep the mark at the head. -/
  | permitted
  /-- Draw the corresponding ideograph at the head. -/
  | replaced
  deriving DecidableEq

/-- C.2 notes 1 to 3 change the class consulted in Table 2.
The direct matrix convention handles the kana exceptions in the C.3 lists.
The occurrence's class already reflects constructs and explicit roles. -/
def breakClass (level : Level) (matrix : Bool) (policy : Iteration) (c key : Nat)
    (hiragana : Bool) : Nat :=
  if level = .veryStrict then c
  else if c = 9 ∧ key = 0x3005 ∧ policy ≠ .prohibited then 19
  else if matrix then c
  else if c = 10 then 16
  else if c = 11 then (if hiragana then 15 else 16)
  else c

/-- C.2 note 1 reaches only U+3005 in cl-09.
A mark that a construct places in cl-20 keeps its reference role. -/
theorem iteration_class (level : Level) (matrix : Bool) (policy : Iteration) (key : Nat)
    (hiragana : Bool) :
    (breakClass level matrix policy 9 key hiragana = 19 ↔
      level ≠ .veryStrict ∧ key = 0x3005 ∧ policy ≠ .prohibited) ∧
    breakClass level matrix policy 20 key hiragana = 20 := by
  cases level <;> cases matrix <;> simp [breakClass]

/-- C.2 note 2 assigns a permitted prolonged sound mark to katakana. -/
theorem prolonged_class (level : Level) (matrix : Bool) (policy : Iteration) (key : Nat)
    (hiragana : Bool) :
    breakClass level matrix policy 10 key hiragana =
      if level ≠ .veryStrict ∧ matrix = false then 16 else 10 := by
  cases level <;> cases matrix <;> simp [breakClass]

/-- C.2 note 3 keeps the script of each small kana. -/
theorem small_kana_class (level : Level) (matrix : Bool) (policy : Iteration) (key : Nat)
    (hiragana : Bool) :
    breakClass level matrix policy 11 key hiragana =
      if level ≠ .veryStrict ∧ matrix = false then (if hiragana then 15 else 16) else 11 := by
  cases level <;> cases matrix <;> simp [breakClass]

/-- At `veryStrict`, C.3 excludes every C.2 reclassification. -/
theorem strictest_class (matrix : Bool) (policy : Iteration) (c key : Nat) (hiragana : Bool) :
    breakClass .veryStrict matrix policy c key hiragana = c := by
  rfl

/-- The class of a reference mark prevails over the key U+3005. -/
private theorem iteration_class_witness :
    (breakClass .strict false .replaced 9 0x3005 false = 19 ↔
      Level.strict ≠ .veryStrict ∧ 0x3005 = 0x3005 ∧ Iteration.replaced ≠ .prohibited) ∧
    breakClass .strict false .replaced 20 0x3005 false = 20 :=
  iteration_class .strict false .replaced 0x3005 false

/-- The prolonged sound mark has its own rule even after a hiragana. -/
private theorem prolonged_class_witness :
    breakClass .loose false .prohibited 10 0x30FC false =
      if Level.loose ≠ .veryStrict ∧ false = false then 16 else 10 :=
  prolonged_class .loose false .prohibited 0x30FC false

/-- Small hiragana A retains the hiragana script. -/
private theorem small_kana_class_witness :
    breakClass .strict false .permitted 11 0x3041 true =
      if Level.strict ≠ .veryStrict ∧ false = false then (if true then 15 else 16) else 11 :=
  small_kana_class .strict false .permitted 0x3041 true

/-- The strictest rule keeps the original class even with replacement enabled. -/
private theorem strictest_class_witness :
    breakClass .veryStrict false .replaced 9 0x3005 false = 9 :=
  strictest_class false .replaced 9 0x3005 false

/-- Leading space for one hiragana reading that fits its base, in layout units.
JLReq §3.3.5 permits shoulder alignment in vertical writing.
The integer convention assigns an odd spare unit to the trailing side. -/
def monoLeading (vertical shoulder : Bool) (spare : Nat) : Nat :=
  if vertical && shoulder then 0 else spare / 2

/-- Figure 120 excludes left alignment in horizontal writing.
Centering leaves a difference of at most one unit. -/
theorem horizontal_center (shoulder : Bool) (spare : Nat) :
    2 * monoLeading false shoulder spare ≤ spare ∧
    spare ≤ 2 * monoLeading false shoulder spare + 1 := by
  unfold monoLeading
  simp
  omega

/-- Figure 119 aligns the two leading edges for vertical shoulder alignment. -/
theorem vertical_shoulder (spare : Nat) :
    monoLeading true true spare = 0 := by
  rfl

/-- Vertical center alignment has the same balance as horizontal center alignment. -/
theorem vertical_center (spare : Nat) :
    monoLeading true false spare = monoLeading false false spare := by
  rfl

/-- The horizontal counterexample uses a reading half as wide as the base. -/
private theorem horizontal_center_witness :
    2 * monoLeading false true 500 ≤ 500 ∧ 500 ≤ 2 * monoLeading false true 500 + 1 :=
  horizontal_center true 500

/-- The same spare width admits the vertical shoulder placement. -/
private theorem vertical_shoulder_witness : monoLeading true true 500 = 0 :=
  vertical_shoulder 500

/-- An odd width exercises the rounding direction. -/
private theorem vertical_center_witness :
    monoLeading true false 501 = monoLeading false false 501 :=
  vertical_center 501

/-- The spaces at the end of §3.8.3 step 3 in Table 3.
Both quarter-em contributions belong to the final dot.
The previous character can contribute a separate amount to the same gap.
Earlier stages have already taken up to `earlier` units of the initial shortage. -/
def finalDot (previous quarter shortage earlier : Nat) : Nat × Nat :=
  let kept := if shortage - earlier = 0 then quarter else 0
  (previous + kept, kept)

/-- Section 3.1.9 permits just two pairs.
The conclusion excludes intermediate widths and reductions on one side alone. -/
theorem final_dot_pairs (previous quarter shortage earlier : Nat) :
    finalDot previous quarter shortage earlier = (previous + quarter, quarter) ∨
    finalDot previous quarter shortage earlier = (previous, 0) := by
  unfold finalDot
  split <;> simp

/-- D.2 note 5 couples the two sides without spending the preceding character's space.
If earlier steps cover the shortage, the dot keeps both quarters. -/
theorem final_dot_priority (previous quarter shortage earlier : Nat) :
    (finalDot previous quarter shortage earlier).1 =
      previous + (finalDot previous quarter shortage earlier).2 ∧
    ((shortage ≤ earlier ∧ (finalDot previous quarter shortage earlier).2 = quarter) ∨
     (earlier < shortage ∧ (finalDot previous quarter shortage earlier).2 = 0)) := by
  by_cases covered : shortage ≤ earlier
  · simp [finalDot, covered]
  · simp [finalDot, Nat.sub_eq_zero_iff_le, covered, Nat.lt_of_not_ge covered]

/-- A shortage of one unit still removes both quarters. -/
private theorem final_dot_pairs_witness :
    finalDot 500 250 1 0 = (750, 250) ∨ finalDot 500 250 1 0 = (500, 0) :=
  final_dot_pairs 500 250 1 0

/-- At equality the previous stage is sufficient. -/
private theorem final_dot_priority_witness :
    (finalDot 500 250 100 100).1 = 500 + (finalDot 500 250 100 100).2 ∧
    ((100 ≤ 100 ∧ (finalDot 500 250 100 100).2 = 250) ∨
     (100 < 100 ∧ (finalDot 500 250 100 100).2 = 0)) :=
  final_dot_priority 500 250 100 100

/-- Spacing after a sentence-final dividing mark at a wrap and at the next line head.
The mark and the following text share a line context and no closing bracket intervenes.
For measures beyond Figure 75 the project keeps one local em exactly when it fits.
An explicit ideographic space carries the same em. -/
def sentenceEnd (em measure occupied : Nat) : Nat × Nat :=
  (if occupied + em ≤ measure then em else 0, 0)

/-- Section 3.1.6, Figure 75 specifies the twelfth and thirteenth positions.
Neither placement indents the following line. -/
theorem figure_75 (em : Nat) (positive : 0 < em) :
    sentenceEnd em (13 * em) (12 * em) = (em, 0) ∧
    sentenceEnd em (13 * em) (13 * em) = (0, 0) := by
  have fits : 12 * em + em ≤ 13 * em := by omega
  have full : ¬ (13 * em + em ≤ 13 * em) := by omega
  simp [sentenceEnd, fits, full]

/-- The fit policy never inserts a partial em or carries space across the break. -/
theorem sentence_wrap (em measure occupied : Nat) :
    (measure < occupied + em ∧ sentenceEnd em measure occupied = (0, 0)) ∨
    (occupied + em ≤ measure ∧ sentenceEnd em measure occupied = (em, 0)) := by
  unfold sentenceEnd
  split
  · exact Or.inr ⟨by omega, rfl⟩
  · exact Or.inl ⟨by omega, rfl⟩

/-- The example uses a full em of 1000 units. -/
private theorem figure_75_witness :
    sentenceEnd 1000 13000 12000 = (1000, 0) ∧ sentenceEnd 1000 13000 13000 = (0, 0) :=
  figure_75 1000 (by decide)

/-- One missing unit excludes the full em. -/
private theorem sentence_wrap_witness :
    (12999 < 12000 + 1000 ∧ sentenceEnd 1000 12999 12000 = (0, 0)) ∨
    (12000 + 1000 ≤ 12999 ∧ sentenceEnd 1000 12999 12000 = (1000, 0)) :=
  sentence_wrap 1000 12999 12000

/-- Position of an occurrence after line breaking and warichu placement. -/
inductive Position where
  /-- An interior position. -/
  | inside
  /-- A line of the main text. -/
  | line
  /-- A line inside a warichu. -/
  | note
  deriving DecidableEq

/-- B.2 note 14 distinguishes permission to break from replacement at the actual head.
The two indices denote the source of the drawn character and the source of the editing cell.
The immediate predecessor must identify a corresponding ideograph. -/
def repeatedSource (where_ : Position) (replace ideograph mark : Bool) (prior current : Nat) :
    Nat × Nat :=
  let draw := match where_ with
    | .inside => current
    | .line | .note => if replace && ideograph && mark then prior else current
  (draw, current)

/-- Only replacement of U+3005 at a line or warichu head can borrow the previous ideograph.
The two byte positions are distinct even when the glyphs look the same. -/
theorem iteration_head_iff (location : Position) (replace ideograph mark : Bool)
    (prior current : Nat) (ordered : prior < current) :
    (repeatedSource location replace ideograph mark prior current).1 = prior ↔
      (location = .line ∨ location = .note) ∧ replace = true ∧
      ideograph = true ∧ mark = true := by
  have different : current ≠ prior := Nat.ne_of_gt ordered
  cases location <;> simp [repeatedSource, different] <;> split <;> simp_all

/-- Changing the drawing never moves the editing cell to the preceding character. -/
theorem iteration_keeps_source (location : Position) (replace ideograph mark : Bool)
    (prior current : Nat) :
    (repeatedSource location replace ideograph mark prior current).2 = current := by
  rfl

/-- In the example from B.2 note 14, U+3005 starts at byte three. -/
private theorem iteration_head_iff_witness :
    (repeatedSource .line true true true 0 3).1 = 0 ↔
      (Position.line = .line ∨ Position.line = .note) ∧ true = true ∧
      true = true ∧ true = true :=
  iteration_head_iff .line true true true 0 3 (by decide)

/-- A new lane also retains the byte offset of the mark. -/
private theorem iteration_keeps_source_witness :
    (repeatedSource .note true true true 0 3).2 = 3 :=
  iteration_keeps_source .note true true true 0 3

/-- A candidate for the two lines inside one part of a warichu.
The paragraph break rules determine permission at the source boundary.
Both lengths include the space at interior boundaries only. -/
structure Division where
  /-- The first cluster on the second line. -/
  ordinal : Nat
  /-- Permission under the paragraph style. -/
  permitted : Bool
  /-- The advance of the first line. -/
  first : Nat
  /-- The advance of the second line. -/
  second : Nat

private def tier (d : Division) : Nat :=
  (if d.permitted then 0 else 2) + (if d.second ≤ d.first then 0 else 1)

private def gap (d : Division) : Nat :=
  d.first - d.second + (d.second - d.first)

/-- Section 3.4.2 compares the available divisions in source order.
The project keeps the earlier division on a tie. -/
def warichuSplit : Division → List Division → Division
  | first, [] => first
  | first, next :: rest =>
    let best := warichuSplit next rest
    if tier first < tier best ∨ (tier first = tier best ∧ gap first ≤ gap best)
    then first else best

/-- The exact midpoint can put a small kana at the head of the second line. -/
private theorem warichu_small_kana :
    (warichuSplit ⟨2, false, 1000, 1000⟩ [⟨3, true, 1500, 500⟩]).ordinal = 3 := by
  decide +kernel

/-- A warichu must use an available division even when no break meets every preference. -/
theorem warichu_member (first : Division) (rest : List Division) :
    warichuSplit first rest ∈ first :: rest := by
  induction rest generalizing first with
  | nil => simp [warichuSplit]
  | cons next rest ih =>
    rw [warichuSplit]
    split
    · exact List.mem_cons_self
    · exact List.mem_cons_of_mem first (ih next)

/-- Two prohibited boundaries still leave a choice from the supplied set. -/
private theorem warichu_member_witness :
    warichuSplit ⟨1, false, 1, 2⟩ [⟨2, false, 2, 1⟩] ∈
      [⟨1, false, 1, 2⟩, ⟨2, false, 2, 1⟩] :=
  warichu_member ⟨1, false, 1, 2⟩ [⟨2, false, 2, 1⟩]

/-- The chosen division has the lowest tier number and the smallest gap in that tier. -/
private theorem best_division (first : Division) (rest : List Division) (candidate : Division)
    (offered : candidate ∈ first :: rest) :
    tier (warichuSplit first rest) < tier candidate ∨
      (tier (warichuSplit first rest) = tier candidate ∧
        gap (warichuSplit first rest) ≤ gap candidate) := by
  induction rest generalizing first with
  | nil =>
    simp only [List.mem_singleton] at offered
    subst candidate
    simp [warichuSplit]
  | cons next rest ih =>
    rw [warichuSplit]
    rcases List.mem_cons.mp offered with equal | later
    · subst candidate
      split <;> omega
    · have bound := ih next later
      split <;> omega

/-- A permitted candidate outranks every prohibited candidate. -/
theorem warichu_permitted (first : Division) (rest : List Division) (candidate : Division)
    (offered : candidate ∈ first :: rest) (allowed : candidate.permitted = true) :
    (warichuSplit first rest).permitted = true := by
  have bound := best_division first rest candidate offered
  by_cases legal : (warichuSplit first rest).permitted = true
  · exact legal
  · unfold tier at bound
    rw [ite_eq_left allowed, ite_eq_right legal] at bound
    split at bound <;> split at bound <;> omega

/-- The only permitted break wins even if the second line is longer. -/
private theorem warichu_permitted_witness :
    (warichuSplit ⟨1, true, 1, 3⟩ [⟨2, false, 2, 2⟩]).permitted = true :=
  warichu_permitted ⟨1, true, 1, 3⟩ [⟨2, false, 2, 2⟩] ⟨1, true, 1, 3⟩
    List.mem_cons_self rfl

/-- Prefer a second line no longer than the first if a permitted break meets the condition. -/
theorem warichu_order (first : Division) (rest : List Division) (candidate : Division)
    (offered : candidate ∈ first :: rest) (allowed : candidate.permitted = true)
    (ordered : candidate.second ≤ candidate.first) :
    (warichuSplit first rest).second ≤ (warichuSplit first rest).first := by
  have legal := warichu_permitted first rest candidate offered allowed
  have bound := best_division first rest candidate offered
  by_cases ok : (warichuSplit first rest).second ≤ (warichuSplit first rest).first
  · exact ok
  · unfold tier at bound
    rw [ite_eq_left allowed, ite_eq_left ordered, ite_eq_left legal, ite_eq_right ok] at bound
    omega

/-- Two unequal divisions can place the excess on opposite sides. -/
private theorem warichu_order_witness :
    (warichuSplit ⟨1, true, 9, 11⟩ [⟨2, true, 13, 7⟩]).second ≤
      (warichuSplit ⟨1, true, 9, 11⟩ [⟨2, true, 13, 7⟩]).first :=
  warichu_order ⟨1, true, 9, 11⟩ [⟨2, true, 13, 7⟩] ⟨2, true, 13, 7⟩
    (List.mem_cons_of_mem _ List.mem_cons_self) rfl (by decide)

/-- Among permitted divisions with the second line no longer, choose the smallest gap. -/
theorem warichu_nearest (first : Division) (rest : List Division) (candidate : Division)
    (offered : candidate ∈ first :: rest) (allowed : candidate.permitted = true)
    (ordered : candidate.second ≤ candidate.first) :
    (warichuSplit first rest).first - (warichuSplit first rest).second ≤
      candidate.first - candidate.second := by
  have legal := warichu_permitted first rest candidate offered allowed
  have ok := warichu_order first rest candidate offered allowed ordered
  have bound := best_division first rest candidate offered
  unfold tier gap at bound
  rw [ite_eq_left allowed, ite_eq_left ordered, ite_eq_left legal, ite_eq_left ok] at bound
  omega

/-- The middle division is closest to equal lengths. -/
private theorem warichu_nearest_witness :
    (warichuSplit ⟨2, true, 10, 10⟩ [⟨3, true, 15, 5⟩]).first -
      (warichuSplit ⟨2, true, 10, 10⟩ [⟨3, true, 15, 5⟩]).second ≤ 15 - 5 :=
  warichu_nearest ⟨2, true, 10, 10⟩ [⟨3, true, 15, 5⟩] ⟨3, true, 15, 5⟩
    (List.mem_cons_of_mem _ List.mem_cons_self) rfl (by decide)

/-- Section 3.2.5 sets the run left to right inside a vertical line.
The block origin is the right edge.
The project gives the right margin the odd unit.
The line has grown to fit the run before placement. -/
def tcyEdge (line run through : Int) : Int :=
  -line + (line - run) / 2 + through

/-- With 267 spare units, the right edges of the two cells differ by 433 units. -/
private theorem tcy_odd_example :
    tcyEdge 1000 733 300 = -567 ∧ tcyEdge 1000 733 733 = -134 := by
  decide +kernel

/-- The two outside edges determine the margins uniquely.
They preserve the full width and give the right side at most one extra unit. -/
theorem tcy_center (line run left right : Int) (fits : run ≤ line) :
    (tcyEdge line run 0 = -line + left ∧ tcyEdge line run run = -right) ↔
      0 ≤ left ∧ left + run + right = line ∧ left ≤ right ∧ right ≤ left + 1 := by
  unfold tcyEdge
  omega

/-- The example leaves an odd surplus of 267 units. -/
private theorem tcy_center_witness :
    (tcyEdge 1000 733 0 = -1000 + 133 ∧ tcyEdge 1000 733 733 = -134) ↔
      (0 : Int) ≤ 133 ∧ (133 : Int) + 733 + 134 = 1000 ∧
        (133 : Int) ≤ 134 ∧ (134 : Int) ≤ 133 + 1 :=
  tcy_center 1000 733 133 134 (by decide)

/-- Adjacent cells share an edge and advance to the right. -/
theorem tcy_solid (line run used advance : Int) (width : 0 ≤ advance) :
    tcyEdge line run (used + advance) = tcyEdge line run used + advance ∧
      tcyEdge line run used ≤ tcyEdge line run (used + advance) := by
  unfold tcyEdge
  omega

/-- The second member advances by 433 units. -/
private theorem tcy_solid_witness :
    tcyEdge 1000 733 (300 + 433) = tcyEdge 1000 733 300 + 433 ∧
      tcyEdge 1000 733 300 ≤ tcyEdge 1000 733 (300 + 433) :=
  tcy_solid 1000 733 300 433 (by decide)

/-- A legal alternative excludes each position that the main text rules protect.
At the position in question Table 2 and C.3 supply the permission.
The Western case assumes that the word has no hyphenation point. -/
theorem warichu_prohibitions (first : Division) (rest : List Division) (candidate : Division)
    (offered : candidate ∈ first :: rest) (allowed : candidate.permitted = true)
    (level : Level) (matrix permit sameKind : Bool) (a b x y ordinal : Nat)
    (boundary : ∀ d ∈ first :: rest, d.ordinal = ordinal →
      d.permitted = (Jlreq.Appendix.tableTwo a b == .opportunity ||
        exception level matrix permit sameKind a b x y))
    (held : (a = 1 ∨ a = 28 ∨ b = 2 ∨ b = 6 ∨ b = 7 ∨ b = 29) ∨ (a = 27 ∧ b = 27)) :
    (warichuSplit first rest).ordinal ≠ ordinal := by
  intro chosen
  have selection := warichu_permitted first rest candidate offered allowed
  rw [boundary _ (warichu_member first rest) chosen] at selection
  rcases held with common | ⟨rfl, rfl⟩
  · have blocked : (Jlreq.Appendix.tableTwo a b == .opportunity) = false := by
      unfold Jlreq.Appendix.tableTwo
      split
      · rfl
      · rcases common with h | h | h | h | h | h <;>
          simp [Jlreq.Appendix.cannotEnd, Jlreq.Appendix.cannotStart, h] <;> rfl
    rw [blocked, common_priority level matrix permit sameKind a b x y common] at selection
    contradiction
  · obtain ⟨joined, fixed⟩ := western_word level matrix permit sameKind x y
    rw [joined, fixed] at selection
    contradiction

/-- A break after the opening bracket would halve the difference in length. -/
private theorem warichu_prohibitions_witness :
    (warichuSplit ⟨1, true, 250, 750⟩ [⟨2, false, 750, 500⟩]).ordinal ≠ 2 :=
  warichu_prohibitions ⟨1, true, 250, 750⟩ [⟨2, false, 750, 500⟩]
    ⟨1, true, 250, 750⟩ List.mem_cons_self rfl .veryLoose true false false 1 15 0x3008 0x3042 2
    (by
      intro d member here
      simp only [List.mem_cons, List.not_mem_nil, or_false] at member
      rcases member with rfl | rfl
      · contradiction
      · rfl)
    (Or.inl (Or.inl rfl))

/-- The remaining stops follow line order.
The English text for Figure 167 places the stop after the preceding string.
The project skips a position equal to the cursor. -/
def nextTab (cursor : Int) : List Int → Option Nat
  | [] => none
  | pos :: rest =>
    if cursor < pos then some 0 else (nextTab cursor rest).map Nat.succ

/-- The cursor precedes the chosen stop and reaches or passes every earlier stop. -/
theorem tab_first (cursor : Int) (unused : List Int) (index : Nat) :
    nextTab cursor unused = some index ↔
      (∃ pos, unused[index]? = some pos ∧ cursor < pos) ∧
      (unused.take index).all (fun past => decide (past ≤ cursor)) = true := by
  induction unused generalizing index with
  | nil => simp [nextTab]
  | cons p rest ih =>
    cases index with
    | zero => simp [nextTab]
    | succ i =>
      by_cases ahead : cursor < p
      · simp [-List.all_eq_true, nextTab, ahead, Int.not_le.mpr ahead]
      · simp [-List.all_eq_true, nextTab, ahead, Int.le_of_not_gt ahead, ← ih]

/-- The selector skips an unused stop at the cursor. -/
private theorem tab_first_witness :
    nextTab 500 [499, 500, 501, 750] = some 2 ↔
      (∃ pos, ([499, 500, 501, 750] : List Int)[2]? = some pos ∧ 500 < pos) ∧
      (([499, 500, 501, 750] : List Int).take 2).all (fun past => decide (past ≤ 500)) = true :=
  tab_first 500 [499, 500, 501, 750] 2

/-- Figure 169 has no corresponding stop exactly when no unused position lies ahead. -/
theorem tab_exhausted (cursor : Int) (unused : List Int) :
    nextTab cursor unused = none ↔ unused.all (fun pos => decide (pos ≤ cursor)) = true := by
  induction unused with
  | nil => simp [nextTab]
  | cons p rest ih =>
    by_cases ahead : cursor < p
    · simp [-List.all_eq_true, nextTab, ahead, Int.not_le.mpr ahead]
    · simp [-List.all_eq_true, nextTab, ahead, Int.le_of_not_gt ahead, ih]

/-- The only tab position lies inside the indentation. -/
private theorem tab_exhausted_witness :
    nextTab 500 [499] = none ↔
      ([499] : List Int).all (fun pos => decide (pos ≤ 500)) = true :=
  tab_exhausted 500 [499]

/-- Figure 169 moves the target to the next line.
The project places the break before the sign when the source and its constructs permit it. -/
def tabRestart (start sign : Nat) (canBreak : Bool) (cursor : Int) (unused : List Int) : Bool :=
  match nextTab cursor unused with
  | some _ => false
  | none => decide (start < sign) && canBreak

/-- A zero advance preserves the source boundary.
At the start of a line no earlier text can end the line. -/
theorem tab_restart (start sign : Nat) (canBreak : Bool) (cursor : Int) (unused : List Int) :
    tabRestart start sign canBreak cursor unused = true ↔
      start < sign ∧ canBreak = true ∧ unused.all (fun pos => decide (pos ≤ cursor)) = true := by
  rw [← tab_exhausted]
  unfold tabRestart
  cases nextTab cursor unused <;> simp

/-- The zero-width character precedes the sign even though both start at 500. -/
private theorem tab_restart_witness :
    tabRestart 0 1 true 500 [499] = true ↔
      (0 : Nat) < 1 ∧ true = true ∧ ([499] : List Int).all (fun pos => decide (pos ≤ 500)) = true :=
  tab_restart 0 1 true 500 [499]

/-- Greatest exclusive end among lanes starting in a scanned prefix of the line. -/
def laneReach (initial : Nat) (ends : List Nat) : Nat :=
  ends.foldl max initial

/-- Under the line correspondence decision a sign is exposed exactly after all started lanes end. -/
theorem exposed_sign (initial ordinal : Nat) (ends : List Nat) :
    laneReach initial ends ≤ ordinal ↔
      initial ≤ ordinal ∧ ends.all (fun stop => decide (stop ≤ ordinal)) = true := by
  induction ends generalizing initial with
  | nil => simp [laneReach]
  | cons stop rest ih =>
    change laneReach (max initial stop) rest ≤ ordinal ↔ _
    rw [ih]
    simp [Nat.max_le, and_assoc]

/-- The sign immediately following two nested lanes consumes a stop. -/
private theorem exposed_sign_witness :
    laneReach 0 [3, 2, 0, 0] ≤ 3 ↔
      0 ≤ 3 ∧ [3, 2, 0, 0].all (fun stop => decide (stop ≤ 3)) = true :=
  exposed_sign 0 3 [3, 2, 0, 0]

/-- One remaining lane suppresses a stop even after an inner lane ends. -/
theorem held_sign (initial ordinal stop : Nat) (ends : List Nat) (found : stop ∈ ends)
    (held : ordinal < stop) : ordinal < laneReach initial ends := by
  apply Nat.lt_of_not_ge
  intro exposed
  have all := ((exposed_sign initial ordinal ends).mp exposed).2
  have tooLate := of_decide_eq_true (List.all_eq_true.mp all stop found)
  exact Nat.not_le_of_gt held tooLate

/-- A tab at ordinal two remains inside the outer lane. -/
private theorem held_sign_witness : 2 < laneReach 0 [3, 2, 0] :=
  held_sign 0 2 3 [3, 2, 0] (by decide) (by decide)

/-- The five ordered pairs listed in C.2 note 5.
The class table assigns EM DASH to U+2014. -/
def joinedMarks (x y : Nat) : Bool :=
  [(0x2014, 0x2014), (0x2026, 0x2026), (0x2025, 0x2025),
   (0x3033, 0x3035), (0x3034, 0x3035)].contains (x, y)

/-- Under the family interpretation the three parts of a vertical kana repeat mark have one kind.
Zero denotes a missing key among the six members of cl-08. -/
def markKind (family : Bool) (x y : Nat) : Bool :=
  let marks := [0x3033, 0x3034, 0x3035]
  (x != 0 && x == y) || (family && marks.contains x && marks.contains y)

/-- The C.2 occurrences below have no iteration mark and only the right member can be a small kana.
The direct C.3 permission precedes substitution and the Table 2 lookup.
The two class arguments already reflect any enclosing construct. -/
def occurrenceBreak (level : Level) (matrix family grouped quantity : Bool)
    (a b x y : Nat) (hiragana : Bool) : Bool :=
  if protectedPair a b then false
  else if exception level matrix false (markKind family x y) a b x y then true
  else
    let before := breakClass level matrix .prohibited a x false
    let after := breakClass level matrix .prohibited b y hiragana
    let cell := Jlreq.Appendix.tableTwo before after
    if cell = .joined then false
    else match before, after with
    | 8, 8 => !joinedMarks x y
    | 24, 27 => grouped
    | 27, 13 => !quantity && !decide (0x30 ≤ x ∧ x < 0x3A)
    | _, _ => decide (cell = .opportunity)

/-- A prolonged sound mark following an ideograph may begin a line at every level except the strictest.
The substitution method consults the katakana column. -/
theorem prolonged_head (level : Level) (matrix : Bool) (key : Nat) :
    occurrenceBreak level matrix false false false 19 10 0 key false = decide (level ≠ .veryStrict) ∧
    breakClass level false .prohibited 10 key false = (if level = .veryStrict then 10 else 16) := by
  cases level <;> cases matrix <;> constructor <;> rfl

/-- A loose line can start with a prolonged sound mark. -/
private theorem prolonged_head_witness :
    occurrenceBreak .loose false false false false 19 10 0 0x30FC false = true ∧
    breakClass .loose false .prohibited 10 0x30FC false = 16 :=
  prolonged_head .loose false 0x30FC

/-- The selected kana column follows the script while the strictest level keeps the prohibition. -/
theorem kana_head (level : Level) (matrix hiragana : Bool) (key : Nat) :
    occurrenceBreak level matrix false false false 19 11 0 key hiragana = decide (level ≠ .veryStrict) ∧
    breakClass level false .prohibited 11 key hiragana =
      (if level = .veryStrict then 11 else if hiragana then 15 else 16) := by
  cases level <;> cases matrix <;> cases hiragana <;> constructor <;> rfl

/-- A small hiragana is permitted on the ordinary strict setting. -/
private theorem kana_head_witness :
    occurrenceBreak .strict false false false false 19 11 0 0x3041 true = true ∧
    breakClass .strict false .prohibited 11 0x3041 true = 15 :=
  kana_head .strict false true 0x3041

/-- At a wrap the explicit ideographic space realizes the local em exactly when it fits.
The following line never inherits any of it. -/
theorem explicit_em (em measure occupied : Nat) (positive : 0 < em) :
    (sentenceEnd em measure occupied).2 = 0 ∧
    ((sentenceEnd em measure occupied).1 = em ↔ occupied + em ≤ measure) ∧
    ((sentenceEnd em measure occupied).1 = 0 ↔ measure < occupied + em) := by
  unfold sentenceEnd
  split <;> simp_all <;> omega

/-- An ideographic space exactly consumes the final 999 units. -/
private theorem explicit_em_witness :
    (sentenceEnd 999 12987 11988).2 = 0 ∧
    ((sentenceEnd 999 12987 11988).1 = 999 ↔ 11988 + 999 ≤ 12987) ∧
    ((sentenceEnd 999 12987 11988).1 = 0 ↔ 12987 < 11988 + 999) :=
  explicit_em 999 12987 11988 (by decide)

/-- With no list relaxation, a pair stays joined exactly in the five ordered cases.
Reversing the two parts of a repeat mark is a different pair. -/
theorem inseparable_cases (matrix family : Bool) (x y : Nat) :
    occurrenceBreak .strict matrix family false false 8 8 x y false = false ↔
      (x = 0x2014 ∧ y = 0x2014) ∨ (x = 0x2026 ∧ y = 0x2026) ∨ (x = 0x2025 ∧ y = 0x2025) ∨
        (x = 0x3033 ∨ x = 0x3034) ∧ y = 0x3035 := by
  have raw : occurrenceBreak .strict matrix family false false 8 8 x y false = !joinedMarks x y := by
    cases matrix <;> rfl
  rw [raw]
  simp [joinedMarks]
  grind

/-- The voiced upper part is followed by the lower part. -/
private theorem inseparable_cases_witness :
    occurrenceBreak .strict false true false false 8 8 0x3034 0x3035 false = false ↔
      (0x3034 = 0x2014 ∧ 0x3035 = 0x2014) ∨ (0x3034 = 0x2026 ∧ 0x3035 = 0x2026) ∨
      (0x3034 = 0x2025 ∧ 0x3035 = 0x2025) ∨ (0x3034 = 0x3033 ∨ 0x3034 = 0x3034) ∧ 0x3035 = 0x3035 :=
  inseparable_cases false true 0x3034 0x3035

/-- At the ordinary levels the grouped numeral and postfix stay together.
Loose practice singles out the two widths of PERCENT SIGN.
Very loose practice admits the entire postfix class. -/
theorem grouped_postfix (level : Level) (matrix : Bool) (x y : Nat) :
    occurrenceBreak level matrix false false false 24 13 x y false =
      (decide (level = .veryLoose) || (decide (level = .loose) && (decide (y = 0x25) || decide (y = 0xFF05)))) := by
  cases level <;> cases matrix <;> simp [occurrenceBreak, exception, listed, protectedPair,
    Jlreq.Appendix.cannotEnd, breakClass, show Jlreq.Appendix.tableTwo 24 13 = .joined by decide]

/-- The fullwidth sign is a percent sign for the loose list. -/
private theorem grouped_postfix_witness :
    occurrenceBreak .loose true false false false 24 13 49 0xFF05 false = true :=
  grouped_postfix .loose true 49 0xFF05

/-- Only the declared break option decides the cl-24 to cl-27 boundary. -/
theorem grouped_western (level : Level) (matrix grouped : Bool) (x y : Nat) :
    occurrenceBreak level matrix false grouped false 24 27 x y false = grouped := by
  cases level <;> cases matrix <;> rfl

/-- A grouped digit and a Western letter may be kept together. -/
private theorem grouped_western_witness :
    occurrenceBreak .strict false false false false 24 27 49 65 false = false :=
  grouped_western .strict false false 49 65

/-- A quantity symbol or a decimal digit joins a Western occurrence to a postfix.
The direct C.3 permission, if present, precedes the exception in C.2 note 11. -/
theorem western_postfix (level : Level) (matrix quantity : Bool) (x y : Nat) :
    occurrenceBreak level matrix false false quantity 27 13 x y false = true ↔
      level = .veryLoose ∨ (level = .loose ∧ (y = 0x25 ∨ y = 0xFF05)) ∨
        quantity = false ∧ (x < 0x30 ∨ 0x39 < x) := by
  cases level <;> cases matrix <;> simp [occurrenceBreak, exception, listed, protectedPair,
    Jlreq.Appendix.cannotEnd, breakClass, show Jlreq.Appendix.tableTwo 27 13 = .opportunity by decide] <;> grind

/-- A letter declared as a quantity symbol has no default break before the postfix. -/
private theorem western_postfix_witness :
    occurrenceBreak .strict false false false true 27 13 65 0xFF05 false = true ↔
      Level.strict = .veryLoose ∨ (Level.strict = .loose ∧ (0xFF05 = 0x25 ∨ 0xFF05 = 0xFF05)) ∨
        true = false ∧ (65 < 0x30 ∨ 0x39 < 65) :=
  western_postfix .strict false true 65 0xFF05

/-- Only the loosest list uses the family choice.
The loose list separates two ellipses or two leaders but keeps the dash pair joined. -/
theorem relaxed_marks (level : Level) (matrix family : Bool) (x y : Nat) :
    occurrenceBreak level matrix family false false 8 8 x y false = true ↔
      joinedMarks x y = false ∨
      (level = .loose ∧ x = y ∧ (x = 0x2025 ∨ x = 0x2026)) ∨
      (level = .veryLoose ∧ ((x ≠ 0 ∧ x = y) ∨
        (family = true ∧ x ∈ [0x3033, 0x3034, 0x3035] ∧ y ∈ [0x3033, 0x3034, 0x3035]))) := by
  cases level <;> cases matrix <;>
    simp [occurrenceBreak, exception, protectedPair, Jlreq.Appendix.cannotEnd, listed,
      breakClass, markKind, show Jlreq.Appendix.tableTwo 8 8 = .opportunity by decide] <;> grind

/-- The two halves are different members and can still form a single kind. -/
private theorem relaxed_marks_witness :
    occurrenceBreak .veryLoose true true false false 8 8 0x3033 0x3035 false = true ↔
      joinedMarks 0x3033 0x3035 = false ∨
      (Level.veryLoose = .loose ∧ 0x3033 = 0x3035 ∧ (0x3033 = 0x2025 ∨ 0x3033 = 0x2026)) ∨
      (Level.veryLoose = .veryLoose ∧ ((0x3033 ≠ 0 ∧ 0x3033 = 0x3035) ∨
        (true = true ∧ 0x3033 ∈ [0x3033, 0x3034, 0x3035] ∧ 0x3035 ∈ [0x3033, 0x3034, 0x3035]))) :=
  relaxed_marks .veryLoose true true 0x3033 0x3035

end Jlreq.LineComposition
