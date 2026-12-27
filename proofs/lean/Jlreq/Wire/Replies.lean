-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Wire.MathTokens

/-!
# Constructing and encoding response objects

A refused break carries a single code and a repeated offset.
The writer receives the accepted protocol, specification revision, identifier, and response body.
The string, collection, and integer rules determine the exact response bytes.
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
    change (true && (((true && (true && (savedBounds .spec .refusal point point && true))) || false) && true)) = true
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

/-- Haskell and Racket select a constructor by protocol.
Rust and OCaml pass on the protocol name. -/
def replyEnvelope (reader : SavedReader) (version id : String) (body : JsonDatum) : JsonDatum :=
  match reader with
  | .haskell =>
    if version == documentProtocol then replyFields version id body else replyFields paragraphProtocol id body
  | .racket =>
    if version == documentProtocol then replyFields documentProtocol id body else replyFields paragraphProtocol id body
  | .rust | .ocaml => replyFields version id body
  | .spec => .object [("protocol".toList,.text version.toList),("spec".toList,.text specRevision.toList),
      ("id".toList,.text id.toList),("response".toList,body)]

/-- The envelope echoes the protocol name and identifier and carries the selected body unchanged. -/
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
  "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"id\":\"x\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"source\":\"ab\",\"frame\":\"proportional\",\"size\":{\"inline\":8,\"block\":8},\"clusters\":[{\"range\":[0,1],\"advance\":8},{\"range\":[1,2],\"advance\":8}],\"constructs\":[{\"kind\":\"formula\",\"range\":[0,2]}],\"breaks\":[{\"offset\":1,\"kind\":\"mandatory\"}],\"line_extent\":96,\"writing_mode\":\"horizontal-tb\"}}\n".toUTF8.data.toList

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

/-- Concatenate the UTF-8 encodings of the scalars in text order. -/
def outputBytes (text : List Char) : List UInt8 :=
  text.flatMap String.utf8EncodeChar

/-- Encoding the completed string uses exactly the bytes emitted per scalar. -/
theorem output_bytes (text : List Char) :
    (String.ofList text).toUTF8.data.toList = outputBytes text := by
  simp [String.toUTF8_eq_toByteArray,List.utf8Encode,outputBytes]

/-- The UTF-8 encoding crosses the supplementary plane boundary. -/
private theorem output_bytes_witness :
    (String.ofList ['語','𝄞']).toUTF8.data.toList = outputBytes ['語','𝄞'] :=
  output_bytes _

