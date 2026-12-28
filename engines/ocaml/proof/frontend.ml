(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

module Native_ast = struct
[@@@warning "-4"]

open Asttypes
open Typedtree
open Cmt_format
open Cmi_format
open Data_types

let refuse message = failwith message

let builtin expected typ =
  match (Types.get_desc typ) with
  | Types.Tconstr (path, [], _) when Path.same path expected -> ()
  | _ -> refuse "non-builtin scalar type"

let variable pattern =
  match pattern.pat_desc with
  | Tpat_var (identity, _, _) -> identity
  | _ -> refuse "non-variable argument"

let lookup identity environment =
  match List.find_opt (fun (bound, _) -> Ident.same identity bound) environment with
  | Some (_, value) -> value
  | None -> refuse "unbound arithmetic identifier"

let standard path name =
  match path with
  | Path.Pdot (Path.Pident owner, member) ->
    Ident.persistent owner && Ident.name owner = "Stdlib" && member = name
  | _ -> false

let rec expression trace environment value =
  if value.exp_attributes <> [] then refuse "arithmetic attributes are unsupported";
  let result = match value.exp_desc with
  | Texp_ident (Path.Pident identity, _, _) -> lookup identity environment
  | Texp_constant (Const_int number) when List.mem number [0; 1; 2; 3] ->
    builtin Predef.path_int value.exp_type;
    Printf.sprintf "(%d : Int)" number
  | Texp_apply ({ exp_desc = Texp_ident (operator, _, _); _ },
      [(Nolabel, Arg left); (Nolabel, Arg right)]) ->
    let a = expression trace environment left and b = expression trace environment right in
    if standard operator "<=" then Printf.sprintf "(%s ≤ %s)" a b
    else if standard operator "<" then Printf.sprintf "(%s < %s)" a b
    else if standard operator "-" then Printf.sprintf "(%s - %s)" a b
    else if standard operator "+" then Printf.sprintf "(%s + %s)" a b
    else if standard operator "min" then Printf.sprintf "(min %s %s)" a b
    else if standard operator "*" then
      (match left.exp_desc with
       | Texp_constant (Const_int (2 | 3)) -> Printf.sprintf "(%s * %s)" a b
       | _ -> refuse "multiplication requires a bounded literal")
    else refuse "unresolved standard operator"
  | Texp_ifthenelse (condition, yes, Some no) ->
    Printf.sprintf "(if %s then %s else %s)"
      (expression trace environment condition) (expression trace environment yes) (expression trace environment no)
  | _ -> refuse "expression outside reservation fragment"
  in
  (match Types.get_desc value.exp_type with
   | Types.Tconstr (path, [], _) when Path.same path Predef.path_int -> trace := result :: !trace
   | Types.Tconstr (path, [], _) when Path.same path Predef.path_bool -> ()
   | _ -> refuse "non-builtin arithmetic type");
  result

let domain declaration =
  if declaration.typ_name.txt <> "exposure" || declaration.typ_params <> []
     || declaration.typ_manifest <> None || declaration.typ_private <> Public
     || declaration.typ_attributes <> [] then refuse "exposure declaration differs";
  match declaration.typ_kind with
  | Ttype_variant [unaffected; whole; half] ->
    let plain expected constructor =
      if constructor.cd_name.txt <> expected || constructor.cd_args <> Cstr_tuple []
         || constructor.cd_res <> None || constructor.cd_attributes <> [] then
        refuse "exposure constructor differs"
    in
    plain "Unaffected" unaffected;
    plain "Whole" whole;
    if half.cd_name.txt <> "Half" || half.cd_res <> None || half.cd_attributes <> [] then
      refuse "Half constructor differs";
    (match half.cd_args with
     | Cstr_tuple [payload] -> builtin Predef.path_bool payload.ctyp_type
     | _ -> refuse "Half payload differs")
  | _ -> refuse "exposure domain differs"

let body exposure_type binding =
  if Ident.name (variable binding.vb_pat) <> "reservation" || binding.vb_attributes <> [] then
    refuse "reservation binding differs";
  match binding.vb_expr.exp_desc with
  | Texp_function ([required; gap; exposure], Tfunction_body value) ->
    let parameter expected parameter =
      if parameter.fp_arg_label <> expected || parameter.fp_newtypes <> [] then
        refuse "reservation parameters differ";
      match parameter.fp_kind with
      | Tparam_pat pattern -> variable pattern, pattern.pat_type
      | _ -> refuse "default argument unsupported"
    in
    let required_id, required_type = parameter (Labelled "required") required in
    let gap_id, gap_type = parameter (Labelled "gap") gap in
    let exposure_id, actual_exposure = parameter Nolabel exposure in
    builtin exposure_type actual_exposure;
    builtin Predef.path_int required_type;
    builtin Predef.path_int gap_type;
    builtin Predef.path_int value.exp_type;
    let environment = [required_id, "required"; gap_id, "gap"] in
    (match value.exp_desc with
     | Texp_ifthenelse (condition, yes,
         Some {exp_desc = Texp_match ({exp_desc = Texp_ident (Path.Pident scrutinee, _, _); _}, cases, [], Total); _})
       when Ident.same scrutinee exposure_id ->
       let seen = ref [] in
       List.iter (fun case ->
         if case.c_guard <> None then refuse "guarded exposure branch";
         match case.c_lhs.pat_desc with
         | Tpat_value wrapped ->
           let pattern = (wrapped :> pattern) in
           (match pattern.pat_desc with
            | Tpat_construct (_, constructor, arguments, None) ->
              let emit name environment =
                seen := name :: !seen;
                let trace = ref [] in
                let condition = expression trace environment condition
                and yes = expression trace environment yes
                and branch = expression trace environment case.c_rhs in
                let result = Printf.sprintf "(if %s then %s else %s)" condition yes branch in
                Printf.printf "%s\t%s\n" name result;
                Printf.printf "trace.%s\t[%s]\n" name (String.concat ", " (result :: !trace))
              in
              (match constructor.cstr_name, arguments with
               | "Unaffected", [] -> emit "unaffected" environment
               | "Whole", [] -> emit "whole" environment
               | "Half", [odd] ->
                 let identity = variable odd in
                 emit "even" ((identity, "false") :: environment);
                 emit "odd" ((identity, "true") :: environment)
               | _ -> refuse "exposure branch differs")
            | _ -> refuse "exposure pattern differs")
         | _ -> refuse "exception pattern unsupported") cases;
       if List.sort String.compare !seen <> ["even"; "odd"; "unaffected"; "whole"] then
         refuse "exposure branches incomplete or duplicated"
     | _ -> refuse "reservation branching differs")
  | _ -> refuse "reservation function differs"

let annotation annotation source =
    let info = Cmt_format.read_cmt annotation in
    if info.cmt_sourcefile <> Some source then refuse "CMT source entrypoint differs";
    if info.cmt_source_digest <> Some (Digest.BLAKE128.file source) then refuse "CMT source digest differs";
    if Array.exists (fun argument -> List.mem argument ["-pp"; "-ppx"; "-nostdlib"; "-nopervasives"]) info.cmt_args then
      refuse "compiler semantic override unsupported";
    info

let implementation (info : Cmt_format.cmt_infos) = match info.cmt_annots with
  | Implementation structure -> structure
  | _ -> refuse "expected complete native implementation"

let exported annotation name =
  let cmi = Cmi_format.read_cmi (Filename.chop_extension annotation ^ ".cmi") in
  match List.filter_map (function
    | Types.Sig_value (identity, description, _) when Ident.name identity = name -> Some description.Types.val_uid
    | _ -> None) cmi.cmi_sign with
  | [identity] -> identity
  | _ -> refuse "exported value absent or ambiguous"

let called identity value = match value.exp_desc with
  | Texp_ident (_, _, description) -> Uid.equal identity description.Types.val_uid
  | _ -> false

let dependency owner target source binding =
  let identity = exported owner binding in
  let count = ref 0 in
  let visitor = { Tast_iterator.default_iterator with Tast_iterator.expr = (fun self value ->
    (match value.exp_desc with
     | Texp_apply (callee, _) when called identity callee -> incr count
     | _ -> ());
    Tast_iterator.default_iterator.Tast_iterator.expr self value) } in
  visitor.Tast_iterator.structure visitor (implementation (annotation target source));
  if !count <> 1 then refuse "production module call graph differs"

let expression_variable value = match value.exp_desc with
  | Texp_ident (Path.Pident identity, _, _) -> identity
  | _ -> refuse "caller argument must refer to its checked binding"

let rec resolved path names = match path, names with
  | Path.Pident identity, [name] -> Ident.persistent identity && Ident.name identity = name
  | Path.Pdot (owner, member), names ->
    (match List.rev names with last :: rest -> last = member && resolved owner (List.rev rest) | [] -> false)
  | _ -> false

let application names value = match value.exp_desc with
  | Texp_apply ({exp_desc = Texp_ident (path, _, _); _}, arguments) when resolved path names ->
    List.map (function (Nolabel, Arg value) -> value | _ -> refuse "primitive labels differ") arguments
  | _ -> refuse "resolved primitive differs"

let clamp_contract info =
  let bindings = List.concat_map (fun item -> match item.str_desc with
    | Tstr_value (Nonrecursive, values) -> values
    | _ -> []) (implementation info).str_items in
  let named name = match List.filter (fun binding -> match binding.vb_pat.pat_desc with
    | Tpat_var (_, actual, _) -> actual.txt = name
    | _ -> false) bindings with
    | [binding] -> variable binding.vb_pat, binding.vb_expr
    | _ -> refuse "clamp dependency absent or ambiguous"
  in
  let references identity value = Ident.same identity (expression_variable value) in
  let constant name expected =
    let identity, value = named name in
    (match value.exp_desc with
     | Texp_constant (Const_int actual) when actual = expected -> ()
     | _ -> refuse "i32 limit differs");
    identity
  in
  let low = constant "i32_min" (-2147483648) and high = constant "i32_max" 2147483647 in
  let widened name identity =
    let widened_id, value = named name in
    (match application ["Stdlib"; "Int64"; "of_int"] value with
     | [argument] when references identity argument -> ()
     | _ -> refuse "i32 limit widening differs");
    widened_id
  in
  let low64 = widened "i32_min_64" low and high64 = widened "i32_max_64" high in
  let _, clamp = named "clamp_i32" in
  match clamp.exp_desc with
  | Texp_function ([{fp_kind = Tparam_pat pattern; fp_arg_label = Nolabel; _}], Tfunction_body body) ->
    let parameter = variable pattern in
    let comparison operator limit condition =
      match application ["Stdlib"; operator] condition with
      | [comparison; {exp_desc = Texp_constant (Const_int 0); _}] ->
        (match application ["Stdlib"; "Int64"; "compare"] comparison with
         | [value; bound] when references parameter value && references limit bound -> ()
         | _ -> refuse "clamp comparison operands differ")
      | _ -> refuse "clamp comparison differs"
    in
    (match body.exp_desc with
     | Texp_ifthenelse (below, minimum, Some {exp_desc = Texp_ifthenelse (above, maximum, Some inside); _}) ->
       comparison "<" low64 below;
       comparison ">" high64 above;
       if not (references low minimum && references high maximum) then refuse "clamp limits differ";
       (match application ["Stdlib"; "Int64"; "to_int"] inside with
        | [value] when references parameter value ->
          ()
        | _ -> refuse "clamp conversion differs")
     | _ -> refuse "clamp branches differ")
  | _ -> refuse "clamp function differs"

let caller helper_path caller_path caller_source num_path num_source =
  let helper = exported helper_path "reservation" in
  let clamp = exported num_path "clamp_i32" in
  let info = annotation caller_path caller_source in
  clamp_contract (annotation num_path num_source);
  Printf.printf "clamp\t(if value < (-2147483648 : Int) then (-2147483648 : Int) else (if value > (2147483647 : Int) then (2147483647 : Int) else value))\n";
  let bindings = ref [] and calls = ref [] and references = ref 0 in
  let visitor = { Tast_iterator.default_iterator with
    Tast_iterator.value_binding = (fun self binding ->
      (match binding.vb_pat.pat_desc with
       | Tpat_var (identity, _, _) -> bindings := (identity, binding.vb_expr) :: !bindings
       | _ -> ());
      Tast_iterator.default_iterator.Tast_iterator.value_binding self binding);
    Tast_iterator.expr = (fun self value ->
      if called helper value then incr references;
      (match value.exp_desc with
       | Texp_apply (callee, arguments) when called helper callee -> calls := arguments :: !calls
       | _ -> ());
      Tast_iterator.default_iterator.Tast_iterator.expr self value)
  } in
  visitor.Tast_iterator.structure visitor (implementation info);
  let definition value =
    let identity = expression_variable value in
    match List.filter (fun (bound, _) -> Ident.same identity bound) !bindings with
    | [(_, expression)] -> expression
    | _ -> refuse "caller binding absent or ambiguous"
  in
  let clamped value = match value.exp_desc with
    | Texp_apply (callee, [(Nolabel, Arg input)]) when called clamp callee -> input
    | _ -> refuse "caller must use the actual Num.clamp_i32"
  in
  let maximum_zero value zero = match value.exp_desc with
    | Texp_apply ({exp_desc = Texp_ident (path, _, _); _},
        [(Nolabel, Arg {exp_desc = Texp_constant actual; _}); (Nolabel, Arg input)])
      when standard path "max" && actual = zero -> input
    | _ -> refuse "caller nonnegative clamp differs"
  in
  match !references, !calls with
  | 1, [[(Labelled "required", Arg required); (Labelled "gap", Arg gap); (Nolabel, Arg _)]] ->
    ignore (maximum_zero (clamped (definition required)) (Const_int64 0L));
    let converted = clamped (maximum_zero (definition gap) (Const_int 0)) in
    (match application ["Stdlib"; "Int64"; "of_int"] converted with
     | [_] -> ()
     | _ -> refuse "caller int63 to int64 conversion differs")
  | _ -> refuse "actual reservation call inventory differs"

let type_domain annotation_path name expected =
  let cmi = Cmi_format.read_cmi (Filename.chop_extension annotation_path ^ ".cmi") in
  let declaration = match List.filter_map (function
    | Types.Sig_type (identity, declaration, _, _) when Ident.name identity = name -> Some declaration
    | _ -> None) cmi.cmi_sign with
    | [declaration] -> declaration
    | _ -> refuse "ruby type domain absent or ambiguous"
  in
  if declaration.Types.type_params <> [] || declaration.Types.type_manifest <> None
     || declaration.Types.type_private <> Public then refuse "ruby type domain differs";
  let constructors = match declaration.Types.type_kind with
    | Types.Type_variant (constructors, _) -> constructors
    | _ -> refuse "ruby type must be a closed variant"
  in
  if List.map (fun constructor -> Ident.name constructor.Types.cd_id) constructors <> expected then
    refuse "ruby constructor inventory differs";
  let names = List.map (fun constructor ->
    if constructor.Types.cd_args <> Types.Cstr_tuple [] || constructor.Types.cd_res <> None then
      refuse "ruby constructors must ignore payloads";
    Ident.name constructor.Types.cd_id, constructor.Types.cd_uid) constructors in
  declaration.Types.type_uid, names

let custom_type expected value = match Types.get_desc value.exp_type with
  | Types.Tconstr (path, [], _) ->
    let declaration = Env.find_type path (Envaux.env_of_only_summary value.exp_env) in
    if not (Uid.equal expected declaration.Types.type_uid) then refuse "ruby resolved type identity differs"
  | _ -> refuse "ruby resolved type differs"

let scalar_function binding arity =
  if binding.vb_attributes <> [] || binding.vb_expr.exp_attributes <> [] then
    refuse "ruby helper attributes unsupported";
  match binding.vb_expr.exp_desc with
  | Texp_function (parameters, Tfunction_body body) when List.length parameters = arity ->
    let parameters = List.map (fun parameter ->
      if parameter.fp_arg_label <> Nolabel || parameter.fp_newtypes <> [] then refuse "ruby parameter differs";
      match parameter.fp_kind with
      | Tparam_pat pattern -> variable pattern, pattern.pat_type
      | _ -> refuse "ruby default parameter unsupported") parameters in
    parameters, body
  | _ -> refuse "ruby helper function differs"

let rec ruby_expression constructors environment value =
  if value.exp_attributes <> [] then refuse "ruby expression attributes unsupported";
  let recur = ruby_expression constructors environment in
  match value.exp_desc with
  | Texp_ident (Path.Pident identity, _, _) -> lookup identity environment
  | Texp_constant (Const_int number) when List.mem number [0; 1; 24; 27; 28] ->
    builtin Predef.path_int value.exp_type;
    Printf.sprintf "(%d : Int)" number
  | Texp_construct (_, constructor, []) ->
    (match List.find_opt (fun (identity, _) -> Uid.equal identity constructor.cstr_uid) constructors with
     | Some (_, name) -> name
     | None -> refuse "ruby constructor identity differs")
  | Texp_apply ({exp_desc=Texp_ident (operator, _, _); _}, [(Nolabel, Arg argument)])
      when standard operator "not" ->
    builtin Predef.path_bool value.exp_type;
    Printf.sprintf "(!%s)" (recur argument)
  | Texp_apply ({exp_desc=Texp_ident (operator, _, _); _}, [(Nolabel, Arg left); (Nolabel, Arg right)]) ->
    builtin Predef.path_bool value.exp_type;
    let a = recur left and b = recur right in
    if standard operator "=" then Printf.sprintf "decide (%s = %s)" a b
    else if standard operator "&&" then Printf.sprintf "(%s && %s)" a b
    else if standard operator "||" then Printf.sprintf "(%s || %s)" a b
    else refuse "ruby operator must resolve to standard equality or Boolean logic"
  | Texp_ifthenelse (condition, yes, Some no) ->
    builtin Predef.path_bool condition.exp_type;
    Printf.sprintf "(if %s then %s else %s)" (recur condition) (recur yes) (recur no)
  | _ -> refuse "ruby expression outside native fragment"

let record_domain annotation_path name =
  let cmi = Cmi_format.read_cmi (Filename.chop_extension annotation_path ^ ".cmi") in
  match List.filter_map (function
    | Types.Sig_type (identity, declaration, _, _) when Ident.name identity = name -> Some declaration
    | _ -> None) cmi.cmi_sign with
  | [declaration] when declaration.Types.type_params = []
      && declaration.Types.type_manifest = None && declaration.Types.type_private = Public ->
    (match declaration.Types.type_kind with
     | Types.Type_record (fields, _) -> declaration.Types.type_uid, fields
     | _ -> refuse "attachment type must be an actual record")
  | _ -> refuse "attachment record domain differs"

let record_label fields name =
  match List.filter (fun field -> Ident.name field.Types.ld_id = name) fields with
  | [field] -> field
  | _ -> refuse "attachment field absent or ambiguous"

let attachment_comparator layout binding =
  let record, fields = record_domain layout "attachment" in
  let ordinal = record_label fields "attachment_construct" in
  builtin Predef.path_int ordinal.Types.ld_type;
  let parameters, body = scalar_function binding 2 in
  let names = List.map2 (fun (identity, typ) name ->
    (match Types.get_desc typ with
     | Types.Tconstr (path, [], _) ->
       let declaration = Env.find_type path (Envaux.env_of_only_summary body.exp_env) in
       if not (Uid.equal record declaration.Types.type_uid) then
         refuse "attachment comparator parameter must be Layout.attachment"
     | _ -> refuse "attachment comparator parameter differs");
    identity, name) parameters ["left"; "right"] in
  let rec expression value =
    if value.exp_attributes <> [] then refuse "attachment comparator attributes unsupported";
    match value.exp_desc with
    | Texp_field ({exp_desc=Texp_ident (Path.Pident identity, _, _); _}, _, field)
        when Uid.equal ordinal.Types.ld_uid field.lbl_uid ->
      builtin Predef.path_int value.exp_type;
      lookup identity names
    | Texp_constant (Const_int number) when List.mem number [-1; 0; 1] ->
      builtin Predef.path_int value.exp_type;
      Printf.sprintf "(%d : Int)" number
    | Texp_apply ({exp_desc=Texp_ident (operator, _, _); _},
        [(Nolabel, Arg left); (Nolabel, Arg right)]) ->
      builtin Predef.path_bool value.exp_type;
      let relation = if standard operator "<" then "<"
        else if standard operator ">" then ">"
        else if standard operator "=" then "="
        else refuse "attachment comparator requires native integer comparison" in
      Printf.sprintf "(%s %s %s)" (expression left) relation (expression right)
    | Texp_ifthenelse (condition, yes, Some no) ->
      builtin Predef.path_bool condition.exp_type;
      builtin Predef.path_int value.exp_type;
      Printf.sprintf "(if %s then %s else %s)"
        (expression condition) (expression yes) (expression no)
    | _ -> refuse "attachment comparator outside native fragment"
  in
  builtin Predef.path_int body.exp_type;
  Printf.printf "attachment_order\t%s\n" (expression body)

let ruby_helpers helper_path helper_source model_path model_source layout_path layout_source =
  ignore (annotation model_path model_source);
  ignore (annotation layout_path layout_source);
  let mode, modes = type_domain model_path "writing_mode" ["Horizontal_tb"; "Vertical_rl"]
  and frame, frames = type_domain model_path "frame" ["Full_em"; "Half_em"; "Proportional"]
  and transform, transforms = type_domain layout_path "transform" ["Identity"; "Rotate_clockwise"; "Tate_chu_yoko"] in
  let names values names = List.map2 (fun (_, identity) name -> identity, name) values names in
  let constructors = names modes ["Mode.horizontal"; "Mode.vertical"]
    @ names frames ["Frame.full"; "Frame.half"; "Frame.proportional"]
    @ names transforms ["AnnotationTransform.identity"; "AnnotationTransform.clockwise"; "AnnotationTransform.tcy"] in
  let structure = implementation (annotation helper_path helper_source) in
  let bindings = List.map (fun item -> match item.str_desc with
    | Tstr_value (Nonrecursive, [binding]) -> Ident.name (variable binding.vb_pat), binding
    | _ -> refuse "closed ruby helper module differs") structure.str_items in
  if List.sort String.compare (List.map fst bindings) <>
      ["annotation_transform"; "attachment_order"; "interior_weight"; "outer_fallback"; "solid_boundary"] then
    refuse "ruby helper inventory differs";
  attachment_comparator layout_path (List.assoc "attachment_order" bindings);
  let function_body name parameters result =
    let binding = List.assoc name bindings in
    let arguments, body = scalar_function binding (List.length parameters) in
    List.iter2 (fun (_, typ) (_, expected) -> builtin expected typ) arguments parameters;
    builtin result body.exp_type;
    ruby_expression constructors (List.map2 (fun (identity, _) (name, _) -> identity, name) arguments parameters) body
  in
  List.iter (fun (name, parameters, result) ->
    Printf.printf "%s\t%s\n" name (function_body name parameters result))
    ["solid_boundary", ["before", Predef.path_int; "after", Predef.path_int], Predef.path_bool;
     "interior_weight", ["solid", Predef.path_bool; "weight", Predef.path_int], Predef.path_int;
     "outer_fallback", ["solid", Predef.path_bool; "openSite", Predef.path_bool], Predef.path_bool];
  let parameters, body = scalar_function (List.assoc "annotation_transform" bindings) 2 in
  let check expected typ = match Types.get_desc typ with
    | Types.Tconstr (path, [], _) ->
      let declaration = Env.find_type path (Envaux.env_of_only_summary body.exp_env) in
      if not (Uid.equal expected declaration.Types.type_uid) then refuse "annotation parameter type differs"
    | _ -> refuse "annotation parameter type differs"
  in
  (match parameters with
   | [(mode_id, mode_type); (frame_id, frame_type)] ->
     check mode mode_type;
     check frame frame_type;
     custom_type transform body;
     Printf.printf "annotation_transform\t%s\n"
       (ruby_expression constructors [mode_id, "mode"; frame_id, "frame"] body)
   | _ -> refuse "annotation parameter inventory differs")

let native_bindings info =
  List.concat_map (fun item -> match item.str_desc with
    | Tstr_value (_, bindings) -> bindings
    | _ -> []) (implementation info).str_items

let named_binding bindings name =
  match List.filter (fun binding -> match binding.vb_pat.pat_desc with
    | Tpat_var (identity, _, _) -> Ident.name identity = name
    | _ -> false) bindings with
  | [binding] -> binding
  | _ -> refuse "ruby caller binding absent or ambiguous"

let function_parts binding = match binding.vb_expr.exp_desc with
  | Texp_function (parameters, Tfunction_body body) ->
    let arguments = List.map (fun parameter -> match parameter.fp_kind with
      | Tparam_pat pattern -> variable pattern
      | _ -> refuse "ruby caller default parameter unsupported") parameters in
    arguments, body
  | _ -> refuse "ruby caller function differs"

let references identity value = match value.exp_desc with
  | Texp_ident (Path.Pident actual, _, _) -> Ident.same identity actual
  | _ -> false

let record_field name owner value = match value.exp_desc with
  | Texp_field (record, _, label) -> label.lbl_name = name && references owner record
  | _ -> false

let direct_call identity arguments value = match value.exp_desc with
  | Texp_apply (callee, actual) when called identity callee ->
    let actual = List.map (function (_, Arg argument) -> argument | _ -> refuse "partial ruby caller") actual in
    List.length actual = List.length arguments && List.for_all2 references arguments actual
  | _ -> false

let labeled name arguments = match List.filter_map (function
  | (Labelled label, Arg value) when label = name -> Some value
  | _ -> None) arguments with
  | [value] -> value
  | _ -> refuse "ruby classifier label absent or ambiguous"

let raw_class_contract pipeline model_path spec_path style_path =
  let bindings = native_bindings pipeline in
  let binding = named_binding bindings "ruby_text_class" in
  let arguments, body = function_parts binding in
  let piece = exported model_path "cluster_piece" and frame = exported model_path "cluster_frame"
  and classify = exported spec_path "class_of" in
  let _, roles = type_domain model_path "role"
    ["Text"; "Decimal_point"; "Digit_group_separator"; "Sentence_medial";
     "Sentence_terminator"; "Grouped_numeral"; "Unit_symbol"; "Quantity_symbol";
     "Formula"; "Warichu_bracket"] in
  let ordinary = List.assoc "Text" roles in
  match arguments, body.exp_desc with
  | [text; style; mode; index], Texp_let (Nonrecursive, [cluster_binding], body) ->
    let cluster = variable cluster_binding.vb_pat in
    (match application ["Stdlib"; "Array"; "get"] cluster_binding.vb_expr with
     | [array; position] when record_field "clusters" text array && references index position -> ()
     | _ -> refuse "ruby classification must read the actual indexed cluster");
    (match body.exp_desc with
     | Texp_apply (callee, arguments) when called classify callee ->
       if List.length arguments <> 7 then refuse "ruby classifier argument inventory differs";
       if not (direct_call piece [text;cluster] (labeled "piece" arguments)
               && direct_call frame [text;cluster] (labeled "frame" arguments)
               && references mode (labeled "writing_mode" arguments)) then
         refuse "ruby classifier must use actual source, effective frame, and mode";
       (match (labeled "role" arguments).exp_desc with
        | Texp_construct (_, some, [{exp_desc=Texp_construct (_, role, []); _}])
          when some.cstr_name = "Some" && Uid.equal ordinary role.cstr_uid -> ()
        | _ -> refuse "ruby classifier must use ordinary Text role");
       List.iter (fun (argument, accessor, expected) ->
         let identity = exported style_path accessor in
         match application ["Stdlib"; "="] (labeled argument arguments) with
         | [input; {exp_desc=Texp_constant (Const_string (actual, _, _)); _}]
           when actual = expected && direct_call identity [style] input -> ()
         | _ -> refuse "ruby classifier style policy differs")
         ["unlisted_is_ideographic", "unlisted_code_point", "ideographic";
          "highest_ambiguous_class", "ambiguous_context", "highest-class";
          "grouped_numeral_requires_role", "grouped_numeral_qualification", "by-role"]
     | _ -> refuse "ruby classifier must call the actual Spec.class_of")
  | _ -> refuse "ruby raw classifier binding differs"

let raw_piece_contract model =
  let arguments, body = function_parts (named_binding (native_bindings model) "cluster_piece") in
  match arguments, application ["Stdlib"; "String"; "sub"] body with
  | [text;cluster], [source;first;length] when record_field "source" text source && record_field "first" cluster first ->
    (match application ["Stdlib"; "-"] length with
     | [last;start] when record_field "last" cluster last && record_field "first" cluster start -> ()
     | _ -> refuse "ruby raw piece must preserve the actual cluster source interval")
  | _ -> refuse "ruby raw piece must preserve the actual cluster source interval"

let frame_precedence model =
  let arguments, body = function_parts (named_binding (native_bindings model) "cluster_frame") in
  match arguments, body.exp_desc with
  | [text;cluster], Texp_match (input, cases, [], Total) when record_field "frame_override" cluster input ->
    let names = List.map (fun case ->
      if case.c_guard <> None then refuse "effective frame guards unsupported";
      match case.c_lhs.pat_desc with
      | Tpat_value wrapped ->
        let pattern = (wrapped :> pattern) in
        (match pattern.pat_desc with
         | Tpat_construct (_, constructor, [], None) when constructor.cstr_name = "None"
           && record_field "frame" text case.c_rhs -> "None"
         | Tpat_construct (_, constructor, [value], None) when constructor.cstr_name = "Some"
           && references (variable value) case.c_rhs -> "Some"
         | _ -> refuse "effective frame must prefer the actual cluster override")
      | _ -> refuse "effective frame exception pattern unsupported") cases in
    if List.sort String.compare names <> ["None"; "Some"] then refuse "effective frame cases differ"
  | _ -> refuse "effective frame producer differs"

let ruby_pair_contract pipeline helper_path =
  let bindings = native_bindings pipeline in
  let raw = (named_binding bindings "ruby_text_class").vb_pat |> variable in
  let arguments, body = function_parts (named_binding bindings "ruby_solid_pairs") in
  let literal expected value = match value.exp_desc with
    | Texp_constant (Const_int actual) -> expected = actual
    | _ -> false
  in
  match arguments, application ["Stdlib"; "Array"; "init"] body with
  | [text;style;mode;first;last], [length; callback] ->
    (match application ["Stdlib"; "max"] length with
     | [zero; count] when literal 0 zero ->
       (match application ["Stdlib"; "-"] count with
        | [difference; one] when literal 1 one ->
          (match application ["Stdlib"; "-"] difference with
           | [upper; lower] when references last upper && references first lower -> ()
           | _ -> refuse "ruby pair interval differs")
        | _ -> refuse "ruby pair count must omit the final unpaired cluster")
     | _ -> refuse "ruby pair count must be nonnegative");
    (match callback.exp_desc with
     | Texp_function ([{fp_kind=Tparam_pat offset; _}], Tfunction_body {exp_desc=Texp_let (Nonrecursive,[index_binding], pair); _}) ->
       let index = variable index_binding.vb_pat in
       (match application ["Stdlib"; "+"] index_binding.vb_expr with
        | [origin; step] when references first origin && references (variable offset) step -> ()
        | _ -> refuse "ruby pair index must start at the actual interval");
       (match pair.exp_desc with
        | Texp_apply (callee, [(Nolabel,Arg left);(Nolabel,Arg right)]) when called (exported helper_path "solid_boundary") callee ->
          let classified expected value = match value.exp_desc with
            | Texp_apply ({exp_desc=Texp_ident (Path.Pident name,_,_); _},
                [(Nolabel,Arg a);(Nolabel,Arg b);(Nolabel,Arg c);(Nolabel,Arg position)])
                when Ident.same name raw && references text a && references style b && references mode c -> expected position
            | _ -> false
          in
          if not (classified (references index) left && classified (fun value ->
            match value.exp_desc with
            | Texp_apply ({exp_desc=Texp_ident (operator,_,_);_},[(Nolabel,Arg before);(Nolabel,Arg one)])
              when standard operator "+" -> references index before && literal 1 one
            | _ -> false) right) then refuse "ruby solid predicate must classify immediate neighbors"
        | _ -> refuse "ruby pair must call the actual solid predicate")
     | _ -> refuse "ruby pair callback differs")
  | _ -> refuse "ruby pair producer differs"

let inspect_expression body =
  let bindings = ref [] and records = ref [] in
  let visitor = { Tast_iterator.default_iterator with
    Tast_iterator.value_binding = (fun self binding ->
      bindings := binding :: !bindings;
      Tast_iterator.default_iterator.Tast_iterator.value_binding self binding);
    Tast_iterator.expr = (fun self value ->
      (match value.exp_desc with Texp_record {fields; _} -> records := fields :: !records | _ -> ());
      Tast_iterator.default_iterator.Tast_iterator.expr self value)
  } in
  visitor.Tast_iterator.expr visitor body;
  !bindings, !records

let applications body =
  let calls = ref [] in
  let visitor = { Tast_iterator.default_iterator with Tast_iterator.expr = (fun self value ->
    (match value.exp_desc with
     | Texp_apply (callee, arguments) -> calls := (callee,arguments) :: !calls
     | _ -> ());
    Tast_iterator.default_iterator.Tast_iterator.expr self value) } in
  visitor.Tast_iterator.expr visitor body;
  !calls

let local_call identity value = match value.exp_desc with
  | Texp_ident (Path.Pident actual,_,_) -> Ident.same identity actual
  | _ -> false

let positional arguments = List.map (function
  | (Nolabel,Arg argument) -> argument
  | _ -> refuse "ruby call labels differ") arguments

let emitted_slots calls helper is_protected =
  let selectors = List.filter_map (fun (callee,arguments) -> match callee.exp_desc with
    | Texp_ident (path,_,_) when resolved path ["Stdlib";"Array";"init"] || resolved path ["Stdlib";"Array";"mapi"] ->
      (match positional arguments with
       | [first;second] ->
      let callback = if resolved path ["Stdlib";"Array";"init"] then second else first in
      (match callback.exp_desc with
       | Texp_function (parameters,Tfunction_body {exp_desc=Texp_apply (select,[(Nolabel,Arg pair);(Nolabel,Arg weight)]);_})
         when called helper select -> Some (path,parameters,pair,weight)
       | _ -> None)
       | _ -> refuse "ruby array producer argument count differs")
    | _ -> None) calls in
  if List.length selectors <> 4 then refuse "ruby emitted slot producers differ";
  List.iter (fun (path,parameters,pair,weight) ->
    let parameters = List.map (fun parameter -> match parameter.fp_kind with
      | Tparam_pat pattern -> variable pattern
      | _ -> refuse "ruby emitted slot parameter differs") parameters in
    let index = match parameters with first :: _ -> first | [] -> refuse "ruby emitted slot index absent" in
    (match application ["Stdlib";"Array";"get"] pair with
     | [array;position] when is_protected array && references index position -> ()
     | _ -> refuse "ruby emitted slot must use its own protected pair index");
    match parameters with
    | [_;share] when resolved path ["Stdlib";"Array";"mapi"] && references share weight -> ()
    | [_] when resolved path ["Stdlib";"Array";"init"] ->
      (match application ["Stdlib";"Array";"get"] weight with
       | [_shares;offset] -> (match application ["Stdlib";"+"] offset with
           | [position;{exp_desc=Texp_constant (Const_int 1);_}] when references index position -> ()
           | _ -> refuse "ruby emitted slot share index differs")
       | _ -> refuse "ruby emitted slot must preserve its allocated share")
    | _ -> refuse "ruby emitted slot callback differs") selectors

let ruby_slot_callers pipeline helper =
  let top = native_bindings pipeline in
  let pair_id = variable (named_binding top "ruby_solid_pairs").vb_pat in
  let parameters, body = function_parts (named_binding top "place_ruby_span") in
  let parameter name = match List.filter (fun identity -> Ident.name identity = name) parameters with
    | [identity] -> identity
    | _ -> refuse "ruby placement parameter differs"
  in
  let paragraph = parameter "paragraph" and text = parameter "text" and style = parameter "style" in
  let bindings, _ = inspect_expression body in
  let pairs = List.filter_map (fun binding -> match binding.vb_expr.exp_desc with
    | Texp_apply (callee, arguments) when local_call pair_id callee ->
      (match positional arguments with
       | [source;policy;mode;first;last] when references style policy && record_field "writing_mode" paragraph mode ->
         let annotation = references text source && references (parameter "ann_first") first && references (parameter "ann_last") last
         and base = record_field "text" paragraph source && references (parameter "base_first") first && references (parameter "base_last") last in
         if not (annotation || base) then refuse "ruby protected pairs must use actual span inputs";
         Some (variable binding.vb_pat,annotation)
       | _ -> refuse "ruby protected pair call differs")
    | _ -> None) bindings in
  if List.sort Bool.compare (List.map snd pairs) <> [false;true] then refuse "ruby protected pair producers differ";
  let is_protected value = List.exists (fun (identity,_) -> references identity value) pairs in
  let weight_binding = named_binding bindings "weights" in
  let weights_id = variable weight_binding.vb_pat in
  let weight_parameters, weight_body = function_parts weight_binding in
  (match weight_parameters, application ["Stdlib"; "Array"; "to_list"] weight_body with
   | [protected;weight], [mapped] ->
     (match application ["Stdlib"; "Array"; "map"] mapped with
      | [{exp_desc=Texp_function ([{fp_kind=Tparam_pat pair; _}],Tfunction_body selected); _};array]
        when references protected array && direct_call (exported helper "interior_weight") [variable pair;weight] selected -> ()
      | _ -> refuse "ruby weights must map the actual protected pair flags")
   | _ -> refuse "ruby weight producer differs");
  let calls = applications body in
  emitted_slots calls (exported helper "interior_weight") is_protected;
  let weight_calls = List.filter_map (fun (callee,arguments) ->
    if local_call weights_id callee then Some (positional arguments) else None) calls in
  if List.length weight_calls <> 4 || not (List.for_all (function
      | [protected;_] -> is_protected protected
      | _ -> false) weight_calls) then refuse "ruby distributions must use their actual protected pairs";
  let direct_weights = List.filter_map (fun (callee,arguments) ->
    if called (exported helper "interior_weight") callee then Some (positional arguments) else None) calls in
  let indexed = List.filter (function
    | [protected;_] -> (match protected.exp_desc with Texp_apply _ -> true | _ -> false)
    | _ -> false) direct_weights in
  if List.length direct_weights <> 5 || List.length indexed <> 4 then refuse "ruby emitted weight call inventory differs";
  List.iter (function
    | [protected;_] -> (match application ["Stdlib"; "Array"; "get"] protected with
        | [array;_] when is_protected array -> ()
        | _ -> refuse "ruby emitted gaps must use the actual protected pair array")
    | _ -> refuse "ruby emitted weight arguments differ") indexed;
  let no_open = named_binding bindings "no_open" in
  let no_open_id = variable no_open.vb_pat in
  let parameters, body = function_parts no_open in
  (match parameters, body.exp_desc with
   | [protected], Texp_apply (callee, [(Nolabel,Arg any);(Nolabel,Arg open_site)]) when called (exported helper "outer_fallback") callee ->
     (match application ["Stdlib"; "Array"; "exists"] any with
      | [{exp_desc=Texp_ident (identity,_,_);_};array] when resolved identity ["Stdlib"; "Fun"; "id"] && references protected array -> ()
      | _ -> refuse "ruby fallback must observe a real protected pair");
     (match application ["Stdlib"; "Array"; "exists"] open_site with
      | [{exp_desc=Texp_function ([{fp_kind=Tparam_pat pair;_}],Tfunction_body opposite);_};array] when references protected array ->
        (match application ["Stdlib"; "not"] opposite with
         | [value] when references (variable pair) value -> ()
         | _ -> refuse "ruby fallback must detect unprotected slots")
      | _ -> refuse "ruby fallback must inspect the same protected pairs")
   | _ -> refuse "ruby outer fallback caller differs");
  let fallback_calls = List.filter_map (fun (callee,arguments) -> if local_call no_open_id callee then Some (positional arguments) else None) calls in
  if List.length fallback_calls <> 2 || not (List.for_all (function [value] -> is_protected value | _ -> false) fallback_calls) then
    refuse "ruby fallback must use actual base and annotation pairs"

let record_value name fields =
  match Array.to_list fields |> List.filter_map (fun (label, definition) ->
    if label.lbl_name = name then match definition with Overridden (_, value) -> Some value | Kept _ -> None
    else None) with
  | [value] -> value
  | _ -> refuse "annotation output field absent or ambiguous"

let cluster_owner body bindings text cluster =
  let indexed = List.exists (fun binding ->
    match binding.vb_pat.pat_desc, binding.vb_expr.exp_desc with
    | Tpat_var (identity,_,_), Texp_apply ({exp_desc=Texp_ident (get,_,_);_},
        [(Nolabel,Arg array);(Nolabel,Arg _)]) when Ident.same identity cluster
          && resolved get ["Stdlib";"Array";"get"] -> record_field "clusters" text array
    | _ -> false) bindings in
  let iterated = List.exists (fun (callee,arguments) -> match callee.exp_desc, arguments with
    | Texp_ident (iterate,_,_), [(Nolabel,Arg callback);(Nolabel,Arg array)]
      when resolved iterate ["Stdlib";"Array";"iter"] && record_field "clusters" text array ->
      (match callback.exp_desc with
       | Texp_function ([{fp_kind=Tparam_pat pattern;_}],_) -> Ident.same (variable pattern) cluster
       | _ -> false)
    | _ -> false) (applications body) in
  if not (indexed || iterated) then refuse "annotation frame text must own the actual output cluster"

let ornament_output helper paragraph body fields transform output =
  match output.exp_desc with
  | Texp_apply (callee, [(Nolabel,Arg parent);(Nolabel,Arg owner);(Nolabel,Arg frame_turn)])
      when local_call helper callee && references paragraph parent && references transform frame_turn ->
    List.exists (fun (call,args) -> match call.exp_desc,args with
      | Texp_ident (iterate,_,_), [(Nolabel,Arg callback);(Nolabel,Arg array)]
        when resolved iterate ["Stdlib";"Array";"iteri"] && record_field "constructs" paragraph array ->
        (match callback.exp_desc with
         | Texp_function ([{fp_kind=Tparam_pat index;_};{fp_kind=Tparam_pat item;_}],_) ->
           references (variable index) (record_value "attachment_construct" fields)
             && references (variable item) owner
         | _ -> false)
      | _ -> false) (applications body)
  | _ -> false

let annotation_callers pipeline helper model_path =
  let top = native_bindings pipeline in
  let orientation = named_binding top "annotation_orientation" in
  let orientation_id = variable orientation.vb_pat in
  let parameters, body = function_parts orientation in
  (match parameters, body.exp_desc with
   | [paragraph;frame], Texp_tuple [(None, mode); (None, transform)] when record_field "writing_mode" paragraph mode ->
     (match transform.exp_desc with
      | Texp_apply (callee, [(Nolabel,Arg mode);(Nolabel,Arg actual_frame)])
        when called (exported helper "annotation_transform") callee
          && record_field "writing_mode" paragraph mode && references frame actual_frame -> ()
      | _ -> refuse "annotation helper must use actual paragraph mode and frame")
   | _ -> refuse "annotation orientation producer differs");
  List.iter (fun name ->
    let parameters, body = function_parts (named_binding top name) in
    let paragraph = match parameters with first :: _ -> first | [] -> refuse "annotation caller lacks paragraph" in
    let bindings, records = inspect_expression body in
    let paired = List.filter_map (fun binding -> match binding.vb_pat.pat_desc, binding.vb_expr.exp_desc with
      | Tpat_tuple [(None,mode);(None,transform)], Texp_apply ({exp_desc=Texp_ident (Path.Pident callee,_,_); _},
          [(Nolabel,Arg owner);(Nolabel,Arg frame)]) when Ident.same callee orientation_id && references paragraph owner ->
        Some (variable mode, variable transform, expression_variable frame)
      | _ -> None) bindings in
    match paired, records with
    | [(mode,transform,frame)], [fields] ->
      let output = record_value "attachment_transform" fields in
      let carried =
        if name = "ruby_attachments" then references transform output
        else
          let turn = variable (named_binding top "ornament_transform").vb_pat in
          ornament_output turn paragraph body fields transform output
      in
      if not (references mode (record_value "attachment_writing_mode" fields) && carried) then
        refuse "annotation output must carry the actual orientation result";
      let binding = match List.filter (fun binding -> match binding.vb_pat.pat_desc with
        | Tpat_var (identity,_,_) -> Ident.same identity frame
        | _ -> false) bindings with
        | [binding] -> binding
        | _ -> refuse "annotation effective frame binding differs"
      in
      (match binding.vb_expr.exp_desc with
       | Texp_apply (callee, [(Nolabel,Arg text);(Nolabel,Arg cluster)]) when called (exported model_path "cluster_frame") callee ->
         let cluster = expression_variable cluster in
         cluster_owner body bindings (expression_variable text) cluster;
         (match (record_value "attachment_range" fields).exp_desc with
          | Texp_tuple [(None,first);(None,last)] when record_field "first" cluster first && record_field "last" cluster last -> ()
          | _ -> refuse "annotation frame must belong to the actual output cluster")
       | _ -> refuse "annotation frame must use actual override precedence")
    | _ -> refuse "annotation output and orientation call inventory differs")
    ["ornamented_attachments"; "ruby_attachments"]

let attachment_output_contract position helper layout pipeline =
  let top = native_bindings pipeline in
  let parameters, body = function_parts (named_binding top "place_line") in
  let paragraph, style, line_start, line_end, block_origin = match parameters with
    | [paragraph; style; line_start; line_end; _line_index; block_origin; _is_last] ->
      paragraph, style, line_start, line_end, block_origin
    | _ -> refuse "attachment placement parameter inventory differs"
  in
  let rec pattern_ids pattern = match pattern.pat_desc with
    | Tpat_var (identity, _, _) -> [identity]
    | Tpat_tuple members -> List.concat_map (fun (_, member) -> pattern_ids member) members
    | Tpat_any -> []
    | _ -> refuse "attachment placement binding pattern unsupported"
  in
  let rec outer_ids value = match value.exp_desc with
    | Texp_let (Nonrecursive, bindings, body) ->
      List.concat_map (fun binding -> pattern_ids binding.vb_pat) bindings @ outer_ids body
    | Texp_sequence (_, body) -> outer_ids body
    | _ -> []
  in
  let outer = outer_ids body in
  let local name = match List.filter (fun identity -> Ident.name identity = name) outer with
    | [identity] -> identity
    | _ -> refuse "attachment placement local owner absent or ambiguous"
  in
  let inlines = local "inlines" and advances = local "advances" in
  let bindings, _ = inspect_expression body in
  let definition value =
    let identity = expression_variable value in
    match List.filter (fun binding -> match binding.vb_pat.pat_desc with
      | Tpat_var (bound, _, _) -> Ident.same identity bound
      | _ -> false) bindings with
    | [binding] -> binding.vb_expr
    | _ -> refuse "attachment output owner absent or ambiguous"
  in
  let rec returned value = match value.exp_desc with
    | Texp_let (Nonrecursive, _, body) | Texp_sequence (_, body) -> returned body
    | _ -> value
  in
  let line = match (returned body).exp_desc with
    | Texp_record {fields; extended_expression=None; _} -> definition (record_value "line" fields)
    | _ -> refuse "attachment output must belong to the returned line"
  in
  let line_type, line_fields = record_domain layout "line" in
  custom_type line_type line;
  let output_label = record_label line_fields "attachments" in
  let sorted = match line.exp_desc with
    | Texp_record {fields; extended_expression=None; _} ->
      (match Array.to_list fields |> List.filter_map (fun (label, field) ->
        if Uid.equal output_label.Types.ld_uid label.lbl_uid then
          match field with Overridden (_, value) -> Some value | Kept _ -> None
        else None) with
       | [value] -> value
       | _ -> refuse "returned line attachment field identity differs")
    | _ -> refuse "attachment output must be the actual line record"
  in
  let comparator = exported helper "attachment_order" in
  let input = match sorted.exp_desc with
    | Texp_apply ({exp_desc=Texp_ident (path, _, _); _},
        [(Nolabel, Arg order); (Nolabel, Arg input)])
        when resolved path ["Stdlib"; "List"; "stable_sort"] && called comparator order -> input
    | _ -> refuse "returned attachments must use the actual stable comparator"
  in
  let scope = ["paragraph",paragraph;"style",style;"line_start",line_start;"line_end",line_end;
               "block_origin",block_origin;"inlines",inlines] @
      List.map (fun name -> name,local name) ["block_extent";"overhead";"trailing";"stacks";"indent"] in
  let spans,raw = position top scope bindings definition (definition input) in
  let append value = application ["Stdlib"; "@"] value in
  let producers = match append raw with
    | [ruby; tail] -> (match append tail with [emphasis; ornament] -> [ruby; emphasis; ornament]
        | _ -> refuse "attachment source concatenation differs")
    | _ -> refuse "attachment source concatenation differs"
  in
  List.iter2 (fun (name, expected) value ->
    let identity = variable (named_binding top name).vb_pat in
    match value.exp_desc with
    | Texp_apply (callee, arguments) when local_call identity callee ->
      if List.length expected <> List.length arguments
         || not (List.for_all2 (fun (label, owner) (actual_label, argument) ->
           label = actual_label && match argument with
           | Arg value -> references owner value
           | _ -> false) expected arguments) then
        refuse "attachment producers must use actual paragraph, spans, line bounds, and placement arrays"
    | _ -> refuse "attachment sort must retain all three actual annotation producers")
    ["ruby_attachments", [Nolabel, paragraph; Nolabel, spans; Labelled "line_start", line_start;
       Labelled "block_origin", block_origin; Nolabel, inlines];
     "emphasis_attachments", [Nolabel, paragraph; Labelled "line_start", line_start;
       Labelled "line_end", line_end; Labelled "block_origin", block_origin; Nolabel, inlines; Nolabel, advances];
     "ornamented_attachments", [Nolabel, paragraph; Labelled "line_start", line_start;
       Labelled "line_end", line_end; Labelled "block_origin", block_origin; Nolabel, inlines; Nolabel, advances]] producers

let ruby_callers helper model_path model_source pipeline pipeline_source spec style =
  let model = annotation model_path model_source in
  let pipeline = annotation pipeline pipeline_source in
  raw_class_contract pipeline model_path spec style;
  raw_piece_contract model;
  frame_precedence model;
  ruby_pair_contract pipeline helper;
  ruby_slot_callers pipeline helper;
  annotation_callers pipeline helper model_path

module Reader = struct
  let protocol = "build/default/engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Protocol.cmt"
  let json = "build/default/engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Json.cmt"
  let utf8 = "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Utf8.cmt"
  let executable = "build/default/engines/ocaml/bin/.jlreq_ocaml_engine.eobjs/byte/dune__exe__Jlreq_ocaml_engine.cmt"

  let check condition = if not condition then refuse "reader binding differs"

  let rec alphabet byte value =
    builtin Predef.path_bool value.exp_type;
    match value.exp_desc with
    | Texp_apply ({exp_desc=Texp_ident (op,_,_); _}, [(Nolabel,Arg a); (Nolabel,Arg b)])
      when standard op "||" -> alphabet byte a @ alphabet byte b
    | Texp_apply ({exp_desc=Texp_ident (op,_,_); _},
                  [(Nolabel,Arg input); (Nolabel,Arg {exp_desc=Texp_constant (Const_char ch); _})])
      when standard op "=" && references byte input ->
        builtin Predef.path_char input.exp_type;
        [string_of_int (Char.code ch)]
    | _ -> refuse "reader expects byte equality or disjunction"

  let some value = match value.exp_desc with
    | Texp_construct (_,tag,[field]) when tag.cstr_name = "Some" -> field
    | _ -> refuse "reader argument missing"

  let exported_exception file name =
    let cmi = Cmi_format.read_cmi (Filename.chop_extension file ^ ".cmi") in
    match List.filter_map (function
      | Types.Sig_typext (id,ext,_,_) when Ident.name id = name -> Some ext.Types.ext_uid
      | _ -> None) cmi.cmi_sign with
    | [id] -> id
    | _ -> refuse "reader exception is missing or ambiguous"

  let invalid_uid file = exported_exception file "Invalid"

  let local_exception info name =
    match List.filter_map (fun item -> match item.str_desc with
      | Tstr_exception {tyexn_constructor=ext;_} when Ident.name ext.ext_id = name ->
          Some ext.ext_type.Types.ext_uid
      | _ -> None) (implementation info).str_items with
    | [id] -> id
    | _ -> refuse "reader local exception differs"

  let local_invalid info = local_exception info "Invalid"

  let exception_arg uid branch =
    check (Option.is_none branch.c_guard);
    match branch.c_lhs.pat_desc with
    | Tpat_construct (_,ctor,[message],None) when Uid.equal uid ctor.cstr_uid -> variable message
    | _ -> refuse "reader received a different exception"

  let diagnostic_helper info bindings =
    let uid = local_invalid info in
    let fail = named_binding bindings "fail" in
    (match function_parts fail with
    | [format],body ->
        (match application ["Stdlib"; "Printf"; "ksprintf"] body with
        | [{exp_desc=Texp_function ([{fp_kind=Tparam_pat parameter;_}],Tfunction_body abort);_};fmt] ->
            check (references format fmt);
            (match application ["Stdlib";"raise"] abort with
            | [{exp_desc=Texp_construct (_,ctor,[message]);_}] ->
                check (Uid.equal uid ctor.cstr_uid && references (variable parameter) message)
            | _ -> refuse "reader failure argument differs")
        | _ -> refuse "reader formatting differs")
    | _ -> refuse "reader failure function differs");
    variable fail.vb_pat

  let constant_string expr = match expr.exp_desc with
    | Texp_constant (Const_string (text,_,_)) -> text
    | _ -> refuse "reader expected a string literal"

  let tag name node = match node.exp_desc with
    | Texp_construct (_,constructor,[]) -> check (constructor.cstr_name = name)
    | _ -> refuse "reader format constructor differs"

  let rec format_text node = match node.exp_desc with
    | Texp_construct (_,c,[prefix;rest]) when c.cstr_name = "String_literal" ->
        constant_string prefix ^ format_text rest
    | Texp_construct (_,c,[mode;{exp_desc=Texp_construct (_,pad,[zeros;width]);_};precision;rest])
      when c.cstr_name = "Int" && pad.cstr_name = "Lit_padding" ->
        tag "Int_x" mode;
        tag "Zeros" zeros;
        (match width.exp_desc with Texp_constant (Const_int 4) -> () | _ -> refuse "reader hexadecimal width differs");
        tag "No_precision" precision;
        "%04x" ^ format_text rest
    | Texp_construct (_,c,[mode;pad;precision;rest]) when c.cstr_name = "Int" ->
        tag "Int_d" mode;
        tag "No_padding" pad;
        tag "No_precision" precision;
        "%d" ^ format_text rest
    | Texp_construct (_,c,[pad;rest]) when c.cstr_name = "String" ->
        tag "No_padding" pad;
        "%s" ^ format_text rest
    | Texp_construct (_,c,[]) when c.cstr_name = "End_of_format" -> ""
    | _ -> refuse "reader unsupported diagnostic format"

  let diagnostic fail expected parameters expr = match expr.exp_desc with
    | Texp_apply (callee,(Nolabel,Arg {exp_desc=Texp_construct (_,c,[fmt;literal]);_}) :: args)
      when c.cstr_name = "Format" && references fail callee ->
        check (constant_string literal = expected && format_text fmt = expected);
        check (List.length args = List.length parameters &&
               List.for_all2 (fun id arg -> match arg with
                 | Nolabel,Arg value -> references id value
                 | _ -> false) parameters args)
    | _ -> refuse "reader diagnostic bypasses the failure function"

  let handled die uid branch =
    let message = exception_arg uid branch in
    match branch.c_rhs.exp_desc with
    | Texp_apply (callee,[(Nolabel,Arg output)]) ->
        check (references die callee && references message output)
    | _ -> refuse "reader error path differs"

  let decoded_json (bindings,fail,invalid) line number value = match value.exp_desc with
    | Texp_let (Nonrecursive,[parsed],{exp_desc=Texp_try (wrap,[branch],[]); _}) ->
        let reason = exception_arg invalid branch in
        diagnostic fail "line %d: %s" [number;reason] branch.c_rhs;
        (match parsed.vb_expr.exp_desc with
        | Texp_apply (parse,[(Optional "number",Arg at); (Nolabel,Arg input)])
          when called (exported json "parse") parse ->
            check (references line input && references number (some at))
        | _ -> refuse "reader JSON source differs");
        (match (some wrap).exp_desc with
        | Texp_apply (validate,[(Optional "number",Arg at); (Nolabel,Arg item)]) ->
            check (references (variable (named_binding bindings "request_of_json").vb_pat) validate
                   && references number (some at) && references (variable parsed.vb_pat) item)
        | _ -> refuse "reader envelope result differs")
    | _ -> refuse "reader JSON binding differs"

  let dispatch info =
    let bindings = native_bindings info in
    let fail = diagnostic_helper info bindings in
    let request = named_binding bindings "request_of_line" in
    match request.vb_expr.exp_desc with
    | Texp_function
        ([{fp_arg_label=Optional "number";fp_kind=Tparam_optional_default (at,_);_};
          {fp_arg_label=Optional "at_limit";fp_kind=Tparam_optional_default (full,_);_};
          {fp_arg_label=Nolabel;fp_kind=Tparam_pat input;_}],
         Tfunction_body {exp_desc=Texp_sequence
           ({exp_desc=Texp_ifthenelse (malformed,bad,None);_},
            {exp_desc=Texp_ifthenelse (blank,
              {exp_desc=Texp_construct (_,skip,[]);_},
              Some {exp_desc=Texp_ifthenelse (limit,excess,Some message);_});_});_}) ->
        let line = variable input in
        builtin Predef.path_string input.pat_type;
        (match application ["Stdlib";"not"] malformed with
        | [test] -> check (direct_call (exported utf8 "is_valid") [line] test)
        | _ -> refuse "reader UTF-8 test differs");
        (match application ["Stdlib";"String";"for_all"] blank with
        | [test;source] -> check (called (exported json "is_space") test && references line source)
        | _ -> refuse "reader blank test differs");
        check (skip.cstr_name = "None" && references (variable full) limit);
        diagnostic fail "line %d: input is not UTF-8" [variable at] bad;
        diagnostic fail "input exceeds the 200000 message limit" [] excess;
        decoded_json (bindings,fail,local_invalid info) line (variable at) message
    | _ -> refuse "reader checks are absent or reordered"

  let case tag choice =
    check (Option.is_none choice.c_guard);
    match choice.c_lhs.pat_desc with
    | Tpat_value pattern ->
        let pat = (pattern :> pattern) in
        (match Types.get_desc pat.pat_type with
        | Types.Tconstr (path,[_],_) -> check (Path.same path Predef.path_option)
        | _ -> refuse "reader branch must match an option");
        (match pat.pat_desc with
        | Tpat_construct (_,ctor,args,None) when ctor.cstr_name = tag -> args
        | _ -> refuse "reader branch constructor differs")
    | _ -> refuse "reader result is not a value"

  let option value = match value.exp_desc with
    | Texp_match (test,[empty;present],[],Total) ->
        (match case "None" empty, case "Some" present with
        | [],[bound] -> test, empty.c_rhs, bound, present.c_rhs
        | _ -> refuse "reader pattern arity differs")
    | _ -> refuse "reader option branches differ"

  let continuation identity value = match value.exp_desc with
    | Texp_apply (callee,[(Nolabel, Arg number); (Nolabel, Arg total); (Nolabel, Arg count)])
      when references identity callee -> number,total,count
    | _ -> refuse "reader continuation differs"

  let rec actions value = match value.exp_desc with
    | Texp_sequence (first,tail) -> first :: actions tail
    | _ -> [value]

  let argument names value = match application ("Stdlib" :: names) value with
    | [only] -> only
    | _ -> refuse "reader argument count differs"

  let channel name value = match value.exp_desc with
    | Texp_ident (path,_,_) -> check (standard path name)
    | _ -> refuse "reader channel differs"

  let integer value = match value.exp_desc with
    | Texp_constant (Const_int n) when n >= 0 -> n
    | _ -> refuse "reader expects a nonnegative integer"

  let increment name value = match application ["Stdlib";"+"] value with
    | [current;step] -> check (references name current && integer step = 1)
    | _ -> refuse "reader increment differs"

  let emit_response result output newline flush =
    let encoded = argument ["print_string"] output in
    (match encoded.exp_desc with
    | Texp_apply (encode,[(Nolabel,Arg sorted)]) ->
        check (called (exported json "to_string") encode
               && direct_call (exported json "canonical") [result] sorted)
    | _ -> refuse "reader output encoding differs");
    (match (argument ["print_char"] newline).exp_desc with
    | Texp_constant (Const_char '\n') -> ()
    | _ -> refuse "reader reply delimiter differs");
    channel "stdout" (argument ["flush"] flush)

  let fatal bindings =
    let die = named_binding bindings "die" in
    (match function_parts die with
    | [message],{exp_desc=Texp_sequence (error,exit);_} ->
        check (integer (argument ["exit"] exit) = 2);
        (match application ["Stdlib";"^"] (argument ["prerr_endline"] error) with
        | [{exp_desc=Texp_constant (Const_string ("jlreq: ",_,_));_};reason] ->
            check (references message reason)
        | _ -> refuse "reader diagnostic differs")
    | _ -> refuse "reader error exit differs");
    variable die.vb_pat

  let byte_case choice = match choice.c_lhs.pat_desc with
    | Tpat_value pat -> (pat :> pattern)
    | _ -> refuse "reader byte branch differs"

  let threshold condition = match application ["Stdlib";"="] condition with
    | [source;limit] -> source, integer limit
    | _ -> refuse "reader bound differs"

  let failure die reason choice =
    (match choice.c_rhs.exp_desc with
    | Texp_apply (callee,[(Nolabel,Arg {exp_desc=Texp_constant (Const_string (message,_,_));_})]) ->
        check (references die callee && message = reason)
    | _ -> refuse "reader limit action differs");
    match (byte_case choice).pat_desc, choice.c_guard with
    | Tpat_any, Some test -> threshold test
    | _ -> refuse "reader unguarded failure"

  let record buffer result = match (some result).exp_desc with
    | Texp_tuple [None,contents;None,total] ->
        check (references buffer (argument ["Buffer";"contents"] contents));
        total
    | _ -> refuse "reader record differs"

  let last_record buffer used choice =
    check (Option.is_none choice.c_guard);
    (match choice.c_lhs.pat_desc with
    | Tpat_exception {pat_desc=Tpat_construct (_,ctor,[],None);_} ->
        (match ctor.cstr_tag with
        | Cstr_extension (path,_) -> check (standard path "End_of_file")
        | _ -> refuse "reader exception path differs")
    | _ -> refuse "reader end of file differs");
    match choice.c_rhs.exp_desc with
    | Texp_ifthenelse (empty,{exp_desc=Texp_construct (_,none,[]);_},Some answer) ->
        let size, limit = threshold empty in
        check (references buffer (argument ["Buffer";"length"] size) && limit = 0
               && none.cstr_name = "None" && references used (record buffer answer))
    | _ -> refuse "reader partial line differs"

  let accumulate (buffer,used,loop) choice =
    let byte = variable (byte_case choice) in
    check (Option.is_none choice.c_guard);
    match choice.c_rhs.exp_desc with
    | Texp_sequence (write,{exp_desc=Texp_apply (recur,[(Nolabel,Arg after)]);_}) ->
        (match application ["Stdlib";"Buffer";"add_char"] write with
        | [target;input] -> check (references buffer target && references byte input)
        | _ -> refuse "reader content differs");
        check (references loop recur);
        increment used after
    | _ -> refuse "reader recursion differs"

  let branches die (buffer,used,loop) body = match body.exp_desc with
    | Texp_match (read,[eof;total;end_line;line;append],[],Total) ->
        channel "stdin" (argument ["input_char"] read);
        last_record buffer used eof;
        let count,stream = failure die "input exceeds the 268435456 byte total limit" total in
        check (references used count);
        let delimiter = match (byte_case end_line).pat_desc, end_line.c_guard with
          | Tpat_constant (Const_char ch), None -> Char.code ch
          | _ -> refuse "reader delimiter differs" in
        increment used (record buffer end_line.c_rhs);
        let size,limit = failure die "input message exceeds the 1048576 byte line limit" line in
        check (references buffer (argument ["Buffer";"length"] size));
        accumulate (buffer,used,loop) append;
        Printf.printf "byte-loop\t%d\t%d\t%d\n" stream delimiter limit
    | _ -> refuse "reader byte order differs"

  let framing bindings =
    let read = named_binding bindings "read_record" in
    match function_parts read with
    | [buffer;total],{exp_desc=Texp_sequence (clear,
        {exp_desc=Texp_let (Recursive,[collect],start);_});_} ->
        check (references buffer (argument ["Buffer";"clear"] clear));
        let loop = variable collect.vb_pat in
        (match start.exp_desc, function_parts collect with
        | Texp_apply (callee,[(Nolabel,Arg input)]), ([used],body) ->
            check (references loop callee && references total input);
            branches (fatal bindings) (buffer,used,loop) body
        | _ -> refuse "reader initial byte count differs")
    | _ -> refuse "reader byte buffer differs"

  let deliver loop (number,remaining) (line,consumed) body =
    let call, skip, request, answer = option body in
    (match call.exp_desc with
    | Texp_apply (callee, [(Optional "number",Arg at); (Optional "at_limit",Arg full); (Nolabel,Arg input)])
      when called (exported protocol "request_of_line") callee ->
        check (references number (some at) && references line input);
        (match application ["Stdlib";"="] (some full) with
        | [count;{exp_desc=Texp_constant (Const_int 0);_}] -> check (references remaining count)
        | _ -> refuse "reader limit differs")
    | _ -> refuse "reader executable uses another line source");
    let next,bytes,left = continuation loop skip in
    increment number next;
    check (references consumed bytes && references remaining left);
    (match answer.exp_desc with
    | Texp_let (Nonrecursive,[result],emit) ->
        check (direct_call (exported protocol "answer") [variable request] result.vb_expr);
        let tail = match actions emit with
          | [output;newline;flush;tail] ->
              emit_response (variable result.vb_pat) output newline flush;
              tail
          | _ -> refuse "reader output sequence differs" in
        let next,bytes,decrement = continuation loop tail in
        increment number next;
        check (references consumed bytes);
        (match application ["Stdlib";"-"] decrement with
        | [count;{exp_desc=Texp_constant (Const_int 1);_}] -> check (references remaining count)
        | _ -> refuse "reader count differs")
    | _ -> refuse "reader result is unused")

  let serve bindings service = match service.vb_expr.exp_desc with
    | Texp_function ([_],Tfunction_body {exp_desc=Texp_let (Nonrecursive,[buffer],
          {exp_desc=Texp_let (Recursive,[loop],start);_});_}) ->
        let identity = variable loop.vb_pat in
        (match continuation identity start with
        | {exp_desc=Texp_constant (Const_int 1);_}, {exp_desc=Texp_constant (Const_int 0);_},
          {exp_desc=Texp_constant (Const_int 200000);_} -> ()
        | _ -> refuse "reader initial state differs");
        let parameters, body = function_parts loop in
        let read,done_,record,action = option body in
        (match done_.exp_desc with
        | Texp_construct (_,unit,[]) when unit.cstr_name = "()" -> ()
        | _ -> refuse "reader must stop at end of file");
        (match parameters, read.exp_desc, record.pat_desc with
        | [number;total;remaining], Texp_apply (callee,[(Nolabel,Arg input);(Nolabel,Arg used)]),
          Tpat_tuple [None,line;None,consumed] ->
            check (references (variable (named_binding bindings "read_record").vb_pat) callee
                   && references (variable buffer.vb_pat) input && references total used);
            deliver identity (number,remaining) (variable line,variable consumed) action
        | _ -> refuse "reader input is not the returned record")
    | _ -> refuse "reader loop is absent"

  let entry () =
    let bindings = native_bindings (annotation executable "engines/ocaml/bin/jlreq_ocaml_engine.ml") in
    let die = fatal bindings in
    let service = named_binding bindings "serve" in
    (match List.rev bindings with
    | entry :: _ ->
        (match actions entry.vb_expr with
        | [_;_;_;{exp_desc=Texp_try
            ({exp_desc=Texp_apply (start,[(Nolabel,Arg {exp_desc=Texp_construct (_,unit,[]);_})]);_},syntax :: envelope :: _,[]);_};done_] ->
            check (unit.cstr_name = "()" && references (variable service.vb_pat) start);
            handled die (invalid_uid json) syntax;
            handled die (invalid_uid protocol) envelope;
            channel "stdout" (argument ["flush"] done_)
        | _ -> refuse "reader entry point bypasses serve")
    | [] -> refuse "reader entry point missing");
    serve bindings service;
    bindings

  (** Compare cursor operations with resolved identifiers, including local loops and match binders. *)
  module Grammar = struct
    type form =
      | Name of string
      | Byte of char
      | Bytes of string
      | Any
      | Tag of string * form list
      | Number of int
      | Width
      | Wide of int64
      | Extent of bool option ref
      | Leading of bool option ref
      | Set_member of string * string
      | Set_call of string * string * form list
      | Fold_option of form * form
      | Together of (string * form) list * form
      | External of Uid.t
      | Text of string
      | Get of string
      | Set of string * form
      | Local of string * form list
      | Standard of string list * form list
      | Exposed of Uid.t * form list
      | Profile_call of Uid.t * form * form
      | Primitive of string list
      | Closure of form list * form
      | Function_cases of (form * form) list
      | Options of form * form * form
      | Alias of form * string
      | Patterns of form list
      | Tuple of form list
      | Unpack of form * form * form
      | Record_error of Uid.t
      | Raised_value of Uid.t * form
      | Forward_message of string
      | Parameter_cases of form list * (form * form) list
      | Default_parameter of form * form
      | Update of Path.t * form * string * form
      | Handle of Uid.t * form * form
      | Failure_text of string
      | With_line of Uid.t * form
      | Line_failure of string
      | Line_reason of form
      | Variant of Path.t * string * form
      | Measured_call of string * form * form list
      | Open_model of form
      | Open_construct of form
      | Shaped_call of form * form * form
      | Record_pattern of Path.t * (string * form) list
      | Typed_pattern of Path.t * form
      | Shared_patterns of string * form list
      | Field_failure of string
      | Missing_mark of string
      | Comparison of form * form * bool option ref
      | Page_axes of string * string * bool option ref
      | Label_edge of Path.t * string
      | Default_value of form * form
      | Piped of form * form
      | Stable_sort of form * form
      | Field_title of form * form
      | Indexed_title of string * form
      | Named_closure of (Asttypes.arg_label * form) list * form
      | Named_call of string * (Asttypes.arg_label * form) list
      | Column_limit of form * form * bool option ref
      | Negation of form * bool option ref
      | Recursion of string * form list * form * form
      | Project of Path.t * string * form
      | Output of Path.t * (string * form) list
      | Syntax_error of form list
      | Pair of form * form
      | Branch of form * form * form option
      | Loop of form * form
      | Cases of form * (form * form option * form) list
      | Let of string * form * form
      | Helper of rec_flag * string * form * form
      | Then of form * form

    type context = { datum : Path.t; cursor : Path.t; mutable width : int option }

    let declared_type items name =
      match List.concat_map (fun item -> match item.str_desc with
        | Tstr_type (_,declarations) -> List.filter_map (fun d ->
            if Ident.name d.typ_id = name then Some (Path.Pident d.typ_id) else None) declarations
        | _ -> []) items with
      | [path] -> path
      | _ -> refuse "reader type is absent or ambiguous"

    let type_path info = declared_type (implementation info).str_items

    let result_type path typ = match Types.get_desc typ with
      | Types.Tconstr (actual,_,_) -> check (Path.same path actual)
      | _ -> refuse "unexpected cursor data type"

    let constructor ctx name tag =
      let expected = match name with
        | "Some" | "None" -> Predef.path_option
        | "true" | "false" -> Predef.path_bool
        | "()" -> Predef.path_unit
        | "[]" | "::" -> Predef.path_list
        | _ -> ctx.datum in
      check (tag.cstr_name = name);
      result_type expected tag.cstr_res

    let field ctx env name base label =
      result_type ctx.cursor label.lbl_res;
      check (label.lbl_name = name && references (List.assoc "reader" env) base)

    let rec alternatives (p : pattern) = match p.pat_desc with
      | Tpat_constant (Const_char c) -> String.make 1 c
      | Tpat_or (a,b,None) -> alternatives a ^ alternatives b
      | _ -> refuse "reader byte alternatives differ"

    let rec leaves : type k. k general_pattern -> k general_pattern list = fun p ->
      match p.pat_desc with
      | Tpat_or (a,b,None) -> leaves a @ leaves b
      | _ -> [p]

    let unlabeled = function None,field -> field | _ -> refuse "reader tuple labels differ"

    let comparisons (ordinary,flipped) choice callee =
      check (Option.is_none !choice);
      match callee.exp_desc with
      | Texp_ident (path,_,_) when standard path flipped -> choice := Some true
      | Texp_ident (path,_,_) when standard path ordinary -> choice := Some false
      | _ -> refuse "reader comparison differs"

    let rec bind ctx env expected (p : pattern) = match expected,p.pat_desc with
      | Name key,Tpat_var (id,_,_) -> (key,id) :: env
      | Byte c,Tpat_constant (Const_char actual) when c = actual -> env
      | Text key,Tpat_constant (Const_string (value,_,_)) when key = value -> env
      | Alias (inner,key),Tpat_alias (item,id,_,_,_) -> (key,id) :: bind ctx env inner item
      | Tuple items,Tpat_tuple fields when List.length items = List.length fields ->
          List.fold_left2 (bind ctx) env items (List.map unlabeled fields)
      | Typed_pattern (datum,item),_ -> bind { ctx with datum } env item p
      | Record_pattern (kind,entries),Tpat_record (fields,_) ->
          result_type kind p.pat_type;
          check (List.length fields = List.length entries);
          List.fold_left (fun scope (name,value) ->
            match List.filter (fun (_,label,_) -> label.lbl_name = name) fields with
            | [_,label,item] -> result_type kind label.lbl_res; bind ctx scope value item
            | _ -> refuse "reader record field differs") env entries
      | Patterns choices,_ -> bind_choices ctx env choices (leaves p)
      | Bytes chars,_ when alternatives p = chars -> env
      | Any,Tpat_any -> env
      | Tag (key,fields),Tpat_construct (_,tag,args,None) when List.length fields = List.length args ->
          constructor ctx key tag;
          List.fold_left2 (bind ctx) env fields args
      | _ -> refuse "unexpected reader pattern"

    and bind_choices ctx env choices items =
      check (List.length choices = List.length items);
      List.iter2 (fun wanted found -> check (bind ctx env wanted found == env)) choices items;
      env

    let case_env ctx env head branch =
      match head with
      | Shared_patterns (key,choices) ->
          let items = leaves branch.c_lhs in
          check (List.length items = List.length choices);
          let bound expected item = match item.pat_desc with
            | Tpat_value p ->
                (match bind ctx env expected (p :> pattern) with
                | (name,id) :: rest when name = key && rest == env -> id
                | _ -> refuse "reader or-pattern binding differs")
            | _ -> refuse "reader or-pattern expects a value" in
          (match List.map2 bound choices items with
          | id :: rest when List.for_all (Ident.same id) rest -> (key,id) :: env
          | _ -> refuse "reader or-pattern identifiers differ")
      | Patterns choices ->
          let value p = match p.pat_desc with
            | Tpat_value item -> (item :> pattern)
            | _ -> refuse "reader pattern expects a value" in
          bind_choices ctx env choices (List.map value (leaves branch.c_lhs))
      | _ -> bind ctx env head (byte_case branch)

    let parameters ctx env args params =
      check (List.length args = List.length params);
      List.fold_left2 (fun scope arg param -> match param.fp_arg_label,param.fp_kind with
        | Nolabel,Tparam_pat pat -> bind ctx scope arg pat
        | _ -> refuse "reader parameter differs") env args params

    (** Internal failure messages all become the same syntax error, with no extra computation. *)
    let rec data expr = match expr.exp_desc with
      | Texp_constant _ -> ()
      | Texp_construct (_,_,fields) -> List.iter data fields
      | _ -> refuse "computed reader diagnostic"

    let same env key actual =
      match List.assoc_opt key env with
      | Some id when references id actual -> ()
      | _ -> refuse ("unexpected reader reference to " ^ key)

    let rec read ctx env expected actual =
      let visit = read ctx env in
      let fields items args =
        check (List.length items = List.length args);
        List.iter2 visit items args in
      let optional wanted got = match wanted,got with
        | None,None -> ()
        | Some first,Some second -> visit first second
        | _ -> refuse "reader alternative differs" in
      match expected,actual.exp_desc with
      | Name key,_ -> same env key actual
      | Byte c,Texp_constant (Const_char d) -> check (c = d)
      | Number n,Texp_constant (Const_int m) -> check (n = m)
      | Wide n,Texp_constant (Const_int64 m) -> check (n = m)
      | External uid,_ -> check (called uid actual)
      | Record_error uid,Texp_construct (_,ctor,[]) -> check (Uid.equal uid ctor.cstr_uid)
      | Raised_value (uid,payload),Texp_construct (_,ctor,[arg]) ->
          check (Uid.equal uid ctor.cstr_uid);
          visit payload arg
      | Forward_message key,_ ->
          diagnostic (List.assoc "fail" env) "%s" [List.assoc key env] actual
      | Set_member (key,field),Texp_ident (Path.Pdot (Path.Pident id,name),_,_) ->
          check (name = field && Ident.same id (List.assoc key env))
      | Set_call (key,name,items),Texp_apply (callee,args) ->
          visit (Set_member (key,name)) callee;
          fields items (positional args)
      | Leading choice,Texp_construct (_,tag,[]) ->
          check (Option.is_none !choice && (tag.cstr_name = "true" || tag.cstr_name = "false"));
          constructor ctx tag.cstr_name tag;
          choice := Some (tag.cstr_name = "false")
      | Extent lower,Texp_ident _ ->
          check (Option.is_none !lower);
          let positive = references (List.assoc "positive" env) actual in
          check (positive || references (List.assoc "length" env) actual);
          lower := Some positive
      | Width,Texp_constant (Const_int n) when n >= 0 && Option.is_none ctx.width -> ctx.width <- Some n
      | Text word,Texp_constant (Const_string (found,_,_)) -> check (word = found)
      | Tag (key,items),Texp_construct (_,tag,args) -> constructor ctx key tag; fields items args
      | Get key,Texp_field (base,_,label) -> field ctx env key base label
      | Set (key,item),Texp_setfield (base,_,label,value) -> field ctx env key base label; visit item value
      | Local (key,items),Texp_apply (callee,args) -> same env key callee; fields items (positional args)
      | Piped (input,fn),Texp_apply (partial,[Nolabel,Arg values]) ->
          visit fn partial;
          visit input values
      | Stable_sort (before,input),Texp_apply (partial,[Nolabel,Arg values]) ->
          visit (Standard (["List";"stable_sort"],[before])) partial;
          visit input values
      | Standard (["Hashtbl";"create"],items),Texp_apply ({exp_desc=Texp_ident (path,_,_);_},
          (Optional "random",Arg random) :: args) when resolved path ["Stdlib";"Hashtbl";"create"] ->
          visit (Tag ("None",[])) random;
          fields items (positional args)
      | Standard (names,items),_ -> fields items (application ("Stdlib" :: names) actual)
      | Primitive names,Texp_ident (path,_,_) -> check (resolved path ("Stdlib" :: names))
      | Profile_call (uid,profile,settings),Texp_apply (callee,[(Optional "profile",Arg name);(Nolabel,Arg inputs)])
        when called uid callee ->
          visit (Tag ("Some",[profile])) name;
          visit settings inputs
      | Exposed (uid,items),Texp_apply (callee,args) when called uid callee ->
          fields items (positional args)
      | Fold_option (missing,present),Texp_apply ({exp_desc=Texp_ident (path,_,_);_},
          [(Labelled "none",Arg a);(Labelled "some",Arg b)])
        when resolved path ["Stdlib";"Option";"fold"] ->
          visit missing a; visit present b
      | Options (missing,present,input),Texp_apply ({exp_desc=Texp_ident (path,_,_);_},
          [(Labelled "none",Arg a);(Labelled "some",Arg b);(Nolabel,Arg c)])
        when resolved path ["Stdlib";"Option";"fold"] ->
          visit missing a; visit present b; visit input c
      | Closure (args,body),_ -> function_body ctx env args body actual
      | Parameter_cases (inputs,choices),Texp_function (params,Tfunction_cases {cases;partial=Total;_}) ->
          let scope = parameters ctx env inputs params in
          check (List.length choices = List.length cases);
          List.iter2 (fun (head,body) branch ->
            check (Option.is_none branch.c_guard);
            read ctx (bind ctx scope head branch.c_lhs) body branch.c_rhs) choices cases
      | Function_cases choices,Texp_function ([],Tfunction_cases {cases;partial=Total;_}) ->
          check (List.length choices = List.length cases);
          List.iter2 (fun (head,body) branch ->
            check (Option.is_none branch.c_guard);
            read ctx (bind ctx env head branch.c_lhs) body branch.c_rhs) choices cases
      | Unpack (head,rhs,body),Texp_let (Nonrecursive,[item],tail) ->
          visit rhs item.vb_expr;
          read ctx (bind ctx env head item.vb_pat) body tail
      | Handle (uid,item,handler),Texp_try (body,[{c_guard=None;c_lhs=pat;c_rhs=fallback;_}],[]) ->
          (match pat.pat_desc with
          | Tpat_construct (_,ctor,[{pat_desc=Tpat_any;_}],None) -> check (Uid.equal uid ctor.cstr_uid)
          | _ -> refuse "reader grid exception differs");
          visit item body; visit handler fallback
      | Failure_text message,_ -> diagnostic (List.assoc "fail" env) message [] actual
      | Variant (kind,name,item),Texp_construct (_,tag,[arg]) ->
          check (tag.cstr_name = name);
          result_type kind tag.cstr_res;
          visit item arg
      | Measured_call (key,document,inputs),Texp_apply (callee,(Labelled "document",Arg flag) :: args) ->
          same env key callee;
          visit document flag;
          fields inputs (positional args)
      | Shaped_call (label,value,extra),Texp_apply (callee,[(Nolabel,Arg kind);(Nolabel,Arg text);(Labelled "extra",Arg fields)]) ->
          same env "shaped_text_of_json" callee;
          visit label kind; visit value text; visit extra fields
      | Open_construct body,Texp_struct_item ({str_desc=Tstr_open {open_expr={mod_desc=Tmod_ident (path,_);_};_};_},inner)
        when resolved path ["Jlreq";"Construct"] -> visit body inner
      | Open_model body,Texp_struct_item ({str_desc=Tstr_open {open_expr={mod_desc=Tmod_ident (path,_);_};_};_},inner)
        when resolved path ["Jlreq";"Model"] -> visit body inner
      | Field_failure key,_ -> diagnostic (List.assoc "fail" env) "%s" [List.assoc key env] actual
      | Missing_mark key,_ -> diagnostic (List.assoc "fail" env) "a %s must reference the start of a body cluster"
          [List.assoc key env] actual
      | With_line (uid,item),Texp_try (body,[handler],[]) ->
          visit item body;
          let reason = exception_arg uid handler in
          diagnostic (List.assoc "fail" env) "line %d: %s" [List.assoc "number" env;reason] handler.c_rhs
      | Line_reason reason,Texp_apply (callee,[(Nolabel,Arg {exp_desc=Texp_construct (_,c,[fmt;literal]);_});
                                                (Nolabel,Arg number);(Nolabel,Arg value)])
          when c.cstr_name = "Format" ->
          same env "fail" callee;
          check (constant_string literal = "line %d: %s" && format_text fmt = "line %d: %s");
          visit (Name "number") number;
          visit reason value
      | Line_failure message,_ ->
          diagnostic (List.assoc "fail" env) message [List.assoc "number" env] actual
      | Negation (arg,choice),_ ->
          check (Option.is_none !choice);
          (match actual.exp_desc with
           | Texp_apply ({exp_desc=Texp_ident (path,_,_);_},[Nolabel,Arg inner]) when standard path "not" ->
               visit arg inner; choice := Some false
           | _ -> visit arg actual; choice := Some true)
      | Recursion (key,args,body,result),Texp_let (Recursive,[item],tail) ->
          let local = (key,variable item.vb_pat) :: env in
          function_body ctx local args body item.vb_expr;
          read ctx local result tail
      | Tuple items,Texp_tuple components -> fields items (List.map unlabeled components)
      | Comparison (a,b,choice),Texp_apply (callee,args) ->
          comparisons ("=","<>") choice callee;
          fields [a;b] (positional args)
      | Page_axes (block,inline,choice),Texp_tuple [None,width;None,height] ->
          check (Option.is_none !choice);
          let transposed = references (List.assoc block env) width && references (List.assoc inline env) height in
          let horizontal = references (List.assoc inline env) width && references (List.assoc block env) height in
          check (transposed || horizontal);
          choice := Some horizontal
      | Label_edge (kind,key),Texp_construct (_,tag,[]) ->
          check (tag.cstr_name = key);
          result_type kind tag.cstr_res
      | Default_value (arg,fallback),Texp_apply ({exp_desc=Texp_ident (path,_,_);_},
          [(Nolabel,Arg item);(Labelled "default",Arg initial)]) when resolved path ["Stdlib";"Option";"value"] ->
          visit arg item; visit fallback initial
      | Named_closure (params,expression),Texp_function (actuals,Tfunction_body body) ->
          check (List.length params = List.length actuals);
          let add scope (label,pattern) parameter =
            match parameter.fp_kind with
            | Tparam_pat item when label = parameter.fp_arg_label -> bind ctx scope pattern item
            | Tparam_optional_default (item,start) when label = parameter.fp_arg_label ->
                (match pattern with
                | Default_parameter (name,initial) ->
                    read ctx scope initial start;
                    bind ctx scope name item
                | _ -> refuse "unexpected default value")
            | _ -> refuse "unexpected labeled parameter" in
          read ctx (List.fold_left2 add env params actuals) expression body
      | Named_call (key,items),Texp_apply (callee,args) ->
          same env key callee;
          check (List.length items = List.length args);
          List.iter2 (fun (label,item) -> function
            | actual_label,Arg value when actual_label = label -> visit item value
            | _ -> refuse "unexpected labeled argument") items args
      | Indexed_title (message,ordinal),_ ->
          (match application ["Stdlib";"Printf";"sprintf"] actual with
          | [{exp_desc=Texp_construct (_,ctor,[fmt;literal]);_};arg] when ctor.cstr_name = "Format" ->
              check (constant_string literal = message && format_text fmt = message);
              visit ordinal arg
          | _ -> refuse "reader indexed title differs")
      | Field_title (kind,key),_ ->
          (match application ["Stdlib";"Printf";"sprintf"] actual with
          | [{exp_desc=Texp_construct (_,ctor,[fmt;literal]);_};a;b] when ctor.cstr_name = "Format" ->
              check (constant_string literal = "%s's %s" && format_text fmt = "%s's %s");
              visit kind a; visit key b
          | _ -> refuse "reader page field format differs")
      | Column_limit (a,b,choice),Texp_apply (callee,args) ->
          comparisons ("<","<=") choice callee;
          fields [a;b] (positional args)
      | Project (owner,name,source),Texp_field (record,_,label) ->
          check (label.lbl_name = name);
          result_type owner label.lbl_res;
          visit source record
      | Update (kind,base,name,item),Texp_record {fields=items;extended_expression=Some source;_} ->
          result_type kind actual.exp_type;
          visit base source;
          (match List.filter_map (function
            | label,Overridden (_,value) -> Some (label.lbl_name,value)
            | _,Kept _ -> None) (Array.to_list items) with
          | [field,value] when field = name -> visit item value
          | _ -> refuse "record update changes other fields")
      | Output (owner,entries),Texp_record {fields=items;extended_expression=None;_} ->
          result_type owner actual.exp_type;
          check (Array.length items = List.length entries);
          List.iter (fun (name,item) -> visit item (record_value name items)) entries
      | Syntax_error items,Texp_apply (callee,(Nolabel,Arg fmt) :: args) ->
          same env "fail" callee;
          data fmt;
          fields items (positional args)
      | Pair (a,b),Texp_tuple [None,x;None,y] -> visit a x; visit b y
      | Branch (p,a,b),Texp_ifthenelse (test,yes,no) -> visit p test; visit a yes; optional b no
      | Loop (test,action),Texp_while (condition,body) -> visit test condition; visit action body
      | Then (first,second),Texp_sequence (x,y) -> visit first x; visit second y
      | Cases (test,choices),Texp_match (scrutinee,branches,[],Total) ->
          visit test scrutinee;
          check (List.length choices = List.length branches);
          List.iter2 (read_case ctx env) choices branches
      | Together (bindings,body),_ ->
          let local,tail = document_bindings ctx env bindings actual in
          read ctx local body tail
      | Let (key,init,body),Texp_let (Nonrecursive,[item],tail) ->
          visit init item.vb_expr;
          read ctx ((key,variable item.vb_pat) :: env) body tail
      | Helper (kind,key,rhs,body),Texp_let (flag,[item],tail) when flag = kind ->
          let local = (key,variable item.vb_pat) :: env in
          function_body ctx (if flag = Recursive then local else env) [Tag ("()",[])] rhs item.vb_expr;
          read ctx local body tail
      | _ -> refuse (Printf.sprintf "unexpected cursor expression on line %d" actual.exp_loc.Location.loc_start.Lexing.pos_lnum)

    and read_case ctx env (head,guard,result) branch =
      let local = case_env ctx env head branch in
      (match guard,branch.c_guard with
      | None,None -> ()
      | Some expected,Some actual -> read ctx local expected actual
      | _ -> refuse "reader branch guard differs");
      read ctx local result branch.c_rhs

    and function_body ctx env args expected expression = match expression.exp_desc with
      | Texp_function (params,Tfunction_body body) ->
          read ctx (parameters ctx env args params) expected body
      | _ -> refuse "missing reader function"

    (** Verify simultaneous definitions in the outer scope and use their identities in the body. *)
    and document_bindings ctx env fields item =
      match item.exp_desc with
      | Texp_let (Nonrecursive,defs,body) when List.length fields = List.length defs ->
          let bind (key,expected) def =
            read ctx env expected def.vb_expr;
            key,variable def.vb_pat in
          List.map2 bind fields defs @ env,body
      | _ -> refuse "reader document bindings differ"

    let reader = Name "reader"
    let at = Get "at"
    let text = Get "text"
    let unit = Tag ("()",[])
    let truth = Tag ("true",[])
    let falsehood = Tag ("false",[])
    let some x = Tag ("Some",[x])
    let none = Tag ("None",[])
    let empty = Tag ("[]",[])
    let peek = Local ("peek",[reader])
    let advance = Local ("advance",[reader])
    let space = Local ("skip_space",[reader])
    let expect c = Local ("expect",[reader;Byte c])
    let step = Local ("step",[unit])
    let binary op left right = Standard ([op],[left;right])
    let eq = binary "="
    let less = binary "<"
    let plus = binary "+"
    let subtract = binary "-"
    let both = binary "&&"
    let range x lo hi = both (binary ">=" x lo) (binary "<=" x hi)
    let case pat result = pat,None,result
    let guard pat test result = pat,Some test,result
    let choose p yes no = Branch (p,yes,Some no)
    let when_ p body = Branch (p,body,None)
    let string_length x = Standard (["String";"length"],[x])
    let substring start width = Standard (["String";"sub"],[text;start;width])
    let ( >> ) x y = Then (x,y)
    let read_number =
      let start = Name "start" and stop = Name "stop" in
      let digits = Local ("read_digits",[reader]) in
      let sign = Cases (peek,[case (some (Bytes "-+")) advance;case Any unit]) in
      let power = Cases (peek,[case (some (Bytes "eE")) (advance >> (sign >> digits));case Any unit]) in
      let whole = both (eq at stop) (binary "<=" (subtract stop start) Width) in
      let parse = Standard (["Int64";"of_string_opt"],[substring start (subtract stop start)]) in
      let result = Cases (Name "integer",
        [case (some (Name "value")) (Tag ("Int",[Name "value"]));
         case none (Set ("outside",truth) >> Tag ("Null",[]))]) in
      Let ("start",at,
        when_ (eq peek (some (Byte '-'))) advance >>
        (choose (eq peek (some (Byte '0'))) advance digits >>
          Let ("stop",at,when_ (eq peek (some (Byte '.'))) (advance >> digits) >>
            (power >> Let ("integer",choose whole parse none,result)))))

    let primitive_readers =
      let character = Name "character" and found = Name "found" in
      let word = Name "word" and width = Name "width" in
      let fits = binary "<=" (plus at width) (string_length text) in
      let equal = Standard (["String";"equal"],[substring at width;word]) in
      let digit = range character (Byte '0') (Byte '9') in
      ["peek",["reader"],choose (less at (string_length text))
          (some (Standard (["String";"get"],[text;at]))) none;
       "advance",["reader"],Set ("at",plus at (Number 1));
       "skip_space",["reader"],Loop (Cases (peek,
          [case (some character) (Local ("is_space",[character]));case none falsehood]),advance);
       "expect",["reader";"character"],Cases (peek,
          [guard (some found) (eq found character) advance;
           case (some found) (Syntax_error [at;character;found]);case none (Syntax_error [at;character])]);
       "literal",["reader";"word";"value"],Let ("width",string_length word,
          choose (both fits equal) (Set ("at",plus at width) >> Name "value") (Syntax_error [at]));
       "read_digits",["reader"],Let ("start",at,
          Loop (Cases (peek,[guard (some character) digit truth;case Any falsehood]),advance) >>
          when_ (eq at (Name "start")) (Syntax_error []));
       "read_number",["reader"],read_number]

    let value =
      let depth = Name "depth" in
      let descend name = Local (name,[reader;subtract depth (Number 1)]) in
      let literal word v = Local ("literal",[reader;Text word;v]) in
      space >> Cases (peek,
        [case none (Syntax_error [at]);
         guard (some (Bytes "{[")) (eq depth (Number 0)) (Syntax_error []);
         case (some (Byte '{')) (descend "read_object");
         case (some (Byte '[')) (descend "read_array");
         case (some (Byte '"')) (Tag ("String",[Local ("read_string",[reader])]));
         case (some (Byte 't')) (literal "true" (Tag ("Bool",[truth])));
         case (some (Byte 'f')) (literal "false" (Tag ("Bool",[falsehood])));
         case (some (Byte 'n')) (literal "null" (Tag ("Null",[])));
         case (some (Bytes "-0123456789")) (Local ("read_number",[reader]));
         case (some (Name "other")) (Syntax_error [at;Name "other"])])

    let child = Local ("read_value",[reader;Name "depth"])
    let stored = Standard (["!"],[Name "items"])
    let push v = binary ":=" (Name "items") (Tag ("::",[v;stored]))

    let field_value tail =
      let names = Name "names" and name = Name "key" in
      let duplicate = choose (Standard (["Hashtbl";"mem"],[names;name])) (Set ("repeated",truth))
        (Standard (["Hashtbl";"add"],[names;name;unit])) in
      space >> Let ("key",Local ("read_string",[reader]),
        duplicate >> (space >> (expect ':' >> Let ("value",child,push (Pair (name,Name "value")) >> tail))))

    let collection key opening closing member =
      let finish = Cases (peek,
        [case (some (Byte ',')) (advance >> step);case (some (Byte closing)) advance;
         case (some (Name "other")) (Syntax_error [at;Name "other"]);case none (Syntax_error [at])]) in
      let result = Tag (key,[Standard (["List";"rev"],[stored])]) in
      let loop = Helper (Recursive,"step",member (space >> finish),step >> result) in
      let populated = if key = "Object" then Let ("names",Standard (["Hashtbl";"create"],[Number 8]),loop)
                      else loop in
      expect opening >> (space >> choose (eq peek (some (Byte closing)))
        (advance >> Tag (key,[empty])) (Let ("items",Standard (["ref"],[empty]),populated)))

    let value_readers =
      let args = ["reader";"depth"] in
      ["read_value",args,value;
       "read_array",args,collection "Array" '[' ']' (fun tail -> push child >> tail);
       "read_object",args,collection "Object" '{' '}' field_value]

    let char_code x = Standard (["Char";"code"],[x])
    let shift_left x n = binary "lsl" x (Number n)
    let union = binary "lor"
    let buffer = Name "buffer"
    let append c = Standard (["Buffer";"add_char"],[buffer;c])

    let hex_unit =
      let value = Name "value" and c = Name "character" in
      let ordinal ch = char_code (Byte ch) in
      let within a b = range value (ordinal a) (ordinal b) in
      let delta first = subtract value (ordinal first) in
      let letter first = plus (delta first) (Number 10) in
      let error = Syntax_error [at] in
      let decode = choose (within '0' '9') (delta '0')
        (choose (within 'a' 'f') (letter 'a') (choose (within 'A' 'F') (letter 'A') error)) in
      let digit = Cases (peek,[case (some c) (advance >> Let ("value",char_code c,decode));case none error]) in
      let shift key n = shift_left (Name key) n in
      let bits = union (union (union (shift "a" 12) (shift "b" 8)) (shift "c" 4)) (Name "d") in
      let components = List.fold_right (fun key tail -> Let (key,Local ("digit",[unit]),tail)) ["a";"b";"c";"d"] bits in
      Helper (Nonrecursive,"digit",digit,components)

    (** Preserve the UTF-8 prefixes, shifts and continuation masks of a decoded scalar. *)
    let encode_scalar =
      let code = Name "code" in
      let emit x = append (Standard (["Char";"chr"],[x])) in
      let shift n = if n = 0 then code else binary "lsr" code (Number n) in
      let head prefix n = emit (union (Number prefix) (shift n)) in
      let tail n = emit (union (Number 0x80) (binary "land" (shift n) (Number 0x3f))) in
      let last = tail 0 in
      let two = head 0xc0 6 >> last in
      let three = head 0xe0 12 >> (tail 6 >> last) in
      let four = head 0xf0 18 >> (tail 12 >> (tail 6 >> last)) in
      choose (less code (Number 0x80)) (emit code)
        (choose (less code (Number 0x800)) two (choose (less code (Number 0x10000)) three four))

    let unicode =
      let first = Name "first" and second = Name "second" in
      let emit code = Local ("add_scalar",[buffer;code]) in
      let hex = Local ("hex4",[reader]) in
      let high = range first (Number 0xd800) (Number 0xdbff) in
      let low = range first (Number 0xdc00) (Number 0xdfff) in
      let wrong = binary "||" (less second (Number 0xdc00)) (binary ">" second (Number 0xdfff)) in
      let top = shift_left (subtract first (Number 0xd800)) 10 in
      let code = plus (plus (Number 0x10000) top) (subtract second (Number 0xdc00)) in
      let error = Syntax_error [at;first] in
      let pair = expect '\\' >> (expect 'u' >> Let ("second",hex,when_ wrong error >> emit code)) in
      Let ("first",hex,choose high pair (choose low error (emit first)))

    let string_body =
      let c = Name "character" and error = Syntax_error [at] in
      let short = ['"','"';'\\','\\';'/','/';'b','\b';'f','\012';'n','\n';'r','\r';'t','\t'] in
      let escapes = List.map (fun (label,result) -> case (Byte label) (append (Byte result))) short in
      let escaped = Cases (c,escapes @ [case (Byte 'u') unicode;case (Name "other") (Syntax_error [at;Name "other"])]) in
      let slash = advance >> Cases (peek,[case none error;case (some c) (advance >> (escaped >> step))]) in
      let plain = when_ (less (char_code c) (Number 0x20)) error >> (append c >> (advance >> step)) in
      let done_ = advance >> Standard (["Buffer";"contents"],[buffer]) in
      let item = Cases (peek,[case none error;case (some (Byte '"')) done_;
                             case (some (Byte '\\')) slash;case (some c) plain]) in
      expect '"' >> Let ("buffer",Standard (["Buffer";"create"],[Number 32]),Helper (Recursive,"step",item,step))

    let string_readers =
      ["hex4",["reader"],hex_unit;
       "add_scalar",["buffer";"code"],encode_scalar;
       "read_string",["reader"],string_body]

    let bindings_for definitions names =
      List.map (fun key -> key,variable (named_binding definitions key).vb_pat) names

    let inspect ctx env definitions key expression =
      try read ctx env expression (named_binding definitions key).vb_expr
      with Failure why -> refuse (key ^ ": " ^ why)

    (** The writer escapes individual UTF-8 bytes and sorts each object before printing. *)
    let compact_output ctx definitions =
      let env = bindings_for definitions ["write_string";"write";"canonical"] in
      let verify = inspect ctx env definitions in
      let character = Standard (["Buffer";"add_char"],[buffer;Name "character"]) in
      let byte c = Standard (["Buffer";"add_char"],[buffer;Byte c]) in
      let put value = Standard (["Buffer";"add_string"],[buffer;value]) in
      let c = Name "character" and text = Name "text" and value = Name "value" in
      let escapes =
        List.map (fun (input,bytes) -> case (Byte input) (put (Text bytes)))
          ['"',"\\\"";'\\',"\\\\";'\b',"\\b";'\012',"\\f";'\n',"\\n";'\r',"\\r";'\t',"\\t"] in
      let control = guard c (less (char_code c) (Number 32)) (put (Indexed_title ("\\u%04x",char_code c))) in
      let quote = Closure ([c],Cases (c,escapes @ [control;case c character])) in
      let loop = Standard (["String";"iter"],[quote;text]) in
      verify "write_string" (Closure ([buffer;text],byte '"' >> (loop >> byte '"')));
      let number = Name "number" and key = Name "key" and item = Name "item" in
      let fields = Name "fields" and items = Name "items" and index = Name "index" in
      let write item = Local ("write",[buffer;item]) and quoted text = Local ("write_string",[buffer;text]) in
      let container left right sequence pattern emit =
        let before = when_ (binary ">" index (Number 0)) (byte ',') in
        let step = Closure ([index;pattern],before >> emit) in
        byte left >> (Standard (["List";"iteri"],[step;sequence]) >> byte right) in
      let array = container '[' ']' items item (write item) in
      let member = quoted key >> (byte ':' >> write item) in
      let object_ = container '{' '}' fields (Tuple [key;item]) member in
      let outputs =
        [case (Tag ("Null",[])) (put (Text "null"));
         case (Tag ("Bool",[truth])) (put (Text "true"));
         case (Tag ("Bool",[falsehood])) (put (Text "false"));
         case (Tag ("Int",[number])) (put (Standard (["Int64";"to_string"],[number])));
         case (Tag ("String",[text])) (quoted text);
         case (Tag ("Array",[items])) array;
         case (Tag ("Object",[fields])) object_] in
      verify "write" (Closure ([buffer;value],Cases (value,outputs)));
      verify "to_string" (Closure ([value],Let ("buffer",Standard (["Buffer";"create"],[Number 256]),
        write value >> Standard (["Buffer";"contents"],[buffer]))));
      let left = Name "left" and right = Name "right" in
      let compare = Closure ([Tuple [left;Any];Tuple [right;Any]],Standard (["String";"compare"],[left;right])) in
      let visit = Closure ([Tuple [key;value]],Pair (key,Local ("canonical",[value]))) in
      let sorted = Standard (["List";"sort"],[compare;Standard (["List";"map"],[visit;fields])]) in
      let children = Standard (["List";"map"],[Name "canonical";items]) in
      let leaf name = let term = Tag (name,[value]) in term,term in
      verify "canonical" (Function_cases
        [Tag ("Object",[fields]),Tag ("Object",[sorted]);
         Tag ("Array",[items]),Tag ("Array",[children]);
         Tag ("Null",[]),Tag ("Null",[]);
         leaf "Bool";leaf "Int";leaf "String"])

    (** Connect each projected header field to the decoded object in the JSON module. *)
    let members ctx bindings =
      let env = bindings_for bindings ["member";"string_value"] in
      let verify = inspect ctx env bindings in
      let value = Name "value" and fields = Name "fields" and key = Name "name" in
      let payload name item = Tag (name,[item]) in
      let missing selected =
        let skip tag = if tag = "Null" then Tag (tag,[]) else payload tag Any in
        Patterns (List.map skip (List.filter ((<>) selected) ["Null";"Bool";"Int";"String";"Array";"Object"])) in
      List.iter (fun (fn,kind) ->
        verify fn (Function_cases [payload kind value,some value;missing kind,none]))
        ["string_value","String";"array_value","Array";"object_value","Object";"integer_value","Int"];
      verify "is_null" (Function_cases [Tag ("Null",[]),truth;missing "Null",falsehood]);
      verify "of_int" (Closure ([value],payload "Int" (Standard (["Int64";"of_int"],[value]))));
      let access fn args operation fallback =
        verify fn (Closure (args,Cases (value,
          [case (payload "Object" fields) operation;case (missing "Object") fallback]))) in
      access "member" [key;value] (Standard (["List";"assoc_opt"],[key;fields])) none;
      access "has" [key;value] (Standard (["List";"mem_assoc"],[key;fields])) falsehood;
      access "names" [value] (Standard (["List";"map"],[Primitive ["fst"];fields])) empty;
      verify "member_string" (Closure ([key;value],
        Standard (["Option";"bind"],[Local ("member",[key;value]);Name "string_value"])))

    (** Resolve the ordered sets and the body index against the standard functors and key comparisons. *)
    let ordered_set items name =
      let family = if name = "By_id" || name = "States" then "Map" else "Set" in
      let projected item = match item.mod_desc with
        | Tmod_constraint (inner,_,Tmodtype_implicit,_) -> inner.mod_desc
        | form -> form in
      let matches = List.filter_map (fun item -> match item.str_desc with
        | Tstr_module {mb_id=Some id;mb_expr={mod_desc=Tmod_apply (fn,element,_);_};_}
          when Ident.name id = name ->
            (match projected fn with
             | Tmod_ident (path,_) when resolved path ["Stdlib";family;"Make"] -> Some (id,projected element)
             | _ -> refuse "reader set functor differs")
        | _ -> None) items in
      match name,matches with
      | ("Keys" | "Block_ids" | "By_id"),[id,Tmod_ident (path,_)] when resolved path ["Stdlib";"String"] -> id
      | "Source_offsets",[id,Tmod_ident (path,_)] when resolved path ["Stdlib";"Int64"] -> id
      | "Leaf_set",[id,Tmod_ident (path,_)] when resolved path ["Stdlib";"Int"] -> id
      | ("Marks" | "Pending" | "Agenda" | "States"),[id,Tmod_structure {str_items=[{str_desc=Tstr_type (_,[_]);_};
          {str_desc=Tstr_value (Nonrecursive,[comparison]);_}];_}] ->
          check (Ident.name (variable comparison.vb_pat) = "compare");
          (match comparison.vb_expr.exp_desc with
           | Texp_ident (path,_,_) when standard path "compare" -> id
           | _ -> refuse "reader mark comparison differs")
      | _ -> refuse ("reader set differs for " ^ name)

    let expected_bindings info =
      let modules = List.filter_map (fun item -> match item.str_desc with
        | Tstr_module {mb_id=Some id;mb_expr={mod_desc=Tmod_structure body;_};_}
          when Ident.name id = "Expected" -> Some body
        | _ -> None) (implementation info).str_items in
      match modules with
      | [body] ->
          let errors = List.filter_map (fun item -> match item.str_desc with
            | Tstr_exception {tyexn_constructor=ext;_} when Ident.name ext.ext_id = "Bad_record" ->
                Some ext.ext_type.Types.ext_uid
            | _ -> None) body.str_items in
          let bindings = List.concat_map (fun item -> match item.str_desc with
            | Tstr_value (Nonrecursive,bindings) -> bindings
            | _ -> []) body.str_items in
          let sets = List.map (fun name -> name,ordered_set body.str_items name) ["Keys";"Marks";"Pending"] in
          (match errors with [bad] -> bindings,bad,sets,declared_type body.str_items "part" | _ -> refuse "reader record exception differs")
      | _ -> refuse "reader expected response module differs"

    let member key args = Exposed (exported json key,args)
    let nonempty value = binary ">" (string_length value) (Number 0)

    (** Rules form a nonempty array of distinct nonempty strings. *)
    let labels ctx definitions =
      let env = bindings_for definitions ["string";"text"] in
      let verify = inspect ctx env definitions in
      let value = Name "value" and test = Name "check" and name = Name "name" in
      verify "string" (Closure ([test;value],Options (falsehood,test,member "string_value" [value])));
      verify "text" (Local ("string",[Closure ([name],nonempty name)]));
      let entries = Name "labels" in
      let length item = Standard (["List";"length"],[item]) in
      let unique = Standard (["List";"sort_uniq"],[Primitive ["compare"];entries]) in
      let present = some (Alias (Tag ("::",[Any;Any]),"labels")) in
      let valid = both (Standard (["List";"for_all"],[Name "text";entries]))
                       (eq (length unique) (length entries)) in
      verify "rules" (Closure ([value],Cases (member "array_value" [value],
        [case present valid;case Any falsehood])))

let entries items tail = List.fold_right (fun item rest -> Tag ("::",[item;rest])) items tail
    let named name value = Pair (Text name,value)
    let schema fields = entries (List.map (fun (name,value) -> named name value) fields) empty
    let closed fields args = Local ("record",schema fields :: args)
    let permitted names = Local ("choice",[entries (List.map (fun s -> Text s) names) empty])
    let offsets op = Local ("offsets",[Primitive [op]])

    (** Resolve the member lookup and the integer alternatives before checking a record. *)
    let record_readers verify =
      let fields = Name "fields" and values = Name "values" and json_value = Name "json" in
      let key = Name "key" and test = Name "check" and value = Name "value" in
      let count xs = Standard (["List";"length"],[xs]) in
      let find = Standard (["List";"assoc_opt"],[key;values]) in
      let each = Closure ([Tuple [key;test]],Options (falsehood,test,find)) in
      let checked = both (eq (count fields) (count values)) (Standard (["List";"for_all"],[each;fields])) in
      verify "record" (Closure ([fields;json_value],Cases (member "object_value" [json_value],
        [case none falsehood;case (some values) checked])));
      verify "items" (Closure ([test;value],Options (falsehood,Standard (["List";"for_all"],[test]),
        member "array_value" [value])));
      let names = Name "names" and name = Name "name" in
      verify "choice" (Closure ([names],Local ("string",[Closure ([name],Standard (["List";"mem"],[name;names]))])));
      let first = Name "first" and last = Name "last" and start = Name "start" and stop = Name "stop" in
      let integers = Pair (member "integer_value" [first],member "integer_value" [last]) in
      let bounds = both (binary ">=" start (Wide 0L)) (Local ("check",[start;stop])) in
      let pair = Cases (integers,[case (Tuple [some start;some stop]) bounds;case Any falsehood]) in
      verify "offsets" (Closure ([test;value],Cases (member "array_value" [value],
        [case (some (entries [first;last] empty)) pair;case Any falsehood])));
      verify "number" (Closure ([test;value],Options (falsehood,test,member "integer_value" [value])));
      let n = Name "n" and low = Name "low" and str = Name "str" in
      verify "ordinal" (Local ("number",[Closure ([n],binary ">=" n (Wide 0L))]));
      let symbol = Exposed (exported utf8 "single_scalar",[str]) in
      verify "scalar" (Local ("string",[Closure ([str],Standard (["Option";"is_some"],[symbol]))]));
      verify "units" (Closure ([low],Local ("number",[Closure ([n],range n low (Wide 2147483647L))])));
      List.iter (fun (name,minimum) -> verify name (Local ("units",[Wide minimum])))
        ["signed",-2147483648L;"length",0L;"positive",1L]

(** Match the shared placement and use the same mark lookup for the range and symbol. *)
    let recorded_placements verify =
      let ordinal = Name "ordinal" and signed = Name "signed" and positive = Name "positive" in
      let value = Name "value" and placement = Name "placement" in
      verify "size" (closed ["inline",positive;"block",positive] []);
      verify "placement" (schema
        ["inline",signed;"block",signed;"advance",Name "length";"size",Name "size";
         "writing_mode",permitted ["horizontal-tb";"vertical-rl"];
         "transform",permitted ["identity";"rotate-clockwise";"tate-chu-yoko"]]);
      let origin name = closed [name,ordinal] [value] in
      verify "origin" (Closure ([value],binary "||" (origin "cluster") (origin "construct")));
      let frame = permitted ["full-em";"proportional";"half-em"] in
      let cluster = [named "origin" (Name "origin");named "range" (offsets "<");named "frame" frame] in
      verify "cluster" (Local ("record",[entries cluster placement]));
      let mark = Name "mark" and span = Name "span" and symbol = Name "symbol" in
      let selected = Cases (member "member" [Text "symbol";value],
        [guard (some mark) (member "is_null" [mark]) (Pair (offsets "<",External (exported json "is_null")));
         case Any (Pair (offsets "=",Name "scalar"))]) in
      let extra = [named "construct" ordinal;named "symbol" symbol;named "range" span] in
      verify "attachment" (Closure ([value],Unpack (Tuple [span;symbol],selected,
        Local ("record",[entries extra placement;value]))))

    (** Retain the resolved inline extent predicate for substitution into the line theorem. *)
    let paragraph ctx definitions =
      let bindings = ["record";"string";"text";"items";"choice";"offsets";"number";"ordinal";"scalar";
                      "units";"signed";"length";"positive";"size";"placement";"origin";"cluster";
                      "attachment";"trim";"line";"diagnostic"] in
      let verify = inspect ctx (bindings_for definitions bindings) definitions in
      record_readers verify;
      recorded_placements verify;
      let value = Name "value" and length = Name "length" and signed = Name "signed" in
      let label = Name "text" and field = Name "field" and refusal = Name "refusal" in
      let items name = Local ("items",[Name name]) in
      verify "trim" (closed ["cluster",Name "ordinal";"amount",length;
        "side",permitted ["before";"after"];"rule",label] []);
      let lower = ref None in
      verify "line" (closed
        ["range",offsets "<";"inline_origin",signed;"block_origin",signed;
         "inline_extent",Extent lower;"block_extent",length;"clusters",items "cluster";
         "attachments",items "attachment";"trims",items "trim"] []);
      let optional = binary "||" (member "is_null" [field]) (Local ("offsets",[Primitive ["<"];field])) in
      verify "diagnostic" (closed
        ["code",label;"severity",permitted ["info";"warning";"error"];
         "range",Closure ([field],optional);"jlreq",label] []);
      let reason = closed ["code",permitted ["input.break-inside-construct"];"range",offsets "<="] [] in
      let first = Name "first" and last = Name "last" and zero = Wide 0L in
      let whole = Closure ([first;last],both (eq first zero) (binary ">=" last zero)) in
      let limit = closed ["code",permitted ["compose.construct-limit";"compose.tab-stop-limit";"compose.transition-limit"];
                          "range",Local ("offsets",[whole])] [] in
      let accepted = closed ["lines",items "line";"diagnostics",items "diagnostic"] [value] in
      let failed name = closed ["refusal",name] [value] in
      verify "paragraph" (Closure ([value],Let ("refusal",reason,Let ("limited",limit,
        binary "||" (failed refusal) (binary "||" (failed (Name "limited")) accepted)))));
      match !lower with Some positive -> positive | None -> refuse "missing line width"

    (** Follow the recursive list consumer down the suffix it actually receives. *)
    let column_partition bad =
      let n = Name "n" and previous = Name "previous" and cursor = Name "cursor" in
      let rest = Name "rest" and item = Name "item" and index = Name "index" in
      let a = Name "a" and b = Name "b" and pos = Name "at" and tail = Name "tail" in
      let row = Name "row" and remaining = Name "remaining" in
      let cell = Tag ("::",[row;remaining]) and stop = Standard (["raise"],[Record_error bad]) in
      let address = both (eq (Local ("raw",[row;Text "page"])) n)
                         (eq (Local ("raw",[row;Text "column"])) index) in
      let advance = Local ("consume",[Standard (["Int64";"succ"],[pos]);remaining]) in
      let take = choose (eq pos b) tail (Cases (tail,
        [case empty stop;case cell (Local ("require",[address]) >> advance)])) in
      let ordered = both (binary ">" index previous) (both (eq a cursor) (less a b)) in
      let state = Tuple [index;b;Local ("consume",[a;rest])] in
      let consume = Recursion ("consume",[pos;tail],take,state) in
      Closure ([n;Tuple [previous;cursor;rest];item],Local ("count",[item;Number 2]) >>
        Unpack (Tuple [a;b],Local ("pair",[item;Text "lines"]),
          Let ("index",Local ("raw",[item;Text "index"]),Local ("require",[ordered]) >> consume)))

    (** A label requires an occupied column and retains both signed page coordinates. *)
    let page_partition comparison =
      let index = Name "index" and n = Name "n" and previous = Name "previous" in
      let cursor = Name "cursor" and rest = Name "rest" and leaf = Name "leaf" in
      let labels = Name "labels" and side = Name "side" and key = Name "key" in
      let columns = Local ("values",[leaf;Text "columns"]) in
      let keys = entries [Text "running_head";Text "page_number"] empty in
      let lookup = Closure ([key],member "member" [key;leaf]) in
      let collect = Standard (["List";"filter_map"],[lookup;keys]) in
      let count = plus (Number 3) (Standard (["List";"length"],[labels])) in
      let no_labels = Standard (["List";"is_empty"],[labels]) in
      let available = Negation (Standard (["List";"is_empty"],[columns]),comparison) in
      let printed = Local ("require",[binary "||" no_labels available]) in
      let mode = permitted ["horizontal-tb";"vertical-rl"] and signed = Name "signed" in
      let label = closed ["text",Name "text";"size",Name "size";"writing_mode",mode;
                          "x",signed;"y",signed] [] in
      let valid = Local ("require",[Standard (["List";"for_all"],[Name "valid";labels])]) in
      let number = eq (Local ("raw",[leaf;Text "number"])) n in
      let spread = eq index (Standard (["Int64";"div"],[n;Wide 2L])) in
      let known = binary "||" (eq side (Text "left")) (eq side (Text "right")) in
      let order = both number (both spread (both known (binary "<>" side previous))) in
      let start = Tuple [Wide (-1L);cursor;rest] and pos = Name "pos" and remaining = Name "remaining" in
      let folded = Standard (["List";"fold_left"],[Local ("column",[n]);start;columns]) in
      let state = Tuple [Standard (["Int64";"succ"],[n]);side;pos;remaining] in
      let finish = Unpack (Tuple [Any;pos;remaining],folded,state) in
      let after = Let ("side",Local ("name",[leaf;Text "side"]),Local ("require",[order]) >> finish) in
      let checks = Local ("count",[leaf;count]) >> (printed >> Let ("valid",label,valid >> after)) in
      Closure ([index;Tuple [n;previous;cursor;rest];leaf],Let ("labels",collect,checks))

    (** Start with no previous side and require exhaustion of the complete row list. *)
    let read_partition ctx definitions bad =
      let names = ["require";"count";"field";"get";"values";"name";"pair";"raw";
                   "record";"text";"size";"choice";"signed"] in
      let verify = inspect ctx (bindings_for definitions names) definitions in
      let obj = Name "obj" and key = Name "key" in
      let integer = member "integer_value" [Local ("field",[obj;key])] in
      verify "raw" (Closure ([obj;key],Local ("get",[integer])));
      let label = ref None and index = Name "index" and state = Name "state" in
      let group = Name "group" and pages = Name "pages" in
      let correct = eq (Local ("raw",[group;Text "index"])) index in
      let nonempty = Local ("require",[both correct (binary "<>" pages empty)]) in
      let folded = Standard (["List";"fold_left"],[Local ("page",[index]);state;pages]) in
      let advance = Pair (Standard (["Int64";"succ"],[index]),folded) in
      let spread = Closure ([Tuple [index;state];group],Local ("count",[group;Number 2]) >>
        Let ("pages",Local ("values",[group;Text "pages"]),nonempty >> advance)) in
      let rows = Name "rows" and spreads = Name "spreads" and rest = Name "rest" in
      let initial = Pair (Wide 0L,Tuple [Wide 1L;Text "";Wide 0L;rows]) in
      let consume = Standard (["List";"fold_left"],[Name "spread";initial;spreads]) in
      let finish = Unpack (Tuple [Any;Tuple [Any;Any;Any;rest]],consume,Local ("require",[eq rest empty])) in
      verify "partition" (Closure ([spreads;rows],Let ("column",column_partition bad,
        Let ("page",page_partition label,Let ("spread",spread,finish)))));
      match !label with Some reversed -> reversed | None -> refuse "missing label check"

    (** Read a sequence without losing the order of the checks that can raise Bad_record. *)
    let before ctx env test item =
      match item.exp_desc with
      | Texp_sequence (first,next) -> read ctx env test first; next
      | _ -> refuse "reader document sequence differs"

    (** The two address components are independent and only the first fragment may have a caption. *)
    let object_helpers ctx env definitions =
      let verify = inspect ctx env definitions in
      let anchor = Name "mark" and size = Name "size" in
      verify "mark" (closed ["block_id",Name "text";"offset",Name "ordinal"] []);
      let choices = permitted ["after-reference";"column-foot";"next-column";"inline-start";"inline-end"] in
      verify "picture" (closed ["anchor",anchor;"size",size;"placement",choices] []);
      let zero = Wide 0L and other = Name "other" and item = Name "item" in
      let nullable value = member "is_null" [value] in
      let second = Closure ([Any;other],binary ">=" other zero) in
      let pair = Local ("offsets",[second;item]) in
      verify "continuation" (Closure ([item],binary "||" (nullable item) pair));
      let leading = ref None and more = Name "more" and last = Name "last" in
      let yes = Tag ("Bool",[truth]) and no = Tag ("Bool",[falsehood]) in
      let v = Name "v" and flag = Name "flag" in
      let test = Closure ([v],binary "||" (eq v yes) (eq v no)) in
      let a = Name "a" and b = Name "b" in
      let first = Closure ([a;b],both (less a b) (eq (binary ">" a zero) more)) in
      let rule state expected =
        let optional = binary "||" (Standard (["not"],[state])) (eq v expected) in
        Closure ([v],both (Local ("flag",[v])) optional) in
      let address = Name "continuation" in
      let fields = ["anchor",anchor;"size",size;"previous",address;"next",address;
                    "rows",Local ("offsets",[first]);"caption",rule more no;"header",flag;
                    "leading_rule",Standard (["="],[Tag ("Bool",[Leading leading])]);
                    "trailing_rule",rule last yes] in
      let missing key = nullable (Local ("field",[item;Text key])) in
      let body = Let ("more",Standard (["not"],[missing "previous"]),
        Let ("last",missing "next",closed fields [item])) in
      verify "fragment" (Closure ([item],Let ("flag",test,body)));
      match !leading with Some reversed -> reversed | None -> refuse "missing table rule"

    let note_field record key = Local ("field",[record;Text key])
    let note_raw record key = Local ("raw",[record;Text key])
    let note_sum x y = Standard (["Int64";"add"],[x;y])
    let note_null value = member "is_null" [value]
    let note_steps = List.fold_right ( >> )
    let note_lets = List.fold_right (fun (key,value) body -> Let (key,value,body))
    let note_all = List.fold_right both
    let note_require test = Local ("require",[test])
    let note_count value size = Local ("count",[value;size])
    let note_fresh key set = Standard (["not"],[Set_call ("Keys","mem",[key;set])])

    (** A vertical separator fits after the line, while a horizontal separator fits above it. *)
    let note_helpers ctx env definitions part =
      let verify = inspect ctx env definitions in
      let side = Name "side" and row = Name "row" and data = Name "data" and rule = Name "rule" in
      let length = Name "length" and positive = Name "positive" in
      let shape = closed ["x",length;"y",length;"length",positive;"thickness",positive] [rule] in
      let x = note_raw rule "x" and y = note_raw rule "y" and width = note_raw rule "thickness" in
      let edge = note_sum (note_raw row "x") (note_raw data "block_extent") in
      let vertical = both (binary ">=" x edge) (binary "<=" (note_sum x width) (Wide 2147483647L)) in
      let horizontal = binary "<=" (note_sum y width) (note_raw row "y") in
      verify "separator" (Closure ([side;row;data;rule],both shape (choose side vertical horizontal)));
      let p = Name "part" in
      verify "closed_part" (Fold_option (truth,Closure ([p],note_null (Project (part,"after",p)))))

    (** A body row records every cluster start, preserves the margin and closes the endnote. *)
    let body_row =
      let key = Name "key" and set = Name "set" and cluster = Name "cluster" in
      let ids = Name "ids" and margin = Name "margin" and ending = Name "ending" in
      let valid = note_all [Local ("elsewhere",[margin]);Local ("closed_part",[ending])]
                    (note_fresh key ids) in
      let range = Local ("pair",[cluster;Text "range"]) in
      let mark = Pair (key,Standard (["fst"],[range])) in
      let add = Closure ([set;cluster],Set_call ("Marks","add",[mark;set])) in
      let clusters = Local ("values",[Name "data";Text "clusters"]) in
      let marks = Standard (["List";"fold_left"],[Name "add";Name "marks";clusters]) in
      let body = Set_call ("Keys","add",[key;Name "body"]) in
      note_steps [note_count (Name "row") (plus (Number 6) (Name "extra"));note_require valid]
        (let clear = Closure ([set;cluster],Set_call ("Pending","remove",[Pair (Name "page",mark);set])) in
         let remaining = Standard (["List";"fold_left"],[Name "clear";Name "pending";clusters]) in
         note_lets ["add",add;"clear",clear] (Tuple [marks;body;ids;margin;none;Name "parallel";remaining]))

    (** A change of page or column requires both links and the first separator. *)
    let margin_note part separator =
      let p = Name "p" and side = Name "side" and rule = Name "rule" in
      let row = Name "row" and data = Name "data" in
      let same = Standard (["Bool";"equal"],[Project (part,"side",p);side]) in
      let axis = Options (truth,Closure ([p],same),Name "margin") in
      let extent = Local ("positive",[note_field data "block_extent"]) in
      let edge = note_sum (note_raw row "x") (note_raw data "block_extent") in
      let bound = both extent (binary "<=" edge (Wide 2147483647L)) in
      let test = Local ("separator",[side;row;data;rule]) in
      let required = choose (Negation (Name "moved",separator)) test (note_null rule) in
      Let ("rule",note_field (Name "note") "rule",
        note_steps [note_require axis;when_ side (note_require bound)] (note_require required))

    (** Continue the same anchor and range or start a fresh identifier at a recorded mark. *)
    let note_link part =
      let p = Name "p" and key = Name "key" and prior = Name "prior" and anchor = Name "anchor" in
      let first = Name "first" and before = Name "before" and moved = Name "moved" in
      let prior_field name = Project (part,name,p) in
      let same = Standard (["String";"equal"],[prior_field "key";key]) in
      let address at = choose moved at (Tag ("Null",[])) in
      let next = note_all [eq (prior_field "anchor") anchor;eq (prior_field "last") first;
                           eq (prior_field "after") (address (Name "here"))]
                 (eq before (address (prior_field "at"))) in
      let used set = Set_call ("Keys","mem",[key;Name set]) in
      let fresh = Standard (["not"],[binary "||" (used "body") (used "ids")]) in
      let start = note_all [Local ("closed_part",[prior]);eq first (Wide 0L);note_null before] fresh in
      let page = Name "page" and pending = Name "pending" in
      let known = Set_call ("Marks","mem",[anchor;Name "marks"]) in
      let parity = eq (Standard (["Int64";"rem"],[page;Wide 2L])) (Wide 0L) in
      let facing = note_require (both (Name "band") parity) in
      let due = Pair (note_sum page (Wide 1L),anchor) in
      let defer = facing >> Set_call ("Pending","add",[due;pending]) in
      Cases (prior,[guard (some p) same (note_require next >> pending);
                    case Any (note_require start >> choose known pending defer)])

    (** Store the new part in exactly one pending channel after validating its links. *)
    let note_row part separator =
      let note = Name "note" and target = Name "target" and ending = Name "ending" in
      let key = Name "key" and last = Name "last" and margin = Name "margin" in
      let endnote = Name "is_endnote" and piece = Name "piece" and after = Name "after" in
      let count = note_count (Name "row") (plus (Number 7) (Name "extra")) in
      let band = Name "band" and separate = binary "||" endnote (Name "band") in
      let fields = note_count note (choose separate (Number 3) (Number 4)) in
      let link value = Local ("continuation",[value]) in
      let valid = note_all [Local ("mark",[target]);link (Name "before")] (link after) in
      let anchor = Pair (Local ("name",[target;Text "block_id"]),note_raw target "offset") in
      let width = both (eq (Name "width") (Number 1)) (Local ("elsewhere",[margin])) in
      let depth = Local ("positive",[note_field (Name "data") "block_extent"]) in
      let measured = note_require (both (eq (Name "width") (Number 1)) depth) in
      let extent = choose band measured (choose endnote (note_require width) (margin_note part separator)) in
      let output = Output (part,["key",key;"anchor",Name "anchor";"last",last;"at",Name "here";
                                 "after",after;"side",Name "side"]) in
      let ids = Set_call ("Keys","add",[key;Name "ids"]) in
      let result = Tuple [Name "marks";Name "body";ids;choose separate margin piece;choose endnote piece ending;
                          choose band piece (Name "parallel");Name "remaining"] in
      let close = extent >> note_lets ["remaining",note_link part;"piece",some output] result in
      let connected = note_require valid >> Let ("anchor",anchor,close) in
      let range = Local ("pair",[Name "data";Text "range"]) in
      let positions = Unpack (Tuple [Name "first";last],range,connected) in
      let addresses = Together (["before",note_field note "previous";"after",note_field note "next"],positions) in
      note_steps [count;fields] (Let ("target",note_field note "anchor",addresses))

    (** Every optional field counted in the row is present with a positive length. *)
    let text_row part separator =
      let field = Name "field_name" and value = Name "value" and row = Name "row" in
      let valid = note_require (Local ("positive",[value])) >> Number 1 in
      let optional = Closure ([field],Cases (member "member" [field;row],
        [case (some value) valid;case none (Number 0)])) in
      let size name = Local ("optional_length",[Text name]) in
      let p = Name "p" and endnote = Name "is_endnote" and side = Name "side" in
      let different = binary "<>" (Project (part,"at",p)) (Name "here") in
      let earlier = ["optional_length",optional;"width",size "measure";
                     "extra",plus (Name "width") (size "interlinear_before");
                     "elsewhere",Fold_option (truth,Closure ([p],different))] in
      let has name = member "has" [Text name;row] in
      let parallel = ["is_endnote",has "endnote";"side",has "sidenote"] in
      let band = Name "band" in
      let setup = ["band",has "parallel_note";"page",note_raw row "page"] in
      let available = note_require (binary "||" band (Local ("elsewhere",[Name "parallel"]))) in
      let kind = choose endnote (Text "endnote") (choose side (Text "sidenote") (Text "footnote")) in
      let prior = choose band (Name "parallel") (choose endnote (Name "ending") (Name "margin")) in
      let parts = ["prior",prior;"moved",Local ("elsewhere",[Name "prior"]);
                   "kind",choose band (Text "parallel_note") kind] in
      let branches = [case none body_row;case (some (Name "note")) (note_row part separator)] in
      let result = Cases (member "member" [Name "kind";row],branches) in
      note_lets earlier (Together (parallel,note_lets setup (available >> note_lets parts result)))

    (** An object row returns the input state without adding a body mark or consuming a note. *)
    let object_rows ctx definitions sets part =
      let separator = ref None in
      let env = sets @ bindings_for definitions ["mark";"fragment";"picture";"size";"ordinal";"choice";
        "offsets";"continuation";"record";"field";"name";"text";"length";"count";"require";"line";
        "separator";"closed_part";"raw";"positive";"pair";"values"] in
      note_helpers ctx env definitions part;
      let reversed = object_helpers ctx env definitions in
      let state = Tuple (List.map (fun key -> Name key) ["marks";"body";"ids";"margin";"ending";"parallel";"pending"]) in
      let row = Name "row" and key = Name "key" and require test = Local ("require",[test]) in
      let field item = Local ("field",[row;Text item]) in
      let address = Tag ("Array",[entries [field "page";field "column"] empty]) in
      let identifier = Local ("name",[row;Text "block_id"]) in
      let length name = Local ("length",[field name]) in
      let valid = both (nonempty key) (both (length "x") (length "y")) in
      let objects = Pair (member "member" [Text "table";row],member "member" [Text "illustration";row]) in
      let branch check value =
        Local ("count",[row;Number 6]) >> (require (Local (check,[Name value])) >> Name "state") in
      match (named_binding definitions "record_row").vb_expr.exp_desc with
      | Texp_function (params,Tfunction_body body) ->
          let local = parameters ctx env [Alias (state,"state");row] params in
          let local,tail = document_bindings ctx local ["key",identifier] body in
          let local,tail = document_bindings ctx local ["here",address] tail in
          (match (before ctx local (require valid) tail).exp_desc with
           | Texp_match (input,[table;picture;text],[],Total) ->
               read ctx local objects input;
               read_case ctx local (case (Tuple [some (Name "table");Any]) (branch "fragment" "table")) table;
               read_case ctx local (case (Tuple [Any;some (Name "image")]) (branch "picture" "image")) picture;
               let local = case_env ctx local (Tuple [none;none]) text in
               check (Option.is_none text.c_guard);
               let local,line = document_bindings ctx local ["data",field "line"] text.c_rhs in
               let rest = before ctx local (require (Local ("line",[Name "data"]))) line in
               read ctx local (text_row part separator) rest;
               (match !separator with
                | Some first -> reversed,not first
                | None -> refuse "missing note separator")
           | _ -> refuse "reader object alternatives differ")
      | _ -> refuse "reader row fold differs"

    (** The same rows must reach the spread check and the complete object fold. *)
    let row_fold rows =
      let margin = Name "margin" and ending = Name "ending" in
      let init = Tuple [Set_member ("Marks","empty");Set_member ("Keys","empty");
                        Set_member ("Keys","empty");none;none;none;Set_member ("Pending","empty")] in
      let fold = Standard (["List";"fold_left"],[Name "record_row";init;rows]) in
      let closed value = Local ("closed_part",[value]) in
      let parallel = Name "parallel" and pending = Name "pending" in
      let done_ = note_all [closed margin;closed ending;closed parallel] (Set_call ("Pending","is_empty",[pending])) in
      Unpack (Tuple [Any;Any;Any;margin;ending;parallel;pending],fold,done_)

    (** Bind the record fields and extract the equality used to select an empty spread list. *)
    let continuous_rows ctx env value branch =
      let grid = Name "grid" and rows = Name "rows" and spreads = Name "spreads" in
      let field key = Local ("field",[value;Text key]) and items key = Local ("values",[value;Text key]) in
      let record key predicate = closed ["block_id",Name "text";key,Name predicate] [] in
      let first = before ctx env (Local ("count",[value;Number 4])) branch in
      let local,rest = document_bindings ctx env ["grid",field "grid";"rows",items "lines"] first in
      let local,rest = document_bindings ctx local ["spreads",items "spreads"] rest in
      let local,rest = document_bindings ctx local ["message",record "diagnostic" "diagnostic"] rest in
      let require test = Local ("require",[test]) in
      let valid = both (Local ("matches_grid",[grid;rows])) (Local ("items",[Name "message";field "diagnostics"])) in
      match (before ctx local (require valid) rest).exp_desc with
      | Texp_ifthenelse (condition,yes,Some no) ->
          let test = ref None and length = Name "positive" in
          let lines = Standard (["List";"for_all"],[record "line" "line";rows]) in
          read ctx local (member "is_null" [grid]) condition;
          read ctx local (both (Comparison (spreads,empty,test)) lines) yes;
          let size = closed ["width",length;"height",length;"line_extent",length] [grid] in
          let pages = before ctx local (require size) no in
          read ctx local (row_fold rows) (before ctx local (Local ("partition",[spreads;rows])) pages);
          (match !test with Some inverted -> inverted | None -> refuse "missing spread check")
      | _ -> refuse "reader continuous result differs"

    (** Match the raised exception to the handler on the document response path. *)
    let refusal_dispatch ctx env definitions bad =
      let binding = named_binding definitions "document" in
      match binding.vb_expr.exp_desc with
      | Texp_function (params,Tfunction_body {exp_desc=Texp_try
          ({exp_desc=Texp_match (input,[present;missing],[],Total);_},
           [{c_guard=None;c_lhs={pat_desc=Tpat_construct (_,ctor,[],None);_};c_rhs=handler;_}],[]);_})
        when Uid.equal ctor.cstr_uid bad ->
          let value = Name "value" and refused = Name "refused" in
          let local = parameters ctx env [Name "matches_grid";value] params in
          read ctx local (member "member" [Text "refusal";value]) input;
          let response = Local ("count",[value;Number 1]) >> Local ("refusal",[refused]) in
          read_case ctx local (case (some refused) response) present;
          let absent = case_env ctx local none missing in
          check (Option.is_none missing.c_guard);
          read ctx local falsehood handler;
          continuous_rows ctx absent value missing.c_rhs
      | _ -> refuse "reader refusal dispatch differs"

    (** Follow both integer projections and the typed record accessors used on every error path. *)
    let refusal_access verify bad =
      let obj = Name "obj" and key = Name "key" and value = Name "value" and total = Name "total" in
      let condition = Name "condition" and stop = Standard (["raise"],[Record_error bad]) in
      let get field = Local ("get",[field]) in
      let require test = Local ("require",[test]) in
      verify "require" (Closure ([condition],when_ (Standard (["not"],[condition])) stop));
      verify "get" (Function_cases [some value,value;none,stop]);
      verify "field" (Closure ([obj;key],get (member "member" [key;obj])));
      verify "values" (Closure ([obj;key],get (member "array_value" [Local ("field",[obj;key])])));
      verify "name" (Closure ([obj;key],get (member "member_string" [key;obj])));
      let keys = Standard (["List";"length"],[member "names" [obj]]) in
      verify "count" (Closure ([obj;total],require (eq keys total)));
      let a = Name "a" and b = Name "b" and integer n = get (member "integer_value" [n]) in
      verify "pair" (Closure ([obj;key],Cases (Local ("values",[obj;key]),
        [case (entries [a;b] empty) (Pair (integer a,integer b));case Any stop])))

    (** Preserve the code groups and both offset tests, including an empty heading. *)
    let document_refusal ctx definitions bad sets =
      let env = sets @ bindings_for definitions
        ["text";"require";"get";"field";"values";"name";"count";"pair";"refusal";
         "record";"diagnostic";"line";"items";"positive";"partition";"record_row";"closed_part"] in
      let verify = inspect ctx env definitions in
      let spread_check = refusal_dispatch ctx env definitions bad in
      refusal_access verify bad;
      let item = Name "item" and first = Name "first" and last = Name "last" in
      let compare_start = ref None and zero = Wide 0L in
      let set names = Patterns (List.map (fun key -> Text key) names) in
      let passage = set ["layout.footnote-does-not-fit";"layout.sidenote-does-not-fit";"layout.line-does-not-fit"] in
      let object_code = set ["layout.table-does-not-fit";"layout.illustration-does-not-fit";"layout.label-does-not-fit"] in
      let heading = both (Comparison (first,zero,compare_start)) (binary ">=" last zero) in
      let limits = Cases (Local ("name",[item;Text "code"]),
        [case (Text "input.break-inside-construct") (binary "<=" first last);
         case (set ["compose.transition-limit";"compose.construct-limit";"compose.tab-stop-limit";"layout.heading-does-not-fit"]) heading;
         case passage (less first last);
         case object_code (both (eq first zero) (eq last zero));
         case Any falsehood]) in
      let label = Local ("text",[Local ("field",[item;Text "block_id"])]) in
      let endpoints = Unpack (Tuple [first;last],Local ("pair",[item;Text "range"]),
                               Local ("require",[binary ">=" first zero]) >> limits) in
      verify "refusal" (Closure ([item],Local ("count",[item;Number 3]) >>
        (Local ("require",[label]) >> endpoints)));
      match !compare_start with Some reversed -> reversed,spread_check | None -> refuse "missing heading comparison"

    let suite definitions name args =
      match (named_binding definitions name).vb_pat.pat_desc with
      | Tpat_var (_,_,uid) -> Exposed (uid,args)
      | _ -> refuse "reader suite function differs"

    let grid_check info definitions column =
      let body = Name "body" and grid = Name "grid" and rows = Name "rows" in
      let actual = Name "actual" and page = Name "page" and layout = Name "layout" in
      let row = Name "row" and canonical value = member "canonical" [value] in
      let columns = Project (type_path info "page_grid","columns",layout) in
      let index = suite definitions "raw" [row;Text "column"] in
      let limit = Standard (["Int64";"of_int"],[columns]) in
      let fits = Closure ([layout;row],Column_limit (index,limit,column)) in
      let all = Standard (["List";"for_all"],[Local ("fits",[layout]);rows]) in
      let agreement = both (eq (canonical grid) (canonical actual))
                           (Options (truth,Closure ([layout],all),page)) in
      let compare_grid = Unpack (Tuple [Any;actual;page],Local ("page_geometry",[body]),
                                  Let ("fits",fits,agreement)) in
      Closure ([grid;rows],choose (member "has" [Text "page";body])
               (Handle (local_invalid info,compare_grid,truth)) (member "is_null" [grid]))

    let string_equal a b = Standard (["String";"equal"],[a;b])
    let reject_unless test message =
      when_ (Standard (["not"],[test])) (Failure_text message)

    let page_module name =
      "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__" ^ name ^ ".cmt"

    let size_path =
      let root = Path.Pident (Ident.create_persistent "Jlreq") in
      Path.Pdot (Path.Pdot (root,"Model"),"size")

    let object_keys kind value fields =
      Local ("closed",[Text kind;value;entries (List.map (fun key -> Text key) fields) empty])

    let page_failure test message = when_ test (Failure_text message)

    (** Check the exact exceptions that the page reader maps to a field diagnostic. *)
    let page_errors ctx info definitions =
      let fail = diagnostic_helper info definitions in
      let expected = [local_invalid info;invalid_uid (page_module "Normalize");invalid_uid (page_module "Style")] in
      let caught (p : pattern) = match p.pat_desc with
        | Tpat_construct (_,ctor,[{pat_desc=Tpat_any;_}],None) -> ctor.cstr_uid
        | _ -> refuse "reader page exception differs" in
      let member = named_binding definitions "measured_field" in
      match function_parts member with
      | [reason;test],{exp_desc=Texp_try (body,[{c_lhs=pat;c_guard=None;c_rhs=failure;_}],[]);_} ->
          check (List.equal Uid.equal expected (List.map caught (leaves pat)));
          read ctx ["test",test] (Local ("test",[unit])) body;
          diagnostic fail "%s" [reason] failure
      | _ -> refuse "reader page diagnostic differs"

    (** Resolve the field lookup, closed object and signed narrowing used before page arithmetic. *)
    let page_scalars verify =
      let value = Name "value" and key = Name "name" and kind = Name "what" in
      let found = Name "found" and accepted = Name "accepted" in
      let args = [kind;value;key] in
      let invalid = Syntax_error [kind;key] in
      let known = Standard (["List";"mem"],[key;accepted]) in
      let check_name = Closure ([key],when_ (Standard (["not"],[known])) invalid) in
      verify "closed" (Closure ([kind;value;accepted],Standard (["List";"iter"],[check_name;member "names" [value]])));
      verify "object_field" (Closure (args,Cases (member "member" [key;value],
        [guard (some found) (member "is_null" [found]) invalid;case found found])));
      verify "required" (Closure (args,Cases (Local ("object_field",args),
        [case (some found) found;case none invalid])));
      let number = Name "number" and native = Name "native" in
      let narrowed = Exposed (exported (page_module "Num") "clamp_i32",[number]) in
      let matches = Standard (["Int64";"equal"],[Standard (["Int64";"of_int"],[native]);number]) in
      let success = Let ("native",narrowed,when_ (Standard (["not"],[matches])) (Syntax_error [kind;number]) >> native) in
      verify "integer" (Closure ([kind;value],Cases (member "integer_value" [value],
        [case (some number) success;case none (Syntax_error [kind])])));
      let required = Local ("required",args) in
      verify "integer_field" (Closure (args,Local ("integer",[Field_title (kind,key);required])));
      let lower = when_ (less number (Number 0)) (Syntax_error [kind;number]) in
      verify "non_negative" (Closure ([kind;value],Let ("number",Local ("integer",[kind;value]),lower >> number)));
      verify "string_field" (Closure (args,Cases (member "string_value" [required],
        [case (some found) found;case none invalid])));
      let items = Name "items" in
      let array = Cases (member "array_value" [found],[case (some items) items;case none invalid]) in
      verify "optional_array" (Closure (args,Cases (Local ("object_field",args),
        [case none empty;case (some found) array])));
      let length name = name,Local ("integer_field",[kind;value;Text name]) in
      let size = Output (size_path,List.map length ["inline";"block"]) in
      let keys = entries [Text "inline";Text "block"] empty in
      let validate = Local ("closed",[binary "^" kind (Text " size");value;keys]) in
      verify "size_of_json" (Closure ([kind;value],validate >> size))

    (** Compose the two wide products with a single interior gap count before narrowing. *)
    let page_span =
      let body = Name "body" and count = Name "count" and gap = Name "gap" in
      let wide op args = Standard (["Int64";op],args) in
      let nonpositive n = binary "<=" n (Number 0) in
      let invalid = binary "||" (nonpositive body) (binary "||" (nonpositive count) (less gap (Number 0))) in
      let size = Name "size" and n = Name "n" in
      let product = Closure ([size;n],wide "mul" [wide "of_int" [size];wide "of_int" [n]]) in
      let multiply a b = Local ("product",[a;b]) in
      let sum = wide "add" [multiply body count;multiply gap (subtract count (Number 1))] in
      let total = Name "total" in
      let overflow = binary ">" (wide "compare" [total;Wide 2147483647L]) (Number 0) in
      let result = page_failure overflow "page dimension exceeds i32" >> wide "to_int" [total] in
      Closure ([body;count;gap],page_failure invalid "invalid page dimension" >>
        Let ("product",product,Let ("total",sum,result)))

    (** Check physical page insertion separately for each list of label exceptions. *)
    let label_pages =
      let name = Name "name" and value = Name "value" and v = Name "v" in
      let n = Name "n" and seen = Name "seen" in
      let set fn = Set_call ("Leaf_set",fn,[n;seen]) in
      let duplicate = binary "||" (binary "<=" n (Number 0)) (set "mem") in
      let insert = page_failure duplicate "invalid page number" >> set "add" in
      let add = Closure ([seen;v],Let ("n",Local ("integer",[name;v]),insert)) in
      let pages = Local ("optional_array",[Text "labels";value;name]) in
      let collect = Standard (["List";"fold_left"],[Name "add";Set_member ("Leaf_set","empty");pages]) in
      Closure ([name],Let ("add",add,collect))

    let label_size =
      let result = Name "result" and data = Name "data" in
      let small key = binary "<=" (Project (size_path,key,result)) (Number 0) in
      let invalid = binary "||" (small "inline") (small "block") in
      let checked = page_failure invalid "invalid label size" >> result in
      Closure ([data],Let ("result",Local ("size_of_json",[Text "label";data]),checked))

    let label_title =
      let item = Name "item" and text = Name "text" in
      let title key label = Local (key,[Text "running head";item;Text label]) in
      let valid = page_failure (string_equal text (Text "")) "empty running head" in
      let result = Pair (text,Local ("size",[title "required" "size"])) in
      Closure ([item],object_keys "running head" item ["text";"size"] >>
        Let ("text",title "string_field" "text",valid >> result))

    let label_positions edge =
      let item = Name "item" in
      let position key value = case (some (Text key)) (Label_edge (edge,value)) in
      let options = [position "top-outer" "Top_outer";position "top-center" "Top_center";
                     position "bottom-outer" "Bottom_outer";position "bottom-center" "Bottom_center";
                     position "fore-edge" "Fore_edge";case Any (Failure_text "unknown label position")] in
      Closure ([item],Cases (member "string_value" [item],options))

    let label_settings edge =
      let read key parse = Local ("read",[Text key;parse]) in
      let position key fallback = Default_value (read key (Name "edge"),Label_edge (edge,fallback)) in
      let n = Name "n" and v = Name "v" in
      let gap = Closure ([v],Let ("n",Local ("integer",[Text "gap";v]),
        page_failure (less n (Number 0)) "negative gap" >> n)) in
      let flag b = eq v (Tag ("Bool",[b])) in
      let inset = Closure ([v],choose (flag truth) truth (choose (flag falsehood) falsehood (Failure_text "invalid inset"))) in
      let mode key first second message =
        let selected name = some (some (Text name)) in
        Cases (read key (External (exported json "string_value")),
          [case (selected first) truth;case (Patterns [none;selected second]) falsehood;
           case Any (Failure_text message)]) in
      ["edge",label_positions edge;
       "head_position",position "head_position" "Top_outer";
       "number_position",position "number_position" "Bottom_outer";
       "clearance",read "gap" gap;"label_inset",read "inset" inset;
       "narrow_pair",mode "pair_spacing" "one-and-half" "double" "invalid pair spacing";
       "allow_adjacent",mode "number_clearance" "overlap" "adjacent" "invalid number clearance"]

    (** Verify the required running head, defaults and destination of each exception set. *)
    let copy_reader info =
      let value = Name "value" and name = Name "name" and parse = Name "parse" in
      let field = Local ("object_field",[Text "labels";value;name]) in
      let read = Closure ([name;parse],Standard (["Option";"map"],[parse;field])) in
      let head key = key,Local ("read",[Text key;Name "title"]) in
      let opt fn key = Standard (["Option";fn],[Name key]) in
      let absent = both (opt "is_none" "odd_head")
        (binary "||" (opt "is_some" "even_head") (opt "is_none" "page_number")) in
      let keys = ["odd_head";"even_head";"page_number";"head_position";"number_position";"gap";"inset";
                  "pair_spacing";"number_clearance";"omit_heads_on";"omit_numbers_on";"bottom_center_numbers_on"] in
      let items = ["odd_head";"even_head";"page_number";"head_position";"number_position";"clearance";
                   "label_inset";"narrow_pair";"allow_adjacent"] in
      let exceptions key field = key,Local ("leaves",[Text field]) in
      let exceptions = [exceptions "hidden_heads" "omit_heads_on";exceptions "hidden_numbers" "omit_numbers_on";
                        exceptions "centered_numbers" "bottom_center_numbers_on"] in
      let output = Output (type_path info "page_copy",List.map (fun key -> key,Name key) items @ exceptions) in
      let result = page_failure absent "missing running head" >>
                   note_lets (label_settings (type_path info "label_edge")) output in
      let number = Local ("read",[Text "page_number";Name "size"]) in
      let titles = Together ([head "odd_head";head "even_head"],Let ("page_number",number,result)) in
      let readers = ["leaves",label_pages;"size",label_size;"title",label_title;"read",read] in
      Closure ([value],object_keys "labels" value keys >> note_lets readers titles)

    (** Resolve the area constructor against its declared type and recover the two summands. *)
    let band_width =
      let extent = Name "measure" and gap = Name "gap" in
      let band = Tag ("Parallel_area",[Any;Any;extent;Any;Any;gap;Any]) in
      Function_cases [none,Number 0;some band,plus extent gap]

    (** Read the optional lengths with the same absent and explicit zero cases as the layout. *)
    let band_settings =
      let item = Name "item" and vertical = Name "vertical" and cell = Name "note_cell" in
      let key = Name "key" and default = Name "default" and v = Name "v" in
      let field name = Local ("object_field",[Text "parallel_area";item;name]) in
      let gap = Closure ([key;default],Cases (field key,
        [case none default;case (some v) (Local ("non_negative",[key;v]))])) in
      let read key fallback = Local ("gap",[Text key;fallback]) in
      let selected = Standard (["Option";"map"],[External (exported json "string_value");field (Text "adjustment")]) in
      let choice = Cases (selected,
        [case (Patterns [none;some (some (Text "page"))]) falsehood;
         guard (some (some (Text "spread"))) vertical truth;
         case Any (Failure_text "parallel adjustment")]) in
      let count name = Local ("integer_field",[Text "parallel_area";item;Text name]) in
      ["note_cell",count "em";"count",count "characters_per_line";
       "note_measure",Local ("grid_span",[cell;Name "count";Number 0]);"gap",gap;
       "within_note",read "line_gap" (binary "/" (plus cell (Number 1)) (Number 2));
       "between_notes",read "note_gap" (Name "within_note");
       "body_gap",read "clearance" (binary "*" (Number 2) (Name "em"));"by_spread",choice]

    let band_reader =
      let vertical = Name "vertical" and em = Name "em" and across = Name "across" and item = Name "item" in
      let keys = ["edge";"em";"characters_per_line";"line_gap";"note_gap";"clearance";"adjustment"] in
      let side = Local ("string_field",[Text "parallel_area";item;Text "edge"]) in
      let edges v a b = Tuple [v;Patterns [Text a;Text b]] in
      let allowed = Patterns [edges truth "head" "foot";edges falsehood "right" "fore-edge"] in
      let check_edge = Cases (Pair (vertical,Name "band_edge"),
        [case allowed unit;case Any (Failure_text "parallel edge")]) in
      let total = plus (plus across (Name "note_measure")) (Name "body_gap") in
      let overflow = binary "||" (binary ">=" (Name "note_cell") em) (binary ">" total (Number 2147483647)) in
      let fields = ["band_edge";"note_cell";"note_measure";"within_note";"between_notes";"body_gap";"by_spread"] in
      let result = Tag ("Parallel_area",List.map (fun key -> Name key) fields) in
      let checked = page_failure overflow "parallel size" >> result in
      Closure ([vertical;em;across;item],object_keys "parallel_area" item keys >>
        Let ("band_edge",side,check_edge >> note_lets band_settings checked))

    let page_field reason expression =
      Local ("measured_field",[reason;Closure ([unit],expression)])

    (** A page must be a closed object before any of its six scalar fields is read. *)
    let page_object =
      let page = Name "page" in
      let keys = ["em";"characters_per_line";"lines_per_column";"columns";"line_gap";"column_gap";
                  "parallel_area";"orphan_minimum_lines";"widow_minimum_lines";"labels"] in
      let required = Local ("required",[Text "document";Name "body";Text "page"]) in
      let invalid = Standard (["Option";"is_none"],[member "object_value" [page]]) in
      page_field (Text "invalid page") (Let ("page",required,
        page_failure invalid "expected a page" >> (object_keys "page" page keys >> page)))

    let page_readers =
      let page = Name "page" and name = Name "name" and minimum = Name "minimum" in
      let value = Name "value" and n = Name "n" in
      let checked = page_field (binary "^" (Text "invalid page ") name) in
      let scalar = Local ("integer_field",[Text "page";page;name]) in
      let field = Closure ([minimum;name],checked (Let ("value",scalar,
        page_failure (less value minimum) "invalid page field" >> value))) in
      let option key = Local ("object_field",[Text "page";page;key]) in
      let outside = binary "||" (less n (Number 1)) (binary ">" n (Number 65535)) in
      let present = Let ("n",Local ("integer",[name;value]),page_failure outside "invalid line minimum" >> n) in
      let limit = Closure ([name],checked (Cases (option name,[case none (Number 1);case (some value) present]))) in
      let mode = Local ("string_field",[Text "document";Name "body";Text "writing_mode"]) in
      let band = page_field (Text "invalid parallel note area") (Let ("vertical",string_equal mode (Text "vertical-rl"),
        Standard (["Option";"map"],[Local ("parallel_area",[Name "vertical";Name "em";Name "across"]);
          option (Text "parallel_area")]))) in
      let inline = plus (Name "across") (Local ("band_extent",[Name "band"])) in
      let labels = page_field (Text "invalid page labels") (Standard (["Option";"map"],
        [Name "page_copy";option (Text "labels")])) in
      let count key low = Local ("field",[Number low;Text key]) in
      let span cell count gap = Local ("grid_span",[Name cell;Name count;gap]) in
      ["page",page_object;"field",field;"em",count "em" 1;"characters",count "characters_per_line" 1;
       "capacity",count "lines_per_column" 1;"columns",count "columns" 1;
       "line_gap",count "line_gap" 0;"column_gap",count "column_gap" 0;
       "measure",span "em" "characters" (Number 0);"across",span "measure" "columns" (Name "column_gap");
       "block",span "em" "capacity" (Name "line_gap");"limit",limit;
       "orphan_lines",Local ("limit",[Text "orphan_minimum_lines"]);
       "widow_lines",Local ("limit",[Text "widow_minimum_lines"]);
       "band",band;"inline",inline;"labels",labels]

    (** Follow the selected pair to the serialized grid and the column count to the layout plan. *)
    let grid_reader info axes =
      let body = Name "body" and measure = Name "measure" in
      let mode = Local ("string_field",[Text "document";body;Text "writing_mode"]) in
      let swap = Cases (mode,
        [case (Text "horizontal-tb") (Pair (Name "inline",Name "block"));
         case (Text "vertical-rl") (Page_axes ("block","inline",axes));
         case (Name "other") (Syntax_error [Name "other"])]) in
      let size key length = named key (member "of_int" [length]) in
      let dimensions = [size "width" (Name "width");size "height" (Name "height");size "line_extent" measure] in
      let saved = Tag ("Object",[entries dimensions empty]) in
      let fields = ["em";"measure";"columns";"capacity";"orphan_lines";"widow_lines";"band";"labels"] in
      let settings = ["vertical",string_equal mode (Text "vertical-rl");
                      "column_step",plus measure (Name "column_gap");
                      "line_step",plus (Name "em") (Name "line_gap")] in
      let plan = Output (type_path info "page_grid",List.map (fun key -> key,Name key) fields @ settings) in
      let result = note_lets ["grid",saved;"plan",plan] (Tuple [measure;Name "grid";some (Name "plan")]) in
      let pair = Unpack (Tuple [Name "width";Name "height"],swap,result) in
      Closure ([body],note_lets page_readers pair)

    (** Read the anchor as a nonnegative wire integer before narrowing any of the note distances. *)
    let endnote_reader ctx info env definitions =
      let verify = inspect ctx env definitions in
      let anchor = Name "anchor" and input = Name "value" and key = Name "key" in
      let required = Local ("required",[Text "anchor";anchor;Text "offset"]) in
      let valid = binary ">=" (Standard (["Int64";"compare"],[input;Wide 0L])) (Number 0) in
      verify "anchor_offset" (Closure ([anchor],Cases (member "integer_value" [required],
        [guard (some input) valid input;case (Patterns [some Any;none]) (Failure_text "invalid anchor offset")])));
      let keys = ["kind";"id";"text";"anchor";"first_line_characters";"continuation_indent";"line_gap"] in
      let mark = Local ("required",[Text "endnote";input;Text "anchor"]) in
      let target = Local ("string_field",[Text "anchor";anchor;Text "block_id"]) in
      let empty_id = page_failure (string_equal (Name "anchor_id") (Text "")) "empty endnote anchor" in
      let fields = Local ("object_field",[Text "endnote";input;key]) in
      let optional = Closure ([key],Standard (["Option";"map"],[Local ("non_negative",[key]);fields])) in
      let field name = Local ("field",[Text name]) in
      let indent = Default_value (field "continuation_indent",Number 2) in
      let bindings = ["anchor_byte",Local ("anchor_offset",[anchor]);"field",optional;
                      "cells",field "first_line_characters";"indent",indent] in
      let differs n = binary "<>" (Name "indent") (Number n) in
      let invalid = binary "||" (eq (Name "cells") (some (Number 0))) (both (differs 1) (differs 2)) in
      let reject = page_failure invalid "invalid endnote length" in
      let parts = ["anchor_id";"anchor_byte";"cells";"indent"] in
      let saved = List.map (fun name -> name,Name name) parts @ ["end_gap",field "line_gap"] in
      let result = Tag ("Endnote",[Output (type_path info "endnote",saved)]) in
      let contents = Let ("anchor_id",target,empty_id >> note_lets bindings (reject >> result)) in
      let shape = object_keys "anchor" anchor ["block_id";"offset"] in
      let role = { ctx with datum = type_path info "block_role" } in
      inspect role env definitions "read_endnote" (Closure ([input],object_keys "endnote" input keys >>
        Let ("anchor",mark,shape >> contents)));
      let others = Patterns [Tag ("Heading",[Any]);Tag ("Shared",[Any])] in
      inspect role env definitions "is_endnote" (Function_cases
        [some (Tag ("Endnote",[Any])),truth;Patterns [some others;none],falsehood])

    let block_role info name kind fields =
      let entries = List.map (fun key -> key,Name key) fields in
      some (Variant (type_path info "block_role",name,Output (type_path info kind,entries)))

    (** Only cut-in headings can set additional spacing or occupy the foot of a column. *)
    let shared_input info =
      let cut = Name "cut" and common = Name "common" and input = Name "value" in
      let options = entries [Text "spacing";Text "compact_foot"] common in
      let keys = Local ("closed",[Text "heading";input;choose cut options common]) in
      let field key = Local ("object_field",[Text "heading";input;Text key]) in
      let optional key parser = Standard (["Option";"map"],[parser;field key]) in
      let non_negative key = Local ("non_negative",[Text key]) in
      let part key = Local ("non_negative",[Text key;Local ("required",[Text "spacing";Name "fields";Text key])]) in
      let spacing = Closure ([Name "fields"],object_keys "spacing" (Name "fields") ["indent";"line_gap"] >>
        Pair (part "indent",part "line_gap")) in
      let is flag = eq (Name "flag") (Tag ("Bool",[flag])) in
      let accept = choose (is truth) truth (choose (is falsehood) falsehood (Failure_text "invalid compact_foot")) in
      let compact = Cases (field "compact_foot",[case none falsehood;case (some (Name "flag")) accept]) in
      let title = block_role info "Shared" "inline_title" ["cut";"clearance";"spacing";"compact"] in
      let settings = ["clearance",optional "gap" (non_negative "gap");"spacing",optional "spacing" spacing;"compact",compact] in
      let names = entries [Text "id";Text "kind";Text "text";Text "gap"] empty in
      Let ("cut",string_equal (Name "shared") (Text "cut-in-heading"),
        Let ("common",names,keys >> note_lets settings title))

    let heading_input info =
      let input = Name "value" and requested = Name "requested" in
      let keys = ["id";"kind";"text";"line_span";"column_span";"first_column";"even_page_end";"break_before"] in
      let field reader key = Local (reader,[Text "heading";input;Text key]) in
      let missing key = Standard (["not"],[member "has" [Text key;input]]) in
      let select key fallback options reason =
        let cases = List.map (fun (name,result) -> case (Text name) result) options in
        choose (missing key) fallback (Cases (field "string_field" key,cases @ [case Any (Failure_text reason)])) in
      let move = select "even_page_end" falsehood ["keep",falsehood;"move",truth] "invalid heading option" in
      let start name = Label_edge (type_path info "heading_start",name) in
      let starts = List.map (fun key -> String.lowercase_ascii key,start key) ["Auto";"Column";"Page";"Recto";"Verso"] in
      let boundary = select "break_before" (start "Auto") starts "invalid heading start" in
      let first = Standard (["Option";"map"],[Local ("non_negative",[Text "first_column"]);field "object_field" "first_column"]) in
      let normal = both (Standard (["Option";"is_none"],[requested])) (missing "column_span") in
      let invalid = page_failure (less (Name "width") (Number 2)) "invalid column span" in
      let span = some (Output (type_path info "column_span",["breadth",Name "width";"requested",requested])) in
      let across = choose normal none (Let ("width",field "integer_field" "column_span",invalid >> span)) in
      let title = block_role info "Heading" "block_heading" ["slots";"move_even";"boundary";"across"] in
      let bindings = ["move_even",move;"boundary",boundary;"requested",first;"across",across] in
      let reject = page_failure (binary "<=" (Name "slots") (Number 0)) "invalid line span" in
      object_keys "heading" input keys >>
        Let ("slots",field "integer_field" "line_span",reject >> note_lets bindings title)

    (** Verify both inherited fields and reject either override before invoking the paragraph decoder. *)
    let block_text =
      let input = Name "text" in
      let present key = member "has" [Text key;input] in
      let conflict = binary "||" (present "line_extent") (present "writing_mode") in
      let reject = page_failure conflict "conflicting document settings" in
      let fields = Cases (member "object_value" [input],
        [case none (Failure_text "block text must be an object");case (some (Name "fields")) (Name "fields")]) in
      Let ("text",Local ("required",[Text "block";Name "value";Text "text"]),reject >> fields)

    let block_reader ctx info definitions =
      let env = bindings_for definitions
        ["fail";"document_field";"string_field";"closed";"read_endnote";"anchor_offset";"required";
         "integer_field";"object_field";"non_negative";"measured_fields";"is_endnote"] in
      endnote_reader ctx info env definitions;
      let number = Name "number" and mode = Name "mode" and measure = Name "measure" and input = Name "value" in
      let guard message read = Local ("document_field",[number;message;Closure ([unit],read)]) in
      let field key = Local ("string_field",[Text "block";input;Text key]) in
      let kind = Name "kind" and invalid = Text "invalid block" in
      let reason = choose (string_equal kind (Text "endnote")) (Text "invalid endnote") invalid in
      let paragraph = object_keys "paragraph" input ["id";"kind";"text"] >> none in
      let shared = Alias (Patterns [Text "run-in-heading";Text "cut-in-heading"],"shared") in
      let role = Cases (kind,[case (Text "endnote") (some (Local ("read_endnote",[input])));
        case (Text "paragraph") paragraph;case shared (shared_input info);case (Text "heading") (heading_input info);
        case Any (Failure_text "unknown block kind")]) in
      let key = Name "key" in
      let valid = page_failure (string_equal key (Text "")) "empty block identifier" in
      let id = guard (Text "invalid block id") (Let ("key",field "id",valid >> key)) in
      let fields = guard (Text "invalid block text") block_text in
      let extent = named "line_extent" (member "of_int" [measure]) in
      let direction = named "writing_mode" (Tag ("String",[mode])) in
      let record = Tag ("Object",[entries [extent;direction] (Name "fields")]) in
      let bindings = ["kind",guard invalid (field "kind");"reason",reason;"heading",guard (Name "reason") role;
                      "id",id;"fields",fields;"request",record] in
      let request = Name "request" and heading = Name "heading" and length = Name "length" in
      let checked = With_line (local_invalid info,Measured_call ("measured_fields",truth,[request])) in
      let size = string_length (Local ("string_field",[Text "request";request;Text "source"])) in
      let blank = both (eq length (Number 0)) (Local ("is_endnote",[heading])) in
      let test = when_ blank (Line_failure "line %d: invalid endnote") in
      let result = Pair (Name "id",Tuple [heading;length;request]) in
      let body = note_lets bindings (checked >> Let ("length",size,test >> result)) in
      inspect ctx env definitions "document_block" (Closure ([number;mode;measure;input],body))

    (** Keep the invalid-field handler attached to the current request number. *)
    let document_measure info =
      let body = Name "body" and extent = Name "extent" in
      let has key = member "has" [Text key;body] in
      let page = With_line (local_invalid info,Local ("page_geometry",[body])) in
      let width = Local ("integer_field",[Text "document";body;Text "line_extent"]) in
      let positive = page_failure (binary "<=" extent (Number 0)) "invalid line extent" >> extent in
      let read_width = Local ("field",[Text "invalid line_extent";Closure ([unit],Let ("extent",width,positive))]) in
      let line = Let ("extent",read_width,Tuple [extent;Tag ("Null",[]);none]) in
      Cases (Pair (has "page",has "line_extent"),
        [case (Tuple [truth;falsehood]) page;case (Tuple [falsehood;truth]) line;
         case Any (Line_failure "line %d: expected a page grid or a line extent")])

    let document_types ctx info definitions env =
      let reason = Name "reason" and action = Name "read" and key = Name "key" in
      let verify = inspect ctx env definitions in
      let kind = Name "kind" and record = Name "record" and values = Name "values" in
      let args = [kind;record;key] in
      verify "array_field" (Closure (args,Cases (member "array_value" [Local ("required",args)],
        [case (some values) values;case none (Syntax_error [kind;key])])));
      verify "document_field" (Closure ([Name "number";reason;action],
        With_line (local_invalid info,Local ("measured_field",[reason;action]))));
      let module_path = Path.Pident (Ident.create_persistent "Jlreq") in
      let direction = Path.Pdot (Path.Pdot (module_path,"Model"),"writing_mode") in
      let accept name = Label_edge (direction,name) in
      match (named_binding definitions "writing_mode_of_string").vb_expr.exp_desc with
      | Texp_function (params,Tfunction_cases {cases;partial=Total;_}) ->
          let local = parameters ctx env [kind] params in
          let choices = [Text "horizontal-tb",accept "Horizontal_tb";Text "vertical-rl",accept "Vertical_rl";
                         key,Syntax_error [kind;key]] in
          check (List.length choices = List.length cases);
          List.iter2 (fun (head,result) branch ->
            check (Option.is_none branch.c_guard);
            read ctx (bind ctx local head branch.c_lhs) result branch.c_rhs) choices cases
      | _ -> refuse "reader writing modes differ"

    (** The standalone paragraph prefixes the first measurement failure with the original line number. *)
    let paragraph_dispatch ctx info env field expr =
      match expr.exp_desc with
      | Texp_sequence ({exp_desc=Texp_try (call,[handler],[]);_},_) ->
          read ctx env (Measured_call ("measured_fields",falsehood,[field "body"])) call;
          let reason = exception_arg (local_invalid info) handler in
          (match handler.c_rhs.exp_desc with
          | Texp_apply (callee,[Nolabel,Arg {exp_desc=Texp_construct (_,tag,[fmt;literal]);_};
                                Nolabel,Arg number;Nolabel,Arg message]) when tag.cstr_name = "Format" ->
              same env "fail" callee;
              check (constant_string literal = "line %d: %s" && format_text fmt = "line %d: %s");
              read ctx env (field "number") number;
              check (references reason message)
          | _ -> refuse "reader paragraph diagnostic differs")
      | _ -> refuse "reader paragraph measurements differ"

    (** Match the document branch reached by the answer function in the stream loop. *)
    let document_dispatch ctx info definitions env =
      match function_parts (named_binding definitions "answer") with
      | [request],{exp_desc=Texp_let (Nonrecursive,[response],_);_} ->
          let local = ("request",request) :: env in
          let field key = Project (type_path info "request",key,Name "request") in
          (match response.vb_expr.exp_desc with
          | Texp_ifthenelse (condition,yes,Some paragraph) ->
              read ctx local (string_equal (field "version") (Name "document_protocol")) condition;
              read ctx local (Local ("document_response",[field "number";field "body"])) yes;
              paragraph_dispatch ctx info local field paragraph
          | _ -> refuse "reader document dispatch differs")
      | _ -> refuse "reader answer differs"

    (** Compare the numeric continuation interval only after checking the byte bounds. *)
    let boundary_reader ctx decoding =
      let source = Name "source" and byte = Name "byte" and at = Name "offset" in
      let size = string_length source in
      let outside = binary "||" (less at (Number 0)) (binary ">" at size) in
      let read = Standard (["String";"unsafe_get"],[source;at]) in
      let leader = binary "||" (less byte (Number 128)) (binary ">=" byte (Number 192)) in
      let inside = Let ("byte",Standard (["Char";"code"],[read]),leader) in
      let result = choose outside falsehood (choose (eq at size) truth inside) in
      inspect ctx [] decoding "is_boundary" (Closure ([source;at],result))

    (** A cluster offset pair uses the same checked narrowing as the other signed measurements. *)
    let cluster_intervals verify =
      let kind = Name "what" and value = Name "value" and key = Name "name" in
      let first = Name "first" and last = Name "last" in
      let offset ending item = Local ("non_negative",[binary "^" kind (Text ending);item]) in
      let endpoints = Pair (offset "'s start" first,offset "'s end" last) in
      let invalid = Syntax_error [kind] in
      let pairs = [case (some (entries [first;last] empty)) endpoints;case (some Any) invalid;case none invalid] in
      verify "range_of_json" (Closure ([kind;value],Cases (member "array_value" [value],pairs)));
      let args = [kind;value;key] in
      let range = Local ("range_of_json",[Field_title (kind,key);Local ("required",args)]) in
      verify "range_field" (Closure (args,range))

    (** Match the spelling, constructor identity and failure fallback for each string conversion. *)
    let cluster_table ctx env definitions model name values =
      let kind = Name "what" and other = Name "other" in
      let choice (text,tag) = Text text,Label_edge (Path.Pdot (model,name),tag) in
      let choices = List.map choice values @ [other,Syntax_error [kind;other]] in
      match (named_binding definitions (name ^ "_of_string")).vb_expr.exp_desc with
      | Texp_function (params,Tfunction_cases {cases;partial=Total;_}) ->
          let local = parameters ctx env [kind] params in
          check (List.length choices = List.length cases);
          List.iter2 (fun (head,result) branch ->
            check (Option.is_none branch.c_guard);
            read ctx (bind ctx local head branch.c_lhs) result branch.c_rhs) choices cases
      | _ -> refuse ("reader " ^ name ^ " table differs")

    (** Every checked field must reach the corresponding projection in the cluster record. *)
    let cluster_reader ctx definitions =
      let names = ["closed";"required";"fail";"non_negative";"object_field";"range_of_json";
                   "range_field";"size_of_json";"frame_of_string";"role_of_string"] in
      let env = bindings_for definitions names in
      let verify = inspect ctx env definitions in
      let model = Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Model") in
      let table = cluster_table ctx env definitions model in
      table "frame" ["full-em","Full_em";"half-em","Half_em";"proportional","Proportional"];
      table "role" ["text","Text";"decimal-point","Decimal_point";"digit-group-separator","Digit_group_separator";
                    "sentence-medial","Sentence_medial";"sentence-terminator","Sentence_terminator";
                    "grouped-numeral","Grouped_numeral";"unit-symbol","Unit_symbol";
                    "quantity-symbol","Quantity_symbol";"formula","Formula";"warichu-bracket","Warichu_bracket"];
      cluster_intervals verify;
      let value = Name "value" and item = Name "item" in
      let first = Name "first" and last = Name "last" in
      let read function_ key = Local (function_,[Text "cluster";value;Text key]) in
      let field = read "object_field" in
      let advance = Local ("non_negative",[Text "a cluster's advance";read "required" "advance"]) in
      let dimensions = some (Local ("size_of_json",[Text "a cluster's";item])) in
      let size = Cases (field "size",[case (some item) dimensions;case none none]) in
      let override key =
        let text = Name "text" in
        let accept = some (Local (key ^ "_of_string",[Text "a cluster";text])) in
        let failure = Failure_text ("a cluster's " ^ key ^ " is not a string") in
        let parsed = Cases (member "string_value" [item],[case (some text) accept;case none failure]) in
        Cases (field key,[case none none;case (some item) parsed]) in
      let output = Output (Path.Pdot (model,"cluster"),["first",first;"last",last;"advance",advance;
        "size_override",size;"frame_override",override "frame";"role",override "role"]) in
      let keys = object_keys "cluster" value ["range";"advance";"size";"frame";"role"] in
      let body = Unpack (Tuple [first;last],read "range_field" "range",output) in
      verify "cluster_of_json" (Closure ([value],keys >> body))

    let model_path name = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Model"),name)
    let construct_path name = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Construct"),name)
    let payload_path name = Path.Pextra_ty (construct_path "kind",Path.Pcstr_ty name)

    (** Each annotation is decoded in full before the ruby or script checks use it. *)
    let annotation_reader ctx env definitions =
      let verify = inspect ctx env definitions in
      let other = Name "other" in
      let kind key = Label_edge (construct_path "ruby_kind",key) in
      verify "ruby_kind_of_string" (Function_cases [Text "mono",kind "Mono";Text "group",kind "Group";
        Text "jukugo",kind "Jukugo";other,Syntax_error [other]]);
      let what = Name "what" and text = Name "text" and scalar = Name "scalar" in
      let one = Exposed (exported utf8 "single_scalar",[text]) in
      let conversion = Cases (one,[case (some scalar) scalar;case none (Syntax_error [what])]) in
      verify "one_scalar" (Closure ([what;text],conversion));
      let value = Name "value" and extra = Name "extra" in
      let keys = entries (List.map (fun key -> Text key) ["source";"size";"frame";"clusters"]) empty in
      let closed = Local ("closed",[what;value;binary "@" keys extra]) in
      let field name key = Local (name,[what;value;Text key]) in
      let size = Local ("size_of_json",[what;field "required" "size"]) in
      let frame = Local ("frame_of_string",[what;field "string_field" "frame"]) in
      let clusters = Standard (["List";"map"],[Name "cluster_of_json";field "array_field" "clusters"]) in
      let shape = Output (model_path "shaped_text",["source",field "string_field" "source";
        "size",size;"frame",frame;"clusters",Standard (["Array";"of_list"],[clusters])]) in
      let validate = Exposed (exported (page_module "Normalize") "check_measurements",[text]) in
      let body = closed >> Let ("text",shape,validate >> text) in
      let binding = named_binding definitions "shaped_text_of_json" in
      match binding.vb_expr.exp_desc with
      | Texp_function ([label;input;{fp_arg_label=Labelled "extra";fp_kind=Tparam_pat rest;_}],Tfunction_body actual) ->
          let scope = parameters ctx env [what;value] [label;input] in
          read ctx (bind ctx scope extra rest) body actual
      | _ -> refuse "reader shaped text parameters differ"

    let construct_field name key = Local (name,[Text "construct";Name "value";Text key])

    let construct_payload name fields = Tag (name,[Output (payload_path name,fields)])

    let construct_value kind =
      Output (construct_path "t",["range",Local ("range",[unit]);"kind",kind])

    let construct_annotation name = Shaped_call (Text name,construct_field "required" "annotation",empty)

    let ruby_construct =
      let run = Name "run" in
      let range key = Local ("range_field",[Text "ruby run";run;Text key]) in
      let output = Output (construct_path "ruby_run",["run_base",range "base";"run_annotation",range "annotation"]) in
      let collect = Closure ([run],object_keys "ruby run" run ["base";"annotation"] >> output) in
      let runs = Standard (["List";"map"],[collect;construct_field "array_field" "runs"]) in
      let kind = Local ("ruby_kind_of_string",[construct_field "string_field" "ruby_kind"]) in
      let ruby = construct_payload "Ruby" ["ruby_kind",kind;"annotation",construct_annotation "a ruby annotation";
                                          "runs",Name "runs"] in
      Let ("runs",runs,construct_value ruby)

    (** The reference mark admits no position and the script defaults to the leading side. *)
    let annotated_construct =
      let kind = Name "kind" and keys = Name "keys" and side = Name "side" in
      let position tag = Label_edge (construct_path "script_position",tag) in
      let above = position "Superscript" in
      let stated = Cases (member "string_value" [side],[case (some (Text "superscript")) above;
         case (some (Text "subscript")) (position "Subscript");case Any (Failure_text "invalid script position")]) in
      let selected = Cases (construct_field "object_field" "position",[case none above;case (some side) stated]) in
      let annotation = "annotation",Name "annotation" in
      let mark = construct_payload "Reference_mark" [annotation] in
      let script = construct_payload "Script" [annotation;"position",Name "position"] in
      let kind_name label = string_equal (Name "kind_name") (Text label) in
      let pick = choose (kind_name "reference-mark") mark (Let ("position",selected,script)) in
      let positioned = both (Name "document") (kind_name "script") in
      let valid = choose (Name "positioned") (entries [Text "position"] keys) keys in
      let closed = Local ("closed",[Text "construct";Name "value";valid]) in
      let fields = entries [Text "kind";Text "range";Text "annotation"] empty in
      Let ("positioned",positioned,Let ("keys",fields,closed >>
           Let ("annotation",construct_annotation "a construct annotation",Let ("kind",pick,construct_value kind))))

    (** Check the common outer range, the exact fields of all nine kinds and the payload constructor. *)
    let construct_body =
      let value = Name "value" and tag = Name "kind_name" and other = Name "other" in
      let closed keys next = object_keys "construct" value ("kind" :: "range" :: keys) >> next in
      let bare name = Tag (name,[]) in
      let simple = Cases (tag,[case (Text "tate-chu-yoko") (bare "Tate_chu_yoko");case (Text "warichu") (bare "Warichu");
          case Any (bare "Formula")]) in
      let payload name fields = construct_value (construct_payload name fields) in
      let dots = Local ("one_scalar",[Text "an emphasis mark";construct_field "string_field" "mark"]) in
      let gap = Local ("non_negative",[Text "a furiwake's line gap";construct_field "required" "line_gap"]) in
      let count = construct_field "integer_field" in
      let choices = [
        case (Text "ruby") (closed ["ruby_kind";"annotation";"runs"] ruby_construct);
        case (Patterns [Text "tate-chu-yoko";Text "warichu";Text "formula"])
          (closed [] (Let ("kind",simple,construct_value (Name "kind"))));
        case (Text "emphasis-dots") (closed ["mark"] (payload "Emphasis_dots" ["mark",dots]));
        case (Text "furiwake") (closed ["columns";"line_gap"] (payload "Furiwake" ["columns",count "columns";"line_gap",gap]));
        case (Text "jidori") (closed ["cells"] (payload "Jidori" ["cells",count "cells"]));
        case (Patterns [Text "reference-mark";Text "script"]) annotated_construct;
        case other (Syntax_error [other])] in
      Let ("kind_name",construct_field "string_field" "kind",
        Helper (Nonrecursive,"range",construct_field "range_field" "range",Cases (tag,choices)))

    (** The field decoder uses the paragraph bytes for a base and the annotation bytes for a reading. *)
    let construct_ranges =
      let source = Name "source" and first = Name "first" and last = Name "last" in
      let edge text value = Exposed (exported utf8 "is_boundary",[text;value]) in
      let edges text a b = both (edge text a) (edge text b) in
      let disjoin = binary "||" and invert x = Standard (["not"],[x]) in
      let bad = disjoin (binary ">=" first last) (invert (edges source first last)) in
      let cells = Name "cells" and a = Name "a" and b = Name "b" and text = Name "text" in
      let count = page_failure (disjoin (less cells (Number 1)) (binary ">" cells (Number 65535))) "invalid cell count" in
      let slice = Closure ([text;Tuple [a;b]],both (less a b) (edges text a b)) in
      let run key = Project (construct_path "ruby_run",key,Name "run") in
      let reading = Project (model_path "shaped_text","source",Name "annotation") in
      let valid = both (Local ("slice",[source;run "run_base"])) (Local ("slice",[reading;run "run_annotation"])) in
      let outside = disjoin (less a first) (disjoin (binary ">" b last) (invert valid)) in
      let intervals = Unpack (Tuple [a;b],run "run_base",page_failure outside "invalid ruby run range") in
      let inspect = Standard (["List";"iter"],[Closure ([Name "run"],intervals);Name "runs"]) in
      let pattern name fields = Tag (name,[Record_pattern (payload_path name,fields)]) in
      let counted = Shared_patterns ("cells",[pattern "Jidori" ["cells",cells];pattern "Furiwake" ["columns",cells]]) in
      let ruby = pattern "Ruby" ["runs",Name "runs";"annotation",Name "annotation"] in
      let simple = Patterns [Tag ("Tate_chu_yoko",[]);Tag ("Warichu",[]);Tag ("Formula",[]);
                            Tag ("Emphasis_dots",[Any]);Tag ("Reference_mark",[Any]);Tag ("Script",[Any])] in
      let field name = Project (construct_path "t",name,Name "item") in
      let validate = Cases (field "kind",[case counted count;case ruby (Let ("slice",slice,inspect));case simple unit]) in
      let check = page_failure bad "invalid construct range" >> validate in
      let item = Measured_call ("construct_of_json",Name "document",[Name "value"]) in
      Open_construct (Let ("item",item,Unpack (Tuple [first;last],field "range",check)))

    let paragraph_path name = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Paragraph"),name)

    (** Resolve the coordinate map before tracing the comparator back to each producer. *)
    let positioned_attachments top scope bindings definition shifted =
      let attachment = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Layout"),"attachment") in
      let ctx = { datum=model_path "writing_mode"; cursor=attachment; width=None } in
      let env = bindings_for top ["below_base";"annotation_bands";"ruby_spans";"+|";"-|";"i64"] @ scope in
      let verify bindings expected value message =
        try read ctx bindings expected value with Failure _ -> refuse message in
      let paragraph = Name "paragraph" and mark = Name "mark" and origin = Name "block_origin" in
      let integer value = Local ("i64",[value]) in
      let overhead = integer (Name "overhead") in
      let below = Local ("below_base",[paragraph;mark]) in
      let size = Project (attachment,"attachment_size",mark) in
      let after = Local ("+|",[overhead;integer (Standard (["!"],[Name "block_extent"]))]) in
      let before = Local ("-|",[overhead;integer (Project (size_path,"block",size))]) in
      let location op = Local (op,[origin;Name "displacement"]) in
      let mode = Project (paragraph_path "t","writing_mode",paragraph) in
      let position = Cases (mode,[case (Tag ("Horizontal_tb",[])) (location "+|");
                                  case (Tag ("Vertical_rl",[])) (location "-|")]) in
      let narrowed = Exposed (exported (page_module "Num") "clamp_i32",[Name "position"]) in
      let update = Update (attachment,mark,"attachment_block",narrowed) in
      let original = match application ["Stdlib";"List";"map"] shifted with
        | [{exp_desc=Texp_function ([{fp_arg_label=Nolabel;fp_kind=Tparam_pat parameter;_}],
              Tfunction_body {exp_desc=Texp_let (Nonrecursive,[offset],
                {exp_desc=Texp_let (Nonrecursive,[point],result);_});_});_};items] ->
            let local = ("mark",variable parameter) :: env in
            verify local (choose below after before) offset.vb_expr
              "attachment displacement must use the actual script side and depth";
            let placed = ("displacement",variable offset.vb_pat) :: local in
            verify placed position point.vb_expr "attachment position must follow the actual writing mode";
            verify (("position",variable point.vb_pat) :: placed) update result
              "attachment shift must preserve its actual element";
            items
        | _ -> refuse "attachment shift must map the original annotations" in
      let band = List.filter_map (fun binding -> match binding.vb_pat.pat_desc with
        | Tpat_tuple [(_,first);(_,last)] when
            (match first.pat_desc,last.pat_desc with
             | Tpat_var (a,_,_),Tpat_var (b,_,_) ->
                 Ident.same a (List.assoc "overhead" scope) && Ident.same b (List.assoc "trailing" scope)
             | _ -> false) -> Some binding.vb_expr
        | _ -> None) bindings in
      (match band with
       | [value] -> verify (("original",expression_variable original) :: env)
           (Local ("annotation_bands",[paragraph;Name "original"])) value
           "attachment bands must measure the same annotations"
       | _ -> refuse "attachment band binding differs");
      let labels = List.map (fun key -> Labelled key,Name key) ["stacks";"line_start";"line_end";"indent"] in
      let params = [Optional "inlines",some (Name "inlines");Nolabel,paragraph;Nolabel,Name "style"] @ labels in
      match (definition original).exp_desc with
      | Texp_let (Nonrecursive,[spans],body) ->
          verify env (Named_call ("ruby_spans",params)) spans.vb_expr
            "placed ruby spans must use the actual line coordinates";
          variable spans.vb_pat,body
      | _ -> refuse "missing positioned ruby spans"

    (** Both collection helpers translate the first failing field before trying any later option. *)
    let optional_inputs =
      let key = Name "key" and body = Name "body" and source = Name "source" in
      let request name key = Local (name,[Text "request";body;key]) in
      let helper kind get =
        let iter = Standard ([kind;"iter"],[Name "check";request get key]) in
        Closure ([key;Name "check"],Local ("measured_field",[binary "^" (Text "invalid ") key;Closure ([unit],iter)])) in
      let item name parser = Local ("items",[Text name;parser]) in
      let entry = Name "entry" and offset = Name "offset" in
      let projection reader owner label = Project (paragraph_path owner,label,Local (reader,[entry])) in
      let disjoin = binary "||" and invert value = Standard (["not"],[value]) in
      let inside = Exposed (exported utf8 "is_boundary",[source;offset]) in
      let beyond = disjoin (binary ">=" offset (string_length source)) (invert inside) in
      let invalid = disjoin (binary "<=" offset (Number 0)) beyond in
      let breaks = Let ("offset",projection "break_of_json" "break_opportunity" "offset",
                        page_failure invalid "expected an internal break") in
      let constructs = Measured_call ("check_construct",Name "document",[source]) in
      let stops = binary "<=" (projection "tab_stop_of_json" "tab_stop" "position") (Number 0) in
      let value = Name "value" in
      let setting name expression = Local ("setting",[Text name;Closure ([value],expression)]) in
      let width = request "integer_field" (Text "line_extent") in
      let indent = Let ("indent",Local ("non_negative",[Text "indent";value]),
                        page_failure (binary ">=" (Name "indent") width) "invalid indent") in
      let choices = entries (List.map (fun s -> Text s) ["start";"center";"end";"justify"]) empty in
      let align = Set_call ("Expected","choice",[choices;value]) in
      let count = Name "count" in
      let bad = disjoin (less count (Number 1)) (binary ">" count (Number 65535)) in
      let minimum = Let ("count",Local ("integer",[Text "widow";value]),page_failure bad "invalid minimum") in
      let discard x = Standard (["ignore"],[x]) in
      let mode = discard (Local ("writing_mode_of_string",[Text "request";Name "mode"])) in
      let check = Local ("measured_field",[Text "invalid writing_mode";Closure ([unit],mode)]) in
      let selected = Cases (member "string_value" [value],[case none (Failure_text "writing_mode must be a string");
                                                           case (some (Name "mode")) check]) in
      let direction = Standard (["Option";"iter"],[Closure ([value],selected);member "member" [Text "writing_mode";body]]) in
      let actions = [item "breaks" (Closure ([entry],breaks));item "constructs" constructs;
                     item "tab_stops" (Closure ([entry],page_failure stops "invalid position"));
                     setting "first_line_indent" indent;setting "alignment" (reject_unless align "invalid alignment");
                     setting "widow_minimum_clusters" minimum;direction] in
      let finish = setting "style" (discard (Local ("style_of_json",[value]))) in
      note_lets ["items",helper "List" "optional_array";"setting",helper "Option" "object_field"]
        (List.fold_right ( >> ) actions finish)

    (** Match the exact kind selected by the break decoder and preserve the decoded offset. *)
    let break_reader ctx env definitions =
      let value = Name "value" and other = Name "other" in
      let label name = Label_edge (paragraph_path "break_kind",name) in
      let keys = object_keys "break" value ["offset";"kind"] in
      let read name key = Local (name,[Text "break";value;Text key]) in
      let offset = Local ("non_negative",[Text "a break's offset";read "required" "offset"]) in
      let kind = Cases (read "string_field" "kind",[
        case (Text "allowed") (label "Allowed");case (Text "mandatory") (label "Mandatory");
        case (Text "discretionary") (label "Discretionary");case other (Syntax_error [other])]) in
      let output = Output (paragraph_path "break_opportunity",["offset",offset;"kind",kind]) in
      inspect ctx env definitions "break_of_json" (Closure ([value],keys >> output))

    (** Character alignment requires one scalar and forbids the character field for every other alignment. *)
    let tab_stop_reader ctx env definitions =
      let value = Name "value" and alignment = Name "alignment" and mark = Name "character" in
      let keys = object_keys "tab stop" value ["position";"alignment";"character"] in
      let read name key = Local (name,[Text "tab stop";value;Text key]) in
      let text = Name "text" and other = Name "other" and item = Name "item" in
      let invalid = Failure_text "a character tab stop does not state its character" in
      let scalar = Local ("one_scalar",[Text "a tab stop's character";text]) in
      let character = Cases (member "string_value" [item],[
        case (some text) (Tag ("Tab_character",[scalar]));case none invalid]) in
      let matches label field = Tuple [Text label;field] in
      let selected = Cases (Pair (alignment,mark),[
        case (matches "character" (some item)) character;case (matches "character" none) invalid;
        case (Tuple [Any;some Any]) (Syntax_error [alignment]);
        case (matches "start" none) (Tag ("Tab_start",[]));case (matches "center" none) (Tag ("Tab_center",[]));
        case (matches "end" none) (Tag ("Tab_end",[]));case (Tuple [other;none]) (Syntax_error [other])]) in
      let output = Output (paragraph_path "tab_stop",["position",read "integer_field" "position";
                                                       "tab_alignment",Name "tab_alignment"]) in
      let options = note_lets ["alignment",read "string_field" "alignment";"character",read "object_field" "character";
                               "tab_alignment",selected] output in
      inspect { ctx with datum = paragraph_path "tab_alignment" } env definitions "tab_stop_of_json"
        (Closure ([value],keys >> options))

    (** The exclusion parser retains both answers and the key of the other question. *)
    let style_columns info verify =
      let profile name column = Pair (Text name,Text column) in
      let profiles = [profile "jlreq-2020" "jlreq";profile "jis-reading-2020" "jis_reading";
                      profile "book-2020" "book";profile "magazine-2020" "magazine";
                      profile "newspaper-2020" "newspaper"] in
      verify "profile_columns" (entries profiles empty);
      let input = Name "input" and piece = Name "piece" and separator = Name "separator" in
      let split sep value = Standard (["String";"split_on_char"],[sep;value]) in
      let nonempty = Closure ([piece],binary "<>" piece (Text "")) in
      let parts sep = Standard (["List";"filter"],[nonempty;split sep input]) in
      verify "words" (Closure ([input],parts (Byte ' ')));
      verify "split_on" (Closure ([separator;input],parts separator));
      let key = Name "key" and entry = Name "entry" in
      let names = ["owner_answer";"other_question";"other_answer"] in
      let fields = List.map (fun name -> name,Name name) names in
      let pattern = entries (List.map snd fields @ [Name "rule"]) empty in
      let parse = Cases (split (Byte '|') entry,[
        case pattern (Output (type_path info "exclusion",fields));case Any (Syntax_error [entry;key])]) in
      let rules = Local ("split_on",[Byte ';';input]) in
      verify "exclusions_of_text" (Closure ([key;input],Standard (["List";"map"],[Closure ([entry],parse);rules])))

    (** Preserve the column indices and the order of the questions in the array. *)
    let style_questions info verify =
      let name = Name "name" and file = Name "file" and row = Name "row" in
      let header = Name "header" and index = Name "index" and profile = Name "profile" in
      let permits = Name "permits" and answer = Name "answer" and exclusion = Name "exclusion" in
      let column key = Local ("column",[key]) in
      let field key = Exposed (exported (page_module "Tsv") "field",[row;key]) in
      let map key value items = Standard (["List";"map"],[Closure ([key],value);items]) in
      let columns = map (Tuple [name;header]) (Pair (name,column header)) (Name "profile_columns") in
      let require choice args =
        when_ (Standard (["not"],[Standard (["List";"mem"],[choice;permits])])) (Syntax_error args) in
      let pair = Let ("answer",field index,require answer [profile;name;answer] >> Pair (profile,answer)) in
      let defaults = map (Tuple [profile;index]) pair (Name "profile_column") in
      let forbidden = Local ("exclusions_of_text",[name;field (Name "excludes_column")]) in
      let owner = Project (type_path info "exclusion","owner_answer",exclusion) in
      let validate = Closure ([exclusion],require owner [name;owner]) in
      let rules = Standard (["List";"iter"],[validate;Name "excludes"]) in
      let result = Output (type_path info "question",["name",name;"permits",permits;
                      "profile_answers",Name "profile_answers";"excludes",Name "excludes"]) in
      let values = note_lets ["profile_answers",defaults;"excludes",forbidden] (rules >> result) in
      let read_row = note_lets ["name",field (Name "question_column");
                                "permits",Local ("words",[field (Name "permits_column")])]
                        (when_ (eq permits empty) (Syntax_error [name]) >> values) in
      let tsv = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Tsv"),"t") in
      let data = map row read_row (Project (tsv,"rows",file)) in
      let array = Let ("profile_column",columns,Standard (["Array";"of_list"],[data])) in
      let named = Together (["question_column",column (Text "question");"permits_column",column (Text "permits");
                             "excludes_column",column (Text "excludes")],array) in
      let find = Closure ([name],Exposed (exported (page_module "Tsv") "column",[file;name])) in
      verify "questions" (note_lets ["file",External (exported (page_module "Tables") "questions");"column",find] named)

    (** The selected profile initializes the array before any explicit answer is written. *)
    let style_operations ctx info verify env definitions =
      let name = Name "name" and style = Name "style" and profile = Name "profile" in
      let index = Name "index" and question = Name "question" and answer = Name "answer" in
      let questions = Name "questions" and value = Name "value" and exclusion = Name "exclusion" in
      let array op args = Standard (["Array";op],args) in
      let property item key = Project (type_path info "question",key,item) in
      let rule key = Project (type_path info "exclusion",key,exclusion) in
      let get items pos = array "get" [items;pos] in
      let entry = property (get questions index) in
      let answers = Project (type_path info "t","answers",style) in
      let result selected = Output (type_path info "t",["answers",selected]) in
      let lookup = Local ("index_of",[name]) in
      verify "count" (array "length" [questions]);
      let found = choose (string_equal (entry "name") name) index (Local ("search",[plus index (Number 1)])) in
      let search = choose (binary ">=" index (Name "count")) (Syntax_error [name]) found in
      verify "index_of" (Closure ([name],Recursion ("search",[index],search,Local ("search",[Number 0]))));
      let defaults = Standard (["List";"assoc_opt"],[profile;property question "profile_answers"]) in
      let select = Cases (defaults,[case (some answer) answer;case none (Syntax_error [profile])]) in
      verify "of_profile" (Closure ([profile],result (array "map" [Closure ([question],select);questions])));
      verify "default" (Closure ([unit],Local ("of_profile",[Text "jlreq-2020"])));
      verify "answer" (Closure ([style;name],get answers lookup));
      let permitted = Standard (["List";"mem"],[value;entry "permits"]) in
      let valid = when_ (Standard (["not"],[permitted])) (Syntax_error [value;name]) in
      let write = array "set" [Name "answers";index;value] >> result (Name "answers") in
      let copy = Let ("answers",array "copy" [answers],write) in
      verify "with_answer" (Closure ([style;name;value],Let ("index",lookup,valid >> copy)));
      let other = Local ("answer",[style;rule "other_question"]) in
      let excludes = both (string_equal (get answers index) (rule "owner_answer"))
                          (string_equal other (rule "other_answer")) in
      let failure = Syntax_error [property question "name";rule "owner_answer";rule "other_question";rule "other_answer"] in
      let each = Standard (["List";"iter"],[Closure ([exclusion],when_ excludes failure);property question "excludes"]) in
      verify "check" (Closure ([style],array "iteri" [Closure ([index;question],each);questions]));
      let set = Closure ([style;Tuple [name;value]],Local ("with_answer",[style;name;value])) in
      let apply = Standard (["List";"fold_left"],[set;Local ("of_profile",[profile]);Name "overrides"]) in
      let complete = Let ("style",apply,Local ("check",[style]) >> style) in
      match (named_binding definitions "build").vb_expr.exp_desc with
      | Texp_function ([{fp_arg_label=Optional "profile";fp_kind=Tparam_optional_default (key,start);_};
                        {fp_arg_label=Nolabel;fp_kind=Tparam_pat items;_}],Tfunction_body body) ->
          read ctx env (Text "jlreq-2020") start;
          read ctx (("profile",variable key) :: ("overrides",variable items) :: env) complete body
      | _ -> refuse "unexpected style parameters"

    (** Each scalar belongs to one nonempty slice with the supplied size and frame. *)
    let normalization ctx =
      let info = annotation (page_module "Normalize") "engines/ocaml/lib/normalize.ml" in
      let definitions = native_bindings info in
      let names = ["check_size";"check_measurements";"check_indivisible"] in
      let env = ("fail",diagnostic_helper info definitions) :: bindings_for definitions names in
      let verify = inspect {ctx with datum = model_path "frame"} env definitions in
      let text = Name "text" and cluster = Name "cluster" and size = Name "size" and what = Name "what" in
      let shaped key = Project (model_path "shaped_text",key,text) in
      let item key = Project (model_path "cluster",key,cluster) in
      let invert value = Standard (["not"],[value]) in
      let i32 value = Exposed (exported (page_module "Num") "is_i32",[value]) in
      let inline = Project (model_path "size","inline",size) and block = Project (model_path "size","block",size) in
      let small value = binary "<=" value (Number 0) in
      let positive = when_ (binary "||" (small inline) (small block)) (Syntax_error [what;inline;block]) in
      let fits = when_ (invert (both (i32 inline) (i32 block))) (Syntax_error [what]) in
      verify "check_size" (Closure ([what;size],positive >> fits));
      let model key = Exposed (exported (page_module "Model") key,[text;cluster]) in
      let fixed = binary "<>" (model "cluster_frame") (Tag ("Proportional",[])) in
      let first = Name "first" and second = Name "second" in
      let pair = Exposed (exported (page_module "Spec") "is_pair",[first;second]) in
      let reject = Failure_text
        "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key" in
      let chars = Exposed (exported utf8 "scalars",[Name "piece"]) in
      let check = Cases (chars,[
        case (Patterns [empty;entries [Any] empty]) unit;
        guard (entries [first;second] empty) (both fixed pair) unit;
        case (entries [Any;Any] Any) (when_ fixed reject)]) in
      verify "check_indivisible" (Closure ([text;cluster],Let ("piece",model "cluster_piece",check)));
      let source = shaped "source" and clusters = shaped "clusters" in
      let ordinal = Name "ordinal" and cursor = Name "cursor" and length = Name "length" in
      let offset = Standard (["!"],[cursor]) in
      let start = item "first" and stop = item "last" and advance = item "advance" in
      let edge pos = Exposed (exported utf8 "is_boundary",[source;pos]) in
      let fail test args = when_ test (Syntax_error (ordinal :: args)) in
      let override = Cases (item "size_override",[
        case (some size) (Local ("check_size",[Indexed_title ("cluster %d",ordinal);size]));case none unit]) in
      let visit = List.fold_right ( >> ) [
        fail (binary "<>" start offset) [start;offset];
        fail (binary "<=" stop start) [];fail (binary ">" stop length) [stop;length];
        fail (invert (edge start)) [start];fail (invert (edge stop)) [stop];
        fail (less advance (Number 0)) [advance];fail (invert (i32 advance)) [];override]
        (binary ":=" cursor stop) in
      let scan = Standard (["Array";"iteri"],[Closure ([ordinal;cluster],visit);clusters]) in
      let complete = when_ (binary "<>" offset length) (Syntax_error [offset;length]) in
      let bounds = note_lets ["length",string_length source;"cursor",Standard (["ref"],[Number 0])] (scan >> complete) in
      let valid = Standard (["ignore"],[Exposed (exported utf8 "length",[source])]) in
      verify "check_measurements" (Closure ([text],valid >> (Local ("check_size",[Text "the text";shaped "size"]) >> bounds)));
      let keys = Standard (["Array";"iter"],[Local ("check_indivisible",[text]);clusters]) in
      verify "check" (Closure ([text],Local ("check_measurements",[text]) >> keys))

    (** A pair crossing an otherwise valid cluster start still belongs to one layout item. *)
    let association_boundaries verify =
      let text = Name "text" and offset = Name "offset" and what = Name "what" in
      let field key = Project (model_path "shaped_text",key,text) in
      let source = field "source" and cluster = Name "cluster" in
      let absent = Standard (["not"],[Exposed (exported utf8 "is_boundary",[source;offset])]) in
      verify "check_boundary" (Closure ([text;what;offset],when_ absent (Syntax_error [what;offset])));
      let start = Project (model_path "cluster","first",cluster) in
      let begins = Standard (["Array";"exists"],[Closure ([cluster],eq start offset);field "clusters"]) in
      let either = binary "||" in
      let possible = either (eq offset (Number 0)) (either (eq offset (string_length source)) begins) in
      let before = Name "before" and after = Name "after" and first = Name "first" and second = Name "second" in
      let width = Name "width" and code = Name "code" in
      let args = [Nolabel,Tuple [before;after];Labelled "offset",first;Labelled "code",code;Labelled "width",width] in
      let left = choose (eq (plus first width) offset) (some code) before in
      let right = choose (eq first offset) (some code) after in
      let scan = Exposed (exported utf8 "fold",[Named_closure (args,Pair (left,right));Pair (none,none);source]) in
      let pair = Exposed (exported (page_module "Spec") "is_pair",[first;second]) in
      let listed = Cases (Pair (before,after),[case (Tuple [some first;some second]) pair;case Any falsehood]) in
      let allowed = both (Name "starts_cluster") (Standard (["not"],[listed])) in
      let body = Let ("starts_cluster",possible,Unpack (Tuple [before;after],scan,allowed)) in
      verify "cluster_boundary" (Closure ([text;offset],body))

    let association_parameters =
      [Labelled "first",Name "first";Labelled "last",Name "last";Nolabel,Name "ruby_kind";
       Nolabel,Name "annotation";Nolabel,Name "runs"]

    (** Check the independent base and reading cursors against their respective byte limits. *)
    let association_runs verify =
      let first = Name "first" and last = Name "last" and annotation = Name "annotation" in
      let reading = Name "reading" and runs = Name "runs" and kind = Name "ruby_kind" in
      let different = binary "<>" and either = binary "||" in
      let missing = page_failure (eq runs empty)
        "input.ruby-without-runs: ruby must contain at least one base-to-annotation run" in
      let group = eq kind (Label_edge (construct_path "ruby_kind","Group")) in
      let count = different (Standard (["List";"length"],[runs])) (Number 1) in
      let single = page_failure (both group count) "input.group-ruby-run-count: group ruby has exactly one run" in
      let a = Name "base_first" and b = Name "base_last" and c = Name "mark_first" and d = Name "mark_last" in
      let base = Name "base_cursor" and mark = Name "mark_cursor" in
      let get x = Standard (["!"],[x]) in
      let edge pos = Local ("cluster_boundary",[annotation;pos]) in
      let boundaries = Standard (["not"],[both (edge c) (edge d)]) in
      let uncovered = either (different a (get base)) (either (binary "<=" b a) (binary ">" b last)) in
      let gap = either (different c (get mark)) (either (binary "<=" d c) (either (binary ">" d reading) boundaries)) in
      let body = page_failure uncovered
        "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order" in
      let caption = page_failure gap
        "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation" in
      let step = body >> (caption >> (binary ":=" base b >> binary ":=" mark d)) in
      let run = Name "run" in
      let field key = Project (construct_path "ruby_run",key,run) in
      let advance = Unpack (Tuple [a;b],field "run_base",Unpack (Tuple [c;d],field "run_annotation",step)) in
      let visit = Standard (["List";"iter"],[Closure ([run],advance);runs]) in
      let final = page_failure (either (different (get base) last) (different (get mark) reading))
        "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely" in
      let cursors = Together (["base_cursor",Standard (["ref"],[first]);"mark_cursor",Standard (["ref"],[Number 0])],
                              visit >> final) in
      let extent = string_length (Project (model_path "shaped_text","source",annotation)) in
      verify "check_ruby_runs" (Named_closure (association_parameters,missing >> (single >> Let ("reading",extent,cursors))))

    let construct_part key = Project (construct_path "t",key,Name "construct")
    let payload_record kind fields = Tag (kind,[Record_pattern (payload_path kind,fields)])

    (** Every reading is checked before any base and a mono run must match both ends of one cluster. *)
    let annotation_checks verify =
      let text = Name "text" and item = Name "construct" and runs = Name "runs" in
      let annotation = Name "annotation" and kind = Name "ruby_kind" in
      let first = Name "first" and last = Name "last" in
      let measured = Exposed (exported (page_module "Normalize") "check",[annotation]) in
      let ruby = payload_record "Ruby" ["annotation",annotation;"ruby_kind",kind;"runs",runs] in
      let other name = payload_record name ["annotation",annotation] in
      let shared = Shared_patterns ("annotation",[other "Reference_mark";other "Script"]) in
      let rest = Patterns [Tag ("Emphasis_dots",[Any]);Tag ("Tate_chu_yoko",[]);Tag ("Warichu",[]);
                  Tag ("Formula",[]);Tag ("Furiwake",[Any]);Tag ("Jidori",[Any])] in
      let inspect = measured >> Named_call ("check_ruby_runs",association_parameters) in
      let range = Unpack (Tuple [first;last],construct_part "range",inspect) in
      let choices = Cases (construct_part "kind",[case ruby range;case shared measured;case rest unit]) in
      verify "check_annotation" (Closure ([item],choices));
      let run = Name "run" and tag = Name "kind" in
      let base = Project (construct_path "ruby_run","run_base",run) in
      let edge x = Local ("cluster_boundary",[text;x]) in
      let invert condition = Standard (["not"],[condition]) in
      let aligned = page_failure (invert (both (edge first) (edge last)))
        "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries" in
      let mono = eq tag (Label_edge (construct_path "ruby_kind","Mono")) in
      let cluster = Name "cluster" in
      let field name = Project (model_path "cluster",name,cluster) in
      let matches = Closure ([cluster],both (eq (field "first") first) (eq (field "last") last)) in
      let complete = Standard (["Array";"exists"],[matches;Project (model_path "shaped_text","clusters",text)]) in
      let single = page_failure (both mono (invert complete))
        "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster" in
      verify "check_ruby_base" (Closure ([text;tag;run],Unpack (Tuple [first;last],base,aligned >> single)))

    (** The second traversal checks individual bases before comparing any pair for a crossing. *)
    let shape_checks verify =
      let text = Name "text" and items = Name "constructs" and item = Name "construct" in
      let first = Name "first" and last = Name "last" and ordinal = Name "ordinal" in
      let length = Name "length" and runs = Name "runs" and kind = Name "ruby_kind" in
      let columns = Name "columns" and gap = Name "line_gap" and cells = Name "cells" in
      let furiwake = payload_record "Furiwake" ["columns",columns;"line_gap",gap] in
      let counts = when_ (less columns (Number 1)) (Syntax_error [ordinal;columns]) >>
        when_ (less gap (Number 0)) (Syntax_error [ordinal;gap]) in
      let valid = when_ (less cells (Number 1)) (Syntax_error [ordinal;cells]) in
      let ruby = payload_record "Ruby" ["ruby_kind",kind;"runs",runs] in
      let bases = Standard (["List";"iter"],[Local ("check_ruby_base",[text;kind]);runs]) in
      let rest = Patterns [Tag ("Reference_mark",[Any]);Tag ("Script",[Any]);Tag ("Emphasis_dots",[Any]);
                  Tag ("Tate_chu_yoko",[]);Tag ("Warichu",[]);Tag ("Formula",[])] in
      let payload = Cases (construct_part "kind",[case furiwake counts;
        case (payload_record "Jidori" ["cells",cells]) valid;case ruby bases;case rest unit]) in
      let either = binary "||" in
      let outside = either (binary ">=" first last) (binary ">" last length) in
      let location name pos = Local ("check_boundary",[text;Indexed_title ("construct %d's " ^ name,ordinal);pos]) in
      let edge pos = Local ("cluster_boundary",[text;pos]) in
      let splits = Standard (["not"],[both (edge first) (edge last)]) in
      let check = List.fold_right ( >> ) [
        when_ outside (Syntax_error [ordinal;first;last;length]);location "start" first;location "end" last;
        page_failure splits "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"] payload in
      let visit body = Standard (["Array";"iteri"],[
        Closure ([ordinal;item],Unpack (Tuple [first;last],construct_part "range",body));items]) in
      let index = Name "other_ordinal" and other = Name "other" in
      let a = Name "other_first" and b = Name "other_last" in
      let overlap i j k l = both (less i j) (both (less j k) (less k l)) in
      let crosses = either (overlap first a last b) (overlap a first b last) in
      let reject = page_failure (Name "crosses")
        "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross" in
      let compare = Unpack (Tuple [a;b],Project (construct_path "t","range",other),Let ("crosses",crosses,reject)) in
      let inner = Closure ([index;other],when_ (binary ">" index ordinal) compare) in
      let nesting = visit (Standard (["Array";"iteri"],[inner;items])) in
      let size = string_length (Project (model_path "shaped_text","source",text)) in
      let annotations = Standard (["Array";"iter"],[Name "check_annotation";items]) in
      verify "check_constructs" (Closure ([text;items],annotations >> Let ("length",size,visit check >> nesting)))

    (** Check the adjacent offsets and both counts using the identifiers from Paragraph. *)
    let break_checks info verify =
      let text = Name "text" and items = Name "constructs" and breaks = Name "breaks" in
      let offset = Name "offset" and position = Name "position" and message = Name "message" in
      let first = Name "first" and second = Name "second" and rest = Name "rest" in
      let aligned = Local ("cluster_boundary",[text;offset]) in
      verify "check_break_between_clusters" (Closure ([text;offset],
        page_failure (Standard (["not"],[aligned]))
          "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"));
      let cons x xs = Tag ("::",[x;xs]) in
      let pair = cons first (Alias (cons second Any,"rest")) in
      let same = eq (Local ("position",[first])) (Local ("position",[second])) in
      let advance = when_ same (Forward_message "message") >> Local ("check_unique",[position;message;rest]) in
      verify "check_unique" (Parameter_cases ([position;message],[pair,advance;Patterns [empty;cons Any empty],unit]));
      let columns = Name "columns" and last = Name "last" and count = Name "count" in
      let cluster = Name "cluster" and point = Name "point" and item = Name "construct" in
      let at = Project (type_path info "break_opportunity","offset",point) in
      let inside = both (less first at) (less at last) in
      let splits = Standard (["List";"filter"],[Closure ([point],inside);breaks]) in
      let stated = Standard (["List";"length"],[splits]) in
      let edge name = Project (model_path "cluster",name,cluster) in
      let covered = both (binary "<=" first (edge "first")) (binary "<=" (edge "last") last) in
      let step = Closure ([count;cluster],choose covered (plus count (Number 1)) count) in
      let source = Project (model_path "shaped_text","clusters",text) in
      let clusters = Standard (["Array";"fold_left"],[step;Number 0;source]) in
      let enough = page_failure (binary ">" columns (Name "clusters"))
        "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster" in
      let exact = page_failure (binary "<>" (Name "stated") (subtract columns (Number 1)))
        "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines" in
      let checked = Unpack (Tuple [first;last],construct_part "range",
        Let ("clusters",clusters,enough >> Let ("stated",stated,exact))) in
      let other = Patterns [Tag ("Ruby",[Any]);Tag ("Tate_chu_yoko",[]);Tag ("Warichu",[]);Tag ("Formula",[]);
        Tag ("Emphasis_dots",[Any]);Tag ("Jidori",[Any]);Tag ("Reference_mark",[Any]);Tag ("Script",[Any])] in
      let lines = payload_record "Furiwake" ["columns",columns] in
      let body = Cases (construct_part "kind",[case lines checked;case other unit]) in
      verify "check_furiwake_splits" (Closure ([text;breaks;items],
        Standard (["Array";"iter"],[Closure ([item],body);items])))

    (** Select whole tab clusters outside a stacked construct in the paragraph writing mode. *)
    let line_tabs verify =
      let text = Name "text" and items = Name "constructs" and mode = Name "writing_mode" in
      let index = Name "ordinal" and cluster = Name "cluster" and item = Name "construct" in
      let source = Project (model_path "shaped_text","clusters",text) in
      let count = Standard (["Array";"length"],[source]) in
      let outside = binary "||" (less index (Number 0)) (binary ">=" index count) in
      let vertical = eq mode (Label_edge (model_path "writing_mode","Vertical_rl")) in
      let stacked = Cases (construct_part "kind",[
        case (Patterns [Tag ("Warichu",[]);Tag ("Furiwake",[Any])]) truth;
        case (Tag ("Tate_chu_yoko",[])) vertical;
        case (Patterns [Tag ("Ruby",[Any]);Tag ("Formula",[]);Tag ("Emphasis_dots",[Any]);
          Tag ("Jidori",[Any]);Tag ("Reference_mark",[Any]);Tag ("Script",[Any])]) falsehood]) in
      let first = Name "first" and last = Name "last" in
      let edge key = Project (model_path "cluster",key,cluster) in
      let inside = both (binary "<=" first (edge "first")) (binary "<=" (edge "last") last) in
      let covered = Unpack (Tuple [first;last],construct_part "range",both (Name "stacked") inside) in
      let holds = Closure ([item],Let ("stacked",stacked,covered)) in
      let available = Standard (["not"],[Standard (["Array";"exists"],[holds;items])]) in
      let piece = Exposed (exported (page_module "Model") "cluster_piece",[text;cluster]) in
      let sign = both (string_equal piece (Text "\t")) available in
      let detect = Let ("cluster",Standard (["Array";"get"],[source;index]),sign) in
      verify "line_tab_in" (Closure ([text;items;mode;index],choose outside falsehood detect))

    (** Consume the sorted mandatory prefix before counting the cluster at the new offset. *)
    let tab_supply info verify =
      let text = Name "text" and breaks = Name "breaks" and items = Name "constructs" in
      let mode = Name "writing_mode" and stops = Name "tab_stops" and point = Name "opportunity" in
      let edge key = Project (type_path info "break_opportunity",key,point) in
      let mandatory = eq (edge "kind") (Label_edge (type_path info "break_kind","Mandatory")) in
      let select = Closure ([point],choose mandatory (some (edge "offset")) none) in
      let offsets = Standard (["List";"filter_map"],[select;breaks]) in
      let supply = Standard (["List";"length"],[stops]) in
      let cuts = Name "boundaries" and signs = Name "signs" and offset = Name "offset" and rest = Name "rest" in
      let cluster = Name "cluster" and index = Name "ordinal" and reach = Local ("reach",[unit]) in
      let start = Project (model_path "cluster","first",cluster) in
      let reset = binary ":=" signs (Number 0) >> (binary ":=" cuts rest >> reach) in
      let scan = Cases (Standard (["!"],[cuts]),[
        guard (Tag ("::",[offset;rest])) (binary "<=" offset start) reset;case Any unit]) in
      let over = page_failure (binary ">" (Standard (["!"],[signs])) (Name "supply"))
        "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line" in
      let sign = Local ("line_tab_in",[text;items;mode;index]) in
      let count = when_ sign (Standard (["incr"],[signs]) >> over) in
      let visit = Closure ([index;cluster],Helper (Recursive,"reach",scan,reach >> count)) in
      let source = Project (model_path "shaped_text","clusters",text) in
      let loop = Standard (["Array";"iteri"],[visit;source]) in
      let init x = Standard (["ref"],[x]) in
      let body = Let ("supply",supply,Let ("boundaries",init offsets,Let ("signs",init (Number 0),loop))) in
      verify "check_tab_stop_supply" (Closure ([text;breaks;items;mode;stops],body))

    (** The requested class must occur in the literal listings or, when empty, the width fold. *)
    let math_lookup ctx =
      let info = annotation (page_module "Spec") "engines/ocaml/lib/spec.ml" in
      let definitions = native_bindings info in
      let names = ["ideograph";"is_ideograph";"listings";"folding_target"] in
      let verify = inspect ctx (bindings_for definitions names) definitions in
      verify "math_symbol" (Number 17);
      verify "math_operator" (Number 18);
      verify "ideograph" (Number 19);
      let scalar = Name "scalar" and klass = Name "klass" and entry = Name "entry" in
      let literal = Name "literal" and folded = Name "folded" in
      let lookup key = Local ("listings",[key;Number 0]) in
      let listed rows =
        let field = Project (type_path info "listing","listing_class",entry) in
        Standard (["List";"exists"],[Closure ([entry],eq field klass);rows]) in
      let fallback = Cases (Local ("folding_target",[scalar]),[
        case (some folded) (listed (lookup folded));case none falsehood]) in
      let choose_key = choose (binary "<>" literal empty) (listed literal) fallback in
      let special = both (eq klass (Name "ideograph")) (Local ("is_ideograph",[scalar])) in
      let body = choose special truth (Let ("literal",lookup scalar,choose_key)) in
      verify "single_has_class" (Closure ([scalar;klass],body))

    (** Check the measured width before decoding the unique scalar of a cluster. *)
    let math_scalar ctx =
      let info = annotation (page_module "Model") "engines/ocaml/lib/model.ml" in
      let text = Name "text" and cluster = Name "cluster" and scalar = Name "scalar" in
      let endpoint key = Project (type_path info "cluster",key,cluster) in
      let source = Project (type_path info "shaped_text","source",text) in
      let first = endpoint "first" and width = Name "width" and length = Name "length" in
      let lead = char_code (Standard (["String";"get"],[source;first])) in
      let size = Exposed (exported utf8 "lead_length",[lead]) in
      let decode = Exposed (exported utf8 "decode",[source;first]) in
      let take = Unpack (Tuple [scalar;Any],decode,some scalar) in
      let select = Cases (size,[guard (some length) (eq length width) take;case Any none]) in
      let body = Let ("width",binary "-" (endpoint "last") first,
        choose (binary "<=" width (Number 0)) none select) in
      inspect ctx [] (native_bindings info) "single_scalar" (Closure ([text;cluster],body))

    (** Resolve the two class constants and the disjunction in the construct module. *)
    let math_predicates ctx =
      let info = annotation (page_module "Construct") "engines/ocaml/lib/construct.ml" in
      let definitions = native_bindings info in
      let verify = inspect ctx (bindings_for definitions ["is_math_symbol";"is_math_operator"]) definitions in
      let scalar = Name "scalar" and spec = exported (page_module "Spec") in
      let member key = Closure ([scalar],Exposed (spec "single_has_class",[scalar;External (spec key)])) in
      verify "is_math_symbol" (member "math_symbol");
      verify "is_math_operator" (member "math_operator");
      let admits key = Local (key,[scalar]) in
      verify "is_math_token" (Closure ([scalar],binary "||" (admits "is_math_symbol") (admits "is_math_operator")))

    (** Find the first cluster that starts at or after the byte offset, or return the count. *)
    let cluster_ordinal info verify =
      let paragraph = Name "paragraph" and offset = Name "offset" and index = Name "index" in
      let clusters = Name "clusters" and count = Name "count" in
      let text = Project (type_path info "t","text",paragraph) in
      let source = Project (model_path "shaped_text","clusters",text) in
      let current = Standard (["Array";"get"],[clusters;index]) in
      let first = Project (model_path "cluster","first",current) in
      let step = Local ("search",[plus index (Number 1)]) in
      let body = choose (binary ">=" index count) count (choose (binary ">=" first offset) index step) in
      let loop = Recursion ("search",[index],body,Local ("search",[Number 0])) in
      let setup = ["clusters",source;"count",Standard (["Array";"length"],[clusters])] in
      verify "cluster_index_at_or_after" (Closure ([paragraph;offset],note_lets setup loop))

    (** Both neighbors can license a formula split, but only for a single scalar. *)
    let formula_checks verify =
      let text = Name "text" and cluster = Name "cluster" and value = Name "scalar" in
      let single = Exposed (exported (page_module "Model") "single_scalar",[text;cluster]) in
      let token = Exposed (exported (page_module "Construct") "is_math_token",[value]) in
      let selected = Cases (single,[case (some value) token;case none falsehood]) in
      verify "is_math_token_cluster" (Closure ([text;cluster],selected));
      let offset = Name "offset" in
      let matches key = eq (Project (model_path "cluster",key,cluster)) offset in
      let touches = binary "||" (matches "last") (matches "first") in
      let holds = Closure ([cluster],both touches (Local ("is_math_token_cluster",[text;cluster]))) in
      let source = Project (model_path "shaped_text","clusters",text) in
      verify "beside_a_math_token" (Closure ([text;offset],Standard (["Array";"exists"],[holds;source])))

    (** Read the strict interval test, including the separate interval of each ruby run. *)
    let refusal_shapes verify =
      let text = Name "text" and offset = Name "offset" and item = Name "construct" in
      let first = Name "first" and last = Name "last" and runs = Name "runs" and run = Name "run" in
      let inside = Closure ([Tuple [first;last]],both (less first offset) (less offset last)) in
      let contains range = Local ("inside",[range]) in
      let whole = contains (construct_part "range") in
      let fixed = Patterns [Tag ("Tate_chu_yoko",[]);Tag ("Jidori",[Any]);
        Tag ("Reference_mark",[Any]);Tag ("Script",[Any])] in
      let formula = both whole (Standard (["not"],[Local ("beside_a_math_token",[text;offset])])) in
      let base = Project (construct_path "ruby_run","run_base",run) in
      let ruby = Standard (["List";"exists"],[Closure ([run],contains base);runs]) in
      let rest = Patterns [Tag ("Warichu",[]);Tag ("Emphasis_dots",[Any]);Tag ("Furiwake",[Any])] in
      let body = Cases (construct_part "kind",[case fixed whole;case (Tag ("Formula",[])) formula;
        case (payload_record "Ruby" ["runs",runs]) ruby;case rest falsehood]) in
      verify "construct_blocks_break" (Closure ([text;offset;item],Let ("inside",inside,body)))

    (** Check the filter before the minimum so that legal opportunities cannot obscure a refusal. *)
    let refusal_minimum info verify =
      let text = Name "text" and items = Name "constructs" and breaks = Name "breaks" in
      let point = Name "opportunity" and least = Name "least" and first = Name "first" and rest = Name "rest" in
      let at entry = Project (type_path info "break_opportunity","offset",entry) in
      let blocks = Local ("construct_blocks_break",[text;at point]) in
      let held = Closure ([point],Standard (["Array";"exists"],[blocks;items])) in
      let filtered = Standard (["List";"filter"],[held;breaks]) in
      let step = Closure ([least;point],binary "min" least (at point)) in
      let found = Standard (["List";"fold_left"],[step;at first;rest]) in
      let body = Cases (filtered,[case empty none;case (Tag ("::",[first;rest])) (some found)]) in
      verify "least_refused_break" (Closure ([text;breaks;items],body))

    (** Only the completed list can supply tabs or cause an in-band refusal. *)
    let paragraph_result info =
      let text = Name "text" and items = Name "constructs" and breaks = Name "completed" in
      let measure = Name "line_extent" and stops = Name "tab_stops" and mode = Name "writing_mode" in
      let widow = Name "widow" and minimum = Name "minimum" and offset = Name "offset" in
      let checked = Cases (widow,[
        guard (Tag ("Minimum_clusters",[minimum])) (less minimum (Number 1)) (Syntax_error [minimum]);
        case (Patterns [Tag ("Minimum_clusters",[Any]);Tag ("No_widow",[])]) unit]) in
      let reason = Raised_value (local_exception info "Break_inside_construct",offset) in
      let refused = Cases (Local ("least_refused_break",[text;breaks;items]),[
        case (some offset) (Standard (["raise"],[reason]));case none unit]) in
      let vector entries = Standard (["Array";"of_list"],[entries]) in
      let result = Output (type_path info "t",["text",text;"line_extent",measure;"on_grid",falsehood;
        "breaks",vector breaks;"constructs",items;"tab_stops",vector stops;
        "first_line_indent",Name "first_line_indent";"alignment",Name "alignment";"widow",widow;"writing_mode",mode]) in
      let stop = Name "stop" in
      let position value = Project (type_path info "tab_stop","position",value) in
      let left = Name "left" and right = Name "right" in
      let order = Closure ([left;right],binary "compare" (position left) (position right)) in
      let sorted = Standard (["List";"sort"],[order;stops]) in
      let positive = when_ (binary "<=" (position stop) (Number 0)) (Syntax_error [position stop]) in
      let inside = page_failure (binary ">=" (position stop) measure)
        "input.tab-stop-outside-line: tab stops must be inside the line extent" in
      let visit = Standard (["List";"iter"],[Closure ([stop],positive >> inside);stops]) in
      let distinct = Local ("check_unique",[Closure ([stop],position stop);
        Text "input.duplicate-tab-stop: tab stop positions must be unique";stops]) in
      let supply = Local ("check_tab_stop_supply",[text;breaks;items;mode;stops]) in
      Let ("tab_stops",sorted,List.fold_right ( >> ) [visit;distinct;supply;checked;refused] result)

    (** Validate the declared list before appending or changing the mandatory terminal break. *)
    let paragraph_build info verify =
      let text = Name "text" and items = Name "constructs" and breaks = Name "breaks" in
      let width = Name "line_extent" and indent = Name "first_line_indent" and length = Name "length" in
      let optional key value = Optional key,Default_parameter (Name key,value) in
      let arguments = [Labelled "text",text;Labelled "line_extent",width;
        optional "breaks" empty;optional "constructs" empty;optional "tab_stops" empty;
        optional "first_line_indent" (Number 0);optional "alignment" (Label_edge (type_path info "alignment","Justify"));
        optional "widow" (Tag ("No_widow",[]));optional "writing_mode" (Label_edge (model_path "writing_mode","Horizontal_tb"));
        Nolabel,unit] in
      let kind = type_path info "break_opportunity" in
      let opportunity = Name "opportunity" and left = Name "left" and right = Name "right" in
      let byte point = Project (kind,"offset",point) in
      let offset = byte opportunity in
      let over = when_ (binary ">" offset length) (Syntax_error [offset;length]) in
      let valid = Local ("check_boundary",[text;Text "a break";offset]) in
      let edge = Local ("check_break_between_clusters",[text;offset]) in
      let each body = Closure ([opportunity],body) in
      let visit = Standard (["List";"iter"],[each (over >> (valid >> edge));breaks]) in
      let positive = Standard (["List";"filter"],[each (binary ">" offset (Number 0));breaks]) in
      let order = Closure ([left;right],binary "compare" (byte left) (byte right)) in
      let sorted = Standard (["List";"sort"],[order;positive]) and stated = Name "sorted" in
      let distinct = Local ("check_unique",[each offset;
        Text "input.duplicate-break: each byte offset may carry only one break kind";stated]) in
      let terminal = Standard (["List";"exists"],[each (eq offset length);stated]) in
      let mandatory = Label_edge (type_path info "break_kind","Mandatory") in
      let mark = Update (kind,opportunity,"kind",mandatory) in
      let upgrade = Standard (["List";"map"],[each (choose (eq offset length) mark opportunity);stated]) in
      let extra = Output (kind,["offset",length;"kind",mandatory]) in
      let complete = choose (Name "terminal_stated") upgrade (binary "@" stated (Tag ("::",[extra;empty]))) in
      let splits = Local ("check_furiwake_splits",[text;stated;items]) in
      let prepared = Let ("completed",complete,splits >> paragraph_result info) in
      let ordered = Let ("sorted",sorted,distinct >> Let ("terminal_stated",terminal,prepared)) in
      let size = string_length (Project (model_path "shaped_text","source",text)) in
      let process = Local ("check_constructs",[text;items]) >> Let ("length",size,visit >> ordered) in
      let array = Standard (["Array";"of_list"],[items]) in
      let normalized = Exposed (exported (page_module "Normalize") "check",[text]) in
      let positive = when_ (binary "<=" width (Number 0)) (Syntax_error [width]) in
      let invalid = binary "||" (less indent (Number 0)) (binary ">=" indent width) in
      let fits = page_failure invalid
        "input.invalid-indent: the first line indent must be non-negative and smaller than the measure" in
      let build = List.fold_right ( >> ) [normalized;positive;fits] (Let ("constructs",array,process)) in
      verify "build" (Named_closure (arguments,build))

    let association_checks ctx =
      let info = annotation (page_module "Paragraph") "engines/ocaml/lib/paragraph.ml" in
      let definitions = native_bindings info in
      let names = ["check_boundary";"cluster_boundary";"check_ruby_runs";"check_annotation";"check_ruby_base";
        "check_constructs";"check_break_between_clusters";"check_unique";"check_furiwake_splits";
        "line_tab_in";"check_tab_stop_supply";"is_math_token_cluster";"beside_a_math_token";
        "construct_blocks_break";"least_refused_break"] in
      let env = ("fail",diagnostic_helper info definitions) :: bindings_for definitions names in
      let verify = inspect {ctx with datum = construct_path "kind"} env definitions in
      association_boundaries verify;
      association_runs verify;
      annotation_checks verify;
      shape_checks verify;
      break_checks info verify;
      line_tabs verify;
      tab_supply info verify;
      cluster_ordinal info verify;
      formula_checks verify;
      refusal_shapes verify;
      refusal_minimum info verify;
      paragraph_build info (inspect {ctx with datum = type_path info "widow"} env definitions)

    let style_values ctx =
      let info = annotation (page_module "Style") "engines/ocaml/lib/style.ml" in
      let definitions = native_bindings info in
      let names = ["profile_columns";"words";"split_on";"exclusions_of_text";"questions";"count";
                   "index_of";"of_profile";"answer";"with_answer";"check"] in
      let env = ("fail",diagnostic_helper info definitions) :: bindings_for definitions names in
      let verify = inspect ctx env definitions in
      style_columns info verify;
      style_questions info verify;
      style_operations ctx info verify env definitions

    (** Both spellings select the same named profile and every other key supplies a string override. *)
    let style_reader ctx env definitions =
      let value = Name "value" and profile = Name "profile" and fields = Name "fields" in
      let item = Name "item" and name = Name "name" and setting = Name "setting" and answer = Name "answer" in
      let build overrides = Profile_call (exported (page_module "Style") "build",profile,overrides) in
      let string input = member "string_value" [input] in
      let select = Cases (string item,[
        case (some profile) profile; case none (Failure_text "the style's profile is not a string")]) in
      let lookup = Standard (["List";"assoc_opt"],[Text "profile";fields]) in
      let base = Cases (lookup,[case none (Text "jlreq-2020");case (some item) select]) in
      let override = Cases (string setting,[
        case (some answer) (some (Pair (name,answer)));case none (Syntax_error [name])]) in
      let read = Branch (string_equal name (Text "profile"),none,Some override) in
      let entries = Standard (["List";"filter_map"],[Closure ([Tuple [name;setting]],read);fields]) in
      let settings = note_lets ["profile",base;"overrides",entries] (build (Name "overrides")) in
      let invalid = Failure_text "style is neither a profile name nor a set of settings" in
      let object_ = Cases (member "object_value" [value],[case none invalid;case (some fields) settings]) in
      let result = Cases (string value,[case (some profile) (build empty);case none object_]) in
      inspect ctx env definitions "style_of_json" (Closure ([value],result))

    let construct_reader ctx expected definitions =
      let names = ["closed";"required";"fail";"non_negative";"object_field";"range_field";"array_field";
                   "size_of_json";"frame_of_string";"cluster_of_json";"string_field";"integer_field";
                   "ruby_kind_of_string";"one_scalar";"shaped_text_of_json";"construct_of_json";
                   "check_construct";"measured_field";"optional_array";"break_of_json";"tab_stop_of_json";
                   "integer";"writing_mode_of_string";"style_of_json"] in
      let env = ("Expected",expected) :: bindings_for definitions names in
      let ctx = { ctx with datum = construct_path "kind" } in
      let verify name inputs body =
        let binding = named_binding definitions name in
        match binding.vb_expr.exp_desc with
        | Texp_function ({fp_arg_label=Labelled "document";fp_kind=Tparam_pat document;_} :: args,Tfunction_body actual) ->
            let scope = bind ctx env (Name "document") document in
            read ctx (parameters ctx scope inputs args) body actual
        | _ -> refuse "reader construct arguments differ" in
      annotation_reader ctx env definitions;
      break_reader ctx env definitions;
      tab_stop_reader ctx env definitions;
      normalization ctx;
      association_checks ctx;
      math_lookup ctx;
      math_scalar ctx;
      math_predicates ctx;
      style_values ctx;
      style_reader ctx env definitions;
      verify "construct_of_json" [Name "value"] construct_body;
      verify "check_construct" [Name "source";Name "value"] construct_ranges;
      verify "optional_fields" [Name "source";Name "body"] optional_inputs

    (** Resolve the running offset, each projection and the complete source check. *)
    let cluster_coverage =
      let model = Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Model") in
      let projection key = Project (Path.Pdot (model,"cluster"),key,Name "cluster") in
      let source = Name "source" and expected = Name "expected" and item = Name "item" in
      let first = projection "first" and last = projection "last" in
      let edge = Exposed (exported utf8 "is_boundary",[source;last]) in
      let small key = binary "<=" (Project (size_path,key,Name "size")) (Number 0) in
      let disjoin = binary "||" in
      let size = Closure ([Name "size"],disjoin (small "inline") (small "block")) in
      let invalid = Options (falsehood,size,projection "size_override") in
      let reject = disjoin (binary "<>" first expected) (disjoin (binary "<=" last expected)
          (disjoin (Standard (["not"],[edge])) invalid)) in
      let check = page_failure reject "invalid measured range" >> last in
      let read = Let ("cluster",Local ("cluster_of_json",[item]),check) in
      let step = Closure ([expected;item],Open_model read) in
      let entries = Local ("array_field",[Text "request";Name "body";Text "clusters"]) in
      let total = Standard (["List";"fold_left"],[Name "next";Number 0;entries]) in
      let complete = page_failure (binary "<>" (Name "last") (string_length source)) "incomplete coverage" in
      Let ("next",step,Let ("last",total,complete))

    (** The paragraph and document call the same coverage check with the actual source and fields. *)
    let measured_reader ctx info definitions =
      cluster_reader ctx definitions;
      let modules = List.filter_map (fun item -> match item.str_desc with
        | Tstr_module {mb_id=Some id;_} when Ident.name id = "Expected" -> Some id
        | _ -> None) (implementation info).str_items in
      let expected = match modules with [id] -> id | _ -> refuse "reader Expected identity differs" in
      construct_reader ctx expected definitions;
      let names = ["measured_field";"fail";"closed";"string_field";"required";"frame_of_string";
                   "array_field";"cluster_of_json";"optional_fields"] in
      let env = ("Expected",expected) :: bindings_for definitions names in
      let body = Name "body" and size = Name "size" and key = Name "key" in
      let field message expr = Local ("field",[Text message;Closure ([unit],expr)]) in
      let keys = ["source";"size";"frame";"clusters";"line_extent";"breaks";"constructs";"tab_stops";
                  "first_line_indent";"alignment";"widow_minimum_clusters";"writing_mode";"style"] in
      let closed = field "unexpected request field" (object_keys "request" body keys) in
      let get reader key = Local (reader,[Text "request";body;Text key]) in
      let source = field "request source must be a string" (get "string_field" "source") in
      let empty = Standard (["Option";"is_none"],[member "object_value" [size]]) in
      let shape = page_failure empty "expected a size" >> (object_keys "size" size ["inline";"block"] >> size) in
      let dimensions = field "invalid request size" (Let ("size",get "required" "size",shape)) in
      let value = Name "value" and reason = Name "reason" in
      let valid = Options (falsehood,Set_member ("Expected","positive"),member "member" [key;value]) in
      let unit_check = Closure ([value;key;reason],when_ (Standard (["not"],[valid])) (Field_failure "reason")) in
      let positive input name message = Local ("positive",[input;Text name;Text message]) in
      let frame = Local ("frame_of_string",[Text "request";get "string_field" "frame"]) in
      let actions = [positive size "inline" "invalid size inline";positive size "block" "invalid size block";
                     field "invalid request frame" (Standard (["ignore"],[frame]));
                     field "invalid request clusters" cluster_coverage;
                     positive body "line_extent" "invalid line_extent"] in
      let finish = Measured_call ("optional_fields",Name "document",[Name "source";body]) in
      let values = note_lets ["source",source;"size",dimensions;"positive",unit_check]
          (List.fold_right ( >> ) actions finish) in
      let fields = Let ("field",Name "measured_field",closed >> values) in
      let binding = named_binding definitions "measured_fields" in
      match binding.vb_expr.exp_desc with
      | Texp_function ([{fp_arg_label=Labelled "document";fp_kind=Tparam_pat document;_};input],Tfunction_body actual) ->
          let scope = bind ctx env (Name "document") document in
          read ctx (parameters ctx scope [body] [input]) fields actual
      | _ -> refuse "reader measured fields differ"

    (** Select the area before the field handler and keep the order of the source array. *)
    let note_array info =
      let input = Name "note" and plan = Name "plan" and mode = Name "mode" in
      let kind name = eq (member "member_string" [Text "kind";input]) (some (Text name)) in
      let select = Closure ([Name "grid"],Project (type_path info "page_grid","band",Name "grid")) in
      let missing = Line_failure "line %d: a parallel note requires a reserved area on the page" in
      let available = Cases (Standard (["Option";"bind"],[plan;select]),
                             [case none missing;case (some (Name "band")) (some (Name "band"))]) in
      let side = Name "side" in
      let mismatch = binary "<>" side (string_equal mode (Text "vertical-rl")) in
      let reason = choose side (Text "a sidenote requires a vertical page")
                               (Text "a footnote requires a horizontal page") in
      let invalid = binary "||" (Standard (["Option";"is_none"],[plan])) mismatch in
      let ordinary = Let ("side",kind "sidenote",when_ invalid (Line_reason reason) >> none) in
      let read_note = Local ("read_note",[Name "number";mode;Name "measure";Name "area";input]) in
      let read = Let ("area",choose (kind "parallel") available ordinary,read_note) in
      Standard (["List";"map"],[Closure ([input],read);Local ("items",[Text "notes"])])

    (** The inner handler groups note and mark errors before the measured paragraph is checked. *)
    let note_reader ctx info definitions env =
      let number = Name "number" and mode = Name "mode" and width = Name "width" and area = Name "area" in
      let input = Name "value" and measure = Name "measure" and parallel = Name "parallel" and side = Name "side" in
      let choice p s f = choose parallel (Text p) (choose side (Text s) (Text f)) in
      let kind = choice "parallel" "sidenote" "footnote" in
      let invalid = choice "invalid parallel note" "invalid sidenote" "invalid footnote" in
      let band em extent = Typed_pattern (type_path info "parallel_area",
          Tag ("Parallel_area",[Any;em;extent;Any;Any;Any;Any])) in
      let span = Cases (area,[case (some (band Any width)) width;case none measure]) in
      let field obj value name = Local ("string_field",[Text obj;value;Text name]) in
      let required obj value name = Local ("required",[Text obj;value;Text name]) in
      let typed = string_equal (field "note" input "kind") (Name "kind") in
      let known = object_keys "note" input ["kind";"id";"text";"anchor"] in
      let check_kind = when_ (Standard (["not"],[typed])) (Failure_text "invalid note") in
      let body = Name "text" and cell = Name "cell" and em = Name "em" and anchor = Name "anchor" in
      let dimensions = required "note" body "size" in
      let size = Local ("integer_field",[Text "size";dimensions;Text "inline"]) in
      let conflict = Options (falsehood,Closure ([band em Any],binary "<>" em cell),area) in
      let check_cell = page_failure (binary "||" (binary "<=" cell (Number 0)) conflict) "invalid note cell" in
      let fields = object_keys "anchor" anchor ["block_id";"offset"] in
      let blank value = string_equal value (Text "") in
      let id = Name "id" and target = Name "target" and byte = Name "byte" and block = Name "block" in
      let present = page_failure (binary "||" (blank id) (blank target)) "empty identifier" in
      let string value = Tag ("String",[value]) in
      let members = [named "kind" (string (Text "paragraph"));named "id" (string id);named "text" body] in
      let note = Let ("block",Tag ("Object",[entries members empty]),Tuple [block;target;byte;binary "mod" measure cell]) in
      let mark = Let ("target",field "anchor" anchor "block_id",present >> Let ("byte",Local ("anchor_offset",[anchor]),note)) in
      let validate = check_cell >> Let ("anchor",required "note" input "anchor",fields >> mark) in
      let read = note_lets ["id",field "note" input "id";"text",required "note" input "text";"cell",size] validate in
      let raw = Local ("document_field",[number;Name "invalid";Closure ([unit],known >> (check_kind >> read))]) in
      let inset = Name "inset" and length = Name "source_end" and key = Name "key" and text = Name "input" in
      let extent = Standard (["max"],[Number 1;subtract measure inset]) in
      let paragraph = Local ("document_block",[number;mode;extent;block]) in
      let check_source = when_ (eq length (Number 0)) (Line_reason (Name "invalid")) in
      let names = ["target";"byte";"inset";"source_end";"parallel"] in
      let record = Output (type_path info "note_mark",List.map (fun name -> name,Name name) names) in
      let result = Unpack (Tuple [key;Tuple [Any;length;text]],paragraph,check_source >> Tuple [key;record;text]) in
      let decoded = Unpack (Tuple [block;target;byte;inset],raw,result) in
      let settings = note_lets ["kind",kind;"invalid",invalid;"measure",span] decoded in
      let context = Together (["parallel",Standard (["Option";"is_some"],[area]);
                               "side",string_equal mode (Text "vertical-rl")],settings) in
      inspect ctx env definitions "read_note" (Closure ([number;mode;measure;area;input],context))

    (** Check the page on the first element of each array and retain the field-specific diagnostic. *)
    let paged_array name reader required invalid =
      let item = Name "item" in
      let missing = when_ (Standard (["Option";"is_none"],[Name "plan"])) (Line_failure required) in
      let read = Local ("field",[Text invalid;Closure ([unit],Local (reader,[item]))]) in
      Standard (["List";"map"],[Closure ([item],missing >> read);Local ("items",[Text name])])

    (** Resolve every mark against the same closed object, preserving its original byte. *)
    let anchored kind fields id target offset rest =
      let input = Name "value" and anchor = Name "anchor" in
      let string obj value key = Local ("string_field",[Text obj;value;Text key]) in
      let present key message = page_failure (string_equal (Name key) (Text "")) message in
      let known = object_keys kind input fields in
      let valid = present id (kind ^ " id must be non-empty") in
      let mark = Local ("required",[Text kind;input;Text "anchor"]) in
      let closed = object_keys "anchor" anchor ["block_id";"offset"] in
      let byte = Let (offset,Local ("anchor_offset",[anchor]),rest) in
      let pointed = Let (target,string "anchor" anchor "block_id",present target "empty identifier" >> byte) in
      Closure ([input],known >> Let (id,string kind input "id",valid >> Let ("anchor",mark,closed >> pointed)))

    let attachment_gap kind value = Standard (["Option";"map"],[Local ("non_negative",[Text "gap"]);
                                  Local ("object_field",[Text kind;value;Text "gap"])])

    (** Keep both axes and weights positive before checking the optional side and clearance. *)
    let picture_reader info =
      let input = Name "value" and size = Name "dimensions" and pair = Name "pair" in
      let field key = Local ("object_field",[Text "illustration";input;Text key]) in
      let dimensions = Local ("size_of_json",[Text "illustration";Local ("required",[Text "illustration";input;Text "size"])]) in
      let weight = Cases (field "weight",[case none (Pair (Number 2,Number 1));
        case (some pair) (Local ("range_of_json",[Text "weight";pair]))]) in
      let component key = Project (model_path "size",key,size) in
      let small a b = binary "<=" (binary "min" a b) (Number 0) in
      let invalid = binary "||" (small (component "inline") (component "block")) (small (Name "inside") (Name "outside")) in
      let check_size = page_failure invalid "nonpositive illustration size or weight" in
      let opts = Name "opts" and side = Name "side" and least = Name "least" in
      let keys = object_keys "wrap" opts ["side";"gap";"minimum_cells"] in
      let edge = Local ("string_field",[Text "wrap";opts;Text "side"]) in
      let known = Standard (["List";"mem"],[side;entries [Text "inline-start";Text "inline-end"] empty]) in
      let check_edge = page_failure (Standard (["not"],[known])) "invalid illustration side" in
      let minimum = Text "minimum_cells" in
      let specified = Local ("object_field",[Text "wrap";opts;minimum]) in
      let count = Default_value (Standard (["Option";"map"],[Local ("integer",[minimum]);specified]),Number 9) in
      let positive = page_failure (binary "<=" least (Number 0)) "minimum_cells must be positive" in
      let settings = note_lets ["spacing",attachment_gap "wrap" opts;"least",count]
                       (positive >> Tuple [side;Name "spacing";least]) in
      let wrap = Closure ([opts],keys >> Let ("side",edge,check_edge >> settings)) in
      let fields = ["picture_id";"paragraph_id";"offset";"dimensions";"inside";"outside";"wrap"] in
      let record = Output (type_path info "picture",List.map (fun name -> name,Name name) fields) in
      let placed = Let ("wrap",Standard (["Option";"map"],[wrap;field "wrap"]),record) in
      let body = Let ("dimensions",dimensions,Unpack (Tuple [Name "inside";Name "outside"],weight,check_size >> placed)) in
      anchored "illustration" ["id";"anchor";"size";"weight";"wrap"] "picture_id" "paragraph_id" "offset" body

    (** Reduce caption and header depths separately and preserve the order of every data row. *)
    let table_reader info =
      let input = Name "value" and item = Name "item" and n = Name "n" and depth = Name "depth" in
      let positive = Closure ([item],Let ("n",Local ("integer",[Text "table extent";item]),
                         page_failure (binary "<=" n (Number 0)) "table extent must be positive" >> n)) in
      let width = Local ("positive",[Local ("required",[Text "table";input;Text "inline"])]) in
      let array key = Local ("optional_array",[Text "table";input;key]) in
      let step = Closure ([depth;item],plus depth (Local ("positive",[item]))) in
      let group = Closure ([Name "name"],Standard (["List";"fold_left"],[step;Number 0;array (Name "name")])) in
      let total name = name,Local ("group",[Text name]) in
      let rows = Standard (["List";"map"],[Name "positive";array (Text "rows")]) in
      let valid = page_failure (Standard (["List";"is_empty"],[Name "data_rows"])) "a table needs a data row" in
      let key = Name "key" and normal = Name "normal" and extra = Name "extra" and selected = Name "selected" in
      let get = choose (member "has" [key;input]) (Local ("string_field",[Text "table";input;key])) normal in
      let other = choose (string_equal selected extra) truth (Failure_text "invalid table choice") in
      let choice = Closure ([key;normal;extra],Let ("selected",get,choose (string_equal selected normal) falsehood other)) in
      let pick name a b = Local ("choice",[Text name;Text a;Text b]) in
      let fields = ["table_id";"reference";"mark_byte";"width";"caption";"header";"data_rows";"space";"every";"both"] in
      let record = Output (type_path info "dividable",List.map (fun name -> name,Name name) fields) in
      let settings = note_lets ["space",attachment_gap "table" input;"choice",choice;
                                "every",pick "repeat_header" "page" "every";"both",pick "split_rule" "continuation" "both"] record in
      let groups = Together ([total "caption";total "header"],Let ("data_rows",rows,valid >> settings)) in
      let body = note_lets ["positive",positive;"width",width;"group",group] groups in
      let keys = ["id";"anchor";"inline";"caption";"header";"rows";"gap";"repeat_header";"split_rule"] in
      anchored "table" keys "table_id" "reference" "mark_byte" body

    (** Register cluster starts only for ordinary paragraphs, in the forward traversal of the body. *)
    let earlier_marks info =
      let key = Name "key" and role = Name "role" and text = Name "text" and acc = Name "acc" in
      let first = Name "first" and cluster = Name "cluster" and note = Name "note" in
      let range = Local ("range_field",[Text "cluster";cluster;Text "range"]) in
      let seen = Name "seen" and heading = Patterns [Tag ("Heading",[Any]);Tag ("Shared",[Any])] in
      let offset = Standard (["Int64";"of_int"],[first]) in
      let insert = Unpack (Tuple [first;Any],range,Set_call ("Source_offsets","add",[offset;acc])) in
      let clusters = Local ("array_field",[Text "text";text;Text "clusters"]) in
      let fold fn source items = Standard (["List";"fold_left"],[fn;Set_member (source,"empty");items]) in
      let offsets = Closure ([text],fold (Closure ([acc;cluster],insert)) "Source_offsets" clusters) in
      let added = Set_call ("By_id","add",[key;Local ("firsts",[text]);acc]) in
      let mark label = Project (type_path info "endnote",label,note) in
      let lookup = Set_call ("By_id","find_opt",[mark "anchor_id";acc]) in
      let target = Set_call ("Source_offsets","mem",[mark "anchor_byte";seen]) in
      let failure = Failure_text "an endnote must reference the start of an earlier body cluster" in
      let prior = Cases (lookup,[guard (some seen) target acc;case (Patterns [some Any;none]) failure]) in
      let visit = Cases (role,[case none added;case (some heading) acc;case (some (Tag ("Endnote",[note]))) prior]) in
      let step = Closure ([acc;Tuple [key;Tuple [role;Any;text]]],visit) in
      offsets,fold step "By_id" (Name "blocks")

    (** The same index serves illustrations, tables and notes, each with its own diagnostic. *)
    let attachment_marks info =
      let mode = Name "mode" and anchors = Name "anchors" and seen = Name "seen" in
      let check field key byte failure =
        let found = Set_call ("By_id","find_opt",[field key;anchors]) in
        let at = Set_call ("Source_offsets","mem",[field byte;seen]) in
        Cases (found,[guard (some seen) at unit;case (Patterns [some Any;none]) failure]) in
      let visit item values rule = Standard (["List";"iter"],[Closure ([item],rule);values]) in
      let field kind value label = Project (type_path info kind,label,value) in
      let pic = Name "pic" and table = Name "item" and mark = Name "mark" in
      let pictures = check (field "picture" pic) "paragraph_id" "offset"
        (Failure_text "an illustration must reference the start of a body cluster") in
      let tables = check (field "dividable" table) "reference" "mark_byte"
        (Failure_text "a table must reference the start of a body cluster") in
      let note = field "note_mark" mark in
      let label = choose (note "parallel") (Text "parallel note")
        (choose (string_equal mode (Text "vertical-rl")) (Text "sidenote") (Text "footnote")) in
      let notes = check note "target" "byte" (Let ("name",label,Missing_mark "name")) in
      visit pic (Name "pictures") pictures >> (visit table (Name "tables") tables >>
        visit (Tuple [Any;mark;Any]) (Name "notes") notes)

    (** Keep the traversal and the module identities of the two key sets and the body index. *)
    let reference_reader ctx info definitions env =
      let keys = ["is_heading";"is_endnote";"valid_marks";"range_field"] in
      let resolved name = name,ordered_set (implementation info).str_items name in
      let scope = List.map resolved ["Block_ids";"Source_offsets";"By_id"] @ bindings_for definitions keys @ env in
      let context = {ctx with datum = type_path info "block_role"} in
      let headings = Patterns [Tag ("Heading",[Any]);Tag ("Shared",[Any])] in
      let others = Patterns [some (Tag ("Endnote",[Any]));none] in
      inspect context scope definitions "is_heading" (Function_cases [some headings,truth;others,falsehood]);
      let starts,indices = earlier_marks info in
      let args = [Name "mode";Name "blocks";Name "notes";Name "pictures";Name "tables"] in
      let body = Let ("firsts",starts,Let ("anchors",indices,attachment_marks info)) in
      inspect context scope definitions "valid_marks" (Closure (args,body));
      scope

    let document_identifiers info =
      let map field key = Standard (["List";"map"],[field;Name key]) in
      let ids = map (Primitive ["fst"]) "paragraphs" and key = Name "key" in
      let notes = map (Closure ([Tuple [key;Any;Any]],key)) "footnotes" in
      let project kind field =
        let item = Name "item" in Closure ([item],Project (type_path info kind,field,item)) in
      let pictures = map (project "picture" "picture_id") "pictures" in
      let tables = map (project "dividable" "table_id") "tables" in
      let append = binary "@" in
      append ids (append notes (append pictures tables))

    (** Inspect the two page guards, then distinct names, then the conditional lookup. *)
    let document_references ctx info scope tail =
      let step local expected item = match item.exp_desc with
        | Texp_sequence (test,rest) -> read ctx local expected test;rest
        | _ -> refuse "missing reference check" in
      let role = Name "role" and ends = Name "ends" and ids = Name "ids" in
      let exists test = Standard (["List";"exists"],
        [Closure ([Tuple [Any;Tuple [role;Any;Any]]],Local (test,[role]));Name "paragraphs"]) in
      let needs test reason = when_ (both (Standard (["Option";"is_none"],[Name "plan"])) test) (Line_failure reason) in
      let heading = needs (exists "is_heading") "line %d: a block heading needs a page grid" in
      let first = step scope heading tail in
      let local,after = document_bindings ctx scope ["ends",exists "is_endnote"] first in
      let rest = step local (needs ends "line %d: an endnote needs a page grid") after in
      let env,remaining = document_bindings ctx local ["ids",document_identifiers info] rest in
      let size = Set_call ("Block_ids","cardinal",[Set_call ("Block_ids","of_list",[ids])]) in
      let repeated = binary "<>" size (Standard (["List";"length"],[ids])) in
      let prior = step env (when_ repeated (Failure_text "duplicate block identifier")) remaining in
      let empty key = Standard (["List";"is_empty"],[Name key]) in
      let no_marks = both (empty "footnotes") (both (empty "pictures") (empty "tables")) in
      let required = binary "||" ends (Standard (["not"],[no_marks])) in
      let args = [Name "mode";Name "paragraphs";Name "footnotes";Name "pictures";Name "tables"] in
      step env (when_ required (Local ("valid_marks",args))) prior

    (** Keep each in-band refusal as a result, leaving other errors for the protocol handler. *)
    let block_validation ctx env definitions =
      let blocked = exported_exception (page_module "Paragraph") "Break_inside_construct" in
      let result = {ctx with datum=Path.Pdot (Path.Pident (Ident.create_persistent "Stdlib"),"result")} in
      match (named_binding definitions "build_block").vb_expr.exp_desc with
      | Texp_function ([{fp_arg_label=Labelled "document";fp_kind=Tparam_pat document;_};
                         {fp_arg_label=Nolabel;fp_kind=Tparam_pat input;_}],
          Tfunction_body {exp_desc=Texp_match (body,[success;refused],[],Total);_}) ->
          let scope = ("document",variable document) :: ("request",variable input) :: env in
          read ctx scope (Measured_call ("paragraph_of_json",Name "document",[Name "request"])) body;
          let paragraph = Name "paragraph" and style = Name "style" in
          let field key = Project (paragraph_path "t",key,paragraph) in
          let size = string_length (Project (model_path "shaped_text","source",field "text")) in
          let limit key code next =
            let count = Standard (["Array";"length"],[field key]) in
            choose (binary ">" count (Number 4096)) (Tag ("Error",[Pair (Text code,Name "range")])) next in
          let admitted = Tag ("Ok",[Pair (paragraph,style)]) in
          let stops = limit "tab_stops" "compose.tab-stop-limit" admitted in
          let checked = Let ("range",Pair (Number 0,size),limit "constructs" "compose.construct-limit" stops) in
          read_case result scope (case (Tuple [paragraph;style]) checked) success;
          check (Option.is_none refused.c_guard);
          (match refused.c_lhs.pat_desc with
           | Tpat_exception {pat_desc=Tpat_construct (_,ctor,[point],None);_} when Uid.equal blocked ctor.cstr_uid ->
               let range = Pair (Name "offset",Name "offset") in
               read result (("offset",variable point) :: scope)
                 (Tag ("Error",[Pair (Name "break_inside_construct",range)])) refused.c_rhs
           | _ -> refuse "reader block exception differs")
      | _ -> refuse "reader block validation differs"

    (** Read the range, token, and rates for the single charge at a display formula break. *)
    let display_breaks verify =
      let paragraph = Name "paragraph" and offset = Name "offset" and ordinal = Name "ordinal" in
      let cluster = Name "cluster" and scalar = Name "scalar" and clusters = Name "clusters" in
      let field key = Project (paragraph_path "t",key,paragraph) in
      let text key = Project (model_path "shaped_text",key,field "text") in
      let count = Standard (["Array";"length"],[clusters]) in
      let outside = binary "||" (less ordinal (Number 0)) (binary ">=" ordinal count) in
      let selected = some (Standard (["Array";"get"],[clusters;ordinal])) in
      let get = Let ("clusters",text "clusters",choose outside none selected) in
      verify "cluster_at" (Closure ([paragraph;ordinal],get));
      let single = Exposed (exported (page_module "Model") "single_scalar",[field "text";cluster]) in
      verify "single_scalar" (Closure ([paragraph;cluster],single));
      verify "formula_charge_before_operator" (Number 5_184_000_000);
      verify "formula_charge_elsewhere" (Number 10_368_000_000);
      let first = Name "first" and last = Name "last" and length = Name "length" in
      let inside = both (less first offset) (less offset last) in
      let full = both (eq first (Number 0)) (both (eq last length) inside) in
      let boundaries = Unpack (Tuple [first;last],construct_part "range",full) in
      let rest = Patterns [Tag ("Ruby",[Any]);Tag ("Tate_chu_yoko",[]);Tag ("Warichu",[]);
        Tag ("Emphasis_dots",[Any]);Tag ("Furiwake",[Any]);Tag ("Jidori",[Any]);
        Tag ("Reference_mark",[Any]);Tag ("Script",[Any])] in
      let checked = Cases (construct_part "kind",[case (Tag ("Formula",[])) boundaries;case rest falsehood]) in
      let matches = Closure ([Name "construct"],checked) in
      let exists = Standard (["Array";"exists"],[matches;field "constructs"]) in
      let at = Exposed (exported (page_module "Paragraph") "cluster_index_at_or_after",[paragraph;offset]) in
      let after = Cases (Local ("cluster_at",[paragraph;at]),[
        case (some cluster) (Local ("single_scalar",[paragraph;cluster]));case none none]) in
      let token name = Exposed (exported (page_module "Construct") name,[scalar]) in
      let rates = Cases (Name "after",[
        guard (some scalar) (token "is_math_symbol") (Number 0);
        guard (some scalar) (token "is_math_operator") (Name "formula_charge_before_operator");
        case Any (Name "formula_charge_elsewhere")]) in
      let skipped = Standard (["not"],[Name "independent"]) in
      let body = choose skipped (Number 0) (Let ("after",after,rates)) in
      let setup = ["source",text "source";"length",string_length (Name "source");"independent",exists] in
      verify "formula_break_penalty" (Closure ([paragraph;offset],note_lets setup body))

    (** Compute the first overrun component in reverse order and include the stopping slot. *)
    let regular_search_work info =
      let paragraph = Name "paragraph" and style = Name "style" and candidates = Name "candidates" in
      let available = Name "available" and count = Name "count" in
      let first = Name "first" and stop = Name "stop" and width = Name "width" in
      let zero = Number 0 and one = Number 1 in
      let component name args = Exposed (exported (page_module "Num") name,args) in
      let get index = Standard (["Array";"get"],[candidates;index]) in
      let field row key = Project (type_path info "candidate",key,row) in
      let point row = field row "candidate_offset" in
      let lower a b c = Local ("lower",[a;b;c]) in
      let collapsed = Local ("sets_nothing_at_line_head",[paragraph;style;first]) in
      let own = choose collapsed zero (Local ("cluster_body_advance",[paragraph;first])) in
      let add = lower (plus first one) stop (plus width (Name "own")) in
      let sum = choose (binary ">=" first stop) width (Let ("own",own,add)) in
      let item = Name "item" and before = Name "before" and slots = Name "slots" in
      let best = Name "best" and seen = Name "seen" and rest = Name "rest" in
      let start = Name "start" and minimum = Name "minimum" and prior = Name "prior" in
      let next = Name "next" and through = Name "through" and index = Name "index" in
      let previous = Name "previous" and used = Name "used" and ordinal = Name "ordinal" in
      let inspect list value n = Local ("inspect",[item;before;list;value;n]) in
      let edge = Named_call ("line_cost",[Nolabel,paragraph;Nolabel,style;Nolabel,Tag ("No_widow",[]);
          Labelled "start",start;Labelled "finish",item;
          Labelled "line_index",choose (eq (point start) zero) zero one;Labelled "is_last",falsehood]) in
      let overrun = Project (type_path info "cost","overrun",Name "edge") in
      let charged = binary "min" best (component "cadd" [prior;overrun]) in
      let value = choose (eq best zero) zero (Let ("edge",edge,charged)) in
      let bound = component "usub" [component "usub" [before;minimum];available] in
      let examined = plus seen one and cons head tail = Tag ("::",[head;tail]) in
      let found = note_lets ["bound",bound;"next",value]
          (choose (less next (Name "bound")) (Pair (examined,next)) (inspect rest next examined)) in
      let scan = Cases (slots,[
        case empty (Pair (seen,best));
        case (cons none rest) (inspect rest best examined);
        case (cons (some (Tuple [start;minimum;prior])) rest) found]) in
      let advance retained amount = Local ("visit",[plus index one;ordinal;through;retained;amount]) in
      let forced = field item "candidate_mandatory" in
      let permitted = binary "||" forced (Local ("break_is_legal",[paragraph;style;point item])) in
      let rank = some (Tuple [item;through;Name "cost"]) in
      let retained = choose forced (cons start empty) (cons start slots) in
      let reached = note_lets ["start",rank;"retained",retained] (advance (Name "retained") (plus used (Name "charge"))) in
      let extend = Unpack (Tuple [Name "charge";Name "cost"],inspect slots (Primitive ["max_int"]) zero,reached) in
      let position = Exposed (exported (page_module "Paragraph") "cluster_index_at_or_after",[paragraph;Name "offset"]) in
      let last = subtract ordinal one in
      let step = note_lets ["item",get index;"offset",point item;"ordinal",position;
        "before",lower previous last width;"through",lower last ordinal before]
        (choose permitted extend (advance (cons none slots) used)) in
      let finish = binary "||" (binary ">" used (Number 8000000)) (eq index count) in
      let initial = cons (some (Tuple [get zero;zero;zero])) empty in
      let loop = Recursion ("visit",[index;previous;width;slots;used],choose finish used step,
          Local ("visit",[one;zero;zero;initial;zero])) in
      let visits = Recursion ("inspect",[item;before;slots;best;seen],scan,loop) in
      let setup = ["available",Project (paragraph_path "t","line_extent",paragraph);
                   "count",Standard (["Array";"length"],[candidates])] in
      Closure ([paragraph;style;candidates],note_lets setup (Recursion ("lower",[first;stop;width],sum,visits)))

    (** Inspect the counts and ordinal sums in the search loop, including unreachable starts. *)
    let search_work info =
      let paragraph = Name "paragraph" and style = Name "style" and candidates = Name "candidates" in
      let first = Name "first" and stop = Name "stop" and offset = Name "offset" in
      let covers i j = Local ("covers_tab",[i;j]) in
      let sign = Local ("is_line_tab",[paragraph;first]) in
      let test = both (less first stop) (binary "||" sign (covers (plus first (Number 1)) stop)) in
      let finish = Name "finish" and previous = Name "previous" and partition = Name "partition" in
      let reached = Name "reached" and origins = Name "origins" and tagged = Name "tagged" in
      let from = Name "tagged_origins" and used = Name "used" and ordinal = Name "ordinal" in
      let inputs = [finish;previous;partition;reached;origins;tagged;from;used] in
      let item = Standard (["Array";"get"],[candidates;finish]) in
      let field k = Project (type_path info "candidate",k,Name "item") in
      let index = Exposed (exported (page_module "Paragraph") "cluster_index_at_or_after",[paragraph;offset]) in
      let point = ["item",item;"offset",field "candidate_offset";"ordinal",index] in
      let forced = field "candidate_mandatory" and tabs = Name "tabs" and heads = Name "tab_origins" in
      let subset = choose (covers previous ordinal) (Pair (reached,origins)) (Pair (tagged,from)) in
      let permitted = binary "||" forced (Local ("break_is_legal",[paragraph;style;offset])) in
      let total = Name "total" and one = Number 1 and zero = Number 0 in
      let advance args = Local ("visit",plus finish one :: ordinal :: args) in
      let reset = advance [finish;one;ordinal;zero;zero;total] in
      let keep = advance [partition;plus reached one;plus origins ordinal;tabs;heads;total] in
      let skip = advance [partition;reached;origins;tabs;heads;used] in
      let spans n extra start = subtract (binary "*" n (plus ordinal extra)) start in
      let amount = plus (plus (plus used (Name "raw")) (Name "spans")) (Name "extra") in
      let charges = ["raw",subtract finish partition;"spans",spans reached (Name "constructs") origins;
                     "extra",spans tabs one heads;"total",amount] in
      let update = choose permitted (note_lets charges (choose forced reset keep)) skip in
      let body = note_lets point (Unpack (Tuple [tabs;heads],subset,update)) in
      let length array = Standard (["Array";"length"],[array]) in
      let done_ = binary "||" (eq finish (length candidates)) (binary ">" used (Number 8000000)) in
      let arg k = Project (paragraph_path "t",k,paragraph) in
      let clusters = Project (model_path "shaped_text","clusters",arg "text") in
      let plain = both (eq (Name "constructs") zero) (Standard (["not"],[covers zero (length clusters)])) in
      let initial = Local ("visit",[one;zero;zero;one;zero;zero;zero;zero]) in
      let regular = Local ("regular_search_work",[paragraph;style;candidates]) in
      let loop = Recursion ("visit",inputs,choose done_ used body,choose plain regular initial) in
      Closure ([paragraph;style;candidates],Let ("constructs",length (arg "constructs"),
        Recursion ("covers_tab",[first;stop],test,loop)))

    (** Follow both calls to the same search and check the retry against the natural last line. *)
    let paragraph_search ctx =
      let info = annotation (page_module "Pipeline") "engines/ocaml/lib/pipeline.ml" in
      let definitions = native_bindings info in
      let names = ["prepare_candidates";"paragraph_search_work";"break_is_legal";"is_line_tab";
                   "regular_search_work";"line_cost";"sets_nothing_at_line_head";"cluster_body_advance";
                   "cluster_at";"single_scalar";"formula_charge_before_operator";"formula_charge_elsewhere";
                   "search";"backtrack";"render_measures"] in
      let env = bindings_for definitions names in
      display_breaks (inspect {ctx with datum = construct_path "kind"} env definitions);
      let verify = inspect {ctx with datum = paragraph_path "widow"} env definitions in
      let paragraph = Name "paragraph" and style = Name "style" and ordinal = Name "ordinal" in
      let external_call kind name args = Exposed (exported (page_module kind) name,args) in
      verify "is_line_tab" (Closure ([paragraph;ordinal],external_call "Paragraph" "is_line_tab" [paragraph;ordinal]));
      verify "regular_search_work" (regular_search_work info);
      verify "paragraph_search_work" (search_work info);
      let field key = Project (paragraph_path "t",key,paragraph) in
      let clusters = Project (model_path "shaped_text","clusters",field "text") in
      let candidates = Name "candidates" and chosen = Name "chosen" and last = Name "last" in
      let zero = Number 0 and one = Number 1 and minimum = Name "minimum" and index = Name "i" in
      let length array = Standard (["Array";"length"],[array]) in
      let get array i = Standard (["Array";"get"],[array;i]) in
      let at i = Project (type_path info "candidate","candidate_offset",get candidates (get chosen i)) in
      let boundary key = external_call "Paragraph" "cluster_index_at_or_after" [paragraph;Name key] in
      let count = external_call "Num" "usub" [boundary "finish";boundary "start"] in
      let enough = note_lets ["start",at last;"finish",at (plus last one)] (binary ">=" count minimum) in
      let checked = Let ("last",subtract (length chosen) (Number 2),binary "||" (less last zero) enough) in
      let widow = field "widow" and plain = Tag ("No_widow",[]) in
      let satisfied = Closure ([chosen],Cases (widow,[
        case plain truth;case (Tag ("Minimum_clusters",[minimum])) checked])) in
      let amount = Name "amount" and work = Name "work" and natural = Name "natural" and bought = Name "bought" in
      let limit = Record_error (local_exception info "Transition_limit") in
      let spend = Closure ([amount],when_ (binary ">" amount (Number 8000000)) (Standard (["raise"],[limit]))) in
      let search policy = Local ("backtrack",[Local ("search",[paragraph;style;policy;candidates])]) in
      let enough lines = Local ("satisfied",[lines]) in
      let accept = both (eq (length bought) (length natural)) (enough bought) in
      let retry = Local ("spend",[plus work work]) >> Let ("bought",search widow,choose accept bought natural) in
      let cut = Tuple [at index;at (plus index one);field "line_extent"] in
      let cuts = Standard (["Array";"init"],[subtract (length chosen) one;Closure ([index],cut)]) in
      let output = Local ("render_measures",[paragraph;style;Name "cuts"]) in
      let render = note_lets ["natural",search plain;"chosen",choose (enough natural) natural retry;"cuts",cuts] output in
      let prepare = ["candidates",Local ("prepare_candidates",[paragraph]);"satisfied",satisfied;
                     "work",Local ("paragraph_search_work",[paragraph;style;candidates]);"spend",spend] in
      let body = note_lets prepare (Local ("spend",[work]) >> render) in
      let blank = External (exported (page_module "Layout") "empty") in
      verify "compose" (Closure ([paragraph;style],choose (eq (length clusters) zero) blank body))

    let compose_result input = Standard (["Result";"bind"],[input;Name "compose_paragraph"])

    (** Only the limit raised by the selected pipeline becomes a paragraph refusal. *)
    let paragraph_limit ctx definitions =
      let pipeline = page_module "Pipeline" in
      let limited = exported_exception pipeline "Transition_limit" in
      let paragraph = Name "paragraph" and style = Name "style" and layout = Name "layout" in
      let result = {ctx with datum=Path.Pdot (Path.Pident (Ident.create_persistent "Stdlib"),"result")} in
      match (named_binding definitions "compose_paragraph").vb_expr.exp_desc with
      | Texp_function (params,Tfunction_body {exp_desc=Texp_match (body,[success;refused],[],Total);_}) ->
          let scope = parameters ctx [] [Tuple [paragraph;style]] params in
          read ctx scope (Exposed (exported pipeline "compose",[paragraph;style])) body;
          read_case result scope (case layout (Tag ("Ok",[layout]))) success;
          check (Option.is_none refused.c_guard);
          (match refused.c_lhs.pat_desc with
           | Tpat_exception {pat_desc=Tpat_construct (_,ctor,[],None);_} when Uid.equal limited ctor.cstr_uid ->
               let text = Project (paragraph_path "t","text",paragraph) in
               let length = string_length (Project (model_path "shaped_text","source",text)) in
               let failure = Pair (Text "compose.transition-limit",Pair (Number 0,length)) in
               read result scope (Tag ("Error",[failure])) refused.c_rhs
           | _ -> refuse "reader paragraph limit exception differs")
      | _ -> refuse "reader paragraph limit handler differs"

    (** Match each constructor of a measured block and preserve the two independent accumulators. *)
    let continuous_rows ctx env tag compose =
      let layout = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Layout"),"t") in
      let result = Path.Pdot (Path.Pident (Ident.create_persistent "Stdlib"),"result") in
      let id = Name "id" and key = Name "key" and item = Name "item" in
      let str s = Tag ("String",[s]) and array xs = Tag ("Array",[xs]) in
      let block = Pair (Text "block_id",str id) in
      let tagger = Closure ([id;key;item],entries [block;Pair (key,item)] empty) in
      read ctx env tagger tag.vb_expr;
      let local = ("continuous",variable compose.vb_pat) :: ("tag",variable tag.vb_pat) :: env in
      let object_ fields = Tag ("Object",[entries fields empty]) in
      let restore name = Pair (Text name,array (Standard (["List";"rev"],[Name name]))) in
      let finish = object_ [Pair (Text "grid",Name "grid");restore "diagnostics";restore "lines";
                            Pair (Text "spreads",array empty)] in
      let range = Local ("json_of_range",[Name "range"]) in
      let stop = object_ [block;Pair (Text "code",str (Name "code"));Pair (Text "range",range)] in
      let status kind payload = Typed_pattern (result,Tag (kind,[payload])) in
      let group field code =
        let fields = Local ("tag",[id;Text code;Local ("json_of_" ^ code,[item])]) in
        let acc = Name "acc" in
        let step = Closure ([acc;item],Tag ("::",[Tag ("Object",[fields]);acc])) in
        Standard (["List";"fold_left"],[step;Name field;Project (layout,field,Name "layout")]) in
      let recur = Local ("continuous",[Name "rows";Name "reports";Name "rest"]) in
      let pass = Let ("rows",group "lines" "line",Let ("reports",group "diagnostics" "diagnostic",recur)) in
      let measured = Name "measured" in
      let pattern = Tag ("::",[Tuple [id;Tuple [Any;Any;measured]];Name "rest"]) in
      let reject = status "Error" (Tuple [Name "code";Name "range"]) in
      let step = Cases (compose_result measured,[
        case reject (object_ [Pair (Text "refusal",stop)]);case (status "Ok" (Name "layout")) pass]) in
      let choices = [empty,finish;pattern,step] in
      read ctx local (Parameter_cases ([Name "lines";Name "diagnostics"],choices)) compose.vb_expr;
      local

    (** Both eager maps precede layout, including the case of a page with an empty body. *)
    let document_layout ctx scope body =
      let id = Name "id" and heading = Name "heading" and length = Name "length" in
      let mark = Name "mark" and request = Name "request" in
      let build key fields =
        let item = Measured_call ("build_block",truth,[request]) in
        Standard (["List";"map"],[Closure ([fields request],fields item);Name key]) in
      let blocks = build "paragraphs" (fun text -> Tuple [id;Tuple [heading;length;text]]) in
      let notes = build "footnotes" (fun text -> Tuple [id;mark;text]) in
      let prior,rest = document_bindings ctx scope ["paragraphs",blocks] body in
      let env,helpers = document_bindings ctx prior ["footnotes",notes] rest in
      let paragraphs = Name "paragraphs" and plan = Name "plan" and page = Name "page" in
      let nonempty = Standard (["not"],[Standard (["List";"is_empty"],[paragraphs])]) in
      let args = [page;Name "grid";paragraphs;Name "pictures";Name "footnotes";Name "tables"] in
      let paged = some page,Some nonempty,Local ("paginated_response",args) in
      let single = case (Patterns [none;some Any]) (Local ("continuous",[empty;empty;paragraphs])) in
      let output = Local ("label_pages",[plan;Name "response"]) in
      match helpers.exp_desc with
      | Texp_let (Nonrecursive,[tag],{exp_desc=Texp_let (Recursive,[compose],dispatch);_}) ->
          let local = continuous_rows ctx env tag compose in
          read ctx local (Let ("response",Cases (plan,[paged;single]),output)) dispatch
      | _ -> refuse "reader layout helpers differ"

    (** The optional start and the span are checked against the grid before placing the heading. *)
    let heading_bounds ctx info definitions env =
      let scope = bindings_for definitions ["spanning";"shared";"fits_columns"] @ env in
      let role = {ctx with datum=type_path info "block_role"} in
      let title value = Tag ("Heading",[value]) and inline = Tag ("Shared",[Any]) in
      let other = Tag ("Endnote",[Any]) in
      let absent cases = Patterns [some (Patterns cases);none] in
      let group = Name "group" in
      let span = Project (type_path info "block_heading","across",group) in
      let verify = inspect role scope definitions in
      verify "spanning" (Function_cases [some (title group),span;absent [inline;other],none]);
      verify "shared" (Function_cases [some inline,truth;absent [title Any;other],falsehood]);
      let grid = Name "grid" and heading = Name "heading" in
      let width = Name "breadth" and start = Name "requested" in
      let fields = Record_pattern (type_path info "column_span",["breadth",width;"requested",start]) in
      let columns = Project (type_path info "page_grid","columns",grid) in
      let fits = binary "<=" (plus width (Default_value (start,Number 0))) columns in
      let limit = Cases (Local ("spanning",[heading]),[case none truth;case (some fields) fits]) in
      verify "fits_columns" (Closure ([grid;heading],limit));
      scope

    let admission_error = Tag ("Error",[Local ("refuse",[Name "key";Name "code";Name "range"])])
    let rejected_input = Tag ("Error",[Tuple [Name "code";Name "range"]])

    (** An earlier paragraph error wins even if the same heading would not fit. *)
    let page_preparation info =
      let key = Name "key" and heading = Name "heading" and acc = Name "acc" in
      let para = Name "paragraph" and style = Name "style" and length = Name "length" in
      let block role result tail = Tag ("::",[Tuple [key;Tuple [role;Any;result]];tail]) in
      let field name = Project (paragraph_path "t",name,para) in
      let alignment label = Label_edge (paragraph_path "alignment",label) in
      let shared = both (Local ("shared",[heading])) (eq (field "alignment") (alignment "Justify")) in
      let start = Update (paragraph_path "t",para,"alignment",alignment "Start") in
      let pictures = Default_value (Set_call ("By_id","find_opt",[key;Name "plates"]),empty) in
      let offset item = Project (type_path info "picture","offset",Name item) in
      let earlier = Closure ([Name "a";Name "b"],binary "compare" (offset "a") (offset "b")) in
      let ordered = Stable_sort (earlier,pictures) in
      let size = string_length (Project (model_path "shaped_text","source",field "text")) in
      let fits = Local ("fits_columns",[Name "grid";heading]) in
      let invalid = binary "||" (eq length (Number 0)) (Standard (["not"],[fits])) in
      let failure = Local ("refuse",[key;Text "layout.heading-does-not-fit";Pair (Number 0,length)]) in
      let next = Tuple [key;heading;para;style;Name "ordered"] in
      let recur = Local ("prepare",[Tag ("::",[next;acc]);Name "rest"]) in
      let check = choose (both (Local ("is_heading",[heading])) invalid) (Tag ("Error",[failure])) recur in
      let step = note_lets ["paragraph",choose shared start para;"ordered",ordered;"length",size] check in
      let array = Standard (["Array";"of_list"],[Standard (["List";"rev"],[acc])]) in
      Parameter_cases ([acc],[empty,Tag ("Ok",[array]);block Any rejected_input Any,admission_error;
        block heading (Tag ("Ok",[Tuple [para;style]])) (Name "rest"),step])

    (** The column stops after the final em.
        A line reserves half its depth rounded up, plus two units for the first separator. *)
    let note_capacity ctx info env definitions =
      let verify = inspect ctx env definitions in
      let grid = Name "grid" and first = Name "first" and line = Name "line" in
      let page key = Project (type_path info "page_grid",key,grid) in
      let gaps = binary "*" (binary "-" (page "capacity") (Number 1)) (page "line_step") in
      verify "column_depth" (Closure ([grid],plus gaps (page "em")));
      let layout = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Layout"),"line") in
      let depth = Name "depth" in
      let gap = binary "/" (plus depth (Number 1)) (Number 2) in
      let rule = choose first (Number 2) (Number 0) in
      verify "note_depth" (Closure ([first;line],
        Let ("depth",Project (layout,"block_extent",line),plus (plus depth gap) rule)))

    (** Equal byte positions retain the order of entry.
        The two groups use the same line keys but only reports reverse at the end. *)
    let registered_notes info =
      let key = Name "key" and row = Name "row" and grid = Name "grid" in
      let entry = Tuple [Any;row] in
      let field kind source label = Project (type_path info kind,label,source) in
      let marked = field "marked_line" row in
      let mark = field "note_mark" (marked "mark") and page = field "page_grid" grid in
      let layout = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Layout"),"line") in
      let line label = Project (layout,label,marked "item") in
      let set fn args = Set_call ("By_id",fn,args) and list fn args = Standard (["List";fn],args) in
      let earlier = Closure ([Tuple [Name "a";Any];Tuple [Name "b";Any]],binary "compare" (Name "a") (Name "b")) in
      let sort = list "stable_sort" [earlier] in
      let sorted = set "map" [sort;Name "entries"] in
      let lookup = Default_value (set "find_opt" [key;Name "sorted"],empty) in
      let lines = list "concat_map" [Closure ([Tuple [key;Any]],lookup);Name "paragraphs"] in
      let parallel = Closure ([entry],mark "parallel") in
      let partition = list "partition" [Name "is_parallel";Name "lines"] in
      let keep = Closure ([row],Standard (["not"],[Local ("is_parallel",[row])])) in
      let remaining = Cases (list "filter" [keep;Name "items"],
        [case empty none;case (Name "rest") (some (Name "rest"))]) in
      let ordinary = set "filter_map" [Closure ([Any;Name "items"],remaining);Name "sorted"] in
      let too_deep value = binary ">" value (Local ("column_depth",[grid])) in
      let blocked = Closure ([entry],binary "||" (binary ">=" (mark "inset") (page "measure"))
        (too_deep (Local ("note_depth",[truth;marked "item"])))) in
      let title = Closure ([entry],set "mem" [mark "target";Name "headings"]) in
      let find key = list "find_opt" [Name key;Name "lines"] in
      let invalid = Cases (find "blocked",[case (some row) (some row);case none (find "on_title")]) in
      let deep = list "find_opt" [Closure ([entry],too_deep (line "block_extent"));Name "band"] in
      let reject code = Tag ("Error",[Local ("refuse",[marked "key";code;line "line_range"])]) in
      let code = choose (page "vertical") (Text "layout.sidenote-does-not-fit") (Text "layout.footnote-does-not-fit") in
      let ready = Tag ("Ok",[Tuple [Name "ordinary";list "map" [Primitive ["snd"];Name "band"];
        list "rev" [Name "reports"]]]) in
      let finish = Cases (Pair (Name "deep",Name "invalid"),[
        case (Tuple [some entry;Any]) (reject (Text "layout.line-does-not-fit"));
        case (Tuple [none;none]) ready;
        case (Tuple [none;some entry]) (reject code)]) in
      let test = note_lets ["ordinary",ordinary;"blocked",blocked;"on_title",title;"invalid",invalid;"deep",deep] finish in
      note_lets ["sorted",sorted;"lines",lines;"is_parallel",parallel]
        (Unpack (Tuple [Name "band";Name "lines"],partition,test))

    (** A note uses its own identifier and paragraph result.
        Only successful notes can add lines or diagnostics. *)
    let note_registration ctx json info env expression =
      let key = Name "key" and mark = Name "mark" and input = Name "input" in
      let note role result tail = Tag ("::",[Tuple [key;role;result];tail]) in
      let layout = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Layout"),"t") in
      let result field = Project (layout,field,Name "result") in
      let address field = Project (type_path info "note_mark",field,mark) in
      let pos = Standard (["Int64";"to_int"],[address "byte"]) and item = Name "item" in
      let line = Output (type_path info "marked_line",["key",key;"mark",mark;"item",item;"surplus",Number 0]) in
      let tagged = Standard (["List";"map"],[Closure ([item],Pair (pos,line));result "lines"]) in
      let prior = Default_value (Name "old",empty) in
      let append = Closure ([Name "old"],some (binary "@" prior (Name "tagged"))) in
      let updated = Set_call ("By_id","update",[address "target";append;Name "entries"]) in
      let block = Pair (Text "block_id",Variant (json,"String",key)) in
      let diagnostic = Pair (Text "diagnostic",Local ("json_of_diagnostic",[Name "d"])) in
      let report = Variant (json,"Object",entries [block;diagnostic] empty) in
      let keep = Closure ([Name "kept";Name "d"],Tag ("::",[report;Name "kept"])) in
      let collect = Standard (["List";"fold_left"],[keep;Name "reports";result "diagnostics"]) in
      let recur = Local ("register",[Name "entries";Name "reports";Name "tail"]) in
      let bindings = ["tagged",tagged;"entries",updated;"reports",collect] in
      let step = note mark input (Name "tail") in
      let pass = case (Tag ("Ok",[Name "result"])) (note_lets bindings recur) in
      let proceed = Cases (compose_result input,[case rejected_input admission_error;pass]) in
      let alternatives = [empty,registered_notes info;step,proceed] in
      read ctx env (Parameter_cases ([Name "entries";Name "reports"],alternatives)) expression

    (** Look only along the executed sequence of let bindings.
        A definition in an unused closure cannot substitute for the actual search. *)
    let rec search_binding flag name expression =
      match expression.exp_desc with
      | Texp_let (mode,[({vb_pat={pat_desc=Tpat_var (id,_,_);_};_} as item)],rest)
        when Ident.name id = name -> check (mode = flag); item,rest
      | Texp_let (Nonrecursive,_,rest) | Texp_sequence (_,rest) -> search_binding flag name rest
      | _ -> refuse ("missing page search binding " ^ name)

    (** Form a stable list at each target and pair its members with zero-based ranks. *)
    let table_groups info =
      let field item key = Project (type_path info "dividable",key,item) in
      let item = Name "item" and acc = Name "acc" and group = Name "group" in
      let prepend = Closure ([Name "old"],some (Tag ("::",[item;Default_value (Name "old",empty)]))) in
      let update = Set_call ("By_id","update",[field item "reference";prepend;acc]) in
      let reversed = Standard (["List";"rev"],[Name "tables"]) in
      let insert = Closure ([acc;item],update) in
      let records = Standard (["List";"fold_left"],[insert;Set_member ("By_id","empty");reversed]) in
      let a = Name "a" and b = Name "b" in
      let compare = Standard (["Int64";"compare"],[field a "mark_byte";field b "mark_byte"]) in
      let sorted = Standard (["List";"stable_sort"],[Closure ([a;b],compare);group]) in
      let rank = Closure ([Name "index";item],Pair (Name "index",item)) in
      let numbered = Piped (sorted,Standard (["List";"mapi"],[rank])) in
      Piped (records,Set_call ("By_id","map",[Closure ([group],numbered)]))

    (** Only the first failed insertion on the line can invoke the callback. *)
    let table_insertion info =
      let current = Name "current" and rank = Name "rank" and item = Name "item" in
      let field key = Project (type_path info "dividable",key,item) in
      let edge key = Project (type_path info "page_cut",key,Name "cut") in
      let byte = Standard (["Int64";"to_int"],[field "mark_byte"]) in
      let offset = Name "offset" in
      let outside = binary "||" (less offset (edge "slice_start")) (binary ">=" offset (edge "slice_end")) in
      let fragment = Local ("fragment",[item;Name "here";Number 0;field "data_rows"]) in
      let failed = Local ("blocked",[rank;field "table_id"]) >> none in
      let placed = case (Alias (some Any,"placed")) (Name "placed") in
      let attempt = Closure ([Name "here"],Cases (fragment,[case none failed;placed])) in
      let insert = Standard (["Option";"bind"],[current;attempt]) in
      Closure ([current;Tuple [rank;item]],Let ("offset",byte,choose outside current insert))

    (** Resolve the callback and the line cut from the arguments of the actual fold. *)
    let table_release ctx info definitions =
      let release = named_binding definitions "release_tables" in
      let original = Alias (Tuple [Name "state";Name "cut";Name "cost"],"original") in
      let args = [Name "grid";Name "columns";Name "tables";Name "blocked";original] in
      match release.vb_expr.exp_desc with
      | Texp_function (params,Tfunction_body body) ->
          let env = parameters ctx [] args params in
          let _,after_link = search_binding Recursive "link" body in
          let _,after_consume = search_binding Recursive "consume" after_link in
          let fragment,rest = search_binding Recursive "fragment" after_consume in
          let scope = ("fragment",variable fragment.vb_pat)::env in
          let local,result = document_bindings ctx scope ["insert",table_insertion info] rest in
          (match result.exp_desc with
          | Texp_match (fold,[rejected;_;_],[],Total) ->
              read_case ctx local (case none none) rejected;
              (match application ["Stdlib";"List";"fold_left"] fold with
              | [insert;{exp_desc=Texp_construct (_,tag,[_]);_};tables] ->
                  constructor ctx "Some" tag;
                  read ctx local (Name "insert") insert;
                  read ctx local (Name "tables") tables
              | _ -> refuse "reader table fold differs")
          | _ -> refuse "reader table release differs")
      | _ -> refuse "reader table parameters differ"

    (** At exhaustion the identifier must belong to the exact position of the last cache key. *)
    let table_diagnostic ctx env expression =
      let read_ref key = Standard (["!"],[Name key]) in
      let source = Name "source" and start = Name "start" and key = Name "key" in
      let fields = Tuple [Tuple [Tuple [source;start];Any];Any] in
      let last = Set_call ("States","max_binding",[read_ref "cache"]) in
      let i = Name "i" and j = Name "j" in
      let same = both (eq source i) (eq start j) in
      let hit = guard (some (Tuple [i;j;Any;key])) same (some key) in
      let selected = Cases (read_ref "failure",[hit;case Any none]) in
      let problem = Tag ("Error",[Pair (source,Name "table")]) in
      let result = {ctx with datum=Path.Pdot (Path.Pident (Ident.create_persistent "Stdlib"),"result")} in
      read result env (Unpack (fields,last,Let ("table",selected,problem))) expression

    (** Follow the option callback that releases tables for a candidate line. *)
    let table_attempt ctx env expression =
      let opened,rest = search_binding Nonrecursive "opened" expression in
      let found,tail = search_binding Nonrecursive "found" rest in
      (match tail.exp_desc with
      | Texp_match (scrutinee,[absent;_],[],Total) ->
          check (references (variable found.vb_pat) scrutinee);
          read_case ctx env (case none unit) absent
      | _ -> refuse "reader page placement result differs");
      match application ["Stdlib";"Option";"bind"] found.vb_expr with
      | [line;{exp_desc=Texp_function ([_],Tfunction_body body);_}] ->
          check (references (variable opened.vb_pat) line);
          let _,branch = search_binding Nonrecursive "waiting" body in
          (match branch.exp_desc with
          | Texp_ifthenelse (_,skip,Some insert) ->
              read ctx env none skip;
              let stamped,output = search_binding Nonrecursive "stamped" insert in
              (match output.exp_desc with
              | Texp_apply (map,[Nolabel,Arg release]) ->
                  ignore (application ["Stdlib";"Option";"map"] map);
                  (match release.exp_desc with
                  | Texp_apply (callee,args) ->
                      same env "release_tables" callee;
                      (match positional args with
                      | [page;columns;tables;notify;{exp_desc=Texp_tuple [None,_;None,cut;None,_];_}] ->
                          read ctx env (Name "grid") page;
                          read ctx env (Name "columns") columns;
                          read ctx env (Name "tabular") tables;
                          read ctx env (Local ("blocked",[Name "source";Name "index"])) notify;
                          check (references (variable stamped.vb_pat) cut)
                      | _ -> refuse "reader table release arguments differ")
                  | _ -> refuse "reader table release call differs")
              | _ -> refuse "reader table release result differs")
          | _ -> refuse "reader table attempt guard differs")
      | _ -> refuse "reader table attempt differs"

    (** Inspect the first call of the recursive loop and the placement that it executes. *)
    let table_offer ctx env expression =
      let offer,initial = search_binding Recursive "offer" expression in
      let scope = ("offer",variable offer.vb_pat)::env in
      read ctx scope (Local ("offer",[plus (Name "index") (Number 1)])) initial;
      let args,body = function_parts offer in
      check (List.length args = 1);
      match body.exp_desc with
      | Texp_let (Nonrecursive,_,{exp_desc=Texp_let (Nonrecursive,_,
          {exp_desc=Texp_sequence ({exp_desc=Texp_ifthenelse (_,run,None);_},_);_});_}) ->
          let attempt,tail = search_binding Nonrecursive "attempt" run in
          (match tail.exp_desc with
          | Texp_sequence ({exp_desc=Texp_apply (fn,[Nolabel,Arg _]);_},_) ->
              check (references (variable attempt.vb_pat) fn)
          | _ -> refuse "reader page attempt differs");
          let params,body = function_parts attempt in
          check (List.length params = 1);
          table_attempt ctx env body
      | _ -> refuse "reader page offer differs"

    (** A shared heading cannot release any line before the next block passes all three tests. *)
    let heading_extension ctx env expression =
      let source = Name "source" and role = Name "role" and body = Name "body" in
      let next = plus source (Number 1) in
      let successor = Standard (["Array";"get"],[Name "inputs";next]) in
      let text = Project (paragraph_path "t","text",body) in
      let length = string_length (Project (model_path "shaped_text","source",text)) in
      let ordinary = Standard (["Option";"is_none"],[role]) in
      let available = both ordinary (binary ">" length (Number 0)) in
      let paired = both (less next (Name "count"))
        (Unpack (Tuple [Any;role;body;Any;Any],successor,available)) in
      let denied = both (Local ("shared",[Name "heading"])) (Standard (["not"],[Name "paired"])) in
      match expression.exp_desc with
      | Texp_function ([_],Tfunction_body {exp_desc=Texp_let (Nonrecursive,[state],rest);_}) ->
          let fields = List.map (fun label -> Name label)
            ["column";"slot";"total";"bands";"limits";"prior";"keep";"room";"split"] in
          let parts = Tuple [Tuple fields;Name "trail";Name "booked";Name "columns";Name "queued"] in
          read ctx env (Name "here") state.vb_expr;
          let inside = bind ctx env parts state.vb_pat in
          let scope,branch = document_bindings ctx inside ["paired",paired] rest in
          (match branch.exp_desc with
          | Texp_ifthenelse (test,stop,Some {exp_desc=Texp_ifthenelse (_,_,Some extend);_}) ->
              read ctx scope denied test;
              read ctx scope unit stop;
              table_offer ctx scope extend
          | _ -> refuse "reader shared heading branch differs")
      | _ -> refuse "reader page extension differs"

    (** Follow the selected source and price through the cache into the extension call. *)
    let heading_visit ctx env expression =
      let price = Name "price" and source = Name "source" and heading = Name "heading" in
      let point = Alias (Tuple [source;Name "index"],"at") in
      let entry = Alias (Tuple [price;point;Name "here"],"key") in
      let retained = Closure ([Tuple [Name "cost";Any]],eq (Name "cost") price) in
      let paths = Standard (["List";"find_opt"],[retained;Name "paths"]) in
      let call = Standard (["Option";"iter"],[Name "extend";paths]) in
      let current = Standard (["Array";"get"],[Name "inputs";source]) in
      match expression.exp_desc with
      | Texp_match (lookup,[empty_;selected],[],Total) ->
          let agenda = Standard (["!"],[Name "agenda"]) in
          read ctx env (Set_call ("Agenda","min_elt_opt",[agenda])) lookup;
          check (Option.is_none empty_.c_guard && Option.is_none selected.c_guard);
          ignore (case_env ctx env none empty_);
          table_diagnostic ctx env empty_.c_rhs;
          let scope = case_env ctx env (some entry) selected in
          (match selected.c_rhs.exp_desc with
          | Texp_sequence (pop,{exp_desc=Texp_ifthenelse (done_,_,Some
              {exp_desc=Texp_let (Nonrecursive,[saved],{exp_desc=Texp_let (Nonrecursive,[input],more);_});_});_}) ->
              let remove = Set_call ("Agenda","remove",[Name "key";agenda]) in
              read ctx scope (binary ":=" (Name "agenda") remove) pop;
              read ctx scope (eq source (Name "count")) done_;
              let cache = Standard (["!"],[Name "cache"]) in
              read ctx scope (Set_call ("States","find",[Pair (Name "at",Name "here");cache])) saved.vb_expr;
              read ctx scope current input.vb_expr;
              let fields = Tuple [Name "label";heading;Name "paragraph";Name "style";Name "pictures"] in
              let inside = bind ctx (("paths",variable saved.vb_pat)::scope) fields input.vb_pat in
              let tabular,after = search_binding Nonrecursive "tabular" more in
              let grouped = Set_call ("By_id","find_opt",[Name "label";Name "records"]) in
              read ctx inside (Default_value (grouped,empty)) tabular.vb_expr;
              let extend,tail = search_binding Nonrecursive "extend" after in
              heading_extension ctx (("tabular",variable tabular.vb_pat)::inside) extend.vb_expr;
              read ctx (("extend",variable extend.vb_pat)::inside) (call >> Local ("visit",[unit])) tail
          | _ -> refuse "reader page source differs")
      | _ -> refuse "reader page choice differs"

    (** Both lookup indices count entries in the original paragraph array. *)
    let heading_search ctx info definitions =
      let args,body = function_parts (named_binding definitions "page_search") in
      check (List.length args = 4);
      let sets = ordered_set (implementation info).str_items in
      let env = ("By_id",sets "By_id")::List.combine ["grid";"inputs";"registrations";"tables"] args @
        bindings_for definitions ["shared";"release_tables"] in
      table_release ctx info definitions;
      let env,after_records = document_bindings ctx env ["records",table_groups info] body in
      let source,rest = search_binding Nonrecursive "sources" after_records in
      let request = Name "paragraph" in
      let prepare = Exposed (exported (page_module "Pipeline") "prepare_candidates",[request]) in
      let candidates = Closure ([Tuple [Any;Any;request;Any;Any]],prepare) in
      read ctx env (Standard (["Array";"map"],[candidates;Name "inputs"])) source.vb_expr;
      let size = Standard (["Array";"length"],[Name "sources"]) in
      let scope,after = document_bindings ctx (("sources",variable source.vb_pat)::env) ["count",size] rest in
      let search,tail = search_binding Nonrecursive "search" after in
      let _,result = search_binding Nonrecursive "satisfied" tail in
      let initial = Standard (["Array";"make"],[Name "count";falsehood]) in
      (match application ["Stdlib";"Result";"map"] result with
      | [_;call] -> read ctx (("search",variable search.vb_pat)::scope) (Local ("search",[initial])) call
      | _ -> refuse "reader initial page search differs");
      let args,loop = function_parts search in
      check (List.length args = 1);
      let agenda,more = search_binding Nonrecursive "agenda" loop in
      let env,record = document_bindings ctx scope ["failure",Standard (["ref"],[none])] more in
      let failure = Name "failure" in
      let fields = [Name "source";Name "index";Name "rank";Name "key"] in
      let latest = binary "max" (Standard (["!"],[failure])) (some (Tuple fields)) in
      let blocked = Closure (fields,binary ":=" failure latest) in
      let env,after_blocked = document_bindings ctx env ["blocked",blocked] record in
      let cache,helpers = search_binding Nonrecursive "cache" after_blocked in
      let visit,start = search_binding Recursive "visit" helpers in
      let local = ["Agenda",sets "Agenda";"States",sets "States";"agenda",variable agenda.vb_pat;
                   "cache",variable cache.vb_pat;"visit",variable visit.vb_pat] @ env in
      read ctx local (Local ("visit",[unit])) start;
      match visit.vb_expr.exp_desc with
      | Texp_function (params,Tfunction_body dispatch) ->
          heading_visit ctx (parameters ctx local [unit] params) dispatch
      | _ -> refuse "reader page visit differs"

    (** A blocked table retains its identifier.
        A blocked paragraph retains its role and original byte length. *)
    let page_search_result ctx env expression =
      let key = Name "key" and index = Name "index" and heading = Name "heading" in
      let sources = Name "sources" and item = Name "id" in
      let search = Local ("page_search",[Name "grid";sources;Name "registrations";Name "tables"]) in
      let problem target code last = Local ("refuse",[target;code;Pair (Number 0,last)]) in
      let error source table = Tag ("Error",[Tuple [source;table]]) in
      let blocked = problem item (Text "layout.table-does-not-fit") (Number 0) in
      let block = Tuple [key;heading;Name "paragraph";Any;Any] in
      let source = Standard (["Array";"get"],[sources;index]) in
      let title = Local ("is_heading",[heading]) in
      let code = choose title (Text "layout.heading-does-not-fit") (Text "layout.line-does-not-fit") in
      let text = Project (paragraph_path "t","text",Name "paragraph") in
      let last = string_length (Project (model_path "shaped_text","source",text)) in
      let missing = Unpack (block,source,Let ("code",code,problem key (Name "code") last)) in
      match expression.exp_desc with
      | Texp_match (call,[table;failure;ready],[],Total) ->
          read ctx env search call;
          read_case ctx env (case (error Any (some item)) blocked) table;
          read_case ctx env (case (error index none) missing) failure;
          check (Option.is_none ready.c_guard);
          ignore (case_env ctx env (Tag ("Ok",[Name "groups"])) ready)
      | _ -> refuse "reader page search differs"

    (** Test every indivisible row and keep the caption and header with the first row.
        Search receives the same registrations and the full list only after all tables pass. *)
    let table_admission ctx info env expression =
      let item = Name "item" and grid = Name "grid" and height = Name "height" in
      let field key = Project (type_path info "dividable",key,item) in
      let width = Project (type_path info "page_grid","measure",grid) in
      let rows = field "data_rows" and first = Name "first" and tables = Name "tables" in
      let deep span = binary ">" span (Local ("column_depth",[grid])) in
      let title = Set_call ("By_id","mem",[field "reference";Name "headings"]) in
      let wide = binary ">" (field "width") width in
      let later = Standard (["List";"exists"],[Closure ([height],deep height);rows]) in
      let span = plus (plus (field "caption") (field "header")) first in
      let group = Cases (rows,[case empty truth;case (Tag ("::",[first;Any])) (deep span)]) in
      let invalid = Closure ([item],List.fold_right (binary "||") [title;wide;later] group) in
      let scope,body = document_bindings ctx env ["invalid_table",invalid] expression in
      let rejected = Local ("refuse",[field "table_id";Text "layout.table-does-not-fit";Pair (Number 0,Number 0)]) in
      match body.exp_desc with
      | Texp_match (select,[bad;ok],[],Total) ->
          read ctx scope (Standard (["List";"find_opt"],[Name "invalid_table";tables])) select;
          read_case ctx scope (case (some item) rejected) bad;
          check (Option.is_none ok.c_guard);
          let local = case_env ctx scope none ok in
          page_search_result ctx local ok.c_rhs
      | _ -> refuse "reader table admission differs"

    (** A refusal bypasses both table admission and pagination. *)
    let admission_calls ctx info env expression =
      let success scope key arm =
        check (Option.is_none arm.c_guard);
        case_env ctx scope (Tag ("Ok",[key])) arm in
      let rejected scope name = read_case ctx scope (case (Tag ("Error",[Name name])) (Name name)) in
      match expression.exp_desc with
      | Texp_match (source,[bad;ok],[],Total) ->
          read ctx env (Local ("prepare",[empty;Name "paragraphs"])) source;
          rejected env "error" bad;
          let scope = success env (Name "sources") ok in
          (match ok.c_rhs.exp_desc with
           | Texp_match (call,[failure;ready],[],Total) ->
               read ctx scope (Local ("register",[Set_member ("By_id","empty");empty;Name "footnotes"])) call;
               rejected scope "refusal" failure;
               let local = success scope (Tuple [Name "registrations";Name "band";Name "note_reports"]) ready in
               table_admission ctx info local ready.c_rhs
           | _ -> refuse "reader note admission differs")
      | _ -> refuse "reader page preparation differs"

    (** The illustration check must select the first unsuitable item before the block loop starts. *)
    let picture_priority ctx info env definitions =
      let env = heading_bounds ctx info definitions env in
      let labels = ["grid";"geometry";"paragraphs";"pictures";"footnotes";"tables"] in
      let inputs,body = function_parts (named_binding definitions "paginated_response") in
      check (List.length inputs = List.length labels);
      let scope = List.combine labels inputs @ env in
      let key = Name "key" and code = Name "code" and range = Name "range" in
      let str x = Tag ("String",[x]) in
      let obj xs = Tag ("Object",[entries (List.map (fun (k,v) -> Pair (Text k,v)) xs) empty]) in
      let record = obj ["block_id",str key;"code",str code;"range",Local ("json_of_range",[range])] in
      let answer = Closure ([key;code;range],obj ["refusal",record]) in
      let field kind source label = Project (type_path info kind,label,Name source) in
      let grid = field "page_grid" "grid" and pic = field "picture" "pic" in
      let length name = Project (model_path "size",name,pic "dimensions") in
      let gaps = binary "*" (binary "-" (grid "capacity") (Number 1)) (grid "line_step") in
      let wide = binary ">" (length "inline") (grid "measure") in
      let deep = binary ">" (length "block") (plus gaps (grid "em")) in
      let item = Name "pic" and acc = Name "acc" and group = Name "group" in
      let large = Closure ([item],binary "||" wide deep) in
      let update = Closure ([Name "old"],some (Tag ("::",[item;Default_value (Name "old",empty)]))) in
      let bind key args = Set_call ("By_id",key,args) in
      let fold fn input = Standard (["List";"fold_left"],[fn;Set_member ("By_id","empty");input]) in
      let pictures = Name "pictures" and paragraphs = Name "paragraphs" in
      let index = Closure ([acc;item],bind "update" [pic "paragraph_id";update;acc]) in
      let plates = fold index (Standard (["List";"rev"],[pictures])) in
      let present x = Standard (["Option";"is_some"],[x]) in
      let insert = choose (present group) (bind "add" [key;unit;acc]) acc in
      let heading = Closure ([acc;Tuple [key;Tuple [group;Any;Any]]],insert) in
      let titles = fold heading paragraphs in
      let exclude = both (present (pic "wrap")) (bind "mem" [pic "paragraph_id";Name "headings"]) in
      let predicate = Closure ([item],binary "||" (Local ("oversized",[item])) exclude) in
      let invalid = Standard (["List";"find_opt"],[predicate;pictures]) in
      let assign (env,expr) field = document_bindings ctx env [field] expr in
      let result = {ctx with datum=Path.Pdot (Path.Pident (Ident.create_persistent "Stdlib"),"result")} in
      let helper name verify (env,expr) = match expr.exp_desc with
        | Texp_let (Recursive,[fn],rest) ->
            let local = (name,variable fn.vb_pat) :: env in
            verify local fn.vb_expr;
            local,rest
        | _ -> refuse "reader page binding differs" in
      let prefix = List.fold_left assign (scope,body) ["refuse",answer;"oversized",large;"plates",plates] in
      let prepare local = read result local (page_preparation info) in
      let register = note_registration result ctx.datum info in
      let middle = assign (helper "prepare" prepare prefix) ("headings",titles) in
      let env,dispatch = assign (helper "register" register middle) ("invalid",invalid) in
      let reject = Local ("refuse",[pic "picture_id";Text "layout.illustration-does-not-fit";Pair (Number 0,Number 0)]) in
      let missing = Cases (pictures,[case (Tag ("::",[item;Any])) reject;case empty (Failure_text "missing illustration")]) in
      match dispatch.exp_desc with
      | Texp_match (guard,[proceed;overflow;absent],[],Total) ->
          read ctx env (Pair (Name "invalid",paragraphs)) guard;
          check (Option.is_none proceed.c_guard);
          let ready = case_env ctx env (Tuple [none;Tag ("::",[Any;Any])]) proceed in
          admission_calls result info ready proceed.c_rhs;
          read_case ctx env (case (Tuple [some item;Any]) reject) overflow;
          read_case ctx env (case (Tuple [none;Any]) missing) absent
      | _ -> refuse "reader illustration refusal differs"

    (** Resolve each binding before reading the next field, including both measure alternatives. *)
    let document_inputs ctx info definitions =
      let names = ["fail";"document_protocol";"document_response";"measured_fields";"closed";"required";"measured_field";
                   "document_field";"string_field";"writing_mode_of_string";"integer_field";"page_geometry";
                   "array_field";"optional_array";"document_block";"anchor_offset";"read_note";"read_picture";"read_table";
                   "object_field";"size_of_json";"range_of_json";"integer";"non_negative"] in
      let env = bindings_for definitions names in
      document_dispatch ctx info definitions env;
      document_types ctx info definitions env;
      block_reader ctx info definitions;
      note_reader ctx info definitions env;
      inspect ctx env definitions "read_picture" (picture_reader info);
      inspect ctx env definitions "read_table" (table_reader info);
      let layout = ["paragraph_of_json";"build_block";"paginated_response";"label_pages";"json_of_line";
                    "json_of_diagnostic";"compose_paragraph";"json_of_range";"break_inside_construct";
                    "column_depth";"note_depth";"page_search"] in
      let env = bindings_for definitions layout @ reference_reader ctx info definitions env in
      block_validation ctx env definitions;
      paragraph_limit ctx definitions;
      paragraph_search ctx;
      note_capacity ctx info env definitions;
      picture_priority ctx info env definitions;
      heading_search ctx info definitions;
      let pictures = paged_array "illustrations" "read_picture" "line %d: an illustration requires a page" "invalid illustration" in
      let tables = paged_array "tables" "read_table" "line %d: a table requires a page" "invalid table" in
      let number = Name "number" and body = Name "body" and mode = Name "mode" in
      let reason = Name "reason" and action = Name "read" and key = Name "key" in
      let field = Closure ([reason;action],Local ("document_field",[number;reason;action])) in
      let guarded label parse = Local ("field",[label;Closure ([unit],parse)]) in
      let keys = ["writing_mode";"line_extent";"page";"blocks";"notes";"illustrations";"tables"] in
      let known = guarded (Text "unexpected document field") (object_keys "document" body keys) in
      let get reader name = Local (reader,[Text "document";body;name]) in
      let typed = guarded (Text "writing_mode must be a string") (get "string_field" (Text "writing_mode")) in
      let direction = guarded (Text "invalid writing_mode") (Local ("writing_mode_of_string",[Text "document";mode])) in
      let blocks = guarded (Text "invalid blocks") (get "array_field" (Text "blocks")) in
      let items = Closure ([key],guarded (binary "^" (Text "invalid ") key) (get "optional_array" key)) in
      let block = Local ("document_block",[number;mode;Name "measure"]) in
      let paragraphs = Standard (["List";"map"],[block;Name "blocks"]) in
      let assign (scope,tail) entry = document_bindings ctx scope [entry] tail in
      match function_parts (named_binding definitions "document_response") with
      | [n;input],expression ->
          let local = ("number",n) :: ("body",input) :: env in
          let scope,tail = assign (local,expression) ("field",field) in
          (match tail.exp_desc with
          | Texp_sequence (guard,fields) ->
              read ctx scope known guard;
              let prior,measure = List.fold_left assign (scope,fields) ["mode",typed;"direction",direction] in
              (match measure.exp_desc with
              | Texp_let (Nonrecursive,[grid],rest) ->
                  read ctx prior (document_measure info) grid.vb_expr;
                  let found = bind ctx prior (Tuple [Name "measure";Name "grid";Name "plan"]) grid.vb_pat in
                  let scope,checks = List.fold_left assign (found,rest)
                    ["blocks",blocks;"items",items;"paragraphs",paragraphs;"footnotes",note_array info;
                     "pictures",pictures;"tables",tables] in
                  document_layout ctx scope (document_references ctx info scope checks)
              | _ -> refuse "reader measure binding differs")
          | _ -> refuse "reader document guard differs")
      | _ -> refuse "reader document parameters differ"

    let requested_page ctx info definitions =
      let sets = ordered_set (implementation info).str_items "Leaf_set" in
      let required = ["fail";"closed";"object_field";"required";"integer";"integer_field";"optional_array";
                      "string_field";"size_of_json";"grid_span";"page_copy";"measured_field";
                      "non_negative";"parallel_area";"band_extent"] in
      let env = ("Leaf_set",sets) :: bindings_for definitions required in
      let verify = inspect ctx env definitions in
      clamp_contract (annotation (page_module "Num") "engines/ocaml/lib/num.ml");
      page_errors ctx info definitions;
      page_scalars verify;
      verify "grid_span" page_span;
      let area = inspect { ctx with datum = type_path info "parallel_area" } env definitions in
      area "band_extent" band_width;
      area "parallel_area" band_reader;
      verify "page_copy" (copy_reader info);
      let axes = ref None in
      verify "page_geometry" (grid_reader info axes);
      match !axes with Some reversed -> reversed | None -> refuse "reader orientation is missing"

    let suite_check info definitions (choice,column) =
      let names = Name "names" and envelope = Name "envelope" in
      let contains key = Standard (["List";"mem"],[Text key;names]) in
      let mismatch = Comparison (contains "expected",contains "rules",choice) in
      let pairs = Pair (member "member" [Text "rules";envelope],
                        member "member" [Text "expected";envelope]) in
      let labels = Name "labels" and result = Name "result" in
      let accepted = choose (string_equal (Name "version") (Name "protocol"))
                            (suite definitions "paragraph" [result])
                            (suite definitions "document" [Name "matches_grid";result]) in
      let check_case =
        reject_unless (suite definitions "rules" [labels]) "invalid suite rules" >>
        Let ("matches_grid",grid_check info definitions column,
             reject_unless accepted "invalid expected response") in
      let allowed = Patterns (List.map (fun name -> Text name)
        ["protocol";"spec";"id";"request";"expected";"rules"]) in
      let check_name = Function_cases [allowed,unit;Any,Failure_text "unexpected envelope field"] in
      let output = Output (type_path info "request",
        List.map (fun key -> key,Name key) ["id";"body";"number";"version"]) in
      Let ("names",member "names" [envelope],
        Standard (["List";"iter"],[check_name;names]) >>
        (when_ mismatch (Failure_text "expected and rules must occur together") >>
        (Cases (pairs,[case (Tuple [some labels;some result]) check_case;case Any unit]) >>
        output)))

    let request_check continuation =
      let envelope = Name "envelope" and found = Name "found" in
      let object_of value = member "object_value" [value] in
      let field key = member "member_string" [Text key;envelope] in
      let supported = binary "||" (string_equal found (Name "protocol"))
                                  (string_equal found (Name "document_protocol")) in
      let required key test message = Cases (field key,
        [guard (some found) test found;case Any (Failure_text message)]) in
      let version = required "protocol" supported "unsupported protocol" in
      let id = required "id" (nonempty found) "id must be a non-empty string" in
      let body = Cases (member "member" [Text "request";envelope],
        [case none (Failure_text "request is required");
         guard (some found) (Standard (["Option";"is_some"],[object_of found])) found;
         case (some Any) (Failure_text "request must be an object")]) in
      when_ (Standard (["Option";"is_none"],[object_of envelope]))
            (Failure_text "message must be an object") >>
      Let ("version",version,
        when_ (binary "<>" (field "spec") (some (Name "spec")))
              (Failure_text "unsupported specification") >>
        Let ("id",id,Let ("body",body,continuation)))

    (** Bind the validity check and the consumed byte count to the same decoded character. *)
    let symbol_bound ctx decoding =
      let text = Name "text" and size = Name "size" and decoded = Name "decoded" in
      let decode = Standard (["String";"get_utf_8_uchar"],[text;Number 0]) in
      let uchar op value = Standard (["Uchar";op],[value]) in
      let choice = ref None in
      let complete = Comparison (uchar "utf_decode_length" decoded,size,choice) in
      let valid = both (uchar "utf_decode_is_valid" decoded) complete in
      let code = uchar "to_int" (uchar "utf_decode_uchar" decoded) in
      let nonempty = Let ("decoded",decode,choose valid (some code) none) in
      let body = Let ("size",string_length text,choose (eq size (Number 0)) none nonempty) in
      inspect ctx [] decoding "single_scalar" (Closure ([text],body));
      match !choice with Some unequal -> unequal | None -> refuse "missing symbol size comparison"

    (** The exception is handled only around paragraph construction. *)
    let paragraph_reply ctx info env project expression =
      let body = project "body" and number = project "number" in
      let check_fields = Measured_call ("measured_fields",falsehood,[body]) in
      let parse = Measured_call ("build_block",falsehood,[body]) in
      let result_type = Path.Pdot (Path.Pident (Ident.create_persistent "Stdlib"),"result") in
      match expression.exp_desc with
      | Texp_sequence ({exp_desc=Texp_try (initial,[handler],[]);_},
          {exp_desc=Texp_match (input,[layout;refused],[],Total);_}) ->
          read ctx env check_fields initial;
          let reason = exception_arg (local_invalid info) handler in
          (match handler.c_rhs.exp_desc with
           | Texp_apply (fail,[Nolabel,Arg {exp_desc=Texp_construct (_,ctor,[fmt;literal]);_};
                Nolabel,Arg at;Nolabel,Arg message]) when ctor.cstr_name = "Format" ->
               same env "fail" fail;
               check (constant_string literal = "line %d: %s" && format_text fmt = "line %d: %s");
               read ctx env number at;
               check (references reason message)
           | _ -> refuse "reader paragraph diagnostic differs");
          read ctx env (compose_result parse) input;
          let result = Local ("json_of_layout",[Name "layout"]) in
          let status kind fields = Typed_pattern (result_type,Tag (kind,fields)) in
          read_case ctx env (case (status "Ok" [Name "layout"]) result) layout;
          let fields = [Name "code";Name "range"] in
          let reply = Local ("refusal_response",fields) in
          read_case ctx env (case (status "Error" [Tuple fields]) reply) refused
      | _ -> refuse "reader paragraph result differs"

    let answer_body ctx info env definitions =
      let request = Name "request" in
      let binding = named_binding definitions "answer" in
      let project key = Project (type_path info "request",key,request) in
      let version = project "version" in
      let document = Standard (["String";"equal"],[version;Name "document_protocol"]) in
      let contents = Local ("document_response",[project "number";project "body"]) in
      let envelope = Named_call ("wrap",[Nolabel,version;Labelled "id",project "id";Labelled "response",Name "response"]) in
      match binding.vb_expr.exp_desc with
      | Texp_function (params,Tfunction_body {exp_desc=Texp_let (Nonrecursive,[value],result);_}) ->
          let scope = parameters ctx env [request] params in
          read ctx (("response",variable value.vb_pat) :: scope) envelope result;
          (match value.vb_expr.exp_desc with
           | Texp_ifthenelse (condition,yes,Some no) ->
               read ctx scope document condition;
               read ctx scope contents yes;
               paragraph_reply ctx info scope project no
           | _ -> refuse "reader paragraph dispatch differs")
      | _ -> refuse "reader response wrapper differs"

    (** Follow every successful line and diagnostic from the compiled record projections. *)
    let paragraph_output ctx definitions =
      let names = ["response";"json_of_line";"json_of_diagnostic";"json_of_range";"json_of_size";
                   "json_of_placement";"json_of_attachment";"json_of_trim"] in
      let verify = inspect ctx (bindings_for definitions names) definitions in
      let layout kind = Path.Pdot (Path.Pdot (Path.Pident (Ident.create_persistent "Jlreq"),"Layout"),kind) in
      let field kind name = Project (layout kind,name,Name kind) in
      let integer x = member "of_int" [x] and str x = Tag ("String",[x]) in
      let array xs = Tag ("Array",[xs]) in
      let object_ xs = Tag ("Object",[entries (List.map (fun (k,v) -> Pair (Text k,v)) xs) empty]) in
      let exposed unit_ key x = Exposed (exported (page_module unit_) key,[x]) in
      let many kind key encode = Standard (["List";"map"],[Name ("json_of_" ^ encode);field kind key]) in
      let record name fields = verify ("json_of_" ^ name) (Closure ([Name name],object_ fields)) in
      let interval x = Local ("json_of_range",[x]) in
      let optional x f value = Cases (x,[case (some value) (f value);case none (Tag ("Null",[]))]) in
      let size k = integer (Project (model_path "size",k,Name "size")) in
      record "size" ["inline",size "inline";"block",size "block"];
      let origin key code =
        let index = Name "ordinal" in
        case (Typed_pattern (layout "placement_origin",Tag (key,[index]))) (object_ [code,integer index]) in
      let placement = field "placement" and attachment = field "attachment" in
      let source = Cases (placement "origin",[origin "From_cluster" "cluster";origin "From_construct" "construct"]) in
      let dimensions get = ["range",interval (get "range");"inline",integer (get "inline");
        "block",integer (get "block");"advance",integer (get "advance");"size",Local ("json_of_size",[get "size"])] in
      let orientation get = ["writing_mode",str (exposed "Model" "writing_mode_name" (get "writing_mode"));
                             "transform",str (exposed "Layout" "transform_name" (get "transform"))] in
      let frame = str (exposed "Model" "frame_name" (placement "frame")) in
      record "placement" (["origin",source] @ dimensions placement @ ["frame",frame] @ orientation placement);
      let attached name = attachment ("attachment_" ^ name) in
      let mark value = str (Exposed (exported utf8 "of_scalar",[value])) in
      let symbol = optional (attached "symbol") mark (Name "scalar") in
      record "attachment" (["construct",integer (attached "construct")] @ dimensions attached @
                           orientation attached @ ["symbol",symbol]);
      let trim = field "trim" in
      let side = choose (trim "trim_before") (Text "before") (Text "after") in
      record "trim" ["cluster",integer (trim "trim_cluster");"amount",integer (trim "trim_amount");
                     "side",str side;"rule",str (trim "trim_rule")];
      let line = field "line" in
      let depth = exposed "Num" "clamp_i32" (Standard (["Int64";"of_int"],[line "block_extent"])) in
      let items label write = array (many "line" label write) in
      record "line" ["range",interval (line "line_range");"inline_origin",integer (line "inline_origin");
        "block_origin",integer (line "block_origin");"inline_extent",integer (line "inline_extent");
        "block_extent",integer depth;"clusters",items "clusters" "placement";
        "attachments",items "attachments" "attachment";"trims",items "trims" "trim"];
      let report = field "diagnostic" in
      record "diagnostic" ["code",str (report "code");"severity",str (exposed "Layout" "severity_name" (report "severity"));
                           "range",optional (report "diagnostic_range") interval (Name "range");"jlreq",str (report "jlreq")];
      let lines = Name "lines" and diagnostics = Name "diagnostics" in
      let params l d = [Labelled "lines",l;Labelled "diagnostics",d] in
      let answer = object_ ["lines",array lines;"diagnostics",array diagnostics] in
      verify "response" (Named_closure (params lines diagnostics,answer));
      let project key name = Standard (["List";"map"],[Name name;Project (layout "t",key,Name "layout")]) in
      let args = params (project "lines" "json_of_line") (project "diagnostics" "json_of_diagnostic") in
      verify "json_of_layout" (Closure ([Name "layout"],Named_call ("response",args)))

    (** Check both integer conversions, both endpoints and the echoed identity. *)
    let reply_fields ctx json_ctx info json_definitions definitions =
      paragraph_output ctx definitions;
      let names = ["wrap";"fail";"measured_fields";"build_block";"json_of_layout";"compose_paragraph";
                   "refusal_response";"document_response";"document_protocol";"break_inside_construct";"json_of_range";"spec"] in
      let env = bindings_for definitions names in
      let verify = inspect ctx env definitions in
      let value = Name "value" in
      inspect json_ctx [] json_definitions "of_int"
        (Closure ([value],Tag ("Int",[Standard (["Int64";"of_int"],[value])])));
      let first = Name "first" and last = Name "last" and code = Name "code" in
      let id = Name "id" and response = Name "response" and version = Name "version" in
      let integer n = member "of_int" [n] in
      let array xs = Tag ("Array",[entries xs empty]) and str x = Tag ("String",[x]) in
      let object_ xs = Tag ("Object",[entries (List.map (fun (k,v) -> Pair (Text k,v)) xs) empty]) in
      verify "json_of_range" (Closure ([Tuple [first;last]],array [integer first;integer last]));
      verify "break_inside_construct" (Text "input.break-inside-construct");
      let range = Local ("json_of_range",[Name "range"]) in
      let record = object_ ["code",str code;"range",range] in
      verify "refusal_response" (Closure ([code;Name "range"],object_ ["refusal",record]));
      let fields = object_ ["protocol",str version;"spec",str (Name "spec");"id",str id;"response",response] in
      verify "wrap" (Named_closure ([Nolabel,version;Labelled "id",id;Labelled "response",response],fields));
      answer_body ctx info env definitions

    (** Read the comparison at the actual request handler reached from the byte loop. *)
    let envelope info protocol_info decoding =
      let ctx = { datum = type_path info "t"; cursor = type_path info "reader"; width = None } in
      members ctx (native_bindings info);
      compact_output ctx (native_bindings info);
      let expected,bad,sets,part = expected_bindings protocol_info in
      labels ctx expected;
      let positive = paragraph ctx expected in
      let reversed,spread = document_refusal ctx expected bad sets in
      let root = Path.Pident (Ident.create_persistent "Jlreq_proto") in
      let datum = Path.Pdot (Path.Pdot (root,"Json"),"t") in
      let leading,separator = object_rows { ctx with datum } expected sets part in
      let label = read_partition ctx expected bad in
      let unequal = symbol_bound ctx decoding in
      boundary_reader ctx decoding;
      let bindings = native_bindings protocol_info in
      let axes = requested_page { ctx with datum } protocol_info bindings in
      document_inputs { ctx with datum } protocol_info bindings;
      measured_reader { ctx with datum } protocol_info bindings;
      reply_fields { ctx with datum } ctx protocol_info (native_bindings info) bindings;
      let literals = ["protocol","jlreq.conformance.paragraph/1"; "document_protocol","jlreq.conformance.document/1";
                      "spec","jlreq-2020-08-11+unicode-17.0.0"] in
      let env = bindings_for bindings ("fail" :: "page_geometry" :: List.map fst literals) in
      List.iter (fun (key,value) -> inspect ctx env bindings key (Text value)) literals;
      let choice = ref None and column = ref None in
      let expression = request_check (suite_check protocol_info expected (choice,column)) in
      match (named_binding bindings "request_of_json").vb_expr.exp_desc with
      | Texp_function ([{fp_arg_label=Optional "number";fp_kind=Tparam_optional_default (at,start);_};
                        {fp_arg_label=Nolabel;fp_kind=Tparam_pat input;_}],Tfunction_body body) ->
          check (integer start = 1);
          let scope = ("number",variable at) :: ("envelope",variable input) :: env in
          read ctx scope expression body;
          (match !choice,!column with
          | Some mismatch,Some flipped -> mismatch,positive,unequal,reversed,spread,label,leading,separator,flipped,axes
          | _ -> refuse "missing metadata or column guard")
      | _ -> refuse "reader request parameters differ"

    let digit_width info bindings =
      let ctx = { datum = type_path info "t"; cursor = type_path info "reader"; width = None } in
      let definitions = primitive_readers @ value_readers @ string_readers in
      let names = ["fail";"is_space"] @ List.map (fun (key,_,_) -> key) definitions in
      let env = List.map (fun key -> key,variable (named_binding bindings key).vb_pat) names in
      List.iter (fun (key,args,body) ->
        try function_body ctx env (List.map (fun name -> Name name) args) body (named_binding bindings key).vb_expr
        with Failure why -> refuse (key ^ ": " ^ why)) definitions;
      match ctx.width with Some bound -> bound | None -> refuse "missing decimal conversion limit"
  end

  let json_guard fail number cursor test = match test.exp_desc with
    | Texp_ifthenelse (condition,error,None) when record_field "repeated" cursor condition ->
        diagnostic fail "line %d: object key appears more than once" [number] error;
        "1"
    | Texp_ifthenelse (condition,error,None) when record_field "outside" cursor condition ->
        diagnostic fail "line %d: expected a protocol integer" [number] error;
        "2"
    | _ -> refuse "reader JSON guard differs"

  let json_end fail text cursor end_test = match end_test.exp_desc with
    | Texp_ifthenelse (condition,error,None) ->
        diagnostic fail "trailing text" [] error;
        (match application ["Stdlib";"<>"] condition with
        | [at;size] ->
            check (record_field "at" cursor at && references text (argument ["String";"length"] size))
        | _ -> refuse "reader trailing input test differs")
    | _ -> refuse "reader trailing text can pass"

  let json_value info (local,fail) (text,cursor,number) item =
    match item.exp_desc with
    | Texp_try ({exp_desc=Texp_let (Nonrecursive,[parsed],tail);_},
                [{c_lhs={pat_desc=Tpat_construct (_,ctor,[{pat_desc=Tpat_any;_}],None);_};
                  c_guard=None;c_rhs=bad;_}],[]) when Uid.equal ctor.cstr_uid (local_invalid info) ->
        diagnostic fail "line %d: invalid JSON" [number] bad;
        (match actions tail with
        | [space;finish;out] ->
            check (references (variable parsed.vb_pat) out);
            (match space.exp_desc with
            | Texp_apply (skip,[(Nolabel,Arg input)]) ->
                check (references (local "skip_space") skip && references cursor input)
            | _ -> refuse "reader does not skip whitespace on its cursor");
            json_end fail text cursor finish
        | _ -> refuse "reader JSON suffix differs");
        (match parsed.vb_expr.exp_desc with
        | Texp_apply (read,[(Nolabel,Arg input); (Nolabel,Arg depth)]) ->
            check (references (local "read_value") read && references cursor input);
            integer depth
        | _ -> refuse "reader JSON value differs")
    | _ -> refuse "reader syntax handler differs"

  let json_order info mode (paired,positive,unequal,reversed,spread,label,leading,separator,column,axes) =
    let bindings = native_bindings info in
    let width = Grammar.digit_width info bindings in
    let local key = variable (named_binding bindings key).vb_pat in
    let fail = diagnostic_helper info bindings in
    let parser = named_binding bindings "parse" in
    match parser.vb_expr.exp_desc with
    | Texp_function ([{fp_arg_label=Optional "number";fp_kind=Tparam_optional_default (at,start);_};
                      {fp_arg_label=Nolabel;fp_kind=Tparam_pat input;_}],
                     Tfunction_body {exp_desc=Texp_let (Nonrecursive,[state],
                       {exp_desc=Texp_let (Nonrecursive,[item],tail);_});_}) ->
        check (integer start = 1);
        let cursor = variable state.vb_pat and text = variable input and number = variable at in
        (match state.vb_expr.exp_desc with
        | Texp_record {fields;extended_expression=None;_} ->
            check (Array.length fields = 4 && references text (record_value "text" fields)
                   && integer (record_value "at" fields) = 0);
            tag "false" (record_value "repeated" fields);
            tag "false" (record_value "outside" fields)
        | _ -> refuse "reader JSON cursor differs");
        let limit = json_value info (local,fail) (text,cursor,number) item.vb_expr in
        (match actions tail with
        | [a;b;out] ->
            check (references (variable item.vb_pat) out);
            let order = List.map (json_guard fail number cursor) [a;b] in
            check (List.sort String.compare order = ["1";"2"]);
            (match mode with
            | "page-direction" when paired && not positive && not unequal && not reversed && not spread
                                 && not label && not leading && not separator && not column && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "page-direction\t%d\n" (Bool.to_int axes)
            | _ when axes -> refuse "reader vertical page axes differ"
            | "column-limit" when paired && not positive && not unequal && not reversed && not spread
                                 && not label && not leading && not separator && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "column-limit\t%d\n" (Bool.to_int column)
            | _ when column -> refuse "reader column bound differs"
            | "first-separator" when paired && not positive && not unequal && not reversed && not spread
                                    && not label && not leading && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "first-separator\t%d\n" (Bool.to_int separator)
            | _ when separator -> refuse "reader separator test differs"
            | "leading-rule" when paired && not positive && not unequal && not reversed && not spread
                                  && not label && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "leading-rule\t%d\n" (Bool.to_int leading)
            | _ when leading -> refuse "reader leading rule differs"
            | "blank-label" when paired && not positive && not unequal && not reversed && not spread
                                 && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "blank-label\t%d\n" (Bool.to_int label)
            | _ when label -> refuse "reader blank page check differs"
            | "empty-spreads" when paired && not positive && not unequal && not reversed
                                   && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "empty-spreads\t%d\n" (Bool.to_int spread)
            | _ when spread -> refuse "reader spread comparison differs"
            | "heading-start" when paired && not positive && not unequal && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "heading-start\t%d\n" (Bool.to_int reversed)
            | _ when reversed -> refuse "reader heading comparison differs"
            | "symbol-bound" when paired && not positive && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "symbol-bound\t%d\n" (Bool.to_int unequal)
            | _ when unequal -> refuse "reader symbol length differs"
            | "line-width" when paired && limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "line-width\t%d\n" (Bool.to_int positive)
            | _ when positive -> refuse "reader line width differs"
            | "metadata" when limit = 127 && width = 20 && order = ["1";"2"] ->
                Printf.printf "metadata\t%d\n" (Bool.to_int paired)
            | "json" when paired && width = 20 -> print_endline (String.concat "\t" ("json" :: string_of_int limit :: order))
            | "decimal" when paired && limit = 127 && order = ["1";"2"] -> Printf.printf "decimal\t%d\n" width
            | _ -> refuse "reader JSON settings differ")
        | _ -> refuse "reader JSON validation sequence differs")
    | _ -> refuse "reader JSON arguments differ"

  let run mode =
    ignore (entry ());
    let decoding = native_bindings (annotation utf8 "engines/ocaml/lib/utf8.ml") in
    (match function_parts (named_binding decoding "is_valid") with
    | [text],body ->
        (match application ["Stdlib";"String";"is_valid_utf_8"] body with
        | [input] -> check (references text input)
        | _ -> refuse "reader UTF-8 argument differs")
    | _ -> refuse "reader UTF-8 validation differs");
    let request = annotation protocol "engines/ocaml/proto/protocol.ml" in
    dispatch request;
    let info = annotation json "engines/ocaml/proto/json.ml" in
    let fields = native_bindings info in
    match function_parts (named_binding fields "is_space") with
    | [byte],body ->
        let bytes = alphabet byte body in
        if mode <> "reader" then begin
          check (bytes = ["32";"9";"10";"13"]);
          json_order info mode (Grammar.envelope info request decoding)
        end else print_endline (String.concat "\t" ("all-bytes" :: bytes))
    | _ -> refuse "reader whitespace predicate differs"
end

let main () =
  if Sys.ocaml_version <> "5.5.0" || Sys.int_size <> 63 then refuse "expected OCaml 5.5.0 int63";
  match Array.to_list Sys.argv with
  | [_; "attachment-order"; helper; source; layout; layout_source] ->
    Load_path.init ~auto_include:Load_path.no_auto_include
      ~visible:[Filename.dirname helper; Filename.dirname layout; Config.standard_library] ~hidden:[];
    ignore (annotation layout layout_source);
    let bindings = native_bindings (annotation helper source) in
    attachment_comparator layout (named_binding bindings "attachment_order")
  | [_; "ruby"; helper; source; model; model_source; layout; layout_source;
      pipeline; pipeline_source; spec; style] ->
    Load_path.init ~auto_include:Load_path.no_auto_include
      ~visible:[Filename.dirname helper; Config.standard_library] ~hidden:[];
    ruby_callers helper model model_source pipeline pipeline_source spec style;
    attachment_output_contract Reader.Grammar.positioned_attachments helper layout (annotation pipeline pipeline_source);
    ruby_helpers helper source model model_source layout layout_source
  | [_; "framing"] ->
    (try Reader.framing (Reader.entry ()) with Failure message -> refuse ("reader: " ^ message))
  | [_; ("reader" | "json" | "decimal" | "metadata" | "line-width" | "symbol-bound" | "heading-start" | "empty-spreads" | "blank-label" | "leading-rule" | "first-separator" | "column-limit" | "page-direction") as mode] ->
    (try Reader.run mode with Failure message -> refuse ("reader: " ^ message))
  | [_; "graph"] ->
    dependency "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Pipeline.cmt"
      "build/default/engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Protocol.cmt"
      "engines/ocaml/proto/protocol.ml" "compose";
    dependency "build/default/engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Protocol.cmt"
      "build/default/engines/ocaml/bin/.jlreq_ocaml_engine.eobjs/byte/dune__exe__Jlreq_ocaml_engine.cmt"
      "engines/ocaml/bin/jlreq_ocaml_engine.ml" "answer"
  | [_; helper; source; caller_path; caller_source; num_path; num_source] ->
    let info = annotation helper source in
    caller helper caller_path caller_source num_path num_source;
    (match info.cmt_annots with
     | Implementation {str_items = [
         {str_desc = Tstr_type (_, [declaration]); _};
         {str_desc = Tstr_value (Nonrecursive, [binding]); _}]; _} ->
       domain declaration;
       body (Path.Pident declaration.typ_id) binding
     | _ -> refuse "closed production module differs")
  | _ -> refuse "usage: frontend CMT SOURCE CALLER_CMT CALLER_SOURCE NUM_CMT NUM_SOURCE"

end

let () = Native_ast.main ()
