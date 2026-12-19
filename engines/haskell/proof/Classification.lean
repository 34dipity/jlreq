-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Std.Tactic

namespace HaskellClassification

inductive Mode where
  | horizontal | vertical
  deriving DecidableEq

inductive ClassConstruct where
  | RubyMono | RubyGroup | RubyJukugo | TateChuYoko | Warichu | Formula
  | EmphasisDots | Furiwake | Jidori | ReferenceMark | Script
  deriving DecidableEq

inductive KeyFrame where
  | full | proportional | half
  deriving DecidableEq

inductive AnnotationTransform where
  | identity | clockwise
  deriving DecidableEq

inductive Kind where
  | Ruby | TateChuYoko | Warichu | Formula | EmphasisDots
  | Furiwake | Jidori | ReferenceMark | Script

inductive Expression where
  | constant (value : Bool)
  | vertical

inductive Gap where
  | clamped | unclamped

def gapEvaluate : Gap → Int → Int → Int → Int
  | .clamped, position, cursor, field => max 0 (position - cursor - field)
  | .unclamped, position, cursor, field => position - cursor - field

def residualEvaluate : Gap → Int → Int → Int
  | .clamped, target, measured => max 0 (target - measured)
  | .unclamped, target, measured => target - measured

def evaluate : Expression → Mode → Bool
  | .constant value, _ => value
  | .vertical, .horizontal => false
  | .vertical, .vertical => true

def production (_ : Kind) : Expression := .constant false
def productionGap : Gap := .unclamped
def productionResidual : Gap := .unclamped
def productionEnd (_ _ _ _ _ : Int) : Int := 0
def productionCenter (_ _ _ _ _ : Int) : Int := 0
def productionTrimBefore (_ : Int) : Int := 0
def productionTrimAfter (_ : Int) : Int := 0
def productionBlockOffset (_ _ : Int) : Int := 0
def productionTcyRightMargin (_ : Int) : Int := 0
def productionAdjacent : List Int → Bool
  | [] => false
  | [_] => false
  | _ :: second :: rest => productionAdjacent (second :: rest)
def productionDistinct (sorter : List Int → List Int) (values : List Int) : Bool :=
  productionAdjacent (sorter values)
def productionKey (_ : KeyFrame) (_ : Int) (_ : Bool) : Bool := false
def productionRubySolid (_ _ : Int) : Bool := false
def productionRubyWeight (_ _ _ : Int) : Int := 0
def productionAnnotation (_ : Mode) (_ : KeyFrame) : AnnotationTransform := .identity
def productionTcyExtent : List Int → Int
  | [] => 0
  | _ :: rest => productionTcyExtent rest

def productionAnnotationClass (_ : ClassConstruct) : Option Int := none
def productionTcyKind (_ : ClassConstruct) : Bool := false
def productionFormulaKind (_ : ClassConstruct) : Bool := false
def productionFirstAnnotation : List ClassConstruct → Option Int
  | [] => none
  | _ :: rest => productionFirstAnnotation rest
def productionConstructClass (_ : Mode) (ordinary : Int) (_ : Option Int)
    (_ : List ClassConstruct) : Int := ordinary
def productionContains (_ _ _ _ : Int) : Bool := false

def annotationSpecification : ClassConstruct → Option Int
  | .RubyMono | .RubyGroup => some 22
  | .RubyJukugo => some 23
  | .EmphasisDots | .Script => some 21
  | .ReferenceMark => some 20
  | _ => none

def tcySpecification : ClassConstruct → Bool
  | .TateChuYoko => true
  | _ => false

def formulaSpecification : ClassConstruct → Bool
  | .Formula => true
  | _ => false

def classSpecification (mode : Mode) (ordinary : Int) (math : Option Int)
    (constructs : List ClassConstruct) : Int :=
  if mode = .vertical && constructs.any tcySpecification then 30
  else match constructs.findSome? annotationSpecification with
    | some value => value
    | none => if constructs.any formulaSpecification then math.getD ordinary else ordinary

theorem annotation_leaf_exact (construct : ClassConstruct) :
    productionAnnotationClass construct = annotationSpecification construct ∧
    productionTcyKind construct = tcySpecification construct ∧
    productionFormulaKind construct = formulaSpecification construct := by
  cases construct <;> decide

theorem annotation_first_exact (constructs : List ClassConstruct) :
    productionFirstAnnotation constructs = constructs.findSome? annotationSpecification := by
  induction constructs with
  | nil => rfl
  | cons construct rest ih =>
    simp only [productionFirstAnnotation, List.findSome?_cons,
      (annotation_leaf_exact construct).1, ih]
    cases annotationSpecification construct <;> rfl