/-- The first unequal scalar determines the order independently of the two suffixes. -/
private theorem leading_output (a b : Char) (xs ys : List UInt8) (smaller : a < b) :
    String.utf8EncodeChar a ++ xs < String.utf8EncodeChar b ++ ys := by
  have upper := b.valid
  simp only [Char.lt_def,UInt32.lt_iff_toNat_lt,UInt32.isValidChar,Nat.isValidChar] at smaller upper
  simp only [String.utf8EncodeChar]
  have byte (n : Nat) (small : n < 256) : (UInt8.ofNat n).toNat = n := by
    rw [UInt8.toNat_ofNat',Nat.mod_eq_of_lt small]
  repeat' split
  all_goals simp (disch := omega) only [List.cons_append,List.nil_append,List.cons_lt_cons_iff,UInt8.lt_iff_toNat_lt,
    ← UInt8.toNat_inj,byte]
  all_goals first | omega | skip
  have a₂ : a.val.toNat / 64 / 64 = a.val.toNat / 4096 := Nat.div_div_eq_div_mul _ _ _
  have b₂ : b.val.toNat / 64 / 64 = b.val.toNat / 4096 := Nat.div_div_eq_div_mul _ _ _
  have a₃ : a.val.toNat / 4096 / 64 = a.val.toNat / 262144 := Nat.div_div_eq_div_mul _ _ _
  have b₃ : b.val.toNat / 4096 / 64 = b.val.toNat / 262144 := Nat.div_div_eq_div_mul _ _ _
  rw [Nat.mod_eq_of_lt (show a.val.toNat / 262144 < 8 by omega),
      Nat.mod_eq_of_lt (show b.val.toNat / 262144 < 8 by omega)]
  omega

/-- A shared prefix leaves a strict comparison on the first unequal byte. -/
private theorem shared_output (bytes xs ys : List UInt8) (h : xs < ys) :
    bytes ++ xs < bytes ++ ys := by
  induction bytes with
  | nil => exact h
  | cons _ _ ih => exact List.cons_lt_cons_iff.mpr (.inr ⟨rfl,ih⟩)

/-- Both the proper prefix case and the first unequal character survive encoding. -/
theorem output_lt (left right : List Char) (h : left < right) :
    outputBytes left < outputBytes right := by
  induction left generalizing right with
  | nil =>
    cases right with
    | nil => exact False.elim (List.lt_irrefl _ h)
    | cons c cs =>
      simp only [outputBytes,List.flatMap_nil,List.flatMap_cons,String.utf8EncodeChar]
      repeat' split
      all_goals exact List.nil_lt_cons _ _
  | cons a xs ih =>
    cases right with
    | nil => simp at h
    | cons b ys =>
      simp only [outputBytes,List.flatMap_cons]
      rcases List.cons_lt_cons_iff.mp h with h | ⟨rfl,tail⟩
      · exact leading_output _ _ _ _ h
      · exact shared_output _ _ _ (ih _ tail)

/-- A key can end immediately before another key's first multibyte character. -/
private theorem output_lt_witness :
    outputBytes ['a'] < outputBytes ['a','頁'] :=
  output_lt _ _ (by decide)

/-- The same relation orders decoded symbol names, Haskell strings and UTF-8 byte strings. -/
theorem output_order (left right : List Char) :
    outputBytes left ≤ outputBytes right ↔ left ≤ right := by
  constructor
  · intro h
    by_cases smaller : left ≤ right
    · exact smaller
    · exact False.elim (List.not_le.mpr (output_lt _ _ (List.not_le.mp smaller)) h)
  · intro h
    rcases List.le_iff_lt_or_eq.mp h with lt | rfl
    · exact List.le_of_lt (output_lt _ _ lt)
    · exact List.le_refl _

/-- A shared prefix can precede a supplementary scalar. -/
private theorem output_order_witness :
    outputBytes ['頁','語'] ≤ outputBytes ['頁','𝄞'] ↔ ['頁','語'] ≤ ['頁','𝄞'] :=
  output_order _ _

/-- Turn an ASCII escape token into the characters of a response. -/
def fromEscape (bytes : List UInt8) : List Char :=
  bytes.map (fun b => Char.ofNat b.toNat)

/-- Hexadecimal digits for a control, with no leading zero. -/
def controlDigits (n : Nat) : List UInt8 :=
  if n < 16 then [hex n] else [hex (n / 16),hex (n % 16)]

/-- The Rust byte operation adds the numeric or lowercase alphabetic ASCII offset. -/
def rustHexDigit (n : UInt8) : UInt8 :=
  n + (if n < 10 then 48 else 97 - 10)

/-- Both digits in a control escape are nibbles, so the addition never wraps. -/
theorem rust_hex_digit (digit : Fin 16) :
    rustHexDigit digit.val.toUInt8 = hex digit.val ∧
    (rustHexDigit digit.val.toUInt8).toNat = digit.val + (if digit.val < 10 then 48 else 87) := by
  revert digit
  decide

/-- The high end of the alphabet is a lowercase f. -/
private theorem rust_hex_digit_witness :
    rustHexDigit (15 : Fin 16).val.toUInt8 = hex (15 : Fin 16).val ∧
    (rustHexDigit (15 : Fin 16).val.toUInt8).toNat =
      (15 : Fin 16).val + (if (15 : Fin 16).val < 10 then 48 else 87) :=
  rust_hex_digit 15

/-- An invalid digit would make the writer return an error before emitting the escape. -/
def checkedHexDigit (n : UInt8) : Option UInt8 :=
  let offset : UInt8 := if n < 10 then 48 else 97 - 10
  if n.toNat + offset.toNat < 256 then some (rustHexDigit n) else none

/-- Both checked additions succeed for every possible four-digit control escape. -/
private theorem checked_digits (code : Fin 32) :
    (checkedHexDigit (code.val.toUInt8 / 16)).isSome = true ∧
    (checkedHexDigit (code.val.toUInt8 % 16)).isSome = true := by
  revert code
  decide

/-- Five short controls precede each writer's fallback for the other code points. -/
def writerControl (reader : SavedReader) (code : Fin 32) : List UInt8 :=
  match code.val with
  | 8 => [92,98]
  | 9 => [92,116]
  | 10 => [92,110]
  | 12 => [92,102]
  | 13 => [92,114]
  | n =>
    let digits := controlDigits n
    match reader with
    | .spec => escapeControl code
    | .haskell => [92,117] ++ List.replicate (4 - digits.length) 48 ++ digits
    | .racket => (if n < 16 then [92,117,48,48,48] else [92,117,48,48]) ++ digits
    | .rust =>
      let high := checkedHexDigit (code.val.toUInt8 / 16)
      let low := checkedHexDigit (code.val.toUInt8 % 16)
      [92,117,48,48,high.get (checked_digits code).1,low.get (checked_digits code).2]
    | .ocaml => [92,117,48,48,hex (n / 16),hex (n % 16)]

/-- All possible control characters have the same short escape or padded lowercase digits. -/
theorem writer_control (reader : SavedReader) (code : Fin 32) :
    writerControl reader code = escapeControl code := by
  cases reader <;> revert code <;> decide

/-- The last control needs two significant digits. -/
private theorem writer_control_witness : writerControl .haskell 31 = escapeControl 31 :=
  writer_control _ _

/-- A scalar writer emits only escaped punctuation and control tokens in place of single scalars. -/
def writerScalar (reader : SavedReader) (c : Char) : List Char :=
  if h : c.toNat < 32 then fromEscape (writerControl reader ⟨c.toNat,h⟩)
  else if c.toNat = 34 then [Char.ofNat 92,c]
  else if c.toNat = 92 then [Char.ofNat 92,c]
  else [c]

/-- The decoded output characters agree even when the input contains its own delimiters. -/
theorem writer_scalar (reader : SavedReader) (c : Char) :
    writerScalar reader c = writerScalar .spec c := by
  simp only [writerScalar,writer_control]

/-- The reverse solidus is quoted independently of the following scalar. -/
private theorem writer_scalar_witness :
    writerScalar .racket (Char.ofNat 92) = writerScalar .spec (Char.ofNat 92) :=
  writer_scalar _ _

/-- The byte writers process each byte of the UTF-8 input. -/
def writerByte (reader : SavedReader) (b : UInt8) : List UInt8 :=
  if h : b.toNat < 32 then writerControl reader ⟨b.toNat,h⟩
  else if b.toNat = 34 then [92,b]
  else if b.toNat = 92 then [92,b]
  else [b]

/-- ASCII includes the two delimiters, the full range of controls and DEL. -/
private theorem ascii_output (reader : SavedReader) (n : Fin 128) :
    (String.utf8EncodeChar (Char.ofNat n.val)).flatMap (writerByte reader) =
    outputBytes (writerScalar .spec (Char.ofNat n.val)) := by
  have byte : writerByte reader = writerByte .spec := by
    funext b
    simp only [writerByte,writer_control]
  rw [byte]
  revert n
  decide

/-- No byte of a multibyte scalar is ASCII, even in a continuation position. -/
private theorem non_ascii_output (reader : SavedReader) (c : Char) (large : 128 ≤ c.toNat) :
    (String.utf8EncodeChar c).flatMap (writerByte reader) = String.utf8EncodeChar c := by
  have copy (n : Nat) (lo : 128 ≤ n) (hi : n < 256) :
      writerByte reader (UInt8.ofNat n) = [UInt8.ofNat n] := by
    have atLeast : 128 ≤ (UInt8.ofNat n).toNat := by
      rwa [UInt8.toNat_ofNat',Nat.mod_eq_of_lt hi]
    simp only [writerByte,dite_false,ite_false,show ¬ (UInt8.ofNat n).toNat < 32 by omega,
      show (UInt8.ofNat n).toNat ≠ 34 by omega,show (UInt8.ofNat n).toNat ≠ 92 by omega]
  simp only [String.utf8EncodeChar,Char.toNat_val,show ¬ c.toNat ≤ 127 by omega,ite_false]
  repeat' split
  all_goals simp (disch := omega) only [List.flatMap_cons,List.flatMap_nil,copy,List.cons_append,List.nil_append]

/-- A byte writer preserves a complete scalar or emits the escape required by the scalar writer. -/
theorem byte_output (reader : SavedReader) (c : Char) :
    (String.utf8EncodeChar c).flatMap (writerByte reader) =
    outputBytes (writerScalar .spec c) := by
  by_cases small : c.toNat < 128
  · simpa only [Char.ofNat_toNat] using ascii_output reader ⟨c.toNat,small⟩
  · rw [non_ascii_output reader c (by omega)]
    simp [writerScalar,outputBytes,show ¬ c.toNat < 32 by omega,
      show c.toNat ≠ 34 by omega,show c.toNat ≠ 92 by omega]

/-- A control after the last short escape still uses four hexadecimal digits. -/
private theorem byte_output_witness :
    (String.utf8EncodeChar (Char.ofNat 14)).flatMap (writerByte .rust) =
    outputBytes (writerScalar .spec (Char.ofNat 14)) :=
  byte_output _ _

/-- Include both delimiters in the string before emitting it. -/
def quotedText (reader : SavedReader) (text : List Char) : List Char :=
  Char.ofNat 34 :: (text.flatMap (writerScalar reader) ++ [Char.ofNat 34])

/-- The two byte writers iterate over raw UTF-8 while the other writers iterate over characters. -/
def quotedBytes (reader : SavedReader) (text : List Char) : List UInt8 :=
  match reader with
  | .rust | .ocaml => 34 :: ((outputBytes text).flatMap (writerByte reader) ++ [34])
  | _ => outputBytes (quotedText reader text)

/-- The same text is quoted by every scalar loop. -/
theorem quoted_text (reader : SavedReader) (text : List Char) :
    quotedText reader text = quotedText .spec text := by
  rw [quotedText,quotedText,show writerScalar reader = writerScalar .spec from funext (writer_scalar reader)]

/-- A quote followed by a reverse solidus is escaped twice. -/
private theorem quoted_text_witness :
    quotedText .racket [Char.ofNat 34,Char.ofNat 92] = quotedText .spec [Char.ofNat 34,Char.ofNat 92] :=
  quoted_text _ _

/-- Induction on the input preserves every escape and scalar between the delimiters. -/
theorem quoted_bytes (reader : SavedReader) (text : List Char) :
    quotedBytes reader text = outputBytes (quotedText .spec text) := by
  have raw : (outputBytes text).flatMap (writerByte reader) =
      outputBytes (text.flatMap (writerScalar .spec)) := by
    induction text with
    | nil => rfl
    | cons c cs ih =>
      change (String.utf8EncodeChar c ++ outputBytes cs).flatMap _ = _
      rw [List.flatMap_append,byte_output,ih]
      simp only [outputBytes,List.flatMap_cons,List.flatMap_append]
  cases reader <;> simp only [quotedBytes,quoted_text,raw]
  all_goals simp only [quotedText,outputBytes,List.flatMap_cons,List.flatMap_append] <;> rfl

/-- A supplementary scalar and a following line feed share a single quoted string. -/
private theorem quoted_bytes_witness :
    quotedBytes .ocaml ['𝄞',Char.ofNat 10] = outputBytes (quotedText .spec ['𝄞',Char.ofNat 10]) :=
  quoted_bytes _ _

/-- Compare unquoted keys before adding escape sequences. -/
def beforeMember (reader : SavedReader) (a b : List Char × List Char) : Bool :=
  match reader with
  | .haskell | .racket => decide (a.1 ≤ b.1)
  | .rust | .ocaml | .spec => decide (outputBytes a.1 ≤ outputBytes b.1)

/-- Sort each object with its complete child values still attached. -/
def sortedMembers (reader : SavedReader) (fields : List (List Char × List Char)) :=
  fields.mergeSort (beforeMember reader)

/-- The decoder order on scalar lists and the raw byte order induce the same sort. -/
theorem sorted_members (reader : SavedReader) (fields : List (List Char × List Char)) :
    sortedMembers reader fields = sortedMembers .spec fields := by
  have same : beforeMember reader = beforeMember .spec := by
    funext a b
    cases reader <;> simp [beforeMember,output_order]
  simp only [sortedMembers,same]

/-- Quoting the first key before sorting would give a different order. -/
private theorem sorted_members_witness :
    sortedMembers .haskell [(['!'],['1']),([Char.ofNat 8],['2'])] =
      sortedMembers .spec [(['!'],['1']),([Char.ofNat 8],['2'])] :=
  sorted_members _ _

/-- Project the actual member order to the byte order used by the specification. -/
def memberBytes (field : List Char × List Char) : List UInt8 × List UInt8 :=
  (outputBytes field.1,outputBytes field.2)

/-- Encoding commutes with sorting and retains every value beside its key. -/
theorem member_bytes (reader : SavedReader) (fields : List (List Char × List Char)) :
    (sortedMembers reader fields).map memberBytes = orderFields (fields.map memberBytes) := by
  rw [sorted_members]
  exact List.map_mergeSort (fun _ _ _ _ => rfl)

/-- A raw key may itself contain line breaks. -/
private theorem member_bytes_witness :
    (sortedMembers .racket [(['頁'],['1']),([Char.ofNat 10],['0'])]).map memberBytes =
      orderFields ([(['頁'],['1']),([Char.ofNat 10],['0'])].map memberBytes) :=
  member_bytes _ _

/-- The indexed loops place a comma before each item after the first. -/
def indexedItems (index : Nat) : List (List Char) → List Char
  | [] => []
  | item :: rest =>
    (if index = 0 then [] else [',']) ++ item ++ indexedItems (index+1) rest

/-- A nonempty suffix has one leading comma exactly when a prior item exists. -/
private theorem indexed_tail (index : Nat) (item : List Char) (rest : List (List Char)) :
    indexedItems index (item :: rest) =
      (if index = 0 then [] else [',']) ++ List.intercalate [','] (item :: rest) := by
  induction rest generalizing item index with
  | nil => simp [indexedItems]
  | cons head tail ih =>
    rw [indexedItems,ih,List.intercalate_cons_cons]
    simp [List.append_assoc]

/-- The indexed loops and the Haskell separator have no leading or trailing comma. -/
def joinedItems (reader : SavedReader) (items : List (List Char)) : List Char :=
  match reader with
  | .spec | .haskell => List.intercalate [','] items
  | .rust | .ocaml | .racket => indexedItems 0 items

/-- Every array and object uses the same separator, including the empty sequence. -/
theorem joined_items (reader : SavedReader) (items : List (List Char)) :
    joinedItems reader items = joinedItems .spec items := by
  cases reader <;> cases items <;> first | rfl | simp [joinedItems,indexed_tail]

/-- Three children exercise both internal separators. -/
private theorem joined_items_witness :
    joinedItems .rust [['1'],['2'],['3']] = joinedItems .spec [['1'],['2'],['3']] :=
  joined_items _ _

/-- A decoded name identifies exactly one value in a valid object. -/
private theorem unique_member (fields : List (List Char × List Char)) (keys : (fields.map Prod.fst).Nodup)
    (a b : List Char × List Char) (ha : a ∈ fields) (hb : b ∈ fields) (same : a.1 = b.1) : a = b := by
  induction fields with
  | nil => simp at ha
  | cons first rest ih =>
    rw [List.map_cons,List.nodup_cons] at keys
    rcases List.mem_cons.mp ha with eqA | inA <;> rcases List.mem_cons.mp hb with eqB | inB
    · exact eqA.trans eqB.symm
    · subst first
      exact False.elim (keys.1 (List.mem_map.mpr ⟨b,inB,same.symm⟩))
    · subst first
      exact False.elim (keys.1 (List.mem_map.mpr ⟨a,inA,same⟩))
    · exact ih keys.2 inA inB

/-- Iteration over an unordered dictionary cannot change the serialized fields of a valid object. -/
theorem member_permutation (reader : SavedReader) (fields other : List (List Char × List Char))
    (keys : (fields.map Prod.fst).Nodup) (perm : fields.Perm other) :
    sortedMembers reader other = sortedMembers .spec fields := by
  rw [sorted_members]
  have ordered (items : List (List Char × List Char)) :
      (sortedMembers .spec items).Pairwise (fun a b => a.1 ≤ b.1) := by
    have sorted := List.pairwise_mergeSort (le := beforeMember .spec)
      (by
        intros
        simp only [beforeMember,decide_eq_true_eq,output_order] at *
        exact List.le_trans (by assumption) (by assumption))
      (by
        intro a b
        simp only [beforeMember,Bool.or_eq_true,decide_eq_true_eq,output_order]
        exact List.le_total _ _) items
    simpa only [sortedMembers,beforeMember,decide_eq_true_eq,output_order] using sorted
  have p : (sortedMembers .spec other).Perm fields := (List.mergeSort_perm _ _).trans perm.symm
  have q : (sortedMembers .spec fields).Perm fields := List.mergeSort_perm _ _
  apply List.Perm.eq_of_pairwise _ (ordered other) (ordered fields) (p.trans q.symm)
  intro a b ha hb ab ba
  exact unique_member fields keys a b (p.mem_iff.mp ha) (q.mem_iff.mp hb) (List.le_antisymm ab ba)

/-- A hash traversal can enumerate members in the order opposite to their declaration. -/
private theorem member_permutation_witness :
    sortedMembers .racket [(['頁'],['2']),(['a'],['1'])] =
    sortedMembers .spec [(['a'],['1']),(['頁'],['2'])] :=
  member_permutation _ _ _ (by decide) (List.Perm.swap _ _ _)

/-- Decode a completed string token to compose it with adjacent ASCII delimiters. -/
def stringToken (reader : SavedReader) (text : List Char) : List Char :=
  (decode (quotedBytes reader text).toByteArray).getD []

/-- The normalization of a byte writer never takes the decoding failure branch. -/
theorem string_token (reader : SavedReader) (text : List Char) :
    stringToken reader text = quotedText .spec text := by
  have ok : decode (quotedBytes reader text).toByteArray = some (quotedText .spec text) := by
    apply (decode_exact _ _).mpr
    rw [quoted_bytes]
    rfl
  rw [stringToken,ok]
  rfl

/-- The empty string still has two quotation marks. -/
private theorem string_token_witness : stringToken .rust [] = quotedText .spec [] :=
  string_token _ _

/-- Join the quoted key and its encoded value without adding any whitespace. -/
def renderedMember (reader : SavedReader) (field : List Char × List Char) : List Char :=
  stringToken reader field.1 ++ ':' :: field.2

/-- A container uses the order of its elements, with sorting only at object boundaries. -/
def renderedObject (reader : SavedReader) (fields : List (List Char × List Char)) : List Char :=
  '{' :: (joinedItems reader ((sortedMembers reader fields).map (renderedMember reader)) ++ ['}'])

/-- A change in dictionary enumeration cannot affect a valid object's bytes. -/
theorem rendered_object (reader : SavedReader) (fields other : List (List Char × List Char))
    (keys : (fields.map Prod.fst).Nodup) (perm : fields.Perm other) :
    renderedObject reader other = renderedObject .spec fields := by
  have same : renderedMember reader = renderedMember .spec := by
    funext field
    simp only [renderedMember,string_token]
  rw [renderedObject,renderedObject,member_permutation reader fields other keys perm,joined_items,same]

/-- The slash in a key remains an ordinary scalar. -/
private theorem rendered_object_witness :
    renderedObject .ocaml [(['/'],['2']),(['a'],['1'])] =
    renderedObject .spec [(['a'],['1']),(['/'],['2'])] :=
  rendered_object _ _ _ (by decide) (List.Perm.swap _ _ _)

/-- Recursively render protocol data.
The parser's out-of-range number marker has no output token. -/
def compactChars (reader : SavedReader) : JsonDatum → List Char
  | .null => "null".toList
  | .truth true => "true".toList
  | .truth false => "false".toList
  | .text text => stringToken reader text
  | .number n => (toString n).toList
  | .otherNumber => []
  | .array items => '[' :: (joinedItems reader (items.map (compactChars reader)) ++ [']'])
  | .object fields => renderedObject reader (fields.map fun p => (p.1,compactChars reader p.2))
decreasing_by
  all_goals simp_wf
  · have bound := List.sizeOf_lt_of_mem (by assumption : _ ∈ items)
    omega
  · have bound := List.sizeOf_lt_of_mem (by assumption : p ∈ fields)
    cases p
    simp at *
    omega

/-- Recursion on strictly smaller values covers nested arrays and members at every depth. -/
theorem compact_chars (reader : SavedReader) (value : JsonDatum) :
    compactChars reader value = compactChars .spec value := by
  cases value with
  | text text => simp only [compactChars,string_token]
  | array items =>
    have same : items.map (compactChars reader) = items.map (compactChars .spec) :=
      List.map_congr_left (fun x _ => compact_chars reader x)
    rw [compactChars,compactChars,same,joined_items]
  | object fields =>
    have same : (fields.map fun p => (p.1,compactChars reader p.2)) =
        (fields.map fun p => (p.1,compactChars .spec p.2)) := by
      apply List.map_congr_left
      intro p h
      rw [compact_chars reader p.2]
    have render : renderedMember reader = renderedMember .spec := by
      funext field
      simp only [renderedMember,string_token]
    rw [compactChars,compactChars,same,renderedObject,renderedObject,sorted_members,joined_items,render]
  | truth b => cases b <;> simp only [compactChars]
  | _ => simp only [compactChars]
termination_by sizeOf value
decreasing_by
  all_goals simp_wf
  · subst value
    have bound := List.sizeOf_lt_of_mem (by assumption : x ∈ items)
    simp
    omega
  · subst value
    have bound := List.sizeOf_lt_of_mem (by assumption : p ∈ fields)
    cases p
    simp at bound ⊢
    omega

/-- Nesting preserves both a negative coordinate and a literal Boolean. -/
private theorem compact_chars_witness :
    compactChars .haskell (.array [.object [(['x'],.number (-1))],.truth true]) =
      compactChars .spec (.array [.object [(['x'],.number (-1))],.truth true]) :=
  compact_chars _ _

/-- Reject non-integral markers and integers outside the protocol representation. -/
def printableNumbers : JsonDatum → Bool
  | .number n => decide (-9223372036854775808 ≤ n ∧ n < 9223372036854775808)
  | .otherNumber => false
  | .array items => (items.map printableNumbers).all id
  | .object fields => (fields.map fun field => printableNumbers field.2).all id
  | _ => true
decreasing_by
  all_goals simp_wf
  · have bound := List.sizeOf_lt_of_mem (by assumption : _ ∈ items)
    omega
  · have bound := List.sizeOf_lt_of_mem (by assumption : field ∈ fields)
    cases field
    simp at *
    omega

/-- The response domain excludes duplicate names and all out-of-range numeric tokens. -/
def printableReply (tree : JsonDatum) : Bool :=
  uniqueKeys tree && printableNumbers tree

/-- Identifiers occupy a value position, so they cannot collide with fixed envelope keys. -/
theorem printable_reply (reader : SavedReader) (id : String) (point : Nat) (bound : point < 4194304) :
    printableReply (replyTree reader id point) = true := by
  rw [reply_tree]
  have fits : printableNumbers (.number point) = true := by
    rw [printableNumbers,decide_eq_true_eq]
    omega
  simp only [replyTree,replyEnvelope,pointReply,printableReply,uniqueKeys,printableNumbers,
    List.map_cons,List.map_nil,List.all_cons,List.all_nil] at fits ⊢
  rw [fits]
  rfl

/-- The largest interior point of the scalar budget fits the signed numeric domain. -/
private theorem printable_reply_witness :
    printableReply (replyTree .rust "refusal" 4194303) = true :=
  printable_reply _ _ _ (by decide)

/-- An accepted declaration lies strictly inside the measured UTF-8 source. -/
private theorem interior_offset (chars : List Char) (entry : JsonDatum)
    (ok : breakFields .spec chars entry = true) :
    noteNumber "offset" entry < (String.ofList chars).utf8ByteSize := by
  have value := (Bool.and_eq_true_iff.mp ok).2
  unfold noteNumber noteField at *
  cases h : noteMember "offset" entry with
  | none => rw [h] at value; contradiction
  | some item =>
    rw [h] at value
    cases item <;> try contradiction
    simp only [Option.getD_some,breakOffset,Bool.and_eq_true,decide_eq_true_eq] at value
    simp only [readOrdinal,ite_eq_left (Int.le_of_lt value.1.2.1),Option.getD_some]
    exact value.1.2.2

/-- The paragraph reader returns the original source after all checks pass. -/
private theorem accepted_identity (source value : JsonDatum)
    (passed : paragraphFields .spec (readStyle .spec) false source = .ok value) :
    value = source := by
  unfold paragraphFields measuredCheck optionResult at passed
  split at passed
  · split at passed <;> cases passed
    rfl
  · contradiction

/-- The engine can enter the numeric writer only after accepting the byte offset. -/
private theorem caller_limit (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) (point : Nat)
    (domain : assignedDomain (.paragraph value))
    (built : builderIssue reader (appendixPairs rows) value = none)
    (selected : callerOffset reader rows width ideograph value = some point) :
    point < 4194304 := by
  obtain ⟨source,valid,fields⟩ := domain
  obtain rfl := accepted_identity _ _ fields
  have limit := input_budget _ valid
  have points := offset_domain _ _ _ _ fields
  have good := construct_domain _ _ _ _ fields
  rw [builder_issue reader _ _ _ good points] at built
  rw [caller_offset reader rows width ideograph value false good] at selected
  let keys := appendixPairs rows
  have accepted : constructIssue .spec keys value = none ∧ offsetIssue .spec keys value = none := by
    change builderIssue .spec keys value = none at built
    simp only [builderIssue,breakIssue] at built
    cases shapes : constructIssue .spec keys value with
    | some => rw [shapes] at built; contradiction
    | none =>
      rw [shapes] at built
      simp only [Option.orElse_none] at built
      split at built
      · contradiction
      · cases declared : offsetIssue .spec keys value with
        | some => rw [declared] at built; contradiction
        | none => exact ⟨rfl,rfl⟩
  rw [refused_offset reader keys _ value (Bool.and_eq_true_iff.mp good).1 points accepted.1 accepted.2] at selected
  simp only [refusedOffset,firstBlocked] at selected
  have present := (List.mem_filter.mp (List.min?_eq_some_iff.mp selected).1).1
  obtain ⟨entry,mem,rfl⟩ := List.mem_map.mp present
  exact Nat.lt_of_lt_of_le (interior_offset _ _ (List.all_eq_true.mp points entry mem)) limit

/-- The transport adds exactly one line feed after the completed JSON token. -/
def compactJson (reader : SavedReader) (tree : JsonDatum) : String :=
  String.ofList (compactChars reader tree)

/-- All four writers return the same text for an assembled tree. -/
theorem compact_json (reader : SavedReader) (tree : JsonDatum) :
    compactJson reader tree = compactJson .spec tree := by
  rw [compactJson,compactJson,compact_chars reader]

/-- The same writer is used by document and paragraph envelopes. -/
private theorem compact_json_witness :
    compactJson .rust (replyFields documentProtocol "id" (.array [])) =
    compactJson .spec (replyFields documentProtocol "id" (.array [])) :=
  compact_json _ _

/-- Expose whether a projected response is in the domain of the native writers. -/
def nativeRecord (reader : SavedReader) (value : JsonDatum) : Option (List UInt8) :=
  if printableReply value then some ((compactJson reader value).toUTF8.data.toList ++ [10]) else none

/-- A refusal selected on an accepted paragraph can always be written as one complete record. -/
theorem native_record (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) (id : String) (point : Nat)
    (domain : assignedDomain (.paragraph value))
    (built : builderIssue reader (appendixPairs rows) value = none)
    (selected : callerOffset reader rows width ideograph value = some point) :
    nativeRecord reader (replyTree reader id point) =
      some ((compactJson .spec (replyTree .spec id point)).toUTF8.data.toList ++ [10]) := by
  have bound := caller_limit reader rows width ideograph value point domain built selected
  rw [nativeRecord,printable_reply reader id point bound,reply_tree,compact_json reader]
  rfl

/-- A mandatory break splits a two-cluster formula without a math token at either edge. -/
private def splitFormulaRequest : JsonDatum :=
  let span (n : Int) := JsonDatum.object [("range".toList,.array [.number n,.number (n+1)]),
    ("advance".toList,.number 8)]
  let formula := JsonDatum.object [("kind".toList,.text "formula".toList),
    ("range".toList,.array [.number 0,.number 2])]
  .object [("source".toList,.text ['a','b']),("frame".toList,.text "proportional".toList),
    ("size".toList,.object [("inline".toList,.number 8),("block".toList,.number 8)]),
    ("clusters".toList,.array [span 0,span 1]),("constructs".toList,.array [formula]),
    ("breaks".toList,.array [.object [("offset".toList,.number 1),("kind".toList,.text "mandatory".toList)]]),
    ("line_extent".toList,.number 96),("writing_mode".toList,.text "horizontal-tb".toList)]

/-- The witness passes the real paragraph and builder checks before selecting its refused point. -/
private theorem native_record_witness :
    nativeRecord .rust (replyTree .rust "x" 1) =
      some ((compactJson .spec (replyTree .spec "x" 1)).toUTF8.data.toList ++ [10]) := by
  apply native_record .rust [] (fun _ => none) (fun _ => false) splitFormulaRequest
  · refine ⟨splitFormulaRequest,?_,rfl⟩
    simp [splitFormulaRequest,wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel
  · decide +kernel
  · decide +kernel

/-- The continuation is needed only for a document or a paragraph that goes on to composition. -/
def compactRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : StyledContent) : List (List UInt8) → Transcript :=
  replyRun reader rows width ideograph (compactJson reader) next

/-- The visible record, diagnostic prefix and exit status are independent of the native JSON writer. -/
theorem compact_run (reader : SavedReader) (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool) (next : StyledContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    compactRun reader rows width ideograph next chunks =
    compactRun .spec rows width (fun _ => false) next parts := by
  rw [compactRun,compactRun,show compactJson reader = compactJson .spec from funext (compact_json reader)]
  exact reply_run reader rows checked _ _ _ _ chunks parts bytes

/-- The first split occurs inside the protocol name. -/
private theorem compact_run_witness :
    compactRun .haskell [] (fun _ => none) (fun _ => true) (fun _ => blockMarker)
      [refusedRequest.take 17,refusedRequest.drop 17] =
    compactRun .spec [] (fun _ => none) (fun _ => false) (fun _ => blockMarker) [refusedRequest] :=
  compact_run .haskell [] (by decide) _ _ _ [refusedRequest.take 17,refusedRequest.drop 17] [refusedRequest] (by simp)

/-- All six pairs agree through the complete serialized refusal and proceed with the same continuation. -/
theorem compact_pairs (rows : ClassRows) (checked : singleMathRows rows = true)
    (width : Char → Option Char) (ideograph : Char → Bool)
    (next : StyledContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (compactRun .rust rows width ideograph next r)
      (compactRun .haskell rows width ideograph next h)
      (compactRun .ocaml rows width ideograph next o)
      (compactRun .racket rows width ideograph next k) := by
  rw [compact_run .rust rows checked _ _ _ r r rfl,compact_run .haskell rows checked _ _ _ h r hsBytes.symm,
    compact_run .ocaml rows checked _ _ _ o r mlBytes.symm,compact_run .racket rows checked _ _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The same formula spans different chunks in the four readers. -/
private theorem compact_pairs_witness :
    sixTranscripts (compactRun .rust [] (fun _ => some '=') (fun _ => false)
      (fun _ => blockMarker) [refusedRequest])
      (compactRun .haskell [] (fun _ => some '=') (fun _ => false)
      (fun _ => blockMarker) [refusedRequest.take 17,refusedRequest.drop 17])
      (compactRun .ocaml [] (fun _ => some '=') (fun _ => false)
      (fun _ => blockMarker) [refusedRequest,[]])
      (compactRun .racket [] (fun _ => some '=') (fun _ => false)
      (fun _ => blockMarker) [[],refusedRequest]) :=
  compact_pairs [] (by decide) (fun _ => some '=') (fun _ => false)
    (fun _ => blockMarker) [refusedRequest] [refusedRequest.take 17,refusedRequest.drop 17]
    [refusedRequest,[]] [[],refusedRequest] (by simp) (by simp) (by simp)

/-- Sorting the fixed envelope moves the identifier to the front and the revision to the end. -/
private theorem envelope_order (p s i r : List Char) :
    sortedMembers .spec [("protocol".toList,p),("spec".toList,s),("id".toList,i),("response".toList,r)] =
      [("id".toList,i),("protocol".toList,p),("response".toList,r),("spec".toList,s)] := by
  have perm : [("id".toList,i),("protocol".toList,p),("response".toList,r),("spec".toList,s)].Perm
      [("protocol".toList,p),("spec".toList,s),("id".toList,i),("response".toList,r)] := by
    apply List.Perm.trans (List.Perm.swap _ _ _)
    apply List.Perm.cons
    apply List.Perm.trans (List.Perm.cons _ (List.Perm.swap _ _ _))
    exact List.Perm.swap _ _ _
  rw [member_permutation .spec _ _ (by simp <;> decide +kernel) perm]
  apply List.mergeSort_of_pairwise
  simp [beforeMember] <;> decide +kernel

/-- The inner object is already in byte order. -/
private theorem inner_order (code bounds : List Char) :
    sortedMembers .spec [("code".toList,code),("range".toList,bounds)] =
    [("code".toList,code),("range".toList,bounds)] := by
  apply List.mergeSort_of_pairwise
  simp [beforeMember] <;> decide +kernel

/-- The only field in the payload is the refusal. -/
private theorem single_order (entry : List Char × List Char) : sortedMembers .spec [entry] = [entry] :=
  List.mergeSort_singleton _

/-- The fixed response contains sorted objects, a repeated byte offset and a single line feed. -/
private theorem compact_record_example :
    nativeRecord .rust (replyTree .rust "x" 1) =
      some ("{\"id\":\"x\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"response\":{\"refusal\":{\"code\":\"input.break-inside-construct\",\"range\":[1,1]}},\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\"}\n".toUTF8.data.toList) := by
  rw [native_record_witness]
  have member : renderedMember .spec = fun field => quotedText .spec field.1 ++ ':' :: field.2 := by
    funext field
    rw [renderedMember,string_token]
  simp only [compactJson,replyTree,replyEnvelope,pointReply,compactChars,List.map_cons,List.map_nil,
    renderedObject,member,string_token,envelope_order,inner_order,single_order]
  decide +kernel

end Jlreq.Wire
