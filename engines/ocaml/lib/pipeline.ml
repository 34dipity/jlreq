(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

(** Composition: a validated paragraph in, a layout out.

    The order of operations is the one JLReq describes, and the one the Rust implementation observes, because the two have to agree bit for bit:

    + choose the line breaks over the {i whole} paragraph, not greedily;
    + measure each chosen line, classify each adjacency, and take Table 1's space;
    + reduce the line where it is too wide (Table 3, 4 or 5), by priority stage;
    + open a justified line that is too narrow (Table 6), by priority stage;
    + place each cluster at a cursor, and shift the whole line for alignment;
    + report a cluster whose frame has no room for its space, an overfull line and a widow.

    {1 What the search costs}

    JLReq says every line but the last is made the line length and a loose line is only a matter of texture, and says nothing about how to weigh one arrangement of a paragraph against another.
    The weighing is therefore a published reading, docs/decisions/line-break-cost.md, which states it as integer arithmetic, and {!line_cost} restates that page term for term.
    A line costs a pair: how far it runs past the measure, in the paragraph's own unit and unscaled, and everything else -- the square of its shortfall counted in parts, 720 to the paragraph's em, a hundred times over on a line that is not the last and two hundred times under [even-texture], and the discretionary, warichu, formula and widow charges.
    Two arrangements compare by the first before the second, so no looseness and no charge ever buys an overrun.
    Every constant is the page's, and the page is where to look when two engines choose different break points.

    Starts are tried from the head upward and a kept cost is replaced only by a strictly smaller one, so the {i earliest} start that reaches a given break at the least cost wins: a later candidate never displaces an equal one.
    That is the page's tie rule, which compares the start's candidate number after the two components.

    {1 Advance and cursor are not the same number}

    A placement's [advance] is what the cluster contributes before the line is adjusted -- its shaped advance plus Table 1's space after it.
    The cursor also carries the adjustment applied at that boundary, negative where the line was reduced and positive where it was opened up.
    On a line that fits, the two walks agree; on an adjusted line the placements sit closer together or further apart than their advances say.
    That is observable, and it is written down nowhere else. *)

open Model

let ( +| ) = Num.sadd
let ( -| ) = Num.ssub
let ( *| ) = Num.smul
let i64 = Int64.of_int
let lt (left : int64) (right : int64) : bool = Int64.compare left right < 0
let le (left : int64) (right : int64) : bool = Int64.compare left right <= 0
let min64 (left : int64) (right : int64) : int64 = if lt left right then left else right


let cluster_range (paragraph : Paragraph.t) (ordinal : int) : int * int =
  let cluster = paragraph.Paragraph.text.clusters.(ordinal) in
  (cluster.first, cluster.last)

let cluster_at (paragraph : Paragraph.t) (ordinal : int) : Model.cluster option =
  let clusters = paragraph.Paragraph.text.clusters in
  if ordinal < 0 || ordinal >= Array.length clusters then None else Some clusters.(ordinal)

(** The cluster ordinals a construct covers, when one matching [matches] covers the cluster at [ordinal] entirely.
    A construct that covers only part of a cluster covers none of it. *)
let enclosing (paragraph : Paragraph.t) (ordinal : int) (matches : Construct.kind -> bool) :
    (int * int) option =
  match cluster_at paragraph ordinal with
  | None -> None
  | Some cluster ->
    let rec search index =
      if index >= Array.length paragraph.Paragraph.constructs then None
      else
        let construct = paragraph.Paragraph.constructs.(index) in
        let first, last = construct.Construct.range in
        if matches construct.Construct.kind && first <= cluster.first && cluster.last <= last then
          Some
            ( Paragraph.cluster_index_at_or_after paragraph first,
              Paragraph.cluster_index_at_or_after paragraph last )
        else search (index + 1)
    in
    search 0

(** Whether two adjacent clusters are set in the same inline layout context.

    A role stated on text inside a stacked construct describes that construct's own subline or run.
    It does not describe the outer line beside the construct. *)
let shares_inline_layout_context (paragraph : Paragraph.t) (left : int) (right : int) : bool =
  match (cluster_at paragraph left, cluster_at paragraph right) with
  | Some left, Some right ->
    Array.for_all
      (fun (construct : Construct.t) ->
        let stacked =
          match construct.Construct.kind with
          | Construct.Warichu | Construct.Furiwake _ -> true
          | Construct.Tate_chu_yoko -> paragraph.Paragraph.writing_mode = Model.Vertical_rl
          | Construct.Ruby _ | Construct.Formula | Construct.Emphasis_dots _
          | Construct.Jidori _ | Construct.Reference_mark _ | Construct.Script _ -> false
        in
        if not stacked then true
        else
          let first, last = construct.Construct.range in
          let inside cluster = first <= cluster.Model.first && cluster.Model.last <= last in
          inside left = inside right)
      paragraph.Paragraph.constructs
  | _ -> false

(** The cluster ordinals of the tate-chu-yoko run [ordinal] is a member of.

    Horizontal composition has none: §3.2.5 is a rule about setting a horizontal string inside a vertical line, and a paragraph that is already horizontal has nothing to turn.
    A tate-chu-yoko construct in a horizontal paragraph therefore leaves its characters entirely alone -- their class, their orientation and their spacing are what they would have been without it. *)
let tate_chu_yoko_range (paragraph : Paragraph.t) (ordinal : int) : (int * int) option =
  if paragraph.Paragraph.writing_mode <> Vertical_rl then None
  else
    enclosing paragraph ordinal (function
      | Construct.Tate_chu_yoko -> true
      | Construct.Ruby _ | Construct.Warichu | Construct.Formula | Construct.Emphasis_dots _
      | Construct.Furiwake _ | Construct.Jidori _ | Construct.Reference_mark _
      | Construct.Script _ -> false)

let formula_range (paragraph : Paragraph.t) (ordinal : int) : (int * int) option =
  enclosing paragraph ordinal (function
    | Construct.Formula -> true
    | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu
    | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _
    | Construct.Reference_mark _ | Construct.Script _ -> false)

(** Whether the boundary after [ordinal] falls {i inside} one tate-chu-yoko run.

    §C.2 note 13 and §E.2 note 12 are the same sentence about two different tables:
    two characters in tate-chu-yoko (cl-30) belonging to the same run are one thing on the line, so no line break falls between them and no space is opened between them, and the [(cl-30, cl-30)] cell each table states applies only where the two belong to {i different} runs. *)
let is_internal_tate_chu_yoko_boundary (paragraph : Paragraph.t) (ordinal : int) : bool =
  match tate_chu_yoko_range paragraph ordinal with
  | Some (_, last) -> ordinal + 1 < last
  | None -> false

(** How wide the run's members set, taken left to right and solid (§3.2.5).

    This is the run's extent {i across} the line rather than along it: the string is set horizontally, and only then is the whole of it placed on the vertical line.
    Each member contributes its own shaped advance, because "solid" is exactly the statement that nothing is added between them. *)
let tate_chu_yoko_run_width (paragraph : Paragraph.t) ~(first : int) ~(last : int) : int =
  let total = ref 0 in
  for member = first to last - 1 do
    match cluster_at paragraph member with
    | Some cluster -> total := Num.i32_add !total cluster.advance
    | None -> ()
  done;
  !total

(** Where the run's member at [ordinal] sits across the line, measured from the line's own block origin.

    §3.2.5: "set from left to right using solid setting, then align the whole string to the center of the vertical line".
    The line is [extent] deep, the string is as wide as its members' advances come to, and what the string does not fill is split between the two sides -- half taken toward zero, so a surplus that does not divide leans by one unit toward the line's own origin.

    The string used to be centered on the block origin itself, which is the line's edge rather than its middle, and that put the run half an extent out of place wherever the line was deeper than the string.
    See docs/adr/0030.

    In vertical composition a placement names its box's far edge along the block axis, so a member's coordinate is one of its own advances past the edge it is laid from; in horizontal composition it names the near edge and is that edge. *)
let tate_chu_yoko_member_offset (paragraph : Paragraph.t) (ordinal : int) ~(first : int)
    ~(last : int) ~(extent : int) : int =
  let preceding = ref 0 in
  for member = first to ordinal - 1 do
    match cluster_at paragraph member with
    | Some cluster -> preceding := Num.i32_add !preceding cluster.advance
    | None -> ()
  done;
  let across = tate_chu_yoko_run_width paragraph ~first ~last in
  let surplus = Num.i32_sub extent across / 2 in
  let edge =
    match paragraph.Paragraph.writing_mode with
    | Model.Horizontal_tb -> surplus
    | Model.Vertical_rl -> Num.i32_add (Num.i32_sub 0 extent) surplus
  in
  let own =
    match paragraph.Paragraph.writing_mode with
    | Model.Horizontal_tb -> 0
    | Model.Vertical_rl -> (
      match cluster_at paragraph ordinal with Some cluster -> cluster.advance | None -> 0)
  in
  Num.i32_add (Num.i32_add edge !preceding) own

let is_internal_jidori_boundary (paragraph : Paragraph.t) (ordinal : int) : bool =
  match cluster_at paragraph ordinal with
  | None -> false
  | Some cluster ->
    Array.exists
      (fun (construct : Construct.t) ->
        match construct.Construct.kind with
        | Construct.Jidori _ ->
          let first, last = construct.Construct.range in
          first < cluster.last && cluster.last < last
        | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
        | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Reference_mark _
        | Construct.Script _ -> false)
      paragraph.Paragraph.constructs

let is_internal_furiwake_offset (paragraph : Paragraph.t) (offset : int) : bool =
  Array.exists
    (fun (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Furiwake _ ->
        let first, last = construct.Construct.range in
        first < offset && offset < last
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Jidori _ | Construct.Reference_mark _
      | Construct.Script _ -> false)
    paragraph.Paragraph.constructs

(** Whether the boundary after [ordinal] falls inside a warichu or a furiwake.

    Both structures take the line off the line: their text is set on sublines of their own, and §3.8.3's and §3.8.4's ladders are about the spacing of the line they interrupt.
    A boundary with one cluster inside such a structure and the next outside it is not one of these -- that boundary is on the line, and it is where a justified line carrying a warichu opens up. *)
let is_internal_stacked_boundary (paragraph : Paragraph.t) (ordinal : int) : bool =
  match cluster_at paragraph ordinal with
  | None -> false
  | Some cluster ->
    Array.exists
      (fun (construct : Construct.t) ->
        match construct.Construct.kind with
        | Construct.Warichu | Construct.Furiwake _ ->
          let first, last = construct.Construct.range in
          first < cluster.last && cluster.last < last
        | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Formula
        | Construct.Emphasis_dots _ | Construct.Jidori _ | Construct.Reference_mark _
        | Construct.Script _ -> false)
      paragraph.Paragraph.constructs

(** Whether the boundary after [ordinal] falls inside one ornamented character complex.

    §B.2 note 9 and §E.2 note 5 are the same sentence about two different tables: the quarter em Table 6 states at [(cl-21, cl-21)] belongs to two characters of {i different} complexes, and two characters of one complex are set by §3.7.1's own method and never opened up.
    §3.7.1 says the second half again in its own words -- "it is prohibited to use inter-character spacing within an ornamented character complex (cl-21) sequence for line adjustment".

    A [script] construct is one complex and a [reference-mark] is read the same way.
    An emphasis run is not: §3.3.9 attaches a mark to each base character on its own,
    so two of them are two complexes and the boundary between them opens. *)
let is_internal_ornamented_boundary (paragraph : Paragraph.t) (ordinal : int) : bool =
  match cluster_at paragraph ordinal with
  | None -> false
  | Some cluster ->
    Array.exists
      (fun (construct : Construct.t) ->
        match construct.Construct.kind with
        | Construct.Script _ | Construct.Reference_mark _ ->
          let first, last = construct.Construct.range in
          first < cluster.last && cluster.last < last
        | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
        | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _ -> false)
      paragraph.Paragraph.constructs

(** One run of one ruby construct, as ordinals rather than as the byte ranges the protocol carries.

    The run is the unit every rule about ruby is stated in: §3.3.5 sets one against its own base character, §3.3.6 sets one against a whole word, §B.2 note 10 and §C.2 note 7 ask whether two characters belong to the same one, and §3.3.7's first paragraph says that a jukugo compound whose every run is short enough is set as though each run were a mono ruby of its own.

    [rr_text] is the construct's whole annotation and not the run's slice of it,
    because the two ends of a run are annotation {i clusters} and the sizes and the frames that decide their geometry live on the shaped text they came from. *)
type ruby_run = {
  rr_construct : int;  (** The construct's ordinal, which the attachment carries. *)
  rr_ordinal : int;  (** The run's index inside its own construct. *)
  rr_kind : Construct.ruby_kind;
  rr_text : Model.shaped_text;
  rr_base_first : int;
  rr_base_last : int;  (** One past the last base cluster's ordinal. *)
  rr_ann_first : int;
  rr_ann_last : int;  (** One past the last annotation cluster's index. *)
}

(** The first annotation cluster whose range starts at or after [offset].
    The same conversion {!Paragraph.cluster_index_at_or_after} does for the paragraph, on the annotation's own coordinate system. *)
let annotation_index_at_or_after (text : Model.shaped_text) (offset : int) : int =
  let count = Array.length text.clusters in
  let rec search index =
    if index >= count then count
    else if text.clusters.(index).first >= offset then index
    else search (index + 1)
  in
  search 0

(** Every ruby run of the paragraph, in construct order and then in run order. *)
let ruby_runs (paragraph : Paragraph.t) : ruby_run list =
  let out = ref [] in
  Array.iteri
    (fun construct_ordinal (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Ruby { ruby_kind; annotation; runs } ->
        List.iteri
          (fun index (run : Construct.ruby_run) ->
            let base_first, base_last = run.Construct.run_base in
            let ann_first, ann_last = run.Construct.run_annotation in
            out :=
              {
                rr_construct = construct_ordinal;
                rr_ordinal = index;
                rr_kind = ruby_kind;
                rr_text = annotation;
                rr_base_first = Paragraph.cluster_index_at_or_after paragraph base_first;
                rr_base_last = Paragraph.cluster_index_at_or_after paragraph base_last;
                rr_ann_first = annotation_index_at_or_after annotation ann_first;
                rr_ann_last = annotation_index_at_or_after annotation ann_last;
              }
              :: !out)
          runs
      | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _
      | Construct.Reference_mark _ | Construct.Script _ -> ())
    paragraph.Paragraph.constructs;
  List.rev !out

let ruby_run_at (runs : ruby_run list) (ordinal : int) : ruby_run option =
  List.find_opt (fun run -> run.rr_base_first <= ordinal && ordinal < run.rr_base_last) runs

(** §E.2 notes 6 and 7: the quarter em Table 6 states at [(cl-22, cl-22)] and [(cl-23, cl-23)] belongs to two characters of {i different} complexes, and the two notes draw the complex boundary in different places.

    Note 6's complex is the run: two mono-ruby base characters of one construct are two base character groups and the boundary between them opens.
    Note 7's complex is the compound: §3.3.7's own last sentence says that base characters carrying jukugo ruby are not subject to inter-character spacing expansion, so the boundary between two runs of one compound stays shut and only the boundary between two compounds opens. *)
let ruby_expansion_is_withdrawn (paragraph : Paragraph.t) (ordinal : int) : bool =
  let runs = ruby_runs paragraph in
  match (ruby_run_at runs ordinal, ruby_run_at runs (ordinal + 1)) with
  | Some before, Some after ->
    before.rr_construct = after.rr_construct
    && (before.rr_kind = Construct.Jukugo
       || after.rr_kind = Construct.Jukugo
       || before.rr_ordinal = after.rr_ordinal)
  | _ -> false


let single_scalar (paragraph : Paragraph.t) (cluster : Model.cluster) : int option =
  Model.single_scalar paragraph.Paragraph.text cluster

let piece_of (paragraph : Paragraph.t) (cluster : Model.cluster) : string =
  Model.cluster_piece paragraph.Paragraph.text cluster

let size_of (paragraph : Paragraph.t) (cluster : Model.cluster) : Model.size =
  Model.cluster_size paragraph.Paragraph.text cluster

let frame_of (paragraph : Paragraph.t) (cluster : Model.cluster) : Model.frame =
  Model.cluster_frame paragraph.Paragraph.text cluster

(** The class of the cluster at [ordinal].

    A structure decides first: a tate-chu-yoko member is cl-30 whatever it holds,
    and a ruby base, an ornamented complex or a reference mark's characters take the class §3.9.2 gives that structure.
    Only a cluster in no structure is classified from its own text. *)
let class_of_cluster (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) : int =
  if tate_chu_yoko_range paragraph ordinal <> None then 30
  else
    let cluster = paragraph.Paragraph.text.clusters.(ordinal) in
    match
      Construct.structural_class paragraph.Paragraph.constructs (cluster.first, cluster.last)
    with
    | Some klass -> klass
    | None ->
      Spec.class_of ~piece:(piece_of paragraph cluster) ~frame:(frame_of paragraph cluster)
        ~role:cluster.role ~writing_mode:paragraph.Paragraph.writing_mode
        ~unlisted_is_ideographic:(Style.unlisted_code_point style = "ideographic")
        ~highest_ambiguous_class:(Style.ambiguous_context style = "highest-class")
        ~grouped_numeral_requires_role:(Style.grouped_numeral_qualification style = "by-role")

(** What §3.1.2 says is already inside a full-em advance of one of the five classes it names, as a (before, after) pair of weights.

    > The character advance of commas (cl-07), full stops (cl-06), opening brackets
    > (cl-01), closing brackets (cl-02) and middle dots (cl-05) is half-width (half em).
    > But when those punctuation marks are placed side-by-side with ideographic (cl-19),
    > hiragana (cl-15), or katakana (cl-16) characters, in principle, a given amount of
    > spacing will be inserted before or after the symbols, which makes them appear as if
    > they were intrinsically full-width.

    And the section's own next four sentences say which side: after a comma, after a full stop and after a closing bracket; before an opening bracket; before AND after a middle dot.
    A caller declaring the ideographic frame has supplied the appearance rather than the character, so the composer takes the space back out and the boundary spends it explicitly, exactly once (docs/adr/0017-normalized-line-geometry.md). *)
let full_em_trim_weights (klass : int) (frame : Model.frame) : (int * int) option =
  match frame with
  | Model.Full_em -> (
    match klass with
    | 1 -> Some (1, 0)
    | 2 | 6 | 7 -> Some (0, 1)
    | 5 -> Some (1, 1)
    | _ -> None)
  | Model.Half_em | Model.Proportional -> None

(** The cluster at [ordinal] with {!full_em_trim_weights}'s pair for it, where its frame says its advance holds §3.1.2's space: its class is one of the five, and its frame, its own or the paragraph's, is the full-em frame.

    The class is read under the default policy, which is what the advance path can see: all five are literal Appendix A listings, so none of the three classification policies moves them.
    A class a construct gives a character of its own is none of the five. *)
let frame_space_weights (paragraph : Paragraph.t) (ordinal : int) :
    (Model.cluster * (int * int)) option =
  match cluster_at paragraph ordinal with
  | None -> None
  | Some cluster ->
    let klass = class_of_cluster paragraph (Style.default ()) ordinal in
    Option.map
      (fun weights -> (cluster, weights))
      (full_em_trim_weights klass (frame_of paragraph cluster))

(** What one cluster's own advance holds of §3.1.2's conditional space, before and after.

    The cluster keeps its half em, rounded up, and the surplus is split by the section's sides, a middle dot's odd unit after it (docs/decisions/integer-contract-edges.md). *)
let frame_trim (paragraph : Paragraph.t) (ordinal : int) : int * int =
  match frame_space_weights paragraph ordinal with
  | None -> (0, 0)
  | Some (cluster, (before, after)) ->
    let intrinsic = Model.half_inline_size paragraph.Paragraph.text cluster in
    let surplus = Num.i32_sub cluster.advance intrinsic in
    if surplus <= 0 then (0, 0)
    else begin
      let weight = before + after in
      let each = surplus / weight in
      let leading = each * before in
      (leading, Num.i32_sub surplus leading)
    end

(** Whether the cluster at [ordinal] declares a frame whose space its advance has no room for: {!frame_space_weights} names it, and its advance is at most its half em, rounded up, so {!frame_trim} takes nothing from it.

    The cluster keeps its whole advance, and the layout reports it as [layout.frame-contradicts-advance] (docs/decisions/frame-normalization.md, "A frame with no room for its space"). *)
let frame_contradicts_advance (paragraph : Paragraph.t) (ordinal : int) : bool =
  match frame_space_weights paragraph ordinal with
  | None -> false
  | Some (cluster, _) -> cluster.advance <= Model.half_inline_size paragraph.Paragraph.text cluster

let frame_trim_total (paragraph : Paragraph.t) (ordinal : int) : int =
  let before, after = frame_trim paragraph ordinal in
  before + after

let space = 0x0020
let tab = 0x0009
let ideographic_space = 0x3000
let ideographic_comma = 0x3001
let katakana_middle_dot = 0x30FB
let iteration_mark = 0x3005
let em_dash = 0x2014
let horizontal_ellipsis = 0x2026
let two_dot_leader = 0x2025
let kana_repeat_upper = 0x3033
let kana_repeat_voiced_upper = 0x3034
let kana_repeat_lower = 0x3035
let percent_sign = 0x0025
let fullwidth_percent_sign = 0xFF05

(** U+FF65 HALFWIDTH KATAKANA MIDDLE DOT, the Narrow form the classification reads as U+30FB. *)
let halfwidth_katakana_middle_dot = 0xFF65

let is_opening_bracket scalar = Spec.single_has_class scalar Spec.opening_bracket
let is_closing_bracket scalar = Spec.single_has_class scalar Spec.closing_bracket
let is_full_stop scalar = Spec.single_has_class scalar Spec.full_stop
let is_comma scalar = Spec.single_has_class scalar Spec.comma
let is_middle_dot scalar = Spec.single_has_class scalar Spec.middle_dot

let scalar_satisfies (paragraph : Paragraph.t) (cluster : Model.cluster) (predicate : int -> bool)
    : bool =
  match single_scalar paragraph cluster with Some scalar -> predicate scalar | None -> false

(** Whether an occurrence of a punctuation mark is set solid because of the role the caller gave it.

    §B.2 note 12: a katakana middle dot used {i as} a unit symbol takes no space on either side.
    §3.1.3: the same mark used as a decimal point, and an ideographic comma used as a digit group separator, take none in vertical composition.
    A warichu's own brackets sit solid against the note's text. *)
let contextual_punctuation_is_solid (paragraph : Paragraph.t) (cluster : Model.cluster)
    (scalar : int) : bool =
  match cluster.role with
  | Some Warichu_bracket -> is_opening_bracket scalar || is_closing_bracket scalar
  | Some Decimal_point ->
    scalar = katakana_middle_dot && paragraph.Paragraph.writing_mode = Vertical_rl
  | Some Digit_group_separator ->
    scalar = ideographic_comma && paragraph.Paragraph.writing_mode = Vertical_rl
  | Some (Grouped_numeral | Unit_symbol | Formula) -> scalar = katakana_middle_dot
  | None | Some (Text | Sentence_medial | Sentence_terminator | Quantity_symbol) -> false

let is_solid (paragraph : Paragraph.t) (cluster : Model.cluster) : bool =
  scalar_satisfies paragraph cluster (contextual_punctuation_is_solid paragraph cluster)

let is_western_word_space (paragraph : Paragraph.t) (ordinal : int) : bool =
  match cluster_at paragraph ordinal with
  | None -> false
  | Some cluster ->
    String.equal (piece_of paragraph cluster) " "
    && frame_of paragraph cluster = Proportional
    && (cluster.role = None || cluster.role = Some Text)

(** {!Paragraph.is_math_token_cluster}, the one test for a math token, asked of a cluster of [paragraph]. *)
let is_math_token_cluster (paragraph : Paragraph.t) (cluster : Model.cluster) : bool =
  Paragraph.is_math_token_cluster paragraph.Paragraph.text cluster

let is_tab (paragraph : Paragraph.t) (cluster : Model.cluster) : bool =
  String.equal (piece_of paragraph cluster) "\t"

(** Whether the cluster at [ordinal] is a tab sign §3.6 has anything to say about.

    §3.6.3 corresponds the signs of a {i line} with the stops of that line, and three of the constructs do not set their text along the line at all.
    A warichu's and a furiwake's sublines run beside it and a tate-chu-yoko run runs across it; each is one position on the line however many characters it holds, so a coordinate inside one is not a position a stop could name.
    A sign there sets what it was shaped to set, takes no stop, and leaves the line's stops for the signs that are on the line.
    That holds of every character of such a structure, the first one included:
    what makes a sign a sign of the line is where its text is set, and the first character of a run is set in the run like every other.
    Written down nowhere; see README.md, where the reference engine's answer at the first character is recorded as a disagreement rather than followed. *)
let is_line_tab (paragraph : Paragraph.t) (ordinal : int) : bool =
  Paragraph.is_line_tab paragraph ordinal

(** §C.2 note 5's {i kinds} of inseparable character, as §C.3's very loose level enumerates them: each mark is its own kind, and the three code points of the vertical kana repeat mark are one kind between them (docs/decisions/inseparable-character-kind.md).
    Two occurrences of the same kind are read as one character, which is what §C.2 note 5 refuses to break and what §E.2 note 4 refuses to open.
    [spacing.inseparable_kind] is what a caller answers with.
    It is asked here rather than at each of the two sites so that 種類 means one thing in both: a library that read it one way for the expansion and another for the relaxation would be answering a question nobody asked. *)
let cl_08_same_kind (style : Style.t) (before : int option) (after : int option) : bool =
  match (before, after) with
  | Some left, Some right when left = right -> true
  | Some left, Some right ->
    let repeat scalar =
      scalar = kana_repeat_upper || scalar = kana_repeat_voiced_upper
      || scalar = kana_repeat_lower
    in
    String.equal (Style.inseparable_kind style) "mark-family" && repeat left && repeat right
  | _ -> false

(** The ten European numerals, read from the occurrence's own key rather than from a role the caller declares (docs/decisions/european-numeral-by-code-point.md).
    §C.2 note 11 and §E.2 note 10 both name them, and both read them here. *)
let is_european_numeral (scalar : int option) : bool =
  match scalar with Some scalar -> scalar >= 0x30 && scalar <= 0x39 | None -> false


(** §3.7.4's spacing inside and around a formula, or [None] where no formula is involved in this boundary. *)
let formula_boundary_space_after (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) :
    int option =
  let current_formula = formula_range paragraph ordinal in
  let following_formula = formula_range paragraph (ordinal + 1) in
  if current_formula = None && following_formula = None then None
  else
    match (cluster_at paragraph ordinal, cluster_at paragraph (ordinal + 1)) with
    | Some current, Some following ->
      let count = Array.length paragraph.Paragraph.text.clusters in
      let endpoint_needs_quarter cluster =
        (not (is_math_token_cluster paragraph cluster))
        && (frame_of paragraph cluster = Proportional || cluster.role = Some Grouped_numeral)
      in
      let japanese_neighbor cluster =
        if frame_of paragraph cluster = Proportional then false
        else
          scalar_satisfies paragraph cluster (fun scalar ->
              scalar <> space && scalar <> tab && scalar <> ideographic_space
              && (not (is_opening_bracket scalar))
              && (not (is_closing_bracket scalar))
              && (not (is_full_stop scalar))
              && (not (is_comma scalar))
              && (not (is_middle_dot scalar))
              && not (Construct.is_math_token scalar))
      in
      let outer outside endpoint =
        if japanese_neighbor outside && endpoint_needs_quarter endpoint then
          Model.quarter_inline_size paragraph.Paragraph.text endpoint
        else 0
      in
      (match (current_formula, following_formula) with
      | Some current_range, Some following_range when current_range = following_range ->
        if fst current_range = 0 && snd current_range = count then begin
          let current_symbol =
            scalar_satisfies paragraph current Construct.is_math_symbol
          in
          let following_symbol =
            scalar_satisfies paragraph following Construct.is_math_symbol
          in
          let operand operand_ordinal cluster =
            (not (is_math_token_cluster paragraph cluster))
            && match class_of_cluster paragraph style operand_ordinal with
               | 21 | 24 | 27 -> true
               | _ -> false
          in
          if
            (current_symbol && operand (ordinal + 1) following)
            || (following_symbol && operand ordinal current)
          then
            Some
              (Model.quarter_inline_size paragraph.Paragraph.text
                 (if current_symbol then current else following))
          else Some 0
        end
        else Some 0
      | None, Some (first, _) when first = ordinal + 1 -> Some (outer current following)
      | Some (_, last), None when last = ordinal + 1 -> Some (outer following current)
      | _ -> Some 0)
    | _ -> None

(** §3.2.5's spacing beside a tate-chu-yoko run, as Table 1's two components, or [None] where no run stands on either side of the boundary.

    §3.2.5 states four amounts and nothing else.
    A run takes a half em after a comma (cl-07), after a closing bracket (cl-02) and after a full stop (cl-06); it takes a half em before an opening bracket (cl-01); and it is solid against everything else, hiragana, katakana and ideographic characters included.
    Table 1's cl-30 row and column state those four coordinates and six more -- a quarter em against a middle dot (cl-05) and against the four Western and ornamented classes, in both directions -- and §3.2.5's own Note says that the table is the complete statement.
    The reference implementation reads the prose as exhaustive and the Note as a pointer rather than a widening, and this engine matches it.
    The disagreement is between two sentences of JLReq and is settled by neither; see README.md, "Observable policies with no written source".

    Two characters of one run are solid because §3.2.5 sets the string solid, and two characters of {i different} runs are solid because Table 1 says so at [(cl-30, cl-30)] -- the one coordinate where the prose and the table already agree on nothing being added.

    The classes are the ones §3.9.2 gives the occurrences, so an opening bracket that is itself a run's first member is cl-30 and not cl-01: what a run stands against is the run, never the character the run happens to begin with. *)
let tate_chu_yoko_boundary_components (paragraph : Paragraph.t) (style : Style.t)
    (ordinal : int) : (int * int) option =
  let text = paragraph.Paragraph.text in
  let half_of_cluster cluster = Model.half_inline_size text cluster in
  match tate_chu_yoko_range paragraph ordinal with
  | Some (_, last) ->
    if ordinal + 1 <> last then Some (0, 0)
    else (
      match cluster_at paragraph (ordinal + 1) with
      | Some following when class_of_cluster paragraph style (ordinal + 1) = Spec.opening_bracket
        ->
        Some (0, half_of_cluster following)
      | _ -> Some (0, 0))
  | None -> (
    match (cluster_at paragraph ordinal, tate_chu_yoko_range paragraph (ordinal + 1)) with
    | Some current, Some (first, _) when first = ordinal + 1 ->
      let klass = class_of_cluster paragraph style ordinal in
      if klass = Spec.closing_bracket || klass = Spec.full_stop || klass = Spec.comma then
        Some (half_of_cluster current, 0)
      else Some (0, 0)
    | _ -> None)

let percent_class (style : Style.t) ~before ~after scalar =
  match (before, after, scalar) with
  | 24, 13, Some code
    when (code = percent_sign || code = fullwidth_percent_sign)
         && List.mem (Style.kinsoku_level style) [ "loose"; "very-loose" ] ->
    Spec.ideograph
  | _ -> after

(** Table 1's space at the boundary after [ordinal], with the answers §3.1.6 leaves open applied.

    Two of those answers are not in the matrix at all.
    A dividing punctuation mark the caller calls a sentence terminator takes a full em after it -- withdrawn entirely when a closing bracket follows, and withdrawn again when the ideographic space (cl-14) §3.1.6's own first Note names already stands there,
    because that character {i is} the em and not a second one beside it -- and one the caller calls sentence medial takes an optional quarter em on each side,
    added only where the matrix itself says nothing. *)
let ordinary_boundary_space_after (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) :
    int =
  match (cluster_at paragraph ordinal, cluster_at paragraph (ordinal + 1)) with
  | Some current, Some following ->
    let before = class_of_cluster paragraph style ordinal in
    let after = class_of_cluster paragraph style (ordinal + 1) in
    let after = percent_class style ~before ~after (single_scalar paragraph following) in
    let current_size = size_of paragraph current in
    let following_size = size_of paragraph following in
    if
      before = 4
      && current.role = Some Sentence_terminator
      && shares_inline_layout_context paragraph ordinal (ordinal + 1)
    then
      if after = Spec.closing_bracket || after = Spec.ideographic_space then 0
      else current_size.inline
    else begin
      let table =
        let jis_comma =
          before = Spec.comma && after = Spec.middle_dot
          && Style.reduction_table style = "table-4"
        in
        Spec.table_one_space ~before ~after ~before_size:current_size ~after_size:following_size
          ~before_solid:(jis_comma || is_solid paragraph current)
          ~after_solid:(is_solid paragraph following)
      in
      if
        (not (Spec.table_one_is_blank ~before ~after))
        || Style.sentence_medial_dividing_mark style <> "quarter-em"
      then table
      else
        let before_quarter =
          if before = 4 && current.role = Some Sentence_medial then
            Model.quarter_inline_size paragraph.Paragraph.text current
          else 0
        in
        let after_quarter =
          if after = 4 && following.role = Some Sentence_medial then
            Model.quarter_inline_size paragraph.Paragraph.text following
          else 0
        in
        Num.i32_add table (Num.i32_add before_quarter after_quarter)
    end
  | _ -> 0

(** The space at the boundary after [ordinal]: nothing beside a tab sign of the line, §3.2.5's amount where a tate-chu-yoko run is on one side, §3.7.4's where a formula is, and Table 1's otherwise.

    Appendix D may shrink only the amount this result actually places, while Appendix E remains a boundary opportunity and may open a solid coordinate (docs/decisions/tate-chu-yoko-spacing-sources.md). *)
let boundary_space_after (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) : int =
  if is_line_tab paragraph ordinal || is_line_tab paragraph (ordinal + 1) then 0
  else
    match tate_chu_yoko_boundary_components paragraph style ordinal with
    | Some (leading, trailing) -> Num.i32_add leading trailing
    | None -> (
      match formula_boundary_space_after paragraph style ordinal with
      | Some amount -> amount
      | None -> ordinary_boundary_space_after paragraph style ordinal)

(** The space Table 1 puts between the last cluster of a line and the line end.

    §B.2 notes 2 and 6 make two of those cells a question the style answers: the space after a closing bracket, and the space after a comma, are a half em by JLReq's preference and solid by the JIS reading.
    Answering solid removes the space rather than shrinking it. *)
let line_end_space_after (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) : int =
  match cluster_at paragraph ordinal with
  | None -> 0
  | Some cluster ->
    let klass = class_of_cluster paragraph style ordinal in
    if
      (klass = Spec.closing_bracket && Style.line_end_punctuation style = "solid")
      || (klass = Spec.middle_dot && Style.reduction_table style = "table-4")
      || (klass = Spec.comma && Style.line_end_full_stop_comma style = "jis")
    then 0
    else
      let size = size_of paragraph cluster in
      Spec.table_one_space ~before:klass ~after:0 ~before_size:size ~after_size:size
        ~before_solid:(is_solid paragraph cluster) ~after_solid:false


(** A cluster's own contribution to the line, before any spacing.

    A tate-chu-yoko run is one thing on the line, and takes up along the line what its tallest member is across one: the string inside it is set horizontally, so what the vertical line sees is that string's height.
    The whole of it is charged to the run's {i last} member and nothing to the members before, so that the cursor stands still while a run is placed and moves on once, past the run and past the space Table 1 puts after it -- which is stated at the run's last boundary and nowhere else.

    A math token inside a formula occupies its em rather than its shaped advance.
    Everything else is what the shaper measured. *)
let cluster_body_advance (paragraph : Paragraph.t) (ordinal : int) : int =
  match tate_chu_yoko_range paragraph ordinal with
  | Some (first, last) ->
    if ordinal + 1 <> last then 0
    else begin
      let widest = ref 0 in
      for member = first to last - 1 do
        match cluster_at paragraph member with
        | Some cluster ->
          let size = size_of paragraph cluster in
          if size.block > !widest then widest := size.block
        | None -> ()
      done;
      !widest
    end
  | None ->
    let cluster = paragraph.Paragraph.text.clusters.(ordinal) in
    if formula_range paragraph ordinal <> None && is_math_token_cluster paragraph cluster then
      (size_of paragraph cluster).inline
    else Num.i32_sub cluster.advance (frame_trim_total paragraph ordinal)

(** Whether [ordinal] is the character §3.1.6's own first Note names.

    "Many implementations use full-width ideographic space (cl-14) for the one em spacing to be appended after dividing punctuation marks (cl-04)."
    The Note says the character is used {i for} the em, so where it stands right after a sentence-final mark it {i is} that em: {!ordinary_boundary_space_after} adds no second one beside it, and a line head withdraws the character itself, which is §3.1.6's own line-end rule read through the same Note -- "do not carry over the one em space usually appended after the dividing punctuation marks to the line head of the next line; the line in this case should be set tentsuki". *)
let is_sentence_final_one_em (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) : bool =
  ordinal > 0
  && class_of_cluster paragraph style ordinal = Spec.ideographic_space
  && class_of_cluster paragraph style (ordinal - 1) = 4
  && shares_inline_layout_context paragraph (ordinal - 1) ordinal
  &&
  match cluster_at paragraph (ordinal - 1) with
  | Some mark -> mark.Model.role = Some Model.Sentence_terminator
  | None -> false

(** Whether the cluster at [ordinal] sets nothing when it is the first cluster of a line: a Western word space (§3.2.2) or the one em a sentence-final mark carries (§3.1.6).

    Either one takes no width at a line head, and neither does the Table 1 space after it, so the cluster after it stands at the line-head indent.
    docs/decisions/nothing-before-the-line-head.md reads the boundary between it and the next cluster as the line head itself rather than a space between two characters: neither ladder offers anything there, so no reduction sets the next cluster before the line's origin and no expansion indents a line §3.1.6 sets tentsuki.
    {!cluster_advance_in_run}, {!reduction_sites} and {!expansion_sites} all ask this, so the two clusters are named once.
    Anywhere but a line head the word space keeps its width and its sites, and the one em its width and the sites beside it. *)
let sets_nothing_at_line_head (paragraph : Paragraph.t) (style : Style.t) (ordinal : int) : bool =
  is_western_word_space paragraph ordinal || is_sentence_final_one_em paragraph style ordinal

(** A cluster's advance inside the run of clusters [first, last) sets it.

    Three things depend on where that run ends.
    A Western word space at either edge of one disappears entirely (§3.2.2), and so does the one em after a sentence-final mark at its head (§3.1.6, {!sets_nothing_at_line_head}).
    The cluster that ends one takes Table 1's line-end cell rather than the cell for its neighbor -- but only where the run {i is} the line: §3.4's warichu and §3.7.2's furiwake set their text on sublines of their own, and Table 1's line-end column is a statement about the measure's own edge rather than about every place a run of characters stops.
    Everything between takes the ordinary boundary space.

    A tate-chu-yoko member is not asked where the run ends at all.
    §3.2.5 makes the run one thing on the line, so what follows it is stated by §3.2.5 against the next character of the {i paragraph} -- the run keeps the half em it takes before an opening bracket even when the bracket is the first thing on the next line -- and Table 1's line-end column, which states nothing at cl-30 anyway, is not consulted. *)
let cluster_advance_in_run (paragraph : Paragraph.t) (style : Style.t) (ordinal : int)
    ~(first : int) ~(last : int) ~(is_line : bool) : int =
  if ordinal = first && sets_nothing_at_line_head paragraph style ordinal then 0
  else if is_western_word_space paragraph ordinal && ordinal + 1 = last then 0
  else if tate_chu_yoko_range paragraph ordinal <> None then
    Num.i32_add
      (cluster_body_advance paragraph ordinal)
      (boundary_space_after paragraph style ordinal)
  else if ordinal + 1 = last then
    Num.i32_add
      (cluster_body_advance paragraph ordinal)
      (if is_line then line_end_space_after paragraph style ordinal else 0)
  else
    Num.i32_add
      (cluster_body_advance paragraph ordinal)
      (boundary_space_after paragraph style ordinal)

(** How wide [first, last) sets, as a run of its own. *)
let run_extent (paragraph : Paragraph.t) (style : Style.t) ~(first : int) ~(last : int)
    ~(is_line : bool) : int =
  let total = ref 0 in
  for ordinal = first to last - 1 do
    total := Num.i32_add !total (cluster_advance_in_run paragraph style ordinal ~first ~last ~is_line)
  done;
  !total


(** A structure that sets its own text on several lines inside one line of the main text: §3.4's inline cutting note and §3.7.2's furiwake.

    The two are the same geometry with three answers changed.
    A warichu is always two sublines and the engine picks where to divide them (§3.4.2); a furiwake has as many as the caller declared and divides them where the caller said (§3.7.2).
    A warichu's sublines sit with no gap between them -- "the space between adjacent lines in an inline cutting note is zero" -- and a furiwake's take the gap the caller stated.
    And a warichu's own height is not the line's: "the line gap used to establish the kihon-hanmen should not be affected by the horizontal width of the inline cutting note area", while §3.7.2 requires the whole furiwake block to sit inside the kihon-hanmen and so makes its height the line's.

    Both are centered across the line: "the horizontal centers of the kihon-hanmen line and inline cutting note area are aligned", "the center line of the furiwake block should be aligned with the center line of the main text". *)
type stack = {
  stack_first : int;  (** The first cluster of the structure this line holds. *)
  stack_last : int;  (** One past the last. *)
  stack_body_first : int;  (** The first cluster set on a subline. *)
  stack_body_last : int;  (** One past the last. *)
  stack_sublines : (int * int) array;  (** Cluster ranges within the body, in order. *)
  stack_gap : int;  (** The space between two of them along the block axis. *)
  stack_in_extent : bool;  (** Whether the structure's height is the line's too. *)
}

let is_warichu_bracket (paragraph : Paragraph.t) (ordinal : int) : bool =
  match cluster_at paragraph ordinal with
  | Some cluster -> cluster.role = Some Model.Warichu_bracket
  | None -> false

(** The clusters of [construct] this line sets, with the brackets §3.4.2 wraps a warichu in left on the main line where they belong.

    "An inline cutting note ...
    is surrounded by LEFT PARENTHESIS and RIGHT PARENTHESIS characters that are double the size of the characters in the inline cutting note itself" -- they are as tall as the whole note and stand beside it rather than on either of its lines, which is exactly what a caller says by giving them the [warichu-bracket] role. *)
let stacked_body (paragraph : Paragraph.t) ~(line_start : int) ~(line_end : int)
    ~(trim_brackets : bool) ((first, last) : int * int) :
    ((int * int) * (int * int)) option =
  let outer_first = max line_start (Paragraph.cluster_index_at_or_after paragraph first) in
  let outer_last = min line_end (Paragraph.cluster_index_at_or_after paragraph last) in
  let low = ref outer_first and high = ref outer_last in
  if trim_brackets then begin
    while !low < !high && is_warichu_bracket paragraph !low do
      incr low
    done;
    while !high > !low && is_warichu_bracket paragraph (!high - 1) do
      decr high
    done
  end;
  if !high > !low then Some ((outer_first, outer_last), (!low, !high)) else None

(** The break opportunities the caller stated strictly inside [first, last), as cluster ordinals. *)
let stated_splits (paragraph : Paragraph.t) ~(first : int) ~(last : int) : int list =
  List.sort_uniq compare
    (List.filter_map
       (fun (opportunity : Paragraph.break_opportunity) ->
         let ordinal =
           Paragraph.cluster_index_at_or_after paragraph opportunity.Paragraph.offset
         in
         if ordinal > first && ordinal < last then Some ordinal else None)
       (Array.to_list paragraph.Paragraph.breaks))

(** Section 3.4.2 applies paragraph break rules before balancing the two lines.
    Prefer a second line no longer than the first and use the earliest tie. *)
let warichu_sublines (paragraph : Paragraph.t) (style : Style.t) ~(permitted : int -> bool)
    ~(first : int) ~(last : int) : (int * int) array =
  if last - first <= 1 then [| (first, last) |]
  else begin
    let stated = stated_splits paragraph ~first ~last in
    let candidates =
      if stated <> [] then stated
      else List.init (last - first - 1) (fun index -> first + index + 1)
    in
    let score split =
      let head = run_extent paragraph style ~first ~last:split ~is_line:false in
      let tail = run_extent paragraph style ~first:split ~last ~is_line:false in
      let offset = paragraph.Paragraph.text.clusters.(split).first in
      (not (permitted offset), tail > head, abs (head - tail))
    in
    let best =
      List.fold_left
        (fun best split ->
          let current = score split in
          match best with
          | Some (_, previous) when previous <= current -> best
          | _ -> Some (split, current))
        None candidates
    in
    match best with
    | Some (split, _) -> [| (first, split); (split, last) |]
    | None -> [| (first, last) |]
  end

(** §3.7.2's columns: "when there are line break marks in the furiwake-gyou, the line is broken in the indicated places".
    {!Paragraph.check_furiwake_splits} has already refused a request that states a number of them the column count does not match, so the marks are the division. *)
let furiwake_sublines (paragraph : Paragraph.t) ~(first : int) ~(last : int) : (int * int) array =
  let cuts = stated_splits paragraph ~first ~last in
  let edges = (first :: cuts) @ [ last ] in
  let rec pairs = function
    | left :: (right :: _ as rest) -> (left, right) :: pairs rest
    | _ -> []
  in
  Array.of_list (List.filter (fun (left, right) -> right > left) (pairs edges))

(** An outer warichu sets each character of a nested note or a single furiwake row.
    Process the enclosing note first even when the caller lists its content first. *)
let outer_rows (constructs : Construct.t array) : bool array =
  let selected = Array.make (Array.length constructs) false in
  let rows = ref [] in
  Array.iteri
    (fun index (one : Construct.t) ->
      match one.Construct.kind with
      | Construct.Warichu | Construct.Furiwake { columns = 1; _ } ->
        let note = one.Construct.kind = Construct.Warichu in
        rows := (one.Construct.range, note, index) :: !rows
      | Construct.Furiwake _ | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Jidori _ | Construct.Reference_mark _
      | Construct.Script _ -> ())
    constructs;
  let order ((a, b), note, _) ((c, d), other, _) =
    if a <> c then compare a c else if b <> d then compare d b else compare other note
  in
  let stop = ref 0 in
  List.iter
    (fun ((first, last), note, index) ->
      if first >= !stop then begin
        selected.(index) <- true;
        if note then stop := last
      end)
    (List.sort order !rows);
  selected

let line_stacks (paragraph : Paragraph.t) (style : Style.t) ~(permitted : int -> bool)
    ~(line_start : int) ~(line_end : int) : stack list =
  let selected = outer_rows paragraph.Paragraph.constructs in
  let out = ref [] in
  Array.iteri
    (fun index (construct : Construct.t) ->
      let add ~trim_brackets ~sublines ~gap ~in_extent =
        match stacked_body paragraph ~line_start ~line_end ~trim_brackets construct.Construct.range
        with
        | None -> ()
        | Some ((outer_first, outer_last), (first, last)) ->
          out :=
            {
              stack_first = outer_first;
              stack_last = outer_last;
              stack_body_first = first;
              stack_body_last = last;
              stack_sublines = sublines ~first ~last;
              stack_gap = gap;
              stack_in_extent = in_extent;
            }
            :: !out
      in
      match construct.Construct.kind with
      | Construct.Warichu ->
        if selected.(index) then
          add ~trim_brackets:true ~sublines:(warichu_sublines paragraph style ~permitted)
            ~gap:0 ~in_extent:false
      | Construct.Furiwake { columns; line_gap } ->
        if columns <> 1 || selected.(index) then
          add ~trim_brackets:false ~sublines:(furiwake_sublines paragraph) ~gap:line_gap
            ~in_extent:true
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Jidori _ | Construct.Reference_mark _
      | Construct.Script _ -> ())
    paragraph.Paragraph.constructs;
  List.rev !out

let stack_at (stacks : stack list) (ordinal : int) : stack option =
  List.find_opt (fun stack -> stack.stack_first <= ordinal && ordinal < stack.stack_last) stacks

(** The subline [ordinal] is set on, or [None] where it is on the line itself. *)
let subline_at (stacks : stack list) (ordinal : int) : (int * int) option =
  match stack_at stacks ordinal with
  | None -> None
  | Some stack ->
    Array.find_opt (fun (first, last) -> first <= ordinal && ordinal < last) stack.stack_sublines

(** A cluster's advance as {i this} line sets it: inside its own subline where a warichu or a furiwake put it, inside the structure where §3.4.2's brackets stand beside one rather than on it, and on the line otherwise.

    The bracket that ends a warichu is the structure's last character and not the line's, so what Table 1 states after it is the space between the {i structure} and what follows -- and that space stands after the block, which is why it is no part of the bracket's own advance. *)
let cluster_advance_on_line (paragraph : Paragraph.t) (style : Style.t) (ordinal : int)
    ~(stacks : stack list) ~(line_start : int) ~(line_end : int) : int =
  match subline_at stacks ordinal with
  | Some (first, last) -> cluster_advance_in_run paragraph style ordinal ~first ~last ~is_line:false
  | None -> (
    match stack_at stacks ordinal with
    | Some stack ->
      cluster_advance_in_run paragraph style ordinal ~first:stack.stack_first
        ~last:stack.stack_last ~is_line:false
    | None ->
      cluster_advance_in_run paragraph style ordinal ~first:line_start ~last:line_end ~is_line:true)

(** How much of the line a stacked structure takes along it: "the line length of the furiwake block is the line length of the longest furiwake-gyou" (§3.7.2), and the same for a warichu, whose two lines are as near the same length as they can be made anyway.

    [advances] is the line's own advances, indexed from [line_start], so that whatever else has been charged to a cluster by the time the line is placed is charged to the subline it sits on too. *)
let stack_width (advances : int array) ~(line_start : int) (stack : stack) : int =
  Array.fold_left
    (fun widest (first, last) ->
      let total = ref 0 in
      for ordinal = first to last - 1 do
        let local = ordinal - line_start in
        if local >= 0 && local < Array.length advances then
          total := Num.i32_add !total advances.(local)
      done;
      max widest !total)
    0 stack.stack_sublines

let subline_height (paragraph : Paragraph.t) ((first, last) : int * int) : int =
  let tallest = ref 0 in
  for ordinal = first to last - 1 do
    match cluster_at paragraph ordinal with
    | Some cluster ->
      let size = size_of paragraph cluster in
      if size.Model.block > !tallest then tallest := size.Model.block
    | None -> ()
  done;
  !tallest

(** How much a stacked structure takes across the line: its sublines' own heights and the gaps between them. *)
let stack_height (paragraph : Paragraph.t) (stack : stack) : int =
  let total = ref 0 in
  Array.iteri
    (fun index range ->
      if index > 0 then total := Num.i32_add !total stack.stack_gap;
      total := Num.i32_add !total (subline_height paragraph range))
    stack.stack_sublines;
  !total

(** Where each subline's own edge sits, measured from the line's block origin toward the side the next line is on.

    The structure is centered in [extent], the block extent of the LINE that holds it, which is what makes a warichu taller than the line overhang it equally on both sides (§3.4.2) and a furiwake with a gap sit symmetrically about the text (§3.7.2).

    It used to be centered in the paragraph's own em, which is the same answer only while the line is an em deep.
    A line is as deep as its deepest item, and where the two differed the structure was drawn half the surplus away from where it belongs -- onto the line beside it.
    See docs/adr/0030. *)
let stack_offsets (paragraph : Paragraph.t) ~(extent : int) (stack : stack) : int array =
  let count = Array.length stack.stack_sublines in
  let surplus = Num.i32_sub extent (stack_height paragraph stack) in
  let top = match paragraph.Paragraph.writing_mode with
    | Horizontal_tb -> surplus / 2
    | Vertical_rl -> Num.i32_sub surplus (surplus / 2)
  in
  let out = Array.make (max count 1) top in
  let cursor = ref top in
  Array.iteri
    (fun index range ->
      if index > 0 then
        cursor :=
          Num.i32_add !cursor
            (Num.i32_add (subline_height paragraph stack.stack_sublines.(index - 1)) stack.stack_gap);
      out.(index) <- !cursor;
      ignore range)
    stack.stack_sublines;
  out


type reduction_site = {
  site_boundary : int;  (** The boundary's index within the line. *)
  site_weight : int;  (** The em the amount was measured from. *)
  site_capacity : int;  (** How much may be taken away here. *)
  site_stage : int;  (** The priority stage §3.8.3 takes it at. *)
  site_discrete : bool;  (** [=] rather than [-]: all of it or none of it. *)
}

let push_site sites ~boundary ~weight ~capacity ~stage ~discrete =
  if capacity > 0 && stage <> 0 then
    sites :=
      {
        site_boundary = boundary;
        site_weight = weight;
        site_capacity = capacity;
        site_stage = stage;
        site_discrete = discrete;
      }
      :: !sites

(** The adjacencies §D's notes take out of the matrix and give their own ladders:
    two middle dots, and a full stop or comma before a middle dot.
    Each reduces its two halves separately, at a stage no single cell can express.
    Returns whether the adjacency was one of them. *)
let append_special_reduction_sites (table : string) ~(before : int) ~(after : int)
    ~(components : int * int) ~(weights : int * int) ~(boundary : int) sites : bool =
  let leading, trailing = components in
  let leading_weight, trailing_weight = weights in
  let push_leading floor stage =
    push_site sites ~boundary ~weight:leading_weight ~capacity:(Num.i32_sub leading floor) ~stage
      ~discrete:false
  in
  let push_trailing floor stage =
    push_site sites ~boundary ~weight:trailing_weight ~capacity:(Num.i32_sub trailing floor) ~stage
      ~discrete:false
  in
  match (before, after, table) with
  | 5, 5, "table-3" ->
    push_leading 0 4;
    push_trailing 0 4;
    true
  | 5, 5, "table-4" ->
    push_leading 0 2;
    push_trailing 0 2;
    true
  | (5 | 6), 5, "table-5" -> true
  | 6, 5, "table-3" ->
    push_trailing 0 4;
    true
  | (6 | 7), 5, "table-4" ->
    push_trailing 0 2;
    true
  | 7, 5, "table-3" ->
    push_leading 0 5;
    push_trailing 0 4;
    true
  | 7, 5, "table-5" ->
    push_leading (Model.quarter_of leading_weight) 3;
    true
  | _ -> false

let append_table_reduction_sites (paragraph : Paragraph.t) (style : Style.t) (ordinal : int)
    (boundary : int) sites : unit =
  match (cluster_at paragraph ordinal, cluster_at paragraph (ordinal + 1)) with
  | Some before_cluster, Some after_cluster -> (
    let before = class_of_cluster paragraph style ordinal in
    let after = class_of_cluster paragraph style (ordinal + 1) in
    let after = percent_class style ~before ~after (single_scalar paragraph after_cluster) in
    let before_size = size_of paragraph before_cluster in
    let after_size = size_of paragraph after_cluster in
    let components =
      Spec.table_one_space_components ~before ~after ~before_size ~after_size
        ~before_solid:(is_solid paragraph before_cluster)
        ~after_solid:(is_solid paragraph after_cluster)
    in
    let current = max 0 (boundary_space_after paragraph style ordinal) in
    if current = 0 then ()
    else if
      append_special_reduction_sites (Style.reduction_table style) ~before ~after ~components
        ~weights:(before_size.inline, after_size.inline) ~boundary sites
    then ()
    else
      match Spec.ranged_cell (Style.reduction_matrix style) before after with
      | None -> ()
      | Some cell -> (
        let active =
          match components with
          | amount, 0 when amount > 0 -> Some (amount, before_size.inline)
          | 0, amount when amount > 0 -> Some (amount, after_size.inline)
          | _ -> None
        in
        match (active, cell.Spec.ranged_limit) with
        | Some (amount, weight), Some limit when cell.Spec.ranged_stage <> 0 ->
          let floor = Spec.scale_spec_units weight limit in
          push_site sites ~boundary ~weight ~capacity:(Num.i32_sub (min amount current) floor)
            ~stage:cell.Spec.ranged_stage ~discrete:cell.Spec.ranged_two_valued
        | _ -> ()))
  | _ -> ()

let append_line_end_reduction_site (paragraph : Paragraph.t) (style : Style.t) (ordinal : int)
    (boundary : int) sites : unit =
  match cluster_at paragraph ordinal with
  | None -> ()
  | Some cluster -> (
    let before = class_of_cluster paragraph style ordinal in
    match Spec.ranged_cell (Style.reduction_matrix style) before 0 with
    | None -> ()
    | Some cell -> (
      match cell.Spec.ranged_limit with
      | Some limit when cell.Spec.ranged_stage <> 0 ->
        let size = size_of paragraph cluster in
        let current = line_end_space_after paragraph style ordinal in
        let floor = Spec.scale_spec_units size.inline limit in
        (match !sites with
        | prior :: rest
          when before = Spec.middle_dot && cell.Spec.ranged_two_valued && current > floor
               && prior.site_boundary + 1 = boundary && prior.site_stage = 4 ->
          sites := { prior with site_stage = cell.Spec.ranged_stage; site_discrete = true } :: rest
        | _ -> ());
        push_site sites ~boundary ~weight:size.inline ~capacity:(Num.i32_sub current floor)
          ~stage:cell.Spec.ranged_stage ~discrete:cell.Spec.ranged_two_valued
      | _ -> ()))

(** Leave each reading the part of the space beside it that it stands over (§3.3.8, rules 2 and 4), which [rooms] states for each boundary.
    The two sides of a final middle dot are one choice (§D.2 note 5), so a reading that needs a part of the first side keeps both. *)
let leave_readings_their_room (paragraph : Paragraph.t) (style : Style.t) ~(line_start : int)
    ~(rooms : int array) (sites : reduction_site list) : reduction_site list =
  let narrowed site =
    let room = rooms.(site.site_boundary + 1) in
    if room = 0 || site.site_stage = 1 then site
    else
      let space = boundary_space_after paragraph style (line_start + site.site_boundary) in
      { site with site_capacity = min site.site_capacity (max 0 (Num.i32_sub space room)) }
  in
  let holds site = site.site_discrete && (narrowed site).site_capacity < site.site_capacity in
  let keeps_the_dot = List.exists holds sites in
  List.map narrowed sites
  |> List.filter (fun site -> site.site_capacity > 0 && not (keeps_the_dot && site.site_discrete))

(** Every place this line may give space back at, in line order.

    §3.2.2: a Western word space is elastic down to a quarter em -- where the line sets one at all.
    A space at the line head is not set ({!cluster_advance_on_line} returns zero for it), so it has nothing left to give back and offers no site.
    A line that asked for the difference got it twice, and its cursor stepped behind its own origin (docs/adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md).

    Nor does Tables 3 through 5's cell at the boundary after such a space, or after the one em a sentence-final mark carries to a line head ({!sets_nothing_at_line_head}), offer one: the cluster after it is the line's first, the boundary is the line head and not a space between two characters, and the line set none of the amount the cell would take back.
    Read at face value, Table 3's [1/2-0] at [(cl-26, cl-01)] and the [1/4-0] before a middle dot set the next cluster before the line's origin (docs/decisions/nothing-before-the-line-head.md).
    A line that cannot give back enough without them runs past the measure and says so.

    The line end is not named in the loop because the loop stops one short of it. *)
let reduction_sites (paragraph : Paragraph.t) (style : Style.t) ~(line_start : int)
    ~(line_end : int) ~(rooms : int array) : reduction_site list =
  let sites = ref [] in
  for ordinal = line_start to line_end - 2 do
    if
      (not (is_internal_jidori_boundary paragraph ordinal))
      && (not (is_internal_stacked_boundary paragraph ordinal))
      && not (ordinal = line_start && sets_nothing_at_line_head paragraph style ordinal)
    then begin
      if is_western_word_space paragraph ordinal then begin
        let cluster = paragraph.Paragraph.text.clusters.(ordinal) in
        let minimum = Model.quarter_inline_size paragraph.Paragraph.text cluster in
        let capacity = max 0 (Num.i32_sub (cluster_body_advance paragraph ordinal) minimum) in
        push_site sites ~boundary:(ordinal - line_start)
          ~weight:1 ~capacity ~stage:1 ~discrete:false
      end;
      append_table_reduction_sites paragraph style ordinal (ordinal - line_start) sites
    end
  done;
  if line_start < line_end then
    append_line_end_reduction_site paragraph style (line_end - 1) (line_end - 1 - line_start) sites;
  leave_readings_their_room paragraph style ~line_start ~rooms (List.rev !sites)

let apply_reduction (boundary : int) (amount : int64) (adjustments : int array) : unit =
  if boundary >= 0 && boundary < Array.length adjustments then
    adjustments.(boundary) <- Num.i32_sub adjustments.(boundary) (Num.clamp_i32 amount)

(** Add two non-negative values represented by their quotient and remainder after division by [divisor], without ever forming a product wider than [int64]. *)
let add_divided (divisor : int64) ((left_q, left_r) : int64 * int64)
    ((right_q, right_r) : int64 * int64) : int64 * int64 =
  let until_divisor = divisor -| right_r in
  if le until_divisor left_r then
    (left_q +| right_q +| 1L, left_r -| until_divisor)
  else (left_q +| right_q, left_r +| right_r)

(** The quotient of [numerator * weight / denominator] rounded down and whether its exact value has a fractional part, computed without forming the product.

    Every call has [weight <= denominator], so every partial quotient is at most [numerator] and remains in [int64] even when the mathematical product does not. *)
let weighted_division (numerator : int64) (weight : int) (denominator : int64) :
    int64 * bool =
  if le numerator 0L || weight <= 0 || le denominator 0L then (0L, false)
  else
    let rec multiply bits addend total =
      if bits = 0 then total
      else
        let total = if bits land 1 = 1 then add_divided denominator total addend else total in
        let bits = bits lsr 1 in
        let addend = if bits = 0 then addend else add_divided denominator addend addend in
        multiply bits addend total
    in
    let quotient, rest =
      multiply weight (Int64.div numerator denominator, Int64.rem numerator denominator)
        (0L, 0L)
    in
    (quotient, not (Int64.equal rest 0L))

(** Share [amount] out over a stage's sites at one exact weighted level, never past the room each has, and hand one leftover unit only to a non-integral share in the leading or trailing order §3.8.3 and §3.8.4 leave open.

    Both ladders apportion the same way -- "equally with proportional character size" is §3.8.4's phrase and §3.8.3's method -- so both call this, one to take space away and one to add it. *)
let apportion (amount : int64) (weights : int array) (capacities : int64 array)
    (remainder : string) : int64 array =
  let count = Array.length weights in
  if Array.length capacities <> count then invalid_arg "apportion: a capacity for every weight";
  let weights = Array.map (fun weight -> max 1 weight) weights in
  let capacities = Array.map (fun capacity -> if lt capacity 0L then 0L else capacity) capacities in
  let held = Array.fold_left ( +| ) 0L capacities in
  let target = min64 (if lt amount 0L then 0L else amount) held in
  let initial_denominator =
    Array.fold_left (fun sum weight -> sum +| i64 weight) 0L weights
  in
  let rec settle numerator denominator fuel =
    let full = ref 0L and open_weights = ref 0L in
    Array.iteri
      (fun index weight ->
        let share, _ = weighted_division numerator weight denominator in
        if Int64.equal denominator 0L || le capacities.(index) share then
          full := !full +| capacities.(index)
        else open_weights := !open_weights +| i64 weight)
      weights;
    let next_numerator = target -| !full in
    if
      fuel = 0
      || (Int64.equal next_numerator numerator && Int64.equal !open_weights denominator)
    then (next_numerator, !open_weights)
    else settle next_numerator !open_weights (fuel - 1)
  in
  let numerator, denominator = settle target initial_denominator count in
  let fractional = Array.make count false in
  let assigned =
    Array.init count (fun index ->
        let share, has_fraction = weighted_division numerator weights.(index) denominator in
        if Int64.equal denominator 0L || le capacities.(index) share then capacities.(index)
        else begin
          fractional.(index) <- has_fraction;
          share
        end)
  in
  let left = ref (target -| Array.fold_left ( +| ) 0L assigned) in
  let order =
    let ascending = List.init count (fun index -> index) in
    if String.equal remainder "trailing" then List.rev ascending else ascending
  in
  List.iter
    (fun index ->
      if (not (le !left 0L)) && fractional.(index) then begin
        assigned.(index) <- assigned.(index) +| 1L;
        left := !left -| 1L
      end)
    order;
  assert (Int64.equal !left 0L);
  assigned

(** Share [amount] out over one stage's sites, proportionally to the em each was measured from, and hand the rounding remainder to the leading or the trailing site as §3.8.3 leaves open. *)
let distribute_reduction (amount : int64) (sites : reduction_site list) (remainder : string)
    (adjustments : int array) : unit =
  if (not (le amount 0L)) && sites <> [] then begin
    let sites = Array.of_list sites in
    let assigned =
      apportion amount
        (Array.map (fun site -> site.site_weight) sites)
        (Array.map (fun site -> i64 site.site_capacity) sites)
        remainder
    in
    Array.iteri
      (fun index site -> apply_reduction site.site_boundary assigned.(index) adjustments)
      sites
  end

let prepare_line_reductions (paragraph : Paragraph.t) (style : Style.t) ~(line_start : int)
    ~(line_end : int) ~(rooms : int array) (need : int64) (adjustments : int array) : unit =
  let sites = reduction_sites paragraph style ~line_start ~line_end ~rooms in
  let remainder = Style.remainder style in
  let need = ref need in
  let stage = ref 1 in
  while !stage <= 6 && not (le !need 0L) do
    let discrete =
      List.filter (fun site -> site.site_stage = !stage && site.site_discrete) sites
    in
    List.iter
      (fun site ->
        apply_reduction site.site_boundary (i64 site.site_capacity) adjustments;
        need := !need -| i64 site.site_capacity)
      discrete;
    if not (le !need 0L) then begin
      let continuous =
        List.filter (fun site -> site.site_stage = !stage && not site.site_discrete) sites
      in
      let capacity =
        List.fold_left (fun sum site -> sum +| i64 site.site_capacity) 0L continuous
      in
      let take = min64 !need capacity in
      distribute_reduction take continuous remainder adjustments;
      need := !need -| take
    end;
    incr stage
  done


(** A place a justified line may be opened up at.

    Reduction and expansion are not the same shape.
    A reduction shrinks an amount Table 1 stated, so it rides along with whichever of the two neighbors contributed that amount, and one boundary can carry two of them.
    Table 6 states one cell per class pair and names no neighbor at all (ADR 0021), so a boundary carries at most one expansion opportunity -- and carries one even where Table 1 left the boundary solid, which is most of ordinary Japanese running text. *)
type expansion_site = {
  grow_boundary : int;  (** The boundary's index within the line. *)
  grow_weight : int;  (** The em the ceiling was measured from. *)
  grow_bounded : (int * int) option;
      (** How much one of the first three stages may add here, and which stage. *)
  grow_residual : bool;  (** Whether step (d) may keep adding here after that. *)
}

(** Class 26, the Western word space.
    Not one of {!Spec}'s named classes, because nothing but §3.8.4 step (a) asks for it by number. *)
let western_word_space_class = 26
let western_character_class = 27

let push_grow sites ~boundary ~weight ~bounded ~residual =
  if bounded <> None || residual then
    sites :=
      {
        grow_boundary = boundary;
        grow_weight = weight;
        grow_bounded = bounded;
        grow_residual = residual;
      }
      :: !sites

(** §3.2.2: a Western word space at either edge of a line disappears entirely.

    It is not merely set to zero -- there is nothing there any more -- so neither the space itself nor the boundary against it is a place §3.8.4 may open up: space opened there is the visible space at a line edge §B.2 note 13 rules out.
    {!expansion_sites} asks this of the space at the line end, and asks {!sets_nothing_at_line_head} of the line head, which withholds the boundary after the one em a sentence-final mark carries there as well.
    Reduction reads the two edges differently (docs/decisions/line-edge-word-space.md): it offers nothing at the boundary after a line-head space, and gives back what Table 1 set before a line-end one like any other amount. *)
let is_collapsed_word_space (paragraph : Paragraph.t) (ordinal : int) ~(line_start : int)
    ~(line_end : int) : bool =
  is_western_word_space paragraph ordinal && (ordinal = line_start || ordinal + 1 = line_end)

(** A third of [value], rounded up, which {!Model.half_of} and {!Model.quarter_of}
    are the other two of. *)
let third_of (value : int) : int = (value / 3) + if value mod 3 <> 0 then 1 else 0

(** §E.1's own exception: Table 5 withholds the expansion of a quarter em.

    "[1/4-1/2]: A quarter em space by default, which is expandable equally ...
    to take up to a maximum of a half em space.
    However if Table 5 of §D is adopted as the method of inter-character spacing reduction for line adjustment, this quarter em space shall not be expanded."

    A `shall not` is behavior rather than a policy: nothing chooses between two readings of it, and what chooses is `adjustment.reduction_table` one step earlier.
    Capping the ceiling at a quarter em states it and touches only the cells the sentence names -- a 1/4-1/2 cell starts at a quarter em and can no longer rise above it, and a 0-1/4 cell is already capped there.

    It is applied to the RESOLVED ceiling, after §3.8.4 step (b)'s Japanese/Latin choice has had its say, because that choice replaces the table's own ceiling rather than narrowing it.
    Two sentences constrain the same boundary and the stricter one wins. *)
let table_five_withholds_expansion (style : Style.t) ~(weight : int) (ceiling : int) :
    int =
  if String.equal (Style.reduction_table style) "table-5" then
    min ceiling (Spec.scale_spec_units weight (Spec.units_per_em / 4))
  else ceiling

(** How wide the space at a boundary may become, measured from [weight].

    Every cell states its own ceiling and most of them are the whole answer.
    The exception is §3.8.4 step (b)'s quarter em between Japanese text and Latin script text, which the style opens to a half em, to a third of an em, or -- when it reads that quarter em as a fixed space adjustment does not touch -- no further than the quarter em it already is, which leaves nothing to add.

    {b Which boundary is step (b)'s} is a policy and not a reading.
    Step (b)'s own sentence names three Japanese classes and three Latin ones, nine coordinates in each direction; §3.8.4's Note, which is where the third answer comes from,
    names [漢字等（cl-19）など] and the same three Latin classes in Japanese and expands that to all three Japanese classes in English.
    The reference implementation answers the narrowest reading either sentence supports -- cl-19 against cl-27 and nothing else -- and that is what this engine matches.
    It is observable and it is written down nowhere; see README.md, "Observable policies with no written source". *)
let expansion_ceiling (style : Style.t) ~(before : int) ~(after : int) ~(weight : int)
    ~(limit : int) : int =
  if not ((before = Spec.ideograph && after = 27) || (before = 27 && after = Spec.ideograph))
  then Spec.scale_spec_units weight limit
  else
    match Style.japanese_latin_expansion_ceiling style with
    | "third-em" -> third_of weight
    | "rigid" -> Model.quarter_of weight
    | _ -> Model.half_of weight

(** The em Table 6's amount is measured from.

    Table 6 names a class pair and no neighbor, so the em has to come from somewhere else.
    Where Table 1 stated an amount at the same coordinate, that amount's own referent is the em the boundary is already measured in -- and [expansion-needs-no-referent] holds that no expansion coordinate carries two terms, so the choice is never between two.
    Where Table 1 left the boundary solid there is no referent at all and the preceding character's em is taken,
    which is the one of the two the boundary is stated after. *)
let expansion_weight ~(components : int * int) ~(before_size : Model.size)
    ~(after_size : Model.size) : int =
  match components with
  | 0, amount when amount > 0 -> after_size.Model.inline
  | _ -> before_size.Model.inline

(** §E.2's two notes that withdraw the opportunity their own cell states.

    Note 4: two inseparable characters open a quarter em only when they are of different kinds; two of the same kind are one character and stay solid.
    Note 10: a Western character keeps its postfixed abbreviation when it is being used as a quantity symbol or as a European numeral -- the same exception §C.2 note 11 states for the break at the same coordinate, read the same way. *)
let expansion_is_withdrawn (style : Style.t) ~(before : int) ~(after : int)
    ~(before_cluster : Model.cluster) ~(before_scalar : int option)
    ~(after_scalar : int option) : bool =
  if before = Spec.inseparable && after = Spec.inseparable then
    cl_08_same_kind style before_scalar after_scalar
  else if before = 27 && after = 13 then
    before_cluster.Model.role = Some Model.Quantity_symbol
    || is_european_numeral before_scalar
  else false

let expansion_class (style : Style.t) (klass : int) (scalar : int option) : int =
  match (Style.kinsoku_level style, klass, scalar) with
  | "very-strict", _, _ -> klass
  | level, 9, Some code
    when code = iteration_mark
         && (level = "very-loose" || Style.iteration_mark_at_line_head style <> "prohibited") ->
    Spec.ideograph
  | _, 10, _ -> 16
  | _, 11, Some code when Spec.is_hiragana code -> 15
  | _, 11, _ -> 16
  | _ -> klass

let append_table_expansion_site (paragraph : Paragraph.t) (style : Style.t) (ordinal : int)
    (boundary : int) sites : unit =
  match (cluster_at paragraph ordinal, cluster_at paragraph (ordinal + 1)) with
  | Some before_cluster, Some after_cluster -> (
    let before_scalar = single_scalar paragraph before_cluster in
    let after_scalar = single_scalar paragraph after_cluster in
    let before = expansion_class style (class_of_cluster paragraph style ordinal) before_scalar in
    let after = expansion_class style (class_of_cluster paragraph style (ordinal + 1)) after_scalar in
    let after = percent_class style ~before ~after after_scalar in
    if expansion_is_withdrawn style ~before ~after ~before_cluster ~before_scalar ~after_scalar
    then ()
    else
      match Spec.ranged_cell Tables.table6 before after with
      | None -> ()
      | Some cell -> (
        let before_size = size_of paragraph before_cluster in
        let after_size = size_of paragraph after_cluster in
        let components =
          Spec.table_one_space_components ~before ~after ~before_size ~after_size
            ~before_solid:(is_solid paragraph before_cluster)
            ~after_solid:(is_solid paragraph after_cluster)
        in
        let weight = expansion_weight ~components ~before_size ~after_size in
        if
          before = western_character_class
          && after = western_character_class
          && String.equal (Style.expansion_order style) "implementation"
        then
          push_grow sites ~boundary ~weight ~bounded:None ~residual:true
        else if cell.Spec.ranged_residual then
          push_grow sites ~boundary ~weight ~bounded:None ~residual:true
        else
          match cell.Spec.ranged_limit with
          | Some limit when cell.Spec.ranged_stage <> 0 ->
            let ceiling =
              table_five_withholds_expansion style ~weight
                (expansion_ceiling style ~before ~after ~weight ~limit)
            in
            let capacity = Num.i32_sub ceiling (boundary_space_after paragraph style ordinal) in
            if capacity > 0 then
              push_grow sites ~boundary ~weight
                ~bounded:(Some (capacity, cell.Spec.ranged_stage))
                ~residual:false
          | _ -> ()))
  | _ -> ()

(** §3.8.4 step (a)'s site: the Western word space itself, which opens to a half em before anything else on the line opens at all.
    Table 6 is not asked what the boundary after a word space may do -- step (a) owns it -- with one exception.
    Where the table's own cl-26 row says the coordinate is a residual one, step (d) may keep opening the same space after step (a) has taken it to its half em, so the site carries both facts. *)
let append_word_space_expansion_site (paragraph : Paragraph.t) (style : Style.t) (ordinal : int)
    (boundary : int) sites : unit =
  let cluster = paragraph.Paragraph.text.clusters.(ordinal) in
  let weight = (size_of paragraph cluster).inline in
  let capacity =
    Num.i32_sub (Model.half_of weight) (cluster_body_advance paragraph ordinal)
  in
  let residual =
    match
      Spec.ranged_cell Tables.table6 western_word_space_class
        (class_of_cluster paragraph style (ordinal + 1))
    with
    | Some cell -> cell.Spec.ranged_residual
    | None -> false
  in
  push_grow sites ~boundary ~weight
    ~bounded:(if capacity > 0 then Some (capacity, 1) else None)
    ~residual

(** Every place this line may be opened up at, in line order.
    One boundary, one site.
    A boundary inside a tate-chu-yoko run is not one of them: §E.2 note 12 gives the [(cl-30, cl-30)] cell only to two characters of {i different} runs, and the inside of a run is set solid (§3.2.5) and stays that way however short the line is.
    That is checked here rather than in {!append_table_expansion_site}, because §3.2.2's word space would otherwise open inside a run without Table 6 being asked at all.
    Nor is the boundary after a cluster that sets nothing at the line head ({!sets_nothing_at_line_head}), which is the line head and not a space between two characters: space opened after a line-head Western word space is the visible space §B.2 note 13 rules out, and space opened after the one em §3.1.6 does not carry to a line head indents a line that section sets tentsuki (docs/decisions/nothing-before-the-line-head.md). *)
let expansion_sites (paragraph : Paragraph.t) (style : Style.t) ~(line_start : int)
    ~(line_end : int) : expansion_site list =
  let sites = ref [] in
  for ordinal = line_start to line_end - 2 do
    if
      (not (is_internal_jidori_boundary paragraph ordinal))
      && (not (is_internal_stacked_boundary paragraph ordinal))
      && (not (is_internal_ornamented_boundary paragraph ordinal))
      && (not (is_internal_tate_chu_yoko_boundary paragraph ordinal))
      && (not (ruby_expansion_is_withdrawn paragraph ordinal))
      && (not (ordinal = line_start && sets_nothing_at_line_head paragraph style ordinal))
      && not (is_collapsed_word_space paragraph (ordinal + 1) ~line_start ~line_end)
      && (not (is_line_tab paragraph ordinal))
      && not (is_line_tab paragraph (ordinal + 1))
    then
      if is_western_word_space paragraph ordinal then
        append_word_space_expansion_site paragraph style ordinal (ordinal - line_start) sites
      else append_table_expansion_site paragraph style ordinal (ordinal - line_start) sites
  done;
  List.rev !sites
let apply_expansion (boundary : int) (amount : int64) (adjustments : int array) : unit =
  if boundary >= 0 && boundary < Array.length adjustments then
    adjustments.(boundary) <- Num.i32_add adjustments.(boundary) (Num.clamp_i32 amount)

(** Share [amount] out over these sites, each taking at most [capacity index].
    The first three stages pass their own ceilings; step (d) passes [amount], which is a bound no site can reach and so is none at all. *)
let distribute_expansion (amount : int64) (sites : expansion_site list)
    (capacity : expansion_site -> int64) (remainder : string) (adjustments : int array) : unit =
  if (not (le amount 0L)) && sites <> [] then begin
    let sites = Array.of_list sites in
    let assigned =
      apportion amount
        (Array.map (fun site -> site.grow_weight) sites)
        (Array.map capacity sites)
        remainder
    in
    Array.iteri
      (fun index site -> apply_expansion site.grow_boundary assigned.(index) adjustments)
      sites
  end
let bounded_at (stage : int) (site : expansion_site) : int option =
  match site.grow_bounded with
  | Some (capacity, own) when own = stage -> Some capacity
  | _ -> None

(** §3.8.4's ladder: the Western word spaces, then the Japanese-Latin quarter ems,
    then everything Table 6 leaves open to a quarter em -- each stage taking only as much as its own ceilings allow.
    Then step (d), if the line is still short.
    §E.1 states it as adding space "to equalize the spacing of 1st, 2nd, 3rd and 4th steps", so a boundary that already sits at a ceiling opens past it rather than the line staying short: the third stage's own quarter em is where the residual is re-leveled when nothing else on the line is open.
    {b Which sites step (d) re-levels} is a policy and not a reading.
    §E.1 says the first four stages and the reference implementation includes the second, the third and the residual cells -- but a first-stage Western word space only when Table 6's own cl-26 row makes that same boundary residual, never on the strength of step (a) alone.
    It is observable and it is written down nowhere; see README.md, "Observable policies with no written source". *)
let prepare_line_expansions (style : Style.t) (sites : expansion_site list)
    (need : int64) (adjustments : int array) : unit =
  let remainder = Style.remainder style in
  let need = ref need in
  for stage = 1 to 3 do
    if not (le !need 0L) then begin
      let current = List.filter (fun site -> bounded_at stage site <> None) sites in
      let capacity site = i64 (Option.value ~default:0 (bounded_at stage site)) in
      let available = List.fold_left (fun sum site -> sum +| capacity site) 0L current in
      let take = min64 !need available in
      distribute_expansion take current capacity remainder adjustments;
      need := !need -| take
    end
  done;
  if not (le !need 0L) then begin
    let union =
      List.filter
        (fun site ->
          site.grow_residual
          || bounded_at 2 site <> None
          || bounded_at 3 site <> None)
        sites
    in
    distribute_expansion !need union (fun _ -> !need) remainder adjustments
  end

(** §3.8.2's hanging punctuation: a full stop or a comma at the end of an overfull line may sit outside the measure rather than force a wrap. *)
let hanging_amount (paragraph : Paragraph.t) (style : Style.t) ~(line_end : int)
    (occupied : int64) (available : int64) : int64 =
  if Style.hanging_punctuation style <> "hanging" || le occupied available then 0L
  else if line_end < 1 then 0L
  else
    let ordinal = line_end - 1 in
    let klass = class_of_cluster paragraph style ordinal in
    if klass <> Spec.full_stop && klass <> Spec.comma then 0L
    else
      min64 (occupied -| available) (i64 (max 0 (cluster_body_advance paragraph ordinal)))

(** How wide the line would be once every reduction the style permits is taken.
    The search asks this rather than the raw measure, so a line that only overruns because nothing has been reduced yet is not rejected for a fault the next step fixes. *)
let width_after_available_reduction (paragraph : Paragraph.t) (style : Style.t) ~(start : int)
    ~(finish : int) ~(rooms : int array) (width : int64) (available : int64) : int64 =
  let need = width -| available in
  if le need 0L then width
  else
    let line_start = Paragraph.cluster_index_at_or_after paragraph start in
    let line_end = Paragraph.cluster_index_at_or_after paragraph finish in
    let capacity =
      List.fold_left
        (fun sum site -> sum +| i64 site.site_capacity)
        0L
        (reduction_sites paragraph style ~line_start ~line_end ~rooms)
    in
    let reduced = width -| min64 need capacity in
    reduced -| hanging_amount paragraph style ~line_end reduced available

(** The line-head indent after applying §3.1.5 to its first visible bracket. *)
let line_head_indent (paragraph : Paragraph.t) (style : Style.t) ~(line_start : int)
    ~(line_end : int) ~(line_index : int) : int =
  let ordinary = if line_index = 0 then paragraph.Paragraph.first_line_indent else 0 in
  let bracket =
    if line_start + 1 < line_end && is_western_word_space paragraph line_start then line_start + 1
    else line_start
  in
  match cluster_at paragraph bracket with
  | None -> ordinary
  | Some cluster ->
    if class_of_cluster paragraph style bracket <> Spec.opening_bracket then ordinary
    else
      let half = Model.half_inline_size paragraph.Paragraph.text cluster in
      (match (line_index = 0, Style.line_head_opening_bracket style) with
      | _, "pattern-2" -> Num.i32_add ordinary half
      | true, "pattern-3" -> max 0 (Num.i32_sub ordinary half)
      | _ -> ordinary)

(** §C.2 note 5's inseparable pairs: two of the same mark are one character, and the two halves of a vertical kana repeat mark belong together.
    Two {i different} inseparable characters do separate. *)
let inseparable_member_pair (before : int option) (after : int option) : bool =
  match (before, after) with
  | Some left, Some right ->
    (left = em_dash && right = em_dash)
    || (left = horizontal_ellipsis && right = horizontal_ellipsis)
    || (left = two_dot_leader && right = two_dot_leader)
    || ((left = kana_repeat_upper || left = kana_repeat_voiced_upper)
       && right = kana_repeat_lower)
  | _ -> false

(** The class Table 2 is asked at for a character §C.2 notes 1 to 3 reclassify, at every level but the very strict one, which applies "no alternate rule explained in §C.2 Notes".
    Under [reclassify] a prolonged sound mark (cl-10) is katakana (cl-16), and a small kana (cl-11) is the kana of its own script, cl-15 or cl-16.
    U+3005 that is an iteration mark (cl-09) on the line is an ideograph (cl-19) wherever [kinsoku.iteration_mark_at_line_head] does not answer [prohibited], under either mechanism; under [matrix] the class changes nothing, because the loose and strict lists relax both boundaries beside the mark before Table 2 is asked and very loose relaxes it as a cl-09 character.
    Under [reclassify] this is the whole of what the loose and strict lists' entry for the mark does, as the entries for cl-10 and cl-11 are notes 2 and 3: Table 2 is asked at the new class on both sides of the character, and {!c_3_relaxes_boundary} relaxes neither boundary on its account (docs/decisions/line-break-relaxation-reach.md).
    Each note reaches the occurrences the entry it restates reaches, the character in the class the entry names, so a 々 a construct has given the class of a reference mark or of an ornamented or ruby character complex keeps that class. *)
let reclassified_break_class (style : Style.t) (klass : int) (scalar : int option) : int =
  if
    klass = 9
    && scalar = Some iteration_mark
    && Style.iteration_mark_at_line_head style <> "prohibited"
    && Style.kinsoku_level style <> "very-strict"
  then Spec.ideograph
  else if
    Style.relaxation_mechanism style = "reclassify" && Style.kinsoku_level style <> "very-strict"
  then
    if klass = 10 then 16
    else if klass = 11 then
      match scalar with Some scalar when Spec.is_hiragana scalar -> 15 | _ -> 16
    else klass
  else klass

(** Whether §C.3's list for the style's level lets a line break between [before] and [after], the classes the two characters have on the line, "even though Table 2 prohibits it".
    A level relaxes what its list names and nothing else, on either side of the boundary, whatever stands on the other side (docs/decisions/line-break-relaxation-reach.md).
    An entry that names a character reaches it only where the character has, on the line, the class the entry names it in, which is how the Japanese text states each of them: the middle dot of cl-05, the two leaders of cl-08, the iteration mark of cl-09 and the percent sign of cl-13.
    A character a construct or a declared role has put in another class is not relaxed on its account, and a Wide or Narrow form is the character the classification reads it as, so U+FF05 is the percent sign and U+FF65 the middle dot.
    Very loose names cl-03, cl-04, cl-05, cl-09, cl-12 and cl-13, including U+3005 under either iteration policy.
    The same-kind exception requires two cl-08 characters.
    Loose names cl-03, U+30FB where it is cl-05, U+2026 before U+2026 and U+2025 before U+2025 where both are cl-08, and the percent sign in both widths where it is cl-13.
    Loose and strict name U+3005 where it is cl-09, and every level but very strict names cl-10 and cl-11; those go through [kinsoku.relaxation_mechanism].
    Under [matrix] the boundary on either side of the character is relaxed here; under [reclassify] none is relaxed on the character's account, and Table 2 is asked at the class {!reclassified_break_class} gives it.
    Where [kinsoku.iteration_mark_at_line_head] answers [prohibited], loose and strict do not relax U+3005 under either answer.
    Very strict relaxes nothing. *)
let c_3_relaxes_boundary (style : Style.t) ~(before : int) ~(after : int)
    ~(before_scalar : int option) ~(after_scalar : int option) : bool =
  let either_class classes = List.mem before classes || List.mem after classes in
  let named own scalar klass members =
    own = klass && match scalar with Some scalar -> List.mem scalar members | None -> false
  in
  let either_member klass members =
    named before before_scalar klass members || named after after_scalar klass members
  in
  let both_members klass member =
    named before before_scalar klass [ member ] && named after after_scalar klass [ member ]
  in
  let matrix = Style.relaxation_mechanism style = "matrix" in
  let iteration_relaxed =
    matrix
    && Style.iteration_mark_at_line_head style <> "prohibited"
    && either_member 9 [ iteration_mark ]
  in
  let matrix_kana = matrix && either_class [ 10; 11 ] in
  match Style.kinsoku_level style with
  | "very-loose" ->
    either_class [ 3; 4; 5; 9; 12; 13 ]
    || matrix_kana
    || (before = Spec.inseparable && after = Spec.inseparable
       && cl_08_same_kind style before_scalar after_scalar)
  | "loose" ->
    either_class [ 3 ]
    || either_member Spec.middle_dot [ katakana_middle_dot; halfwidth_katakana_middle_dot ]
    || both_members Spec.inseparable horizontal_ellipsis
    || both_members Spec.inseparable two_dot_leader
    || iteration_relaxed || matrix_kana
    || either_member 13 [ percent_sign; fullwidth_percent_sign ]
  | "strict" -> iteration_relaxed || matrix_kana
  | _ -> false

(** §C.3's prohibitions common to every level, asked of the class each character has on the line, before any level's list and before any reclassification.
    §C.3 names four: no line ends after an opening bracket (cl-01), and none begins with a closing bracket (cl-02), a full stop (cl-06) or a comma (cl-07).
    Its "Likewise, those rules common to all levels are not listed below" introduces the four as instances of what no level varies rather than as the whole of it, and a warichu's own brackets are two more (docs/decisions/line-break-relaxation-reach.md).
    §3.4.2 introduces cl-28 and cl-29 as the brackets that enclose the note, §3.1.8 states cl-28's line-end prohibition in the sentence that states cl-01's, §3.1.7 ends the line-head list that begins with cl-02 with cl-29, and no level's list names either.
    So no level breaks just inside a warichu's brackets, whatever it relaxes on the other side: a hyphen or a question mark inside the note, a prolonged sound mark under [matrix], or at very loose the identical pair a warichu's opening bracket makes with an ordinary one after it.
    The boundaries outside the note, before cl-28 and after cl-29, are not among these, and a level relaxes them as it relaxes any other. *)
let common_prohibition ~(before : int) ~(after : int) : bool =
  before = Spec.opening_bracket
  || before = Spec.warichu_opening_bracket
  || after = Spec.closing_bracket
  || after = Spec.warichu_closing_bracket
  || after = Spec.full_stop
  || after = Spec.comma

(** Whether a line may end at [offset].
    {!common_prohibition} is asked first, which is why the newspaper convention still refuses to strand a closing bracket; then the level's own list, {!c_3_relaxes_boundary}; and only then Table 2, at the class {!reclassified_break_class} gives each character.
    §C.2 note 13's prohibition is not among the ones asked here, and neither is §C.2 note 7's.
    Table 2 states the [(cl-30, cl-30)] and [(cl-22, cl-22)] coordinates blank and leaves the notes to say which of the two readings of blank is meant, and both notes' answers -- that two characters of one tate-chu-yoko run, and two characters of one base character group, have no opportunity between them -- are
    settled before the search runs at all: {!Paragraph.check_indivisible_constructs}
    refuses the request.
    A candidate that reached here inside a run would be one the paragraph could not have been built with. *)
let break_is_legal (paragraph : Paragraph.t) (style : Style.t) (offset : int) : bool =
  let text = paragraph.Paragraph.text in
  if offset = String.length text.source then true
  else
    let after_ordinal = Paragraph.cluster_index_at_or_after paragraph offset in
    if after_ordinal = 0 then true
    else if after_ordinal >= Array.length text.clusters then true
    else if is_tab paragraph text.clusters.(after_ordinal) then true
    else begin
      let before_ordinal = after_ordinal - 1 in
      let raw_before = class_of_cluster paragraph style before_ordinal in
      let raw_after = class_of_cluster paragraph style after_ordinal in
      let before_scalar = single_scalar paragraph text.clusters.(before_ordinal) in
      let after_scalar = single_scalar paragraph text.clusters.(after_ordinal) in
      if common_prohibition ~before:raw_before ~after:raw_after then false
      else if
        c_3_relaxes_boundary style ~before:raw_before ~after:raw_after ~before_scalar ~after_scalar
      then true
      else begin
        let before = reclassified_break_class style raw_before before_scalar in
        let after = reclassified_break_class style raw_after after_scalar in
        match Spec.table_two_cell before after with
        | None -> true
        | Some cell ->
          if cell.Spec.break_prohibited then false
          else if before = Spec.inseparable && after = Spec.inseparable then
            not (inseparable_member_pair before_scalar after_scalar)
          else if before = 24 && after = 27 then
            Style.grouped_numeral_before_western style = "breakable"
          else if before = 27 && after = 13 then
            text.clusters.(before_ordinal).role <> Some Quantity_symbol
            && not (is_european_numeral before_scalar)
          else cell.Spec.break_levels land Style.kinsoku_level_bit style = 0
      end
    end

(** How one span's reading is set against its base.
    [Solid] is §3.3.5: the reading is set solid and the whole of it is aligned against the whole of the base.
    [Jis] and [Flush] are §3.3.6's two methods, which distribute whichever of the two is shorter across whichever is longer. *)
type ruby_method =
  | Solid
  | Jis
  | Flush

(** One span of ruby as this line sets it: where the reading starts relative to its own base, where each of its characters sits inside that, and how far apart the base characters have to be pushed to make room. *)
type ruby_span = {
  span_construct : int;
  span_text : Model.shaped_text;
  span_anchor : int;  (** The cluster ordinal the reading is measured from. *)
  span_delta : int;
      (** Where the reading starts, from the anchor's own inline position.
          Negative where the reading reaches back past the base it belongs to. *)
  span_marks : (int * int) list;
      (** Annotation cluster index, and its offset from the reading's start. *)
  span_gaps : (int * int) list;
      (** Cluster ordinal, and the space to insert {i before} it.
          An ordinal equal to the line's end names the space after the last cluster. *)
  span_rooms : (int * int) list;
      (** Cluster ordinal, and how much of the space before it the reading stands over. *)
  span_distributed : bool;
      (** Group shares are independent additions to the base. *)
  span_field_excess : int;
      (** A reading alone in a tab field uses the resolved gap and terminal reservation. *)
}

(** Share [amount] out over [weights] the way §3.8.3 and §3.8.4 share an adjustment out over a line's sites: proportionally, with a leftover unit handed only to a non-integral share at the end [adjustment.remainder] answers.
    This is §3.3.6's ratio with no ceiling to stop at.
    §F.3 states its own two-step order and keeps the positional remainder in {!phonetic_shares} instead. *)
let ruby_shares (amount : int) (weights : int list) (remainder : string) : int array =
  let weights = Array.of_list weights in
  let count = Array.length weights in
  if count = 0 then [||]
  else if amount <= 0 then Array.make count 0
  else
    let capacities =
      Array.map (fun weight -> if weight > 0 then i64 amount else 0L) weights
    in
    Array.map Num.clamp_i32
      (apportion (i64 amount) weights capacities remainder)

(** §F.3's first step: proportional floors followed by its positional remainder,
    including a positive weight whose exact share is integral. *)
let phonetic_shares (amount : int) (weights : int list) (remainder : string) : int array =
  let weights = Array.of_list weights in
  let count = Array.length weights in
  let scale =
    Array.fold_left
      (fun sum weight -> if weight > 0 then sum +| i64 weight else sum)
      0L weights
  in
  if amount <= 0 || Int64.equal scale 0L then Array.make count 0
  else
    let assigned =
      Array.map
        (fun weight ->
          if weight > 0 then fst (weighted_division (i64 amount) weight scale) else 0L)
        weights
    in
    let left = ref (i64 amount -| Array.fold_left ( +| ) 0L assigned) in
    let order =
      let ascending = List.init count (fun index -> index) in
      if String.equal remainder "trailing" then List.rev ascending else ascending
    in
    List.iter
      (fun index ->
        if (not (le !left 0L)) && weights.(index) > 0 then begin
          assigned.(index) <- assigned.(index) +| 1L;
          left := !left -| 1L
        end)
      order;
    assert (Int64.equal !left 0L);
    Array.map Num.clamp_i32 assigned
let base_extent (paragraph : Paragraph.t) ~(first : int) ~(last : int) : int =
  let total = ref 0 in
  for ordinal = first to last - 1 do
    total := Num.i32_add !total (cluster_body_advance paragraph ordinal)
  done;
  !total
let annotation_extent (text : Model.shaped_text) ~(first : int) ~(last : int) : int =
  let total = ref 0 in
  for index = first to last - 1 do
    total := Num.i32_add !total text.clusters.(index).advance
  done;
  !total

(** The em §3.3.8 measures an overhang in: the em of the ruby character doing the overhanging, which is the one at that end of the reading. *)
let annotation_em (text : Model.shaped_text) (index : int) : int =
  if index < 0 || index >= Array.length text.clusters then text.size.inline
  else (Model.cluster_size text text.clusters.(index)).inline

(** §3.3.8 rule 2 and §B.2 note 7's neighbor: the character a reading may be set over because of what it is, as the style's four answers decide.

    {b The rule is read as naming scripts and not classes.}
    Rule 2 says "hiragana (cl-15), katakana (cl-16), prolonged sound mark (cl-10) or small kana (cl-11)",
    which is two scripts and two classes spelled in them, and §B.2 note 7's [jis] answer explains itself in script terms too -- "katakana characters belong to the ideographic character class in JIS X 4051".
    This engine therefore asks [spec/derived/scripts.tsv], which is the derivation's own answer to what is written in kana, rather than Appendix A.
    The two readings part at exactly two code points, and both of them are marks the scripts and the classes disagree about.
    U+30FC, the prolonged sound mark, is cl-10 -- which rule 2 names -- and its script is Common, because it is written in hiragana and in katakana alike.
    U+30FD and U+30FE, the katakana iteration marks,
    are cl-09 -- which rule 2 does not name -- and their script is Katakana; U+309D and U+309E, the hiragana ones, are cl-09 and Hiragana.
    The class reading lets a reading over a prolonged sound mark and not over an iteration mark, and the script reading does the opposite.

    [any] is every character, [none] is none, and [jis] is the [kana] answer with katakana taken out. *)
let ruby_kana_overhang (paragraph : Paragraph.t) (style : Style.t) (neighbor : int) : bool =
  match Style.ruby_overhang_kana style with
  | "any" -> true
  | "none" -> false
  | answer -> (
    match cluster_at paragraph neighbor with
    | None -> false
    | Some cluster -> (
      match single_scalar paragraph cluster with
      | None -> false
      | Some scalar ->
        Spec.is_hiragana scalar || (String.equal answer "kana" && Spec.is_katakana scalar)))

(** The four classes §3.3.8 rule 2 owns, whose Table 1 cells are that rule written down rather than a permission of their own. *)
let kana_overhang_classes = [ 10; 11; 15; 16 ]

(** How far a reading may reach past one side of its base, and how much of the neighbor's own body that takes in. *)
type overhang = { limit : int; body : int }

(** How much of the space beside its base a reading stands over when it reaches so far. *)
let room_under (overhang : overhang) (reach : int) : int =
  max 0 (Num.i32_sub (min reach overhang.limit) overhang.body)

(** How far a reading may reach past its own base, over whatever is across one of the base's two boundaries.
    Three sources, and the style answers the first of them.
    §3.3.8 rule 2 is the kana neighbor, which {!ruby_kana_overhang} decides and which lets the reading over the whole of that character.
    Table 1's [ruby hang] cells are the rest of §3.3.8's own rules -- an opening bracket before (§B.2 note 1), an inseparable character, a middle dot, a closing bracket, a full stop or a comma after, an ideographic space (§B.2 note 8) -- and they too let the reading over the character.
    Table 1's terms marked [hang] let the reading over a {i space} and no further: "the half em spacing which is added after closing brackets (cl-02), full stops (cl-06) or commas (cl-07), set before the target ruby object", and the half em before an opening bracket set after it.
    A term measured from the ruby object's own em -- Table 1's quarter em at [(cl-22, cl-24)], [(cl-22, cl-25)] and [(cl-22, cl-27)] and their mirrors -- is the ruby object's own spacing rather than the neighbor's,
    and is not one of them.
    Every rule is capped at "the full-width size of a ruby character", and each states its own second bound under that.
    A character the reading may go over is bounded by the character: "the overhang must not go beyond the closing brackets (cl-02) …
    itself".
    A space it may go over is bounded by the space, and §3.3.8 says so twice over -- "when the half em spacing is reduced for line adjustment, the room for ruby character overhang is also compressed to the reduced spacing.
    (For example,
    if the spacing is a quarter em in the base character size, the ruby character can overhang by a half em in ruby character size.)"
    A middle dot is the exception the same rule states: "the amount of the extension shall be up to the amount of spacing after the middle dots plus 1/2 a ruby character size when the middle dots are set before the ruby object, or the spacing before the middle dots plus 1/2 a ruby character size when the middle dots are set after the ruby object."
    The three sources are tried in that order and the first that answers wins, so a boundary whose own cell states a space is bounded by that space even where the style's answer would have let the reading over anything: the cell is the more specific statement about that coordinate. *)
let ruby_overhang_limit (paragraph : Paragraph.t) (style : Style.t) ~(neighbor : int)
    ~(before : int) ~(after : int) ~(neighbor_class : int) ~(ruby_is_after : bool)
    ~(space : int) ~(ruby_em : int) : overhang =
  let space, body =
    match Spec.table_one_ruby_hang ~before ~after with
    | Spec.Hang_character when not (List.mem neighbor_class kana_overhang_classes) ->
      (0, cluster_body_advance paragraph neighbor)
    | Spec.Hang_space side when Stdlib.( = ) (side = Tables.Before) ruby_is_after ->
      (space, if neighbor_class = Spec.middle_dot then Model.half_of ruby_em else 0)
    | Spec.No_hang | Spec.Hang_character | Spec.Hang_space _ ->
      (0, if ruby_kana_overhang paragraph style neighbor then cluster_body_advance paragraph neighbor else 0)
  in
  { limit = min ruby_em (max 0 (Num.i32_add space body)); body }

(** §3.3.8's line-head clause and §B.2 note 8's second sentence: a reading at the head of a line may reach back into the paragraph's own indent, up to a ruby character's em, unless the style withdraws it.
    Off the head of the line there is a neighbor and Table 1 answers instead. *)
let ruby_overhang_before (paragraph : Paragraph.t) (style : Style.t) ~(base_first : int)
    ~(line_start : int) ~(indent : int) ~(ruby_em : int) : overhang =
  if base_first <= line_start then
    let indent = if Style.ruby_overhang_indent style = "permitted" then max 0 indent else 0 in
    { limit = min ruby_em indent; body = indent }
  else
    let neighbor = base_first - 1 in
    ruby_overhang_limit paragraph style ~neighbor
      ~before:(class_of_cluster paragraph style neighbor)
      ~after:(class_of_cluster paragraph style base_first)
      ~neighbor_class:(class_of_cluster paragraph style neighbor) ~ruby_is_after:true
      ~space:(boundary_space_after paragraph style neighbor)
      ~ruby_em
let ruby_overhang_after (paragraph : Paragraph.t) (style : Style.t) ~(base_last : int)
    ~(line_end : int) ~(ruby_em : int) : overhang =
  if base_last >= line_end then { limit = 0; body = 0 }
  else
    ruby_overhang_limit paragraph style ~neighbor:base_last
      ~before:(class_of_cluster paragraph style (base_last - 1))
      ~after:(class_of_cluster paragraph style base_last)
      ~neighbor_class:(class_of_cluster paragraph style base_last) ~ruby_is_after:false
      ~space:(boundary_space_after paragraph style (base_last - 1))
      ~ruby_em

(** The reading's characters laid solid from [start], as (index, offset) pairs. *)
let solid_marks (text : Model.shaped_text) ~(first : int) ~(last : int) ~(start : int) :
    (int * int) list =
  let cursor = ref start in
  let out = ref [] in
  for index = first to last - 1 do
    out := (index, !cursor) :: !out;
    cursor := Num.i32_add !cursor text.clusters.(index).advance
  done;
  List.rev !out

let ruby_text_class (text : Model.shaped_text) (style : Style.t) (mode : Model.writing_mode)
    (index : int) : int =
  let cluster = text.Model.clusters.(index) in
  Spec.class_of ~piece:(Model.cluster_piece text cluster) ~frame:(Model.cluster_frame text cluster)
    ~role:(Some Model.Text) ~writing_mode:mode
    ~unlisted_is_ideographic:(Style.unlisted_code_point style = "ideographic")
    ~highest_ambiguous_class:(Style.ambiguous_context style = "highest-class")
    ~grouped_numeral_requires_role:(Style.grouped_numeral_qualification style = "by-role")

let ruby_solid_pairs (text : Model.shaped_text) (style : Style.t) (mode : Model.writing_mode)
    (first : int) (last : int) : bool array =
  Array.init (max 0 (last - first - 1)) (fun offset ->
      let index = first + offset in
      Ruby_rules.solid_boundary (ruby_text_class text style mode index)
        (ruby_text_class text style mode (index + 1)))

(** Set one span of ruby against one span of base characters.
    Three shapes, and §3.3.6's own two paragraphs are two of them.
    Where the reading is no longer than the base, the base is set solid and the reading is placed inside it: [Solid] aligns the whole reading (§3.3.5 -- centered under nakatsuki,
    started under katatsuki), [Jis] opens the reading's own gaps in the ratio [1 : 2 : … : 2 : 1] and [Flush] aligns both ends and opens only the interior.
    Where the reading is longer, the reading is set solid and the {i base} is opened up instead, by the same three ratios -- and the leading and the trailing share of that are not always space on the line: §3.3.8 lets the reading hang over what is across the boundary instead, as far as Table 1's own [hang] permission goes. *)
let parallel_base paragraph style stacks ~line_start ~line_end ~base_first ~base_last =
  match stack_at stacks base_first with
  | Some stack when stack.stack_body_first <= base_first && base_last <= stack.stack_body_last ->
    let left = ref max_int and right = ref 0 in
    Array.iter
      (fun (first,last) ->
        let cursor = ref 0 in
        for member = first to min last base_last - 1 do
          if member >= base_first then begin
            left := min !left !cursor;
            right := max !right (Num.i32_add !cursor (cluster_body_advance paragraph member))
          end;
          cursor := Num.i32_add !cursor
            (cluster_advance_on_line paragraph style member ~stacks ~line_start ~line_end)
        done)
      stack.stack_sublines;
    if !left <= !right then Some (Num.i32_sub !right !left) else None
  | _ -> None

let place_ruby_span ?inlines (paragraph : Paragraph.t) (style : Style.t) ~stacks ~(construct : int)
    ~(text : Model.shaped_text) ~(base_first : int) ~(base_last : int) ~(ann_first : int)
    ~(ann_last : int) ~(method_ : ruby_method) ~(line_start : int) ~(line_end : int)
    ~(indent : int) : ruby_span =
  let remainder = Style.remainder style in
  let annotations = Num.usub ann_last ann_first in
  let bases = Num.usub base_last base_first in
  let reading = annotation_extent text ~first:ann_first ~last:ann_last in
  let parallel = parallel_base paragraph style stacks ~line_start ~line_end ~base_first ~base_last in
  let base =
    match parallel with
    | Some width -> width
    | None -> base_extent paragraph ~first:base_first ~last:base_last
  in
  let weights protected weight =
    Array.to_list (Array.map (fun pair -> Ruby_rules.interior_weight pair weight) protected)
  in
  let no_open protected =
    Ruby_rules.outer_fallback (Array.exists Fun.id protected)
      (Array.exists (fun pair -> not pair) protected)
  in
  if reading <= base then begin
    let base =
      match inlines with
      | Some sites when method_ <> Solid && base_first < base_last && parallel = None ->
        let last = base_last - 1 in
        let finish = sites.(last - line_start) +| i64 (cluster_body_advance paragraph last) in
        Num.clamp_i32 (finish -| sites.(base_first - line_start))
      | _ -> base
    in
    let deficit = max 0 (Num.i32_sub base reading) in
    let protected =
      ruby_solid_pairs text style paragraph.Paragraph.writing_mode ann_first ann_last
    in
    let method_ = if method_ = Flush && no_open protected then Jis else method_ in
    let leading, interior =
      match method_ with
      | Solid ->
        let shoulder =
          paragraph.Paragraph.writing_mode = Vertical_rl
          && Style.ruby_alignment style = "katatsuki"
        in
        let leading = if shoulder then 0 else deficit / 2 in
        (leading, Array.make (max 0 (annotations - 1)) 0)
      | Jis ->
        let shares =
          ruby_shares deficit ((1 :: weights protected 2) @ [ 1 ]) remainder
        in
        if Array.length shares = 0 then (0, [||])
        else
          (shares.(0), Array.init (max 0 (annotations - 1)) (fun index ->
              Ruby_rules.interior_weight protected.(index) shares.(index + 1)))
      | Flush ->
        let shares = ruby_shares deficit (weights protected 1) remainder in
        (0, Array.mapi (fun index share -> Ruby_rules.interior_weight protected.(index) share) shares)
    in
    let cursor = ref 0 in
    let marks = ref [] in
    for index = ann_first to ann_last - 1 do
      marks := (index, !cursor) :: !marks;
      cursor := Num.i32_add !cursor text.clusters.(index).advance;
      let step = index - ann_first in
      if step < Array.length interior then cursor := Num.i32_add !cursor interior.(step)
    done;
    {
      span_construct = construct;
      span_text = text;
      span_anchor = base_first;
      span_delta = leading;
      span_marks = List.rev !marks;
      span_gaps = [];
      span_rooms = [];
      span_distributed = false;
      span_field_excess = 0;
    }
  end
  else begin
    let surplus = Num.i32_sub reading base in
    let single_field =
      method_ = Solid && bases = 1 && base_first > line_start
      && is_line_tab paragraph (base_first - 1)
      && (base_last = line_end || is_line_tab paragraph base_last)
    in
    let protected =
      ruby_solid_pairs paragraph.Paragraph.text style paragraph.Paragraph.writing_mode
        base_first base_last
    in
    let method_ = if bases <= 1 || no_open protected || Option.is_some parallel then Solid else method_ in
    let leading, interior, trailing =
      match method_ with
      | Solid when bases = 1 && base_first = line_start && base_last < line_end
                   && is_line_tab paragraph base_last ->
        (surplus / 2, [||], surplus - (surplus / 2))
      | Solid ->
        let shares = ruby_shares surplus [ 1; 1 ] remainder in
        (shares.(0), Array.make (max 0 (bases - 1)) 0, shares.(1))
      | Jis ->
        let shares = ruby_shares surplus ((1 :: weights protected 2) @ [ 1 ]) remainder in
        if Array.length shares = 0 then (0, [||], 0)
        else
          ( shares.(0),
            Array.init (max 0 (bases - 1)) (fun index ->
                Ruby_rules.interior_weight protected.(index) shares.(index + 1)),
            shares.(Array.length shares - 1) )
      | Flush ->
        let shares = ruby_shares surplus (weights protected 1) remainder in
        (0, Array.mapi (fun index share -> Ruby_rules.interior_weight protected.(index) share) shares, 0)
    in
    let before_hang =
      if method_ <> Solid then { limit = 0; body = 0 }
      else
        ruby_overhang_before paragraph style ~base_first ~line_start ~indent
          ~ruby_em:(annotation_em text ann_first)
    in
    let after_hang =
      if method_ <> Solid then { limit = 0; body = 0 }
      else
        ruby_overhang_after paragraph style ~base_last ~line_end
          ~ruby_em:(annotation_em text (ann_last - 1))
    in
    let gaps =
      ((base_first, Num.i32_sub leading (min leading before_hang.limit))
      :: List.init (Array.length interior) (fun index ->
             (base_first + index + 1, interior.(index))))
      @ [ (base_last, Num.i32_sub trailing (min trailing after_hang.limit)) ]
    in
    let centered = if method_ = Solid then surplus / 2 else leading in
    {
      span_construct = construct;
      span_text = text;
      span_anchor = base_first;
      span_delta = -centered;
      span_marks = solid_marks text ~first:ann_first ~last:ann_last ~start:0;
      span_gaps =
        (if Option.is_some parallel || single_field then []
         else List.filter (fun (_, amount) -> amount > 0) gaps);
      span_rooms =
        [ (base_first, room_under before_hang leading); (base_last, room_under after_hang trailing) ];
      span_distributed = method_ <> Solid;
      span_field_excess = if single_field then surplus else 0;
    }
  end

(** §F's jukugo ruby: the reading of each base character kept with that base character, hanging over what is beside it before anything is moved at all.
    §F.2 states the order: "first try to let ruby characters overhang other base characters associated with the same kanji compound word, then look for adjacent non-base characters to see if they allow ruby to overhang.
    Finally when both approaches still cannot settle the positioning of the ruby characters, combine the method of expanding inter-character spacing of the compound with the previous two."
    The first two are geometry -- a reading may reach a ruby character's em into the base character beside it, and as far as §3.3.8 allows over what is outside the compound -- and the third is the only one that moves anything on the line.
    §F.3 states the third: only a base character carrying more than two ruby characters is opened up at all, the total is shared out over those in proportion to "the number of ruby characters (or the length of ruby characters when set solid)", and each one's share is halved onto both of its own sides -- so a boundary between two of them carries both halves.
    What §F.3 does {i not} state in a form an engine can evaluate is its own first line, "空き量の合計" -- the total.
    Its formula subtracts the overhang from the overflow, and the overhang is a geometric fact about a compound whose base characters have already been moved apart by the very total being computed.
    The total is therefore the {b least} one the compound fits at: {!shortfall} is zero exactly when every reading has somewhere to go, and it is monotone in the total, so the answer is found by bisection rather than by evaluating a formula that refers to its own result.
    Then the readings are placed.
    Each one wants to sit at the head of its own base character, in the katatsuki geometry §F assumes throughout; a reading is pushed later by the one before it, and pulled earlier only as far as the reading after it -- and the compound's own end -- require. *)
let place_jukugo_phonetic (paragraph : Paragraph.t) (style : Style.t) ~(construct : int)
    ~(text : Model.shaped_text) ~(runs : ruby_run list) ~(line_start : int) ~(line_end : int)
    ~(indent : int) : ruby_span =
  let remainder = Style.remainder style in
  let entries = Array.of_list runs in
  let count = Array.length entries in
  let reading =
    Array.map (fun run -> annotation_extent text ~first:run.rr_ann_first ~last:run.rr_ann_last)
      entries
  in
  let base =
    Array.map (fun run -> base_extent paragraph ~first:run.rr_base_first ~last:run.rr_base_last)
      entries
  in
  let expandable = Array.map (fun run -> Num.usub run.rr_ann_last run.rr_ann_first > 2) entries in
  let leading_em index = annotation_em text entries.(index).rr_ann_first in
  let trailing_em index = annotation_em text (entries.(index).rr_ann_last - 1) in
  let before_hang =
    ruby_overhang_before paragraph style ~base_first:entries.(0).rr_base_first ~line_start ~indent
      ~ruby_em:(leading_em 0)
  in
  let after_hang =
    ruby_overhang_after paragraph style ~base_last:entries.(count - 1).rr_base_last ~line_end
      ~ruby_em:(trailing_em (count - 1))
  in

  let geometry (total : int) : int array * int array * int array * int =
    let weights =
      List.filteri (fun index _ -> expandable.(index)) (Array.to_list reading)
    in
    let shares = phonetic_shares total weights remainder in
    let lead = Array.make count 0 and trail = Array.make count 0 in
    let taken = ref 0 in
    for index = 0 to count - 1 do
      if expandable.(index) then begin
        let halves = ruby_shares shares.(!taken) [ 1; 1 ] remainder in
        lead.(index) <- halves.(0);
        trail.(index) <- halves.(1);
        incr taken
      end
    done;
    let start = Array.make count 0 in
    let cursor = ref 0 in
    for index = 0 to count - 1 do
      cursor := Num.i32_add !cursor lead.(index);
      start.(index) <- !cursor;
      cursor := Num.i32_add !cursor (Num.i32_add base.(index) trail.(index))
    done;
    (lead, trail, start, !cursor)
  in
  let shortfall (total : int) : int =
    let _, _, start, finish = geometry total in
    let earliest = Array.make count 0 in
    earliest.(0) <- -before_hang.limit;
    for index = 1 to count - 1 do
      earliest.(index) <-
        max
          (Num.i32_sub (Num.i32_add start.(index - 1) base.(index - 1)) (leading_em index))
          (Num.i32_add earliest.(index - 1) reading.(index - 1))
    done;
    let worst = ref 0 in
    for index = 0 to count - 1 do
      let ceiling =
        if index = count - 1 then Num.i32_add finish after_hang.limit
        else Num.i32_add start.(index + 1) (trailing_em index)
      in
      let over = Num.i32_sub (Num.i32_add earliest.(index) reading.(index)) ceiling in
      if over > !worst then worst := over
    done;
    !worst
  in
  let ceiling_total =
    let sum = ref 0 in
    for index = 0 to count - 1 do
      if expandable.(index) then
        sum := Num.i32_add !sum (max 0 (Num.i32_sub reading.(index) base.(index)))
    done;
    !sum
  in
  let total =
    if shortfall 0 <= 0 then 0
    else if shortfall ceiling_total > 0 then ceiling_total
    else begin
      let low = ref 0 and high = ref ceiling_total in
      while !high - !low > 1 do
        let middle = !low + ((!high - !low) / 2) in
        if shortfall middle <= 0 then high := middle else low := middle
      done;
      !high
    end
  in
  let lead, trail, start, finish = geometry total in
  let latest = Array.make count 0 in
  latest.(count - 1) <- Num.i32_sub (Num.i32_add finish after_hang.limit) reading.(count - 1);
  for index = count - 2 downto 0 do
    latest.(index) <-
      Num.i32_sub
        (min latest.(index + 1) (Num.i32_add start.(index + 1) (trailing_em index)))
        reading.(index)
  done;
  let placed = Array.make count 0 in
  for index = 0 to count - 1 do
    let wanted =
      if index = 0 then start.(0)
      else max start.(index) (Num.i32_add placed.(index - 1) reading.(index - 1))
    in
    placed.(index) <- min wanted latest.(index)
  done;
  let demands = Hashtbl.create 8 in
  let demand ordinal amount =
    if amount > 0 then
      Hashtbl.replace demands ordinal
        (Num.i32_add (Option.value ~default:0 (Hashtbl.find_opt demands ordinal)) amount)
  in
  for index = 0 to count - 1 do
    demand entries.(index).rr_base_first lead.(index);
    demand entries.(index).rr_base_last trail.(index)
  done;
  let marks =
    List.concat
      (List.init count (fun index ->
           solid_marks text ~first:entries.(index).rr_ann_first
             ~last:entries.(index).rr_ann_last
             ~start:(Num.i32_sub placed.(index) placed.(0))))
  in
  let last_end = Num.i32_add placed.(count - 1) reading.(count - 1) in
  {
    span_construct = construct;
    span_text = text;
    span_anchor = entries.(0).rr_base_first;
    span_delta = Num.i32_sub placed.(0) start.(0);
    span_marks = marks;
    span_gaps = Hashtbl.fold (fun ordinal amount out -> (ordinal, amount) :: out) demands [];
    span_rooms =
      [ (entries.(0).rr_base_first, room_under before_hang (Num.i32_sub 0 placed.(0)));
        (entries.(count - 1).rr_base_last, room_under after_hang (Num.i32_sub last_end finish)) ];
    span_distributed = false;
    span_field_excess = 0;
  }

(** Every span of ruby whose base characters this line holds.
    §3.3.7's first paragraph is the dispatch a jukugo compound goes through: "if each run of ruby characters ...
    is less than or equal to two, attach each ruby text to the corresponding base ideographic character", which is §3.3.5's mono ruby, one run at a time.
    Only a compound with a run of three or more is set as a whole, by whichever of §3.3.7's second paragraph's two methods the style names -- and its [group] answer forces §3.3.6's [jis] whatever the document answers for ordinary group ruby (docs/decisions/jukugo-group-layout-distribution.md). *)
let ruby_spans ?inlines (paragraph : Paragraph.t) (style : Style.t) ~stacks ~(line_start : int) ~(line_end : int)
    ~(indent : int) : ruby_span list =
  let runs =
    List.filter
      (fun run -> run.rr_base_first >= line_start && run.rr_base_last <= line_end)
      (ruby_runs paragraph)
  in
  if runs = [] then []
  else begin
    let active =
      if List.exists (is_line_tab paragraph) (List.init (Num.usub line_end line_start) (( + ) line_start))
      then stacks else []
    in
    let group = place_ruby_span ?inlines paragraph style ~stacks:active ~line_start ~line_end ~indent in
    let ordinals = List.sort_uniq compare (List.map (fun run -> run.rr_construct) runs) in
    List.concat_map
      (fun ordinal ->
        let mine = List.filter (fun run -> run.rr_construct = ordinal) runs in
        let first_run = List.hd mine in
        let last_run = List.nth mine (List.length mine - 1) in
        let text = first_run.rr_text in
        let solid run =
          group ~construct:ordinal ~text ~base_first:run.rr_base_first
            ~base_last:run.rr_base_last ~ann_first:run.rr_ann_first ~ann_last:run.rr_ann_last
            ~method_:Solid
        in
        let whole method_ =
          group ~construct:ordinal ~text ~base_first:first_run.rr_base_first
            ~base_last:last_run.rr_base_last ~ann_first:first_run.rr_ann_first
            ~ann_last:last_run.rr_ann_last ~method_
        in
        let short = List.for_all (fun run -> Num.usub run.rr_ann_last run.rr_ann_first <= 2) mine in
        match first_run.rr_kind with
        | Construct.Mono -> List.map solid mine
        | Construct.Group ->
          [ whole (if Style.ruby_group_distribution style = "flush" then Flush else Jis) ]
        | Construct.Jukugo ->
          if short then List.map solid mine
          else if Style.ruby_jukugo_layout style = "group" then [ whole Jis ]
          else
            [
              place_jukugo_phonetic paragraph style ~construct:ordinal ~text ~runs:mine ~line_start
                ~line_end ~indent;
            ])
      ordinals
  end

(** The space each cluster of the line has to be preceded by so that its ruby fits,
    with the position past the last cluster as the extra index.
    Group distributions add their own shares at each boundary.
    Clearance demands at one boundary share the larger amount.
    Rule 1 of §3.3.8 states a prohibition rather than an amount, so each span's own demand is the least the boundary needs for {i that} span's reading to stay off its neighbor, and a boundary that satisfies the larger of two demands satisfies both (docs/decisions/mono-ruby-separation-split.md).
    Two halves of {i one} span -- §F.3's own two sides of one base character -- are added, and are already one demand by the time they get here. *)
let ruby_gaps ~(line_start : int) ~(line_end : int) (spans : ruby_span list) : int array =
  let count = Num.usub line_end line_start in
  let gaps = Array.make (count + 1) 0 in
  let shares = Array.make (count + 1) 0 in
  List.iter
    (fun span ->
      List.iter
        (fun (ordinal, amount) ->
          let local = ordinal - line_start in
          if local >= 0 && local <= count then
            if span.span_distributed then shares.(local) <- Num.i32_add shares.(local) amount
            else gaps.(local) <- max amount gaps.(local))
        span.span_gaps)
    spans;
  Array.map2 Num.i32_add gaps shares

(** How much of the space before each cluster of the line a reading stands over,
    with the position past the last cluster as the extra index. *)
let ruby_rooms ~(line_start : int) ~(line_end : int) (spans : ruby_span list) : int array =
  let rooms = Array.make (Num.usub line_end line_start + 1) 0 in
  let keep (ordinal, room) = rooms.(ordinal - line_start) <- max room rooms.(ordinal - line_start) in
  List.iter (fun span -> List.iter keep span.span_rooms) spans;
  rooms

(** The extra space each boundary of the line takes so that every jidori construct on it occupies the number of cells the caller declared.
    §3.7.3 states three things and the engine answers a fourth.
    "The length for the jidori processing should be defined as a whole number of full-width characters at the size defined for the surrounding text", so the target is the cell count times the paragraph's own em.
    "The jidori text should be adjusted using spacing between characters so that the sides of the text are aligned at the defined length", so both ends are flush and only the boundaries between characters open -- and what is measured is the run from the first character's head to the last one's end, which is why the last character's own trailing space is no part of it.
    And the spacing is shared out evenly rather than in proportion to the ems it falls between, which is what [字間を均等に空け] says and what §3.8.4's [文字サイズ比で均等に] would have said instead.
    The boundaries that open are the ones a line could break at: "positions where line breaks are prohibited: between grouped numerals (cl-24); between Western characters (cl-27); between two inseparable characters (cl-08); and so on.
    These sequences should be treated as a single block", and §3.7.3's own Note reads the space after an opening bracket and the space before a closing bracket out of the adjustment for the same reason.
    That is {!break_is_legal} exactly, §C.3's convention level and all,
    so it is asked rather than restated.
    Where {i no} boundary is open the whole of the extra goes after the last character:
    "if there is only one character, it should be aligned to the left of the jidori block", which is the same sentence about the same situation.
    One bullet of §3.7.3 cannot be read as one locale-independent rule because its two locales disagree: the English says to "add the same spacing to those space characters as is being added to the other characters" and the Japanese says the opposite, that a space takes the extra on one of its two sides and not on both.
    The reference engine opens both sides, the recorded English reading; see README.md,
    "Observable policies with no written source". *)
let jidori_extras (paragraph : Paragraph.t) (style : Style.t) ~(stacks : stack list)
    ~(line_start : int) ~(line_end : int) ~(natural_steps : int array)
    ~(fixed_gaps : int array) ~(constructs : Construct.t array) : int array =
  let count = Num.usub line_end line_start in
  let runs = ruby_runs paragraph in
  let inside_run boundary =
    List.exists (fun run -> run.rr_base_first < boundary && boundary < run.rr_base_last) runs
  in
  let out = Array.make (max count 1) 0 in
  Array.iter
    (fun (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Jidori { cells } -> (
        let first, last = construct.Construct.range in
        let low = max line_start (Paragraph.cluster_index_at_or_after paragraph first) in
        let high = min line_end (Paragraph.cluster_index_at_or_after paragraph last) in
        if high > low then begin
          let natural = ref 0 in
          for ordinal = low to high - 1 do
            natural := Num.i32_add !natural natural_steps.(ordinal - line_start)
          done;
          natural :=
            Num.i32_sub !natural
              (Num.i32_add fixed_gaps.(high - line_start)
                 (Num.i32_sub
                    (cluster_advance_on_line paragraph style (high - 1) ~stacks ~line_start ~line_end)
                    (cluster_body_advance paragraph (high - 1))));
          let target =
            Num.clamp_i32 (i64 cells *| i64 paragraph.Paragraph.text.size.Model.inline)
          in
          let extra = Num.i32_sub target !natural in
          if extra > 0 then begin
            let sites =
              List.filter
                (fun ordinal ->
                  not (is_line_tab paragraph ordinal)
                  && not (is_line_tab paragraph (ordinal + 1))
                  && not (inside_run (ordinal + 1))
                  && break_is_legal paragraph style
                       paragraph.Paragraph.text.clusters.(ordinal + 1).first)
                (List.init (Num.usub (high - 1) low) (fun index -> low + index))
            in
            match sites with
            | [] ->
              if not (List.exists (is_line_tab paragraph) (List.init (high - low) (( + ) low)))
              then out.(high - 1 - line_start) <- Num.i32_add out.(high - 1 - line_start) extra
            | sites ->
              let shares =
                ruby_shares extra (List.map (fun _ -> 1) sites) (Style.remainder style)
              in
              List.iteri
                (fun index ordinal ->
                  out.(ordinal - line_start) <- Num.i32_add out.(ordinal - line_start) shares.(index))
                sites
          end
        end)
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Reference_mark _
      | Construct.Script _ -> ())
    constructs;
  out

(** §3.2's orientation of one ruby character.
    A reading is text set beside text, so it turns the way the line it is beside turns: upright in horizontal composition, upright in vertical composition, and a quarter turn clockwise where the ruby character arrived proportional and is therefore Western text being set as Western text (§3.2.6). *)
let annotation_orientation (paragraph : Paragraph.t) (frame : Model.frame) :
    Model.writing_mode * Layout.transform =
  (paragraph.Paragraph.writing_mode,
   Ruby_rules.annotation_transform paragraph.Paragraph.writing_mode frame)

let ornament_span (paragraph : Paragraph.t) (ordinal : int) (advance : int) : int =
  match tate_chu_yoko_range paragraph ordinal with
  | None -> advance
  | Some _ -> (size_of paragraph paragraph.Paragraph.text.clusters.(ordinal)).Model.block

(** §3.3.9's emphasis dots: one mark per base character, half its size, centered on it.
    "The character size of emphasis dots is the half size of the base characters to be emphasized.
    Emphasis dots are attached to the right of the base characters in vertical writing mode, or above them in horizontal writing mode.
    The center of emphasis dots is aligned with that of the base characters."
    {b What the mark is centered on is the advance the cluster takes on the line, and not the character's own em box.}
    The two are the same number for ordinary full-width text and differ wherever Table 1 puts a space after the character or the shaper measured it proportionally, and JLReq's "center of the base characters" settles neither; see README.md, "Observable policies with no written source".
    So is the block coordinate of a mark on a warichu's second subline: the mark follows its base character along the line and sits above the {i line} rather than above the subline.
    [inlines] are the exact positions of the line's clusters, before any is clamped to the range a response carries, so a mark beside a base past the range stands where the base's exact position puts it and is clamped once (docs/decisions/integer-contract-edges.md). *)
let emphasis_attachments (paragraph : Paragraph.t) ~(line_start : int) ~(line_end : int)
    ~(block_origin : int64) (inlines : int64 array) (advances : int array) :
    Layout.attachment list =
  let out = ref [] in
  Array.iteri
    (fun construct_ordinal (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Emphasis_dots { mark } ->
        let first, last = construct.Construct.range in
        for ordinal = line_start to line_end - 1 do
          let cluster = paragraph.Paragraph.text.clusters.(ordinal) in
          if first <= cluster.first && cluster.last <= last then begin
            let base = size_of paragraph cluster in
            let size =
              { Model.inline = Model.half_of base.Model.inline;
                Model.block = Model.half_of base.Model.block }
            in
            let local = ordinal - line_start in
            let width = ornament_span paragraph ordinal advances.(local) in
            let inline =
              Num.clamp_i32
                (inlines.(local) +| i64 (Num.i32_sub width size.Model.inline / 2))
            in
            out :=
              {
                Layout.attachment_construct = construct_ordinal;
                Layout.attachment_range = (0, 0);
                Layout.attachment_inline = inline;
                Layout.attachment_block =
                  Num.clamp_i32
                    (match paragraph.Paragraph.writing_mode with
                    | Horizontal_tb -> block_origin -| i64 size.Model.block
                    | Vertical_rl -> block_origin +| i64 size.Model.block);
                Layout.attachment_advance = 0;
                Layout.attachment_size = size;
                Layout.attachment_writing_mode = paragraph.Paragraph.writing_mode;
                Layout.attachment_transform = Layout.Identity;
                Layout.attachment_symbol = Some mark;
              }
              :: !out
          end
        done
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
      | Construct.Furiwake _ | Construct.Jidori _ | Construct.Reference_mark _
      | Construct.Script _ -> ())
    paragraph.Paragraph.constructs;
  List.rev !out

let ornament_transform (paragraph : Paragraph.t) (construct : Construct.t)
    (fallback : Layout.transform) : Layout.transform =
  match construct.Construct.kind with
  | Construct.Script _ ->
    let first, last = construct.Construct.range in
    let horizontal =
      Array.exists
        (fun (other : Construct.t) ->
          let start, stop = other.Construct.range in
          other.Construct.kind = Construct.Tate_chu_yoko && start <= first && last <= stop)
        paragraph.Paragraph.constructs
    in
    if paragraph.Paragraph.writing_mode = Vertical_rl && not horizontal then Layout.Rotate_clockwise
    else Layout.Identity
  | Construct.Reference_mark _ | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu
  | Construct.Formula | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _ -> fallback

(** §3.7.1's superscripts and subscripts, and the reference marks §3.9.2 classes beside them: the annotation set solid and centered across the whole complex.
    §3.7.1 leaves the geometry open -- "JIS X 4051 specifies the character size and the block direction positioning of superscripts and subscripts alongside the base character to be implementation definable parameters" -- and the caller states the size, so what is left for the engine is where along the line the annotation sits.
    The reference engine centers it on the complex, the way §3.3.5 centers a reading on its base character, and lets it hang over both neighbors where it is longer than the complex without opening the line at all.
    {b Neither the centering nor the hanging is written down}, and neither reads [ruby.alignment]: §3.3.5's question is about a reading and this is not one.
    See README.md, "Observable policies with no written source".
    What the annotation is centered on is the complex as the line finally set it: from the first base character's own position to the last one's position plus its advance,
    so that a line the adjustment ladders moved the base characters on carries its annotation to where they went.
    That advance carries the space Table 1 states after the complex's last character -- the same reading {!emphasis_attachments} makes of a base character's center.
    Every position is the exact one of [inlines], before any is clamped to the range a response carries, so the complex is measured between where its characters are and each annotation character is clamped once (docs/decisions/integer-contract-edges.md). *)
let ornamented_attachments (paragraph : Paragraph.t) ~(line_start : int) ~(line_end : int)
    ~(block_origin : int64) (inlines : int64 array) (advances : int array) :
    Layout.attachment list =
  let out = ref [] in
  Array.iteri
    (fun construct_ordinal (construct : Construct.t) ->
      let annotation =
        match construct.Construct.kind with
        | Construct.Script { annotation; _ } -> Some (annotation, false)
        | Construct.Reference_mark { annotation } -> Some (annotation, paragraph.Paragraph.on_grid)
        | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
        | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _ -> None
      in
      match annotation with
      | None -> ()
      | Some (text, align_end) ->
        let first, last = construct.Construct.range in
        let low = max line_start (Paragraph.cluster_index_at_or_after paragraph first) in
        let high = min line_end (Paragraph.cluster_index_at_or_after paragraph last) in
        if high > low then begin
          let origin = inlines.(low - line_start) in
          let edge = ref origin in
          for ordinal = low to high - 1 do
            let local = ordinal - line_start in
            let width = ornament_span paragraph ordinal advances.(local) in
            edge := Int64.max !edge (inlines.(local) +| i64 width)
          done;
          let base = !edge -| origin in
          let reading =
            Array.fold_left
              (fun total (cluster : Model.cluster) -> total +| i64 cluster.advance)
              0L text.Model.clusters
          in
          let start =
            if align_end then
              Int64.max 0L (!edge -| reading)
            else origin +| Num.div_trunc (base -| reading) 2L
          in
          let cursor = ref start in
          Array.iter
            (fun (cluster : Model.cluster) ->
              let size = Model.cluster_size text cluster in
              let frame = Model.cluster_frame text cluster in
              let writing_mode, transform = annotation_orientation paragraph frame in
              out :=
                {
                  Layout.attachment_construct = construct_ordinal;
                  Layout.attachment_range = (cluster.first, cluster.last);
                  Layout.attachment_inline = Num.clamp_i32 !cursor;
                  Layout.attachment_block =
                    Num.clamp_i32
                      (match paragraph.Paragraph.writing_mode with
                      | Horizontal_tb -> block_origin -| i64 size.Model.block
                      | Vertical_rl -> block_origin +| i64 size.Model.block);
                  Layout.attachment_advance = cluster.advance;
                  Layout.attachment_size = size;
                  Layout.attachment_writing_mode = writing_mode;
                  Layout.attachment_transform = ornament_transform paragraph construct transform;
                  Layout.attachment_symbol = None;
                }
                :: !out;
              cursor := !cursor +| i64 cluster.advance)
            text.Model.clusters
        end)
    paragraph.Paragraph.constructs;
  List.rev !out

(** The first tab stop past [cursor], searched from [index] onward. *)
let find_tab_stop (paragraph : Paragraph.t) (index : int) (cursor : int64) :
    Paragraph.tab_stop option =
  let rec search position =
    if position >= Array.length paragraph.Paragraph.tab_stops then None
    else
      let stop = paragraph.Paragraph.tab_stops.(position) in
      if lt cursor (i64 stop.Paragraph.position) then Some stop else search (position + 1)
  in
  search index

(** The space between a stacked structure and whatever follows it on the line.
    The structure is one object on the line and Table 1 states the boundary after its last character, so that space stands after the {i block} rather than on the subline the character happens to sit on -- which is why a warichu ending in a comma is a half em clear of what comes next however its two lines came out.
    A structure that ends the line takes nothing, and neither does one ending in a Western word space,
    which §B.2 note 13 has already taken away. *)
let stack_trailing (paragraph : Paragraph.t) (style : Style.t) (stack : stack) ~(line_end : int) :
    int =
  let last = stack.stack_last - 1 in
  if stack.stack_last >= line_end || last < 0 then 0
  else if is_western_word_space paragraph last then 0
  else boundary_space_after paragraph style last

(** The step the cursor takes at each cluster, which is not the same number as the advance wherever a structure occupies one position on the line and sets several things inside it.
    A warichu and a furiwake charge the width of their widest subline to their own last cluster and nothing to the rest: what the line has to make room for is the block,
    and not the sum of the lines inside it. *)
let line_steps (paragraph : Paragraph.t) (style : Style.t) (advances : int array)
    ~(stacks : stack list) ~(line_start : int) ~(line_end : int) : int array =
  let steps = Array.copy advances in
  let put local value =
    if local >= 0 && local < Array.length steps then steps.(local) <- value
  in
  List.iter
    (fun stack ->
      let width = stack_width advances ~line_start stack in
      for ordinal = stack.stack_body_first to stack.stack_body_last - 1 do
        put (ordinal - line_start)
          (if ordinal + 1 = stack.stack_body_last then width else 0)
      done;
      let last = stack.stack_last - 1 - line_start in
      if last >= 0 && last < Array.length steps then
        steps.(last) <-
          Num.i32_add steps.(last) (stack_trailing paragraph style stack ~line_end))
    stacks;
  steps

let resolve_line_tabs ?adjustments (paragraph : Paragraph.t) (style : Style.t) ~(stacks : stack list)
    ~(line_start : int) ~(line_end : int) ~(line_index : int) ~(pads : int array)
    ~(fixed_gaps : int array) (advances : int array) : int64 array * Paragraph.tab_stop option array * bool =
  let count = Array.length advances in
  let steps = line_steps paragraph style advances ~stacks ~line_start ~line_end in
  Option.iter
    (fun deltas -> Array.iteri (fun i step -> steps.(i) <- Num.i32_add step deltas.(i)) steps)
    adjustments;
  let positions = Array.make (count + 1) 0L in
  let stops = Array.make count None in
  let exhausted = ref false in
  positions.(0) <- i64 (line_head_indent paragraph style ~line_start ~line_end ~line_index)
                  +| i64 fixed_gaps.(0);
  for local = 0 to count - 1 do
    let ordinal = line_start + local in
    if is_line_tab paragraph ordinal then begin
      let finish = ref (local + 1) in
      while !finish < count && not (is_line_tab paragraph (line_start + !finish)) do
        incr finish
      done;
      let width = ref 0L in
      for following = local + 1 to !finish - 1 do
        width := !width +| i64 steps.(following)
      done;
      if !finish > local + 1 then width := !width -| i64 pads.(!finish - 1);
      let stop = find_tab_stop paragraph 0 positions.(local) in
      stops.(local) <- stop;
      let distance =
        match stop with
        | None ->
          exhausted := true;
          i64 paragraph.Paragraph.text.size.Model.inline
        | Some stop ->
          let aligned =
            match stop.Paragraph.tab_alignment with
            | Paragraph.Tab_start -> 0L
            | Paragraph.Tab_end -> !width
            | Paragraph.Tab_center -> Int64.div !width 2L
            | Paragraph.Tab_character scalar ->
              let before = ref 0L in
              (try
                 for following = local + 1 to !finish - 1 do
                   let cluster = paragraph.Paragraph.text.clusters.(line_start + following) in
                   if List.mem scalar (Utf8.scalars (piece_of paragraph cluster)) then raise Exit;
                   before := !before +| i64 steps.(following)
                 done
               with Exit -> ());
              if !before = !width +| i64 (if !finish > local + 1 then pads.(!finish - 1) else 0)
              then !width else !before
          in
          max 0L (i64 stop.Paragraph.position -| positions.(local) -| aligned
                  -| i64 pads.(local) -| i64 fixed_gaps.(local + 1))
      in
      advances.(local) <- Num.i32_add fixed_gaps.(local + 1)
                           (Num.i32_add (Num.clamp_i32 distance) pads.(local));
      steps.(local) <- advances.(local)
    end;
    positions.(local + 1) <- positions.(local) +| i64 steps.(local)
  done;
  (positions, stops, !exhausted)

let clear_tab_fields paragraph ~line_start spans positions advances =
  let count = Array.length advances in
  let excess = Array.make (count + 1) 0 in
  List.iter (fun span ->
      let local = span.span_anchor - line_start in
      excess.(local) <- max excess.(local) span.span_field_excess) spans;
  let pressure = Array.make count 0 in
  let shift = ref 0 in
  for local = 0 to count - 1 do
    let ordinal = line_start + local in
    positions.(local) <- positions.(local) +| i64 !shift;
    if is_line_tab paragraph ordinal then begin
      let gap = max 0 (Num.i32_sub advances.(local) !shift) in
      let leading = excess.(local + 1) / 2 in
      pressure.(local) <- (if gap < leading then leading else 0);
      let distance = max gap leading in
      shift := Num.i32_add !shift (Num.i32_sub distance advances.(local));
      advances.(local) <- distance
    end
    else if excess.(local) > 0 then begin
      let after = excess.(local) - (excess.(local) / 2) in
      let end_of_reading = Num.i32_add (cluster_body_advance paragraph ordinal) after in
      let extra = max 0 (Num.i32_sub end_of_reading advances.(local)) in
      pressure.(local) <- extra;
      advances.(local) <- Num.i32_add advances.(local) extra;
      shift := Num.i32_add !shift extra
    end
  done;
  positions.(count) <- positions.(count) +| i64 !shift;
  pressure

let line_advances (paragraph : Paragraph.t) (style : Style.t) ~(stacks : stack list)
    ~(line_start : int) ~(line_end : int) ~(line_index : int) =
  let count = Num.usub line_end line_start in
  let pads = Array.make count 0 in
  let indent = line_head_indent paragraph style ~line_start ~line_end ~line_index in
  let spans = ruby_spans paragraph style ~stacks ~line_start ~line_end ~indent in
  let fixed_gaps = ruby_gaps ~line_start ~line_end spans in
  let initial =
    if count > 1 && is_line_tab paragraph (line_start + 1)
       && List.exists (fun span -> span.span_anchor = line_start && not span.span_distributed) spans
    then begin
      let edges = (fixed_gaps.(0), fixed_gaps.(1)) in
      fixed_gaps.(0) <- 0;
      fixed_gaps.(1) <- 0;
      Some edges
    end else None
  in
  let advances =
    Array.init count (fun local ->
        Num.i32_add fixed_gaps.(local + 1)
          (cluster_advance_on_line paragraph style (line_start + local) ~stacks ~line_start ~line_end))
  in
  let resolve () =
    resolve_line_tabs paragraph style ~stacks ~line_start ~line_end ~line_index ~pads
      ~fixed_gaps advances
  in
  let held = ref [] in
  let trailing high =
    Num.i32_add fixed_gaps.(high)
      (Num.i32_sub
         (cluster_advance_on_line paragraph style (line_start + high - 1) ~stacks ~line_start ~line_end)
         (cluster_body_advance paragraph (line_start + high - 1)))
  in
  let hold_lengths () =
    let ordered = List.rev !held in
    List.iter
      (fun (_, high, _) ->
        advances.(high - 1) <- Num.i32_sub advances.(high - 1) pads.(high - 1);
        pads.(high - 1) <- 0)
      ordered;
    List.iter
      (fun (low, high, want) ->
        let positions, stops, _ = resolve () in
        let tab = ref low in
        for local = low to high - 1 do
          if is_line_tab paragraph (line_start + local) then tab := local
        done;
        let local = !tab in
        let content = positions.(high) -| positions.(local + 1) -| i64 (trailing high)
                      +| i64 fixed_gaps.(local + 1) in
        let required =
          Num.clamp_i32 (max 0L (want -| (positions.(local) -| positions.(low)) -| content))
        in
        let exposure =
          match stops.(local) with
          | None -> Jidori_tabs.Unaffected
          | Some stop ->
            let finish = ref (local + 1) in
            while !finish < count && not (is_line_tab paragraph (line_start + !finish)) do
              incr finish
            done;
            if high = local + 1 then Jidori_tabs.Whole
            else if !finish <= high then Jidori_tabs.Unaffected
            else
              match stop.Paragraph.tab_alignment with
              | Paragraph.Tab_start -> Jidori_tabs.Unaffected
              | Paragraph.Tab_end -> Jidori_tabs.Whole
              | Paragraph.Tab_center ->
                Jidori_tabs.Half (Int64.rem (positions.(!finish) -| positions.(local + 1)) 2L <> 0L)
              | Paragraph.Tab_character scalar ->
                let inside = ref false in
                for following = local + 1 to high - 1 do
                  let cluster = paragraph.Paragraph.text.clusters.(line_start + following) in
                  if List.mem scalar (Utf8.scalars (piece_of paragraph cluster)) then inside := true
                done;
                if !inside then Jidori_tabs.Unaffected else Jidori_tabs.Whole
        in
        let bare_gap = Num.i32_sub advances.(local) fixed_gaps.(local + 1) in
        let gap = max 0 (Num.clamp_i32 (Int64.of_int bare_gap)) in
        let pad = Jidori_tabs.reservation ~required ~gap exposure in
        pads.(high - 1) <- pad;
        advances.(high - 1) <- Num.i32_add advances.(high - 1) pad)
      ordered
  in
  List.iter
    (fun (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Jidori { cells } ->
        let natural_positions, _, _ = resolve () in
        let natural_steps = line_steps paragraph style advances ~stacks ~line_start ~line_end in
        let extras =
          jidori_extras paragraph style ~stacks ~line_start ~line_end ~natural_steps ~fixed_gaps
            ~constructs:[| construct |]
        in
        Array.iteri (fun local extra -> advances.(local) <- Num.i32_add advances.(local) extra) extras;
        let first, last = construct.Construct.range in
        let low = max line_start (Paragraph.cluster_index_at_or_after paragraph first) - line_start in
        let high = min line_end (Paragraph.cluster_index_at_or_after paragraph last) - line_start in
        if high > low then begin
          let have = natural_positions.(high) -| natural_positions.(low) -| i64 (trailing high) in
          let want = i64 (Num.clamp_i32 (i64 cells *| i64 paragraph.Paragraph.text.size.Model.inline)) in
          if List.exists (is_line_tab paragraph)
               (List.init (high - low) (fun local -> line_start + low + local))
          then held := (low, high, max have want) :: !held;
          hold_lengths ()
        end
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Reference_mark _
      | Construct.Script _ -> ())
    (List.sort
       (fun (left : Construct.t) (right : Construct.t) ->
         let key (construct : Construct.t) : bool * int =
           let first, last = construct.Construct.range in
           let low = max line_start (Paragraph.cluster_index_at_or_after paragraph first) in
           let high = min line_end (Paragraph.cluster_index_at_or_after paragraph last) in
           (List.exists (is_line_tab paragraph) (List.init (Num.usub high low) (( + ) low)), first)
         in
         compare (key left) (key right))
       (Array.to_list paragraph.Paragraph.constructs));
  Option.iter (fun (leading, trailing) ->
      fixed_gaps.(0) <- leading;
      fixed_gaps.(1) <- trailing;
      advances.(0) <- Num.i32_add advances.(0) trailing) initial;
  let positions, stops, exhausted = resolve () in
  (match cluster_at paragraph (line_end - 1) with
  | Some mark
    when count > 0 && mark.Model.role = Some Model.Sentence_terminator
         && class_of_cluster paragraph style (line_end - 1) = 4
         && shares_inline_layout_context paragraph (line_end - 1) line_end
         && class_of_cluster paragraph style line_end <> Spec.closing_bracket ->
    let em = (size_of paragraph mark).inline in
    if le (positions.(count) +| i64 em) (i64 paragraph.Paragraph.line_extent) then
      advances.(count - 1) <- Num.i32_add advances.(count - 1) em
  | _ -> ());
  let pressure = clear_tab_fields paragraph ~line_start spans positions advances in
  Option.iter (fun (_, tail_space) ->
      pressure.(0) <- Num.i32_add pressure.(0) tail_space;
      List.iter (fun (low, high, floor) ->
          if low = 0 then begin
            let occupied = positions.(high) -| positions.(low) -| i64 (trailing high) in
            let extra = Num.clamp_i32 (max 0L (floor -| occupied)) in
            pressure.(high - 1) <- Num.i32_add pressure.(high - 1) extra;
            advances.(high - 1) <- Num.i32_add advances.(high - 1) extra;
            for i = high to count do positions.(i) <- positions.(i) +| i64 extra done
          end) !held) initial;
  (advances, exhausted, pads, positions, stops, pressure)

let tab_marker paragraph ~line_start ~last scalar first =
  let rec marker scalar local =
    if local >= last || is_line_tab paragraph (line_start + local) then None
    else
      let cluster = paragraph.Paragraph.text.clusters.(line_start + local) in
      if List.mem scalar (Utf8.scalars (piece_of paragraph cluster)) then Some local
      else marker scalar (local + 1)
  in
  marker scalar first

(** Every attained start or character stop rules out expansion before its anchor. *)
let first_adjustable_boundary paragraph ~line_start positions stops =
  let first = ref 0 in
  let last = Array.length stops in
  Array.iteri (fun local -> function
    | None -> ()
    | Some stop ->
      let anchor = match stop.Paragraph.tab_alignment with
        | Paragraph.Tab_start -> Some (local + 1)
        | Paragraph.Tab_character scalar ->
          tab_marker paragraph ~line_start ~last scalar (local + 1)
        | Paragraph.Tab_end | Paragraph.Tab_center -> None
      in
      match anchor with
      | Some index when positions.(index) = i64 stop.Paragraph.position -> first := index
      | Some _ | None -> ()) stops;
  !first

(** Only the immediately preceding field can move the incoming cursor by the amount assigned.
    An attained end or center stop can absorb an increase until its tab has closed. *)
let prefix_boundary paragraph ~line_start positions stops pads gaps last =
  let rec previous local =
    if local < 0 then 0
    else if not (is_line_tab paragraph (line_start + local)) then previous (local - 1)
    else
      let floor = positions.(local) +| i64 pads.(local) +| i64 gaps.(local + 1) in
      match stops.(local) with
      | None -> local + 1
      | Some _ when positions.(local + 1) = floor -> local + 1
      | Some stop ->
        match stop.Paragraph.tab_alignment with
        | Paragraph.Tab_start -> local + 1
        | Paragraph.Tab_character scalar ->
          Option.value ~default:last (tab_marker paragraph ~line_start ~last scalar (local + 1))
        | Paragraph.Tab_end | Paragraph.Tab_center -> last
  in
  let rec eligible local =
    local > last ||
    (pads.(local) >= 0 && le positions.(local) positions.(local + 1) && eligible (local + 1))
  in
  if le 0L positions.(0) && eligible 0 then previous (last - 1) else last

(** The last centered field can absorb spacing by shortening its tab advance.
    Choose the smaller amount that reaches the measure with the center pinned or the tab closed. *)
let centered_expansion paragraph ~line_start positions stops pads gaps need =
  let count = Array.length stops in
  let rec last_sign index =
    if index < 0 then None
    else if not (is_line_tab paragraph (line_start + index)) then last_sign (index - 1)
    else match stops.(index) with
      | Some stop when stop.Paragraph.tab_alignment = Paragraph.Tab_center && index + 1 < count ->
        let origin = positions.(index + 1) in
        let width = positions.(count) -| origin -| i64 pads.(count - 1) in
        let floor = positions.(index) +| i64 gaps.(index + 1) +| i64 pads.(index) in
        if lt width 0L || lt origin floor
           || origin +| Int64.div width 2L <> i64 stop.Paragraph.position
        then None
        else
          let pinned = (need *| 2L) -| 1L +| Int64.rem width 2L in
          let closed = need +| (origin -| floor) in
          let first = prefix_boundary paragraph ~line_start positions stops pads gaps index in
          let quota = i64 stop.Paragraph.position -| positions.(index) -| 1L in
          Some (index, min64 pinned closed, first, quota, closed)
      | None | Some _ -> None
  in
  last_sign (count - 1)

(** The fitting width after reduction and before expansion.
    Resolving a centered tab again can absorb part of a reduction.
    A tab that finds no stop past the cursor makes the line unmeasurable rather than wrong: the width is [i64::MAX], which the cost function reads as a line that cannot be chosen at all.
    The space a reading forces between two base characters (§3.3.6, §F.3) is part of what the line sets and not an adjustment of it, so it is counted here: a line whose ruby does not fit is a line that is too wide, and the search has to see that before it chooses.
    So is the width of a warichu or a furiwake, which is the whole point of dividing one into sublines: a note that would not fit on the line written straight out fits when it is written on two. *)
let ruby_occupied paragraph ~line_start ~line_end positions spans occupied =
  if not (List.exists (is_line_tab paragraph)
      (List.init (Num.usub line_end line_start) (( + ) line_start))) then occupied
  else
  List.fold_left (fun bound span ->
      let origin = positions.(span.span_anchor - line_start) +| i64 span.span_delta in
      List.fold_left (fun limit (index, offset) ->
          max limit (origin +| i64 offset +| i64 span.span_text.clusters.(index).advance))
        bound span.span_marks)
    occupied spans

let measure_line (paragraph : Paragraph.t) (style : Style.t) ~(start : int) ~(finish : int)
    ~(line_index : int) : int64 =
  let line_start = Paragraph.cluster_index_at_or_after paragraph start in
  let line_end = Paragraph.cluster_index_at_or_after paragraph finish in
  let indent = line_head_indent paragraph style ~line_start ~line_end ~line_index in
  let stacks =
    line_stacks paragraph style ~permitted:(break_is_legal paragraph style) ~line_start ~line_end
  in
  let spans = ruby_spans paragraph style ~stacks ~line_start ~line_end ~indent in
  let rooms = ruby_rooms ~line_start ~line_end spans in
  let fixed_gaps = ruby_gaps ~line_start ~line_end spans in
  let advances, exhausted, pads, positions, stops, _ =
    line_advances paragraph style ~stacks ~line_start ~line_end ~line_index
  in
  let steps = line_steps paragraph style advances ~stacks ~line_start ~line_end in
  let natural = Array.fold_left (fun at step -> at +| i64 step)
      (i64 indent +| i64 fixed_gaps.(0)) steps in
  let natural = ruby_occupied paragraph ~line_start ~line_end positions spans natural in
  let available = i64 paragraph.Paragraph.line_extent in
  if exhausted then Num.i64_max
  else if le natural available then natural
  else if not (Array.exists Option.is_some stops) then
    width_after_available_reduction paragraph style ~start ~finish ~rooms natural available
  else
    let count = Array.length advances in
    let adjustments = Array.make count 0 in
    prepare_line_reductions paragraph style ~line_start ~line_end ~rooms (natural -| available)
      adjustments;
    let positions, _, incomplete =
      resolve_line_tabs ~adjustments paragraph style ~stacks ~line_start ~line_end ~line_index
        ~pads ~fixed_gaps advances
    in
    if incomplete then Num.i64_max
    else
      let occupied = ruby_occupied paragraph ~line_start ~line_end positions spans positions.(count) in
      occupied -| hanging_amount paragraph style ~line_end occupied available

(** §3.2's orientation of one cluster.
    Horizontal composition sets everything upright, and a cluster's own writing mode is the paragraph's.
    Vertical composition has three answers.
    A tate-chu-yoko member is set horizontally (§3.2.5), so it carries the {i other} writing mode and the transform that says the line turned it.
    A proportional cluster is a Western character being set as Western text and is rotated a quarter turn clockwise (§3.2.6).
    Everything else -- which includes a Western character in a full-em or a half-em frame, because §3.2.4 reads a fixed-width Western character as quasi-Japanese -- stands upright.
    The run is the same one {!class_of_cluster} asks about, so a cluster the construct covers only part of is not a member here either: one rule decides whether a cluster is inside a run, and the class, the orientation, the spacing and the geometry all follow it. *)
let local_orientation (paragraph : Paragraph.t) (ordinal : int) (frame : Model.frame) :
    Model.writing_mode * Layout.transform =
  if paragraph.Paragraph.writing_mode = Horizontal_tb then (Horizontal_tb, Layout.Identity)
  else if tate_chu_yoko_range paragraph ordinal <> None then
    (Horizontal_tb, Layout.Tate_chu_yoko)
  else if frame = Proportional
          || enclosing paragraph ordinal (function
               | Construct.Script _ -> true
               | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
               | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _
               | Construct.Reference_mark _ -> false) <> None
  then (Vertical_rl, Layout.Rotate_clockwise)
  else (Vertical_rl, Layout.Identity)

(** Where every ruby character of the line ends up.
    §3.3.4 puts ruby above its base characters in horizontal composition and to their right in vertical composition.
    Those are opposite directions along the block axis and one sign covers both, because the block axis itself reverses: a horizontal paragraph's lines advance down it and a vertical one's advance right to left along it, so "the side the next line is not on" is [-] in the first case and [+] in the second.
    The coordinate reported is the reading's own far edge, one ruby block em off the line's block origin.
    A reading is measured from its anchor's exact position in [inlines], before any is clamped to the range a response carries, so a reading beside a base past the range stands where the base's exact position puts it and each of its characters is clamped once (docs/decisions/integer-contract-edges.md). *)
let ruby_attachments (paragraph : Paragraph.t) (spans : ruby_span list) ~(line_start : int)
    ~(block_origin : int64) (inlines : int64 array) : Layout.attachment list =
  List.concat_map
    (fun span ->
      let text = span.span_text in
      let local = span.span_anchor - line_start in
      let anchor = if local >= 0 && local < Array.length inlines then inlines.(local) else 0L in
      let start = anchor +| i64 span.span_delta in
      List.map
        (fun (index, offset) ->
          let cluster = text.clusters.(index) in
          let size = Model.cluster_size text cluster in
          let frame = Model.cluster_frame text cluster in
          let writing_mode, transform = annotation_orientation paragraph frame in
          {
            Layout.attachment_construct = span.span_construct;
            Layout.attachment_range = (cluster.first, cluster.last);
            Layout.attachment_inline = Num.clamp_i32 (start +| i64 offset);
            Layout.attachment_block =
              Num.clamp_i32
                (match paragraph.Paragraph.writing_mode with
                | Horizontal_tb -> block_origin -| i64 size.block
                | Vertical_rl -> block_origin +| i64 size.block);
            Layout.attachment_advance = cluster.advance;
            Layout.attachment_size = size;
            Layout.attachment_writing_mode = writing_mode;
            Layout.attachment_transform = transform;
            Layout.attachment_symbol = None;
          })
        span.span_marks)
    spans

(** A line's cost, or an arrangement's: the pair docs/decisions/line-break-cost.md compares.
    [overrun] is how far the lines run past the measure, in the paragraph's own unit and unscaled, and [rest] is everything else: the weighted square of each line's shortfall and the four charges.
    Both are non-negative native integers bounded by {!Num.cost_ceiling}, and {!cost_precedes} compares [overrun] first. *)
type cost = {
  overrun : int;
  rest : int;
}

(** What reaching candidate 0, the head of the paragraph, costs. *)
let no_cost = { overrun = 0; rest = 0 }

(** Two costs one after the other: each component summed, and stopped at the ceiling. *)
let add_cost (left : cost) (right : cost) : cost =
  { overrun = Num.cadd left.overrun right.overrun; rest = Num.cadd left.rest right.rest }

(** Whether [left] is strictly cheaper than [right]: the smaller overrun, and only between equal overruns the smaller rest.
    No rest makes up for a larger overrun, at any magnitude and over any number of lines.
    §3.8.1 makes every line's fitting the line length a necessity and a loose line only a matter of texture, and a single number with a surcharge on the overrun cannot say that, because enough loose lines outweigh any finite surcharge. *)
let cost_precedes (left : cost) (right : cost) : bool =
  left.overrun < right.overrun || (left.overrun = right.overrun && left.rest < right.rest)

(** How far a line whose width is [width] once its reduction is spent runs past [measure]: the page's [v].
    It is counted exactly, in the paragraph's own unit, and stops only at the ceiling: a square or a cap would prefer piling every cluster that cannot fit onto one line, and scaling it to the em could round a real overrun to none. *)
let line_overrun ~(width : int64) ~(measure : int64) : int =
  if le width measure then 0
  else
    let excess = width -| measure in
    if lt (i64 Num.cost_ceiling) excess then Num.cost_ceiling else Int64.to_int excess

(** How far a line whose width is [width] falls short of [measure], in parts: the page's [s].

    A part is a 720th of the paragraph's em [em], the resolution in which every fraction of an em JLReq names is exact (docs/adr/0007-two-scalars-and-the-fixed-point-unit.md), and the shortfall is rounded to the nearest part with a half rounded up.
    §2.4.2 designs the line length as a whole number of the character size, so the em is the ruler a line's miss is read on, and the same paragraph set at any number of units to the em counts the same parts.
    A shortfall of more than a thousand ems counts as a thousand ems, so the count is at most 720,000. *)
let shortfall_parts ~(em : int) ~(width : int64) ~(measure : int64) : int =
  if le measure width then 0
  else
    let miss = Int64.to_int (min64 (measure -| width) (Int64.mul 1_000L (i64 em))) in
    ((1_440 * miss) + em) / (2 * em)

(** A line's badness: the square of its shortfall in parts, weighed by where the line stands.
    The last line's square counts once, because §3.8.1 lets its end fall short of the alignment position.
    Any other line's counts a hundred times under [least-adjustment] and two hundred under [even-texture], which is the whole of the difference between the two answers of [adjustment.preference] (docs/decisions/adjustment-preference.md).
    A line that fits, or that runs past the measure, falls short by nothing and costs nothing here. *)
let line_badness (parts : int) (is_last : bool) (preference : string) : int =
  let square = Num.cmul parts parts in
  if is_last then square
  else if String.equal preference "even-texture" then Num.cmul 200 square
  else Num.cmul 100 square

(** What ending a line at a break the caller declared discretionary costs: about what a line that is not the last costs under [least-adjustment] when it is 0.316 em short, the square root of a tenth of an em. *)
let discretionary_charge = 5_184_000

(** What a break inside a warichu costs for each cluster by which the note's two sides differ: what a line that is not the last costs one em short. *)
let warichu_charge_per_cluster = 51_840_000

(** What a break inside an independent formula line costs before a math operator (cl-18): what a line that is not the last costs ten ems short. *)
let formula_charge_before_operator = 5_184_000_000

(** What a break inside an independent formula line costs before a character of neither of §3.7.4's classes: what a line that is not the last costs the square root of two hundred ems short. *)
let formula_charge_elsewhere = 10_368_000_000

(** What a last line costs, in the second search only, for each cluster by which it falls short of the widow minimum: what a line that is not the last costs the square root of a thousand ems short. *)
let widow_charge_per_cluster = 51_840_000_000

(** §3.5.4's widow, charged the way docs/decisions/widow-threshold.md's third reading asks: in proportion to the clusters by which the last line falls short of the minimum rather than flat, so that the search still prefers a last line that falls short by less over one that falls short by more.
    It is part of the rest, so it never outweighs an overrun, and it is charged only in the second of the two searches {!compose} makes. *)
let widow_penalty (widow : Paragraph.widow) (paragraph : Paragraph.t) ~(start : int)
    ~(finish : int) : int =
  match widow with
  | Paragraph.No_widow -> 0
  | Paragraph.Minimum_clusters minimum ->
    let count =
      Num.usub
        (Paragraph.cluster_index_at_or_after paragraph finish)
        (Paragraph.cluster_index_at_or_after paragraph start)
    in
    Num.cmul (Num.usub minimum count) widow_charge_per_cluster

(** §3.4.3's balance: a break inside a warichu is charged for how unevenly it divides the note, counted in clusters and not in advances (docs/decisions/stacked-structure-geometry.md).
    Each warichu whose range strictly contains the break is charged once, so a break inside nested warichu pays for each of them. *)
let warichu_break_penalty (paragraph : Paragraph.t) (offset : int) : int =
  Array.fold_left
    (fun total (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Warichu ->
        let first, last = construct.Construct.range in
        if first < offset && offset < last then
          let start = Paragraph.cluster_index_at_or_after paragraph first in
          let split = Paragraph.cluster_index_at_or_after paragraph offset in
          let finish = Paragraph.cluster_index_at_or_after paragraph last in
          let before = Num.usub split start and after = Num.usub finish split in
          Num.cadd total (Num.cmul (abs (before - after)) warichu_charge_per_cluster)
        else total
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _
      | Construct.Reference_mark _ | Construct.Script _ -> total)
    0 paragraph.Paragraph.constructs

(** §3.7.4: a formula set on its own line breaks before a math symbol (cl-17) for preference, before a math operator (cl-18) reluctantly, and anywhere else only under duress.
    The character immediately after the break decides, asked about cl-17 first; a formula that does not span the whole paragraph charges nothing.
    That character is the cluster beginning at [offset], and it is a math symbol or a math operator only when its source text is a single scalar Appendix A lists in the class, looked up with the Wide and Narrow fold, as {!is_math_token_cluster} decides the width and spacing of a formula's cluster: a cluster of more than one scalar is neither, whatever its first scalar is (docs/decisions/line-break-cost.md). *)
let formula_break_penalty (paragraph : Paragraph.t) (offset : int) : int =
  let source = paragraph.Paragraph.text.source in
  let length = String.length source in
  let independent =
    Array.exists
      (fun (construct : Construct.t) ->
        match construct.Construct.kind with
        | Construct.Formula ->
          let first, last = construct.Construct.range in
          first = 0 && last = length && first < offset && offset < last
        | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu
        | Construct.Emphasis_dots _ | Construct.Furiwake _ | Construct.Jidori _
        | Construct.Reference_mark _ | Construct.Script _ -> false)
      paragraph.Paragraph.constructs
  in
  if not independent then 0
  else
    let after =
      match cluster_at paragraph (Paragraph.cluster_index_at_or_after paragraph offset) with
      | Some cluster -> single_scalar paragraph cluster
      | None -> None
    in
    match after with
    | Some scalar when Construct.is_math_symbol scalar -> 0
    | Some scalar when Construct.is_math_operator scalar -> formula_charge_before_operator
    | _ -> formula_charge_elsewhere
type candidate = {
  candidate_offset : int;
  candidate_mandatory : bool;
  candidate_discretionary : bool;
}

(** A reached candidate: the least cost at which any arrangement reaches it, the earliest start from which a line reaches it at that cost, and how many lines the arrangement through that start has. *)
type node = {
  cost : cost;
  previous : int;
  line_count : int;
}

(** §3.6.3's fourth case, as a place the line may end.
    "If there is no tab position corresponding to the target string, the string should be set from the tab position of the next line" -- so a tab whose stops the line has already run past does not stay where it is and take a default width.
    It goes to the next line, and takes the text it aligns with it.
    The search is where that happens: a tab sign is a place the line may end, whether or not the caller stated a break there, and {!measure_line} makes any line that keeps a stopless tab immeasurably wide, so the ending is chosen wherever the stops have run out and nowhere else.
    {!break_is_legal} already lets a line end before a tab -- §3.6.3's cut is the tab's own and answers to no character class,
    which is why it can leave an opening bracket at the line end.
    A sign standing at a boundary {!Paragraph.break_blocked} rejects is the exception,
    and for the same reason: the cut is not a break opportunity but a line boundary,
    and there is no boundary there.
    Emphasis dots deliberately do not block their per-character boundaries.
    A sign inside a warichu or a furiwake is not even a sign of this line ({!is_line_tab}), so it never runs any stops out to begin with.
    A tab at offset zero is the head candidate already, and a caller who stated a break there has said the same thing twice; both are dropped so that no two candidates name one offset. *)
let tab_candidates (paragraph : Paragraph.t) (stated : int list) : candidate list =
  let clusters = paragraph.Paragraph.text.Model.clusters in
  Array.to_list clusters
  |> List.mapi (fun ordinal (cluster : Model.cluster) -> (ordinal, cluster))
  |> List.filter_map (fun (ordinal, (cluster : Model.cluster)) ->
         let offset = cluster.Model.first in
         if
           (not (is_line_tab paragraph ordinal))
           || offset = 0
           || List.mem offset stated
           || Paragraph.break_blocked paragraph offset
         then None
         else
           Some
             {
               candidate_offset = offset;
               candidate_mandatory = false;
               candidate_discretionary = false;
             })
let prepare_candidates (paragraph : Paragraph.t) : candidate array =
  let head =
    { candidate_offset = 0; candidate_mandatory = true; candidate_discretionary = false }
  in
  let rest =
    List.filter_map
      (fun (opportunity : Paragraph.break_opportunity) ->
        if is_internal_furiwake_offset paragraph opportunity.Paragraph.offset then None
        else
          Some
            {
              candidate_offset = opportunity.Paragraph.offset;
              candidate_mandatory = Paragraph.is_mandatory opportunity;
              candidate_discretionary = Paragraph.is_discretionary opportunity;
            })
      (Array.to_list paragraph.Paragraph.breaks)
  in
  let stated = List.map (fun candidate -> candidate.candidate_offset) rest in
  let ordered =
    List.sort
      (fun left right -> compare left.candidate_offset right.candidate_offset)
      (rest @ tab_candidates paragraph stated)
  in
  Array.of_list (head :: ordered)

(** What one line costs, from candidate [start] to candidate [finish]: docs/decisions/line-break-cost.md's pair, term for term.
    The line's width is read once its reduction is spent and before anything is expanded ({!width_after_available_reduction}), so the paragraph's alignment takes no part in it.
    [line_index] matters only for whether the line is the paragraph's first, the one thing about its position its width reads, and [widow] is the minimum in force: {!Paragraph.No_widow} in the first of {!compose}'s two searches.
    A line that cannot be measured runs the whole ceiling past the measure and falls short by nothing, so it costs its charges and nothing else in the rest. *)
let line_cost (paragraph : Paragraph.t) (style : Style.t) (widow : Paragraph.widow)
    ~(start : candidate) ~(finish : candidate) ~(line_index : int) ~(is_last : bool) : cost =
  let start_offset = start.candidate_offset and finish_offset = finish.candidate_offset in
  let measure = i64 paragraph.Paragraph.line_extent in
  let charges =
    List.fold_left Num.cadd
      (if finish.candidate_discretionary then discretionary_charge else 0)
      [
        warichu_break_penalty paragraph finish_offset;
        formula_break_penalty paragraph finish_offset;
        (if is_last then widow_penalty widow paragraph ~start:start_offset ~finish:finish_offset
         else 0);
      ]
  in
  let measured =
    measure_line paragraph style ~start:start_offset ~finish:finish_offset ~line_index
  in
  if Int64.equal measured Num.i64_max then { overrun = Num.cost_ceiling; rest = charges }
  else
    let width = measured in
    let parts = shortfall_parts ~em:paragraph.Paragraph.text.size.inline ~width ~measure in
    {
      overrun = line_overrun ~width ~measure;
      rest = Num.cadd (line_badness parts is_last (Style.adjustment_preference style)) charges;
    }

(** The least-cost arrangement of the paragraph, as the node every candidate is reached at.
    A candidate is reached when some line ends at it from a reached start, and one that may not end a line is never reached; reaching is the node's presence, never a cost.
    The contenders for a candidate are every reached start below it with no mandatory candidate strictly between the two, tried from the head upward, and a kept node is replaced only by a strictly cheaper one ({!cost_precedes}).
    Every contender is weighed and none is skipped on a bound: the page defines the answer as this search run in full, so the floor it states for a search that prunes asks nothing of this one.
    Weighing them all asks nothing of how narrow a line can be, so the search needs no floor of its own and each line is costed at the width {!measure_line} sets it at, the one em a sentence-final mark carries to a line head counted at zero as the Western word space is.
    The final candidate is always reached, because breaking at every mandatory candidate and nowhere else is always an arrangement. *)
let search (paragraph : Paragraph.t) (style : Style.t) (widow : Paragraph.widow)
    (candidates : candidate array) : node option array =
  let count = Array.length candidates in
  let nodes = Array.make count None in
  nodes.(0) <- Some { cost = no_cost; previous = 0; line_count = 0 };
  for finish = 1 to count - 1 do
    let candidate = candidates.(finish) in
    if candidate.candidate_mandatory || break_is_legal paragraph style candidate.candidate_offset
    then
      for start = 0 to finish - 1 do
        match nodes.(start) with
        | None -> ()
        | Some reached ->
          let blocked = ref false in
          for between = start + 1 to finish - 1 do
            if candidates.(between).candidate_mandatory then blocked := true
          done;
          if not !blocked then begin
            let line =
              line_cost paragraph style widow ~start:candidates.(start) ~finish:candidate
                ~line_index:reached.line_count ~is_last:(finish + 1 = count)
            in
            let total = add_cost reached.cost line in
            let cheaper =
              match nodes.(finish) with
              | None -> true
              | Some kept -> cost_precedes total kept.cost
            in
            if cheaper then
              nodes.(finish) <-
                Some { cost = total; previous = start; line_count = reached.line_count + 1 }
          end
      done
  done;
  nodes

(** The candidates of the arrangement {!search} chose, from the head to the end of the text. *)
let backtrack (nodes : node option array) : int array =
  let rec walk cursor chosen =
    if cursor = 0 then cursor :: chosen
    else
      match nodes.(cursor) with
      | Some node -> walk node.previous (cursor :: chosen)
      | None ->
        invalid_arg "Pipeline.backtrack: a candidate on the chosen arrangement was not reached"
  in
  Array.of_list (walk (Array.length nodes - 1) [])

let below_base (paragraph : Paragraph.t) (mark : Layout.attachment) =
  match paragraph.Paragraph.constructs.(mark.Layout.attachment_construct).Construct.kind with
  | Construct.Script { position = Construct.Subscript; _ } -> true
  | Construct.Script { position = Construct.Superscript; _ }
  | Construct.Tate_chu_yoko | Construct.Formula | Construct.Ruby _ | Construct.Warichu
  | Construct.Furiwake _ | Construct.Jidori _ | Construct.Emphasis_dots _
  | Construct.Reference_mark _ -> false

let annotation_bands paragraph marks =
  List.fold_left (fun (before,after) (mark : Layout.attachment) ->
      let depth = mark.Layout.attachment_size.Model.block in
      if below_base paragraph mark then before, max after depth
      else max before depth, after) (0,0) marks

let interlinear_before paragraph (line : Layout.line) =
  fst (annotation_bands paragraph line.Layout.attachments)

let reserved_depth paragraph (line : Layout.line) depth =
  let before,after = annotation_bands paragraph line.Layout.attachments in
  Num.clamp_i32 (depth -| i64 before -| i64 after)

let body_depth paragraph (line : Layout.line) =
  reserved_depth paragraph line (i64 line.Layout.block_extent)

(** A line as {!place_line} sets it, with the two numbers the rest of composition reads whole where the line reports them clamped (docs/decisions/integer-contract-edges.md). *)
type placed_line = {
  line : Layout.line;
  width : int64;
      (** The line's exact width, which its [inline_extent] is clamped from and [layout.overfull] reads. *)
  depth : int64;
      (** The line's exact block extent, which its [block_extent] is clamped from and the block origins of the lines after it are summed from. *)
}

(** The line of the clusters from [line_start] up to [line_end], whose block origin is exactly [block_origin].
    Every block coordinate on the line is its exact value, computed from that exact origin and clamped on its own.
    One computed from the clamped origin would be wrong wherever the origin is past the edge of the [i32] range and something on the line stands back toward it, as a warichu taller than its line does.
    So is every inline position: each cluster's exact position is kept beside the one it reports, and every annotation is set from its base's exact position, because a reading or a mark can stand back toward the start of the line from a base past the edge. *)
let place_line (paragraph : Paragraph.t) (style : Style.t) ~(line_start : int) ~(line_end : int)
    ~(line_index : int) ~(block_origin : int64) ~(is_last : bool) : placed_line =
  let text = paragraph.Paragraph.text in
  let count = Num.usub line_end line_start in
  let stacks =
    line_stacks paragraph style ~permitted:(break_is_legal paragraph style) ~line_start ~line_end
  in
  let advances, _, pads, positions, stops, pressure =
    line_advances paragraph style ~stacks ~line_start ~line_end ~line_index
  in
  let indent = line_head_indent paragraph style ~line_start ~line_end ~line_index in
  let spans = ruby_spans paragraph style ~stacks ~line_start ~line_end ~indent in
  let gaps = ruby_gaps ~line_start ~line_end spans in
  let steps = line_steps paragraph style advances ~stacks ~line_start ~line_end in
  let line_extent =
    let extent = ref text.size.Model.block in
    List.iter
      (fun stack ->
        if stack.stack_in_extent then begin
          let height = stack_height paragraph stack in
          if height > !extent then extent := height
        end)
      stacks;
    let inside ordinal =
      List.exists
        (fun stack -> ordinal >= stack.stack_body_first && ordinal < stack.stack_body_last)
        stacks
    in
    for ordinal = line_start to line_end - 1 do
      if not (inside ordinal) then
        match tate_chu_yoko_range paragraph ordinal with
        | Some (first, last) ->
          if ordinal = first then begin
            let width = tate_chu_yoko_run_width paragraph ~first ~last in
            if width > !extent then extent := width
          end
        | None -> (
          match cluster_at paragraph ordinal with
          | Some cluster ->
            let size = size_of paragraph cluster in
            if size.Model.block > !extent then extent := size.Model.block
          | None -> ())
    done;
    !extent
  in
  let stack_inline = Array.make (max count 1) 0 in
  let stack_block = Array.make (max count 1) 0 in
  let in_stack = Array.make (max count 1) false in
  let stack_head = Array.make (max count 1) false in
  List.iter
    (fun stack ->
      let head = stack.stack_body_first - line_start in
      if head >= 0 && head < count then stack_head.(head) <- true;
      let offsets = stack_offsets paragraph ~extent:line_extent stack in
      Array.iteri
        (fun index (first, last) ->
          let offset = ref 0 in
          for ordinal = first to last - 1 do
            let local = ordinal - line_start in
            if local >= 0 && local < count then begin
              in_stack.(local) <- true;
              stack_inline.(local) <- !offset;
              stack_block.(local) <-
                Num.clamp_i32
                  (match paragraph.Paragraph.writing_mode with
                  | Horizontal_tb -> block_origin +| i64 offsets.(index)
                  | Vertical_rl -> block_origin -| i64 offsets.(index));
              offset := Num.i32_add !offset advances.(local)
            end
          done)
        stack.stack_sublines)
    stacks;
  let content_width =
    Array.fold_left (fun sum step -> sum +| i64 step) (i64 indent +| i64 gaps.(0)) steps
  in
  let content_width = ruby_occupied paragraph ~line_start ~line_end positions spans content_width in
  let remaining = i64 paragraph.Paragraph.line_extent -| content_width in
  let non_negative = if lt remaining 0L then 0L else remaining in
  let alignment_offset =
    match paragraph.Paragraph.alignment with
    | Paragraph.Start | Paragraph.Justify -> 0L
    | Paragraph.Center -> Int64.div non_negative 2L
    | Paragraph.End -> non_negative
  in
  let justify =
    paragraph.Paragraph.alignment = Paragraph.Justify
    && (not is_last) && lt 0L remaining && count > 1
  in
  let adjustments = Array.make (max count 1) 0 in
  let center =
    if justify then centered_expansion paragraph ~line_start positions stops pads gaps remaining
    else None
  in
  if count > 0 && lt remaining 0L then
    prepare_line_reductions paragraph style ~line_start ~line_end
      ~rooms:(ruby_rooms ~line_start ~line_end spans) (Num.sabs remaining) adjustments
  else if justify then begin
    let first = first_adjustable_boundary paragraph ~line_start positions stops in
    let sites = expansion_sites paragraph style ~line_start ~line_end
                |> List.filter (fun site -> site.grow_boundary >= first) in
    match center with
    | None -> prepare_line_expansions style sites remaining adjustments
    | Some (index, amount, first, quota, closed) ->
      let suffix = List.filter (fun site -> site.grow_boundary > index) sites in
      prepare_line_expansions style suffix amount adjustments;
      let used = Array.fold_left (fun total value -> total +| i64 value) 0L adjustments in
      if lt used amount && first < index then begin
        let prefix = List.filter
            (fun site -> first <= site.grow_boundary && site.grow_boundary < index)
            sites in
        prepare_line_expansions style prefix (min64 quota (closed -| used)) adjustments
      end
  end;
  if (lt remaining 0L || justify) && Array.length paragraph.Paragraph.tab_stops > 0 then begin
    ignore (resolve_line_tabs ~adjustments paragraph style ~stacks ~line_start ~line_end
              ~line_index ~pads ~fixed_gaps:gaps advances);
    Array.iteri (fun i advance ->
      if is_line_tab paragraph (line_start + i) then steps.(i) <- advance) advances
  end;
  let placed = ref [] in
  let cursor = ref (i64 indent +| i64 gaps.(0) +| alignment_offset) in
  let block_extent = ref text.size.block in
  List.iter
    (fun stack ->
      if stack.stack_in_extent then begin
        let height = stack_height paragraph stack in
        if height > !block_extent then block_extent := height
      end)
    stacks;
  let stack_origin = ref 0L in
  let inlines = Array.make (max count 1) 0L in
  for local = 0 to count - 1 do
    let ordinal = line_start + local in
    let cluster = text.clusters.(ordinal) in
    let size = size_of paragraph cluster in
    let frame = frame_of paragraph cluster in
    if stack_head.(local) then stack_origin := !cursor;
    let block, advance =
      if in_stack.(local) then
        (stack_block.(local),
         cluster_advance_on_line paragraph style ordinal ~stacks ~line_start ~line_end)
      else
        match tate_chu_yoko_range paragraph ordinal with
        | Some (first, last) ->
          if ordinal = first then begin
            let width = tate_chu_yoko_run_width paragraph ~first ~last in
            if width > !block_extent then block_extent := width
          end;
          let offset =
            tate_chu_yoko_member_offset paragraph ordinal ~first ~last ~extent:line_extent
          in
          (Num.clamp_i32 (block_origin +| i64 offset), cluster.advance)
        | None ->
          if size.block > !block_extent then block_extent := size.block;
          (Num.clamp_i32 block_origin, Num.i32_sub advances.(local) pressure.(local))
    in
    let inline =
      if in_stack.(local) then !stack_origin +| i64 stack_inline.(local) else !cursor
    in
    let writing_mode, transform = local_orientation paragraph ordinal frame in
    inlines.(local) <- inline;
    placed :=
      {
        Layout.origin = Layout.From_cluster ordinal;
        Layout.range = (cluster.first, cluster.last);
        Layout.inline = Num.clamp_i32 inline;
        Layout.block;
        Layout.advance;
        Layout.size = size;
        Layout.frame = frame;
        Layout.writing_mode = writing_mode;
        Layout.transform = transform;
      }
      :: !placed;
    cursor := !cursor +| i64 steps.(local);
    cursor := !cursor +| i64 adjustments.(local)
  done;
  let attachments =
    let positioned = ruby_spans ~inlines paragraph style ~stacks ~line_start ~line_end ~indent in
    ruby_attachments paragraph positioned ~line_start ~block_origin inlines
    @ emphasis_attachments paragraph ~line_start ~line_end ~block_origin inlines advances
    @ ornamented_attachments paragraph ~line_start ~line_end ~block_origin inlines advances
  in
  let overhead,trailing = annotation_bands paragraph attachments in
  let shift =
    if overhead = 0 then 0
    else
      match paragraph.Paragraph.writing_mode with
      | Horizontal_tb -> overhead
      | Vertical_rl -> -overhead
  in
  let clusters =
    if shift = 0 then List.rev !placed
    else
      List.rev_map
        (fun (cluster : Layout.placement) ->
          { cluster with Layout.block = Num.i32_add cluster.Layout.block shift })
        !placed
  in
  let attachments =
    List.map
      (fun (mark : Layout.attachment) ->
        let displacement =
          if below_base paragraph mark then i64 overhead +| i64 !block_extent
          else i64 overhead -| i64 mark.Layout.attachment_size.Model.block in
        let position = match paragraph.Paragraph.writing_mode with
          | Horizontal_tb -> block_origin +| displacement
          | Vertical_rl -> block_origin -| displacement in
        { mark with Layout.attachment_block = Num.clamp_i32 position })
      attachments
  in
  let range =
    if count = 0 then (0, 0)
    else (text.clusters.(line_start).first, text.clusters.(line_end - 1).last)
  in
  let occupied = ruby_occupied paragraph ~line_start ~line_end inlines spans !cursor -| alignment_offset in
  let hanging =
    hanging_amount paragraph style ~line_end occupied (i64 paragraph.Paragraph.line_extent)
  in
  let width = occupied -| hanging in
  let depth = i64 !block_extent +| i64 overhead +| i64 trailing in
  let line =
    {
      Layout.line_range = range;
      Layout.inline_origin = Num.clamp_i32 alignment_offset;
      Layout.block_origin = Num.clamp_i32 block_origin;
      Layout.inline_extent = Num.clamp_i32 width;
      Layout.block_extent = Num.clamp_i32 depth;
      Layout.clusters;
      Layout.attachments = List.stable_sort Ruby_rules.attachment_order attachments;
      Layout.trims =
        (let out = ref [] in
         for ordinal = line_end - 1 downto line_start do
           let before, after = frame_trim paragraph ordinal in
           if after > 0 then
             out :=
               {
                 Layout.trim_cluster = ordinal;
                 Layout.trim_amount = after;
                 Layout.trim_before = false;
                 Layout.trim_rule = "3.1.2";
               }
               :: !out;
           if before > 0 then
             out :=
               {
                 Layout.trim_cluster = ordinal;
                 Layout.trim_amount = before;
                 Layout.trim_before = true;
                 Layout.trim_rule = "3.1.2";
               }
               :: !out
         done;
         !out);
    }
  in
  { line; width; depth }

let page_depth paragraph style ~start ~finish ~line_index ~is_last =
  let line_start = Paragraph.cluster_index_at_or_after paragraph start in
  let line_end = Paragraph.cluster_index_at_or_after paragraph finish in
  let placed = place_line paragraph style ~line_start ~line_end ~line_index ~block_origin:0L ~is_last in
  reserved_depth paragraph placed.line placed.depth

let render_measures (source : Paragraph.t) (style : Style.t) (cuts : (int * int * int) array) =
  let lines = ref [] and diagnostics = ref [] in
  let block_cursor = ref 0L in
  for line_index = 0 to Array.length cuts - 1 do
    let start_offset, end_offset, line_extent = cuts.(line_index) in
    let paragraph = {source with Paragraph.line_extent} in
    let line_start = Paragraph.cluster_index_at_or_after paragraph start_offset in
    let line_end = Paragraph.cluster_index_at_or_after paragraph end_offset in
    let is_last = line_index + 1 = Array.length cuts in
    let block_origin =
      match paragraph.Paragraph.writing_mode with
      | Horizontal_tb -> !block_cursor
      | Vertical_rl -> Num.sneg !block_cursor
    in
    let { line; width; depth } =
      place_line paragraph style ~line_start ~line_end ~line_index ~block_origin ~is_last
    in
    for ordinal = line_start to line_end - 1 do
      if frame_contradicts_advance paragraph ordinal then
        diagnostics :=
          Layout.frame_contradicts_advance (cluster_range paragraph ordinal) :: !diagnostics
    done;
    if lt (i64 paragraph.Paragraph.line_extent) width then
      diagnostics := Layout.overfull line.Layout.line_range :: !diagnostics;
    block_cursor := !block_cursor +| (if lt depth 1L then 1L else depth);
    let reported =
      if paragraph.Paragraph.on_grid then {line with Layout.block_extent = Int64.to_int depth}
      else line in
    lines := reported :: !lines
  done;
  let ordered_lines = List.rev !lines in
  let ordered_diagnostics = List.rev !diagnostics in
  let ordered_diagnostics =
    match source.Paragraph.widow with
    | Paragraph.No_widow -> ordered_diagnostics
    | Paragraph.Minimum_clusters minimum -> (
      match !lines with
      | last :: _ when List.length last.Layout.clusters < minimum ->
        ordered_diagnostics @ [ Layout.widow last.Layout.line_range ]
      | _ -> ordered_diagnostics)
  in
  { Layout.lines = ordered_lines; Layout.diagnostics = ordered_diagnostics }

exception Transition_limit

(** Inspect raw starts in reverse order.
    The first cost component alone determines the stopping point, even on the widow pass.
    An unreachable slot costs one inspection and cannot end the scan. *)
let regular_search_work (paragraph : Paragraph.t) (style : Style.t) (candidates : candidate array) =
  let available = paragraph.Paragraph.line_extent in
  let count = Array.length candidates in
  let rec lower first stop width =
    if first >= stop then width
    else
      let own =
        if sets_nothing_at_line_head paragraph style first then 0
        else cluster_body_advance paragraph first
      in
      lower (first + 1) stop (width + own)
  in
  let rec inspect item before slots best seen =
    match slots with
    | [] -> (seen, best)
    | None :: rest -> inspect item before rest best (seen + 1)
    | Some (start, minimum, prior) :: rest ->
      let bound = Num.usub (Num.usub before minimum) available in
      let next =
        if best = 0 then 0
        else
          let edge =
            line_cost paragraph style Paragraph.No_widow ~start ~finish:item
              ~line_index:(if start.candidate_offset = 0 then 0 else 1) ~is_last:false
          in
          min best (Num.cadd prior edge.overrun)
      in
      if next < bound then (seen + 1, next)
      else inspect item before rest next (seen + 1)
  in
  let rec visit index previous width slots used =
    if used > 8_000_000 || index = count then used
    else
      let item = candidates.(index) in
      let offset = item.candidate_offset in
      let ordinal = Paragraph.cluster_index_at_or_after paragraph offset in
      let before = lower previous (ordinal - 1) width in
      let through = lower (ordinal - 1) ordinal before in
      if item.candidate_mandatory || break_is_legal paragraph style item.candidate_offset then
        let charge, cost = inspect item before slots max_int 0 in
        let start = Some (item, through, cost) in
        let retained = if item.candidate_mandatory then [ start ] else start :: slots in
        visit (index + 1) ordinal through retained (used + charge)
      else visit (index + 1) ordinal through (None :: slots) used
  in
  visit 1 0 0 [ Some (candidates.(0), 0, 0) ] 0

(** Count reachable starts and sum their cluster ordinals.
    The most recent line tab fixes the subset whose spans include a tab.
    Every raw start since the last mandatory break also costs one inspection. *)
let paragraph_search_work (paragraph : Paragraph.t) (style : Style.t) (candidates : candidate array) =
  let constructs = Array.length paragraph.Paragraph.constructs in
  let rec covers_tab first stop =
    first < stop && (is_line_tab paragraph first || covers_tab (first + 1) stop)
  in
  let rec visit finish previous partition reached origins tagged tagged_origins used =
    if finish = Array.length candidates || used > 8_000_000 then used
    else
      let item = candidates.(finish) in
      let offset = item.candidate_offset in
      let ordinal = Paragraph.cluster_index_at_or_after paragraph offset in
      let tabs, tab_origins =
        if covers_tab previous ordinal then (reached, origins) else (tagged, tagged_origins)
      in
      if item.candidate_mandatory || break_is_legal paragraph style offset then
        let raw = finish - partition in
        let spans = reached * (ordinal + constructs) - origins in
        let extra = tabs * (ordinal + 1) - tab_origins in
        let total = used + raw + spans + extra in
        if item.candidate_mandatory then visit (finish + 1) ordinal finish 1 ordinal 0 0 total
        else visit (finish + 1) ordinal partition (reached + 1) (origins + ordinal) tabs tab_origins total
      else visit (finish + 1) ordinal partition reached origins tabs tab_origins used
  in
  if constructs = 0 && not (covers_tab 0 (Array.length paragraph.Paragraph.text.clusters))
  then regular_search_work paragraph style candidates
  else visit 1 0 0 1 0 0 0 0

(** Compose one validated paragraph. *)
let compose (paragraph : Paragraph.t) (style : Style.t) : Layout.t =
  if Array.length paragraph.Paragraph.text.clusters = 0 then Layout.empty
  else begin
    let candidates = prepare_candidates paragraph in
    let satisfied chosen =
      match paragraph.Paragraph.widow with
      | Paragraph.No_widow -> true
      | Paragraph.Minimum_clusters minimum ->
        let last = Array.length chosen - 2 in
        last < 0
        ||
        let start = candidates.(chosen.(last)).candidate_offset in
        let finish = candidates.(chosen.(last + 1)).candidate_offset in
        Num.usub
          (Paragraph.cluster_index_at_or_after paragraph finish)
          (Paragraph.cluster_index_at_or_after paragraph start)
        >= minimum
    in
    let work = paragraph_search_work paragraph style candidates in
    let spend amount = if amount > 8_000_000 then raise Transition_limit in
    spend work;
    let natural = backtrack (search paragraph style Paragraph.No_widow candidates) in
    let chosen =
      if satisfied natural then natural
      else begin
        spend (work + work);
        let bought = backtrack (search paragraph style paragraph.Paragraph.widow candidates) in
        if Array.length bought = Array.length natural && satisfied bought then bought
        else natural
      end
    in
    let cuts = Array.init (Array.length chosen - 1) (fun i ->
      (candidates.(chosen.(i)).candidate_offset, candidates.(chosen.(i + 1)).candidate_offset,
       paragraph.Paragraph.line_extent)) in
    render_measures paragraph style cuts
  end
