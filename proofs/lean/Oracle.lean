-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq

/-!
# The vector oracle

`lake exe jlreq-oracle DIRECTORY` evaluates the proved models over fixed inputs and writes one tab-separated file per Rust function into `DIRECTORY`.
`just lean-vectors` writes them into `vectors/`, where they are committed, and `just lean-vectors-check` writes them again under `target/lean/vectors` and requires the same bytes.
A test beside each Rust function reads its file and requires the function to answer every row as the model does, but for the rows it lists by line as the ones where the function is known to depart from the model, where it requires the function to depart.

A file's first line names its columns, and every other line is one input and what the model answers for it.
The inputs of an integer function are an exhaustive run around zero, the boundaries of the type the Rust function takes, and a stream from a linear congruential generator of this module's own, so nothing the output depends on can change with a library, the clock or a seed chosen at run time.
The inputs of a function over a paragraph's lines are shaped the same way: every input of a small domain, the inputs at its edges, and inputs the same generator draws.
The inputs of a search are shaped the same way: every predicate over a small interval, the predicates that rise over wider ones, intervals at the edges of the `i64` the Rust search counts in, and searches the same generator draws.
The inputs of the reordering of a line are shaped the same way: every line of a small domain of cells, the lines at the edges of the levels a cell can have and of a line's length, and lines the same generator draws.
The inputs of a distribution are shaped the same way: every amount over every list of a few sites with small weights and ceilings, the amounts and sites at the edges of the types the Rust function takes, and distributions the same generator draws, each under both answers of `adjustment.remainder`.
They stay inside the domain on which the model's module documentation says the Rust function computes what the model does, and reach its edges; outside it the Rust function saturates or clamps, which no theorem is about.
A list in a field has its items separated by commas, and is `none` when it has no item, so that no field is empty and no line ends in a tab; a half-open interval is written as Rust writes a range, `start..end`.
A predicate is written as the closed intervals it holds on, each as Rust writes an inclusive range, `first..=last`.
The inputs of the ruby arithmetic are shaped the same way: every input of a small domain, the inputs at the edges of the bounds within which `Jlreq/Ruby.lean` says the Rust function computes exactly, and inputs the same generator draws.
A ruby run is written as the advances of its base characters and of its ruby characters, from which the test beside the function builds it, a compound of §F.3 as the count and the width set solid of each base character's ruby, and a truth value as `true` or `false`.
The oracle runs compiled code, so a model definition it calls may carry no `implemented_by` and no `extern`, which `xtask lean` refuses; either would let the executable compute something other than the definition the theorems are about.
`xtask lean` also requires what `files` pairs with each file's name to name the model its entry in `THEOREMS.toml` records, directly or through a definition here, and no definition here to share a model's name.
-/

open Jlreq.Contract
open Jlreq.Bidi
open Jlreq.Distribute
open Jlreq.Partition
open Jlreq.Ruby

namespace JlreqOracle

/-- The smallest `i32`. -/
def i32Min : Int := -2147483648

/-- The largest `i32`. -/
def i32Max : Int := 2147483647

/-- The largest `usize` of a 64-bit target, the furthest offset a Rust range can reach there and the largest ordinal a construct can have there. -/
def usizeMax : Nat := 18446744073709551615

/-- One step of Knuth's MMIX linear congruential generator, modulo `2^64`. -/
def step (state : UInt64) : UInt64 :=
  state * 6364136223846793005 + 1442695040888963407

/-- Where every stream of this oracle starts: the bytes of `jlreq`. -/
def seed : UInt64 := 0x6A6C726571

/-- `count` states of the generator after `start`, in the order it produces them. -/
def statesAfter (start : UInt64) (count : Nat) : List UInt64 :=
  (List.range count).foldl (fun (state, found) _ => (step state, found ++ [step state])) (start, []) |>.2

/-- `count` states of the generator after `seed`, in the order it produces them. -/
def states (count : Nat) : List UInt64 :=
  statesAfter seed count

/-- An `i32` from the high thirty-two bits of a generator state: under a power-of-two modulus the low bits repeat with short periods and the high ones do not. -/
def toI32 (state : UInt64) : Int :=
  Int.ofNat (state >>> 32).toNat - 2147483648

/-- The inputs of a function over `i32`: every value within 64 of zero, the values at and next to each boundary and each power of two it crosses, then 256 values the generator draws, each once and in that order. -/
def i32Inputs : List Int :=
  let around := (List.range 129).map fun (offset : Nat) => Int.ofNat offset - 64
  let edges := [i32Min, i32Min + 1, i32Min + 2, -1073741825, -1073741824, -1073741823,
    1073741823, 1073741824, 1073741825, i32Max - 2, i32Max - 1, i32Max]
  let drawn := (states 256).map toI32
  (around ++ edges ++ drawn).eraseDups

/-- What `halve` puts before the base character under `leading` of an input that is not negative, the part `halve_leading_halfRoundedUp` says is the model's half of it, or `none` for an input below zero, which is no amount `halve` splits. -/
def leadingHalfField (value : Int) : String :=
  if value < 0 then "none" else toString (halve .leading value.toNat).1

/-- The vectors of `half_rounded_up`: each input, the model's half of it, and the part `halve` puts first of an input that is not negative. -/
def halfRoundedUpVectors : List String :=
  "value\thalf\tleading" :: i32Inputs.map fun value =>
    s!"{value}\t{halfRoundedUp value}\t{leadingHalfField value}"

/-- One hiragana reading in both writing modes under both alignment requests. -/
def monoPlacementVectors : List String :=
  let widths := List.range 8 ++ [499, 500, 501, 2147483147]
  "vertical\tshoulder\tspare\tleading" ::
    [false, true].flatMap fun vertical =>
    [false, true].flatMap fun shoulder =>
    widths.map fun spare =>
      let leading := Jlreq.LineComposition.monoLeading vertical shoulder spare
      s!"{vertical}\t{shoulder}\t{spare}\t{leading}"

/-- The preceding punctuation keeps its own space through step 3.
The 350-unit word space in the last example can give up 100 units at step 1. -/
def finalDotVectors : List String :=
  "source\tshortage\tbefore\tafter" ::
    [("日・", 0, 0), ("。・", 500, 0), ("、・", 500, 0), ("・・", 250, 0),
     ("A B・", 0, 100)].flatMap fun (source, previous, earlier) =>
    [0, 1, 99, 100, 101, 249, 250, 251, 499, 500].map fun shortage =>
      let sides := Jlreq.LineComposition.finalDot previous 250 shortage earlier
      s!"{source}\t{shortage}\t{sides.1}\t{sides.2}"

/-- Figure 75, both carriers of the em, and measures on either side of the threshold. -/
def sentenceWrapVectors : List String :=
  "em\tmeasure\tposition\texplicit\ttrailing\thead" ::
    [1, 999, 1000].flatMap fun em =>
    [12, 13].flatMap fun position =>
    [13 * em - 1, 13 * em, 13 * em + 1].flatMap fun measure =>
    [false, true].map fun explicit =>
      let spacing := Jlreq.LineComposition.sentenceEnd em measure (position * em)
      s!"{em}\t{measure}\t{position}\t{explicit}\t{spacing.1}\t{spacing.2}"

/-- A list as one field of a vector file: its items separated by commas, or `none` when it has none. -/
def field (items : List String) : String :=
  if items.isEmpty then "none" else ",".intercalate items

/-- Numbers as one field of a vector file, each in decimal. -/
def numbersField (values : List Nat) : String :=
  field (values.map toString)

/-- Half-open intervals as one field of a vector file, each as Rust writes a range. -/
def rangesField (intervals : List (Nat × Nat)) : String :=
  field (intervals.map fun (start, stop) => s!"{start}..{stop}")

/-- Integers as one field of a vector file, each in decimal. -/
def integersField (values : List Int) : String :=
  field (values.map toString)

/-- Every list of `count` items, each one of `choices`, in lexicographic order. -/
def tuples {α : Type} (choices : List α) : Nat → List (List α)
  | 0 => [[]]
  | count + 1 => choices.flatMap fun first => (tuples choices count).map (first :: ·)

/-- Every sublist of `items`, each in the order `items` has it. -/
def sublists : List Nat → List (List Nat)
  | [] => [[]]
  | first :: rest => (sublists rest).flatMap fun kept => [kept, first :: kept]