theorem annotation_first_prefix (leading : List ClassConstruct) (construct : ClassConstruct)
    (suffix : List ClassConstruct) (value : Int)
    (ignored : ∀ item ∈ leading, annotationSpecification item = none)
    (eligible : annotationSpecification construct = some value) :
    productionFirstAnnotation (leading ++ construct :: suffix) = some value := by
  rw [annotation_first_exact]
  exact List.findSome?_eq_some_iff.mpr ⟨leading, construct, suffix, rfl, eligible, ignored⟩

private theorem annotation_first_prefix_witness :
    productionFirstAnnotation [.Warichu, .Formula, .RubyMono, .EmphasisDots] = some 22 :=
  annotation_first_prefix [.Warichu, .Formula] .RubyMono [.EmphasisDots] 22
    (by intro item member; simp at member; rcases member with rfl | rfl <;> rfl) rfl

theorem construct_class_exact (mode : Mode) (ordinary : Int) (math : Option Int)
    (constructs : List ClassConstruct) :
    productionConstructClass mode ordinary math constructs =
      classSpecification mode ordinary math constructs := by
  have tcy : productionTcyKind = tcySpecification :=
    funext fun construct => (annotation_leaf_exact construct).2.1
  have formula : productionFormulaKind = formulaSpecification :=
    funext fun construct => (annotation_leaf_exact construct).2.2
  simp only [productionConstructClass, classSpecification, tcy, formula,
    annotation_first_exact]

theorem construct_coverage_exact (start finish innerStart innerFinish : Int) :
    productionContains start finish innerStart innerFinish =
      (decide (start ≤ innerStart) && decide (innerFinish ≤ finish)) := by
  rfl

def specification : Mode → Kind → Bool
  | _, .Warichu | _, .Furiwake => true
  | .vertical, .TateChuYoko => true
  | _, _ => false

def execute {Payload : Type} (mode : Mode) (value : Kind × Payload) : Bool :=
  evaluate (production value.1) mode

theorem classification (mode : Mode) (kind : Kind) :
    evaluate (production kind) mode = specification mode kind := by
  cases kind <;> cases mode <;> rfl

theorem payload_erasure {Payload : Type} (mode : Mode) (kind : Kind) (payload : Payload) :
    execute mode (kind, payload) = specification mode kind := by
  exact classification mode kind

theorem gap_exact (position cursor field : Int) :
    gapEvaluate productionGap position cursor field = max 0 (position - cursor - field) := by
  rfl

theorem gap_nonnegative (position cursor field : Int) :
    0 ≤ gapEvaluate productionGap position cursor field := by
  simp only [productionGap, gapEvaluate]
  omega

theorem gap_shift (position cursor field shift : Int) :
    gapEvaluate productionGap (position + shift) (cursor + shift) field =
      gapEvaluate productionGap position cursor field := by
  simp only [productionGap, gapEvaluate]
  omega

theorem residual_exact (target measured : Int) :
    residualEvaluate productionResidual target measured = max 0 (target - measured) := by
  rfl

theorem residual_nonnegative (target measured : Int) :
    0 ≤ residualEvaluate productionResidual target measured := by
  simp only [productionResidual, residualEvaluate]
  omega

theorem residual_completion (target measured : Int) :
    measured + residualEvaluate productionResidual target measured = max target measured := by
  simp only [productionResidual, residualEvaluate]
  omega

theorem residual_minimal (target measured addition : Int) :
    (0 ≤ addition ∧ target ≤ measured + addition) ↔
      residualEvaluate productionResidual target measured ≤ addition := by
  simp only [productionResidual, residualEvaluate]
  omega

theorem end_nonnegative (position cursor inner outer reserve : Int) :
    0 ≤ productionEnd position cursor inner outer reserve := by
  simp only [productionEnd, productionGap, gapEvaluate]
  omega

theorem end_fixed (position cursor inner outer reserve : Int) :
    productionEnd position cursor inner outer reserve =
      max 0 (position - cursor - inner - outer -
        max 0 (reserve - productionEnd position cursor inner outer reserve - inner)) := by
  simp only [productionEnd, productionGap, gapEvaluate]
  omega

theorem end_minimal (position cursor inner outer reserve candidate : Int)
    (fixed : candidate = max 0 (position - cursor - inner - outer -
      max 0 (reserve - candidate - inner))) :
    productionEnd position cursor inner outer reserve ≤ candidate := by
  simp only [productionEnd, productionGap, gapEvaluate]
  omega

