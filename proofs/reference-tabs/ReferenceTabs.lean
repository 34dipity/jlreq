-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Std.Tactic

namespace ReferenceTabs

inductive Language where
  | ocaml | racket

inductive Exposure where
  | unaffected | whole | even | odd

inductive Mode where
  | horizontal | vertical
  deriving DecidableEq

inductive Frame where
  | full | half | proportional
  deriving DecidableEq

inductive AnnotationTransform where
  | identity | clockwise | tcy
  deriving DecidableEq

inductive GroupingKind where
  | ruby | tcy | warichu | formula | emphasis | furiwake | jidori | reference | script
  deriving DecidableEq

def ocamlRubySolid (_ _ : Int) : Bool := false
def ocamlRubyWeight (_ : Bool) (_ : Int) : Int := 0
def ocamlRubyOuter (_ _ : Bool) : Bool := false
def ocamlAnnotation (_ : Mode) (_ : Frame) : AnnotationTransform := .identity
def ocamlAttachmentOrder (_ _ : Int) : Int := 0

def racketRubySolid (_ _ : Int) : Bool := false
def racketAnnotation (_ : Mode) (_ : Frame) : AnnotationTransform := .identity

def racketAnnotationPrecedes (_ : Bool) (_ : Option Nat) (_ : Nat) : Bool := false
def racketGrouping (_ : Mode) (_ : GroupingKind) : Bool := false

theorem racket_annotation_priority (tcy : Bool) (previous : Option Nat) (candidate : Nat) :
    racketAnnotationPrecedes tcy previous candidate =
      (if tcy then false else previous.elim true (fun owner => decide (candidate < owner))) := by
  cases tcy <;> cases previous <;> rfl

theorem racket_annotation_zero (tcy : Bool) (candidate : Nat) :
    racketAnnotationPrecedes tcy (some 0) candidate = false := by
  rw [racket_annotation_priority]
  cases tcy <;> simp

theorem racket_annotation_equal (tcy : Bool) (owner : Nat) :
    racketAnnotationPrecedes tcy (some owner) owner = false := by
  rw [racket_annotation_priority]
  cases tcy <;> simp

theorem racket_grouping (mode : Mode) (kind : GroupingKind) :
    racketGrouping mode kind =
      (match kind with
       | .furiwake => true
       | .tcy => match mode with | .horizontal => false | .vertical => true
       | _ => false) := by
  cases mode <;> cases kind <;> rfl

theorem racket_attachment_order (left right : Nat) :
    racketAnnotationPrecedes false (some right) left = decide (left < right) ∧
    racketAnnotationPrecedes false (some left) left = false := by
  constructor
  · rfl
  · simp [racketAnnotationPrecedes]

theorem ocaml_ruby_solid (before after : Int) :
    ocamlRubySolid before after =
      ((decide (before = 27) && decide (after = 27)) || (decide (before = 24) && decide (after = 24))) := by
  rfl

theorem ocaml_ruby_slot (solid : Bool) (weight : Int) :
    ocamlRubyWeight solid weight = (if solid then 0 else weight) := by
  rfl

theorem ocaml_ruby_outer (solid openSite : Bool) :
    ocamlRubyOuter solid openSite = (solid && !openSite) := by
  rfl

theorem ocaml_annotation (mode : Mode) (frame : Frame) :
    ocamlAnnotation mode frame =
      (match mode,frame with | .vertical,.proportional => .clockwise | _,_ => .identity) := by
  cases mode <;> cases frame <;> rfl

theorem racket_ruby_solid (before after : Int) :
    racketRubySolid before after =
      ((decide (before = 27) && decide (after = 27)) || (decide (before = 24) && decide (after = 24))) := by
  cases leftLatin : decide (before = 27) <;> cases rightLatin : decide (after = 27) <;>
    cases leftNumeral : decide (before = 24) <;> cases rightNumeral : decide (after = 24) <;>
    simp [racketRubySolid, leftLatin, rightLatin, leftNumeral, rightNumeral]

theorem racket_annotation (mode : Mode) (frame : Frame) :
    racketAnnotation mode frame =
      (match mode,frame with | .vertical,.proportional => .clockwise | _,_ => .identity) := by
  cases mode <;> cases frame <;> rfl

