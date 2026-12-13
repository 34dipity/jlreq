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
private def listed (level : Level) (matrix permit : Bool) (c key : Nat) : Bool :=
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

end Jlreq.LineComposition