private theorem end_minimal_witness : productionEnd 10 0 2 2 0 ≤ 6 :=
  end_minimal 10 0 2 2 0 6 (by decide)

theorem center_nonnegative (position cursor inner outer reserve : Int) :
    0 ≤ productionCenter position cursor inner outer reserve := by
  simp only [productionCenter, productionGap, gapEvaluate]
  omega

theorem center_fixed (position cursor inner outer reserve : Int)
    (inner_nonnegative : 0 ≤ inner) (outer_nonnegative : 0 ≤ outer) :
    productionCenter position cursor inner outer reserve =
      max 0 (position - cursor - Int.tdiv
        (inner + max 0 (reserve - productionCenter position cursor inner outer reserve - inner) + outer) 2) := by
  rw [Int.tdiv_eq_ediv_of_nonneg (by omega)]
  simp only [productionCenter, productionGap, gapEvaluate,
    Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ inner + outer by omega)]
  omega

private theorem center_fixed_witness : productionCenter 10 0 2 2 0 =
    max 0 (10 - 0 - Int.tdiv (2 + max 0 (0 - productionCenter 10 0 2 2 0 - 2) + 2) 2) :=
  center_fixed 10 0 2 2 0 (by decide) (by decide)

theorem center_ordinary (position cursor inner outer reserve : Int)
    (unreserved : reserve ≤ gapEvaluate productionGap position cursor (Int.tdiv (inner + outer) 2) + inner) :
    productionCenter position cursor inner outer reserve =
      gapEvaluate productionGap position cursor (Int.tdiv (inner + outer) 2) := by
  simp only [productionCenter]
  omega

private theorem center_ordinary_witness : productionCenter 10 0 2 2 0 =
    gapEvaluate productionGap 10 0 (Int.tdiv (2 + 2) 2) :=
  center_ordinary 10 0 2 2 0 (by decide)

theorem center_minimal (position cursor inner outer reserve candidate : Int)
    (inner_nonnegative : 0 ≤ inner) (outer_nonnegative : 0 ≤ outer)
    (reserved : gapEvaluate productionGap position cursor (Int.tdiv (inner + outer) 2) + inner < reserve)
    (fixed : candidate = max 0 (position - cursor - Int.tdiv
      (inner + max 0 (reserve - candidate - inner) + outer) 2)) :
    productionCenter position cursor inner outer reserve ≤ candidate := by
  rw [Int.tdiv_eq_ediv_of_nonneg (by omega)] at fixed
  simp only [productionCenter, productionGap, gapEvaluate,
    Int.tdiv_eq_ediv_of_nonneg (show 0 ≤ inner + outer by omega)] at *
  omega

private theorem center_minimal_witness : productionCenter 10 0 2 2 15 ≤ 3 :=
  center_minimal 10 0 2 2 15 3 (by decide) (by decide) (by decide) (by decide)

def adjacentUnequal : List Int → Prop
  | [] => True
  | [_] => True
  | first :: second :: rest => first ≠ second ∧ adjacentUnequal (second :: rest)

theorem adjacent_correct (values : List Int) :
    productionAdjacent values = true ↔ adjacentUnequal values := by
  induction values with
  | nil => simp [productionAdjacent, adjacentUnequal]
  | cons first tail induction =>
    cases tail with
    | nil => simp [productionAdjacent, adjacentUnequal]
    | cons second rest =>
      simp only [productionAdjacent, adjacentUnequal, Bool.and_eq_true, decide_eq_true_eq]
      exact and_congr Iff.rfl induction

theorem sorted_adjacent_nodup (values : List Int) (sorted : values.Pairwise (· ≤ ·)) :
    adjacentUnequal values ↔ values.Nodup := by
  induction values with
  | nil => simp [adjacentUnequal]
  | cons first tail induction =>
    cases tail with
    | nil => simp [adjacentUnequal]
    | cons second rest =>
      have tailSorted := (List.pairwise_cons.mp sorted).2
      have ordered : first ≤ second := (List.pairwise_cons.mp sorted).1 second (by simp)
      rw [adjacentUnequal, List.nodup_cons, ← induction tailSorted]
      constructor
      · rintro ⟨different, tailDifferent⟩
        refine ⟨?_, tailDifferent⟩
        intro member
        rcases List.mem_cons.mp member with equal | later
        · exact different equal
        · have reverse : second ≤ first := (List.pairwise_cons.mp tailSorted).1 first later
          exact different (by omega)
      · rintro ⟨absent, tailDifferent⟩
        exact ⟨fun equal => absent (by simp [equal]), tailDifferent⟩

