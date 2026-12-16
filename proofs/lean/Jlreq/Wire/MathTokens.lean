-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.Breaks

/-!
# Mathematical tokens at formula boundaries

Appendix A supplies the two eligible classes.
The construct decision uses the whole cluster and consults width mappings only for unlisted keys.
-/

namespace Jlreq.Wire

/-- A listing carries its complete scalar key and the class in the first column. -/
abbrev ClassRows := List (List Char × Nat)

/-- Both classes can license a break, independently of ordinary text classification. -/
def formulaClass (number : Nat) : Bool := number == 17 || number == 18

/-- The table reader checks the width of each key in the two mathematical classes. -/
def singleMathRows (rows : ClassRows) : Bool :=
  rows.all fun row => !formulaClass row.2 || row.1.length == 1

/-- Take all classes listed under the exact key. -/
def classNumbers (rows : ClassRows) (key : List Char) : List Nat :=
  (rows.filter fun row => row.1 == key).map Prod.snd

/-- A mathematical listing certifies that the entire key consists of one scalar. -/
theorem single_math_rows (rows : ClassRows) (checked : singleMathRows rows = true)
    (key : List Char) (found : (classNumbers rows key).any formulaClass = true) :
    key.length = 1 := by
  obtain ⟨number,mem,math⟩ := List.any_eq_true.mp found
  obtain ⟨row,kept,rfl⟩ := List.mem_map.mp mem
  obtain ⟨present,eq⟩ := List.mem_filter.mp kept
  have valid := List.all_eq_true.mp checked row present
  simpa [math,beq_iff_eq.mp eq] using valid

/-- A two-scalar key in another class is harmless. -/
private theorem single_math_rows_witness :
    ['+'].length = 1 :=
  single_math_rows [(['か','゚'],15),(['+'],18)] (by decide) ['+'] (by decide)

