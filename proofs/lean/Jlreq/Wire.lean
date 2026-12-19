-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Conformance stream framing

RFC 8259 section 2 defines the four whitespace bytes.
The conformance protocol skips lines made up entirely of those bytes.
-/

namespace Jlreq.Wire

/-- Test each byte before ignoring a line. -/
def blank (bytes : List UInt8) : Bool :=
  bytes.all fun b => b == 32 || b == 9 || b == 10 || b == 13

/-- Any byte outside the RFC alphabet prevents skipping the line. -/
theorem blank_exact (bytes : List UInt8) :
    blank bytes = true ↔ bytes ⊆ [32, 9, 10, 13] := by
  simp [blank, List.all_eq_true, or_assoc]
  constructor
  · intro h x hx
    simpa using h x hx
  · intro h x hx
    simpa using h hx

/-- The result survives a split even inside a multibyte scalar. -/
theorem blank_append (left right : List UInt8) :
    blank (left ++ right) = (blank left && blank right) := by
  simp [blank]

/-- The whitespace alphabet contains a tab. -/
private theorem blank_exact_witness :
    blank [9] = true ↔ [9] ⊆ ([32, 9, 10, 13] : List UInt8) :=
  blank_exact [9]

/-- Split the UTF-8 encoding of U+3000 after its first byte. -/
private theorem blank_append_witness :
    blank ([227] ++ [128, 128]) = (blank [227] && blank [128, 128]) :=
  blank_append [227] [128, 128]

/-- A malformed scalar anywhere invalidates the entire message. -/
def decode (bytes : ByteArray) : Option (List Char) :=
  bytes.utf8Decode?.map Array.toList

/-- Every accepted line encodes exactly the characters returned, including U+FFFD. -/
theorem decode_exact (bytes : ByteArray) (chars : List Char) :
    decode bytes = some chars ↔ chars.utf8Encode = bytes := by
  constructor
  · intro h
    obtain ⟨decoded, ok, rfl⟩ := Option.map_eq_some_iff.mp h
    have valid := ByteArray.isSome_utf8Decode?_iff.mp (by rw [ok]; rfl)
    obtain ⟨cs, rfl⟩ := valid
    simp at ok
    subst decoded
    simp
  · rintro rfl
    simp [decode]

/-- Starting the malformed suffix after complete scalars preserves the rejection. -/
theorem invalid_suffix (prior : List Char) (tail : ByteArray)
    (invalid : ¬ tail.IsValidUTF8) : decode (prior.utf8Encode ++ tail) = none := by
  have bad : ¬ (prior.utf8Encode ++ tail).IsValidUTF8 := by
    induction prior with
    | nil => simpa
    | cons c cs ih =>
      rw [List.utf8Encode_cons, ByteArray.append_assoc,
        ByteArray.isValidUTF8_utf8Encode_singleton_append_iff]
      exact ih
  cases result : decode (prior.utf8Encode ++ tail) with
  | none => rfl
  | some chars => exact (bad ⟨chars, ((decode_exact _ _).mp result).symm⟩).elim

/-- U+FFFD itself has a valid encoding. -/
private theorem decode_exact_witness :
    decode [Char.ofNat 65533].utf8Encode = some [Char.ofNat 65533] ↔
      [Char.ofNat 65533].utf8Encode = [Char.ofNat 65533].utf8Encode :=
  decode_exact [Char.ofNat 65533].utf8Encode [Char.ofNat 65533]

/-- A byte of 255 inside a quoted identifier invalidates the entire line. -/
private theorem invalid_suffix_witness :
    decode ("{\"id\":\"".toList.utf8Encode ++ [255, 34, 125].toByteArray) = none :=
  invalid_suffix "{\"id\":\"".toList [255, 34, 125].toByteArray
    (by rw [← ByteArray.validateUTF8_eq_true_iff]; decide)

/-- Order fields by the UTF-8 bytes of the unescaped key.
The second component carries an already encoded value, including any array order. -/
def orderFields (fields : List (List UInt8 × List UInt8)) : List (List UInt8 × List UInt8) :=
  fields.mergeSort (fun a b => decide (a.1 ≤ b.1))

/-- Rendering an object retains every key with its value in bytewise key order. -/
theorem key_order (fields : List (List UInt8 × List UInt8)) :
    (orderFields fields).Perm fields ∧ (orderFields fields).Pairwise (fun a b => a.1 ≤ b.1) := by
  refine ⟨List.mergeSort_perm _ _, ?_⟩
  have ordered := List.pairwise_mergeSort
    (le := fun (a b : List UInt8 × List UInt8) => decide (a.1 ≤ b.1))
    (by
      intro a b c
      simp only [decide_eq_true_eq]
      exact List.le_trans)
    (by
      intro a b
      simp only [Bool.or_eq_true, decide_eq_true_eq]
      exact List.le_total _ _)
    fields
  simpa only [orderFields, decide_eq_true_eq] using ordered

/-- The bytes for a Japanese key follow the bytes for an ASCII key. -/
private theorem key_order_witness :
    (orderFields [([230, 151, 165], [49]), ([105, 100], [50])]).Perm
      [([230, 151, 165], [49]), ([105, 100], [50])] ∧
    (orderFields [([230, 151, 165], [49]), ([105, 100], [50])]).Pairwise
      (fun a b => a.1 ≤ b.1) :=
  key_order [([230, 151, 165], [49]), ([105, 100], [50])]

/-- A digit of a lowercase hexadecimal escape. -/
def hex (n : Nat) : UInt8 :=
  (if n < 10 then n + 48 else n + 87).toUInt8

/-- The wire representation of U+0000 through U+001F. -/
def escapeControl (control : Fin 32) : List UInt8 :=
  match control.val with
  | 8 => [92, 98]
  | 9 => [92, 116]
  | 10 => [92, 110]
  | 12 => [92, 102]
  | 13 => [92, 114]
  | n => [92, 117, 48, 48, hex (n / 16), hex (n % 16)]

/-- Read a lowercase hexadecimal digit in a response. -/
def hexValue (byte : UInt8) : Option Nat :=
  if 48 ≤ byte ∧ byte ≤ 57 then some (byte.toNat - 48)
  else if 97 ≤ byte ∧ byte ≤ 102 then some (byte.toNat - 87)
  else none

/-- Decode a single control escape at a known string boundary. -/
def readControl (bytes : List UInt8) : Option Nat :=
  match bytes with
  | [92, 98] => some 8
  | [92, 116] => some 9
  | [92, 110] => some 10
  | [92, 102] => some 12
  | [92, 114] => some 13
  | [92, 117, 48, 48, a, b] => do
    let hi ← hexValue a
    let lo ← hexValue b
    if hi < 2 then some (hi * 16 + lo) else none
  | _ => none

/-- All 32 controls round trip without placing any raw control byte in the response. -/
theorem escape_control (control : Fin 32) :
    readControl (escapeControl control) = some control.val ∧
    (escapeControl control).all (fun byte => decide (32 ≤ byte.toNat)) = true := by
  revert control
  decide

/-- ESC exercises an alphabetic hexadecimal digit. -/
private theorem escape_control_witness :
    readControl (escapeControl 27) = some 27 ∧
    (escapeControl 27).all (fun byte => decide (32 ≤ byte.toNat)) = true :=
  escape_control 27

/-- Encoded lines and diagnostics of a single successful paragraph. -/
abbrev Items := List (List UInt8) × List (List UInt8)

/-- Combine paragraphs without editing the bytes of a line or diagnostic.
Absence of a paragraph result represents refusal at that identifier. -/
def migrate : List (String × Option Items) →
    Except String (List (String × List UInt8) × List (String × List UInt8))
  | [] => .ok ([], [])
  | (id, none) :: _ => .error id
  | (id, some (ls, ds)) :: tail =>
    match migrate tail with
    | .error key => .error key
    | .ok (rows, notes) => .ok (ls.map (Prod.mk id) ++ rows, ds.map (Prod.mk id) ++ notes)

/-- Migration preserves both nested orders and every byte of each item. -/
theorem migrate_blocks (blocks : List (String × Items)) :
    migrate (blocks.map (fun b => (b.1, some b.2))) =
      .ok (blocks.flatMap (fun b => b.2.1.map (Prod.mk b.1)),
           blocks.flatMap (fun b => b.2.2.map (Prod.mk b.1))) := by
  induction blocks with
  | nil => rfl
  | cons b bs ih =>
    rcases b with ⟨id, ls, ds⟩
    simp [migrate, ih]

/-- Refusal discards the successful prefix and takes precedence over every later outcome. -/
theorem first_refusal (prefixes : List (String × Items)) (id : String)
    (tail : List (String × Option Items)) :
    migrate (prefixes.map (fun b => (b.1, some b.2)) ++ (id, none) :: tail) = .error id := by
  induction prefixes with
  | nil => rfl
  | cons b bs ih =>
    rcases b with ⟨key, ls, ds⟩
    simp [migrate, ih]

/-- Reverse alphabetical identifiers and two distinct item sequences. -/
private theorem migrate_blocks_witness :
    migrate [("z", some ([[1], [2]], [[3]])), ("a", some ([[4]], []))] =
      .ok ([("z", [1]), ("z", [2]), ("a", [4])], [("z", [3])]) :=
  migrate_blocks [("z", [[1], [2]], [[3]]), ("a", [[4]], [])]

/-- Two refusals follow a successful block. -/
private theorem first_refusal_witness :
    migrate [("a", some ([[1]], [])), ("b", none), ("c", none)] = .error "b" :=
  first_refusal [("a", [[1]], [])] "b" [("c", none)]

/-- A continuation crosses the boundary exactly when the two column addresses differ. -/
def link (here other : Nat × Nat) : Option (Nat × Nat) :=
  if here = other then none else some other

/-- Each fragment's link targets the opposite column and both links are absent within one column. -/
theorem reciprocal (left right : Nat × Nat) :
    (link left right = none ∧ link right left = none ↔ left = right) ∧
    (link left right = some right ∧ link right left = some left ↔ left ≠ right) := by
  by_cases h : left = right
  · subst right
    simp [link]
  · simp [link, h, Ne.symm h]

/-- The first two columns of a single spread have reciprocal links. -/
private theorem reciprocal_witness :
    (link (1, 0) (1, 1) = none ∧ link (1, 1) (1, 0) = none ↔ (1, 0) = ((1, 1) : Nat × Nat)) ∧
    (link (1, 0) (1, 1) = some (1, 1) ∧ link (1, 1) (1, 0) = some (1, 0) ↔
      (1, 0) ≠ ((1, 1) : Nat × Nat)) := by
  exact reciprocal (1, 0) (1, 1)

/-- Diagnostic for a repeated identifier in the document namespace. -/
def duplicateName : String := "duplicate block identifier"

/-- Check all names before looking up any byte offset in the body. -/
def referenceError (ids : List String) (body refs : List (String × Nat)) : Option String :=
  if ids.Nodup then
    if refs.all (fun mark => body.contains mark) then none
    else some "a footnote must reference the start of a body cluster"
  else some duplicateName

/-- A document passes exactly when every name is unique and every reference is a body mark. -/
theorem valid_references (ids : List String) (body refs : List (String × Nat)) :
    referenceError ids body refs = none ↔ ids.Nodup ∧ refs ⊆ body := by
  have marks : refs.all (fun mark => body.contains mark) = true ↔ refs ⊆ body := by
    simp only [List.all_eq_true, List.contains_iff_mem]
    exact ⟨fun h _ hx => h _ hx, fun h _ hx => h hx⟩
  by_cases unique : ids.Nodup
  · unfold referenceError
    rw [ite_eq_left unique]
    by_cases present : refs ⊆ body
    · rw [ite_eq_left (marks.mpr present)]
      exact iff_of_true rfl ⟨unique, present⟩
    · rw [ite_eq_right (fun ok => present (marks.mp ok))]
      exact iff_of_false (by decide) (fun pair => present pair.2)
  · simp [referenceError, unique]

/-- A duplicate name takes priority even if the first note has a broken reference. -/
theorem name_priority (id : String) (middle tail : List String) (body refs : List (String × Nat)) :
    referenceError (id :: (middle ++ id :: tail)) body refs = some duplicateName := by
  simp [referenceError, List.nodup_cons]

/-- A valid mark at the start of a second cluster. -/
private theorem valid_references_witness :
    referenceError ["p", "note"] [("p", 0), ("p", 3)] [("p", 3)] = none ↔
      ["p", "note"].Nodup ∧ [("p", 3)] ⊆ ([("p", 0), ("p", 3)] : List (String × Nat)) :=
  valid_references ["p", "note"] [("p", 0), ("p", 3)] [("p", 3)]

/-- A duplicate block identifier and missing reference together. -/
private theorem name_priority_witness :
    referenceError ["p", "note", "p"] [("p", 0)] [("absent", 1)] = some duplicateName :=
  name_priority "p" ["note"] [] [("p", 0)] [("absent", 1)]

/-- Select the measure after validating individual fixed point values. -/
def replayMeasure : Bool → Option Nat → Option Nat → Option Nat → Option Nat → Option Nat →
    Option (Nat ⊕ Nat × Nat × Nat × Nat)
  | _, some extent, none, none, none, none => some (.inl extent)
  | true, none, some chars, some lines, some columns, some gap =>
      some (.inr (chars, lines, columns, gap))
  | _, _, _, _, _, _ => none

/-- Each accepted header identifies a unique set of dimensions without inferring absent values. -/
theorem replay_measure (document : Bool) (extent chars lines columns gap : Option Nat)
    (result : Nat ⊕ Nat × Nat × Nat × Nat) :
    replayMeasure document extent chars lines columns gap = some result ↔
      (match result with
       | .inl width => extent = some width ∧ chars = none ∧ lines = none ∧ columns = none ∧ gap = none
       | .inr (c, l, k, g) => document = true ∧ extent = none ∧ chars = some c ∧ lines = some l ∧
           columns = some k ∧ gap = some g) := by
  cases result with
  | inl width =>
    cases extent <;> cases chars <;> cases lines <;> cases columns <;> cases gap <;>
      cases document <;> simp [replayMeasure]
  | inr grid =>
    obtain ⟨c, l, k, g⟩ := grid
    cases extent <;> cases chars <;> cases lines <;> cases columns <;> cases gap <;>
      cases document <;> simp [replayMeasure]

/-- A two-column request with a fractional column gap in units of one sixty-fourth. -/
private theorem replay_measure_witness :
    replayMeasure true none (some 3) (some 2) (some 2) (some 464) = some (.inr (3, 2, 2, 464)) ↔
      true = true ∧ (none : Option Nat) = none ∧ some 3 = some 3 ∧ some 2 = some 2 ∧
        some 2 = some 2 ∧ some 464 = some 464 :=
  replay_measure true none (some 3) (some 2) (some 2) (some 464) (.inr (3, 2, 2, 464))

/-- Reconstruct the paragraph role after parsing all heading and reference fields. -/
def replayRole : Option Nat → Option String → Option Nat → Option (Option Nat ⊕ String × Nat)
  | none, none, none => some (.inl none)
  | some h, none, none => some (.inl (some h))
  | none, some id, some byte => some (.inr (id, byte))
  | _, _, _ => none

/-- Every accepted record has exactly the fields for its role. -/
theorem replay_role (h : Option Nat) (id : Option String) (byte : Option Nat)
    (r : Option Nat ⊕ String × Nat) :
    replayRole h id byte = some r ↔
      (match r with
       | .inl title => (h, id, byte) = (title, none, none)
       | .inr (key, offset) => (h, id, byte) = (none, some key, some offset)) := by
  cases h <;> cases id <;> cases byte <;> rcases r with title | ⟨key, atByte⟩ <;> simp [replayRole]

/-- An offset of zero is present and cannot encode an ordinary paragraph. -/
private theorem replay_role_witness :
    replayRole none (some "p") (some 0) = some (.inr ("p", 0)) ↔
      (none, some "p", some 0) = ((none : Option Nat), some "p", some 0) :=
  replay_role none (some "p") (some 0) (.inr ("p", 0))

/-- Resolve a relative mark with the source length bounded by the address space. -/
def resolveMark (limit start stop offset : Nat) (boundaries : List Nat) : Option Nat :=
  let byte := start + offset
  if byte ≤ limit ∧ start ≤ byte ∧ byte < stop ∧ byte ∈ boundaries then some byte else none

/-- Overflow and a mark on the end separator cannot resolve to an interior boundary. -/
theorem resolve_mark (limit start stop offset byte : Nat) (boundaries : List Nat)
    (source : stop ≤ limit) :
    resolveMark limit start stop offset boundaries = some byte ↔
    byte = start + offset ∧ offset < stop - start ∧ byte ∈ boundaries := by
  unfold resolveMark
  simp only
  split
  · rename_i accepted
    simp only [Option.some.injEq]
    constructor
    · rintro rfl
      exact ⟨rfl, by omega, accepted.2.2.2⟩
    · intro h
      exact h.1.symm
  · simp only [reduceCtorEq, false_iff]
    rintro ⟨rfl, inside, marked⟩
    rename_i refused
    exact refused ⟨by omega, by omega, by omega, marked⟩

/-- The second ideograph after a one-byte paragraph separator. -/
private theorem resolve_mark_witness :
    resolveMark 10 4 10 3 [0,3,4,7,10] = some 7 ↔
    7 = 4 + 3 ∧ 3 < 10 - 4 ∧ 7 ∈ [0,3,4,7,10] :=
  resolve_mark 10 4 10 3 7 [0,3,4,7,10] (by decide)

/-- Remaining line and stream capacities, or a failure identified by its scope.
A true flag marks the line limit and a false flag marks the stream limit. -/
abbrev Capacity := Bool ⊕ Nat × Nat

/-- Account for content and the trailing delimiter, preserving the earliest failure. -/
def charge : Capacity → Nat → Nat → Capacity
  | .inl failure, _, _ => .inl failure
  | .inr (line, stream), content, extra =>
    if content > line ∧ (¬ content + extra > stream ∨ line < stream) then .inl true
    else if content + extra > stream then .inl false
    else .inr (line - content, stream - (content + extra))

/-- The stream wins a tie at the first excess byte, including a terminating LF. -/
theorem charge_first (line stream content extra : Nat) :
    charge (.inr (line, stream)) content extra = .inl false ↔
      stream + 1 ≤ content + extra ∧ (line + 1 > content ∨ stream + 1 ≤ line + 1) := by
  rw [charge]
  split
  · simp
    omega
  · split <;> simp <;> omega

/-- A read boundary before the delimiter preserves the capacities and both kinds of error. -/
theorem charge_split (start : Capacity) (left right extra : Nat) :
    charge (charge start left 0) right extra = charge start (left + right) extra := by
  cases start with
  | inl failure => rfl
  | inr pair =>
    obtain ⟨line, stream⟩ := pair
    rw [charge, Nat.add_zero, charge]
    split
    · rw [charge, ite_eq_left (by omega)]
    · split
      · rw [charge, ite_eq_right (by omega), ite_eq_left (by omega)]
      · rw [charge]
        split
        · rw [ite_eq_left (by omega)]
        · split
          · rw [ite_eq_right (by omega), ite_eq_left (by omega)]
          · rw [ite_eq_right (by omega), ite_eq_right (by omega)]
            congr 2 <;> omega

/-- Both budgets run out together at byte three. -/
private theorem charge_first_witness :
    charge (.inr (2, 2)) 4 1 = .inl false ↔
      2 + 1 ≤ 4 + 1 ∧ (2 + 1 > 4 ∨ 2 + 1 ≤ 2 + 1) :=
  charge_first 2 2 4 1

/-- A read of four bytes followed by LF can cross two different limits. -/
private theorem charge_split_witness :
    charge (charge (.inr (2, 4)) 4 0) 0 1 = charge (.inr (2, 4)) (4 + 0) 1 :=
  charge_split (.inr (2, 4)) 4 0 1

/-- One answer is a compact line, including an in-band layout refusal.
A protocol error carries the first diagnostic instead. -/
abbrev Reply := List UInt8 ⊕ List UInt8

/-- A line handler sees exactly one nonblank, valid UTF-8 input. -/
abbrev Handler := Nat → List Char → Reply

/-- Keep the input and response prefixes in reverse order. -/
structure Reader where
  /-- Remaining stream capacity. -/
  stream : Nat
  /-- Remaining nonblank messages. -/
  messages : Nat
  /-- Current line number starting at one. -/
  number : Nat
  /-- Bytes collected since the last delimiter. -/
  bytes : List UInt8
  /-- Responses written before a possible error. -/
  replies : List (List UInt8)
  /-- The first diagnostic, with its terminating line feed. -/
  error : Option (List UInt8)

/-- Encode a complete engine diagnostic. -/
def diagnostic (message : String) : List UInt8 :=
  ("jlreq: " ++ message ++ "\n").toUTF8.data.toList

/-- Record a failure without touching the responses already sent. -/
def stop (s : Reader) (message : String) : Reader :=
  { s with error := some (diagnostic message) }

/-- Deliver a complete record even when the last line lacks a delimiter. -/
def dispatch (answer : Handler) (s : Reader) : Reader :=
  let raw := s.bytes.reverse
  let next := { s with bytes := [], number := s.number + 1 }
  match decode ⟨raw.toArray⟩ with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if blank raw then next
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else match answer s.number chars with
      | .inl failure => { s with error := some failure }
      | .inr line => { next with messages := s.messages - 1, replies := line :: s.replies }

/-- Apply the stream charge before handling a delimiter or charging the line. -/
def byteStep (answer : Handler) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = 0 then stop s "input exceeds the 268435456 byte total limit"
  else
    let charged := { s with stream := s.stream - 1 }
    if byte = 10 then dispatch answer charged
    else if s.bytes.length = 1048576 then stop s "input message exceeds the 1048576 byte line limit"
    else { charged with bytes := byte :: s.bytes }

/-- Read a finite sequence of bytes without finalizing a partial record. -/
def feed (answer : Handler) (s : Reader) (input : List UInt8) : Reader :=
  input.foldl (byteStep answer) s

/-- Finalize a pending record exactly once and retain the response prefix on error. -/
def close (answer : Handler) (s : Reader) : List (List UInt8) × List UInt8 × Nat :=
  let last := if s.error.isSome || s.bytes.isEmpty then s else dispatch answer s
  match last.error with
  | none => (last.replies.reverse, [], 0)
  | some failure => (last.replies.reverse, failure, 2)

/-- Process consecutive reads with no bound on their length or count. -/
def readStream (answer : Handler) (chunks : List (List UInt8)) :
    List (List UInt8) × List UInt8 × Nat :=
  close answer (chunks.foldl (feed answer) ⟨268435456, 200000, 1, [], [], none⟩)

/-- Splitting anywhere, including within UTF-8 or a JSON escape, preserves every state field. -/
theorem read_chunks (answer : Handler) (s : Reader) (chunks : List (List UInt8)) :
    chunks.foldl (feed answer) s = feed answer s chunks.flatten := by
  induction chunks generalizing s with
  | nil => rfl
  | cons part rest ih =>
    rw [List.foldl_cons, ih, List.flatten_cons]
    simp [feed, List.foldl_append]

/-- Arbitrary chunking preserves the exact output lines, diagnostic bytes and exit code. -/
theorem stream_partition (answer : Handler) (left right : List (List UInt8))
    (same : left.flatten = right.flatten) :
    readStream answer left = readStream answer right := by
  unfold readStream
  rw [read_chunks, read_chunks, same]

/-- An error prevents any later input or the end of input from changing earlier output. -/
theorem stream_error (answer : Handler) (s : Reader) (failure more : List UInt8)
    (stopped : s.error = some failure) :
    close answer (feed answer s more) = (s.replies.reverse, failure, 2) := by
  induction more with
  | nil => simp [feed, close, stopped]
  | cons b rest ih =>
    have halt : byteStep answer s b = s := by simp [byteStep, stopped]
    simpa only [feed, List.foldl_cons, halt] using ih

/-- Keep bytes from a previous read in the buffer while receiving a delimiter. -/
private theorem read_chunks_witness :
    [[10], [32]].foldl (feed (fun _ _ => .inr [10]))
      ⟨2, 1, 2, [9], [], none⟩ =
      feed (fun _ _ => .inr [10]) ⟨2, 1, 2, [9], [], none⟩
        ([[10], [32]] : List (List UInt8)).flatten :=
  read_chunks (fun _ _ => .inr [10]) ⟨2, 1, 2, [9], [], none⟩ [[10], [32]]

/-- The split falls inside a scalar in the last unterminated line. -/
private theorem stream_partition_witness :
    readStream (fun _ _ => .inr [10]) [[227], [], [128, 128]] =
      readStream (fun _ _ => .inr [10]) [[227, 128, 128]] :=
  stream_partition (fun _ _ => .inr [10]) [[227], [], [128, 128]] [[227, 128, 128]] rfl

/-- Keep one reply when the error precedes the next delimiter. -/
private theorem stream_error_witness :
    close (fun _ _ => .inr [10])
      (feed (fun _ _ => .inr [10]) ⟨2, 1, 2, [], [[123, 125, 10]], some [33, 10]⟩ [10]) =
        ([[123, 125, 10]], [33, 10], 2) :=
  stream_error (fun _ _ => .inr [10]) ⟨2, 1, 2, [], [[123, 125, 10]], some [33, 10]⟩
    [33, 10] [10] rfl

/-- Record whether a key repeats in its own object, even in a value below a repeated field. -/
def repeated : List (List Char) → Bool
  | [] => false
  | name :: rest => rest.contains name || repeated rest

/-- Delay the key check until the reader has consumed the whole text. -/
def jsonFault (complete : Bool) (objects : List (List (List Char))) : Option Bool :=
  if complete then
    if objects.any repeated then some true else none
  else some false

/-- A repeated name occurs precisely when the decoded keys fail pairwise distinction. -/
theorem repeated_exact (names : List (List Char)) :
    repeated names = false ↔ names.Nodup := by
  induction names with
  | nil => simp [repeated]
  | cons name rest ih =>
    simp [repeated, ih, List.nodup_cons]

/-- Checking a complete text allows the same name to appear in separate objects. -/
theorem key_scope (objects : List (List (List Char))) :
    jsonFault true objects = none ↔ (objects.all fun names => decide names.Nodup) = true := by
  simp [jsonFault, List.all_eq_true, repeated_exact]

/-- Even an earlier duplicate cannot hide a broken suffix. -/
theorem syntax_first (complete : Bool) (objects : List (List (List Char))) :
    jsonFault complete objects = some false ↔ complete = false := by
  cases complete <;> cases h : objects.any repeated <;> simp [jsonFault, h]

/-- A supplementary character can be a repeated key. -/
private theorem repeated_exact_witness :
    repeated [[Char.ofNat 126980], [Char.ofNat 126980]] = false ↔
      [[Char.ofNat 126980], [Char.ofNat 126980]].Nodup :=
  repeated_exact [[Char.ofNat 126980], [Char.ofNat 126980]]

/-- A child can reuse its parent's key. -/
private theorem key_scope_witness :
    jsonFault true [[['x']], [['x']]] = none ↔
      ([[['x']], [['x']]].all fun names => decide names.Nodup) = true :=
  key_scope [[['x']], [['x']]]

/-- A syntax error wins even when the empty key occurs twice. -/
private theorem syntax_first_witness :
    jsonFault false [[[], []]] = some false ↔ false = false :=
  syntax_first false [[[], []]]

/-- Interpret the integer token only after its minus sign and decimal digits have been read. -/
def integerToken (negative : Bool) (magnitude : Nat) (fraction power : Bool) : Option Int :=
  if fraction || power then none
  else if magnitude < 9223372036854775808 ∨ (negative ∧ magnitude = 9223372036854775808) then
    some (if negative then -(magnitude : Int) else (magnitude : Int))
  else none

/-- Both signed endpoints fit exactly, and the spelling may contain neither a point nor an exponent. -/
theorem token_range (negative : Bool) (magnitude : Nat) (fraction power : Bool) :
    (integerToken negative magnitude fraction power).isSome = true ↔
      fraction = false ∧ power = false ∧
        (-9223372036854775808 : Int) ≤ (if negative then -(magnitude : Int) else (magnitude : Int)) ∧
        (if negative then -(magnitude : Int) else (magnitude : Int)) ≤ (9223372036854775807 : Int) := by
  cases negative <;> cases fraction <;> cases power <;> simp [integerToken] <;> omega

/-- A negative sign on an integer zero cannot change its value. -/
theorem token_zero (negative : Bool) :
    integerToken negative 0 false false = some 0 := by
  cases negative <;> decide

/-- Consult the accumulated numeric flag only for a complete message with distinct names. -/
def numberStatus (complete : Bool) (objects : List (List (List Char))) (outside : Bool) : Option Nat :=
  match jsonFault complete objects with
  | some false => some 0
  | some true => some 1
  | none => if outside then some 2 else none

/-- Even an extreme exponent cannot change a syntax or duplicate-key diagnostic. -/
theorem number_priority (complete : Bool) (objects : List (List (List Char))) (outside : Bool) :
    numberStatus complete objects outside = some 2 ↔
      complete = true ∧ (objects.all fun keys => decide keys.Nodup) = true ∧ outside = true := by
  cases complete
  · simp [numberStatus, jsonFault]
  · rw [← key_scope]
    cases h : jsonFault true objects with
    | none => cases outside <;> simp [numberStatus, h]
    | some repeated => cases repeated <;> simp [numberStatus, h]

/-- The magnitude of the least signed integer needs all 64 bits. -/
private theorem token_range_witness :
    (integerToken true 9223372036854775808 false false).isSome = true ↔
      false = false ∧ false = false ∧
        (-9223372036854775808 : Int) ≤ (if true then -(9223372036854775808 : Int) else 9223372036854775808) ∧
        (if true then -(9223372036854775808 : Int) else 9223372036854775808) ≤ (9223372036854775807 : Int) :=
  token_range true 9223372036854775808 false false

/-- A zero gap with an explicit minus sign. -/
private theorem token_zero_witness : integerToken true 0 false false = some 0 :=
  token_zero true

/-- A number outside the range follows two distinct keys. -/
private theorem number_priority_witness :
    numberStatus true [[['x'], ['y']]] true = some 2 ↔
      true = true ∧ ([[['x'], ['y']]].all fun keys => decide keys.Nodup) = true ∧ true = true :=
  number_priority true [[['x'], ['y']]] true

/-- The original measured paragraph envelope. -/
def paragraphProtocol : String := "jlreq.conformance/1"

/-- The measured document envelope. -/
def documentProtocol : String := "jlreq.conformance/2"

/-- The shared JLReq and Unicode revision. -/
def specRevision : String := "jlreq-2020-08-11+unicode-17.0.0"

/-- Project the version and identifier only after checking the revision. -/
def acceptIdentity (version revision name : Option String) : Option (String × String) :=
  match version, name with
  | some v, some n =>
    if (v == paragraphProtocol || v == documentProtocol) &&
       revision == some specRevision && n.length > 0 then some (v, n)
    else none
  | _, _ => none

/-- Number the checks in the order used by the engine, starting at zero. -/
def headerFault (object version revision name present body closed expected rules : Bool) :
    Option Nat :=
  if !object then some 0
  else if !version then some 1
  else if !revision then some 2
  else if !name then some 3
  else if !present then some 4
  else if !body then some 5
  else if !closed then some 6
  else if expected != rules then some 7
  else none

/-- Index the first failing condition independently of the number of fields. -/
def earliest : List Bool → Option Nat
  | [] => none
  | false :: _ => some 0
  | true :: tail => (earliest tail).map Nat.succ

/-- A successful identity check retains both input strings exactly. -/
theorem identity_exact (version revision name : Option String) (v n : String) :
    acceptIdentity version revision name = some (v, n) ↔
      version = some v ∧ (v = paragraphProtocol ∨ v = documentProtocol) ∧
      revision = some specRevision ∧ name = some n ∧ 0 < n.length := by
  cases version <;> cases name <;> simp [acceptIdentity]
  grind

/-- The field diagnostic is the first failure even when several conditions fail. -/
theorem header_priority (object version revision name present body closed expected rules : Bool) :
    headerFault object version revision name present body closed expected rules =
      earliest [object, version, revision, name, present, body, closed, expected == rules] := by
  cases object
  · rfl
  cases version
  · rfl
  cases revision
  · rfl
  cases name
  · rfl
  cases present
  · rfl
  cases body
  · rfl
  cases closed
  · rfl
  cases expected <;> cases rules <;> rfl

/-- An invalid field fixes the answer regardless of the suffix. -/
theorem failure_index (prefixChecks suffixChecks : List Bool)
    (valid : prefixChecks.all id = true) :
    earliest (prefixChecks ++ false :: suffixChecks) = some prefixChecks.length := by
  induction prefixChecks with
  | nil => rfl
  | cons head tail ih =>
    cases head
    · simp at valid
    · have ht : tail.all id = true := by simpa using valid
      simp [earliest, ih ht]

/-- A multibyte identifier on a document request. -/
private theorem identity_exact_witness :
    acceptIdentity (some documentProtocol) (some specRevision) (some "日") =
      some (documentProtocol, "日") ↔
      some documentProtocol = some documentProtocol ∧
      (documentProtocol = paragraphProtocol ∨ documentProtocol = documentProtocol) ∧
      some specRevision = some specRevision ∧ some "日" = some "日" ∧ 0 < "日".length :=
  identity_exact (some documentProtocol) (some specRevision) (some "日") documentProtocol "日"

/-- A request missing its identifier and body. -/
private theorem header_priority_witness :
    headerFault true true true false false false true false false =
      earliest [true, true, true, false, false, false, true, false == false] :=
  header_priority true true true false false false true false false

/-- Three valid fields precede two failures. -/
private theorem failure_index_witness :
    earliest ([true, true, true] ++ false :: [false]) = some [true, true, true].length :=
  failure_index [true, true, true] [false] rfl

/-- Reject an empty label or a name already inserted into the set. -/
def freshRules : List String → List String → Bool
  | _, [] => true
  | seen, label :: rest =>
    decide (0 < label.length) && !seen.contains label && freshRules (label :: seen) rest

/-- The metadata validator reads the rule names before the recorded response. -/
def suiteFault (labels : List String) (validResponse : Bool) : Option Nat :=
  if labels.isEmpty || !freshRules [] labels then some 0
  else if !validResponse then some 1
  else none

/-- At each insertion the remaining names must be distinct and absent from the prior set. -/
theorem fresh_rules (seen labels : List String) :
    freshRules seen labels = true ↔
      labels.Nodup ∧ (labels.all fun label => decide (0 < label.length ∧ label ∉ seen)) = true := by
  induction labels generalizing seen with
  | nil => simp [freshRules]
  | cons label rest ih =>
    simp [freshRules, ih]
    grind

/-- A malformed answer cannot mask a missing or repeated rule name. -/
theorem suite_priority (labels : List String) (validResponse : Bool) :
    suiteFault labels validResponse = some 1 ↔
      labels ≠ [] ∧ labels.Nodup ∧ (labels.all fun label => decide (0 < label.length)) = true ∧
      validResponse = false := by
  have checks := fresh_rules [] labels
  simp at checks
  simp [suiteFault]
  grind

/-- A name already found in the prefix. -/
private theorem fresh_rules_witness :
    freshRules ["2.4.2"] ["2.4.2"] = true ↔
      ["2.4.2"].Nodup ∧ (["2.4.2"].all fun label => decide (0 < label.length ∧ label ∉ ["2.4.2"])) = true :=
  fresh_rules ["2.4.2"] ["2.4.2"]

/-- Two distinct rule names with an invalid expected response. -/
private theorem suite_priority_witness :
    suiteFault ["2.4.2", "4.2.5"] false = some 1 ↔
      ["2.4.2", "4.2.5"] ≠ [] ∧ ["2.4.2", "4.2.5"].Nodup ∧
      (["2.4.2", "4.2.5"].all fun label => decide (0 < label.length)) = true ∧ false = false :=
  suite_priority ["2.4.2", "4.2.5"] false

/-- The physical dimensions and inline measure stored in a document response. -/
abbrev GridSize := Nat × Nat × Nat

/-- The outer option marks an unreadable page or a refusal without a grid field.
The inner option distinguishes continuous composition from measured pages. -/
def recordedGrid (shape : Bool) (requested recorded : Option (Option GridSize)) : Bool :=
  if !shape then false
  else match requested with
  | none => true
  | some actual =>
    match recorded with
    | none => true
    | some dimensions => if actual != dimensions then false else true

/-- A shape failure always wins, and comparing grids requires two available results. -/
theorem recorded_grid (shape : Bool) (requested recorded : Option (Option GridSize)) :
    recordedGrid shape requested recorded = false ↔
      shape = false ∨ ∃ actual shown, requested = some actual ∧ recorded = some shown ∧ actual ≠ shown := by
  cases shape <;> cases requested <;> cases recorded <;> simp [recordedGrid]

/-- A paged request cannot claim a continuous result even when blocks are missing. -/
private theorem recorded_grid_witness :
    recordedGrid true (some (some (32,44,32))) (some none) = false ↔
      true = false ∨ ∃ (actual shown : Option GridSize),
        some (some (32,44,32)) = some actual ∧ some none = some shown ∧ actual ≠ shown :=
  recorded_grid true (some (some (32,44,32))) (some none)

/-- The suite checks recorded geometry after label validation and before inspecting the blocks. -/
theorem recorded_priority (labels : List String) (shape : Bool) (requested recorded : Option (Option GridSize)) :
    suiteFault labels (recordedGrid shape requested recorded) = some 1 ↔
      labels ≠ [] ∧ labels.Nodup ∧ (labels.all fun label => decide (0 < label.length)) = true ∧
      (shape = false ∨ ∃ actual shown, requested = some actual ∧ recorded = some shown ∧ actual ≠ shown) := by
  rw [suite_priority, recorded_grid]

/-- A valid rule label lets the mismatched grid determine the diagnostic. -/
private theorem recorded_priority_witness :
    suiteFault ["grid"] (recordedGrid true (some (some (32,44,32))) (some none)) = some 1 ↔
      ["grid"] ≠ [] ∧ ["grid"].Nodup ∧ (["grid"].all fun label => decide (0 < label.length)) = true ∧
      (true = false ∨ ∃ (actual shown : Option GridSize),
        some (some (32,44,32)) = some actual ∧ some none = some shown ∧ actual ≠ shown) :=
  recorded_priority ["grid"] true (some (some (32,44,32))) (some none)

/-- Compare the recorded spread, page number and physical side with the running cursor. -/
def pageOutOfOrder (index next : Nat) (previous : Option Bool) (page : Nat × Bool) : Bool :=
  let (number, side) := page
  number != next || index != next / 2 || previous == some side

/-- Check the leaves in spread order, including leaves with no lines. -/
def checkLeaves : Nat → Option Bool → List (Nat × Nat × Bool) → Bool
  | _, _, [] => true
  | next, previous, (index, number, side) :: rest =>
    !pageOutOfOrder index next previous (number, side) &&
      checkLeaves (next + 1) (some side) rest

/-- Generate consecutive numbers and alternating sides for a run of leaves. -/
def leaves : Nat → Bool → Nat → List (Nat × Nat × Bool)
  | _, _, 0 => []
  | number, side, count + 1 =>
    (number / 2, number, side) :: leaves (number + 1) (!side) count

/-- The page cursor accepts exactly one sequence once the preceding side is fixed. -/
theorem alternating_leaves (next : Nat) (side : Bool) (pages : List (Nat × Nat × Bool)) :
    checkLeaves next (some (!side)) pages = true ↔ pages = leaves next side pages.length := by
  induction pages generalizing next side with
  | nil => simp [leaves, checkLeaves]
  | cons page rest ih =>
    obtain ⟨index, number, here⟩ := page
    have tail := ih (next + 1) (!here)
    simp only [Bool.not_not] at tail
    cases side <;> cases here <;> simp_all [checkLeaves, pageOutOfOrder, leaves, and_comm]

/-- Either binding direction is valid for the first page, which stands alone in spread zero. -/
theorem first_leaf (index number : Nat) (side : Bool) (rest : List (Nat × Nat × Bool)) :
    checkLeaves 1 none ((index, number, side) :: rest) = true ↔
      index = 0 ∧ number = 1 ∧ rest = leaves 2 (!side) rest.length := by
  have tail := alternating_leaves 2 (!side) rest
  simp only [Bool.not_not] at tail
  simp [checkLeaves, pageOutOfOrder, tail, and_comm, and_assoc]

/-- Spreads can change between columns with no change of binding. -/
private theorem alternating_leaves_witness :
    checkLeaves 2 (some (!true)) [(1, 2, true), (1, 3, false), (2, 4, true)] = true ↔
      [(1, 2, true), (1, 3, false), (2, 4, true)] =
        leaves 2 true [(1, 2, true), (1, 3, false), (2, 4, true)].length :=
  alternating_leaves 2 true [(1, 2, true), (1, 3, false), (2, 4, true)]

/-- The first two leaves have different sides and spread numbers. -/
private theorem first_leaf_witness :
    checkLeaves 1 none ((0, 1, true) :: [(1, 2, false)]) = true ↔
      0 = 0 ∧ 1 = 1 ∧ [(1, 2, false)] = leaves 2 (!true) [(1, 2, false)].length :=
  first_leaf 0 1 true [(1, 2, false)]

/-- The Haskell membership section after the delimiter has left the record. -/
def haskellBlank (chars : List Char) : Bool :=
  chars.all [Char.ofNat 32, Char.ofNat 9, Char.ofNat 13].contains

/-- Recover the scalars when all bytes are drawn from the four ASCII spaces. -/
private theorem encode_spaces (bs : List UInt8) (good : blank bs = true) :
    (bs.map (fun b => Char.ofNat b.toNat)).utf8Encode = bs.toByteArray := by
  induction bs with
  | nil => rfl
  | cons b bs ih =>
    have member := (blank_exact _).mp good (List.mem_cons_self (a := b) (l := bs))
    have rest : blank bs = true := by simp [blank] at good ⊢; exact good.2
    have one : [Char.ofNat b.toNat].utf8Encode = [b].toByteArray := by
      simp at member
      rcases member with rfl | rfl | rfl | rfl <;> decide
    rw [List.map_cons, List.utf8Encode_cons, one, ih rest, ← List.toByteArray_append]
    rfl

/-- A run of accepted characters can only contribute whitespace bytes. -/
private theorem scalar_spaces (chars : List Char)
    (good : chars ⊆ [Char.ofNat 32, Char.ofNat 9, Char.ofNat 10, Char.ofNat 13]) :
    blank chars.utf8Encode.data.toList = true := by
  induction chars with
  | nil => rfl
  | cons c cs ih =>
    have member := good (List.mem_cons_self (a := c) (l := cs))
    have first : blank [c].utf8Encode.data.toList = true := by
      simp at member
      rcases member with rfl | rfl | rfl | rfl <;> decide
    rw [List.utf8Encode_cons, ByteArray.toList_data_append, blank_append, first]
    exact ih (fun _ h => good (List.mem_cons_of_mem c h))

/-- Testing the decoded characters uses the same alphabet as scanning the original record bytes. -/
theorem haskell_blank (bs : List UInt8) (chars : List Char)
    (decoded : decode bs.toByteArray = some chars) (line : 10 ∉ bs) :
    haskellBlank chars = blank bs := by
  apply Bool.eq_iff_iff.mpr
  constructor
  · intro good
    have alphabet : chars ⊆ [Char.ofNat 32, Char.ofNat 9, Char.ofNat 10, Char.ofNat 13] := by
      intro c hc
      have member := (List.all_eq_true.mp good) c hc
      simp at member ⊢
      grind
    have result := scalar_spaces chars alphabet
    rw [(decode_exact _ _).mp decoded, List.toList_data_toByteArray] at result
    exact result
  · intro good
    have equal := (decode_exact _ _).mpr (encode_spaces bs good)
    rw [decoded] at equal
    cases Option.some.inj equal
    apply List.all_eq_true.mpr
    intro c hc
    obtain ⟨b, inside, rfl⟩ := List.mem_map.mp hc
    have member := (blank_exact bs).mp good inside
    simp at member
    rcases member with rfl | rfl | rfl | rfl
    · decide
    · decide
    · exact (line inside).elim
    · decide

/-- A horizontal tab followed by a carriage return. -/
private theorem haskell_blank_witness :
    haskellBlank [Char.ofNat 9, Char.ofNat 13] = blank [9, 13] :=
  haskell_blank [9, 13] [Char.ofNat 9, Char.ofNat 13] (by decide) (by decide)

/-- A dispatched record never carries the delimiter into the next test. -/
private theorem dispatch_payload (answer : Handler) (s : Reader) (line : 10 ∉ s.bytes) :
    10 ∉ (dispatch answer s).bytes := by
  unfold dispatch
  dsimp only
  split <;> first | exact line | skip
  split
  · simp
  split
  · exact line
  split
  · exact line
  · simp

/-- Every complete or partial record excludes LF at every read boundary. -/
theorem line_payload (answer : Handler) (s : Reader) (input : List UInt8) (line : 10 ∉ s.bytes) :
    10 ∉ (feed answer s input).bytes := by
  induction input generalizing s with
  | nil => exact line
  | cons b rest ih =>
    apply ih (byteStep answer s b)
    unfold byteStep
    split
    · exact line
    split
    · exact line
    dsimp only
    split
    · exact dispatch_payload answer _ line
    split
    · exact line
    · simp_all [Ne.symm]

/-- Feed one complete message and one partial message. -/
private theorem line_payload_witness :
    10 ∉ (feed (fun _ _ => .inr [10]) ⟨6, 2, 1, [], [], none⟩ [97, 10, 98]).bytes :=
  line_payload (fun _ _ => .inr [10]) ⟨6, 2, 1, [], [], none⟩ [97, 10, 98] (by decide)

/-- The byte membership test passed to String.for_all in the OCaml protocol reader. -/
def ocamlBlank (bytes : List UInt8) : Bool :=
  bytes.all [32, 9, 10, 13].contains

/-- Short circuit disjunction and byte membership select exactly the protocol whitespace. -/
theorem ocaml_blank (bytes : List UInt8) : ocamlBlank bytes = blank bytes := by
  apply Bool.eq_iff_iff.mpr
  rw [blank_exact]
  simp [ocamlBlank, List.all_eq_true, List.subset_def]

/-- Include both CR and LF when checking the predicate on an arbitrary stream slice. -/
private theorem ocaml_blank_witness :
    ocamlBlank [32, 9, 13, 10] = blank [32, 9, 13, 10] :=
  ocaml_blank [32, 9, 13, 10]

/-- Run the expanded Racket scan on the suffix at the current character index. -/
def skipChars (alphabet : List Char) : List Char → Nat → Nat
  | [], index => index
  | c :: cs, index =>
    if alphabet.contains c then skipChars alphabet cs (index + 1) else index

/-- Each successful iteration consumes one character and the first other character stops the loop. -/
theorem skip_prefix (alphabet chars : List Char) (index : Nat) :
    skipChars alphabet chars index = index + (chars.takeWhile alphabet.contains).length := by
  induction chars generalizing index with
  | nil => simp [skipChars]
  | cons c cs ih =>
    by_cases found : alphabet.contains c = true
    · rw [skipChars, ite_eq_left found, ih, List.takeWhile_cons_of_pos found, List.length_cons]
      omega
    · rw [skipChars, ite_eq_right found, List.takeWhile_cons_of_neg found]
      rfl

/-- Skip one more tab, leaving the nonspace suffix untouched. -/
private theorem skip_prefix_witness :
    skipChars [Char.ofNat 9] [Char.ofNat 9, Char.ofNat 65] 3 =
      3 + ([Char.ofNat 9, Char.ofNat 65].takeWhile [Char.ofNat 9].contains).length :=
  skip_prefix [Char.ofNat 9] [Char.ofNat 9, Char.ofNat 65] 3

/-- The scan reaches the end exactly when every character belongs to its alphabet. -/
private theorem prefix_full (alphabet chars : List Char) :
    (chars.takeWhile alphabet.contains).length = chars.length ↔ chars ⊆ alphabet := by
  induction chars with
  | nil => simp
  | cons c cs ih =>
    by_cases found : alphabet.contains c = true
    · rw [List.takeWhile_cons_of_pos found, List.length_cons, List.length_cons, Nat.succ.injEq, ih]
      simp [List.subset_def, List.contains_iff_mem.mp found]
    · rw [List.takeWhile_cons_of_neg found]
      simp at found
      simp [List.subset_def, found]

/-- The Racket consumer compares the first unskipped index with the decoded string length. -/
def racketBlank (chars : List Char) : Bool :=
  decide (skipChars [Char.ofNat 32, Char.ofNat 9, Char.ofNat 10, Char.ofNat 13] chars 0 = chars.length)

/-- Counting characters in the decoded record recognizes exactly the four ASCII whitespace bytes. -/
theorem racket_blank (bs : List UInt8) (chars : List Char) (decoded : decode bs.toByteArray = some chars) :
    racketBlank chars = blank bs := by
  apply Bool.eq_iff_iff.mpr
  rw [racketBlank, decide_eq_true_eq, skip_prefix, Nat.zero_add, prefix_full]
  constructor
  · intro good
    have result := scalar_spaces chars good
    rw [(decode_exact _ _).mp decoded, List.toList_data_toByteArray] at result
    exact result
  · intro good
    have equal := (decode_exact _ _).mpr (encode_spaces bs good)
    rw [decoded] at equal
    cases Option.some.inj equal
    intro c hc
    obtain ⟨b, inside, rfl⟩ := List.mem_map.mp hc
    have member := (blank_exact bs).mp good inside
    simp at member
    rcases member with rfl | rfl | rfl | rfl <;> decide

/-- An ideographic space stops the scan immediately after the tab. -/
private theorem racket_blank_witness :
    racketBlank [Char.ofNat 9, Char.ofNat 12288] = blank [9, 227, 128, 128] :=
  racket_blank [9, 227, 128, 128] [Char.ofNat 9, Char.ofNat 12288] (by decide)

/-- The operands of the two byte guards with the intervening delimiter branch. -/
structure ByteLoop where
  /-- Bytes allowed in the entire input. -/
  total : Nat
  /-- Return the record before testing the payload length. -/
  delimiter : UInt8
  /-- Bytes allowed before a delimiter. -/
  limit : Nat

/-- Express a consumed count in terms of the remaining stream budget. -/
def remaining (s : Reader) : Reader :=
  { s with stream := 268435456 - s.stream }

/-- Count one byte as the native loops do, with the stream field tracking consumption. -/
def countedStep (program : ByteLoop) (answer : Handler) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = program.total then stop s "input exceeds the 268435456 byte total limit"
  else if byte = program.delimiter then dispatch answer { s with stream := s.stream + 1 }
  else if s.bytes.length = program.limit then stop s "input message exceeds the 1048576 byte line limit"
  else { s with stream := s.stream + 1, bytes := byte :: s.bytes }

/-- The handler sees the same input and leaves the stream counter untouched. -/
private theorem dispatch_count (answer : Handler) (s : Reader) :
    (dispatch answer s).stream = s.stream ∧
    remaining (dispatch answer s) = dispatch answer (remaining s) := by
  unfold dispatch remaining
  dsimp only
  split
  · exact ⟨rfl, rfl⟩
  · split
    · exact ⟨rfl, rfl⟩
    split
    · exact ⟨rfl, rfl⟩
    split <;> exact ⟨rfl, rfl⟩

/-- Convert each returned state, including the state at the first failure. -/
private theorem counted_step (program : ByteLoop) (answer : Handler) (s : Reader) (b : UInt8)
    (bound : s.stream ≤ 268435456) (total : program.total = 268435456)
    (delimiter : program.delimiter = 10) (limit : program.limit = 1048576) :
    (countedStep program answer s b).stream ≤ 268435456 ∧
    remaining (countedStep program answer s b) = byteStep answer (remaining s) b := by
  have exhausted : (268435456 - s.stream = 0) ↔ s.stream = 268435456 := by omega
  have after : 268435456 - (s.stream + 1) = 268435456 - s.stream - 1 := by omega
  unfold countedStep byteStep
  have stream : (remaining s).stream = 268435456 - s.stream := rfl
  have bytes : (remaining s).bytes = s.bytes := rfl
  have error : (remaining s).error = s.error := rfl
  simp only [total, delimiter, limit, stream, bytes, error, exhausted]
  split
  · exact ⟨bound, rfl⟩
  split
  · exact ⟨bound, rfl⟩
  split
  · have both := dispatch_count answer { s with stream := s.stream + 1 }
    refine ⟨?_, ?_⟩
    · rw [both.1]; dsimp only; omega
    simpa only [remaining, after] using both.2
  by_cases full : s.bytes.length = 1048576
  · simp only [full, ↓reduceIte]
    exact ⟨bound, rfl⟩
  · simp only [full, ↓reduceIte]
    exact ⟨by omega, by simp only [remaining, after]⟩

/-- Read every chunk with the native counter before delivering the final partial line. -/
def countedInput (program : ByteLoop) (answer : Handler) (chunks : List (List UInt8)) : Reader :=
  chunks.foldl (fun s part => part.foldl (countedStep program answer) s) ⟨0, 200000, 1, [], [], none⟩

/-- Each record read and each concatenation preserve the relation between the counters. -/
private theorem counted_input (program : ByteLoop) (answer : Handler) (chunks : List (List UInt8))
    (step : ∀ (s : Reader) b, s.stream ≤ 268435456 →
      (countedStep program answer s b).stream ≤ 268435456 ∧
      remaining (countedStep program answer s b) = byteStep answer (remaining s) b) :
    close answer (remaining (countedInput program answer chunks)) = readStream answer chunks := by
  have same (s : Reader) (input : List UInt8) (bound : s.stream ≤ 268435456) :
      remaining (input.foldl (countedStep program answer) s) = feed answer (remaining s) input := by
    induction input generalizing s with
    | nil => rfl
    | cons b rest ih =>
      obtain ⟨valid, equal⟩ := step s b bound
      rw [List.foldl_cons, ih _ valid, equal]
      rfl
  unfold countedInput readStream
  rw [read_chunks, ← List.foldl_flatten, same _ _ (by decide)]
  rfl

/-- Guard order and constants read from the OCaml input loop. -/
def ocamlLoop : ByteLoop :=
  ⟨268435456, 10, 1048576⟩

/-- The byte counter stays bounded and preserves every step of the protocol. -/
theorem ocaml_step (answer : Handler) (s : Reader) (b : UInt8) (bound : s.stream ≤ 268435456) :
    (countedStep ocamlLoop answer s b).stream ≤ 268435456 ∧
    remaining (countedStep ocamlLoop answer s b) = byteStep answer (remaining s) b := by
  exact counted_step ocamlLoop answer s b bound (by decide) (by decide) (by decide)

/-- A delimiter consumes the last byte of the stream. -/
private theorem ocaml_step_witness :
    (countedStep ocamlLoop (fun _ _ => .inr []) ⟨268435455, 4, 1, [], [], none⟩ 10).stream ≤ 268435456 ∧
    remaining (countedStep ocamlLoop (fun _ _ => .inr []) ⟨268435455, 4, 1, [], [], none⟩ 10) =
      byteStep (fun _ _ => .inr []) (remaining ⟨268435455, 4, 1, [], [], none⟩) 10 :=
  ocaml_step (fun _ _ => .inr []) ⟨268435455, 4, 1, [], [], none⟩ 10 (by decide)

/-- OCaml framing preserves all responses and errors for any supplied record handler. -/
theorem ocaml_records (answer : Handler) (chunks : List (List UInt8)) :
    close answer (remaining (countedInput ocamlLoop answer chunks)) = readStream answer chunks := by
  exact counted_input ocamlLoop answer chunks (ocaml_step answer)

/-- A partial final record after a line feed. -/
private theorem ocaml_records_witness :
    close (fun _ _ => .inr []) (remaining (countedInput ocamlLoop (fun _ _ => .inr []) [[10], [65]])) =
      readStream (fun _ _ => .inr []) [[10], [65]] :=
  ocaml_records (fun _ _ => .inr []) [[10], [65]]

/-- Guard order and constants from the expanded Racket input loop. -/
def racketLoop : ByteLoop :=
  ⟨268435456, 10, 1048576⟩

/-- The byte counter stays bounded and preserves every step of the protocol. -/
theorem racket_step (answer : Handler) (s : Reader) (b : UInt8) (bound : s.stream ≤ 268435456) :
    (countedStep racketLoop answer s b).stream ≤ 268435456 ∧
    remaining (countedStep racketLoop answer s b) = byteStep answer (remaining s) b := by
  exact counted_step racketLoop answer s b bound (by decide) (by decide) (by decide)

/-- A delimiter consumes the last byte of the stream. -/
private theorem racket_step_witness :
    (countedStep racketLoop (fun _ _ => .inr []) ⟨268435455, 4, 1, [], [], none⟩ 10).stream ≤ 268435456 ∧
    remaining (countedStep racketLoop (fun _ _ => .inr []) ⟨268435455, 4, 1, [], [], none⟩ 10) =
      byteStep (fun _ _ => .inr []) (remaining ⟨268435455, 4, 1, [], [], none⟩) 10 :=
  racket_step (fun _ _ => .inr []) ⟨268435455, 4, 1, [], [], none⟩ 10 (by decide)

/-- Racket framing preserves all responses and errors for any supplied record handler. -/
theorem racket_records (answer : Handler) (chunks : List (List UInt8)) :
    close answer (remaining (countedInput racketLoop answer chunks)) = readStream answer chunks := by
  exact counted_input racketLoop answer chunks (racket_step answer)

/-- A partial final record after a line feed. -/
private theorem racket_records_witness :
    close (fun _ _ => .inr []) (remaining (countedInput racketLoop (fun _ _ => .inr []) [[10], [65]])) =
      readStream (fun _ _ => .inr []) [[10], [65]] :=
  racket_records (fun _ _ => .inr []) [[10], [65]]

/-- Parameters extracted from the chunk reader in the Haskell executable. -/
structure ChunkLoop where
  /-- Largest buffer requested from the input handle. -/
  request : Nat
  /-- First byte excluded from a record. -/
  delimiter : UInt8
  /-- Maximum payload length. -/
  limit : Nat
  /-- Maximum length of the input stream. -/
  total : Nat
  /-- Whether the line wins a simultaneous overflow. -/
  ties : Bool

/-- The renamed Haskell reader requests a bounded chunk and breaks at LF. -/
def haskellLoop : ChunkLoop :=
  ⟨16384, 10, 1048576, 268435456, false⟩

/-- The stream counter excludes the unfinished record until the reader returns it. -/
def haskellCharge (program : ChunkLoop) (total size added : Nat) (delimiter : Bool) : Capacity :=
  let count := size + added
  let used := total + count + (if delimiter then 1 else 0)
  if count > program.limit ∧ (if program.ties then total + program.limit ≤ program.total
      else total + program.limit < program.total) then .inl true
  else if used > program.total then .inl false
  else .inr (program.limit - count, program.total - used)

/-- The first excess byte selects the same failure in a partial or complete record. -/
theorem haskell_charge (total size added : Nat) (delimiter : Bool)
    (record : size ≤ 1048576) (input : total + size ≤ 268435456) :
    haskellLoop.delimiter = 10 ∧
    haskellCharge haskellLoop total size added delimiter =
      charge (.inr (1048576 - size, 268435456 - (total + size))) added (if delimiter then 1 else 0) := by
  constructor
  · decide
  unfold haskellLoop
  dsimp [haskellCharge, charge]
  generalize (if delimiter then 1 else 0) = extra
  repeat' split
  all_goals first | rfl | omega | simp <;> omega

/-- Every intermediate count fits a signed Int even on a 32-bit host. -/
theorem haskell_count_safe (total size added : Nat) (input : total + size ≤ haskellLoop.total)
    (read : added ≤ haskellLoop.request) :
    0 < haskellLoop.request ∧ total + size + added + 1 < 2 ^ 31 ∧ total + haskellLoop.limit < 2 ^ 31 := by
  simp [haskellLoop] at *
  omega

/-- Exactly one byte beyond simultaneous limits. -/
private theorem haskell_charge_witness :
    haskellLoop.delimiter = 10 ∧ haskellCharge haskellLoop 267386880 1048576 1 false =
      charge (.inr (1048576 - 1048576, 268435456 - (267386880 + 1048576))) 1 0 :=
  haskell_charge 267386880 1048576 1 false (by decide) (by decide)

/-- A full input followed by a full buffer. -/
private theorem haskell_count_safe_witness :
    0 < haskellLoop.request ∧ 268435456 + 0 + 16384 + 1 < 2 ^ 31 ∧ 268435456 + haskellLoop.limit < 2 ^ 31 :=
  haskell_count_safe 268435456 0 16384 (by decide) (by decide)

/-- One uninterrupted part of a record, paired with the presence of an LF. -/
abbrev Part := List UInt8 × Bool

/-- Put the delimiter back when reconstructing the underlying stream. -/
def rawPart (part : Part) : List UInt8 := part.1 ++ if part.2 then [10] else []

/-- Break one read at every LF and keep an unfinished payload at the end. -/
def recordParts : List UInt8 → List Part
  | [] => []
  | b :: rest =>
    if b = 10 then ([], true) :: recordParts rest else
    match recordParts rest with
    | [] => [([b], false)]
    | (bytes, last) :: tail => (b :: bytes, last) :: tail

/-- Each part is a delimiter-free prefix of the remaining input. -/
private theorem parts_exact (input : List UInt8) :
    (recordParts input).flatMap rawPart = input ∧
      (recordParts input).all (fun p => !p.1.contains 10) = true := by
  induction input with
  | nil => exact ⟨rfl, rfl⟩
  | cons b rest ih =>
    rw [recordParts]
    by_cases lf : b = 10
    · simpa [lf, rawPart] using ih
    · rw [ite_eq_right lf]
      cases pieces : recordParts rest with
      | nil =>
        rw [pieces] at ih
        simp [rawPart, Ne.symm lf, ← ih.1]
      | cons first tail =>
        obtain ⟨bytes,last⟩ := first
        rw [pieces] at ih
        simpa [rawPart, Ne.symm lf] using ih

/-- Every byte survives a sequence of reads, including empty records and missing final LF. -/
theorem break_chunks (chunks : List (List UInt8)) :
    (chunks.flatMap recordParts).flatMap rawPart = chunks.flatten ∧
    (chunks.flatMap recordParts).all (fun p => !p.1.contains 10) = true := by
  induction chunks with
  | nil => exact ⟨rfl, rfl⟩
  | cons first tail ih =>
    have one := parts_exact first
    simp only [List.flatMap_cons, List.flatMap_append, List.all_append, List.flatten_cons,
      one.1, one.2, ih.1, ih.2, Bool.and_self, and_self]

/-- Interpret the reverse list of byte strings accumulated by the Haskell reader. -/
def gather (pieces : List (List UInt8)) : List UInt8 := pieces.reverse.flatten

/-- One more chunk appends its bytes after the previous payload. -/
theorem gather_chunks (pieces : List (List UInt8)) (part : List UInt8) :
    gather (part :: pieces) = gather pieces ++ part := by
  simp [gather]

/-- The second read starts with LF and ends with an unfinished record. -/
private theorem break_chunks_witness :
    ([[1], [10, 10, 2]].flatMap recordParts).flatMap rawPart =
      ([[1], [10, 10, 2]] : List (List UInt8)).flatten ∧
    ([[1], [10, 10, 2]].flatMap recordParts).all (fun p => !p.1.contains 10) = true :=
  break_chunks [[1], [10, 10, 2]]

/-- Three chunks complete a scalar. -/
private theorem gather_chunks_witness :
    gather ([128] :: [[128], [227]]) = gather [[128], [227]] ++ [128] :=
  gather_chunks [[128], [227]] [128]

/-- Lines, diagnostic bytes, and the process exit code. -/
abbrev Transcript := List (List UInt8) × List UInt8 × Nat

/-- Rust charges the pending payload as it appends each part. -/
def rustCharge (s : Reader) (n : Nat) (lf : Bool) : Capacity :=
  charge (.inr (1048576 - s.bytes.length, s.stream)) n (if lf then 1 else 0)

/-- Preserve all previous outputs when an input bound is exceeded. -/
def overflow (s : Reader) (line : Bool) : Transcript :=
  (s.replies.reverse, diagnostic (if line then "input message exceeds the 1048576 byte line limit"
    else "input exceeds the 268435456 byte total limit"), 2)

/-- Reconstruct a record and dispatch it exactly at a delimiter. -/
def afterPart (answer : Handler) (s : Reader) (bytes : List UInt8) (lf : Bool) (stream : Nat) : Reader :=
  let next := { s with stream, bytes := bytes.reverse }
  if lf then dispatch answer next else next

/-- The byte loop observes the first failure within a part, before the suffix. -/
private theorem part_result (answer : Handler) (s : Reader) (bytes tail : List UInt8) (lf : Bool)
    (live : s.error = none) (length : s.bytes.length ≤ 1048576) (line : 10 ∉ bytes) :
    close answer (feed answer s (rawPart (bytes,lf) ++ tail)) =
      match rustCharge s bytes.length lf with
      | .inl err => overflow s err
      | .inr (_, budget) =>
        close answer (feed answer (afterPart answer s (s.bytes.reverse ++ bytes) lf budget) tail) := by
  induction bytes generalizing s with
  | nil =>
    cases lf with
    | false => simp [rawPart, rustCharge, charge, afterPart]
    | true =>
      have step : feed answer s (rawPart ([],true) ++ tail) = feed answer (byteStep answer s 10) tail := rfl
      rw [step]
      by_cases exhausted : s.stream = 0
      · have stopNow : byteStep answer s 10 = stop s "input exceeds the 268435456 byte total limit" := by
          simp [byteStep, live, exhausted]
        rw [stopNow, stream_error answer _ _ tail rfl]
        simp [rustCharge, charge, overflow, exhausted, stop]
      · have ok : ¬ 1 > s.stream := by omega
        simp [byteStep, rustCharge, afterPart, live, exhausted, charge, ok]
  | cons b rest ih =>
    have notLF : b ≠ 10 := by intro h; exact line (by simp [h])
    have noLF : 10 ∉ rest := by simpa [Ne.symm notLF] using line
    have step : feed answer s (rawPart (b :: rest,lf) ++ tail) =
        feed answer (byteStep answer s b) (rawPart (rest,lf) ++ tail) := rfl
    rw [step]
    unfold rustCharge
    rw [List.length_cons, Nat.add_comm rest.length, ← charge_split]
    by_cases exhausted : s.stream = 0
    · have stopNow : byteStep answer s b = stop s "input exceeds the 268435456 byte total limit" := by
        simp [byteStep, live, exhausted]
      rw [stopNow, stream_error answer _ _ _ rfl]
      simp [charge, overflow, exhausted, stop]
    have ok : ¬ 1 > s.stream := by omega
    by_cases full : s.bytes.length = 1048576
    · have stopNow : byteStep answer s b = stop s "input message exceeds the 1048576 byte line limit" := by
        simp [byteStep, live, exhausted, notLF, full]
      rw [stopNow, stream_error answer _ _ _ rfl]
      simp [charge, overflow, ok, full, stop]
    have room : ¬ 1 > 1048576 - s.bytes.length := by omega
    have accept : byteStep answer s b = { s with stream := s.stream - 1, bytes := b :: s.bytes } := by
      simp [byteStep, live, exhausted, notLF, full]
    rw [accept, ih { s with stream := s.stream - 1, bytes := b :: s.bytes } live (by simp; omega) noLF]
    have left : 1048576 - (s.bytes.length + 1) = 1048576 - s.bytes.length - 1 := by omega
    simp only [rustCharge, List.length_cons, left, List.reverse_cons, List.append_assoc,
      List.cons_append, List.nil_append, charge, Nat.add_zero, room, ok, false_and, ↓reduceIte]
    rfl

/-- The two pending-record representations used by the chunk readers. -/
inductive Buffer where
  /-- The contiguous prefix appended to the Rust vector. -/
  | vector (bytes : List UInt8)
  /-- The most recent Haskell read comes first. -/
  | pieces (parts : List (List UInt8))

/-- Recover the wire order before the guard or the final unterminated record. -/
def Buffer.payload : Buffer → List UInt8
  | .vector bytes => bytes
  | .pieces parts => gather parts

/-- A delimiter retires the partial record. -/
def Buffer.next (buffer : Buffer) (bytes : List UInt8) (lf : Bool) : Buffer :=
  match buffer with
  | .vector old => .vector (if lf then [] else old ++ bytes)
  | .pieces parts => .pieces (if lf then [] else bytes :: parts)

/-- Form the bytes delivered to the decoder. -/
def Buffer.finish (buffer : Buffer) (bytes : List UInt8) : List UInt8 :=
  (buffer.next bytes false).payload

/-- The Haskell loop starts its total at the end of the preceding record. -/
def Buffer.check (buffer : Buffer) (s : Reader) (n : Nat) (lf : Bool) : Capacity :=
  match buffer with
  | .vector _ => rustCharge s n lf
  | .pieces _ =>
    haskellCharge haskellLoop (268435456 - (s.stream + s.bytes.length)) s.bytes.length n lf

/-- Process parts in wire order and never invoke a handler after the first failure. -/
def readParts (answer : Handler) (s : Reader) (buffer : Buffer) : List Part → Transcript
  | [] => close answer { s with bytes := buffer.payload.reverse }
  | (bytes,lf) :: tail =>
    if s.error.isSome then close answer s else
    match buffer.check s bytes.length lf with
    | .inl err => overflow s err
    | .inr (_, budget) =>
      let next := afterPart answer s (buffer.finish bytes) lf budget
      readParts answer next (buffer.next bytes lf) tail

/-- Each record must leave both counters in range if reading continues. -/
private def Ready (s : Reader) (buffer : Buffer) : Prop :=
  s.error = none → s.bytes.length ≤ 1048576 ∧ s.stream + s.bytes.length ≤ 268435456 ∧
    buffer.payload = s.bytes.reverse

/-- Both chunk loops admit precisely the same payload and delimiter. -/
private theorem check_part (s : Reader) (buffer : Buffer) (n : Nat) (lf : Bool)
    (size : s.bytes.length ≤ 1048576) (input : s.stream + s.bytes.length ≤ 268435456) :
    buffer.check s n lf = rustCharge s n lf := by
  cases buffer with
  | vector _ => rfl
  | pieces _ =>
    let total := 268435456 - (s.stream + s.bytes.length)
    have bound : total + s.bytes.length ≤ 268435456 := by unfold total; omega
    have left : 268435456 - (total + s.bytes.length) = s.stream := by unfold total; omega
    unfold Buffer.check rustCharge
    rw [(haskell_charge total s.bytes.length n lf size bound).2, left]

/-- Appending to either buffer preserves the order of the previous bytes. -/
private theorem finish_part (buffer : Buffer) (bytes : List UInt8) :
    buffer.finish bytes = buffer.payload ++ bytes := by
  cases buffer with
  | vector _ => rfl
  | pieces parts => exact gather_chunks parts bytes

/-- A successful dispatch resets the record for the next read. -/
private theorem dispatch_empty (answer : Handler) (s : Reader)
    (success : (dispatch answer s).error = none) : (dispatch answer s).bytes = [] := by
  unfold dispatch at *
  dsimp only at *
  split at success <;> simp_all [stop]
  split at success <;> simp_all
  split at success <;> simp_all
  split at success <;> simp_all

/-- A successful part always yields another well-formed loop state. -/
private theorem next_ready (answer : Handler) (s : Reader) (buffer : Buffer) (bytes : List UInt8)
    (lf : Bool) (live : s.error = none) (ready : Ready s buffer)
    (pair : Nat × Nat) (accepted : rustCharge s bytes.length lf = .inr pair) :
    Ready (afterPart answer s (s.bytes.reverse ++ bytes) lf pair.2) (buffer.next bytes lf) := by
  obtain ⟨size,input,same⟩ := ready live
  have room : s.bytes.length + bytes.length ≤ 1048576 ∧
      pair.2 + (s.bytes.length + bytes.length) ≤ 268435456 := by
    unfold rustCharge at accepted
    generalize (if lf then 1 else 0) = extra at accepted
    rw [charge] at accepted
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    injection accepted with value
    subst pair
    dsimp only
    omega
  cases lf with
  | false =>
    have payload := finish_part buffer bytes
    unfold Buffer.finish at payload
    simp [Ready, afterPart, live, payload, same]
    omega
  | true =>
    have reset : (buffer.next bytes true).payload = [] := by cases buffer <;> rfl
    intro ok
    have clear := dispatch_empty answer _ ok
    simp only [afterPart, ↓reduceIte, clear, reset, (dispatch_count answer _).1,
      List.length_nil, Nat.add_zero, List.reverse_nil]
    exact ⟨by decide, by omega, trivial⟩

/-- Induct over every part without making assumptions about the line handler. -/
private theorem parts_result (answer : Handler) (s : Reader) (buffer : Buffer) (parts : List Part)
    (ready : Ready s buffer) (clean : parts.all (fun p => !p.1.contains 10) = true) :
    readParts answer s buffer parts = close answer (feed answer s (parts.flatMap rawPart)) := by
  induction parts generalizing s buffer with
  | nil =>
    cases state : s.error with
    | some err => simp [readParts, feed, close, state]
    | none => simp [readParts, feed, (ready state).2.2]
  | cons p tail ih =>
    obtain ⟨bytes,lf⟩ := p
    rw [List.flatMap_cons, readParts]
    cases state : s.error with
    | some err =>
      rw [stream_error answer _ _ _ state]
      simp [close, state]
    | none =>
      obtain ⟨size,input,same⟩ := ready state
      have data : 10 ∉ bytes ∧ tail.all (fun p => !p.1.contains 10) = true := by
        simpa using clean
      rw [part_result answer s bytes _ lf state size data.1, check_part s buffer _ lf size input]
      simp only [Option.isSome_none, Bool.false_eq_true, ↓reduceIte, finish_part, same]
      cases accepted : rustCharge s bytes.length lf with
      | inl _ => rfl
      | inr pair => exact ih _ _ (next_ready answer s buffer bytes lf state ready pair accepted) data.2

/-- Run the Rust vector loop with its initial capacities. -/
def rustInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  readParts answer ⟨268435456,200000,1,[],[],none⟩ (.vector []) (chunks.flatMap recordParts)

/-- Run the Haskell loop with an empty list of previous reads. -/
def haskellInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  readParts answer ⟨268435456,200000,1,[],[],none⟩ (.pieces []) (chunks.flatMap recordParts)

/-- Run the OCaml loop and close any final partial record. -/
def ocamlInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  close answer (remaining (countedInput ocamlLoop answer chunks))

/-- Run the expanded Racket loop and close any final partial record. -/
def racketInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  close answer (remaining (countedInput racketLoop answer chunks))

/-- Rust vector appends agree with byte-at-a-time processing across arbitrary reads. -/
theorem rust_records (answer : Handler) (chunks : List (List UInt8)) :
    rustInput answer chunks = readStream answer chunks := by
  unfold rustInput readStream
  rw [parts_result answer _ _ _ (by intro; exact ⟨by decide, by decide, rfl⟩) (break_chunks chunks).2,
    (break_chunks chunks).1, read_chunks]

/-- The Haskell reverse accumulator agrees with byte-at-a-time processing across arbitrary reads. -/
theorem haskell_records (answer : Handler) (chunks : List (List UInt8)) :
    haskellInput answer chunks = readStream answer chunks := by
  unfold haskellInput readStream
  rw [parts_result answer _ _ _ (by intro; exact ⟨by decide, by decide, rfl⟩) (break_chunks chunks).2,
    (break_chunks chunks).1, read_chunks]

/-- A delimiter starts the second read. -/
private theorem rust_records_witness :
    rustInput (fun _ _ => .inr [10]) [[65],[10]] = readStream (fun _ _ => .inr [10]) [[65],[10]] :=
  rust_records (fun _ _ => .inr [10]) [[65],[10]]

/-- A record ends in the middle of the last read. -/
private theorem haskell_records_witness :
    haskellInput (fun _ _ => .inr [10]) [[65],[66,10,67]] =
      readStream (fun _ _ => .inr [10]) [[65],[66,10,67]] :=
  haskell_records (fun _ _ => .inr [10]) [[65],[66,10,67]]

/-- Each pair of framing algorithms agrees for a common handler and independently split reads. -/
theorem framing_pairs (answer : Handler) (r h o k : List (List UInt8))
    (hs : r.flatten = h.flatten) (ml : r.flatten = o.flatten) (rk : r.flatten = k.flatten) :
    rustInput answer r = haskellInput answer h ∧
    rustInput answer r = ocamlInput answer o ∧
    rustInput answer r = racketInput answer k ∧
    haskellInput answer h = ocamlInput answer o ∧
    haskellInput answer h = racketInput answer k ∧
    ocamlInput answer o = racketInput answer k := by
  unfold ocamlInput racketInput
  rw [rust_records, haskell_records, ocaml_records, racket_records,
    ← stream_partition answer r h hs, ← stream_partition answer r o ml, ← stream_partition answer r k rk]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Four different partitions of one valid record and one invalid scalar. -/
private theorem framing_pairs_witness :
    rustInput (fun _ _ => .inr [10]) [[65],[10,255]] = haskellInput (fun _ _ => .inr [10]) [[65,10],[255]] ∧
    rustInput (fun _ _ => .inr [10]) [[65],[10,255]] = ocamlInput (fun _ _ => .inr [10]) [[65],[10],[255]] ∧
    rustInput (fun _ _ => .inr [10]) [[65],[10,255]] = racketInput (fun _ _ => .inr [10]) [[65,10,255]] ∧
    haskellInput (fun _ _ => .inr [10]) [[65,10],[255]] = ocamlInput (fun _ _ => .inr [10]) [[65],[10],[255]] ∧
    haskellInput (fun _ _ => .inr [10]) [[65,10],[255]] = racketInput (fun _ _ => .inr [10]) [[65,10,255]] ∧
    ocamlInput (fun _ _ => .inr [10]) [[65],[10],[255]] = racketInput (fun _ _ => .inr [10]) [[65,10,255]] :=
  framing_pairs (fun _ _ => .inr [10]) [[65],[10,255]] [[65,10],[255]] [[65],[10],[255]] [[65,10,255]]
    rfl rfl rfl

/-- Narrow a JSON integer to the strictly positive range of a measured dimension. -/
def positiveUnit : Option Int → Option Int
  | none => none
  | some n =>
    if n < -2147483648 ∨ n > 2147483647 then none
    else if n ≤ 0 then none else some n

/-- Inspect fields in protocol order before reading optional layout settings. -/
def measuredFault (closed source size : Bool) (width depth : Option Int)
    (frame clusters : Bool) (measure : Option Int) : Option Nat :=
  if !closed then some 0
  else if !source then some 1
  else if !size then some 2
  else if (positiveUnit width).isNone then some 3
  else if (positiveUnit depth).isNone then some 4
  else if !frame then some 5
  else if !clusters then some 6
  else if (positiveUnit measure).isNone then some 7
  else none

/-- Check half-open input ranges against the scalar boundaries in wire order. -/
def clusterCoverage (boundaries : List Nat) (limit : Nat) : Nat → List (Nat × Nat) → Bool
  | cursor, [] => cursor == limit
  | cursor, (a,b) :: rest =>
    if a ≥ b then false
    else if a != cursor || b > limit then false
    else if !boundaries.contains a || !boundaries.contains b then false
    else clusterCoverage boundaries limit b rest

/-- Every admitted dimension retains its value in the engine. -/
theorem positive_unit (input : Option Int) (n : Int) :
    positiveUnit input = some n ↔ input = some n ∧ 1 ≤ n ∧ n < 2147483648 := by
  cases input with
  | none => simp [positiveUnit]
  | some value =>
    rw [positiveUnit]
    repeat' split
    all_goals simp <;> omega

/-- Field order gives a deterministic explanation even with multiple bad values. -/
theorem measured_priority (closed source size : Bool) (width depth : Option Int)
    (frame clusters : Bool) (measure : Option Int) :
    measuredFault closed source size width depth frame clusters measure =
      earliest [closed,source,size,(positiveUnit width).isSome,(positiveUnit depth).isSome,
        frame,clusters,(positiveUnit measure).isSome] := by
  unfold measuredFault
  cases closed
  · rfl
  cases source
  · rfl
  cases size
  · rfl
  cases positiveUnit width
  · rfl
  cases positiveUnit depth
  · rfl
  cases frame
  · rfl
  cases clusters
  · rfl
  cases positiveUnit measure <;> rfl

/-- A validated sequence covers the whole remaining source and ends at scalar boundaries. -/
theorem cluster_partition (boundaries : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (accepted : clusterCoverage boundaries limit cursor spans = true) :
    cursor + (spans.map (fun span => span.2 - span.1)).sum = limit ∧
      spans.all (fun span => decide (cursor ≤ span.1 ∧ span.1 < span.2 ∧ span.2 ≤ limit ∧
        span.1 ∈ boundaries ∧ span.2 ∈ boundaries)) = true := by
  induction spans generalizing cursor with
  | nil => simpa [clusterCoverage] using accepted
  | cons span rest ih =>
    obtain ⟨a,b⟩ := span
    rw [clusterCoverage] at accepted
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    rename_i nonempty fits edges
    simp at fits edges
    obtain ⟨count,all⟩ := ih b accepted
    simp only [List.map_cons, List.sum_cons, decide_eq_true_eq, List.all_eq_true, List.mem_cons] at all ⊢
    constructor
    · omega
    · grind

/-- The largest representable measure. -/
private theorem positive_unit_witness :
    positiveUnit (some 2147483647) = some 2147483647 ↔
      some (2147483647 : Int) = some 2147483647 ∧ 1 ≤ (2147483647 : Int) ∧ (2147483647 : Int) < 2147483648 :=
  positive_unit (some 2147483647) 2147483647

/-- Invalid inline and block sizes precede an invalid frame. -/
private theorem measured_priority_witness :
    measuredFault true true true (some 0) none false true (some 1) =
      earliest [true,true,true,false,false,false,true,true] :=
  measured_priority true true true (some 0) none false true (some 1)

/-- Two contiguous three-byte clusters. -/
private theorem cluster_partition_witness :
    0 + (([(0,3),(3,6)] : List (Nat × Nat)).map (fun span => span.2 - span.1)).sum = 6 ∧
      ([(0,3),(3,6)] : List (Nat × Nat)).all (fun span => decide (0 ≤ span.1 ∧ span.1 < span.2 ∧
        span.2 ≤ 6 ∧ span.1 ∈ [0,3,6] ∧ span.2 ∈ [0,3,6])) = true :=
  cluster_partition [0,3,6] 6 0 [(0,3),(3,6)] (by decide)

/-- Each candidate break lies strictly inside the source at a scalar boundary. -/
def breakInside (limit : Nat) (boundaries : List Nat) (offset : Nat) : Bool :=
  if offset == 0 || offset ≥ limit || !boundaries.contains offset then false else true

/-- A stop must have both a positive position and a well-formed alignment. -/
def validStop (entry : Option Int × Bool) : Bool :=
  if (positiveUnit entry.1).isNone then false else entry.2

/-- Check present settings after defaulting omitted fields and before constructing a paragraph. -/
def settingFault (breaks constructs : List Bool) (stops : List (Option Int × Bool))
    (indent measure : Int) (alignment : Bool) (minimum : Int) (mode style : Bool) : Option Nat :=
  if !(breaks.all id) then some 0
  else if !(constructs.all id) then some 1
  else if !(stops.all validStop) then some 2
  else if indent < 0 ∨ indent ≥ measure then some 3
  else if !alignment then some 4
  else if minimum ≤ 0 ∨ minimum > 65535 then some 5
  else if !mode then some 6
  else if !style then some 7
  else none

/-- Neither endpoint can be reported as an internal break, even for empty text. -/
theorem internal_break (limit : Nat) (boundaries : List Nat) (offset : Nat) :
    breakInside limit boundaries offset = true ↔
      0 < offset ∧ offset < limit ∧ offset ∈ boundaries := by
  by_cases member : offset ∈ boundaries <;> simp [breakInside, member] <;> omega

/-- The position and alignment checks are both necessary and sufficient. -/
theorem stop_exact (position : Option Int) (alignment : Bool) :
    validStop (position,alignment) = true ↔
      (∃ n, position = some n ∧ 1 ≤ n ∧ n < 2147483648) ∧ alignment = true := by
  simp only [validStop, ← positive_unit]
  cases positiveUnit position <;> simp

/-- The earliest invalid setting wins independently of later fields. -/
theorem setting_priority (breaks constructs : List Bool) (stops : List (Option Int × Bool))
    (indent measure : Int) (alignment : Bool) (minimum : Int) (mode style : Bool) :
    settingFault breaks constructs stops indent measure alignment minimum mode style =
      earliest [breaks.all id,constructs.all id,stops.all validStop,decide (0 ≤ indent ∧ indent < measure),
        alignment,decide (1 ≤ minimum ∧ minimum ≤ 65535),mode,style] := by
  unfold settingFault
  cases breaks.all id
  · rfl
  cases constructs.all id
  · rfl
  cases stops.all validStop
  · rfl
  by_cases h : 0 ≤ indent ∧ indent < measure
  · rw [decide_eq_true h, ite_eq_right (show ¬(indent < 0 ∨ indent ≥ measure) by omega)]
    cases alignment
    · rfl
    by_cases m : 1 ≤ minimum ∧ minimum ≤ 65535
    · rw [decide_eq_true m, ite_eq_right (show ¬(minimum ≤ 0 ∨ minimum > 65535) by omega)]
      cases mode <;> cases style <;> rfl
    · rw [decide_eq_false m, ite_eq_left (show minimum ≤ 0 ∨ minimum > 65535 by omega)]
      rfl
  · rw [decide_eq_false h, ite_eq_left (show indent < 0 ∨ indent ≥ measure by omega)]
    rfl

/-- An ASCII byte followed by a three-byte scalar. -/
private theorem internal_break_witness :
    breakInside 4 [0,1,4] 1 = true ↔ 0 < 1 ∧ 1 < 4 ∧ 1 ∈ ([0,1,4] : List Nat) :=
  internal_break 4 [0,1,4] 1

/-- The first positive integer is a valid tab position. -/
private theorem stop_exact_witness :
    validStop (some 1,true) = true ↔
      (∃ n : Int, some 1 = some n ∧ 1 ≤ n ∧ n < 2147483648) ∧ true = true :=
  stop_exact (some 1) true

/-- A zero stop precedes an invalid paragraph alignment. -/
private theorem setting_priority_witness :
    settingFault [true] [] [(some 0,true)] 0 16 false 1 true true =
      earliest [true,true,false,true,false,true,true,true] :=
  setting_priority [true] [] [(some 0,true)] 0 16 false 1 true true

/-- Count signs through each mandatory break, including a sign on the last cluster. -/
def signCounts : Nat → List (Bool × Bool) → List Nat
  | n, [] => [n]
  | n, (sign,cut) :: xs =>
    let count := n + sign.toNat
    if cut then count :: signCounts 0 xs else signCounts count xs

/-- Each line tab advances the iterator before a mandatory break replenishes it. -/
def stopsLeft (capacity : Nat) : Nat → List (Bool × Bool) → Bool
  | _, [] => true
  | remaining, (sign,cut) :: xs =>
    if sign && remaining == 0 then false
    else stopsLeft capacity (if cut then capacity else remaining - sign.toNat) xs

/-- Check every stop against the measure before looking for equal positions. -/
def stopsInterior (measure : Nat) (positions : List Nat) : Bool :=
  !(positions.any fun position => decide (position ≥ measure))

/-- Preserve the builder's order through the first in-band refusal. -/
def paragraphDecision (constructs breaks splits generated : Bool) (measure : Nat)
    (positions : List Nat) (distinct : Bool) (items : List (Bool × Bool))
    (refusal : Option Nat) : Except Nat (Option Nat) :=
  if !constructs then .error 0
  else if !breaks then .error 1
  else if !splits then .error 2
  else if !generated then .error 3
  else if !(stopsInterior measure positions) then .error 4
  else if !distinct then .error 5
  else if !stopsLeft positions.length positions.length items then .error 6
  else .ok refusal

/-- A mandatory break resets exactly the supply consumed by the current span. -/
theorem span_supply (capacity used : Nat) (items : List (Bool × Bool)) (fits : used ≤ capacity) :
    stopsLeft capacity (capacity - used) items =
      ((signCounts used items).all fun count => decide (count ≤ capacity)) := by
  induction items generalizing used with
  | nil => simp [signCounts, stopsLeft, fits]
  | cons item rest ih =>
    obtain ⟨sign,cut⟩ := item
    have reset := ih 0 (Nat.zero_le _)
    simp only [Nat.sub_zero] at reset
    have more (n : Nat) (xs : List (Bool × Bool)) (big : capacity < n) :
          (signCounts n xs).all (fun count => decide (count ≤ capacity)) = false := by
        induction xs generalizing n with
        | nil => simp [signCounts, Nat.not_le.mpr big]
        | cons pair tail next =>
          obtain ⟨s,c⟩ := pair
          have large : capacity < n + s.toNat := by omega
          cases c <;> simp [signCounts, next _ large, Nat.not_le.mpr large]
    cases sign
    · cases cut <;> simp [stopsLeft, signCounts, ih used fits, reset, fits]
    · by_cases spare : used < capacity
      · have good := ih (used + 1) spare
        have room : capacity - used ≠ 0 := by omega
        cases cut <;> simp [signCounts, stopsLeft, room, Nat.sub_sub, good, reset,
          show used + 1 ≤ capacity from spare]
      · have same : used = capacity := by omega
        subst used
        have excess := more (capacity + 1) rest (by omega)
        cases cut <;> simp [stopsLeft, signCounts, excess, show ¬capacity + 1 ≤ capacity by omega]

/-- A terminal position falls outside the strictly interior range. -/
theorem stop_bounds (measure : Nat) (positions : List Nat) :
    stopsInterior measure positions = (positions.all fun position => decide (position < measure)) := by
  apply Bool.eq_iff_iff.mpr
  simp [stopsInterior, List.all_eq_true]

/-- A refusal can reach the response only after all seven input checks. -/
theorem constraint_priority (constructs breaks splits generated : Bool) (measure : Nat)
    (positions : List Nat) (distinct : Bool) (items : List (Bool × Bool))
    (refusal : Option Nat) :
    paragraphDecision constructs breaks splits generated measure positions distinct items refusal =
      match earliest [constructs,breaks,splits,generated,
        positions.all (fun pos => decide (pos < measure)),distinct,
        (signCounts 0 items).all (fun count => decide (count ≤ positions.length))] with
      | some fault => .error fault
      | none => .ok refusal := by
  have supply := span_supply positions.length 0 items (Nat.zero_le _)
  simp only [Nat.sub_zero] at supply
  unfold paragraphDecision
  rw [stop_bounds, supply]
  cases constructs
  · rfl
  cases breaks
  · rfl
  cases splits
  · rfl
  cases generated
  · rfl
  cases positions.all (fun pos => decide (pos < measure))
  · rfl
  cases distinct
  · rfl
  cases (signCounts 0 items).all (fun count => decide (count ≤ positions.length)) <;> rfl

/-- The second sign uses a replenished iterator. -/
private theorem span_supply_witness :
    stopsLeft 1 1 [(true,true),(true,false)] =
      ((signCounts 0 [(true,true),(true,false)]).all fun count => decide (count ≤ 1)) :=
  span_supply 1 0 [(true,true),(true,false)] (by decide)

/-- A repeated position precedes one at the very end of the line. -/
private theorem stop_bounds_witness :
    stopsInterior 32 [8,8,32] =
      (([8,8,32] : List Nat).all fun position => decide (position < 32)) :=
  stop_bounds 32 [8,8,32]

/-- A missing stop invalidates a request even with a refused break. -/
private theorem constraint_priority_witness :
    paragraphDecision true true true true 32 [] true [(true,true)] (some 2) =
      match earliest [true,true,true,true,true,true,false] with
      | some fault => .error fault
      | none => .ok (some 2) :=
  constraint_priority true true true true 32 [] true [(true,true)] (some 2)

/-- Apply the protocol integer check that the page reader chose for a field. -/
def readMetric (entry : Option Int × Bool × String) : Option Int :=
  if entry.2.1 then positiveUnit entry.1 else
    match entry.1 with
    | none => none
    | some n => if n < -2147483648 ∨ n > 2147483647 then none
      else if n < 0 then none else some n

/-- Inspect the six scalar arguments before constructing either axis. -/
def checkedMetrics : List (Option Int × Bool × String) → Except String (List Int)
  | [] => .ok []
  | entry :: rest =>
    match readMetric entry with
    | none => .error entry.2.2
    | some n => (checkedMetrics rest).map (n :: ·)

/-- Preserve the order, minimum, and diagnostic of each call in the page constructor. -/
def pageInputs (read : String → Option Int) : List (Option Int × Bool × String) :=
  [(read "em",true,"invalid page em"),
   (read "characters_per_line",true,"invalid page characters_per_line"),
   (read "lines_per_column",true,"invalid page lines_per_column"),
   (read "columns",true,"invalid page columns"),
   (read "line_gap",false,"invalid page line_gap"),
   (read "column_gap",false,"invalid page column_gap")]

/-- The page grid has four positive counts followed by two nonnegative gaps. -/
def pageScalars (read : String → Option Int) : List (Option Int × Int) :=
  [(read "em",1),
   (read "characters_per_line",1),
   (read "lines_per_column",1),
   (read "columns",1),
   (read "line_gap",0),
   (read "column_gap",0)]

/-- A field must fit in an i32 and meet its own lower bound. -/
theorem metric_exact (entry : Option Int × Bool × String) :
    (readMetric entry).isSome =
      (entry.1.any fun n => decide ((if entry.2.1 then 1 else 0) ≤ n ∧ n ≤ 2147483647)) := by
  rcases entry with ⟨_ | n,minimum,label⟩
  · cases minimum <;> rfl
  · apply Bool.eq_iff_iff.mpr
    cases minimum <;> simp [readMetric, positiveUnit]
    all_goals repeat' split
    all_goals simp <;> omega

/-- Every successfully read value is kept, and a malformed field ends the read. -/
theorem metric_read (entries : List (Option Int × Bool × String)) :
    (checkedMetrics entries).toOption = entries.mapM readMetric := by
  induction entries with
  | nil => rfl
  | cons entry tail ih =>
    rw [checkedMetrics, List.mapM_cons]
    cases readMetric entry with
    | none => rfl
    | some n =>
      rw [← ih]
      cases checkedMetrics tail <;> rfl

/-- Later fields cannot replace the diagnostic of the first invalid setting. -/
theorem metric_diagnostic (good : List (Option Int × Bool × String)) (bad : Option Int × Bool × String)
    (tail : List (Option Int × Bool × String)) (prior : good.all (fun e => (readMetric e).isSome) = true)
    (failure : readMetric bad = none) :
    checkedMetrics (good ++ bad :: tail) = .error bad.2.2 := by
  induction good with
  | nil => simp [checkedMetrics, failure]
  | cons head rest ih =>
    simp only [List.all_cons, Bool.and_eq_true] at prior
    rw [List.cons_append, checkedMetrics, ih prior.2]
    cases h : readMetric head
    · simp [h] at prior
    · rfl

/-- The extracted calls admit exactly four positive counts and two nonnegative gaps. -/
theorem page_values (read : String → Option Int) :
    (checkedMetrics (pageInputs read)).toOption.isSome =
      ((pageScalars read).all fun field => field.1.any fun n => decide (field.2 ≤ n ∧ n ≤ 2147483647)) := by
  have exactRead (entries : List (Option Int × Bool × String)) :
      (entries.mapM readMetric).isSome = entries.all (fun e => (readMetric e).isSome) := by
    induction entries with
    | nil => rfl
    | cons entry rest ih =>
      rw [List.mapM_cons, List.all_cons, ← ih]
      cases readMetric entry <;> cases rest.mapM readMetric <;> rfl
  rw [metric_read, exactRead]
  simp only [pageInputs, pageScalars, List.all_cons, List.all_nil, metric_exact]
  rfl

/-- A zero gap meets a nonnegative bound. -/
private theorem metric_exact_witness :
    (readMetric (some 0,false,"gap")).isSome =
      ((some (0 : Int)).any fun n => decide ((0 : Int) ≤ n ∧ n ≤ 2147483647)) :=
  metric_exact (some 0,false,"gap")

/-- A positive count may be followed by a zero gap. -/
private theorem metric_read_witness :
    (checkedMetrics [(some 1,true,"count"),(some 0,false,"gap")]).toOption =
      [(some (1 : Int),true,"count"),(some 0,false,"gap")].mapM readMetric :=
  metric_read [(some 1,true,"count"),(some 0,false,"gap")]

/-- A missing count takes priority over a negative gap. -/
private theorem metric_diagnostic_witness :
    checkedMetrics ([(some 8,true,"em")] ++ (none,true,"columns") :: [(some (-1),false,"gap")]) =
      .error "columns" :=
  metric_diagnostic [(some 8,true,"em")] (none,true,"columns") [(some (-1),false,"gap")]
    (by decide) (by decide)

/-- A measured page with one-unit cells and one-unit gaps. -/
private theorem page_values_witness :
    (checkedMetrics (pageInputs (fun _ => some 1))).toOption.isSome =
      ((pageScalars (fun _ => some 1)).all fun field =>
        field.1.any fun n => decide (field.2 ≤ n ∧ n ≤ 2147483647)) :=
  page_values (fun _ => some 1)

/-- The first failed lookup in each class has a distinct diagnostic. -/
def figureTarget : String := "an illustration must reference the start of a body cluster"

/-- Tables share the body index used by illustrations. -/
def tableTarget : String := "a table must reference the start of a body cluster"

/-- All identifiers are registered before testing the three groups of references. -/
def objectTargets (ids : List String) (body figures tables notes : List (String × Nat)) : Option String :=
  if ids.Nodup then
    if !(figures.all fun mark => body.contains mark) then some figureTarget
    else if !(tables.all fun mark => body.contains mark) then some tableTarget
    else referenceError ids body notes
  else some duplicateName

/-- Start offsets, paired with block identity, are the only lookup keys. -/
def startsOf (key : String) (spans : List (Nat × Nat)) : List (String × Nat) :=
  spans.map fun span => (key,span.1)

/-- Every referenced object must target an available cluster in a named block. -/
theorem object_references (ids : List String) (body figures tables notes : List (String × Nat)) :
    objectTargets ids body figures tables notes = none ↔
      ids.Nodup ∧ figures ⊆ body ∧ tables ⊆ body ∧ notes ⊆ body := by
  have found (refs : List (String × Nat)) :
      refs.all (fun mark => body.contains mark) = true ↔ refs ⊆ body := by
    simp only [List.all_eq_true, List.contains_iff_mem]
    exact ⟨fun h _ hx => h _ hx, fun h _ hx => h hx⟩
  rw [← found figures, ← found tables]
  by_cases unique : ids.Nodup
  · rw [objectTargets, ite_eq_left unique]
    cases hf : figures.all (fun mark => body.contains mark) <;>
      cases ht : tables.all (fun mark => body.contains mark) <;>
      simp [valid_references,unique]
  · simp [objectTargets, unique]

/-- A duplicate wins even if all three classes refer to missing clusters. -/
theorem duplicate_reference (ids : List String) (body figures tables notes : List (String × Nat))
    (repeated : ¬ ids.Nodup) :
    objectTargets ids body figures tables notes = some duplicateName := by
  simp [objectTargets, repeated]

/-- Offsets beyond the end cannot coincide with a cluster start. -/
theorem bounded_target (key : String) (limit : Nat) (boundaries : List Nat)
    (spans : List (Nat × Nat)) (point : String × Nat)
    (valid : clusterCoverage boundaries limit 0 spans = true)
    (hit : point ∈ startsOf key spans) :
    point.1 = key ∧ point.2 < limit ∧ point.2 ∈ boundaries := by
  obtain ⟨span,found,rfl⟩ := List.mem_map.mp hit
  have checked := List.all_eq_true.mp (cluster_partition boundaries limit 0 spans valid).2 span found
  simp only [decide_eq_true_eq] at checked
  exact ⟨rfl, Nat.lt_of_lt_of_le checked.2.1 checked.2.2.1, checked.2.2.2.1⟩

/-- All three marks may share the first scalar. -/
private theorem object_references_witness :
    objectTargets ["p","f","t","n"] [("p",0)] [("p",0)] [("p",0)] [("p",0)] = none ↔
      ["p","f","t","n"].Nodup ∧ ([("p",0)] : List (String × Nat)) ⊆ [("p",0)] ∧
      ([("p",0)] : List (String × Nat)) ⊆ [("p",0)] ∧ ([("p",0)] : List (String × Nat)) ⊆ [("p",0)] :=
  object_references ["p","f","t","n"] [("p",0)] [("p",0)] [("p",0)] [("p",0)]

/-- The widest protocol integer is still a reference when names collide. -/
private theorem duplicate_reference_witness :
    objectTargets ["p","p"] [] [("p",9223372036854775807)] [("p",2)] [("q",1)] = some duplicateName :=
  duplicate_reference ["p","p"] [] [("p",9223372036854775807)] [("p",2)] [("q",1)] (by decide)

/-- A three-byte mark ends where another may begin. -/
private theorem bounded_target_witness :
    ("p",3).1 = "p" ∧ ("p",3).2 < 6 ∧ ("p",3).2 ∈ ([0,3,6] : List Nat) :=
  bounded_target "p" 6 [0,3,6] [(0,3),(3,6)] ("p",3) (by decide) (by decide)

/-- Inspect builder results in source order, recording only errors outside the response protocol. -/
def builderFault : List (Except Nat (Option Nat)) → Option Nat
  | [] => none
  | .error message :: _ => some message
  | .ok _ :: rest => builderFault rest

/-- Inspect every body block before inspecting the contents of footnotes. -/
def documentFault (body notes : List (Except Nat (Option Nat))) : Option Nat :=
  builderFault (body ++ notes)

/-- A successful prefix can contain arbitrarily many in-band refusals. -/
private theorem successful_prefix (prefixes : List (Option Nat))
    (suffix : List (Except Nat (Option Nat))) :
    builderFault (prefixes.map Except.ok ++ suffix) = builderFault suffix := by
  induction prefixes with
  | nil => rfl
  | cons _ _ ih => simpa only [List.map_cons, List.cons_append, builderFault] using ih

/-- Even a refused first block cannot conceal a later invalid paragraph or note. -/
theorem refusal_priority (prefixes : List (Option Nat)) (reason : Nat)
    (rest notes : List (Except Nat (Option Nat))) :
    documentFault (prefixes.map Except.ok ++ .error reason :: rest) notes = some reason ∧
    documentFault (prefixes.map Except.ok) (.error reason :: notes) = some reason := by
  simp [documentFault, List.append_assoc, successful_prefix, builderFault]

/-- Every invalid paragraph reaches the outer failure channel before layout. -/
theorem complete_preflight (body notes : List (Except Nat (Option Nat))) :
    documentFault body notes = none ↔
      (body.all fun entry => entry.toOption.isSome) = true ∧
      (notes.all fun entry => entry.toOption.isSome) = true := by
  have exactList (items : List (Except Nat (Option Nat))) :
      builderFault items = none ↔ (items.all fun entry => entry.toOption.isSome) = true := by
    induction items with
    | nil => simp [builderFault]
    | cons head tail ih =>
      cases head <;> simp [builderFault, ih, Except.toOption]
  simp only [documentFault, exactList, List.all_append, Bool.and_eq_true]

/-- The error on the second block wins over both a refused break and a broken note. -/
private theorem refusal_priority_witness :
    documentFault [.ok (some 3), .error 2] [.error 4] = some 2 ∧
    documentFault [.ok (some 3)] [.error 2, .error 4] = some 2 :=
  refusal_priority [some 3] 2 [] [.error 4]

/-- A complete document can carry a refusal on either channel. -/
private theorem complete_preflight_witness :
    documentFault [.ok (some 3)] [.ok none] = none ↔
      ([(.ok (some 3) : Except Nat (Option Nat))].all fun entry => entry.toOption.isSome) = true ∧
      ([(.ok none : Except Nat (Option Nat))].all fun entry => entry.toOption.isSome) = true :=
  complete_preflight [.ok (some 3)] [.ok none]

/-- A heading contributes an identifier but no reference targets. -/
def bodyMarks (blocks : List (String × Bool × List (Nat × Nat))) : List (String × Nat) :=
  blocks.flatMap fun block => if block.2.1 then [] else startsOf block.1 block.2.2

/-- Every accepted mark selects a cluster start in an ordinary body paragraph. -/
theorem body_targets (blocks : List (String × Bool × List (Nat × Nat))) (key : String) (offset : Nat) :
    (key,offset) ∈ bodyMarks blocks ↔
      ∃ spans, (key,false,spans) ∈ blocks ∧ ∃ stop, (offset,stop) ∈ spans := by
  rw [bodyMarks, List.mem_flatMap]
  constructor
  · rintro ⟨⟨name,heading,spans⟩,mem,found⟩
    cases heading
    · simp [startsOf] at found
      obtain ⟨⟨stop,hit⟩,eq⟩ := found
      exact ⟨spans,eq ▸ mem,stop,hit⟩
    · simp at found
  · rintro ⟨spans,mem,stop,hit⟩
    exact ⟨(key,false,spans),mem,by simp [startsOf]; exact ⟨stop,hit⟩⟩

/-- A title and its following paragraph can have identical byte intervals. -/
private theorem body_targets_witness :
    ("p",0) ∈ bodyMarks [("h",true,[(0,3)]),("p",false,[(0,3)])] ↔
      ∃ spans, ("p",false,spans) ∈ [("h",true,[(0,3)]),("p",false,[(0,3)])] ∧
        ∃ stop, (0,stop) ∈ spans :=
  body_targets [("h",true,[(0,3)]),("p",false,[(0,3)])] "p" 0

/-- Resolve the optional inline role only when no block reservation or note competes. -/
def sharedRole (block : Option Nat) (title : Option Bool) (target : Option String) (offset : Option Nat) :
    Option (Bool ⊕ (Option Nat ⊕ String × Nat)) :=
  match title, block, target, offset with
  | none, b, id, byte => (replayRole b id byte).map Sum.inr
  | some t, none, none, none => some (.inl t)
  | _, _, _, _ => none

/-- An inline heading needs its own field and excludes all other roles. -/
theorem shared_role (block : Option Nat) (title : Option Bool)
    (target : Option String) (offset : Option Nat) (cut : Bool) :
    sharedRole block title target offset = some (.inl cut) ↔
      block = none ∧ title = some cut ∧ target = none ∧ offset = none := by
  cases block <;> cases title <;> cases target <;> cases offset <;> simp [sharedRole,replayRole]

/-- Preserve explicit gaps after parsing the nonnegative fixed point distances. -/
def savedTitle (cut : Bool) (gap : Option Nat) (indent lineGap : Option Nat) (compact : Option Bool) :
    Option (Bool × Option Nat × Option (Nat × Nat) × Bool) :=
  match indent, lineGap with
  | none, none =>
    if cut || compact.isNone then some (cut,gap,none,compact.getD false) else none
  | some left, some between =>
    if cut then some (true,gap,some (left,between),compact.getD false) else none
  | _, _ => none

/-- Only cut-in titles carry paired spacing and a compact-foot switch. -/
theorem saved_spacing (cut : Bool) (gap indent lineGap : Option Nat) (compact : Option Bool) :
    (savedTitle cut gap indent lineGap compact).isSome = true ↔
      (indent.isSome = lineGap.isSome ∧ (cut = true ∨ (indent = none ∧ compact = none))) := by
  cases cut <;> cases indent <;> cases lineGap <;> cases compact <;> simp [savedTitle]

/-- A run-in heading has no footnote target or offset. -/
private theorem shared_role_witness :
    sharedRole none (some false) none none = some (.inl false) ↔
      (none : Option Nat) = none ∧ some false = some false ∧
      (none : Option String) = none ∧ (none : Option Nat) = none :=
  shared_role none (some false) none none false

/-- A cut-in title may specify zero for both spacing values. -/
private theorem saved_spacing_witness :
    (savedTitle true none (some 0) (some 0) (some true)).isSome = true ↔
      (some 0).isSome = (some 0).isSome ∧
      (true = true ∨ (some 0 = none ∧ some true = none)) :=
  saved_spacing true none (some 0) (some 0) (some true)

/-- Invalid column fields stop the stream, while a valid span outside the page is a layout refusal. -/
def columnDecision (columns : Int) (span first : Option Int) : Option Bool :=
  match span with
  | none => if first.isSome then none else some true
  | some width =>
    let offset := first.getD 0
    if 2 ≤ width ∧ width < 2147483648 ∧ 0 ≤ offset ∧ offset < 2147483648 then
      some (decide (offset ≤ columns - width))
    else none

/-- A plain heading permits neither an isolated column index nor a second width. -/
theorem span_absent (columns : Int) (first : Option Int) :
    columnDecision columns none first = some true ↔ first = none := by
  cases first <;> simp [columnDecision]

/-- Width and origin are checked independently before the page constraint. -/
theorem span_outside (columns width : Int) (first : Option Int) :
    columnDecision columns (some width) first = some false ↔
      2 ≤ width ∧ width ≤ 2147483647 ∧ 0 ≤ first.getD 0 ∧ first.getD 0 ≤ 2147483647 ∧
        columns < first.getD 0 + width := by
  simp only [columnDecision]
  split <;> simp <;> omega

/-- Every accepted span starts on the page and contains all its columns. -/
theorem span_inside (columns width : Int) (first : Option Int) :
    columnDecision columns (some width) first = some true ↔
      2 ≤ width ∧ width ≤ 2147483647 ∧ 0 ≤ first.getD 0 ∧ first.getD 0 ≤ 2147483647 ∧
        first.getD 0 + width ≤ columns := by
  simp only [columnDecision]
  split <;> simp <;> omega

/-- An ordinary heading has no start column. -/
private theorem span_absent_witness :
    columnDecision 5 none none = some true ↔ (none : Option Int) = none :=
  span_absent 5 none

/-- A requested start of three cannot fit three columns on a five-column page. -/
private theorem span_outside_witness :
    columnDecision 5 (some 3) (some 3) = some false ↔
      (2 : Int) ≤ 3 ∧ (3 : Int) ≤ 2147483647 ∧ (0 : Int) ≤ 3 ∧ (3 : Int) ≤ 2147483647 ∧
        (5 : Int) < 3 + 3 :=
  span_outside 5 3 (some 3)

/-- The last possible three-column span starts at two. -/
private theorem span_inside_witness :
    columnDecision 5 (some 3) (some 2) = some true ↔
      (2 : Int) ≤ 3 ∧ (3 : Int) ≤ 2147483647 ∧ (0 : Int) ≤ 2 ∧ (2 : Int) ≤ 2147483647 ∧
        (2 : Int) + 3 ≤ 5 :=
  span_inside 5 3 (some 2)

/-- A replay span requires both counts before layout checks the page. -/
def savedSpan (height width first : Option Int) : Option (Int × Int × Option Int) :=
  match height,width with
  | some h,some w =>
    if 0 < h ∧ h < 2147483648 ∧ (columnDecision 0 (some w) first).isSome then
      some (h,w,first)
    else none
  | _,_ => none

/-- The saved column fields recover the original span before a grid is chosen. -/
theorem saved_span (height width first : Option Int) (h w : Int) (origin : Option Int) :
    savedSpan height width first = some (h,w,origin) ↔
      height = some h ∧ width = some w ∧ first = origin ∧
        1 ≤ h ∧ h < 2147483648 ∧ 2 ≤ w ∧ w < 2147483648 ∧
        0 ≤ origin.getD 0 ∧ origin.getD 0 < 2147483648 := by
  cases height <;> cases width <;> simp only [savedSpan, columnDecision] <;> grind

/-- The third column of a five-column page can start a three-column heading. -/
private theorem saved_span_witness :
    savedSpan (some 2) (some 3) (some 2) = some (2,3,some 2) ↔
      some (2 : Int) = some 2 ∧ some (3 : Int) = some 3 ∧ some (2 : Int) = some 2 ∧
        (1 : Int) ≤ 2 ∧ (2 : Int) < 2147483648 ∧ (2 : Int) ≤ 3 ∧ (3 : Int) < 2147483648 ∧
        (0 : Int) ≤ (some 2).getD 0 ∧ (some (2 : Int)).getD 0 < 2147483648 :=
  saved_span (some 2) (some 3) (some 2) 2 3 (some 2)

/-- The protocol handler supplies the diagnostic text or a compact response without its line feed. -/
abbrev Content := Nat → List Char → String ⊕ String

/-- Add framing to an already serialized response or diagnostic. -/
def send (answer : Content) : Handler := fun number input =>
  match answer number input with
  | .inl message => .inl (diagnostic message)
  | .inr response => .inr (response.toUTF8.data.toList ++ [10])

/-- The decrement and final character of a successful output branch. -/
structure Delivery where
  /-- Number of messages consumed by one response. -/
  charge : Nat
  /-- Last scalar of the string handed to the encoder. -/
  last : Char

/-- The operands of the GHC response branch. -/
def haskellDelivery : Delivery :=
  ⟨1, Char.ofNat 10⟩

/-- Append the terminator before encoding and update the quota only on success. -/
def writeReply (code : Delivery) (answer : Content) (s : Reader) (chars : List Char) : Reader :=
  match answer s.number chars with
  | .inl message => stop s message
  | .inr response =>
    let bytes := (response ++ String.singleton code.last).toUTF8.data.toList
    { s with
      number := s.number + 1
      bytes := []
      messages := s.messages - code.charge
      replies := bytes :: s.replies }

/-- Decode once, skip blank records before the quota test, and deliver the remaining record. -/
def haskellRecord (answer : Content) (s : Reader) : Reader :=
  match decode s.bytes.reverse.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some text =>
    if haskellBlank text then { s with number := s.number + 1, bytes := [] }
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else writeReply haskellDelivery answer s text

/-- The Haskell branches preserve every response, diagnostic, and counter on a complete record. -/
theorem haskell_record (answer : Content) (s : Reader) (payload : 10 ∉ s.bytes) :
    haskellRecord answer s = dispatch (send answer) s := by
  have operands : haskellDelivery.charge = 1 ∧ haskellDelivery.last = Char.ofNat 10 := by decide
  unfold haskellRecord dispatch
  dsimp only
  rw [show (⟨s.bytes.reverse.toArray⟩ : ByteArray) = s.bytes.reverse.toByteArray by apply ByteArray.ext; simp]
  cases decoded : decode s.bytes.reverse.toByteArray with
  | none => rfl
  | some text =>
    dsimp only
    rw [haskell_blank _ text decoded (by simpa using payload)]
    split
    · rfl
    split
    · rfl
    unfold writeReply send
    cases answer s.number text with
    | inl => rfl
    | inr response =>
      simp only [operands.1, operands.2]
      rfl

/-- A response at the last available message. -/
private theorem haskell_record_witness :
    haskellRecord (fun _ _ => .inr "{}") ⟨3, 1, 2, [125,123], [], none⟩ =
      dispatch (send (fun _ _ => .inr "{}")) ⟨3, 1, 2, [125,123], [], none⟩ :=
  haskell_record (fun _ _ => .inr "{}") ⟨3, 1, 2, [125,123], [], none⟩ (by decide)

/-- Finish an input stream using a record interpreter at the last unterminated line. -/
def endWith (respond : Reader → Reader) (s : Reader) : Transcript :=
  let last := if s.error.isSome || s.bytes.isEmpty then s else respond s
  match last.error with
  | none => (last.replies.reverse, [], 0)
  | some failure => (last.replies.reverse, failure, 2)

/-- Connect the decoder to the actual vector or reverse-list accumulator. -/
def deliverParts (respond : Reader → Reader) (s : Reader) (buffer : Buffer) : List Part → Transcript
  | [] => endWith respond { s with bytes := buffer.payload.reverse }
  | (bytes,lf) :: rest =>
    if s.error.isSome then endWith respond s else
    match buffer.check s bytes.length lf with
    | .inl err => overflow s err
    | .inr (_, budget) =>
      let charged := { s with bytes := (buffer.finish bytes).reverse, stream := budget }
      deliverParts respond (if lf then respond charged else charged) (buffer.next bytes lf) rest

/-- A terminator is absent from every delivered record, including the one at EOF. -/
theorem records_delivered (respond : Reader → Reader) (answer : Handler)
    (record : ∀ r, 10 ∉ r.bytes → respond r = dispatch answer r)
    (s : Reader) (buffer : Buffer) (parts : List Part)
    (prior : 10 ∉ buffer.payload)
    (clean : parts.all (fun p => !p.1.contains 10) = true) :
    deliverParts respond s buffer parts = readParts answer s buffer parts := by
  induction parts generalizing s buffer with
  | nil =>
    rw [deliverParts, readParts]
    unfold endWith close
    rw [record _ (by simpa using prior)]
  | cons head tail ih =>
    obtain ⟨bytes,lf⟩ := head
    have data : 10 ∉ bytes ∧ tail.all (fun p => !p.1.contains 10) = true := by simpa using clean
    rw [deliverParts, readParts]
    split
    · rename_i failed
      simp only [endWith, close, failed, Bool.true_or, ↓reduceIte]
    · cases buffer.check s bytes.length lf with
      | inl => rfl
      | inr pair =>
        have payload : 10 ∉ buffer.finish bytes := by simp [finish_part, prior, data.1]
        have next : 10 ∉ (buffer.next bytes lf).payload := by
          cases lf
          · exact payload
          · cases buffer <;> simp [Buffer.next, Buffer.payload, gather]
        cases pair
        dsimp only [afterPart]
        rw [record _ (by simpa using payload)]
        exact ih _ _ next data.2

/-- The final byte sequence starts with an earlier read. -/
private theorem records_delivered_witness :
    deliverParts (haskellRecord (fun _ _ => .inr "{}")) ⟨10, 1, 2, [123], [], none⟩
      (.pieces [[123]]) [([125],false)] =
    readParts (send (fun _ _ => .inr "{}")) ⟨10, 1, 2, [123], [], none⟩
      (.pieces [[123]]) [([125],false)] :=
  records_delivered _ _ (haskell_record (fun _ _ => .inr "{}")) ⟨10, 1, 2, [123], [], none⟩
    (.pieces [[123]]) [([125],false)] (by decide) (by decide)

/-- Start the Haskell executable with no buffered bytes. -/
def haskellMessages (answer : Content) (chunks : List (List UInt8)) : Transcript :=
  deliverParts (haskellRecord answer) ⟨268435456,200000,1,[],[],none⟩ (.pieces []) (chunks.flatMap recordParts)

/-- All reads use the GHC guards, quota updates, and output terminator. -/
theorem haskell_messages (answer : Content) (chunks : List (List UInt8)) :
    haskellMessages answer chunks = readStream (send answer) chunks := by
  unfold haskellMessages
  rw [records_delivered _ _ (haskell_record answer) _ _ _ (by decide) (break_chunks chunks).2]
  exact haskell_records (send answer) chunks

/-- Split a scalar in the first message and omit the last delimiter. -/
private theorem haskell_messages_witness :
    haskellMessages (fun _ _ => .inr "{}") [[227], [129,130,10,255]] =
      readStream (send (fun _ _ => .inr "{}")) [[227], [129,130,10,255]] :=
  haskell_messages (fun _ _ => .inr "{}") [[227], [129,130,10,255]]

/-- Print the compact JSON string and the line feed as two writes. -/
def printReply (answer : Content) (s : Reader) (chars : List Char) : Reader :=
  match answer s.number chars with
  | .inl reason => stop s reason
  | .inr json =>
    { s with
      messages := s.messages - 1
      number := s.number + 1
      bytes := []
      replies := (json.toUTF8.data.toList ++ [10]) :: s.replies }

/-- The OCaml protocol tests the original bytes for whitespace after UTF-8 validation. -/
def ocamlRecord (answer : Content) (s : Reader) : Reader :=
  let line := s.bytes.reverse
  match decode line.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if ocamlBlank line then { s with bytes := [], number := s.number + 1 }
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else printReply answer s chars

/-- The OCaml error paths and successful output agree with protocol dispatch. -/
theorem ocaml_record (answer : Content) (s : Reader) :
    ocamlRecord answer s = dispatch (send answer) s := by
  unfold ocamlRecord dispatch
  dsimp only
  rw [show (⟨s.bytes.reverse.toArray⟩ : ByteArray) = s.bytes.reverse.toByteArray by apply ByteArray.ext; simp]
  cases decoded : decode s.bytes.reverse.toByteArray with
  | none => rfl
  | some chars =>
    dsimp only
    rw [ocaml_blank]
    split
    · rfl
    split
    · rfl
    unfold printReply send
    cases answer s.number chars <;> rfl

/-- A malformed scalar after a valid response. -/
private theorem ocaml_record_witness :
    ocamlRecord (fun _ _ => .inr "{}") ⟨4, 1, 2, [255], [[10]], none⟩ =
      dispatch (send (fun _ _ => .inr "{}")) ⟨4, 1, 2, [255], [[10]], none⟩ :=
  ocaml_record (fun _ _ => .inr "{}") ⟨4, 1, 2, [255], [[10]], none⟩

/-- Install a complete native record procedure in the byte loop. -/
def readByte (program : ByteLoop) (respond : Reader → Reader) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = program.total then stop s "input exceeds the 268435456 byte total limit"
  else if byte = program.delimiter then respond { s with stream := s.stream + 1 }
  else if s.bytes.length = program.limit then stop s "input message exceeds the 1048576 byte line limit"
  else { s with stream := s.stream + 1, bytes := byte :: s.bytes }

/-- Connect both counter-based readers to their own decoder at LF and at EOF. -/
def byteMessages (program : ByteLoop) (respond : Reader → Reader)
    (chunks : List (List UInt8)) : Transcript :=
  let state := chunks.foldl (fun s part => part.foldl (readByte program respond) s)
    ⟨0, 200000, 1, [], [], none⟩
  endWith respond (remaining state)

/-- Run the typed OCaml reader and request guard. -/
def ocamlMessages (answer : Content) : List (List UInt8) → Transcript :=
  byteMessages ocamlLoop (ocamlRecord answer)

/-- OCaml delivery agrees with a contiguous input for every partition. -/
theorem ocaml_messages (answer : Content) (chunks : List (List UInt8)) :
    ocamlMessages answer chunks = readStream (send answer) chunks := by
  unfold ocamlMessages
  rw [funext (ocaml_record answer)]
  exact ocaml_records (send answer) chunks

/-- A split after the opening brace and a malformed last record. -/
private theorem ocaml_messages_witness :
    ocamlMessages (fun _ _ => .inr "{}") [[32],[10,123],[125,10,255]] =
      readStream (send (fun _ _ => .inr "{}")) [[32],[10,123],[125,10,255]] :=
  ocaml_messages (fun _ _ => .inr "{}") [[32],[10,123],[125,10,255]]

/-- The Racket server counts responses already sent and skips empty strings. -/
def racketRecord (answer : Content) (s : Reader) : Reader :=
  match decode s.bytes.reverse.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if racketBlank chars then { s with bytes := [], number := s.number + 1 }
    else if 200000 - s.messages = 200000 then stop s "input exceeds the 200000 message limit"
    else printReply answer s chars

/-- The Racket characters, message count, and response writes implement the byte contract. -/
theorem racket_record (answer : Content) (s : Reader) :
    racketRecord answer s = dispatch (send answer) s := by
  unfold racketRecord dispatch
  dsimp only
  rw [show (⟨s.bytes.reverse.toArray⟩ : ByteArray) = s.bytes.reverse.toByteArray by apply ByteArray.ext; simp]
  cases decoded : decode s.bytes.reverse.toByteArray with
  | none => rfl
  | some chars =>
    dsimp only
    simp only [racket_blank _ chars decoded, show 200000 - s.messages = 200000 ↔ s.messages = 0 by omega]
    split
    · rfl
    split
    · rfl
    unfold printReply send
    cases answer s.number chars <;> rfl

/-- A blank line at the message limit. -/
private theorem racket_record_witness :
    racketRecord (fun _ _ => .inr "{}") ⟨2, 0, 2, [9,32], [[10]], none⟩ =
      dispatch (send (fun _ _ => .inr "{}")) ⟨2, 0, 2, [9,32], [[10]], none⟩ :=
  racket_record (fun _ _ => .inr "{}") ⟨2, 0, 2, [9,32], [[10]], none⟩

/-- Run the expanded Racket reader with its decoded-string test. -/
def racketMessages (answer : Content) : List (List UInt8) → Transcript :=
  byteMessages racketLoop (racketRecord answer)

/-- Racket delivery agrees with a contiguous input even when reads split a scalar. -/
theorem racket_messages (answer : Content) (chunks : List (List UInt8)) :
    racketMessages answer chunks = readStream (send answer) chunks := by
  unfold racketMessages
  rw [funext (racket_record answer)]
  exact racket_records (send answer) chunks

/-- A split after the opening brace and a malformed last record. -/
private theorem racket_messages_witness :
    racketMessages (fun _ _ => .inr "{}") [[32],[10,123],[125,10,255]] =
      readStream (send (fun _ _ => .inr "{}")) [[32],[10,123],[125,10,255]] :=
  racket_messages (fun _ _ => .inr "{}") [[32],[10,123],[125,10,255]]

/-- Upper bounds of the three accepted ranges in the expanded Racket digit decoder. -/
structure Alphabet where
  /-- Last decimal digit. -/
  decimal : Nat
  /-- Last uppercase hexadecimal letter. -/
  upper : Nat
  /-- Last lowercase hexadecimal letter. -/
  lower : Nat

/-- The inclusive tests on the scalar passed to the decoder. -/
def racketAlphabet : Alphabet :=
  ⟨57, 70, 102⟩

/-- Evaluate the three arithmetic branches on an arbitrary input character. -/
def racketDigit (c : Nat) : Option Nat :=
  if 48 ≤ c ∧ c ≤ racketAlphabet.decimal then some (c - 48)
  else if 65 ≤ c ∧ c ≤ racketAlphabet.upper then some (10 + (c - 65))
  else if 97 ≤ c ∧ c ≤ racketAlphabet.lower then some (10 + (c - 97))
  else none

/-- RFC 8259 section 7 accepts exactly three contiguous ranges, with two spellings for 10 through 15. -/
theorem racket_digit (c n : Nat) :
    racketDigit c = some n ↔
      (n < 10 ∧ c = 48 + n) ∨ (10 ≤ n ∧ n < 16 ∧ (c = 55 + n ∨ c = 87 + n)) := by
  have bounds : racketAlphabet.decimal = 57 ∧ racketAlphabet.upper = 70 ∧
      racketAlphabet.lower = 102 := by decide
  simp only [racketDigit, bounds.1, bounds.2.1, bounds.2.2]
  split <;> grind

/-- A lowercase letter at the upper boundary. -/
private theorem racket_digit_witness :
    racketDigit 102 = some 15 ↔
      (15 < 10 ∧ 102 = 48 + 15) ∨ (10 ≤ 15 ∧ 15 < 16 ∧ (102 = 55 + 15 ∨ 102 = 87 + 15)) :=
  racket_digit 102 15

/-- Parse a run of digits from left to right, failing at the first invalid character. -/
def scanDigits : Nat → List Nat → Option Nat
  | acc, [] => some acc
  | acc, c :: rest => do
    let digit ← racketDigit c
    scanDigits (acc * 16 + digit) rest

/-- The four characters after the Unicode escape marker, excluding the suffix. -/
def readHex4 (input : List Nat) : Option Nat :=
  if input.length < 4 then none else scanDigits 0 (input.take 4)

/-- All four digits contribute to the code unit, independently of the suffix. -/
theorem hex4_value (a b c d i j k l : Nat) (tail : List Nat)
    (first : racketDigit a = some i) (second : racketDigit b = some j)
    (third : racketDigit c = some k) (fourth : racketDigit d = some l) :
    readHex4 (a :: b :: c :: d :: tail) = some (4096 * i + 256 * j + 16 * k + l) ∧
    4096 * i + 256 * j + 16 * k + l < 65536 := by
  have hi := (racket_digit a i).mp first
  have hj := (racket_digit b j).mp second
  have hk := (racket_digit c k).mp third
  have hl := (racket_digit d l).mp fourth
  unfold readHex4
  rw [ite_eq_right (by simp), show (a :: b :: c :: d :: tail).take 4 = [a,b,c,d] from rfl]
  simp [scanDigits, first, second, third, fourth]
  omega

/-- A four-digit uppercase code unit followed by punctuation. -/
private theorem hex4_value_witness :
    readHex4 [65,66,67,68,34] = some (4096 * 10 + 256 * 11 + 16 * 12 + 13) ∧
    4096 * 10 + 256 * 11 + 16 * 12 + 13 < 65536 :=
  hex4_value 65 66 67 68 10 11 12 13 [34] (by decide) (by decide) (by decide) (by decide)

/-- The accepted alphabet excludes signs, alternate radices, and non-ASCII digits. -/
private theorem scan_letters (acc : Nat) (input : List Nat) :
    (scanDigits acc input).isSome = true ↔
      ∀ c ∈ input, (48 ≤ c ∧ c ≤ 57) ∨ (65 ≤ c ∧ c ≤ 70) ∨ (97 ≤ c ∧ c ≤ 102) := by
  induction input generalizing acc with
  | nil => simp [scanDigits]
  | cons c tail ih =>
    cases digit : racketDigit c with
    | none =>
      have absent : ¬((48 ≤ c ∧ c ≤ 57) ∨ (65 ≤ c ∧ c ≤ 70) ∨ (97 ≤ c ∧ c ≤ 102)) := by
        have decimal := racket_digit c (c - 48)
        have upper := racket_digit c (c - 55)
        have lower := racket_digit c (c - 87)
        simp only [digit, reduceCtorEq, false_iff] at decimal upper lower
        grind
      simp [scanDigits, digit, absent]
    | some n =>
      have accepted := (racket_digit c n).mp digit
      have head : (48 ≤ c ∧ c ≤ 57) ∨ (65 ≤ c ∧ c ≤ 70) ∨ (97 ≤ c ∧ c ≤ 102) := by omega
      simp [scanDigits, digit, head, ih]

/-- A Unicode escape needs four ASCII hexadecimal digits before surrogate pairing. -/
theorem hex4_exact (input : List Nat) :
    (readHex4 input).isSome = true ↔ 4 ≤ input.length ∧
      (input.take 4).all (fun c => decide ((48 ≤ c ∧ c ≤ 57) ∨ (65 ≤ c ∧ c ≤ 70) ∨ (97 ≤ c ∧ c ≤ 102))) = true := by
  unfold readHex4
  split
  · rename_i short
    simp [Nat.not_le.mpr short]
  · rename_i enough
    simp [Nat.le_of_not_lt enough, scan_letters, List.all_eq_true]

/-- All three ranges followed by a sign outside the code unit. -/
private theorem hex4_exact_witness :
    (readHex4 [48,65,97,57,43]).isSome = true ↔ 4 ≤ [48,65,97,57,43].length ∧
      ([48,65,97,57,43].take 4).all (fun c => decide ((48 ≤ c ∧ c ≤ 57) ∨ (65 ≤ c ∧ c ≤ 70) ∨ (97 ≤ c ∧ c ≤ 102))) = true :=
  hex4_exact [48,65,97,57,43]

/-- The Rust engine checks the incremented message count before parsing. -/
def rustRecord (answer : Content) (s : Reader) : Reader :=
  let line := s.bytes.reverse
  match decode line.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if blank line then { s with bytes := [], number := s.number + 1 }
    else if 200000 - s.messages + 1 ≤ 200000 then printReply answer s chars
    else stop s "input exceeds the 200000 message limit"

/-- The Rust checked count rejects exactly the first excess message. -/
theorem rust_record (answer : Content) (s : Reader) :
    rustRecord answer s = dispatch (send answer) s := by
  unfold rustRecord dispatch
  dsimp only
  rw [show (⟨s.bytes.reverse.toArray⟩ : ByteArray) = s.bytes.reverse.toByteArray by apply ByteArray.ext; simp]
  cases decoded : decode s.bytes.reverse.toByteArray with
  | none => rfl
  | some chars =>
    dsimp only
    split
    · rfl
    simp only [show 200000 - s.messages + 1 ≤ 200000 ↔ ¬ s.messages = 0 by omega, ite_not]
    split
    · rfl
    unfold printReply send
    cases answer s.number chars <;> rfl

/-- A message beyond the quota. -/
private theorem rust_record_witness :
    rustRecord (fun _ _ => .inr "{}") ⟨3, 0, 2, [123], [[10]], none⟩ =
      dispatch (send (fun _ _ => .inr "{}")) ⟨3, 0, 2, [123], [[10]], none⟩ :=
  rust_record (fun _ _ => .inr "{}") ⟨3, 0, 2, [123], [[10]], none⟩

/-- Run the Rust vector reader and checked message increment. -/
def rustMessages (answer : Content) (chunks : List (List UInt8)) : Transcript :=
  deliverParts (rustRecord answer) ⟨268435456,200000,1,[],[],none⟩ (.vector []) (chunks.flatMap recordParts)

/-- The Rust vector loop and message count agree with the stream definition. -/
theorem rust_messages (answer : Content) (chunks : List (List UInt8)) :
    rustMessages answer chunks = readStream (send answer) chunks := by
  unfold rustMessages
  rw [records_delivered _ (send answer) (fun r _ => rust_record answer r) _ _ _
    (by decide) (break_chunks chunks).2]
  exact rust_records (send answer) chunks

/-- A split after the opening brace and a malformed last record. -/
private theorem rust_messages_witness :
    rustMessages (fun _ _ => .inr "{}") [[32],[10,123],[125,10,255]] =
      readStream (send (fun _ _ => .inr "{}")) [[32],[10,123],[125,10,255]] :=
  rust_messages (fun _ _ => .inr "{}") [[32],[10,123],[125,10,255]]

/-- Pairwise equality at the boundary where a nonblank request reaches the protocol handler. -/
theorem delivery_pairs (answer : Content) (r h o k : List (List UInt8))
    (hs : r.flatten = h.flatten) (ml : r.flatten = o.flatten) (rk : r.flatten = k.flatten) :
    rustMessages answer r = haskellMessages answer h ∧
    rustMessages answer r = ocamlMessages answer o ∧
    rustMessages answer r = racketMessages answer k ∧
    haskellMessages answer h = ocamlMessages answer o ∧
    haskellMessages answer h = racketMessages answer k ∧
    ocamlMessages answer o = racketMessages answer k := by
  rw [rust_messages, haskell_messages, ocaml_messages, racket_messages,
    ← stream_partition (send answer) r h hs, ← stream_partition (send answer) r o ml,
    ← stream_partition (send answer) r k rk]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The four executables receive independent reads of the same two records and final invalid byte. -/
private theorem delivery_pairs_witness :
    rustMessages (fun _ _ => .inr "{}") [[32],[10,123,125,10],[255]] = haskellMessages (fun _ _ => .inr "{}") [[32,10,123],[125],[10,255]] ∧
    rustMessages (fun _ _ => .inr "{}") [[32],[10,123,125,10],[255]] = ocamlMessages (fun _ _ => .inr "{}") [[32,10],[123,125,10],[255]] ∧
    rustMessages (fun _ _ => .inr "{}") [[32],[10,123,125,10],[255]] = racketMessages (fun _ _ => .inr "{}") [[32,10,123,125,10,255]] ∧
    haskellMessages (fun _ _ => .inr "{}") [[32,10,123],[125],[10,255]] = ocamlMessages (fun _ _ => .inr "{}") [[32,10],[123,125,10],[255]] ∧
    haskellMessages (fun _ _ => .inr "{}") [[32,10,123],[125],[10,255]] = racketMessages (fun _ _ => .inr "{}") [[32,10,123,125,10,255]] ∧
    ocamlMessages (fun _ _ => .inr "{}") [[32,10],[123,125,10],[255]] = racketMessages (fun _ _ => .inr "{}") [[32,10,123,125,10,255]] :=
  delivery_pairs (fun _ _ => .inr "{}") [[32],[10,123,125,10],[255]] [[32,10,123],[125],[10,255]]
    [[32,10],[123,125,10],[255]] [[32,10,123,125,10,255]] rfl rfl rfl

/-- Only ordinary paragraphs supply cluster starts for endnotes. -/
def markBlock (entry : (String × Bool × List (Nat × Nat)) × Option (String × Nat)) :
    List (String × Nat) :=
  if entry.2.isSome then [] else bodyMarks [entry.1]

/-- Inspect the endnote anchor before adding any marks from later blocks. -/
def endnoteTargets (seen : List (String × Nat)) :
    List ((String × Bool × List (Nat × Nat)) × Option (String × Nat)) → Bool
  | [] => true
  | item :: tail =>
    (item.2.all fun hit => decide (hit ∈ seen)) && endnoteTargets (seen ++ markBlock item) tail

/-- Each accepted endnote selects a cluster start supplied strictly before the note. -/
theorem earlier_endnotes (seen : List (String × Nat))
    (blocks : List ((String × Bool × List (Nat × Nat)) × Option (String × Nat))) :
    endnoteTargets seen blocks = true ↔
      ¬ ∃ front item back hit, blocks = front ++ item :: back ∧
        item.2 = some hit ∧ hit ∉ seen ++ front.flatMap markBlock := by
  simp only [not_exists, not_and, Decidable.not_not]
  induction blocks generalizing seen with
  | nil =>
    constructor
    · intro _ front item back _ h
      cases front <;> cases h
    · intro _
      rfl
  | cons first rest ih =>
    rw [endnoteTargets, Bool.and_eq_true, ih]
    constructor
    · rintro ⟨ok, next⟩ front item back hit split target
      cases front with
      | nil =>
        simp at split
        obtain ⟨rfl,rfl⟩ := split
        simpa [target] using ok
      | cons head tail =>
        simp at split
        obtain ⟨rfl,eq⟩ := split
        simpa [List.append_assoc] using next tail item back hit eq target
    · intro all
      constructor
      · cases target : first.2 with
        | none => rfl
        | some hit => simpa using all [] first rest hit rfl target
      · intro front item back hit eq target
        simpa [List.append_assoc] using
          all (first :: front) item back hit (by simp [eq]) target

/-- A note follows the paragraph that contains the reference. -/
private theorem earlier_endnotes_witness :
    endnoteTargets [] [(("p",false,[(0,3)]),none),(("n",false,[(0,3)]),some ("p",0))] = true ↔
      ¬ ∃ front item back hit,
        [(("p",false,[(0,3)]),none),(("n",false,[(0,3)]),some ("p",0))] = front ++ item :: back ∧
        item.2 = some hit ∧ hit ∉ ([] : List (String × Nat)) ++ front.flatMap markBlock :=
  earlier_endnotes [] [(("p",false,[(0,3)]),none),(("n",false,[(0,3)]),some ("p",0))]

/-- An endnote never contributes an anchor even when it follows a marked body. -/
theorem endnote_source (key : String) (heading : Bool) (spans : List (Nat × Nat))
    (mark : Option (String × Nat)) (offset : Nat) :
    (key,offset) ∈ markBlock ((key,heading,spans),mark) ↔
      mark = none ∧ heading = false ∧ ∃ stop, (offset,stop) ∈ spans := by
  cases mark <;> cases heading <;> simp [markBlock,body_targets]

/-- A three-byte cluster in a note cannot become a body reference. -/
private theorem endnote_source_witness :
    ("n",0) ∈ markBlock (("n",false,[(0,3)]),some ("p",0)) ↔
      some ("p",0) = none ∧ false = false ∧ ∃ stop, (0,stop) ∈ [(0,3)] :=
  endnote_source "n" false [(0,3)] (some ("p",0)) 0

/-- A parsed endnote needs an offset and excludes all fields specific to other roles. -/
def savedEndnote (conflict : Bool) (offset : Option Nat)
    (first : Option Int) (indent : Option Nat) (gap : Option Int) :
    Option (Nat × Option Int × Nat × Option Int) :=
  if conflict then none else
  match offset with
  | none => none
  | some atByte =>
    if 0 < first.getD 1 ∧ first.getD 1 < 2147483648 ∧
        (indent.getD 2 = 1 ∨ indent.getD 2 = 2) ∧
        0 ≤ gap.getD 0 ∧ gap.getD 0 < 2147483648 then
      some (atByte,first,indent.getD 2,gap)
    else none

/-- Reading the role preserves every chosen distance and defaults the hanging indent to two. -/
theorem saved_endnote (conflict : Bool) (offset : Option Nat) (first : Option Int)
    (indent : Option Nat) (gap : Option Int) (atByte : Nat) :
    savedEndnote conflict offset first indent gap = some (atByte,first,indent.getD 2,gap) ↔
      conflict = false ∧ offset = some atByte ∧
        0 < first.getD 1 ∧ first.getD 1 < 2147483648 ∧
        1 ≤ indent.getD 2 ∧ indent.getD 2 ≤ 2 ∧
        0 ≤ gap.getD 0 ∧ gap.getD 0 < 2147483648 := by
  cases conflict <;> cases offset <;> simp [savedEndnote]
  omega

/-- The shorter 52-cell line has a one-cell continuation and a three-point gap. -/
private theorem saved_endnote_witness :
    savedEndnote false (some 0) (some 52) (some 1) (some 192) = some (0,some 52,1,some 192) ↔
      false = false ∧ some 0 = some 0 ∧
        0 < (some (52 : Int)).getD 1 ∧ (some (52 : Int)).getD 1 < 2147483648 ∧
        1 ≤ (some 1).getD 2 ∧ (some 1).getD 2 ≤ 2 ∧
        0 ≤ (some (192 : Int)).getD 0 ∧ (some (192 : Int)).getD 0 < 2147483648 :=
  saved_endnote false (some 0) (some 52) (some 1) (some 192) 0

/-- Margin note kinds on the document wire. -/
def noteLabel (side : Bool) : String := if side then "sidenote" else "footnote"

/-- Match the requested margin note to a page before checking any other note fields. -/
def noteKind (page : Option Bool) (kind : String) : String ⊕ Bool :=
  let side := kind == "sidenote"
  if page != some side then
    .inl (if side then "a sidenote requires a vertical page" else "a footnote requires a horizontal page")
  else if side || kind == "footnote" then .inr side else .inl "invalid footnote"

/-- A margin note needs a page and the matching direction. -/
theorem sidenote_page (page : Option Bool) (kind : String) (side : Bool) :
    noteKind page kind = .inr side ↔
      page = some side ∧ kind = noteLabel side := by
  by_cases h : kind = "sidenote"
  · subst kind
    by_cases present : page = some true <;> cases side <;> simp [noteKind, noteLabel, present]
  · have b : (kind == "sidenote") = false := by simp [h]
    by_cases present : page = some false <;> by_cases foot : kind = "footnote" <;>
      cases side <;> simp [noteKind, noteLabel, b, h, foot, present]

/-- A vertical page takes a sidenote. -/
private theorem sidenote_page_witness :
    noteKind (some true) "sidenote" = .inr true ↔
      some true = some true ∧ "sidenote" = noteLabel true :=
  sidenote_page (some true) "sidenote" true

/-- Compare the right edge of the placed line to the thin vertical separator. -/
def sideSeparator (limit left depth rule width : Nat) : Bool :=
  if limit < left + depth then false
  else decide (left + depth ≤ rule ∧ rule + width ≤ limit)

/-- Neither the rule nor the note can overrun the coordinate type on a valid side. -/
theorem sidenote_clearance (limit left depth rule width : Nat) :
    sideSeparator limit left depth rule width = true ↔
      left + depth ≤ rule ∧ rule + width ≤ limit := by
  unfold sideSeparator
  split <;> simp <;> omega

/-- A rule of width one ends exactly at the right limit. -/
private theorem sidenote_clearance_witness :
    sideSeparator 8 1 3 7 1 = true ↔ 1 + 3 ≤ 7 ∧ 7 + 1 ≤ 8 :=
  sidenote_clearance 8 1 3 7 1

/-- Recover the kind and body reference of a saved margin note after reading heading fields. -/
def savedMargin (endFields : Bool) (block : Option Nat) (title : Option Bool)
    (foot side : Option String) (offset : Option Nat) : Option (Bool × String × Nat) :=
  if endFields then none else
  match block, title, foot, side, offset with
  | none, none, none, some target, some atByte => some (true,target,atByte)
  | none, none, some target, none, some atByte => some (false,target,atByte)
  | _, _, _, _, _ => none

/-- The two targets exclude each other and require the original byte, including zero. -/
theorem saved_sidenote (endFields : Bool) (block : Option Nat) (title : Option Bool)
    (foot side : Option String) (offset : Option Nat) (vertical : Bool) (key : String) (byte : Nat) :
    savedMargin endFields block title foot side offset = some (vertical,key,byte) ↔
      endFields = false ∧ block = none ∧ title = none ∧
      foot = (if vertical then none else some key) ∧
      side = (if vertical then some key else none) ∧ offset = some byte := by
  cases endFields
  · cases block <;> cases title <;> cases foot <;> cases side <;> cases offset <;>
      cases vertical <;> simp [savedMargin]
  · simp [savedMargin]

/-- The first cluster can carry the vertical note. -/
private theorem saved_sidenote_witness :
    savedMargin false none none none (some "p") (some 0) = some (true,"p",0) ↔
      false = false ∧ (none : Option Nat) = none ∧ (none : Option Bool) = none ∧
      none = (if true then none else some "p") ∧
      some "p" = (if true then some "p" else none) ∧ some 0 = some 0 :=
  saved_sidenote false none none none (some "p") (some 0) true "p" 0

/-- Facts about one decoded text, including checks delayed until the whole text parses. -/
structure JsonFacts where
  /-- Syntax and end-of-input success for the given reader. -/
  complete : Bool
  /-- Maximum number of simultaneously open objects and arrays. -/
  depth : Nat
  /-- The decoded member names in each object. -/
  keys : List (List (List Char))
  /-- At least one number fails the protocol integer check. -/
  outside : Bool

/-- The two checks a complete JSON value must pass. -/
inductive JsonTest where
  /-- Decoded keys must be distinct within each object. -/
  | keys
  /-- Numbers must be signed 64-bit integers in decimal notation. -/
  | integers
  deriving DecidableEq

/-- Operands recovered from a reader, in execution order. -/
structure JsonOrder where
  /-- Maximum number of open containers. -/
  limit : Nat
  /-- Check run after syntax validation. -/
  first : JsonTest
  /-- Check run before inspecting the envelope. -/
  second : JsonTest

/-- Select the diagnostic belonging to one failing guard. -/
def jsonTest (seen : JsonFacts) : JsonTest → Option String
  | .keys => if seen.keys.any repeated then some "object key appears more than once" else none
  | .integers => if seen.outside then some "expected a protocol integer" else none

/-- Run the two resolved checks only if a single parse consumes the entire input. -/
def jsonChecks (code : JsonOrder) (seen : JsonFacts) (line : Nat)
    (next : String ⊕ String) : String ⊕ String :=
  let fail := fun s => Sum.inl ("line " ++ toString line ++ ": " ++ s)
  if seen.complete && decide (seen.depth ≤ code.limit) then
    match jsonTest seen code.first with
    | some message => fail message
    | none =>
      match jsonTest seen code.second with
      | some message => fail message
      | none => next
  else fail "invalid JSON"

/-- Apply the diagnostic table to the specified syntax, key and integer priorities. -/
def jsonLine (seen : JsonFacts) (line : Nat) (next : String ⊕ String) : String ⊕ String :=
  let status := numberStatus (seen.complete && decide (seen.depth ≤ 127)) seen.keys seen.outside
  let lead := "line " ++ toString line ++ ": "
  match status with
  | none => next
  | some 0 => .inl (lead ++ "invalid JSON")
  | some 1 => .inl (lead ++ "object key appears more than once")
  | some _ => .inl (lead ++ "expected a protocol integer")

/-- Both guards run in the specified order after checking the depth and syntax. -/
private theorem ordered_json (code : JsonOrder) (seen : JsonFacts) (line : Nat) (next : String ⊕ String)
    (depth : code.limit = 127) (first : code.first = .keys) (second : code.second = .integers) :
    jsonChecks code seen line next = jsonLine seen line next := by
  simp only [jsonChecks, jsonLine, numberStatus, jsonFault, depth, first, second, jsonTest]
  cases seen.complete && decide (seen.depth ≤ 127) <;> cases seen.keys.any repeated <;>
    cases seen.outside <;> rfl

/-- The parse limit and the two guards extracted from the Haskell reader. -/
def haskellJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

/-- The Haskell reader selects the specified error or passes the envelope result through. -/
theorem haskell_json (seen : JsonFacts) (line : Nat) (next : String ⊕ String) :
    jsonChecks haskellJson seen line next = jsonLine seen line next := by
  exact ordered_json haskellJson seen line next (by decide) (by decide) (by decide)

/-- A repeated name has priority over an exponent at the allowed depth. -/
private theorem haskell_json_witness :
    jsonChecks haskellJson ⟨true,127,[[[],[]]],true⟩ 3 (.inr "{}") =
      jsonLine ⟨true,127,[[[],[]]],true⟩ 3 (.inr "{}") :=
  haskell_json ⟨true,127,[[[],[]]],true⟩ 3 (.inr "{}")

/-- The parse limit and the two guards extracted from the OCaml reader. -/
def ocamlJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

/-- The OCaml reader selects the specified error or passes the envelope result through. -/
theorem ocaml_json (seen : JsonFacts) (line : Nat) (next : String ⊕ String) :
    jsonChecks ocamlJson seen line next = jsonLine seen line next := by
  exact ordered_json ocamlJson seen line next (by decide) (by decide) (by decide)

/-- A syntax error hides both flags from a partial parse. -/
private theorem ocaml_json_witness :
    jsonChecks ocamlJson ⟨false,1,[[[],[]]],true⟩ 2 (.inr "{}") =
      jsonLine ⟨false,1,[[[],[]]],true⟩ 2 (.inr "{}") :=
  ocaml_json ⟨false,1,[[[],[]]],true⟩ 2 (.inr "{}")

/-- The parse limit and the two guards extracted from the Racket reader. -/
def racketJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

/-- The Racket reader selects the specified error or passes the envelope result through. -/
theorem racket_json (seen : JsonFacts) (line : Nat) (next : String ⊕ String) :
    jsonChecks racketJson seen line next = jsonLine seen line next := by
  exact ordered_json racketJson seen line next (by decide) (by decide) (by decide)

/-- An exponent on its own is outside the integer domain. -/
private theorem racket_json_witness :
    jsonChecks racketJson ⟨true,0,[],true⟩ 1 (.inr "{}") =
      jsonLine ⟨true,0,[],true⟩ 1 (.inr "{}") :=
  racket_json ⟨true,0,[],true⟩ 1 (.inr "{}")

/-- The parse limit and the two guards extracted from the Rust reader. -/
def rustJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

/-- The Rust reader selects the specified error or passes the envelope result through. -/
theorem rust_json (seen : JsonFacts) (line : Nat) (next : String ⊕ String) :
    jsonChecks rustJson seen line next = jsonLine seen line next := by
  exact ordered_json rustJson seen line next (by decide) (by decide) (by decide)

/-- A repeated key takes priority over an out-of-range value. -/
private theorem rust_json_witness :
    jsonChecks rustJson ⟨true,1,[[['a'],['a']]],true⟩ 3 (.inr "{}") =
      jsonLine ⟨true,1,[[['a'],['a']]],true⟩ 3 (.inr "{}") :=
  rust_json ⟨true,1,[[['a'],['a']]],true⟩ 3 (.inr "{}")

/-- JSON values in source order before envelope validation. -/
inductive JsonDatum where
  /-- The null literal. -/
  | null
  /-- A Boolean literal. -/
  | truth (value : Bool)
  /-- A decoded string. -/
  | text (value : List Char)
  /-- A signed protocol integer. -/
  | number (value : Int)
  /-- A numeric token outside the permitted domain. -/
  | otherNumber
  /-- Elements in encounter order. -/
  | array (items : List JsonDatum)
  /-- Member names and values before lookup or sorting. -/
  | object (fields : List (List Char × JsonDatum))

/-- A value and the observations retained while its enclosing text is read. -/
structure JsonItem where
  /-- Only a fully checked text may pass a value to the envelope handler. -/
  value : JsonDatum
  /-- Number of open containers at the deepest descendant, including the root. -/
  depth : Nat
  /-- Decoded names in separate object scopes. -/
  scopes : List (List (List Char))
  /-- Whether any number fails the protocol range or spelling check. -/
  outside : Bool

/-- The remaining input shrinks on every successful token or value read. -/
structure Consumed (α : Type) (input : List Char) where
  /-- Result of the read. -/
  value : α
  /-- Unused characters in the current record. -/
  rest : List Char
  /-- Proof that a loop can continue on the remaining text. -/
  private shorter : rest.length < input.length

/-- Failure to read a token or a value rejects the containing text. -/
abbrev JsonScan (α : Type) := (input : List Char) → Option (Consumed α input)

/-- Skip the four characters in the JSON whitespace production. -/
def jsonSpace (input : List Char) : List Char :=
  input.dropWhile fun c => [32,9,10,13].contains c.toNat

/-- Dropping a prefix never increases the number of remaining characters. -/
private theorem dropped_length (input : List Char) (p : Char → Bool) :
    (input.dropWhile p).length ≤ input.length := by
  have h := congrArg List.length (List.takeWhile_append_dropWhile (l := input) (p := p))
  rw [List.length_append] at h
  omega

/-- Skipping whitespace leaves at most the original number of characters. -/
private theorem json_space_length (input : List Char) :
    (jsonSpace input).length ≤ input.length :=
  dropped_length input (fun c => [32,9,10,13].contains c.toNat)

/-- Ignore leading whitespace before applying a token reader. -/
def skipJsonSpace {α : Type} (scan : JsonScan α) : JsonScan α := fun input => do
  let token ← scan (jsonSpace input)
  return ⟨token.value, token.rest, Nat.lt_of_lt_of_le token.shorter (json_space_length input)⟩

/-- Require and consume one exact delimiter. -/
def jsonMark (mark : Char) : JsonScan Unit
  | [] => none
  | c :: tail => if c = mark then some ⟨(), tail, by simp⟩ else none

/-- Read four ASCII hex digits and keep the next character for the caller. -/
def jsonUnit : JsonScan Nat
  | a :: b :: c :: d :: rest => do
    let n ← readHex4 [a.toNat,b.toNat,c.toNat,d.toNat]
    return ⟨n,rest,by simp only [List.length_cons]; omega⟩
  | _ => none

/-- A leading surrogate must be followed by the escape for a trailing surrogate. -/
def jsonUnicode : JsonScan Char := fun input => do
  let first ← jsonUnit input
  let hi := first.value
  if 55296 ≤ hi ∧ hi ≤ 56319 then
    let slash ← jsonMark (Char.ofNat 92) first.rest
    let u ← jsonMark 'u' slash.rest
    let second ← jsonUnit u.rest
    let lo := second.value
    if 56320 ≤ lo ∧ lo ≤ 57343 then
      let c := Char.ofNat (65536 + (hi - 55296) * 1024 + (lo - 56320))
      return ⟨c, second.rest, Nat.lt_trans second.shorter
        (Nat.lt_trans u.shorter (Nat.lt_trans slash.shorter first.shorter))⟩
    else none
  else if 56320 ≤ hi ∧ hi ≤ 57343 then none
  else return ⟨Char.ofNat hi, first.rest, first.shorter⟩

/-- Translate one escape after the initial backslash. -/
def jsonEscape : JsonScan Char
  | [] => none
  | c :: tail => do
    if c = 'u' then
      let scalar ← jsonUnicode tail
      return ⟨scalar.value, scalar.rest, Nat.lt_succ_of_lt scalar.shorter⟩
    else
      let pairs : List (Nat × Nat) :=
        [(34,34),(47,47),(92,92),(98,8),(102,12),(110,10),(114,13),(116,9)]
      let n ← pairs.lookup c.toNat
      return ⟨Char.ofNat n,tail,by simp⟩

/-- Consume the closing quote or read one scalar and continue on a strictly shorter suffix. -/
def jsonStringBody : JsonScan (List Char)
  | [] => none
  | c :: tail => do
    if c.toNat = 34 then return ⟨[],tail,by simp⟩
    else if c.toNat < 32 then none
    else if c.toNat = 92 then
      let scalar ← jsonEscape tail
      let body ← jsonStringBody scalar.rest
      return ⟨scalar.value :: body.value,body.rest,
        Nat.lt_succ_of_lt (Nat.lt_trans body.shorter scalar.shorter)⟩
    else
      let body ← jsonStringBody tail
      return ⟨c :: body.value,body.rest,Nat.lt_succ_of_lt body.shorter⟩
termination_by input => input.length
decreasing_by
  all_goals simp
  exact Nat.lt_succ_of_lt scalar.shorter

/-- Require a quote before accepting a key or a string value. -/
def jsonString : JsonScan (List Char) := fun input => do
  let start ← jsonMark (Char.ofNat 34) input
  let token ← jsonStringBody start.rest
  return ⟨token.value, token.rest, Nat.lt_trans token.shorter start.shorter⟩

/-- A single JSON literal has no child objects or containers. -/
def jsonLeaf (value : JsonDatum) : JsonItem :=
  ⟨value,0,[],false⟩

/-- Include exponent and fraction punctuation in the token before checking the grammar. -/
def numberChar (c : Char) : Bool :=
  c.isDigit || ['-', '+', '.', 'e', 'E'].contains c

/-- A decimal point and an exponent each require at least one digit. -/
def afterDigits : List Char → Option (List Char)
  | [] => none
  | c :: rest => if c.isDigit then some (rest.dropWhile Char.isDigit) else none

/-- A single leading zero consumes the entire integer part. -/
def integerPart (input : List Char) : Option (List Char × List Char) :=
  match input with
  | '0' :: rest => some (['0'],rest)
  | _ => do
    let rest ← afterDigits input
    return (input.takeWhile Char.isDigit,rest)

/-- Parse the optional fractional part before any power of ten. -/
def fractionalPart : List Char → Option (Bool × List Char)
  | '.' :: rest => do
    let tail ← afterDigits rest
    return (true,tail)
  | rest => some (false,rest)

/-- A power of ten consumes the rest of a number token. -/
def exponentPart : List Char → Option Bool
  | [] => some false
  | 'e' :: rest | 'E' :: rest => do
    let unsigned := match rest with
      | '+' :: tail | '-' :: tail => tail
      | other => other
    let tail ← afterDigits unsigned
    if tail.isEmpty then some true else none
  | _ => none

/-- Separate a syntax error from a valid number outside the protocol domain. -/
def decimalToken (token : List Char) : Option JsonItem := do
  let (negative,digits) := match token with
    | '-' :: rest => (true,rest)
    | _ => (false,token)
  let (whole,rest) ← integerPart digits
  let (fraction,tail) ← fractionalPart rest
  let power ← exponentPart tail
  let magnitude := whole.foldl (fun n c => 10 * n + (c.toNat - 48)) 0
  match integerToken negative magnitude fraction power with
  | some n => return jsonLeaf (.number n)
  | none => return ⟨.otherNumber,0,[],true⟩

/-- A magnitude accumulates decimal digits from left to right. -/
def decimalMagnitude (digits : List Char) : Nat :=
  digits.foldl (fun n c => 10 * n + (c.toNat - 48)) 0

/-- Reading more digits multiplies a nonnegative prefix by at least the corresponding power of ten. -/
private theorem lower_digits (digits : List Char) (n : Nat) :
    10 ^ digits.length * n ≤ digits.foldl (fun a c => 10 * a + (c.toNat - 48)) n := by
  induction digits generalizing n with
  | nil => simp
  | cons c tail ih =>
    rw [List.length_cons, Nat.pow_succ, Nat.mul_assoc, List.foldl_cons]
    exact Nat.le_trans (Nat.mul_le_mul_left _ (Nat.le_add_right _ _)) (ih _)

/-- A decimal digit other than zero contributes at least one. -/
private theorem positive_head {c : Char} (digit : c.isDigit) (nz : c ≠ '0') :
    1 ≤ c.toNat - 48 := by
  have lo : '0'.toNat = 48 := by decide
  simp only [Char.isDigit,Bool.and_eq_true,decide_eq_true_eq] at digit
  have ge : '0'.toNat ≤ c.toNat := digit.1
  have eq : c.toNat ≠ '0'.toNat := by
    intro h
    exact nz (Char.toNat_inj.mp h)
  omega

/-- A nonzero leading digit grows past both signed endpoints after nineteen further digits. -/
private theorem long_magnitude (c : Char) (tail : List Char) (pos : 1 ≤ c.toNat - 48)
    (long : 19 ≤ tail.length) :
    9223372036854775808 < decimalMagnitude (c :: tail) := by
  simp only [decimalMagnitude,List.foldl_cons,Nat.mul_zero,Nat.zero_add]
  have power : 10 ^ 19 ≤ 10 ^ tail.length := Nat.pow_le_pow_right (by decide) long
  have bound := Nat.mul_le_mul power pos
  rw [Nat.mul_one] at bound
  exact Nat.lt_of_lt_of_le (by decide : 9223372036854775808 < 10 ^ 19)
    (Nat.le_trans bound (lower_digits _ _))

/-- A syntactically valid integer part that fits either signed endpoint has at most 19 digits. -/
private theorem digit_limit (input whole rest : List Char) (ok : integerPart input = some (whole,rest))
    (fit : decimalMagnitude whole ≤ 9223372036854775808) : whole.length ≤ 19 := by
  cases input with
  | nil => contradiction
  | cons c tail =>
    by_cases zero : c = '0'
    · subst c
      simp [integerPart] at ok
      obtain ⟨rfl,rfl⟩ := ok
      decide
    · have parts : integerPart (c :: tail) = (do
          let suffix ← afterDigits (c :: tail)
          return ((c :: tail).takeWhile Char.isDigit, suffix)) := by
        unfold integerPart
        split
        · rename_i eq
          exact (zero (List.cons.inj eq).1).elim
        · rfl
      rw [parts] at ok
      by_cases digit : c.isDigit = true
      · simp [afterDigits,digit] at ok
        obtain ⟨rfl,rfl⟩ := ok
        apply Nat.le_of_not_gt
        intro beyond
        rw [List.length_cons] at beyond
        exact (Nat.not_lt_of_ge fit) (long_magnitude c _ (positive_head digit zero) (by omega))
      · simp [afterDigits,digit] at ok

/-- A native scanner may restrict the number of characters passed to integer conversion. -/
def boundedInteger (limit : Nat) (countSign negative : Bool) (whole : List Char)
    (fraction power : Bool) : Option Int :=
  if fraction || power then none
  else if whole.length + (if countSign && negative then 1 else 0) ≤ limit then
    let n := decimalMagnitude whole
    let z := if negative then -(n : Int) else (n : Int)
    if -9223372036854775808 ≤ z ∧ z ≤ 9223372036854775807 then some z else none
  else none

/-- Valid signed integers survive either of the two length tests. -/
private theorem cap_exact (limit : Nat) (countSign negative : Bool) (source whole rest : List Char)
    (fraction power : Bool) (ok : integerPart source = some (whole,rest))
    (enough : (if countSign then 20 else 19) ≤ limit) :
    boundedInteger limit countSign negative whole fraction power =
      integerToken negative (decimalMagnitude whole) fraction power := by
  let n := decimalMagnitude whole
  let z := if negative then -(n : Int) else (n : Int)
  have exactRange : (-9223372036854775808 ≤ z ∧ z ≤ 9223372036854775807) ↔
      n < 9223372036854775808 ∨ (negative ∧ n = 9223372036854775808) := by
    cases negative <;> simp [z] <;> omega
  dsimp only [z,n] at exactRange
  unfold boundedInteger integerToken
  split
  · rfl
  · simp only [exactRange]
    by_cases fit : decimalMagnitude whole < 9223372036854775808 ∨ (negative ∧ decimalMagnitude whole = 9223372036854775808)
    · have short := digit_limit source whole rest ok (by omega)
      have size : whole.length + (if countSign && negative then 1 else 0) ≤ limit := by
        cases countSign <;> cases negative <;> simp at * <;> omega
      rw [ite_eq_left size]
    · simp only [fit, ite_false, ite_self]

/-- Classify a complete decimal candidate using a reader's own conversion bound. -/
def nativeDecimal (limit : Nat) (signed : Bool) (token : List Char) : Option JsonItem := do
  let (minus,digits) := match token with
    | '-' :: rest => (true,rest)
    | _ => (false,token)
  let (whole,rest) ← integerPart digits
  let (hasPoint,rest) ← fractionalPart rest
  let hasPower ← exponentPart rest
  match boundedInteger limit signed minus whole hasPoint hasPower with
  | some n => return jsonLeaf (.number n)
  | none => return ⟨.otherNumber, 0, [], true⟩

/-- A length check cannot change syntax, the decoded number, or a delayed range failure. -/
private theorem native_decimal (limit : Nat) (signed : Bool) (enough : (if signed then 20 else 19) ≤ limit) :
    nativeDecimal limit signed = decimalToken := by
  funext token
  unfold nativeDecimal decimalToken
  generalize (match token with | '-' :: rest => (true,rest) | _ => (false,token)) = parts
  obtain ⟨minus,digits⟩ := parts
  dsimp only [bind]
  cases first : integerPart digits with
  | none => rfl
  | some pair =>
    obtain ⟨whole,rest⟩ := pair
    have equivalent := fun point power => cap_exact limit signed minus digits whole rest point power first enough
    simp only [Option.bind,equivalent,decimalMagnitude]

/-- The maximum token width passed to decimal conversion in the expanded Racket expression. -/
def racketWidth : Nat :=
  20

/-- Counting the minus sign still admits both 64-bit endpoints and rejects non-integer forms. -/
theorem racket_decimal (token : List Char) :
    nativeDecimal racketWidth true token = decimalToken token := by
  exact congrFun (native_decimal racketWidth true (by decide)) token

/-- The twenty characters of the minimum signed value exercise the complete width. -/
private theorem racket_decimal_witness :
    nativeDecimal racketWidth true "-9223372036854775808".toList = decimalToken "-9223372036854775808".toList :=
  racket_decimal "-9223372036854775808".toList

/-- The GHC expression measures the integer part without its optional minus sign. -/
def haskellWidth : Nat :=
  19

/-- Counting digits alone accepts exactly the protocol integers among decimal tokens. -/
theorem haskell_decimal (token : List Char) :
    nativeDecimal haskellWidth false token = decimalToken token := by
  exact congrFun (native_decimal haskellWidth false (by decide)) token

/-- A negative value may use nineteen digits in addition to the sign. -/
private theorem haskell_decimal_witness :
    nativeDecimal haskellWidth false "-9223372036854775808".toList = decimalToken "-9223372036854775808".toList :=
  haskell_decimal "-9223372036854775808".toList

/-- The byte cursor counts the optional sign in the substring passed to Int64. -/
def ocamlWidth : Nat :=
  20

/-- Counting ASCII bytes of the signed token preserves the exact integer and range status. -/
theorem ocaml_decimal (token : List Char) :
    nativeDecimal ocamlWidth true token = decimalToken token := by
  exact congrFun (native_decimal ocamlWidth true (by decide)) token

/-- The signed minimum spans the entire conversion window. -/
private theorem ocaml_decimal_witness :
    nativeDecimal ocamlWidth true "-9223372036854775808".toList = decimalToken "-9223372036854775808".toList :=
  ocaml_decimal "-9223372036854775808".toList

/-- The left-biased alternative in ReadP restarts a failed optional part at its original input. -/
def optionalDigits (retry : Bool) (input : List Char) (attempt : Option (Bool × List Char)) :
    Option (Bool × List Char) :=
  match attempt with
  | some value => some value
  | none => if retry then some (false,input) else none

/-- The dot commits both indexed cursors to reading at least one digit. -/
def pointPrefix (retry : Bool) (input : List Char) : Option (Bool × List Char) :=
  optionalDigits retry input (fractionalPart input)

/-- Skip at most one sign after an exponent marker. -/
def powerDigits : List Char → List Char
  | '+' :: rest | '-' :: rest => rest
  | other => other

/-- Consume a complete exponent without inspecting the following delimiter. -/
def powerBody : List Char → Option (Bool × List Char)
  | 'e' :: rest | 'E' :: rest => do
    let tail ← afterDigits (powerDigits rest)
    return (true,tail)
  | input => some (false,input)

/-- A failed exponent can leave its marker for the surrounding ReadP parser. -/
def powerPrefix (retry : Bool) (input : List Char) : Option (Bool × List Char) :=
  optionalDigits retry input (powerBody input)

/-- Read the numeric prefix and leave all remaining characters in order. -/
def numberPrefix (retry : Bool) (limit : Nat) (signed : Bool) (input : List Char) :
    Option (JsonItem × List Char) := do
  let (minus,body) := match input with
    | '-' :: rest => (true,rest)
    | _ => (false,input)
  let (whole,rest) ← integerPart body
  let (point,tail) ← pointPrefix retry rest
  let (power,suffix) ← powerPrefix retry tail
  let value := match boundedInteger limit signed minus whole point power with
    | some n => jsonLeaf (.number n)
    | none => ⟨.otherNumber,0,[],true⟩
  return (value,suffix)

/-- A candidate supplied by the whole-token reader has to be consumed completely. -/
def cursorToken (retry : Bool) (limit : Nat) (signed : Bool) (token : List Char) :
    Option JsonItem := do
  let (item,rest) ← numberPrefix retry limit signed token
  if rest.isEmpty then some item else none

/-- A leftover number character cannot be a comma, closing delimiter, whitespace or end of text. -/
def boundedPrefix (retry : Bool) (limit : Nat) (signed : Bool) (input : List Char) :
    Option (JsonItem × List Char) := do
  let (item,rest) ← numberPrefix retry limit signed input
  if (rest.takeWhile numberChar).isEmpty then some (item,rest) else none

/-- An optional exponent can backtrack only to an unconsumed marker. -/
private theorem whole_power (retry : Bool) (input : List Char) :
    ((powerPrefix retry input).bind fun q => if q.2.isEmpty then some q.1 else none) =
      exponentPart input := by
  cases input with
  | nil => rfl
  | cons c rest =>
    by_cases marked : c = 'e' ∨ c = 'E'
    · rcases marked with rfl | rfl <;>
        cases read : afterDigits (powerDigits rest) <;> cases retry <;>
        unfold powerDigits at read <;>
        simp [powerPrefix,optionalDigits,powerBody,exponentPart,powerDigits,read]
    have small : c ≠ 'e' := fun h => marked (.inl h)
    have large : c ≠ 'E' := fun h => marked (.inr h)
    simp [powerPrefix,optionalDigits,powerBody,exponentPart,small,large]

/-- Reading a complete token with or without optional backtracking gives the same number. -/
theorem complete_decimal (retry : Bool) (limit : Nat) (signed : Bool) :
    cursorToken retry limit signed = nativeDecimal limit signed := by
  funext token
  unfold cursorToken numberPrefix nativeDecimal
  generalize (match token with | '-' :: rest => (true,rest) | _ => (false,token)) = parts
  obtain ⟨minus,digits⟩ := parts
  dsimp only [bind]
  cases first : integerPart digits with
  | none => rfl
  | some pair =>
    obtain ⟨whole,rest⟩ := pair
    simp only [Option.bind_some,pointPrefix]
    cases fraction : fractionalPart rest with
    | none =>
      unfold fractionalPart at fraction
      split at fraction
      · cases retry <;> rfl
      · contradiction
    | some pair =>
      obtain ⟨point,tail⟩ := pair
      simp only [optionalDigits,Option.bind_some]
      rw [← whole_power retry tail]
      cases powerPrefix retry tail with
      | none => rfl
      | some pair =>
        obtain ⟨exponent,suffix⟩ := pair
        cases suffix <;> cases value : boundedInteger limit signed minus whole point exponent <;>
          simp [value]

/-- A signed token can have nineteen digits under the ReadP limit. -/
private theorem complete_decimal_witness :
    cursorToken true 19 false = nativeDecimal 19 false :=
  complete_decimal true 19 false

/-- Removing a nonnumeric suffix leaves the reader's decision and consumed prefix unchanged. -/
def samePrefix {α : Type} (input : List Char) (full short : Option (α × List Char)) : Prop :=
  match full with
  | none => short = none
  | some (value,rest) =>
    short = some (value,rest.takeWhile numberChar) ∧
    rest.dropWhile numberChar = input.dropWhile numberChar

/-- Each subsequent parser starts at the remaining prefix of the same candidate. -/
private theorem same_bind {α β : Type} {input : List Char} {full short : Option (α × List Char)}
    (a : samePrefix input full short) (f : α × List Char → Option (β × List Char))
    (b : ∀ value rest, samePrefix rest (f (value,rest)) (f (value,rest.takeWhile numberChar))) :
    samePrefix input (full.bind f) (short.bind f) := by
  cases full with
  | none =>
    change short = none at a
    subst short
    rfl
  | some p =>
    obtain ⟨x,rest⟩ := p
    simp only [samePrefix] at a
    rw [a.1]
    have later := b x rest
    simp only [samePrefix, Option.bind_some]
    unfold samePrefix at later
    rw [← a.2]
    exact later

/-- The numeric alphabet contains every decimal digit. -/
private theorem cut_digits (input : List Char) :
    (input.takeWhile numberChar).takeWhile Char.isDigit = input.takeWhile Char.isDigit ∧
    (input.takeWhile numberChar).dropWhile Char.isDigit = (input.dropWhile Char.isDigit).takeWhile numberChar ∧
    (input.dropWhile Char.isDigit).dropWhile numberChar = input.dropWhile numberChar := by
  induction input with
  | nil => simp
  | cons c rest ih =>
    by_cases digit : c.isDigit = true
    · have mark : numberChar c = true := by simp [numberChar,digit]
      simp [digit,mark,ih]
    · cases mark : numberChar c <;>
        simp [digit,mark]

/-- Reading the integer part stops at zero or consumes the longest nonempty run. -/
private theorem cut_whole (input : List Char) :
    samePrefix input (integerPart input) (integerPart (input.takeWhile numberChar)) := by
  cases input with
  | nil => rfl
  | cons c rest =>
    by_cases zero : c = '0'
    · subst c
      exact ⟨rfl,rfl⟩
    by_cases digit : c.isDigit = true
    · have mark : numberChar c = true := by simp [numberChar,digit]
      obtain ⟨a,b,d⟩ := cut_digits rest
      simp [integerPart,afterDigits,zero,digit,mark,samePrefix,a,b,d]
    · cases mark : numberChar c <;>
        simp [integerPart,afterDigits,zero,digit,mark,samePrefix]

/-- Requiring digits after a marker needs no lookahead beyond the numeric alphabet. -/
private theorem cut_after (input : List Char) :
    samePrefix input ((afterDigits input).bind (fun rest => some (true,rest)))
      ((afterDigits (input.takeWhile numberChar)).bind (fun rest => some (true,rest))) := by
  cases input with
  | nil => rfl
  | cons c rest =>
    by_cases digit : c.isDigit = true
    · have mark : numberChar c = true := by simp [numberChar,digit]
      obtain ⟨_,b,d⟩ := cut_digits rest
      simp [afterDigits,digit,mark,samePrefix,b,d]
    · cases mark : numberChar c <;>
        simp [afterDigits,digit,mark,samePrefix]

/-- Restarting an optional parse restores the unconsumed prefix exactly. -/
private theorem cut_optional (retry : Bool) {input : List Char} {full short : Option (Bool × List Char)}
    (same : samePrefix input full short) :
    samePrefix input (optionalDigits retry input full)
      (optionalDigits retry (input.takeWhile numberChar) short) := by
  cases full with
  | none =>
    change short = none at same
    subst short
    cases retry
    · rfl
    · exact ⟨rfl,rfl⟩
  | some p =>
    obtain ⟨x,rest⟩ := p
    simp only [samePrefix] at same
    rw [same.1]
    exact ⟨rfl,same.2⟩

/-- A point and a run of digits end at the same position in both inputs. -/
private theorem cut_point (retry : Bool) (input : List Char) :
    samePrefix input (pointPrefix retry input) (pointPrefix retry (input.takeWhile numberChar)) := by
  apply cut_optional
  cases input with
  | nil => exact ⟨rfl,rfl⟩
  | cons c rest =>
    by_cases dot : c = '.'
    · subst c
      exact cut_after rest
    cases mark : numberChar c <;> simp [mark,fractionalPart,dot,samePrefix]

/-- Either sign is part of the numeric alphabet and leaves the suffix unchanged. -/
private theorem cut_sign (rest : List Char) :
    powerDigits (rest.takeWhile numberChar) = (powerDigits rest).takeWhile numberChar ∧
    (powerDigits rest).dropWhile numberChar = rest.dropWhile numberChar := by
  cases rest with
  | nil => exact ⟨rfl,rfl⟩
  | cons c tail =>
    by_cases plus : c = '+'
    · subst c
      exact ⟨rfl,rfl⟩
    by_cases minus : c = '-'
    · subst c
      exact ⟨rfl,rfl⟩
    cases mark : numberChar c <;> simp [mark,powerDigits,plus,minus]

/-- Exponent parsing sees the same sign and nonempty digit run. -/
private theorem cut_power (retry : Bool) (input : List Char) :
    samePrefix input (powerPrefix retry input) (powerPrefix retry (input.takeWhile numberChar)) := by
  apply cut_optional
  cases input with
  | nil => exact ⟨rfl,rfl⟩
  | cons c rest =>
    by_cases marked : c = 'e' ∨ c = 'E'
    · have eq := cut_after (powerDigits rest)
      unfold samePrefix at eq
      rw [← (cut_sign rest).1,(cut_sign rest).2] at eq
      rcases marked with rfl | rfl <;> exact eq
    have small : c ≠ 'e' := fun h => marked (.inl h)
    have large : c ≠ 'E' := fun h => marked (.inr h)
    cases mark : numberChar c <;> simp [mark,powerBody,small,large,samePrefix]

/-- No stage of the prefix scan depends on text after the numeric alphabet ends. -/
private theorem cut_number (retry : Bool) (limit : Nat) (signed : Bool) (input : List Char) :
    samePrefix input (numberPrefix retry limit signed input)
      (numberPrefix retry limit signed (input.takeWhile numberChar)) := by
  let initial := fun s : List Char =>
    match s with | '-' :: rest => (true,rest) | _ => (false,s)
  have sign : initial (input.takeWhile numberChar) =
      ((initial input).1,(initial input).2.takeWhile numberChar) ∧
      (initial input).2.dropWhile numberChar = input.dropWhile numberChar := by
    cases input with
    | nil => exact ⟨rfl,rfl⟩
    | cons c rest =>
      by_cases minus : c = '-'
      · subst c
        exact ⟨rfl,rfl⟩
      cases mark : numberChar c <;> simp [initial,minus,mark]
  dsimp only [initial] at sign
  unfold numberPrefix
  rw [sign.1]
  generalize (match input with | '-' :: rest => (true,rest) | _ => (false,input)) = pair at sign ⊢
  obtain ⟨minus,body⟩ := pair
  dsimp only [bind] at sign ⊢
  have integer := cut_whole body
  unfold samePrefix at integer
  rw [sign.2] at integer
  apply same_bind integer
  intro whole rest
  apply same_bind (cut_point retry rest)
  intro point tail
  apply same_bind (cut_power retry tail)
  intro power suffix
  exact ⟨rfl,rfl⟩

/-- The indexed cursors and ReadP keep exactly the suffix left by the Rust candidate scan. -/
theorem prefix_boundary (retry : Bool) (limit : Nat) (signed : Bool) (input : List Char) :
    boundedPrefix retry limit signed input =
      (nativeDecimal limit signed (input.takeWhile numberChar)).map
        (fun item => (item,input.dropWhile numberChar)) := by
  rw [← complete_decimal retry limit signed]
  unfold boundedPrefix cursorToken
  have eq := cut_number retry limit signed input
  cases h : numberPrefix retry limit signed input with
  | none =>
    rw [h] at eq
    change numberPrefix retry limit signed (input.takeWhile numberChar) = none at eq
    rw [eq]
    rfl
  | some pair =>
    obtain ⟨item,rest⟩ := pair
    simp only [h,samePrefix] at eq
    rw [eq.1,← eq.2]
    have split := List.takeWhile_append_dropWhile (l := rest) (p := numberChar)
    cases head : rest.takeWhile numberChar with
    | nil =>
      rw [head,List.nil_append] at split
      simp [head,split]
    | cons c tail => simp [head]

/-- A signed exponent in an array ends just before the comma. -/
private theorem prefix_boundary_witness :
    boundedPrefix true 19 false ['4','E','-','8',',','1'] =
      (nativeDecimal 19 false (['4','E','-','8',',','1'].takeWhile numberChar)).map
        (fun item => (item,['4','E','-','8',',','1'].dropWhile numberChar)) :=
  prefix_boundary true 19 false ['4','E','-','8',',','1']

/-- Read the whole decimal candidate, retaining any following delimiter. -/
def jsonNumber (convert : List Char → Option JsonItem) : JsonScan JsonItem
  | [] => none
  | c :: tail => do
    let num ← convert (c :: tail.takeWhile numberChar)
    return ⟨num, tail.dropWhile numberChar, Nat.lt_succ_of_le (dropped_length tail numberChar)⟩

/-- A nonempty keyword consumes exactly its spelling. -/
def jsonKeyword (word : List Char) (value : JsonDatum) : JsonScan JsonItem := fun input =>
  if h : 0 < word.length ∧ word.length ≤ input.length ∧ word.isPrefixOf input then
    some ⟨jsonLeaf value,input.drop word.length,by rw [List.length_drop]; omega⟩
  else none

/-- Read at least one member, so a comma cannot introduce a trailing delimiter. -/
def jsonMembers {α : Type} (close : Char) (scan : JsonScan α) (input : List Char) :
    Option (Consumed (List α) input) := do
  let first ← skipJsonSpace scan input
  match h : jsonSpace first.rest with
  | [] => none
  | c :: tail =>
    have shorter : tail.length < input.length := by
      have size := json_space_length first.rest
      rw [h,List.length_cons] at size
      exact Nat.lt_trans size first.shorter
    if c = close then return ⟨[first.value],tail,shorter⟩
    else if c = ',' then
      let following ← jsonMembers close scan tail
      return ⟨first.value :: following.value,following.rest,Nat.lt_trans following.shorter shorter⟩
    else none
termination_by input.length

/-- Only the position just after an opening bracket admits an empty sequence. -/
def jsonCollection {α : Type} (close : Char) (scan : JsonScan α) : JsonScan (List α) :=
  fun input =>
    match skipJsonSpace (jsonMark close) input with
    | some finish => some ⟨[],finish.rest,finish.shorter⟩
    | none => jsonMembers close scan input

/-- Read a quoted name and a colon before starting a member value. -/
def jsonField (scan : JsonScan JsonItem) : JsonScan (List Char × JsonItem) := fun input => do
  let name ← jsonString input
  let colon ← skipJsonSpace (jsonMark ':') name.rest
  let item ← scan colon.rest
  return ⟨(name.value,item.value),item.rest,
    Nat.lt_trans item.shorter (Nat.lt_trans colon.shorter name.shorter)⟩

/-- Enclosing a value adds one level, propagates the numeric flag, and keeps object scopes distinct. -/
def jsonGroup (value : JsonDatum) (names : List (List (List Char))) (items : List JsonItem) : JsonItem :=
  let extent := items.foldl (fun depth item => max depth item.depth) 0
  ⟨value,extent + 1,names ++ items.flatMap JsonItem.scopes,items.any JsonItem.outside⟩

/-- Read all elements before completing the array. -/
def jsonArray (scan : JsonScan JsonItem) : JsonScan JsonItem := fun input => do
  let start ← jsonMark '[' input
  let items ← jsonCollection ']' scan start.rest
  let value := jsonGroup (.array (items.value.map JsonItem.value)) [] items.value
  return ⟨value,items.rest,Nat.lt_trans items.shorter start.shorter⟩

/-- Keep the current member names together and the child objects in their own scopes. -/
def jsonObject (scan : JsonScan JsonItem) : JsonScan JsonItem := fun input => do
  let start ← jsonMark '{' input
  let fields ← jsonCollection '}' (jsonField scan) start.rest
  let entries := fields.value.map fun p => (p.1,p.2.value)
  let value := jsonGroup (.object entries) [fields.value.map Prod.fst] (fields.value.map Prod.snd)
  return ⟨value,fields.rest,Nat.lt_trans fields.shorter start.shorter⟩

/-- A value at the nesting limit must be a literal, a string, or a number. -/
def jsonAtom (convert : List Char → Option JsonItem) : JsonScan JsonItem := fun input =>
  match input.head? with
  | some 'n' => jsonKeyword "null".toList .null input
  | some 't' => jsonKeyword "true".toList (.truth true) input
  | some 'f' => jsonKeyword "false".toList (.truth false) input
  | some '"' => do
    let token ← jsonString input
    return ⟨jsonLeaf (.text token.value),token.rest,token.shorter⟩
  | _ => jsonNumber convert input

/-- Spend the nesting budget only when an array or object opens. -/
def jsonValue (convert : List Char → Option JsonItem) : Nat → JsonScan JsonItem
  | 0 => skipJsonSpace (jsonAtom convert)
  | depth + 1 => skipJsonSpace fun input =>
    match input.head? with
    | some '[' => jsonArray (jsonValue convert depth) input
    | some '{' => jsonObject (jsonValue convert depth) input
    | _ => jsonAtom convert input

/-- Require exactly one value and permit only JSON whitespace after it. -/
def scanText (convert : List Char → Option JsonItem) (limit : Nat) (input : List Char) : Option JsonItem := do
  let token ← jsonValue convert limit input
  if (jsonSpace token.rest).isEmpty then some token.value else none

/-- The reference grammar converts a number after scanning its entire candidate. -/
def jsonText (limit : Nat) (input : List Char) : Option JsonItem :=
  scanText decimalToken limit input

/-- A continuation for an envelope that has already passed JSON validation. -/
abbrev JsonContent := Nat → JsonDatum → String ⊕ String

/-- Inspect the decoded record, including empty and incomplete values, before any envelope check. -/
def parseWith (convert : List Char → Option JsonItem) (order : JsonOrder) (answer : JsonContent) : Content := fun line input =>
  match scanText convert order.limit input with
  | none => jsonChecks order ⟨false,0,[],false⟩ line (.inl "")
  | some item =>
    jsonChecks order ⟨true,item.depth,item.scopes,item.outside⟩ line (answer line item.value)

/-- Use the reference number grammar with the selected checking order. -/
def parsedJson (order : JsonOrder) (answer : JsonContent) : Content :=
  parseWith decimalToken order answer

/-- Apply the specified diagnostic priorities to one complete JSON text. -/
def jsonResponse (answer : JsonContent) : Content := fun line input =>
  match jsonText 127 input with
  | none => .inl ("line " ++ toString line ++ ": invalid JSON")
  | some item => jsonLine ⟨true,item.depth,item.scopes,item.outside⟩ line (answer line item.value)

/-- Agreement on guard outcomes and the nesting limit gives the same answer on every input. -/
private theorem json_response_of_guard (order : JsonOrder) (answer : JsonContent)
    (limit : order.limit = 127)
    (law : ∀ seen line result, jsonChecks order seen line result = jsonLine seen line result) :
    parsedJson order answer = jsonResponse answer := by
  funext line input
  simp only [parsedJson, parseWith, jsonText, jsonResponse, limit]
  cases scanText decimalToken 127 input with
  | none => rw [law]; simp [jsonLine,numberStatus,jsonFault,String.append_assoc]
  | some item => exact law _ _ _

/-- Each guard program agrees with the protocol on the decoded text and any envelope handler. -/
theorem json_answers (answer : JsonContent) :
    parsedJson rustJson answer = jsonResponse answer ∧
    parsedJson haskellJson answer = jsonResponse answer ∧
    parsedJson ocamlJson answer = jsonResponse answer ∧
    parsedJson racketJson answer = jsonResponse answer := by
  exact ⟨json_response_of_guard rustJson answer rfl rust_json,
    json_response_of_guard haskellJson answer rfl haskell_json,
    json_response_of_guard ocamlJson answer rfl ocaml_json,
    json_response_of_guard racketJson answer rfl racket_json⟩

/-- A continuation may distinguish a null input from all other values. -/
private theorem json_answers_witness :
    parsedJson rustJson (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") ∧
    parsedJson haskellJson (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") ∧
    parsedJson ocamlJson (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") ∧
    parsedJson racketJson (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") :=
  json_answers (fun _ v => match v with | .null => .inr "0" | _ => .inr "1")

/-- A response requires a complete text, a legal depth, fresh object names, and exact integers. -/
theorem json_success (answer : JsonContent) (line : Nat) (input : List Char) (body : String) :
    jsonResponse answer line input = .inr body ↔
      ∃ item, jsonText 127 input = some item ∧ item.depth ≤ 127 ∧
        (item.scopes.all fun names => decide names.Nodup) = true ∧ item.outside = false ∧
        answer line item.value = .inr body := by
  unfold jsonResponse
  cases h : jsonText 127 input with
  | none => simp
  | some item =>
    simp only [Option.some.injEq, ← key_scope]
    simp only [exists_eq_left', jsonLine, numberStatus, Bool.true_and]
    by_cases depth : item.depth ≤ 127
    · simp only [depth, decide_true, true_and]
      cases names : jsonFault true item.scopes with
      | none => cases item.outside <;> simp
      | some b => cases b <;> simp
    · simp [depth,jsonFault]

/-- An array containing one negative integer preserves the successful response. -/
private theorem json_success_witness :
    jsonResponse (fun _ _ => .inr "[]") 2 ['[','-','3',']'] = .inr "[]" ↔
      ∃ item, jsonText 127 ['[','-','3',']'] = some item ∧ item.depth ≤ 127 ∧
        (item.scopes.all fun names => decide names.Nodup) = true ∧ item.outside = false ∧
        (Sum.inr "[]" : String ⊕ String) = .inr "[]" :=
  json_success (fun _ _ => .inr "[]") 2 ['[','-','3',']'] "[]"

/-- Count a distinct decoded name exactly once. -/
def keyCount : List (List Char) → Nat
  | [] => 0
  | name :: rest => if name ∈ rest then keyCount rest else keyCount rest + 1

/-- The renamed Haskell equations compare an object's field count with its key set size. -/
def uniqueKeys : JsonDatum → Bool
  | .object fields => decide (fields.length = keyCount (fields.map Prod.fst)) &&
      (fields.map fun p => uniqueKeys p.2).all id
  | .array items => (items.map uniqueKeys).all id
  | _ => true
decreasing_by
  all_goals simp_wf
  · have bound := List.sizeOf_lt_of_mem (by assumption : p ∈ fields)
    cases p
    simp at *
    omega
  · have bound := List.sizeOf_lt_of_mem (by assumption : _ ∈ items)
    omega

/-- The Haskell traversal rejects every occurrence of a non-protocol number. -/
def integerValues : JsonDatum → Bool
  | .object fields => (fields.map fun p => integerValues p.2).all id
  | .array items => (items.map integerValues).all id
  | .otherNumber => false
  | _ => true
decreasing_by
  all_goals simp_wf
  · have bound := List.sizeOf_lt_of_mem (by assumption : p ∈ fields)
    cases p
    simp at *
    omega
  · have bound := List.sizeOf_lt_of_mem (by assumption : _ ∈ items)
    omega

/-- The field count bounds the key set size, with equality exactly for distinct keys. -/
private theorem count_bound (names : List (List Char)) :
    keyCount names ≤ names.length ∧ (names.length = keyCount names ↔ names.Nodup) := by
  induction names with
  | nil => simp [keyCount]
  | cons name rest ih =>
    rw [keyCount,List.length_cons,List.nodup_cons]
    split
    · rename_i present
      simp only [present,not_true_eq_false,false_and,iff_false]
      omega
    · rename_i fresh
      simp [fresh,ih.1,ih.2]

/-- Compare a decoded subtree with the flags collected by a streaming reader. -/
def recordsGuards (limit : Nat) (item : JsonItem) : Prop :=
  item.depth ≤ limit ∧
  (uniqueKeys item.value = true ↔ item.scopes.any repeated = false) ∧
  (integerValues item.value = true ↔ item.outside = false)

/-- A fold beginning below the limit stays below it when every child fits. -/
private theorem maximum_depth (items : List JsonItem) (limit initial : Nat) (start : initial ≤ limit)
    (ok : ∀ i ∈ items, i.depth ≤ limit) :
    items.foldl (fun d item => max d item.depth) initial ≤ limit := by
  induction items generalizing initial with
  | nil => exact start
  | cons i rest ih =>
    simp only [List.forall_mem_cons] at ok
    exact ih (max initial i.depth) (by omega) ok.2

/-- Arrays propagate child observations without adding a key scope. -/
private theorem array_guards (depth : Nat) (items : List JsonItem)
    (ok : ∀ i ∈ items, recordsGuards depth i) :
    recordsGuards (depth + 1) (jsonGroup (.array (items.map JsonItem.value)) [] items) := by
  refine ⟨Nat.succ_le_succ (maximum_depth items depth 0 (Nat.zero_le depth)
    fun i mem => (ok i mem).1), ?_⟩
  simp [recordsGuards, jsonGroup, uniqueKeys, integerValues, List.any_flatMap] at ok ⊢
  exact ⟨forall_congr' fun i => forall_congr' fun mem => (ok i mem).2.1,
    forall_congr' fun i => forall_congr' fun mem => by rw [(ok i mem).2.2]; simp⟩

/-- Objects check their own key set and recurse on the values. -/
private theorem object_guards (depth : Nat) (fields : List (List Char × JsonItem))
    (ok : ∀ i ∈ fields, recordsGuards depth i.2) :
    recordsGuards (depth + 1) (jsonGroup (.object (fields.map fun p => (p.1,p.2.value)))
      [fields.map Prod.fst] (fields.map Prod.snd)) := by
  have child : ∀ item ∈ fields.map Prod.snd, item.depth ≤ depth := by
    intro item mem
    obtain ⟨pair,hit,rfl⟩ := List.mem_map.mp mem
    exact (ok pair hit).1
  refine ⟨Nat.succ_le_succ (maximum_depth _ depth 0 (Nat.zero_le depth) child), ?_⟩
  have distinct := (count_bound (fields.map Prod.fst)).2
  simp only [List.length_map] at distinct
  simp [recordsGuards, jsonGroup, uniqueKeys, integerValues, Function.comp_def,
    distinct, repeated_exact, List.any_flatMap] at ok ⊢
  exact ⟨fun _ => forall_congr' fun a => forall_congr' fun b => forall_congr' fun mem => (ok a b mem).2.1,
    forall_congr' fun a => forall_congr' fun b => forall_congr' fun mem => by rw [(ok a b mem).2.2]; simp⟩

/-- Specify the result of a successful read for every remaining suffix. -/
private def scanPreserves {α : Type} (scan : JsonScan α) (p : α → Prop) : Prop :=
  ∀ input token, scan input = some token → p token.value

/-- Leading spaces do not affect a reader's postcondition. -/
private theorem skip_preserves {α : Type} {scan : JsonScan α} {p : α → Prop} (ok : scanPreserves scan p) :
    scanPreserves (skipJsonSpace scan) p := by
  intro input token success
  simp only [skipJsonSpace,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
  obtain ⟨first,parse,rfl⟩ := success
  exact ok _ first parse

/-- Each recursive step consumes another member and a delimiter. -/
private theorem members_preserve {α : Type} {scan : JsonScan α} {p : α → Prop}
    (close : Char) (ok : scanPreserves scan p) :
    scanPreserves (jsonMembers close scan) (fun items => ∀ i ∈ items, p i) := by
  intro input
  induction input using jsonMembers.induct (α := α) with
  | case1 input ih =>
    intro token parsed
    rw [jsonMembers] at parsed
    simp only [bind,Option.bind_eq_some_iff] at parsed
    obtain ⟨first,h,parsed⟩ := parsed
    have good := skip_preserves ok _ _ h
    split at parsed
    · contradiction
    · rename_i c tail space
      split at parsed
      · cases parsed
        simpa using good
      · split at parsed
        · simp only [Option.bind_eq_some_iff] at parsed
          obtain ⟨rest,more,done⟩ := parsed
          cases done
          simp [good]
          exact ih first c tail space rest more
        · contradiction

/-- The empty case adds no obligations for the elements. -/
private theorem collection_preserves {α : Type} {scan : JsonScan α} {p : α → Prop}
    (close : Char) (ok : scanPreserves scan p) :
    scanPreserves (jsonCollection close scan) (fun items => ∀ i ∈ items, p i) := by
  intro input token success
  unfold jsonCollection at success
  split at success
  · cases success
    simp
  · exact members_preserve close ok input token success

/-- The value of a named field satisfies the nested checks. -/
private theorem field_preserves {depth : Nat} {scan : JsonScan JsonItem} (ok : scanPreserves scan (recordsGuards depth)) :
    scanPreserves (jsonField scan) (fun field => recordsGuards depth field.2) := by
  intro input token success
  simp only [jsonField,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
  obtain ⟨name,_,colon,_,item,h,rfl⟩ := success
  exact ok _ item h

/-- Every accepted array meets the recursive bounds and checks. -/
private theorem array_preserves {depth : Nat} {scan : JsonScan JsonItem} (ok : scanPreserves scan (recordsGuards depth)) :
    scanPreserves (jsonArray scan) (recordsGuards (depth + 1)) := by
  intro input token success
  simp only [jsonArray,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
  obtain ⟨openMark,_,items,h,rfl⟩ := success
  exact array_guards depth _ (collection_preserves ']' ok _ items h)

/-- Every accepted object meets the recursive bounds and checks. -/
private theorem object_preserves {depth : Nat} {scan : JsonScan JsonItem} (ok : scanPreserves scan (recordsGuards depth)) :
    scanPreserves (jsonObject scan) (recordsGuards (depth + 1)) := by
  intro input token success
  simp only [jsonObject,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
  obtain ⟨openMark,_,fields,h,rfl⟩ := success
  exact object_guards depth _ (collection_preserves '}' (field_preserves ok) _ fields h)

/-- Both numeric outcomes agree with the corresponding Haskell constructor. -/
private theorem decimal_guards (limit : Nat) (chars : List Char) (item : JsonItem) (ok : decimalToken chars = some item) :
    recordsGuards limit item := by
  simp only [decimalToken,bind,Option.bind_eq_some_iff] at ok
  obtain ⟨⟨whole,rest⟩,_,⟨fraction,tail⟩,_,power,_,ok⟩ := ok
  split at ok <;> cases ok <;> simp [recordsGuards, jsonLeaf, uniqueKeys, integerValues]

/-- Parsing the numeric candidate records precisely the status of the resulting value. -/
private theorem number_guards (limit : Nat) : scanPreserves (jsonNumber decimalToken) (recordsGuards limit) := by
  intro input token success
  cases input with
  | nil => contradiction
  | cons c tail =>
    simp only [jsonNumber,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
    obtain ⟨num,h,rfl⟩ := success
    exact decimal_guards limit _ num h

/-- A recognized keyword has the status of its corresponding leaf. -/
private theorem keyword_guards (limit : Nat) (word : List Char) (value : JsonDatum) (ok : recordsGuards limit (jsonLeaf value)) :
    scanPreserves (jsonKeyword word value) (recordsGuards limit) := by
  intro input token success
  unfold jsonKeyword at success
  split at success
  · cases success
    exact ok
  · contradiction

/-- Every scalar case preserves the recursive checks. -/
private theorem atom_guards (limit : Nat) : scanPreserves (jsonAtom decimalToken) (recordsGuards limit) := by
  intro input token success
  unfold jsonAtom at success
  split at success
  · exact keyword_guards limit _ .null (by simp [recordsGuards, jsonLeaf, uniqueKeys, integerValues]) input token success
  · exact keyword_guards limit _ (.truth true) (by simp [recordsGuards, jsonLeaf, uniqueKeys, integerValues]) input token success
  · exact keyword_guards limit _ (.truth false) (by simp [recordsGuards, jsonLeaf, uniqueKeys, integerValues]) input token success
  · simp only [bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
    obtain ⟨value,_,rfl⟩ := success
    simp [recordsGuards, jsonLeaf, uniqueKeys, integerValues]
  · exact number_guards limit input token success

/-- Peeling one enclosing container reduces the remaining nesting budget. -/
private theorem value_guards (limit : Nat) : scanPreserves (jsonValue decimalToken limit) (recordsGuards limit) := by
  induction limit with
  | zero => exact skip_preserves (atom_guards 0)
  | succ depth ih =>
    rw [jsonValue]
    apply skip_preserves
    intro input token success
    dsimp only at success
    split at success
    · exact array_preserves ih input token success
    · exact object_preserves ih input token success
    · exact atom_guards _ input token success

/-- Recursive validation of a complete text and the incremental observations agree. -/
theorem json_traversals (limit : Nat) (input : List Char) (item : JsonItem)
    (parsed : jsonText limit input = some item) :
    item.depth ≤ limit ∧
    (uniqueKeys item.value = true ↔ item.scopes.any repeated = false) ∧
    (integerValues item.value = true ↔ item.outside = false) := by
  simp only [jsonText,scanText,bind,Option.bind_eq_some_iff] at parsed
  obtain ⟨token,h,parsed⟩ := parsed
  split at parsed
  · cases parsed
    exact value_guards limit input token h
  · contradiction

/-- A valid exponent has JSON syntax but fails the recursive integer check. -/
private theorem json_traversals_witness :
    0 ≤ (0 : Nat) ∧
    (uniqueKeys (JsonDatum.otherNumber) = true ↔ ([] : List (List (List Char))).any repeated = false) ∧
    (integerValues (JsonDatum.otherNumber) = true ↔ true = false) :=
  json_traversals 0 ['1','e','0'] ⟨.otherNumber,0,[],true⟩ rfl

/-- Run a resolved Haskell validation predicate on the parsed value. -/
def haskellTest (value : JsonDatum) : JsonTest → Option String
  | .keys => if uniqueKeys value then none else some "object key appears more than once"
  | .integers => if integerValues value then none else some "expected a protocol integer"

/-- The Haskell handler tests the returned tree only after the entire record parses. -/
def haskellTree (answer : JsonContent) : Content := fun line input =>
  let fail := fun s => Sum.inl ("line " ++ toString line ++ ": " ++ s)
  match scanText (cursorToken true haskellWidth false) haskellJson.limit input with
  | none => fail "invalid JSON"
  | some item =>
    match haskellTest item.value haskellJson.first with
    | some message => fail message
    | none =>
      match haskellTest item.value haskellJson.second with
      | some message => fail message
      | none => answer line item.value

/-- Each guard has the same result as its incremental counterpart. -/
private theorem guard_from_tree (item : JsonItem) (ok : recordsGuards haskellJson.limit item) (test : JsonTest) :
    haskellTest item.value test = jsonTest ⟨true,item.depth,item.scopes,item.outside⟩ test := by
  rcases ok with ⟨_,keys,integers⟩
  cases test
  · simp only [haskellTest,jsonTest,keys]
    cases item.scopes.any repeated <;> rfl
  · simp only [haskellTest,jsonTest,integers]
    cases item.outside <;> rfl

/-- Recursing on the completed tree selects the same result for any envelope continuation. -/
theorem checked_tree (answer : JsonContent) :
    haskellTree answer = parsedJson haskellJson answer := by
  funext line input
  unfold haskellTree parsedJson parseWith
  have same : scanText decimalToken = jsonText := rfl
  rw [complete_decimal,funext haskell_decimal,same]
  cases parse : jsonText haskellJson.limit input with
  | none => rfl
  | some item =>
    have ok := json_traversals _ _ _ parse
    simp only [jsonChecks, ok.1, decide_true, Bool.and_self, ite_true, guard_from_tree item ok]

/-- A handler may reject every well-formed value with a fixed envelope diagnostic. -/
private theorem checked_tree_witness :
    haskellTree (fun _ _ => .inl "expected object") = parsedJson haskellJson (fun _ _ => .inl "expected object") :=
  checked_tree (fun _ _ => .inl "expected object")

/-- Rust and OCaml store null for a delayed range failure, while Racket stores zero. -/
def nativeValue (fallback : JsonDatum) : JsonDatum → JsonDatum
  | .object fields => .object (fields.map fun entry => (entry.1,nativeValue fallback entry.2))
  | .array items => .array (items.map (nativeValue fallback))
  | .otherNumber => fallback
  | value => value
decreasing_by
  all_goals simp_wf
  · have bound := List.sizeOf_lt_of_mem (by assumption : entry ∈ fields)
    cases entry
    simp at *
    omega
  · have bound := List.sizeOf_lt_of_mem (by assumption : _ ∈ items)
    omega

/-- A transformation fixing each entry preserves the ordered list. -/
private theorem same_entries {α : Type} (f : α → α) (items : List α)
    (fixed : ∀ x ∈ items, f x = x) : items.map f = items := by
  induction items with
  | nil => rfl
  | cons first rest ih =>
    rw [List.map_cons, fixed first (by simp), ih (fun x h => fixed x (by simp [h]))]

/-- A successful integer traversal leaves no placeholder anywhere in the decoded tree. -/
theorem valid_numbers (fallback value : JsonDatum) (ok : integerValues value = true) :
    nativeValue fallback value = value := by
  cases value with
  | object fields =>
    have every : ∀ p ∈ fields, integerValues p.2 = true := by
      simpa [integerValues, List.all_eq_true] using ok
    rw [nativeValue]
    apply congrArg JsonDatum.object
    apply same_entries
    intro p h
    exact congrArg (Prod.mk p.1) (valid_numbers fallback p.2 (every p h))
  | array items =>
    have every : ∀ x ∈ items, integerValues x = true := by
      simpa [integerValues, List.all_eq_true] using ok
    rw [nativeValue]
    apply congrArg JsonDatum.array
    exact same_entries _ _ (fun x h => valid_numbers fallback x (every x h))
  | otherNumber => simp [integerValues] at ok
  | _ => simp [nativeValue]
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

/-- A signed zero within an array needs no substitution. -/
private theorem valid_numbers_witness :
    nativeValue .null (.array [.number 0]) = .array [.number 0] :=
  valid_numbers .null (.array [.number 0]) (by simp [integerValues])

/-- Supply the value representation of an incremental reader to the envelope handler. -/
def usingValue (fallback : JsonDatum) (answer : JsonContent) : JsonContent := fun line value =>
  answer line (nativeValue fallback value)

/-- Rust checks the complete token and puts null in place of an unrepresentable number. -/
def rustTree (answer : JsonContent) : Content :=
  parseWith decimalToken rustJson (usingValue .null answer)

/-- OCaml counts the sign in the byte slice converted to Int64. -/
def ocamlTree (answer : JsonContent) : Content :=
  parseWith (cursorToken false ocamlWidth true) ocamlJson (usingValue .null answer)

/-- Racket counts signed token characters and substitutes zero before checking the flag. -/
def racketTree (answer : JsonContent) : Content :=
  parseWith (cursorToken false racketWidth true) racketJson (usingValue (.number 0) answer)

/-- Range failure prevents every later observation of the substituted tree. -/
private theorem hidden_value (fallback : JsonDatum) (answer : JsonContent) :
    jsonResponse (usingValue fallback answer) = jsonResponse answer := by
  funext line input
  unfold jsonResponse
  cases parse : jsonText 127 input with
  | none => rfl
  | some item =>
    by_cases invalid : item.outside = true
    · by_cases depth : item.depth ≤ 127 <;> by_cases duplicate : item.scopes.any repeated = true <;>
        simp [jsonLine, numberStatus, jsonFault, invalid, depth, duplicate]
    · have good := (json_traversals 127 input item parse).2.2.mpr (by simpa using invalid)
      simp only [usingValue, valid_numbers fallback item.value good]

/-- The three incremental checks and the completed Haskell tree produce the same guarded answer. -/
theorem reader_answers (answer : JsonContent) :
    rustTree answer = jsonResponse answer ∧
    haskellTree answer = jsonResponse answer ∧
    ocamlTree answer = jsonResponse answer ∧
    racketTree answer = jsonResponse answer := by
  have nulls := json_answers (usingValue .null answer)
  have zeroes := json_answers (usingValue (.number 0) answer)
  rw [hidden_value] at nulls zeroes
  unfold rustTree ocamlTree racketTree
  rw [complete_decimal false ocamlWidth, complete_decimal false racketWidth,
    funext ocaml_decimal, funext racket_decimal, checked_tree]
  exact ⟨nulls.1, (json_answers answer).2.1, nulls.2.2.1, zeroes.2.2.2⟩

/-- A handler distinguishing null from zero cannot see a rejected number. -/
private theorem reader_answers_witness :
    rustTree (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") ∧
    haskellTree (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") ∧
    ocamlTree (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") ∧
    racketTree (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") =
      jsonResponse (fun _ v => match v with | .null => .inr "0" | _ => .inr "1") :=
  reader_answers (fun _ v => match v with | .null => .inr "0" | _ => .inr "1")

/-- Every partition has the same transcript through JSON parsing for a common envelope handler. -/
theorem json_delivery_pairs (answer : JsonContent) (r h o k : List (List UInt8))
    (hs : r.flatten = h.flatten) (ml : r.flatten = o.flatten) (rk : r.flatten = k.flatten) :
    rustMessages (rustTree answer) r = haskellMessages (haskellTree answer) h ∧
    rustMessages (rustTree answer) r = ocamlMessages (ocamlTree answer) o ∧
    rustMessages (rustTree answer) r = racketMessages (racketTree answer) k ∧
    haskellMessages (haskellTree answer) h = ocamlMessages (ocamlTree answer) o ∧
    haskellMessages (haskellTree answer) h = racketMessages (racketTree answer) k ∧
    ocamlMessages (ocamlTree answer) o = racketMessages (racketTree answer) k := by
  obtain ⟨rust,hsReader,mlReader,rkReader⟩ := reader_answers answer
  rw [rust, hsReader, mlReader, rkReader]
  exact delivery_pairs (jsonResponse answer) r h o k hs ml rk

/-- The four executables receive independent reads of the same two records and final invalid byte. -/
private theorem json_delivery_pairs_witness :
    rustMessages (rustTree (fun _ _ => .inr "{}")) [[32],[10,123,125,10],[255]] = haskellMessages (haskellTree (fun _ _ => .inr "{}")) [[32,10,123],[125],[10,255]] ∧
    rustMessages (rustTree (fun _ _ => .inr "{}")) [[32],[10,123,125,10],[255]] = ocamlMessages (ocamlTree (fun _ _ => .inr "{}")) [[32,10],[123,125,10],[255]] ∧
    rustMessages (rustTree (fun _ _ => .inr "{}")) [[32],[10,123,125,10],[255]] = racketMessages (racketTree (fun _ _ => .inr "{}")) [[32,10,123,125,10,255]] ∧
    haskellMessages (haskellTree (fun _ _ => .inr "{}")) [[32,10,123],[125],[10,255]] = ocamlMessages (ocamlTree (fun _ _ => .inr "{}")) [[32,10],[123,125,10],[255]] ∧
    haskellMessages (haskellTree (fun _ _ => .inr "{}")) [[32,10,123],[125],[10,255]] = racketMessages (racketTree (fun _ _ => .inr "{}")) [[32,10,123,125,10,255]] ∧
    ocamlMessages (ocamlTree (fun _ _ => .inr "{}")) [[32,10],[123,125,10],[255]] = racketMessages (racketTree (fun _ _ => .inr "{}")) [[32,10,123,125,10,255]] :=
  json_delivery_pairs (fun _ _ => .inr "{}") [[32],[10,123,125,10],[255]] [[32,10,123],[125],[10,255]]
    [[32,10],[123,125,10],[255]] [[32,10,123,125,10,255]] rfl rfl rfl

/-- Keep the decoded sequence of scalars, including whitespace and embedded NUL. -/
def ruleString : JsonDatum → Option String
  | .text chars => some (String.ofList chars)
  | _ => none

/-- Project all strings or reject the entire array at the first mistyped item. -/
def collectRules : List JsonDatum → Option (List String)
  | [] => some []
  | first :: rest => do
    let name ← ruleString first
    let others ← collectRules rest
    return name :: others

/-- Apply the protocol rule predicate to a nonempty array of strings. -/
def suiteRules : JsonDatum → Bool
  | .array items => (do
      let names ← collectRules items
      return !names.isEmpty && freshRules [] names).getD false
  | _ => false

/-- Rust and Racket reject a malformed name before extending the set for the next element. -/
def insertRules (seen : List String) : List JsonDatum → Bool
  | [] => true
  | .text chars :: rest =>
    let label := String.ofList chars
    decide (0 < label.length) && !seen.contains label && insertRules (label :: seen) rest
  | _ :: _ => false

/-- The two incremental readers require at least one insertion. -/
def incrementalRules : JsonDatum → Bool
  | .array items => !items.isEmpty && insertRules [] items
  | _ => false

/-- Only a nonempty string can be a rule name. -/
def hasRuleText (item : JsonDatum) : Bool :=
  match ruleString item with
  | some name => decide (0 < name.length)
  | none => false

/-- Haskell and OCaml count distinct names after checking all element types and lengths. -/
def countedRules : JsonDatum → Bool
  | .array items =>
    !items.isEmpty && items.all hasRuleText &&
      decide (keyCount ((items.filterMap ruleString).map String.toList) = items.length)
  | _ => false

/-- Collection reconstructs every input node in its original position. -/
private theorem collect_same (items : List JsonDatum) (names : List String) :
    collectRules items = some names ↔ items = names.map (fun name => .text name.toList) := by
  induction items generalizing names with
  | nil => cases names <;> simp [collectRules]
  | cons first rest ih =>
    cases first <;> cases names <;>
      simp [collectRules,ruleString,Option.bind_eq_some_iff,ih]
    rename_i chars name tail
    have eq : String.ofList chars = name ↔ chars = name.toList := by
      simpa using (@String.toList_inj (String.ofList chars) name).symm
    rw [eq,and_comm]

/-- A missing string rejects both the incremental and cardinality-based scans. -/
private theorem collect_reject (items : List JsonDatum) (bad : collectRules items = none) (seen : List String) :
    insertRules seen items = false ∧ items.all hasRuleText = false := by
  induction items generalizing seen with
  | nil => contradiction
  | cons first rest ih =>
    cases first with
    | text chars =>
      have miss : collectRules rest = none := by
        cases remaining : collectRules rest with
        | none => rfl
        | some names => simp [collectRules,ruleString,remaining] at bad
      have h := ih miss (String.ofList chars :: seen)
      simp [insertRules,h]
    | _ => exact ⟨rfl,rfl⟩

/-- Projecting a typed array and inserting each name use the same evolving set. -/
private theorem insert_names (seen names : List String) :
    insertRules seen (names.map (fun name => .text name.toList)) = freshRules seen names := by
  induction names generalizing seen with
  | nil => rfl
  | cons name rest ih => simp [insertRules,freshRules,ih]

/-- Decoding each Unicode scalar sequence preserves distinctions between names. -/
private theorem distinct_scalars (names : List String) :
    (names.map String.toList).Nodup ↔ names.Nodup := by
  induction names with
  | nil => simp
  | cons name rest ih =>
    simp [List.nodup_cons,ih,String.toList_inj]

/-- A successful projection loses no names, so a size comparison proves uniqueness. -/
private theorem count_names (names : List String) :
    countedRules (.array (names.map (fun name => .text name.toList))) =
      (!names.isEmpty && freshRules [] names) := by
  have projected : (names.map (fun name => JsonDatum.text name.toList)).filterMap ruleString = names := by
    induction names with
    | nil => rfl
    | cons name rest ih => simp [ruleString,ih]
  have count := (count_bound (names.map String.toList)).2
  rw [List.length_map,distinct_scalars] at count
  rw [Bool.eq_iff_iff]
  simp [countedRules,projected,hasRuleText,ruleString,fresh_rules]
  exact ⟨fun h => ⟨h.1.1, count.mp h.2.symm, h.1.2⟩,
    fun h => ⟨⟨h.1,h.2.2⟩,(count.mpr h.2.1).symm⟩⟩

/-- Every accepted rules field consists of its original distinct nonempty strings. -/
theorem rule_values (value : JsonDatum) :
    suiteRules value = true ↔
      ∃ labels : List String, value = .array (labels.map (fun name => .text name.toList)) ∧
        labels ≠ [] ∧ labels.Nodup ∧ (labels.all fun name => decide (0 < name.length)) = true := by
  cases value with
  | array items =>
    simp only [JsonDatum.array.injEq,← collect_same,suiteRules]
    cases h : collectRules items <;> simp [fresh_rules]
  | _ => simp [suiteRules]

/-- A nonempty array cannot contain even one number in place of a label. -/
private theorem rule_values_witness :
    suiteRules (.array [.number 1]) = true ↔
      ∃ labels : List String, JsonDatum.array [.number 1] = .array (labels.map (fun name => .text name.toList)) ∧
        labels ≠ [] ∧ labels.Nodup ∧ (labels.all fun name => decide (0 < name.length)) = true :=
  rule_values (.array [.number 1])

/-- Incremental insertion and counting the set both implement the typed rule check. -/
theorem rule_readers (value : JsonDatum) :
    incrementalRules value = suiteRules value ∧ countedRules value = suiteRules value := by
  cases value with
  | array items =>
    cases collected : collectRules items with
    | none =>
      have no := collect_reject items collected []
      simp [incrementalRules,suiteRules,countedRules,no,collected]
    | some names =>
      have original := (collect_same items names).mp collected
      subst items
      simp [incrementalRules,insert_names,count_names,suiteRules,collected]
  | _ => exact ⟨rfl,rfl⟩

/-- Two names sharing a Unicode prefix are distinct. -/
private theorem rule_readers_witness :
    incrementalRules (.array [.text ['注'],.text ['注','記']]) =
      suiteRules (.array [.text ['注'],.text ['注','記']]) ∧
    countedRules (.array [.text ['注'],.text ['注','記']]) =
      suiteRules (.array [.text ['注'],.text ['注','記']]) :=
  rule_readers (.array [.text ['注'],.text ['注','記']])

/-- Look up a decoded name. A present null value is distinct from a missing member. -/
def memberValue (name : String) : List (List Char × JsonDatum) → Option JsonDatum
  | [] => none
  | (key,value) :: rest =>
    if key = name.toList then some value else memberValue name rest

/-- Both protocol versions use the same set of envelope fields. -/
def headerName (key : List Char) : Bool :=
  ["protocol","spec","id","request","expected","rules"].contains (String.ofList key)

/-- The six field projections and the result of the extra field check. -/
structure EnvelopeHeader where
  /-- Only a string can name the protocol. -/
  version : Option String
  /-- The JLReq and Unicode revision. -/
  revision : Option String
  /-- The identifier is returned unchanged on success. -/
  identifier : Option String
  /-- The request can be absent or mistyped. -/
  request : Option JsonDatum
  /-- A recorded response can also be explicitly null. -/
  expected : Option JsonDatum
  /-- Keep malformed rule lists until their turn in the diagnostic order. -/
  rules : Option JsonDatum
  /-- Every key must name one of the six fields. -/
  closed : Bool

/-- Keep the three string fields and the original JSON for the other three members. -/
def projectHeader (fields : List (List Char × JsonDatum)) : EnvelopeHeader :=
  { version := memberValue "protocol" fields >>= ruleString,
    revision := memberValue "spec" fields >>= ruleString,
    identifier := memberValue "id" fields >>= ruleString,
    request := memberValue "request" fields,
    expected := memberValue "expected" fields,
    rules := memberValue "rules" fields,
    closed := fields.all (fun field => headerName field.1) }

/-- A lookup on a duplicate-free object returns exactly the value paired with the decoded key. -/
theorem member_exact (name : String) (fields : List (List Char × JsonDatum)) (value : JsonDatum)
    (distinct : (fields.map Prod.fst).Nodup) :
    memberValue name fields = some value ↔ (name.toList,value) ∈ fields := by
  induction fields with
  | nil => simp [memberValue]
  | cons field rest ih =>
    obtain ⟨key,head⟩ := field
    rw [List.map_cons,List.nodup_cons] at distinct
    rw [memberValue,List.mem_cons]
    by_cases hit : key = name.toList
    · subst key
      have absent : (name.toList,value) ∉ rest :=
        fun found => distinct.1 (List.mem_map_of_mem (f := Prod.fst) (a := (name.toList,value)) found)
      simp [absent,eq_comm]
    · simp [hit,Ne.symm hit,ih distinct.2]

/-- A present null value still satisfies the membership condition. -/
private theorem member_exact_witness :
    memberValue "id" [(['i','d'],.null)] = some .null ↔
      (['i','d'],JsonDatum.null) ∈ [(['i','d'],.null)] :=
  member_exact "id" [(['i','d'],.null)] .null (by decide)

/-- Sorting the fields or traversing a hash table preserves every envelope observation. -/
theorem header_order (fields reordered : List (List Char × JsonDatum))
    (distinct : (fields.map Prod.fst).Nodup) (same : fields.Perm reordered) :
    projectHeader fields = projectHeader reordered := by
  have permuted := (same.map Prod.fst).nodup_iff.mp distinct
  have lookup (name : String) : memberValue name fields = memberValue name reordered := by
    apply Option.ext
    intro value
    rw [member_exact name fields value distinct,member_exact name reordered value permuted]
    exact same.mem_iff
  simp only [projectHeader,lookup,same.all_eq]

/-- Reordering the body and identifier does not change the header. -/
private theorem header_order_witness :
    projectHeader [("id".toList,.text ['n']),("request".toList,.object [])] =
      projectHeader [("request".toList,.object []),("id".toList,.text ['n'])] :=
  header_order [("id".toList,.text ['n']),("request".toList,.object [])]
    [("request".toList,.object []),("id".toList,.text ['n'])] (by decide) (List.Perm.swap _ _ _)

/-- A parsed object that passes the duplicate check satisfies the lookup premise. -/
theorem decoded_header (input : List Char) (item : JsonItem) (fields reordered : List (List Char × JsonDatum))
    (parsed : jsonText 127 input = some item) (keys : item.scopes.any repeated = false)
    (object : item.value = .object fields) (same : fields.Perm reordered) :
    (fields.map Prod.fst).Nodup ∧ projectHeader fields = projectHeader reordered := by
  have valid := (json_traversals _ _ _ parsed).2.1.mpr keys
  rw [object,uniqueKeys,Bool.and_eq_true,decide_eq_true_eq] at valid
  have count := (count_bound (fields.map Prod.fst)).2
  rw [List.length_map] at count
  have distinct := count.mp valid.1
  exact ⟨distinct,header_order fields reordered distinct same⟩

/-- An empty object has an empty key set and proceeds to the missing protocol check. -/
private theorem decoded_header_witness :
    (([] : List (List Char × JsonDatum)).map Prod.fst).Nodup ∧ projectHeader [] = projectHeader [] :=
  decoded_header ['{','}'] ⟨.object [],1,[[]],false⟩ [] [] rfl rfl rfl .nil

/-- The Rust branch compares the presence of both metadata fields. -/
def rustMismatch (expected rules : Bool) : Bool :=
  expected != rules

/-- A present body can still fail its type check. -/
def objectBody : Option JsonDatum → Bool
  | some (.object _) => true
  | _ => false

/-- Check the envelope in program order before handing the body to either request reader. -/
def inspectHeader (mismatch : Bool → Bool → Bool) (labels : JsonDatum → Bool)
    (recorded : EnvelopeHeader → JsonDatum → Bool) (h : EnvelopeHeader) : Option Nat :=
  let known := h.version == some paragraphProtocol || h.version == some documentProtocol
  let supported := h.revision == some specRevision
  let identified := decide (0 < (h.identifier.getD "").length)
  if !known then some 1
  else if !supported then some 2
  else if !identified then some 3
  else if !h.request.isSome then some 4
  else if !objectBody h.request then some 5
  else if !h.closed then some 6
  else if mismatch h.expected.isSome h.rules.isSome then some 7
  else match h.rules,h.expected with
  | some names,some answer =>
    if !labels names then some 8
    else if !recorded h answer then some 9
    else none
  | _,_ => none

/-- Only a top-level object has a header. -/
def envelopeIssue (mismatch : Bool → Bool → Bool) (labels : JsonDatum → Bool)
    (recorded : EnvelopeHeader → JsonDatum → Bool) : JsonDatum → Option Nat
  | .object fields => inspectHeader mismatch labels recorded (projectHeader fields)
  | _ => some 0

/-- The ordered observations of a header with both recorded fields optional. -/
def headerChecks (recorded : EnvelopeHeader → JsonDatum → Bool) (h : EnvelopeHeader) : List Bool :=
  [true,[some paragraphProtocol,some documentProtocol].contains h.version,
   h.revision == some specRevision, h.identifier.any (fun value => 0 < value.length),
   h.request.isSome, objectBody h.request, h.closed, h.expected.isSome == h.rules.isSome,
   h.rules.all suiteRules, h.expected.all (recorded h)]

/-- Check object type first and then the version, revision, identifier, body, and metadata. -/
def envelopeChecks (recorded : EnvelopeHeader → JsonDatum → Bool) : JsonDatum → List Bool
  | .object fields => headerChecks recorded (projectHeader fields)
  | _ => [false]

/-- Preserve the exact messages of the engine for the first failed check. -/
def headerMessage : Nat → String
  | 0 => "message must be an object"
  | 1 => "unsupported protocol"
  | 2 => "unsupported specification"
  | 3 => "id must be a non-empty string"
  | 4 => "request is required"
  | 5 => "request must be an object"
  | 6 => "unexpected envelope field"
  | 7 => "expected and rules must occur together"
  | 8 => "invalid suite rules"
  | _ => "invalid expected response"

/-- The extracted branch fires exactly when one of the metadata fields is missing. -/
theorem rust_pair (expected rules : Bool) :
    rustMismatch expected rules = !(expected == rules) := by
  cases expected <;> cases rules <;> decide

/-- Null and an empty array are both present even though neither is a valid recording. -/
private theorem rust_pair_witness :
    rustMismatch true true = !(true == true) :=
  rust_pair true true

/-- Testing the default empty name agrees with requiring a name of positive length. -/
private theorem identifier_guard (identifier : Option String) :
    decide (0 < (identifier.getD "").length) = identifier.any (fun value => 0 < value.length) := by
  cases identifier <;> rfl

/-- A disjunction of the two version comparisons is membership in the supported pair. -/
private theorem version_guard (version : Option String) :
    (version == some paragraphProtocol || version == some documentProtocol) =
      [some paragraphProtocol,some documentProtocol].contains version := by
  rw [Bool.eq_iff_iff]
  simp

/-- Once the first seven conditions pass, metadata presence determines which checks remain. -/
private theorem fields_priority (recorded : EnvelopeHeader → JsonDatum → Bool) (h : EnvelopeHeader) :
    inspectHeader rustMismatch incrementalRules recorded h = earliest (headerChecks recorded h) := by
  simp only [inspectHeader,headerChecks,identifier_guard,version_guard,rust_pair]
  cases [some paragraphProtocol,some documentProtocol].contains h.version
  · rfl
  cases (h.revision == some specRevision)
  · rfl
  cases h.identifier.any (fun value => 0 < value.length)
  · rfl
  cases h.request.isSome
  · rfl
  cases objectBody h.request
  · rfl
  cases h.closed
  · rfl
  cases h.rules with
  | none => cases h.expected <;> rfl
  | some names =>
    cases h.expected with
    | none => rfl
    | some answer =>
      simp only [(rule_readers names).1,Option.all]
      cases suiteRules names <;> cases recorded h answer <;> rfl

/-- A metadata error cannot mask a preceding envelope error. -/
theorem envelope_priority (recorded : EnvelopeHeader → JsonDatum → Bool) (value : JsonDatum) :
    envelopeIssue rustMismatch incrementalRules recorded value =
      earliest (envelopeChecks recorded value) := by
  cases value with
  | object fields => exact fields_priority recorded (projectHeader fields)
  | _ => rfl

/-- An object without a protocol is rejected before any recorded response can be considered. -/
private theorem envelope_priority_witness :
    envelopeIssue rustMismatch incrementalRules (fun _ _ => false) (.object []) =
      earliest (envelopeChecks (fun _ _ => false) (.object [])) :=
  envelope_priority (fun _ _ => false) (.object [])

/-- If there is no first failure, every test passes. -/
private theorem no_failure (tests : List Bool) :
    earliest tests = none ↔ tests.all id = true := by
  induction tests with
  | nil => simp [earliest]
  | cons t ts ih => cases t <;> simp [earliest,ih]

/-- A valid body is a present object with its original fields. -/
private theorem valid_body (body : Option JsonDatum) :
    (body.isSome = true ∧ objectBody body = true) ↔ ∃ fields, body = some (.object fields) := by
  cases body with
  | none => simp
  | some value => cases value <;> simp [objectBody]

/-- A recorded response needs both fields and must satisfy both predicates. -/
private theorem valid_recording (rules expected : Option JsonDatum) (recorded : JsonDatum → Bool) :
    (expected.isSome = rules.isSome ∧ rules.all suiteRules = true ∧ expected.all recorded = true) ↔
      ((expected = none ∧ rules = none) ∨
        ∃ answer names, expected = some answer ∧ rules = some names ∧
          suiteRules names = true ∧ recorded answer = true) := by
  cases expected <;> cases rules <;> simp [Option.all]

/-- Only an accepted identity, an object body, and optional valid metadata can reach layout. -/
theorem accepted_header (recorded : EnvelopeHeader → JsonDatum → Bool) (h : EnvelopeHeader) :
    inspectHeader rustMismatch incrementalRules recorded h = none ↔
      (∃ v name, acceptIdentity h.version h.revision h.identifier = some (v,name)) ∧
      (∃ fields, h.request = some (.object fields)) ∧ h.closed = true ∧
      ((h.expected = none ∧ h.rules = none) ∨
        ∃ answer names, h.expected = some answer ∧ h.rules = some names ∧
          suiteRules names = true ∧ recorded h answer = true) := by
  rw [fields_priority,no_failure,← valid_body,← valid_recording]
  cases version : h.version <;> simp [headerChecks,identity_exact,Option.any_eq_true,version,and_assoc]

/-- A document with a nonempty identifier, an object body and no recorded response. -/
private def plainDocument : EnvelopeHeader :=
  ⟨some documentProtocol,some specRevision,some "文",some (.object []),none,none,true⟩

/-- Missing metadata skips the recorded response check even when it would reject every value. -/
private theorem accepted_header_witness :
    inspectHeader rustMismatch incrementalRules (fun _ _ => false) plainDocument = none ↔
      (∃ v name, acceptIdentity plainDocument.version plainDocument.revision plainDocument.identifier = some (v,name)) ∧
      (∃ fields, plainDocument.request = some (.object fields)) ∧ plainDocument.closed = true ∧
      ((plainDocument.expected = none ∧ plainDocument.rules = none) ∨
        ∃ answer names, plainDocument.expected = some answer ∧ plainDocument.rules = some names ∧
          suiteRules names = true ∧ false = true) :=
  accepted_header (fun _ _ => false) plainDocument

/-- The renamed Haskell guard requires equal presence before selecting a suite case. -/
def haskellMismatch (expected rules : Bool) : Bool :=
  !(expected == rules)

/-- Failure of the Haskell assertion agrees with the Rust rejection branch. -/
theorem haskell_pair (expected rules : Bool) :
    haskellMismatch expected rules = rustMismatch expected rules := by
  cases expected <;> cases rules <;> decide

/-- A lone rules member reaches the same error in both readers. -/
private theorem haskell_pair_witness :
    haskellMismatch false true = rustMismatch false true :=
  haskell_pair false true

/-- The set cardinality check and the paired case select the first failing condition. -/
theorem haskell_envelope (recorded : EnvelopeHeader → JsonDatum → Bool) (value : JsonDatum) :
    envelopeIssue haskellMismatch countedRules recorded value =
      earliest (envelopeChecks recorded value) := by
  have pair : haskellMismatch = rustMismatch := funext fun expected => funext (haskell_pair expected)
  have names : countedRules = incrementalRules :=
    funext fun labels => (rule_readers labels).2.trans (rule_readers labels).1.symm
  rw [pair,names,envelope_priority]

/-- An object with metadata alone cannot bypass the initial identity check. -/
private theorem haskell_envelope_witness :
    envelopeIssue haskellMismatch countedRules (fun _ _ => true) (.object [("expected".toList,.null)]) =
      earliest (envelopeChecks (fun _ _ => true) (.object [("expected".toList,.null)])) :=
  haskell_envelope (fun _ _ => true) (.object [("expected".toList,.null)])

/-- The data retained from the most recent line in one sequence of recorded notes. -/
structure NotePart where
  /-- Document block identifier. -/
  name : String
  /-- Source block and byte offset. -/
  anchor : String × Nat
  /-- End of the source byte range. -/
  stop : Nat
  /-- Current page and column. -/
  address : Nat × Nat
  /-- Destination of a continuation on another page or column. -/
  next : Option (Nat × Nat)

/-- Names and source positions seen in the preceding rows. -/
structure NoteSources where
  /-- Names previously used by body rows. -/
  body : List String
  /-- Names used by either kind of note sequence. -/
  notes : List String
  /-- Earlier body cluster starts. -/
  marks : List (String × Nat)

/-- Consecutive fragments must share the mark, touch in the source and agree on both links. -/
def recordedContinuation (last part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) : Bool :=
  let moved := last.address != part.address
  last.anchor == part.anchor && last.stop == start &&
    last.next == (if moved then some part.address else none) &&
    previous == (if moved then some last.address else none)

/-- Start a fresh note only at byte zero with an earlier body mark and no incoming link. -/
def firstNoteLine (part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) (seen : NoteSources) : Bool :=
  start == 0 && previous.isNone && !seen.body.contains part.name &&
    !seen.notes.contains part.name && seen.marks.contains part.anchor

/-- Intervening footnote rows leave the pending endnote link intact. -/
def checkNoteLink (isEndnote : Bool) (endnote margin : Option NotePart)
    (part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) (seen : NoteSources) : Bool :=
  let prior := if isEndnote then endnote else margin
  match prior with
  | some last =>
    if last.name == part.name then recordedContinuation last part start previous
    else last.next.isNone && firstNoteLine part start previous seen
  | none => firstNoteLine part start previous seen

/-- The address comparison requires reciprocal links exactly at a change of column or page. -/
theorem note_continuation (last part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) :
    recordedContinuation last part start previous = true ↔
      last.anchor = part.anchor ∧ last.stop = start ∧ last.next = link last.address part.address ∧
        previous = link part.address last.address := by
  by_cases same : last.address = part.address
  · simp [recordedContinuation,link,same,and_assoc]
  · simp [recordedContinuation,link,same,Ne.symm same,and_assoc]

/-- Endnotes and marginal notes have separate predecessors but share the same link policy. -/
theorem note_channels (endnote margin : Option NotePart) (part : NotePart)
    (start : Nat) (previous : Option (Nat × Nat)) (seen : NoteSources) :
    checkNoteLink true endnote margin part start previous seen =
      checkNoteLink true endnote none part start previous seen ∧
    checkNoteLink false endnote margin part start previous seen =
      checkNoteLink false none margin part start previous seen ∧
    checkNoteLink true endnote margin part start previous seen =
      checkNoteLink false margin endnote part start previous seen := by
  exact ⟨rfl,rfl,rfl⟩

/-- An earlier note of a different name must be closed before a fresh identifier can start. -/
theorem note_origin (prior : Option NotePart) (part : NotePart) (start : Nat)
    (previous : Option (Nat × Nat)) (seen : NoteSources)
    (different : prior.map NotePart.name ≠ some part.name) :
    checkNoteLink true prior none part start previous seen = true ↔
      prior.bind NotePart.next = none ∧ start = 0 ∧ previous = none ∧
        part.name ∉ seen.body ∧ part.name ∉ seen.notes ∧ part.anchor ∈ seen.marks := by
  cases prior with
  | none => simp [checkNoteLink,firstNoteLine,and_assoc]
  | some last =>
    have other : last.name ≠ part.name := by simpa using different
    simp [checkNoteLink,firstNoteLine,other,and_assoc]

/-- The first piece of an endnote that crosses into column one. -/
private def trailingEndnote : NotePart := ⟨"n",("p",0),3,(1,0),some (1,1)⟩

/-- The continuation of the endnote after a footnote at the bottom of column zero. -/
private def leadingEndnote : NotePart := ⟨"n",("p",0),6,(1,1),none⟩

/-- The intervening footnote has already ended. -/
private def bottomFootnote : NotePart := ⟨"f",("p",0),3,(1,0),none⟩

/-- A paragraph with a single valid anchor. -/
private def markedParagraph : NoteSources := ⟨["p"],[],[("p",0)]⟩

/-- A split after one UTF-8 character produces both addresses. -/
private theorem note_continuation_witness :
    recordedContinuation trailingEndnote leadingEndnote 3 (some (1,0)) = true ↔
      trailingEndnote.anchor = leadingEndnote.anchor ∧ trailingEndnote.stop = 3 ∧
      trailingEndnote.next = link trailingEndnote.address leadingEndnote.address ∧
      some (1,0) = link leadingEndnote.address trailingEndnote.address :=
  note_continuation trailingEndnote leadingEndnote 3 (some (1,0))

/-- Interleaving two kinds of notes does not change the predecessor of either. -/
private theorem note_channels_witness :
    checkNoteLink true (some trailingEndnote) (some bottomFootnote) leadingEndnote 3 (some (1,0)) markedParagraph =
      checkNoteLink true (some trailingEndnote) none leadingEndnote 3 (some (1,0)) markedParagraph ∧
    checkNoteLink false (some trailingEndnote) (some bottomFootnote) leadingEndnote 3 (some (1,0)) markedParagraph =
      checkNoteLink false none (some bottomFootnote) leadingEndnote 3 (some (1,0)) markedParagraph ∧
    checkNoteLink true (some trailingEndnote) (some bottomFootnote) leadingEndnote 3 (some (1,0)) markedParagraph =
      checkNoteLink false (some bottomFootnote) (some trailingEndnote) leadingEndnote 3 (some (1,0)) markedParagraph :=
  note_channels (some trailingEndnote) (some bottomFootnote) leadingEndnote 3 (some (1,0)) markedParagraph

/-- The endnote starts on the first cluster of a body paragraph. -/
private theorem note_origin_witness :
    checkNoteLink true none none trailingEndnote 0 none markedParagraph = true ↔
      (none : Option NotePart).bind NotePart.next = none ∧ (0 : Nat) = 0 ∧
      (none : Option (Nat × Nat)) = none ∧ trailingEndnote.name ∉ markedParagraph.body ∧
        trailingEndnote.name ∉ markedParagraph.notes ∧ trailingEndnote.anchor ∈ markedParagraph.marks :=
  note_origin none trailingEndnote 0 none markedParagraph (by simp)

/-- Read either optional length on a paginated text line. -/
def recordedLength : Option JsonDatum → Bool
  | none => true
  | some (.number value) => (positiveUnit (some value)).isSome
  | _ => false

/-- Only absence or a positive signed 32-bit integer passes the recorded length check. -/
theorem recorded_length (field : Option JsonDatum) :
    recordedLength field = true ↔ field = none ∨
      ∃ n : Int, field = some (.number n) ∧ 0 < n ∧ n ≤ 2147483647 := by
  cases field with
  | none => simp [recordedLength]
  | some item =>
    cases item <;> simp [recordedLength, positiveUnit]
    split <;> simp <;> omega

/-- Three units of ruby space are present on the first line. -/
private theorem recorded_length_witness :
    recordedLength (some (.number 3)) = true ↔ some (JsonDatum.number 3) = none ∨
      ∃ n : Int, some (JsonDatum.number 3) = some (.number n) ∧ 0 < n ∧ n ≤ 2147483647 :=
  recorded_length (some (.number 3))

/-- Track the kind of the last margin note through every change of page or column. -/
def recordedMargins (previous : Option Bool) : List Bool → Bool
  | [] => true
  | kind :: rest =>
    if previous.any (fun seen => seen != kind) then false
    else recordedMargins (some kind) rest

/-- Every later margin note uses the same kind as the first one. -/
theorem margin_notes (placed : Bool) (rest : List Bool) :
    recordedMargins none (placed :: rest) = true ↔ rest ⊆ [placed] := by
  suffices recordedMargins (some placed) rest = true ↔ ∀ kind ∈ rest, kind = placed by
    simpa [recordedMargins, List.subset_def] using this
  induction rest with
  | nil => simp [recordedMargins]
  | cons kind rest ih =>
    by_cases h : kind = placed
    · subst kind
      simpa [recordedMargins] using ih
    · simp [recordedMargins, h, Ne.symm h]

/-- Two sidenote lines followed by a footnote violate the rule. -/
private theorem margin_notes_witness :
    recordedMargins none [true, true, false] = true ↔
      [true, false] ⊆ [true] :=
  margin_notes true [true, false]

/-- Check the outer coordinate before deciding whether this line carries a separator. -/
def recordedSideEdge (limit left depth : Nat) : Bool :=
  if depth == 0 then false else decide (left + depth ≤ limit)

/-- Every sidenote line has positive depth and fits within the coordinate limit. -/
theorem sidenote_edge (limit left depth : Nat) :
    recordedSideEdge limit left depth = true ↔ 0 < depth ∧ left + depth ≤ limit := by
  unfold recordedSideEdge
  split <;> simp_all <;> omega

/-- A continuation can reach the last coordinate exactly. -/
private theorem sidenote_edge_witness :
    recordedSideEdge 2147483647 2147483641 6 = true ↔
      0 < 6 ∧ 2147483641 + 6 ≤ 2147483647 :=
  sidenote_edge 2147483647 2147483641 6

/-- Select a strictly later physical column whose first row follows the previous range. -/
def occupiedColumn (previous : Option Nat) (index cursor start : Nat) : Bool :=
  !(previous.any (fun prior => decide (prior ≥ index)) || start != cursor)

/-- Read the occupied columns of one page in the order printed in the response. -/
def recordedColumns (previous : Option Nat) (cursor stop : Nat) :
    List (Nat × Nat × Nat) → Bool
  | [] => cursor == stop
  | (index, start, finish) :: tail =>
    occupiedColumn previous index cursor start && decide (start < finish) &&
      recordedColumns (some index) finish stop tail

/-- Consecutive nonempty ranges exhaust exactly the interval of rows on this page. -/
def rowsPartition (cursor stop : Nat) : List (Nat × Nat) → Prop
  | [] => cursor = stop
  | (start, finish) :: tail => start = cursor ∧ start < finish ∧ rowsPartition finish stop tail

/-- Test the column index against the count supplied by a valid request. -/
def insidePage (count index : Nat) : Bool := !decide (index ≥ count)

/-- Include the previous column when reading the suffix of a page. -/
private theorem column_suffix (previous : Option Nat) (cursor stop : Nat)
    (columns : List (Nat × Nat × Nat)) :
    recordedColumns previous cursor stop columns = true ↔
      (previous.toList ++ columns.map Prod.fst).Pairwise (· < ·) ∧
        rowsPartition cursor stop (columns.map Prod.snd) := by
  induction columns generalizing previous cursor with
  | nil => cases previous <;> simp [recordedColumns, rowsPartition]
  | cons head tail ih =>
    obtain ⟨index, start, finish⟩ := head
    cases previous <;>
      simp [recordedColumns, occupiedColumn, ih, rowsPartition, List.pairwise_cons] <;> grind

/-- Empty columns may be absent, while every row belongs to one occupied interval. -/
theorem occupied_columns (cursor stop : Nat) (columns : List (Nat × Nat × Nat)) :
    recordedColumns none cursor stop columns = true ↔
      (columns.map Prod.fst).Pairwise (· < ·) ∧ rowsPartition cursor stop (columns.map Prod.snd) := by
  simpa using column_suffix none cursor stop columns

/-- The last physical column is one less than the declared count. -/
theorem column_capacity (count index : Nat) :
    insidePage count index = true ↔ index < count := by
  simp [insidePage]

/-- The first and third columns have one line each. -/
private theorem occupied_columns_witness :
    recordedColumns none 0 2 [(0,0,1),(2,1,2)] = true ↔
      ([0,2] : List Nat).Pairwise (· < ·) ∧
        rowsPartition 0 2 [(0,1),(1,2)] :=
  occupied_columns 0 2 [(0,0,1),(2,1,2)]

/-- The third column fits on a three-column page. -/
private theorem column_capacity_witness :
    insidePage 3 2 = true ↔ 2 < 3 :=
  column_capacity 3 2

/-- The typed OCaml comparison rejects unequal membership in the envelope name list. -/
def ocamlMismatch (expected rules : Bool) : Bool :=
  expected != rules

/-- OCaml and Rust reject the same two ways to provide only one metadata field. -/
theorem ocaml_pair (expected rules : Bool) :
    ocamlMismatch expected rules = rustMismatch expected rules := by
  cases expected <;> cases rules <;> decide

/-- A lone rules member reaches the same error in both readers. -/
private theorem ocaml_pair_witness :
    ocamlMismatch false true = rustMismatch false true :=
  ocaml_pair false true

/-- The distinct label count and the paired metadata check preserve diagnostic order. -/
theorem ocaml_envelope (recorded : EnvelopeHeader → JsonDatum → Bool) (value : JsonDatum) :
    envelopeIssue ocamlMismatch countedRules recorded value =
      earliest (envelopeChecks recorded value) := by
  have pair : ocamlMismatch = rustMismatch := funext fun expected => funext (ocaml_pair expected)
  have names : countedRules = incrementalRules :=
    funext fun labels => (rule_readers labels).2.trans (rule_readers labels).1.symm
  rw [pair,names,envelope_priority]

/-- An object with metadata alone cannot bypass the initial identity check. -/
private theorem ocaml_envelope_witness :
    envelopeIssue ocamlMismatch countedRules (fun _ _ => true) (.object [("expected".toList,.null)]) =
      earliest (envelopeChecks (fun _ _ => true) (.object [("expected".toList,.null)])) :=
  ocaml_envelope (fun _ _ => true) (.object [("expected".toList,.null)])

/-- The expanded Racket guard requires equal presence before selecting a suite case. -/
def racketMismatch (expected rules : Bool) : Bool :=
  !(expected == rules)

/-- Failure of the Racket assertion agrees with the Rust rejection branch. -/
theorem racket_pair (expected rules : Bool) :
    racketMismatch expected rules = rustMismatch expected rules := by
  cases expected <;> cases rules <;> decide

/-- A lone rules member reaches the same error in both readers. -/
private theorem racket_pair_witness :
    racketMismatch false true = rustMismatch false true :=
  racket_pair false true

/-- The table of seen labels and the presence check select the first failing condition. -/
theorem racket_envelope (recorded : EnvelopeHeader → JsonDatum → Bool) (value : JsonDatum) :
    envelopeIssue racketMismatch incrementalRules recorded value =
      earliest (envelopeChecks recorded value) := by
  have pair : racketMismatch = rustMismatch := funext fun expected => funext (racket_pair expected)
  rw [pair,envelope_priority]

/-- An object with metadata alone cannot bypass the initial identity check. -/
private theorem racket_envelope_witness :
    envelopeIssue racketMismatch incrementalRules (fun _ _ => true) (.object [("expected".toList,.null)]) =
      earliest (envelopeChecks (fun _ _ => true) (.object [("expected".toList,.null)])) :=
  racket_envelope (fun _ _ => true) (.object [("expected".toList,.null)])

/-- Paragraph results depend only on the answer.
A document result also depends on the grid in the original request. -/
abbrev RecordedCheck := (JsonDatum → Bool) × (JsonDatum → JsonDatum → Bool)

/-- The body reader receives the physical line number, version, identifier and original request. -/
abbrev RequestContent := Nat → String → String → JsonDatum → String ⊕ String

/-- Rust rejects a failure of either validator guarded by the corresponding protocol. -/
def rustRecording (checks : RecordedCheck) (h : EnvelopeHeader) (answer : JsonDatum) : Bool :=
  !((h.version == some paragraphProtocol && !checks.1 answer) ||
    (h.version == some documentProtocol && !checks.2 (h.request.getD .null) answer))

/-- Haskell and OCaml test the paragraph version before selecting the document validator. -/
def recordedCase (checks : RecordedCheck) (h : EnvelopeHeader) (answer : JsonDatum) : Bool :=
  if h.version == some paragraphProtocol then checks.1 answer
  else checks.2 (h.request.getD .null) answer

/-- Racket tests the document version first. -/
def racketRecording (checks : RecordedCheck) (h : EnvelopeHeader) (answer : JsonDatum) : Bool :=
  if h.version == some documentProtocol then checks.2 (h.request.getD .null) answer
  else checks.1 answer

/-- Add the physical line number to the first failure. -/
def lineReason (line : Nat) (reason : String) : String :=
  "line " ++ toString line ++ ": " ++ reason

/-- Stop at a header error or pass the original fields to the request reader. -/
def requestAnswer (issue : JsonDatum → Option Nat) (next : RequestContent) : JsonContent := fun line value =>
  match issue value with
  | some index => .inl ("line " ++ toString line ++ ": " ++ headerMessage index)
  | none =>
    let h := projectHeader (match value with | .object fields => fields | _ => [])
    next line (h.version.getD "") (h.identifier.getD "") (h.request.getD .null)

/-- Use the ordered list of protocol requirements as the reference for routing. -/
def requestSpec (checks : RecordedCheck) (next : RequestContent) : JsonContent :=
  requestAnswer (fun value => earliest (envelopeChecks (recordedCase checks) value)) next

/-- Rust inserts each rule name and checks either guarded failure. -/
def rustRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue rustMismatch incrementalRules (rustRecording checks))

/-- Haskell counts the set of names and checks the paragraph version first. -/
def haskellRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue haskellMismatch countedRules (recordedCase checks))

/-- OCaml compares the distinct count after checking membership in the key list. -/
def ocamlRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue ocamlMismatch countedRules (recordedCase checks))

/-- Racket inserts each label and chooses the document validator by its version flag. -/
def racketRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue racketMismatch incrementalRules (racketRecording checks))

/-- The ordering of the version tests can matter only outside the supported versions.
The version check stops the reader before it reaches a recorded response in that case. -/
private theorem routing_priority (checks : RecordedCheck) (value : JsonDatum) :
    earliest (envelopeChecks (rustRecording checks) value) =
      earliest (envelopeChecks (recordedCase checks) value) ∧
    earliest (envelopeChecks (racketRecording checks) value) =
      earliest (envelopeChecks (recordedCase checks) value) := by
  cases value with
  | object fields =>
    simp only [envelopeChecks]
    generalize projectHeader fields = h
    by_cases valid : [some paragraphProtocol, some documentProtocol].contains h.version = true
    · have distinct : paragraphProtocol ≠ documentProtocol := by decide
      have same : rustRecording checks h = recordedCase checks h ∧
          racketRecording checks h = recordedCase checks h := by
        simp at valid
        rcases valid with p | p <;> constructor <;> funext answer <;>
          simp [rustRecording,recordedCase,racketRecording,p,distinct,Ne.symm distinct]
      simp only [headerChecks,same.1,same.2,and_self]
    · simp only [headerChecks,Bool.eq_false_iff.mpr valid,earliest,and_self]
  | _ => exact ⟨rfl,rfl⟩

/-- The four header handlers preserve errors and dispatch with common validators and body readers. -/
theorem request_answers (checks : RecordedCheck) (next : RequestContent) :
    rustRequest checks next = requestSpec checks next ∧
    haskellRequest checks next = requestSpec checks next ∧
    ocamlRequest checks next = requestSpec checks next ∧
    racketRequest checks next = requestSpec checks next := by
  have rust := funext fun value => (envelope_priority (rustRecording checks) value).trans
    (routing_priority checks value).1
  have hs := funext (haskell_envelope (recordedCase checks))
  have ml := funext (ocaml_envelope (recordedCase checks))
  have rk := funext fun value => (racket_envelope (racketRecording checks) value).trans
    (routing_priority checks value).2
  unfold rustRequest haskellRequest ocamlRequest racketRequest requestSpec
  rw [rust,hs,ml,rk]
  exact ⟨rfl,rfl,rfl,rfl⟩

/-- A header failure emits only the first reason, prefixed by the physical line number. -/
theorem request_diagnostic (checks : RecordedCheck) (value : JsonDatum) (line index : Nat)
    (failed : earliest (envelopeChecks (recordedCase checks) value) = some index) (next : RequestContent) :
    requestSpec checks next line value = .inl (lineReason line (headerMessage index)) := by
  simp only [requestSpec,requestAnswer,failed,lineReason]

/-- Every successful dispatch preserves the accepted protocol, identifier and object, without defaults. -/
theorem request_success (checks : RecordedCheck) (fields : List (List Char × JsonDatum))
    (accepted : earliest (envelopeChecks (recordedCase checks) (.object fields)) = none) :
    ∃ version name body, (projectHeader fields).version = some version ∧
      (version = paragraphProtocol ∨ version = documentProtocol) ∧
      (projectHeader fields).identifier = some name ∧ 0 < name.length ∧
      (projectHeader fields).request = some (.object body) ∧
      ∀ (next : RequestContent) (line : Nat),
        requestSpec checks next line (.object fields) = next line version name (.object body) := by
  have valid := (envelope_priority (recordedCase checks) (.object fields)).trans accepted
  obtain ⟨⟨version,name,identity⟩,⟨body,request⟩,_,_⟩ :=
    (accepted_header (recordedCase checks) (projectHeader fields)).mp valid
  obtain ⟨versionEq,supported,_,nameEq,nonempty⟩ := (identity_exact _ _ _ _ _).mp identity
  refine ⟨version,name,body,versionEq,supported,nameEq,nonempty,request,?_⟩
  intro next line
  simp only [requestSpec,requestAnswer,accepted,versionEq,nameEq,request,Option.getD_some]

/-- A paragraph check that accepts only objects and a document check that accepts only null. -/
private def disjointChecks : RecordedCheck :=
  (fun v => objectBody (some v),fun _ v => match v with | .null => true | _ => false)

/-- Preserve the identifier in the result of a successful handoff. -/
private def keepName : RequestContent := fun _ _ name _ => .inr name

/-- A document header with a nonempty identifier and an object for the next reader. -/
private def originalFields : List (List Char × JsonDatum) :=
  [("protocol".toList,.text documentProtocol.toList),("spec".toList,.text specRevision.toList),
   ("id".toList,.text "文".toList),("request".toList,.object [])]

/-- The recorded checks can distinguish the two versions. -/
private theorem request_answers_witness :
    rustRequest disjointChecks keepName = requestSpec disjointChecks keepName ∧
    haskellRequest disjointChecks keepName = requestSpec disjointChecks keepName ∧
    ocamlRequest disjointChecks keepName = requestSpec disjointChecks keepName ∧
    racketRequest disjointChecks keepName = requestSpec disjointChecks keepName :=
  request_answers disjointChecks keepName

/-- A number at the top level fails before any version test. -/
private theorem request_diagnostic_witness :
    requestSpec disjointChecks keepName 3 (.number 1) = .inl (lineReason 3 (headerMessage 0)) :=
  request_diagnostic disjointChecks (.number 1) 3 0 rfl keepName

/-- The handoff preserves the fields of an ordinary document request. -/
private theorem request_success_witness :
    ∃ version name body, (projectHeader originalFields).version = some version ∧
      (version = paragraphProtocol ∨ version = documentProtocol) ∧
      (projectHeader originalFields).identifier = some name ∧ 0 < name.length ∧
      (projectHeader originalFields).request = some (.object body) ∧
      ∀ (next : RequestContent) (line : Nat),
        requestSpec disjointChecks next line (.object originalFields) = next line version name (.object body) :=
  request_success disjointChecks originalFields (by decide)

/-- All six pairs agree through the request header, for arbitrary partitions and common downstream checks. -/
theorem header_delivery_pairs (checks : RecordedCheck) (next : RequestContent) (r h o k : List (List UInt8))
    (hs : r.flatten = h.flatten) (ml : r.flatten = o.flatten) (rk : r.flatten = k.flatten) :
    rustMessages (rustTree (rustRequest checks next)) r = haskellMessages (haskellTree (haskellRequest checks next)) h ∧
    rustMessages (rustTree (rustRequest checks next)) r = ocamlMessages (ocamlTree (ocamlRequest checks next)) o ∧
    rustMessages (rustTree (rustRequest checks next)) r = racketMessages (racketTree (racketRequest checks next)) k ∧
    haskellMessages (haskellTree (haskellRequest checks next)) h = ocamlMessages (ocamlTree (ocamlRequest checks next)) o ∧
    haskellMessages (haskellTree (haskellRequest checks next)) h = racketMessages (racketTree (racketRequest checks next)) k ∧
    ocamlMessages (ocamlTree (ocamlRequest checks next)) o = racketMessages (racketTree (racketRequest checks next)) k := by
  obtain ⟨rust,hsRequest,mlRequest,rkRequest⟩ := request_answers checks next
  rw [rust,hsRequest,mlRequest,rkRequest]
  exact json_delivery_pairs (requestSpec checks next) r h o k hs ml rk

/-- One complete document header followed by a line feed. -/
private def headerBytes : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/2\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"文\",\"request\":{}}\n".toUTF8.data.toList

/-- The second line lacks its protocol and stops the stream before the invalid byte. -/
private theorem header_delivery_pairs_witness :
    rustMessages (rustTree (rustRequest disjointChecks keepName)) [headerBytes,[123,125,10,255]] =
      haskellMessages (haskellTree (haskellRequest disjointChecks keepName)) [headerBytes,[123],[125,10,255]] ∧
    rustMessages (rustTree (rustRequest disjointChecks keepName)) [headerBytes,[123,125,10,255]] =
      ocamlMessages (ocamlTree (ocamlRequest disjointChecks keepName)) [headerBytes,[123,125],[10,255]] ∧
    rustMessages (rustTree (rustRequest disjointChecks keepName)) [headerBytes,[123,125,10,255]] =
      racketMessages (racketTree (racketRequest disjointChecks keepName)) [headerBytes,[123,125,10],[255]] ∧
    haskellMessages (haskellTree (haskellRequest disjointChecks keepName)) [headerBytes,[123],[125,10,255]] =
      ocamlMessages (ocamlTree (ocamlRequest disjointChecks keepName)) [headerBytes,[123,125],[10,255]] ∧
    haskellMessages (haskellTree (haskellRequest disjointChecks keepName)) [headerBytes,[123],[125,10,255]] =
      racketMessages (racketTree (racketRequest disjointChecks keepName)) [headerBytes,[123,125,10],[255]] ∧
    ocamlMessages (ocamlTree (ocamlRequest disjointChecks keepName)) [headerBytes,[123,125],[10,255]] =
      racketMessages (racketTree (racketRequest disjointChecks keepName)) [headerBytes,[123,125,10],[255]] :=
  header_delivery_pairs disjointChecks keepName [headerBytes,[123,125,10,255]]
    [headerBytes,[123],[125,10,255]] [headerBytes,[123,125],[10,255]]
    [headerBytes,[123,125,10],[255]] rfl rfl rfl

/-- If a dispatch writes nothing, it started without replies and both handlers took the same branch. -/
private theorem silent_dispatch (initial actual : Handler) (s : Reader)
    (preserves : ∀ n cs e, initial n cs = .inl e → actual n cs = .inl e)
    (silent : (dispatch initial s).replies = []) :
    s.replies = [] ∧ dispatch actual s = dispatch initial s := by
  simp only [dispatch] at silent ⊢
  cases decoded : decode ⟨s.bytes.reverse.toArray⟩ with
  | none => simp_all [stop]
  | some chars =>
    by_cases skip : blank s.bytes.reverse = true
    · simp_all
    by_cases limit : s.messages = 0
    · simp_all [stop]
    cases outcome : initial s.number chars with
    | inl failure =>
      have same := preserves _ _ _ outcome
      simp_all
    | inr reply => simp_all

/-- Byte limits and pending data depend only on the previous state until delivery succeeds. -/
private theorem silent_step (initial actual : Handler) (s : Reader) (b : UInt8)
    (preserves : ∀ n cs e, initial n cs = .inl e → actual n cs = .inl e)
    (silent : (byteStep initial s b).replies = []) :
    s.replies = [] ∧ byteStep actual s b = byteStep initial s b := by
  unfold byteStep at silent ⊢
  by_cases error : s.error.isSome = true
  · simp_all
  by_cases full : s.stream = 0
  · simp_all [stop]
  by_cases lf : b = 10
  · simp only [error,full,lf,↓reduceIte] at silent ⊢
    exact silent_dispatch initial actual { s with stream := s.stream - 1 } preserves silent
  by_cases long : s.bytes.length = 1048576 <;> simp_all [stop]

/-- Work back from the end of the byte list, where no successful response has been emitted. -/
private theorem silent_feed (initial actual : Handler) (s : Reader) (input : List UInt8)
    (preserves : ∀ n cs e, initial n cs = .inl e → actual n cs = .inl e)
    (silent : (feed initial s input).replies = []) :
    s.replies = [] ∧ feed actual s input = feed initial s input := by
  induction input generalizing s with
  | nil => exact ⟨silent,rfl⟩
  | cons b more ih =>
    obtain ⟨empty,same⟩ := ih (byteStep initial s b) silent
    obtain ⟨before,first⟩ := silent_step initial actual s b preserves empty
    exact ⟨before,by simpa only [feed,List.foldl_cons,first] using same⟩

/-- The final partial record has the same guarantee as a record terminated by LF. -/
private theorem silent_close (initial actual : Handler) (s : Reader)
    (preserves : ∀ n cs e, initial n cs = .inl e → actual n cs = .inl e)
    (silent : (close initial s).1 = []) :
    s.replies = [] ∧ close actual s = close initial s := by
  unfold close at silent ⊢
  split at silent
  · next h => cases state : s.error <;> simp_all
  · next h =>
    have empty : (dispatch initial s).replies = [] := by
      cases state : (dispatch initial s).error <;> simp_all
    obtain ⟨prior,same⟩ := silent_dispatch initial actual s preserves empty
    exact ⟨prior,by simp only [h,same]⟩

/-- Handlers that preserve all initial failures agree on every stream without an initial success. -/
theorem failure_prefix (initial actual : Handler) (chunks : List (List UInt8))
    (preserves : ∀ number chars error, initial number chars = .inl error → actual number chars = .inl error)
    (silent : (readStream initial chunks).1 = []) :
    readStream actual chunks = readStream initial chunks := by
  unfold readStream at silent ⊢
  rw [read_chunks] at silent
  rw [read_chunks,read_chunks]
  obtain ⟨empty,same⟩ := silent_close initial actual _ preserves silent
  rw [(silent_feed initial actual _ _ preserves empty).2,same]

/-- Mark every handoff to a recorded response or body check with one reply.
Even a bad recording reaches the marker if the rule list passes. -/
def headerProbe : JsonContent := fun line input =>
  match earliest (envelopeChecks (fun _ _ => true) input) with
  | some code => .inl (lineReason line (headerMessage code))
  | none => .inr "accepted"

/-- The marker is emitted exactly for a well-formed header before inspecting any recorded answer. -/
theorem probe_success (line : Nat) (value : JsonDatum) :
    (headerProbe line value).isRight = true ↔
      ∃ fields, value = .object fields ∧
        inspectHeader rustMismatch incrementalRules (fun _ _ => true) (projectHeader fields) = none := by
  simp only [headerProbe,← envelope_priority]
  cases value with
  | object fields =>
    simp only [envelopeIssue]
    cases result : inspectHeader rustMismatch incrementalRules (fun _ _ => true) (projectHeader fields) <;> simp_all
  | _ => simp [envelopeIssue]

/-- The last check cannot change a rejection by an earlier guard. -/
private theorem earlier_guard (recorded : EnvelopeHeader → JsonDatum → Bool)
    (value : JsonDatum) (index : Nat)
    (failed : earliest (envelopeChecks (fun _ _ => true) value) = some index) :
    earliest (envelopeChecks recorded value) = some index := by
  rw [← envelope_priority] at failed ⊢
  cases value with
  | object fields =>
    simp only [envelopeIssue,inspectHeader] at failed ⊢
    grind (splits := 14)
  | _ => exact failed

/-- On a rejected header the reference handler returns the same diagnostic as the marker run. -/
private theorem early_header (checks : RecordedCheck) (next : RequestContent)
    (line : Nat) (value : JsonDatum) (error : String)
    (failed : headerProbe line value = .inl error) :
    requestSpec checks next line value = .inl error := by
  unfold headerProbe at failed
  split at failed
  · next index rejected =>
    exact (request_diagnostic checks value line index (earlier_guard _ _ _ rejected) next).trans failed
  · contradiction

/-- Parser failures and rejected headers are the same before or after supplying downstream code. -/
private theorem early_json (checks : RecordedCheck) (next : RequestContent)
    (line : Nat) (chars : List Char) (error : String)
    (failed : jsonResponse headerProbe line chars = .inl error) :
    jsonResponse (requestSpec checks next) line chars = .inl error := by
  unfold jsonResponse at failed ⊢
  split at failed
  · exact failed
  · simp only [jsonLine] at failed ⊢
    split at failed
    · exact early_header checks next _ _ _ failed
    all_goals exact failed

/-- Run the same byte limits, UTF-8 check, message quota and JSON grammar with the marker handler. -/
def probeStream (chunks : List (List UInt8)) : Transcript :=
  readStream (send (jsonResponse headerProbe)) chunks

/-- No successful marker means neither validator nor layout code can affect the transcript. -/
theorem header_independence (checks : RecordedCheck) (next : RequestContent)
    (chunks : List (List UInt8)) (early : (probeStream chunks).1 = []) :
    readStream (send (jsonResponse (requestSpec checks next))) chunks = probeStream chunks := by
  refine failure_prefix _ _ chunks ?_ early
  intro line chars error failed
  unfold send at failed ⊢
  split at failed
  · next message rejected => rw [early_json checks next _ _ _ rejected]; exact failed
  · contradiction

/-- A valid header can carry a request even when the body will be rejected later. -/
private theorem probe_success_witness :
    (headerProbe 1 (.object originalFields)).isRight = true ↔
      ∃ fields, JsonDatum.object originalFields = .object fields ∧
        inspectHeader rustMismatch incrementalRules (fun _ _ => true) (projectHeader fields) = none :=
  probe_success 1 (.object originalFields)

/-- A handler can reject every line even if the initial handler would accept a later line. -/
private theorem failure_prefix_witness :
    readStream (fun _ _ => .inl [9]) [[65,10,66]] =
      readStream (fun n _ => if n = 1 then .inl [9] else .inr [66]) [[65,10,66]] :=
  failure_prefix (fun n _ => if n = 1 then .inl [9] else .inr [66]) (fun _ _ => .inl [9]) [[65,10,66]]
    (by intro n _ _ h; split at h <;> simp_all) (by decide)

/-- A blank record followed by an empty object cannot reach the body reader. -/
private theorem header_independence_witness :
    readStream (send (jsonResponse (requestSpec disjointChecks keepName))) [[32,10,123],[125]] =
      probeStream [[32,10,123],[125]] :=
  header_independence disjointChecks keepName [[32,10,123],[125]] (by decide)

/-- Each engine supplies its own recorded checks and its own body reader. -/
abbrev RequestHandlers := RecordedCheck × RequestContent

/-- The Rust byte stream through the protocol header. -/
def rustWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  rustMessages (rustTree (rustRequest handlers.1 handlers.2))

/-- The Haskell byte stream through the protocol header. -/
def haskellWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  haskellMessages (haskellTree (haskellRequest handlers.1 handlers.2))

/-- The OCaml byte stream through the protocol header. -/
def ocamlWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  ocamlMessages (ocamlTree (ocamlRequest handlers.1 handlers.2))

/-- The Racket byte stream through the protocol header. -/
def racketWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  racketMessages (racketTree (racketRequest handlers.1 handlers.2))

/-- The validators and request handlers may all differ if the input stops before the first handoff. -/
theorem early_pairs (rust hs ml rk : RequestHandlers) (r h o k : List (List UInt8))
    (hBytes : r.flatten = h.flatten) (oBytes : r.flatten = o.flatten)
    (kBytes : r.flatten = k.flatten) (early : (probeStream r).1 = []) :
    rustWire rust r = haskellWire hs h ∧ rustWire rust r = ocamlWire ml o ∧
    rustWire rust r = racketWire rk k ∧ haskellWire hs h = ocamlWire ml o ∧
    haskellWire hs h = racketWire rk k ∧ ocamlWire ml o = racketWire rk k := by
  have rEq : rustWire rust r = probeStream r := by
    rw [rustWire,rust_messages,(reader_answers _).1,(request_answers _ _).1]
    exact header_independence _ _ _ early
  have hEq : haskellWire hs h = probeStream r := by
    rw [haskellWire,haskell_messages,(reader_answers _).2.1,(request_answers _ _).2.1,
      stream_partition _ h r hBytes.symm]
    exact header_independence _ _ _ early
  have oEq : ocamlWire ml o = probeStream r := by
    rw [ocamlWire,ocaml_messages,(reader_answers _).2.2.1,(request_answers _ _).2.2.1,
      stream_partition _ o r oBytes.symm]
    exact header_independence _ _ _ early
  have kEq : racketWire rk k = probeStream r := by
    rw [racketWire,racket_messages,(reader_answers _).2.2.2,(request_answers _ _).2.2.2,
      stream_partition _ k r kBytes.symm]
    exact header_independence _ _ _ early
  rw [rEq,hEq,oEq,kEq]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Make each engine's observed body response depend on a separate value. -/
private def distinctReaders (n : Nat) : RequestHandlers :=
  ((fun _ => n == 1, fun _ _ => n == 2),fun _ _ _ _ => .inr (toString n))

/-- A rejected object prevents all four different handlers from consuming the invalid suffix. -/
private theorem early_pairs_witness :
    rustWire (distinctReaders 1) [[32,10,123,125,10,255]] =
      haskellWire (distinctReaders 2) [[32],[10,123],[125,10,255]] ∧
    rustWire (distinctReaders 1) [[32,10,123,125,10,255]] =
      ocamlWire (distinctReaders 3) [[32,10],[123,125,10],[255]] ∧
    rustWire (distinctReaders 1) [[32,10,123,125,10,255]] =
      racketWire (distinctReaders 4) [[32,10,123,125],[10],[255]] ∧
    haskellWire (distinctReaders 2) [[32],[10,123],[125,10,255]] =
      ocamlWire (distinctReaders 3) [[32,10],[123,125,10],[255]] ∧
    haskellWire (distinctReaders 2) [[32],[10,123],[125,10,255]] =
      racketWire (distinctReaders 4) [[32,10,123,125],[10],[255]] ∧
    ocamlWire (distinctReaders 3) [[32,10],[123,125,10],[255]] =
      racketWire (distinctReaders 4) [[32,10,123,125],[10],[255]] :=
  early_pairs (distinctReaders 1) (distinctReaders 2) (distinctReaders 3) (distinctReaders 4)
    [[32,10,123,125,10,255]] [[32],[10,123],[125,10,255]]
    [[32,10],[123,125,10],[255]] [[32,10,123,125],[10],[255]] rfl rfl rfl (by decide)

/-- Each script position has one spelling in a measured document. -/
def scriptName (below : Bool) : String :=
  if below then "subscript" else "superscript"

/-- Decode the field only on a document script.
A missing field uses the leading side and a present non-string fails. -/
def scriptPosition (document script : Bool) (field : Option JsonDatum) : Option Bool :=
  match field with
  | none => some false
  | some value =>
    if document && script then
      match (match value with | .text chars => some (String.ofList chars) | _ => none) with
      | some "subscript" => some true
      | some "superscript" => some false
      | _ => none
    else none

/-- Locate a script relative to the body's leading edge before clipping the reported coordinates. -/
def scriptOffset (vertical below : Bool) (body mark : Nat) : Int :=
  if below then (if vertical then -(body : Int) else body)
  else if vertical then mark else -(mark : Int)

/-- Place both script origins in a line box that includes the largest leading annotation. -/
def scriptOrigin (vertical below : Bool) (start : Int) (before body mark : Nat) : Int :=
  start + (if vertical then -(before : Int) else before) + scriptOffset vertical below body mark

/-- Only the two spellings on document scripts encode an explicit position. -/
theorem script_choice (doc script below : Bool) (field : JsonDatum) :
    scriptPosition doc script (some field) = some below ↔
    doc = true ∧ script = true ∧ field = .text (scriptName below).toList := by
  cases field <;> simp [scriptPosition]
  rename_i chars
  cases doc <;> cases script <;> cases below <;> simp [scriptName]
  all_goals
    split <;> simp_all
    all_goals
      first
      | assumption
      | (rename_i h; simpa using congrArg String.toList h)
      | (intro h; subst chars; simp_all)

/-- The original script request without a position always uses the leading side. -/
theorem script_default (doc script : Bool) :
    scriptPosition doc script none = some false := by
  rfl

/-- Scripts meet opposite edges of the body regardless of the leading band and the line origin. -/
theorem script_edges (vertical : Bool) (start : Int) (before body mark : Nat) :
    scriptOrigin vertical true start before body mark =
        start + (if vertical then -((before : Int) + body) else (before : Int) + body) ∧
    scriptOrigin vertical false start before body mark =
        start + (if vertical then (mark : Int) - before else (before : Int) - mark) := by
  cases vertical <;> simp [scriptOrigin, scriptOffset] <;> omega

/-- A document selects the trailing edge explicitly. -/
private theorem script_choice_witness :
    scriptPosition true true (some (.text "subscript".toList)) = some true ↔
    true = true ∧ true = true ∧ JsonDatum.text "subscript".toList = .text (scriptName true).toList :=
  script_choice true true true (.text "subscript".toList)

/-- A paragraph without a position keeps the original default. -/
private theorem script_default_witness :
    scriptPosition false true none = some false :=
  script_default false true

/-- A 400-unit band and a 1000-unit body separate the two horizontal marks. -/
private theorem script_edges_witness :
    scriptOrigin false true 0 400 1000 300 = 0 + ((400 : Int) + 1000) ∧
    scriptOrigin false false 0 400 1000 300 = 0 + ((400 : Int) - 300) :=
  script_edges false 0 400 1000 300

/-- Select the predicate used for recorded values after JSON decoding. -/
inductive SavedReader where
  /-- The reference shape. -/
  | spec
  /-- Rust checks for unknown keys and fails on the first missing field. -/
  | rust
  /-- Haskell counts members and checks the lower bound on the first offset. -/
  | haskell
  /-- OCaml checks the order against the lower bound on the first offset. -/
  | ocaml
  /-- Racket checks both offsets before comparing them. -/
  | racket

/-- The first invalid recorded field yields a single failure at the protocol boundary. -/
abbrev SavedCheck := JsonDatum → Bool

/-- Convert the field names to the decoded keys used by the JSON reader. -/
def savedNames (checks : List (String × SavedCheck)) : List (List Char) :=
  checks.map fun check => check.1.toList

/-- Every listed member must be present and pass its own check, even if null is allowed. -/
def savedMembers (checks : List (String × SavedCheck)) (fields : List (List Char × JsonDatum)) : Bool :=
  checks.all fun entry => ((memberValue entry.1 fields).map entry.2).getD false

/-- The three counting readers require exactly as many members as there are checks. -/
def countedRecord (checks : List (String × SavedCheck)) : SavedCheck
  | .object fields => decide (fields.length = checks.length) && savedMembers checks fields
  | _ => false

/-- Rust reads a map with unique keys and rejects every name outside its allowed list. -/
def allowedRecord (checks : List (String × SavedCheck)) : SavedCheck
  | .object fields =>
    decide (fields.map Prod.fst).Nodup &&
    fields.all (fun field => (savedNames checks).contains field.1) && savedMembers checks fields
  | _ => false

/-- Use the record check of the selected reader. -/
def savedRecord (reader : SavedReader) (checks : List (String × SavedCheck)) : SavedCheck :=
  match reader with
  | .rust => allowedRecord checks
  | _ => countedRecord checks

/-- Erase the required keys in turn.
With equal lengths, no extra occurrence can remain. -/
private theorem same_keys (names keys : List (List Char)) (distinct : names.Nodup)
    (present : names ⊆ keys) (size : names.length = keys.length) :
    keys.Perm names := by
  induction names generalizing keys with
  | nil => cases keys <;> simp_all
  | cons name rest ih =>
    rw [List.nodup_cons] at distinct
    rw [List.cons_subset] at present
    apply (List.perm_cons_erase present.1).trans
    apply List.Perm.cons
    apply ih _ distinct.2
    · intro key found
      have ne : key ≠ name := fun eq => distinct.1 (eq ▸ found)
      exact (List.mem_erase_of_ne ne).mpr (present.2 found)
    · rw [List.length_erase_of_mem present.1,← size]
      simp

/-- A successful lookup names an actual field, even before ruling out duplicates. -/
private theorem found_key (name : String) (fields : List (List Char × JsonDatum)) (v : JsonDatum)
    (hit : memberValue name fields = some v) : name.toList ∈ fields.map Prod.fst := by
  induction fields with
  | nil => simp [memberValue] at hit
  | cons head rest ih =>
    obtain ⟨key,item⟩ := head
    rw [memberValue] at hit
    split at hit
    · next eq => simp [eq]
    · exact List.mem_cons_of_mem _ (ih hit)

/-- Passing every member check includes all required keys. -/
private theorem required_keys (checks : List (String × SavedCheck)) (fields : List (List Char × JsonDatum))
    (valid : savedMembers checks fields = true) : savedNames checks ⊆ fields.map Prod.fst := by
  intro key found
  obtain ⟨entry,present,rfl⟩ := List.mem_map.mp found
  have checked := List.all_eq_true.mp valid entry present
  cases hit : memberValue entry.1 fields with
  | none => simp [hit] at checked
  | some v => exact found_key _ _ _ hit

/-- Requiring every key and rejecting unexpected names agrees with counting and testing every key. -/
theorem saved_fields (reader : SavedReader) (checks : List (String × SavedCheck)) (value : JsonDatum)
    (distinct : (savedNames checks).Nodup) :
    savedRecord reader checks value = countedRecord checks value := by
  cases reader <;> try rfl
  cases value <;> try rfl
  rename_i fields
  by_cases present : savedMembers checks fields = true
  · have sub := required_keys checks fields present
    apply Bool.eq_iff_iff.mpr
    simp only [savedRecord,allowedRecord,countedRecord,present,Bool.and_true,Bool.and_eq_true,decide_eq_true_eq,
      List.all_eq_true,List.contains_iff_mem]
    constructor
    · rintro ⟨unique,closed⟩
      have reverse : fields.map Prod.fst ⊆ savedNames checks := by
        intro key occurs
        obtain ⟨field,member,rfl⟩ := List.mem_map.mp occurs
        exact closed field member
      have lower := distinct.length_le_of_subset sub
      have upper := unique.length_le_of_subset reverse
      simp only [savedNames,List.length_map] at lower upper
      omega
    · intro size
      have perm := same_keys _ _ distinct sub (by simp [savedNames,size])
      exact ⟨perm.nodup_iff.mpr distinct,fun field h => perm.subset (List.mem_map_of_mem h)⟩
  · simp [allowedRecord,countedRecord,savedRecord,present]

/-- An explicit null still occupies its own key. -/
private theorem saved_fields_witness :
    savedRecord .rust [("x",fun _ => true)] (.object [("x".toList,.null)]) =
      countedRecord [("x",fun _ => true)] (.object [("x".toList,.null)]) :=
  saved_fields .rust [("x",fun _ => true)] (.object [("x".toList,.null)]) (by decide)

/-- The recorded field determines which ranges to accept. -/
inductive SavedRange where
  /-- A line, cluster, annotation or diagnostic that covers text. -/
  | run
  /-- A repeated symbol that consumes no shaped text. -/
  | point
  /-- A refusal that preserves endpoint order. -/
  | refusal
  /-- A paragraph limit covers the whole source, which may be empty. -/
  | whole

/-- Compare the two offsets in a recorded range. -/
def savedOrder (kind : SavedRange) (a b : Int) : Bool :=
  match kind with
  | .run => decide (a < b)
  | .point => decide (a = b)
  | .refusal => decide (a ≤ b)
  | .whole => decide (a = 0 ∧ 0 ≤ b)

/-- Compare decoded offsets, which already lie in the signed protocol domain.
Rust checks both conversions to the platform index type before rejecting the wrong order. -/
def savedBounds (reader : SavedReader) (kind : SavedRange) (a b : Int) : Bool :=
  match reader with
  | .rust =>
    decide (0 ≤ a) && decide (0 ≤ b) &&
    match kind with
    | .run => !decide (a ≥ b)
    | .point => !decide (a ≠ b)
    | .refusal => !decide (a > b)
    | .whole => !decide (a > b) && !decide (a ≠ 0)
  | .haskell => decide (0 ≤ a) && decide (a ≤ b) && savedOrder kind a b
  | .ocaml => decide (a ≥ 0) && savedOrder kind a b
  | .racket | .spec => decide (0 ≤ a) && decide (0 ≤ b) && savedOrder kind a b

/-- A range contains exactly two integer tokens. -/
def savedRange (reader : SavedReader) (kind : SavedRange) : SavedCheck
  | .array [.number a,.number b] => savedBounds reader kind a b
  | _ => false

/-- Coordinate and length domains of recorded lines and placements. -/
inductive SavedMeasure where
  /-- An origin can be negative. -/
  | coordinate
  /-- An advance or extent can be zero. -/
  | extent
  /-- A character size has two positive dimensions. -/
  | dimension

/-- The common upper bound is the largest signed 32-bit integer. -/
def measureMinimum : SavedMeasure → Int
  | .coordinate => -2147483648
  | .extent => 0
  | .dimension => 1

/-- Rust narrows to a signed unit before checking the lower bound for lengths or sizes. -/
def savedMeasure (reader : SavedReader) (kind : SavedMeasure) : SavedCheck
  | .number z =>
    match reader with
    | .rust =>
      decide (-2147483648 ≤ z ∧ z ≤ 2147483647) &&
      match kind with
      | .coordinate => true
      | .extent => !decide (z < 0)
      | .dimension => !decide (z ≤ 0)
    | .ocaml => decide (z ≥ measureMinimum kind) && decide (z ≤ 2147483647)
    | _ => decide (measureMinimum kind ≤ z) && decide (z ≤ 2147483647)
  | _ => false

/-- All four relations imply a nonnegative second offset when the first is nonnegative. -/
theorem saved_offsets (reader : SavedReader) (kind : SavedRange) (value : JsonDatum) :
    savedRange reader kind value = true ↔
      ∃ a b : Int, value = .array [.number a, .number b] ∧
        0 ≤ a ∧ 0 ≤ b ∧ savedOrder kind a b = true := by
  unfold savedRange
  split
  · next a b =>
      have law : savedBounds reader kind a b = true ↔ 0 ≤ a ∧ 0 ≤ b ∧ savedOrder kind a b = true := by
        cases reader <;> cases kind <;> simp [savedBounds,savedOrder] <;> omega
      rw [law]
      constructor
      · exact fun h => ⟨a,b,rfl,h⟩
      · rintro ⟨x,y,eq,h⟩
        cases eq
        exact h
  · next other =>
      simp only [Bool.false_eq_true,false_iff]
      rintro ⟨a,b,rfl,_⟩
      exact other a b rfl

/-- A repeated mark may use an empty range at offset zero. -/
private theorem saved_offsets_witness :
    savedRange .ocaml .point (.array [.number 0,.number 0]) = true ↔
      ∃ a b : Int, JsonDatum.array [.number 0,.number 0] = .array [.number a,.number b] ∧
        0 ≤ a ∧ 0 ≤ b ∧ savedOrder .point a b = true :=
  saved_offsets .ocaml .point (.array [.number 0,.number 0])

/-- Narrowing before the sign check accepts exactly the specified interval. -/
theorem saved_units (reader : SavedReader) (kind : SavedMeasure) (value : JsonDatum) :
    savedMeasure reader kind value = true ↔
      ∃ z : Int, value = .number z ∧ measureMinimum kind ≤ z ∧ z ≤ 2147483647 := by
  cases value with
  | number z =>
    cases reader <;> cases kind <;> simp [savedMeasure,measureMinimum] <;>
      first | omega | exact fun _ => decide_eq_true_iff
  | _ => simp [savedMeasure]

/-- A zero character dimension fails even though it fits in an integer. -/
private theorem saved_units_witness :
    savedMeasure .rust .dimension (.number 0) = true ↔
      ∃ z : Int, JsonDatum.number 0 = .number z ∧ measureMinimum .dimension ≤ z ∧ z ≤ 2147483647 :=
  saved_units .rust .dimension (.number 0)

/-- Preserve the array order while checking each element. -/
def savedItems (check : SavedCheck) : SavedCheck
  | .array items => items.all check
  | _ => false

/-- Enumerations compare the entire string. -/
def savedChoice (choices : List String) : SavedCheck
  | .text chars => choices.contains (String.ofList chars)
  | _ => false

/-- Ordinals use nonnegative signed protocol integers on the supported 64-bit targets. -/
def savedOrdinal : SavedCheck
  | .number z => decide (0 ≤ z)
  | _ => false

/-- A symbol is one decoded scalar, including a supplementary character. -/
def savedScalar : SavedCheck
  | .text [_] => true
  | _ => false

/-- The typed OCaml decoder compares the consumed byte count with the full input size. -/
def ocamlComplete (width size : Nat) : Bool :=
  width == size

/-- A decoded JSON string contains valid scalars, so decoding its first character succeeds. -/
def ocamlSingle : List Char → Option Char
  | [] => none
  | head :: rest =>
    if ocamlComplete head.utf8Size (String.ofList (head :: rest)).utf8ByteSize then some head else none

/-- OCaml requires the symbol decoder to return a scalar. -/
def ocamlMark : SavedCheck
  | .text chars => (ocamlSingle chars).isSome
  | _ => false

/-- The tail contributes zero bytes exactly when no scalar follows. -/
private theorem ocaml_span (head : Char) (tail : List Char) :
    ocamlComplete head.utf8Size (String.ofList (head :: tail)).utf8ByteSize = true ↔ tail = [] := by
  simp [ocamlComplete,String.ofList_cons]

/-- A successful OCaml decode accounts for the entire symbol, including supplementary characters. -/
theorem ocaml_single_scalar (chars : List Char) (symbol : Char) :
    ocamlSingle chars = some symbol ↔ chars = [symbol] := by
  cases chars with
  | nil => simp [ocamlSingle]
  | cons head tail =>
    simp only [ocamlSingle,ocaml_span]
    split <;> simp_all

/-- The supplementary character occupies four bytes and still counts as one symbol. -/
private theorem ocaml_single_scalar_witness :
    ocamlSingle ['𠮟'] = some '𠮟' ↔ ['𠮟'] = ['𠮟'] :=
  ocaml_single_scalar ['𠮟'] '𠮟'

/-- The guarded OCaml scalar decoder recognizes the same symbol type as the protocol. -/
private theorem same_scalar : ocamlMark = savedScalar := by
  funext value
  cases value <;> try rfl
  rename_i chars
  cases chars with
  | nil => rfl
  | cons head tail =>
    simp only [ocamlMark,ocamlSingle,ocaml_span]
    cases tail <;> simp [savedScalar]

/-- The protocol distinguishes explicit null from a missing key. -/
def savedNull : SavedCheck
  | .null => true
  | _ => false

/-- Haskell reads sizes with its request object parser, which also forbids unknown fields. -/
def savedSize (reader : SavedReader) : SavedCheck :=
  savedRecord (match reader with | .haskell => .rust | other => other)
    [("inline",savedMeasure reader .dimension),("block",savedMeasure reader .dimension)]

/-- The Racket reader tests the half-em name before proportional. -/
def savedFrame : SavedReader → SavedCheck
  | .racket => savedChoice ["full-em","half-em","proportional"]
  | _ => savedChoice ["full-em","proportional","half-em"]

/-- These field checks occur in both a base cluster and an attachment. -/
def savedPlacement (reader : SavedReader) : List (String × SavedCheck) :=
  [("inline",savedMeasure reader .coordinate),("block",savedMeasure reader .coordinate),
   ("advance",savedMeasure reader .extent),("size",savedSize reader),
   ("writing_mode",savedChoice ["horizontal-tb","vertical-rl"]),
   ("transform",savedChoice ["identity","rotate-clockwise","tate-chu-yoko"])]

/-- Rust tries the cluster ordinal before the construct ordinal. -/
def rustOrigin : SavedCheck
  | .object fields =>
    let cluster := memberValue "cluster" fields
    let construct := memberValue "construct" fields
    !(decide (fields.length ≠ 1) || !(cluster.isSome || construct.isSome)) &&
      (((cluster.orElse fun _ => construct).map savedOrdinal).getD false)
  | _ => false

/-- The other readers check the two singleton records separately. -/
def savedOrigin (reader : SavedReader) : SavedCheck :=
  match reader with
  | .rust => rustOrigin
  | _ => fun value => countedRecord [("cluster",savedOrdinal)] value ||
           countedRecord [("construct",savedOrdinal)] value

/-- A recorded cluster identifies its origin and always consumes a nonempty range. -/
def savedCluster (reader : SavedReader) : SavedCheck :=
  savedRecord reader
    ([("origin",savedOrigin reader),("range",savedRange reader .run),("frame",savedFrame reader)] ++
      savedPlacement reader)

/-- A null symbol selects a shaped annotation and a scalar selects a repeated mark. -/
def savedSymbol (reader : SavedReader) (shaped : Bool) : SavedCheck :=
  match reader with
  | .rust => if shaped then savedNull else savedScalar
  | .ocaml => if shaped then savedNull else ocamlMark
  | _ => fun value => savedNull value || savedScalar value

/-- Read the symbol first so the range predicate depends on the actual recorded value. -/
def savedAttachment (reader : SavedReader) (value : JsonDatum) : Bool :=
  match value with
  | .object fields =>
    let shaped := ((memberValue "symbol" fields).map savedNull).getD false
    savedRecord reader
      ([("construct",savedOrdinal),("symbol",savedSymbol reader shaped),
        ("range",savedRange reader (if shaped then .run else .point))] ++ savedPlacement reader) value
  | _ => false

/-- A trim needs an ordinal, a nonnegative amount, a known side and a nonempty rule name. -/
def savedTrim (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("cluster",savedOrdinal),("amount",savedMeasure reader .extent),
    ("side",savedChoice ["before","after"]),("rule",hasRuleText)]

/-- The Haskell line reader accepts a zero inline extent. -/
def haskellInlineExtent : SavedMeasure :=
  .extent

/-- The OCaml line reader accepts a zero inline extent. -/
def ocamlInlineExtent : SavedMeasure :=
  .extent

/-- The Racket line reader accepts a zero inline extent. -/
def racketInlineExtent : SavedMeasure :=
  .extent

/-- Read the Rust width check separately from the other line dimensions. -/
def savedWidth : SavedReader → SavedCheck
  | .rust => savedMeasure .rust .extent
  | .haskell => savedMeasure .haskell haskellInlineExtent
  | .ocaml => savedMeasure .ocaml ocamlInlineExtent
  | .racket => savedMeasure .racket racketInlineExtent
  | reader => savedMeasure reader .extent

/-- Read all dimensions and all three lists of items from a recorded line. -/
def savedLine (reader : SavedReader) : SavedCheck :=
  savedRecord reader
    [("range",savedRange reader .run),("inline_origin",savedMeasure reader .coordinate),
     ("block_origin",savedMeasure reader .coordinate),("inline_extent",savedWidth reader),
     ("block_extent",savedMeasure reader .extent),("clusters",savedItems (savedCluster reader)),
     ("attachments",savedItems (savedAttachment reader)),("trims",savedItems (savedTrim reader))]

/-- The interval characterization removes the representation of the integer check. -/
theorem same_measure (reader : SavedReader) (kind : SavedMeasure) :
    savedMeasure reader kind = savedMeasure .spec kind := by
  funext value
  rw [Bool.eq_iff_iff,saved_units,saved_units]

/-- Each range relation has the same two-token domain. -/
private theorem same_range (reader : SavedReader) (kind : SavedRange) :
    savedRange reader kind = savedRange .spec kind := by
  funext value
  rw [Bool.eq_iff_iff,saved_offsets,saved_offsets]

/-- Either spelling of the field check requires both dimensions. -/
private theorem same_size (reader : SavedReader) : savedSize reader = savedSize .spec := by
  unfold savedSize
  rw [same_measure reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- Permuting the last two alternatives preserves membership. -/
private theorem same_frame (reader : SavedReader) : savedFrame reader = savedFrame .spec := by
  cases reader <;> try rfl
  funext value
  cases value <;> try rfl
  simp [savedFrame,savedChoice,Bool.or_comm]

/-- The six shared placement checks have the same domains. -/
private theorem same_placement (reader : SavedReader) : savedPlacement reader = savedPlacement .spec := by
  unfold savedPlacement
  rw [same_measure reader,same_measure reader .extent,same_size reader]

/-- A singleton map cannot provide both ordinals. -/
private theorem same_origin (reader : SavedReader) : savedOrigin reader = savedOrigin .spec := by
  cases reader <;> try rfl
  funext value
  cases value <;> try rfl
  rename_i fields
  cases fields with
  | nil => rfl
  | cons head rest =>
    obtain ⟨key,v⟩ := head
    cases rest with
    | nil =>
      by_cases c : key = "cluster".toList
      · subst key
        simp [savedOrigin,rustOrigin,countedRecord,savedMembers,memberValue]
      · by_cases d : key = "construct".toList
        · subst key
          simp [savedOrigin,rustOrigin,countedRecord,savedMembers,memberValue]
        · simp at c d
          simp [savedOrigin,rustOrigin,countedRecord,savedMembers,memberValue,c,d]
    | cons h t => simp [savedOrigin,rustOrigin,countedRecord]

/-- Normalize the placement first and then discharge the distinct key requirement. -/
private theorem same_cluster (reader : SavedReader) : savedCluster reader = savedCluster .spec := by
  unfold savedCluster
  rw [same_placement reader,same_frame reader,same_origin reader,same_range reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- Checking just the selected mark type and allowing either type agree on the same member. -/
private theorem same_symbol (reader : SavedReader) (mark : Option JsonDatum) :
    (mark.map (savedSymbol reader ((mark.map savedNull).getD false))).getD false =
      (mark.map (savedSymbol .spec ((mark.map savedNull).getD false))).getD false := by
  cases mark with
  | none => rfl
  | some value =>
    cases reader <;> simp only [savedSymbol,same_scalar] <;> cases value <;> rfl

/-- The range is selected by the very symbol that must satisfy the scalar or null check. -/
private theorem same_attachment (reader : SavedReader) : savedAttachment reader = savedAttachment .spec := by
  funext value
  cases value <;> try rfl
  rename_i fields
  simp only [savedAttachment,same_placement reader,same_range reader]
  rw [saved_fields reader _ _ (by simp only [savedNames,savedPlacement,List.map_cons,
    List.map_nil,List.cons_append,List.nil_append]; decide)]
  simp only [savedRecord,countedRecord,savedMembers,List.cons_append,List.length_cons,
    List.all_cons,same_symbol reader]

/-- The trim side must match one of the two exact names. -/
private theorem same_trim (reader : SavedReader) : savedTrim reader = savedTrim .spec := by
  unfold savedTrim
  rw [same_measure reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- The inline extent uses the same lower bound as the block extent. -/
private theorem same_width (reader : SavedReader) : savedWidth reader = savedWidth .spec := by
  cases reader <;> simp only [savedWidth,haskellInlineExtent,ocamlInlineExtent,racketInlineExtent] <;> apply same_measure

/-- Line checks agree for every element of each list, including invalid records. -/
theorem saved_line (reader : SavedReader) (value : JsonDatum) :
    savedLine reader value = savedLine .spec value := by
  unfold savedLine
  rw [same_range reader,same_width reader,same_measure reader,same_measure reader .extent,same_cluster reader,
    same_attachment reader,same_trim reader]
  exact saved_fields _ _ _ (by decide)

/-- Omitting the placement arrays cannot yield a line. -/
private theorem saved_line_witness :
    savedLine .rust (.object [("range".toList,.array [.number 0,.number 1])]) =
      savedLine .spec (.object [("range".toList,.array [.number 0,.number 1])]) :=
  saved_line .rust (.object [("range".toList,.array [.number 0,.number 1])])

/-- A diagnostic carries a required, possibly null range. -/
def savedDiagnostic (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("code",hasRuleText),("severity",savedChoice ["info","warning","error"]),
    ("range",fun value => savedNull value || savedRange reader .run value),("jlreq",hasRuleText)]

/-- A refused break names an offset and a composition limit covers the paragraph. -/
def savedRefusal (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader [("code",savedChoice ["input.break-inside-construct"]),
    ("range",savedRange reader .refusal)] value ||
  savedRecord reader [("code",savedChoice ["compose.transition-limit","compose.construct-limit","compose.tab-stop-limit"]),
    ("range",savedRange reader .whole)] value

/-- A refusal occupies the whole reply object. -/
def refusedRecord (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("refusal",savedRefusal reader)]

/-- A composed paragraph contains exactly the recorded lines and diagnostics. -/
def composedRecord (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("lines",savedItems (savedLine reader)),("diagnostics",savedItems (savedDiagnostic reader))]

/-- Presence of the key, even with a null value, selects the Rust refusal branch. -/
def hasRefusal : SavedCheck
  | .object fields => (memberValue "refusal" fields).isSome
  | _ => false

/-- A recorded paragraph describes a complete composition or an input refusal. -/
def paragraphResult (value : JsonDatum) : Bool :=
  composedRecord .spec value || refusedRecord .spec value

/-- Rust dispatches by key and the three other readers try the two closed alternatives. -/
def savedParagraph (reader : SavedReader) (value : JsonDatum) : Bool :=
  match reader with
  | .rust => if hasRefusal value then refusedRecord reader value else composedRecord reader value
  | .ocaml => refusedRecord reader value || composedRecord reader value
  | _ => composedRecord reader value || refusedRecord reader value

/-- The optional range value does not make the field itself optional. -/
private theorem same_diagnostic (reader : SavedReader) :
    savedDiagnostic reader = savedDiagnostic .spec := by
  unfold savedDiagnostic
  rw [same_range reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- A refusal passes the same order check for all four readers. -/
private theorem same_refusal (reader : SavedReader) : savedRefusal reader = savedRefusal .spec := by
  funext value
  simp only [savedRefusal,same_range reader]
  congr 1 <;> exact saved_fields _ _ _ (by decide)

/-- A refusal object contains just the code and the range inside a single field. -/
private theorem same_refused_record (reader : SavedReader) :
    refusedRecord reader = refusedRecord .spec := by
  unfold refusedRecord
  rw [same_refusal reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- Testing every line and diagnostic preserves agreement. -/
private theorem same_composed_record (reader : SavedReader) :
    composedRecord reader = composedRecord .spec := by
  unfold composedRecord
  rw [funext (saved_line reader),same_diagnostic reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- A composed record cannot contain the refusal discriminator as an extra field. -/
private theorem refusal_excludes_lines (value : JsonDatum) (has : hasRefusal value = true) :
    composedRecord .rust value = false := by
  cases value <;> try rfl
  rename_i fields
  obtain ⟨item,hit⟩ := Option.isSome_iff_exists.mp has
  obtain ⟨field,mem,eq⟩ := List.mem_map.mp (found_key "refusal" fields item hit)
  simp only [composedRecord,savedRecord,allowedRecord]
  apply Bool.eq_false_iff.mpr
  intro holds
  have only := (Bool.and_eq_true _ _ |>.mp (Bool.and_eq_true _ _ |>.mp holds).1).2
  have allowed := List.all_eq_true.mp only field mem
  simp [eq,savedNames] at allowed

/-- Without the discriminator the required refusal field cannot be read. -/
private theorem missing_refusal (value : JsonDatum) (absent : hasRefusal value = false) :
    refusedRecord .spec value = false := by
  cases value <;> try rfl
  rename_i fields
  have miss : memberValue "refusal" fields = none := by simpa [hasRefusal] using absent
  simp [refusedRecord,savedRecord,countedRecord,savedMembers,miss]

/-- Dispatch on field presence, refusal first and composition first accept the same records. -/
theorem saved_paragraph (value : JsonDatum) :
    savedParagraph .rust value = paragraphResult value ∧
    savedParagraph .haskell value = paragraphResult value ∧
    savedParagraph .ocaml value = paragraphResult value ∧
    savedParagraph .racket value = paragraphResult value := by
  have rust : savedParagraph .rust value = paragraphResult value := by
    cases present : hasRefusal value with
    | true =>
      have gone := refusal_excludes_lines value present
      rw [same_composed_record] at gone
      simp [savedParagraph,paragraphResult,present,gone,same_refused_record .rust]
    | false =>
      simp [savedParagraph,paragraphResult,present,missing_refusal value present,same_composed_record .rust]
  refine ⟨rust,?_,?_,?_⟩ <;>
    simp only [savedParagraph,paragraphResult,same_composed_record .haskell,same_composed_record .ocaml,
      same_composed_record .racket,same_refused_record .haskell,same_refused_record .ocaml,
      same_refused_record .racket,Bool.or_comm]

/-- Both empty arrays form an accepted paragraph. -/
private theorem saved_paragraph_witness :
    savedParagraph .rust (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) =
      paragraphResult (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) ∧
    savedParagraph .haskell (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) =
      paragraphResult (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) ∧
    savedParagraph .ocaml (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) =
      paragraphResult (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) ∧
    savedParagraph .racket (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) =
      paragraphResult (.object [("lines".toList,.array []),("diagnostics".toList,.array [])]) :=
  saved_paragraph (.object [("lines".toList,.array []),("diagnostics".toList,.array [])])

/-- A recorded refusal selects its range condition by the exact code string. -/
inductive RefusalClass where
  /-- A break inside a construct may refer to a single byte offset. -/
  | construct
  /-- A heading or paragraph limit starts at the beginning of its block. -/
  | heading
  /-- A line or a note spans at least one byte. -/
  | passage
  /-- A figure, table or label has no source text. -/
  | object
  /-- Missing and unrecognized codes never describe a refusal. -/
  | unknown

/-- The document protocol accepts each paragraph limit. -/
def refusalClass : Option JsonDatum → RefusalClass
  | some (.text chars) =>
    match String.ofList chars with
    | "input.break-inside-construct" => .construct
    | "compose.transition-limit" | "compose.construct-limit" | "compose.tab-stop-limit" | "layout.heading-does-not-fit" => .heading
    | "layout.footnote-does-not-fit" | "layout.sidenote-does-not-fit"
    | "layout.line-does-not-fit" => .passage
    | "layout.illustration-does-not-fit" | "layout.table-does-not-fit"
    | "layout.label-does-not-fit" => .object
    | _ => .unknown
  | _ => .unknown

/-- The range requirement after both byte offsets have been checked. -/
def refusalSpan (kind : RefusalClass) (a b : Int) : Bool :=
  match kind with
  | .construct => decide (a ≤ b)
  | .heading => a == 0
  | .passage => decide (a < b)
  | .object => a == 0 && b == 0
  | .unknown => false

/-- Rust rejects a heading range that leaves out the start of the block. -/
def rustPartialHeading (start : Int) : Bool :=
  start != 0

/-- Rust reads both offsets before checking the reason.
The fallback reuses the ordered range of a paragraph refusal. -/
def rustRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  decide (0 ≤ a) && decide (0 ≤ b) &&
    match kind with
    | .object => !decide ((a,b) ≠ (0,0))
    | .passage => !decide (a ≥ b)
    | .heading => !rustPartialHeading a
    | .construct => !decide (a > b)
    | _ => false

/-- Haskell tests whether the heading begins at the start of the block. -/
def haskellWholeHeading (start : Int) : Bool :=
  start == 0

/-- Haskell uses ordered offsets for text and compares the complete array for other objects. -/
def haskellRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  match kind with
  | .object => decide ((a,b) = (0,0))
  | .heading => decide (0 ≤ a) && decide (a ≤ b) && haskellWholeHeading a
  | _ => decide (0 ≤ a) && decide (a ≤ b) && refusalSpan kind a b

/-- OCaml tests whether the heading begins at the start of the block. -/
def ocamlWholeHeading (start : Int) : Bool :=
  start == 0

/-- OCaml checks the first offset once and the second inside the selected branch. -/
def ocamlRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  decide (a ≥ 0) &&
    match kind with
    | .heading => ocamlWholeHeading a && decide (b ≥ 0)
    | _ => refusalSpan kind a b

/-- Racket tests whether the heading begins at the start of the block. -/
def racketWholeHeading (start : Int) : Bool :=
  start == 0

/-- Racket tests the three-way equality for objects after reading two natural numbers. -/
def racketRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  decide (0 ≤ a) && decide (0 ≤ b) &&
    match kind with
    | .object => 0 == a && a == b
    | .heading => racketWholeHeading a
    | _ => refusalSpan kind a b

/-- Dispatch a pair of integers to the selected reader. -/
def refusalBounds (reader : SavedReader) (kind : RefusalClass) (a b : Int) : Bool :=
  match reader with
  | .rust => rustRefusalBounds kind a b
  | .haskell => haskellRefusalBounds kind a b
  | .ocaml => ocamlRefusalBounds kind a b
  | .racket => racketRefusalBounds kind a b
  | .spec => decide (0 ≤ a) && decide (0 ≤ b) && refusalSpan kind a b

/-- A missing endpoint, a third endpoint or a non-integer invalidates the range. -/
def refusalEndpoints (reader : SavedReader) (kind : RefusalClass) : SavedCheck
  | .array [.number a,.number b] => refusalBounds reader kind a b
  | _ => false

/-- The endpoint checks include all sign restrictions, including the second heading endpoint. -/
theorem refusal_endpoints (reader : SavedReader) (kind : RefusalClass) (range : JsonDatum) :
    refusalEndpoints reader kind range = true ↔
      ∃ a b : Int, range = .array [.number a,.number b] ∧
        0 ≤ a ∧ 0 ≤ b ∧ refusalSpan kind a b = true := by
  unfold refusalEndpoints
  split
  · next a b =>
      have law : refusalBounds reader kind a b = true ↔
          0 ≤ a ∧ 0 ≤ b ∧ refusalSpan kind a b = true := by
        cases reader <;> cases kind <;>
          simp [refusalBounds,rustRefusalBounds,rustPartialHeading,haskellRefusalBounds,
            ocamlRefusalBounds,haskellWholeHeading,ocamlWholeHeading,racketWholeHeading,racketRefusalBounds,refusalSpan] <;> omega
      rw [law]
      constructor
      · exact fun h => ⟨a,b,rfl,h⟩
      · rintro ⟨x,y,eq,h⟩
        cases eq
        exact h
  · next other =>
      simp only [Bool.false_eq_true,false_iff]
      rintro ⟨a,b,rfl,_⟩
      exact other a b rfl

/-- The full heading range starts at zero and may extend over a three-byte character. -/
private theorem refusal_endpoints_witness :
    refusalEndpoints .rust .heading (.array [.number 0,.number 3]) = true ↔
      ∃ a b : Int, JsonDatum.array [.number 0,.number 3] = .array [.number a,.number b] ∧
        0 ≤ a ∧ 0 ≤ b ∧ refusalSpan .heading a b = true :=
  refusal_endpoints .rust .heading (.array [.number 0,.number 3])

/-- The range predicate uses the code in the same three-field object as the block identifier. -/
def refusalDetail (reader : SavedReader) : SavedCheck
  | .object fields =>
    let kind := refusalClass (memberValue "code" fields)
    savedRecord reader [("block_id",hasRuleText),("code",hasRuleText),
      ("range",refusalEndpoints reader kind)] (.object fields)
  | _ => false

/-- A refused document carries no grid, rows or diagnostics alongside the refusal. -/
def savedDocumentRefusal (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("refusal",refusalDetail reader)]

/-- Each reader accepts exactly the range selected by the code in the original record. -/
private theorem same_detail (reader : SavedReader) : refusalDetail reader = refusalDetail .spec := by
  have same (kind : RefusalClass) : refusalEndpoints reader kind = refusalEndpoints .spec kind := by
    funext range
    rw [Bool.eq_iff_iff,refusal_endpoints,refusal_endpoints]
  funext value
  cases value <;> try rfl
  simp only [refusalDetail,same]
  apply saved_fields
  change ["block_id".toList,"code".toList,"range".toList].Nodup
  decide

/-- The record closes over a single refusal even when a layout would otherwise be valid. -/
private theorem same_document_refusal (reader : SavedReader) :
    savedDocumentRefusal reader = savedDocumentRefusal .spec := by
  unfold savedDocumentRefusal
  rw [same_detail reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- All four readers agree on the complete refusal, including malformed fields and unknown codes. -/
theorem document_refusal (value : JsonDatum) :
    savedDocumentRefusal .rust value = savedDocumentRefusal .spec value ∧
    savedDocumentRefusal .haskell value = savedDocumentRefusal .spec value ∧
    savedDocumentRefusal .ocaml value = savedDocumentRefusal .spec value ∧
    savedDocumentRefusal .racket value = savedDocumentRefusal .spec value := by
  simp only [same_document_refusal .rust,same_document_refusal .haskell,
    same_document_refusal .ocaml,same_document_refusal .racket,and_self]

/-- A table refusal has no text range. -/
private def refusedTable : JsonDatum :=
  .object [("refusal".toList,.object [("block_id".toList,.text "t".toList),
    ("code".toList,.text "layout.table-does-not-fit".toList),("range".toList,.array [.number 0,.number 0])])]

/-- Every reader accepts the same closed table refusal. -/
private theorem document_refusal_witness :
    savedDocumentRefusal .rust refusedTable = savedDocumentRefusal .spec refusedTable ∧
    savedDocumentRefusal .haskell refusedTable = savedDocumentRefusal .spec refusedTable ∧
    savedDocumentRefusal .ocaml refusedTable = savedDocumentRefusal .spec refusedTable ∧
    savedDocumentRefusal .racket refusedTable = savedDocumentRefusal .spec refusedTable :=
  document_refusal refusedTable

/-- Both protocols accept a zero start with an empty range or a 207-byte range. -/
private theorem search_refusal_ranges :
    let sample := fun (start stop : Int) =>
      [("code".toList,JsonDatum.text "compose.transition-limit".toList),
        ("range".toList,JsonDatum.array [.number start,.number stop])]
    let valid := fun start stop => (savedRefusal .spec (.object (sample start stop)),
      refusalDetail .spec (.object (("block_id".toList,.text "p".toList) :: sample start stop)))
    valid 0 207 = (true,true) ∧ valid 0 0 = (true,true) ∧
      valid 1 207 = (false,false) ∧ valid 0 (-1) = (false,false) := by
  decide +kernel

/-- Rust rejects a nonempty array after selecting continuous layout. -/
def rustUnexpectedSpreads (empty : Bool) : Bool :=
  !empty

/-- Haskell requires an empty list of spreads for a continuous document. -/
def haskellNoSpreads (empty : Bool) : Bool :=
  empty

/-- OCaml requires an empty list of spreads for a continuous document. -/
def ocamlNoSpreads (empty : Bool) : Bool :=
  empty

/-- Racket requires an empty list of spreads for a continuous document. -/
def racketNoSpreads (empty : Bool) : Bool :=
  empty

/-- Each reader checks the array length after requiring an array. -/
def emptySpreads (reader : SavedReader) (empty : Bool) : Bool :=
  match reader with
  | .rust => !rustUnexpectedSpreads empty
  | .racket => racketNoSpreads empty
  | .ocaml => ocamlNoSpreads empty
  | .haskell => haskellNoSpreads empty
  | _ => empty

/-- A missing array and an explicit null both fail the type check. -/
def savedSpreads (reader : SavedReader) : SavedCheck
  | .array items => emptySpreads reader items.isEmpty
  | _ => false

/-- Continuous layout has an explicit empty array of spreads. -/
theorem continuous_spreads (reader : SavedReader) (value : JsonDatum) :
    savedSpreads reader value = true ↔ value = .array [] := by
  cases value <;> simp only [savedSpreads] <;> try simp
  rename_i items
  cases reader <;> cases items <;> simp [emptySpreads,racketNoSpreads,ocamlNoSpreads,haskellNoSpreads,rustUnexpectedSpreads]

/-- A single spread cannot appear in a continuous layout. -/
private theorem continuous_spreads_witness :
    savedSpreads .rust (.array [.null]) = true ↔ JsonDatum.array [.null] = .array [] :=
  continuous_spreads .rust (.array [.null])

/-- A continuous row identifies its block and carries a complete paragraph line. -/
def savedBlockLine (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("block_id",hasRuleText),("line",savedLine reader)]

/-- A document diagnostic also identifies the block that produced it. -/
def savedBlockDiagnostic (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("block_id",hasRuleText),("diagnostic",savedDiagnostic reader)]

/-- A successful continuous result has a null grid and no spreads.
The request determines whether the recorded grid is appropriate. -/
def savedContinuous (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("grid",savedNull),("lines",savedItems (savedBlockLine reader)),
    ("spreads",savedSpreads reader),("diagnostics",savedItems (savedBlockDiagnostic reader))]

/-- Every row checks its nested line with the same placement rules. -/
private theorem same_block_line (reader : SavedReader) :
    savedBlockLine reader = savedBlockLine .spec := by
  unfold savedBlockLine
  rw [funext (saved_line reader)]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- A diagnostic has two required fields even when its own source range is null. -/
private theorem same_block_diagnostic (reader : SavedReader) :
    savedBlockDiagnostic reader = savedBlockDiagnostic .spec := by
  unfold savedBlockDiagnostic
  rw [same_diagnostic reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- The four decoders agree on the entire shape, including omissions and extra fields. -/
theorem continuous_response (reader : SavedReader) (value : JsonDatum) :
    savedContinuous reader value = savedContinuous .spec value := by
  have spreads : savedSpreads reader = savedSpreads .spec := by
    funext item
    exact Bool.eq_iff_iff.mpr ((continuous_spreads reader item).trans (continuous_spreads .spec item).symm)
  unfold savedContinuous
  rw [same_block_line reader,same_block_diagnostic reader,spreads]
  exact saved_fields _ _ _ (by decide)

/-- The output for a continuous document with no blocks still has all four fields. -/
private def emptyContinuous : JsonDatum :=
  .object [("grid".toList,.null),("lines".toList,.array []),
    ("spreads".toList,.array []),("diagnostics".toList,.array [])]

/-- Checking a document with no lines uses the same required fields. -/
private theorem continuous_response_witness :
    savedContinuous .rust emptyContinuous = savedContinuous .spec emptyContinuous :=
  continuous_response .rust emptyContinuous

/-- OCaml consumes one list cell per position until the cursor reaches the upper bound. -/
def takeListedRows : Nat → SavedCheck → List JsonDatum → Option (List JsonDatum)
  | 0, _, rows => some rows
  | _ + 1, _, [] => none
  | count + 1, accepts, row :: rest =>
    if accepts row then takeListedRows count accepts rest else none

/-- Rust checks the slice bounds, Haskell splits the suffix and Racket checks each vector element. -/
def consumeRows (reader : SavedReader) (count : Nat) (accepts : SavedCheck)
    (rows : List JsonDatum) : Option (List JsonDatum) :=
  match reader with
  | .rust => if count > rows.length then none
    else if (rows.take count).all accepts then some (rows.drop count) else none
  | .haskell => if (rows.take count).length == count && (rows.take count).all accepts
    then some (rows.drop count) else none
  | .ocaml => takeListedRows count accepts rows
  | .racket => if count ≤ rows.length ∧ ∀ row ∈ rows.take count, accepts row = true
    then some (rows.drop count) else none
  | .spec => if count ≤ rows.length ∧ (rows.take count).all accepts = true
    then some (rows.drop count) else none

/-- Consuming a list one row at a time leaves exactly the unchecked suffix. -/
private theorem listed_suffix (count : Nat) (accepts : SavedCheck) (rows : List JsonDatum) :
    takeListedRows count accepts rows =
      if count ≤ rows.length ∧ (rows.take count).all accepts = true then some (rows.drop count) else none := by
  induction count generalizing rows with
  | zero => simp [takeListedRows]
  | succ n ih =>
    cases rows with
    | nil => simp [takeListedRows]
    | cons row rest =>
      cases ok : accepts row <;> simp [takeListedRows,ih,ok]

/-- A column covers the requested number of rows and each row has the column address. -/
theorem column_consumption (reader : SavedReader) (count : Nat) (accepts : SavedCheck)
    (rows : List JsonDatum) :
    consumeRows reader count accepts rows =
      if count ≤ rows.length ∧ (rows.take count).all accepts = true then some (rows.drop count) else none := by
  cases reader with
  | rust =>
    simp only [consumeRows]
    split <;> simp_all <;> omega
  | haskell =>
    simp only [consumeRows,Bool.and_eq_true,beq_iff_eq,List.length_take]
    have full : min count rows.length = count ↔ count ≤ rows.length := by omega
    simp only [full]
  | ocaml => exact listed_suffix count accepts rows
  | racket => simp only [consumeRows,List.all_eq_true]
  | spec => rfl

/-- An apparently valid prefix does not excuse a missing last row. -/
private theorem column_consumption_witness :
    consumeRows .haskell 2 savedNull [.null] =
      if 2 ≤ [JsonDatum.null].length ∧ ([JsonDatum.null].take 2).all savedNull = true
      then some ([JsonDatum.null].drop 2) else none :=
  column_consumption .haskell 2 savedNull [.null]

/-- Project a nonnegative protocol integer after key lookup. -/
def readOrdinal : Option JsonDatum → Option Nat
  | some (.number n) => if 0 ≤ n then some n.toNat else none
  | _ => none

/-- A row must refer to its enclosing page and physical column. -/
def recordedAddress (number column : Nat) : SavedCheck
  | .object fields =>
    readOrdinal (memberValue "page" fields) == some number &&
    readOrdinal (memberValue "column" fields) == some column
  | _ => false

/-- Previous occupied column, global row offset and unconsumed rows on this and subsequent pages. -/
abbrev ColumnCursor := Option Nat × Nat × List JsonDatum

/-- Haskell and Racket store the next lower bound.
OCaml uses a negative predecessor before the first occupied column. -/
def columnProgress (reader : SavedReader) (previous : Option Nat) (index cursor start : Nat) : Bool :=
  match reader with
  | .rust => occupiedColumn previous index cursor start
  | .ocaml => decide (Int.ofNat index > (previous.map Int.ofNat).getD (-1)) && start == cursor
  | _ => decide ((previous.map Nat.succ).getD 0 ≤ index) && cursor == start

/-- Columns can be empty between occupied columns, but the global row offset cannot skip a row. -/
private theorem same_progress (reader : SavedReader) (previous : Option Nat) (index cursor start : Nat) :
    columnProgress reader previous index cursor start = columnProgress .spec previous index cursor start := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> cases previous <;> simp [columnProgress,occupiedColumn] <;> omega

/-- Check both required keys before using the two endpoints of a nonempty interval. -/
def columnShape (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("index",savedOrdinal),("lines",savedRange reader .run)]

/-- All decoders agree on the two column fields. -/
private theorem same_column_shape (reader : SavedReader) :
    columnShape reader = columnShape .spec := by
  unfold columnShape
  rw [same_range reader]
  funext value
  exact saved_fields _ _ _ (by decide)

/-- Read one occupied interval and advance the global row offset on success. -/
def savedColumn (reader : SavedReader) (page : Nat) (state : ColumnCursor)
    (value : JsonDatum) : Option ColumnCursor := do
  let .object fields := value | none
  guard (columnShape reader value)
  let (previous,cursor,rows) := state
  let index ← readOrdinal (memberValue "index" fields)
  let some (.array [.number a,.number b]) := memberValue "lines" fields | none
  guard (columnProgress reader previous index cursor a.toNat)
  let remaining ← consumeRows reader (b.toNat - a.toNat) (recordedAddress page index) rows
  return (some index,b.toNat,remaining)

/-- A single occupied column advances all four cursors to the same row or rejects the record. -/
theorem saved_column (reader : SavedReader) (page : Nat) (state : ColumnCursor) (value : JsonDatum) :
    savedColumn reader page state value = savedColumn .spec page state value := by
  have test : columnProgress reader = columnProgress .spec := by
    funext previous index cursor start
    exact same_progress reader previous index cursor start
  have takeRows : consumeRows reader = consumeRows .spec := by
    funext count p rows
    rw [column_consumption,column_consumption]
  unfold savedColumn
  rw [same_column_shape reader,test,takeRows]

/-- The second physical column can be the first occupied one. -/
private def singleColumn : JsonDatum :=
  .object [("index".toList,.number 1),("lines".toList,.array [.number 0,.number 1])]

/-- An occupied column consumes its one matching row. -/
private def singleRow : JsonDatum :=
  .object [("page".toList,.number 1),("column".toList,.number 1)]

/-- The first column starts at row zero even when it skips the first physical position. -/
private theorem saved_column_witness :
    savedColumn .ocaml 1 (none,0,[singleRow]) singleColumn =
      savedColumn .spec 1 (none,0,[singleRow]) singleColumn :=
  saved_column .ocaml 1 (none,0,[singleRow]) singleColumn

/-- Rust passes the absence of occupied columns to both label checks. -/
def rustBlankPage (blank : Bool) : Bool :=
  blank

/-- Haskell requires an occupied column when the page has a label. -/
def haskellPrinted (blank : Bool) : Bool :=
  !blank

/-- OCaml requires an occupied column when the page has a label. -/
def ocamlPrinted (blank : Bool) : Bool :=
  !blank

/-- Racket requires an occupied column when the page has a label. -/
def racketPrinted (blank : Bool) : Bool :=
  !blank

/-- A label can appear only when the page has at least one occupied column. -/
def printablePage (reader : SavedReader) (blank : Bool) : Bool :=
  match reader with
  | .rust => !rustBlankPage blank
  | .racket => racketPrinted blank
  | .ocaml => ocamlPrinted blank
  | .haskell => haskellPrinted blank
  | _ => !blank

/-- A page with no occupied column may carry neither a running head nor a page number. -/
def savedLabel (reader : SavedReader) (blank : Bool) : SavedCheck :=
  if printablePage reader blank then
    savedRecord reader [("text",hasRuleText),("size",savedSize reader),
      ("writing_mode",savedChoice ["horizontal-tb","vertical-rl"]),
      ("x",savedMeasure reader .coordinate),("y",savedMeasure reader .coordinate)]
  else fun _ => false

/-- Labels use signed coordinates, positive dimensions and the two document writing modes. -/
private theorem same_label (reader : SavedReader) (blank : Bool) :
    savedLabel reader blank = savedLabel .spec blank := by
  have printed : printablePage reader blank = printablePage .spec blank := by
    cases reader <;> cases blank <;> decide
  unfold savedLabel
  rw [printed,same_size reader,same_measure reader]
  cases blank with
  | true => rfl
  | false =>
    funext value
    exact saved_fields _ _ _ (by decide)

/-- An absent optional key contributes no predicate.
An explicit null contributes a predicate and must still pass it. -/
def optionalCheck (key : String) (accepts : SavedCheck) (fields : List (List Char × JsonDatum)) :
    List (String × SavedCheck) :=
  if (memberValue key fields).isSome then [(key,accepts)] else []

/-- Each optional label is counted once and checked at its own key. -/
def pageLabels (reader : SavedReader) (blank : Bool) (fields : List (List Char × JsonDatum)) :
    List (String × SavedCheck) :=
  optionalCheck "running_head" (savedLabel reader blank) fields ++
  optionalCheck "page_number" (savedLabel reader blank) fields

/-- Read the type of a container before traversing it with the current row state. -/
def savedArray : SavedCheck
  | .array _ => true
  | _ => false

/-- A physical side is distinct from an absent predecessor. -/
def readSide : Option JsonDatum → Option Bool
  | some (.text name) =>
    if String.ofList name == "left" then some false
    else if String.ofList name == "right" then some true
    else none
  | _ => none

/-- A leaf contains three required fields and a subset of the two label fields. -/
def pageShape (reader : SavedReader) (columns : List JsonDatum)
    (fields : List (List Char × JsonDatum)) : Bool :=
  let labels := pageLabels reader columns.isEmpty fields
  savedRecord reader ([("number",savedOrdinal),("side",savedChoice ["left","right"]),
    ("columns",savedArray)] ++ labels) (.object fields)

/-- The fields selected by either label lookup are distinct from the required page fields. -/
private theorem same_page_shape (reader : SavedReader) (columns : List JsonDatum)
    (fields : List (List Char × JsonDatum)) :
    pageShape reader columns fields = pageShape .spec columns fields := by
  unfold pageShape pageLabels
  rw [same_label reader]
  apply saved_fields
  unfold optionalCheck
  split <;> split <;> simp only [savedNames,List.map_append,List.map_cons,List.map_nil] <;> decide

/-- The page number, spread index and physical side must advance together. -/
def pageProgress (reader : SavedReader) (spread number : Nat) (prior : Option Bool)
    (actual : Nat) (side : Bool) : Bool :=
  match reader with
  | .rust => !pageOutOfOrder spread number prior (actual,side)
  | _ => actual == number && number / 2 == spread && some side != prior

/-- The guarded Rust failure is the complement of the successful page test. -/
private theorem same_page_progress (reader : SavedReader) :
    pageProgress reader = pageProgress .spec := by
  funext spread number prior actual side
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [pageProgress,pageOutOfOrder] <;> grind

/-- Next page, previous side, global offset and list of rows still to place. -/
abbrev PageCursor := Nat × Option Bool × Nat × List JsonDatum

/-- Reset the column predecessor on a new leaf while retaining the row offset. -/
def savedPage (reader : SavedReader) (spread : Nat) (state : PageCursor)
    (value : JsonDatum) : Option PageCursor := do
  let .object fields := value | none
  let some (.array columns) := memberValue "columns" fields | none
  guard (pageShape reader columns fields)
  let (number,prior,cursor,rows) := state
  let side ← readSide (memberValue "side" fields)
  let actual ← readOrdinal (memberValue "number" fields)
  guard (pageProgress reader spread number prior actual side)
  let (_,finish,remaining) ← columns.foldlM (savedColumn reader number) (none,cursor,rows)
  return (number + 1,some side,finish,remaining)

/-- A blank page also changes the number and side of the next page. -/
theorem saved_page (reader : SavedReader) (spread : Nat) (state : PageCursor) (value : JsonDatum) :
    savedPage reader spread state value = savedPage .spec spread state value := by
  have columns : savedColumn reader = savedColumn .spec := by
    funext number cursor item
    exact saved_column reader number cursor item
  have shape : pageShape reader = pageShape .spec := by
    funext cols fields
    exact same_page_shape reader cols fields
  unfold savedPage
  rw [columns,shape,same_page_progress reader]

/-- The first page carries one occupied column. -/
private def firstPrintedPage : JsonDatum :=
  .object [("number".toList,.number 1),("side".toList,.text "right".toList),
    ("columns".toList,.array [singleColumn])]

/-- The occupied column on page one is addressed by the matching row. -/
private theorem saved_page_witness :
    savedPage .rust 0 (1,none,0,[singleRow]) firstPrintedPage =
      savedPage .spec 0 (1,none,0,[singleRow]) firstPrintedPage :=
  saved_page .rust 0 (1,none,0,[singleRow]) firstPrintedPage

/-- The only spread fields are its zero-based index and the array of leaves. -/
def spreadShape (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("index",savedOrdinal),("pages",savedArray)]

/-- Every spread must have the two fields even when the page array is empty. -/
private theorem same_spread_shape (reader : SavedReader) : spreadShape reader = spreadShape .spec := by
  funext value
  exact saved_fields _ _ _ (by decide)

/-- Traverse the pages of one nonempty spread in array order. -/
def savedSpread (reader : SavedReader) (state : PageCursor)
    (entry : Nat × JsonDatum) : Option PageCursor := do
  let (index,value) := entry
  let .object fields := value | none
  guard (spreadShape reader value)
  let spread ← readOrdinal (memberValue "index" fields)
  let some (.array pages) := memberValue "pages" fields | none
  guard (spread == index && !pages.isEmpty)
  pages.foldlM (savedPage reader spread) state

/-- Only the leaf sequence can advance the global cursor within a spread. -/
private theorem same_spread (reader : SavedReader) : savedSpread reader = savedSpread .spec := by
  have pages : savedPage reader = savedPage .spec := by
    funext spread state page
    exact saved_page reader spread state page
  unfold savedSpread
  rw [same_spread_shape reader,pages]

/-- The first leaf has number one and no previous side.
Every row must be consumed by the end of the last spread. -/
def savedPartition (reader : SavedReader) (spreads rows : List JsonDatum) : Bool :=
  match spreads.zipIdx.map Prod.swap |>.foldlM (savedSpread reader) (1,none,0,rows) with
  | some (_,_,_,remaining) => remaining.isEmpty
  | none => false

/-- The four readers agree on numbering, alternating sides, labels, column order and row coverage. -/
theorem saved_partition (reader : SavedReader) (spreads rows : List JsonDatum) :
    savedPartition reader spreads rows = savedPartition .spec spreads rows := by
  unfold savedPartition
  rw [same_spread reader]

/-- The initial spread contains only the recto page. -/
private def singleSpread : JsonDatum :=
  .object [("index".toList,.number 0),("pages".toList,.array [firstPrintedPage])]

/-- The occupied second column accepts a row addressed to the first page. -/
private theorem saved_partition_witness :
    savedPartition .racket [singleSpread] [singleRow] = savedPartition .spec [singleSpread] [singleRow] :=
  saved_partition .racket [singleSpread] [singleRow]

/-- A document attachment identifies the start of a cluster in the named block. -/
def savedMark (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("block_id",hasRuleText),("offset",savedOrdinal)]

/-- A mark requires two distinct keys and a nonnegative byte position. -/
theorem same_mark (reader : SavedReader) : savedMark reader = savedMark .spec := by
  funext value
  exact saved_fields reader _ value (by decide)

/-- A continuation is absent or gives two independent ordinals for the page and column. -/
def savedLink (reader : SavedReader) : SavedCheck
  | .null => true
  | .array [a,b] =>
    match reader with
    | .ocaml => match a,b with
      | .number page,.number column => decide (page ≥ 0) && decide (column ≥ 0)
      | _,_ => false
    | .racket => savedOrdinal a && savedOrdinal b && (savedOrdinal a && savedOrdinal b)
    | _ => savedOrdinal a && savedOrdinal b
  | _ => false

/-- Neither ordinal imposes a bound on the other. -/
theorem saved_links (reader : SavedReader) (value : JsonDatum) :
    savedLink reader value = savedLink .spec value := by
  cases value <;> try rfl
  rename_i entries
  match entries with
  | [a,b] => cases reader <;> cases a <;> cases b <;> simp [savedLink,savedOrdinal]
  | [] | [_] | _ :: _ :: _ :: _ => rfl

/-- Page three, column zero is a valid backward link. -/
private theorem saved_links_witness :
    savedLink .ocaml (.array [.number 3,.number 0]) = savedLink .spec (.array [.number 3,.number 0]) :=
  saved_links .ocaml (.array [.number 3,.number 0])

/-- All links use the same nullable pair, including links between note fragments. -/
private theorem same_link (reader : SavedReader) : savedLink reader = savedLink .spec := by
  funext value
  exact saved_links reader value

/-- Each flag must be present even when either truth value is legal. -/
def savedFlag : SavedCheck
  | .truth _ => true
  | _ => false

/-- Rust rejects the absence of a rule at the leading edge of any table fragment. -/
def rustMissingRule (leading : Bool) : Bool :=
  !leading

/-- Haskell requires the leading edge on every fragment. -/
def haskellRule (leading : Bool) : Bool :=
  leading

/-- OCaml requires the leading edge on every fragment. -/
def ocamlRule (leading : Bool) : Bool :=
  leading

/-- Racket requires the leading edge on every fragment. -/
def racketRule (leading : Bool) : Bool :=
  leading

/-- Test the flag by the selected implementation. -/
def leadingRule (reader : SavedReader) (leading : Bool) : Bool :=
  match reader with
  | .rust => !rustMissingRule leading
  | .racket => racketRule leading
  | .ocaml => ocamlRule leading
  | .haskell => haskellRule leading
  | _ => leading

/-- A missing leading rule invalidates even an interior fragment. -/
private theorem same_leading (reader : SavedReader) (leading : Bool) :
    leadingRule reader leading = leading := by
  cases reader <;> cases leading <;> decide

/-- Match the first row of the fragment against the presence of a predecessor. -/
def firstFragment (reader : SavedReader) (first : Bool) (a : Int) : Bool :=
  match reader with
  | .rust => !(decide (a = 0) != first)
  | .haskell | .ocaml => decide (a > 0) == !first
  | .racket => first == decide (a = 0)
  | .spec => decide (a = 0) == first

/-- The final fragment always carries its trailing rule. -/
def trailingRule (reader : SavedReader) (last flag : Bool) : Bool :=
  match reader with
  | .rust => !(last && !flag)
  | .haskell => if last then flag else true
  | _ => !last || flag

/-- Only the first fragment may repeat the caption. -/
def tableFlags (reader : SavedReader) (first last caption leading trailing : Bool) (start : Int) : Bool :=
  let allowed := match reader with
    | .rust => !(decide (start > 0) && caption)
    | .haskell => if !first then !caption else true
    | _ => first || !caption
  firstFragment reader first start && allowed && leadingRule reader leading && trailingRule reader last trailing

/-- A first row and no predecessor coincide, the caption stays first and the two edge rules are independent. -/
theorem fragment_flags (reader : SavedReader) (first last caption leading trailing : Bool)
    (start : Int) (nonnegative : 0 ≤ start) :
    tableFlags reader first last caption leading trailing start =
      ((decide (start = 0) == first) && (first || !caption) && leading && (!last || trailing)) := by
  have more : decide (start > 0) = !decide (start = 0) := by
    rw [Bool.eq_iff_iff,decide_eq_true_eq,Bool.not_eq_true',decide_eq_false_iff_not]
    omega
  unfold tableFlags
  rw [same_leading]
  cases reader <;> cases first <;> cases last <;>
    simp [firstFragment,trailingRule,more] <;> grind

/-- An interior fragment may omit the trailing rule even though the leading rule is mandatory. -/
private theorem fragment_flags_witness :
    tableFlags .rust false false false true false 2 =
      ((decide ((2 : Int) = 0) == false) && (false || !false) && true && (!false || false)) :=
  fragment_flags .rust false false false true false 2 (by decide)

/-- Read the row interval and the flags together, after checking each member. -/
def linkedRules (reader : SavedReader) : SavedCheck
  | .object fields =>
    let first := ((memberValue "previous" fields).map savedNull).getD false
    let last := ((memberValue "next" fields).map savedNull).getD false
    match memberValue "rows" fields, memberValue "caption" fields,
      memberValue "leading_rule" fields, memberValue "trailing_rule" fields with
    | some (.array [.number start,_]),some (.truth caption),some (.truth leading),some (.truth trailing) =>
      if 0 ≤ start then tableFlags reader first last caption leading trailing start else false
    | _,_,_,_ => false
  | _ => false

/-- The shape check and flag check reject the same malformed combinations. -/
private theorem same_rules (reader : SavedReader) (value : JsonDatum) :
    linkedRules reader value = linkedRules .spec value := by
  cases value <;> try rfl
  simp only [linkedRules]
  split <;> try rfl
  split <;> try rfl
  rename_i h
  rw [fragment_flags _ _ _ _ _ _ _ h,fragment_flags _ _ _ _ _ _ _ h]

/-- A saved table carries its own size, reference, continuation addresses and four flags. -/
def savedTable (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader [("anchor",savedMark reader),("size",savedSize reader),
    ("rows",savedRange reader .run),("previous",savedLink reader),("next",savedLink reader),
    ("caption",savedFlag),("header",savedFlag),("leading_rule",savedFlag),("trailing_rule",savedFlag)]
    value && linkedRules reader value

/-- Table validation agrees for every decoded value, including incomplete fragments. -/
theorem saved_table (reader : SavedReader) (value : JsonDatum) :
    savedTable reader value = savedTable .spec value := by
  unfold savedTable
  rw [same_mark reader,same_size reader,same_range reader,same_link reader,same_rules reader]
  exact congrArg (fun b => b && linkedRules .spec value) (saved_fields reader _ value (by decide))

/-- A common reference for the picture and table examples. -/
private def sampleAnchor : JsonDatum :=
  .object [("block_id".toList,.text "p".toList),("offset".toList,.number 0)]

/-- A square covering one cell. -/
private def sampleSize : JsonDatum :=
  .object [("inline".toList,.number 8),("block".toList,.number 8)]

/-- The last fragment refers back to the previous page and omits its caption. -/
private def finalFragment : JsonDatum :=
  .object [("anchor".toList,sampleAnchor),("size".toList,sampleSize),
    ("rows".toList,.array [.number 2,.number 3]),("previous".toList,.array [.number 3,.number 0]),
    ("next".toList,.null),("caption".toList,.truth false),("header".toList,.truth true),
    ("leading_rule".toList,.truth true),("trailing_rule".toList,.truth true)]

/-- The flag check accepts the final fragment under either spelling. -/
private theorem saved_table_witness : savedTable .rust finalFragment = savedTable .spec finalFragment :=
  saved_table .rust finalFragment

/-- An illustration carries a measured box and one of the five supported placements. -/
def savedPicture (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("anchor",savedMark reader),("size",savedSize reader),
    ("placement",savedChoice ["after-reference","column-foot","next-column","inline-start","inline-end"])]

/-- The placement alternatives retain the same reference and dimensions in all four readers. -/
theorem saved_picture (reader : SavedReader) (value : JsonDatum) :
    savedPicture reader value = savedPicture .spec value := by
  unfold savedPicture
  rw [same_mark reader,same_size reader]
  exact saved_fields reader _ value (by decide)

/-- An illustration placed at the end of the inline axis. -/
private def endPicture : JsonDatum :=
  .object [("anchor".toList,sampleAnchor),("size".toList,sampleSize),
    ("placement".toList,.text "inline-end".toList)]

/-- The inline placement example has a measured size. -/
private theorem saved_picture_witness :
    savedPicture .racket endPicture = savedPicture .spec endPicture :=
  saved_picture .racket endPicture

/-- The spread partition checks the row address before the associated content. -/
def savedPosition (reader : SavedReader) : List (String × SavedCheck) :=
  [("block_id",hasRuleText),("page",savedOrdinal),("column",savedOrdinal),
   ("x",savedMeasure reader .extent),("y",savedMeasure reader .extent)]

/-- Both origins are nonnegative in the coordinate system of a page. -/
private theorem same_position (reader : SavedReader) :
    savedPosition reader = savedPosition .spec := by
  unfold savedPosition
  rw [same_measure reader]

/-- A present member chooses a branch even when the associated data are malformed. -/
def savedPresent (name : String) : SavedCheck
  | .object fields => (memberValue name fields).isSome
  | _ => false

/-- A missing discriminator rules out its own branch, and its presence excludes the other branch. -/
private theorem choose_field (name : String) (check : SavedCheck)
    (rest other : List (String × SavedCheck)) (value : JsonDatum)
    (unique : (savedNames other).Nodup) (outside : name.toList ∉ savedNames other) :
    (if savedPresent name value then countedRecord ((name,check) :: rest) value else countedRecord other value) =
      (countedRecord ((name,check) :: rest) value || countedRecord other value) := by
  cases value <;> try rfl
  rename_i fields
  cases h : memberValue name fields with
  | none => simp [countedRecord,savedPresent,savedMembers,h]
  | some item =>
    have excluded : countedRecord other (.object fields) = false := by
      rw [← saved_fields .rust _ _ unique]
      obtain ⟨field,mem,eq⟩ := List.mem_map.mp (found_key name fields item h)
      apply Bool.eq_false_iff.mpr
      intro holds
      have only := (Bool.and_eq_true _ _ |>.mp (Bool.and_eq_true _ _ |>.mp holds).1).2
      have allowed := List.contains_iff_mem.mp (List.all_eq_true.mp only field mem)
      exact outside (eq ▸ allowed)
    simp [savedPresent,h,excluded]

/-- The only extra member on an object row identifies the kind of attachment. -/
def savedObjectRow (reader : SavedReader) (value : JsonDatum) : Bool :=
  let table := savedRecord reader (("table",savedTable reader) :: savedPosition reader) value
  let picture := savedRecord reader (("illustration",savedPicture reader) :: savedPosition reader) value
  match reader with
  | .haskell | .racket => if savedPresent "illustration" value then picture else table
  | .rust | .ocaml => if savedPresent "table" value then table else picture
  | .spec => table || picture

/-- Visiting the two object alternatives in either order gives the same validation result. -/
theorem saved_object_row (reader : SavedReader) (value : JsonDatum) :
    savedObjectRow reader value = savedObjectRow .spec value := by
  have tables : savedTable reader = savedTable .spec := funext (saved_table reader)
  have pictures : savedPicture reader = savedPicture .spec := funext (saved_picture reader)
  unfold savedObjectRow
  simp only [tables,pictures,same_position reader]
  rw [saved_fields reader _ value (by decide),saved_fields reader _ value (by decide)]
  cases reader <;> try rfl
  all_goals
    first
    | exact choose_field _ _ _ _ value (by decide) (by decide)
    | exact (choose_field _ _ _ _ value (by decide) (by decide)).trans (Bool.or_comm _ _)

/-- The illustration occupies the first column of the first page. -/
private def pictureRow : JsonDatum :=
  .object [("page".toList,.number 1),("column".toList,.number 0),
    ("x".toList,.number 1),("y".toList,.number 0),("block_id".toList,.text "item".toList),
    ("illustration".toList,endPicture)]

/-- The illustration row does not need a text line. -/
private theorem saved_object_row_witness :
    savedObjectRow .haskell pictureRow = savedObjectRow .spec pictureRow :=
  saved_object_row .haskell pictureRow

/-- Project a member without treating a missing field as an explicit null. -/
def noteMember (name : String) : JsonDatum → Option JsonDatum
  | .object fields => memberValue name fields
  | _ => none

/-- A failed projection has no effect on an accepted row because the field schema is checked separately. -/
def noteField (name : String) (value : JsonDatum) : JsonDatum :=
  (noteMember name value).getD .null

/-- All coordinates, offsets and addresses used by the row fold have passed the ordinal check. -/
def noteNumber (name : String) (value : JsonDatum) : Nat :=
  (readOrdinal (noteMember name value)).getD 0

/-- Rust takes the null branch before reading any coordinates. -/
def rustRepeatedSeparator (first : Bool) : Bool :=
  !first

/-- Haskell tests the separator on the first margin line of each column. -/
def haskellSeparator (first : Bool) : Bool :=
  first

/-- OCaml tests the separator on the first margin line of each column. -/
def ocamlSeparator (first : Bool) : Bool :=
  first

/-- Racket tests the separator on the first margin line of each column. -/
def racketSeparator (first : Bool) : Bool :=
  first

/-- The first margin note in each column carries the only separator for that column. -/
def requiresSeparator (reader : SavedReader) (first : Bool) : Bool :=
  match reader with
  | .rust => !rustRepeatedSeparator first
  | .racket => racketSeparator first
  | .ocaml => ocamlSeparator first
  | .haskell => haskellSeparator first
  | _ => first

/-- The branch selected by each reader is the column change test. -/
private theorem same_separator (reader : SavedReader) (first : Bool) :
    requiresSeparator reader first = first := by
  cases reader <;> cases first <;> decide

/-- Rust rejects addition overflow and overlap while the other readers use widened endpoint comparisons. -/
def separatorCheck (reader : SavedReader) (side : Bool) (edge x y width : Nat) : Bool :=
  match reader with
  | .rust =>
    if side then !(decide (x < edge) || decide (2147483647 < x + width))
    else !(decide (2147483647 < y + width) || decide (edge < y + width))
  | .ocaml =>
    if side then decide (x ≥ edge) && decide (x + width ≤ 2147483647)
    else decide (edge ≥ y + width)
  | _ =>
    if side then decide (edge ≤ x) && decide (x + width ≤ 2147483647)
    else decide (y + width ≤ edge)

/-- At a bounded coordinate a horizontal rule that overflows already overlaps the note. -/
theorem separator_edges (reader : SavedReader) (side : Bool) (edge x y width : Nat)
    (bounded : edge ≤ 2147483647) :
    separatorCheck reader side edge x y width =
      (if side then decide (edge ≤ x ∧ x + width ≤ 2147483647) else decide (y + width ≤ edge)) := by
  rw [Bool.eq_iff_iff]
  cases reader <;> cases side <;> simp [separatorCheck] <;> omega

/-- A separator can touch the note and also reach the coordinate limit. -/
private theorem separator_edges_witness :
    separatorCheck .rust true 2147483646 2147483646 0 1 =
      (if true then decide (2147483646 ≤ 2147483646 ∧ 2147483646 + 1 ≤ 2147483647)
       else decide (0 + 1 ≤ 2147483646)) :=
  separator_edges .rust true 2147483646 2147483646 0 1 (by decide)

/-- A sidenote checks the horizontal endpoint and a footnote checks the vertical endpoint. -/
def savedSeparator (reader : SavedReader) (first side : Bool) (edge : Nat) (value : JsonDatum) : Bool :=
  if requiresSeparator reader first then
    savedRecord reader
      [("x",savedMeasure reader .extent),("y",savedMeasure reader .extent),
       ("length",savedMeasure reader .dimension),("thickness",savedMeasure reader .dimension)] value &&
    separatorCheck reader side edge (noteNumber "x" value) (noteNumber "y" value) (noteNumber "thickness" value)
  else savedNull value

/-- The first line checks every field and both numeric bounds, and subsequent lines require null. -/
theorem saved_separator (reader : SavedReader) (first side : Bool) (edge : Nat)
    (bounded : edge ≤ 2147483647) (value : JsonDatum) :
    savedSeparator reader first side edge value = savedSeparator .spec first side edge value := by
  unfold savedSeparator
  rw [same_separator reader,same_separator .spec,same_measure reader .extent,
      same_measure reader .dimension,separator_edges reader _ _ _ _ _ bounded,
      separator_edges .spec _ _ _ _ _ bounded,saved_fields reader _ value (by decide)]
  rfl

/-- A horizontal rule ends at the top of the note. -/
private def touchingRule : JsonDatum :=
  .object [("x".toList,.number 0),("y".toList,.number 4),
    ("length".toList,.number 4),("thickness".toList,.number 1)]

/-- The separator is present at the first footnote. -/
private theorem saved_separator_witness :
    savedSeparator .racket true false 5 touchingRule = savedSeparator .spec true false 5 touchingRule :=
  saved_separator .racket true false 5 (by decide) touchingRule

/-- Identify the channel that may lead a reference by one page. -/
def hasParallelNote (row : JsonDatum) : Bool :=
  savedPresent "parallel_note" row

/-- Every note has one exclusive attachment field. -/
def hasSavedNote (row : JsonDatum) : Bool :=
  hasParallelNote row || (savedPresent "endnote" row || savedPresent "sidenote" row || savedPresent "footnote" row)

/-- Count one note field and defer its contents to the stateful check. -/
def attachedNote (row : JsonDatum) : List (String × SavedCheck) :=
  if hasSavedNote row then
    let name := if hasParallelNote row then "parallel_note" else
      if savedPresent "endnote" row then "endnote" else noteLabel (savedPresent "sidenote" row)
    [(name,fun _ => true)]
  else []

/-- The two optional text measures are positive whenever present. -/
def textFields (reader : SavedReader) (row : JsonDatum) : List (String × SavedCheck) :=
  let width := if savedPresent "measure" row then [("measure",savedMeasure reader .dimension)] else []
  let extra := if savedPresent "interlinear_before" row then
    [("interlinear_before",savedMeasure reader .dimension)] else []
  [("line",savedLine reader)] ++ savedPosition reader ++ width ++ extra ++ attachedNote row

/-- Closed field validation also rejects mixed note kinds by counting a single attachment. -/
def savedTextRow (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader (textFields reader value) value

/-- Optional roles have distinct names from each other and from every required position field. -/
private theorem text_names (row : JsonDatum) :
    (savedNames (textFields .spec row)).Nodup := by
  unfold textFields attachedNote
  cases savedPresent "measure" row <;> cases savedPresent "interlinear_before" row <;>
    cases hasSavedNote row <;> cases hasParallelNote row <;>
    cases savedPresent "endnote" row <;> cases savedPresent "sidenote" row <;> decide

/-- Checking the optional lengths before or after the line does not change a text row. -/
theorem saved_text_row (reader : SavedReader) (value : JsonDatum) :
    savedTextRow reader value = savedTextRow .spec value := by
  have line : savedLine reader = savedLine .spec := funext (saved_line reader)
  have fields : textFields reader value = textFields .spec value := by
    unfold textFields
    rw [line,same_position reader,same_measure reader]
  unfold savedTextRow
  rw [fields]
  exact saved_fields reader _ _ (text_names value)

/-- The sample body line has one source cluster at byte zero. -/
private def sourceLine : JsonDatum :=
  .object [("range".toList,.array [.number 0,.number 3]),("inline_origin".toList,.number 0),
    ("block_origin".toList,.number 0),("inline_extent".toList,.number 8),("block_extent".toList,.number 8),
    ("clusters".toList,.array [.object [("range".toList,.array [.number 0,.number 3]),
      ("origin".toList,.object [("cluster".toList,.number 0)]),("inline".toList,.number 0),
      ("block".toList,.number 0),("advance".toList,.number 8),("size".toList,sampleSize),
      ("frame".toList,.text "full-em".toList),("transform".toList,.text "identity".toList),
      ("writing_mode".toList,.text "horizontal-tb".toList)]]),
    ("attachments".toList,.array []),("trims".toList,.array [])]

/-- The first body cluster supplies the target for a later note. -/
private def bodyRow : JsonDatum :=
  .object [("page".toList,.number 1),("column".toList,.number 0),("x".toList,.number 0),
    ("y".toList,.number 0),("block_id".toList,.text "p".toList),("line".toList,sourceLine)]

/-- A recorded body row can omit both measures. -/
private theorem saved_text_row_witness :
    savedTextRow .ocaml bodyRow = savedTextRow .spec bodyRow :=
  saved_text_row .ocaml bodyRow

/-- Keep three independent note channels and the sets used by their first lines. -/
structure SavedNotes where
  /-- Earlier body names, note names and marked positions. -/
  seen : NoteSources
  /-- Most recent footnote or sidenote, even after a body line in a later column. -/
  margin : Option NotePart
  /-- A body line clears a completed endnote. -/
  ending : Option NotePart
  /-- All margin notes must stay on the same side of the text. -/
  side : Option Bool
  /-- A parallel note can continue across body rows and other notes. -/
  parallel : Option NotePart
  /-- Page, name, and byte position of each reference still due. -/
  pending : List (Nat × String × Nat)

/-- No source or continuation is present before the first row. -/
def emptyNotes : SavedNotes := ⟨⟨[],[],[]⟩,none,none,none,none,[]⟩

/-- The last line must close every channel and leave no outstanding references. -/
def notesClosed (state : SavedNotes) : Bool :=
  state.ending.all (fun part => part.next.isNone) && state.margin.all (fun part => part.next.isNone) &&
    state.parallel.all (fun part => part.next.isNone) && state.pending.isEmpty

/-- Read page followed by column, including the zero column. -/
def noteLocation (row : JsonDatum) : Nat × Nat :=
  (noteNumber "page" row,noteNumber "column" row)

/-- Validated pairs contain only two nonnegative integers. -/
def notePair : JsonDatum → Option (Nat × Nat)
  | .array [.number a,.number b] => some (a.toNat,b.toNat)
  | _ => none

/-- The source interval of a line or cluster supplies its first and following byte. -/
def noteInterval (item : JsonDatum) : Nat × Nat :=
  (notePair (noteField "range" item)).getD (0,0)

/-- A recorded name is read after its nonempty string check. -/
def noteName (value : JsonDatum) : String :=
  (noteMember "block_id" value >>= ruleString).getD ""

/-- Every cluster start in the body can be the target of a later note. -/
def savedClusterStarts (name : String) (line : JsonDatum) : List (String × Nat) :=
  match noteField "clusters" line with
  | .array clusters => clusters.map fun cell => (name,(noteInterval cell).1)
  | _ => []

/-- Rust rejects odd pages before adding a pending reference. -/
def rustUnpaired (page : Nat) : Bool := page % 2 != 0

/-- Readers permit an unknown mark only if the next page is in the same spread. -/
def facingMark (reader : SavedReader) (page : Nat) : Bool :=
  match reader with
  | .rust => !rustUnpaired page
  | .haskell | .ocaml => page % 2 == 0
  | .racket => decide (2 ∣ page)
  | .spec => decide ((page + 1) / 2 = page / 2)

/-- A prospective source page belongs to the same spread precisely at an even page. -/
theorem facing_mark (reader : SavedReader) (page : Nat) :
    facingMark reader page = facingMark .spec page := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [facingMark,rustUnpaired] <;> omega

/-- A note on page two may refer to a cluster on page three. -/
private theorem facing_mark_witness :
    facingMark .rust 2 = facingMark .spec 2 := facing_mark .rust 2

/-- Remove the starts on the current page, either individually or by set difference. -/
def pendingMarks (reader : SavedReader) (pending : List (Nat × String × Nat))
    (page : Nat) (marks : List (String × Nat)) : List (Nat × String × Nat) :=
  let found := marks.map fun mark => (page,mark)
  match reader with
  | .rust | .ocaml | .racket => found.foldl (fun rest due => rest.filter (fun item => !(item == due))) pending
  | .haskell | .spec => pending.filter fun item => !(found.contains item)

/-- Repeated removals and set difference clear the same page, block, and byte triples. -/
theorem pending_marks (reader : SavedReader) (pending : List (Nat × String × Nat))
    (page : Nat) (marks : List (String × Nat)) :
    pendingMarks reader pending page marks = pendingMarks .spec pending page marks := by
  have clear (found : List (Nat × String × Nat)) :
      found.foldl (fun rest due => rest.filter fun item => !(item == due)) pending =
        pending.filter fun item => !(found.contains item) := by
    induction found generalizing pending with
    | nil => exact (List.filter_eq_self.mpr (by simp)).symm
    | cons first rest ih =>
      rw [List.foldl_cons,ih,List.filter_filter]
      congr 1
      funext item
      apply Bool.eq_iff_iff.mpr
      simp [and_comm]
  cases reader <;> first | rfl | exact clear _

/-- Removing a mark leaves an identical byte position on a different page outstanding. -/
private theorem pending_marks_witness :
    pendingMarks .ocaml [(3,"p",0),(5,"p",0)] 3 [("p",0)] =
      pendingMarks .spec [(3,"p",0),(5,"p",0)] 3 [("p",0)] :=
  pending_marks .ocaml [(3,"p",0),(5,"p",0)] 3 [("p",0)]

/-- No other page or cluster releases a pending mark. -/
theorem pending_member (reader : SavedReader) (pending : List (Nat × String × Nat))
    (page due : Nat) (marks : List (String × Nat)) (mark : String × Nat) :
    (due,mark) ∈ pendingMarks reader pending page marks ↔
      (due,mark) ∈ pending ∧ (due ≠ page ∨ mark ∉ marks) := by
  rw [pending_marks reader]
  by_cases same : page = due
  · subst due
    simp [pendingMarks]
  · simp [pendingMarks,same,Ne.symm same]

/-- A start on the right page with the wrong byte is still pending. -/
private theorem pending_member_witness :
    (3,("p",1)) ∈ pendingMarks .racket [(3,"p",1)] 3 [("p",0)] ↔
      (3,("p",1)) ∈ [(3,"p",1)] ∧ (3 ≠ 3 ∨ ("p",1) ∉ [("p",0)]) :=
  pending_member .racket [(3,"p",1)] 3 3 [("p",0)] ("p",1)

/-- A body row cannot follow a margin note in the same column. -/
def bodyOpen (state : SavedNotes) (row : JsonDatum) : Bool :=
  state.margin.all (fun prior => prior.address != noteLocation row)

/-- Record new body targets and clear only a completed endnote. -/
def bodyStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  let name := noteName row
  if state.seen.notes.contains name || !bodyOpen state row || state.ending.any (fun part => part.next.isSome)
  then none
  else
    let marks := savedClusterStarts name (noteField "line" row)
    let seen := { state.seen with body := name :: state.seen.body, marks := marks ++ state.seen.marks }
    let pending := pendingMarks reader state.pending (noteLocation row).1 marks
    some { state with seen := seen, ending := none, pending := pending }

/-- A new endnote has no separator member, even when its value would be null. -/
def noteFields (reader : SavedReader) (ending : Bool) (check : SavedCheck) : SavedCheck :=
  let members := [("anchor",savedMark reader),("previous",savedLink reader),("next",savedLink reader)]
  savedRecord reader (if ending then members else ("rule",check) :: members)

/-- All readers close the record after the three links and the optional rule. -/
private theorem same_note_fields (reader : SavedReader) (ending : Bool) (check : SavedCheck) :
    noteFields reader ending check = noteFields .spec ending check := by
  unfold noteFields
  rw [same_mark reader,same_link reader]
  funext value
  cases ending <;> simp only [Bool.false_eq_true,↓reduceIte] <;>
    exact saved_fields reader _ _ (by simp only [savedNames,List.map_cons,List.map_nil]; decide)

/-- Even a repeated sidenote without a rule needs positive depth and a representable edge. -/
def marginFields (reader : SavedReader) (first side : Bool) (row note : JsonDatum) : Bool :=
  let x := noteNumber "x" row
  let depth := noteNumber "block_extent" (noteField "line" row)
  let edge := if side then x + depth else noteNumber "y" row
  if edge ≤ 2147483647 then
    (!side || recordedSideEdge 2147483647 x depth) &&
      noteFields reader false (savedSeparator reader first side edge) note
  else false

/-- The finite edge check supplies the exact hypothesis of the separator theorem. -/
private theorem same_margin_fields (reader : SavedReader) (first side : Bool) (row note : JsonDatum) :
    marginFields reader first side row note = marginFields .spec first side row note := by
  cases side <;> simp only [marginFields,Bool.false_eq_true,↓reduceIte] <;> split <;> try rfl
  all_goals
    rename_i valid
    rw [same_note_fields reader,funext (saved_separator reader first _ _ valid)]

/-- An object row leaves the two note sequences unchanged. -/
def hasSavedObject (row : JsonDatum) : Bool :=
  savedPresent "illustration" row || savedPresent "table" row

/-- Interpret one note in the channel selected by its record field. -/
def noteStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  let ending := savedPresent "endnote" row
  let side := savedPresent "sidenote" row
  let prior := if ending then state.ending else state.margin
  let note := noteField (if ending then "endnote" else noteLabel side) row
  let here := noteLocation row
  let moved := prior.all (fun last => last.address != here)
  let fields := if ending then
      savedPresent "measure" row && bodyOpen state row && noteFields reader true savedNull note
    else state.side.all (fun previous => previous == side) && marginFields reader moved side row note
  let range := noteInterval (noteField "line" row)
  let mark := noteField "anchor" note
  let before := notePair (noteField "previous" note)
  let after := notePair (noteField "next" note)
  let piece : NotePart := ⟨noteName row,(noteName mark,noteNumber "offset" mark),range.2,here,after⟩
  if fields && checkNoteLink ending state.ending state.margin piece range.1 before state.seen then
    let names := if state.seen.notes.contains piece.name then state.seen.notes else piece.name :: state.seen.notes
    let seen := { state.seen with notes := names }
    let margin := if ending then state.margin else some piece
    let tail := if ending then some piece else state.ending
    some ⟨seen,margin,tail,if ending then state.side else some side,state.parallel,state.pending⟩
  else none

/-- A mark must have appeared earlier in the body before the first line can enter the channel. -/
private theorem same_note_step (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) :
    noteStep reader state row = noteStep .spec state row := by
  simp only [noteStep,same_margin_fields reader,same_note_fields reader]

/-- A parallel note has an independent continuation and can precede the body within one spread. -/
def parallelStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  let note := noteField "parallel_note" row
  let mark := noteField "anchor" note
  let here := noteLocation row
  let line := noteField "line" row
  let range := noteInterval line
  let before := notePair (noteField "previous" note)
  let after := notePair (noteField "next" note)
  let piece : NotePart := ⟨noteName row,(noteName mark,noteNumber "offset" mark),range.2,here,after⟩
  let known := state.seen.marks.contains piece.anchor
  let repeated := state.parallel.any (fun last => last.name == piece.name)
  let defer := !(known || repeated)
  let source := { state.seen with marks := piece.anchor :: state.seen.marks }
  let fields := savedPresent "measure" row && savedMeasure reader .dimension (noteField "block_extent" line) &&
    noteFields reader true savedNull note
  if fields && (!defer || facingMark reader here.1) &&
      checkNoteLink true state.parallel none piece range.1 before source then
    let names := if repeated then state.seen.notes else piece.name :: state.seen.notes
    let pending := if defer then (here.1 + 1,piece.anchor) :: state.pending else state.pending
    some { state with seen := { state.seen with notes := names }, parallel := some piece, pending := pending }
  else none

/-- A missing source requires a matching mark on the next leaf of the same spread. -/
theorem parallel_step (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) :
    parallelStep reader state row = parallelStep .spec state row := by
  simp only [parallelStep,same_measure reader,same_note_fields reader,facing_mark reader]

/-- One measured parallel note starts on the even page. -/
private def parallelExample : JsonDatum :=
  .object [("page".toList,.number 2),("column".toList,.number 0),("x".toList,.number 0),
    ("y".toList,.number 0),("block_id".toList,.text "n".toList),("line".toList,sourceLine),
    ("measure".toList,.number 8),("parallel_note".toList,.object [("anchor".toList,sampleAnchor),
      ("previous".toList,.null),("next".toList,.null)])]

/-- The first line promises a mark at the beginning of the next page. -/
private theorem parallel_step_witness :
    parallelStep .haskell emptyNotes parallelExample =
      some ⟨⟨[],["n"],[]⟩,none,none,none,some ⟨"n",("p",0),3,(2,0),none⟩,[(3,"p",0)]⟩ :=
  parallel_step .haskell emptyNotes parallelExample

/-- Check links separately from the row shape so the Rust pass can skip all body-only input. -/
def savedStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  if hasSavedObject row then some state
  else if hasParallelNote row then parallelStep reader state row
  else if state.parallel.any (fun prior => prior.address == noteLocation row) then none
  else if hasSavedNote row then noteStep reader state row
  else bodyStep reader state row

/-- A successful transition retains the three channels and any unresolved references. -/
theorem saved_note_step (reader : SavedReader) (state : SavedNotes) (value : JsonDatum) :
    savedStep reader state value = savedStep .spec state value := by
  simp only [savedStep,same_note_step reader,parallel_step reader,bodyStep,pending_marks reader]

/-- A footnote at the end of the first column refers to the beginning of the body. -/
private def markedFootnote : JsonDatum :=
  .object [("page".toList,.number 1),("column".toList,.number 0),("x".toList,.number 0),
    ("y".toList,.number 5),("block_id".toList,.text "n".toList),("line".toList,sourceLine),
    ("footnote".toList,.object [("anchor".toList,sampleAnchor),("previous".toList,.null),
      ("next".toList,.null),("rule".toList,touchingRule)])]

/-- A valid mark is present before the footnote. -/
private theorem saved_note_step_witness :
    savedStep .haskell ⟨⟨["p"],[],[("p",0)]⟩,none,none,none,none,[]⟩ markedFootnote =
      savedStep .spec ⟨⟨["p"],[],[("p",0)]⟩,none,none,none,none,[]⟩ markedFootnote :=
  saved_note_step .haskell ⟨⟨["p"],[],[("p",0)]⟩,none,none,none,none,[]⟩ markedFootnote

/-- Every successful transition consumes one row, including object rows. -/
def savedRowFold (reader : SavedReader) (state : SavedNotes) : List JsonDatum → Option SavedNotes
  | [] => some state
  | row :: rows => savedStep reader state row >>= fun next => savedRowFold reader next rows

/-- Induction on the input rows preserves the complete result, including rejection. -/
theorem saved_row_fold (reader : SavedReader) (state : SavedNotes) (rows : List JsonDatum) :
    savedRowFold reader state rows = savedRowFold .spec state rows := by
  induction rows generalizing state with
  | nil => rfl
  | cons row rows ih =>
    simp only [savedRowFold,saved_note_step reader,ih]

/-- A figure does not clear the source marks of the preceding line. -/
private theorem saved_row_fold_witness :
    savedRowFold .ocaml emptyNotes [bodyRow,pictureRow,markedFootnote] =
      savedRowFold .spec emptyNotes [bodyRow,pictureRow,markedFootnote] :=
  saved_row_fold .ocaml emptyNotes [bodyRow,pictureRow,markedFootnote]

/-- With no notes, body and object rows can only extend the known sources. -/
private theorem plain_row_fold (rows : List JsonDatum) (plain : rows.any hasSavedNote = false)
    (names : List String) (marks : List (String × Nat)) :
    (savedRowFold .spec ⟨⟨names,[],marks⟩,none,none,none,none,[]⟩ rows).any notesClosed = true := by
  induction rows generalizing names marks with
  | nil => rfl
  | cons row rows ih =>
    simp only [List.any_cons,Bool.or_eq_false_iff] at plain
    have absent : hasParallelNote row = false := (Bool.or_eq_false_iff.mp plain.1).1
    cases object : hasSavedObject row <;>
      simp [savedRowFold,savedStep,object,absent,plain.1,bodyStep,bodyOpen,pendingMarks,ih plain.2]

/-- Rust can omit the note pass exactly on rows that have no note fields. -/
theorem saved_body_only (rows : List JsonDatum) (plain : rows.any hasSavedNote = false) :
    (savedRowFold .spec emptyNotes rows).any notesClosed = true := by
  exact plain_row_fold rows plain [] []

/-- A body line followed by an illustration needs no note processing. -/
private theorem saved_body_only_witness :
    (savedRowFold .spec emptyNotes [bodyRow,pictureRow]).any notesClosed = true :=
  saved_body_only [bodyRow,pictureRow] (by decide)

/-- Test one row against the mutually exclusive attachment and text alternatives. -/
def savedRowShape (reader : SavedReader) (row : JsonDatum) : Bool :=
  if hasSavedObject row then savedObjectRow reader row else savedTextRow reader row

/-- Row shape validation is independent of the running state. -/
private theorem same_row_shape (reader : SavedReader) : savedRowShape reader = savedRowShape .spec := by
  funext row
  simp only [savedRowShape,saved_object_row reader,saved_text_row reader]

/-- All rows need a valid shape, closed continuations, and resolved references. -/
def savedRows (reader : SavedReader) (rows : List JsonDatum) : Bool :=
  let pass := (savedRowFold reader emptyNotes rows).any notesClosed
  let shape := rows.all (savedRowShape reader)
  match reader with
  | .rust => (if rows.any hasSavedNote then pass else true) && shape
  | _ => shape && pass

/-- The separate Rust pass and the three combined checks accept the same finite row sequences. -/
theorem saved_rows (reader : SavedReader) (rows : List JsonDatum) :
    savedRows reader rows = savedRows .spec rows := by
  unfold savedRows
  simp only [saved_row_fold reader,same_row_shape reader]
  cases reader <;> try rfl
  cases plain : rows.any hasSavedNote with
  | false => simp only [Bool.false_eq_true,↓reduceIte,saved_body_only rows plain,Bool.true_and,Bool.and_true]
  | true => exact Bool.and_comm _ _

/-- A marked footnote closes the sequence without promising another line. -/
private theorem saved_rows_witness :
    savedRows .rust [bodyRow,markedFootnote] = savedRows .spec [bodyRow,markedFootnote] :=
  saved_rows .rust [bodyRow,markedFootnote]

/-- The requested page can be unreadable before the request decoder reports its own diagnostic. -/
inductive RequestedGrid where
  /-- The page reader failed, so the response still needs an independent shape check. -/
  | invalid
  /-- The request omits the page field. -/
  | continuous
  /-- A decoded page contains three dimensions and a column count that fits a signed unit. -/
  | page (size : GridSize) (columns : Fin 2147483648)

/-- Read the integer from the row whose shape was checked by the document validator. -/
def savedColumnIndex (row : JsonDatum) : Nat :=
  noteNumber "column" row

/-- Haskell reads the exclusive upper bound from the requested page. -/
def haskellColumn (n count : Int) : Bool :=
  decide (n < count)

/-- OCaml reads the exclusive upper bound from the requested page. -/
def ocamlColumn (n count : Int) : Bool :=
  decide (n < count)

/-- Racket reads the exclusive upper bound from the requested page. -/
def racketColumn (n count : Nat) : Bool :=
  decide (n < count)

/-- Rust narrows the column before comparing it.
OCaml uses a signed comparison after the partition has established the address. -/
def fitsSavedPage (reader : SavedReader) (count : Fin 2147483648) (row : JsonDatum) : Bool :=
  match noteField "column" row with
  | .number n =>
    match reader with
    | .rust => savedMeasure .rust .extent (.number n) && insidePage count.val n.toNat
    | .ocaml => ocamlColumn n (count.val : Int)
    | .haskell => decide (n ≥ 0) && haskellColumn n (count.val : Int)
    | .racket => savedOrdinal (.number n) && racketColumn n.toNat count.val
    | .spec => decide (0 ≤ n ∧ n.toNat < count.val)
  | _ => false

/-- Each valid record with a column field supplies a nonnegative integer. -/
private theorem column_member (checks : List (String × SavedCheck)) (value : JsonDatum)
    (member : ("column",savedOrdinal) ∈ checks) (ok : countedRecord checks value = true) :
    ∃ n : Int, noteMember "column" value = some (.number n) ∧ 0 ≤ n := by
  cases value <;> try contradiction
  rename_i fields
  have valid := List.all_eq_true.mp ((Bool.and_eq_true _ _).mp ok).2 _ member
  change ((memberValue "column" fields).map savedOrdinal).getD false = true at valid
  cases h : memberValue "column" fields with
  | none => simp [h] at valid
  | some datum =>
    cases datum <;> simp [h,savedOrdinal] at valid
    exact ⟨_,h,valid⟩

/-- Table, illustration and text records share the physical column of their saved position. -/
private theorem row_column (row : JsonDatum) (ok : savedRowShape .spec row = true) :
    ∃ n : Int, noteMember "column" row = some (.number n) ∧ 0 ≤ n := by
  unfold savedRowShape at ok
  split at ok
  · unfold savedObjectRow at ok
    rcases (Bool.or_eq_true _ _).mp ok with table | picture
    · exact column_member (("table",savedTable .spec) :: savedPosition .spec) row
        (by simp [savedPosition]) table
    · exact column_member (("illustration",savedPicture .spec) :: savedPosition .spec) row
        (by simp [savedPosition]) picture
  · exact column_member (textFields .spec row) row (by simp [textFields,savedPosition]) ok

/-- For a valid row, a column that falls inside the page always fits the Rust integer conversion. -/
theorem recorded_column (reader : SavedReader) (count : Fin 2147483648) (row : JsonDatum)
    (valid : savedRowShape .spec row = true) :
    fitsSavedPage reader count row = decide (savedColumnIndex row < count.val) := by
  obtain ⟨n,found,lower⟩ := row_column row valid
  have limit := count.isLt
  apply Bool.eq_iff_iff.mpr
  cases reader <;>
    simp [fitsSavedPage,noteField,savedColumnIndex,noteNumber,found,readOrdinal,savedMeasure,
      savedOrdinal,lower,insidePage,racketColumn,ocamlColumn,haskellColumn] <;> omega

/-- A picture at column zero belongs to a one-column layout. -/
private theorem recorded_column_witness :
    fitsSavedPage .rust 1 pictureRow = decide (savedColumnIndex pictureRow < (1 : Fin 2147483648).val) :=
  recorded_column .rust 1 pictureRow (by decide)

/-- A missing outer value suppresses the comparison for an invalid request. -/
def gridRequest : RequestedGrid → Option (Option GridSize)
  | .invalid => none
  | .continuous => some none
  | .page size _ => some (some size)

/-- Compare a validated grid with the page read from the request, including the continuous case. -/
def gridMatches (reader : SavedReader) (page : RequestedGrid) (shown : Option GridSize) : Bool :=
  match reader with
  | .rust => recordedGrid true (gridRequest page) (some shown)
  | .spec => (gridRequest page).all fun wanted => wanted == shown
  | _ =>
    match page with
    | .invalid => true
    | .continuous => shown.isNone
    | .page size _ => shown == some size

/-- Only successfully decoded settings constrain the dimensions of a well-formed response. -/
theorem recorded_dimensions (reader : SavedReader) (page : RequestedGrid) (shown : Option GridSize) :
    gridMatches reader page shown = ((gridRequest page).all fun wanted => wanted == shown) := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> cases page <;> cases shown <;>
    simp [gridMatches,gridRequest,recordedGrid,Option.all] <;> exact eq_comm

/-- A missing page requires a null grid even when a recorded page is otherwise valid. -/
private theorem recorded_dimensions_witness :
    gridMatches .rust .continuous (some (320,476,152)) =
      ((gridRequest .continuous).all fun wanted => wanted == some (320,476,152)) :=
  recorded_dimensions .rust .continuous (some (320,476,152))

/-- A paginated request bounds every occupied column, including columns with only notes. -/
def rowsFit (reader : SavedReader) (page : RequestedGrid) (lines : List JsonDatum) : Bool :=
  match page with
  | .page _ columns => lines.all (fitsSavedPage reader columns)
  | _ => true

/-- A complete row pass establishes the column premise on the whole list. -/
theorem recorded_capacity (reader : SavedReader) (page : RequestedGrid) (lines : List JsonDatum)
    (valid : savedRows .spec lines = true) :
    rowsFit reader page lines = rowsFit .spec page lines := by
  cases page <;> try rfl
  rename_i size count
  have shaped : lines.all (savedRowShape .spec) = true := ((Bool.and_eq_true _ _).mp valid).1
  apply Bool.eq_iff_iff.mpr
  simp only [rowsFit,List.all_eq_true]
  refine forall_congr' fun row => forall_congr' fun present => ?_
  have ok := List.all_eq_true.mp shaped row present
  rw [recorded_column reader count row ok,recorded_column .spec count row ok]

/-- A body row and a footnote share the first column. -/
private theorem recorded_capacity_witness :
    rowsFit .ocaml (.page (320,476,152) 2) [bodyRow,markedFootnote] =
      rowsFit .spec (.page (320,476,152) 2) [bodyRow,markedFootnote] :=
  recorded_capacity .ocaml (.page (320,476,152) 2) [bodyRow,markedFootnote] (by decide)

/-- The response names each positive physical dimension and its line measure exactly once. -/
def savedGrid (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("width",savedMeasure reader .dimension),("height",savedMeasure reader .dimension),
    ("line_extent",savedMeasure reader .dimension)]

/-- Extract a tuple after validating the three fields, independently of their order in the object. -/
def shownSize (grid : JsonDatum) : GridSize :=
  (noteNumber "width" grid,noteNumber "height" grid,noteNumber "line_extent" grid)

/-- Validate the result object and the nested diagnostics before interpreting its two arrays. -/
def pagedRecord (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader [("grid",savedGrid reader),("lines",savedArray),("spreads",savedArray),
    ("diagnostics",savedItems (savedBlockDiagnostic reader))] value

/-- Physical dimensions and diagnostics have the same shape in each reader. -/
private theorem same_paged_record (reader : SavedReader) (value : JsonDatum) :
    pagedRecord reader value = pagedRecord .spec value := by
  have size : savedGrid reader = savedGrid .spec := by
    unfold savedGrid
    rw [same_measure reader]
    funext item
    exact saved_fields _ _ _ (by decide)
  unfold pagedRecord
  rw [size,same_block_diagnostic reader]
  exact saved_fields _ _ _ (by decide)

/-- Use the same rows for the partition, the ordered note checks and the column bound. -/
def savedPaged (reader : SavedReader) (page : RequestedGrid) (value : JsonDatum) : Bool :=
  let grid := noteField "grid" value
  pagedRecord reader value &&
    match noteField "spreads" value, noteField "lines" value with
    | .array leaves, .array lines =>
      savedPartition reader leaves lines && savedRows reader lines &&
      rowsFit reader page lines && gridMatches reader page (some (shownSize grid))
    | _, _ => false

/-- A request with an unreadable grid still requires complete, well-formed pages. -/
theorem saved_paged (reader : SavedReader) (page : RequestedGrid) (value : JsonDatum) :
    savedPaged reader page value = savedPaged .spec page value := by
  unfold savedPaged
  rw [same_paged_record reader]
  cases noteField "spreads" value <;> cases noteField "lines" value <;> try rfl
  rename_i leaves lines
  simp only [saved_partition reader,saved_rows reader,recorded_dimensions]
  cases ok : savedRows .spec lines with
  | false => simp
  | true => rw [recorded_capacity reader page lines ok]

/-- An empty result can retain the physical dimensions from section 2.4.2. -/
private def emptyPaged : JsonDatum :=
  .object [("grid".toList,.object [("width".toList,.number 320),("line_extent".toList,.number 152),
    ("height".toList,.number 476)]),("lines".toList,.array []),("spreads".toList,.array []),
    ("diagnostics".toList,.array [])]

/-- Reordering dimension fields does not affect the saved page. -/
private theorem saved_paged_witness :
    savedPaged .haskell (.page (320,476,152) 2) emptyPaged =
      savedPaged .spec (.page (320,476,152) 2) emptyPaged :=
  saved_paged .haskell (.page (320,476,152) 2) emptyPaged

/-- Select a refusal before inspecting the grid, then dispatch on the explicit null marker. -/
def savedDocument (reader : SavedReader) (page : RequestedGrid) (value : JsonDatum) : Bool :=
  if hasRefusal value then savedDocumentRefusal reader value
  else if savedNull (noteField "grid" value) then
    savedContinuous reader value && gridMatches reader page none
  else savedPaged reader page value

/-- Given the result of reading the request grid, every reader accepts exactly the same saved documents. -/
theorem saved_document (reader : SavedReader) (page : RequestedGrid) (value : JsonDatum) :
    savedDocument reader page value = savedDocument .spec page value := by
  unfold savedDocument
  rw [same_document_refusal reader,continuous_response reader,saved_paged reader]
  simp only [recorded_dimensions]

/-- A table refusal does not need a grid field even if the request specifies columns. -/
private theorem saved_document_witness :
    savedDocument .racket (.page (320,476,152) 2) refusedTable =
      savedDocument .spec (.page (320,476,152) 2) refusedTable :=
  saved_document .racket (.page (320,476,152) 2) refusedTable

/-- The Rust set insertion returns false for a repeated physical page. -/
def rustRepeatedPage (fresh : Bool) : Bool := !fresh

/-- Check the result of insertion in Rust and the prior membership test in OCaml and Racket. -/
def unusedPage (reader : SavedReader) (seen : List Nat) (n : Nat) : Bool :=
  match reader with
    | .rust => !rustRepeatedPage (!seen.contains n)
    | _ => !seen.contains n

/-- Scan one list of page exceptions independently of the other two lists. -/
def insertPages (reader : SavedReader) (seen : List Nat) : List Nat → Bool
  | [] => true
  | n :: rest => unusedPage reader seen n && insertPages reader (n :: seen) rest

/-- Every remaining page must occur once and be absent from the pages already selected. -/
theorem page_insertion (reader : SavedReader) (seen pages : List Nat) :
    insertPages reader seen pages = true ↔ pages.Nodup ∧
      (pages.all fun n => decide (n ∉ seen)) = true := by
  simp only [List.all_eq_true,decide_eq_true_eq]
  induction pages generalizing seen with
  | nil => simp [insertPages]
  | cons n rest ih =>
    have fresh : unusedPage reader seen n = true ↔ n ∉ seen := by
      cases reader <;> simp [unusedPage,rustRepeatedPage]
    rw [insertPages,Bool.and_eq_true,fresh,ih,List.nodup_cons]
    constructor
    · rintro ⟨newPage,distinct,prior⟩
      refine ⟨⟨fun used => prior n used (by simp),distinct⟩,?_⟩
      intro m inside
      rcases List.mem_cons.mp inside with rfl | later
      · exact newPage
      · exact fun used => prior m later (List.mem_cons_of_mem _ used)
    · rintro ⟨⟨absent,distinct⟩,prior⟩
      refine ⟨prior n (by simp),distinct,?_⟩
      intro m later earlier
      rcases List.mem_cons.mp earlier with rfl | used
      · exact absent later
      · exact prior m (List.mem_cons_of_mem _ later) used

/-- The earlier page reappears after an intervening page. -/
private theorem page_insertion_witness :
    insertPages .rust [2] [3,2] = true ↔ [3,2].Nodup ∧
      ([3,2].all fun n => decide (n ∉ [2])) = true :=
  page_insertion .rust [2] [3,2]

/-- The Haskell set gains one element only for a page absent from the suffix. -/
def physicalPageCount : List Nat → Nat
  | [] => 0
  | n :: rest => if n ∈ rest then physicalPageCount rest else physicalPageCount rest + 1

/-- Counting the set detects a duplicate even when the list is unsorted. -/
private theorem physical_count (pages : List Nat) :
    physicalPageCount pages ≤ pages.length ∧ (pages.length = physicalPageCount pages ↔ pages.Nodup) := by
  induction pages with
  | nil => simp [physicalPageCount]
  | cons page rest ih =>
    rw [physicalPageCount,List.length_cons,List.nodup_cons]
    split
    · rename_i present
      simp only [present,not_true_eq_false,false_and,iff_false]
      omega
    · rename_i absent
      simp [absent,ih.1,ih.2]

/-- Select the counting or insertion strategy used for one array of exceptions. -/
def uniquePages (reader : SavedReader) (pages : List Nat) : Bool :=
  match reader with
  | .haskell => decide (physicalPageCount pages = pages.length)
  | .spec => decide pages.Nodup
  | _ => insertPages reader [] pages

/-- The two strategies accept the same lists, including the empty list. -/
private theorem unique_pages (reader : SavedReader) (pages : List Nat) :
    uniquePages reader pages = uniquePages .spec pages := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [uniquePages,page_insertion]
  exact eq_comm.trans (physical_count pages).2

/-- The positive size check excludes zero, negative integers and values beyond the signed unit. -/
def pageNumbers (reader : SavedReader) : SavedCheck
  | .array items => items.all (savedMeasure reader .dimension) &&
      uniquePages reader (items.map fun item => (readOrdinal (some item)).getD 0)
  | _ => false

/-- The insertion and cardinality checks agree on every decoded array of physical pages. -/
theorem page_numbers (reader : SavedReader) (value : JsonDatum) :
    pageNumbers reader value = pageNumbers .spec value := by
  cases value <;> try rfl
  simp only [pageNumbers,same_measure reader,unique_pages reader]

/-- An unsorted list with two different physical pages is valid. -/
private theorem page_numbers_witness :
    pageNumbers .haskell (.array [.number 7,.number 1]) = pageNumbers .spec (.array [.number 7,.number 1]) :=
  page_numbers .haskell (.array [.number 7,.number 1])

/-- Read the body of a running head, including its nonempty text and two positive dimensions. -/
def runningTitle (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("text",hasRuleText),("size",savedSize reader)]

/-- The title has exactly two required fields in all four implementations. -/
private theorem same_running_title (reader : SavedReader) :
    runningTitle reader = runningTitle .spec := by
  unfold runningTitle
  rw [same_size reader]
  funext value
  exact saved_fields reader _ value (by decide)

/-- A position uses a complete edge name. -/
def requestedEdge : SavedCheck :=
  savedChoice ["top-outer","top-center","bottom-outer","bottom-center","fore-edge"]

/-- All label fields are individually optional.
A missing member differs from an explicit null value. -/
def labelFields (reader : SavedReader) : List (String × SavedCheck) :=
  [("odd_head",runningTitle reader),("even_head",runningTitle reader),
    ("page_number",savedSize reader),
    ("gap",savedMeasure reader .extent),("inset",savedFlag),
    ("head_position",requestedEdge),("number_position",requestedEdge),
    ("pair_spacing",savedChoice ["double","one-and-half"]),
    ("number_clearance",savedChoice ["adjacent","overlap"]),
    ("omit_heads_on",pageNumbers reader),("omit_numbers_on",pageNumbers reader),
    ("bottom_center_numbers_on",pageNumbers reader)]

/-- Exception lists are independent, so a page may appear in several different lists. -/
private theorem same_label_fields (reader : SavedReader) :
    labelFields reader = labelFields .spec := by
  have numbers : pageNumbers reader = pageNumbers .spec := funext (page_numbers reader)
  unfold labelFields
  rw [same_running_title reader,same_size reader,same_measure reader,numbers]

/-- Validate the known fields that occur and reject every name outside the schema. -/
def optionalRecord (checks : List (String × SavedCheck)) : SavedCheck
  | .object fields =>
    (fields.all fun field => (savedNames checks).contains field.1) &&
    (checks.all fun test => (memberValue test.1 fields).all test.2)
  | _ => false

/-- Rust reports the missing odd running head after constructing the empty document. -/
def rustMissingHead (odd even number : Bool) : Bool :=
  !odd && (even || !number)

/-- Choose the admission test for a pair of titles and a page number. -/
def headCombination (reader : SavedReader) (odd even number : Bool) : Bool :=
  match reader with
    | .rust => !rustMissingHead odd even number
    | .ocaml => !(!odd && (even || !number))
    | _ => odd || (!even && number)

/-- An even head requires an odd head.
With no running head the page number is mandatory. -/
theorem head_combination (reader : SavedReader) (odd even number : Bool) :
    headCombination reader odd even number = (odd || (!even && number)) := by
  cases reader <;> cases odd <;> cases even <;> cases number <;> rfl

/-- An even title alone is invalid even when a number is present. -/
private theorem head_combination_witness :
    headCombination .rust false true true = (false || (!true && true)) :=
  head_combination .rust false true true

/-- A label plan includes one or more printable items and validates each optional setting. -/
def requestedLabels (reader : SavedReader) (value : JsonDatum) : Bool :=
  optionalRecord (labelFields reader) value &&
    headCombination reader (savedPresent "odd_head" value)
      (savedPresent "even_head" value) (savedPresent "page_number" value)

/-- All readers admit exactly the same label plans before reading blocks or composing pages. -/
theorem requested_labels (reader : SavedReader) (value : JsonDatum) :
    requestedLabels reader value = requestedLabels .spec value := by
  unfold requestedLabels
  rw [same_label_fields reader,head_combination reader,head_combination .spec]

/-- Page two appears in both exception lists of a valid numbered document. -/
private def numberedCopy : JsonDatum :=
  .object [("page_number".toList,.object [("inline".toList,.number 8),("block".toList,.number 6)]),
    ("omit_numbers_on".toList,.array [.number 2]),("omit_heads_on".toList,.array [.number 2])]

/-- The same page may independently omit its running head and its number. -/
private theorem requested_labels_witness :
    requestedLabels .ocaml numberedCopy = requestedLabels .spec numberedCopy :=
  requested_labels .ocaml numberedCopy

/-- The vertical arm of the Rust direction match selects the transposed dimensions. -/
def rustVerticalPage : Bool := true

/-- The Haskell page reader uses the block extent as the width of vertical text. -/
def haskellVerticalPage : Bool :=
  true

/-- The OCaml page reader uses the block extent as the width of vertical text. -/
def ocamlVerticalPage : Bool :=
  true

/-- The Racket page reader uses the block extent as the width of vertical text. -/
def racketVerticalPage : Bool :=
  true

/-- A mistyped mode and an unsupported string have separate diagnostics. -/
def pageDirection (reader : SavedReader) (request : JsonDatum) : Except String Bool :=
  match ruleString (noteField "writing_mode" request) with
  | none => .error "writing_mode must be a string"
  | some "horizontal-tb" => .ok false
  | some "vertical-rl" => .ok (match reader with
    | .rust => rustVerticalPage
    | .haskell => haskellVerticalPage
    | .ocaml => ocamlVerticalPage
    | .racket => racketVerticalPage
    | .spec => true)
  | some _ => .error "invalid writing_mode"

/-- The direction match agrees for every spelling and every nonstring value. -/
private theorem page_direction (reader : SavedReader) (request : JsonDatum) :
    pageDirection reader request = pageDirection .spec request := by
  unfold pageDirection
  split <;> cases reader <;> rfl

/-- Check the page field names separately from the required scalar arguments. -/
def pageKeys : SavedCheck
  | .object fields =>
    fields.all fun entry =>
      ["em","characters_per_line","lines_per_column","columns","line_gap","column_gap",
        "orphan_minimum_lines","widow_minimum_lines","parallel_area","labels"].contains (String.ofList entry.1)
  | _ => false

/-- Extract only JSON numbers.
A negative number must reach the range check unchanged. -/
def signedField (page : JsonDatum) (key : String) : Option Int :=
  match noteField key page with
  | .number n => some n
  | _ => none

/-- Read the scalar fields in order, using each language's integer bounds. -/
def measuredMetrics (reader : SavedReader) :
    List (Option Int × Bool × String) → Except String (List Int)
  | [] => .ok []
  | (value,positive,reason) :: rest =>
    match value with
    | none => .error reason
    | some n =>
      if savedMeasure reader (if positive then .dimension else .extent) (.number n) then
        (measuredMetrics reader rest).map (n :: ·)
      else .error reason

/-- Range checks preserve the first failing scalar and the entire successful result. -/
private theorem measured_metrics (reader : SavedReader) (fields : List (Option Int × Bool × String)) :
    measuredMetrics reader fields = checkedMetrics fields := by
  induction fields with
  | nil => rfl
  | cons entry tail ih =>
    rcases entry with ⟨_ | n,positive,reason⟩
    · cases positive <;> rfl
    · rw [measuredMetrics,checkedMetrics,ih,same_measure reader]
      cases positive <;> simp [savedMeasure,measureMinimum,readMetric,positiveUnit]
      all_goals repeat' split
      all_goals first | rfl | (simp_all <;> omega)

/-- The Rust constructor consumes four positive integers followed by the two gaps. -/
def pageMetrics (reader : SavedReader) (page : JsonDatum) : Except String (List Int) :=
  let fields := pageInputs (signedField page)
  match reader with
  | .rust => checkedMetrics fields
  | _ => measuredMetrics reader fields

/-- Scalar validation includes the field diagnostic even on a page with several errors. -/
theorem page_metrics (reader : SavedReader) (page : JsonDatum) :
    pageMetrics reader page = pageMetrics .spec page := by
  cases reader <;> simp [pageMetrics,measured_metrics]

/-- A negative line gap follows the missing character count. -/
private theorem page_metrics_witness :
    pageMetrics .rust (.object [("em".toList,.number 8),("line_gap".toList,.number (-1))]) =
      pageMetrics .spec (.object [("em".toList,.number 8),("line_gap".toList,.number (-1))]) :=
  page_metrics .rust (.object [("em".toList,.number 8),("line_gap".toList,.number (-1))])

/-- Rust reads the first limit from the orphan setting before looking up the widow setting. -/
def rustOrphanField : String := "orphan_minimum_lines"

/-- Narrowing followed by a zero check has the same bounds as the positive count readers. -/
def checkedMinimum (reader : SavedReader) (n : Int) : Bool :=
  match reader with
  | .rust => decide (0 ≤ n ∧ n ≤ 65535) && !decide (n = 0)
  | .ocaml => !(decide (n < 1) || decide (n > 65535))
  | _ => decide (1 ≤ n ∧ n ≤ 65535)

/-- A zero value is invalid even though conversion to an unsigned short succeeds. -/
private theorem checked_minimum (reader : SavedReader) (n : Int) :
    checkedMinimum reader n = checkedMinimum .spec n := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [checkedMinimum] <;> omega

/-- Only an absent limit selects one line. -/
def lineMinimum (reader : SavedReader) : Option JsonDatum → Option Nat
  | none => some 1
  | some (.number n) => if checkedMinimum reader n then some n.toNat else none
  | some _ => none

/-- Fail at the first invalid line count and retain both values on success. -/
def lineMinima (reader : SavedReader) (page : JsonDatum) : Except String (Nat × Nat) := do
  let first := match reader with | .rust => rustOrphanField | _ => "orphan_minimum_lines"
  let some orphan := lineMinimum reader (noteMember first page)
    | .error "invalid page orphan_minimum_lines"
  let some widow := lineMinimum reader (noteMember "widow_minimum_lines" page)
    | .error "invalid page widow_minimum_lines"
  return (orphan,widow)

/-- Each reader keeps the order of the two paragraph limits and their diagnostics. -/
theorem line_minima (reader : SavedReader) (page : JsonDatum) :
    lineMinima reader page = lineMinima .spec page := by
  have limit : lineMinimum reader = lineMinimum .spec := by
    funext value
    rcases value with _ | item
    · rfl
    · cases item <;> try rfl
      simp only [lineMinimum,checked_minimum reader]
  unfold lineMinima
  rw [limit]
  cases reader <;> rfl

/-- The upper limit on the first field is valid and the second field is absent. -/
private theorem line_minima_witness :
    lineMinima .rust (.object [("orphan_minimum_lines".toList,.number 65535)]) =
      lineMinima .spec (.object [("orphan_minimum_lines".toList,.number 65535)]) :=
  line_minima .rust (.object [("orphan_minimum_lines".toList,.number 65535)])

/-- Test the products and sum for one axis after scalar validation.
Rust also constructs the solid grid before adding either gap. -/
def spanAllowed (reader : SavedReader) (body count gap : Nat) : Bool :=
  let cells := body * count
  let spaces := gap * (count - 1)
  match reader with
  | .rust => decide (cells ≤ 2147483647) && decide (spaces ≤ 2147483647) &&
      decide (cells + spaces ≤ 2147483647)
  | .haskell => decide (count * body + (count - 1) * gap ≤ 2147483647)
  | .ocaml => !decide (cells + spaces > 2147483647)
  | .racket => decide (cells + (count - 1) * gap ≤ 2147483647)
  | .spec => decide (cells + spaces ≤ 2147483647)

/-- Products of nonnegative lengths cannot overflow when their sum is representable. -/
theorem page_span (reader : SavedReader) (body count gap : Nat) :
    spanAllowed reader body count gap =
      decide (body * count + gap * (count - 1) ≤ 2147483647) := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [spanAllowed,Nat.mul_comm] <;> omega

/-- The solid extent fits but the interior gap makes the total too large. -/
private theorem page_span_witness :
    spanAllowed .rust 1073741823 2 2 =
      decide (1073741823 * 2 + 2 * ((2 : Nat) - 1) ≤ 2147483647) :=
  page_span .rust 1073741823 2 2

/-- Compute the line extent before either axis and exchange them only for vertical text. -/
def requestedAxes (reader : SavedReader) (vertical : Bool) (page : JsonDatum) : Option GridSize :=
  let em := noteNumber "em" page
  let characters := noteNumber "characters_per_line" page
  let lines := noteNumber "lines_per_column" page
  let columns := noteNumber "columns" page
  let lineGap := noteNumber "line_gap" page
  let columnGap := noteNumber "column_gap" page
  let measure := em * characters
  let inline := measure * columns + columnGap * (columns - 1)
  let block := em * lines + lineGap * (lines - 1)
  if spanAllowed reader em characters 0 && spanAllowed reader measure columns columnGap &&
      spanAllowed reader em lines lineGap then
    some (if vertical then (block,inline,measure) else (inline,block,measure))
  else none

/-- The checked axes agree on overflow as well as the successful physical dimensions. -/
theorem requested_axes (reader : SavedReader) (vertical : Bool) (page : JsonDatum) :
    requestedAxes reader vertical page = requestedAxes .spec vertical page := by
  simp only [requestedAxes,page_span]

/-- The two columns and 40 lines of JLReq §2.4.2 use an eight point character. -/
private def twoColumnPage : JsonDatum :=
  .object [("em".toList,.number 8),("characters_per_line".toList,.number 19),
    ("lines_per_column".toList,.number 40),("columns".toList,.number 2),
    ("line_gap".toList,.number 4),("column_gap".toList,.number 16)]

/-- Both readers obtain a horizontal extent of 320 and a vertical extent of 476. -/
private theorem requested_axes_witness :
    requestedAxes .haskell false twoColumnPage = requestedAxes .spec false twoColumnPage :=
  requested_axes .haskell false twoColumnPage

/-- The Rust adapter compares the requested edge with the page direction. -/
def rustWrongParallelMode (edge vertical : Bool) : Bool := edge != vertical

/-- Reject unknown edges before matching the two vertical and two horizontal choices. -/
def parallelDirection (reader : SavedReader) (side : String) (vertical : Bool) : Bool :=
  let top := side == "head" || side == "foot"
  let outside := side == "right" || side == "fore-edge"
  match reader with
  | .rust => (top || outside) && !(rustWrongParallelMode top vertical)
  | .haskell | .racket => if vertical then top else outside
  | .ocaml => (vertical && top) || (!vertical && outside)
  | .spec => if vertical then top else outside

/-- In either direction, an unsupported side is never a valid area. -/
theorem parallel_direction (reader : SavedReader) (side : String) (vertical : Bool) :
    parallelDirection reader side vertical = parallelDirection .spec side vertical := by
  have disjoint : ((side == "head" || side == "foot") && (side == "right" || side == "fore-edge")) = false := by
    by_cases a : side = "head"
    · subst side
      decide
    by_cases b : side = "foot"
    · subst side
      decide
    simp [a,b]
  unfold parallelDirection
  generalize (side == "head" || side == "foot") = top at *
  generalize (side == "right" || side == "fore-edge") = outside at *
  cases top <;> cases outside <;> cases vertical <;> cases reader <;>
    first | rfl | contradiction

/-- A vertical footnote uses the bottom edge. -/
private theorem parallel_direction_witness :
    parallelDirection .rust "foot" true = parallelDirection .spec "foot" true :=
  parallel_direction .rust "foot" true

/-- Check each intermediate extent that the adapter narrows to a signed integer. -/
def parallelFits (reader : SavedReader) (body cell count inline clearance : Nat) : Bool :=
  let extra := cell * count + clearance
  match reader with
  | .rust => cell < body && decide (cell * count ≤ 2147483647) && decide (clearance ≤ 2147483647) &&
      decide (extra ≤ 2147483647) && decide (inline + extra ≤ 2147483647)
  | .haskell => decide (cell < body ∧ inline + cell * count + clearance ≤ 2147483647)
  | .ocaml => decide (cell * count ≤ 2147483647) &&
      !(decide (cell ≥ body) || decide (inline + cell * count + clearance > 2147483647))
  | .racket => decide (cell < body) && decide (inline + cell * count + clearance ≤ 2147483647)
  | .spec => decide (cell < body ∧ inline + extra ≤ 2147483647)

/-- The combined page fits precisely when every required sum fits and the note cell is smaller. -/
theorem parallel_fits (reader : SavedReader) (body cell count inline clearance : Nat) :
    parallelFits reader body cell count inline clearance =
      parallelFits .spec body cell count inline clearance := by
  apply Bool.eq_iff_iff.mpr
  cases reader <;> simp [parallelFits] <;> omega

/-- Increasing the clearance by one would exceed the page limit. -/
private theorem parallel_fits_witness :
    parallelFits .rust 8 5 2 16 2147483621 = parallelFits .spec 8 5 2 16 2147483621 :=
  parallel_fits .rust 8 5 2 16 2147483621

/-- The area accepts only measurements, spacing, and its two placement choices. -/
def parallelKeys : SavedCheck
  | .object fields =>
    fields.all fun entry =>
      ["edge","em","characters_per_line","line_gap","note_gap","clearance","adjustment"].contains
        (String.ofList entry.1)
  | _ => false

/-- Only an absent optional length selects the default. -/
def areaDistance (reader : SavedReader) (area : JsonDatum) (key : String) (fallback : Nat) : Option Nat :=
  match noteMember key area with
  | none => some fallback
  | some v => if savedMeasure reader .extent v then readOrdinal (some v) else none

/-- Keep the measured length, line and paragraph gaps, clearance, and adjustment flag for placement. -/
def readParallelArea (reader : SavedReader) (vertical : Bool) (body inline : Nat) (area : JsonDatum) :
    Option (String × Nat × Nat × Nat × Nat × Nat × Bool) := do
  if !(parallelKeys area) then return ← none
  let edge ← ruleString (noteField "edge" area)
  guard (parallelDirection reader edge vertical)
  guard (savedMeasure reader .dimension (noteField "em" area))
  guard (savedMeasure reader .dimension (noteField "characters_per_line" area))
  let cell := noteNumber "em" area
  let count := noteNumber "characters_per_line" area
  let line ← areaDistance reader area "line_gap" ((cell + 1) / 2)
  let gap ← areaDistance reader area "note_gap" line
  let clearance ← areaDistance reader area "clearance" (body + body)
  let unit ← match noteMember "adjustment" area with
    | none => some "page"
    | some v => ruleString v
  guard (unit == "page" || (vertical && unit == "spread"))
  guard (parallelFits reader body cell count inline clearance)
  return (edge,cell,cell * count,line,gap,clearance,unit == "spread")

/-- A valid area retains all seven settings, including an explicit zero. -/
theorem read_parallel_area (reader : SavedReader) (vertical : Bool) (body inline : Nat) (area : JsonDatum) :
    readParallelArea reader vertical body inline area =
      readParallelArea .spec vertical body inline area := by
  simp only [readParallelArea,areaDistance,same_measure reader,parallel_direction reader,parallel_fits reader]

/-- The odd cell rounds its half gap up and the explicit clearance stays zero. -/
def adjacentBand : JsonDatum :=
  .object [("edge".toList,.text "head".toList),("em".toList,.number 5),
    ("characters_per_line".toList,.number 3),("clearance".toList,.number 0),
    ("adjustment".toList,.text "spread".toList)]

/-- The third entry is the width of three note cells. -/
private theorem adjacent_band_size :
    readParallelArea .spec true 8 38 adjacentBand = some ("head",5,15,3,3,0,true) := by
  rfl

/-- A vertical headnote can move to the facing page. -/
private theorem read_parallel_area_witness :
    readParallelArea .racket true 8 38 adjacentBand = readParallelArea .spec true 8 38 adjacentBand :=
  read_parallel_area .racket true 8 38 adjacentBand

/-- Values obtained from the validated length of a parallel note line. -/
structure NoteBand where
  /-- The em used to measure each note character. -/
  cell : Nat
  /-- The number of whole characters on a line. -/
  cells : Nat

/-- The native readers round the note measure down to whole characters.
The Rust adapter already holds an integral measure. -/
def bandMeasure (reader : SavedReader) (band : NoteBand) (width : Nat) : Option Nat :=
  let span := band.cell * band.cells
  match reader with
  | .rust => if width != band.cell then none else some span
  | .haskell => if width == band.cell then some (max 1 (span - span % width)) else none
  | .ocaml => if band.cell != width then none else some (max 1 (span - span % width))
  | .racket => if !(band.cell == width) then none else some (max 1 (span - span % width))
  | .spec => if band.cell == width then some span else none

/-- The common measure has no remainder whenever the page reserves a positive number of cells. -/
theorem band_measure (reader : SavedReader) (band : NoteBand) (width : Nat)
    (positive : 0 < band.cell * band.cells) :
    bandMeasure reader band width = bandMeasure .spec band width := by
  by_cases same : width = band.cell
  · subst width
    have large : 1 ≤ band.cell * band.cells := positive
    cases reader <;> simp [bandMeasure,Nat.mul_mod_right,Nat.max_eq_right large]
  · cases reader <;> simp [bandMeasure,same,Ne.symm same]

/-- Two four-unit characters occupy eight units. -/
private theorem band_measure_witness :
    bandMeasure .haskell ⟨4,2⟩ 4 = bandMeasure .spec ⟨4,2⟩ 4 :=
  band_measure .haskell ⟨4,2⟩ 4 (by decide)

/-- Report a missing area before checking fields of a parallel note.
The other two kinds still depend on the direction of the page. -/
def measuredKind (reader : SavedReader) (page : Option Bool) (area : Option NoteBand)
    (kind : String) (width : Nat) : String ⊕ (Bool ⊕ Nat) :=
  if kind == "parallel" then
    match page,area with
    | some _,some band =>
      match bandMeasure reader band width with
      | some size => .inr (.inr size)
      | none => .inl "invalid parallel note"
    | _,_ => .inl "a parallel note requires a reserved area on the page"
  else
    match noteKind page kind with
    | .inl error => .inl error
    | .inr side => .inr (.inl side)

/-- Request dispatch agrees for any direction, missing page, kind, and measured cell. -/
theorem measured_kind (reader : SavedReader) (page : Option Bool) (area : Option NoteBand)
    (kind : String) (width : Nat) (valid : ∀ b ∈ area, 0 < b.cell * b.cells) :
    measuredKind reader page area kind width = measuredKind .spec page area kind width := by
  cases area with
  | none => cases page <;> rfl
  | some band =>
    have h := band_measure reader band width (valid band rfl)
    cases page <;> simp [measuredKind,h]

/-- A mismatched cell fails even if the area has room for the note. -/
private theorem measured_kind_witness :
    measuredKind .ocaml (some false) (some ⟨4,2⟩) "parallel" 5 =
      measuredKind .spec (some false) (some ⟨4,2⟩) "parallel" 5 :=
  measured_kind .ocaml (some false) (some ⟨4,2⟩) "parallel" 5 (by simp [Option.mem_def])

/-- The note discriminator that selects a separate area. -/
def parallelLabel : String := "parallel"

/-- Success on the parallel branch identifies the page, cell and full reserved length. -/
theorem parallel_selection (reader : SavedReader) (page : Option Bool) (area : Option NoteBand)
    (kind : String) (width size : Nat) (valid : ∀ b ∈ area, 0 < b.cell * b.cells) :
    measuredKind reader page area kind width = .inr (.inr size) ↔
      kind = parallelLabel ∧ page.isSome = true ∧
      ∃ b ∈ area, b.cell = width ∧ b.cell * b.cells = size := by
  rw [measured_kind reader page area kind width valid]
  unfold parallelLabel
  by_cases h : kind = "parallel"
  · subst kind
    cases page <;> cases area <;> simp [measuredKind,bandMeasure,Option.mem_def]
    split <;> simp_all
  · cases hn : noteKind page kind <;> simp [measuredKind,h,hn]

/-- A vertical page can host a note at its head. -/
private theorem parallel_selection_witness :
    measuredKind .rust (some true) (some ⟨4,2⟩) "parallel" 4 = .inr (.inr 8) ↔
      "parallel" = "parallel" ∧ (some true).isSome = true ∧
      ∃ b ∈ some (NoteBand.mk 4 2), b.cell = 4 ∧ b.cell * b.cells = 8 :=
  parallel_selection .rust (some true) (some ⟨4,2⟩) "parallel" 4 8 (by simp [Option.mem_def])

/-- A required positive integer field gives its positive ordinal value. -/
theorem note_dimension (area : JsonDatum) (key : String)
    (good : savedMeasure .spec .dimension (noteField key area) = true) :
    0 < noteNumber key area := by
  unfold noteField at good
  unfold noteNumber
  cases h : noteMember key area with
  | none => simp [h,savedMeasure] at good
  | some v =>
    cases v <;> simp [h,savedMeasure,measureMinimum] at good
    have pos := of_decide_eq_true good.1
    simp [readOrdinal,show (0 : Int) ≤ _ from Int.le_trans (by decide : (0 : Int) ≤ 1) pos]
    omega

/-- The character count in the reserved area. -/
def bandCells (area : JsonDatum) : Nat :=
  noteNumber "characters_per_line" area

/-- An accepted area provides the exact positive measure used to compose parallel note text. -/
theorem parallel_area_measure (reader : SavedReader) (vertical : Bool) (body inline : Nat)
    (area : JsonDatum) (edge : String) (cell span line gap clearance : Nat) (spread : Bool)
    (accepted : readParallelArea reader vertical body inline area =
      some (edge,cell,span,line,gap,clearance,spread)) :
    0 < span ∧ measuredKind reader (some vertical)
      (some ⟨cell,bandCells area⟩) parallelLabel cell = .inr (.inr span) := by
  unfold bandCells parallelLabel
  rw [read_parallel_area] at accepted
  unfold readParallelArea at accepted
  split at accepted
  · contradiction
  simp only [bind,Option.bind_eq_some_iff] at accepted
  obtain ⟨key,_,_,_,_,em,_,chars,_,_,_,_,_,_,remaining⟩ := accepted
  simp [guard] at em chars
  have positive := Nat.mul_pos (note_dimension area "em" em)
    (note_dimension area "characters_per_line" chars)
  have shape : noteNumber "em" area = cell ∧
      noteNumber "em" area * noteNumber "characters_per_line" area = span := by
    split at remaining <;>
      simp only [Option.bind_eq_some_iff,pure,Option.some.injEq,Prod.mk.injEq] at remaining <;>
      obtain ⟨_,_,_,_,_,_,_,h,k,_⟩ := remaining <;>
      exact ⟨h,k⟩
  obtain ⟨rfl,rfl⟩ := shape
  refine ⟨positive,?_⟩
  have h := band_measure reader ⟨noteNumber "em" area,noteNumber "characters_per_line" area⟩
    (noteNumber "em" area) positive
  simp only [measuredKind,beq_self_eq_true,↓reduceIte,h]
  simp [bandMeasure]

/-- The three-cell vertical example reserves the full fifteen units. -/
private theorem parallel_area_measure_witness :
    0 < 15 ∧ measuredKind .spec (some true)
      (some ⟨5,noteNumber "characters_per_line" adjacentBand⟩) "parallel" 5 = .inr (.inr 15) :=
  parallel_area_measure .spec true 8 38 adjacentBand "head" 5 15 3 3 0 true adjacent_band_size


/-- Read the optional band separately from the note paragraphs. -/
def pageParallelArea (page : JsonDatum) : Option JsonDatum :=
  noteMember "parallel_area" page

/-- Obtain the size of the already validated body cell. -/
def gridBodyCell (page : JsonDatum) : Nat :=
  noteNumber "em" page

/-- Expand the inline axis only.
The body measure remains the length of one column. -/
def parallelGrid (reader : SavedReader) (vertical : Bool) (size : GridSize) (page : JsonDatum) :
    Option GridSize := do
  let some area := pageParallelArea page | return size
  let (width,height,measure) := size
  let inline := if vertical then height else width
  let (_,_,span,_,_,clearance,_) ← readParallelArea reader vertical (gridBodyCell page) inline area
  let extra := span + clearance
  return if vertical then (width,height + extra,measure) else (width + extra,height,measure)

/-- Every reader agrees about the presence of an area and the resulting physical dimensions. -/
theorem parallel_grid (reader : SavedReader) (vertical : Bool) (size : GridSize) (page : JsonDatum) :
    parallelGrid reader vertical size page = parallelGrid .spec vertical size page := by
  simp only [parallelGrid,read_parallel_area reader]

/-- A headnote adds fifteen units to the height of the page. -/
private theorem parallel_grid_witness :
    parallelGrid .ocaml true (8,38,16) (.object [("em".toList,.number 8),("parallel_area".toList,adjacentBand)]) =
      parallelGrid .spec true (8,38,16) (.object [("em".toList,.number 8),("parallel_area".toList,adjacentBand)]) :=
  parallel_grid .ocaml true (8,38,16) (.object [("em".toList,.number 8),("parallel_area".toList,adjacentBand)])

/-- A successful read changes exactly one edge by the area width and clearance. -/
theorem parallel_dimensions (reader : SavedReader) (vertical : Bool) (width height measure : Nat)
    (page area : JsonDatum) (side : String) (cell span line gap clearance : Nat) (spread : Bool)
    (present : pageParallelArea page = some area)
    (placed : readParallelArea .spec vertical (gridBodyCell page)
      (if vertical then height else width) area = some (side,cell,span,line,gap,clearance,spread)) :
    parallelGrid reader vertical (width,height,measure) page =
      some (width + (if vertical then 0 else span + clearance),
            height + (if vertical then span + clearance else 0),measure) := by
  rw [parallel_grid reader]
  simp only [parallelGrid,present,placed]
  cases vertical <;> rfl

/-- A clearance of zero still reserves every cell in the band. -/
private theorem parallel_dimensions_witness :
    parallelGrid .haskell true (8,38,16)
      (.object [("em".toList,.number 8),("parallel_area".toList,adjacentBand)]) = some (8,53,16) :=
  parallel_dimensions .haskell true 8 38 16
    (.object [("em".toList,.number 8),("parallel_area".toList,adjacentBand)]) adjacentBand
    "head" 5 15 3 3 0 true rfl adjacent_band_size

/-- Decode the selected page without consulting the body of the document. -/
def readPage (reader : SavedReader) (request page : JsonDatum) : Except String RequestedGrid := do
  let vertical ← pageDirection reader request
  if !pageKeys page then return ← .error "invalid page"
  let _ ← pageMetrics reader page
  let some size := requestedAxes reader vertical page
    | .error "page dimension exceeds i32"
  let _ ← lineMinima reader page
  let some expanded := parallelGrid reader vertical size page
    | .error "invalid parallel note area"
  if !(noteMember "labels" page).all (requestedLabels reader) then
    return ← .error "invalid page labels"
  let columns := noteNumber "columns" page
  if h : columns < 2147483648 then
    return .page expanded ⟨columns,h⟩
  else .error "invalid page columns"

/-- An absent page selects continuous layout without reading the writing mode. -/
def readGrid (reader : SavedReader) (request : JsonDatum) : Except String RequestedGrid :=
  if !objectBody (some request) then .error "document must be an object" else
  match noteMember "page" request with
  | none => .ok .continuous
  | some page => readPage reader request page

/-- All readers obtain the same dimensions and column bound or the same first error. -/
theorem requested_grid (reader : SavedReader) (request : JsonDatum) :
    readGrid reader request = readGrid .spec request := by
  have labels : requestedLabels reader = requestedLabels .spec := funext (requested_labels reader)
  simp only [readGrid,readPage,page_direction reader,page_metrics reader,requested_axes reader,
    line_minima reader,parallel_grid reader,labels]

/-- The writing direction selects whether the longer axis measures the width or the height. -/
private def verticalRequest : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,twoColumnPage)]

/-- The page settings can be decoded before looking for the blocks. -/
private theorem requested_grid_witness :
    readGrid .rust verticalRequest = readGrid .spec verticalRequest :=
  requested_grid .rust verticalRequest

/-- A failed request read suppresses comparison with the request but preserves the shape check. -/
def requestedGrid (reader : SavedReader) (request : JsonDatum) : RequestedGrid :=
  (readGrid reader request).toOption.getD .invalid

/-- Validate a recorded response directly against a request with no precomputed grid. -/
def requestGeometry (reader : SavedReader) (request expected : JsonDatum) : Bool :=
  savedDocument reader (requestedGrid reader request) expected

/-- Refusals, continuous results and paged results agree even when the requested page is malformed. -/
theorem request_geometry (reader : SavedReader) (request expected : JsonDatum) :
    requestGeometry reader request expected = requestGeometry .spec request expected := by
  unfold requestGeometry requestedGrid
  rw [requested_grid reader,saved_document reader]

/-- A refusal can be checked before the blocks of a vertical document are read. -/
private theorem request_geometry_witness :
    requestGeometry .racket verticalRequest refusedTable = requestGeometry .spec verticalRequest refusedTable :=
  request_geometry .racket verticalRequest refusedTable

/-- Each engine checks paragraph records and document geometry with its own validators. -/
def recordedChecks (reader : SavedReader) : RecordedCheck :=
  (savedParagraph reader, requestGeometry reader)

/-- Neither protocol version requires agreement about saved responses as a hypothesis. -/
theorem recorded_checks (reader : SavedReader) :
    recordedChecks reader = recordedChecks .spec := by
  refine Prod.ext ?_ ?_
  · change savedParagraph reader = savedParagraph .spec
    funext value
    obtain ⟨rust,hs,ml,rk⟩ := saved_paragraph value
    cases reader
    · rfl
    · exact rust
    · exact hs
    · exact ml
    · exact rk
  · funext request expected
    exact request_geometry reader request expected

/-- The OCaml validators cover both measured document and paragraph answers. -/
private theorem recorded_checks_witness :
    recordedChecks .ocaml = recordedChecks .spec :=
  recorded_checks .ocaml

/-- Mark only requests that pass both the envelope and any saved response. -/
def recordedProbe : JsonContent :=
  requestSpec (recordedChecks .spec) (fun _ _ _ _ => .inr "accepted")

/-- The marker counts handoffs after checking recorded responses, including the requested grid. -/
def recordedStream (chunks : List (List UInt8)) : Transcript :=
  readStream (send (jsonResponse recordedProbe)) chunks

/-- A suite entry with a complete envelope, a rule name and an invalid saved response. -/
private def badExpected : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/2\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"x\",\"request\":{},\"rules\":[\"2.4.2\"],\"expected\":null}\n".toUTF8.data.toList

/-- Supply each native stream with its own two checks before passing control to the request reader. -/
def recordedRun (reader : SavedReader) (next : RequestContent) : List (List UInt8) → Transcript :=
  match reader with
  | .rust => rustWire (recordedChecks .rust,next)
  | .haskell => haskellWire (recordedChecks .haskell,next)
  | .ocaml => ocamlWire (recordedChecks .ocaml,next)
  | .racket => racketWire (recordedChecks .racket,next)
  | .spec => readStream (send (jsonResponse (requestSpec (recordedChecks .spec) next)))

/-- The complete prefix through recorded response validation agrees with the specification. -/
theorem recorded_run (reader : SavedReader) (next : RequestContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    recordedRun reader next chunks = recordedRun .spec next parts := by
  have common := stream_partition (send (jsonResponse (requestSpec (recordedChecks .spec) next))) chunks parts bytes
  cases reader with
  | spec => exact common
  | rust =>
    rw [recordedRun,recorded_checks .rust,rustWire,rust_messages,(reader_answers _).1,(request_answers _ _).1]
    exact common
  | haskell =>
    rw [recordedRun,recorded_checks .haskell,haskellWire,haskell_messages,(reader_answers _).2.1,(request_answers _ _).2.1]
    exact common
  | ocaml =>
    rw [recordedRun,recorded_checks .ocaml,ocamlWire,ocaml_messages,(reader_answers _).2.2.1,(request_answers _ _).2.2.1]
    exact common
  | racket =>
    rw [recordedRun,recorded_checks .racket,racketWire,racket_messages,(reader_answers _).2.2.2,(request_answers _ _).2.2.2]
    exact common

/-- A valid header reaches the body reader before the invalid suffix is diagnosed. -/
private theorem recorded_run_witness :
    recordedRun .haskell keepName [headerBytes,[255],[10]] =
      recordedRun .spec keepName [headerBytes,[255,10]] :=
  recorded_run .haskell keepName [headerBytes,[255],[10]] [headerBytes,[255,10]] rfl

/-- A rejection by the suite reader precedes any possible reply from the body reader. -/
private theorem recorded_failure (next : RequestContent) (line : Nat) (value : JsonDatum)
    (error : String) (failed : recordedProbe line value = .inl error) :
    requestSpec (recordedChecks .spec) next line value = .inl error := by
  unfold recordedProbe requestSpec requestAnswer at failed
  split at failed
  · next index rejected => exact (request_diagnostic _ _ _ _ rejected next).trans failed
  · contradiction

/-- JSON syntax, duplicate keys, numeric range and suite checks all run before the body. -/
private theorem recorded_json (next : RequestContent) (line : Nat) (chars : List Char)
    (error : String) (failed : jsonResponse recordedProbe line chars = .inl error) :
    jsonResponse (requestSpec (recordedChecks .spec) next) line chars = .inl error := by
  unfold jsonResponse at failed ⊢
  split at failed
  · exact failed
  · simp only [jsonLine] at failed ⊢
    split at failed
    · exact recorded_failure next _ _ _ failed
    all_goals exact failed

/-- If no request passes recorded validation, the body reader cannot affect any transcript component. -/
theorem recorded_independence (reader : SavedReader) (next : RequestContent)
    (chunks : List (List UInt8)) (early : (recordedStream chunks).1 = []) :
    readStream (send (jsonResponse (requestSpec (recordedChecks reader) next))) chunks =
      recordedStream chunks := by
  rw [recorded_checks reader]
  refine failure_prefix _ _ chunks ?_ early
  intro line chars error failed
  unfold send at failed ⊢
  split at failed
  · next message rejected => rw [recorded_json next _ _ _ rejected]; exact failed
  · contradiction

/-- The suite record fails on the saved answer and returns the exact diagnostic and status. -/
private theorem bad_recording :
    recordedStream [badExpected] = ([],diagnostic "line 1: invalid expected response",2) := by
  decide +kernel

/-- A null document response cannot pass validation even though the envelope is complete. -/
private theorem recorded_independence_witness :
    readStream (send (jsonResponse (requestSpec (recordedChecks .racket) keepName))) [badExpected] =
      recordedStream [badExpected] :=
  recorded_independence .racket keepName [badExpected] (by rw [bad_recording])

/-- For every input and a common body handler, all six pairs agree through saved answer validation. -/
theorem recorded_delivery_pairs (next : RequestContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten)
    (rkBytes : r.flatten = k.flatten) :
    recordedRun .rust next r = recordedRun .haskell next h ∧
    recordedRun .rust next r = recordedRun .ocaml next o ∧
    recordedRun .rust next r = recordedRun .racket next k ∧
    recordedRun .haskell next h = recordedRun .ocaml next o ∧
    recordedRun .haskell next h = recordedRun .racket next k ∧
    recordedRun .ocaml next o = recordedRun .racket next k := by
  rw [recorded_run .rust _ r r rfl,recorded_run .haskell _ h r hsBytes.symm,
    recorded_run .ocaml _ o r mlBytes.symm,recorded_run .racket _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- A second record is split at each byte after a complete header. -/
private theorem recorded_delivery_pairs_witness :
    recordedRun .rust keepName [headerBytes,[123,125,10]] =
      recordedRun .haskell keepName [headerBytes,[123],[125,10]] ∧
    recordedRun .rust keepName [headerBytes,[123,125,10]] =
      recordedRun .ocaml keepName [headerBytes,[123,125],[10]] ∧
    recordedRun .rust keepName [headerBytes,[123,125,10]] =
      recordedRun .racket keepName [headerBytes,[123],[125],[10]] ∧
    recordedRun .haskell keepName [headerBytes,[123],[125,10]] =
      recordedRun .ocaml keepName [headerBytes,[123,125],[10]] ∧
    recordedRun .haskell keepName [headerBytes,[123],[125,10]] =
      recordedRun .racket keepName [headerBytes,[123],[125],[10]] ∧
    recordedRun .ocaml keepName [headerBytes,[123,125],[10]] =
      recordedRun .racket keepName [headerBytes,[123],[125],[10]] :=
  recorded_delivery_pairs keepName
    [headerBytes,[123,125,10]] [headerBytes,[123],[125,10]]
    [headerBytes,[123,125],[10]] [headerBytes,[123],[125],[10]] rfl rfl rfl

/-- Even unrelated body readers agree when the input cannot reach them after recorded validation. -/
theorem recorded_error_pairs (rust hs ml rk : RequestContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten)
    (rkBytes : r.flatten = k.flatten) (early : (recordedStream r).1 = []) :
    recordedRun .rust rust r = recordedRun .haskell hs h ∧
    recordedRun .rust rust r = recordedRun .ocaml ml o ∧
    recordedRun .rust rust r = recordedRun .racket rk k ∧
    recordedRun .haskell hs h = recordedRun .ocaml ml o ∧
    recordedRun .haskell hs h = recordedRun .racket rk k ∧
    recordedRun .ocaml ml o = recordedRun .racket rk k := by
  rw [recorded_run .rust _ r r rfl,recorded_run .haskell _ h r hsBytes.symm,
    recorded_run .ocaml _ o r mlBytes.symm,recorded_run .racket _ k r rkBytes.symm]
  simp only [recordedRun]
  rw [recorded_independence .spec rust r early,recorded_independence .spec hs r early,
    recorded_independence .spec ml r early,recorded_independence .spec rk r early]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- A complete envelope with a malformed saved answer keeps all four distinct handlers idle. -/
private theorem recorded_error_pairs_witness :
    recordedRun .rust (distinctReaders 1).2 [badExpected] =
      recordedRun .haskell (distinctReaders 2).2 [[],badExpected] ∧
    recordedRun .rust (distinctReaders 1).2 [badExpected] =
      recordedRun .ocaml (distinctReaders 3).2 [badExpected,[]] ∧
    recordedRun .rust (distinctReaders 1).2 [badExpected] =
      recordedRun .racket (distinctReaders 4).2 [[],badExpected,[]] ∧
    recordedRun .haskell (distinctReaders 2).2 [[],badExpected] =
      recordedRun .ocaml (distinctReaders 3).2 [badExpected,[]] ∧
    recordedRun .haskell (distinctReaders 2).2 [[],badExpected] =
      recordedRun .racket (distinctReaders 4).2 [[],badExpected,[]] ∧
    recordedRun .ocaml (distinctReaders 3).2 [badExpected,[]] =
      recordedRun .racket (distinctReaders 4).2 [[],badExpected,[]] :=
  recorded_error_pairs (distinctReaders 1).2 (distinctReaders 2).2 (distinctReaders 3).2 (distinctReaders 4).2
    [badExpected] [[],badExpected]
    [badExpected,[]] [[],badExpected,[]] (by simp) (by simp) (by simp) (by rw [bad_recording])

/-- A document may contain only the seven fields read by the four decoders. -/
def documentKeys : SavedCheck
  | .object fields =>
    fields.all fun entry =>
      ["writing_mode","page","line_extent","blocks","notes","illustrations","tables"].contains (String.ofList entry.1)
  | _ => false

/-- Rust tests the two keys before reading a value from either of them. -/
def rustFrameConflict (page extent : Bool) : Bool := page == extent

/-- The two pattern matches and the two key tests distinguish absence from an explicit null. -/
def frameConflict (reader : SavedReader) (page extent : Bool) : Bool :=
  match reader with
  | .rust => rustFrameConflict page extent
  | .racket => page == extent
  | .haskell | .ocaml =>
    match page,extent with
    | true,false | false,true => false
    | _,_ => true
  | .spec => !(page ^^ extent)

/-- Both missing and both present cause the same failure in every reader. -/
theorem frame_conflict (reader : SavedReader) (page extent : Bool) :
    frameConflict reader page extent = decide (page = extent) := by
  cases reader <;> cases page <;> cases extent <;> rfl

/-- A pair of present keys has no preferred measure. -/
private theorem frame_conflict_witness :
    frameConflict .haskell true true = decide (true = true) :=
  frame_conflict .haskell true true

/-- The body reader needs both the original request and the admitted dimensions. -/
structure DocumentFrame where
  /-- The direction selects the physical axis for the line. -/
  vertical : Bool
  /-- The checked grid also records whether the document is continuous. -/
  grid : RequestedGrid
  /-- The line measure applies to each paragraph until the first layout adjustment. -/
  measure : Nat
  /-- Array order determines validation order. -/
  blocks : List JsonDatum

/-- A page supplies the computed measure.
A continuous document must provide a positive signed unit. -/
def documentMeasure (reader : SavedReader) (request : JsonDatum) (grid : RequestedGrid) : Except String Nat :=
  match grid with
  | .page size _ => .ok size.2.2
  | _ =>
    let width := noteField "line_extent" request
    if savedMeasure reader .dimension width then .ok (noteNumber "line_extent" request)
    else .error "invalid line_extent"

/-- The field conflict precedes every page or line measurement. -/
def frameMessage : String := "expected a page grid or a line extent"

/-- Read the required body array only after checking the direction and selected measure. -/
def readFrame (reader : SavedReader) (request : JsonDatum) : Except String DocumentFrame := do
  if !documentKeys request then return ← .error "unexpected document field"
  let vertical ← pageDirection reader request
  if frameConflict reader (savedPresent "page" request) (savedPresent "line_extent" request) then
    return ← .error frameMessage
  let grid ← readGrid reader request
  let measure ← documentMeasure reader request grid
  let .array blocks := noteField "blocks" request | .error "invalid blocks"
  return ⟨vertical,grid,measure,blocks⟩

/-- Every request yields the same first error or the same direction, grid, width and sequence of blocks. -/
theorem document_frame (reader : SavedReader) (request : JsonDatum) :
    readFrame reader request = readFrame .spec request := by
  simp only [readFrame,page_direction reader,frame_conflict,requested_grid reader,
    documentMeasure,same_measure reader]

/-- Both keys are present even when neither value is a usable measure. -/
private def ambiguousDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "horizontal-tb".toList),("page".toList,.null),("line_extent".toList,.number 0)]

/-- The malformed values and missing blocks cannot change the selected error. -/
private theorem document_frame_witness :
    readFrame .racket ambiguousDocument = readFrame .spec ambiguousDocument :=
  document_frame .racket ambiguousDocument

/-- A request conflicts when the page and the continuous measure have the same presence. -/
def ambiguousMeasure (request : JsonDatum) : Prop :=
  savedPresent "page" request = savedPresent "line_extent" request

/-- Neither a bad grid nor missing blocks can hide a conflict after a valid writing mode. -/
theorem frame_priority (reader : SavedReader) (request : JsonDatum) (vertical : Bool)
    (closed : documentKeys request = true) (axis : pageDirection .spec request = .ok vertical)
    (conflict : ambiguousMeasure request) :
    readFrame reader request = .error frameMessage := by
  unfold ambiguousMeasure at conflict
  rw [document_frame reader]
  simp [readFrame,closed,axis,frame_conflict,conflict]
  rfl

/-- A null page and a zero length produce a conflict before either individual diagnostic. -/
private theorem frame_priority_witness :
    readFrame .ocaml ambiguousDocument = .error frameMessage :=
  frame_priority .ocaml ambiguousDocument false rfl rfl rfl

/-- The envelope selects the original paragraph form or the document form with checked page inputs. -/
inductive FramedRequest where
  /-- A paragraph keeps the rules of the original version. -/
  | paragraph (request : JsonDatum)
  /-- A document retains its unexamined arrays for the next validation stage. -/
  | document (request : JsonDatum) (frame : DocumentFrame)

/-- A later stage may use the request position and identifier for either version. -/
abbrev FrameContent := Nat → String → FramedRequest → String ⊕ String

/-- Only a successfully checked document can invoke a block reader. -/
def frameAnswer (reader : SavedReader) (next : FrameContent) : RequestContent := fun line version id request =>
  if version == documentProtocol then
    match readFrame reader request with
    | .error reason => .inl (lineReason line reason)
    | .ok frame => next line id (.document request frame)
  else next line id (.paragraph request)

/-- Each native byte reader calls the document decoder associated with the same implementation. -/
def frameRun (reader : SavedReader) (next : FrameContent) : List (List UInt8) → Transcript :=
  recordedRun reader (frameAnswer reader next)

/-- The selected measure and block input are independent of chunk boundaries and the reader. -/
theorem frame_run (reader : SavedReader) (next : FrameContent) (chunks parts : List (List UInt8))
    (bytes : chunks.flatten = parts.flatten) :
    frameRun reader next chunks = frameRun .spec next parts := by
  have answer : frameAnswer reader next = frameAnswer .spec next := by
    funext line version id request
    simp only [frameAnswer,document_frame reader]
  unfold frameRun
  rw [answer,recorded_run reader _ _ _ bytes]

/-- A marker makes a successful call to the body reader observable in the response list. -/
def frameMarker : FrameContent := fun _ id _ => .inr id

/-- A complete envelope supplies two measures and no blocks. -/
private def badMeasure : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/2\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"p\",\"request\":{\"writing_mode\":\"horizontal-tb\",\"page\":null,\"line_extent\":0}}\n".toUTF8.data.toList

/-- The conflict is detected even when a chunk boundary precedes the first byte. -/
private theorem frame_run_witness :
    frameRun .rust frameMarker [[],badMeasure] = frameRun .spec frameMarker [badMeasure] :=
  frame_run .rust frameMarker [[],badMeasure] [badMeasure] (by simp)

/-- Check equality for each of the six unordered pairs, including every diagnostic and exit code. -/
def sixTranscripts (rust hs ml rk : Transcript) : Prop :=
  rust = hs ∧ rust = ml ∧ rust = rk ∧ hs = ml ∧ hs = rk ∧ ml = rk

/-- All pairs agree through the first array lookup for every byte sequence and every partition. -/
theorem frame_delivery_pairs (next : FrameContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten)
    (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (frameRun .rust next r) (frameRun .haskell next h)
      (frameRun .ocaml next o) (frameRun .racket next k) := by
  rw [frame_run .rust _ r r rfl,frame_run .haskell _ h r hsBytes.symm,
    frame_run .ocaml _ o r mlBytes.symm,frame_run .racket _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Include a prior successful request and fragment the final record. -/
private theorem frame_delivery_pairs_witness :
    sixTranscripts (frameRun .rust frameMarker [headerBytes,[255,10]])
      (frameRun .haskell frameMarker [headerBytes,[255],[10]])
      (frameRun .ocaml frameMarker [headerBytes,[255,10],[]])
      (frameRun .racket frameMarker [[],headerBytes,[255,10]]) :=
  frame_delivery_pairs frameMarker [headerBytes,[255,10]] [headerBytes,[255],[10]]
    [headerBytes,[255,10],[]] [[],headerBytes,[255,10]] rfl rfl rfl

/-- If both handlers stop on the same initial request errors, JSON decoding preserves the errors. -/
private theorem request_errors (initial actual : RequestContent)
    (same : ∀ n v i d e, initial n v i d = .inl e → actual n v i d = .inl e)
    (line : Nat) (chars : List Char) (error : String)
    (failed : jsonResponse (requestSpec (recordedChecks .spec) initial) line chars = .inl error) :
    jsonResponse (requestSpec (recordedChecks .spec) actual) line chars = .inl error := by
  unfold jsonResponse at failed ⊢
  split at failed
  · exact failed
  · simp only [jsonLine] at failed ⊢
    split at failed
    · unfold requestSpec requestAnswer at failed ⊢
      split at failed
      · exact failed
      · exact same _ _ _ _ _ failed
    all_goals exact failed

/-- An empty marker output means the document and paragraph readers never received a request. -/
private theorem frame_idle (next : FrameContent) (chunks : List (List UInt8))
    (early : (frameRun .spec frameMarker chunks).1 = []) :
    frameRun .spec next chunks = frameRun .spec frameMarker chunks := by
  have same : ∀ n v i d e, frameAnswer .spec frameMarker n v i d = .inl e →
      frameAnswer .spec next n v i d = .inl e := by
    intro n v i d e failed
    unfold frameAnswer at failed ⊢
    split at failed
    · next doc =>
      rw [ite_eq_left doc]
      split at failed
      · exact failed
      · contradiction
    · contradiction
  simp only [frameRun,recordedRun] at early ⊢
  refine failure_prefix _ _ chunks ?_ early
  intro n cs e failed
  unfold send at failed ⊢
  split at failed
  · next msg rejected => rw [request_errors _ _ same _ _ _ rejected]; exact failed
  · contradiction

/-- For an early error, every pair agrees even with different paragraph and block readers. -/
theorem frame_error_pairs (rust hs ml rk : FrameContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten)
    (rkBytes : r.flatten = k.flatten) (early : (frameRun .spec frameMarker r).1 = []) :
    sixTranscripts (frameRun .rust rust r) (frameRun .haskell hs h)
      (frameRun .ocaml ml o) (frameRun .racket rk k) := by
  rw [frame_run .rust _ r r rfl,frame_run .haskell _ h r hsBytes.symm,
    frame_run .ocaml _ o r mlBytes.symm,frame_run .racket _ k r rkBytes.symm]
  rw [frame_idle rust r early,frame_idle hs r early,frame_idle ml r early,frame_idle rk r early]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The conflict is the first error on the wire, before any array access. -/
private theorem bad_measure_error :
    frameRun .spec frameMarker [badMeasure] =
      ([],diagnostic "line 1: expected a page grid or a line extent",2) := by
  decide +kernel

/-- A downstream reader returning a distinguishable string for any valid request. -/
private def markedFrame (number : Nat) : FrameContent := fun _ _ _ => .inr (toString number)

/-- Four distinct responses would be possible if the conflicting document were accepted. -/
private theorem frame_error_pairs_witness :
    sixTranscripts (frameRun .rust (markedFrame 1) [badMeasure])
      (frameRun .haskell (markedFrame 2) [[],badMeasure])
      (frameRun .ocaml (markedFrame 3) [badMeasure,[]])
      (frameRun .racket (markedFrame 4) [[],badMeasure,[]]) :=
  frame_error_pairs (markedFrame 1) (markedFrame 2) (markedFrame 3) (markedFrame 4)
    [badMeasure] [[],badMeasure] [badMeasure,[]] [[],badMeasure,[]]
    (by simp) (by simp) (by simp) (by rw [bad_measure_error])

/-- Check a fixed set of permitted names.
Required fields are checked by their individual readers. -/
def closedInput (keys : List String) : SavedCheck
  | .object fields => fields.all fun field => keys.contains (String.ofList field.1)
  | _ => false

/-- The inner option distinguishes a missing dimension from an explicitly supplied distance. -/
def optionalUnit (reader : SavedReader) (kind : SavedMeasure) (value : JsonDatum) (key : String) :
    Option (Option Nat) :=
  match noteMember key value with
  | none => some none
  | some item =>
    if savedMeasure reader kind item then some (some (noteNumber key value)) else none

/-- An absent option supplies its default, while a present non-string fails. -/
def inputChoice (value : JsonDatum) (key fallback : String) (choices : List String) : Option String := do
  let some item := noteMember key value | return fallback
  let chosen ← ruleString item
  guard (choices.contains chosen)
  return chosen

/-- Rust accepts one additional indent beside the single-cell option. -/
def rustEndnoteIndent : Nat := 2

/-- The explicit paragraph indent of an endnote is measured in characters. -/
def validEndnoteIndent (reader : SavedReader) (indent : Nat) : Bool :=
  match reader with
  | .rust => indent == 1 || indent == rustEndnoteIndent
  | .haskell => decide (0 < indent ∧ indent ≤ 2)
  | .ocaml => !(indent != 1 && indent != 2)
  | .racket => decide (0 < indent) && !decide (2 < indent)
  | .spec => decide (indent = 1 ∨ indent = 2)

/-- All four endnote readers accept exactly the two documented paragraph indents. -/
theorem input_indent (reader : SavedReader) (indent : Nat) :
    validEndnoteIndent reader indent = decide (indent = 1 ∨ indent = 2) := by
  rw [Bool.eq_iff_iff]
  cases reader <;> simp [validEndnoteIndent,rustEndnoteIndent] <;> omega

/-- The ordinary two-cell indent is accepted. -/
private theorem input_indent_witness :
    validEndnoteIndent .rust 2 = decide (2 = 1 ∨ 2 = 2) :=
  input_indent .rust 2

/-- A first column requires a span of at least two columns.
The actual page width is checked after reading the other blocks. -/
def validBlockSpan (reader : SavedReader) (columns first : Option Nat) : Bool :=
  match reader with
  | .rust | .ocaml =>
    if columns.isNone && first.isNone then true else decide (2 ≤ columns.getD 0)
  | .haskell => (columns.map (fun n => decide (n ≥ 2))).getD first.isNone
  | .racket => !(columns.any (fun n => decide (n < 2)) || (first.isSome && columns.isNone))
  | .spec => match columns with
    | some count => decide (2 ≤ count)
    | none => first.isNone

/-- Presence and width are the only tests at the point a span is decoded. -/
theorem input_span (reader : SavedReader) (columns first : Option Nat) :
    validBlockSpan reader columns first = validBlockSpan .spec columns first := by
  rw [Bool.eq_iff_iff]
  cases columns <;> cases first <;> cases reader <;> simp [validBlockSpan]

/-- A supplied first column cannot turn an ordinary heading into a spanning heading. -/
private theorem input_span_witness :
    validBlockSpan .racket none (some 0) = validBlockSpan .spec none (some 0) :=
  input_span .racket none (some 0)

/-- Retain the data needed for each distinct placement rule. -/
inductive RequestedRole where
  /-- An ordinary paragraph can supply references to other blocks. -/
  | body
  /-- The heading occupies full lines in one or more columns. -/
  | heading (lines : Nat) (move : Bool) (boundary : String) (columns first : Option Nat)
  /-- A run-in or cut-in heading shares space with the following text. -/
  | shared (cut : Bool) (gap : Option Nat) (spacing : Option (Nat × Nat)) (compact : Bool)
  /-- A later check resolves the identifier and byte against preceding body clusters. -/
  | endnote (target : String) (offset : Nat) (cells : Option Nat) (indent : Nat) (gap : Option Nat)

/-- Read the anchor and three independent note settings, including their defaults. -/
def inputEndnote (reader : SavedReader) (value : JsonDatum) : Option RequestedRole := do
  guard (closedInput ["kind","id","text","anchor","first_line_characters","continuation_indent","line_gap"] value)
  let anchor := noteField "anchor" value
  guard (savedMark reader anchor)
  let target ← ruleString (noteField "block_id" anchor)
  let cells ← optionalUnit reader .dimension value "first_line_characters"
  let indent := (← optionalUnit reader .dimension value "continuation_indent").getD 2
  guard (validEndnoteIndent reader indent)
  let gap ← optionalUnit reader .extent value "line_gap"
  return .endnote target (noteNumber "offset" anchor) cells indent gap

/-- A spacing override requires both distances and may not carry any additional key. -/
def inputSpacing (reader : SavedReader) (value : JsonDatum) : Option (Option (Nat × Nat)) := do
  let some spacing := noteMember "spacing" value | return none
  guard (closedInput ["indent","line_gap"] spacing)
  guard (savedMeasure reader .extent (noteField "indent" spacing))
  guard (savedMeasure reader .extent (noteField "line_gap" spacing))
  return some (noteNumber "indent" spacing,noteNumber "line_gap" spacing)

/-- Only a cut-in heading may override spacing or request a compact foot. -/
def inputShared (reader : SavedReader) (cut : Bool) (value : JsonDatum) : Option RequestedRole := do
  let extra := if cut then ["spacing","compact_foot"] else []
  guard (closedInput (["kind","id","text","gap"] ++ extra) value)
  let gap ← optionalUnit reader .extent value "gap"
  let spacing ← inputSpacing reader value
  let compact ← match noteMember "compact_foot" value with
    | none => some false
    | some (.truth flag) => some flag
    | _ => none
  return .shared cut gap spacing compact

/-- The default heading may begin in the current column and may end an even page. -/
def inputHeading (reader : SavedReader) (value : JsonDatum) : Option RequestedRole := do
  guard (closedInput ["kind","id","text","line_span","column_span","first_column","even_page_end","break_before"] value)
  guard (savedMeasure reader .dimension (noteField "line_span" value))
  let even ← inputChoice value "even_page_end" "keep" ["keep","move"]
  let boundary ← inputChoice value "break_before" "auto" ["auto","column","page","recto","verso"]
  let columns ← optionalUnit reader .dimension value "column_span"
  let first ← optionalUnit reader .extent value "first_column"
  if !validBlockSpan reader columns first then return ← none
  return .heading (noteNumber "line_span" value) (even == "move") boundary columns first

/-- A malformed endnote has its own diagnostic even when it carries an unknown key. -/
def inputRole (reader : SavedReader) (value : JsonDatum) : Option RequestedRole :=
  match ruleString (noteField "kind" value) with
  | some "paragraph" => if closedInput ["kind","id","text"] value then some .body else none
  | some "run-in-heading" => inputShared reader false value
  | some "cut-in-heading" => inputShared reader true value
  | some "heading" => inputHeading reader value
  | some "endnote" => inputEndnote reader value
  | _ => none

/-- The five block kinds preserve all their decoded fields, including optional zeros. -/
theorem input_role (reader : SavedReader) (value : JsonDatum) :
    inputRole reader value = inputRole .spec value := by
  simp only [inputRole,inputShared,inputHeading,inputEndnote,inputSpacing,optionalUnit,
    same_measure reader,same_mark reader,input_indent,input_span reader]

/-- An explicit zero gap remains distinct from an absent one. -/
private def cutWithGap : JsonDatum :=
  .object [("kind".toList,.text "cut-in-heading".toList),("gap".toList,.number 0)]

/-- The witness preserves the gap while retaining the ordinary foot setting. -/
private theorem input_role_witness :
    inputRole .ocaml cutWithGap = inputRole .spec cutWithGap :=
  input_role .ocaml cutWithGap

/-- Requiring both document properties to be absent also rules out an explicit null override. -/
def freshGeometry (reader : SavedReader) (fields : List (List Char × JsonDatum)) : Bool :=
  match reader with
  | .haskell => fields.all fun item => item.1 != "line_extent".toList && item.1 != "writing_mode".toList
  | .rust | .ocaml | .racket =>
    !((memberValue "line_extent" fields).isSome || (memberValue "writing_mode" fields).isSome)
  | .spec => (memberValue "line_extent" fields).isNone && (memberValue "writing_mode" fields).isNone

/-- Reading both names has the same effect as testing every key in the object. -/
theorem fresh_geometry (reader : SavedReader) (fields : List (List Char × JsonDatum)) :
    freshGeometry reader fields = freshGeometry .spec fields := by
  cases reader
  · rfl
  · simp [freshGeometry]
  · induction fields with
    | nil => rfl
    | cons entry rest ih =>
      obtain ⟨key,value⟩ := entry
      unfold freshGeometry at ih ⊢
      rw [List.all_cons]
      simp only [ih,memberValue]
      by_cases width : key = "line_extent".toList
      · simp [width]
      · by_cases mode : key = "writing_mode".toList
        · simp [mode]
        · simp at width mode
          have notWidth : (key != "line_extent".toList) = true := bne_iff_ne.mpr width
          have notMode : (key != "writing_mode".toList) = true := bne_iff_ne.mpr mode
          rw [notWidth,notMode]
          simp [width,mode]
  · simp [freshGeometry]
  · simp [freshGeometry]

/-- An explicit null is rejected by lookup and by traversal. -/
private theorem fresh_geometry_witness :
    freshGeometry .haskell [("writing_mode".toList,.null)] = freshGeometry .spec [("writing_mode".toList,.null)] :=
  fresh_geometry .haskell [("writing_mode".toList,.null)]

/-- The paragraph reader sees a mapping with the two inherited fields.
Field order is immaterial to membership, lookup and the closed-object check. -/
def inheritedText (frame : DocumentFrame) (fields : List (List Char × JsonDatum)) : JsonDatum :=
  let mode := if frame.vertical then "vertical-rl" else "horizontal-tb"
  .object (("writing_mode".toList,.text mode.toList) :: ("line_extent".toList,.number frame.measure) :: fields)

/-- OCaml constructs the same mapping with the dimension first. -/
def reverseDimensions (frame : DocumentFrame) (fields : List (List Char × JsonDatum)) : JsonDatum :=
  let mode := if frame.vertical then "vertical-rl" else "horizontal-tb"
  .object (("line_extent".toList,.number frame.measure) :: ("writing_mode".toList,.text mode.toList) :: fields)

/-- The two argument orders used for inserting document dimensions agree on every field lookup. -/
theorem inherited_order (name : String) (frame : DocumentFrame) (fields : List (List Char × JsonDatum)) :
    noteMember name (inheritedText frame fields) =
      noteMember name (reverseDimensions frame fields) := by
  simp only [inheritedText,reverseDimensions,noteMember,memberValue]
  by_cases line : "line_extent".toList = name.toList
  · have distinct : "writing_mode".toList ≠ name.toList := by rw [← line]; decide
    rw [ite_eq_right distinct,ite_eq_left line,ite_eq_left line]
  · rw [ite_eq_right line,ite_eq_right line]

/-- The original identifier, role and measured paragraph are kept together. -/
structure PreparedBlock where
  /-- Block identifiers are nonempty and remain in input order. -/
  id : String
  /-- A paragraph, heading or endnote determines the later placement rules. -/
  role : RequestedRole
  /-- The two inherited fields have been inserted. -/
  text : JsonDatum

/-- Endnote text has an additional nonempty source constraint. -/
def PreparedBlock.endnote (block : PreparedBlock) : Bool :=
  match block.role with
  | .endnote .. => true
  | _ => false

/-- A role error comes before an identifier error or a conflicting paragraph setting. -/
def prepareBlock (reader : SavedReader) (frame : DocumentFrame) (value : JsonDatum) : Except String PreparedBlock := do
  let some role := inputRole reader value
    | .error (if ruleString (noteField "kind" value) == some "endnote" then "invalid endnote" else "invalid block")
  let some name := ruleString (noteField "id" value) | .error "invalid block id"
  if name.isEmpty then return ← .error "invalid block id"
  let .object fields := noteField "text" value | .error "invalid block text"
  if !freshGeometry reader fields then return ← .error "invalid block text"
  return ⟨name,role,inheritedText frame fields⟩

/-- All four readers agree before examining the contents of a paragraph. -/
theorem prepared_block (reader : SavedReader) (frame : DocumentFrame) (value : JsonDatum) :
    prepareBlock reader frame value = prepareBlock .spec frame value := by
  simp only [prepareBlock,input_role reader,fresh_geometry reader]

/-- A continuous horizontal document supplies a measure of twenty units. -/
def sampleFrame : DocumentFrame := ⟨false,.continuous,20,[]⟩

/-- A valid block with a short source that will be checked at the next stage. -/
def bodyInput : JsonDatum :=
  .object [("kind".toList,.text "paragraph".toList),("id".toList,.text "p".toList),
    ("text".toList,.object [("source".toList,.text "a".toList)])]

/-- The caller receives the complete block, including both document parameters. -/
private theorem prepared_block_witness :
    prepareBlock .haskell sampleFrame bodyInput = prepareBlock .spec sampleFrame bodyInput :=
  prepared_block .haskell sampleFrame bodyInput

/-- The lookup of the inherited width succeeds in both orders. -/
private theorem inherited_order_witness :
    noteMember "line_extent" (inheritedText sampleFrame []) = noteMember "line_extent" (reverseDimensions sampleFrame []) :=
  inherited_order "line_extent" sampleFrame []

/-- Decode the paragraph and return its checked representation or its first field error. -/
abbrev TextCheck := JsonDatum → Except String JsonDatum

/-- The additional endnote test follows ordinary paragraph field validation. -/
def emptySource (value : JsonDatum) : Bool :=
  match noteField "source" value with
  | .text chars => chars.isEmpty
  | _ => false

/-- Each paragraph must be checked before any later block can produce a diagnostic. -/
def readBlock (reader : SavedReader) (check : TextCheck) (frame : DocumentFrame) (item : JsonDatum) :
    Except String PreparedBlock := do
  let prepared ← prepareBlock reader frame item
  let text ← check prepared.text
  if prepared.endnote && emptySource prepared.text then return ← .error "invalid endnote"
  return { prepared with text }

/-- Traverse the original array in order, stopping at the first failed read. -/
def readBlocks (reader : SavedReader) (check : TextCheck) (frame : DocumentFrame) :
    List JsonDatum → Except String (List PreparedBlock)
  | [] => .ok []
  | item :: rest => do
    let block ← readBlock reader check frame item
    let remaining ← readBlocks reader check frame rest
    return block :: remaining

/-- The result preserves both paragraph order and the first error for every finite block array. -/
theorem input_blocks (reader : SavedReader) (check : TextCheck) (frame : DocumentFrame) (items : List JsonDatum) :
    readBlocks reader check frame items = readBlocks .spec check frame items := by
  induction items with
  | nil => rfl
  | cons item tail ih => simp only [readBlocks,readBlock,prepared_block reader,ih]

/-- The second, malformed block is examined only after a successful paragraph. -/
private theorem input_blocks_witness :
    readBlocks .rust Except.ok sampleFrame [bodyInput,.null] = readBlocks .spec Except.ok sampleFrame [bodyInput,.null] :=
  input_blocks .rust Except.ok sampleFrame [bodyInput,.null]

/-- No suffix can replace a failed paragraph with a later block error or a partial answer. -/
theorem block_failure (reader : SavedReader) (check : TextCheck) (frame : DocumentFrame)
    (item : JsonDatum) (rest : List JsonDatum) (reason : String)
    (failed : readBlock .spec check frame item = .error reason) :
    readBlocks reader check frame (item :: rest) = .error reason := by
  rw [input_blocks reader,readBlocks,failed]
  rfl

/-- The first paragraph reports a bad size before the null block reports a malformed role. -/
private theorem block_failure_witness :
    readBlocks .ocaml (fun _ => .error "invalid size") sampleFrame [bodyInput,.null] = .error "invalid size" :=
  block_failure .ocaml (fun _ => .error "invalid size") sampleFrame bodyInput [.null] "invalid size" rfl

/-- Only the document branch reaches the remaining array readers. -/
inductive BlockRequest where
  /-- A version-one request keeps its own paragraph. -/
  | paragraph (request : JsonDatum)
  /-- All body blocks have passed the same ordered checks. -/
  | document (request : JsonDatum) (frame : DocumentFrame) (blocks : List PreparedBlock)

/-- Continue with the first unchecked array and the same request identity. -/
abbrev BlockContent := Nat → String → BlockRequest → String ⊕ String

/-- A document error keeps the input line number.
The header reader has already selected the protocol. -/
def blockAnswer (reader : SavedReader) (check : TextCheck) (next : BlockContent) : FrameContent :=
  fun line id input =>
    match input with
    | .paragraph value => next line id (.paragraph value)
    | .document request frame =>
      match readBlocks reader check frame frame.blocks with
      | .error reason => .inl (lineReason line reason)
      | .ok inputs => next line id (.document request frame inputs)

/-- Each engine runs the corresponding block decoder after its document header. -/
def blockRun (reader : SavedReader) (check : TextCheck) (next : BlockContent) : List (List UInt8) → Transcript :=
  frameRun reader (blockAnswer reader check next)

/-- The block traversal and framing commute with repartitioning an arbitrary byte stream. -/
theorem block_run (reader : SavedReader) (check : TextCheck) (next : BlockContent) (chunks parts : List (List UInt8))
    (bytes : chunks.flatten = parts.flatten) :
    blockRun reader check next chunks = blockRun .spec check next parts := by
  have equal : blockAnswer reader check next = blockAnswer .spec check next := by
    funext n i input
    cases input <;> simp only [blockAnswer,input_blocks reader]
  unfold blockRun
  rw [equal,frame_run reader _ _ _ bytes]

/-- A request with a nonempty block array and an invalid first block. -/
private def invalidBlock : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/2\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"p\",\"request\":{\"writing_mode\":\"vertical-rl\",\"line_extent\":1,\"blocks\":[null]}}\n".toUTF8.data.toList

/-- An observable handoff to the remaining request readers. -/
def blockMarker : BlockContent := fun _ name _ => .inr name

/-- An invalid block is rejected independently of the final empty chunk. -/
private theorem block_run_witness :
    blockRun .racket Except.ok blockMarker [invalidBlock,[]] = blockRun .spec Except.ok blockMarker [invalidBlock] :=
  block_run .racket Except.ok blockMarker [invalidBlock,[]] [invalidBlock] (by simp)

/-- With common paragraph and attachment readers, all six pairs preserve every response and terminal result. -/
theorem block_delivery_pairs (check : TextCheck) (next : BlockContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (blockRun .rust check next r) (blockRun .haskell check next h)
      (blockRun .ocaml check next o) (blockRun .racket check next k) := by
  rw [block_run .rust _ _ r r rfl,block_run .haskell _ _ h r hsBytes.symm,
    block_run .ocaml _ _ o r mlBytes.symm,block_run .racket _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Moving empty buffers around the invalid block cannot move the error. -/
private theorem block_delivery_pairs_witness :
    sixTranscripts (blockRun .rust Except.ok blockMarker [invalidBlock]) (blockRun .haskell Except.ok blockMarker [[],invalidBlock])
      (blockRun .ocaml Except.ok blockMarker [invalidBlock,[]]) (blockRun .racket Except.ok blockMarker [[],invalidBlock,[]]) :=
  block_delivery_pairs Except.ok blockMarker [invalidBlock] [[],invalidBlock] [invalidBlock,[]] [[],invalidBlock,[]]
    (by simp) (by simp) (by simp)

/-- A marker records the first point at which any paragraph or attachment reader could run. -/
def firstBlockProbe : FrameContent := fun line id input =>
  match input with
  | .paragraph _ => .inr id
  | .document _ frame =>
    match frame.blocks with
    | [] => .inr id
    | item :: _ =>
      match prepareBlock .spec frame item with
      | .error reason => .inl (lineReason line reason)
      | .ok _ => .inr id

/-- No replacement for the paragraph reader can change an error that precedes it. -/
private theorem first_block_error (check : TextCheck) (next : BlockContent)
    (n : Nat) (id : String) (input : FramedRequest) (error : String)
    (failed : firstBlockProbe n id input = .inl error) :
    blockAnswer .spec check next n id input = .inl error := by
  cases input with
  | paragraph => contradiction
  | document value frame =>
    simp only [firstBlockProbe,blockAnswer] at failed ⊢
    cases items : frame.blocks with
    | nil => rw [items] at failed; contradiction
    | cons head tail =>
      simp only [items] at failed
      cases selected : prepareBlock .spec frame head with
      | ok => rw [selected] at failed; contradiction
      | error reason =>
        rw [selected] at failed
        have first : readBlock .spec check frame head = .error reason := by
          rw [readBlock,selected]
          rfl
        rw [block_failure .spec check frame head tail reason first]
        exact failed

/-- Lift preservation of input errors through the document header, the JSON reader and stream delivery. -/
theorem frame_preserves (initial actual : FrameContent)
    (preserve : ∀ n i x e, initial n i x = .inl e → actual n i x = .inl e)
    (chunks : List (List UInt8)) (early : (frameRun .spec initial chunks).1 = []) :
    frameRun .spec actual chunks = frameRun .spec initial chunks := by
  have same : ∀ n v i d e, frameAnswer .spec initial n v i d = .inl e →
      frameAnswer .spec actual n v i d = .inl e := by
    intro n v i d e failed
    unfold frameAnswer at failed ⊢
    by_cases doc : (v == documentProtocol) = true
    · rw [ite_eq_left doc] at failed ⊢
      cases parsed : readFrame .spec d with
      | error => rw [parsed] at failed; exact failed
      | ok => rw [parsed] at failed; exact preserve _ _ _ _ failed
    · rw [ite_eq_right doc] at failed ⊢
      exact preserve _ _ _ _ failed
  simp only [frameRun,recordedRun] at early ⊢
  refine failure_prefix _ _ chunks ?_ early
  intro n cs e failed
  unfold send at failed ⊢
  split at failed
  · next msg rejected => rw [request_errors _ _ same _ _ _ rejected]; exact failed
  · contradiction

/-- Before the first text or attachment read, the outcome is independent of both later stages. -/
theorem block_independence (reader : SavedReader) (check : TextCheck) (next : BlockContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten)
    (early : (frameRun .spec firstBlockProbe parts).1 = []) :
    blockRun reader check next chunks = frameRun .spec firstBlockProbe parts := by
  rw [block_run reader _ _ _ _ bytes]
  exact frame_preserves _ _ (first_block_error check next) parts early

/-- A null block causes a fatal diagnostic after the envelope and width have passed. -/
private theorem invalid_block_result :
    frameRun .spec firstBlockProbe [invalidBlock] = ([],diagnostic "line 1: invalid block",2) := by
  decide +kernel

/-- A different text error could not have hidden the null block. -/
private theorem block_independence_witness :
    blockRun .haskell (fun _ => .error "invalid size") blockMarker [[],invalidBlock] =
      frameRun .spec firstBlockProbe [invalidBlock] :=
  block_independence .haskell (fun _ => .error "invalid size") blockMarker [[],invalidBlock] [invalidBlock]
    (by simp) (by rw [invalid_block_result])

/-- The six transcripts agree on these inputs even if each engine has unrelated later readers. -/
theorem block_error_pairs (check : SavedReader → TextCheck) (next : SavedReader → BlockContent)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten)
    (rkBytes : r.flatten = k.flatten) (early : (frameRun .spec firstBlockProbe r).1 = []) :
    sixTranscripts (blockRun .rust (check .rust) (next .rust) r)
      (blockRun .haskell (check .haskell) (next .haskell) h)
      (blockRun .ocaml (check .ocaml) (next .ocaml) o)
      (blockRun .racket (check .racket) (next .racket) k) := by
  rw [block_independence .rust _ _ r r rfl early,block_independence .haskell _ _ h r hsBytes.symm early,
    block_independence .ocaml _ _ o r mlBytes.symm early,block_independence .racket _ _ k r rkBytes.symm early]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- The witness selects a different field error in every text decoder. -/
private def differentText : SavedReader → TextCheck
  | .rust => fun _ => .error "invalid size"
  | .haskell => fun _ => .error "invalid frame"
  | .ocaml => fun _ => .error "invalid alignment"
  | .racket => fun _ => .error "invalid tab_stops"
  | .spec => Except.ok

/-- Every pair of text decoders would disagree if the block fields passed. -/
private theorem block_error_pairs_witness :
    sixTranscripts (blockRun .rust (differentText .rust) blockMarker [invalidBlock])
      (blockRun .haskell (differentText .haskell) blockMarker [[],invalidBlock])
      (blockRun .ocaml (differentText .ocaml) blockMarker [invalidBlock,[]])
      (blockRun .racket (differentText .racket) blockMarker [[],invalidBlock,[]]) :=
  block_error_pairs differentText (fun _ => blockMarker)
    [invalidBlock] [[],invalidBlock] [invalidBlock,[]] [[],invalidBlock,[]]
    (by simp) (by simp) (by simp) (by rw [invalid_block_result])

/-- Ranges refer to UTF-8 bytes, even when a cluster spans several scalars. -/
def haskellScalarBytes (c : Char) : Nat :=
  let code := c.toNat
  if code < 128 then 1 else if code < 2048 then 2 else if code < 65536 then 3 else 4

/-- GHC computes the same byte length at every transition between encoding widths. -/
private theorem scalar_bytes (c : Char) : haskellScalarBytes c = c.utf8Size := by
  simp only [haskellScalarBytes,Char.toNat,Char.utf8Size,UInt32.le_iff_toNat_le,UInt32.toNat_ofNatLT]
  repeat' split
  all_goals omega

/-- Include zero and the byte position after each complete scalar. -/
def haskellEdges (chars : List Char) : List Nat :=
  (chars.map haskellScalarBytes).scanl (· + ·) 0

/-- The running totals are precisely the lengths of all prefixes. -/
private theorem scanned_widths (chars : List Char) (start offset : Nat) :
    offset ∈ (chars.map haskellScalarBytes).scanl (· + ·) start ↔
      ∃ i, offset = start + (String.ofList (chars.take i)).utf8ByteSize := by
  induction chars generalizing start with
  | nil => simp
  | cons c rest ih =>
    simp only [List.map_cons,List.scanl_cons,List.mem_cons,ih,scalar_bytes]
    constructor
    · rintro (h|⟨i,h⟩)
      · exact ⟨0,by simp [h]⟩
      · exact ⟨i + 1,by simpa [String.ofList_cons,Nat.add_assoc] using h⟩
    · rintro ⟨_|i,h⟩
      · exact .inl (by simpa using h)
      · exact .inr ⟨i,by simpa [String.ofList_cons,Nat.add_assoc] using h⟩

/-- The sum used at the end of the Haskell traversal counts the actual source bytes. -/
private theorem width_sum (chars : List Char) :
    (chars.map haskellScalarBytes).sum = (String.ofList chars).utf8ByteSize := by
  induction chars <;> simp_all [scalar_bytes,String.ofList_cons]

/-- Rust tests both endpoints using the string boundary operation. -/
def rustBoundary (source : String) (offset : Nat) : Bool :=
  (String.Pos.Raw.mk offset).isValid source

/-- Set membership after scanning scalar widths is equivalent to a byte boundary test. -/
theorem haskell_boundary (chars : List Char) (offset : Nat) :
    (haskellEdges chars).contains offset = rustBoundary (String.ofList chars) offset := by
  apply Bool.eq_iff_iff.mpr
  simp [haskellEdges,scanned_widths,rustBoundary,String.Pos.Raw.isValid_ofList]

/-- The end of a supplementary scalar belongs to the set even after an embedded NUL. -/
private theorem haskell_boundary_witness :
    (haskellEdges ['\x00','𠮟']).contains 5 = rustBoundary (String.ofList ['\x00','𠮟']) 5 :=
  haskell_boundary _ _

/-- Racket rejects out-of-bounds slices and prefixes that cannot be decoded. -/
def racketBoundary (source : String) (offset : Nat) : Bool :=
  decide (offset ≤ source.utf8ByteSize) && (source.toByteArray.extract 0 offset).validateUTF8

/-- Checking the entire prefix recognizes exactly the valid positions in a decoded string. -/
theorem racket_boundary (source : String) (offset : Nat) :
    racketBoundary source offset = rustBoundary source offset := by
  apply Bool.eq_iff_iff.mpr
  simp only [racketBoundary,rustBoundary,Bool.and_eq_true,decide_eq_true_eq,
    ByteArray.validateUTF8_eq_true_iff,String.Pos.Raw.isValid_eq_true_iff,
    String.Pos.Raw.isValid_iff_isValidUTF8_extract_zero,String.Pos.Raw.le_iff]
  rfl

/-- A prefix ending inside a three-byte character fails on both paths. -/
private theorem racket_boundary_witness :
    racketBoundary "組版" 4 = rustBoundary "組版" 4 :=
  racket_boundary _ _

/-- OCaml rejects the interval reserved for continuation bytes. -/
def ocamlLeader (byte : UInt8) : Bool :=
  decide (byte < 128 ∨ byte ≥ 192)

/-- Only bytes below 248 can occur in the encoding of a Unicode scalar. -/
private theorem scalar_byte_bound (c : Char) (byte : UInt8)
    (occurs : byte ∈ String.utf8EncodeChar c) : byte.toNat < 248 := by
  simp only [String.utf8EncodeChar] at occurs
  repeat' split at occurs
  all_goals simp only [List.mem_cons,List.not_mem_nil,or_false] at occurs
  · subst byte
    apply Nat.lt_of_le_of_lt UInt8.toNat_ofNat_le
    omega
  · rcases occurs with rfl | rfl <;> apply Nat.lt_of_le_of_lt UInt8.toNat_ofNat_le <;> omega
  · rcases occurs with rfl | rfl | rfl <;> apply Nat.lt_of_le_of_lt UInt8.toNat_ofNat_le <;> omega
  · rcases occurs with rfl | rfl | rfl | rfl <;> apply Nat.lt_of_le_of_lt UInt8.toNat_ofNat_le <;> omega

/-- A decoded source cannot contain a byte in the invalid leading range. -/
private theorem encoded_byte_bound (chars : List Char) (i : Nat) (h : i < chars.utf8Encode.size) :
    chars.utf8Encode[i].toNat < 248 := by
  induction chars generalizing i with
  | nil => simp at h
  | cons c rest ih =>
    simp only [List.utf8Encode_cons (c := c) (l := rest)] at h ⊢
    by_cases inside : i < [c].utf8Encode.size
    · rw [ByteArray.getElem_append_left inside]
      simp only [List.utf8Encode_singleton,List.getElem_toByteArray]
      exact scalar_byte_bound _ _ (List.getElem_mem ..)
    · rw [ByteArray.getElem_append_right (Nat.le_of_not_lt inside)]
      exact ih _ _

/-- The OCaml numeric test and the UTF-8 leading patterns agree on every possible source byte. -/
private theorem ocaml_leader (byte : UInt8) (bound : byte.toNat < 248) :
    ocamlLeader byte = true ↔ byte.IsUTF8FirstByte := by
  have table : ∀ n : Fin 256, n.val < 248 →
      (ocamlLeader (UInt8.ofNat n.val) = true ↔ (UInt8.ofNat n.val).IsUTF8FirstByte) := by
    decide +kernel
  simpa using table ⟨byte.toNat,byte.toNat_lt⟩ bound

/-- The last position is valid without reading a byte beyond the end. -/
def ocamlBoundary (source : String) (offset : Nat) : Bool :=
  if offset > source.utf8ByteSize then false
  else if offset = source.utf8ByteSize then true
  else if h : String.Pos.Raw.mk offset < source.rawEndPos then
    ocamlLeader (source.getUTF8Byte ⟨offset⟩ h)
  else false

/-- The OCaml reader and the string library agree even at and beyond the byte limit. -/
theorem ocaml_boundary (source : String) (offset : Nat) :
    ocamlBoundary source offset = rustBoundary source offset := by
  unfold ocamlBoundary rustBoundary String.Pos.Raw.isValid
  by_cases h : String.Pos.Raw.mk offset < source.rawEndPos
  · have small : offset < source.utf8ByteSize := h
    rw [ite_eq_right (by omega : ¬ offset > source.utf8ByteSize),
      ite_eq_right (Nat.ne_of_lt small),dite_eq_left h,dite_eq_left h]
    apply Bool.eq_iff_iff.mpr
    rw [decide_eq_true_eq]
    apply ocaml_leader
    rw [String.getUTF8Byte_eq_getElem]
    obtain ⟨chars,rfl⟩ := source.exists_eq_ofList
    simp only [String.toByteArray_ofList]
    exact encoded_byte_bound _ _ _
  · rw [dite_eq_right h,dite_eq_right h]
    have large : ¬ offset < source.utf8ByteSize := h
    change _ = decide (String.Pos.Raw.mk offset = String.Pos.Raw.mk source.utf8ByteSize)
    split <;> simp_all <;> omega

/-- Offset one points into the two-byte scalar, where the byte equals 128. -/
private theorem ocaml_boundary_witness : ocamlBoundary "Ā" 1 = rustBoundary "Ā" 1 :=
  ocaml_boundary _ _

/-- The Rust reader checks a positive range, its order, the source length and both endpoints. -/
def rustSpans (source : String) : Nat → List (Nat × Nat) → Bool
  | cursor, [] => cursor == source.utf8ByteSize
  | cursor, (a,b) :: rest =>
    if a ≥ b then false
    else if a != cursor || b > source.utf8ByteSize then false
    else if !rustBoundary source a || !rustBoundary source b then false
    else rustSpans source b rest

/-- Testing the string at each offset implements the specification over all scalar positions. -/
theorem rust_spans (chars : List Char) (cursor : Nat) (spans : List (Nat × Nat)) :
    rustSpans (String.ofList chars) cursor spans =
      clusterCoverage (haskellEdges chars) (String.ofList chars).utf8ByteSize cursor spans := by
  induction spans generalizing cursor with
  | nil => rfl
  | cons head tail ih =>
    obtain ⟨a,b⟩ := head
    rw [rustSpans,clusterCoverage,haskell_boundary,haskell_boundary,ih]

/-- The second endpoint splits a supplementary character. -/
private theorem rust_spans_witness :
    rustSpans (String.ofList ['a','𠮟']) 0 [(0,1),(1,4)] =
      clusterCoverage (haskellEdges ['a','𠮟']) 5 0 [(0,1),(1,4)] :=
  rust_spans _ _ _

/-- A valid boundary cannot address a byte beyond the source. -/
private theorem boundary_limit (source : String) (pos : Nat) (ok : rustBoundary source pos = true) :
    pos ≤ source.utf8ByteSize :=
  (String.Pos.Raw.isValid_eq_true_iff.mp ok).le_utf8ByteSize

/-- The accumulated position is already a valid boundary when the next item is read. -/
private theorem span_step (source : String) (cursor a b : Nat) (rest : List (Nat × Nat))
    (valid : rustBoundary source cursor = true) :
    rustSpans source cursor ((a,b) :: rest) =
      ((cursor == a && a < b && rustBoundary source b) && rustSpans source b rest) := by
  rw [rustSpans]
  by_cases eq : cursor = a
  · subst a
    by_cases small : cursor < b
    · by_cases endOk : rustBoundary source b = true
      · have bound := boundary_limit _ _ endOk
        simp [valid,small,endOk,Nat.not_le_of_lt small,Nat.not_lt_of_ge bound]
      · simp [valid,small,endOk]
    · simp [small,Nat.le_of_not_lt small]
  · simp [eq,Ne.symm eq]

/-- Opening the Haskell zip supplies the preceding range end for each item. -/
def haskellSpans (chars : List Char) (cursor : Nat) (spans : List (Nat × Nat)) : Bool :=
  let ends := cursor :: spans.map Prod.snd
  let checks := ends.zipWith (fun previous pair =>
    previous == pair.1 && pair.1 < pair.2 && (haskellEdges chars).contains pair.2) spans
  checks.all id &&
    cursor + (spans.map (fun pair => pair.2 - pair.1)).sum == (chars.map haskellScalarBytes).sum

/-- With contiguous nonempty ranges, summing their lengths is equivalent to testing the last offset. -/
theorem haskell_spans (chars : List Char) (cursor : Nat) (spans : List (Nat × Nat))
    (valid : rustBoundary (String.ofList chars) cursor = true) :
    haskellSpans chars cursor spans = rustSpans (String.ofList chars) cursor spans := by
  induction spans generalizing cursor with
  | nil => simp [haskellSpans,rustSpans,width_sum]
  | cons pair rest ih =>
    obtain ⟨a,b⟩ := pair
    rw [span_step _ _ _ _ _ valid]
    simp only [haskellSpans,List.map_cons,List.zipWith_cons_cons,List.all_cons,id_eq,
      List.sum_cons]
    rw [haskell_boundary]
    by_cases ea : cursor = a
    · subst a
      by_cases less : cursor < b
      · by_cases endOk : rustBoundary (String.ofList chars) b = true
        · have total (n : Nat) : cursor + (b - cursor + n) = b + n := by omega
          rw [← ih b endOk]
          simp [haskellSpans,less,endOk,total]
        · simp [endOk]
      · simp [less]
    · have no : (cursor == a) = false := by simpa using ea
      simp [no]

/-- Two adjacent ranges may cover a single scalar followed by several others. -/
private theorem haskell_spans_witness :
    haskellSpans ['字','A','B'] 0 [(0,3),(3,5)] =
      rustSpans (String.ofList ['字','A','B']) 0 [(0,3),(3,5)] :=
  haskell_spans _ _ _ rfl

/-- A failed check interrupts the native folds before the next range is processed. -/
def foldedSpans (boundary : Nat → Bool) : Nat → List (Nat × Nat) → Option Nat
  | cursor, [] => some cursor
  | cursor, (a,b) :: rest =>
    if cursor == a && cursor < b && boundary b then foldedSpans boundary b rest else none

/-- The surviving fold must return the exact byte count of the source. -/
theorem folded_spans (source : String) (cursor : Nat) (spans : List (Nat × Nat))
    (valid : rustBoundary source cursor = true) :
    (foldedSpans (rustBoundary source) cursor spans == some source.utf8ByteSize) =
      rustSpans source cursor spans := by
  induction spans generalizing cursor with
  | nil => simp [foldedSpans,rustSpans]
  | cons pair rest ih =>
    obtain ⟨a,b⟩ := pair
    rw [foldedSpans,span_step _ _ _ _ _ valid]
    split
    · rename_i accepted
      simp at accepted
      obtain ⟨⟨rfl,lt⟩,edge⟩ := accepted
      simp [lt,edge,ih b edge]
    · rename_i rejected
      simp at rejected
      by_cases eq : cursor = a
      · subst a
        by_cases lt : cursor < b
        · simp [lt,rejected rfl lt]
        · simp [lt]
      · simp [eq]

/-- A gap at the first byte is fatal even if the final range ends at the source length. -/
private theorem folded_spans_witness :
    (foldedSpans (rustBoundary "ab") 0 [(1,2)] == some (String.utf8ByteSize "ab")) =
      rustSpans "ab" 0 [(1,2)] :=
  folded_spans _ _ _ rfl

/-- A native reader either consumes all pairs or rejects the first gap or invalid endpoint. -/
def sourceCoverage (reader : SavedReader) (chars : List Char) (spans : List (Nat × Nat)) : Bool :=
  let source := String.ofList chars
  match reader with
  | .spec => clusterCoverage (haskellEdges chars) source.utf8ByteSize 0 spans
  | .rust => rustSpans source 0 spans
  | .haskell => haskellSpans chars 0 spans
  | .ocaml => foldedSpans (ocamlBoundary source) 0 spans == some source.utf8ByteSize
  | .racket => foldedSpans (racketBoundary source) 0 spans == some source.utf8ByteSize

/-- Every traversal accepts exactly the same byte partitions of the given source. -/
theorem source_coverage (reader : SavedReader) (chars : List Char) (spans : List (Nat × Nat)) :
    sourceCoverage reader chars spans = sourceCoverage .spec chars spans := by
  have initial : rustBoundary (String.ofList chars) 0 = true :=
    String.Pos.Raw.isValid_eq_true_iff.mpr String.Pos.Raw.isValid_zero
  cases reader with
  | spec => rfl
  | rust => exact rust_spans chars 0 spans
  | haskell => exact (haskell_spans chars 0 spans initial).trans (rust_spans chars 0 spans)
  | ocaml =>
    simp only [sourceCoverage,funext (ocaml_boundary (String.ofList chars))]
    exact (folded_spans _ _ _ initial).trans (rust_spans chars 0 spans)
  | racket =>
    simp only [sourceCoverage,funext (racket_boundary (String.ofList chars))]
    exact (folded_spans _ _ _ initial).trans (rust_spans chars 0 spans)

/-- A valid multi-scalar cluster may include both a NUL and a supplementary scalar. -/
private theorem source_coverage_witness :
    sourceCoverage .racket ['\x00','𠮟'] [(0,5)] = sourceCoverage .spec ['\x00','𠮟'] [(0,5)] :=
  source_coverage _ _ _

/-- Evaluate the last endpoint, preserving the initial zero for an empty paragraph. -/
def coveredEnd (cursor : Nat) (spans : List (Nat × Nat)) : Nat :=
  spans.foldl (fun _ pair => pair.2) cursor

/-- The last successfully checked endpoint is the source length. -/
private theorem span_end (source : String) (spans : List (Nat × Nat)) (cursor : Nat)
    (accepted : rustSpans source cursor spans = true) :
    coveredEnd cursor spans = source.utf8ByteSize := by
  induction spans generalizing cursor with
  | nil => exact beq_iff_eq.mp accepted
  | cons pair rest ih =>
    obtain ⟨a,b⟩ := pair
    rw [rustSpans] at accepted
    repeat' split at accepted
    all_goals first | contradiction | exact ih b accepted

/-- Haskell may use the last range for the endnote source test after coverage succeeds. -/
theorem covered_end (reader : SavedReader) (chars : List Char) (spans : List (Nat × Nat))
    (accepted : sourceCoverage reader chars spans = true) :
    coveredEnd 0 spans = (String.ofList chars).utf8ByteSize := by
  apply span_end
  rw [rust_spans]
  exact (source_coverage reader chars spans).symm.trans accepted

/-- The witness exercises both iterations of the fold. -/
private theorem covered_end_witness :
    coveredEnd 0 [(0,1),(1,5)] = (String.ofList ['a','𠮟']).utf8ByteSize :=
  covered_end .haskell _ _ (by decide +kernel)

/-- A continuation byte, a gap, a repeated endpoint and a truncated final range are all invalid. -/
private theorem source_negative_examples :
    sourceCoverage .ocaml ['Ā'] [(0,1),(1,2)] = false ∧
    sourceCoverage .haskell ['a','b'] [(1,2)] = false ∧
    sourceCoverage .racket ['a'] [(0,0),(0,1)] = false ∧
    sourceCoverage .rust ['𠮟','b'] [(0,4)] = false := by
  decide +kernel

/-- Every accepted JSON string contributes at most one scalar per consumed input character. -/
private theorem string_body_length (input : List Char) (token : Consumed (List Char) input)
    (ok : jsonStringBody input = some token) :
    token.value.length + token.rest.length < input.length := by
  cases input with
  | nil => simp [jsonStringBody] at ok
  | cons c tail =>
    rw [jsonStringBody] at ok
    split at ok
    · cases ok
      simp
    split at ok
    · contradiction
    split at ok
    · simp only [bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at ok
      obtain ⟨scalar,_,body,parsed,rfl⟩ := ok
      have size := string_body_length scalar.rest body parsed
      have shorter := scalar.shorter
      simp only [List.length_cons]
      omega
    · simp only [bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at ok
      obtain ⟨body,parsed,rfl⟩ := ok
      have size := string_body_length tail body parsed
      simp only [List.length_cons]
      omega
termination_by input.length
decreasing_by
  all_goals subst input
  · exact Nat.lt_succ_self _
  · exact Nat.lt_succ_of_lt scalar.shorter

/-- The bound includes the opening delimiter and the unused suffix. -/
theorem string_length (input : List Char) (token : Consumed (List Char) input)
    (ok : jsonString input = some token) :
    token.value.length + token.rest.length + 2 ≤ input.length := by
  simp only [jsonString,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at ok
  obtain ⟨openMark,_,body,read,rfl⟩ := ok
  have shorter := openMark.shorter
  have size := string_body_length _ _ read
  dsimp only
  omega

/-- The surrogate pair has twelve input characters, with a comma after the closing quote. -/
private def encodedPair : List Char := "\"\\ud842\\udf9f\",".toList

/-- The concrete scanner consumes the pair and leaves the comma for its caller. -/
private theorem encoded_pair_read :
    jsonString encodedPair = some ⟨['𠮟'],[','],by decide⟩ := by
  have parsed : (jsonString encodedPair).map (fun t => (t.value,t.rest)) =
      some (['𠮟'],[',']) := by decide +kernel
  obtain ⟨⟨value,rest,short⟩,ok,eq⟩ := Option.map_eq_some_iff.mp parsed
  simp only [Prod.mk.injEq] at eq
  obtain ⟨rfl,rfl⟩ := eq
  exact ok

/-- One scalar survives and the suffix still counts toward the original input length. -/
private theorem string_length_witness :
    (['𠮟'] : List Char).length + [','].length + 2 ≤ encodedPair.length :=
  string_length encodedPair _ encoded_pair_read

/-- Each scalar occupies at least one byte and at most four. -/
private theorem encoded_widths (chars : List Char) :
    chars.length ≤ (String.ofList chars).utf8ByteSize ∧
      (String.ofList chars).utf8ByteSize ≤ 4 * chars.length := by
  induction chars with
  | nil => simp
  | cons c rest ih =>
    have positive := c.utf8Size_pos
    have small := c.utf8Size_le_four
    simp only [List.length_cons,String.ofList_cons,String.utf8ByteSize_append,String.utf8ByteSize_singleton]
    omega

/-- A single line holds at most 1048576 scalars before escape processing.
Even the conservative four-byte bound fits in a signed 32-bit source index. -/
def boundedDatum : JsonDatum → Bool
  | .text chars => decide ((String.ofList chars).utf8ByteSize ≤ 4194304)
  | .number n => decide (-9223372036854775808 ≤ n ∧ n < 9223372036854775808)
  | .object fields => (fields.map fun field => boundedDatum field.2).all id
  | .array items => (items.map boundedDatum).all id
  | _ => true
decreasing_by
  all_goals simp_wf
  · have bound := List.sizeOf_lt_of_mem (by assumption : field ∈ fields)
    cases field
    simp at *
    omega
  · have bound := List.sizeOf_lt_of_mem (by assumption : _ ∈ items)
    omega

/-- The request handoff also requires unique keys and protocol integers. -/
def wireDomain (value : JsonDatum) : Bool :=
  boundedDatum value && uniqueKeys value && integerValues value

/-- Every recursive call reads a suffix of a message that has already passed the line limit. -/
private def withinLine {α : Type} (scan : JsonScan α) (p : α → Prop) : Prop :=
  ∀ input token, scan input = some token → input.length ≤ 1048576 → p token.value

/-- Whitespace never increases the number of available characters. -/
private theorem within_space {α : Type} {scan : JsonScan α} {p : α → Prop} (ok : withinLine scan p) :
    withinLine (skipJsonSpace scan) p := by
  intro input token success bound
  simp only [skipJsonSpace,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
  obtain ⟨first,parse,rfl⟩ := success
  exact ok _ first parse (Nat.le_trans (json_space_length input) bound)

/-- Each later value follows a consumed member, optional space and a comma. -/
private theorem within_members {α : Type} {scan : JsonScan α} {p : α → Prop}
    (close : Char) (ok : withinLine scan p) :
    withinLine (jsonMembers close scan) (fun items => ∀ i ∈ items, p i) := by
  intro input
  induction input using jsonMembers.induct (α := α) with
  | case1 input ih =>
    intro token parsed bound
    rw [jsonMembers] at parsed
    simp only [bind,Option.bind_eq_some_iff] at parsed
    obtain ⟨first,h,parsed⟩ := parsed
    have good := within_space ok _ _ h bound
    split at parsed
    · contradiction
    · rename_i c tail space
      split at parsed
      · cases parsed
        simpa using good
      · split at parsed
        · simp only [Option.bind_eq_some_iff] at parsed
          obtain ⟨rest,more,done⟩ := parsed
          cases done
          simp [good]
          apply ih first c tail space rest more
          have short := first.shorter
          have skipped := json_space_length first.rest
          rw [space,List.length_cons] at skipped
          omega
        · contradiction

/-- A closing bracket can terminate an empty collection without a value read. -/
private theorem within_collection {α : Type} {scan : JsonScan α} {p : α → Prop}
    (close : Char) (ok : withinLine scan p) :
    withinLine (jsonCollection close scan) (fun items => ∀ i ∈ items, p i) := by
  intro input token success bound
  unfold jsonCollection at success
  split at success
  · cases success
    simp
  · exact within_members close ok input token success bound

/-- Reading the name and colon leaves a shorter suffix for the value. -/
private theorem within_field {scan : JsonScan JsonItem} (ok : withinLine scan (fun i => boundedDatum i.value = true)) :
    withinLine (jsonField scan) (fun field => boundedDatum field.2.value = true) := by
  intro input token success bound
  simp only [jsonField,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
  obtain ⟨name,_,colon,_,item,h,rfl⟩ := success
  exact ok _ item h (Nat.le_trans (Nat.le_of_lt (Nat.lt_trans colon.shorter name.shorter)) bound)

/-- The accumulator is converted only after checking the sign and both endpoints. -/
private theorem decoded_signed (negative : Bool) (magnitude : Nat) (fraction exponent : Bool)
    (n : Int) (selected : integerToken negative magnitude fraction exponent = some n) :
    -9223372036854775808 ≤ n ∧ n < 9223372036854775808 := by
  cases negative <;> simp [integerToken] at selected <;> omega

/-- Every decoded integer falls inside the signed wire domain.
Other numeric tokens stay marked for rejection. -/
private theorem decimal_bound (chars : List Char) (num : JsonItem) (ok : decimalToken chars = some num) :
    boundedDatum num.value = true := by
  simp only [decimalToken,bind,Option.bind_eq_some_iff] at ok
  obtain ⟨⟨whole,rest⟩,_,⟨fraction,tail⟩,_,power,_,ok⟩ := ok
  split at ok
  · rename_i n selected
    cases ok
    simp only [jsonLeaf,boundedDatum,decide_eq_true_eq]
    exact decoded_signed _ _ _ _ n selected
  · cases ok
    simp [boundedDatum]

/-- All literals fit, including strings with escapes and numbers at either signed endpoint. -/
private theorem within_atom : withinLine (jsonAtom decimalToken) (fun i => boundedDatum i.value = true) := by
  intro input token success bound
  unfold jsonAtom at success
  split at success
  · unfold jsonKeyword at success
    split at success <;> cases success
    simp [jsonLeaf,boundedDatum]
  · unfold jsonKeyword at success
    split at success <;> cases success
    simp [jsonLeaf,boundedDatum]
  · unfold jsonKeyword at success
    split at success <;> cases success
    simp [jsonLeaf,boundedDatum]
  · simp only [bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
    obtain ⟨value,read,rfl⟩ := success
    have short := string_length _ value read
    have width := (encoded_widths value.value).2
    simp only [jsonLeaf,boundedDatum,decide_eq_true_eq]
    omega
  · cases input with
    | nil => contradiction
    | cons c tail =>
      simp only [jsonNumber,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
      obtain ⟨num,h,rfl⟩ := success
      exact decimal_bound _ num h

/-- The line constraint descends through every level of the array and object grammar. -/
private theorem within_value (depth : Nat) :
    withinLine (jsonValue decimalToken depth) (fun i => boundedDatum i.value = true) := by
  induction depth with
  | zero => exact within_space within_atom
  | succ depth ih =>
    rw [jsonValue]
    apply within_space
    intro input token success bound
    dsimp only at success
    split at success
    · simp only [jsonArray,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
      obtain ⟨openMark,_,items,h,rfl⟩ := success
      have children := within_collection ']' ih _ items h (Nat.le_trans (Nat.le_of_lt openMark.shorter) bound)
      simpa [jsonGroup,boundedDatum,List.all_eq_true] using children
    · simp only [jsonObject,bind,Option.bind_eq_some_iff,pure,Option.some.injEq] at success
      obtain ⟨openMark,_,fields,h,rfl⟩ := success
      have children := within_collection '}' (within_field ih) _ fields h (Nat.le_trans (Nat.le_of_lt openMark.shorter) bound)
      simpa [jsonGroup,boundedDatum,List.all_eq_true] using children
    · exact within_atom input token success bound

/-- A parsed line cannot hide an oversized source or an out-of-range signed value at any depth. -/
theorem bounded_json (depth : Nat) (input : List Char) (item : JsonItem)
    (parsed : jsonText depth input = some item) (bound : input.length ≤ 1048576) :
    boundedDatum item.value = true := by
  simp only [jsonText,scanText,bind,Option.bind_eq_some_iff] at parsed
  obtain ⟨token,h,parsed⟩ := parsed
  split at parsed
  · cases parsed
    exact within_value depth input token h bound
  · contradiction

/-- The witness contains an object, an array, a supplementary character and the least integer. -/
private def nestedMessage : List Char := "{\"x\":[\"𠮟\",-9223372036854775808]}".toList

/-- The parser accepts the example at its exact nesting limit. -/
private theorem nested_present : (jsonText 2 nestedMessage).isSome = true := by
  decide +kernel

/-- Use the actual parsed value to instantiate the bound. -/
private theorem bounded_json_witness :
    boundedDatum ((jsonText 2 nestedMessage).get nested_present).value = true :=
  bounded_json 2 nestedMessage _ (Option.some_get nested_present).symm (by decide)

/-- A projected field keeps all the bounds checked on its enclosing object. -/
theorem field_domain (fields : List (List Char × JsonDatum)) (key : String) (value : JsonDatum)
    (valid : wireDomain (.object fields) = true) (found : memberValue key fields = some value) :
    wireDomain value = true := by
  simp only [wireDomain,boundedDatum,uniqueKeys,integerValues,Bool.and_eq_true,decide_eq_true_eq] at valid
  obtain ⟨⟨bounded,fresh,unique⟩,integers⟩ := valid
  have distinct := (count_bound (fields.map Prod.fst)).2.mp (by simpa using fresh)
  have member := (member_exact key fields value distinct).mp found
  simp only [List.all_map,List.all_eq_true,Function.comp_apply,id_eq] at bounded unique integers
  simp only [wireDomain,Bool.and_eq_true]
  exact ⟨⟨bounded _ member,unique _ member⟩,integers _ member⟩

/-- The projection preserves the text even after an earlier field. -/
private theorem field_domain_witness :
    wireDomain (.text ['文']) = true :=
  field_domain [(['a'],.null),(['b'],.text ['文'])] "b" _ (by simp [wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide) (by rfl)

/-- Each array member is independently usable at the next decoding step. -/
theorem item_domain (items : List JsonDatum) (value : JsonDatum)
    (valid : wireDomain (.array items) = true) (member : value ∈ items) :
    wireDomain value = true := by
  simp only [wireDomain,boundedDatum,uniqueKeys,integerValues,List.all_map,List.all_eq_true,
    Function.comp_apply,id_eq,Bool.and_eq_true] at valid
  exact Bool.and_eq_true_iff.mpr ⟨Bool.and_eq_true_iff.mpr ⟨valid.1.1 _ member,valid.1.2 _ member⟩,valid.2 _ member⟩

/-- Signed lower and upper bounds may occur together in an array. -/
private theorem item_domain_witness :
    wireDomain (.number 9223372036854775807) = true :=
  item_domain [.number (-9223372036854775808),.number 9223372036854775807] _
    (by simp [wireDomain,boundedDatum,uniqueKeys,integerValues] <;> decide) (List.mem_cons_of_mem _ (List.mem_cons_self ..))

/-- The protocol guards make all other outcomes independent of the JSON handler. -/
private theorem domain_answers (left right : JsonContent)
    (agree : ∀ n value, wireDomain value = true → left n value = right n value)
    (line : Nat) (chars : List Char) (bound : chars.length ≤ 1048576) :
    jsonResponse left line chars = jsonResponse right line chars := by
  unfold jsonResponse
  cases parsed : jsonText 127 chars with
  | none => rfl
  | some item =>
    obtain ⟨depth,keys,values⟩ := json_traversals _ _ _ parsed
    have small := bounded_json _ _ _ parsed bound
    simp only [jsonLine,numberStatus,jsonFault,Bool.true_and,depth,decide_true]
    cases duplicate : item.scopes.any repeated with
    | true => rfl
    | false =>
      cases other : item.outside with
      | true => rfl
      | false =>
        exact agree line item.value (by simp only [wireDomain,small,keys.mpr duplicate,values.mpr other,Bool.and_self])

/-- A decoded line contains no more scalars than the raw byte count. -/
private theorem decode_length (raw : List UInt8) (chars : List Char)
    (read : decode ⟨raw.toArray⟩ = some chars) : chars.length ≤ raw.length := by
  have count := (encoded_widths chars).1
  rw [String.utf8ByteSize,String.toByteArray_ofList,(decode_exact _ _).mp read] at count
  change chars.length ≤ raw.toArray.size at count
  simpa using count

/-- A request reader is called only with an object whose strings and signed numbers fit. -/
private theorem request_domain (checks : RecordedCheck) (left right : RequestContent)
    (agree : ∀ line version name fields, wireDomain (.object fields) = true →
      left line version name (.object fields) = right line version name (.object fields))
    (line : Nat) (value : JsonDatum) (valid : wireDomain value = true) :
    requestSpec checks left line value = requestSpec checks right line value := by
  cases value with
  | object fields =>
    cases issue : earliest (envelopeChecks (recordedCase checks) (.object fields)) with
    | some n => rw [request_diagnostic _ _ _ _ issue,request_diagnostic _ _ _ _ issue]
    | none =>
      obtain ⟨v,id,body,_,_,_,_,request,answer⟩ := request_success checks fields issue
      rw [answer,answer]
      exact agree _ _ _ _ (field_domain fields "request" _ valid request)
  | _ => rfl

/-- Only material already buffered for the current record is eligible for dispatch. -/
private theorem finite_dispatch (left right : Handler)
    (agree : ∀ n chars, chars.length ≤ 1048576 → left n chars = right n chars)
    (s : Reader) (limit : s.bytes.length ≤ 1048576) :
    dispatch left s = dispatch right s ∧ (dispatch left s).bytes.length ≤ 1048576 := by
  unfold dispatch
  dsimp only
  cases decoded : decode ⟨s.bytes.reverse.toArray⟩ with
  | none => exact ⟨rfl,limit⟩
  | some chars =>
    have bound : chars.length ≤ 1048576 := by
      have le := decode_length _ _ decoded
      exact Nat.le_trans le (by simpa using limit : s.bytes.reverse.length ≤ 1048576)
    dsimp only
    rw [agree _ _ bound]
    constructor
    · rfl
    · repeat' split
      all_goals first | exact limit | exact Nat.zero_le _

/-- The byte counter and LF reset preserve the line bound through every stream state. -/
private theorem finite_step (left right : Handler)
    (agree : ∀ n chars, chars.length ≤ 1048576 → left n chars = right n chars)
    (s : Reader) (limit : s.bytes.length ≤ 1048576) (b : UInt8) :
    byteStep left s b = byteStep right s b ∧ (byteStep left s b).bytes.length ≤ 1048576 := by
  unfold byteStep
  dsimp only
  split
  · exact ⟨rfl,limit⟩
  split
  · exact ⟨rfl,limit⟩
  split
  · exact finite_dispatch left right agree _ limit
  split
  · exact ⟨rfl,limit⟩
  · refine ⟨rfl,?_⟩
    change (b :: s.bytes).length ≤ 1048576
    rw [List.length_cons]
    omega

/-- Reader equality only needs handler equality on lines within the transport limit. -/
theorem bounded_stream (left right : Handler)
    (agree : ∀ n chars, chars.length ≤ 1048576 → left n chars = right n chars)
    (chunks : List (List UInt8)) :
    readStream left chunks = readStream right chunks := by
  have same (s : Reader) (limit : s.bytes.length ≤ 1048576) (bytes : List UInt8) :
      close left (feed left s bytes) = close right (feed right s bytes) := by
    induction bytes generalizing s with
    | nil =>
      change close left s = close right s
      unfold close
      rw [(finite_dispatch left right agree s limit).1]
    | cons b rest ih =>
      obtain ⟨step,ok⟩ := finite_step left right agree s limit b
      change close left (feed left (byteStep left s b) rest) =
        close right (feed right (byteStep right s b) rest)
      rw [← step,ih _ ok]
  unfold readStream
  rw [read_chunks,read_chunks]
  exact same _ (by decide) _

/-- The two handlers would return different statuses outside the reachable length range. -/
private theorem bounded_stream_witness :
    readStream (fun _ _ => .inr [10]) [[65,10],[66]] =
      readStream (fun _ cs => if cs.length ≤ 1048576 then .inr [10] else .inl [10]) [[65,10],[66]] :=
  bounded_stream _ _ (by intro n cs bound; simp [bound]) _

/-- Stream equality requires agreement only for well-formed objects within the actual input domain.
The two transport partitions, the decoder and the downstream functions can all differ. -/
theorem recorded_domain (reader : SavedReader) (left right : RequestContent)
    (agree : ∀ line version name fields, wireDomain (.object fields) = true →
      left line version name (.object fields) = right line version name (.object fields))
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    recordedRun reader left chunks = recordedRun .spec right parts := by
  rw [recorded_run reader left chunks parts bytes]
  unfold recordedRun
  apply bounded_stream
  intro line chars bound
  unfold send
  rw [domain_answers _ _ (request_domain (recordedChecks .spec) left right agree) line chars bound]

/-- A common handler that returns an identifier without a redundant bounds check. -/
private def domainName : RequestContent := fun _ _ name _ => .inr name

/-- An unreachable rejection outside the domain cannot alter a valid response or the following error. -/
private theorem recorded_domain_witness :
    recordedRun .ocaml (fun _ _ name value => if wireDomain value then .inr name else .inl name)
        [invalidBlock,[255]] =
      recordedRun .spec domainName [invalidBlock ++ [255]] :=
  recorded_domain .ocaml _ _ (by intro n v i fields ok; simp [domainName,ok]) _ _ (by simp)

/-- Decoding a nonnegative offset pair precedes the coverage check.
OCaml narrows both endpoints to the signed layout unit. -/
def nativeBounds (reader : SavedReader) (limit a b : Nat) : Bool :=
  match reader with
  | .rust => decide (a < b ∧ b ≤ 18446744073709551615)
  | .haskell => decide (a ≤ 9223372036854775807 ∧ b ≤ 9223372036854775807 ∧ a < b)
  | .ocaml => decide (a ≤ 2147483647 ∧ b ≤ 2147483647)
  | .racket => decide (a ≤ b ∧ b ≤ limit)
  | .spec => true

/-- Coverage within a bounded source makes every native offset conversion exact. -/
theorem native_bounds (reader : SavedReader) (limit a b : Nat) (bounded : limit ≤ 4194304)
    (ordered : a < b) (fits : b ≤ limit) :
    nativeBounds reader limit a b = true := by
  cases reader <;> simp [nativeBounds] <;> omega

/-- A cluster ending at the inclusive upper bound still fits. -/
private theorem native_bounds_witness :
    nativeBounds .ocaml 4194304 4194303 4194304 = true :=
  native_bounds .ocaml _ _ _ (by decide) (by decide) (by decide)

/-- Each offset has a numeric type and a nonnegative sign before conversion. -/
def inputOffsets (reader : SavedReader) (limit : Nat) : SavedCheck
  | .array [.number a,.number b] =>
    decide (0 ≤ a ∧ 0 ≤ b) && nativeBounds reader limit a.toNat b.toNat
  | _ => false

/-- Malformed ranges remain invalid even if their default endpoints agree. -/
private theorem checked_offsets (reader : SavedReader) (limit : Nat) (range : JsonDatum)
    (bounded : limit ≤ 4194304)
    (fits : let pair := (notePair range).getD (0,0); pair.1 < pair.2 ∧ pair.2 ≤ limit) :
    inputOffsets reader limit range = inputOffsets .spec limit range := by
  unfold inputOffsets
  split
  · rename_i a b
    change a.toNat < b.toNat ∧ b.toNat ≤ limit at fits
    rw [native_bounds reader limit _ _ bounded fits.1 fits.2]
    rfl
  · rfl

/-- An absent override inherits the paragraph setting.
Explicit null must pass the same decoder as every other present value. -/
def inputOverride (check : SavedCheck) (value : JsonDatum) (key : String) : Bool :=
  match noteMember key value with
  | some item => check item
  | none => true

/-- All ten role spellings are distinct, including the two numeric punctuation roles. -/
def inputClusterRole : SavedCheck :=
  savedChoice ["text","decimal-point","digit-group-separator","sentence-medial","sentence-terminator",
    "grouped-numeral","unit-symbol","quantity-symbol","formula","warichu-bracket"]

/-- Validate individual measurements independently of the adjacent ranges. -/
def clusterFields (reader : SavedReader) (limit : Nat) (value : JsonDatum) : Bool :=
  closedInput ["range","advance","size","frame","role"] value &&
    inputOffsets reader limit (noteField "range" value) &&
    savedMeasure reader .extent (noteField "advance" value) &&
    inputOverride (savedSize reader) value "size" && inputOverride (savedFrame reader) value "frame" &&
    inputOverride inputClusterRole value "role"

/-- A range that passed the coverage check has no remaining platform-dependent failure. -/
theorem cluster_fields (reader : SavedReader) (limit : Nat) (item : JsonDatum)
    (bounded : limit ≤ 4194304)
    (fits : (noteInterval item).1 < (noteInterval item).2 ∧ (noteInterval item).2 ≤ limit) :
    clusterFields reader limit item = clusterFields .spec limit item := by
  unfold clusterFields
  rw [same_size reader,same_frame reader,same_measure reader,checked_offsets reader limit _ bounded fits]

/-- An explicit zero advance remains valid for a positive-length source range. -/
private def zeroWidthItem : JsonDatum :=
  .object [("range".toList,.array [.number 0,.number 2]),("advance".toList,.number 0)]

/-- Force the nonnegative conversion at its lower endpoint. -/
private theorem cluster_fields_witness :
    clusterFields .haskell 2 zeroWidthItem = clusterFields .spec 2 zeroWidthItem :=
  cluster_fields .haskell 2 zeroWidthItem (by decide) (by decide +kernel)

/-- All cluster errors share one diagnostic, so coverage and field checks can be grouped. -/
def inputClusters (reader : SavedReader) (chars : List Char) : SavedCheck
  | .array items => sourceCoverage reader chars (items.map noteInterval) &&
    items.all (clusterFields reader (String.ofList chars).utf8ByteSize)
  | _ => false

/-- Ordered coverage gives a nonempty in-bounds interval for each item in the original array. -/
theorem input_clusters (reader : SavedReader) (chars : List Char) (value : JsonDatum)
    (bounded : (String.ofList chars).utf8ByteSize ≤ 4194304) :
    inputClusters reader chars value = inputClusters .spec chars value := by
  cases value <;> try rfl
  rename_i items
  simp only [inputClusters,source_coverage reader]
  cases h : sourceCoverage .spec chars (items.map noteInterval) with
  | false => rfl
  | true =>
    have all := (cluster_partition (haskellEdges chars) _ 0 (items.map noteInterval) h).2
    have eq : ∀ item ∈ items, clusterFields reader (String.ofList chars).utf8ByteSize item =
        clusterFields .spec (String.ofList chars).utf8ByteSize item := by
      intro item member
      have info := of_decide_eq_true (List.all_eq_true.mp all _ (List.mem_map_of_mem member))
      exact cluster_fields reader _ item bounded ⟨info.2.1,info.2.2.1⟩
    apply Bool.eq_iff_iff.mpr
    simp only [Bool.and_eq_true,true_and,List.all_eq_true]
    constructor <;> intro ok item member <;> specialize ok item member
    · rwa [← eq item member]
    · rwa [eq item member]

/-- One two-byte scalar is covered by the entire range. -/
private theorem input_clusters_witness :
    inputClusters .rust ['Ā'] (.array [zeroWidthItem]) = inputClusters .spec ['Ā'] (.array [zeroWidthItem]) :=
  input_clusters .rust _ _ (by decide +kernel)

/-- The initial paragraph diagnostics are ordered by their checks in each reader. -/
def measuredMessage : Nat → String
  | 0 => "unexpected request field"
  | 1 => "request source must be a string"
  | 2 => "invalid request size"
  | 3 => "invalid size inline"
  | 4 => "invalid size block"
  | 5 => "invalid request frame"
  | 6 => "invalid request clusters"
  | _ => "invalid line_extent"

/-- Retrieve the original scalar sequence without normalizing embedded controls. -/
def inputChars (value : JsonDatum) : List Char :=
  match noteField "source" value with
  | .text chars => chars
  | _ => []

/-- Required measurements precede optional settings, including when a source is empty. -/
def measuredIssue (reader : SavedReader) (value : JsonDatum) : Option Nat :=
  let size := noteField "size" value
  measuredFault (closedInput ["source","size","frame","clusters","line_extent","breaks","constructs",
      "tab_stops","first_line_indent","alignment","widow_minimum_clusters","writing_mode","style"] value)
    (ruleString (noteField "source" value)).isSome (closedInput ["inline","block"] size)
    (signedField size "inline") (signedField size "block")
    (savedFrame reader (noteField "frame" value))
    (inputClusters reader (inputChars value) (noteField "clusters" value)) (signedField value "line_extent")

/-- A field error is fatal before layout and keeps the diagnostic of the first failed check. -/
def measuredCheck (reader : SavedReader) (settings : TextCheck) (value : JsonDatum) : Except String JsonDatum :=
  match measuredIssue reader value with
  | none => settings value
  | some code => .error (measuredMessage code)

/-- Equality of the ordered check also preserves the exact input passed to the settings reader. -/
theorem measured_check (reader : SavedReader) (settings : TextCheck) (value : JsonDatum)
    (bounded : (String.ofList (inputChars value)).utf8ByteSize ≤ 4194304) :
    measuredCheck reader settings value = measuredCheck .spec settings value := by
  simp only [measuredCheck,measuredIssue,same_frame reader,input_clusters reader _ _ bounded]

/-- Both dimensions are bad, so the inline failure must take precedence. -/
private def invalidDimensions : JsonDatum :=
  .object [("source".toList,.text ['Ā']),("size".toList,.object [("inline".toList,.number 0)])]

/-- The invalid frame, clusters and line extent cannot change the earlier error. -/
private theorem measured_check_witness :
    measuredCheck .racket Except.ok invalidDimensions = measuredCheck .spec Except.ok invalidDimensions :=
  measured_check .racket _ _ (by decide +kernel)

/-- The first dimension wins even if the downstream settings reader accepts the paragraph. -/
private theorem inline_precedence :
    measuredCheck .spec Except.ok invalidDimensions = .error (measuredMessage 3) := by rfl

/-- A missing or inaccessible key defaults to null and cannot violate the input bounds. -/
theorem lookup_domain (key : String) (value : JsonDatum) (valid : wireDomain value = true) :
    wireDomain (noteField key value) = true := by
  have fallback : wireDomain .null = true := by simp [wireDomain,boundedDatum,uniqueKeys,integerValues]
  cases value <;> try exact fallback
  rename_i fields
  simp only [noteField,noteMember]
  cases h : memberValue key fields with
  | none => exact fallback
  | some item => exact field_domain fields key item valid h

/-- Project the source budget through the paragraph object, including a malformed source. -/
theorem input_budget (value : JsonDatum) (valid : wireDomain value = true) :
    (String.ofList (inputChars value)).utf8ByteSize ≤ 4194304 := by
  have info := lookup_domain "source" value valid
  simp only [wireDomain,Bool.and_eq_true] at info
  have bound := info.1.1
  unfold inputChars
  have empty : (String.ofList []).utf8ByteSize ≤ 4194304 := by decide
  cases source : noteField "source" value <;> try exact empty
  rw [source,boundedDatum] at bound
  exact of_decide_eq_true bound

/-- Inserting the two inherited dimensions does not increase the size of the source. -/
private theorem prepared_budget (frame : DocumentFrame) (item : JsonDatum) (block : PreparedBlock)
    (valid : wireDomain item = true) (success : prepareBlock .spec frame item = .ok block) :
    (String.ofList (inputChars block.text)).utf8ByteSize ≤ 4194304 := by
  have bound := input_budget _ (lookup_domain "text" item valid)
  unfold prepareBlock at success
  repeat' split at success
  all_goals try contradiction
  all_goals
    simp only [pure,Except.pure] at success
    cases success
    rename_i fields h _
    rw [h] at bound
    exact bound

/-- All document paragraphs inherit the source bound through the original block array. -/
theorem measured_blocks (reader : SavedReader) (settings : TextCheck) (frame : DocumentFrame)
    (items : List JsonDatum) (good : ∀ item ∈ items, wireDomain item = true) :
    readBlocks .spec (measuredCheck reader settings) frame items =
      readBlocks .spec (measuredCheck .spec settings) frame items := by
  induction items with
  | nil => rfl
  | cons item tail ih =>
    have suffix := ih (fun entry member => good _ (List.mem_cons_of_mem _ member))
    simp only [readBlocks,readBlock,suffix]
    cases h : prepareBlock .spec frame item with
    | error => rfl
    | ok block =>
      have bound := prepared_budget frame item block (good _ (by simp)) h
      simp only [bind,Except.bind,measured_check reader settings _ bound]

/-- The original request has one paragraph and no inherited fields. -/
private theorem measured_blocks_witness :
    readBlocks .spec (measuredCheck .ocaml Except.ok) sampleFrame [bodyInput] =
      readBlocks .spec (measuredCheck .spec Except.ok) sampleFrame [bodyInput] :=
  measured_blocks .ocaml _ _ _ (by
    intro item member
    simp at member
    subst item
    simp [bodyInput,wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel)

/-- A decoded frame points to the exact block array in the input. -/
private theorem original_blocks (request : JsonDatum) (frame : DocumentFrame)
    (success : readFrame .spec request = .ok frame) :
    noteField "blocks" request = .array frame.blocks := by
  simp only [readFrame,bind,Except.bind,pure,Except.pure] at success
  repeat' split at success
  all_goals try contradiction
  all_goals cases success; assumption

/-- Selecting a continuous or paged frame preserves the input domain of the entire block array. -/
theorem block_domain (request : JsonDatum) (frame : DocumentFrame)
    (valid : wireDomain request = true) (success : readFrame .spec request = .ok frame) :
    wireDomain (.array frame.blocks) = true := by
  rw [← original_blocks _ _ success]
  exact lookup_domain _ _ valid

/-- A continuous frame can have a block whose own fields will fail later. -/
private def incompleteBody : JsonDatum :=
  .object [("writing_mode".toList,.text "horizontal-tb".toList),
    ("line_extent".toList,.number 20),("blocks".toList,.array [.null])]

/-- The array domain applies even before the paragraph keys are read. -/
private theorem block_domain_witness :
    wireDomain (.array ({sampleFrame with blocks := [.null]} : DocumentFrame).blocks) = true :=
  block_domain incompleteBody {sampleFrame with blocks := [.null]}
    (by simp [incompleteBody,wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel)
    (by rfl)

/-- Only version one reaches the paragraph decoder outside the document loop. -/
def paragraphChecker (check : TextCheck) (next : BlockContent) : BlockContent :=
  fun line id input =>
    match input with
    | .document .. => next line id input
    | .paragraph value =>
      match check value with
      | .error reason => .inl (lineReason line reason)
      | .ok paragraph => next line id (.paragraph paragraph)

/-- Block text has document settings and the standalone form has paragraph settings. -/
def measuredRun (reader : SavedReader) (settings : Bool → TextCheck) (next : BlockContent) :
    List (List UInt8) → Transcript :=
  blockRun reader (measuredCheck reader (settings true)) (paragraphChecker (measuredCheck reader (settings false)) next)

/-- The byte-stream bound reaches every required measurement in both protocol versions. -/
theorem measured_run (reader : SavedReader) (settings : Bool → TextCheck) (next : BlockContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten) :
    measuredRun reader settings next chunks = measuredRun .spec settings next parts := by
  unfold measuredRun
  rw [block_run reader _ _ _ _ bytes]
  apply recorded_domain .spec _ _ _ parts parts rfl
  intro line version name fields valid
  unfold frameAnswer
  by_cases doc : (version == documentProtocol) = true
  · rw [ite_eq_left doc,ite_eq_left doc]
    cases h : readFrame .spec (.object fields) with
    | error => rfl
    | ok frame =>
      have domain := block_domain _ _ valid h
      have ok := fun item member => item_domain frame.blocks item domain member
      simp only [blockAnswer,measured_blocks reader _ frame frame.blocks ok]
      cases readBlocks .spec (measuredCheck .spec (settings true)) frame frame.blocks <;> rfl
  · rw [ite_eq_right doc,ite_eq_right doc]
    simp only [blockAnswer,paragraphChecker,measured_check reader _ _ (input_budget _ valid)]

/-- An original line with an invalid size and no later fields. -/
private def badWidth : List UInt8 :=
  "{\"protocol\":\"jlreq.conformance/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"p\",\"request\":{\"source\":\"Ā\",\"size\":{\"inline\":0}}}\n".toUTF8.data.toList

/-- Delivery may end at a newline or be followed by an empty chunk. -/
private theorem measured_run_witness :
    measuredRun .ocaml (fun _ => Except.ok) blockMarker [badWidth,[]] =
      measuredRun .spec (fun _ => Except.ok) blockMarker [badWidth] :=
  measured_run .ocaml _ _ _ _ (by simp)

/-- All six pairs preserve every transcript when the remaining readers and placement agree. -/
theorem measured_pairs (settings : Bool → TextCheck) (next : BlockContent) (r h o k : List (List UInt8))
    (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten) (rkBytes : r.flatten = k.flatten) :
    sixTranscripts (measuredRun .rust settings next r) (measuredRun .haskell settings next h)
      (measuredRun .ocaml settings next o) (measuredRun .racket settings next k) := by
  rw [measured_run .rust _ _ r r rfl,measured_run .haskell _ _ h r hsBytes.symm,
    measured_run .ocaml _ _ o r mlBytes.symm,measured_run .racket _ _ k r rkBytes.symm]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Empty input buffers do not change the first invalid dimension. -/
private theorem measured_pairs_witness :
    sixTranscripts (measuredRun .rust (fun _ => Except.ok) blockMarker [badWidth])
      (measuredRun .haskell (fun _ => Except.ok) blockMarker [[],badWidth])
      (measuredRun .ocaml (fun _ => Except.ok) blockMarker [badWidth,[]])
      (measuredRun .racket (fun _ => Except.ok) blockMarker [[],badWidth,[]]) :=
  measured_pairs (fun _ => Except.ok) blockMarker [badWidth] [[],badWidth] [badWidth,[]] [[],badWidth,[]]
    (by simp) (by simp) (by simp)

/-- A failure probe stops before any paragraph settings, references or placement can be read. -/
def firstParagraphProbe (fault : Bool → JsonDatum → Option String) : FrameContent :=
  fun line id input =>
    let answer := fun doc value =>
      match fault doc value with
      | none => Sum.inr id
      | some reason => Sum.inl (lineReason line reason)
    match input with
    | .paragraph value => answer false value
    | .document _ frame =>
      match frame.blocks with
      | [] => .inr id
      | item :: _ =>
        match prepareBlock .spec frame item with
        | .error reason => .inl (lineReason line reason)
        | .ok block => answer true block.text

/-- The probe and the two real paragraph entry points preserve the same early failures. -/
private theorem first_paragraph_error (fault : Bool → JsonDatum → Option String)
    (check : Bool → TextCheck) (next : BlockContent)
    (keep : ∀ doc value reason, fault doc value = some reason → check doc value = .error reason)
    (n : Nat) (id : String) (input : FramedRequest) (error : String)
    (failed : firstParagraphProbe fault n id input = .inl error) :
    blockAnswer .spec (check true) (paragraphChecker (check false) next) n id input = .inl error := by
  cases input with
  | paragraph value =>
    simp only [firstParagraphProbe] at failed
    cases h : fault false value with
    | none => rw [h] at failed; contradiction
    | some reason =>
      rw [h] at failed
      simp only [blockAnswer,paragraphChecker,keep _ _ _ h]
      exact failed
  | document value frame =>
    simp only [firstParagraphProbe,blockAnswer] at failed ⊢
    cases items : frame.blocks with
    | nil => rw [items] at failed; contradiction
    | cons head tail =>
      simp only [items] at failed
      cases h : prepareBlock .spec frame head with
      | error reason =>
        rw [h] at failed
        have first : readBlock .spec (check true) frame head = .error reason := by
          rw [readBlock,h]
          rfl
        rw [block_failure .spec _ _ _ _ reason first]
        exact failed
      | ok block =>
        simp only [h] at failed
        cases issue : fault true block.text with
        | none => rw [issue] at failed; contradiction
        | some reason =>
          rw [issue] at failed
          have first : readBlock .spec (check true) frame head = .error reason := by
            simp only [readBlock,h,bind,Except.bind,keep _ _ _ issue]
          rw [block_failure .spec _ _ _ _ reason first]
          exact failed

/-- Stop at the first paragraph with a missing or invalid measurement. -/
def firstMeasurement : FrameContent :=
  firstParagraphProbe (fun _ value => (measuredIssue .spec value).map measuredMessage)

/-- No settings reader or layout implementation can alter a failure before the first optional field. -/
theorem measured_independence (reader : SavedReader) (settings : Bool → TextCheck) (next : BlockContent)
    (chunks parts : List (List UInt8)) (bytes : chunks.flatten = parts.flatten)
    (early : (frameRun .spec firstMeasurement parts).1 = []) :
    measuredRun reader settings next chunks = frameRun .spec firstMeasurement parts := by
  rw [measured_run reader _ _ _ _ bytes]
  apply frame_preserves firstMeasurement _ _ parts early
  apply first_paragraph_error _ (fun doc => measuredCheck .spec (settings doc)) next
  intro doc item reason failed
  cases issue : measuredIssue .spec item <;> simp [issue,measuredCheck] at failed ⊢
  exact failed

/-- Missing block and cluster fields do not displace the earlier width diagnostic. -/
private theorem bad_width_result :
    frameRun .spec firstMeasurement [badWidth] = ([],diagnostic "line 1: invalid size inline",2) := by
  decide +kernel

/-- Even a reader that rejects every optional field must preserve the width error. -/
private theorem measured_independence_witness :
    measuredRun .haskell (fun _ => differentText .haskell) blockMarker [badWidth,[]] =
      frameRun .spec firstMeasurement [badWidth] :=
  measured_independence .haskell _ _ [badWidth,[]] [badWidth] (by simp) (by rw [bad_width_result])

/-- Each engine may have different remaining code on all inputs that fail before the first optional field. -/
theorem measured_error_pairs (settings : SavedReader → Bool → TextCheck) (next : SavedReader → BlockContent)
    (r h o k : List (List UInt8)) (hsBytes : r.flatten = h.flatten) (mlBytes : r.flatten = o.flatten)
    (rkBytes : r.flatten = k.flatten) (early : (frameRun .spec firstMeasurement r).1 = []) :
    sixTranscripts (measuredRun .rust (settings .rust) (next .rust) r)
      (measuredRun .haskell (settings .haskell) (next .haskell) h)
      (measuredRun .ocaml (settings .ocaml) (next .ocaml) o)
      (measuredRun .racket (settings .racket) (next .racket) k) := by
  rw [measured_independence .rust _ _ r r rfl early,measured_independence .haskell _ _ h r hsBytes.symm early,
    measured_independence .ocaml _ _ o r mlBytes.symm early,measured_independence .racket _ _ k r rkBytes.symm early]
  exact ⟨rfl,rfl,rfl,rfl,rfl,rfl⟩

/-- Four different settings readers cannot change the line, diagnostic or exit code. -/
private theorem measured_error_pairs_witness :
    sixTranscripts (measuredRun .rust (fun _ => differentText .rust) blockMarker [badWidth])
      (measuredRun .haskell (fun _ => differentText .haskell) blockMarker [[],badWidth])
      (measuredRun .ocaml (fun _ => differentText .ocaml) blockMarker [badWidth,[]])
      (measuredRun .racket (fun _ => differentText .racket) blockMarker [[],badWidth,[]]) :=
  measured_error_pairs (fun reader _ => differentText reader) (fun _ => blockMarker)
    [badWidth] [[],badWidth] [badWidth,[]] [[],badWidth,[]]
    (by simp) (by simp) (by simp) (by rw [bad_width_result])

/-- The four request readers use the same scalar boundary as the paragraph text. -/
def spanBoundary (reader : SavedReader) (chars : List Char) (atByte : Nat) : Bool :=
  let source := String.ofList chars
  match reader with
  | .haskell => (haskellEdges chars).contains atByte
  | .ocaml => ocamlBoundary source atByte
  | .racket => racketBoundary source atByte
  | .rust | .spec => rustBoundary source atByte

/-- The individual byte tests agree, including for a position beyond the string. -/
theorem span_boundary (reader : SavedReader) (chars : List Char) (atByte : Nat) :
    spanBoundary reader chars atByte = rustBoundary (String.ofList chars) atByte := by
  cases reader <;> simp only [spanBoundary,haskell_boundary,ocaml_boundary,racket_boundary]

/-- The second byte of a supplementary character is a continuation. -/
private theorem span_boundary_witness :
    spanBoundary .racket ['𠮟'] 1 = rustBoundary (String.ofList ['𠮟']) 1 :=
  span_boundary .racket _ _

/-- A run must be a nonempty slice within the declared range of the relevant string. -/
def rubyInterval (reader : SavedReader) (chars : List Char) (lo hi start stop : Nat) : Bool :=
  nativeBounds reader (String.ofList chars).utf8ByteSize start stop &&
    decide (lo ≤ start ∧ start < stop ∧ stop ≤ hi) &&
    spanBoundary reader chars start && spanBoundary reader chars stop

/-- The scalar check implies the source bound needed for each native conversion.
A nonzero base offset stays relative to the original source. -/
theorem ruby_interval (reader : SavedReader) (chars : List Char) (lo hi a b : Nat)
    (bound : (String.ofList chars).utf8ByteSize ≤ 4194304) :
    rubyInterval reader chars lo hi a b = true ↔
      lo ≤ a ∧ a < b ∧ b ≤ hi ∧ rustBoundary (String.ofList chars) a = true ∧
      rustBoundary (String.ofList chars) b = true := by
  simp only [rubyInterval,span_boundary,Bool.and_eq_true,decide_eq_true_eq]
  constructor
  · rintro ⟨⟨⟨_,left,lt,right⟩,first⟩,last⟩
    exact ⟨left,lt,right,first,last⟩
  · rintro ⟨left,lt,right,first,last⟩
    have fits := boundary_limit _ _ last
    exact ⟨⟨⟨native_bounds reader _ _ _ bound lt fits,left,lt,right⟩,first⟩,last⟩

/-- A three-byte base starts after an initial ASCII letter. -/
private theorem ruby_interval_witness :
    rubyInterval .haskell ['a','月','z'] 1 4 1 4 = true ↔
      1 ≤ 1 ∧ 1 < 4 ∧ 4 ≤ 4 ∧ rustBoundary (String.ofList ['a','月','z']) 1 = true ∧
      rustBoundary (String.ofList ['a','月','z']) 4 = true :=
  ruby_interval .haskell _ _ _ _ _ (by decide +kernel)

/-- Both endpoints must be nonnegative integers before decoding a slice. -/
def rubySlice (reader : SavedReader) (chars : List Char) (lo hi : Nat) : SavedCheck
  | .array [.number a,.number b] =>
      decide (0 ≤ a ∧ 0 ≤ b) && rubyInterval reader chars lo hi a.toNat b.toNat
  | _ => false

/-- All four slice readers reject malformed pairs and preserve exactly the same offsets. -/
theorem ruby_slice (reader : SavedReader) (chars : List Char) (lo hi : Nat) (value : JsonDatum)
    (bound : (String.ofList chars).utf8ByteSize ≤ 4194304) :
    rubySlice reader chars lo hi value = rubySlice .spec chars lo hi value := by
  unfold rubySlice
  split
  · apply Bool.eq_iff_iff.mpr
    simp only [Bool.and_eq_true,ruby_interval _ chars _ _ _ _ bound]
  · rfl

/-- An unsigned offset outside the signed 32-bit range cannot reach run association. -/
private theorem ruby_slice_witness :
    rubySlice .ocaml ['a'] 0 1 (.array [.number 0,.number 2147483648]) =
      rubySlice .spec ['a'] 0 1 (.array [.number 0,.number 2147483648]) :=
  ruby_slice .ocaml _ _ _ _ (by decide +kernel)

/-- Base offsets are absolute, while the reading begins at byte zero of the annotation. -/
def rubyRunFields (reader : SavedReader) (source annotation : List Char) (lo hi : Nat) (item : JsonDatum) : Bool :=
  closedInput ["base","annotation"] item &&
    rubySlice reader source lo hi (noteField "base" item) &&
    rubySlice reader annotation 0 (String.ofList annotation).utf8ByteSize (noteField "annotation" item)

/-- The two independent source budgets suffice for every run, including nonzero base offsets. -/
theorem ruby_run_fields (reader : SavedReader) (source annotation : List Char) (lo hi : Nat) (item : JsonDatum)
    (body : (String.ofList source).utf8ByteSize ≤ 4194304)
    (reading : (String.ofList annotation).utf8ByteSize ≤ 4194304) :
    rubyRunFields reader source annotation lo hi item = rubyRunFields .spec source annotation lo hi item := by
  unfold rubyRunFields
  rw [ruby_slice reader source _ _ _ body,ruby_slice reader annotation _ _ _ reading]

/-- The base has three bytes and the reading has four. -/
private def inputRubyRun : JsonDatum :=
  .object [("base".toList,.array [.number 1,.number 4]),("annotation".toList,.array [.number 0,.number 4])]

/-- Both exact ends and the nonzero start must be accepted. -/
private theorem exact_ruby_run :
    rubyRunFields .spec ['a','月','z'] ['𠮟'] 1 4 inputRubyRun = true := by decide +kernel

/-- Both conversion paths reach their upper limits in one run. -/
private theorem ruby_run_fields_witness :
    rubyRunFields .rust ['a','月','z'] ['𠮟'] 1 4 inputRubyRun = rubyRunFields .spec ['a','月','z'] ['𠮟'] 1 4 inputRubyRun :=
  ruby_run_fields .rust _ _ _ _ _ (by decide +kernel) (by decide +kernel)

/-- Field validation checks all entries before later settings and defers coverage to ruby construction. -/
def rubyRunArray (reader : SavedReader) (source annotation : List Char) (lo hi : Nat) : SavedCheck
  | .array items => items.all (rubyRunFields reader source annotation lo hi)
  | _ => false

/-- A bad endpoint anywhere in a run list gives the same field error in all four readers. -/
theorem ruby_run_array (reader : SavedReader) (source annotation : List Char) (lo hi : Nat) (value : JsonDatum)
    (body : (String.ofList source).utf8ByteSize ≤ 4194304)
    (reading : (String.ofList annotation).utf8ByteSize ≤ 4194304) :
    rubyRunArray reader source annotation lo hi value = rubyRunArray .spec source annotation lo hi value := by
  cases value <;> try rfl
  simp only [rubyRunArray,funext (fun item => ruby_run_fields reader source annotation lo hi item body reading)]

/-- A valid first association cannot hide a malformed second entry. -/
private theorem ruby_run_array_witness :
    rubyRunArray .racket ['a','月','z'] ['𠮟'] 1 4 (.array [inputRubyRun,.null]) =
      rubyRunArray .spec ['a','月','z'] ['𠮟'] 1 4 (.array [inputRubyRun,.null]) :=
  ruby_run_array .racket _ _ _ _ _ (by decide +kernel) (by decide +kernel)

/-- The byte before a declared base and the interior of its first scalar are both invalid endpoints. -/
private theorem rejected_run_slices :
    rubySlice .spec ['a','月','z'] 1 4 (.array [.number 0,.number 4]) = false ∧
    rubySlice .spec ['a','月','z'] 1 4 (.array [.number 2,.number 4]) = false ∧
    rubySlice .spec ['𠮟'] 0 4 (.array [.number 0,.number 3]) = false := by
  decide +kernel

/-- Mark, script and ruby annotations use measured text without paragraph settings. -/
def annotationFields (reader : SavedReader) (annotation : JsonDatum) : Bool :=
  closedInput ["source","size","frame","clusters"] annotation &&
    (ruleString (noteField "source" annotation)).isSome &&
    savedSize reader (noteField "size" annotation) &&
    savedFrame reader (noteField "frame" annotation) &&
    inputClusters reader (inputChars annotation) (noteField "clusters" annotation)

/-- A bounded annotation gets the same field check before the paragraph tests key membership. -/
theorem annotation_fields (reader : SavedReader) (annotation : JsonDatum)
    (valid : wireDomain annotation = true) :
    annotationFields reader annotation = annotationFields .spec annotation := by
  unfold annotationFields
  rw [same_size reader,same_frame reader,input_clusters reader _ _ (input_budget _ valid)]

/-- A zero-length mark still records the size and frame of its font. -/
def emptyAnnotation : JsonDatum :=
  .object [("source".toList,.text []),("size".toList,.object [("inline".toList,.number 4),
      ("block".toList,.number 4)]),("frame".toList,.text "full-em".toList),("clusters".toList,.array [])]

/-- The empty source has a finite budget and its object has distinct keys. -/
private theorem empty_annotation_domain : wireDomain emptyAnnotation = true := by
  simp [emptyAnnotation,wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide +kernel

/-- Empty measurements have the same interpretation in the Haskell reader. -/
private theorem annotation_fields_witness :
    annotationFields .haskell emptyAnnotation = annotationFields .spec emptyAnnotation :=
  annotation_fields .haskell _ empty_annotation_domain

/-- An empty annotation is admissible for a mark or a script, independently of ruby associations. -/
theorem annotation_empty (reader : SavedReader) : annotationFields reader emptyAnnotation = true := by
  rw [annotation_fields reader _ empty_annotation_domain]
  decide +kernel

/-- Check the empty measurement in the Haskell reader. -/
private theorem annotation_empty_witness : annotationFields .haskell emptyAnnotation = true :=
  annotation_empty .haskell

/-- Every measured array is empty exactly when the source has zero bytes. -/
theorem clusters_empty (reader : SavedReader) (chars : List Char) (value : JsonDatum)
    (valid : inputClusters reader chars value = true) :
    (String.ofList chars).utf8ByteSize = 0 ↔ value = .array [] := by
  cases value <;> try contradiction
  rename_i items
  simp only [inputClusters,source_coverage reader,Bool.and_eq_true] at valid
  have parts := cluster_partition _ _ _ _ valid.1
  cases items with
  | nil =>
    have zero := parts.1
    simp only [List.map_nil,List.sum_nil,Nat.zero_add] at zero
    exact ⟨fun _ => rfl,fun _ => zero.symm⟩
  | cons head tail =>
    have positive := of_decide_eq_true (List.all_eq_true.mp parts.2 _ (List.mem_map_of_mem (List.mem_cons_self ..)))
    constructor
    · intro zero
      omega
    · intro h
      cases h

/-- The original cluster value is retained through the field checks. -/
def annotationClusters (annotation : JsonDatum) : JsonDatum :=
  noteField "clusters" annotation

/-- Structural validation already excludes missing or extra measurements for empty annotations. -/
theorem annotation_coverage (reader : SavedReader) (annotation : JsonDatum)
    (valid : annotationFields reader annotation = true) :
    (String.ofList (inputChars annotation)).utf8ByteSize = 0 ↔ annotationClusters annotation = .array [] := by
  exact clusters_empty reader _ _ (Bool.and_eq_true _ _ |>.mp valid).2

/-- A mark with no source bytes has exactly the empty cluster list. -/
private theorem annotation_coverage_witness :
    (String.ofList (inputChars emptyAnnotation)).utf8ByteSize = 0 ↔ annotationClusters emptyAnnotation = .array [] :=
  annotation_coverage .racket _ (annotation_empty .racket)

/-- Each shaped end except the last is also the start of the next cluster. -/
theorem cluster_edges (boundaries : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (accepted : clusterCoverage boundaries limit cursor spans = true) :
    cursor :: spans.map Prod.snd = spans.map Prod.fst ++ [limit] ∧
      (cursor :: spans.map Prod.snd).Pairwise (· < ·) := by
  induction spans generalizing cursor with
  | nil =>
    simp only [clusterCoverage,beq_iff_eq] at accepted
    simp [accepted]
  | cons span rest ih =>
    obtain ⟨a,b⟩ := span
    rw [clusterCoverage] at accepted
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    rename_i nonempty fits edges
    simp at fits
    obtain ⟨next,sorted⟩ := ih b accepted
    have equal : a = cursor := by omega
    subst a
    constructor
    · simp only [List.map_cons,List.cons_append,next]
    · refine List.pairwise_cons.mpr ⟨?_,sorted⟩
      intro endAt present
      rcases List.mem_cons.mp present with rfl|later
      · omega
      · exact Nat.lt_trans (by omega) ((List.pairwise_cons.mp sorted).1 endAt later)

/-- Two shaped scalar ranges have three distinct boundaries. -/
private theorem cluster_edges_witness :
    0 :: ([(0,3),(3,6)] : List (Nat × Nat)).map Prod.snd =
      ([(0,3),(3,6)] : List (Nat × Nat)).map Prod.fst ++ [6] ∧
      (0 :: ([(0,3),(3,6)] : List (Nat × Nat)).map Prod.snd).Pairwise (· < ·) :=
  cluster_edges [0,3,6] 6 0 _ (by decide)

/-- Test the ordered two-scalar key on either side of a candidate byte offset. -/
def pairAcross (keys : List (Nat × Nat)) (left right : List Char) : Bool :=
  match left.getLast?,right.head? with
  | some a,some b => keys.contains (a.toNat,b.toNat)
  | _,_ => false

/-- The adjacent nonempty slices supply the same two scalars as the full prefix and suffix. -/
theorem pair_neighbors (keys : List (Nat × Nat)) (before left right after : List Char)
    (first : left ≠ []) (second : right ≠ []) :
    pairAcross keys left right = pairAcross keys (before ++ left) (right ++ after) := by
  unfold pairAcross
  rw [List.getLast?_append,List.head?_append]
  cases last : left.getLast? with
  | none => simp [first] at last
  | some a =>
    cases next : right.head? with
    | none => simp [second] at next
    | some b => rfl

/-- U+02E5 followed by U+02E9 remains a key in the middle of a line. -/
private theorem pair_neighbors_witness :
    pairAcross [(741,745)] ['˥'] ['˩'] = pairAcross [(741,745)] (['a'] ++ ['˥']) (['˩'] ++ ['z']) :=
  pair_neighbors _ _ _ _ _ (by decide) (by decide)

/-- A flag describes an interior offset, so a list of n nonempty slices has n − 1 flags. -/
def pairFlags (keys : List (Nat × Nat)) (pieces : List (List Char)) : List Bool :=
  (pieces.zip pieces.tail).map (fun pair => pairAcross keys pair.1 pair.2)

/-- The flag at each interior index uses the full source immediately before and after that offset. -/
theorem pair_flag (keys : List (Nat × Nat)) (preceding following : List (List Char)) (left right : List Char)
    (first : left ≠ []) (second : right ≠ []) :
    ((pairFlags keys (preceding ++ left :: right :: following)).drop preceding.length).head? =
      some (pairAcross keys (preceding.flatten ++ left) (right ++ following.flatten)) := by
  rw [← pair_neighbors keys _ _ _ _ first second]
  induction preceding with
  | nil => rfl
  | cons p rest ih =>
    have step (pieces : List (List Char)) :
        (pairFlags keys (p :: pieces)).drop 1 = pairFlags keys pieces := by
      cases pieces <;> simp [pairFlags]
    simp only [List.cons_append,List.length_cons,Nat.add_comm rest.length 1,← List.drop_drop,step]
    exact ih

/-- A single unpaired scalar precedes the flagged boundary. -/
private theorem pair_flag_witness :
    ((pairFlags [(741,745)] ([['x']] ++ ['˥'] :: ['˩'] :: [['y']])).drop [['x']].length).head? =
      some (pairAcross [(741,745)] ([['x']].flatten ++ ['˥']) (['˩'] ++ [['y']].flatten)) :=
  pair_flag _ [['x']] [['y']] ['˥'] ['˩'] (by decide) (by decide)

/-- The terminal boundary has no following scalar and is always retained. -/
def haskellLayoutEdges (keys : List (Nat × Nat)) (pieces : List (List Char)) (ends : List Nat) : List Nat :=
  0 :: ((ends.zip (pairFlags keys pieces ++ [false])).filter (fun edge => !edge.2)).map Prod.fst

/-- Distinct offsets prevent a discarded neighbor from hiding a second, valid occurrence. -/
private theorem kept_offsets (ends : List Nat) (flags : List Bool) (atByte : Nat)
    (ordered : ends.Nodup) (enough : ends.length ≤ flags.length) :
    atByte ∈ ((ends.zip flags).filter (fun edge => !edge.2)).map Prod.fst ↔
      atByte ∈ ends ∧ (atByte,true) ∉ ends.zip flags := by
  induction ends generalizing flags with
  | nil => simp
  | cons n rest ih =>
    cases flags with
    | nil => simp at enough
    | cons flag tail =>
      have unique := List.nodup_cons.mp ordered
      have smaller := ih tail unique.2 (by simpa using enough)
      by_cases same : atByte = n
      · subst n
        have absent : (atByte,true) ∉ rest.zip tail := fun h => unique.1 (List.of_mem_zip h).1
        cases flag <;> simp [smaller,absent,unique.1]
      · cases flag <;> simp [smaller,same]

/-- Pair membership is tested only at the ends of measured clusters. -/
def pairInterior (keys : List (Nat × Nat)) (pieces : List (List Char)) (ends : List Nat) (atByte : Nat) : Bool :=
  (ends.zip (pairFlags keys pieces ++ [false])).contains (atByte,true)

/-- A valid partition makes starts plus the terminal offset interchangeable with the initial offset and ends. -/
def layoutEdge (reader : SavedReader) (keys : List (Nat × Nat)) (pieces : List (List Char))
    (spans : List (Nat × Nat)) (limit atByte : Nat) : Bool :=
  let ends := spans.map Prod.snd
  let starts := spans.map Prod.fst
  let paired := pairInterior keys pieces ends atByte
  match reader with
  | .haskell => (haskellLayoutEdges keys pieces ends).contains atByte
  | .racket => ((0 :: starts ++ [limit]).filter (fun pos => !pairInterior keys pieces ends pos)).contains atByte
  | .ocaml => (atByte == 0 || atByte == limit || starts.contains atByte) && !paired
  | .rust => (atByte == 0 || atByte == limit || starts.contains atByte) && !paired
  | .spec => (0 :: ends).contains atByte && !paired

/-- Filter the pair flags in lockstep with the ends and include byte zero even on an empty source. -/
private theorem filtered_edges (keys : List (Nat × Nat)) (pieces : List (List Char))
    (ends : List Nat) (atByte : Nat) (same : ends.length = pieces.length)
    (ordered : (0 :: ends).Nodup) :
    (haskellLayoutEdges keys pieces ends).contains atByte =
      ((0 :: ends).contains atByte && !pairInterior keys pieces ends atByte) := by
  have enough : ends.length ≤ (pairFlags keys pieces ++ [false]).length := by
    simp only [pairFlags,List.length_append,List.length_zip,List.length_tail,List.length_map,List.length_cons,
      List.length_nil]
    omega
  have ok := List.nodup_cons.mp ordered
  have initial : (0,true) ∉ ends.zip (pairFlags keys pieces ++ [false]) :=
    fun h => ok.1 (List.of_mem_zip h).1
  apply Bool.eq_iff_iff.mpr
  simp only [haskellLayoutEdges,pairInterior,List.contains_iff_mem,List.mem_cons,
    kept_offsets ends _ atByte ok.2 enough,Bool.and_eq_true,Bool.not_eq_true',
    Bool.eq_false_iff]
  grind

/-- The four edge tests agree for any ordered coverage with one slice per cluster. -/
theorem layout_edge (reader : SavedReader) (keys : List (Nat × Nat)) (pieces : List (List Char))
    (boundaries : List Nat) (spans : List (Nat × Nat)) (limit atByte : Nat)
    (covered : clusterCoverage boundaries limit 0 spans = true) (same : spans.length = pieces.length) :
    layoutEdge reader keys pieces spans limit atByte = layoutEdge .spec keys pieces spans limit atByte := by
  obtain ⟨edges,sorted⟩ := cluster_edges _ _ _ _ covered
  have ordered : (0 :: spans.map Prod.snd).Nodup := sorted.imp (fun h => Nat.ne_of_lt h)
  have starts : ∀ n, n ∈ spans.map Prod.fst ∨ n = limit ↔ n = 0 ∨ n ∈ spans.map Prod.snd := by
    intro n
    have h := congrArg (fun xs => n ∈ xs) edges
    simpa only [List.mem_cons,List.mem_append,List.not_mem_nil,or_false,eq_iff_iff] using h.symm
  cases reader
  · rfl
  all_goals try exact filtered_edges keys pieces _ atByte (by simpa using same) ordered
  all_goals
    apply Bool.eq_iff_iff.mpr
    simp only [layoutEdge,List.contains_iff_mem,List.mem_cons,List.mem_filter,List.mem_append,
      List.not_mem_nil,or_false,Bool.and_eq_true,Bool.or_eq_true,beq_iff_eq]
    specialize starts atByte
    grind

/-- Two measurements of a single key leave no layout boundary after the first. -/
private theorem layout_edge_witness :
    layoutEdge .haskell [(741,745)] [['˥'],['˩']] [(0,2),(2,4)] 4 2 =
      layoutEdge .spec [(741,745)] [['˥'],['˩']] [(0,2),(2,4)] 4 2 :=
  layout_edge .haskell _ _ [0,2,4] _ _ _ (by decide) rfl

/-- Only the interior of the pair disappears from the set of usable offsets. -/
private theorem measured_pair_edges :
    haskellLayoutEdges [(741,745)] [['˥'],['˩']] [2,4] = [0,4] := by decide +kernel

/-- The renderer preserves the distinct diagnostics from ruby construction and base validation. -/
def rubyMessage : Nat → String
  | 0 => "input.ruby-without-runs: ruby must contain at least one base-to-annotation run"
  | 1 => "input.group-ruby-run-count: group ruby has exactly one run"
  | 2 => "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order"
  | 3 => "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation"
  | 4 => "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely"
  | 5 => "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries"
  | _ => "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster"

/-- A cursor records the next uncovered byte of each string. -/
def rubyAdvance (reader : SavedReader) (limit extent : Nat) (readingEdge : Nat → Bool)
    (cursor : Nat × Nat) (run : (Nat × Nat) × (Nat × Nat)) : Except String (Nat × Nat) :=
  match reader with
  | .rust | .ocaml =>
    if run.1.1 ≠ cursor.1 ∨ run.1.2 > limit ∨ run.1.1 ≥ run.1.2 then .error (rubyMessage 2)
    else if run.2.1 ≠ cursor.2 ∨ run.2.2 > extent ∨ run.2.1 ≥ run.2.2 ∨
        !readingEdge run.2.1 ∨ !readingEdge run.2.2 then .error (rubyMessage 3)
    else .ok (run.1.2,run.2.2)
  | .haskell | .racket | .spec =>
    if run.1.1 = cursor.1 ∧ run.1.1 < run.1.2 ∧ run.1.2 ≤ limit then
      if run.2.1 = cursor.2 ∧ run.2.1 < run.2.2 ∧ run.2.2 ≤ extent ∧
          readingEdge run.2.1 ∧ readingEdge run.2.2 then .ok (run.1.2,run.2.2)
      else .error (rubyMessage 3)
    else .error (rubyMessage 2)

/-- Check both sides in order and advance only after both have succeeded. -/
theorem ruby_advance (reader : SavedReader) (limit extent : Nat) (readingEdge : Nat → Bool)
    (cursor : Nat × Nat) (run : (Nat × Nat) × (Nat × Nat)) :
    rubyAdvance reader limit extent readingEdge cursor run = rubyAdvance .spec limit extent readingEdge cursor run := by
  cases reader <;> try rfl
  all_goals simp only [rubyAdvance,Bool.not_eq_true'] <;> grind

/-- The first bad base takes precedence even when the annotation also has a gap. -/
private theorem ruby_advance_witness :
    rubyAdvance .rust 2 2 (fun _ => true) (0,0) ((1,2),(1,2)) =
      rubyAdvance .spec 2 2 (fun _ => true) (0,0) ((1,2),(1,2)) :=
  ruby_advance .rust _ _ _ _ _

/-- The specification walks the remaining list from the current pair of cursors. -/
def rubyWalk (limit extent : Nat) (readingEdge : Nat → Bool) :
    Nat × Nat → List ((Nat × Nat) × (Nat × Nat)) → Except String (Nat × Nat)
  | pos,[] => .ok pos
  | pos,run :: rest =>
    match rubyAdvance .spec limit extent readingEdge pos run with
    | .error reason => .error reason
    | .ok next => rubyWalk limit extent readingEdge next rest

/-- A fold with early exit has the same first failure and final cursor as recursive consumption. -/
theorem ruby_walk (reader : SavedReader) (limit extent : Nat) (readingEdge : Nat → Bool)
    (cursor : Nat × Nat) (runs : List ((Nat × Nat) × (Nat × Nat))) :
    runs.foldlM (rubyAdvance reader limit extent readingEdge) cursor =
      rubyWalk limit extent readingEdge cursor runs := by
  induction runs generalizing cursor with
  | nil => rfl
  | cons run rest ih =>
    rw [List.foldlM_cons,rubyWalk,ruby_advance reader]
    cases rubyAdvance .spec limit extent readingEdge cursor run with
    | error => rfl
    | ok next => exact ih next

/-- A valid first run exposes the gap before the second annotation. -/
private theorem ruby_walk_witness :
    [((0,1),(0,1)),((1,2),(2,3))].foldlM (rubyAdvance .haskell 2 3 (fun _ => true)) (0,0) =
      rubyWalk 2 3 (fun _ => true) (0,0) [((0,1),(0,1)),((1,2),(2,3))] :=
  ruby_walk .haskell _ _ _ _ _

/-- Complete coverage requires both independent cursors to have reached their own limit. -/
def rubyAssociations (reader : SavedReader) (group : Bool) (first limit extent : Nat)
    (readingEdge : Nat → Bool) (runs : List ((Nat × Nat) × (Nat × Nat))) : Option String :=
  if runs.isEmpty then some (rubyMessage 0)
  else if group && runs.length != 1 then some (rubyMessage 1)
  else
    let finish := match reader with
      | .spec => rubyWalk limit extent readingEdge (first,0) runs
      | other => runs.foldlM (rubyAdvance other limit extent readingEdge) (first,0)
    match finish with
    | .error reason => some reason
    | .ok cursor => if cursor = (limit,extent) then none else some (rubyMessage 4)

/-- Counts precede the first broken association, which in turn precedes the final endpoint checks. -/
theorem ruby_associations (reader : SavedReader) (group : Bool) (first limit extent : Nat)
    (readingEdge : Nat → Bool) (runs : List ((Nat × Nat) × (Nat × Nat))) :
    rubyAssociations reader group first limit extent readingEdge runs =
      rubyAssociations .spec group first limit extent readingEdge runs := by
  cases reader <;> simp only [rubyAssociations,ruby_walk]

/-- A nonzero start on the base leaves the reading cursor at zero. -/
private theorem ruby_associations_witness :
    rubyAssociations .ocaml true 1 3 4 (fun n => n == 0 || n == 4) [((1,3),(0,4))] =
      rubyAssociations .spec true 1 3 4 (fun n => n == 0 || n == 4) [((1,3),(0,4))] :=
  ruby_associations .ocaml _ _ _ _ _ _

/-- Both count errors, both partitions, incomplete coverage and a valid association have witnesses. -/
private theorem ruby_association_examples :
    let check := rubyAssociations .spec true 0 2 2 (fun n => n == 0 || n == 2)
    check [] = some (rubyMessage 0) ∧
      check [((1,2),(1,2)),((0,1),(0,1))] = some (rubyMessage 1) ∧
      check [((1,2),(1,2))] = some (rubyMessage 2) ∧
      check [((0,1),(0,1))] = some (rubyMessage 3) ∧
      check [((0,1),(0,2))] = some (rubyMessage 4) ∧
      check [((0,2),(0,2))] = none := by decide +kernel

/-- A partition is the list of consecutive pairs in its boundary sequence. -/
private theorem edge_clusters (boundaries : List Nat) (limit cursor : Nat) (spans : List (Nat × Nat))
    (accepted : clusterCoverage boundaries limit cursor spans = true) :
    (cursor :: spans.map Prod.snd).zip (spans.map Prod.snd) = spans := by
  induction spans generalizing cursor with
  | nil => rfl
  | cons span rest ih =>
    obtain ⟨a,b⟩ := span
    rw [clusterCoverage] at accepted
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    split at accepted
    · contradiction
    rename_i nonempty fits edges
    simp at fits
    have equal : a = cursor := by omega
    simp only [List.map_cons,List.zip_cons_cons,ih _ accepted,equal]

/-- On distinct offsets, two consecutive ordinals name exactly one pair of neighbors. -/
private theorem ordinal_adjacent (edges : List Nat) (a b : Nat) (unique : edges.Nodup) :
    (a,b) ∈ edges.zip edges.tail ↔ b ∈ edges ∧ edges.idxOf b = edges.idxOf a + 1 := by
  induction edges with
  | nil => simp
  | cons x rest ih =>
    have fresh := (List.nodup_cons.mp unique).1
    specialize ih (List.nodup_cons.mp unique).2
    cases rest with
    | nil => simp [List.idxOf_cons] <;> grind
    | cons y more =>
      have skipped : (x,b) ∉ (y :: more).zip more := fun h => fresh (List.of_mem_zip h).1
      have other : (a,x) ∉ (y :: more).zip more := fun h =>
        fresh (List.mem_cons_of_mem _ (List.of_mem_zip h).2)
      by_cases isLast : b = x
      · subst b
        have different : x ≠ y := fun h => fresh (List.mem_cons.mpr (Or.inl h))
        simp [other,different]
      by_cases isFirst : a = x
      · subst a
        simp only [List.tail_cons,List.zip_cons_cons,List.mem_cons,Prod.mk.injEq,skipped,
          List.idxOf_cons_self,List.idxOf_cons,beq_iff_eq]
        grind
      simp only [List.tail_cons,List.zip_cons_cons,List.mem_cons,Prod.mk.injEq,isFirst,false_and,
        false_or,isLast] at ih ⊢
      rw [List.idxOf_cons (x := x) (y := b),List.idxOf_cons (x := x) (y := a)]
      simp [Ne.symm isFirst,Ne.symm isLast]
      exact ih

/-- The Rust ordinal test and the direct cluster searches used for mono ruby. -/
def monoBase (reader : SavedReader) (spans : List (Nat × Nat)) (limit : Nat) (base : Nat × Nat) : Bool :=
  match reader with
  | .rust =>
    let edges := spans.map Prod.fst ++ [limit]
    edges.contains base.1 && edges.contains base.2 && decide (edges.idxOf base.2 - edges.idxOf base.1 = 1)
  | .ocaml | .racket => spans.any (fun span => span.1 == base.1 && span.2 == base.2)
  | .haskell | .spec => spans.contains base

/-- An ordinal difference of one requires an exact cluster, even across multi-byte characters. -/
theorem mono_base (reader : SavedReader) (boundaries : List Nat) (spans : List (Nat × Nat)) (limit : Nat)
    (base : Nat × Nat) (covered : clusterCoverage boundaries limit 0 spans = true) :
    monoBase reader spans limit base = decide (base ∈ spans) := by
  obtain ⟨a,b⟩ := base
  cases reader
  case rust =>
    obtain ⟨edges,sorted⟩ := cluster_edges _ _ _ _ covered
    have distinct : (0 :: spans.map Prod.snd).Nodup := sorted.imp (fun h => Nat.ne_of_lt h)
    have steps := ordinal_adjacent _ a b distinct
    have adjacent := edge_clusters _ _ _ _ covered
    rw [List.tail_cons,adjacent] at steps
    apply Bool.eq_iff_iff.mpr
    simp only [monoBase,← edges,Bool.and_eq_true,List.contains_iff_mem,decide_eq_true_eq]
    constructor
    · rintro ⟨⟨_,present⟩,diff⟩
      exact steps.mpr ⟨present,by omega⟩
    · intro found
      have h := steps.mp found
      rw [← adjacent] at found
      exact ⟨⟨(List.of_mem_zip found).1,h.1⟩,by omega⟩
  all_goals simp [monoBase] <;> grind

/-- One run covering both shaped clusters fails the mono check. -/
private theorem mono_base_witness :
    monoBase .rust [(0,2),(2,5)] 5 (0,5) = decide ((0,5) ∈ ([(0,2),(2,5)] : List (Nat × Nat))) :=
  mono_base .rust [0,2,5] _ _ _ (by decide)

/-- The paragraph builder checks each base in order, applying the mono rule only after the edge test. -/
def rubyBaseError (reader : SavedReader) (mono : Bool) (baseEdge : Nat → Bool)
    (spans : List (Nat × Nat)) (limit : Nat) (run : (Nat × Nat) × (Nat × Nat)) : Option String :=
  if !(baseEdge run.1.1 && baseEdge run.1.2) then some (rubyMessage 5)
  else if mono && !monoBase reader spans limit run.1 then some (rubyMessage 6)
  else none

/-- The complete run list reports the same first base error, including a later invalid cluster split. -/
theorem ruby_bases (reader : SavedReader) (mono : Bool) (baseEdge : Nat → Bool)
    (boundaries : List Nat) (spans : List (Nat × Nat)) (limit : Nat) (runs : List ((Nat × Nat) × (Nat × Nat)))
    (covered : clusterCoverage boundaries limit 0 spans = true) :
    runs.findSome? (rubyBaseError reader mono baseEdge spans limit) =
      runs.findSome? (rubyBaseError .spec mono baseEdge spans limit) := by
  have same : rubyBaseError reader mono baseEdge spans limit =
      rubyBaseError .spec mono baseEdge spans limit := by
    funext run
    simp only [rubyBaseError,mono_base reader _ _ _ _ covered,mono_base .spec _ _ _ _ covered]
  rw [same]

/-- The first base is a single cluster, while the second base spans two. -/
private theorem ruby_bases_witness :
    [((0,1),(0,1)),((1,3),(1,2))].findSome? (rubyBaseError .rust true (fun _ => true) [(0,1),(1,2),(2,3)] 3) =
      [((0,1),(0,1)),((1,3),(1,2))].findSome? (rubyBaseError .spec true (fun _ => true) [(0,1),(1,2),(2,3)] 3) :=
  ruby_bases .rust _ _ [0,1,2,3] _ _ _ (by decide)

/-- Compose the reader for one ruby association with its paragraph check.
The caller has already checked the declared endpoints and the annotation's measured fields. -/
def checkedRuby (reader : SavedReader) (keys : List (Nat × Nat)) (group mono : Bool)
    (source reading : List (List Char)) (body marks : List (Nat × Nat)) (size extent : Nat)
    (base : Nat × Nat) (runs : List ((Nat × Nat) × (Nat × Nat))) : Option String :=
  let baseEdge := layoutEdge reader keys source body size
  let markEdge := layoutEdge reader keys reading marks extent
  match rubyAssociations reader group base.1 base.2 extent markEdge runs with
  | some reason => some reason
  | none =>
    if !(baseEdge base.1 && baseEdge base.2) then some "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"
    else runs.findSome? (rubyBaseError reader mono baseEdge body size)

/-- Both ordered partitions suffice to carry through the pair restrictions and the mono test. -/
theorem checked_ruby (reader : SavedReader) (keys : List (Nat × Nat)) (group mono : Bool)
    (source reading : List (List Char)) (body marks : List (Nat × Nat)) (size extent : Nat)
    (base : Nat × Nat) (runs : List ((Nat × Nat) × (Nat × Nat))) (bodyEdges markEdges : List Nat)
    (text : clusterCoverage bodyEdges size 0 body = true) (annotation : clusterCoverage markEdges extent 0 marks = true)
    (slices : body.length = source.length) (pieces : marks.length = reading.length) :
    checkedRuby reader keys group mono source reading body marks size extent base runs =
      checkedRuby .spec keys group mono source reading body marks size extent base runs := by
  have starts : layoutEdge reader keys source body size = layoutEdge .spec keys source body size :=
    funext (fun byte => layout_edge reader keys source _ _ _ byte text slices)
  have ends : layoutEdge reader keys reading marks extent = layoutEdge .spec keys reading marks extent :=
    funext (fun byte => layout_edge reader keys reading _ _ _ byte annotation pieces)
  simp only [checkedRuby,starts,ends,ruby_associations reader,ruby_bases reader _ _ _ _ _ _ text]

/-- Separate measurements of one key allow the association to cover the full pair. -/
private theorem checked_ruby_witness :
    checkedRuby .haskell [(741,745)] true false [['˥'],['˩']] [['a']] [(0,2),(2,4)] [(0,1)] 4 1
      (0,4) [((0,4),(0,1))] =
    checkedRuby .spec [(741,745)] true false [['˥'],['˩']] [['a']] [(0,2),(2,4)] [(0,1)] 4 1
      (0,4) [((0,4),(0,1))] :=
  checked_ruby .haskell _ _ _ _ _ _ _ _ _ _ _ [0,2,4] [0,1] (by decide) (by decide) rfl rfl

/-- Every association is checked before testing the first base for a split shaped cluster. -/
private theorem association_precedence :
    let check := checkedRuby .spec [] false true [['a','b']] [['c'],['d']] [(0,2)] [(0,1),(1,2)] 2 2 (0,2)
    check [((0,1),(0,1)),((1,2),(0,2))] = some (rubyMessage 3) ∧
      check [((0,1),(0,1)),((1,2),(1,2))] = some (rubyMessage 5) ∧
      checkedRuby .spec [] false true [['a'],['b']] [['c']] [(0,1),(1,2)] [(0,1)] 2 1 (0,2) [((0,2),(0,1))] =
        some (rubyMessage 6) := by decide +kernel

/-- Furiwake line counts and jidori cell counts are nonzero unsigned short integers. -/
def constructCount (reader : SavedReader) : SavedCheck
  | .number n => checkedMinimum reader n
  | _ => false

/-- Missing and malformed counts both fail before layout. -/
theorem construct_count (reader : SavedReader) (value : JsonDatum) :
    constructCount reader value = constructCount .spec value := by
  cases value <;> simp only [constructCount,checked_minimum reader]

/-- The largest unsigned short remains valid. -/
private theorem construct_count_witness :
    constructCount .ocaml (.number 65535) = constructCount .spec (.number 65535) :=
  construct_count .ocaml _

/-- OCaml consumes the complete UTF-8 spelling while the other readers see a sequence of scalars. -/
def inputScalar (reader : SavedReader) : SavedCheck :=
  match reader with
  | .ocaml => ocamlMark
  | _ => savedScalar

/-- Emphasis and character tab alignment require one complete scalar. -/
theorem input_scalar (reader : SavedReader) (value : JsonDatum) :
    inputScalar reader value = savedScalar value := by
  cases reader <;> simp only [inputScalar,same_scalar]

/-- A variation selector contributes a second scalar. -/
private theorem input_scalar_witness :
    inputScalar .ocaml (.text ['月','︀']) = savedScalar (.text ['月','︀']) :=
  input_scalar .ocaml _

/-- The default position is used only for an absent field.
The document-only key is rejected by the closed-object check on all other requests. -/
def constructSide (reader : SavedReader) (document script : Bool) (position : Option JsonDatum) : Option Bool :=
  let permitted := document && script
  match reader with
  | .rust | .spec => scriptPosition document script position
  | .racket =>
    if !permitted && position.isSome then none
    else
      let field := (position.map ruleString).getD (some "superscript")
      if field == some "superscript" || field == some "subscript" then some (field == some "subscript") else none
  | .ocaml | .haskell =>
    match position with
    | none => some false
    | some value =>
      if permitted then
        match ruleString value with
        | some "superscript" => some false
        | some "subscript" => some true
        | _ => none
      else none

/-- The selected side, including refusal of a present null, agrees under both request formats. -/
theorem construct_side (reader : SavedReader) (document script : Bool) (position : Option JsonDatum) :
    constructSide reader document script position = scriptPosition document script position := by
  cases position with
  | none => cases reader <;> simp [constructSide,scriptPosition]
  | some value =>
    cases reader <;> simp only [constructSide,scriptPosition,Option.isSome_some,Option.map_some,Option.getD_some]
    all_goals cases value <;> simp [ruleString] <;> try grind
    rename_i chars
    generalize String.ofList chars = side
    cases document <;> cases script <;> simp
    by_cases above : side = "superscript"
    · subst side
      decide
    by_cases below : side = "subscript"
    · subst side
      decide
    split <;> simp_all

/-- The document flag alone cannot add a position to a reference mark. -/
private theorem construct_side_witness :
    constructSide .racket true false (some (.text [])) = scriptPosition true false (some (.text [])) :=
  construct_side .racket _ _ _

/-- All ruby runs are relative to the two measured strings.
The enclosing interval is checked before the payload is accepted. -/
def rubyFields (reader : SavedReader) (source : List Char) (value : JsonDatum) : Bool :=
  let base := noteInterval value
  let annotation := noteField "annotation" value
  closedInput ["kind","range","ruby_kind","annotation","runs"] value &&
    savedChoice ["mono","group","jukugo"] (noteField "ruby_kind" value) &&
    annotationFields reader annotation &&
    rubyRunArray reader source (inputChars annotation) base.1 base.2 (noteField "runs" value)

/-- Each annotation receives its own byte budget from the same finite input. -/
theorem ruby_fields (reader : SavedReader) (source : List Char) (value : JsonDatum)
    (body : (String.ofList source).utf8ByteSize ≤ 4194304) (valid : wireDomain value = true) :
    rubyFields reader source value = rubyFields .spec source value := by
  have domain := lookup_domain "annotation" value valid
  simp only [rubyFields,annotation_fields reader _ domain,ruby_run_array reader _ _ _ _ _ body (input_budget _ domain)]

/-- A missing reading is rejected even with valid bytes in the paragraph. -/
private theorem ruby_fields_witness :
    rubyFields .haskell ['月'] (.object []) = rubyFields .spec ['月'] (.object []) :=
  ruby_fields .haskell _ _ (by decide +kernel) (by simp [wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount])

/-- The kind determines all admissible fields, the count units and the source of each annotation. -/
def constructPayload (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum) :
    Option String → Bool
  | some "ruby" => rubyFields reader source value
  | some "tate-chu-yoko" | some "warichu" | some "formula" => closedInput ["kind","range"] value
  | some "emphasis-dots" =>
    closedInput ["kind","range","mark"] value && inputScalar reader (noteField "mark" value)
  | some "jidori" =>
    closedInput ["kind","range","cells"] value && constructCount reader (noteField "cells" value)
  | some "furiwake" =>
    closedInput ["kind","range","columns","line_gap"] value &&
    constructCount reader (noteField "columns" value) && savedMeasure reader .extent (noteField "line_gap" value)
  | some "reference-mark" =>
    closedInput ["kind","range","annotation"] value && annotationFields reader (noteField "annotation" value)
  | some "script" =>
    closedInput ["kind","range","annotation","position"] value &&
    (constructSide reader document true (noteMember "position" value)).isSome &&
    annotationFields reader (noteField "annotation" value)
  | _ => false

/-- The nine payloads are checked under the actual input format. -/
theorem construct_payload (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum)
    (kind : Option String) (body : (String.ofList source).utf8ByteSize ≤ 4194304)
    (valid : wireDomain value = true) :
    constructPayload reader document source value kind = constructPayload .spec document source value kind := by
  have domain := lookup_domain "annotation" value valid
  unfold constructPayload
  split <;> simp only [ruby_fields reader _ _ body valid,input_scalar,construct_count reader,
    same_measure reader,annotation_fields reader _ domain,construct_side]

/-- An object without a construct kind does not become a reference mark. -/
private theorem construct_payload_witness :
    constructPayload .ocaml false ['月'] emptyAnnotation none =
      constructPayload .spec false ['月'] emptyAnnotation none :=
  construct_payload .ocaml _ _ _ _ (by decide +kernel) empty_annotation_domain

/-- The same nonempty source slice guards all nine kinds, including those without a payload. -/
def constructFields (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum) : Bool :=
  rubySlice reader source 0 (String.ofList source).utf8ByteSize (noteField "range" value) &&
    constructPayload reader document source value (ruleString (noteField "kind" value))

/-- Slice rejection and payload rejection have the same field diagnostic. -/
theorem construct_fields (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum)
    (body : (String.ofList source).utf8ByteSize ≤ 4194304) (valid : wireDomain value = true) :
    constructFields reader document source value = constructFields .spec document source value := by
  unfold constructFields
  rw [ruby_slice reader source _ _ _ body,construct_payload reader document _ _ _ body valid]

/-- A valid document script with a nonempty base and an empty annotation. -/
private def subscriptInput : JsonDatum :=
  .object [("kind".toList,.text "script".toList),("range".toList,.array [.number 1,.number 4]),
           ("annotation".toList,emptyAnnotation),("position".toList,.text "subscript".toList)]

/-- The script and its nested measurements are in the decoded domain. -/
private theorem subscript_domain : wireDomain subscriptInput = true := by
  simp [subscriptInput,emptyAnnotation,wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide +kernel

/-- The base ends exactly at the end of the second scalar. -/
private theorem construct_fields_witness :
    constructFields .racket true ['a','月'] subscriptInput = constructFields .spec true ['a','月'] subscriptInput :=
  construct_fields .racket _ _ _ (by decide +kernel) subscript_domain

/-- A present field must be an array even when it contains no entries. -/
def constructArray (reader : SavedReader) (document : Bool) (source : List Char) : SavedCheck
  | .array items => items.all (constructFields reader document source)
  | _ => false

/-- Every element of an arbitrary finite array keeps its own measurement and source budgets. -/
theorem construct_array (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum)
    (body : (String.ofList source).utf8ByteSize ≤ 4194304) (valid : wireDomain value = true) :
    constructArray reader document source value = constructArray .spec document source value := by
  cases value <;> try rfl
  rename_i items
  apply Bool.eq_iff_iff.mpr
  simp only [constructArray,List.all_eq_true]
  constructor <;> intro pass item member
  · rw [← construct_fields reader document source item body (item_domain _ _ valid member)]
    exact pass item member
  · rw [construct_fields reader document source item body (item_domain _ _ valid member)]
    exact pass item member

/-- A present null at the end makes the entire list invalid. -/
private theorem construct_array_witness :
    constructArray .haskell true ['a','月'] (.array [subscriptInput,.null]) =
      constructArray .spec true ['a','月'] (.array [subscriptInput,.null]) :=
  construct_array .haskell _ _ _ (by decide +kernel) (by
    simp [subscriptInput,emptyAnnotation,wireDomain,boundedDatum,uniqueKeys,integerValues,keyCount] <;> decide +kernel)

/-- The same object is a document script, a forbidden legacy extension, and an invalid middle-byte slice. -/
private theorem script_input_examples :
    constructFields .spec true ['a','月'] subscriptInput = true ∧
    constructFields .spec false ['a','月'] subscriptInput = false ∧
    constructFields .spec true ['月','a'] subscriptInput = false := by
  decide +kernel

/-- A missing key stays inside the domain even on an empty object. -/
private theorem lookup_domain_witness :
    wireDomain (noteField "constructs" (.object [])) = true :=
  lookup_domain "constructs" (.object []) (by
    simp [wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel)

/-- A source with a supplementary character contributes its encoded width. -/
private theorem input_budget_witness :
    (String.ofList (inputChars (.object [("source".toList,.text ['𠮟'])]))).utf8ByteSize ≤ 4194304 :=
  input_budget _ (by
    simp [wireDomain,boundedDatum,integerValues,uniqueKeys,keyCount] <;> decide +kernel)

/-- Conflicting measures prevent a frame handler from emitting its marker. -/
private theorem frame_preserves_witness :
    frameRun .spec (markedFrame 2) [badMeasure] = frameRun .spec frameMarker [badMeasure] :=
  frame_preserves frameMarker (markedFrame 2) (by
    intro n i x e failure
    simp [frameMarker] at failure) [badMeasure] (by rw [bad_measure_error])

/-- A Rust dimension uses the full positive signed range. -/
private theorem same_measure_witness : savedMeasure .rust .dimension = savedMeasure .spec .dimension :=
  same_measure .rust .dimension

/-- The target and byte are required even on a first-page mark. -/
private theorem same_mark_witness : savedMark .haskell = savedMark .spec :=
  same_mark .haskell

/-- The selected area uses a positive number of cells. -/
private theorem note_dimension_witness : 0 < noteNumber "characters_per_line" adjacentBand :=
  note_dimension adjacentBand "characters_per_line" rfl

/-- An empty source admits exactly the empty coverage array. -/
private theorem clusters_empty_witness :
    (String.ofList []).utf8ByteSize = 0 ↔ (.array [] : JsonDatum) = .array [] :=
  clusters_empty .ocaml [] (.array []) rfl

end Jlreq.Wire