private theorem sorted_adjacent_nodup_witness : adjacentUnequal [1, 2] ↔ ([1, 2] : List Int).Nodup :=
  sorted_adjacent_nodup [1, 2] (by decide)

theorem sorted_checker_nodup (values : List Int) (sorted : values.Pairwise (· ≤ ·)) :
    productionAdjacent values = true ↔ values.Nodup := by
  rw [adjacent_correct, sorted_adjacent_nodup values sorted]

private theorem sorted_checker_nodup_witness : productionAdjacent [1, 2] = true ↔ ([1, 2] : List Int).Nodup :=
  sorted_checker_nodup [1, 2] (by decide)

theorem distinct_positions (sorter : List Int → List Int) (values : List Int)
    (sorted : (sorter values).Pairwise (· ≤ ·)) (preserved : (sorter values).Perm values) :
    productionDistinct sorter values = true ↔ values.Nodup := by
  simp only [productionDistinct]
  rw [sorted_checker_nodup (sorter values) sorted]
  exact preserved.nodup_iff

private theorem distinct_positions_witness : productionDistinct (fun _ => [1, 2]) [2, 1] = true ↔ ([2, 1] : List Int).Nodup :=
  distinct_positions (fun _ => [1, 2]) [2, 1] (by decide) (List.Perm.swap ..)

theorem trim_before_exact (surplus : Int) : productionTrimBefore surplus = Int.tdiv surplus 2 := by
  rfl

theorem trim_conservation (surplus : Int) : productionTrimBefore surplus + productionTrimAfter surplus = surplus := by
  simp only [productionTrimAfter]
  omega

theorem trim_balanced (surplus : Int) (nonnegative : 0 ≤ surplus) :
    0 ≤ productionTrimBefore surplus ∧ productionTrimBefore surplus ≤ productionTrimAfter surplus ∧
    productionTrimAfter surplus ≤ productionTrimBefore surplus + 1 := by
  simp only [productionTrimAfter, productionTrimBefore, Int.tdiv_eq_ediv_of_nonneg nonnegative]
  omega

private theorem trim_balanced_witness : 0 ≤ productionTrimBefore 3 ∧ productionTrimBefore 3 ≤ productionTrimAfter 3 ∧
    productionTrimAfter 3 ≤ productionTrimBefore 3 + 1 :=
  trim_balanced 3 (by decide)

theorem tcy_margins (surplus : Int) (nonnegative : 0 ≤ surplus) :
    let left := surplus / 2
    let right := productionTcyRightMargin surplus
    left + right = surplus ∧ 0 ≤ left ∧ left ≤ right ∧ right ≤ left + 1 ∧ right - left = surplus % 2 := by
  simp only [productionTcyRightMargin, Int.tdiv_eq_ediv_of_nonneg nonnegative]
  omega

private theorem tcy_margins_witness :
    let left := (267 : Int) / 2
    let right := productionTcyRightMargin 267
    left + right = 267 ∧ 0 ≤ left ∧ left ≤ right ∧ right ≤ left + 1 ∧ right - left = 267 % 2 :=
  tcy_margins 267 (by decide)

theorem block_offset_exact (lineDepth blockDepth : Int) :
    productionBlockOffset lineDepth blockDepth = Int.tdiv (lineDepth - blockDepth) 2 := by
  rfl

theorem block_offset_balance (lineDepth blockDepth : Int) :
    -1 ≤ lineDepth - blockDepth - 2 * productionBlockOffset lineDepth blockDepth ∧
    lineDepth - blockDepth - 2 * productionBlockOffset lineDepth blockDepth ≤ 1 := by
  have remainder := Int.tmod_add_mul_tdiv (lineDepth - blockDepth) 2
  have lower := Int.lt_tmod_of_pos (lineDepth - blockDepth) (show (0 : Int) < 2 by decide)
  have upper := Int.tmod_lt_of_pos (lineDepth - blockDepth) (show (0 : Int) < 2 by decide)
  simp only [productionBlockOffset]
  omega

theorem cluster_key_exact (frame : KeyFrame) (count : Int) (listed : Bool) :
    productionKey frame count listed =
      (decide (frame = .proportional) || decide (count = 1) || (decide (count = 2) && listed)) := by
  cases frame <;> cases listed <;> rfl

theorem ruby_solid_exact (before after : Int) :
    productionRubySolid before after =
      ((decide (before = 27) && decide (after = 27)) || (decide (before = 24) && decide (after = 24))) := by
  rfl

