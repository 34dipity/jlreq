-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.MathTokens

/-!
# Constructing response objects

A paragraph refusal carries a single code and a repeated offset.
The object writer receives the accepted protocol, specification revision, identifier and response body.
-/

namespace Jlreq.Wire

/-- The single input error eligible for a paragraph response. -/
def refusedCode : String := "input.break-inside-construct"

/-- A Rust input error must carry an eligible code and both byte endpoints. -/
def rustRefused (code : String) (range : Option (Nat × Nat)) : Option (String × (Nat × Nat)) :=
  match range with
  | some pair => if [refusedCode].contains code then some (code,pair) else none
  | none => none

/-- No other input error or missing range can produce a successful refusal. -/
theorem rust_refused (code : String) (range : Option (Nat × Nat)) (answer : String × (Nat × Nat)) :
    rustRefused code range = some answer ↔
      code = refusedCode ∧ range = some answer.2 ∧ answer.1 = code := by
  obtain ⟨name,span⟩ := answer
  cases range with
  | none => simp [rustRefused]
  | some p =>
    by_cases h : code = refusedCode
    · simp [rustRefused,h,eq_comm,and_comm]
    · simp [rustRefused,h]

/-- A positive offset can occur twice in the range. -/
private theorem rust_refused_witness :
    rustRefused refusedCode (some (2,2)) = some (refusedCode,(2,2)) ↔
      refusedCode = refusedCode ∧ some (2,2) = some (refusedCode,(2,2)).2 ∧ (refusedCode,(2,2)).1 = refusedCode :=
  rust_refused _ _ _

/-- Assemble the two integer endpoints in source order. -/
def rangeReply (bounds : Nat × Nat) : JsonDatum :=
  .array [.number bounds.1,.number bounds.2]

/-- Each paragraph refusal contains only the reported code and the byte range. -/
def refusalBody (code : String) (range : JsonDatum) : JsonDatum :=
  .object [("refusal".toList,.object [("code".toList,.text code.toList),("range".toList,range)])]

/-- Haskell returns the range in a response constructor and Rust in an error variant.
The two other handlers build a fresh pair from the caught offset. -/
def pointReply (reader : SavedReader) (point : Nat) : JsonDatum :=
  match reader with
  | .rust =>
    match rustRefused refusedCode (some (point,point)) with
    | some (code,range) => refusalBody code (rangeReply range)
    | none => .null
  | .haskell => refusalBody refusedCode (rangeReply (point,point))
  | .ocaml => refusalBody refusedCode (rangeReply (point,point))
  | .racket => refusalBody refusedCode (.array [.number point,.number point])
  | .spec => .object [("refusal".toList,.object [("code".toList,.text refusedCode.toList),
    ("range".toList,.array [.number point,.number point])])]

/-- An emitted break refusal has the same shape in every implementation. -/
theorem point_reply (reader : SavedReader) (point : Nat) :
    pointReply reader point = pointReply .spec point := by
  cases reader <;> rfl

/-- Four bytes can precede one measured point. -/
private theorem point_reply_witness : pointReply .rust 4 = pointReply .spec 4 :=
  point_reply .rust 4

/-- An actual refusal can be read back as a recorded paragraph response. -/
theorem recorded_point (reader : SavedReader) (point : Nat) :
    savedParagraph reader (pointReply .spec point) = true := by
  have recorded : paragraphResult (pointReply .spec point) = true := by
    apply Bool.or_eq_true_iff.mpr
    right
    have bounds : savedBounds .spec .refusal point point = true := by simp [savedBounds,savedOrder]
    change (true && ((true && (true && (savedBounds .spec .refusal point point && true))) && true)) = true
    rw [bounds]
    rfl
  obtain ⟨rust,hs,ml,rk⟩ := saved_paragraph (pointReply .spec point)
  cases reader
  · exact recorded
  · exact rust.trans recorded
  · exact hs.trans recorded
  · exact ml.trans recorded
  · exact rk.trans recorded

/-- The expected field may preserve a point after a supplementary scalar. -/
private theorem recorded_point_witness : savedParagraph .ocaml (pointReply .spec 4) = true :=
  recorded_point .ocaml 4

/-- The four insertions precede canonical ordering of object members. -/
def replyFields (version id : String) (body : JsonDatum) : JsonDatum :=
  .object [("protocol".toList,.text version.toList),("spec".toList,.text specRevision.toList),
    ("id".toList,.text id.toList),("response".toList,body)]

/-- Haskell and Racket select a constructor by version.
Rust and OCaml propagate the accepted version directly. -/
def replyEnvelope (reader : SavedReader) (version id : String) (body : JsonDatum) : JsonDatum :=
  match reader with
  | .haskell =>
    if version == documentProtocol then replyFields version id body else replyFields paragraphProtocol id body
  | .racket =>
    if version == documentProtocol then replyFields documentProtocol id body else replyFields paragraphProtocol id body
  | .rust | .ocaml => replyFields version id body
  | .spec => .object [("protocol".toList,.text version.toList),("spec".toList,.text specRevision.toList),
      ("id".toList,.text id.toList),("response".toList,body)]

