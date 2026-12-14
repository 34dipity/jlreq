(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

(** The conformance protocol: envelope, request, response.

    Every message the runner sends and every message the engine sends back names the protocol it speaks and the revision of the specification it implements.
    A mismatch on either is an input error and not a conformance difference: the runner exits 2 on it, and so does the engine.

    {v {"protocol":"jlreq.conformance/1",
    "spec":"jlreq-2020-08-11+unicode-17.0.0",
    "id":"quick-start/two-lines",
    "request":{...}}
    v}

    The response repeats [protocol], [spec] and [id] and replaces [request] with [response].
    The runner associates unique ids in any order, so a dropped, duplicate, or unknown answer is a protocol error rather than a wrong answer, and every request gets exactly one line back.

    The suite files on disk carry two more fields beside [request]: [rules], which is the coverage gate's provenance, and [expected].
    The runner strips both before sending.
    Direct input may also include a complete case.
    The engine checks the recorded response and computes the answer from [request].

    {1 Closed at both ends}

    The schema is [additionalProperties: false] everywhere, and so is this reader.
    A field the engine does not understand may be the one carrying the meaning of the request, and answering it as though the field were absent produces a plausible wrong answer instead of an error.
    Every object below lists the names it accepts and refuses everything else.

    A parsed request is a complete one.
    Milestones that have not arrived yet change what the pipeline {i does} with a construct, never whether this layer reads it:
    an engine that cannot yet set ruby still has to know where the ruby was. *)

open Jlreq

(** The wire protocol this engine implements. *)
let protocol = "jlreq.conformance/1"
let document_protocol = "jlreq.conformance/2"

(** The revision of JLReq, with the Unicode version its derived tables were built from.
    This is a specification identifier and not a version of this engine. *)
let spec = "jlreq-2020-08-11+unicode-17.0.0"

exception Invalid of string

(** Raised on an envelope or a request this engine will not answer. *)

let fail format = Printf.ksprintf (fun message -> raise (Invalid message)) format

type request = {
  id : string;  (** The case identifier, echoed verbatim in the response. *)
  body : Json.t;  (** The [request] object, unexamined at this layer. *)
  number : int;
  version : string;  (** The version to use for the response. *)
}

(** Validate recorded data without using its geometry to answer a request. *)
module Expected = struct
  let record fields json =
    match Json.object_value json with
    | None -> false
    | Some values ->
        List.length fields = List.length values
        && List.for_all
             (fun (key, check) -> Option.fold ~none:false ~some:check (List.assoc_opt key values))
             fields

  let items check value =
    Option.fold ~none:false ~some:(List.for_all check) (Json.array_value value)

  let string check value = Option.fold ~none:false ~some:check (Json.string_value value)
  let text = string (fun name -> String.length name > 0)

  let rules value =
    match Json.array_value value with
    | Some (_ :: _ as labels) ->
        List.for_all text labels
        && List.length (List.sort_uniq compare labels) = List.length labels
    | _ -> false

  let choice names = string (fun name -> List.mem name names)

  let offsets check value =
    match Json.array_value value with
    | Some [ first; last ] ->
        (match (Json.integer_value first, Json.integer_value last) with
        | Some start, Some stop -> start >= 0L && check start stop
        | _ -> false)
    | _ -> false

  let number check value = Option.fold ~none:false ~some:check (Json.integer_value value)
  let ordinal = number (fun n -> n >= 0L)
  let scalar = string (fun str -> Option.is_some (Utf8.single_scalar str))

  let units low = number (fun n -> n >= low && n <= 2147483647L)
  let signed = units (-2147483648L)
  let length = units 0L
  let positive = units 1L
  let size = record [ ("inline", positive); ("block", positive) ]

  let placement =
    [ ("inline", signed); ("block", signed); ("advance", length); ("size", size);
      ("writing_mode", choice [ "horizontal-tb"; "vertical-rl" ]);
      ("transform", choice [ "identity"; "rotate-clockwise"; "tate-chu-yoko" ]) ]

  let origin value =
    record [ ("cluster", ordinal) ] value || record [ ("construct", ordinal) ] value

  let cluster =
    record
      (("origin", origin) :: ("range", offsets ( < ))
       :: ("frame", choice [ "full-em"; "proportional"; "half-em" ]) :: placement)

  let attachment value =
    let range, symbol =
      match Json.member "symbol" value with
      | Some mark when Json.is_null mark -> (offsets ( < ), Json.is_null)
      | _ -> (offsets ( = ), scalar)
    in
    record (("construct", ordinal) :: ("symbol", symbol) :: ("range", range) :: placement) value

  let trim =
    record [ ("cluster", ordinal); ("amount", length);
             ("side", choice [ "before"; "after" ]); ("rule", text) ]

  let line =
    record
      [ ("range", offsets ( < )); ("inline_origin", signed); ("block_origin", signed);
        ("inline_extent", length); ("block_extent", length); ("clusters", items cluster);
        ("attachments", items attachment); ("trims", items trim) ]

  let diagnostic =
    record
      [ ("code", text); ("severity", choice [ "info"; "warning"; "error" ]);
        ("range", fun field -> Json.is_null field || offsets ( < ) field); ("jlreq", text) ]

  let paragraph value =
    let refusal =
      record [ ("code", choice [ "input.break-inside-construct" ]); ("range", offsets ( <= )) ]
    in
    record [ ("refusal", refusal) ] value
    || record [ ("lines", items line); ("diagnostics", items diagnostic) ] value
  exception Bad_record

  let require condition = if not condition then raise Bad_record
  let get = function Some value -> value | None -> raise Bad_record
  let field obj name = get (Json.member name obj)
  let values obj name = get (Json.array_value (field obj name))
  let name obj key = get (Json.member_string key obj)
  let raw obj key = get (Json.integer_value (field obj key))
  let count obj total = require (List.length (Json.names obj) = total)
  let pair obj key =
    match values obj key with
    | [ a; b ] -> (get (Json.integer_value a), get (Json.integer_value b))
    | _ -> raise Bad_record

  let refusal item =
    count item 3;
    require (text (field item "block_id"));
    let first, last = pair item "range" in
    require (first >= 0L);
    match name item "code" with
    | "input.break-inside-construct" -> first <= last
    | "layout.heading-does-not-fit" -> first = 0L && last >= 0L
    | "layout.footnote-does-not-fit" | "layout.line-does-not-fit" -> first < last
    | "layout.table-does-not-fit" | "layout.illustration-does-not-fit" | "layout.label-does-not-fit" -> first = 0L && last = 0L
    | _ -> false

  let mark = record [ ("block_id", text); ("offset", ordinal) ]

  let picture =
    record [ ("anchor", mark); ("size", size);
             ("placement", choice [ "after-reference"; "column-foot"; "next-column";
                                    "inline-start"; "inline-end" ]) ]

  let continuation value =
    Json.is_null value || offsets (fun _ other -> other >= 0L) value

  let fragment item =
    let flag value = value = Json.Bool true || value = Json.Bool false in
    let more = not (Json.is_null (field item "previous")) in
    let last = Json.is_null (field item "next") in
    record
      [ ("anchor", mark); ("size", size); ("previous", continuation); ("next", continuation);
        ("rows", offsets (fun a b -> a < b && (a > 0L) = more));
        ("caption", fun v -> flag v && (not more || v = Json.Bool false));
        ("header", flag); ("leading_rule", ( = ) (Json.Bool true));
        ("trailing_rule", fun v -> flag v && (not last || v = Json.Bool true)) ] item

  let separator top rule =
    record [ ("x", length); ("y", length); ("length", positive); ("thickness", positive) ] rule
    && Int64.add (raw rule "y") (raw rule "thickness") <= top

  module Keys = Set.Make (String)
  module Marks = Set.Make (struct
    type t = string * int64
    let compare = compare
  end)

  type part = { key : string; anchor : Marks.elt; last : int64; at : Json.t; after : Json.t }

  let record_row (marks, body, ids, prior as state) row =
    let key = name row "block_id" in
    let here = Json.Array [ field row "page"; field row "column" ] in
    require (String.length key > 0 && length (field row "x") && length (field row "y"));
    match (Json.member "table" row, Json.member "illustration" row) with
    | Some table, _ -> count row 6; require (fragment table); state
    | _, Some image -> count row 6; require (picture image); state
    | None, None ->
        let data = field row "line" in
        require (line data);
        let width = match Json.member "measure" row with
          | Some measure -> require (positive measure); 1
          | None -> 0
        in
        let moved = Option.fold ~none:true ~some:(fun p -> p.at <> here) prior in
        (match Json.member "footnote" row with
        | None ->
            count row (6 + width);
            require (moved && not (Keys.mem key ids));
            let add set cluster = Marks.add (key, fst (pair cluster "range")) set in
            (List.fold_left add marks (values data "clusters"), Keys.add key body, ids, prior)
        | Some note ->
            count row (7 + width);
            count note 4;
            let target = field note "anchor" and rule = field note "rule" in
            let before = field note "previous" and after = field note "next" in
            let first, last = pair data "range" in
            require (mark target && continuation before && continuation after);
            let anchor = (name target "block_id", raw target "offset") in
            require (if moved then separator (raw row "y") rule else Json.is_null rule);
            (match prior with
            | Some p when String.equal p.key key ->
                require (p.anchor = anchor && p.last = first
                         && p.after = (if moved then here else Json.Null)
                         && before = (if moved then p.at else Json.Null))
            | _ ->
                require (Option.fold ~none:true ~some:(fun p -> Json.is_null p.after) prior
                         && first = 0L && Json.is_null before && Marks.mem anchor marks
                         && not (Keys.mem key body || Keys.mem key ids)));
            (marks, body, Keys.add key ids, Some { key; anchor; last; at = here; after }))

  let partition spreads rows =
    let column n (index, cursor, rest) item =
      count item 2;
      let a, b = pair item "lines" in
      require (raw item "index" = index && a = cursor && a < b);
      let rec consume at tail =
        if at = b then tail
        else match tail with
          | [] -> raise Bad_record
          | row :: remaining ->
              require (raw row "page" = n && raw row "column" = index);
              consume (Int64.succ at) remaining
      in
      (Int64.succ index, b, consume a rest)
    in
    let page index (n, previous, cursor, rest) leaf =
      let labels = List.filter_map (fun key -> Json.member key leaf) ["running_head";"page_number"] in
      count leaf (3 + List.length labels);
      require (List.is_empty labels || not (List.is_empty (values leaf "columns")));
      let valid = record [("text",text);("size",size);("writing_mode",choice ["horizontal-tb";"vertical-rl"]);
        ("x",signed);("y",signed)] in
      require (List.for_all valid labels);
      let side = name leaf "side" in
      require (raw leaf "number" = n && index = Int64.div n 2L &&
               (side = "left" || side = "right") && side <> previous);
      let _, pos, remaining = List.fold_left (column n) (0L, cursor, rest) (values leaf "columns") in
      (Int64.succ n, side, pos, remaining)
    in
    let spread (index, state) group =
      count group 2;
      let pages = values group "pages" in
      require (raw group "index" = index && pages <> []);
      (Int64.succ index, List.fold_left (page index) state pages)
    in
    let _, (_, _, _, rest) = List.fold_left spread (0L, (1L, "", 0L, rows)) spreads in
    require (rest = [])

  let document matches_grid value =
    try
      match Json.member "refusal" value with
      | Some refused -> count value 1; refusal refused
      | None ->
          count value 4;
          let grid = field value "grid" and rows = values value "lines" in
          let spreads = values value "spreads" in
          let message = record [ ("block_id", text); ("diagnostic", diagnostic) ] in
          require (matches_grid grid && items message (field value "diagnostics"));
          if Json.is_null grid then
            spreads = [] && List.for_all (record [ ("block_id", text); ("line", line) ]) rows
          else (
            require (record [ ("width", positive); ("height", positive); ("line_extent", positive) ] grid);
            partition spreads rows;
            let _, _, _, prior =
              List.fold_left record_row (Marks.empty, Keys.empty, Keys.empty, None) rows
            in
            Option.fold ~none:true ~some:(fun p -> Json.is_null p.after) prior)
    with Bad_record -> false
end

(** Refuse any field of [value] this engine does not read. *)
let closed (what : string) (value : Json.t) (accepted : string list) : unit =
  List.iter
    (fun name ->
      if not (List.mem name accepted) then
        fail "a %s states `%s`, which protocol v1 does not carry" what name)
    (Json.names value)

let object_field (what : string) (value : Json.t) (name : string) : Json.t option =
  match Json.member name value with
  | Some found when Json.is_null found -> fail "%s's %s is null" what name
  | found -> found

let required (what : string) (value : Json.t) (name : string) : Json.t =
  match object_field what value name with
  | Some found -> found
  | None -> fail "%s does not state %s" what name

(** A protocol number as a native [int], inside the [i32] range the schema states. *)
let integer (what : string) (value : Json.t) : int =
  match Json.integer_value value with
  | Some number ->
    let native = Num.clamp_i32 number in
    if not (Int64.equal (Int64.of_int native) number) then
      fail "%s is %Ld, outside the protocol's 32 bit range" what number;
    native
  | None -> fail "%s is not an integer" what

let integer_field (what : string) (value : Json.t) (name : string) : int =
  integer (Printf.sprintf "%s's %s" what name) (required what value name)

let string_field (what : string) (value : Json.t) (name : string) : string =
  match Json.string_value (required what value name) with
  | Some found -> found
  | None -> fail "%s's %s is not a string" what name

let array_field (what : string) (value : Json.t) (name : string) : Json.t list =
  match Json.array_value (required what value name) with
  | Some items -> items
  | None -> fail "%s's %s is not an array" what name

let optional_array (what : string) (value : Json.t) (name : string) : Json.t list =
  match object_field what value name with
  | None -> []
  | Some found -> (
    match Json.array_value found with
    | Some items -> items
    | None -> fail "%s's %s is not an array" what name)

let non_negative (what : string) (value : Json.t) : int =
  let number = integer what value in
  if number < 0 then fail "%s is %d, and may not be negative" what number;
  number

let range_of_json (what : string) (value : Json.t) : int * int =
  match Json.array_value value with
  | Some [ first; last ] ->
    (non_negative (what ^ "'s start") first, non_negative (what ^ "'s end") last)
  | Some _ -> fail "%s is not a pair of offsets" what
  | None -> fail "%s is not a range" what

let range_field (what : string) (value : Json.t) (name : string) : int * int =
  range_of_json (Printf.sprintf "%s's %s" what name) (required what value name)

let one_scalar (what : string) (text : string) : int =
  match Utf8.single_scalar text with
  | Some scalar -> scalar
  | None -> fail "%s is not one Unicode scalar" what

let size_of_json (what : string) (value : Json.t) : Model.size =
  closed (what ^ " size") value [ "inline"; "block" ];
  {
    Model.inline = integer_field what value "inline";
    Model.block = integer_field what value "block";
  }

let frame_of_string (what : string) = function
  | "full-em" -> Model.Full_em
  | "half-em" -> Model.Half_em
  | "proportional" -> Model.Proportional
  | other -> fail "%s names the frame `%s`" what other

let writing_mode_of_string (what : string) = function
  | "horizontal-tb" -> Model.Horizontal_tb
  | "vertical-rl" -> Model.Vertical_rl
  | other -> fail "%s names the writing mode `%s`" what other

let role_of_string (what : string) = function
  | "text" -> Model.Text
  | "decimal-point" -> Model.Decimal_point
  | "digit-group-separator" -> Model.Digit_group_separator
  | "sentence-medial" -> Model.Sentence_medial
  | "sentence-terminator" -> Model.Sentence_terminator
  | "grouped-numeral" -> Model.Grouped_numeral
  | "unit-symbol" -> Model.Unit_symbol
  | "quantity-symbol" -> Model.Quantity_symbol
  | "formula" -> Model.Formula
  | "warichu-bracket" -> Model.Warichu_bracket
  | other -> fail "%s names the role `%s`" what other

let cluster_of_json (value : Json.t) : Model.cluster =
  closed "cluster" value [ "range"; "advance"; "size"; "frame"; "role" ];
  let first, last = range_field "cluster" value "range" in
  {
    Model.first;
    Model.last;
    Model.advance = non_negative "a cluster's advance" (required "cluster" value "advance");
    Model.size_override =
      (match object_field "cluster" value "size" with
      | Some size -> Some (size_of_json "a cluster's" size)
      | None -> None);
    Model.frame_override =
      (match object_field "cluster" value "frame" with
      | None -> None
      | Some value -> (
        match Json.string_value value with
        | Some frame -> Some (frame_of_string "a cluster" frame)
        | None -> fail "a cluster's frame is not a string"));
    Model.role =
      (match object_field "cluster" value "role" with
      | None -> None
      | Some value -> (
        match Json.string_value value with
        | Some role -> Some (role_of_string "a cluster" role)
        | None -> fail "a cluster's role is not a string"));
  }

(** The [shapedText] object: a request's own text, and a ruby, reference mark or script annotation's. *)
let shaped_text_of_json (what : string) (value : Json.t) ~(extra : string list) :
    Model.shaped_text =
  closed what value ([ "source"; "size"; "frame"; "clusters" ] @ extra);
  let text =
    {
      Model.source = string_field what value "source";
      Model.size = size_of_json what (required what value "size");
      Model.frame = frame_of_string what (string_field what value "frame");
      Model.clusters =
        Array.of_list (List.map cluster_of_json (array_field what value "clusters"));
    }
  in
  Normalize.check text;
  text

let ruby_kind_of_string = function
  | "mono" -> Construct.Mono
  | "group" -> Construct.Group
  | "jukugo" -> Construct.Jukugo
  | other -> fail "a ruby states the kind `%s`" other

let construct_of_json (value : Json.t) : Construct.t =
  let kind_name = string_field "construct" value "kind" in
  let range () = range_field "construct" value "range" in
  match kind_name with
  | "ruby" ->
    closed "construct" value [ "kind"; "range"; "ruby_kind"; "annotation"; "runs" ];
    let runs =
      List.map
        (fun run ->
          closed "ruby run" run [ "base"; "annotation" ];
          {
            Construct.run_base = range_field "ruby run" run "base";
            run_annotation = range_field "ruby run" run "annotation";
          })
        (array_field "construct" value "runs")
    in
    {
      Construct.range = range ();
      Construct.kind =
        Construct.Ruby
          {
            ruby_kind = ruby_kind_of_string (string_field "construct" value "ruby_kind");
            annotation =
              shaped_text_of_json "a ruby annotation" (required "construct" value "annotation")
                ~extra:[];
            runs = runs;
          };
    }
  | "tate-chu-yoko" | "warichu" | "formula" ->
    closed "construct" value [ "kind"; "range" ];
    let kind =
      match kind_name with
      | "tate-chu-yoko" -> Construct.Tate_chu_yoko
      | "warichu" -> Construct.Warichu
      | _ -> Construct.Formula
    in
    { Construct.range = range (); Construct.kind }
  | "emphasis-dots" ->
    closed "construct" value [ "kind"; "range"; "mark" ];
    {
      Construct.range = range ();
      Construct.kind =
        Construct.Emphasis_dots
          { mark = one_scalar "an emphasis mark" (string_field "construct" value "mark") };
    }
  | "furiwake" ->
    closed "construct" value [ "kind"; "range"; "columns"; "line_gap" ];
    {
      Construct.range = range ();
      Construct.kind =
        Construct.Furiwake
          {
            columns = integer_field "construct" value "columns";
            line_gap = non_negative "a furiwake's line gap"
                (required "construct" value "line_gap");
          };
    }
  | "jidori" ->
    closed "construct" value [ "kind"; "range"; "cells" ];
    {
      Construct.range = range ();
      Construct.kind = Construct.Jidori { cells = integer_field "construct" value "cells" };
    }
  | "reference-mark" | "script" ->
    closed "construct" value [ "kind"; "range"; "annotation" ];
    let annotation =
      shaped_text_of_json "a construct annotation" (required "construct" value "annotation")
        ~extra:[]
    in
    let kind =
      if String.equal kind_name "reference-mark" then
        Construct.Reference_mark { annotation }
      else Construct.Script { annotation }
    in
    { Construct.range = range (); Construct.kind }
  | other -> fail "a construct states the kind `%s`" other

let break_of_json (value : Json.t) : Paragraph.break_opportunity =
  closed "break" value [ "offset"; "kind" ];
  {
    Paragraph.offset = non_negative "a break's offset" (required "break" value "offset");
    Paragraph.kind =
      (match string_field "break" value "kind" with
      | "allowed" -> Paragraph.Allowed
      | "mandatory" -> Paragraph.Mandatory
      | "discretionary" -> Paragraph.Discretionary
      | other -> fail "a break states the kind `%s`" other);
  }

let tab_stop_of_json (value : Json.t) : Paragraph.tab_stop =
  closed "tab stop" value [ "position"; "alignment"; "character" ];
  let alignment_name = string_field "tab stop" value "alignment" in
  let character = object_field "tab stop" value "character" in
  let tab_alignment =
    match (alignment_name, character) with
    | "character", Some value -> (
      match Json.string_value value with
      | Some text -> Paragraph.Tab_character (one_scalar "a tab stop's character" text)
      | None -> fail "a character tab stop does not state its character")
    | "character", None -> fail "a character tab stop does not state its character"
    | _, Some _ -> fail "a `%s` tab stop states a character" alignment_name
    | "start", None -> Paragraph.Tab_start
    | "center", None -> Paragraph.Tab_center
    | "end", None -> Paragraph.Tab_end
    | other, None -> fail "a tab stop states the alignment `%s`" other
  in
  { Paragraph.position = integer_field "tab stop" value "position"; Paragraph.tab_alignment }

(** The [style] field: a profile name, or a profile with overrides. *)
let style_of_json (value : Json.t) : Style.t =
  match Json.string_value value with
  | Some profile -> Style.build ~profile []
  | None -> (
    match Json.object_value value with
    | None -> fail "style is neither a profile name nor a set of settings"
    | Some fields ->
      let profile =
        match List.assoc_opt "profile" fields with
        | None -> "jlreq-2020"
        | Some value -> (
          match Json.string_value value with
          | Some profile -> profile
          | None -> fail "the style's profile is not a string")
      in
      let overrides =
        List.filter_map
          (fun (name, setting) ->
            if String.equal name "profile" then None
            else
              match Json.string_value setting with
              | Some answer -> Some (name, answer)
              | None -> fail "the style setting `%s` is not a string" name)
          fields
      in
      Style.build ~profile overrides)

(** One [request] object as a paragraph and the style to set it in. *)
let paragraph_of_json (body : Json.t) : Paragraph.t * Style.t =
  closed "request" body
    [
      "source"; "size"; "frame"; "clusters"; "line_extent"; "breaks"; "constructs"; "tab_stops";
      "first_line_indent"; "alignment"; "widow_minimum_clusters"; "writing_mode"; "style";
    ];
  let text = shaped_text_of_json "request" body
      ~extra:
        [
          "line_extent"; "breaks"; "constructs"; "tab_stops"; "first_line_indent"; "alignment";
          "widow_minimum_clusters"; "writing_mode"; "style";
        ]
  in
  let alignment =
    match object_field "request" body "alignment" with
    | None -> Paragraph.Justify
    | Some value -> (
      match Json.string_value value with
      | Some "start" -> Paragraph.Start
      | Some "center" -> Paragraph.Center
      | Some "end" -> Paragraph.End
      | Some "justify" -> Paragraph.Justify
      | Some other -> fail "the request states the alignment `%s`" other
      | None -> fail "the request's alignment is not a string")
  in
  let widow =
    match object_field "request" body "widow_minimum_clusters" with
    | None -> Paragraph.No_widow
    | Some value ->
      let minimum = integer "the widow minimum" value in
      if minimum < 1 || minimum > 65535 then
        fail "the widow minimum is %d clusters" minimum;
      Paragraph.Minimum_clusters minimum
  in
  let writing_mode =
    match object_field "request" body "writing_mode" with
    | None -> Model.Horizontal_tb
    | Some value -> (
      match Json.string_value value with
      | Some mode -> writing_mode_of_string "the request" mode
      | None -> fail "the request's writing mode is not a string")
  in
  let style =
    match object_field "request" body "style" with
    | None -> Style.default ()
    | Some value -> style_of_json value
  in
  let paragraph =
    Paragraph.build ~text
      ~line_extent:(integer_field "request" body "line_extent")
      ~breaks:(List.map break_of_json (optional_array "request" body "breaks"))
      ~constructs:(List.map construct_of_json (optional_array "request" body "constructs"))
      ~tab_stops:(List.map tab_stop_of_json (optional_array "request" body "tab_stops"))
      ~first_line_indent:
        (match object_field "request" body "first_line_indent" with
        | None -> 0
        | Some value -> integer "the first line indent" value)
      ~alignment ~widow ~writing_mode ()
  in
  (paragraph, style)

let json_of_range ((first, last) : int * int) : Json.t =
  Json.Array [ Json.of_int first; Json.of_int last ]

let json_of_size (size : Model.size) : Json.t =
  Json.Object
    [ ("inline", Json.of_int size.Model.inline); ("block", Json.of_int size.Model.block) ]
let json_of_placement (placement : Layout.placement) : Json.t =
  Json.Object
    [
      ( "origin",
        match placement.Layout.origin with
        | Layout.From_cluster ordinal -> Json.Object [ ("cluster", Json.of_int ordinal) ]
        | Layout.From_construct ordinal -> Json.Object [ ("construct", Json.of_int ordinal) ] );
      ("range", json_of_range placement.Layout.range);
      ("inline", Json.of_int placement.Layout.inline);
      ("block", Json.of_int placement.Layout.block);
      ("advance", Json.of_int placement.Layout.advance);
      ("size", json_of_size placement.Layout.size);
      ("frame", Json.String (Model.frame_name placement.Layout.frame));
      ("writing_mode", Json.String (Model.writing_mode_name placement.Layout.writing_mode));
      ("transform", Json.String (Layout.transform_name placement.Layout.transform));
    ]
let json_of_attachment (attachment : Layout.attachment) : Json.t =
  Json.Object
    [
      ("construct", Json.of_int attachment.Layout.attachment_construct);
      ("range", json_of_range attachment.Layout.attachment_range);
      ("inline", Json.of_int attachment.Layout.attachment_inline);
      ("block", Json.of_int attachment.Layout.attachment_block);
      ("advance", Json.of_int attachment.Layout.attachment_advance);
      ("size", json_of_size attachment.Layout.attachment_size);
      ( "writing_mode",
        Json.String (Model.writing_mode_name attachment.Layout.attachment_writing_mode) );
      ("transform", Json.String (Layout.transform_name attachment.Layout.attachment_transform));
      ( "symbol",
        match attachment.Layout.attachment_symbol with
        | Some scalar -> Json.String (Utf8.of_scalar scalar)
        | None -> Json.Null );
    ]
let json_of_trim (trim : Layout.trim) : Json.t =
  Json.Object
    [
      ("cluster", Json.of_int trim.Layout.trim_cluster);
      ("amount", Json.of_int trim.Layout.trim_amount);
      ("side", Json.String (if trim.Layout.trim_before then "before" else "after"));
      ("rule", Json.String trim.Layout.trim_rule);
    ]
let json_of_line (line : Layout.line) : Json.t =
  Json.Object
    [
      ("range", json_of_range line.Layout.line_range);
      ("inline_origin", Json.of_int line.Layout.inline_origin);
      ("block_origin", Json.of_int line.Layout.block_origin);
      ("inline_extent", Json.of_int line.Layout.inline_extent);
      ("block_extent", Json.of_int line.Layout.block_extent);
      ("clusters", Json.Array (List.map json_of_placement line.Layout.clusters));
      ("attachments", Json.Array (List.map json_of_attachment line.Layout.attachments));
      ("trims", Json.Array (List.map json_of_trim line.Layout.trims));
    ]
let json_of_diagnostic (diagnostic : Layout.diagnostic) : Json.t =
  Json.Object
    [
      ("code", Json.String diagnostic.Layout.code);
      ("severity", Json.String (Layout.severity_name diagnostic.Layout.severity));
      ( "range",
        match diagnostic.Layout.diagnostic_range with
        | Some range -> json_of_range range
        | None -> Json.Null );
      ("jlreq", Json.String diagnostic.Layout.jlreq);
    ]

(** A layout result as the [response] object.
    Order is fixed rather than incidental: the runner compares parsed values, so field order cannot change an answer, but a stable order makes a captured stdout diffable by eye during development. *)
let response ~(lines : Json.t list) ~(diagnostics : Json.t list) : Json.t =
  Json.Object [ ("lines", Json.Array lines); ("diagnostics", Json.Array diagnostics) ]
let json_of_layout (layout : Layout.t) : Json.t =
  response
    ~lines:(List.map json_of_line layout.Layout.lines)
    ~diagnostics:(List.map json_of_diagnostic layout.Layout.diagnostics)

(** A paragraph that produced no lines and no diagnostics. *)
let empty_response : Json.t = response ~lines:[] ~diagnostics:[]

(** The code of the one refusal the protocol's closed vocabulary holds. *)
let break_inside_construct = "input.break-inside-construct"

(** The [refusal] response to a request that states a break strictly inside an indivisible construct, in place of [lines] and [diagnostics].
    Its range is the empty range at [offset], the least refused offset among the breaks the request states (docs/decisions/construct-break-refusal.md, "How the refusal is answered"). *)
let refusal_response ~(offset : int) : Json.t =
  Json.Object
    [
      ( "refusal",
        Json.Object
          [ ("code", Json.String break_inside_construct); ("range", json_of_range (offset, offset)) ]
      );
    ]

(** The envelope carrying one answer. *)
let wrap version ~(id : string) ~(response : Json.t) : Json.t =
  Json.Object
    [
      ("protocol", Json.String version);
      ("spec", Json.String spec);
      ("id", Json.String id);
      ("response", response);
    ]

let envelope_of_response ~id ~response = wrap protocol ~id ~response

(** Compute both nonnegative products before narrowing to the response unit. *)
let grid_span body count gap =
  if body <= 0 || count <= 0 || gap < 0 then fail "invalid page dimension";
  let product size n = Int64.mul (Int64.of_int size) (Int64.of_int n) in
  let total = Int64.add (product body count) (product gap (count - 1)) in
  if Int64.compare total 2147483647L > 0 then fail "page dimension exceeds i32";
  Int64.to_int total

type label_edge = Top_outer | Top_center | Bottom_outer | Bottom_center | Fore_edge

type page_copy = {
  head_position : label_edge;
  number_position : label_edge;
  clearance : int option;
  label_inset : bool option;
  narrow_pair : bool;
  odd_head : (string * Model.size) option;
  even_head : (string * Model.size) option;
  page_number : Model.size option;
}

let page_copy value =
  closed "labels" value [ "odd_head"; "even_head"; "page_number"; "head_position"; "number_position"; "gap"; "inset"; "pair_spacing" ];
  let size data =
    let result = size_of_json "label" data in
    if result.Model.inline <= 0 || result.Model.block <= 0 then fail "invalid label size";
    result
  in
  let title item =
    closed "running head" item [ "text"; "size" ];
    let text = string_field "running head" item "text" in
    if String.equal text "" then fail "empty running head";
    (text, size (required "running head" item "size"))
  in
  let read name parse = Option.map parse (object_field "labels" value name) in
  let odd_head = read "odd_head" title and even_head = read "even_head" title in
  let page_number = read "page_number" size in
  if Option.is_none odd_head && (Option.is_some even_head || Option.is_none page_number) then
    fail "missing running head";
  let edge item =
    match Json.string_value item with
    | Some "top-outer" -> Top_outer
    | Some "top-center" -> Top_center
    | Some "bottom-outer" -> Bottom_outer
    | Some "bottom-center" -> Bottom_center
    | Some "fore-edge" -> Fore_edge
    | _ -> fail "unknown label position" in
  let head_position = Option.value ~default:Top_outer (read "head_position" edge) in
  let number_position = Option.value ~default:Bottom_outer (read "number_position" edge) in
  let clearance = read "gap" (fun v ->
    let n = integer "gap" v in if n < 0 then fail "negative gap"; n) in
  let label_inset = read "inset" (fun v ->
    if v = Json.Bool true then true else if v = Json.Bool false then false else fail "invalid inset") in
  let narrow_pair = match read "pair_spacing" Json.string_value with
    | Some (Some "one-and-half") -> true
    | None | Some (Some "double") -> false
    | _ -> fail "invalid pair spacing" in
  { odd_head; even_head; page_number; head_position; number_position; clearance; label_inset; narrow_pair }

type page_grid = {
  labels : page_copy option;
  measure : int;
  em : int;
  vertical : bool;
  columns : int;
  capacity : int;
  column_step : int;
  line_step : int;
  orphan_lines : int;
  widow_lines : int;
}

type heading_start = Auto | Column | Page | Recto | Verso

type heading = { slots : int; move_even : bool; boundary : heading_start }

let advance grid (ordinal, slot) count =
  (ordinal + ((slot + count) / grid.capacity), (slot + count) mod grid.capacity)

let heading_start grid (ordinal, slot) boundary =
  let column = if slot = 0 then ordinal else ordinal + 1 in
  let page = (column + grid.columns - 1) / grid.columns in
  match boundary with
  | Auto -> (ordinal, slot)
  | Column -> (column, 0)
  | Page -> (page * grid.columns, 0)
  | Recto -> ((page + (page mod 2)) * grid.columns, 0)
  | Verso -> ((page + 1 - (page mod 2)) * grid.columns, 0)

let position_row ?(inset = 0) grid ordinal at depth fields =
  let column = ordinal mod grid.columns and number = (ordinal / grid.columns) + 1 in
  let inline = (column * grid.column_step) + inset in
  let x, y =
    if grid.vertical then (((grid.capacity - 1) * grid.line_step) + grid.em - at - depth, inline)
    else (inline, at)
  in
  (ordinal, Json.Object
    (("page", Json.of_int number) :: ("column", Json.of_int column)
    :: ("x", Json.of_int x) :: ("y", Json.of_int y) :: fields))

let heading_first grid start group =
  let fits (ordinal, slot) =
    let remaining = grid.capacity - slot in
    group.slots < remaining ||
    (group.slots = remaining && not group.move_even && grid.vertical && grid.columns = 1
      && ordinal mod 2 = 1)
  in
  let initial = heading_start grid (advance grid start 0) group.boundary in
  let first =
    match group.boundary with
    | Auto when not (fits initial) -> (fst initial + 1, 0)
    | Auto | Column | Page | Recto | Verso -> initial
  in
  if fits first then Some first else None

let place_block plan start heading rows =
  match plan, heading with
  | None, _ -> Some (start, List.map (fun (_, fields) -> (0, Json.Object fields)) rows)
  | Some grid, None ->
    let place i (_, fields) =
      let ordinal, slot = advance grid start i in
      position_row grid ordinal (slot * grid.line_step)
        grid.em fields
    in
    Some (advance grid start (List.length rows), List.mapi place rows)
  | Some grid, Some group ->
    match heading_first grid start group with
    | None -> None
    | Some first ->
    let gap = grid.line_step - grid.em in
    if List.is_empty rows || List.exists (fun (n, _) -> n <= 0) rows then None
    else
      let reserved = group.slots * grid.line_step in
      let spare = List.fold_left (fun free (depth, _) -> free - depth - gap) reserved rows in
      if spare < 0 then None
      else
        let leading = (snd first * grid.line_step) + (spare / 2) in
        let place at (depth, fields) =
          (at + depth + gap, position_row grid (fst first) at depth fields)
        in
        let _, placed = List.fold_left_map place leading rows in
        Some (advance grid first group.slots, placed)

let balance_ending plan ((base, entered) as start) ((next, unused) as finish) rows =
  match plan with
  | None -> rows
  | Some grid when grid.columns = 1 || start = finish -> rows
  | Some grid ->
    let last = if unused = 0 then next - 1 else next in
    let first = max base (last - (last mod grid.columns)) in
    let prefix = if first = base then entered else 0 in
    let available = grid.columns - (first mod grid.columns) in
    let used = ((next - first) * grid.capacity) + unused in
    let height = max (prefix + 1) ((used + available - 1) / available) in
    let keep (name, _) = not (List.mem name [ "page"; "column"; "x"; "y" ]) in
    let prior = (first - base) * grid.capacity in
    let rec move acc i lines =
      if i < entered then List.rev_append acc lines
      else match lines with
        | (_, row) :: rest ->
          let fields = match Json.object_value row with
            | Some fields -> fields
            | None -> fail "expected closing line"
          in
          let ordinal,slot =
            if grid.vertical || i < prior then (base + i/grid.capacity, i mod grid.capacity)
            else (first + (i-prior)/height, (i-prior) mod height) in
          let position = position_row grid ordinal
            (slot * grid.line_step) grid.em (List.filter keep fields) in
          move (position :: acc) (i - 1) rest
        | [] -> fail "missing closing line"
    in
    move [] (prior + used - 1) rows

let grouped pairs =
  let take acc = function
    | key, value ->
      (match acc with
       | (last, values) :: rest when Int.equal key last -> (last, value :: values) :: rest
       | _ -> (key, [value]) :: acc)
  in
  List.fold_left take [] (List.rev pairs)

let document_spreads grid lines =
  let columns = grouped (List.mapi (fun index (ordinal, _) -> (ordinal, index)) lines) in
  let column (ordinal, indices) =
    let number = (ordinal / grid.columns) + 1 and index = ordinal mod grid.columns in
    let bounds = match indices with
      | [] -> fail "empty column"
      | first :: _ -> json_of_range (first, first + List.length indices)
    in
    (number, Json.Object [ ("index", Json.of_int index); ("lines", bounds) ])
  in
  let page (number, columns) =
    let side = if Bool.equal grid.vertical (number mod 2 = 1) then "left" else "right" in
    (number / 2, Json.Object
      [ ("number", Json.of_int number); ("side", Json.String side); ("columns", Json.Array columns) ])
  in
  let spread (index, pages) =
    Json.Object [ ("index", Json.of_int index); ("pages", Json.Array pages) ]
  in
  let rec include_blanks number acc = function
    | [] -> List.rev acc
    | ((next, _) :: _ as all) when number < next -> include_blanks (number + 1) ((number, []) :: acc) all
    | (next, occupied) :: rest -> include_blanks (next + 1) ((next, occupied) :: acc) rest
  in
  columns |> List.map column |> grouped |> include_blanks 1 [] |> List.map page |> grouped |> List.map spread

let measured_field reason check =
  try check ()
  with Invalid _ | Normalize.Invalid _ | Style.Invalid _ -> fail "%s" reason

let page_geometry body =
  let page = measured_field "invalid page" (fun () ->
    let page = required "document" body "page" in
    if Option.is_none (Json.object_value page) then fail "expected a page";
    closed "page" page
      [ "em"; "characters_per_line"; "lines_per_column"; "columns"; "line_gap"; "column_gap";
        "orphan_minimum_lines"; "widow_minimum_lines"; "labels" ];
    page) in
  let field minimum name =
    measured_field ("invalid page " ^ name) (fun () ->
      let value = integer_field "page" page name in
      if value < minimum then fail "invalid page field";
      value)
  in
  let em = field 1 "em" in
  let characters = field 1 "characters_per_line" in
  let capacity = field 1 "lines_per_column" in
  let columns = field 1 "columns" in
  let line_gap = field 0 "line_gap" in
  let column_gap = field 0 "column_gap" in
  let measure = grid_span em characters 0 in
  let inline = grid_span measure columns column_gap in
  let block = grid_span em capacity line_gap in
  let limit name =
    measured_field ("invalid page " ^ name) (fun () ->
      match object_field "page" page name with
      | None -> 1
      | Some value ->
        let n = integer name value in
        if n < 1 || n > 65535 then fail "invalid line minimum";
        n) in
  let orphan_lines = limit "orphan_minimum_lines" in
  let widow_lines = limit "widow_minimum_lines" in
  let labels = measured_field "invalid page labels" (fun () ->
      Option.map page_copy (object_field "page" page "labels")) in
  let width, height =
    match string_field "document" body "writing_mode" with
    | "horizontal-tb" -> (inline, block)
    | "vertical-rl" -> (block, inline)
    | other -> fail "invalid writing mode %s" other
  in
  let grid =
    Json.Object
      [ ("width", Json.of_int width); ("height", Json.of_int height);
        ("line_extent", Json.of_int measure) ]
  in
  let plan =
    {
      em;
      measure;
      vertical = String.equal (string_field "document" body "writing_mode") "vertical-rl";
      columns;
      capacity;
      column_step = measure + column_gap;
      line_step = em + line_gap;
      orphan_lines;
      widow_lines;
      labels;
    }
  in
  (measure, grid, Some plan)

let check_construct source value =
  let open Construct in
  let item = construct_of_json value in
  let first, last = item.range in
  if first >= last || not (Utf8.is_boundary source first && Utf8.is_boundary source last)
  then fail "invalid construct range";
  match item.kind with
  | Jidori { cells } | Furiwake { columns = cells; _ } ->
      if cells < 1 || cells > 65535 then fail "invalid cell count"
  | Ruby { runs; _ } ->
      let nonempty (a, b) = a < b in
      List.iter (fun run ->
        if not (nonempty run.run_base && nonempty run.run_annotation) then
          fail "empty ruby run") runs
  | Tate_chu_yoko | Warichu | Formula | Emphasis_dots _ | Reference_mark _ | Script _ -> ()

let optional_fields source body =
  let items name check =
    measured_field ("invalid " ^ name) (fun () ->
      List.iter check (optional_array "request" body name))
  in
  let setting name check =
    measured_field ("invalid " ^ name) (fun () ->
      Option.iter check (object_field "request" body name))
  in
  items "breaks" (fun entry ->
    let offset = (break_of_json entry).Paragraph.offset in
    if offset <= 0 || offset >= String.length source || not (Utf8.is_boundary source offset)
    then fail "expected an internal break");
  items "constructs" (check_construct source);
  items "tab_stops" (fun entry ->
    if (tab_stop_of_json entry).Paragraph.position <= 0 then fail "invalid position");
  setting "first_line_indent" (fun value ->
    let indent = non_negative "indent" value in
    if indent >= integer_field "request" body "line_extent" then fail "invalid indent");
  setting "alignment" (fun value ->
    if not (Expected.choice [ "start"; "center"; "end"; "justify" ] value)
    then fail "invalid alignment");
  setting "widow_minimum_clusters" (fun value ->
    let count = integer "widow" value in
    if count < 1 || count > 65535 then fail "invalid minimum");
  Option.iter (fun value ->
    match Json.string_value value with
    | None -> fail "writing_mode must be a string"
    | Some mode -> measured_field "invalid writing_mode" (fun () ->
        ignore (writing_mode_of_string "request" mode))) (Json.member "writing_mode" body);
  setting "style" (fun value -> ignore (style_of_json value))

(** Inspect the measured fields in protocol order before normalization. *)
let measured_fields body =
  let field = measured_field in
  field "unexpected request field" (fun () ->
      closed "request" body
        [ "source"; "size"; "frame"; "clusters"; "line_extent"; "breaks"; "constructs";
          "tab_stops"; "first_line_indent"; "alignment"; "widow_minimum_clusters";
          "writing_mode"; "style" ]);
  let source = field "request source must be a string" (fun () ->
      string_field "request" body "source") in
  let size = field "invalid request size" (fun () ->
      let size = required "request" body "size" in
      if Option.is_none (Json.object_value size) then fail "expected a size";
      closed "size" size [ "inline"; "block" ];
      size) in
  let positive value name reason =
    if not (Option.fold ~none:false ~some:Expected.positive (Json.member name value)) then
      fail "%s" reason
  in
  positive size "inline" "invalid size inline";
  positive size "block" "invalid size block";
  field "invalid request frame" (fun () ->
      ignore (frame_of_string "request" (string_field "request" body "frame")));
  field "invalid request clusters" (fun () ->
      let next expected item =
        let open Model in
        let cluster = cluster_of_json item in
        if cluster.first <> expected || cluster.last <= expected
           || not (Utf8.is_boundary source cluster.last)
           || Option.fold ~none:false ~some:(fun (s : Model.size) ->
                s.inline <= 0 || s.block <= 0) cluster.size_override
        then fail "invalid measured range";
        cluster.last
      in
      let last = List.fold_left next 0 (array_field "request" body "clusters") in
      if last <> String.length source then fail "incomplete coverage");
  positive body "line_extent" "invalid line_extent";
  optional_fields source body

(** Check the envelope in field order before reading the paragraph or document. *)
let request_of_json ?(number = 1) (envelope : Json.t) : request =
  if Option.is_none (Json.object_value envelope) then fail "message must be an object";
  let version =
    match Json.member_string "protocol" envelope with
    | Some found when String.equal found protocol || String.equal found document_protocol -> found
    | _ -> fail "unsupported protocol"
  in
  if Json.member_string "spec" envelope <> Some spec then fail "unsupported specification";
  let id =
    match Json.member_string "id" envelope with
    | Some found when String.length found > 0 -> found
    | _ -> fail "id must be a non-empty string"
  in
  let body =
    match Json.member "request" envelope with
    | None -> fail "request is required"
    | Some found when Option.is_some (Json.object_value found) -> found
    | Some _ -> fail "request must be an object"
  in
  let names = Json.names envelope in
  List.iter
    (function
      | "protocol" | "spec" | "id" | "request" | "expected" | "rules" -> ()
      | _ -> fail "unexpected envelope field")
    names;
  if List.mem "expected" names <> List.mem "rules" names then
    fail "expected and rules must occur together";
  (match (Json.member "rules" envelope, Json.member "expected" envelope) with
  | Some labels, Some result ->
      if not (Expected.rules labels) then fail "invalid suite rules";
      let matches_grid grid =
        if Json.has "page" body then
          try
            let _, actual, _ = page_geometry body in
            Json.canonical grid = Json.canonical actual
          with Invalid _ -> true
        else Json.is_null grid
      in
      if not (if String.equal version protocol then Expected.paragraph result
              else Expected.document matches_grid result) then
        fail "invalid expected response"
  | _ -> ());
  { id; body; number; version }


let document_field number reason read =
  try measured_field reason read with Invalid message -> fail "line %d: %s" number message

let document_block number mode measure value =
  let heading = document_field number "invalid block" (fun () ->
    match string_field "block" value "kind" with
    | "paragraph" ->
      closed "paragraph" value [ "id"; "kind"; "text" ];
      None
    | "heading" ->
      closed "heading" value [ "id"; "kind"; "text"; "line_span"; "even_page_end"; "break_before" ];
      let slots = integer_field "heading" value "line_span" in
      if slots <= 0 then fail "invalid line span";
      let move_even =
        if not (Json.has "even_page_end" value) then false
        else match string_field "heading" value "even_page_end" with
          | "keep" -> false
          | "move" -> true
          | _ -> fail "invalid heading option"
      in
      let boundary =
        if not (Json.has "break_before" value) then Auto
        else match string_field "heading" value "break_before" with
          | "auto" -> Auto
          | "column" -> Column
          | "page" -> Page
          | "recto" -> Recto
          | "verso" -> Verso
          | _ -> fail "invalid heading start"
      in
      Some { slots; move_even; boundary }
    | _ -> fail "unknown block kind")
  in
  let id = document_field number "invalid block id" (fun () ->
    let key = string_field "block" value "id" in
    if String.equal key "" then fail "empty block identifier";
    key)
  in
  let fields = document_field number "invalid block text" (fun () ->
    let text = required "block" value "text" in
    if Json.has "line_extent" text || Json.has "writing_mode" text then
      fail "conflicting document settings";
    match Json.object_value text with
    | None -> fail "block text must be an object"
    | Some fields -> fields)
  in
  let request =
    Json.Object (("line_extent", Json.of_int measure) :: ("writing_mode", Json.String mode) :: fields)
  in
  (try measured_fields request with Invalid reason -> fail "line %d: %s" number reason);
  (id, (heading, String.length (string_field "request" request "source"), request))

let build_block request =
  match paragraph_of_json request with
  | paragraph -> Ok paragraph
  | exception Paragraph.Break_inside_construct offset -> Error offset

module Block_ids = Set.Make (String)

let compose_paragraph (paragraph, style) = Pipeline.compose paragraph style

let anchor_offset anchor =
  match Json.integer_value (required "anchor" anchor "offset") with
  | Some value when Int64.compare value 0L >= 0 -> value
  | Some _ | None -> fail "invalid anchor offset"

type note_mark = { target : string; byte : int64; inset : int; source_end : int }
type marked_line = { key : string; item : Layout.line; mark : note_mark option }
module Source_offsets = Set.Make (Int64)
module By_id = Map.Make (String)

let read_note number measure value =
  let block, target, byte, inset = document_field number "invalid footnote" (fun () ->
    closed "note" value [ "kind"; "id"; "text"; "anchor" ];
    if not (String.equal (string_field "note" value "kind") "footnote") then fail "invalid note";
    let id = string_field "note" value "id" in
    let text = required "note" value "text" in
    let cell = integer_field "size" (required "note" text "size") "inline" in
    if cell <= 0 then fail "invalid note cell";
    let anchor = required "note" value "anchor" in
    closed "anchor" anchor [ "block_id"; "offset" ];
    let target = string_field "anchor" anchor "block_id" in
    if String.equal id "" || String.equal target "" then fail "empty identifier";
    let byte = anchor_offset anchor in
    let block = Json.Object [ ("kind", Json.String "paragraph"); ("id", Json.String id); ("text",text) ] in
    block, target, byte, measure mod cell)
  in
  let key, (_, source_end, input) = document_block number "horizontal-tb" (max 1 (measure - inset)) block in
  if source_end = 0 then fail "line %d: invalid footnote" number;
  key, { target; byte; inset; source_end }, input

type picture = {
  picture_id : string;
  paragraph_id : string;
  offset : int64;
  dimensions : Model.size;
  inside : int;
  outside : int;
  wrap : (string * int option * int) option;
}

let read_picture value =
  closed "illustration" value [ "id"; "anchor"; "size"; "weight"; "wrap" ];
  let picture_id = string_field "illustration" value "id" in
  if String.equal picture_id "" then fail "illustration id must be non-empty";
  let anchor = required "illustration" value "anchor" in
  closed "anchor" anchor [ "block_id"; "offset" ];
  let paragraph_id = string_field "anchor" anchor "block_id" in
  if String.equal paragraph_id "" then fail "empty identifier";
  let offset = anchor_offset anchor in
  let dimensions = size_of_json "illustration" (required "illustration" value "size") in
  let inside, outside = match object_field "illustration" value "weight" with
    | None -> 2, 1
    | Some pair -> range_of_json "weight" pair
  in
  if min dimensions.Model.inline dimensions.Model.block <= 0 || min inside outside <= 0
  then fail "nonpositive illustration size or weight";
  let wrap = Option.map (fun opts ->
    closed "wrap" opts ["side";"gap";"minimum_cells"];
    let side = string_field "wrap" opts "side" in
    if not (List.mem side ["inline-start";"inline-end"]) then fail "invalid illustration side";
    let spacing = Option.map (non_negative "gap") (object_field "wrap" opts "gap") in
    let least = Option.value ~default:9 (Option.map (integer "minimum_cells") (object_field "wrap" opts "minimum_cells")) in
    if least <= 0 then fail "minimum_cells must be positive";
    side,spacing,least) (object_field "illustration" value "wrap") in
  { picture_id; paragraph_id; offset; dimensions; inside; outside; wrap }

type dividable = {
  table_id : string;
  reference : string;
  mark_byte : int64;
  width : int;
  caption : int;
  header : int;
  data_rows : int list;
  space : int option;
  every : bool;
  both : bool;
}

type strip = int * int * (int * int) option
type page_state = (int * int * int * strip list * int list * int * bool * int option * bool)
                  * (int * int * int) list * int option
type page_cut = {
  slice_start : int;
  slice_end : int;
  absolute : int;
  row : int;
  shift : int;
  available : int;
  images : (picture * int) list;
  notes : (int * marked_line) list;
  tables : (int * Json.t) list;
}

type page_score = int * int * (int * int)
type page_path = page_score * (int * page_cut) list

module Agenda = Set.Make(struct
  type t = page_score * (int * int) * page_state
  let compare = Stdlib.compare
end)

module States = Map.Make(struct
  type t = (int * int) * page_state
  let compare = Stdlib.compare
end)

let reserve_strip grid active slice_start slice_end pictures slot =
  let step = grid.line_step and width = grid.measure and cell = grid.em in
  let first = List.fold_left (fun edge (_,b,_) -> max b edge) slot active in
  let reserve (edge,bands,added) pic =
    if pic.offset < Int64.of_int slice_start || pic.offset >= Int64.of_int slice_end then edge,bands,added
    else
      let stop = edge + ((pic.dimensions.Model.block + step - cell + step - 1) / step) in
      let limits = Option.bind pic.wrap (fun (side,spacing,least) ->
        let room = width - pic.dimensions.Model.inline - Option.value ~default:cell spacing in
        let measure = (room / cell) * cell in
        if measure < least * cell || measure * 4 <= width then None
        else if String.equal side "inline-start" then Some (width - measure,width)
        else Some (0,measure)) in
      stop, (edge,stop,limits)::bands, (pic,edge)::added in
  let bottom,bands,images = List.fold_left reserve (first,[],[]) pictures in
  bottom, active @ List.rev bands, List.rev images

let line_strip grid pictures (column,slot,total,active,limits,_,_,room,_) slice_start slice_end depth =
  let step = grid.line_step in
  let bottom,bands,images = reserve_strip grid active slice_start slice_end pictures slot in
  let rec seek row =
    let stop = row + ((depth + step - grid.em + step - 1) / step) in
    let rec fit left right = function
      | [] ->
        let pending = List.filter (fun (_,b,_) -> stop < b) bands in
        let cut = {slice_start;slice_end;absolute = column;row;shift = left;
                   available = right-left;images;notes=[];tables=[]} in
        Some ((column,stop,total+1,pending,List.filter (fun n -> n > total+1) limits,0,false,room,false),cut)
      | (a,b,limits)::rest ->
        if b <= row || stop <= a then fit left right rest
        else match limits with
        | Some (lo,hi) when max left lo < min right hi -> fit (max left lo) (min right hi) rest
        | Some _ | None -> seek b
    in
    if stop > grid.capacity then None else fit 0 grid.measure bands
  in
  if bottom > grid.capacity then None else seek slot

let column_depth grid = (grid.capacity - 1) * grid.line_step + grid.em

let vacancy grid used room =
  let free = Option.value ~default:(column_depth grid) room in
  if used = 0 then free else
    free - used * grid.line_step + (if Option.is_some room then 0 else grid.line_step - grid.em)

let note_depth first one =
  let depth = one.Layout.block_extent in depth + (depth+1)/2 + (if first then 2 else 0)

let title_strip grid group (column,slot,total,bands,limits,prior,_,room,_) slice_start slice_end depth is_last =
  let used = List.fold_left (fun edge (_,b,_) -> max b edge) slot bands in
  match heading_first grid (column,used) group with
  | None -> None
  | Some (absolute,row) ->
    let taken = prior + depth + grid.line_step - grid.em in
    let retained = if absolute = column then room else None in
    if depth <= 0 || taken > group.slots * grid.line_step ||
       (Option.is_some retained && vacancy grid (row+group.slots) retained <= 0) then None
    else
      let after = if is_last then row + group.slots else row in
      let pending = List.filter (fun n -> n > total+1) limits in
      let state = absolute, after, total+1, [], pending, (if is_last then 0 else taken),
                  is_last && after < grid.capacity,retained,false in
      let cut = {slice_start;slice_end;absolute;row;shift=0;available=grid.measure;images=[];notes=[];tables=[]} in
      Some (state,cut)

let page_rank a b (((overrun,rest,slack),cuts) : page_path) =
  ((if a then 0 else overrun), (if b then 0 else rest), slack,
   List.rev_map (fun (source,step) -> source, step.slice_end, -step.absolute) cuts,
   List.concat_map (fun (_,step) ->
     List.filter_map (fun (col,row) -> if Json.has "illustration" row then Some col else None) step.tables) (List.rev cuts))

let page_winners candidate kept =
  let best a b =
    List.fold_left (fun current path ->
      if page_rank a b path < page_rank a b current then path else current) candidate kept in
  List.sort_uniq (fun x y -> compare (page_rank false false x) (page_rank false false y))
    [best false false; best true false; best false true; best true true]

let add_space (high,low) amount =
  let base = 1 lsl 31 in
  let sum = low + (amount mod base) in
  high + (amount / base) + (sum / base), sum mod base

let release_notes grid marks cost (state,cut) =
  let base,slot,total,bands,limits,_,_,room,_ = state in
  let occupied = List.fold_left (fun edge (_,b,_) -> max b edge) slot bands in
  let reserve ((ordinal,used,left,score,placed) as prior) (at,row) =
    if at < cut.slice_start || at >= cut.slice_end then prior
    else
      let available = Option.value ~default:(column_depth grid) left in
      let after = available - note_depth (Option.is_none left) row.item in
      if vacancy grid used (Some after) >= 0 then
        ordinal, used, Some after, score, (ordinal,row)::placed
      else
        let slack = vacancy grid used left in
        let rest = column_depth grid - note_depth true row.item in
        ordinal+1, 0, Some rest, add_space score (slack*slack), (ordinal+1,row)::placed in
  if vacancy grid occupied room < 0 then None
  else
    let dest,_,remaining,space,placed =
      List.fold_left reserve (base,occupied,room,cost,[]) marks in
    let next,active = if dest = base then slot,bands else 0,[] in
    Some ((dest,next,total,active,limits,0,false,remaining,false),{cut with notes=List.rev placed},space)

let release_tables grid tables blocked ((state,cut,cost) as original) =
  let column,slot,total,bands,limits,_,_,room,_ = state in
  let used = List.fold_left (fun edge (_,b,_) -> max b edge) slot bands in
  let step = grid.line_step and gap = grid.line_step - grid.em in
  let move (ordinal,at,free,charge,parts) =
    let slack = max 0 (vacancy grid at free) in
    ordinal+1,0,None,add_space charge (slack*slack),parts in
  let address n = Json.Array [Json.of_int ((n / grid.columns) + 1); Json.of_int (n mod grid.columns)] in
  let rec consume free index = function
    | height :: more when height <= free -> consume (free-height) (index+1) more
    | remaining -> index,free,remaining
  in
  let rec fragment item ((ordinal,at_slot,free,charge,parts) as current) index rows =
    let first = index = 0 and page = (ordinal / grid.columns) + 1 in
    let head = first || item.every || not grid.vertical || page mod 2 = 0 in
    let at = if at_slot = 0 then 0 else at_slot * step - gap + Option.value ~default:gap item.space in
    let caption = if first then item.caption else 0 in
    let header = if head then item.header else 0 in
    let edge = match free with None -> column_depth grid | Some remaining -> remaining-gap in
    let finish,rest,later = consume (edge-at-caption-header) index rows in
    if at_slot >= grid.capacity || finish = index then
      if at_slot = 0 && Option.is_none free then None else fragment item (move current) index rows
    else
      let last = List.is_empty later and height = edge - rest - at in
      let prior = if first then Json.Null else address (ordinal-1) in
      let next = if last then Json.Null else address (ordinal+1) in
      let anchor = Json.Object [("block_id",Json.String item.reference);("offset",Json.Int item.mark_byte)] in
      let size = Json.Object [("inline",Json.of_int item.width);("block",Json.of_int height)] in
      let data = Json.Object [("anchor",anchor);("size",size);("rows",json_of_range (index,finish));
        ("header",Json.Bool (header > 0));("caption",Json.Bool (caption > 0));
        ("leading_rule",Json.Bool true);("trailing_rule",Json.Bool (last || item.both));
        ("previous",prior);("next",next)] in
      let row = position_row grid ordinal at height [("block_id",Json.String item.table_id);("table",data)] in
      let placed = ordinal,(at+height+gap+step-1)/step,free,charge,row::parts in
      if last then Some placed else fragment item (move placed) finish later in
  let insert current (rank,item) =
    let offset = Int64.to_int item.mark_byte in
    if offset < cut.slice_start || offset >= cut.slice_end then current
    else Option.bind current (fun here ->
      match fragment item here 0 item.data_rows with
      | None -> blocked rank item.table_id; None
      | Some _ as placed -> placed) in
  match List.fold_left insert (Some (column,used,room,cost,[])) tables with
  | None -> None
  | Some (_,_,_,_,[]) -> Some original
  | Some (dest,after,left,fee,parts) ->
    let final = dest,after,total,[],limits,0,false,left,dest <> cut.absolute in
    Some (final,{cut with tables=cut.tables @ List.rev parts},fee)

let enter_booking grid ((base,_,reserved,price,entries,shift) as flow) =
  match reserved with
  | None -> flow
  | Some next ->
    let col,slot,total,bands,limits,_,_,room,_ = base in
    let used = List.fold_left (fun edge (_,b,_) -> max edge b) slot bands in
    let slack = max 0 (vacancy grid used room) in
    (col+1,next,total,[],limits,0,false,None,true),[],None,
      add_space price (slack*slack),entries,shift

let place_plate grid source final flow pic =
  let ((column,slot,total,bands,limits,prior,keep,room,split) as state),
      trail,_,price,parts,shift = enter_booking grid flow in
  let step = grid.line_step and gap = grid.line_step-grid.em in
  let height = pic.dimensions.Model.block in
  let slots = (height+gap+step-1)/step in
  let used = List.fold_left (fun edge (_,b,_) -> max b edge) slot bands in
  let bottom = match room with Some free -> max 0 (free-gap) | None -> column_depth grid in
  let free = max 0 (bottom - used*step) in
  let draw ordinal at placement =
    let inset = (grid.measure-pic.dimensions.Model.inline)/2 in
    let mark = Json.Object [("block_id",Json.String pic.paragraph_id);("offset",Json.Int pic.offset)] in
    let meta = Json.Object [("anchor",mark);("size",json_of_size pic.dimensions);("placement",Json.String placement)] in
    position_row ~inset grid ordinal at height
      [("block_id",Json.String pic.picture_id);("illustration",meta)] :: parts in
  if height <= free then
    let top = used*step + (min (slots*step-gap) free-height)/2 in
    let after = used+slots in
    (column,after,total,[],limits,prior,keep && after < grid.capacity,room,split),[],None,
      price,draw column top "after-reference",shift
  else match List.find_opt (fun (at,_,_) -> height <= bottom-at*step) trail with
    | Some (at,i,before) when free*pic.outside >= (height-free)*pic.inside ->
      let running = i = source && not final in
      let short = List.length (List.filter (fun (n,j,_) -> j = i && n >= at) trail) < grid.widow_lines in
      let until = before + grid.widow_lines in
      let pending = if before <> 0 && running && until > total then until::limits else limits in
      let orphan = if before <> 0 && before < grid.orphan_lines then 1_000_000_000 else 0 in
      let widow = if before <> 0 && not running && short then 1_000_000_000 else 0 in
      (column+1,used-at,total,[],pending,prior,keep,None,split),[],None,
        add_space price (orphan + widow),draw column (bottom-height) "column-foot",Some at
    | _ -> state,[],Some slots,price,draw (column+1) 0 "next-column",shift

let move_suffix ordinal shift rows =
  match shift with
  | None -> rows
  | Some at ->
    List.map (fun (i,cut) ->
      if cut.absolute = ordinal && cut.row >= at then
        i,{cut with absolute=ordinal+1;row=cut.row-at}
      else i,cut) rows

let page_search grid inputs registrations tables =
  let records = List.fold_left (fun acc item -> By_id.update item.reference
    (fun old -> Some (item :: Option.value ~default:[] old)) acc) By_id.empty (List.rev tables)
    |> By_id.map (fun group ->
         List.stable_sort (fun a b -> Int64.compare a.mark_byte b.mark_byte) group
         |> List.mapi (fun index table -> index,table)) in
  let sources = Array.map (fun (_,_,paragraph,_,_) -> Pipeline.prepare_candidates paragraph) inputs in
  let count = Array.length sources in
  let last_plate = Array.mapi (fun index (_,_,_,_,pics) ->
    List.fold_left (fun start pic ->
        if Option.is_some pic.wrap then start else max start (Some (index,Int64.to_int pic.offset))) None pics)
      inputs |> Array.fold_left max None in
  let search retry =
    let initial = ((0,0,0,[],[],0,false,None,false),[],None) and zero = (0,0,(0,0)) in
    let agenda = ref (Agenda.singleton (zero,(0,0),initial)) in
    let failure = ref None in
    let blocked source index rank key =
      failure := max !failure (Some (source,index,rank,key)) in
    let cache = ref (States.singleton ((0,0),initial) [(zero,[])]) in
    let retain finish state ((price,_) as path) =
      let kept = Option.value ~default:[] (States.find_opt (finish,state) !cache) in
      let best = page_winners path kept in
      cache := States.add (finish,state) best !cache;
      if List.exists (fun (value,_) -> value = price) best then
        agenda := Agenda.add (price,finish,state) !agenda
    in
    let rec visit () =
      match Agenda.min_elt_opt !agenda with
      | None ->
        let ((source,start),_),_ = States.max_binding !cache in
        let table = match !failure with
          | Some (i,j,_,key) when source = i && start = j -> Some key
          | _ -> None in
        Error (source,table)
      | Some ((price,((source,index) as at),here) as key) ->
        agenda := Agenda.remove key !agenda;
        if source = count then
          States.fold (fun (i,_) paths acc -> if i = at then paths @ acc else acc) !cache []
          |> List.sort (fun x y -> compare (page_rank false false x) (page_rank false false y))
          |> List.find_map (fun (_,steps) ->
              let parts = Array.make count [] in
              List.iter (fun (i,cut) -> parts.(i) <- cut :: parts.(i)) steps;
              Some parts) |> Option.to_result ~none:(source,None)
        else begin
          let paths = States.find (at,here) !cache in
          let label,heading,paragraph,style,pictures = inputs.(source) in
          let marks = Option.value ~default:[] (By_id.find_opt label registrations) in
          let tabular = Option.value ~default:[] (By_id.find_opt label records) in
          let candidates = sources.(source) in
          let last = Array.length candidates - 1 in
          let offset i = candidates.(i).Pipeline.candidate_offset in
          let widow = if retry.(source) then paragraph.Paragraph.widow else Paragraph.No_widow in
          let extend (((over,rest,space),steps) as path) =
            let (column,slot,total,bands,limits,prior,keep,room,split),trail,booked = here in
            if index = last || String.length paragraph.Paragraph.text.Model.source = 0 then
              retain (source+1,0) ((column,slot,0,bands,[],0,keep,room,false),trail,booked) path
            else
            let used = List.fold_left (fun edge (_,b,_) -> max b edge) slot bands in
            let slack = max 0 (vacancy grid used room) in
            let carried = split || (slot = 0 && Option.is_some room) in
            let pending = if total = 0 then limits else (total+grid.widow_lines)::limits in
            let rec offer i =
              let start = candidates.(index) and finish = candidates.(i) in
              let is_last = i = last and line_index = total in
              if finish.Pipeline.candidate_mandatory || Pipeline.break_is_legal paragraph style (offset i)
              then begin
                let depth = Pipeline.page_depth paragraph style ~start:(offset index) ~finish:(offset i) ~line_index ~is_last in
                let penalty = 1_000_000_000 in
                let attempt at =
                  let opened = match heading with
                    | Some group -> title_strip grid group at (offset index) (offset i) depth is_last
                        |> Option.map (fun (state,cut) -> state,cut,space)
                    | None ->
                      let wrapped = List.filter (fun p -> Option.is_some p.wrap) pictures in
                      let line = line_strip grid wrapped at (offset index) (offset i) depth in
                      Option.bind line (release_notes grid marks space) in
                  let next_slot = Option.value ~default:0 booked in
                  let found = Option.bind opened (fun (((dest,_,_,held,_,_,_,_,_) as base),cut,price) ->
                    let same = cut.absolute = column in
                    let waiting = if same then booked else None in
                    if (Option.is_some waiting && dest <> column) ||
                       (cut.absolute = column+1 && cut.row < next_slot) then None
                    else
                    let bare = Option.is_none heading && not keep && (not same || bands = []) &&
                               held = [] && cut.images = [] && cut.notes = [] in
                    let past = if bare && Some (source,cut.slice_start) <= last_plate then
                        (cut.row,source,total)::(if same then trail else []) else [] in
                    let first = if Option.is_some heading then 0 else cut.slice_start in
                    let relative = List.filter (fun p ->
                      let byte = Int64.to_int p.offset in
                      Option.is_none p.wrap && (Option.is_none heading || is_last) &&
                        first <= byte && byte < cut.slice_end) pictures in
                    let tab = List.exists (fun (_,item) ->
                      let byte = Int64.to_int item.mark_byte in
                      cut.slice_start <= byte && byte < cut.slice_end) tabular in
                    let drawn = List.fold_left (place_plate grid source is_last)
                      (base,past,waiting,price,[],None) relative in
                    let step,history,reserved,cost,entries,shift = if tab then enter_booking grid drawn else drawn in
                    let stamped = {cut with tables=List.rev entries} in
                    release_tables grid tabular (blocked source index) (step,stamped,cost)
                    |> Option.map (fun (after,row,charge) ->
                         ((after,(if tab then [] else history),reserved),row,charge,shift))) in
                  match found with
                  | None -> ()
                  | Some ((((_,_,_,_,unpaid,_,_,_,_),_,_) as state),cut,charged,shift) ->
                    let skipped = max 0 (vacancy grid next_slot None) in
                    let charged = if Option.is_some booked && cut.absolute > column+1
                                  then add_space charged (skipped*skipped) else charged in
                    let orphan = if total > 0 && total < grid.orphan_lines then penalty else 0 in
                    let fee =
                      if cut.absolute <> column && (slot > 0 || Option.is_some room) then slack*slack+orphan
                      else if carried then orphan else 0 in
                    let short = if is_last then penalty * List.length unpaid else 0 in
                    let narrowed = {paragraph with Paragraph.line_extent = cut.available} in
                    let line = Pipeline.line_cost narrowed style widow ~start ~finish ~line_index ~is_last in
                    let combined = Pipeline.add_cost {Pipeline.overrun = over; rest} line in
                    retain (source,i) state ((combined.Pipeline.overrun,combined.Pipeline.rest,add_space (add_space charged fee) short),move_suffix cut.absolute shift ((source,cut)::steps))
                in
                attempt (column,slot,total,bands,(if carried then pending else limits),prior,keep,room,false);
                let allow = match heading with
                  | None -> (slot > 0 || Option.is_some room) && not keep
                  | Some group -> prior = 0 && (used > 0 || Option.is_some room) && (Option.is_some booked || group.boundary = Auto) in
                if allow then attempt (column+1,Option.value ~default:0 booked,total,[],pending,0,false,None,false);
                if Option.is_some booked && Option.is_none heading then
                  attempt (column+2,0,total,[],pending,0,false,None,false)
              end;
              if i < last && not finish.Pipeline.candidate_mandatory then offer (i+1)
            in
            offer (index+1)
          in
          Option.iter extend (List.find_opt (fun (cost,_) -> cost = price) paths);
          visit ()
        end
    in visit ()
  in
  let satisfied i cuts =
    let _,_,paragraph,_,_ = inputs.(i) in
    match paragraph.Paragraph.widow, List.rev cuts with
    | Paragraph.Minimum_clusters n, cut::_ ->
      Paragraph.cluster_index_at_or_after paragraph cut.slice_end -
      Paragraph.cluster_index_at_or_after paragraph cut.slice_start >= n
    | Paragraph.No_widow, _ | Paragraph.Minimum_clusters _, [] -> true in
  Result.map (fun natural ->
    let retry = Array.mapi (fun i cuts -> not (satisfied i cuts)) natural in
    if Array.exists Fun.id retry then
      match search retry with
      | Ok bought when Array.for_all Fun.id (Array.mapi (fun i cuts ->
          List.length cuts = List.length natural.(i) && satisfied i cuts) bought) -> bought
      | Ok _ | Error _ -> natural
    else natural) (search (Array.make count false))

let render_column grid ordinal body foot =
  let address n = Json.Array [Json.of_int ((n / grid.columns) + 1); Json.of_int (n mod grid.columns)] in
  let column = ordinal mod grid.columns in
  let left = column * grid.column_step in
  let gap = grid.line_step - grid.em in
  let place row x y extra =
    ordinal, Json.Object
      (("page",Json.of_int ((ordinal / grid.columns)+1)) :: ("column",Json.of_int column)
       :: ("x",Json.of_int x) :: ("y",Json.of_int y) :: ("block_id",Json.String row.key)
       :: ("line",json_of_line row.item) :: extra)
  in
  let upper top row =
    let next = top + (max grid.em row.item.Layout.block_extent) + gap in
    next, place row left top []
  in
  let rec lower edge acc = function
    | [] -> acc
    | row :: rest ->
      let mark = match row.mark with Some m -> m | None -> fail "missing note" in
      let depth = row.item.Layout.block_extent in
      let y = edge - depth in
      let bottom = y - ((depth+1)/2) in
      let first = List.is_empty rest in
      let a,b = row.item.Layout.line_range in
      let previous = if first && a > 0 then address (ordinal - 1) else Json.Null in
      let next = if List.is_empty acc && b < mark.source_end then address (ordinal + 1) else Json.Null in
      let rule = if first then Json.Object [("x",Json.of_int left);("y",Json.of_int (bottom - 2));
          ("length",Json.of_int (max 1 (grid.measure / 3)));("thickness",Json.of_int 1)] else Json.Null in
      let anchor = Json.Object [("block_id",Json.String mark.target);("offset",Json.Int mark.byte)] in
      let note = Json.Object [("anchor",anchor);("previous",previous);("next",next);("rule",rule)] in
      lower bottom (place row (left + mark.inset) y [("footnote",note)] :: acc) rest
  in
  let _, top = List.fold_left_map upper 0 body in
  top @ lower ((grid.capacity * grid.line_step) - gap) [] foot

let paginated_response grid geometry paragraphs pictures footnotes tables =
  let refuse key code range =
    Json.Object [("refusal",Json.Object [("block_id",Json.String key);("code",Json.String code);
      ("range",json_of_range range)])] in
  let oversized pic =
    pic.dimensions.Model.inline > grid.measure ||
    pic.dimensions.Model.block > (grid.capacity - 1) * grid.line_step + grid.em in
  let plates = List.fold_left (fun acc pic ->
    By_id.update pic.paragraph_id (fun old -> Some (pic :: Option.value ~default:[] old)) acc)
    By_id.empty (List.rev pictures) in
  let rec prepare acc = function
    | [] -> Ok (Array.of_list (List.rev acc))
    | (key,(_,_,Error index))::_ -> Error (refuse key break_inside_construct (index,index))
    | (key,(heading,_,Ok (paragraph,style)))::rest ->
      let ordered = Option.value ~default:[] (By_id.find_opt key plates)
        |> List.stable_sort (fun a b -> compare a.offset b.offset) in
      if Option.is_some heading && String.length paragraph.Paragraph.text.Model.source = 0 then
        Error (refuse key "layout.heading-does-not-fit" (0,0))
      else prepare ((key,heading,paragraph,style,ordered)::acc) rest in
  let headings = List.fold_left (fun acc (key,(group,_,_)) ->
    if Option.is_some group then By_id.add key () acc else acc) By_id.empty paragraphs in
  let rec register entries reports = function
    | [] ->
      let sorted = By_id.map (List.stable_sort (fun (a,_) (b,_) -> compare a b)) entries in
      let lines = List.concat_map (fun (key,_) -> Option.value ~default:[] (By_id.find_opt key sorted)) paragraphs in
      let blocked (_,row) = match row.mark with
        | Some mark -> mark.inset >= grid.measure || note_depth true row.item > column_depth grid
        | None -> true in
      let on_title (_,row) = Option.fold ~none:false ~some:(fun n -> By_id.mem n.target headings) row.mark in
      let invalid = match List.find_opt blocked lines with Some row -> Some row | None -> List.find_opt on_title lines in
      (match invalid with
       | None -> Ok (sorted,List.rev reports)
       | Some (_,row) -> Error (refuse row.key "layout.footnote-does-not-fit" row.item.Layout.line_range))
    | (key,_,Error at)::_ -> Error (refuse key break_inside_construct (at,at))
    | (key,mark,Ok input)::tail ->
      let result = compose_paragraph input in
      let tagged = List.map (fun item ->
        Int64.to_int mark.byte,{key;mark=Some mark;item}) result.Layout.lines in
      let entries = By_id.update mark.target (fun old ->
        Some (Option.value ~default:[] old @ tagged)) entries in
      let reports = List.fold_left (fun kept d ->
        Json.Object [("block_id",Json.String key);("diagnostic",json_of_diagnostic d)] :: kept) reports result.Layout.diagnostics in
      register entries reports tail in
  let invalid = List.find_opt (fun pic -> oversized pic ||
      (Option.is_some pic.wrap && By_id.mem pic.paragraph_id headings)) pictures in
  match invalid, paragraphs with
  | None, _::_ ->
    (match prepare [] paragraphs with
    | Error error -> error
    | Ok sources ->
    (match register By_id.empty [] footnotes with
     | Error refusal -> refusal
     | Ok (registrations,note_reports) ->
    let invalid_table item =
      By_id.mem item.reference headings || item.width > grid.measure ||
      List.exists (fun height -> height > column_depth grid) item.data_rows ||
      match item.data_rows with
      | [] -> true
      | first::_ -> item.caption + item.header + first > column_depth grid in
    match List.find_opt invalid_table tables with
    | Some item -> refuse item.table_id "layout.table-does-not-fit" (0,0)
    | None ->
    (match page_search grid sources registrations tables with
     | Error (_,Some id) -> refuse id "layout.table-does-not-fit" (0,0)
     | Error (index,None) ->
       let key,heading,paragraph,_,_ = sources.(index) in
       let code = if Option.is_some heading then "layout.heading-does-not-fit" else "layout.line-does-not-fit" in
       refuse key code (0,String.length paragraph.Paragraph.text.Model.source)
     | Ok groups ->
       let render index steps =
         let key,heading,paragraph,style,_ = sources.(index) in
         let cuts = Array.of_list (List.map (fun step -> step.slice_start,step.slice_end,step.available) steps) in
         let output = Pipeline.render_measures paragraph style cuts in
         let picture ordinal (pic,at) =
           let side,_,_ = Option.value ~default:("inline-start",None,9) pic.wrap in
           let inset = if String.equal side "inline-start" then 0 else grid.measure - pic.dimensions.Model.inline in
           let mark = Json.Object [("block_id",Json.String key);("offset",Json.Int pic.offset)] in
           let meta = Json.Object [("anchor",mark);("size",json_of_size pic.dimensions);("placement",Json.String side)] in
           position_row ~inset grid ordinal (at*grid.line_step) pic.dimensions.Model.block
             [("block_id",Json.String pic.picture_id);("illustration",meta)] in
         let row step line =
           let fields = [("block_id",Json.String key);("line",json_of_line line)] @
               (if List.exists (fun p -> Option.is_some p.wrap) pictures then [("measure",Json.of_int step.available)] else []) in
           let main = position_row ~inset:step.shift grid step.absolute (step.row*grid.line_step) grid.em fields in
           List.map (picture step.absolute) step.images @ (main::step.tables) in
         let rows = match heading,steps with
           | None,_ -> List.concat (List.map2 row steps output.Layout.lines)
           | Some _,first::_ ->
             let fields = List.map (fun line ->
               line.Layout.block_extent, [("block_id",Json.String key);("line",json_of_line line)]) output.Layout.lines in
             (match place_block (Some grid) (first.absolute,first.row) heading fields with
              | Some (_,rows) -> rows @ List.concat_map (fun step -> step.tables) steps
              | None -> fail "invalid heading positions")
           | Some _,[] -> fail "missing heading" in
         let tag d = Json.Object [("block_id",Json.String key);("diagnostic",json_of_diagnostic d)] in
         let shallow = List.for_all (fun one -> one.Layout.block_extent <= grid.em) output.Layout.lines in
         (rows, List.map tag output.Layout.diagnostics), (heading,steps,shallow) in
       let data, positions = Array.mapi render groups |> Array.to_list |> List.split in
       let placed, reports = List.split data in
       let finish start size shallow rows =
         match start with
         | Some first when List.is_empty pictures && List.is_empty footnotes && List.is_empty tables && grid.orphan_lines = 1 && grid.widow_lines = 1 && shallow ->
           balance_ending (Some grid) first (advance grid first size) rows
         | Some _ | None -> rows in
       let gather (start,size,shallow,rows) part (heading,cuts,fits) =
         match heading with
         | None ->
           let begin_at = match start,cuts with
             | None,first::_ -> Some (first.absolute,first.row)
             | _ -> start in
           begin_at, size+List.length part, shallow && fits, List.rev_append part rows
         | Some group ->
           let preceding = match group.boundary with
             | Page | Recto | Verso -> finish start size shallow rows
             | Column | Auto -> rows in
           None,0,true,List.rev_append part preceding in
       let start,size,shallow,prior = List.fold_left2 gather (None,0,true,[]) placed positions in
       let main = List.rev (finish start size shallow prior) in
       let released = Array.to_list groups |> List.concat |> List.concat_map (fun step -> step.notes) in
       let foot = List.concat_map (fun (i,lines) -> render_column grid i [] (List.rev lines)) (grouped released) in
       let rows = List.stable_sort (fun (a,_) (b,_) -> compare a b) (main @ foot) in
       Json.Object [("grid",geometry);("diagnostics",Json.Array (List.concat reports @ note_reports));
         ("lines",Json.Array (List.map snd rows));("spreads",Json.Array (document_spreads grid rows))])))
  | Some pic,_ -> refuse pic.picture_id "layout.illustration-does-not-fit" (0,0)
  | None,_ -> match pictures with
    | pic::_ -> refuse pic.picture_id "layout.illustration-does-not-fit" (0,0)
    | [] -> fail "missing illustration"

let picture_marks rows pictures =
  let by_target = List.fold_left (fun acc pic ->
    By_id.update pic.paragraph_id (fun old -> Some (pic :: Option.value ~default:[] old)) acc)
    By_id.empty (List.rev pictures) in
  let pending = By_id.map (List.stable_sort (fun a b -> Int64.compare a.offset b.offset)) by_target in
  let rec loop i pending acc = function
    | [] -> List.rev acc
    | row :: tail ->
      let remaining = Option.value ~default:[] (By_id.find_opt row.key pending) in
      let rec add acc = function
        | pic :: rest when pic.offset < Int64.of_int (snd row.item.Layout.line_range) -> add ((i,pic) :: acc) rest
        | later -> loop (i+1) (By_id.add row.key later pending) acc tail
      in
      add acc remaining
  in loop 0 pending [] rows

let placed_pictures grid rows pictures =
  let step = grid.line_step and count = grid.capacity in
  let gap = step - grid.em in
  let extent = step * count - gap in
  let rec take slot limit n result = function
    | row :: rest when slot < limit ->
      let fields = [("block_id", Json.String row.key); ("line",json_of_line row.item)] in
      let placed = position_row grid (slot / count) ((slot mod count) * step) grid.em fields in
      take (slot+1) limit (n+1) (placed :: result) rest
    | pending -> n,result,pending
  in
  let rec emit slot n waiting acc = function
    | [] -> let _, result, _ = take slot max_int n acc waiting in Ok (List.rev result)
    | (anchor,pic) :: later ->
      let depth = pic.dimensions.Model.block and width = pic.dimensions.Model.inline in
      if depth > extent || width > grid.measure then Error pic.picture_id
      else
        let after = slot + max 0 (anchor + 1 - n) in
        let edge = (((after-1) / count) + 1) * count in
        let available = max 0 (((edge-after) * step) - gap) in
        let cells = ((depth + gap - 1) / step) + 1 in
        let first,start,placement =
          if depth <= available then
            after, ((after mod count) * step) + (((cells * step) - gap - depth) / 2), "after-reference"
          else if edge - cells >= slot && available * pic.outside >= (depth - available) * pic.inside
          then edge - cells, extent - depth, "column-foot"
          else edge, 0, "next-column"
        in
        let used,before,rest = take slot first n acc waiting in
        let mark = Json.Object [ ("block_id", Json.String pic.paragraph_id); ("offset",Json.Int pic.offset) ] in
        let data = Json.Object [ ("anchor",mark); ("size", json_of_size pic.dimensions); ("placement",Json.String placement) ] in
        let fields = [ ("block_id", Json.String pic.picture_id); ("illustration", data) ] in
        let inset = (grid.measure - width) / 2 in
        let picture = position_row ~inset grid (first / count) start depth fields in
        emit (first+cells) used rest (picture :: before) later
  in
  let anchors = picture_marks rows pictures in
  if List.length anchors <> List.length pictures then fail "unplaced illustration mark";
  emit 0 0 rows [] anchors

let read_table value =
  closed "table" value [ "id"; "anchor"; "inline"; "caption"; "header"; "rows"; "gap"; "repeat_header"; "split_rule" ];
  let table_id = string_field "table" value "id" in
  if String.equal table_id "" then fail "table id must be non-empty";
  let anchor = required "table" value "anchor" in
  closed "anchor" anchor ["block_id"; "offset"];
  let reference = string_field "anchor" anchor "block_id" in
  if String.equal reference "" then fail "empty identifier";
  let mark_byte = anchor_offset anchor in
  let positive item =
    let n = integer "table extent" item in
    if n <= 0 then fail "table extent must be positive";
    n
  in
  let width = positive (required "table" value "inline") in
  let group name = List.fold_left (fun depth item -> depth + positive item)
    0 (optional_array "table" value name) in
  let caption = group "caption" and header = group "header" in
  let data_rows = List.map positive (optional_array "table" value "rows") in
  if List.is_empty data_rows then fail "a table needs a data row";
  let space = Option.map (non_negative "gap") (object_field "table" value "gap") in
  let choice key normal extra =
    let selected = if Json.has key value then string_field "table" value key else normal in
    if String.equal selected normal then false
    else if String.equal selected extra then true
    else fail "invalid table choice"
  in
  let every = choice "repeat_header" "page" "every" in
  let both = choice "split_rule" "continuation" "both" in
  { table_id; reference; mark_byte; width; caption; header; data_rows; space; every; both }

let valid_marks blocks notes pictures tables =
  let firsts text =
    List.fold_left (fun acc cluster ->
      let first, _ = range_field "cluster" cluster "range" in Source_offsets.add (Int64.of_int first) acc)
      Source_offsets.empty (array_field "text" text "clusters") in
  let anchors = List.fold_left (fun acc block ->
    By_id.add (string_field "block" block "id") (firsts (required "block" block "text")) acc)
      By_id.empty blocks in
  List.iter (fun pic ->
    match By_id.find_opt pic.paragraph_id anchors with
    | Some seen when Source_offsets.mem pic.offset seen -> ()
    | Some _ | None -> fail "an illustration must reference the start of a body cluster") pictures;
  List.iter (fun item ->
    match By_id.find_opt item.reference anchors with
    | Some seen when Source_offsets.mem item.mark_byte seen -> ()
    | Some _ | None -> fail "a table must reference the start of a body cluster") tables;
  List.iter (fun (_, mark, _) ->
    match By_id.find_opt mark.target anchors with
    | Some seen when Source_offsets.mem mark.byte seen -> ()
    | Some _ | None -> fail "a footnote must reference the start of a body cluster") notes

let note_events layouts paragraphs notes =
  let by_target = List.fold_left (fun acc (key, mark, _) ->
    By_id.update mark.target (fun old -> Some ((key,mark) :: Option.value ~default:[] old)) acc)
      By_id.empty (List.rev notes) in
  let lines key = match By_id.find_opt key layouts with
    | None -> fail "missing note layout"
    | Some result -> result
  in
  let block acc (key, _) =
    let pending = Option.value ~default:[] (By_id.find_opt key by_target)
      |> List.stable_sort (fun (_, a) (_, b) -> Int64.compare a.byte b.byte) in
    let rec emit acc refs = function
      | [] -> if List.is_empty refs then acc else fail "missing reference line"
      | item :: rest ->
        let rec attach added = function
          | (id, mark) :: later when mark.byte < Int64.of_int (snd item.Layout.line_range) ->
            let updated = List.fold_left (fun out line -> {key=id;item=line;mark=Some mark} :: out)
              added (lines id) in
            attach updated later
          | remaining -> emit added remaining rest
        in
        attach ({key;item;mark=None} :: acc) refs
    in
    emit acc pending (lines key)
  in
  List.rev (List.fold_left block [] paragraphs)

let column_parts grid events =
  let gap = grid.line_step - grid.em in
  let rec fill remaining body foot = function
    | [] -> List.rev body, foot, []
    | row :: tail as pending ->
      let depth = row.item.Layout.block_extent in
      let first = List.is_empty body && List.is_empty foot in
      let over () = List.rev body, foot, pending in
      match row.mark with
      | None ->
        let cost = max grid.em depth + (if first then 0 else gap) in
        if cost > remaining then over () else fill (remaining - cost) (row :: body) foot tail
      | Some mark ->
        let rule = if List.is_empty foot then 2 + (if first then 0 else gap) else 0 in
        let cost = depth + ((depth + 1) / 2) + rule in
        if depth <= 0 || cost > remaining || mark.inset >= grid.measure then over ()
        else fill (remaining - cost) body (row :: foot) tail
  in
  fill ((grid.capacity * grid.line_step) - gap) [] [] events

type page_element =
  | Body_line of string * Layout.line
  | Block_heading of string * int * heading * Layout.line list
  | Footnote_line of marked_line * note_mark
  | Illustration of picture
  | Table of dividable

let page_elements layouts paragraphs notes pictures tables =
  let lines key = By_id.find key layouts in
  let add key byte items index =
    By_id.update key (fun prior -> Some ((byte,items) :: Option.value ~default:[] prior)) index in
  let groups = List.fold_left (fun acc item -> add item.reference item.mark_byte [Table item] acc)
    By_id.empty (List.rev tables) in
  let groups = List.fold_left (fun acc pic -> add pic.paragraph_id pic.offset [Illustration pic] acc)
    groups (List.rev pictures) in
  let groups = List.fold_left (fun acc (key,mark,_) ->
    let entries = List.map (fun one -> Footnote_line ({key; item=one; mark=Some mark},mark)) (lines key) in
    add mark.target mark.byte entries acc) groups (List.rev notes) in
  let attach acc (_,items) = List.rev_append items acc in
  let block acc (key,(heading,source_end,_)) =
    let marks = Option.value ~default:[] (By_id.find_opt key groups)
      |> List.stable_sort (fun (a,_) (b,_) -> Int64.compare a b) in
    let rec body result refs = function
      | [] -> if List.is_empty refs then result else fail "unplaced reference"
      | one :: tail ->
        let rec release output = function
          | ((byte,_) as event) :: rest when byte < Int64.of_int (snd one.Layout.line_range) -> release (attach output event) rest
          | pending -> body output pending tail
        in release (Body_line (key,one) :: result) refs
    in match heading with
    | Some group -> List.fold_left attach (Block_heading (key,source_end,group,lines key) :: acc) marks
    | None -> body acc marks (lines key)
  in List.rev (List.fold_left block [] paragraphs)

type working_column = {
  ordinal : int;
  slot : int;
  remaining : int;
  foot : marked_line list;
  result : (int * Json.t) list;
  pending : picture option;
}

let combined_rows grid elements =
  let step = grid.line_step in
  let gap = step - grid.em in
  let used slots = if slots = 0 then 0 else (slots * step) - gap in
  let cells amount = 1 + ((amount + gap - 1) / step) in
  let depth = used grid.capacity in
  let blank ordinal result = {ordinal; slot=0; remaining=depth; foot=[]; result; pending=None} in
  let edge state = if List.is_empty state.foot then state.remaining else state.remaining-gap in
  let finish state = List.rev_append (render_column grid state.ordinal [] state.foot) state.result in
  let text key one = [("block_id",Json.String key); ("line",json_of_line one)] in
  let picture ordinal at pic label =
    let mark = Json.Object [("block_id",Json.String pic.paragraph_id);("offset",Json.Int pic.offset)] in
    let data = Json.Object [("anchor",mark);("size",json_of_size pic.dimensions);("placement",Json.String label)] in
    let fields = [("block_id",Json.String pic.picture_id);("illustration",data)] in
    let inset = (grid.measure - pic.dimensions.Model.inline)/2 in
    position_row ~inset grid ordinal at pic.dimensions.Model.block fields
  in
  let move state =
    let next = blank (state.ordinal+1) (finish state) in
    match state.pending with
    | None -> next
    | Some pic ->
      let row = picture next.ordinal 0 pic "next-column" in
      {next with slot=cells pic.dimensions.Model.block;result=row :: next.result}
  in
  let address n = Json.Array [Json.of_int ((n / grid.columns) + 1); Json.of_int (n mod grid.columns)] in
  let rec consume free index = function
    | height :: more when height <= free -> consume (free-height) (index+1) more
    | remaining -> index,free,remaining
  in
  let rec fragment item state index rows =
    let ordinal = state.ordinal and slot = state.slot in
    let first = index = 0 and page = (ordinal / grid.columns) + 1 in
    let head = first || item.every || not grid.vertical || page mod 2 = 0 in
    let at = if slot = 0 then 0 else used slot + Option.value ~default:gap item.space in
    let caption = if first then item.caption else 0 in
    let header = if head then item.header else 0 in
    let free = edge state - at - caption - header in
    let finish,rest,later = consume free index rows in
    if item.width > grid.measure || (finish = index && slot = 0 && List.is_empty state.foot)
    then Error (item.table_id,"layout.table-does-not-fit",(0,0))
    else if finish = index then fragment item (move state) index rows
    else
      let last = List.is_empty later and height = edge state - rest - at in
      let prior = if first then Json.Null else address (ordinal-1) in
      let next = if last then Json.Null else address (ordinal+1) in
      let anchor = Json.Object [("block_id",Json.String item.reference);("offset",Json.Int item.mark_byte)] in
      let size = Json.Object [("inline",Json.of_int item.width);("block",Json.of_int height)] in
      let data = Json.Object [("anchor",anchor);("size",size);("rows",json_of_range (index,finish));
        ("header",Json.Bool (header > 0));("caption",Json.Bool (caption > 0));
        ("leading_rule",Json.Bool true);("trailing_rule",Json.Bool (last || item.both));
        ("previous",prior);("next",next)] in
      let row = position_row grid ordinal at height [("block_id",Json.String item.table_id);("table",data)] in
      let placed = {state with slot=cells (at+height); result=row :: state.result} in
      if last then Ok placed else fragment item (move placed) finish later
  in
  let rec walk state = scan_items state []
  and scan_items state trail = function
    | [] ->
      let last = if Option.is_some state.pending then move state else state in
      Ok (List.rev (finish last))
    | event :: tail as all ->
      let slot = state.slot and ordinal = state.ordinal in
      match event with
      | Body_line (key,one) ->
        let size = one.Layout.block_extent in
        let after = slot + cells size in
        if size <= 0 || size > depth then Error (key,"layout.line-does-not-fit",one.Layout.line_range)
        else if after > grid.capacity || used after > edge state then walk (move state) all
        else
          let row = position_row grid ordinal (slot*step) size (text key one) in
          scan_items {state with slot=after;result=row :: state.result} ((slot,event) :: trail) tail
      | Footnote_line (row,mark) ->
        let height = row.item.Layout.block_extent in
        let cost = height + ((height+1)/2) in
        let after = state.remaining - cost - (if List.is_empty state.foot then 2 else 0) in
        if mark.inset >= grid.measure || height <= 0 || cost+2 > depth
        then Error (row.key,"layout.footnote-does-not-fit",row.item.Layout.line_range)
        else if after < slot*step then walk (move state) all
        else walk {state with remaining=after; foot=row :: state.foot} tail
      | (Block_heading _ | Table _ | Illustration _) when Option.is_some state.pending ->
        walk (move state) all
      | Block_heading (key,source_end,group,lines) ->
        let fields = List.map (fun ln -> ln.Layout.block_extent,text key ln) lines in
        (match place_block (Some grid) (advance grid (ordinal,0) slot) (Some group) fields with
        | None -> Error (key,"layout.heading-does-not-fit",(0,source_end))
        | Some ((n,i),items) ->
          let dest,after = if i = 0 then n-1,grid.capacity else n,i in
          if ordinal <> dest then walk {(blank dest (List.rev_append items (finish state))) with slot=after} tail
          else if not (List.is_empty state.foot) && used after >= edge state then walk (move state) all
          else walk {state with slot=after; result=List.rev_append items state.result} tail)
      | Illustration pic ->
        let height = pic.dimensions.Model.block in
        let room = edge state - (step*slot) in
        if height > depth || pic.dimensions.Model.inline > grid.measure
        then Error (pic.picture_id,"layout.illustration-does-not-fit",(0,0))
        else if height > room && room > 0 && room * pic.outside >= (height-room) * pic.inside then
          let at = edge state - height in
          let rec displace pending rows moved =
            match pending,rows with
            | (before,body) :: earlier,_ :: prior ->
              if before * step > at then displace earlier prior (body :: moved)
              else
                let row = picture ordinal at pic "column-foot" in
                walk (move {state with slot=before;result=row :: prior}) (body :: moved)
            | _ -> walk {state with pending=Some pic} tail
          in displace trail state.result tail
        else if height > room then walk {state with pending=Some pic} tail
        else
          let count = cells height in
          let at = slot*step + ((min room (used count) - height) / 2) in
          let row = picture ordinal at pic "after-reference" in
          walk {state with slot=slot+count; result=row :: state.result} tail
      | Table item ->
        (match fragment item state 0 item.data_rows with
        | Error reason -> Error reason
        | Ok after -> walk after tail)
  in walk (blank 0 []) elements

let noted_response grid geometry paragraphs notes pictures tables =
  let blocks = List.map (fun (id,(_,_,input)) -> id,input) paragraphs
    @ List.map (fun (id,_,input) -> id,input) notes in
  let refusal key code bounds =
    Json.Object [("refusal",Json.Object [("block_id",Json.String key);("code",Json.String code);
      ("range",json_of_range bounds)])] in
  let rec layout reports ordinal output = function
    | [] ->
      let placed = List.rev output in
      Json.Object [("grid",geometry);("diagnostics",Json.Array (List.rev reports));
        ("lines",Json.Array (List.map snd placed));("spreads",Json.Array (document_spreads grid placed))]
    | row :: _ as remaining ->
      match column_parts grid remaining with
      | [], [], _ -> refusal row.key "layout.footnote-does-not-fit" row.item.Layout.line_range
      | body, foot, rest ->
        let placed = render_column grid ordinal body foot in
        layout reports (ordinal + 1) (List.rev_append placed output) rest
  in
  let rec prepare results reports = function
    | [] ->
      let rows = note_events results paragraphs notes in
      let has_heading = List.exists (fun (_, (h, _, _)) -> Option.is_some h) paragraphs in
      if has_heading || not (List.is_empty tables) || (not (List.is_empty pictures) && not (List.is_empty notes)) then
        (match combined_rows grid (page_elements results paragraphs notes pictures tables) with
        | Error (key,code,bounds) -> refusal key code bounds
        | Ok placed -> layout reports 0 (List.rev placed) [])
      else if List.is_empty pictures then layout reports 0 [] rows
      else (match placed_pictures grid rows pictures with
        | Error key -> refusal key "layout.illustration-does-not-fit" (0,0)
        | Ok placed -> layout reports 0 (List.rev placed) [])
    | (key, Error index) :: _ -> refusal key break_inside_construct (index,index)
    | (key, Ok input) :: rest ->
      let output = compose_paragraph input in
      let tag acc item = Json.Object [("block_id",Json.String key);("diagnostic",json_of_diagnostic item)] :: acc in
      let reports = List.fold_left tag reports output.Layout.diagnostics in
      prepare (By_id.add key output.Layout.lines results) reports rest
  in
  prepare By_id.empty [] blocks

let label_pages plan response =
  let exception Outside of int in
  let map_items name convert item =
    let fields = Option.value ~default:[] (Json.object_value item) in
    let apply (key,value) =
      if String.equal key name then
        (key,Json.Array (List.map convert (array_field "layout" item key)))
      else (key,value) in
    Json.Object (List.map apply fields)
  in
  match plan with
  | Some ({ labels = Some copy; _ } as grid) ->
    let span_i = (grid.columns - 1) * grid.column_step + grid.measure in
    let span_b = (grid.capacity - 1) * grid.line_step + grid.em in
    let width,height = if grid.vertical then span_b,span_i else span_i,span_b in
    let inset = if Option.value copy.label_inset ~default:grid.vertical then grid.em else 0 in
    let upper = function Top_outer | Top_center -> true | Bottom_center | Bottom_outer | Fore_edge -> false in
    let centered = function Top_center | Bottom_center -> true | Top_outer | Bottom_outer | Fore_edge -> false in
    let align edge w = if centered edge then (width - w) / 2 else inset in
    let page item =
      if List.is_empty (array_field "page" item "columns") then item
      else
        let number = integer_field "page" item "number" in
        let recto = number mod 2 = 1 in
        let left = recto = grid.vertical in
        let head = if recto then copy.odd_head else copy.even_head in
        let title = copy.head_position and folio = copy.number_position in
        let fore = (Option.is_some head && title = Fore_edge) ||
                   (Option.is_some copy.page_number && folio = Fore_edge) in
        let line_gap = grid.line_step - grid.em in
        let minimum = if fore then line_gap else if grid.vertical then grid.em else grid.em + 1 in
        let default = if fore || grid.vertical then minimum else grid.em + (grid.em + 1) / 2 in
        let gap = Option.value copy.clearance ~default in
        let check ok = if not ok then raise (Outside number) in
        let offset = match head,copy.page_number with
          | Some (_,a),Some b when fore ->
            check (a.Model.inline + b.Model.inline + 9 * grid.em <= height); 0
          | Some (_,a),Some b when upper title = upper folio ->
            let w = a.Model.inline and h = a.Model.block and m = b.Model.inline in
            (match centered title,centered folio with
            | true,true -> raise (Outside number)
            | true,false -> check (inset + m <= align title w); 0
            | false,true -> check (inset + w <= align folio m); 0
            | false,false -> m + h + (if copy.narrow_pair then (h+1)/2 else h))
          | _ -> 0 in
        let add is_head key text (size : Model.size) fields =
          let edge = if is_head then title else folio in
          check ((edge = Fore_edge) = fore && (not fore || grid.vertical) &&
                 gap >= minimum && gap <= 2147483647);
          let w = size.Model.inline and h = size.Model.block in
          let distance = if fore then (if is_head then 4 else 5) * grid.em
            else align edge w + (if is_head then offset else 0) in
          let long,short = if fore then height,width else width,height in
          check (distance >= 0 && distance + w <= long);
          let along = if (if fore then is_head else left) then distance else long - distance - w in
          let across = if (if fore then left else upper edge) then -gap-h else short + gap in
          check (across >= -2147483648 && across + h <= 2147483647);
          let x,y,mode = if fore then across,along,"vertical-rl" else along,across,"horizontal-tb" in
          let data = Json.Object [ ("text",Json.String text); ("size",json_of_size size);
            ("writing_mode",Json.String mode); ("x",Json.of_int x); ("y",Json.of_int y) ] in
          (key,data) :: fields in
        let fields = Option.value ~default:[] (Json.object_value item) in
        let fields = match head with
          | None -> fields
          | Some (text,size) -> add true "running_head" text size fields in
        Json.Object (match copy.page_number with
          | None -> fields
          | Some size -> add false "page_number" (string_of_int number) size fields)
    in
    (try map_items "spreads" (map_items "pages" page) response with
     | Outside n ->
       let rows = array_field "document" response "lines" in
       let first = List.find (fun row -> integer_field "row" row "page" = n) rows in
       Json.Object [ ("refusal",Json.Object [ ("block_id",required "row" first "block_id");
         ("code",Json.String "layout.label-does-not-fit"); ("range",Json.Array [Json.of_int 0;Json.of_int 0]) ]) ])
  | None | Some _ -> response

let document_response number body =
  let field reason read = document_field number reason read in
  field "unexpected document field" (fun () ->
    closed "document" body [ "writing_mode"; "line_extent"; "page"; "blocks"; "notes"; "illustrations"; "tables" ]);
  let mode = field "writing_mode must be a string" (fun () ->
    string_field "document" body "writing_mode") in
  let _direction = field "invalid writing_mode" (fun () -> writing_mode_of_string "document" mode) in
  let measure, grid, plan =
    match Json.has "page" body, Json.has "line_extent" body with
    | true, false ->
        (try page_geometry body with Invalid message -> fail "line %d: %s" number message)
    | false, true ->
        let extent = field "invalid line_extent" (fun () ->
          let extent = integer_field "document" body "line_extent" in
          if extent <= 0 then fail "invalid line extent";
          extent) in
        (extent, Json.Null, None)
    | _ -> fail "line %d: expected a page grid or a line extent" number
  in
  let blocks = field "invalid blocks" (fun () -> array_field "document" body "blocks") in
  let items name = field ("invalid " ^ name) (fun () -> optional_array "document" body name) in
  let paragraphs = List.map (document_block number mode measure) blocks in
  let footnotes = List.map (fun note ->
    if Option.is_none plan || String.equal mode "vertical-rl" then
      fail "line %d: a footnote requires a horizontal page" number;
    read_note number measure note) (items "notes") in
  let pictures = List.map (fun picture ->
    if Option.is_none plan then fail "line %d: an illustration requires a page" number;
    field "invalid illustration" (fun () -> read_picture picture)) (items "illustrations") in
  let tables = List.map (fun table ->
    if Option.is_none plan then fail "line %d: a table requires a page" number;
    field "invalid table" (fun () -> read_table table)) (items "tables") in
  if Option.is_none plan && List.exists (fun (_, (h, _, _)) -> Option.is_some h) paragraphs
  then fail "line %d: a block heading needs a page grid" number;
  let ids = List.map fst paragraphs @ List.map (fun (key,_,_) -> key) footnotes
    @ List.map (fun pic -> pic.picture_id) pictures @ List.map (fun item -> item.table_id) tables in
  if Block_ids.cardinal (Block_ids.of_list ids) <> List.length ids then fail "duplicate block identifier";
  if not (List.is_empty footnotes && List.is_empty pictures && List.is_empty tables) then
    valid_marks blocks footnotes pictures tables;
  let paragraphs = List.map (fun (id,(heading,length,request)) ->
    id, (heading, length, build_block request)) paragraphs in
  let footnotes = List.map (fun (id,mark,request) ->
    id, mark, build_block request) footnotes in
  let tag id key item = [ ("block_id", Json.String id); (key, item) ] in
  let rec compose start slot lines notes = function
    | [] ->
      let ordered = List.rev (balance_ending plan start slot lines) in
      let spreads = match plan with
        | None -> []
        | Some grid -> document_spreads grid ordered
      in
      let rows = List.map snd ordered in
      Json.Object
        [ ("grid", grid); ("diagnostics", Json.Array (List.rev notes));
          ("lines", Json.Array rows); ("spreads", Json.Array spreads) ]
    | (id, (_, _, Error offset)) :: _ ->
      Json.Object [ ("refusal", Json.Object
        [ ("block_id", Json.String id); ("code", Json.String break_inside_construct);
          ("range", json_of_range (offset, offset)) ]) ]
    | (id, (heading, bytes, Ok measured)) :: rest ->
      let layout = compose_paragraph measured in
      let fields = List.map
        (fun line -> (line.Layout.block_extent, tag id "line" (json_of_line line))) layout.Layout.lines
      in
      (match place_block plan slot heading fields with
       | None -> Json.Object [ ("refusal", Json.Object
          [ ("block_id", Json.String id); ("code", Json.String "layout.heading-does-not-fit");
            ("range", json_of_range (0, bytes)) ]) ]
       | Some (next, placed) ->
         let diagnostics = List.fold_left (fun acc note -> Json.Object (tag id "diagnostic" (json_of_diagnostic note)) :: acc)
           notes layout.Layout.diagnostics in
         let source, prior = match heading with
           | Some {boundary = Page | Recto | Verso; _} -> next, balance_ending plan start slot lines
           | Some {boundary = Auto | Column; _} -> next, lines
           | None -> start, lines
         in
         compose source next (List.rev_append placed prior) diagnostics rest)
  in
  let response = match footnotes,plan with
  | _,Some page when not (List.is_empty paragraphs) ->
    paginated_response page grid paragraphs pictures footnotes tables
  | [],_ when List.is_empty pictures && List.is_empty tables -> compose (0, 0) (0, 0) [] [] paragraphs
  | [],None when not (List.is_empty tables) -> fail "a table requires a page"
  | [],None -> fail "an illustration requires a page"
  | _,Some page when List.is_empty footnotes || not page.vertical ->
    if List.exists (fun pic -> Option.is_some pic.wrap) pictures then
      paginated_response page grid paragraphs pictures footnotes tables
    else noted_response page grid paragraphs footnotes pictures tables
  | _, (None | Some _) -> fail "a footnote requires a horizontal page"
  in
  label_pages plan response

(** One NDJSON line as a request, or [None] for a blank line.
    Blank lines are ignored by the protocol, so they are not an error and do not consume an answer. *)
let request_of_line ?(number = 1) ?(at_limit = false) (line : string) : request option =
  if not (Utf8.is_valid line) then fail "line %d: input is not UTF-8" number;
  if String.for_all Json.is_space line then None
  else if at_limit then fail "input exceeds the 200000 message limit"
  else
    let value = Json.parse ~number line in
    try Some (request_of_json ~number value) with Invalid message -> fail "line %d: %s" number message

(** Read one request, compose it, and answer it: with a layout, or with a refusal when the request states a break strictly inside an indivisible construct.
    A refusal is an answer like a layout, so the engine goes on to the next request after it.
    Every other invalid request still raises, and ends the run. *)
let answer (request : request) : Json.t =
  let response =
    if String.equal request.version document_protocol then document_response request.number request.body
    else (
      (try measured_fields request.body
       with Invalid reason -> fail "line %d: %s" request.number reason);
      match paragraph_of_json request.body with
      | measured -> json_of_layout (compose_paragraph measured)
      | exception Paragraph.Break_inside_construct offset -> refusal_response ~offset)
  in
  wrap request.version ~id:request.id ~response