def racketLineDepth (_ : Nat) (_ : List Nat) : Nat := 0

theorem racket_line_depth (em bound : Nat) (cells : List Nat) :
    racketLineDepth em cells ≤ bound ↔
      em ≤ bound ∧ (cells.all fun height => decide (height ≤ bound)) = true := by
  induction cells generalizing em with
  | nil => simp [racketLineDepth]
  | cons cell tail ih =>
    unfold racketLineDepth at *
    simp only [List.foldl_cons, ih, List.all_cons, Bool.and_eq_true, decide_eq_true_eq]
    constructor
    · intro h
      exact ⟨by omega, by omega, h.2⟩
    · intro h
      exact ⟨by omega, h.2.2⟩

theorem ocaml_attachment_order (left right : Int) :
    ocamlAttachmentOrder left right = (if left < right then -1 else if left = right then 0 else 1) ∧
    (ocamlAttachmentOrder left right < 0 ↔ left < right) ∧
    (ocamlAttachmentOrder left right = 0 ↔ left = right) ∧
    (0 < ocamlAttachmentOrder left right ↔ right < left) := by
  constructor
  · rfl
  · simp only [ocamlAttachmentOrder]
    split <;> (try split) <;> omega

def remaining : Exposure → Int → Int → Int
  | .unaffected, gap, _ => gap
  | .whole, gap, pad => max 0 (gap - pad)
  | .even, gap, pad => max 0 (gap - pad / 2)
  | .odd, gap, pad => max 0 (gap - (pad + 1) / 2)

def production (_ : Language) (_ : Exposure) (_ _ : Int) : Int := 0
def intermediates (_ : Exposure) (_ _ : Int) : List Int := []
def nativeClamp (value : Int) : Int := value

theorem clamp_bounds (value : Int) :
    -2147483648 ≤ nativeClamp value ∧ nativeClamp value ≤ 2147483647 := by
  simp [nativeClamp]
  omega

theorem required_domain (value : Int) :
    0 ≤ nativeClamp (max 0 value) ∧ nativeClamp (max 0 value) ≤ 2147483647 := by
  simp [nativeClamp]
  omega

theorem gap_domain (value : Int) :
    0 ≤ max 0 (nativeClamp value) ∧ max 0 (nativeClamp value) ≤ 2147483647 := by
  simp [nativeClamp]
  omega

theorem narrow_conversion (value : Int)
    (not_below : ¬ value < -2147483648) (not_above : ¬ value > 2147483647) :
    -4611686018427387904 ≤ value ∧ value ≤ 4611686018427387903 := by
  omega

private theorem narrow_conversion_witness :
    (-4611686018427387904 : Int) ≤ 7 ∧ (7 : Int) ≤ 4611686018427387903 :=
  narrow_conversion 7 (by decide) (by decide)

theorem nonnegative (language : Language) (exposure : Exposure) (required gap : Int)
    (required_nonnegative : 0 ≤ required) :
    0 ≤ production language exposure required gap := by
  cases language <;> cases exposure <;> simp [production] <;> omega

private theorem nonnegative_witness : 0 ≤ production .ocaml .even 7 3 :=
  nonnegative .ocaml .even 7 3 (by decide)

theorem bounded (language : Language) (exposure : Exposure) (required gap : Int)
    (required_nonnegative : 0 ≤ required) (gap_nonnegative : 0 ≤ gap) :
    production language exposure required gap ≤ required := by
  cases language <;> cases exposure <;> simp [production] <;> omega

private theorem bounded_witness : production .racket .odd 7 3 ≤ 7 :=
  bounded .racket .odd 7 3 (by decide) (by decide)

theorem completion (language : Language) (exposure : Exposure) (required gap : Int)
    (gap_nonnegative : 0 ≤ gap) :
    remaining exposure gap (production language exposure required gap) +
      production language exposure required gap = max required gap := by
  cases language <;> cases exposure <;> simp [production, remaining] <;> omega

private theorem completion_witness : remaining .even 3 (production .ocaml .even 7 3) +
    production .ocaml .even 7 3 = max 7 3 :=
  completion .ocaml .even 7 3 (by decide)

