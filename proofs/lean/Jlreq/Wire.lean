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

end Jlreq.Wire