/-- The envelope echoes the accepted version and identifier and carries the selected body unchanged. -/
theorem reply_envelope (reader : SavedReader) (version id : String) (body : JsonDatum)
    (accepted : version = paragraphProtocol ∨ version = documentProtocol) :
    replyEnvelope reader version id body = replyEnvelope .spec version id body := by
  have spec (v : String) : replyEnvelope .spec v id body = replyFields v id body := rfl
  have other : (paragraphProtocol == documentProtocol) = false := by decide
  rw [spec]
  cases reader
  case spec => exact spec _
  case rust | ocaml => rfl
  all_goals
    rcases accepted with rfl | rfl <;>
      simp only [replyEnvelope,other,beq_self_eq_true,ite_true,Bool.false_eq_true,ite_false]

/-- A document name need not be ASCII. -/
private theorem reply_envelope_witness :
    replyEnvelope .racket documentProtocol "文書" .null = replyEnvelope .spec documentProtocol "文書" .null :=
  reply_envelope .racket _ _ _ (.inr rfl)

/-- Project the four output fields back into their semantic roles. -/
def readReply (result : JsonDatum) : Option (String × String × String × JsonDatum) := do
  let version ← ruleString (noteField "protocol" result)
  let revision ← ruleString (noteField "spec" result)
  let id ← ruleString (noteField "id" result)
  let body ← noteMember "response" result
  pure (version,revision,id,body)

/-- Object construction preserves the identifier including all nonprinting scalars. -/
theorem read_reply (version id : String) (body : JsonDatum) :
    readReply (replyFields version id body) = some (version,specRevision,id,body) := by
  change (do
    let v ← some (String.ofList version.toList)
    let r ← some (String.ofList specRevision.toList)
    let name ← some (String.ofList id.toList)
    let result ← some body
    pure (v,r,name,result)) = _
  simp

/-- The response and identifier may themselves contain non-ASCII data. -/
private theorem read_reply_witness :
    readReply (replyFields paragraphProtocol "行" (.text ['頁'])) = some (paragraphProtocol,specRevision,"行",.text ['頁']) :=
  read_reply _ _ _

/-- Construct the full response before quoting any string. -/
def replyTree (reader : SavedReader) (id : String) (point : Nat) : JsonDatum :=
  replyEnvelope reader paragraphProtocol id (pointReply reader point)

/-- The same range and identity reach the encoder regardless of the exception mechanism. -/
theorem reply_tree (reader : SavedReader) (id : String) (point : Nat) :
    replyTree reader id point = replyTree .spec id point := by
  rw [replyTree,point_reply,reply_envelope reader _ _ _ (.inl rfl)]
  rfl

/-- A numeric-looking identifier remains a string. -/
private theorem reply_tree_witness : replyTree .haskell "01" 2 = replyTree .spec "01" 2 :=
  reply_tree .haskell _ _

/-- Only the conversion from a JSON value to response text remains abstract on the refusal path. -/
def replyRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (write : JsonDatum → String) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  callerRun reader rows width ideograph (fun id point => write (replyTree reader id point)) next

/-- A shared writer suffices for equality through construction of the complete refusal envelope. -/
theorem reply_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (write : JsonDatum → String)
    (next : StyledContent) (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    replyRun reader rows width ideograph write next chunks =
    replyRun .spec rows width (fun _ => false) write next parts := by
  rw [replyRun,replyRun,caller_run reader rows checked _ _ _ _ chunks parts bytes,
    caller_run .spec rows checked _ _ _ _ parts parts rfl]
  simp only [reply_tree reader]

/-- The stated break is inside a two-cluster formula with no token beside it. -/
private def refusedRequest : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/1\",\"id\":\"x\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"source\":\"ab\",\"frame\":\"proportional\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,1],\"advance\":8},{\"range\":[1,2],\"advance\":8}],\"constructs\":[{\"kind\":\"formula\",\"range\":[0,2]}],\"breaks\":[{\"offset\":1,\"kind\":\"mandatory\"}],\"line_extent\":96,\"writing_mode\":\"horizontal-tb\"}}\n".toUTF8.data.toList

/-- The witness inspects the identifier in the assembled envelope. -/
private def echoedId (value : JsonDatum) : String :=
  "refused " ++ (ruleString (noteField "id" value)).getD "missing"

/-- The reader can receive a complete refused request across two input chunks. -/
private theorem reply_run_witness :
    replyRun .ocaml [] (fun _ => none) (fun _ => true) echoedId (fun _ => blockMarker)
      [refusedRequest.take 27,refusedRequest.drop 27] =
    replyRun .spec [] (fun _ => none) (fun _ => false) echoedId (fun _ => blockMarker) [refusedRequest] :=
  reply_run .ocaml [] (by decide) _ _ _ _ [refusedRequest.take 27,refusedRequest.drop 27] [refusedRequest] (by simp)

/-- An independent reader observes the declared offset twice. -/
private theorem reply_observations :
    noteField "range" (noteField "refusal" (pointReply .ocaml 4)) = .array [.number 4,.number 4] ∧
    noteField "code" (noteField "refusal" (pointReply .racket 4)) = .text refusedCode.toList ∧
    refusedCode = "input.break-inside-construct" ∧
    rangeReply (2,5) = .array [.number 2,.number 5] ∧
    rustRefused refusedCode none = none ∧ rustRefused "input.empty-construct" (some (1,1)) = none :=
  ⟨rfl,rfl,by decide,rfl,rfl,rfl⟩

/-- The writer's result differs from the successful layout continuation on this input. -/
private theorem reply_example :
    echoedId (replyTree .spec "x" 1) = "refused x" := by
  rfl

end Jlreq.Wire
