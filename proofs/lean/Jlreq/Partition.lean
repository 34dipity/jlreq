-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Lines as a partition of the paragraph

JLReq §3.8.1 makes a paragraph's lines by separating its character sequence at places where a break is not prohibited.
This module models that separation, and the theorems about it say that the lines hold every cluster and every byte of the paragraph exactly once and in order, for a paragraph of any length.

A break is a cluster ordinal: `0` is the start of the paragraph, `n` the end of its `n` clusters, and a break `b` between them falls after cluster `b - 1` and before cluster `b`.
The composer in `crates/jlreq-core/src/pipeline/composition.rs` chooses such a sequence, from the paragraph's start to its end, each break after the one before it, and sets each line with the clusters from one break to the next.
`lines` is that cut, one half-open interval of clusters for each line, and `span` lists what an interval holds.
An empty paragraph has `n = 0` and the one break `0`, which makes no line, as the composer sets none.

A cluster is a run of bytes of the source, and `ShapedText::new` refuses clusters that are empty or that do not lie end to end over the whole source in order.
So a cluster is given here by its length in bytes alone, `widths[c]` for cluster `c`, and `byteRange` gives the bytes a run of clusters holds, which is the `range` a line of a `Layout` reports.

`tiles` is the coverage invariant of `docs/design/invariants.md`, which `jlreq_core::verify` asks of every layout: the first line starts at the start of the source, each line runs forwards and starts where the one before it ended, and the last line ends at the end of the source.

`THEOREMS.toml` lists the theorems about these definitions, each with the statement it freezes.
From a break sequence that starts at `0`, ends at `n` and never goes back:

- `lines_partition_clusters`: the lines, read in order, hold the clusters `0` to `n - 1`, each once.
- `lines_cover`, `lines_disjoint` and `lines_ordered`: every cluster is on a line, no cluster is on two, and every cluster of an earlier line comes before every cluster of a later one.
- `lines_partition_bytes`: the lines' byte ranges, read in order, hold the source's bytes, each once.
- `lines_bytes_tile`: those byte ranges satisfy `tiles`, so `verify` never reports a coverage fault of them.

Only two theorems ask the breaks to increase strictly, and what they add is that no line is empty: `lines_nonempty` over clusters, and `lines_bytes_nonempty` over bytes, where every cluster holds a byte.
A repeated break makes an empty line and takes nothing from any other, which is why the rest ask only that the breaks never go back.
`lines_separate_at_breaks` says that the lines are cut at the given breaks and nowhere else, and `byteRange_clusters` that a line holds exactly the bytes of the clusters it holds, so no cluster's bytes are divided between two lines.
`tiles_partition` says that intervals satisfying `tiles` from `0` to `n` hold every number below `n` exactly once and in order, which is the partition `docs/design/invariants.md` says the coverage faults check, and `partition_tiles` says the converse of intervals that are not empty.

The proofs go through `tiles`.
The lines of a break sequence that never goes back tile the interval from its first break to its last, and intervals that tile an interval hold each of its numbers once and in order.
The clusters' partition follows, and so does the bytes', because a line's byte range is the line between the byte offsets of its two breaks, and those offsets never go back either.
`partition_tiles`, the converse, peels one interval at a time off the front of the numbers the intervals hold: an interval that is not empty starts at the first of them, and the rest start where it ends.

Each theorem has a witness at the end of the module, a private theorem that applies it to one input its hypotheses hold of together, so none of them holds only because no input satisfies its hypotheses.
The input is a paragraph of three clusters, `日A本`, which are three, one and three bytes long, broken after its second cluster.
-/

namespace Jlreq.Partition

/-- The lines a break sequence makes, each the half-open interval of clusters from one break to the next. -/
def lines (breaks : List Nat) : List (Nat × Nat) :=
  breaks.zip breaks.tail

/-- The numbers the half-open interval `line` holds, in increasing order. -/
def span (line : Nat × Nat) : List Nat :=
  List.range' line.1 (line.2 - line.1)

/-- The half-open interval of bytes that the half-open interval of clusters `line` holds, when cluster `c` is `widths[c]` bytes long and the clusters lie end to end from byte `0`. -/
def byteRange (widths : List Nat) (line : Nat × Nat) : Nat × Nat :=
  ((widths.take line.1).sum, (widths.take line.2).sum)

