-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Character pairs in the six tables

These rules compute the printed tables from classes and their roles.
They take no input from a transcription or an engine.
Rules for individual occurrences apply after the class lookup.
-/

namespace Jlreq.Appendix

/-- The axes in the PDFs omit the formula classes of §3.7.4. -/
def classes : List Nat :=
  [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
   19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30]

/-- The line head on the left axis or the line end on the right axis is zero. -/
def axes (table : Nat) : List Nat :=
  if table == 2 || table == 6 then classes else 0 :: classes

/-- The ten classes in §3.1.7. -/
def cannotStart (c : Nat) : Bool :=
  [2, 3, 4, 5, 6, 7, 9, 10, 11, 29].contains c

/-- The two classes in §3.1.8. -/
def cannotEnd (c : Nat) : Bool :=
  c == 1 || c == 28

private def ruby (c : Nat) : Bool := c == 22 || c == 23

/-- The two sides of a warichu act as line edges for these adjacencies.
A reference mark stays with the preceding text and a prefix with its following unit. -/
def impossible (a b : Nat) : Bool :=
  ((a == 0 || a == 28) && (cannotStart b || b == 20 || b == 0)) ||
  ((b == 0 || b == 29) && (cannotEnd a || a == 12)) ||
  (a == 28 && (ruby b || b == 28)) || (b == 29 && (ruby a || a == 29))

/-- An impossible adjacency differs from an adjacency whose characters stay together. -/
inductive Break where
  /-- The adjacency is outside the printed convention. -/
  | impossible
  /-- The pair has no break opportunity. -/
  | joined
  /-- Occurrence rules can further restrict this pair. -/
  | opportunity
  deriving BEq, DecidableEq

/-- Table 2 before the exceptions in §C.2 or the relaxations in §C.3.
The blank cells for C.2 notes 5 through 8, 10, 11, and 13 defer to the occurrence. -/
def tableTwo (a b : Nat) : Break :=
  if impossible a b || (a == 28 && b == 26) then .impossible
  else if cannotEnd a || cannotStart b || a == 12 || b == 20 ||
      (a == 24 && (b == 13 || b == 24)) ||
      (a == 25 && (b == 25 || b == 27)) ||
      (a == 27 && (b == 24 || b == 25 || b == 27)) then .joined
  else .opportunity

/-- The complete columns comprise the ten line-start prohibitions and cl-20.
The eleventh column comes from the reference mark rule in §3.1.10. -/
theorem prohibited_columns :
    classes.filter (fun b => classes.all (fun a => tableTwo a b != .opportunity)) =
      [2, 3, 4, 5, 6, 7, 9, 10, 11, 20, 29] := by
  decide +kernel

/-- Table 2 blocks breaks after prefixed abbreviations and both opening classes. -/
theorem prohibited_rows :
    classes.filter (fun a => classes.all (fun b => tableTwo a b != .opportunity)) =
      [1, 12, 28] := by
  decide +kernel

/-- The column check includes the reference mark. -/
private theorem prohibited_columns_witness :
    classes.filter (fun b => classes.all (fun a => tableTwo a b != .opportunity)) =
      [2, 3, 4, 5, 6, 7, 9, 10, 11, 20, 29] :=
  prohibited_columns

/-- The row check includes the prefixed abbreviation. -/
private theorem prohibited_rows_witness :
    classes.filter (fun a => classes.all (fun b => tableTwo a b != .opportunity)) =
      [1, 12, 28] :=
  prohibited_rows

end Jlreq.Appendix