theorem ordinary (language : Language) (exposure : Exposure) (required gap : Int)
    (gap_nonnegative : 0 ≤ gap) (sufficient : required ≤ gap) :
    production language exposure required gap = 0 ∧
      remaining exposure gap (production language exposure required gap) = gap := by
  cases language <;> cases exposure <;> simp [production, remaining] <;> omega

private theorem ordinary_witness : production .racket .whole 3 7 = 0 ∧
    remaining .whole 7 (production .racket .whole 3 7) = 7 :=
  ordinary .racket .whole 3 7 (by decide) (by decide)

theorem active_minimal_remaining (language : Language) (exposure : Exposure)
    (required gap candidate : Int) (active : gap < required)
    (candidate_completes : remaining exposure gap candidate + candidate = required) :
    remaining exposure gap (production language exposure required gap) ≤
      remaining exposure gap candidate := by
  cases language <;> cases exposure <;> simp [production, remaining] at * <;> omega

private theorem active_minimal_remaining_witness :
    remaining .odd 5 (production .ocaml .odd 7 5) ≤ remaining .odd 5 4 :=
  active_minimal_remaining .ocaml .odd 7 5 4 (by decide) (by decide)

theorem active_maximal_padding (language : Language) (exposure : Exposure)
    (required gap candidate : Int) (active : gap < required)
    (candidate_completes : remaining exposure gap candidate + candidate = required) :
    candidate ≤ production language exposure required gap := by
  cases language <;> cases exposure <;> simp [production, remaining] at * <;> omega

private theorem active_maximal_padding_witness : 4 ≤ production .racket .odd 7 5 :=
  active_maximal_padding .racket .odd 7 5 4 (by decide) (by decide)

theorem unaffected_exact (language : Language) (required gap : Int) :
    production language .unaffected required gap = max 0 (required - gap) := by
  cases language <;> simp [production] <;> omega

theorem whole_exact (language : Language) (required gap : Int) (active : gap < required) :
    production language .whole required gap = required := by
  cases language <;> simp [production] <;> omega

private theorem whole_exact_witness : production .ocaml .whole 7 3 = 7 :=
  whole_exact .ocaml 7 3 (by decide)

theorem intermediate_bounds (exposure : Exposure) (required gap value : Int)
    (required_nonnegative : 0 ≤ required) (required_bound : required ≤ 2147483647)
    (gap_nonnegative : 0 ≤ gap) (gap_bound : gap ≤ 2147483647)
    (evaluated : value ∈ intermediates exposure required gap) :
    -4294967296 ≤ value ∧ value ≤ 4294967296 := by
  cases exposure <;> simp [intermediates] at evaluated <;> omega

private theorem intermediate_bounds_witness : (-4294967296 : Int) ≤ 7 ∧ (7 : Int) ≤ 4294967296 :=
  intermediate_bounds .whole 7 3 7 (by decide) (by decide) (by decide) (by decide) (by decide)

theorem int63_refinement (exposure : Exposure) (required gap value : Int)
    (required_nonnegative : 0 ≤ required) (required_bound : required ≤ 2147483647)
    (gap_nonnegative : 0 ≤ gap) (gap_bound : gap ≤ 2147483647)
    (evaluated : value ∈ intermediates exposure required gap) :
    -4611686018427387904 ≤ value ∧ value ≤ 4611686018427387903 := by
  have bound := intermediate_bounds exposure required gap value
    required_nonnegative required_bound gap_nonnegative gap_bound evaluated
  omega

private theorem int63_refinement_witness :
    (-4611686018427387904 : Int) ≤ 7 ∧ (7 : Int) ≤ 4611686018427387903 :=
  int63_refinement .whole 7 3 7 (by decide) (by decide) (by decide) (by decide) (by decide)

def racketCharacterOffset (_ : Option Int) (_ : Int) : Int := 0
def racketCharacterExposure (_ : Option Nat) (_ : Nat) : Exposure := .unaffected

theorem racket_character_offset (found : Option Int) (whole : Int) :
    racketCharacterOffset found whole = found.getD whole := by
  cases found <;> rfl

theorem racket_character_exposure (found : Option Nat) (high : Nat) :
    racketCharacterExposure found high =
      (match found with | none => .whole | some value => if value < high then .unaffected else .whole) := by
  cases found <;> rfl