/-- Every break sequence the composer can cut `count` clusters at: from `0` to `count`, each break after the one before it, and the one break `0` where there is no cluster. -/
def cuts (count : Nat) : List (List Nat) :=
  if count = 0 then [[0]] else
    (sublists (List.range' 1 (count - 1))).map fun inner => 0 :: inner ++ [count]

/-- The paragraphs of the small domain, each as its clusters' widths in bytes and a break sequence: every paragraph of at most four clusters, each one to three bytes long, cut every way it can be. -/
def smallParagraphs : List (List Nat × List Nat) :=
  (List.range 5).flatMap fun count =>
    (tuples [1, 2, 3] count).flatMap fun widths => (cuts count).map fun breaks => (widths, breaks)

/-- The paragraphs at the edges: a cluster of twenty-five bytes, as long as a family emoji joined by zero-width joiners, between two of four, the longest a UTF-8 scalar is, cut every way; and sixty-four clusters cut after every one, and cut nowhere. -/
def edgeParagraphs : List (List Nat × List Nat) :=
  let long := [4, 25, 4]
  let many := (List.range 64).map fun ordinal => ordinal % 4 + 1
  (cuts 3).map (fun breaks => (long, breaks)) ++ [(many, List.range 65), (many, [0, 64])]

/-- `count` draws one after another from the states after `start`: `draw` takes the state before the first one it uses, and returns what it drew with the last state it used, after which the next draw begins. -/
def drawAll {α : Type} (draw : UInt64 → α × UInt64) (start : UInt64) (count : Nat) : List α :=
  ((List.range count).foldl (fun ((state, found) : UInt64 × List α) _ =>
      let (item, next) := draw state
      (next, found ++ [item])) (start, [])).2

/-- A paragraph the generator draws from the states after `start`, with the last state it used.

The first state says how many clusters there are, one to thirty-two, by its top five bits.
Each cluster then takes the next state, whose top two bits give its width, one to four bytes, and whose next bit says whether a break follows it. -/
def drawnParagraph (start : UInt64) : (List Nat × List Nat) × UInt64 :=
  let head := step start
  let count := (head >>> 59).toNat + 1
  let drawn := statesAfter head count
  let widths := drawn.map fun (state : UInt64) => (state >>> 62).toNat + 1
  let inner := ((List.range' 1 (count - 1)).zip drawn).filterMap fun ((boundary, state) : Nat × UInt64) =>
    if (state >>> 61).toNat % 2 = 1 then some boundary else none
  ((widths, 0 :: inner ++ [count]), drawn.getLastD head)

/-- The paragraphs of `compose`'s vectors: the small domain, the edges, then 128 paragraphs the generator draws one after another. -/
def paragraphs : List (List Nat × List Nat) :=
  smallParagraphs ++ edgeParagraphs ++ drawAll drawnParagraph seed 128

/-- The vectors of `compose`: each paragraph's clusters' widths in bytes and the break sequence it is cut at, then the bytes each cluster holds, and the clusters and the bytes each line holds, as the model cuts it. -/
def composeVectors : List String :=
  "widths\tbreaks\tclusters\tlines\tbytes" :: paragraphs.map fun (widths, breaks) =>
    let cut := lines breaks
    let held := (List.range widths.length).map fun ordinal => byteRange widths (ordinal, ordinal + 1)
    let reached := cut.map (byteRange widths)
    s!"{numbersField widths}\t{numbersField breaks}\t{rangesField held}\t{rangesField cut}\t{rangesField reached}"

/-- The line ranges of the small domain, each with the length of a source: every list of at most three, each between two of `0`, `1` and `2` in either direction, against a source of each of those lengths. -/
def smallCoverage : List (List (Nat × Nat) × Nat) :=
  let ends := [0, 1, 2]
  let intervals := ends.flatMap fun start => ends.map fun stop => (start, stop)
  let found := (List.range 4).flatMap fun count => tuples intervals count
  found.flatMap fun ranges => ends.map fun source => (ranges, source)

/-- The line ranges at the edges: ranges that reach the largest `usize`, and a source that long with no line. -/
def edgeCoverage : List (List (Nat × Nat) × Nat) :=
  [([(0, usizeMax)], usizeMax), ([(0, usizeMax)], usizeMax - 1),
    ([(0, usizeMax - 1), (usizeMax - 1, usizeMax)], usizeMax), ([(0, usizeMax), (usizeMax, usizeMax)], usizeMax),
    ([(usizeMax, 0)], 0), ([(0, usizeMax), (usizeMax, 0)], 0), ([], usizeMax)]

/-- Line ranges the generator draws from the states after `start`, with the length of a source and the last state it used.

The first state says how many ranges there are, one to eight, by its top three bits, and each range then takes the next state.
A range starts where the one before it ended, or at `0` for the first, but one after that when the top four bits of its state are `14` and one before it when they are `15`; it then runs forwards as far as the next four bits say, or backwards one further than that when the four after those are all set.
The source ends where the last range does, but one after that when bits 56 to 59 of the first state are `14` and one before it when they are `15`. -/
def drawnCoverage (start : UInt64) : (List (Nat × Nat) × Nat) × UInt64 :=
  let head := step start
  let drawn := statesAfter head ((head >>> 61).toNat + 1)
  let (last, ranges) := drawn.foldl (fun ((previous, found) : Nat × List (Nat × Nat)) (state : UInt64) =>
      let nudge := (state >>> 60).toNat
      let begin := if nudge = 14 then previous + 1 else if nudge = 15 then previous - 1 else previous
      let length := (state >>> 56).toNat % 16
      let stop := if (state >>> 52).toNat % 16 = 15 then begin - (length + 1) else begin + length
      (stop, found ++ [(begin, stop)])) (0, [])
  let nudge := (head >>> 56).toNat % 16
  ((ranges, if nudge = 14 then last + 1 else if nudge = 15 then last - 1 else last), drawn.getLastD head)

/-- The inputs of `check_coverage`'s vectors: the small domain, the edges, then 128 the generator draws one after another. -/
def coverageInputs : List (List (Nat × Nat) × Nat) :=
  smallCoverage ++ edgeCoverage ++ drawAll drawnCoverage seed 128

/-- The vectors of `check_coverage`: each list of line ranges and the length of the source, and whether the model's `tiles` holds of them from `0`. -/
def checkCoverageVectors : List String :=
  "lines\tsource\ttiles" :: coverageInputs.map fun (ranges, source) =>
    let tiled := tiles 0 ranges source
    s!"{rangesField ranges}\t{source}\t{tiled}"

/-- The largest `i64`, the widest total the Rust search can be given. -/
def i64Max : Int := 9223372036854775807

/-- Whether `total` lies in one of `spans`, each a closed interval from its first point to its last: the predicate a row of `search_phonetic_expansion`'s vectors hands the search. -/
def spansHold (spans : List (Int × Int)) (total : Int) : Bool :=
  spans.any fun (first, last) => decide (first ≤ total ∧ total ≤ last)

/-- The closed intervals `points` make, each a maximal run of consecutive points, in order, where `points` increase. -/
def runsOf (points : List Int) : List (Int × Int) :=
  points.foldr (fun point spans =>
    match spans with
    | (first, last) :: rest => if point + 1 = first then (point, last) :: rest else (point, point) :: spans
    | [] => [(point, point)]) []

/-- Every predicate over `[0, hi]` for each `hi` from `0` to `7`, as the closed intervals it holds on: for each `hi`, the set of points it holds at runs through every subset, in the order of the number whose bit `k` says whether it holds at `k`. -/
def smallSearches : List (Int × List (Int × Int)) :=
  (List.range 8).flatMap fun hi =>
    (List.range (2 ^ (hi + 1))).map fun mask =>
      (Int.ofNat hi, runsOf (((List.range (hi + 1)).filter fun point => mask.testBit point).map Int.ofNat))

/-- Every predicate that rises over `[0, hi]` for each `hi` from `8` to `32`: one holding from each threshold from `0` to `hi + 1` on, the last of which holds past the interval alone. -/
def risingSearches : List (Int × List (Int × Int)) :=
  (List.range' 8 25).flatMap fun hi =>
    (List.range (hi + 2)).map fun threshold => (Int.ofNat hi, [(Int.ofNat threshold, i64Max)])

/-- The widest totals at the edges: each side of the powers of two `16` and `256`, around which the search asks one question more, the bounds of `i32` and `u32`, `2 ^ 62`, and the largest `i64` and the one below it. -/
def edgeMaxima : List Int :=
  [15, 16, 17, 255, 256, 257, 2147483647, 2147483648, 4294967295, 4294967296, 4611686018427387904,
    i64Max - 1, i64Max]

/-- The predicates the search is asked about over `[0, hi]` for an `hi` at the edges: nowhere, before the interval alone, from `0` on, from each of six thresholds inside it on, past it alone, at `0`, `1`, the middle or `hi` alone, and at `1` and `hi` alone, which does not rise. -/
def edgeSpans (hi : Int) : List (List (Int × Int)) :=
  let middle := hi / 2
  let thresholds := [1, 2, middle, middle + 1, hi - 1, hi].filter fun threshold => decide (0 < threshold ∧ threshold ≤ hi)
  let past := if hi < i64Max then [[(hi + 1, i64Max)]] else []
  ([[], [(-8, -1)], [(0, i64Max)]] ++ thresholds.map (fun threshold => [(threshold, i64Max)]) ++ past ++
    [[(0, 0)], [(1, 1)], [(middle, middle)], [(hi, hi)], [(1, 1), (hi, hi)]]).eraseDups

/-- The searches at the edges: each widest total of `edgeMaxima` with each of its `edgeSpans`. -/
def edgeSearches : List (Int × List (Int × Int)) :=
  edgeMaxima.flatMap fun hi => (edgeSpans hi).map fun spans => (hi, spans)

/-- A list of states four at a time, in order, leaving out a last group of fewer than four. -/
def quadruples : List UInt64 → List (UInt64 × UInt64 × UInt64 × UInt64)
  | first :: second :: third :: fourth :: rest => (first, second, third, fourth) :: quadruples rest
  | _ => []

/-- A search the generator draws from four states.

The widest total `hi` is the first state shifted right by one place, and by as many places again as the second's top six bits count or by none when they count 63, so it is anything from `0` to the largest `i64`, and its bit lengths are spread evenly.
The third's top bit says whether the predicate rises.
When it is set, the predicate holds from a threshold on that the fourth state gives within `[0, hi]`.
Otherwise it holds between two points of `[0, hi]` that the third and the fourth give, and at `hi`, so the search always answers, and the predicate does not rise unless those two points reach `hi - 1`. -/
def drawnSearch (drawn : UInt64 × UInt64 × UInt64 × UInt64) : Int × List (Int × Int) :=
  let (first, second, third, fourth) := drawn
  let hi := (first >>> (1 + (second >>> 58).toNat % 63).toUInt64).toNat
  let one := (third >>> 1).toNat % (hi + 1)
  let other := fourth.toNat % (hi + 1)
  let spans := if third >>> 63 = 1 then [(Int.ofNat other, i64Max)]
    else [(Int.ofNat (min one other), Int.ofNat (max one other)), (Int.ofNat hi, Int.ofNat hi)]
  (Int.ofNat hi, spans)

/-- The searches of `search_phonetic_expansion`'s vectors, each as the widest total and the closed intervals the predicate holds on: the small domain, the rising predicates over wider intervals, the edges, then 128 searches the generator draws, each once and in that order. -/
def searches : List (Int × List (Int × Int)) :=
  (smallSearches ++ risingSearches ++ edgeSearches ++ (quadruples (states 512)).map drawnSearch).eraseDups

/-- Closed intervals as one field of a vector file, each as Rust writes an inclusive range, `first..=last`, separated by commas, or `none` when there is none. -/
def spansField (spans : List (Int × Int)) : String :=
  if spans.isEmpty then "none" else ",".intercalate (spans.map fun (first, last) => s!"{first}..={last}")

/-- Totals as one field of a vector file, separated by commas, or `none` when there is none. -/
def totalsField (totals : List Int) : String :=
  if totals.isEmpty then "none" else ",".intercalate (totals.map toString)

/-- The search's answer as one field of a vector file: the total it answers, or `none`. -/
def answerField : Option Int → String
  | some total => toString total
  | none => "none"

/-- The vectors of `search_phonetic_expansion`: each widest total `hi` and the closed intervals the predicate holds on, then the model's answer over `[0, hi]` and every total it asks the predicate about, in the order it asks. -/
def searchPhoneticExpansionVectors : List String :=
  "maximum_expansion\tfits\ttotal\tprobes" :: searches.map fun (hi, spans) =>
    let fits := spansHold spans
    s!"{hi}\t{spansField spans}\t{answerField (Jlreq.Bisect.bisect fits 0 hi)}\t{totalsField (Jlreq.Bisect.probes fits 0 hi)}"

/-- The smallest `i64`. -/
def i64Min : Int := -9223372036854775808

/-- An `i64` the generator draws from the two states after `start`, with the last state it used.

Its magnitude is the first state shifted right by one place, and by as many places again as the second's top six bits count or by none when they count 63, so it is anything below `2^63`, and its bit lengths are spread evenly.
When the second's next bit is set the value is that magnitude negated and less one, so about half the values drawn are below zero, and the least `i64` can be drawn. -/
def drawnI64 (start : UInt64) : Int × UInt64 :=
  let first := step start
  let second := step first
  let magnitude := Int.ofNat (first >>> (1 + (second >>> 58).toNat % 63).toUInt64).toNat
  (if (second >>> 57) % 2 = 1 then -magnitude - 1 else magnitude, second)

/-- The inputs of a function over `i64`: every value within 64 of zero, the values at and next to each bound of `i32` and of `i64`, and to `2^32` and `2^62` on either side of zero, then 256 values the generator draws one after another, each once and in that order. -/
def i64Inputs : List Int :=
  let around := (List.range 129).map fun (offset : Nat) => Int.ofNat offset - 64
  let edges := [i64Min, i64Min + 1, i64Min + 2, -4611686018427387905, -4611686018427387904, -4611686018427387903,
    -4294967297, -4294967296, -4294967295, i32Min - 2, i32Min - 1, i32Min, i32Min + 1, i32Min + 2,
    i32Max - 2, i32Max - 1, i32Max, i32Max + 1, i32Max + 2, 4294967295, 4294967296, 4294967297,
    4611686018427387903, 4611686018427387904, 4611686018427387905, i64Max - 2, i64Max - 1, i64Max]
  (around ++ edges ++ drawAll drawnI64 seed 256).eraseDups

/-- The vectors of a narrowing of an `i64` to an `i32`: each input, and the model's clamp of it into 32 bits. -/
def narrowingVectors : List String :=
  "value\tclamped" :: i64Inputs.map fun value => s!"{value}\t{clampSigned 32 value}"

/-- Every line of at most `longest` cells, each cell one of `choices`, the shorter lines first.
A cell is written as the construct it carries, `none` for a cell of plain text, and its level. -/
def everyLine (choices : List (Option Nat × Nat)) (longest : Nat) : List (List (Option Nat × Nat)) :=
  (List.range (longest + 1)).flatMap (tuples choices)

/-- Every cell that carries one of `constructs` at one of `levels`, the construct first. -/
def cellChoices (constructs : List (Option Nat)) (levels : List Nat) : List (Option Nat × Nat) :=
  constructs.flatMap fun construct => levels.map fun level => (construct, level)

/-- The lines of the small domain of `visual_order`.

Every line of at most five cells of plain text, each at a level from 0 to 3, which rule L2 reverses at every level between the highest and the lowest odd one, present or not.
Every line of at most three cells, each carrying no construct, construct 0 or construct 1, at level 0, 1 or 2, which holds a construct split by another nested in it and a unit whose cells have different levels.
Every line of four cells, each carrying no construct, construct 0 or construct 1, at level 0 or 1. -/
def smallBidiLines : List (List (Option Nat × Nat)) :=
  everyLine (cellChoices [none] [0, 1, 2, 3]) 5 ++
    everyLine (cellChoices [none, some 0, some 1] [0, 1, 2]) 3 ++
    tuples (cellChoices [none, some 0, some 1] [0, 1]) 4

/-- The lines at the edges of `visual_order`'s domain.

Every line of at most three cells of plain text, and every line of at most two cells that carry no construct or construct 0, each at a level of 0, 1, 125, 126, 127 or 255: 126 is the highest level UAX #9 resolves and `unicode-bidi` takes, a unit whose first cell is above it takes level 0, and 255 is the highest a cell's `u8` holds.
Then long lines: 127 cells of plain text at every level from 0 to 126, rising and falling, which rule L2 reverses at every level from 126 down to 1; 256 at every level a `u8` holds, in order; 64 cells of one construct; 64 each of a construct of its own; 64 of two constructs by turns; 64 of plain text at levels 0 and 1 by turns; 64 in runs of four of one construct, at levels 0, 1 and 2 by turns, so the cells of a unit differ in level; and cells of the two largest construct ordinals a 64-bit `usize` holds, which are different constructs. -/
def edgeBidiLines : List (List (Option Nat × Nat)) :=
  let levels := [0, 1, 125, 126, 127, 255]
  let wide := List.range 64
  everyLine (cellChoices [none] levels) 3 ++ everyLine (cellChoices [none, some 0] levels) 2 ++
    [(List.range 127).map (none, ·), (List.range 127).reverse.map (none, ·), (List.range 256).map (none, ·),
      wide.map fun _ => (some 0, 1),
      wide.map fun ordinal => (some ordinal, 1),
      wide.map fun ordinal => (some (ordinal % 2), 1),
      wide.map fun ordinal => (none, ordinal % 2),
      wide.map fun ordinal => (some (ordinal / 4), ordinal % 3),
      [(some usizeMax, 1), (some usizeMax, 2), (some (usizeMax - 1), 1), (some (usizeMax - 1), 0), (none, 1)]]

/-- A line the generator draws from the states after `start`, with the last state it used.

The first state says how many cells there are, one to thirty-two, by its top five bits.
Each cell then takes the next state: its top bit says whether the cell carries a construct, the next bit which of constructs 0 and 1 it carries, and the three bits after those its level, from 0 to 7. -/
def drawnBidiLine (start : UInt64) : List (Option Nat × Nat) × UInt64 :=
  let head := step start
  let drawn := statesAfter head ((head >>> 59).toNat + 1)
  let line := drawn.map fun (state : UInt64) =>
    (if state >>> 63 = 1 then some ((state >>> 62).toNat % 2) else none, (state >>> 59).toNat % 8)
  (line, drawn.getLastD head)

/-- The lines of `visual_order`'s vectors: the small domain, the edges, then 128 lines the generator draws one after another, each once and in that order. -/
def bidiLines : List (List (Option Nat × Nat)) :=
  (smallBidiLines ++ edgeBidiLines ++ drawAll drawnBidiLine seed 128).eraseDups

/-- A line's cells as one field of a vector file: each cell's level, followed by `@` and the ordinal of the construct it carries where it carries one. -/
def cellsField (line : List (Option Nat × Nat)) : String :=
  field (line.map fun (construct, level) =>
    match construct with
    | some ordinal => s!"{level}@{ordinal}"
    | none => toString level)

/-- The vectors of `visual_order`: each line's cells, then the level the model gives each of its units, the order rule L2 puts the units in at those levels, the order the model draws the cells in, and the order the units lay the cells out in when they come in the reverse of their logical order, which is the order `visualOrder` draws the same cells in when every one is at level 1. -/
def visualOrderVectors : List String :=
  "cells\tunit_levels\tunit_order\torder\treversed" :: bidiLines.map fun line =>
    let cells := line.map fun (construct, level) => Cell.mk construct level
    let constructs := cells.map Cell.construct
    let levelsOfUnits := unitLevels cells
    let backwards := (List.range (units constructs).length).reverse
    s!"{cellsField line}\t{numbersField levelsOfUnits}\t{numbersField (reorder levelsOfUnits)}\t{numbersField (visualOrder cells)}\t{numbersField (visualCells constructs backwards)}"

/-- Every list of at most `longest` items, each one of `choices`, the shorter lists first. -/
def listsUpTo {α : Type} (choices : List α) (longest : Nat) : List (List α) :=
  (List.range (longest + 1)).flatMap (tuples choices)

/-- `count` draws one after another from the states after `start`, with the last state the last draw used, or `start` when there is none: `draw` takes the state before the first one it uses, and returns what it drew with the last state it used, after which the next draw begins. -/
def drawEach {α : Type} (draw : UInt64 → α × UInt64) (start : UInt64) (count : Nat) : List α × UInt64 :=
  let (last, found) := (List.range count).foldl (fun ((state, found) : UInt64 × List α) _ =>
      let (item, next) := draw state
      (next, found ++ [item])) (start, [])
  (found, last)

/-- `2^62`, half of what an `i64` counts above zero. -/
def twoTo62 : Int := 4611686018427387904

/-- Each answer of `adjustment.remainder`, with the word a vector file writes it as, the name of its variant in Rust in lower case. -/
def remainders : List (Jlreq.Remainder × String) :=
  [(.leading, "leading"), (.trailing, "trailing")]

/-- The sum of the values of `values` that are above zero: what ceilings hold between them, where one that is not positive holds nothing. -/
def positiveSum (values : List Int) : Int :=
  (values.map fun value => max value 0).sum

/-- Every amount from `-1` to one past `top`. -/
def amountsPast (top : Int) : List Int :=
  (List.range (top.toNat + 3)).map fun (offset : Nat) => Int.ofNat offset - 1

/-- The amounts at the edges of a distribution over sites that hold `top` between them: the bounds of `i64` and the values next to them, `-1` to `2`, and half of `top`, `top` and the values next to it, each once and where it is an `i64`. -/
def edgeAmounts (top : Int) : List Int :=
  ([i64Min, i64Min + 1, -1, 0, 1, 2, top / 2, top - 1, top, top + 1, i64Max - 1, i64Max].filter
    fun amount => decide (i64Min ≤ amount ∧ amount ≤ i64Max)).eraseDups

/-- The distributions of the small domain over sites of one size, each an amount and the sites' ceilings: every list of at most three ceilings, each from `-1` to `3`, and every list of four, each from `0` to `2`, with every amount from `-1` to one past what the ceilings hold. -/
def smallRoundRobins : List (Int × List Int) :=
  (listsUpTo [-1, 0, 1, 2, 3] 3 ++ tuples [0, 1, 2] 4).flatMap fun ceilings =>
    (amountsPast (positiveSum ceilings)).map fun amount => (amount, ceilings)

/-- The ceilings at the edges of `capped_round_robin_into`'s domain.

No site; the largest and the smallest `i64` alone and together; ceilings above zero that hold the largest `i64` between them exactly, in two parts either way round, in three and in four; the largest `i32` three times; and sixty-four sites of ceiling `1`, of the ceilings `0` to `63` rising, and of `64` to `1` falling.
The positive ceilings of none of them hold more than the largest `i64`, past which the Rust function's sums saturate and it departs from the model, as the model's documentation says. -/
def edgeCeilings : List (List Int) :=
  let wide := List.range 64
  [[], [i64Max], [i64Min], [i64Min, i64Max], [0, i64Max, -1], [i64Max - 1, 1], [1, i64Max - 1],
    [twoTo62, twoTo62 - 1], [twoTo62 - 1, twoTo62], [twoTo62 - 1, 1, twoTo62 - 1],
    [twoTo62 / 2, twoTo62 / 2, twoTo62 / 2, twoTo62 / 2 - 1], [i32Max, i32Max, i32Max],
    wide.map fun _ => 1, wide.map Int.ofNat, wide.map fun ordinal => Int.ofNat (64 - ordinal)]

/-- The distributions at the edges over sites of one size: each list of `edgeCeilings` with each of its `edgeAmounts`. -/
def edgeRoundRobins : List (Int × List Int) :=
  edgeCeilings.flatMap fun ceilings => (edgeAmounts (positiveSum ceilings)).map fun amount => (amount, ceilings)

/-- A ceiling the generator draws from the two states after `start`, with the last state it used.

Its magnitude is the first state shifted right by five places, and by as many places again as the second's top six bits count modulo 59, so it is below `2^59`, its bit lengths are spread evenly, and sixteen of them hold less than the largest `i64` between them.
When the second's next three bits are all clear, which they are one time in eight, the ceiling is that magnitude negated and less one, which holds nothing. -/
def drawnCeiling (start : UInt64) : Int × UInt64 :=
  let first := step start
  let second := step first
  let magnitude := Int.ofNat (first >>> (5 + (second >>> 58).toNat % 59).toUInt64).toNat
  (if (second >>> 55) % 8 = 0 then -magnitude - 1 else magnitude, second)

/-- A distribution over sites of one size the generator draws from the states after `start`, with the last state it used.

The first state says how many sites there are, one to sixteen, by its top four bits, and each site then takes its ceiling from `drawnCeiling`.
The state after those gives the amount: when its top two bits are clear, any amount below `2^63`, and otherwise one from `0` to one past what the ceilings hold. -/
def drawnRoundRobin (start : UInt64) : (Int × List Int) × UInt64 :=
  let head := step start
  let (ceilings, last) := drawEach drawnCeiling head ((head >>> 60).toNat + 1)
  let pick := step last
  let spread := (pick >>> 1).toNat
  let amount := if pick >>> 62 = 0 then Int.ofNat spread
    else Int.ofNat (spread % ((positiveSum ceilings).toNat + 2))
  ((amount, ceilings), pick)

/-- The distributions of `capped_round_robin_into`'s vectors, each an amount and the sites' ceilings: the small domain, the edges, then 128 the generator draws one after another, each once and in that order. -/
def roundRobins : List (Int × List Int) :=
  (smallRoundRobins ++ edgeRoundRobins ++ (drawEach drawnRoundRobin seed 128).1).eraseDups

/-- The vectors of `capped_round_robin_into`: each distribution under each answer of the remainder, as the answer, the amount and the ceilings, then the model's shares. -/
def cappedRoundRobinVectors : List String :=
  "remainder\tamount\tceilings\tshares" :: roundRobins.flatMap fun (amount, ceilings) =>
    remainders.map fun (remainder, word) =>
      s!"{word}\t{amount}\t{integersField ceilings}\t{integersField (cappedRoundRobin remainder amount ceilings)}"

/-- The sites whose weight is one of `weights` and whose ceiling is one of `ceilings`, each as its weight and its ceiling, the weight first. -/
def siteChoices (weights ceilings : List Int) : List (Int × Int) :=
  weights.flatMap fun weight => ceilings.map fun ceiling => (weight, ceiling)

/-- The weighted distributions of the small domain, each an amount and sites, each site a weight and a ceiling.

Every list of at most two sites, each of weight `0` to `3` and ceiling `0`, `1` or `3`, with every amount from `-1` to one past what the ceilings hold: every site reaches its ceiling at some amount, and a weight of `0` counts as one.
Every list of three sites, each of weight `1`, `2` or `3` and a ceiling of `9`, or each of weight `1` or `2` and a ceiling of `1` or `9`, with every amount from `0` to `9`: the shares round, and a site at its ceiling leaves what it cannot take to sites of other weights. -/
def smallWeighted : List (Int × List (Int × Int)) :=
  let few := (listsUpTo (siteChoices [0, 1, 2, 3] [0, 1, 3]) 2).flatMap fun sites =>
    (amountsPast (positiveSum (sites.map (·.2)))).map fun amount => (amount, sites)
  let three := (tuples (siteChoices [1, 2, 3] [9]) 3 ++ tuples (siteChoices [1, 2] [1, 9]) 3).eraseDups
  few ++ three.flatMap fun sites => (List.range 10).map fun amount => (Int.ofNat amount, sites)

/-- `i64Max / i32Max`, the largest amount whose product with the largest `i32` weight is an `i64`. -/
def widestAmount : Int := 4294967298

/-- The weighted distributions at the edges of `distribute_reduction_with_scratch`'s domain, each an amount and sites, each site a weight and a ceiling.

No site, at the bounds of `i64`, `-1`, `0` and `1`.
Sites of weight at most one, at every amount of `edgeAmounts`, the bounds of `i64` among them: the weights `1`, `0`, `-5` and the smallest `i32`, each of which counts as one, and ceilings of `0`, `5` and the largest `i32`.
A site of the largest `i32` weight beside one of weight one, at amounts up to `widestAmount`, both unlimited and with the heavy site at a ceiling of five, and one of the smallest `i32` weight beside one of the largest.
The four rows of the table in `docs/decisions/proportional-distribution-remainder.md`, with the largest `i32` as a ceiling no share reaches.
Sixty-four sites of the weights `1` to `64` and the ceilings `64` to `1`, sixty-four of weight and ceiling one, and sixty-four of the weights `1` and `3` by turns with no ceiling a share reaches.
Every amount times every weight fits an `i64`, and every ceiling is an `i32` that is not negative, which is the domain the model's documentation gives the Rust function on. -/
def edgeWeighted : List (Int × List (Int × Int)) :=
  let unlimited := i32Max
  let light : List (Int × Int) := [(1, i32Max), (0, 0), (-5, 5), (i32Min, i32Max)]
  let heavy : List (Int × Int) := [(i32Max, unlimited), (1, unlimited)]
  let capped : List (Int × Int) := [(i32Max, 5), (1, unlimited), (2, unlimited)]
  let wide := List.range 64
  let rising := wide.map fun ordinal => (Int.ofNat ordinal + 1, 64 - Int.ofNat ordinal)
  let ones := wide.map fun _ => ((1 : Int), (1 : Int))
  let turns := wide.map fun ordinal => (if ordinal % 2 = 0 then (1 : Int) else 3, unlimited)
  let given := fun (amounts : List Int) (sites : List (Int × Int)) => amounts.map fun amount => (amount, sites)
  given [i64Min, -1, 0, 1, i64Max] [] ++
    given (edgeAmounts (positiveSum (light.map (·.2)))) light ++
    given [-1, 0, 1, 2, i32Max, 4294967293, 4294967294, 4294967295, widestAmount] heavy ++
    given [0, 1, 3, 6, 7, 1000, i32Max, widestAmount] capped ++
    given [0, 1, 2, 3, 4, 5, 6, 7] [(i32Min, 3), (i32Max, 3)] ++
    given [5] [(1, unlimited), (3, unlimited)] ++
    given [6] [(2, unlimited), (1, unlimited), (1, unlimited)] ++
    given [40, 41] [(1, 1), (1, unlimited), (2, unlimited)] ++
    given [0, 1, 63, 64, 1000, 2079, 2080, 2081] rising ++
    given [0, 1, 63, 64, 65] ones ++
    given [1, 127, 128, 129, i32Max] turns

/-- A weight the generator draws from the state after `start`, with that state.

When the state's top three bits are all set, which they are one time in eight, the weight is any `i32`, from the thirty-two bits below them; otherwise it is the next three bits, from `0` to `7`. -/
def drawnWeight (start : UInt64) : Int × UInt64 :=
  let state := step start
  (if state >>> 61 = 7 then toI32 (state <<< 3) else Int.ofNat ((state >>> 58).toNat % 8), state)

/-- A site the generator draws from the states after `start`, as a weight and a ceiling, with the last state it used.

Its weight is `drawnWeight`'s.
Its ceiling takes the next state: when that state's top three bits are all set, it is any `i32` that is not negative, from the thirty-one bits below them, and otherwise it is the next four bits, from `0` to `15`. -/
def drawnSite (start : UInt64) : (Int × Int) × UInt64 :=
  let (weight, first) := drawnWeight start
  let second := step first
  let ceiling := if second >>> 61 = 7 then Int.ofNat ((second <<< 3) >>> 33).toNat
    else Int.ofNat ((second >>> 57).toNat % 16)
  ((weight, ceiling), second)

/-- A weighted distribution the generator draws from the states after `start`, with the last state it used.

The first state says how many sites there are, one to sixteen, by its top four bits, and each site then takes its weight and ceiling from `drawnSite`.
The state after those gives the amount: when its top two bits are clear, any amount below `2^32`, and otherwise one from `0` to one past what the ceilings hold, or below `2^32` where that is less, so that the amount's product with any `i32` weight is an `i64`. -/
def drawnWeighted (start : UInt64) : (Int × List (Int × Int)) × UInt64 :=
  let head := step start
  let (sites, last) := drawEach drawnSite head ((head >>> 60).toNat + 1)
  let pick := step last
  let amount := if pick >>> 62 = 0 then Int.ofNat (pick >>> 32).toNat
    else Int.ofNat ((pick >>> 1).toNat % min ((positiveSum (sites.map (·.2))).toNat + 2) 4294967296)
  ((amount, sites), pick)

/-- The distributions of `distribute_reduction_with_scratch`'s vectors, each an amount and sites: the small domain, the edges, then 128 the generator draws one after another, each once and in that order. -/
def weightedDistributions : List (Int × List (Int × Int)) :=
  (smallWeighted ++ edgeWeighted ++ (drawEach drawnWeighted seed 128).1).eraseDups

/-- Reduction and expansion use the same distributions under both remainder policies.
The file preserves the supplied ceilings while the model caps them at the request.
`Jlreq.Expansion.cap_invariant` proves that both representations have the same shares. -/
def distributeWeightedVectors : List String :=
  "remainder\tamount\tweights\tceilings\tshares" :: weightedDistributions.flatMap fun (amount, sites) =>
    remainders.map fun (remainder, word) =>
      let rooms := sites.map fun (weight, ceiling) => Jlreq.Expansion.limit amount ⟨weight, ceiling⟩
      let shares := distributeWeighted remainder amount rooms
      s!"{word}\t{amount}\t{integersField (sites.map (·.1))}\t{integersField (sites.map (·.2))}\t{integersField shares}"

/-- The ruby distributions of the small domain, each a total and weights: every list of at most three weights, each from `-1` to `3`, with every total from `0` to `6`. -/
def smallProportional : List (Int × List Int) :=
  (listsUpTo [-1, 0, 1, 2, 3] 3).flatMap fun weights =>
    (List.range 7).map fun total => (Int.ofNat total, weights)

/-- The weights `1 : 2 : … : 2 : 1` over `count` sites, which §3.3.6 spreads a group ruby's surplus in when `count` is at least two. -/
def rubyWeights (count : Nat) : List Int :=
  (List.range count).map fun ordinal => if ordinal = 0 ∨ ordinal + 1 = count then 1 else 2

/-- The ruby distributions over the weights the Rust function's callers pass, each a total and weights: `1 : 2 : … : 2 : 1` over two to sixteen sites and `1 : … : 1` over one to sixteen, each with every total from `0` to two past the weights' sum. -/
def callerProportional : List (Int × List Int) :=
  let ruby := (List.range' 2 15).map rubyWeights
  let flush := (List.range' 1 16).map fun count => (List.range count).map fun _ => (1 : Int)
  (ruby ++ flush).flatMap fun weights =>
    (List.range ((positiveSum weights).toNat + 3)).map fun total => (Int.ofNat total, weights)

/-- The ruby distributions at the edges of `proportional_shares`'s domain, each a total and weights.

Totals at the smallest `i64`, `-1` and `0`, over no weight, over `1 : 1` and over `2 : 1`.
A total of one over `0 : 1 : 1`, over `0 : 0`, and over the smallest `i32` beside `1`, each of which weighs nothing where it is not positive.
The largest `i32` as a total over weights of one, two and three sites and over the bounds of `i32` as weights.
Totals of two and three times the largest `i32` over two and three equal weights, each share of which is the largest `i32`.
Sixty-four weights from `1` to `64`, and `1 : 2 : … : 2 : 1` over sixty-four sites, at totals around their sums and at the largest `i32`.
No share is past the largest `i32`, at which the Rust function clamps a share and departs from the model, as the model's documentation says. -/
def edgeProportional : List (Int × List Int) :=
  let given := fun (totals : List Int) (weights : List Int) => totals.map fun total => (total, weights)
  let rising := (List.range 64).map fun ordinal => Int.ofNat ordinal + 1
  given [i64Min, i64Min + 1, -1, 0] [] ++ given [i64Min, -1, 0] [1, 1] ++ given [i64Min, -1, 0] [2, 1] ++
    given [1] [0, 1, 1] ++ given [1, 2] [0, 0] ++ given [1, 2] [i32Min, 1] ++
    [[1], [1, 1], [1, 2, 1], [i32Max], [i32Max, i32Max], [i32Max, 1], [1, i32Max], [i32Min, 1], [3, 0, 3],
      [i32Max, i32Max - 1, 1]].map (fun weights => (i32Max, weights)) ++
    given [2 * i32Max - 1, 2 * i32Max] [1, 1] ++ given [2 * i32Max] [i32Max, i32Max] ++ given [3 * i32Max] [1, 1, 1] ++
    given [0, 1, 2079, 2080, 2081, i32Max] rising ++ given [125, 126, 127, i32Max] (rubyWeights 64)

/-- A ruby distribution the generator draws from the states after `start`, with the last state it used.

The first state says how many weights there are, one to sixteen, by its top four bits, and each then takes the next state from `drawnWeight`.
The state after those gives the total: when its top two bits are clear, any total up to the largest `i32`, and otherwise one from `0` to one past twice the weights' sum, or to the largest `i32` where that is less, so that no share is past the largest `i32`. -/
def drawnProportional (start : UInt64) : (Int × List Int) × UInt64 :=
  let head := step start
  let (weights, last) := drawEach drawnWeight head ((head >>> 60).toNat + 1)
  let pick := step last
  let total := if pick >>> 62 = 0 then Int.ofNat (pick >>> 33).toNat
    else Int.ofNat ((pick >>> 1).toNat % min (2 * (positiveSum weights).toNat + 2) 2147483648)
  ((total, weights), pick)

/-- The ruby distributions of `proportional_shares`'s vectors, each a total and weights: the small domain, the weights callers pass, the edges, then 128 the generator draws one after another, each once and in that order. -/
def proportionalInputs : List (Int × List Int) :=
  (smallProportional ++ callerProportional ++ edgeProportional ++ (drawEach drawnProportional seed 128).1).eraseDups

/-- The vectors of `proportional_shares`: each distribution under each answer of the remainder, as the answer, the total and the weights, then the model's shares. -/
def proportionalSharesVectors : List String :=
  "remainder\ttotal\tweights\tshares" :: proportionalInputs.flatMap fun (total, weights) =>
    remainders.map fun (remainder, word) =>
      s!"{word}\t{total}\t{integersField weights}\t{integersField (proportionalShares remainder total weights)}"

/-- `adjustment.remainder` as one field of a vector file: `leading` or `trailing`. -/
def remainderField : Jlreq.Remainder → String
  | .leading => "leading"
  | .trailing => "trailing"

/-- Both values of `adjustment.remainder` as the ruby models take it, `leading` first. -/
def rubyRemainders : List Jlreq.Remainder :=
  [.leading, .trailing]

/-- A group run's distribution as one field of a vector file: `jis` or `flush`. -/
def distributionField : Distribution → String
  | .jis => "jis"
  | .flush => "flush"

/-- Both group distributions, `jis` first. -/
def distributions : List Distribution :=
  [.jis, .flush]

/-- A number below `2 ^ bits`, for `bits` from `1` to `64`, from two states: the top `bits` bits of `first`, shifted right by as many places as the top six bits of `second` count modulo `bits + 1`, so that every bit length up to `bits` is about as likely as any other. -/
def spread (bits : Nat) (first second : UInt64) : Nat :=
  (first.toNat >>> (64 - bits)) >>> ((second >>> 58).toNat % (bits + 1))

/-- A list of states two at a time, in order, leaving out a last state without a partner. -/
def pairs : List UInt64 → List (UInt64 × UInt64)
  | first :: second :: rest => (first, second) :: pairs rest
  | _ => []

/-- The advances of characters that together are `total` wide, each as wide as an `i32` allows but the last, which is what is left: one character `0` wide where `total` is `0`. -/
def chunks (total : Nat) : List Nat :=
  let widest := i32Max.toNat
  if total = 0 then [0] else
    List.replicate (total / widest) widest ++ (if total % widest = 0 then [] else [total % widest])

/-- The advance the ruby fixtures give a character they do not draw: an em of `1000` units. -/
def em : Nat := 1000

/-- The base characters the small domains of §F.3 draw on, each as the number of its ruby characters and their width set solid: one with two ruby characters, which takes no share, and ones with three or four, whose ruby is from `0` to `3` units wide, `0` being the width `Run.weight` raises to one unit. -/
def smallRuns : List Run :=
  [⟨2, 1⟩, ⟨3, 0⟩, ⟨3, 1⟩, ⟨3, 2⟩, ⟨4, 3⟩]

/-- A compound's base characters as two fields of a vector file: the count of each one's ruby characters, then the width of each one's ruby set solid. -/
def compoundFields (runs : List Run) : String :=
  s!"{numbersField (runs.map (·.count))}\t{numbersField (runs.map (·.width))}"

/-- A compound, a total and a remainder the generator draws from the states after `start`, with the last state it used.

The first state says how many base characters there are, one to eight, by its top three bits, and by its next bit whether the units left over go from the end.
Each base character then takes the next two states: its width set solid is below `2 ^ 27`, drawn from both by `spread`, and its count of ruby characters, zero to seven, is bits 55 to 57 of the second.
The total takes the two states after those, below `2 ^ 31` by `spread`.
So no total times a weight, and no sum of the weights, comes near the largest `i64`, and no gap two steps open comes near the largest `i32`. -/
def drawnCompound (start : UInt64) : (Jlreq.Remainder × Nat × List Run) × UInt64 :=
  let head := step start
  let count := (head >>> 61).toNat + 1
  let rem := if (head >>> 60) % 2 = 1 then Jlreq.Remainder.trailing else Jlreq.Remainder.leading
  let drawn := statesAfter head (2 * count + 2)
  let runs := (pairs (drawn.take (2 * count))).map fun (first, second) =>
    ({ count := ((second >>> 55) % 8).toNat, width := spread 27 first second } : Run)
  let total := match drawn.drop (2 * count) with
    | first :: second :: _ => spread 31 first second
    | _ => 0
  ((rem, total, runs), drawn.getLastD head)

/-- The totals and compounds of `apportion_phonetic_expansion`'s vectors at the edges, where the function computes exactly because every total times a weight, and the sum of the weights, is within the largest `i64`, the bound its saturating arithmetic keeps.

They are the largest total over one, two and three weights of one unit, and over one beside a base character that takes no share however wide its ruby; the widest ruby over the totals one and zero, alone and beside ruby one unit wide; the largest total and width whose product an `i64` holds, twice; three weights of the largest `i32` over that total; and a count of ruby characters as large as a `usize` holds. -/
def apportionEdges : List (Nat × List Run) :=
  let top := i64Max.toNat
  let wide := i32Max.toNat
  [(top, [⟨3, 1⟩]), (top, [⟨3, 1⟩, ⟨3, 0⟩]), (top, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 1⟩]), (top - 1, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 1⟩]),
    (top, [⟨3, 1⟩, ⟨2, top⟩]), (1, [⟨3, top⟩]), (0, [⟨3, top⟩]), (1, [⟨3, top - 1⟩, ⟨3, 1⟩]),
    (3037000499, [⟨3, 3037000499⟩, ⟨3, 3037000499⟩]), (wide, [⟨3, wide⟩, ⟨4, wide⟩, ⟨5, wide⟩]),
    (7, [⟨usizeMax, 2⟩, ⟨2, 5⟩, ⟨3, 3⟩])]

/-- The inputs of `apportion_phonetic_expansion`'s vectors, each a remainder, a total and a compound: every list of at most three of `smallRuns` at each total from `0` to `7`, the edges, each under both remainders, then 128 inputs the generator draws one after another, each once and in that order. -/
def apportionInputs : List (Jlreq.Remainder × Nat × List Run) :=
  let small := ((List.range 4).flatMap fun count => tuples smallRuns count).flatMap fun runs =>
    (List.range 8).flatMap fun total => rubyRemainders.map fun rem => (rem, total, runs)
  let edges := apportionEdges.flatMap fun (total, runs) => rubyRemainders.map fun rem => (rem, total, runs)
  (small ++ edges ++ drawAll drawnCompound seed 128).eraseDups

/-- The vectors of `apportion_phonetic_expansion`: each remainder, total and compound, and what §F.3's first step assigns each base character. -/
def apportionPhoneticExpansionVectors : List String :=
  "remainder\ttotal\tcounts\twidths\tassigned" :: apportionInputs.map fun (rem, total, runs) =>
    s!"{remainderField rem}\t{total}\t{compoundFields runs}\t{numbersField (assign total runs rem)}"

/-- Where a compound may stand on its line, as whether it is at the line head and whether it is at the line end: away from both, at the head, at the end, and filling the line. -/
def placings : List (Bool × Bool) :=
  [(false, false), (true, false), (false, true), (true, true)]

/-- The totals and compounds of `build_phonetic_jukugo_plan`'s vectors at the edges: the largest `i32` and the one below it as the total, the most a gap can hold and not be clamped, over base characters with ruby one unit wide and with ruby as wide as an `i32` allows, and over one that takes no share; the total one over three; and the compound of four base characters `twoStep_ne_direct_at_edge` names, at its total of 8.
The widths of a compound's ruby add up to at most the largest `i32`, so the test beside the function can give it room to set every reading. -/
def planEdges : List (Nat × List Run) :=
  let wide := i32Max.toNat
  [(wide, [⟨3, 1⟩]), (wide, [⟨3, 1⟩, ⟨3, 1⟩]), (wide - 1, [⟨3, 1⟩, ⟨3, 1⟩]), (wide, [⟨3, wide⟩]),
    (wide, [⟨3, wide - 1⟩, ⟨2, 0⟩, ⟨3, 1⟩]), (wide, [⟨2, 1⟩]), (1, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 1⟩]),
    (8, [⟨3, 1⟩, ⟨3, 1⟩, ⟨3, 2⟩, ⟨3, 2⟩])]

/-- An input of `build_phonetic_jukugo_plan` the generator draws from the states after `start`, with the last state it used: the compound, total and remainder `drawnCompound` draws, and where the compound stands by the top two bits of the state after those. -/
def drawnPlan (start : UInt64) : (Jlreq.Remainder × (Bool × Bool) × Nat × List Run) × UInt64 :=
  let ((rem, total, runs), last) := drawnCompound start
  let flags := step last
  ((rem, (flags >>> 63 = 1, (flags >>> 62) % 2 = 1), total, runs), flags)

/-- The inputs of `build_phonetic_jukugo_plan`'s vectors, each a remainder, where the compound stands, a total and the compound: every list of one or two of `smallRuns`, and of three base characters with three ruby characters one or two units wide, at each total from `0` to `7`, then the edges, each wherever it may stand and under both remainders, then 128 inputs the generator draws one after another, each once and in that order. -/
def planInputs : List (Jlreq.Remainder × (Bool × Bool) × Nat × List Run) :=
  let compounds := tuples smallRuns 1 ++ tuples smallRuns 2 ++ tuples [⟨3, 1⟩, ⟨3, 2⟩] 3
  let small := compounds.flatMap fun runs => placings.flatMap fun placing =>
    (List.range 8).flatMap fun total => rubyRemainders.map fun rem => (rem, placing, total, runs)
  let edges := planEdges.flatMap fun (total, runs) => placings.flatMap fun placing =>
    rubyRemainders.map fun rem => (rem, placing, total, runs)
  (small ++ edges ++ drawAll drawnPlan seed 128).eraseDups

/-- The vectors of `build_phonetic_jukugo_plan`: each remainder, where the compound stands, total and compound, and the space §F.3's two steps open at each boundary of the compound, from the one before its first base character to the one after its last. -/
def buildPhoneticJukugoPlanVectors : List String :=
  "remainder\thead\ttail\ttotal\tcounts\twidths\tgaps" :: planInputs.map fun (rem, (head, tail), total, runs) =>
    let sides := twoStep total runs rem { head := head, tail := tail }
    s!"{remainderField rem}\t{head}\t{tail}\t{total}\t{compoundFields runs}\t{numbersField (gaps sides)}"

/-- A group run the generator draws from the states after `start`, as its distribution and remainder and the advances of its base and its ruby characters, with the last state it used.

The first state says how many base characters there are, two to thirty-three, by its top five bits, and by its next two bits whether the distribution is `flush` and whether the units left over go from the end.
Each base character then takes the next state, whose top twelve bits are its advance.
The surplus takes the two states after those, below `2 ^ 31` by `spread` and at least one unit, and the ruby is as wide as the base characters and the surplus together, in characters of at most the largest `i32`. -/
def drawnGroup (start : UInt64) : (Distribution × Jlreq.Remainder × List Nat × List Nat) × UInt64 :=
  let head := step start
  let count := (head >>> 59).toNat + 2
  let dist := if (head >>> 58) % 2 = 1 then Distribution.flush else Distribution.jis
  let rem := if (head >>> 57) % 2 = 1 then Jlreq.Remainder.trailing else Jlreq.Remainder.leading
  let drawn := statesAfter head (count + 2)
  let base := (drawn.take count).map fun (state : UInt64) => (state >>> 52).toNat
  let surplus := match drawn.drop count with
    | first :: second :: _ => max 1 (spread 31 first second)
    | _ => 1
  ((dist, rem, base, chunks (base.sum + surplus)), drawn.getLastD head)

/-- The group runs of `base_distribution_plan`'s vectors at the edges, each as the advances of its base characters and of its ruby characters: a surplus of the largest `i32` over two and over sixty-four base characters `0` wide and over three `1` wide, which takes a ruby of two characters; a surplus that much less two ems; a surplus of one unit over two base characters `0` wide; and around the counts of boundaries, surpluses of 63, 64 and 65 units over 64 base characters and of 255, 256 and 257 over 256. -/
def groupEdges : List (List Nat × List Nat) :=
  let wide := i32Max.toNat
  let ems := fun (count surplus : Nat) => (List.replicate count em, List.replicate count em ++ [surplus])
  [([0, 0], [wide]), (List.replicate 64 0, [wide]), ([1, 1, 1], [wide, 3]), ([em, em], [wide]), ([0, 0], [1]),
    ems 64 63, ems 64 64, ems 64 65, ems 256 255, ems 256 256, ems 256 257]

/-- The inputs of `base_distribution_plan`'s vectors, each a distribution, a remainder, and the advances of the base and the ruby characters: two to seven base characters an em wide under a ruby of as many characters an em wide and one more of a surplus from `1` to `16` units, then the edges, each under both distributions and both remainders, then 128 group runs the generator draws one after another, each once and in that order. -/
def groupInputs : List (Distribution × Jlreq.Remainder × List Nat × List Nat) :=
  let small := (List.range' 2 6).flatMap fun count => (List.range' 1 16).map fun surplus =>
    (List.replicate count em, List.replicate count em ++ [surplus])
  let every := (small ++ groupEdges).flatMap fun (base, reading) =>
    distributions.flatMap fun dist => rubyRemainders.map fun rem => (dist, rem, base, reading)
  (every ++ drawAll drawnGroup seed 128).eraseDups

/-- The vectors of `base_distribution_plan`: each distribution, remainder and group run, the surplus by which its ruby is the longer, and the space §3.3.6 opens for it at each boundary of the base characters, from the one before the first to the one after the last. -/
def baseDistributionPlanVectors : List String :=
  "distribution\tremainder\tbase\treading\tsurplus\tshares" :: groupInputs.map fun (dist, rem, base, reading) =>
    let surplus := reading.sum - base.sum
    s!"{distributionField dist}\t{remainderField rem}\t{numbersField base}\t{numbersField reading}\t{surplus}\t{numbersField (groupShares surplus base.length rem dist)}"

/-- How a span is set, as one field of a vector file: `mono` for a reading centered on its base character, and a group distribution's own name for one distributed over its ruby characters. -/
def layoutField : Option Distribution → String
  | none => "mono"
  | some dist => distributionField dist

/-- The spaces the models give a span whose base character is `base` wide and whose ruby characters are `reading` wide.
A centered reading, where `layout` is `none`, takes the two parts `centerSplit` makes of the difference between the two: how far the reading reaches past the base character on each side where the reading is the longer, and how far inside it the reading starts and ends where the base character is.
A distributed one takes the space `groupShares` opens at each boundary of its ruby characters to spend the length by which the base character is the longer, from the one before the first to the one after the last. -/
def spanSpaces (layout : Option Distribution) (rem : Jlreq.Remainder) (base : Nat) (reading : List Nat) : List Nat :=
  match layout with
  | none =>
    let (start, stop) := centerSplit (if base ≤ reading.sum then reading.sum - base else base - reading.sum)
    [start, stop]
  | some dist => groupShares (base - reading.sum) reading.length rem dist

/-- A span the generator draws from the states after `start`, as its layout and remainder and the advances of its base character and its ruby characters, with the last state it used.

The first state gives the layout by its top two bits, a reading centered on a longer base character, a longer reading centered on its base character, or a reading distributed as `jis` or `flush` over a longer base character; whether the units left over go from the end by its next bit; and how many ruby characters there are, one to eight, by the three after that.
Each ruby character then takes the next state, whose top twelve bits are its advance, and the difference takes the two after those, below `2 ^ 30` by `spread`.
A base character is the ruby's width and the difference together, and a longer reading has one more character, as wide as its base character, drawn by the next state's top twelve bits, and the difference together. -/
def drawnSpan (start : UInt64) : (Option Distribution × Jlreq.Remainder × Nat × List Nat) × UInt64 :=
  let head := step start
  let kind := (head >>> 62).toNat
  let rem := if (head >>> 61) % 2 = 1 then Jlreq.Remainder.trailing else Jlreq.Remainder.leading
  let count := ((head >>> 58) % 8).toNat + 1
  let drawn := statesAfter head (count + 3)
  let reading := (drawn.take count).map fun (state : UInt64) => (state >>> 52).toNat
  let (difference, own) := match drawn.drop count with
    | first :: second :: third :: _ => (spread 30 first second, (third >>> 52).toNat)
    | _ => (0, 0)
  let layout := if kind = 2 then some Distribution.jis else if kind = 3 then some Distribution.flush else none
  let span := if kind = 1 then (own, reading ++ [own + difference]) else (reading.sum + difference, reading)
  ((layout, rem, span.1, span.2), drawn.getLastD head)

/-- The spans of `place_ruby_span`'s vectors at the edges, each as its layout, the advance of its base character and those of its ruby characters, all within the largest `i32`, as a line's positions are: centered readings a difference of the largest `i32` and one less longer and shorter than their base characters, of two characters together that wide, and as wide as their base characters; and readings distributed over base characters longer by the largest `i32` and one less, of one, two and sixty-four characters, and around sixty-four boundaries. -/
def spanEdges : List (Option Distribution × Nat × List Nat) :=
  let wide := i32Max.toNat
  let centered := [(0, [wide]), (1, [wide]), (wide, [0]), (wide, [1]), (wide, [wide]), (0, [0]),
    (0, [1073741823, 1073741824]), (wide - 1, [wide])]
  let distributed := [(wide, [0]), (wide, [1]), (wide, [0, 0]), (wide, [1, 1]), (wide, List.replicate 64 em),
    (64 * em + 63, List.replicate 64 em), (64 * em + 64, List.replicate 64 em), (64 * em + 65, List.replicate 64 em)]
  centered.map (fun (base, reading) => (none, base, reading)) ++
    distributions.flatMap fun dist => distributed.map fun (base, reading) => (some dist, base, reading)

/-- The inputs of `place_ruby_span`'s vectors, each a layout, a remainder, and the advances of the base and the ruby characters.
The small domain centers readings of one to three characters an em wide on a base character a difference from `0` to `24` units wider, and on one as many ems wide under a reading whose last character is that difference wider, and distributes one to six characters an em wide over a base character a surplus from `0` to `20` units wider, each under both remainders.
The edges follow under both remainders, then 128 spans the generator draws one after another, each once and in that order. -/
def spanInputs : List (Option Distribution × Jlreq.Remainder × Nat × List Nat) :=
  let centered := (List.range' 1 3).flatMap fun count => (List.range 25).flatMap fun difference =>
    [(none, count * em + difference, List.replicate count em),
      (none, count * em, List.replicate (count - 1) em ++ [em + difference])]
  let distributed := distributions.flatMap fun dist => (List.range' 1 6).flatMap fun count =>
    (List.range 21).map fun surplus => (some dist, count * em + surplus, List.replicate count em)
  let every := (centered ++ distributed ++ spanEdges).flatMap fun (layout, base, reading) =>
    rubyRemainders.map fun rem => (layout, rem, base, reading)
  (every ++ drawAll drawnSpan seed 128).eraseDups

/-- The vectors of `place_ruby_span`: each layout, remainder and span, and the spaces the models give it. -/
def placeRubySpanVectors : List String :=
  "layout\tremainder\tbase\treading\tspaces" :: spanInputs.map fun (layout, rem, base, reading) =>
    s!"{layoutField layout}\t{remainderField rem}\t{base}\t{numbersField reading}\t{numbersField (spanSpaces layout rem base reading)}"

/-- A mono ruby the generator draws from the states after `start`, as its remainder and the advances of its base character and its ruby characters, with the last state it used.

The first state says by its top bit whether the units left over go from the end, and by its next bit whether the reading has two characters or one.
The base character's advance takes the next two states, and each ruby character's the two after, each below `2 ^ 31` by `spread`, so the reading exceeds its base character by at most `2 ^ 32 - 2`, the most whose larger half an `i32` holds. -/
def drawnMono (start : UInt64) : (Jlreq.Remainder × Nat × List Nat) × UInt64 :=
  let head := step start
  let rem := if head >>> 63 = 1 then Jlreq.Remainder.trailing else Jlreq.Remainder.leading
  let count := ((head >>> 62) % 2).toNat + 1
  let drawn := statesAfter head (2 * count + 2)
  let advances := (pairs drawn).map fun (first, second) => spread 31 first second
  ((rem, advances.headD 0, advances.drop 1), drawn.getLastD head)

/-- The mono rubies of `ruby_span_overhang`'s vectors at the edges, each as the advance of its base character and those of its ruby characters: readings longer by the largest `i32`, by twice that, the most whose larger half an `i32` holds, and by one and two units less, and readings as wide as and wider by one unit than a base character as wide as an `i32` allows, or shorter; and nothing over nothing. -/
def monoEdges : List (Nat × List Nat) :=
  let wide := i32Max.toNat
  [(0, [wide]), (0, [wide, wide]), (1, [wide, wide]), (2, [wide, wide]), (wide, [wide]), (wide, [wide, 1]),
    (wide, [0]), (0, [0]), (0, [1])]

/-- The inputs of `ruby_span_overhang`'s vectors, each a remainder and the advances of the base and the ruby characters: a base character an em wide under a reading from `0` to `128` units wider, of one character and of two, one of them half an em; under readings shorter by one unit, half an em and an em; then the edges, each under both remainders, then 128 mono rubies the generator draws one after another, each once and in that order. -/
def overhangInputs : List (Jlreq.Remainder × Nat × List Nat) :=
  let longer := (List.range 129).flatMap fun surplus => [(em, [em + surplus]), (em, [em / 2, em / 2 + surplus])]
  let shorter := [(em, [em - 1]), (em, [em / 2]), (em, [0])]
  let every := (longer ++ shorter ++ monoEdges).flatMap fun (base, reading) =>
    rubyRemainders.map fun rem => (rem, base, reading)
  (every ++ drawAll drawnMono seed 128).eraseDups

/-- The vectors of `ruby_span_overhang`: each remainder and mono ruby, and the two parts into which `halve` splits the length by which the reading exceeds its base character, `0` where it does not, the space the reading opens before its base character and after it. -/
def rubySpanOverhangVectors : List String :=
  "remainder\tbase\treading\tleading\ttrailing" :: overhangInputs.map fun (rem, base, reading) =>
    let (before, after) := halve rem (reading.sum - base)
    s!"{remainderField rem}\t{base}\t{numbersField reading}\t{before}\t{after}"

/-- The block coordinate of each member is its right edge.
The line grows to fit the run before centering. -/
def tcyVectors : List String :=
  let cases : List (List Nat) :=
    [[0], [1], [1000], [300,433], [433,300], [0,733,0], [300,400,500], [1,2,0,3], [2147483646,1]]
  "em\tadvances\tline\tedges" ::
    [1,499,500,732,733,734,1000,1001,2147483647].flatMap fun em =>
    cases.map fun advances =>
      let run := advances.sum
      let line := max em run
      let edges := (List.range advances.length).map fun i =>
        Jlreq.LineComposition.tcyEdge line run (advances.take (i + 1)).sum
      s!"{em}\t{numbersField advances}\t{line}\t{integersField edges}"

/-- Figure 167 skips positions the preceding string has reached.
Each stop already assigned to a field remains unavailable. -/
def tabPositionVectors : List String :=
  let examples : List (List Int) := [[], [500], [499,500,501,750], [1,2147483646]]
  let cursors : List Int :=
    [-9223372036854775808,0,1,498,499,500,501,750,2147483645,9223372036854775807]
  "stops\tused\tcursor\tindex\tposition" ::
    examples.flatMap fun stops =>
    [0,1,2,4].flatMap fun used =>
    cursors.map fun cursor =>
      let selected := (Jlreq.LineComposition.nextTab cursor (stops.drop used)).map (used + ·)
      let index := (selected.map toString).getD "none"
      let pos := (selected.bind fun i => stops[i]?).map toString
      s!"{integersField stops}\t{used}\t{cursor}\t{index}\t{pos.getD "none"}"

/-- Figure 169 starts over at the first stop on the next line.
For an unbreakable sign the project falls back to one em.
A leading tab and a zero-width prefix share the same inline coordinate. -/
def tabRestartVectors : List String :=
  let examples : List (List Int) :=
    [[499], [500], [501], [1500], [1501], [499,1500], [499,500,501]]
  "kind\tprefix\tstops\trestart\ttarget" ::
    ["head", "plain", "emphasis", "jidori"].flatMap fun kind =>
    let widths : List Int := if kind == "head" then [0] else [0,1,1000]
    widths.flatMap fun prior =>
    examples.map fun stops =>
      let sign := if kind == "head" then 0 else 1
      let cursor := 500 + prior
      let restart := Jlreq.LineComposition.tabRestart 0 sign (kind != "jidori") cursor stops
      let origin := if restart then 0 else cursor
      let selected := Jlreq.LineComposition.nextTab origin stops
      let start := (selected.bind fun i => stops[i]?).getD (origin + 1000)
      s!"{kind}\t{prior}\t{integersField stops}\t{restart}\t{start}"

private def notePermission (level : Jlreq.LineComposition.Level)
    (classes : List Nat) (ordinal : Nat) : Bool :=
  let a := classes[ordinal - 1]?.getD 0
  let b := classes[ordinal]?.getD 0
  Jlreq.Appendix.tableTwo a b == .opportunity ||
    Jlreq.LineComposition.exception level true false false a b 0 0

private def noteBoundary (level : Jlreq.LineComposition.Level)
    (classes widths : List Nat) (ordinal : Nat) : Jlreq.LineComposition.Division :=
  ⟨ordinal, notePermission level classes ordinal, (widths.take ordinal).sum, (widths.drop ordinal).sum⟩

/-- Each subset of the three internal boundaries can precede small kana.
Use each set of offered breaks with equal widths, unequal widths, and a tie. -/
def warichuVectors : List String :=
  let offers : List (List Nat) := [[], [1], [2], [3], [1,2], [1,3], [2,3], [1,2,3]]
  let measures := [[500,500,500,500], [200,200,200,900], [900,300,300,101], [500,0,0,500]]
  "source\twidths\toffsets\tstrict\tvery-strict" ::
    [11,16].flatMap fun b =>
    [11,16].flatMap fun c =>
    [11,16].flatMap fun d =>
    let classes := [16,b,c,d]
    let source := String.ofList (classes.map fun n => if n == 11 then 'ッ' else 'キ')
    measures.flatMap fun widths =>
    offers.map fun offered =>
      let positions := if offered.isEmpty then [1,2,3] else offered
      let split (level : Jlreq.LineComposition.Level) :=
        match positions.map (noteBoundary level classes widths) with
        | [] => 4
        | head :: tail => (Jlreq.LineComposition.warichuSplit head tail).ordinal
      let offsets := numbersField (offered.map (3 * ·))
      s!"{source}\t{numbersField widths}\t{offsets}\t{split .strict}\t{split .veryStrict}"

private def levels : List Jlreq.LineComposition.Level :=
  [.veryLoose, .loose, .strict, .veryStrict]

/-- Each full em measures 500 units.
Punctuation occupies half an em and Table 1 adds space inside each line. -/
private def noteWidth : List Nat → Nat
  | [] => 0
  | a :: rest =>
    let body := if [1, 2, 6, 7].contains a then 250 else 500
    let gap := match rest with
      | [] => 0
      | b :: _ =>
        let (left, right) := Jlreq.Appendix.components (Jlreq.Appendix.tableOne a b) 500 500
        Jlreq.Appendix.layoutUnits left + Jlreq.Appendix.layoutUnits right
    body + gap + noteWidth rest

/-- Each passage has at least one legal division.
The last pair contrasts a comma with an ordinary kana at the same position. -/
def warichuProhibitionVectors : List String :=
  let cases : List (String × List Nat) :=
    [("〉〈あ", [2,1,15]), ("日あ」", [19,15,2]), ("日あ。", [19,15,6]),
     ("日あ、", [19,15,7]), ("日ab", [19,27,27]), ("あ、い", [15,7,15]),
     ("あいう、え", [15,15,15,7,15]), ("あいうおえ", [15,15,15,15,15])]
  "source\tlevel\tordinal\tpermitted\tfirst\tsecond\tselected" ::
    cases.flatMap fun (source, classes) =>
    levels.zipIdx.flatMap fun (level, index) =>
      let positions := (List.range (classes.length - 1)).map (· + 1)
      let choices := positions.map fun i =>
        (⟨i, notePermission level classes i, noteWidth (classes.take i),
          noteWidth (classes.drop i)⟩ : Jlreq.LineComposition.Division)
      match choices with
      | [] => []
      | first :: rest =>
        let chosen := Jlreq.LineComposition.warichuSplit first rest
        choices.map fun d =>
          s!"{source}\t{index}\t{d.ordinal}\t{d.permitted}\t{d.first}\t{d.second}\t{chosen.ordinal}"

private def iterations : List Jlreq.LineComposition.Iteration :=
  [.prohibited, .permitted, .replaced]

/-- Table 2 reads the occurrence's class after the permitted substitutions.
The same U+3005 key also occurs in the reference mark and ruby classes. -/
def breakClassVectors : List String :=
  let basic := Jlreq.Appendix.classes.map fun c => (c, 0x3005, false)
  let cases := basic ++ [(9, 0x309D, true), (9, 0x303B, false), (10, 0x30FC, false),
    (10, 0xFF70, false), (11, 0x3041, true), (11, 0x3063, true), (11, 0x30A1, false),
    (11, 0xFF67, false)]
  "class\tkey\tresolved" :: cases.map fun (c, key, hiragana) =>
    let results := levels.flatMap fun level =>
      [false, true].flatMap fun matrix =>
      iterations.map fun policy =>
        toString (Jlreq.LineComposition.breakClass level matrix policy c key hiragana)
    s!"{c}\t{key}\t{field results}"

/-- The two source offsets in B.2 note 14 for both kinds of head and an unbroken pair. -/
def iterationVectors : List String :=
  "position\tpolicy\tideograph\tmark\tdraw\tedit" ::
    [("inside", Jlreq.LineComposition.Position.inside), ("line", .line), ("note", .note)].flatMap
      fun (position, location) =>
    iterations.flatMap fun policy =>
    [false, true].flatMap fun ideograph =>
    [false, true].map fun mark =>
      let current := if ideograph then 3 else 1
      let answer := match policy with
        | .prohibited => "prohibited"
        | .permitted => "permitted"
        | .replaced => "replaced"
      let choice := Jlreq.LineComposition.repeatedSource location (decide (policy = .replaced))
        ideograph mark 0 current
      s!"{position}\t{answer}\t{ideograph}\t{mark}\t{choice.1}\t{choice.2}"

private def memberKey (c : Nat) : Nat :=
  match c with
  | 5 => 0x30FB
  | 8 => 0x2026
  | 9 => 0x3005
  | 13 => 0x25
  | 24 => 0x31
  | 25 => 0x2127
  | 27 => 0x61
  | _ => 0

/-- Each class pair crosses each level, mechanism, iteration permission, and kind choice.
The extra pairs distinguish a list of members from a list of classes. -/
def kinsokuVectors : List String :=
  let matrix := Jlreq.Appendix.classes.flatMap fun a =>
    Jlreq.Appendix.classes.map fun b => (a, b, memberKey a, memberKey b)
  let cases := matrix ++ [
    (27, 27, 0, 0), (27, 27, 97, 98), (8, 20, 0x3035, 0x3035),
    (8, 8, 0x3033, 0x3035), (8, 8, 0x3034, 0x3035), (8, 8, 0x2014, 0x2014),
    (8, 8, 0x2025, 0x2025), (8, 8, 0x2025, 0x2026), (19, 9, 0, 0x309D),
    (19, 5, 0, 0xFF65), (19, 5, 0, 0xFF1A), (24, 13, 0, 0xFF05),
    (24, 13, 0, 0x2030), (19, 20, 0, 0x3005), (25, 25, 0x30FB, 0x30FB)]
  "before\tafter\tfirst\tsecond\tprotected\texceptions" :: cases.map fun (a, b, x, y) =>
    let protected_ := Jlreq.LineComposition.protectedPair a b
    let marks := [0x3033, 0x3034, 0x3035]
    let flags := levels.flatMap fun level =>
      [false, true].flatMap fun direct =>
      iterations.flatMap fun policy =>
      [false, true].map fun family =>
        let permit := decide (policy ≠ .prohibited)
        let same := (x != 0 && x == y) || (family && marks.contains x && marks.contains y)
        if Jlreq.LineComposition.exception level direct permit same a b x y then '1' else '0'
    s!"{a}\t{b}\t{x}\t{y}\t{protected_}\t{String.ofList flags}"

/-- The natural space and the two available movements in layout units.
Only a positive capacity produces an adjustment site. -/
def groupedSignVectors : List String :=
  let movement := fun (cell : Jlreq.Appendix.Adjustment) (em space : Nat) =>
    match cell with
    | .move _ limit stage false =>
      let boundary := Jlreq.Appendix.layoutUnits (em * limit)
      let delta := max space boundary - min space boundary
      if delta = 0 then (0, 0) else (stage, delta)
    | _ => (0, 0)
  "level\ttable\tkey\tleft\tright\tspace\tshrink\tlower\tgrow\tupper" ::
    levels.zipIdx.flatMap fun (level, index) =>
    [(3, Jlreq.Appendix.Ladder.jlreq), (4, .jis), (5, .book)].flatMap fun (table, order) =>
    [0x25, 0xFF05, 0x2103].flatMap fun key =>
    [(1000, 1000), (503, 1001), (1001, 503), (400, 2), (1000, 7), (800, 8)].map fun (left, right) =>
      let (gap, low, high) := Jlreq.Occurrence.groupedSpacing level order key left right
      let space := Jlreq.Appendix.layoutUnits gap
      let (shrink, lower) := movement low right space
      let (grow, upper) := movement high right space
      s!"{index}\t{table}\t{key}\t{left}\t{right}\t{space}\t{shrink}\t{lower}\t{grow}\t{upper}"

/-- The row and column permission is independent of the break mechanism. -/
def expansionClassVectors : List String :=
  let all := Jlreq.Appendix.classes.map fun c => (c, 0x3005, false)
  let cases := all ++ [(9, 0x303B, false), (9, 0x309D, true), (10, 0x30FC, false),
    (10, 0xFF70, false), (11, 0x3041, true), (11, 0x3096, true), (11, 0x30A1, false),
    (11, 0x31FF, false), (11, 0xFF67, false), (11, 0, false)]
  "class\tkey\tresolved" :: cases.map fun (c, key, hira) =>
    let results := levels.flatMap fun level =>
      iterations.map fun policy => Jlreq.Occurrence.expansionClass level policy c key hira
    s!"{c}\t{key}\t{numbersField results}"

/-- Zero as the first key supplies a multi-character Western cluster.
Only the two expected kinds of movement and a rigid gap have a stage code. -/
def occurrenceExpansionVectors : List String :=
  let marks : List Nat := [0x2014, 0x2025, 0x2026, 0x3033, 0x3034, 0x3035]
  let pairs := marks.flatMap fun x => marks.map fun y => (8, 8, x, y, false)
  let suffixes := [0x25, 0xFF05, 0x2103]
  let western := ([0, 65, 0xFF11] ++ (List.range 10).map (· + 48)).flatMap fun x =>
    suffixes.flatMap fun y => [false, true].map fun quantity => (27, 13, x, y, quantity)
  let leads := [(9, 0x3005), (9, 0x303B), (10, 0x30FC), (11, 0x3041), (11, 0x30A1)]
  let rows := leads.flatMap fun (c, key) => [(c, 8, key, 0x2014, false), (6, c, 0x3002, key, false)]
  let cases := pairs ++ western ++ rows ++ [(27, 27, 65, 66, false), (27, 27, 65, 65, false)]
  "before\tafter\tfirst\tsecond\tquantity\tstages" :: cases.map fun (a, b, x, y, quantity) =>
    let codes := levels.flatMap fun level =>
      iterations.flatMap fun policy =>
      [false, true].flatMap fun family =>
      [false, true].map fun alternative =>
        match Jlreq.Occurrence.occurrenceExpansion level policy family quantity alternative
          a b x y (x == 0x3041) (y == 0x3041) with
        | .blank => '0'
        | .move 0 2 3 false => '3'
        | .residual => '4'
        | _ => '?'
    s!"{a}\t{b}\t{x}\t{y}\t{quantity}\t{String.ofList codes}"

/-- Compare whole decisions, including the C.2 exceptions after the C.3 test.
The Western cases include both endpoints of the digit range and their immediate neighbors. -/
def occurrenceVectors : List String :=
  let marks : List Nat := [0x2014, 0x2025, 0x2026, 0x3033, 0x3034, 0x3035]
  let pairs := marks.flatMap fun x => marks.map fun y => (8, 8, x, y, false)
  let suffixes := [0x25, 0xFF05, 0x2103]
  let western := ([65, 0] ++ (List.range 12).map (· + 47)).flatMap fun x =>
    suffixes.map fun y => (27, 13, x, y, false)
  let grouped := suffixes.map fun y => (24, 13, 49, y, false)
  let cases := pairs ++ western ++ grouped ++ [
    (24, 27, 49, 65, false), (19, 10, 0x65E5, 0x30FC, false), (19, 10, 0x65E5, 0xFF70, false),
    (19, 11, 0x65E5, 0x3041, true), (19, 11, 0x65E5, 0x3063, true),
    (19, 11, 0x65E5, 0x30A1, false), (19, 11, 0x65E5, 0xFF67, false)]
  "before\tafter\tfirst\tsecond\tpermitted" :: cases.map fun (a, b, x, y, hiragana) =>
    let flags := levels.flatMap fun level =>
      [false, true].flatMap fun matrix =>
      [false, true].flatMap fun family =>
      [false, true].flatMap fun split =>
      [false, true].map fun symbol =>
        let ok := Jlreq.LineComposition.occurrenceBreak level matrix family split symbol a b x y hiragana
        if ok then '1' else '0'
    s!"{a}\t{b}\t{x}\t{y}\t{String.ofList flags}"

/-- All combinations of the three reduction tables and the two line-end choices. -/
def lineEndVectors : List String :=
  "table\tbracket\tcomma\tclass\tem\ttrailing" ::
    [(3, Jlreq.Appendix.Ladder.jlreq), (4, .jis), (5, .book)].flatMap fun (table, order) =>
    [false, true].flatMap fun bracket =>
    [false, true].flatMap fun comma =>
    [2, 5, 6, 7].flatMap fun c =>
    [500, 503, 1000, 1001].map fun em =>
      let trailing := Jlreq.Appendix.unadjustedEnd order bracket comma c em
      s!"{table}\t{bracket}\t{comma}\t{c}\t{em}\t{trailing}"

/-- Check both sides of the Table 5 capacity, including a one-unit overfull line. -/
def bookCommaVectors : List String :=
  "left\tright\tmeasure\tgap\tend" ::
    [(2, 3), (999, 1000), (1000, 500), (1001, 503), (503, 1001)].flatMap fun (left, right) =>
      let half := Jlreq.Appendix.layoutUnits (left * 4)
      let trailing := Jlreq.Appendix.layoutUnits (right * 2)
      let capacity := half - Jlreq.Appendix.layoutUnits (left * 2)
      let natural := left / 2 + right / 2 + half + trailing * 2
      [0, 1, capacity - 1, capacity, capacity + 1].eraseDups.map fun shortage =>
        let gap := Jlreq.Appendix.bookCommaGap left right shortage
        s!"{left}\t{right}\t{natural - shortage}\t{gap}\t{trailing}"

/-- The contributions and reduction sites where punctuation precedes a middle dot. -/
def dotSpacingVectors : List String :=
  "table\tclass\tleft\tright\tbefore\tafter\tstages\tweights\tcapacities" ::
    [(3, Jlreq.Appendix.Ladder.jlreq), (4, .jis), (5, .book)].flatMap fun (table, order) =>
    [5, 6, 7].flatMap fun a =>
    [(2, 3), (999, 1000), (1000, 500), (1001, 503), (503, 1001)].map fun (left, right) =>
      let parts := Jlreq.Appendix.components (Jlreq.Appendix.interiorSpace order a 5) left right
      let before := Jlreq.Appendix.layoutUnits parts.1
      let after := Jlreq.Appendix.layoutUnits parts.2
      let sites := (Jlreq.Appendix.dotSteps order a left right).filter (fun s => s.2.2 > 0)
      let stages := field (sites.map fun s => toString s.1)
      let weights := field (sites.map fun s => toString s.2.1)
      let capacities := field (sites.map fun s => toString s.2.2)
      s!"{table}\t{a}\t{left}\t{right}\t{before}\t{after}\t{stages}\t{weights}\t{capacities}"

private def amountField (eighths : Nat) : String :=
  match eighths with
  | 0 => "0"
  | 2 => "1/4"
  | 4 => "1/2"
  | 6 => "3/4"
  | n => s!"{n}/8"

private def spacingField (space : Jlreq.Appendix.Space) : String :=
  let suffix (hang : Bool) := if hang then " hang" else ""
  match space with
  | .impossible => "×"
  | .solid over => if over then "ruby hang" else "blank"
  | .preceding n hang => amountField n ++ " be" ++ suffix hang
  | .following n hang => amountField n ++ " af" ++ suffix hang
  | .pair n => amountField n ++ " be + 1/4 af"

private def adjustmentField (cell : Jlreq.Appendix.Adjustment) : String :=
  match cell with
  | .impossible => "×"
  | .blank => "blank"
  | .fixed n => amountField n
  | .move n limit stage discrete =>
    let symbol := if discrete then "=" else "-"
    s!"{amountField n}{symbol}{amountField limit} stage {stage}"
  | .residual => "residual"

private def tableField (t a b : Nat) : String :=
  let marker := Jlreq.Appendix.note t a b
  let label := match t with
    | 1 => "B.2"
    | 2 => "C.2"
    | 6 => "E.2"
    | _ => "D.2"
  let annotation := if marker == 0 then "" else s!"@{label}#{marker}"
  let cell := match t with
    | 1 =>
      let space := Jlreq.Appendix.tableOne a b
      let parts := Jlreq.Appendix.components space 1001 503
      let left := Jlreq.Appendix.layoutUnits parts.1
      let right := Jlreq.Appendix.layoutUnits parts.2
      s!"{spacingField space}:{left},{right}"
    | 2 =>
      match Jlreq.Appendix.tableTwo a b with
      | .impossible => "×"
      | .joined => "not"
      | .opportunity => "blank"
    | 3 => adjustmentField (Jlreq.Appendix.reduction .jlreq a b)
    | 4 => adjustmentField (Jlreq.Appendix.reduction .jis a b)
    | 5 => adjustmentField (Jlreq.Appendix.reduction .book a b)
    | _ => adjustmentField (Jlreq.Appendix.expansion a b)
  cell ++ annotation

/-- All six matrices in class order, with the applicable note at each coordinate.
A dash marks an omitted axis.
Table 1 also gives the two resolved contributions at distinct odd em sizes. -/
def appendixVectors : List String :=
  let columns := List.range 31
  ("table\tbefore\t" ++ "\t".intercalate (columns.map toString)) ::
    [1, 2, 3, 4, 5, 6].flatMap fun table =>
      let labels := Jlreq.Appendix.axes table
      labels.map fun a =>
        let cells := columns.map fun b =>
          if labels.contains b then tableField table a b else "-"
        s!"{table}\t{a}\t" ++ "\t".intercalate cells

/-- Every vector file, by the name of the Rust function it holds to its model, and its lines.

`clamp_i32` and `clamp` are one narrowing written in two layers, so their files hold the same rows, each named for the function whose test reads it.

`distribute_reduction_with_scratch` computes no shares of its own, and its test reads each share from the adjustment of a site's boundary. -/
def files : List (String × List String) :=
  [("half_rounded_up", halfRoundedUpVectors), ("compose", composeVectors),
    ("check_coverage", checkCoverageVectors), ("search_phonetic_expansion", searchPhoneticExpansionVectors),
    ("clamp_i32", narrowingVectors), ("clamp", narrowingVectors), ("visual_order", visualOrderVectors),
    ("capped_round_robin_into", cappedRoundRobinVectors),
    ("distribute_reduction_with_scratch", distributeWeightedVectors), ("proportional_shares", proportionalSharesVectors),
    ("apportion_phonetic_expansion", apportionPhoneticExpansionVectors),
    ("build_phonetic_jukugo_plan", buildPhoneticJukugoPlanVectors),
    ("base_distribution_plan", baseDistributionPlanVectors), ("place_ruby_span", placeRubySpanVectors),
    ("ruby_span_overhang", rubySpanOverhangVectors), ("ruby_reading_plan", monoPlacementVectors),
    ("final_dot", finalDotVectors), ("sentence_wrap", sentenceWrapVectors),
    ("iteration_source", iterationVectors), ("line_end", lineEndVectors),
    ("appendix_tables", appendixVectors), ("dot_spacing", dotSpacingVectors),
    ("book_comma_gap", bookCommaVectors), ("break_class", breakClassVectors),
    ("tab_positions", tabPositionVectors), ("tab_restart", tabRestartVectors),
    ("occurrence_breaks", occurrenceVectors),
    ("grouped_signs", groupedSignVectors),
    ("expansion_classes", expansionClassVectors), ("occurrence_expansion", occurrenceExpansionVectors),
    ("kinsoku", kinsokuVectors), ("warichu_split", warichuVectors),
    ("warichu_prohibitions", warichuProhibitionVectors), ("tcy_edges", tcyVectors)]

/-- The text of a file of `lines`, each ended by a line feed. -/
def contents (lines : List String) : String :=
  String.join (lines.map (· ++ "\n"))

end JlreqOracle

open JlreqOracle in
/-- Write every vector file into the directory the command line names. -/
def main (arguments : List String) : IO UInt32 := do
  let [directory] := arguments
    | IO.eprintln "usage: jlreq-oracle DIRECTORY"
      return 2
  IO.FS.createDirAll directory
  for (name, lines) in files do
    IO.FS.writeFile (System.FilePath.mk directory / s!"{name}.tsv") (contents lines)
  return 0
