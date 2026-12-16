(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Invalid of string

exception Break_inside_construct of int

let fail format = Printf.ksprintf (fun message -> raise (Invalid message)) format

type alignment =
  | Start
  | Center
  | End
  | Justify

type break_kind =
  | Allowed
  | Mandatory
  | Discretionary

type break_opportunity = {
  offset : int;
  kind : break_kind;
}

type tab_alignment =
  | Tab_start
  | Tab_center
  | Tab_end
  | Tab_character of int

type tab_stop = {
  position : int;
  tab_alignment : tab_alignment;
}

type widow =
  | No_widow
  | Minimum_clusters of int

type t = {
  text : Model.shaped_text;
  line_extent : int;
  on_grid : bool;
  breaks : break_opportunity array;
  constructs : Construct.t array;
  tab_stops : tab_stop array;
  first_line_indent : int;
  alignment : alignment;
  widow : widow;
  writing_mode : Model.writing_mode;
}

let is_mandatory (opportunity : break_opportunity) : bool = opportunity.kind = Mandatory
let is_discretionary (opportunity : break_opportunity) : bool = opportunity.kind = Discretionary

let line_tab_in (text : Model.shaped_text) (constructs : Construct.t array)
    (writing_mode : Model.writing_mode) (ordinal : int) : bool =
  if ordinal < 0 || ordinal >= Array.length text.Model.clusters then false
  else
    let cluster = text.Model.clusters.(ordinal) in
    String.equal (Model.cluster_piece text cluster) "\t"
    && not
         (Array.exists
            (fun (construct : Construct.t) ->
              let stacked =
                match construct.Construct.kind with
                | Construct.Warichu | Construct.Furiwake _ -> true
                | Construct.Tate_chu_yoko -> writing_mode = Model.Vertical_rl
                | Construct.Ruby _ | Construct.Formula | Construct.Emphasis_dots _
                | Construct.Jidori _ | Construct.Reference_mark _ | Construct.Script _ -> false
              in
              let first, last = construct.Construct.range in
              stacked && first <= cluster.Model.first && cluster.Model.last <= last)
            constructs)

let is_line_tab (paragraph : t) (ordinal : int) : bool =
  line_tab_in paragraph.text paragraph.constructs paragraph.writing_mode ordinal

let cluster_index_at_or_after (paragraph : t) (offset : int) : int =
  let clusters = paragraph.text.Model.clusters in
  let count = Array.length clusters in
  let rec search index =
    if index >= count then count
    else if clusters.(index).Model.first >= offset then index
    else search (index + 1)
  in
  search 0

let check_boundary (text : Model.shaped_text) (what : string) (offset : int) : unit =
  if not (Utf8.is_boundary text.Model.source offset) then
    fail "%s is at byte %d, which is not a UTF-8 boundary of the source" what offset

let cluster_boundary (text : Model.shaped_text) (offset : int) : bool =
  let starts_cluster =
    offset = 0
    || offset = String.length text.Model.source
    || Array.exists (fun (cluster : Model.cluster) -> cluster.Model.first = offset) text.Model.clusters
  in
  let before, after =
    Utf8.fold
      (fun (before, after) ~offset:first ~code ~width ->
        ( (if first + width = offset then Some code else before),
          if first = offset then Some code else after ))
      (None, None) text.Model.source
  in
  starts_cluster
  && not
       (match (before, after) with
       | Some first, Some second -> Spec.is_pair first second
       | _ -> false)

let check_break_between_clusters (text : Model.shaped_text) (offset : int) : unit =
  if not (cluster_boundary text offset) then
    fail "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"

let check_ruby_runs ~(first : int) ~(last : int) (ruby_kind : Construct.ruby_kind)
    (annotation : Model.shaped_text) (runs : Construct.ruby_run list) : unit =
  if runs = [] then fail "input.ruby-without-runs: ruby must contain at least one base-to-annotation run";
  if ruby_kind = Construct.Group && List.length runs <> 1 then
    fail "input.group-ruby-run-count: group ruby has exactly one run";
  let reading = String.length annotation.Model.source in
  let base_cursor = ref first and mark_cursor = ref 0 in
  List.iter
    (fun (run : Construct.ruby_run) ->
      let base_first, base_last = run.Construct.run_base in
      let mark_first, mark_last = run.Construct.run_annotation in
      if base_first <> !base_cursor || base_last <= base_first || base_last > last then
        fail "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order";
      if mark_first <> !mark_cursor || mark_last <= mark_first || mark_last > reading
         || not (cluster_boundary annotation mark_first && cluster_boundary annotation mark_last)
      then fail "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation";
      base_cursor := base_last;
      mark_cursor := mark_last)
    runs;
  if !base_cursor <> last || !mark_cursor <> reading then
    fail "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely"

let check_annotation (construct : Construct.t) : unit =
  match construct.Construct.kind with
  | Construct.Ruby { annotation; ruby_kind; runs } ->
    let first, last = construct.Construct.range in
    Normalize.check annotation;
    check_ruby_runs ~first ~last ruby_kind annotation runs
  | Construct.Reference_mark { annotation } | Construct.Script { annotation; _ } ->
    Normalize.check annotation
  | Construct.Emphasis_dots _ | Construct.Tate_chu_yoko | Construct.Warichu
  | Construct.Formula | Construct.Furiwake _ | Construct.Jidori _ -> ()

let check_ruby_base (text : Model.shaped_text) (kind : Construct.ruby_kind)
    (run : Construct.ruby_run) : unit =
  let first, last = run.Construct.run_base in
  if not (cluster_boundary text first && cluster_boundary text last) then
    fail "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries";
  if kind = Construct.Mono
     && not (Array.exists
               (fun (cluster : Model.cluster) -> cluster.Model.first = first && cluster.Model.last = last)
               text.Model.clusters)
  then fail "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster"

let check_constructs (text : Model.shaped_text) (constructs : Construct.t array) : unit =
  Array.iter check_annotation constructs;
  let length = String.length text.Model.source in
  Array.iteri
    (fun ordinal (construct : Construct.t) ->
      let first, last = construct.Construct.range in
      if first >= last || last > length then
        fail "construct %d covers bytes %d..%d of a %d byte source" ordinal first last length;
      check_boundary text (Printf.sprintf "construct %d's start" ordinal) first;
      check_boundary text (Printf.sprintf "construct %d's end" ordinal) last;
      if not (cluster_boundary text first && cluster_boundary text last) then
        fail "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries";
      (match construct.Construct.kind with
      | Construct.Furiwake { columns; line_gap } ->
        if columns < 1 then fail "construct %d distributes into %d columns" ordinal columns;
        if line_gap < 0 then fail "construct %d has a line gap of %d" ordinal line_gap
      | Construct.Jidori { cells } ->
        if cells < 1 then fail "construct %d fits into %d cells" ordinal cells
      | Construct.Ruby { ruby_kind; runs; _ } -> List.iter (check_ruby_base text ruby_kind) runs
      | Construct.Reference_mark _ | Construct.Script _ | Construct.Emphasis_dots _
      | Construct.Tate_chu_yoko | Construct.Warichu
      | Construct.Formula ->
        ()))
    constructs;
  Array.iteri
    (fun ordinal (construct : Construct.t) ->
      let first, last = construct.Construct.range in
      Array.iteri
        (fun other_ordinal (other : Construct.t) ->
          if other_ordinal > ordinal then begin
            let other_first, other_last = other.Construct.range in
            let crosses =
              (first < other_first && other_first < last && last < other_last)
              || (other_first < first && first < other_last && other_last < last)
            in
            if crosses then
              fail "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross"
          end)
        constructs)
    constructs

let is_math_token_cluster (text : Model.shaped_text) (cluster : Model.cluster) : bool =
  match Model.single_scalar text cluster with
  | Some scalar -> Construct.is_math_token scalar
  | None -> false

let beside_a_math_token (text : Model.shaped_text) (offset : int) : bool =
  Array.exists
    (fun (cluster : Model.cluster) ->
      (cluster.Model.last = offset || cluster.Model.first = offset)
      && is_math_token_cluster text cluster)
    text.Model.clusters

let construct_blocks_break (text : Model.shaped_text) (offset : int)
    (construct : Construct.t) : bool =
  let inside (first, last) = first < offset && offset < last in
  match construct.Construct.kind with
  | Construct.Tate_chu_yoko | Construct.Jidori _ | Construct.Reference_mark _
  | Construct.Script _ ->
    inside construct.Construct.range
  | Construct.Formula ->
    inside construct.Construct.range && not (beside_a_math_token text offset)
  | Construct.Ruby { runs; _ } ->
    List.exists (fun (run : Construct.ruby_run) -> inside run.Construct.run_base) runs
  | Construct.Warichu | Construct.Emphasis_dots _ | Construct.Furiwake _ -> false

let break_blocked (paragraph : t) (offset : int) : bool =
  Array.exists
    (construct_blocks_break paragraph.text offset)
    paragraph.constructs

let least_refused_break (text : Model.shaped_text) (breaks : break_opportunity list)
    (constructs : Construct.t array) : int option =
  match
    List.filter
      (fun opportunity -> Array.exists (construct_blocks_break text opportunity.offset) constructs)
      breaks
  with
  | [] -> None
  | first :: rest ->
    Some (List.fold_left (fun least opportunity -> min least opportunity.offset) first.offset rest)

let check_furiwake_splits (text : Model.shaped_text) (breaks : break_opportunity list)
    (constructs : Construct.t array) : unit =
  Array.iter
    (fun (construct : Construct.t) ->
      match construct.Construct.kind with
      | Construct.Furiwake { columns; _ } ->
        let first, last = construct.Construct.range in
        let clusters =
          Array.fold_left (fun count (cluster : Model.cluster) ->
            if first <= cluster.Model.first && cluster.Model.last <= last then count + 1 else count)
            0 text.Model.clusters
        in
        if columns > clusters then fail "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster";
        let stated = List.length (List.filter (fun point ->
          first < point.offset && point.offset < last) breaks) in
        if stated <> columns - 1 then fail "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"
      | Construct.Ruby _ | Construct.Tate_chu_yoko | Construct.Warichu | Construct.Formula
      | Construct.Emphasis_dots _ | Construct.Jidori _ | Construct.Reference_mark _
      | Construct.Script _ -> ())
    constructs

let check_tab_stop_supply (text : Model.shaped_text) (breaks : break_opportunity list)
    (constructs : Construct.t array) (writing_mode : Model.writing_mode)
    (tab_stops : tab_stop list) : unit =
  let supply = List.length tab_stops in
  let boundaries =
    ref
      (List.filter_map
         (fun opportunity -> if opportunity.kind = Mandatory then Some opportunity.offset else None)
         breaks)
  in
  let signs = ref 0 in
  Array.iteri
    (fun ordinal (cluster : Model.cluster) ->
      let rec reach () =
        match !boundaries with
        | offset :: rest when offset <= cluster.Model.first ->
          signs := 0;
          boundaries := rest;
          reach ()
        | _ -> ()
      in
      reach ();
      if line_tab_in text constructs writing_mode ordinal then begin
        incr signs;
        if !signs > supply then
          fail "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line"
      end)
    text.Model.clusters

let rec check_unique position message = function
  | first :: (second :: _ as rest) ->
      if position first = position second then fail "%s" message;
      check_unique position message rest
  | [] | [ _ ] -> ()

let build ~(text : Model.shaped_text) ~(line_extent : int)
    ?(breaks : break_opportunity list = []) ?(constructs : Construct.t list = [])
    ?(tab_stops : tab_stop list = []) ?(first_line_indent = 0) ?(alignment = Justify)
    ?(widow = No_widow) ?(writing_mode = Model.Horizontal_tb) () : t =
  Normalize.check text;
  if line_extent <= 0 then fail "the measure is %d, and a line must be wider than nothing" line_extent;
  if first_line_indent < 0 || first_line_indent >= line_extent then
    fail "input.invalid-indent: the first line indent must be non-negative and smaller than the measure";
  let constructs = Array.of_list constructs in
  check_constructs text constructs;
  let length = String.length text.Model.source in
  List.iter
    (fun opportunity ->
      if opportunity.offset > length then
        fail "a break is at byte %d, past the %d byte source" opportunity.offset length;
      check_boundary text "a break" opportunity.offset;
      check_break_between_clusters text opportunity.offset)
    breaks;
  let sorted =
    List.sort (fun left right -> compare left.offset right.offset)
      (List.filter (fun opportunity -> opportunity.offset > 0) breaks)
  in
  check_unique (fun opportunity -> opportunity.offset)
    "input.duplicate-break: each byte offset may carry only one break kind" sorted;
  let terminal_stated = List.exists (fun opportunity -> opportunity.offset = length) sorted in
  let breaks =
    if terminal_stated then
      List.map
        (fun opportunity ->
          if opportunity.offset = length then { opportunity with kind = Mandatory }
          else opportunity)
        sorted
    else sorted @ [ { offset = length; kind = Mandatory } ]
  in
  check_furiwake_splits text sorted constructs;
  let tab_stops = List.sort (fun left right -> compare left.position right.position) tab_stops in
  List.iter
    (fun stop ->
      if stop.position <= 0 then fail "a tab stop is at %d" stop.position;
      if stop.position >= line_extent then fail "input.tab-stop-outside-line: tab stops must be inside the line extent")
    tab_stops;
  check_unique (fun stop -> stop.position) "input.duplicate-tab-stop: tab stop positions must be unique" tab_stops;
  check_tab_stop_supply text breaks constructs writing_mode tab_stops;
  (match widow with
  | Minimum_clusters minimum when minimum < 1 ->
    fail "the widow minimum is %d clusters" minimum
  | Minimum_clusters _ | No_widow -> ());
  (match least_refused_break text breaks constructs with
  | Some offset -> raise (Break_inside_construct offset)
  | None -> ());
  {
    text;
    line_extent;
    on_grid = false;
    breaks = Array.of_list breaks;
    constructs;
    tab_stops = Array.of_list tab_stops;
    first_line_indent;
    alignment;
    widow;
    writing_mode;
  }
