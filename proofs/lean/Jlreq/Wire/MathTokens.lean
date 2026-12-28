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

/-- The bytes before the full-width equals sign. -/
private def fullWidthEquationPrefix : String :=
  "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"id\":\"p\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"source\":\"x"

/-- Split the input after the first byte of the scalar. -/
private def fullWidthEquationCut : Nat := fullWidthEquationPrefix.utf8ByteSize + 1

/-- A measured expression uses the full-width counterpart of an explicit equal sign. -/
private def fullWidthEquation : List UInt8 :=
  (fullWidthEquationPrefix ++ "＝y\",\"frame\":\"proportional\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,1],\"advance\":8},{\"range\":[1,4],\"advance\":8},{\"range\":[4,5],\"advance\":8}],\"constructs\":[{\"kind\":\"formula\",\"range\":[0,5]}],\"breaks\":[{\"kind\":\"allowed\",\"offset\":4},{\"kind\":\"mandatory\",\"offset\":1}],\"line_extent\":96,\"writing_mode\":\"horizontal-tb\"}}\n").toUTF8.data.toList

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
        (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation.take fullWidthEquationCut,fullWidthEquation.drop fullWidthEquationCut])
      (classifiedRun .ocaml [(['='],17)] (fun _ => some '=') (fun _ => false)
        (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation,[]])
      (classifiedRun .racket [(['='],17)] (fun _ => some '=') (fun _ => false)
        (fun _ => toString) (fun _ => blockMarker) [[],fullWidthEquation]) :=
  classified_pairs [(['='],17)] (by decide) (fun _ => some '=') (fun _ => false) (fun _ => toString)
    (fun _ => blockMarker) [fullWidthEquation] [fullWidthEquation.take fullWidthEquationCut,fullWidthEquation.drop fullWidthEquationCut]
    [fullWidthEquation,[]] [[],fullWidthEquation] (by simp) (by simp) (by simp)

/-- A tab observed in a measured piece was present in the original byte array. -/
theorem tab_source (source : List Char) (span : Nat × Nat)
    (sign : clusterPiece source span = [Char.ofNat 9]) :
    (9 : UInt8) ∈ source.utf8Encode.data.toList := by
  simp only [clusterPiece,String.toByteArray_ofList] at sign
  cases found : decode (source.utf8Encode.extract span.1 span.2) with
  | none => simp [found] at sign
  | some piece =>
    rw [found] at sign
    change piece = ['\t'] at sign
    subst piece
    have member : (9 : UInt8) ∈ (source.utf8Encode.extract span.1 span.2).data.toList := by
      rw [← (decode_exact _ _).mp found]
      decide
    rw [ByteArray.data_extract,Array.toList_extract,List.extract] at member
    exact List.mem_of_mem_drop (List.mem_of_mem_take member)

/-- The first three bytes precede the tab. -/
private theorem tab_source_witness : (9 : UInt8) ∈ ['初','\t'].utf8Encode.data.toList :=
  tab_source _ (3,4) (by decide +kernel)

/-- Racket can skip a page's tab check only in the absence of stops and byte nine. -/
def pageTabIssue (value : JsonDatum) : Option String :=
  if !(inputItems value "tab_stops").isEmpty || (String.ofList (inputChars value)).toByteArray.data.toList.contains 9 then
    tabIssue .racket value
  else none

/-- With no visible tab, every mandatory span consumes zero stops. -/
private theorem zero_signs (sign : Nat × Nat → Bool) (absent : ∀ p, sign p = false)
    (cuts : List Nat) (spans : List (Nat × Nat)) :
    startCounts sign cuts 0 0 spans = true := by
  induction spans with
  | nil => rfl
  | cons head tail ih => simp [startCounts,absent,ih]