/-- The scalar lookup uses literal listings first, falling back only on an empty set. -/
def scalarListed (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (c : Char) (number : Nat) : Bool :=
  if number == 19 && ideograph c then true
  else
    let literal := classNumbers rows [c]
    if !literal.isEmpty then literal.any (fun n => n == number)
    else match width c with
    | none => false
    | some other => (classNumbers rows [other]).any (fun n => n == number)

/-- Resolve one key by the literal-first policy of the conformance decision. -/
def mathKey (rows : ClassRows) (width : Char → Option Char) (c : Char) : List Char :=
  if (classNumbers rows [c]).isEmpty then [(width c).getD c] else [c]

/-- Neither the ideograph fallback nor a second class can mask a listed math token. -/
theorem scalar_listed (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (c : Char) :
    (scalarListed rows width ideograph c 17 || scalarListed rows width ideograph c 18) =
      (classNumbers rows (mathKey rows width c)).any formulaClass := by
  have any (ns : List Nat) :
      (ns.any (fun n => n == 17) || ns.any (fun n => n == 18)) = ns.any formulaClass := by
    induction ns with
    | nil => rfl
    | cons n rest ih =>
      rw [List.any_cons,List.any_cons,List.any_cons,← ih,formulaClass]
      ac_rfl
  cases literal : classNumbers rows [c] with
  | nil =>
    cases h : width c <;> simp [scalarListed,literal,h,mathKey,any]
  | cons a rest => simp [scalarListed,literal,mathKey,← any]

/-- An explicit nonmath listing takes priority even if the width target is mathematical. -/
private theorem scalar_listed_witness :
    (scalarListed [(['＋'],19),(['+'],18)] (fun _ => some '+') (fun _ => false) '＋' 17 ||
     scalarListed [(['＋'],19),(['+'],18)] (fun _ => some '+') (fun _ => false) '＋' 18) =
      (classNumbers [(['＋'],19),(['+'],18)] (mathKey [(['＋'],19),(['+'],18)] (fun _ => some '+') '＋')).any
        formulaClass :=
  scalar_listed _ _ _ _

/-- A width decomposition table has only singleton sources and singleton targets. -/
def widthEntry (width : Char → Option Char) (key : List Char) : Option (List Char) :=
  match key with
  | [c] => (width c).map (fun other => [other])
  | _ => none

/-- Haskell consults the entire cluster as an exact map key.
Its width map also uses the entire cluster as a key. -/
def listedKey (rows : ClassRows) (width : Char → Option Char) (key : List Char) : List Char :=
  if !(classNumbers rows key).isEmpty then key else (widthEntry width key).getD key

/-- The key returned by the map lookup preserves the number of scalars. -/
theorem listed_key (rows : ClassRows) (width : Char → Option Char) (key : List Char) :
    (listedKey rows width key).length = key.length := by
  simp only [listedKey]
  split
  · rfl
  · match key with
    | [] => rfl
    | [_] => simp only [widthEntry]; cases width _ <;> rfl
    | _ :: _ :: _ => rfl

/-- The two-scalar input must not fold the first scalar in isolation. -/
private theorem listed_key_witness :
    (listedKey [] (fun _ => some '=') ['＝','x']).length = ['＝','x'].length :=
  listed_key _ _ _

/-- A literal class key takes precedence, even if the character also has a width mapping. -/
private theorem one_key (rows : ClassRows) (width : Char → Option Char) (c : Char) :
    listedKey rows width [c] = mathKey rows width c := by
  cases h : width c <;> cases l : (classNumbers rows [c]).isEmpty <;>
    simp [listedKey,mathKey,widthEntry,h,l]

/-- The Haskell comprehension sorts the selected class numbers and returns the first. -/
def selectedMathClass (rows : ClassRows) (width : Char → Option Char) (key : List Char) : Option Nat :=
  (sortedOffsets ((classNumbers rows (listedKey rows width key)).filter formulaClass)).head?

/-- Sorting and repeated listings do not affect the existence of an eligible class. -/
theorem selected_math_class (rows : ClassRows) (width : Char → Option Char) (key : List Char) :
    (selectedMathClass rows width key).isSome =
      (classNumbers rows (listedKey rows width key)).any formulaClass := by
  let listed := classNumbers rows (listedKey rows width key)
  have ordered : (sortedOffsets (listed.filter formulaClass)).length = (listed.filter formulaClass).length :=
    (List.mergeSort_perm _ _).length_eq
  change (sortedOffsets (listed.filter formulaClass)).head?.isSome = listed.any formulaClass
  cases h : sortedOffsets (listed.filter formulaClass) with
  | nil =>
    rw [h] at ordered
    have none := List.length_eq_zero_iff.mp ordered.symm
    exact (List.any_eq_false.mpr (fun n member => by
      intro chosen
      have inList := List.mem_filter.mpr ⟨member,chosen⟩
      rw [none] at inList
      contradiction)).symm
  | cons n rest =>
    have perm : (n :: rest).Perm (listed.filter formulaClass) := by
      rw [← h]
      exact List.mergeSort_perm _ _
    have keep := perm.mem_iff.mp (List.mem_cons_self (a := n) (l := rest))
    exact (List.any_eq_true.mpr ⟨n,List.mem_filter.mp keep⟩).symm

/-- A key can carry a nonmath class before a math class. -/
private theorem selected_math_class_witness :
    (selectedMathClass [(['='],19),(['='],17)] (fun _ => none) ['=']).isSome =
      (classNumbers [(['='],19),(['='],17)] (listedKey [(['='],19),(['='],17)] (fun _ => none) ['='])).any
        formulaClass :=
  selected_math_class _ _ _

/-- Racket adds an implicit ideograph only when its explicit class is absent. -/
def racketListings (rows : ClassRows) (ideograph : Char → Bool) (key : List Char) : List Nat :=
  let numbers := classNumbers rows key
  match key with
  | [c] => if ideograph c && !numbers.contains 19 then numbers ++ [19] else numbers
  | _ => numbers

/-- A supplemental ideograph never supplies a mathematical class. -/
theorem racket_listings (rows : ClassRows) (ideograph : Char → Bool) (key : List Char) :
    (racketListings rows ideograph key).any formulaClass = (classNumbers rows key).any formulaClass := by
  match key with
  | [] => rfl
  | _ :: _ :: _ => rfl
  | [c] =>
    simp only [racketListings]
    split
    · rw [List.any_append]
      rw [show [19].any formulaClass = false by decide,Bool.or_false]
    · rfl

/-- An ideograph without an explicit listing still has no math class. -/
private theorem racket_listings_witness :
    (racketListings [] (fun _ => true) ['字']).any formulaClass = (classNumbers [] ['字']).any formulaClass :=
  racket_listings _ _ _

/-- Racket folds the scalars of an unlisted key only after the length check. -/
def racketMathKey (rows : ClassRows) (width : Char → Option Char) (key : List Char) : List Char :=
  if !(classNumbers rows key).isEmpty then key else key.map fun c => (width c).getD c

/-- Racket's first matching number gives the same presence test as inspecting every entry. -/
private theorem first_math (numbers : List Nat) :
    (numbers.find? formulaClass).isSome = numbers.any formulaClass := by
  induction numbers with
  | nil => rfl
  | cons n rest ih =>
    cases h : formulaClass n <;> simp [List.find?,h,ih]

/-- The checked single scalar has the same key in both width maps. -/
theorem racket_math_key (rows : ClassRows) (width : Char → Option Char) (c : Char) :
    racketMathKey rows width [c] = mathKey rows width c := by
  cases h : (classNumbers rows [c]).isEmpty <;> simp [racketMathKey,mathKey,h]

/-- A width fold supplies a previously absent key. -/
private theorem racket_math_key_witness :
    racketMathKey [(['+'],18)] (fun _ => some '+') ['＋'] =
      mathKey [(['+'],18)] (fun _ => some '+') '＋' :=
  racket_math_key _ _ _

/-- The Haskell map can admit only singleton clusters, including after a width substitution. -/
theorem selected_singleton (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (key : List Char)
    (found : (selectedMathClass rows width key).isSome = true) : key.length = 1 := by
  rw [selected_math_class] at found
  rw [← listed_key rows width key]
  exact single_math_rows rows checked _ found

/-- A full-width plus sign has a one-scalar width mapping. -/
private theorem selected_singleton_witness :
    ['＋'].length = 1 :=
  selected_singleton [(['+'],18)] (by decide) (fun _ => some '+') ['＋'] (by rw [selected_math_class]; decide +kernel)

/-- Evaluate the classification used only for deciding whether a formula break is permitted. -/
def mathToken (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (text : List Char) : Bool :=
  match reader with
  | .rust | .ocaml =>
    match text with
    | [c] => scalarListed rows width ideograph c 17 || scalarListed rows width ideograph c 18
    | _ => false
  | .haskell => (selectedMathClass rows width text).isSome
  | .racket =>
    let key := racketMathKey rows width text
    text.length == 1 && ((racketListings rows ideograph key).find? formulaClass).isSome
  | .spec =>
    match text with
    | [c] => (classNumbers rows (mathKey rows width c)).any formulaClass
    | _ => false

/-- Literal lookup, singleton width folding and the two allowed classes determine all four answers. -/
theorem math_token (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (text : List Char) :
    mathToken reader rows width ideograph text = mathToken .spec rows width ideograph text := by
  have rejected (key : List Char) (multi : key.length ≠ 1) :
      (selectedMathClass rows width key).isSome = false :=
    Bool.eq_false_iff.mpr (fun h => multi (selected_singleton rows checked width key h))
  match text with
  | [] => cases reader <;> first | rfl | exact rejected [] (by decide)
  | a :: b :: rest => cases reader <;> first | rfl | exact rejected (a :: b :: rest) (by simp)
  | [c] =>
    cases reader with
    | spec => rfl
    | rust | ocaml => exact scalar_listed rows width ideograph c
    | haskell => simp only [mathToken,selected_math_class,one_key]
    | racket => simp [mathToken,first_math,racket_listings,racket_math_key]

/-- A width mapping must not discard a combining mark. -/
private theorem math_token_witness :
    mathToken .haskell [(['+'],18)] (fun _ => some '+') (fun _ => false) ['＋','̀'] =
      mathToken .spec [(['+'],18)] (fun _ => some '+') (fun _ => false) ['＋','̀'] :=
  math_token .haskell [(['+'],18)] (by decide) _ _ _

/-- Exercise both mathematical classes, the direct-listing exception and an absent scalar. -/
private theorem math_token_examples :
    let rows := [(['='],17),(['+'],18),(['＋'],19)]
    let width := fun c => if c == '＝' then some '=' else if c == '＋' then some '+' else none
    let token := mathToken .spec rows width (fun _ => false)
    token ['＝'] = true ∧ token ['+'] = true ∧ token ['＋'] = false ∧
      token ['x'] = false ∧ token [] = false ∧ token ['=','x'] = false := by decide +kernel

/-- The same Appendix A rows supply both the pair boundary test and the math classification. -/
def appendixPairs (rows : ClassRows) : List (Nat × Nat) :=
  rows.filterMap fun row => match row.1 with
    | [a,b] => some (a.toNat,b.toNat)
    | _ => none

/-- Supply each reader's classification to its own paragraph refusal algorithm. -/
def classifiedRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (reply : String → Nat → String) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  refusalRun reader (appendixPairs rows) (mathToken reader rows width ideograph) reply next

/-- Even different implicit ideograph classifications leave the refusal decision unchanged. -/
theorem classified_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (reply : String → Nat → String) (next : StyledContent) (chunks parts : List (List UInt8))
    (bytes : chunks.flatten = parts.flatten) :
    classifiedRun reader rows width ideograph reply next chunks =
      classifiedRun .spec rows width (fun _ => false) reply next parts := by
  have same : mathToken reader rows width ideograph = mathToken .spec rows width (fun _ => false) :=
    funext (fun key => math_token reader rows checked width ideograph key)
  rw [classifiedRun,same,classifiedRun,refusal_run reader _ _ _ _ chunks parts bytes]

/-- A measured expression uses the full-width counterpart of an explicit equal sign. -/
private def fullWidthEquation : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/1\",\"id\":\"p\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"source\":\"x＝y\",\"frame\":\"proportional\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,1],\"advance\":8},{\"range\":[1,4],\"advance\":8},{\"range\":[4,5],\"advance\":8}],\"constructs\":[{\"kind\":\"formula\",\"range\":[0,5]}],\"breaks\":[{\"kind\":\"allowed\",\"offset\":4},{\"kind\":\"mandatory\",\"offset\":1}],\"line_extent\":96,\"writing_mode\":\"horizontal-tb\"}}\n".toUTF8.data.toList

/-- Only the folded key has a listing in this example. -/
private theorem classified_run_witness :
    classifiedRun .rust [(['='],17)] (fun _ => some '=') (fun _ => true)
      (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation,[]] =
    classifiedRun .spec [(['='],17)] (fun _ => some '=') (fun _ => false)
      (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation] :=
  classified_run .rust [(['='],17)] (by decide) _ _ _ _ [fullWidthEquation,[]] [fullWidthEquation] (by simp)

/-- Every pair agrees through classification and refusal for a common continuation and reply writer. -/
theorem classified_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (reply : String → Nat → String)
    (next : StyledContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (classifiedRun .rust rows width ideograph reply next r)
      (classifiedRun .haskell rows width ideograph reply next h)
      (classifiedRun .ocaml rows width ideograph reply next o)
      (classifiedRun .racket rows width ideograph reply next k) := by
  rw [classified_run .rust rows checked _ _ _ _ r r rfl,classified_run .haskell rows checked _ _ _ _ h r hsBytes.symm,
    classified_run .ocaml rows checked _ _ _ _ o r mlBytes.symm,classified_run .racket rows checked _ _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The same formula spans different chunks in the four readers. -/
private theorem classified_pairs_witness :
    sixTranscripts (classifiedRun .rust [(['='],17)] (fun _ => some '=') (fun _ => false)
        (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation])
      (classifiedRun .haskell [(['='],17)] (fun _ => some '=') (fun _ => false)
        (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation.take 107,fullWidthEquation.drop 107])
      (classifiedRun .ocaml [(['='],17)] (fun _ => some '=') (fun _ => false)
        (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation,[]])
      (classifiedRun .racket [(['='],17)] (fun _ => some '=') (fun _ => false)
        (fun _ => toString) (fun _ => blockMarker) [[],fullWidthEquation]) :=
  classified_pairs [(['='],17)] (by decide) (fun _ => some '=') (fun _ => false) (fun _ => toString)
    (fun _ => blockMarker) [fullWidthEquation] [fullWidthEquation.take 107,fullWidthEquation.drop 107]
    [fullWidthEquation,[]] [[],fullWidthEquation] (by simp) (by simp) (by simp)

end Jlreq.Wire