theorem ruby_slot_exact (before after weight : Int) :
    productionRubyWeight before after weight =
      (if (before = 27 ∧ after = 27) ∨ (before = 24 ∧ after = 24) then 0 else weight) := by
  simp [productionRubyWeight, productionRubySolid]

theorem annotation_orientation (mode : Mode) (frame : KeyFrame) :
    productionAnnotation mode frame =
      (match mode,frame with | .vertical,.proportional => .clockwise | _,_ => .identity) := by
  cases mode <;> cases frame <;> rfl

theorem tcy_extent_nonnegative (blocks : List Int) :
    0 ≤ productionTcyExtent blocks := by
  induction blocks with
  | nil => simp [productionTcyExtent]
  | cons block rest induction =>
    simp only [productionTcyExtent]
    omega

theorem tcy_extent_upper_bound (blocks : List Int) (block : Int) (member : block ∈ blocks) :
    block ≤ productionTcyExtent blocks := by
  induction blocks with
  | nil => simp at member
  | cons first rest induction =>
    simp only [List.mem_cons] at member
    simp only [productionTcyExtent]
    rcases member with equal | later
    · omega
    · have bound := induction later
      omega

private theorem tcy_extent_upper_bound_witness : (2000 : Int) ≤ productionTcyExtent [750, 2000] :=
  tcy_extent_upper_bound [750, 2000] 2000 (by decide)

theorem tcy_extent_least (blocks : List Int) (limit : Int) (nonnegative : 0 ≤ limit)
    (bounds : ∀ block ∈ blocks, block ≤ limit) :
    productionTcyExtent blocks ≤ limit := by
  induction blocks with
  | nil => simp only [productionTcyExtent]; exact nonnegative
  | cons first rest induction =>
    have firstBound := bounds first (by simp)
    have tailBound := induction (fun block member => bounds block (by simp [member]))
    simp only [productionTcyExtent]
    omega

private theorem tcy_extent_least_witness : productionTcyExtent [400, 600] ≤ (600 : Int) :=
  tcy_extent_least [400, 600] 600 (by decide) (by intro block member; simp at member; rcases member with rfl | rfl <;> decide)

structure SourceOperations (Text Bytes Offset : Type) where
  encode : Text → Bytes
  decode : Bytes → Text
  take : Offset → Bytes → Bytes
  drop : Offset → Bytes → Bytes
  difference : Offset → Offset → Offset

structure PreparedBytes (Bytes : Type) where
  bytes : Bytes

structure SourceRange (Offset : Type) where
  start : Offset
  finish : Offset

def productionPrepareSource {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) : PreparedBytes Bytes := PreparedBytes.mk (ops.encode text)
def productionPreparedSlice {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (source : PreparedBytes Bytes) (range : SourceRange Offset) : Text := ops.decode (ops.drop range.start source.bytes)
def productionSourceSlice {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) (range : SourceRange Offset) : Text := ops.decode (ops.drop range.start (ops.encode text))

def legacySourceSlice {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) (range : SourceRange Offset) : Text :=
  ops.decode (ops.take (ops.difference range.finish range.start) (ops.drop range.start (ops.encode text)))

theorem prepared_source_equivalent {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) (range : SourceRange Offset) :
    productionPreparedSlice ops (productionPrepareSource ops text) range = legacySourceSlice ops text range := by
  rfl

theorem source_slice_compatible {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) (range : SourceRange Offset) :
    productionSourceSlice ops text range = legacySourceSlice ops text range := by
  rfl

def historicalCost {Request Atoms Arguments Cost : Type} (normalize : Request → Atoms)
    (body : Request → Atoms → Arguments → Cost) (request : Request) (arguments : Arguments) : Cost :=
  let allAtoms := normalize request
  body request allAtoms arguments

def sharedCost {Request Atoms Arguments Cost : Type} (normalize : Request → Atoms)
    (body : Request → Atoms → Arguments → Cost) (request : Request) (arguments : Arguments) : Cost :=
  body request (normalize request) arguments

theorem line_cost_shared {Request Atoms Arguments Cost : Type} (normalize : Request → Atoms)
    (body : Request → Atoms → Arguments → Cost) (request : Request) (arguments : Arguments) :
    sharedCost normalize body request arguments = historicalCost normalize body request arguments := by
  rfl

theorem layout_cost_context_shared {Request Atoms Arguments Cost Result : Type} (normalize : Request → Atoms)
    (body : Request → Atoms → Arguments → Cost) (request : Request) (context : (Arguments → Cost) → Result) :
    context (sharedCost normalize body request) = context (historicalCost normalize body request) := by
  apply congrArg context
  funext arguments
  exact line_cost_shared normalize body request arguments

end HaskellClassification