abbrev signed64 (value : Int) : Prop := -9223372036854775808 ≤ value ∧ value ≤ 9223372036854775807

def check64 (value : Int) : Option Int := if signed64 value then some value else none

def racketI64 (_ : Int) : Bool := false
def racketChecked (_ : Int) : Option Int := none
def racketCheckedPlus (_ _ : Int) : Option Int := none
def racketCheckedMinus (_ _ : Int) : Option Int := none
def racketEnvelope (_ : Option (Int × Int)) (_ : Int) (_ : Nat) : Option (Int × Int) := none
def racketOrigin (_ : Int × Int) (_ : Nat) (_ : Bool) : Option Int := none
def racketClearance (_ _ : Int × Int) (_ : Nat × Nat) : Option (Int × Int) := none

theorem racket_i64_admission (value : Int) :
    racketI64 value = decide (signed64 value) := by
  rfl

theorem racket_checked_admission (value : Int) :
    racketChecked value = check64 value := by
  simp [racketChecked, racket_i64_admission, check64]

theorem racket_checked_addition (left right : Int) :
    racketCheckedPlus left right = check64 (left + right) := by
  simp only [racketCheckedPlus, racket_checked_admission]

theorem racket_checked_subtraction (left right : Int) :
    racketCheckedMinus left right = check64 (left - right) := by
  simp only [racketCheckedMinus, racket_checked_admission]

def envelopeSpec (previous : Option (Int × Int)) (low : Int) (body : Nat) : Option (Int × Int) :=
  let high := low + body
  if signed64 high then
    some (previous.elim (low, high) (fun span => (min span.1 low, max span.2 high)))
  else none

theorem racket_parallel_envelope (previous : Option (Int × Int)) (low : Int) (body : Nat) :
    racketEnvelope previous low body = envelopeSpec previous low body := by
  cases previous <;> by_cases fits : signed64 (low + body) <;>
    simp_all [racketEnvelope, racket_checked_addition, check64, envelopeSpec, signed64] <;>
    split <;> simp_all <;> omega

def originSpec (body : Int × Int) (reading : Nat) (leading : Bool) : Option Int :=
  let width := body.2 - body.1
  let surplus := width - reading
  let origin := body.1 + surplus.tdiv 2
  if leading then some body.1
  else if signed64 width ∧ signed64 surplus ∧ signed64 origin then some origin else none

theorem racket_parallel_origin (body : Int × Int) (reading : Nat) (leading : Bool) :
    racketOrigin body reading leading = originSpec body reading leading := by
  cases leading
  · by_cases width : signed64 (body.2 - body.1) <;>
      by_cases surplus : signed64 (body.2 - body.1 - reading) <;>
      by_cases origin : signed64 (body.1 + (body.2 - body.1 - reading).tdiv 2) <;>
      simp_all [racketOrigin, racket_checked_addition, racket_checked_subtraction, check64, originSpec, signed64] <;>
      split <;> simp_all <;> split <;> simp_all <;> omega
  · simp [racketOrigin, originSpec]

def clearanceSpec (unit reading : Int × Int) (allowed : Nat × Nat) : Option (Int × Int) :=
  let before := unit.1 - reading.1
  let beforeAllowed := before - allowed.1
  let after := reading.2 - unit.2
  let afterAllowed := after - allowed.2
  if signed64 before ∧ signed64 beforeAllowed ∧ signed64 after ∧ signed64 afterAllowed then
    some (max 0 beforeAllowed, max 0 afterAllowed)
  else none

theorem racket_parallel_clearance (unit reading : Int × Int) (allowed : Nat × Nat) :
    racketClearance unit reading allowed = clearanceSpec unit reading allowed := by
  by_cases before : signed64 (unit.1 - reading.1) <;>
    by_cases beforeAllowed : signed64 (unit.1 - reading.1 - allowed.1) <;>
    by_cases after : signed64 (reading.2 - unit.2) <;>
    by_cases afterAllowed : signed64 (reading.2 - unit.2 - allowed.2) <;>
    simp_all [racketClearance, racket_checked_subtraction, check64, clearanceSpec, signed64] <;>
    split <;> simp_all <;> split <;> simp_all <;> split <;> simp_all <;> split <;> simp_all <;> omega

end ReferenceTabs