/-- The raw byte guard cannot suppress any diagnostic, even with grouped or hidden signs. -/
theorem page_tab_issue (value : JsonDatum) : pageTabIssue value = tabIssue .racket value := by
  unfold pageTabIssue
  split
  · rfl
  · rename_i empty
    simp only [String.toByteArray_ofList,Bool.or_eq_true,Bool.not_eq_true',List.contains_iff_mem,not_or] at empty
    have stops : inputItems value "tab_stops" = [] := by
      cases h : inputItems value "tab_stops" <;> simp_all
    have absent (p : Nat × Nat) : inputTab .racket value p = false := by
      have other : clusterPiece (inputChars value) p ≠ ['\t'] := fun h => empty.2 (tab_source _ _ h)
      simp only [inputTab,tab_character .racket]
      simp [tabCharacter,other]
    simp only [tabIssue,stops,List.map_nil,List.length_nil]
    rw [stop_issue .racket]
    have noStops (n : Nat) : stopIssue .spec n [] = none := by simp [stopIssue]
    rw [noStops]
    simp only [Option.orElse_none,tabSupply,zero_signs _ absent,ite_true]

/-- An empty paragraph offers no stop or sign. -/
private theorem page_tab_issue_witness : pageTabIssue (.object []) = tabIssue .racket (.object []) :=
  page_tab_issue _

/-- Test both the raw byte branch and the independent stop branch. -/
private theorem early_tab_examples :
    let item := JsonDatum.object [("range".toList,.array [.number 0,.number 1])]
    let stop := JsonDatum.object [("position".toList,.number 8)]
    let sign := JsonDatum.object [("source".toList,.text ['\t']),("clusters".toList,.array [item])]
    let supplied := JsonDatum.object [("line_extent".toList,.number 8),("tab_stops".toList,.array [stop])]
    pageTabIssue sign = some "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line" ∧
      pageTabIssue supplied = some "input.tab-stop-outside-line: tab stops must be inside the line extent" := by
  decide +kernel

/-- The page preflight reaches the same tab errors as the complete paragraph check. -/
def pagePreflight (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  (breakIssue reader keys value).orElse fun _ =>
    match reader with
    | .racket => pageTabIssue value
    | _ => tabIssue reader value

/-- Conditional page validation cannot introduce or drop a failure. -/
theorem page_preflight (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum)
    (fields : constructDomain true value = true) (offsets : offsetDomain value = true) :
    pagePreflight reader keys value = builderIssue .spec keys value := by
  rw [← builder_issue reader keys true value fields offsets]
  cases reader <;> try rfl
  simp only [pagePreflight,builderIssue,page_tab_issue]

/-- A page paragraph with an empty cluster array. -/
private def blankBody : JsonDatum :=
  .object [("source".toList,.text []),("clusters".toList,.array [])]

/-- An empty measured paragraph exercises the skip branch. -/
private theorem page_preflight_witness :
    pagePreflight .racket [] blankBody = builderIssue .spec [] blankBody :=
  page_preflight .racket _ _ (by decide +kernel) (by decide +kernel)

/-- The automatic candidate pass returns before merging any boundaries on an empty list. -/
def generatedCandidates (merge : List Nat → List Nat → Option (List Nat))
    (stated generated : List Nat) : Option (List Nat) :=
  if generated.isEmpty then some stated else merge stated generated

/-- Wire input initializes the automatic candidates to the empty list. -/
theorem generated_candidates (stated : List Nat) (merge : List Nat → List Nat → Option (List Nat)) :
    generatedCandidates merge stated [] = some stated := by
  rfl

/-- A rejected automatic merge cannot discard a stated offset. -/
private theorem generated_candidates_witness :
    generatedCandidates (fun _ _ => none) [4,1] [] = some [4,1] :=
  generated_candidates _ _

/-- Read the single scalar before testing either of the two OCaml classes. -/
def measuredMath (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (piece : List Char) : Bool :=
  match ocamlSingle piece with
  | some c => scalarListed rows width ideograph c 17 || scalarListed rows width ideograph c 18
  | none => false

/-- The lead width covers the measured bytes exactly for singleton measurements. -/
theorem measured_math (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (piece : List Char) : measuredMath rows width ideograph piece = mathToken .ocaml rows width ideograph piece := by
  cases found : ocamlSingle piece with
  | some c =>
    rw [measuredMath,found,(ocaml_single_scalar _ _).mp found]
    rfl
  | none =>
    rw [measuredMath,found]
    match piece with
    | [] | _ :: _ :: _ => rfl
    | [c] => rw [(ocaml_single_scalar [c] c).mpr rfl] at found; contradiction

/-- A following combining mark prevents the single-scalar token test. -/
private theorem measured_math_witness :
    measuredMath [(['+'],18)] (fun _ => none) (fun _ => false) ['+','゙'] =
    mathToken .ocaml [(['+'],18)] (fun _ => none) (fun _ => false) ['+','゙'] :=
  measured_math _ _ _ _

/-- Project a measured atom without evaluating downstream spacing or trimming. -/
def atomNear (source : List Char) (token : List Char → Bool) (point : Nat) (span : Nat × Nat) : Bool :=
  (span.1 == point || span.2 == point) && token (clusterPiece source span)

/-- The index stream is infinite and starts at zero in the renamed Haskell equation. -/
def adjacentAtom (source : List Char) (spans : List (Nat × Nat)) (token : List Char → Bool)
    (point : Nat) : Bool :=
  (spans.zipIdx).any fun pair => atomNear source token point pair.1

/-- Indexing all measurements neither adds an endpoint nor removes one. -/
theorem adjacent_atom (source : List Char) (spans : List (Nat × Nat)) (token : List Char → Bool)
    (point : Nat) :
    adjacentAtom source spans token point =
      spans.any (fun span => (span.2 == point || span.1 == point) && token (clusterPiece source span)) := by
  have keep (items : List (Nat × Nat)) (index : Nat) :
      (items.zipIdx index).any (fun pair => atomNear source token point pair.1) =
      items.any (atomNear source token point) := by
    induction items generalizing index with
    | nil => rfl
    | cons a rest ih => simp only [List.zipIdx_cons,List.any_cons,ih]
  unfold adjacentAtom
  rw [keep]
  unfold atomNear
  simp only [Bool.or_comm]

/-- The full-width operator lies on the right of the boundary. -/
private theorem adjacent_atom_witness :
    adjacentAtom ['a','＋'] [(0,1),(1,4)] (fun s => s == ['＋']) 1 =
      [(0,1),(1,4)].any (fun span => (span.2 == 1 || span.1 == 1) && clusterPiece ['a','＋'] span == ['＋']) :=
  adjacent_atom _ _ (fun s => s == ['＋']) _

/-- The Haskell predicate handles single runs, indivisible groups and formula neighbors separately. -/
def atomSplit (token : Bool) (point : Nat) (item : JsonDatum) (kind : Option String) : Bool :=
  if kind == some "emphasis-dots" || kind == some "warichu" then true
  else if kind == some "furiwake" then false
  else if kind == some "ruby" then
    if ruleString (noteField "ruby_kind" item) == some "group" then false
    else (runIntervals item).any fun run => run.1.2 == point
  else if kind == some "formula" then token
  else false

/-- A furiwake still admits a stated subline split even though it cannot be separated into two lines. -/
def atomRefuses (token : Bool) (point : Nat) (item : JsonDatum) : Bool :=
  let kind := ruleString (noteField "kind" item)
  let span := noteInterval item
  (decide (span.1 < point) && decide (point < span.2)) &&
    (if kind == some "furiwake" then false else !atomSplit token point item kind)

/-- An unknown tag has already failed the construct reader. -/
theorem atom_refuses (token : Bool) (point : Nat) (item : JsonDatum) (document : Bool) (source : List Char)
    (accepted : constructFields .spec document source item = true) :
    atomRefuses token point item = rowHeld .haskell token point item := by
  have payload := (Bool.and_eq_true_iff.mp accepted).2
  unfold constructPayload at payload
  simp only [atomRefuses,atomSplit,rowHeld,internalPoint,rubyHeld]
  split at payload <;> simp_all
  apply Bool.eq_iff_iff.mpr
  simp

/-- A formula can release an interior point beside a math token. -/
private def shortFormula : JsonDatum :=
  .object [("kind".toList,.text "formula".toList),("range".toList,.array [.number 0,.number 2])]

/-- Both byte endpoints are validated before the split is considered. -/
private theorem atom_refuses_witness :
    atomRefuses true 1 shortFormula = rowHeld .haskell true 1 shortFormula :=
  atom_refuses _ _ _ false ['a','+'] (by decide +kernel)

/-- Use the caller's measured atoms and scalar test at the point where they are consumed. -/
def callerOffset (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) : Option Nat :=
  let math := mathToken reader rows width ideograph
  match reader with
  | .haskell =>
    let blocks := fun point => atomRefuses (adjacentAtom (inputChars value) (inputSpans value) math point) point
    (sortedOffsets (repeatedBlocks (constructItems value) blocks (statedOffsets value))).head?
  | .ocaml => refusedOffset .ocaml (measuredMath rows width ideograph) value
  | _ => refusedOffset reader math value

/-- The comprehension keeps repeated offsets until sorting, even with overlapping constructs. -/
theorem caller_offset (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) (document : Bool)
    (accepted : constructDomain document value = true) :
    callerOffset reader rows width ideograph value =
    refusedOffset reader (mathToken reader rows width ideograph) value := by
  cases reader <;> try rfl
  case ocaml =>
    have same := funext (measured_math rows width ideograph)
    simp only [callerOffset,same]
  case haskell =>
    have valid := List.all_eq_true.mp (Bool.and_eq_true_iff.mp accepted).2
    have filter (token : Bool) (point : Nat) :
        (constructItems value).filter (atomRefuses token point) =
        (constructItems value).filter (rowHeld .haskell token point) := by
      apply List.filter_congr
      intro item h
      exact atom_refuses _ _ _ _ _ (valid item h)
    simp only [callerOffset,refusedOffset,firstBlocked,repeatedBlocks,adjacent_atom,filter]

/-- A two-cluster formula without a matching listing keeps its interior point blocked. -/
private def guardedFormula : JsonDatum :=
  let span (n : Int) := JsonDatum.object [("range".toList,.array [.number n,.number (n+1)]),
    ("advance".toList,.number 8)]
  .object [("source".toList,.text ['a','+']),("clusters".toList,.array [span 0,span 1]),
    ("constructs".toList,.array [shortFormula]),("breaks".toList,.array [.object
      [("offset".toList,.number 1),("kind".toList,.text "mandatory".toList)]])]

/-- A positive and a negative classification give distinct answers at the same point. -/
private theorem caller_offset_examples :
    callerOffset .haskell [] (fun _ => none) (fun _ => false) guardedFormula = some 1 ∧
    callerOffset .ocaml [(['+'],18)] (fun _ => none) (fun _ => false) guardedFormula = none := by
  decide +kernel

/-- The actual atom pair reaches the formula arm of the comprehension. -/
private theorem caller_offset_witness :
    callerOffset .haskell [] (fun _ => none) (fun _ => false) guardedFormula =
    refusedOffset .haskell (mathToken .haskell [] (fun _ => none) (fun _ => false)) guardedFormula :=
  caller_offset _ _ _ _ _ false (by decide +kernel)

/-- Both paths through composition test for an indivisible range before constructing a line. -/
def callerSelection (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (reply : String → Nat → String) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match callerOffset reader rows width ideograph value with
      | none => next settings line id request
      | some point => .inr (reply id point)

/-- Run the scalar and atom callers on the validated request stream. -/
def callerRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (reply : String → Nat → String) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  builderRun reader (appendixPairs rows) (callerSelection reader rows width ideograph reply next)

/-- The stream equality retains both an arbitrary reply writer and the remaining composition. -/
theorem caller_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (reply : String → Nat → String) (next : StyledContent) (chunks parts : List (List UInt8))
    (bytes : chunks.flatten = parts.flatten) :
    callerRun reader rows width ideograph reply next chunks =
      classifiedRun .spec rows width (fun _ => false) reply next parts := by
  rw [← classified_run reader rows checked width ideograph reply next parts parts rfl]
  unfold callerRun classifiedRun refusalRun builderRun
  rw [assigned_run reader _ parts parts rfl]
  apply assigned_domain reader _ _ _ chunks parts bytes
  intro n id request ok
  cases request with
  | document => rfl
  | paragraph value =>
    obtain ⟨_,_,fields⟩ := ok
    have valid := construct_domain _ _ _ _ fields
    simp only [checkedBuilder,callerSelection,selectRefusal,caller_offset reader rows width ideograph value false valid]
    rfl

/-- The folded equal sign is recognized before any line layout is requested. -/
private theorem caller_run_witness :
    callerRun .haskell [(['='],17)] (fun _ => some '=') (fun _ => true)
      (fun _ => toString) (fun _ => blockMarker) [fullWidthEquation] =
    classifiedRun .spec [(['='],17)] (fun _ => some '=') (fun _ => false)
      (fun _ => toString) (fun _ => blockMarker) [[],fullWidthEquation] :=
  caller_run .haskell [(['='],17)] (by decide) _ _ _ _ [fullWidthEquation] [[],fullWidthEquation] (by simp)

end Jlreq.Wire