/-- Whether `intervals`, in order, start at `origin`, each run forwards and start where the one before ended, and end at `finish`: with `origin` zero and `finish` the length of the source, the coverage invariant of `docs/design/invariants.md`. -/
def tiles : Nat → List (Nat × Nat) → Nat → Bool
  | origin, [], finish => origin == finish
  | origin, line :: rest, finish => origin == line.1 && decide (line.1 ≤ line.2) && tiles line.2 rest finish

/-- Two runs of numbers, the second starting where the first ends, are together the one run from the start of the first to the end of the second. -/
private theorem range'_join {a b c : Nat} (low : a ≤ b) (high : b ≤ c) :
    List.range' a (b - a) ++ List.range' b (c - b) = List.range' a (c - a) := by
  have joined := @List.range'_append_1 a (b - a) (c - b)
  rwa [Nat.add_sub_cancel' low, show b - a + (c - b) = c - a by omega] at joined

/-- The first line of a break sequence runs from its first break to its second, and the rest are the lines of the sequence from its second break. -/
private theorem lines_cons_cons (a b : Nat) (rest : List Nat) :
    lines (a :: b :: rest) = (a, b) :: lines (b :: rest) :=
  rfl

/-- A break sequence makes one line fewer than it has breaks, and none when it has none. -/
private theorem lines_length (breaks : List Nat) : (lines breaks).length = breaks.length - 1 := by
  simp [lines]

/-- Line `i` runs from break `i` to break `i + 1`. -/
private theorem lines_getElem (breaks : List Nat) (i : Nat) (hi : i < (lines breaks).length) :
    (lines breaks)[i] =
      (breaks[i]'(by rw [lines_length] at hi; omega), breaks[i + 1]'(by rw [lines_length] at hi; omega)) := by
  simp [lines, List.getElem_zip, List.getElem_tail]

/-- Intervals that tile from `origin` to `finish` hold, in order, the numbers from `origin` up to `finish`, each once, and `finish` is not before `origin`. -/
private theorem tiles_spans (intervals : List (Nat × Nat)) :
    ∀ origin finish, tiles origin intervals finish = true →
      intervals.flatMap span = List.range' origin (finish - origin) ∧ origin ≤ finish := by
  induction intervals with
  | nil =>
    intro origin finish tiled
    simp only [tiles, beq_iff_eq] at tiled
    subst tiled
    simp
  | cons line rest ih =>
    intro origin finish tiled
    simp only [tiles, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at tiled
    obtain ⟨⟨start, forwards⟩, tiled⟩ := tiled
    obtain ⟨spans, ends⟩ := ih line.2 finish tiled
    subst start
    refine ⟨?_, by omega⟩
    rw [List.flatMap_cons, spans, span, range'_join forwards ends]

/-- Intervals that are not empty and hold, in order, the `count` numbers from `origin`, each once, tile from `origin` to `origin + count`. -/
private theorem spans_tile (intervals : List (Nat × Nat)) (nonempty : ∀ line ∈ intervals, line.1 < line.2) :
    ∀ origin count, intervals.flatMap span = List.range' origin count →
      tiles origin intervals (origin + count) = true := by
  induction intervals with
  | nil =>
    intro origin count partitioned
    cases count with
    | zero => simp [tiles]
    | succ count => simp [List.range'_succ] at partitioned
  | cons line rest ih =>
    intro origin count partitioned
    have wide := nonempty line List.mem_cons_self
    rw [List.flatMap_cons, span] at partitioned
    have length := congrArg List.length partitioned
    rw [List.length_append, List.length_range', List.length_range'] at length
    have split : List.range' origin count =
        List.range' origin (line.2 - line.1) ++ List.range' (origin + (line.2 - line.1)) (count - (line.2 - line.1)) := by
      rw [List.range'_append_1, show line.2 - line.1 + (count - (line.2 - line.1)) = count by omega]
    rw [split] at partitioned
    obtain ⟨heads, tails⟩ := List.append_inj partitioned (by simp)
    have start : line.1 = origin := by
      obtain ⟨k, hk⟩ : ∃ k, line.2 - line.1 = k + 1 := ⟨line.2 - line.1 - 1, by omega⟩
      rw [hk, List.range'_succ, List.range'_succ] at heads
      exact (List.cons.inj heads).1
    subst start
    have rest_tile := ih (fun other held => nonempty other (List.mem_cons_of_mem _ held)) line.2
      (count - (line.2 - line.1)) (by rw [tails, Nat.add_sub_cancel' (Nat.le_of_lt wide)])
    simp only [tiles, beq_self_eq_true, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq]
    refine ⟨Nat.le_of_lt wide, ?_⟩
    rw [show line.1 + count = line.2 + (count - (line.2 - line.1)) by omega]
    exact rest_tile

/-- The lines of a break sequence that starts at `origin`, ends at `finish` and never goes back tile from `origin` to `finish`. -/
private theorem lines_tile (breaks : List Nat) (origin finish : Nat) (first : breaks.head? = some origin)
    (last : breaks.getLast? = some finish) (sorted : breaks.Pairwise (· ≤ ·)) :
    tiles origin (lines breaks) finish = true := by
  induction breaks generalizing origin with
  | nil => simp at first
  | cons a rest ih =>
    simp only [List.head?_cons, Option.some.injEq] at first
    subst first
    cases rest with
    | nil =>
      simp only [List.getLast?_singleton, Option.some.injEq] at last
      simp [lines, tiles, last]
    | cons b rest =>
      rw [List.pairwise_cons] at sorted
      rw [lines_cons_cons]
      simp only [tiles, beq_self_eq_true, Bool.true_and, Bool.and_eq_true, decide_eq_true_eq]
      exact ⟨sorted.1 b List.mem_cons_self, ih b rfl (by simpa [List.getLast?_cons_cons] using last) sorted.2⟩

/-- Intervals that tile from `0` to `n` hold, in order, every number below `n`, each once. -/
theorem tiles_partition (n : Nat) (intervals : List (Nat × Nat)) (tiled : tiles 0 intervals n = true) :
    intervals.flatMap span = List.range n := by
  rw [List.range_eq_range', (tiles_spans intervals 0 n tiled).1, Nat.sub_zero]

/-- Intervals that are not empty and hold, in order, every number below `n`, each once, tile from `0` to `n`. -/
theorem partition_tiles (n : Nat) (intervals : List (Nat × Nat)) (nonempty : ∀ line ∈ intervals, line.1 < line.2)
    (partitioned : intervals.flatMap span = List.range n) : tiles 0 intervals n = true := by
  have tiled := spans_tile intervals nonempty 0 n (by rw [partitioned, List.range_eq_range'])
  rwa [Nat.zero_add] at tiled

/-- The lines of a break sequence from `0` to `n` that never goes back hold, in order, the clusters `0` to `n - 1`, each once. -/
theorem lines_partition_clusters (n : Nat) (breaks : List Nat) (first : breaks.head? = some 0)
    (last : breaks.getLast? = some n) (sorted : breaks.Pairwise (· ≤ ·)) :
    (lines breaks).flatMap span = List.range n :=
  tiles_partition n (lines breaks) (lines_tile breaks 0 n first last sorted)

/-- Every cluster of the paragraph is on a line of a break sequence from `0` to `n` that never goes back. -/
theorem lines_cover (n : Nat) (breaks : List Nat) (first : breaks.head? = some 0)
    (last : breaks.getLast? = some n) (sorted : breaks.Pairwise (· ≤ ·)) (c : Nat) (inside : c < n) :
    ∃ line ∈ lines breaks, c ∈ span line := by
  have held : c ∈ (lines breaks).flatMap span := by
    rw [lines_partition_clusters n breaks first last sorted]
    exact List.mem_range.mpr inside
  exact List.mem_flatMap.mp held

/-- The lines of a break sequence start at every break but the last and end at every break but the first, in order, so they are cut there and nowhere else. -/
theorem lines_separate_at_breaks (breaks : List Nat) :
    (lines breaks).map Prod.fst = breaks.dropLast ∧ (lines breaks).map Prod.snd = breaks.tail := by
  induction breaks with
  | nil => exact ⟨rfl, rfl⟩
  | cons a rest ih =>
    cases rest with
    | nil => exact ⟨rfl, rfl⟩
    | cons b rest =>
      rw [lines_cons_cons, List.map_cons, List.map_cons, ih.1, ih.2]
      exact ⟨rfl, rfl⟩

/-- Of a break sequence that never goes back, an earlier line ends where a later one starts or before. -/
theorem lines_ordered (breaks : List Nat) (sorted : breaks.Pairwise (· ≤ ·)) (i j : Nat)
    (hi : i < (lines breaks).length) (hj : j < (lines breaks).length) (before : i < j) :
    (lines breaks)[i].2 ≤ (lines breaks)[j].1 := by
  rw [lines_getElem breaks i hi, lines_getElem breaks j hj]
  have count := lines_length breaks
  by_cases next : i + 1 = j
  · subst next
    exact Nat.le_refl _
  · exact List.pairwise_iff_getElem.mp sorted (i + 1) j _ _ (by omega)

/-- Of a break sequence that never goes back, no cluster is on two lines. -/
theorem lines_disjoint (breaks : List Nat) (sorted : breaks.Pairwise (· ≤ ·)) (i j c : Nat)
    (hi : i < (lines breaks).length) (hj : j < (lines breaks).length) (ci : c ∈ span (lines breaks)[i])
    (cj : c ∈ span (lines breaks)[j]) : i = j := by
  rw [span, List.mem_range'_1] at ci cj
  rcases Nat.lt_trichotomy i j with before | same | after
  · have := lines_ordered breaks sorted i j hi hj before
    omega
  · exact same
  · have := lines_ordered breaks sorted j i hj hi after
    omega

/-- Of a break sequence that increases strictly, every line holds a cluster. -/
theorem lines_nonempty (breaks : List Nat) (increasing : breaks.Pairwise (· < ·)) (i : Nat)
    (hi : i < (lines breaks).length) : (lines breaks)[i].1 < (lines breaks)[i].2 := by
  rw [lines_getElem breaks i hi]
  exact List.pairwise_iff_getElem.mp increasing i (i + 1) _ _ (Nat.lt_succ_self i)

/-- The first `a + 1` clusters hold the bytes of the first `a` and then those of cluster `a`, which are none past the last cluster. -/
private theorem take_sum_succ (widths : List Nat) (a : Nat) :
    (widths.take (a + 1)).sum = (widths.take a).sum + widths[a]?.getD 0 := by
  rw [List.take_add_one, List.sum_append_nat]
  cases widths[a]? <;> simp

/-- The first `a + k` clusters hold at least as many bytes as the first `a`. -/
private theorem take_sum_grows (widths : List Nat) (a k : Nat) :
    (widths.take a).sum ≤ (widths.take (a + k)).sum := by
  induction k with
  | zero => exact Nat.le_refl _
  | succ k ih =>
    rw [← Nat.add_assoc, take_sum_succ]
    omega

/-- A break's byte offset never goes back as the break goes forwards. -/
private theorem take_sum_le (widths : List Nat) (a b : Nat) (forwards : a ≤ b) :
    (widths.take a).sum ≤ (widths.take b).sum := by
  have grows := take_sum_grows widths a (b - a)
  rwa [Nat.add_sub_cancel' forwards] at grows

/-- The `k` clusters from cluster `a` hold, one after another, the bytes from the first of cluster `a` to the last of cluster `a + k - 1`. -/
private theorem clusters_bytes (widths : List Nat) (k : Nat) :
    ∀ a, (List.range' a k).flatMap (fun c => span (byteRange widths (c, c + 1))) =
      List.range' (widths.take a).sum ((widths.take (a + k)).sum - (widths.take a).sum) := by
  induction k with
  | zero => intro a; simp
  | succ k ih =>
    intro a
    rw [List.range'_succ, List.flatMap_cons, ih (a + 1), span, byteRange]
    rw [range'_join (take_sum_grows widths a 1) (take_sum_grows widths (a + 1) k),
      show a + 1 + k = a + (k + 1) by omega]

/-- A run of clusters holds exactly the bytes of its clusters, one cluster after another, so no line divides a cluster's bytes with another. -/
theorem byteRange_clusters (widths : List Nat) (line : Nat × Nat) :
    span (byteRange widths line) = (span line).flatMap fun c => span (byteRange widths (c, c + 1)) := by
  rw [show span line = List.range' line.1 (line.2 - line.1) from rfl, clusters_bytes, span, byteRange]
  by_cases forwards : line.1 ≤ line.2
  · rw [Nat.add_sub_cancel' forwards]
  · have behind := take_sum_le widths line.2 line.1 (by omega)
    rw [show line.2 - line.1 = 0 by omega, Nat.add_zero, Nat.sub_self,
      show (widths.take line.2).sum - (widths.take line.1).sum = 0 by omega]

/-- The byte ranges of a break sequence's lines are the lines of its breaks' byte offsets. -/
private theorem lines_byteRange (widths breaks : List Nat) :
    (lines breaks).map (byteRange widths) = lines (breaks.map fun b => (widths.take b).sum) := by
  rw [lines, lines, ← List.map_tail, List.zip_map]
  rfl

/-- The byte ranges of the lines of a break sequence from `0` to `n` that never goes back satisfy the coverage invariant over a source of `n` clusters. -/
theorem lines_bytes_tile (n : Nat) (breaks : List Nat) (first : breaks.head? = some 0)
    (last : breaks.getLast? = some n) (sorted : breaks.Pairwise (· ≤ ·)) (widths : List Nat)
    (count : widths.length = n) : tiles 0 ((lines breaks).map (byteRange widths)) widths.sum = true := by
  rw [lines_byteRange]
  apply lines_tile
  · rw [List.head?_map, first]
    rfl
  · rw [List.getLast?_map, last, ← count, Option.map_some, List.take_length]
  · exact List.pairwise_map.mpr (sorted.imp fun forwards => take_sum_le widths _ _ forwards)

/-- The byte ranges of the lines of a break sequence from `0` to `n` that never goes back hold, in order, every byte of a source of `n` clusters, each once. -/
theorem lines_partition_bytes (n : Nat) (breaks : List Nat) (first : breaks.head? = some 0)
    (last : breaks.getLast? = some n) (sorted : breaks.Pairwise (· ≤ ·)) (widths : List Nat)
    (count : widths.length = n) :
    ((lines breaks).map (byteRange widths)).flatMap span = List.range widths.sum :=
  tiles_partition widths.sum _ (lines_bytes_tile n breaks first last sorted widths count)

/-- Of a break sequence that increases strictly to `n`, over `n` clusters each at least one byte long, every line holds a byte. -/
theorem lines_bytes_nonempty (n : Nat) (breaks : List Nat) (last : breaks.getLast? = some n)
    (increasing : breaks.Pairwise (· < ·)) (widths : List Nat) (count : widths.length = n)
    (positive : ∀ w ∈ widths, 0 < w) (i : Nat) (hi : i < (lines breaks).length) :
    (byteRange widths (lines breaks)[i]).1 < (byteRange widths (lines breaks)[i]).2 := by
  have size := lines_length breaks
  rw [lines_getElem breaks i hi, byteRange]
  dsimp only
  have step := List.pairwise_iff_getElem.mp increasing i (i + 1) (by omega) (by omega) (Nat.lt_succ_self i)
  have ends : breaks[breaks.length - 1]'(by omega) = n := by
    rw [List.getLast?_eq_getElem?, List.getElem?_eq_getElem (by omega)] at last
    exact Option.some.inj last
  have within : breaks[i + 1]'(by omega) ≤ n := by
    rw [← ends]
    by_cases final : i + 1 = breaks.length - 1
    · simp only [final, Nat.le_refl]
    · exact Nat.le_of_lt (List.pairwise_iff_getElem.mp increasing (i + 1) (breaks.length - 1) _ _ (by omega))
  have inside : breaks[i]'(by omega) < widths.length := by omega
  have grows := take_sum_succ widths breaks[i]
  rw [List.getElem?_eq_getElem inside, Option.getD_some] at grows
  have wide := positive _ (List.getElem_mem inside)
  have rest := take_sum_le widths (breaks[i] + 1) breaks[i + 1] step
  omega

/-- `lines_partition_clusters` applied to three clusters broken after the second, so the theorem is not vacuous. -/
private theorem lines_partition_clusters_witness : (lines [0, 2, 3]).flatMap span = List.range 3 :=
  lines_partition_clusters 3 [0, 2, 3] rfl rfl (by decide)

/-- `lines_cover` applied to the same paragraph and its last cluster, so the theorem is not vacuous. -/
private theorem lines_cover_witness : ∃ line ∈ lines [0, 2, 3], 2 ∈ span line :=
  lines_cover 3 [0, 2, 3] rfl rfl (by decide) 2 (by decide)

/-- `lines_disjoint` applied to the same paragraph, its second line twice, and the cluster that line holds, so the theorem is not vacuous. -/
private theorem lines_disjoint_witness : 1 = 1 :=
  lines_disjoint [0, 2, 3] (by decide) 1 1 2 (by decide) (by decide) (by decide) (by decide)

/-- `lines_ordered` applied to the same paragraph and its two lines, so the theorem is not vacuous. -/
private theorem lines_ordered_witness :
    ((lines [0, 2, 3])[0]'(by decide)).2 ≤ ((lines [0, 2, 3])[1]'(by decide)).1 :=
  lines_ordered [0, 2, 3] (by decide) 0 1 (by decide) (by decide) (by decide)

/-- `lines_nonempty` applied to the same paragraph and its second line, so the theorem is not vacuous. -/
private theorem lines_nonempty_witness : ((lines [0, 2, 3])[1]'(by decide)).1 < ((lines [0, 2, 3])[1]'(by decide)).2 :=
  lines_nonempty [0, 2, 3] (by decide) 1 (by decide)

/-- `lines_separate_at_breaks` applied to the same paragraph's breaks, so the theorem is not vacuous. -/
private theorem lines_separate_at_breaks_witness :
    (lines [0, 2, 3]).map Prod.fst = [0, 2, 3].dropLast ∧ (lines [0, 2, 3]).map Prod.snd = [0, 2, 3].tail :=
  lines_separate_at_breaks [0, 2, 3]

/-- `lines_partition_bytes` applied to the same paragraph, its clusters three, one and three bytes long, so the theorem is not vacuous. -/
private theorem lines_partition_bytes_witness :
    ((lines [0, 2, 3]).map (byteRange [3, 1, 3])).flatMap span = List.range [3, 1, 3].sum :=
  lines_partition_bytes 3 [0, 2, 3] rfl rfl (by decide) [3, 1, 3] rfl

/-- `lines_bytes_nonempty` applied to the same paragraph, the same widths, and its first line, so the theorem is not vacuous. -/
private theorem lines_bytes_nonempty_witness :
    (byteRange [3, 1, 3] ((lines [0, 2, 3])[0]'(by decide))).1 <
      (byteRange [3, 1, 3] ((lines [0, 2, 3])[0]'(by decide))).2 :=
  lines_bytes_nonempty 3 [0, 2, 3] rfl (by decide) [3, 1, 3] rfl (by decide) 0 (by decide)

/-- `byteRange_clusters` applied to the same widths and the first line, so the theorem is not vacuous. -/
private theorem byteRange_clusters_witness :
    span (byteRange [3, 1, 3] (0, 2)) = (span (0, 2)).flatMap fun c => span (byteRange [3, 1, 3] (c, c + 1)) :=
  byteRange_clusters [3, 1, 3] (0, 2)

/-- `lines_bytes_tile` applied to the same paragraph and the same widths, so the theorem is not vacuous. -/
private theorem lines_bytes_tile_witness :
    tiles 0 ((lines [0, 2, 3]).map (byteRange [3, 1, 3])) [3, 1, 3].sum = true :=
  lines_bytes_tile 3 [0, 2, 3] rfl rfl (by decide) [3, 1, 3] rfl

/-- `tiles_partition` applied to the same paragraph's two lines as byte ranges over its seven bytes, so the theorem is not vacuous. -/
private theorem tiles_partition_witness : [(0, 4), (4, 7)].flatMap span = List.range 7 :=
  tiles_partition 7 [(0, 4), (4, 7)] (by decide)

/-- `partition_tiles` applied to the same two byte ranges, so the theorem is not vacuous. -/
private theorem partition_tiles_witness : tiles 0 [(0, 4), (4, 7)] 7 = true :=
  partition_tiles 7 [(0, 4), (4, 7)] (by decide) (by decide)

end Jlreq.Partition
