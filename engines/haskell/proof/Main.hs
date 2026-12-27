-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
module Main (main) where

import Control.Monad (forM_, unless)
import Control.Monad.IO.Class (liftIO)
import Data.List (elemIndex, isPrefixOf, sort)
import Data.Data (Data, cast, gmapQ)
import qualified Data.List.NonEmpty as NonEmpty
import qualified Data.ByteString.Char8 as SourceBytes
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import GHC hiding (entry)
import GHC.Builtin.Names (eqName, minusName, fromIntegerName)
import GHC.Builtin.Types (falseDataCon, trueDataCon, unitDataCon, integerTy, intTy, integerTyConName, boolTy, mkListTy, consDataCon, nilDataCon, tupleDataCon)
import GHC.Core.Type (mkVisFunTysMany, mkTyConTy, mkTyConApp)
import GHC.Core.DataCon (dataConOrigArgTys)
import GHC.Core.TyCo.Rep (scaledThing)
import GHC.Core.TyCo.Compare (eqType)
import qualified GHC.Core as Core
import qualified GHC.Core.Lint as CoreLint
import GHC.Core.Map.Expr (eqCoreExpr)
import qualified GHC.Core.Subst as CoreSubst
import GHC.Core.FVs (exprFreeVars)
import qualified GHC.Core.Utils as CoreUtils
import GHC.Driver.Config.Core.Lint (initLintConfig)
import GHC.Unit.Module.ModGuts (mg_binds)
import GHC.Types.Var.Env (mkInScopeSet)
import GHC.Types.Var.Set (unionVarSet)
import GHC.Types.Id (setIdInfo)
import GHC.Types.Id.Info (vanillaIdInfo)
import GHC.Types.Var (varType)
import GHC.Types.SourceText (il_value)
import GHC.Types.Basic (RecFlag (NonRecursive, Recursive), Boxity (Boxed))
import GHC.Types.Name.Reader (WithUserRdr (..), rdrNameOcc)
import GHC.Types.Name (nameModule_maybe, nameOccName)
import GHC.Types.Name.Occurrence (occNameString, isTcOcc)
import GHC.Types.FieldLabel (flSelector)
import GHC.Data.FastString (unpackFS)
import GHC.Data.StringBuffer (stringToStringBuffer)
import GHC.Utils.Outputable (Outputable, ppr, showSDocUnsafe)
import System.Environment (getArgs)
import System.FilePath ((</>), normalise)

main :: IO ()
main = do
  arguments <- getArgs
  case arguments of
    [libdir, output] -> runGhc (Just libdir) (extract output Nothing)
    [libdir, output, mode] | mode `elem` ["reader","framing","delivery","json","decimal","metadata","line-width","heading-start","empty-spreads","blank-label","leading-rule","first-separator","column-limit","page-direction"] -> runGhc (Just libdir) (extract output (Just mode))
    _ -> fail "usage: haskell-classifier-frontend LIBDIR OUTPUT [reader|framing|delivery|json|decimal|metadata|line-width|heading-start|empty-spreads|blank-label|leading-rule|first-separator|column-limit|page-direction]"

extract :: FilePath -> Maybe String -> Ghc ()
extract output readInput = do
  initial <- getSessionDynFlags
  logger <- getLogger
  (flags, leftovers, _) <- parseDynamicFlags logger initial (map noLoc ["-package-env", "-"])
  unless (null leftovers) (liftIO (fail "unparsed compiler flags"))
  _ <- setSessionDynFlags flags
    { importPaths = ["engines/haskell/src"], backend = interpreterBackend
    , ghcLink = LinkInMemory, objectDir = Just output, hiDir = Just output, verbosity = 0
    }
  target <- guessTarget "engines/haskell/app/Main.hs" Nothing Nothing
  setTargets [target]
  graph <- depanal [] False
  let summaries = mgModSummaries graph
  liftIO (checkGraph summaries)
  mapM_ (\summary -> parseModule summary >>= liftIO . checkReflection) summaries
  model <- selected summaries "Model" >>= parseModule
  liftIO (checkDomains model)
  modelChecked <- typecheckModule model
  liftIO (checkUnit modelChecked)
  modelGroup <- renamed modelChecked
  loaded <- load LoadAllTargets
  case loaded of Failed -> liftIO (fail "production module load failed"); Succeeded -> pure ()
  case readInput of
    Just mode -> do
      selected summaries "Main" >>= parseModule >>= typecheckModule >>= renamed >>= reader mode
      case mode of
        _ | mode `elem` ["json","decimal","metadata","line-width","heading-start","empty-spreads","blank-label","leading-rule","first-separator","column-limit","page-direction"] -> do
          group <- selected summaries "Protocol" >>= parseModule >>= typecheckModule >>= renamed
          core <- selected summaries "Core" >>= parseModule >>= typecheckModule >>= renamed
          costModule <- selected summaries "Arithmetic" >>= parseModule >>= typecheckModule >>= renamed
          normalize <- selected summaries "Normalize" >>= parseModule >>= typecheckModule >>= renamed
          spacing <- selected summaries "Spacing" >>= parseModule >>= typecheckModule >>= renamed
          spec <- selected summaries "Spec" >>= parseModule >>= typecheckModule >>= renamed
          checkWorkType normalize
          questions <- liftIO (SourceBytes.readFile "spec/derived/questions.tsv")
          liftIO (either (fail . ("reader: " ++)) putStrLn
            (spacingEnd spacing >> profileSource spec questions >> profileSetting spec >> styleVocabulary group questions >>
             styleExclusions group >> styleEquations group >> modelTabChecks modelGroup >> refusalChecks core >>
             searchCeiling costModule >> workChecks normalize >> searchChecks core >>
             mathClassChecks spec >> splitChecks normalize >> replyEnvelope group >> jsonChecks mode group))
        _ -> pure ()
    Nothing -> extractClassification modelGroup summaries

-- | Read the blank guard in the successful decoding branch of the executable.
reader :: String -> HsGroup GhcRn -> Ghc ()
reader mode entry = do
  let builtin owner name = externalName owner name False
  catchIO <- builtin "Control.Exception" "catch"
  decode <- builtin "Data.Text.Encoding" "decodeUtf8'"
  every <- builtin "Data.Text" "all"
  unpack <- builtin "Data.Text" "unpack"
  member <- builtin "Prelude" "elem"
  inject <- builtin "Prelude" "pure"
  alternative <- builtin "Prelude" "otherwise"
  noBytes <- builtin "Data.ByteString" "empty"
  output <- OutputFunctions <$> builtin "Data.ByteString" "hPut" <*> builtin "Data.Text" "pack"
    <*> builtin "Data.Text.Encoding" "encodeUtf8" <*> builtin "System.IO" "stdout"
    <*> builtin "System.IO" "hFlush" <*> pure inject
  let checked = do
        checkFatal entry
        (_,mainBody) <- functionBodyNamed entry "Main.main" 0
        case stripExpression (unLoc mainBody) of
          OpApp _ start operator failure
            | expressionName operator == Just catchIO, refers "Main.run" start, refers "Main.ioFailure" failure -> pure ()
          _ -> Left "main bypasses the IO loop"
        (_,setup) <- functionBodyNamed entry "Main.run" 0
        case readerStatements setup of
          [BindStmt {},BodyStmt {},BodyStmt {},BodyStmt {},BodyStmt {},BodyStmt {},LastStmt _ call _ _]
            | Just (loop,[line,total,count,empty]) <- applicationView (unLoc call), qualified loop == "Main.loop"
            , map classInteger [line,total,count] == map Just ["1","0","200000"]
            , expressionName empty == Just noBytes -> pure ()
          _ -> Left "unexpected executable dispatch"
        (parameters,body) <- functionBodyNamed entry "Main.loop" 4
        case (parameters,readerStatements body) of
          ([line,total,count,rest],[BindStmt _ next source, LastStmt _ recordCase _ _])
            | Just (readOne,[used,input]) <- applicationView (unLoc source), qualified readOne == "Main.readOne"
            , expressionName used == Just total, expressionName input == Just rest -> do
                record <- patternVariable next
                (bytes,action) <- readerRecord line record recordCase
                textGuard output (decode,every,member,inject,unpack,alternative) (line,count,bytes) action
          _ -> Left "expected the record read as the first loop action"
  liftIO $ case checked of
    Left reason -> fail ("reader: " ++ reason)
    Right _ | mode `elem` ["json","decimal","metadata","line-width","heading-start","empty-spreads","blank-label","leading-rule","first-separator","column-limit","page-direction"] -> pure ()
    Right _ | mode == "framing" -> either (fail . ("reader: " ++)) putStrLn (chunkReader entry)
    Right (_,debit,end) | mode == "delivery" -> putStrLn ("deliver\t" ++ debit ++ "\t" ++ show end)
    Right (alphabet,_,_) -> putStrLn ("all-chars" ++ concatMap (('\t':) . show . fromEnum) alphabet)

-- | Follow a value bound by a successful page parser into subsequent statements.
pageBind :: ParserStmt -> ReadTerm -> Either String ReadTerm
pageBind (BindStmt XBindStmtRn {xbsrn_bindOp=SyntaxExprRn op} pat expression) expected
  | Just (name,[]) <- applicationView op, qualified name == "GHC.Internal.Base.>>=" = do
      value <- patternVariable pat
      expectRead (occurrence value) expression expected
      pure (variable value)
pageBind _ _ = Left "missing page binding"

-- | Local field readers must use the object bound by the enclosing page parser.
pageLocal :: ParserStmt -> String -> Either String ParserBinding
pageLocal (LetStmt _ local) name = do
  bindings <- parserBindings local
  unless (length bindings == 1) (Left "unexpected page helper")
  parserHelper bindings name
pageLocal _ _ = Left "missing page helper"

-- | Check lookup, optional-value conversion and the count used for the paragraph limits.
pageDefaults :: HsGroup GhcRn -> Either String ()
pageDefaults group = do
  (optional,select) <- functionBodyNamed group "Protocol.optional" 3
  case optional of
    [key,readValue,fields] -> do
      let member = Primitive "GHC.Internal.List.lookup" [variable key,variable fields]
      expectRead "optional field" select (walk (variable readValue) member)
    _ -> Left "missing optional field parser"
  (args,body) <- functionBodyNamed group "Protocol.defaulted" 4
  case args of
    [key,fallback,readValue,fields] -> do
      let fromOption = Primitive "GHC.Internal.Data.Maybe.maybe" [variable fallback,baseTerm "id" []]
          value = protocolTerm "optional" (map variable [key,readValue,fields])
      expectRead "default value" body (readMap fromOption value)
    _ -> Left "missing default value"
  (numbers,parse) <- functionBodyNamed group "Protocol.smallPositive" 1
  case numbers of
    [n] -> expectRead "page line count" parse (readMap (numberTerm "fromInteger" [])
      (protocolTerm "integer" [Decimal "1",Decimal "65535",variable n]))
    _ -> Left "missing paragraph limit"
  let bad = Primitive "GHC.Internal.Data.Either.Left" [Message "Expected an array."]
  (patterns,rhs) <- recordedEquation group "array" 2 bad
  case patterns of
    [test,items] -> do
      predicate <- pageVariable test
      values <- constructorField "Protocol.Array" items >>= pageVariable
      unguarded rhs >>= \value -> expectRead "array elements" value (walk predicate values)
    _ -> Left "missing array parser"
  (reasons,wrap) <- functionBodyNamed group "Protocol.documentField" 1
  case reasons of
    [reason] -> do
      let failure = Primitive "GHC.Internal.Data.Either.Left" [variable reason]
      expectRead "page diagnostic" wrap (Primitive "GHC.Internal.Data.Either.either"
        [baseTerm "const" [failure],Primitive "GHC.Internal.Data.Either.Right" []])
    _ -> Left "missing page diagnostic"
  where
    walk f items = Primitive "GHC.Internal.Data.Traversable.traverse" [f,items]

-- | Only interior gaps contribute to the span, whose maximum is inclusive.
pageSpan :: HsGroup GhcRn -> Either String ()
pageSpan group = do
  (args,body) <- functionBodyNamed group "Protocol.gridSpan" 3
  case (map variable args,readerStatements body) of
    ([cell,count,gap],[local,BodyStmt _ check _ _,LastStmt _ result _ _]) -> do
      (extent,parameters,total) <- pageLocal local "extent"
      unless (null parameters) (Left "unexpected span parameters")
      let productOf a b = numberTerm "*" [a,b]
          spaces = productOf (numberTerm "-" [count,Decimal "1"]) gap
          fits = comparisonTerm "<=" [variable extent,Decimal "2147483647"]
      expectRead "cells and gaps" total (pagePlus (productOf count cell) spaces)
      expectRead "page overflow" check (protocolTerm "ensure" [fits,Message "page dimension exceeds i32"])
      expectRead "validated span" result (readPure (variable extent))
    _ -> Left "missing page span"

-- | Every exception list is checked independently for positive and distinct physical pages.
pageLeaves :: HsLocalBinds GhcRn -> Either String ReadTerm
pageLeaves local = do
  (leaves,args,body) <- documentHelper local "leaves"
  case (args,readerStatements body) of
    ([item],[values,choice,BodyStmt _ check _ _,LastStmt _ result _ _]) -> do
      pages <- pageBind values (protocolTerm "array" [recordedName "positive",variable item])
      (chosen,parameters,collect) <- pageLocal choice "chosen"
      unless (null parameters) (Left "changed exception set arity")
      expectRead "exception set" collect (noteSet "fromList" [pages])
      let same = pageEq (noteSet "size" [variable chosen]) (pageLength pages)
      expectRead "distinct exceptions" check (protocolTerm "ensure" [same,Message "repeated page number"])
      expectRead "selected exceptions" result (readPure (variable chosen))
      pure (variable leaves)
    _ -> Left "missing exception set"

-- | Resolve the nonempty title and its two measured dimensions.
pageTitle :: HsLocalBinds GhcRn -> Either String ReadTerm
pageTitle local = do
  (title,args,body) <- documentHelper local "title"
  case (args,readerStatements body) of
    ([item],[members,text,BodyStmt _ check _ _,extent,LastStmt _ result _ _]) -> do
      fields <- pageBind members (protocolTerm "object" [ReadList [Message "text",Message "size"],variable item])
      name <- pageBind text (protocolTerm "required" [Message "text",recordedName "stringValue",fields])
      expectRead "running head length" check
        (protocolTerm "ensure" [pageNot (pageNull name),Message "empty running head"])
      size <- pageBind extent (protocolTerm "required" [Message "size",recordedName "size",fields])
      expectRead "running head" result (readPure (ReadPair name size))
      pure (variable title)
    _ -> Left "unexpected running head fields"

-- | Bind the exact edge and spacing tables and the required Boolean constructor.
pageOptions :: HsLocalBinds GhcRn -> Either String (ReadTerm,ReadTerm,ReadTerm)
pageOptions local = do
  let edgeNames = [("top-outer","TopOuter"),("top-center","TopCenter"),("bottom-outer","BottomOuter"),
                   ("bottom-center","BottomCenter"),("fore-edge","ForeEdge")]
  (edge,args,table) <- documentHelper local "edge"
  (spacing,params,choices) <- documentHelper local "spacing"
  unless (null args && null params) (Left "changed edge helper arity")
  expectRead "label edges" table (protocolTerm "enum"
    [ReadList [ReadPair (Message key) (recordedName position) | (key,position) <- edgeNames]])
  expectRead "pair spacing" choices (pagePair "double" "one-and-half")
  let bad = Primitive "GHC.Internal.Data.Either.Left" [Message "invalid inset"]
  (flag,patterns,result) <- foldEquation local "flag" bad
  case patterns of
    [boolean] -> do
      value <- constructorField "Protocol.Boolean" boolean >>= pageVariable
      expectRead "inset flag" result (Primitive "GHC.Internal.Data.Either.Right" [value])
      pure (variable edge,variable spacing,variable flag)
    _ -> Left "unexpected inset flag"

pagePair :: String -> String -> ReadTerm
pagePair first second = protocolTerm "enum" [ReadList
  [ReadPair (Message first) (readBoolean False),ReadPair (Message second) (readBoolean True)]]

-- | Follow the page copy constructor through all three independent omission lists.
pageCopyReader :: HsGroup GhcRn -> Either String ()
pageCopyReader group = case [unLoc cases | (name,MG _ cases) <- functions group,
    qualified name == "Protocol.readPageCopy"] of
  [[L _ Match {m_pats=parameters,m_grhss=rhs}]] -> do
    body <- directResult rhs
    let local = grhssLocalBinds rhs
    case (unLoc parameters,readerStatements body) of
      ([value],[members,recto,verso,folio,BodyStmt _ check _ _,LastStmt _ result _ _]) -> do
        argument <- pageVariable value
        let keys = ["odd_head","even_head","page_number","head_position","number_position","gap","inset",
                    "pair_spacing","number_clearance","omit_heads_on","omit_numbers_on","bottom_center_numbers_on"]
        fields <- pageBind members (protocolTerm "object" [ReadList (map Message keys),argument])
        title <- pageTitle local
        leaves <- pageLeaves local
        (edge,spacing,flag) <- pageOptions local
        let option key decodeField = protocolTerm "optional" [Message key,decodeField,fields]
            fallback key defaultValue decodeField = protocolTerm "defaulted" [Message key,defaultValue,decodeField,fields]
            exceptions key = fallback key (noteSet "empty" []) leaves
        front <- pageBind recto (option "odd_head" title)
        reverseHead <- pageBind verso (option "even_head" title)
        numeral <- pageBind folio (option "page_number" (recordedName "size"))
        let present = notePresent front
            numbered = pageBoth (pageNot (notePresent reverseHead)) (notePresent numeral)
            allowed = comparisonTerm "||" [present,numbered]
        expectRead "running head requirement" check (protocolTerm "ensure" [allowed,Message "missing running head"])
        let initial = readMap (protocolTerm "PageCopy" [front,reverseHead,numeral])
                        (fallback "head_position" (recordedName "TopOuter") edge)
            settings = [fallback "number_position" (recordedName "BottomOuter") edge,
                        option "gap" (recordedName "nonNegative"),option "inset" flag,
                        fallback "pair_spacing" (readBoolean False) spacing,
                        fallback "number_clearance" (readBoolean False) (pagePair "adjacent" "overlap"),
                        exceptions "omit_heads_on",exceptions "omit_numbers_on",exceptions "bottom_center_numbers_on"]
        expectRead "label settings" result (foldl (\prior next -> baseTerm "<*>" [prior,next]) initial settings)
      _ -> Left "unexpected page labels"
  _ -> Left "missing page copy reader"

-- | The measured width is the sum of the third and sixth fields of the checked area.
parallelSpan :: HsGroup GhcRn -> Either String ()
parallelSpan group =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol.parallelWidth"] of
    [[L _ Match {m_pats=pats,m_grhss=rhs}]]
      | [L _ (ParPat _ (L _ ConPat {pat_con=ctor,pat_args=PrefixCon fields}))] <- unLoc pats
      , qualified (unWithUserRdr (unLoc ctor)) == "Protocol.ParallelArea"
      , [L _ (WildPat _),L _ (WildPat _),spanPat,L _ (WildPat _),L _ (WildPat _),gapPat,L _ (WildPat _)] <- fields -> do
          extent <- pageVariable spanPat
          clearance <- pageVariable gapPat
          expression <- unguarded rhs
          expectRead "parallel width" expression (pagePlus extent clearance)
    _ -> Left "unexpected parallel area projection"

-- | Follow the requested edge and physical lengths through the checks on the parallel note area.
parallelReader :: HsGroup GhcRn -> Either String ()
parallelReader group = do
  parallelSpan group
  (args,body) <- functionBodyNamed group "Protocol.readParallelArea" 4
  case (map variable args,readerStatements body) of
    ([vertical,em,across,item],[members,edge,BodyStmt _ sideCheck _ _,size,count,leading,distance,space,
      choice,BodyStmt _ allowed _ _,BodyStmt _ boundary _ _,LastStmt _ output _ _]) -> do
      let names = ["edge","em","characters_per_line","line_gap","note_gap","clearance","adjustment"]
      fields <- pageBind members (protocolTerm "object" [ReadList (map Message names),item])
      let required key check = protocolTerm "required" [Message key,recordedName check,fields]
          setting key def check = protocolTerm "defaulted" [Message key,def,recordedName check,fields]
          ensure condition reason = protocolTerm "ensure" [condition,Message reason]
          eitherWay x y = comparisonTerm "||" [x,y]
      side <- pageBind edge (required "edge" "stringValue")
      let at name = pageEq side (Message name)
          edges a b = eitherWay (at a) (at b)
      expectRead "parallel edge" sideCheck
        (ensure (Branch vertical (edges "head" "foot") (edges "right" "fore-edge")) "parallel edge")
      cell <- pageBind size (required "em" "positive")
      chars <- pageBind count (required "characters_per_line" "positive")
      let half = Primitive "GHC.Internal.Real.div" [pagePlus cell (Decimal "1"),Decimal "2"]
      line <- pageBind leading (setting "line_gap" half "nonNegative")
      gap <- pageBind distance (setting "note_gap" line "nonNegative")
      clearance <- pageBind space (setting "clearance" (pagePlus em em) "nonNegative")
      unit <- pageBind choice (setting "adjustment" (Message "page") "stringValue")
      let spread = pageEq unit (Message "spread")
          policy = eitherWay (pageEq unit (Message "page")) (pageBoth vertical spread)
          extent = numberTerm "*" [cell,chars]
          fits = comparisonTerm "<=" [pagePlus (pagePlus across extent) clearance,Decimal "2147483647"]
          smaller = comparisonTerm "<" [cell,em]
      expectRead "parallel adjustment" allowed (ensure policy "parallel adjustment")
      expectRead "combined page size" boundary (ensure (pageBoth smaller fits) "parallel size")
      expectRead "parallel area" output
        (readPure (protocolTerm "ParallelArea" [side,cell,extent,line,gap,clearance,spread]))
    _ -> Left "missing parallel area reader"

-- | Validate the request page and the two local functions that read its fields.
pageFields :: ReadTerm -> ParserStmt -> ParserStmt -> ParserStmt -> Either String (ReadTerm,Name,Name)
pageFields request members scalarReader limits = do
  let keys = ["em","characters_per_line","lines_per_column","columns","line_gap","column_gap",
              "parallel_area","orphan_minimum_lines","widow_minimum_lines","labels"]
      object = protocolTerm "object" [ReadList (map Message keys)]
      select = protocolTerm "required" [Message "page",object,request]
      diagnostic key = baseTerm "++" [Message "invalid page ",variable key]
  fields <- pageBind members (baseTerm "$" [protocolTerm "documentField" [Message "invalid page"],select])
  (field,parameters,check) <- pageLocal scalarReader "field"
  case parameters of
    [name,predicate] -> do
      let readValue = protocolTerm "required" [variable name,variable predicate,fields]
      expectRead "page count" check (protocolTerm "documentField" [diagnostic name,readValue])
    _ -> Left "missing page field parser"
  (limit,keysRead,readLimit) <- pageLocal limits "limit"
  case keysRead of
    [key] -> do
      let fallback = protocolTerm "defaulted" [variable key,Decimal "1",recordedName "smallPositive",fields]
      expectRead "page limit" readLimit (protocolTerm "documentField" [diagnostic key,fallback])
    _ -> Left "missing paragraph limits"
  pure (fields,field,limit)

-- | Read the transposition at the tuple binding that supplies both physical lengths.
pageAxes :: HsLocalBinds GhcRn -> (ReadTerm,ReadTerm,ReadTerm) -> Either String (ReadTerm,ReadTerm,String)
pageAxes (HsValBinds _ (XValBindsLR (NValBinds bindings []))) (vertical,inline,block)
  | [L _ PatBind {pat_lhs=L _ (TuplePat _ [width,height] Boxed),pat_rhs=axes}] <-
      [v | (NonRecursive,values) <- bindings,v@(L _ PatBind {}) <- values]
  , length [v | (_,values) <- bindings,v <- values] == 3 = do
      across <- pageVariable width
      down <- pageVariable height
      choice <- unguarded axes >>= readTerm
      let horizontal = ReadPair inline block
      case () of
        _ | choice == Branch vertical (ReadPair block inline) horizontal -> pure (across,down,"0")
          | choice == Branch vertical horizontal horizontal -> pure (across,down,"1")
          | otherwise -> Left "unexpected axis selection"
pageAxes _ _ = Left "missing page axes"

-- | Require both the serialized grid and the page settings to use the same checked span.
pageOutput :: HsLocalBinds GhcRn -> LHsExpr GhcRn -> (ReadTerm,ReadTerm,ReadTerm)
  -> (ReadTerm,[ReadTerm]) -> Either String String
pageOutput local result axes (measure,inputs) = do
  (width,height,direction) <- pageAxes local axes
  (grid,parameters,record) <- documentHelper local "grid"
  (settings,args,layout) <- documentHelper local "settings"
  unless (null parameters && null args) (Left "changed page output arity")
  let field key n = ReadPair (Message key) (protocolTerm "Number" [n])
      values = [field "width" width,field "height" height,field "line_extent" measure]
  expectRead "physical page" record (protocolTerm "Object" [ReadList values])
  expectRead "column settings" layout (protocolTerm "PageGrid" inputs)
  expectRead "page output" result (readPure (Triple measure (variable grid) (noteJust (variable settings))))
  pure direction

-- | Follow all six scalars and both line limits from the document to the page constructor.
requestedPage :: HsGroup GhcRn -> Either String String
requestedPage group = do
  pageDefaults group
  pageSpan group
  pageCopyReader group
  parallelReader group
  (args,body) <- functionBodyNamed group "Protocol.pageGeometry" 2
  steps <- parserSteps body
  case (args,steps) of
    ([request,mode],[members,scalarReader,cell,characters,capacity,count,leading,gutter,
        measure,across,down,limits,orphans,widows,band,combined,copy,LetStmt _ local,LastStmt _ result _ _]) -> do
      (fields,field,limit) <- pageFields (variable request) members scalarReader limits
      let metric key predicate = Bound field [Message key,recordedName predicate]
          positive key = metric key "positive"
          gap key = metric key "nonNegative"
          vertical = pageEq (variable mode) (Message "vertical-rl")
      em <- pageBind cell (positive "em")
      chars <- pageBind characters (positive "characters_per_line")
      rows <- pageBind capacity (positive "lines_per_column")
      columns <- pageBind count (positive "columns")
      lineGap <- pageBind leading (gap "line_gap")
      columnGap <- pageBind gutter (gap "column_gap")
      extent <- pageBind measure (protocolTerm "gridSpan" [em,chars,Decimal "0"])
      bodyWidth <- pageBind across (protocolTerm "gridSpan" [extent,columns,columnGap])
      block <- pageBind down (protocolTerm "gridSpan" [em,rows,lineGap])
      orphan <- pageBind orphans (Bound limit [Message "orphan_minimum_lines"])
      widow <- pageBind widows (Bound limit [Message "widow_minimum_lines"])
      let accept = protocolTerm "readParallelArea" [vertical,em,bodyWidth]
          readArea = protocolTerm "optional" [Message "parallel_area",accept,fields]
      area <- pageBind band (protocolTerm "documentField" [Message "invalid parallel note area",readArea])
      (name,parameters,physical) <- pageLocal combined "inline"
      unless (null parameters) (Left "unexpected inline length parameters")
      let extra = Primitive "GHC.Internal.Data.Maybe.maybe" [Decimal "0",recordedName "parallelWidth",area]
      expectRead "parallel page extent" physical (pagePlus bodyWidth extra)
      let inline = variable name
      let selection = protocolTerm "optional" [Message "labels",recordedName "readPageCopy",fields]
      labels <- pageBind copy (protocolTerm "documentField" [Message "invalid page labels",selection])
      let inputs = [vertical,columns,rows,pagePlus extent columnGap,pagePlus em lineGap,em,extent,orphan,widow,labels,area]
      pageOutput local result (vertical,inline,block) (extent,inputs)
    _ -> Left "missing requested page geometry"

-- | Retain the line number and diagnostic wrapper used by both document branches.
documentMessages :: Name -> HsLocalBinds GhcRn -> Either String (Name,Name)
documentMessages line local = do
  helpers <- parserBindings local
  (explain,args,message) <- parserHelper helpers "explain"
  (field,inputs,action) <- parserHelper helpers "field"
  case (args,inputs) of
    ([reason],[problem]) | length helpers == 2 -> do
      let append a b = baseTerm "++" [a,b]
          shown = Primitive "GHC.Internal.Show.show" [variable line]
      expectRead "document line" message (append (Message "line ") (append shown (append (Message ": ") (variable reason))))
      expectRead "document diagnostic" action (protocolTerm "documentField" [Bound explain [variable problem]])
      pure (explain,field)
    _ -> Left "unexpected document diagnostic helpers"

-- | Exactly one lookup must succeed, including when the supplied value is null.
documentMeasure :: (Name,Name) -> (ReadTerm,ReadTerm) -> ParserStmt -> Either String (ReadTerm,ReadTerm,ReadTerm)
documentMeasure (explain,field) (document,mode)
    (BindStmt XBindStmtRn {xbsrn_bindOp=SyntaxExprRn op} (L _ (TuplePat _ [width,grid,settings] Boxed)) choice)
  | Just (bind,[]) <- applicationView op, qualified bind == "GHC.Internal.Base.>>=" = do
      let member key = Primitive "GHC.Internal.List.lookup" [Message key,document]
          pagedRead = protocolTerm "pageGeometry" [document,mode]
          left = Primitive "GHC.Internal.Data.Either.Left" []
          right = Primitive "GHC.Internal.Data.Either.Right" []
      alternatives <- envelopeCase (ReadPair (member "page") (member "line_extent")) choice
      case alternatives of
        [page,continuous,other] -> do
          (present,paged) <- measureArm True page
          (extent,single) <- measureArm False continuous
          case unLoc present of
            WildPat _ -> pure ()
            _ -> Left "unexpected page binding"
          expectRead "paged measure" paged
            (Primitive "GHC.Internal.Data.Either.either" [baseTerm "." [left,variable explain],right,pagedRead])
          value <- pageVariable extent
          steps <- parserSteps single
          case steps of
            [check,LastStmt _ result _ _] -> do
              measure <- pageBind check (Bound field [Message "invalid line_extent",protocolTerm "positive" [value]])
              expectRead "continuous measure" result
                (readPure (Triple measure (recordedName "Null") (Primitive "GHC.Internal.Maybe.Nothing" [])))
            _ -> Left "missing line extent"
          envelopeFailure explain "expected a page grid or a line extent" other
          (,,) <$> pageVariable width <*> pageVariable grid <*> pageVariable settings
        _ -> Left "unexpected document measure branches"
  where
    measureArm :: Bool -> EnvelopeArm -> Either String (LPat GhcRn,LHsExpr GhcRn)
    measureArm paged (L _ (TuplePat _ [a,b] Boxed),rhs)
      | (found,L _ ConPat {pat_con=missing,pat_args=PrefixCon []}) <- if paged then (a,b) else (b,a)
      , qualified (unWithUserRdr (unLoc missing)) == "GHC.Internal.Maybe.Nothing" =
          (,) <$> constructorField "GHC.Internal.Maybe.Just" found <*> unguarded rhs
    measureArm _ _ = Left "unexpected page and line extent patterns"
documentMeasure _ _ _ = Left "missing document measure"

-- | Only a block heading can select several columns.
-- The explicit start is zero-based and the final legal start is inclusive.
headingColumns :: HsGroup GhcRn -> Either String ()
headingColumns group = do
  (args,rhs) <- recordedEquation group "spanning" 1 (Primitive "GHC.Internal.Maybe.Nothing" [])
  case args of
    [arg] -> do
      wrapped <- constructorField "GHC.Internal.Maybe.Just" arg
      fields <- headingFields "Heading" wrapped
      case fields of
        [L _ WildPat {},L _ WildPat {},L _ WildPat {},spanPat] -> do
          across <- pageVariable spanPat
          body <- unguarded rhs
          expectRead "heading span" body across
        _ -> Left "unexpected fields of a spanning heading"
    _ -> Left "expected a heading role"
  (params,body) <- functionBodyNamed group "Protocol.fitsColumns" 2
  case params of
    [grid,title] -> do
      alternatives <- envelopeCase (protocolTerm "spanning" [variable title]) body
      case alternatives of
        [(item,limited),(L _ ConPat {pat_con=ctor,pat_args=PrefixCon []},unlimited)]
          | qualified (unWithUserRdr (unLoc ctor)) == "GHC.Internal.Maybe.Nothing" -> do
            normal <- unguarded unlimited
            expectRead "ordinary heading" normal (readBoolean True)
            fields <- constructorField "GHC.Internal.Maybe.Just" item >>= headingFields "ColumnSpan"
            values <- traverse pageVariable fields
            case values of
              [count,start] -> do
                let first = Primitive "GHC.Internal.Data.Maybe.fromMaybe" [Decimal "0",start]
                    fits = comparisonTerm "<=" [pagePlus first count,protocolTerm "pageColumns" [variable grid]]
                test <- unguarded limited
                expectRead "last heading column" test fits
              _ -> Left "unexpected span fields"
        _ -> Left "expected a span or an ordinary heading"
    _ -> Left "expected a grid and a heading"
  where
    headingFields :: String -> LPat GhcRn -> Either String [LPat GhcRn]
    headingFields tag (L _ (ParPat _ nested)) = headingFields tag nested
    headingFields tag (L _ ConPat {pat_con=ctor,pat_args=PrefixCon fields})
      | qualified (unWithUserRdr (unLoc ctor)) == "Protocol." ++ tag = pure fields
    headingFields _ _ = Left "unexpected heading constructor"

-- | Both body and note composition propagate engine failures and the original refusal interval.
pageComposition :: Name -> Name -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String [EnvelopeArm]
pageComposition compose refuse key request expression = do
  arms <- envelopeCase (Bound compose [request]) expression
  case arms of
    (failure,bad):(refusal,stop):rest -> do
      message <- constructorField "GHC.Internal.Data.Either.Left" failure >>=
        constructorField "Model.EngineError" >>= pageVariable
      errorBody <- unguarded bad
      expectRead "page composition error" errorBody (Primitive "GHC.Internal.Data.Either.Left"
        [Primitive "Data.Text.Show.unpack" [message]])
      fields <- constructorField "GHC.Internal.Data.Either.Right" refusal >>= modelPattern "Refusal"
      values <- traverse pageVariable fields
      case values of
        [code,range] -> do
          reply <- unguarded stop
          expectRead "page paragraph refusal" reply (Bound refuse [key,code,range])
          pure rest
        _ -> Left "unexpected page refusal fields"
    _ -> Left "missing page refusal"

-- | Resolve recursive helpers in the same let as the dispatch.
pageLoop :: HsLocalBinds GhcRn -> String -> Either String (Name,[LMatch GhcRn (LHsExpr GhcRn)])
pageLoop (HsValBinds _ (XValBindsLR (NValBinds groups []))) wanted = case
    [(unLoc name,unLoc matches) | (Recursive,values) <- groups,
      L _ FunBind {fun_id=name,fun_matches=MG _ matches} <- values, occurrence (unLoc name) == wanted] of
  [loop] -> pure loop
  _ -> Left ("missing page loop " ++ wanted)
pageLoop _ _ = Left "unexpected page loop bindings"

-- | The caller passes the code and both endpoints from the same optional pair.
refusalPair :: LPat GhcRn -> Either String (ReadTerm,ReadTerm)
refusalPair pat = do
  pair <- constructorField "GHC.Internal.Maybe.Just" pat
  case unLoc pair of
    TuplePat _ [code,range] Boxed -> (,) <$> pageVariable code <*> pageVariable range
    _ -> Left "expected a refusal code and range"

-- | A heading error must cover the complete source and precede the next body block.
pageHeading :: Name -> Name -> Name -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> [EnvelopeArm] -> Either String ()
pageHeading grid refuse recur (key,role,request,rest) [(reason,stop),(rejected,bad),(admitted,ok)] = do
  (code,range) <- refusalPair reason
  unguarded stop >>= \answer -> expectRead "page paragraph refusal" answer (Bound refuse [key,code,range])
  mapM_ permitted [rejected,admitted]
  let title = protocolTerm "asTitle" [role]
      end = Primitive "Spacing.sourceEnd" [request]
      outside = pageNot (protocolTerm "fitsColumns" [variable grid,title])
      invalid = pageBoth (notePresent title) (comparisonTerm "||" [pageEq end (Decimal "0"),outside])
      failure = Bound refuse [key,Message "layout.heading-does-not-fit",modelTerm "Range" [Decimal "0",end]]
  recordedGuard "page heading" bad invalid failure
  next <- unguarded ok
  expectRead "next body block" next (Bound recur [rest])
  where
    permitted (L _ ConPat {pat_con=ctor,pat_args=PrefixCon []})
      | qualified (unWithUserRdr (unLoc ctor)) == "GHC.Internal.Maybe.Nothing" = pure ()
    permitted _ = Left "expected a paragraph without a refusal"
pageHeading _ _ _ _ _ = Left "unexpected heading alternatives"

-- | Each row keeps its byte position, the current note's identifier and the original line.
noteLines :: ReadTerm -> ReadTerm -> ReadTerm -> ParserBinding -> Either String ReadTerm
noteLines key note input (name,[],expression) = case stripExpression (unLoc expression) of
  HsDo _ ListComp statements
    | [BindStmt _ item source,LastStmt _ row _ _] <- map unLoc (unLoc statements) -> do
        line <- pageVariable item
        expectRead "note line source" source input
        expectRead "note row" row (ReadPair (protocolTerm "noteByte" [note]) (protocolTerm "Row" [key,line,note]))
        pure (variable name)
  _ -> Left "missing note row comprehension"
noteLines _ _ _ _ = Left "unexpected note row arguments"

-- | Lookup follows body order, with stable sorting inside each paragraph.
noteLookup :: ReadTerm -> ReadTerm -> ParserBinding -> Either String ReadTerm
noteLookup paragraphs sorted (name,[],expression) = case stripExpression (unLoc expression) of
  HsDo _ ListComp statements
    | [BindStmt _ (L _ (TuplePat _ [idPat,L _ WildPat {},L _ WildPat {}] Boxed)) blocks,
       BindStmt _ (L _ (TuplePat _ [L _ WildPat {},linePat] Boxed)) rows,
       LastStmt _ answer _ _] <- map unLoc (unLoc statements) -> do
        key <- pageVariable idPat
        line <- pageVariable linePat
        expectRead "note paragraph order" blocks paragraphs
        expectRead "note line order" rows (Primitive "Data.Map.Internal.findWithDefault" [emptyListTerm,key,sorted])
        expectRead "ordered note row" answer (ReadPair key line)
        pure (variable name)
  _ -> Left "missing note lookup"
noteLookup _ _ _ = Left "unexpected note lookup arguments"

-- | Use the depth of the last baseline plus one em, with the separator only on the first line.
noteCapacity :: HsGroup GhcRn -> Either String ()
noteCapacity group = do
  (args,room) <- functionBodyNamed group "Protocol.columnDepth" 1
  case args of
    [grid] -> do
      let field key = protocolTerm key [variable grid]
          gaps = numberTerm "-" [field "columnLines",Decimal "1"]
      expectRead "column depth" room (pagePlus (numberTerm "*" [gaps,field "lineStep"]) (field "pageEm"))
    _ -> Left "missing column grid"
  (params,body) <- functionBodyNamed group "Protocol.noteDepth" 2
  case (params,stripExpression (unLoc body)) of
    ([leading,line],HsLet _ local total) -> do
      defs <- parserBindings local
      (name,fields,measure) <- parserHelper defs "depth"
      unless (null fields && length defs == 1) (Left "unexpected line depth arguments")
      expectRead "note line depth" measure (modelTerm "lineBlockExtent" [variable line])
      let depth = variable name
          gap = Primitive "GHC.Internal.Real.div" [pagePlus depth (Decimal "1"),Decimal "2"]
          rule = Branch (variable leading) (Decimal "2") (Decimal "0")
      expectRead "note depth with its gap and rule" total (pagePlus (pagePlus depth gap) rule)
    _ -> Left "missing note depth"

-- | Bind the target and the three fields of the note row at the same occurrence.
noteRowPattern :: LPat GhcRn -> Either String [LPat GhcRn]
noteRowPattern (L _ (TuplePat _ [source,L _ ConPat {pat_con=ctor,pat_args=PrefixCon fields}] Boxed))
  | qualified (unWithUserRdr (unLoc ctor)) == "Protocol.Row" = pure (source:fields)
noteRowPattern _ = Left "expected a paragraph paired with a note row"

-- | Both area filters use the parallel flag on the row under examination.
noteParallelTest :: LPat GhcRn -> Either String ReadTerm
noteParallelTest pat = do
  fields <- noteRowPattern pat
  case fields of
    [L _ WildPat {},L _ WildPat {},L _ WildPat {},item] -> do
      note <- pageVariable item
      pure (protocolTerm "noteParallel" [note])
    _ -> Left "unexpected note area pattern"

ordinaryTest :: HsLocalBinds GhcRn -> Either String ReadTerm
ordinaryTest (HsValBinds _ (XValBindsLR (NValBinds groups []))) = case
    [(unLoc name,unLoc matches) | (NonRecursive,values) <- groups,
      L _ FunBind {fun_id=name,fun_matches=MG _ matches} <- values, occurrence (unLoc name) == "ordinary"] of
  [(name,[L _ Match {m_pats=params,m_grhss=rhs}])] | [row] <- unLoc params -> do
    test <- noteParallelTest row
    expression <- unguarded rhs
    expectRead "ordinary note" expression (pageNot test)
    pure (variable name)
  _ -> Left "missing ordinary note filter"
ordinaryTest _ = Left "unexpected note filter bindings"

-- | Keep the input sequence and check every guard, including its order.
noteComprehension :: HsLocalBinds GhcRn -> String -> ReadTerm ->
  (LPat GhcRn -> Either String ([ReadTerm],ReadTerm)) -> Either String ReadTerm
noteComprehension local wanted items check = do
  (name,args,body) <- documentHelper local wanted
  case (args,stripExpression (unLoc body)) of
    ([],HsDo _ ListComp statements)
      | BindStmt _ pat input:rest <- map unLoc (unLoc statements)
      , LastStmt _ out _ _:guards <- reverse rest -> do
        expectRead (wanted ++ " input") input items
        (tests,output) <- check pat
        found <- traverse readGuard (reverse guards)
        unless (found == tests) (Left ("unexpected guards for " ++ wanted))
        expectRead (wanted ++ " output") out output
        pure (variable name)
    _ -> Left ("missing note comprehension for " ++ wanted)
  where
    readGuard (BodyStmt _ test _ _) = readTerm test
    readGuard _ = Left "unexpected note statement"

-- | The body receives nonempty ordinary groups, and the band receives complete parallel rows.
noteAreas :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String (ReadTerm,ReadTerm)
noteAreas local sorted ordered = do
  ordinary <- ordinaryTest local
  (name,args,kept) <- documentHelper local "released"
  unless (null args) (Left "unexpected note group arguments")
  let nonempty = baseTerm "." [comparisonTerm "not" [],Primitive "GHC.Internal.Data.Foldable.null" []]
      groups = Primitive "Data.Map.Strict.Internal.map" [Primitive "GHC.Internal.List.filter" [ordinary],sorted]
  expectRead "nonempty ordinary groups" kept (Primitive "Data.Map.Internal.filter" [nonempty,groups])
  band <- noteComprehension local "band" ordered $ \pat -> case unLoc pat of
    AsPat _ allRows row -> do
      test <- noteParallelTest row
      pure ([test],variable (unLoc allRows))
    _ -> Left "missing parallel note row"
  pure (variable name,band)

-- | Parallel lines take priority, followed by oversize margin notes and heading targets.
noteFailures :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> ReadTerm -> ReadTerm -> Either String ReadTerm
noteFailures local grid titles ordered band = do
  let exceeds depth = comparisonTerm ">" [depth,protocolTerm "columnDepth" [grid]]
  deep <- noteComprehension local "deep" band $ \pat -> do
    fields <- noteRowPattern pat
    case fields of
      [L _ WildPat {},keyPat,linePat,L _ WildPat {}] -> do
        key <- pageVariable keyPat
        line <- pageVariable linePat
        pure ([exceeds (modelTerm "lineBlockExtent" [line])],Triple key line (Message "layout.line-does-not-fit"))
      _ -> Left "unexpected parallel note fields"
  (name,args,choice) <- documentHelper local "code"
  unless (null args) (Left "unexpected note refusal arguments")
  expectRead "note refusal by direction" choice (Branch (protocolTerm "verticalPage" [grid])
    (Message "layout.sidenote-does-not-fit") (Message "layout.footnote-does-not-fit"))
  overflow <- noteComprehension local "overflow" ordered $ \pat -> do
    fields <- noteRowPattern pat
    case fields of
      [L _ WildPat {},keyPat,linePat,item] -> do
        key <- pageVariable keyPat
        line <- pageVariable linePat
        note <- pageVariable item
        let ordinary = pageNot (protocolTerm "noteParallel" [note])
            inset = comparisonTerm ">=" [protocolTerm "noteIndent" [note],protocolTerm "pageMeasure" [grid]]
            depth = exceeds (protocolTerm "noteDepth" [readBoolean True,line])
        pure ([ordinary,comparisonTerm "||" [inset,depth]],Triple key line (variable name))
      _ -> Left "unexpected ordinary note fields"
  title <- noteComprehension local "onTitle" ordered $ \pat -> do
    fields <- noteRowPattern pat
    case fields of
      [target,keyPat,linePat,L _ WildPat {}] -> do
        source <- pageVariable target
        key <- pageVariable keyPat
        line <- pageVariable linePat
        pure ([noteSet "member" [source,titles]],Triple key line (variable name))
      _ -> Left "unexpected note reference fields"
  pure (baseTerm "++" [deep,baseTerm "++" [overflow,title]])

-- | The first failure carries its own identifier, diagnostic and original line interval.
noteDispatch :: Name -> [EnvelopeArm] -> Either String (LHsExpr GhcRn)
noteDispatch refuse [(blocked,bad),(done,ok)] | emptyListPattern done = do
  (first,rest) <- consPattern blocked
  case (unLoc first,unLoc rest) of
    (TuplePat _ [keyPat,linePat,codePat] Boxed,WildPat {}) -> do
      key <- pageVariable keyPat
      line <- pageVariable linePat
      code <- pageVariable codePat
      reply <- unguarded bad
      expectRead "first failed note" reply (Bound refuse [key,code,modelTerm "lineRange" [line]])
      unguarded ok
    _ -> Left "missing first note failure"
noteDispatch _ _ = Left "unexpected note failure alternatives"

-- | Test all row depths and keep the caption, header and first data row together.
tableRestriction :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String ReadTerm
tableRestriction local grid titles = do
  (name,args,body) <- documentHelper local "invalidTable"
  case args of
    [item] -> do
      let field key = protocolTerm key [variable item]
          onTitle = noteSet "member" [field "tableTarget",titles]
          wide = comparisonTerm ">" [field "tableWidth",protocolTerm "pageMeasure" [grid]]
          depth = protocolTerm "columnDepth" [grid]
          rows = field "tableRows"
          deep = Primitive "GHC.Internal.Data.Foldable.any" [RightOperand "GHC.Internal.Classes.>" depth,rows]
          first = Primitive "GHC.Internal.Data.Foldable.sum" [Primitive "GHC.Internal.List.take" [Decimal "1",rows]]
          group = pagePlus (pagePlus (field "tableCaption") (field "tableHeader")) first
          blocked = comparisonTerm ">" [group,depth]
          eitherTest a b = comparisonTerm "||" [a,b]
      expectRead "table bounds" body (eitherTest onTitle (eitherTest wide (eitherTest deep blocked)))
      pure (variable name)
    _ -> Left "missing table parameter"

-- | A rejected table keeps its own identifier and the empty range at the start.
tableDispatch :: Name -> [EnvelopeArm] -> Either String (LHsExpr GhcRn)
tableDispatch refuse [(blocked,bad),(done,ok)] | emptyListPattern done = do
  (first,tailPat) <- consPattern blocked
  case unLoc tailPat of
    WildPat {} -> do
      item <- pageVariable first
      reply <- unguarded bad
      let range = modelTerm "Range" [Decimal "0",Decimal "0"]
      expectRead "first invalid table" reply
        (Bound refuse [protocolTerm "tableId" [item],Message "layout.table-does-not-fit",range])
      unguarded ok
    _ -> Left "unexpected table tail"
tableDispatch _ _ = Left "missing table refusal alternatives"

-- | Reverse before prepending and sort the groups by their byte offsets.
-- Equal offsets therefore preserve the registration order.
tableGroups :: HsLocalBinds GhcRn -> ReadTerm -> Either String ReadTerm
tableGroups local tables = do
  (records,args,body) <- documentHelper local "records"
  case applicationView (unLoc body) of
    Just (sortGroups,[order,groups])
      | null args, qualified sortGroups == "Data.Map.Strict.Internal.map"
      , Just (collect,[prepend,items]) <- applicationView (unLoc groups)
      , qualified collect == "Data.Map.Strict.Internal.fromListWith"
      , HsDo _ ListComp statements <- stripExpression (unLoc items)
      , [BindStmt _ pat input,LastStmt _ pair _ _] <- map unLoc (unLoc statements) -> do
          item <- pageVariable pat
          expectRead "stable table ordering" order (Primitive "GHC.Internal.Data.OldList.sortOn" [protocolTerm "tableByte" []])
          expectRead "table insertion" prepend (baseTerm "++" [])
          expectRead "table registration order" input (Primitive "GHC.Internal.List.reverse" [tables])
          expectRead "table group" pair (ReadPair (protocolTerm "tableTarget" [item]) (ReadList [item]))
          pure (variable records)
    _ -> Left "unexpected table ordering"

-- | Each rejected fragment carries the rank and identifier of its own table.
tableInsert :: HsGroup GhcRn -> HsLocalBinds GhcRn -> Either String ReadTerm
tableInsert group local = do
  insert <- searchName local "insert"
  (fragment,_) <- pageLoop local "fragment"
  (args,rhs) <- searchLocal group insert
  case args of
    [state,L _ (TuplePat _ [rank,object] Boxed)] -> do
      here <- pageVariable state
      order <- pageVariable rank
      item <- pageVariable object
      let failure = Primitive "GHC.Internal.Data.Either.Left" [ReadPair order (protocolTerm "tableId" [item])]
          attempt = Bound fragment [here,item,Decimal "0",protocolTerm "tableRows" [item]]
      expression <- unguarded rhs
      expectRead "failed table fragment" expression
        (Primitive "GHC.Internal.Data.Maybe.maybe" [failure,Primitive "GHC.Internal.Data.Either.Right" [],attempt])
      pure (variable insert)
    _ -> Left "unexpected table insertion"

-- | Bind both endpoints to the cut that enters the release operation.
tableMarks :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String ReadTerm
tableMarks local@(HsValBinds _ (XValBindsLR (NValBinds groups []))) tables cut = case
    [(fields,rhs) | (NonRecursive,values) <- groups,
      L _ PatBind {pat_lhs=L _ ConPat {pat_con=ctor,pat_args=PrefixCon fields},pat_rhs=rhs} <- values,
      qualified (unWithUserRdr (unLoc ctor)) == "Protocol.PageCut"] of
  [([start,stop,_,_,_,_,_,_,_],rhs)] -> do
    unguarded rhs >>= \value -> expectRead "released table cut" value cut
    begin <- pageVariable start
    end <- pageVariable stop
    noteComprehension local "marked" tables $ \pat -> do
      item <- pageVariable pat
      let offset = protocolTerm "tableByte" [item]
      pure ([comparisonTerm "<=" [begin,offset],comparisonTerm "<" [offset,end]],item)
  _ -> Left "missing released table cut"
tableMarks _ _ _ = Left "unexpected table release bindings"

-- | Check the fold that can fail, including the zero origin of its local ranks.
tableRelease :: HsGroup GhcRn -> Either String ()
tableRelease group = case [unLoc ms | (name,MG _ ms) <- functions group, qualified name == "Protocol.releaseTables"] of
  [[L _ Match {m_pats=params,m_grhss=rhs}]]
    | [_,_,items,L _ (AsPat _ input (L _ (TuplePat _ [_,position,_] Boxed)))] <- unLoc params -> do
        body <- unguarded rhs
        case stripExpression (unLoc body) of
          HsLet _ local choice
            | HsIf _ test empty run <- stripExpression (unLoc choice)
            , [BindStmt _ _ apply,LastStmt {}] <- readerStatements run
            , Just (foldItems,[step,_,entries]) <- applicationView (unLoc apply)
            , qualified foldItems == "GHC.Internal.Control.Monad.foldM" -> do
                tables <- pageVariable items
                cut <- pageVariable position
                marked <- tableMarks local tables cut
                insert <- tableInsert group local
                expectRead "empty table range" test (pageNull marked)
                expectRead "empty table release" empty (Primitive "GHC.Internal.Data.Either.Right"
                  [ReadPair (variable (unLoc input)) (Primitive "Data.Map.Internal.empty" [])])
                expectRead "table fold" step insert
                expectRead "table ranks" entries (Primitive "GHC.Internal.List.zip" [Indices (Decimal "0"),marked])
          _ -> Left "missing table release fold"
  _ -> Left "missing table release"

-- | A visit may preserve the previous failure or advance to a later one.
tableRetention :: HsGroup GhcRn -> Name -> Either String ()
tableRetention group retain = case
    [unLoc ms | FunBind {fun_id=name,fun_matches=MG _ ms} <- renamedBindings group, unLoc name == retain] of
  [[L _ Match {m_pats=bad,m_grhss=rejected},L _ Match {m_pats=ok,m_grhss=passed}]]
    | [L _ (TuplePat _ [pending,cache,prior] Boxed),problem] <- unLoc bad
    , [L _ (TuplePat _ [_,_,kept] Boxed),success] <- unLoc ok -> do
        queue <- pageVariable pending
        paths <- pageVariable cache
        before <- pageVariable prior
        value <- constructorField "GHC.Internal.Data.Either.Left" problem >>= pageVariable
        _ <- constructorField "GHC.Internal.Data.Either.Right" success
        unguarded rejected >>= \entry -> expectRead "last table failure" entry
          (Triple queue paths (comparisonTerm "max" [before,noteJust value]))
        answer <- unguarded passed
        case stripExpression (unLoc answer) of
          HsLet _ _ result -> do
            fields <- tupleExpressions result
            case fields of
              [_,_,same] -> pageVariable kept >>= expectRead "earlier table failures" same
              _ -> Left "missing previous table failure"
          _ -> Left "missing successful table edge"
  _ -> Left "missing failure retention"

-- | Report a key only if its paragraph and start equal the maximum position in the path map.
tableDiagnostic :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
tableDiagnostic local paths failures fallback = do
  (lastSource,args,position) <- documentHelper local "lastSource"
  (selectionName,params,selection) <- documentHelper local "failed"
  (blocked,fields,result) <- documentHelper local "blocked"
  unless (null (args ++ params ++ fields)) (Left "unexpected table diagnostic arguments")
  let first = Primitive "GHC.Internal.Data.Tuple.fst" []
      zero = ReadPair (Decimal "0") (Decimal "0")
      current = variable lastSource
  expectRead "last page position" position (Primitive "GHC.Internal.Data.Maybe.maybe"
    [zero,baseTerm "." [first,first],Primitive "Data.Map.Internal.lookupMax" [paths]])
  arms <- envelopeCase failures selection
  case arms of
    [(present,yes),(L _ WildPat {},no)] -> do
      entry <- constructorField "GHC.Internal.Maybe.Just" present
      case unLoc entry of
        TuplePat _ [source,L _ WildPat {},identifier] Boxed -> do
          start <- pageVariable source
          key <- pageVariable identifier
          recordedGuard "current table failure" yes (pageEq start current) (noteJust key)
          unguarded no >>= \value -> expectRead "no failed table" value (Primitive "GHC.Internal.Maybe.Nothing" [])
        _ -> Left "missing failed table identifier"
    _ -> Left "unexpected table failure selection"
  expectRead "failure location" result (ReadPair (Primitive "GHC.Internal.Data.Tuple.fst" [current]) (variable selectionName))
  expectRead "exhausted page queue" fallback (Primitive "GHC.Internal.Data.Either.Left" [variable blocked])

-- | Carry the paragraph and the line start through the failure branch of each attempted edge.
tableAdvance :: HsGroup GhcRn -> ReadTerm -> ReadTerm -> HsLocalBinds GhcRn -> Either String Name
tableAdvance group index start local = do
  advance <- searchName local "advance"
  case [unLoc ms | FunBind {fun_id=name,fun_matches=MG _ ms} <- renamedBindings group, unLoc name == advance] of
    [[L _ Match {m_pats=params,m_grhss=rhs},L _ Match {m_pats=next}]]
      | [problem] <- unLoc params, [ok] <- unLoc next -> do
          result <- constructorField "GHC.Internal.Data.Either.Left" problem
          _ <- constructorField "GHC.Internal.Data.Either.Right" ok
          case unLoc result of
            TuplePat _ [rank,identifier] Boxed -> do
              order <- pageVariable rank
              key <- pageVariable identifier
              value <- unguarded rhs
              expectRead "failed edge address" value
                (Primitive "GHC.Internal.Data.Either.Left" [Triple (ReadPair index start) order key])
              pure advance
            _ -> Left "missing failed table rank"
    _ -> Left "missing failed page edge"

-- | The attempt must propagate the failure from the registered tables of this paragraph.
tableAttempt :: ReadTerm -> ReadTerm -> HsLocalBinds GhcRn -> Either String Name
tableAttempt grid tables local = do
  (place,params,body) <- documentHelper local "place"
  case (params,readerStatements body) of
    ([_],[LetStmt {},BindStmt {},LetStmt _ bindings,BodyStmt {},BodyStmt {},LastStmt _ attempt _ _])
      | OpApp _ wrap operator step <- stripExpression (unLoc attempt)
      , refers "GHC.Internal.Base.pure" wrap, refers "GHC.Internal.Base.$" operator
      , [BindStmt _ _ release,LetStmt {},LastStmt {}] <- readerStatements step
      , Just (call,[pageGrid,_,registered,inputs]) <- applicationView (unLoc release)
      , qualified call == "Protocol.releaseTables" -> do
          (stamped,fields,_) <- documentHelper bindings "stamped"
          unless (null fields) (Left "unexpected table stamp parameters")
          expectRead "table page grid" pageGrid grid
          expectRead "tables at this line" registered tables
          values <- tupleExpressions inputs
          case values of
            [_,cut,_] -> expectRead "table fragment input" cut (variable stamped)
            _ -> Left "unexpected table placement fields"
          pure place
    _ -> Left "missing table placement"

-- | Each result that reaches the edge fold must come from a placement attempt.
tableTransitions :: HsGroup GhcRn -> ReadTerm -> Name -> Either String ()
tableTransitions group grid transitions = do
  (args,rhs) <- searchLocal group transitions
  body <- unguarded rhs
  case (args,stripExpression (unLoc body)) of
    ([source,_,_,_,_,_,items,offset,_,_,_],HsLet _ local edges)
      | HsDo _ ListComp statements <- stripExpression (unLoc edges)
      , [BindStmt _ first attempts,BindStmt _ some results,LastStmt _ out _ _] <- map unLoc (unLoc statements) -> do
          index <- pageVariable source
          start <- pageVariable offset
          tables <- pageVariable items
          advance <- tableAdvance group index start local
          place <- tableAttempt grid tables local
          candidates <- searchName local "attempts"
          expectRead "page placement attempts" attempts (variable candidates)
          state <- pageVariable first
          expectRead "page placement call" results (ReadList [Bound place [state]])
          result <- constructorField "GHC.Internal.Maybe.Just" some >>= pageVariable
          expectRead "page placement result" out (Bound advance [result])
    _ -> Left "missing page placement transitions"

-- | The map key is the input ordinal.
-- The first two fields of the stored value supply the source and role at that index.
pageSourceMap :: HsGroup GhcRn -> HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String ReadTerm
pageSourceMap group local paragraphs tables = do
  records <- tableGroups local tables
  prepare <- searchName local "prepare"
  (patterns,rhs) <- searchLocal group prepare
  prepared <- unguarded rhs
  case (patterns,stripExpression (unLoc prepared)) of
    ([L _ (TuplePat _ [source,title,request] Boxed)],HsLet _ _ record) -> do
      fields <- tupleExpressions record
      case fields of
        [first,second,_,_,_,_,registered] -> do
          key <- pageVariable source
          expectRead "tables of current paragraph" registered
            (Primitive "Data.Map.Internal.findWithDefault" [emptyListTerm,key,records])
          input <- pageVariable request
          role <- pageVariable title
          expectRead "prepared page source" first input
          expectRead "prepared page role" second role
        _ -> Left "unexpected prepared page fields"
    _ -> Left "missing page source preparation"
  (source,args,body) <- documentHelper local "sources"
  unless (null args) (Left "unexpected page source arguments")
  let inputs = Primitive "GHC.Internal.Base.map" [variable prepare,paragraphs]
      indexed = Primitive "GHC.Internal.List.zip" [Indices (Decimal "0"),inputs]
  expectRead "page source map" body (Primitive "Data.Map.Strict.Internal.fromList" [indexed])
  pure (variable source)

-- | Only the immediate successor can provide the text for a shared heading.
followingBody :: ReadTerm -> ReadTerm -> HsLocalBinds GhcRn -> Either String ReadTerm
followingBody sources index local = do
  (paired,args,body) <- documentHelper local "paired"
  unless (null args) (Left "unexpected heading pair arguments")
  arms <- envelopeCase (Primitive "Data.Map.Internal.lookup" [pagePlus index (Decimal "1"),sources]) body
  case arms of
    [(entry,yes),(L _ WildPat {},no)] -> do
      pair <- constructorField "GHC.Internal.Maybe.Just" entry
      case unLoc pair of
        TuplePat _ [req,L _ ConPat {pat_con=role,pat_args=PrefixCon []},
          L _ WildPat {},L _ WildPat {},L _ WildPat {},L _ WildPat {},L _ WildPat {}] Boxed
          | qualified (unWithUserRdr (unLoc role)) == "Protocol.BodyText" -> do
              input <- pageVariable req
              let end = Primitive "Spacing.sourceEnd" [input]
              ok <- unguarded yes
              expectRead "nonempty following paragraph" ok (comparisonTerm ">" [end,Decimal "0"])
              missing <- unguarded no
              expectRead "missing following paragraph" missing (readBoolean False)
              pure (variable paired)
        _ -> Left "missing ordinary body pattern"
    _ -> Left "unexpected heading pair cases"

-- | The rejection must precede both advancing at the end and considering any line break.
headingEdges :: HsGroup GhcRn -> HsLocalBinds GhcRn -> ReadTerm -> ReadTerm ->
  (Name,ReadTerm,ReadTerm,ReadTerm) -> Either String Name
headingEdges group local title paired (transitions,index,start,tables) = do
  edges <- searchName local "edges"
  (params,body) <- searchLocal group edges
  let shared = protocolTerm "sharesLine" [protocolTerm "asTitle" [title]]
  case (params,grhssLocalBinds body,NonEmpty.toList (grhssGRHSs body)) of
    ([],EmptyLocalBinds _,[L _ (GRHS _ [L _ (BodyStmt _ test _ _)] stop),
                           L _ (GRHS _ [_] _),L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] rest)])
      | refers "GHC.Internal.Base.otherwise" fallback
      , Just (collect,[extension,items]) <- applicationView (unLoc rest)
      , qualified collect == "GHC.Internal.Data.Foldable.concatMap"
      , Just (call,[paragraph,_,role,_,_,_,registered,offset,_,_]) <- applicationView (unLoc extension)
      , call == transitions -> do
          options <- searchName local "options"
          expectRead "page transition candidates" items (variable options)
          expectRead "page transition paragraph" paragraph index
          expectRead "page transition title" role title
          expectRead "page transition tables" registered tables
          expectRead "page transition start" offset start
          expectRead "shared heading barrier" test (pageBoth shared (pageNot paired))
          expectRead "blocked page edges" stop emptyListTerm
          pure edges
    _ -> Left "unexpected heading guards"

-- | The queue, path map and last failure consumed by the recursive call must all come from the guarded edges.
headingFold :: (Name,Name) -> ReadTerm -> Name -> HsLocalBinds GhcRn -> LHsExpr GhcRn -> Either String ()
headingFold (retain,visit) initial edges local next = case local of
  HsValBinds _ (XValBindsLR (NValBinds groups []))
    | [(fields,value)] <- [(triple,rhs) | (NonRecursive,binds) <- groups,
        L _ PatBind {pat_lhs=L _ (TuplePat _ triple Boxed),pat_rhs=rhs} <- binds,length triple == 3] -> do
        foldEdges <- unguarded value
        expectRead "page edge fold" foldEdges
          (Primitive "GHC.Internal.Data.Foldable.foldl" [variable retain,initial,variable edges])
        values <- traverse pageVariable fields
        expectRead "page search continuation" next (Bound visit values)
  _ -> Left "missing page edge fold"

-- | Select the same paragraph that supplied the heading and use the cost of the pending state.
headingPaths :: HsGroup GhcRn -> (Name,Name) -> (Name,ReadTerm,ReadTerm) -> (ReadTerm,ReadTerm,ReadTerm)
  -> (ReadTerm,ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
headingPaths group loop (transitions,start,tables) (sources,index,title) (initial,price,paths) choice =
  case stripExpression (unLoc choice) of
    HsCase _ current (MG _ arms)
      | HsDo _ ListComp statements <- stripExpression (unLoc current)
      , [BindStmt _ (L _ (TuplePat _ [cost,steps] Boxed)) entries,
         BodyStmt _ test _ _,LastStmt _ pathValue _ _] <- map unLoc (unLoc statements)
      , [L _ Match {m_pats=empty},L _ Match {m_pats=nonempty,m_grhss=rhs}] <- unLoc arms
      , [none] <- unLoc empty, emptyListPattern none, [headPat] <- unLoc nonempty -> do
          _ <- consPattern headPat
          expectRead "paths at current position" entries paths
          charge <- pageVariable cost
          expectRead "pending cost" test (pageEq price charge)
          path <- pageVariable steps
          expectRead "selected page path" pathValue path
          extend <- unguarded rhs
          case stripExpression (unLoc extend) of
            HsLet _ local next -> do
              paired <- followingBody sources index local
              edges <- headingEdges group local title paired (transitions,index,start,tables)
              headingFold loop initial edges local next
            _ -> Left "missing page edge declarations"
    _ -> Left "unexpected page path selection"

-- | Carry the index from the queue into both map lookups.
headingVisit :: HsGroup GhcRn -> ReadTerm -> Name -> (Name,Name) -> LMatch GhcRn (LHsExpr GhcRn) -> Either String ()
headingVisit group sources transitions loop (L _ Match {m_pats=params,m_grhss=rhs}) = do
  body <- unguarded rhs
  case (unLoc params,readerStatements body) of
    ([pending,paths,failures],[LetStmt _ diagnostic,BindStmt _ entry pop,LetStmt _ local,LastStmt _ select _ _])
      | TuplePat _ [L _ (TuplePat _ [score,L _ (AsPat _ point (L _ (TuplePat _ [source,offset] Boxed))),state] Boxed),tailPat] Boxed
          <- unLoc entry
      , Just (choose,[rejected,success,remove]) <- applicationView (unLoc pop)
      , qualified choose == "GHC.Internal.Data.Maybe.maybe"
      , refers "GHC.Internal.Data.Either.Right" success -> do
          queue <- pageVariable pending
          expectRead "first pending page state" remove (Primitive "Data.Set.Internal.minView" [queue])
          index <- pageVariable source
          price <- pageVariable score
          initial <- Triple <$> pageVariable tailPat <*> pageVariable paths <*> pageVariable failures
          (allPaths,args,lookupPaths) <- documentHelper local "allPaths"
          unless (null args) (Left "unexpected path lookup parameters")
          key <- ReadPair (variable (unLoc point)) <$> pageVariable state
          table <- pageVariable paths
          prior <- pageVariable failures
          tableDiagnostic diagnostic table prior rejected
          start <- pageVariable offset
          expectRead "current path lookup" lookupPaths
            (Primitive "Data.Map.Internal.findWithDefault" [emptyListTerm,key,table])
          alternatives <- envelopeCase (Primitive "Data.Map.Internal.lookup" [index,sources]) select
          case alternatives of
            [_,(found,choice)] -> do
              item <- constructorField "GHC.Internal.Maybe.Just" found
              case unLoc item of
                TuplePat _ [_,heading,_,_,_,_,registered] Boxed -> do
                  title <- pageVariable heading
                  tables <- pageVariable registered
                  unguarded choice >>= headingPaths group loop (transitions,start,tables) (sources,index,title) (initial,price,variable allPaths)
                _ -> Left "missing page role"
            _ -> Left "unexpected current page alternatives"
    _ -> Left "unexpected page visit"

-- | Check the reachable visit loop and the exact constructor that shares its line.
headingPairs :: HsGroup GhcRn -> Either String ()
headingPairs group = do
  (role,answer) <- recordedEquation group "sharesLine" 1 (readBoolean False)
  case role of
    [item] -> do
      shared <- constructorField "GHC.Internal.Maybe.Just" item >>= constructorField "Protocol.Shared"
      case unLoc shared of
        WildPat {} -> unguarded answer >>= \value -> expectRead "shared heading role" value (readBoolean True)
        _ -> Left "unexpected shared heading fields"
    _ -> Left "missing shared heading role"
  (args,body,local) <- localReader group "pageSearch"
  (visit,clauses) <- pageLoop local "visit"
  retain <- searchName local "retain"
  case (args,readerStatements body,clauses) of
    ([grid,paragraphs,_,_,tables,_],[BindStmt _ _ call,LetStmt _ _,LastStmt {}],[clause])
      | Just (first,[_,_,initial]) <- applicationView (unLoc call),first == visit
      , refers "GHC.Internal.Maybe.Nothing" initial -> do
          sources <- pageSourceMap group local (variable paragraphs) (variable tables)
          transitions <- searchName local "transitions"
          tableRelease group
          tableRetention group retain
          tableTransitions group (variable grid) transitions
          headingVisit group sources transitions (retain,visit) clause
    _ -> Left "missing initial page visit"

-- | Select the original paragraph at the source index returned by the page search.
failedPageBlock :: Name -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
failedPageBlock refuse paragraphs index lookupBlock = do
  arms <- envelopeCase (Primitive "GHC.Internal.List.drop" [index,paragraphs]) lookupBlock
  case arms of
    [(found,bad),(empty,missing)] | emptyListPattern empty -> do
      (block,rest) <- consPattern found
      case (unLoc block,unLoc rest) of
        (TuplePat _ [identifier,role,request] Boxed,WildPat {}) -> do
          key <- pageVariable identifier
          title <- pageVariable role
          input <- pageVariable request
          let heading = notePresent (protocolTerm "asTitle" [title])
              code = Branch heading (Message "layout.heading-does-not-fit") (Message "layout.line-does-not-fit")
              range = modelTerm "Range" [Decimal "0",Primitive "Spacing.sourceEnd" [input]]
          reply <- unguarded bad
          expectRead "failed page paragraph" reply (Bound refuse [key,code,range])
          fallback <- unguarded missing
          expectRead "missing page paragraph" fallback (Primitive "GHC.Internal.Data.Either.Left" [Message "missing paragraph"])
        _ -> Left "unexpected failed paragraph fields"
    _ -> Left "missing failed paragraph"

-- | The two failure patterns must distinguish a released table from the paragraph containing it.
pageSearchResult :: HsLocalBinds GhcRn -> Name -> ReadTerm -> Either String Name
pageSearchResult local refuse paragraphs = do
  (finish,args,body) <- documentHelper local "finish"
  arms <- case args of
    [_,_,result] -> envelopeCase (variable result) body
    _ -> Left "unexpected page result parameters"
  case arms of
    [(table,blocked),(source,missing),(ready,output)] -> do
      item <- constructorField "GHC.Internal.Data.Either.Left" table
      origin <- constructorField "GHC.Internal.Data.Either.Left" source
      case (unLoc item,unLoc origin) of
        (TuplePat _ [L _ WildPat {},found] Boxed,
          TuplePat _ [offset,L _ ConPat {pat_con=none,pat_args=PrefixCon []}] Boxed)
          | qualified (unWithUserRdr (unLoc none)) == "GHC.Internal.Maybe.Nothing" -> do
              key <- constructorField "GHC.Internal.Maybe.Just" found >>= pageVariable
              index <- pageVariable offset
              reply <- unguarded blocked
              let range = modelTerm "Range" [Decimal "0",Decimal "0"]
              expectRead "failed table continuation" reply
                (Bound refuse [key,Message "layout.table-does-not-fit",range])
              unguarded missing >>= failedPageBlock refuse paragraphs index
              _ <- constructorField "GHC.Internal.Data.Either.Right" ready >>= pageVariable
              _ <- unguarded output
              pure finish
        _ -> Left "unexpected page failure fields"
    _ -> Left "missing page search results"

-- | Number short final lines in the same order as the original paragraphs.
pageViolations :: HsLocalBinds GhcRn -> ReadTerm -> Either String Name
pageViolations local paragraphs = do
  (name,args,body) <- documentHelper local "violations"
  case (args,applicationView (unLoc body)) of
    ([groups],Just (make,[items]))
      | qualified make == "Data.Set.Internal.fromList"
      , HsDo _ ListComp statements <- stripExpression (unLoc items)
      , [BindStmt _ pat pairs,BodyStmt _ test _ _,LastStmt _ value _ _] <- map unLoc (unLoc statements)
      , TuplePat _ [index,L _ (TuplePat _ [block,cuts] Boxed)] Boxed <- unLoc pat
      , TuplePat _ [L _ WildPat {},L _ WildPat {},request] Boxed <- unLoc block
      , Just (combine,[indices,entries]) <- applicationView (unLoc pairs)
      , qualified combine == "GHC.Internal.List.zip"
      , ArithSeq _ Nothing (From start) <- stripExpression (unLoc indices)
      , ExprWithTySig _ origin (HsWC [] (L _ (HsSig _ (HsOuterImplicit []) (L _ (HsTyVar _ _ native))))) <- stripExpression (unLoc start)
      , qualified (unWithUserRdr (unLoc native)) == "GHC.Internal.Types.Int" -> do
          expectRead "initial page source index" origin (Decimal "0")
          expectRead "paired page sources" entries (Primitive "GHC.Internal.List.zip" [paragraphs,variable groups])
          input <- pageVariable request
          lines_ <- pageVariable cuts
          source <- pageVariable index
          expectRead "short final line" test (protocolTerm "shortFinal" [input,lines_])
          expectRead "short paragraph index" value source
          pure name
    _ -> Left "unexpected short paragraph selection"

-- | Retry only for short paragraphs and replace a natural solution only if every count is preserved.
pageRetry :: Name -> Name -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
pageRetry search violations natural short result = case stripExpression (unLoc result) of
  HsIf _ guard keep retry -> do
    expectRead "short page set" guard (noteSet "null" [short])
    expectRead "natural page choice" keep (readPure natural)
    case readerStatements retry of
      [step,LastStmt _ output _ _] -> do
        bought <- pageBind step (Bound search [short])
        let counts xs = baseTerm "map" [Primitive "GHC.Internal.Data.Foldable.length" [],xs]
            passes = noteSet "null" [Bound violations [bought]]
            replace = pageBoth (pageEq (counts bought) (counts natural)) passes
        expectRead "page retry selection" output (readPure (Branch replace bought natural))
      _ -> Left "missing page retry"
  _ -> Left "missing natural page choice"

-- | Recover both calls to the same page search with the reachable document bindings.
pageChoice :: HsLocalBinds GhcRn -> (Name,Name,Name,Name) -> Either String ()
pageChoice local (grid,blocks,pictures,tables) = do
  violations <- pageViolations local (variable blocks)
  (_,args,body) <- documentHelper local "chosen"
  case (args,readerStatements body) of
    ([registrations],[entry,step,flag,LastStmt _ result _ _]) -> do
      (search,params,call) <- pageLocal entry "search"
      unless (null params) (Left "unexpected page search parameters")
      expectRead "page search inputs" call (protocolTerm "pageSearch"
        (map variable [grid,blocks,pictures,registrations,tables]))
      natural <- pageBind step (Bound search [noteSet "empty" []])
      (short,fields,check) <- pageLocal flag "short"
      unless (null fields) (Left "unexpected short paragraph parameters")
      expectRead "natural page violations" check (Bound violations [natural])
      pageRetry search violations natural (variable short) result
    _ -> Left "unexpected page search choice"

-- | The end of the loop restores reports only after both admission checks have passed.
noteGroups :: HsLocalBinds GhcRn -> ReadTerm -> Name -> ReadTerm -> ReadTerm -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
noteGroups local grid refuse paragraphs requestedTables blocks reports body = case stripExpression (unLoc body) of
  HsLet _ bindings dispatch -> do
    finish <- pageSearchResult local refuse paragraphs
    (choose,_,_) <- documentHelper local "chosen"
    (sorted,args,order) <- documentHelper bindings "byTarget"
    unless (null args) (Left "unexpected note ordering arguments")
    let joined = Primitive "Data.Map.Strict.Internal.fromListWith" [baseTerm "++" [],blocks]
        stable = Primitive "GHC.Internal.Data.OldList.sortOn" [Primitive "GHC.Internal.Data.Tuple.fst" []]
    expectRead "stable note ordering" order (Primitive "Data.Map.Strict.Internal.map" [stable,joined])
    ordered <- documentHelper bindings "ordered" >>= noteLookup paragraphs (variable sorted)
    (released,band) <- noteAreas bindings (variable sorted) ordered
    (titleName,_,_) <- documentHelper local "titles"
    failures <- noteFailures bindings grid (variable titleName) ordered band
    tables <- envelopeCase failures dispatch >>= noteDispatch refuse
    invalid <- tableRestriction local grid (variable titleName)
    ok <- envelopeCase (Primitive "GHC.Internal.List.filter" [invalid,requestedTables]) tables >>= tableDispatch refuse
    let restored = Primitive "GHC.Internal.Data.Foldable.concat" [Primitive "GHC.Internal.List.reverse" [reports]]
    expectRead "notes delivered to pagination" ok (Bound finish [band,restored,Bound choose [released]])
  _ -> Left "missing registered note groups"

-- | The next note is taken from the same list that supplied the current key and paragraph.
pageNoteLoop :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> ReadTerm -> Name -> Name -> Name -> [LMatch GhcRn (LHsExpr GhcRn)] -> Either String ()
pageNoteLoop localPage grid paragraphs tables compose refuse recur [L _ Match {m_pats=inputs,m_grhss=step},
    L _ Match {m_pats=end,m_grhss=base}]
  | [blocks,reports,notes] <- unLoc inputs
  , [groupsPat,priorPat,done] <- unLoc end, emptyListPattern done = do
      grouped <- pageVariable groupsPat
      earlier <- pageVariable priorPat
      unguarded base >>= noteGroups localPage grid refuse paragraphs tables grouped earlier
      (first,tailPat) <- consPattern notes
      note <- pageVariable first
      rest <- pageVariable tailPat
      items <- pageVariable blocks
      prior <- pageVariable reports
      body <- unguarded step
      case stripExpression (unLoc body) of
        HsLet _ local result -> do
          helpers <- parserBindings local
          (key,params,identity) <- parserHelper helpers "key"
          unless (null params && length helpers == 1) (Left "unexpected note key bindings")
          expectRead "note identifier" identity (protocolTerm "noteKey" [note])
          success <- pageComposition compose refuse (variable key) (protocolTerm "noteRequest" [note]) result
          case success of
            [(placed,output)] -> do
              fields <- constructorField "GHC.Internal.Data.Either.Right" placed >>= modelPattern "Layout"
              (lines_,warnings) <- case fields of
                [ls,ds] -> (,) <$> pageVariable ls <*> pageVariable ds
                _ -> Left "unexpected note layout"
              answer <- unguarded output
              case stripExpression (unLoc answer) of
                HsLet _ nested next -> do
                  groups <- parserBindings nested
                  unless (length groups == 2) (Left "unexpected note bindings")
                  rows <- parserHelper groups "rows" >>= noteLines (variable key) note lines_
                  tags <- parserHelper groups "tagged" >>= continuousItems (variable key)
                    ("diagnostic","diagnosticJson",warnings)
                  let entry = ReadPair (protocolTerm "noteTarget" [note]) rows
                      cons a b = Primitive (qualified (getName consDataCon)) [a,b]
                  expectRead "next note" next (Bound recur [cons entry items,cons tags prior,rest])
                _ -> Left "missing note rows"
            _ -> Left "unexpected note result"
        _ -> Left "missing note identifier"
pageNoteLoop _ _ _ _ _ _ _ _ = Left "unexpected note registration loop"

-- | The body runs from left to right and starts the note loop only after the last successful heading.
pageAdmission :: HsLocalBinds GhcRn -> Name -> Name -> Name -> Name -> Name -> Either String Name
pageAdmission local compose grid blocks notes tables = do
  (validate,checks) <- pageLoop local "validate"
  (register,registration) <- pageLoop local "register"
  (refuse,_,_) <- documentHelper local "refused"
  pageNoteLoop local (variable grid) (variable blocks) (variable tables) compose refuse register registration
  case checks of
    [L _ Match {m_pats=inputs,m_grhss=step},L _ Match {m_pats=end,m_grhss=base}]
      | [more] <- unLoc inputs, [done] <- unLoc end, emptyListPattern done -> do
          start <- unguarded base
          expectRead "first note" start (Bound register [emptyListTerm,emptyListTerm,variable notes])
          (headPat,tailPat) <- consPattern more
          case unLoc headPat of
            TuplePat _ [key,role,request] Boxed -> do
              args@(_,_,input,_) <- (,,,) <$> pageVariable key <*> pageVariable role <*>
                pageVariable request <*> pageVariable tailPat
              let atoms = Primitive "Normalize.normalize" [input]
              unguarded step >>= envelopeCase (lineTerm "paragraphRefusal" [input,atoms]) >>=
                pageHeading grid refuse validate args
              pure validate
            _ -> Left "expected a paragraph with its own heading and identifier"
    _ -> Left "unexpected body admission loop"

-- | The first unsuitable picture is selected before the recursive paragraph check.
picturePriority :: HsGroup GhcRn -> Either String ()
picturePriority group = do
  (args,body) <- functionBodyNamed group "Protocol.paginatedResponse" 7
  case (args,stripExpression (unLoc body)) of
    ([compose,grid,_,blocks,pictures,notes,tables],HsLet _ local result) -> do
        headingColumns group
        noteCapacity group
        pageChoice local (grid,blocks,pictures,tables)
        next <- pageAdmission local compose grid blocks notes tables
        let field key = protocolTerm key [variable grid]
            minus = numberTerm "-" [field "columnLines",Decimal "1"]
            capacity = pagePlus (numberTerm "*" [minus,field "lineStep"]) (field "pageEm")
            picture key f = do
              (name,params,expression) <- documentHelper local key
              case params of
                [param] -> expectRead key expression (f (variable param)) >> pure name
                _ -> Left "missing illustration parameter"
        size <- picture "oversized" $ \pic ->
          let exceeds axis limit = comparisonTerm ">" [modelTerm axis [protocolTerm "plateSize" [pic]],limit]
          in comparisonTerm "||" [exceeds "sizeInline" (field "pageMeasure"),exceeds "sizeBlock" capacity]
        titles <- pictureTitles local (variable blocks)
        invalid <- picture "invalid" $ \pic ->
          let wrapped = notePresent (protocolTerm "wrapSpec" [pic])
              target = noteSet "member" [protocolTerm "plateTarget" [pic],titles]
          in comparisonTerm "||" [Bound size [pic],pageBoth wrapped target]
        failure <- pictureFailure local (variable pictures) (variable invalid)
        let test = Primitive "GHC.Internal.Data.Foldable.any" [variable invalid,variable pictures]
        expectRead "illustration priority" result (Branch test failure (Bound next [variable blocks]))
    _ -> Left "unexpected pagination arguments"

-- | Resolve the exact paragraph and role used to build the set of non-body identifiers.
pictureTitles :: HsLocalBinds GhcRn -> ReadTerm -> Either String ReadTerm
pictureTitles local blocks = do
  (name,args,body) <- documentHelper local "titles"
  case (args,applicationView (unLoc body)) of
    ([],Just (make,[keys]))
      | qualified make == "Data.Set.Internal.fromList"
      , HsDo _ ListComp statements <- stripExpression (unLoc keys)
      , [BindStmt _ (L _ (TuplePat _ [key,role,L _ WildPat {}] Boxed)) input,
         BodyStmt _ test _ _,LastStmt _ output _ _] <- map unLoc (unLoc statements) -> do
          titleKey <- pageVariable key
          kind <- pageVariable role
          expectRead "page blocks" input blocks
          expectRead "title role" test (comparisonTerm "/=" [kind,recordedName "BodyText"])
          expectRead "title key" output titleKey
          pure (variable name)
    _ -> Left "unexpected heading identifiers"

-- | Read the local refusal constructor and the head of the filtered array.
pictureFailure :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String ReadTerm
pictureFailure local pictures invalid = do
  (refuse,args,reply) <- documentHelper local "refused"
  case args of
    [key,code,offset] -> do
      let string item = protocolTerm "StringValue" [variable item]
          content = replyObject [("block_id",string key),("code",string code),
                                 ("range",protocolTerm "rangeJson" [variable offset])]
      expectRead "page refusal" reply (Primitive "GHC.Internal.Data.Either.Right" [replyObject [("refusal",content)]])
    _ -> Left "unexpected refusal fields"
  (badPicture,parameters,body) <- documentHelper local "failed"
  unless (null parameters) (Left "unexpected illustration fallback parameters")
  arms <- envelopeCase (Primitive "GHC.Internal.List.filter" [invalid,pictures]) body
  case arms of
    [(headPat,answer),(empty,missing)] | emptyListPattern empty -> do
      (item,ignored) <- consPattern headPat
      case unLoc ignored of
        WildPat {} -> pure ()
        _ -> Left "unexpected illustration tail"
      entry <- pageVariable item
      response <- unguarded answer
      fallback <- unguarded missing
      let range = modelTerm "Range" [Decimal "0",Decimal "0"]
      expectRead "illustration refusal" response
        (Bound refuse [protocolTerm "plateId" [entry],Message "layout.illustration-does-not-fit",range])
      expectRead "missing illustration" fallback (Primitive "GHC.Internal.Data.Either.Left" [Message "missing illustration"])
      pure (variable badPicture)
    _ -> Left "unexpected illustration branches"
-- | Check the ordered request fields and pass the selected measure to each block.
documentInputs :: HsGroup GhcRn -> Either String ()
documentInputs group = do
  picturePriority group
  headingPairs group
  (args,helperName,steps,body) <- case [unLoc ms | (name,MG _ ms) <- functions group, qualified name == "Protocol.documentResponse"] of
    [[L _ Match {m_pats=patterns,m_grhss=rhs}]]
      | HsValBinds _ (XValBindsLR (NValBinds [(Recursive, [L _ FunBind {fun_id=helper,fun_matches=MG _ clauses}])] [])) <- grhssLocalBinds rhs
      , occurrence (unLoc helper) == "continuous" ->
          (,,,) <$> traverse patternVariable (unLoc patterns) <*> pure (unLoc helper) <*> pure (unLoc clauses) <*> directResult rhs
    _ -> Left "missing document response"
  case (args,readerStatements body) of
    ([composer,line,input],LetStmt _ local : members : direction : BodyStmt _ validate _ _ :
        selection : items : content : paragraphs : noteValues : notes : attachments) -> do
      (explain,field) <- documentMessages line local
      let keys = ReadList (map Message ["page","line_extent","writing_mode","blocks","notes","illustrations","tables"])
          modes = ReadList (map Message ["horizontal-tb","vertical-rl"])
          required key decoder object = protocolTerm "required" [Message key,decoder,object]
          array = protocolTerm "array" [Primitive "GHC.Internal.Data.Either.Right" []]
      document <- pageBind members (baseTerm "$" [Bound field [Message "unexpected document field"],
        protocolTerm "object" [keys,variable input]])
      mode <- pageBind direction (Bound field [Message "writing_mode must be a string",
        required "writing_mode" (recordedName "stringValue") document])
      expectRead "document mode" validate (envelopeGuard explain "invalid writing_mode"
        (Primitive "GHC.Internal.Data.Foldable.elem" [mode,modes]))
      (measure,grid,plan) <- documentMeasure (explain,field) (document,mode) selection
      (arrayReader,parameters,readItems) <- pageLocal items "items"
      case parameters of
        [key] -> expectRead "optional document array" readItems (Bound field
          [baseTerm "++" [Message "invalid ",variable key],
           protocolTerm "defaulted" [variable key,Primitive "GHC.Internal.Types.[]" [],array,document]])
        _ -> Left "unexpected document array parameters"
      blocks <- pageBind content (Bound field [Message "invalid blocks",required "blocks" array document])
      prepared <- pageBind paragraphs (Primitive "GHC.Internal.Data.Traversable.traverse"
        [protocolTerm "measuredBlock" [variable explain,mode,measure],blocks])
      values <- pageBind noteValues (Bound arrayReader [Message "notes"])
      preparedNotes <- pageBind notes (Primitive "GHC.Internal.Data.Traversable.traverse"
        [protocolTerm "readFootnote" [variable explain,measure,plan],values])
      documentNote group
      (figures,rows,checks) <- pagedInputs (arrayReader,field,explain,plan) attachments
      referenceRoles group
      referenceFold group
      let contentFields = (prepared,preparedNotes,figures,rows)
      layout <- referenceInputs (explain,mode,plan) contentFields checks
      documentLayout (composer,helperName,plan,grid) contentFields layout
      continuousLayout composer helperName steps
      pictureInput group
      tableInput group
    _ -> Left "unexpected document fields"

localReader :: HsGroup GhcRn -> String -> Either String ([Name],LHsExpr GhcRn,HsLocalBinds GhcRn)
localReader group key = scopedEquation group ("Protocol." ++ key)

-- | Recognize a single equation and retain its local equations with their lexical scope.
scopedEquation :: HsGroup GhcRn -> String -> Either String ([Name],LHsExpr GhcRn,HsLocalBinds GhcRn)
scopedEquation group key = case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == key] of
  [[L _ Match {m_pats=parameters,m_grhss=rhs}]] ->
    (,,) <$> traverse patternVariable (unLoc parameters) <*> directResult rhs <*> pure (grhssLocalBinds rhs)
  _ -> Left ("expected a single equation for " ++ key)

blockKeys :: [String] -> ReadTerm
blockKeys = ReadList . map Message

blockRequired :: String -> ReadTerm -> ReadTerm -> ReadTerm
blockRequired key convert fields = protocolTerm "required" [Message key,convert,fields]

blockFailure :: String -> ReadTerm
blockFailure reason = Primitive "GHC.Internal.Data.Either.Left" [Message reason]

-- | Only a page title counts as a heading, while an endnote is checked separately.
referenceRoles :: HsGroup GhcRn -> Either String ()
referenceRoles group = do
  (title,body) <- recordedEquation group "asTitle" 1 (Primitive "GHC.Internal.Maybe.Nothing" [])
  case title of
    [pat] -> do
      field <- constructorField "Protocol.PageTitle" pat >>= pageVariable
      result <- unguarded body
      expectRead "page title" result (noteJust field)
    _ -> Left "expected the page title argument"
  (ending,rhs) <- recordedEquation group "isEndnote" 1 (readBoolean False)
  case ending of
    [pat] -> do
      format <- constructorField "Protocol.Endnote" pat
      case unLoc format of
        WildPat _ -> do
          result <- unguarded rhs
          expectRead "endnote role" result (readBoolean True)
        _ -> Left "endnote eligibility depends on its format"
    _ -> Left "expected the endnote argument"

-- | The fold over the input paragraphs tests endnotes before reading later clusters.
referenceFold :: HsGroup GhcRn -> Either String ()
referenceFold group = do
  (args,body,local) <- localReader group "bodyMarks"
  case (args,local) of
    ([],HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive,[L _ FunBind {fun_id=visit,fun_matches=MG _ matches}])] []))) -> do
      expectRead "body mark traversal" body (Primitive "GHC.Internal.Control.Monad.foldM" [variable (unLoc visit),noteSet "empty" []])
      case unLoc matches of
        [paragraph,ending,title] -> do
          (seen,key,role,input,result) <- markEquation paragraph
          case unLoc role of
            ConPat {pat_con=tag,pat_args=PrefixCon []} | qualified (unWithUserRdr (unLoc tag)) == "Protocol.BodyText" -> do
              name <- pageVariable key
              request <- pageVariable input
              referenceClusters (seen,name,request) result
            _ -> Left "missing body role"
          referenceEndnote ending
          (prior,unusedId,heading,unusedText,kept) <- markEquation title
          titleField <- constructorField "Protocol.PageTitle" heading
          unless (all markIgnored [unusedId,titleField,unusedText]) (Left "unexpected restriction on a heading")
          expectRead "heading marks" kept (Primitive "GHC.Internal.Data.Either.Right" [prior])
        _ -> Left "expected three distinct mark roles"
    _ -> Left "missing mark fold"

markIgnored :: LPat GhcRn -> Bool
markIgnored (L _ (WildPat _)) = True
markIgnored _ = False

markEquation :: LMatch GhcRn (LHsExpr GhcRn)
  -> Either String (ReadTerm,LPat GhcRn,LPat GhcRn,LPat GhcRn,LHsExpr GhcRn)
markEquation (L _ Match {m_pats=patterns,m_grhss=rhs}) = case unLoc patterns of
  [acc,L _ (TuplePat _ [key,role,request] Boxed)] -> do
    seen <- pageVariable acc
    body <- unguarded rhs
    pure (seen,key,role,request,body)
  _ -> Left "expected a mark set and one document block"

referenceClusters :: (ReadTerm,ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
referenceClusters (seen,key,request) expression
  | Just (success,[folded]) <- applicationView (stripExpression (unLoc expression))
  , qualified success == "GHC.Internal.Data.Either.Right"
  , Just (reduce,[combine,previous,items]) <- applicationView (stripExpression (unLoc folded))
  , HsDo _ ListComp statements <- stripExpression (unLoc items)
  , [BindStmt _ pat source,LastStmt _ pair _ _] <- map unLoc (unLoc statements) = do
      unless (qualified reduce == "GHC.Internal.Data.Foldable.foldr") (Left ("mark insert fold " ++ qualified reduce))
      expectRead "mark insertion" combine (noteSet "insert" [])
      expectRead "existing marks" previous seen
      cell <- pageVariable pat
      expectRead "measured body clusters" source (modelTerm "shapedClusters" [modelTerm "requestText" [request]])
      expectRead "cluster mark" pair (ReadPair key (modelTerm "rangeStart" [modelTerm "clusterRange" [cell]]))
referenceClusters _ _ = Left "unexpected mark insertion"

referenceEndnote :: LMatch GhcRn (LHsExpr GhcRn) -> Either String ()
referenceEndnote equation = do
  (seen,unusedId,role,unusedText,body) <- markEquation equation
  unless (all markIgnored [unusedId,unusedText]) (Left "unexpected restriction on an endnote")
  format <- constructorField "Protocol.Endnote" role
  case (unLoc format,readerStatements body) of
    (ParPat _ (L _ ConPat {pat_con=tag,pat_args=PrefixCon [name,offset,cells,indent,gap]}),
        [BodyStmt _ check _ _,LastStmt _ result _ _])
      | qualified (unWithUserRdr (unLoc tag)) == "Protocol.EndFormat", all markIgnored [cells,indent,gap] -> do
        target <- pageVariable name
        at <- pageVariable offset
        let found = noteSet "member" [ReadPair target at,seen]
        expectRead "earlier endnote target" check (protocolTerm "ensure"
          [found,Message "an endnote must reference the start of an earlier body cluster"])
        expectRead "endnote marks" result (readPure seen)
    _ -> Left "expected an endnote target and byte"

-- | Validate all names before looking up pictures, tables and notes in that order.
referenceInputs :: (Name,ReadTerm,ReadTerm) -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> [ParserStmt] -> Either String [ParserStmt]
referenceInputs (explain,mode,plan) (blocks,notes,pictures,tables) steps = case steps of
  BodyStmt _ titles _ _ : BodyStmt _ ends _ _ : names : BodyStmt _ unique _ _ : checked :
      BodyStmt _ figures _ _ : BodyStmt _ rows _ _ : noteCheck : BodyStmt _ visits _ _ : layout -> do
    let guardRole failure condition = envelopeGuard explain failure
          (comparisonTerm "||" [notePresent plan,pageAll (BlockRole condition) blocks])
        title = pageEq (protocolTerm "asTitle" [readParameter 0]) (Primitive "GHC.Internal.Maybe.Nothing" [])
        ending = pageNot (protocolTerm "isEndnote" [readParameter 0])
    expectRead "heading page" titles (guardRole "a block heading needs a page grid" title)
    expectRead "endnote page" ends (guardRole "an endnote needs a page grid" ending)
    (ids,arguments,list) <- pageLocal names "ids"
    unless (null arguments) (Left "unexpected name parameters")
    let keys select items = baseTerm "map" [recordedName select,items]
    expectRead "all document identifiers" list (foldr (\a b -> baseTerm "++" [a,b])
      (keys "tableId" tables) [BlockNames blocks,keys "noteKey" notes,keys "plateId" pictures])
    let allDistinct = pageEq (pageLength (variable ids)) (noteSet "size" [noteSet "fromList" [variable ids]])
    expectRead "unique identifiers" unique (protocolTerm "ensure" [allDistinct,Message "duplicate block identifier"])
    marks <- pageBind checked (protocolTerm "bodyMarks" [blocks])
    let lookupMark target byte item = noteSet "member" [ReadPair (protocolTerm target [item]) (protocolTerm byte [item]),marks]
        valid target byte items failure = protocolTerm "ensure"
          [pageAll (ReadLambda 1 (lookupMark target byte (readParameter 0))) items,Message failure]
    expectRead "illustration mark" figures (valid "plateTarget" "plateOffset" pictures
      "an illustration must reference the start of a body cluster")
    expectRead "table mark" rows (valid "tableTarget" "tableByte" tables
      "a table must reference the start of a body cluster")
    (check,parameters,body) <- pageLocal noteCheck "checkMark"
    case parameters of
      [note] -> do
        let message kind = Message ("a " ++ kind ++ " must reference the start of a body cluster")
            reason = Branch (protocolTerm "noteParallel" [variable note]) (message "parallel note")
              (Branch (pageEq mode (Message "vertical-rl")) (message "sidenote") (message "footnote"))
        expectRead "note mark" body (protocolTerm "ensure" [lookupMark "noteTarget" "noteByte" (variable note),reason])
        expectRead "ordered note marks" visits (Primitive "GHC.Internal.Data.Foldable.mapM_" [variable check,notes])
      _ -> Left "expected one measured note"
    pure layout
  _ -> Left "missing document references"

-- | Check both builder traversals before selecting the form of layout.
documentLayout :: (Name,Name,ReadTerm,ReadTerm) -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> [ParserStmt] -> Either String ()
documentLayout (composer,continuous,plan,grid) (blocks,notes,pictures,tables) steps = case steps of
  [BodyStmt _ body _ _,BodyStmt _ attached _ _,BindStmt XBindStmtRn {xbsrn_bindOp=SyntaxExprRn op} result choice,
      LastStmt _ label _ _]
    | Just (bind,[]) <- applicationView op, qualified bind == "GHC.Internal.Base.>>=" -> do
        let visit f xs = Primitive "GHC.Internal.Data.Foldable.mapM_" [f,xs]
            validate = recordedName "validateRequest"
            empty = Primitive "GHC.Internal.Types.[]" []
        expectRead "body validation" body (visit (BlockRequest (protocolTerm "validateRequest" [readParameter 0])) blocks)
        expectRead "note validation" attached (visit (baseTerm "." [validate,recordedName "noteRequest"]) notes)
        arms <- envelopeCase plan choice
        case arms of
          [(found,GRHSs {grhssGRHSs=guards,grhssLocalBinds=EmptyLocalBinds _}),(L _ (WildPat _),other)]
            | [L _ (GRHS _ [L _ (BodyStmt _ condition _ _)] paged)] <- NonEmpty.toList guards -> do
                settings <- constructorField "GHC.Internal.Maybe.Just" found >>= pageVariable
                expectRead "nonempty body" condition (pageNot (pageNull blocks))
                expectRead "pagination" paged (protocolTerm "paginatedResponse"
                  [variable composer,settings,grid,blocks,pictures,notes,tables])
                direct <- unguarded other
                expectRead "unpaginated body" direct (Bound continuous [grid,empty,empty,blocks])
          _ -> Left "missing layout routes"
        response <- pageVariable result
        expectRead "page labels" label (readPure (protocolTerm "labelDocument" [plan,response]))
  _ -> Left "missing document validation"

-- | Each comprehension attaches the current identifier and preserves the order of its input.
continuousItems :: ReadTerm -> (String,String,ReadTerm) -> ParserBinding -> Either String ReadTerm
continuousItems key (field,encode,items) (name,[],expression) = case stripExpression (unLoc expression) of
  HsDo _ ListComp statements
    | [BindStmt _ item source,LastStmt _ tagged _ _] <- map unLoc (unLoc statements) -> do
        value <- pageVariable item
        expectRead "layout items" source items
        expectRead "tagged item" tagged (replyObject
          [("block_id",protocolTerm "StringValue" [key]),(field,protocolTerm encode [value])])
        pure (variable name)
  _ -> Left "missing layout comprehension"
continuousItems _ _ _ = Left "unexpected layout comprehension arguments"

-- | The result of composition is either an error, an immediate refusal or two groups to prepend.
continuousResult :: Name -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> [EnvelopeArm] -> Either String ()
continuousResult recur (grid,rows,notes,key,rest) [(failure,bad),(refusal,stop),(success,placed)] = do
  message <- constructorField "GHC.Internal.Data.Either.Left" failure >>=
    constructorField "Model.EngineError" >>= pageVariable
  errorBody <- unguarded bad
  expectRead "composition error" errorBody (Primitive "GHC.Internal.Data.Either.Left"
    [Primitive "Data.Text.Show.unpack" [message]])
  fields <- constructorField "GHC.Internal.Data.Either.Right" refusal >>= modelPattern "Refusal"
  (reason,point) <- case fields of
    [code,range] -> (,) <$> pageVariable code <*> pageVariable range
    _ -> Left "expected a refusal code and range"
  refusalBody <- unguarded stop
  let record = replyObject [("block_id",protocolTerm "StringValue" [key]),
        ("code",protocolTerm "StringValue" [reason]),
        ("range",protocolTerm "rangeJson" [point])]
  expectRead "document refusal" refusalBody (Primitive "GHC.Internal.Data.Either.Right"
    [replyObject [("refusal",record)]])
  payload <- constructorField "GHC.Internal.Data.Either.Right" success >>= modelPattern "Layout"
  result <- unguarded placed
  case (payload,stripExpression (unLoc result)) of
    ([ls,ds],HsLet _ local call) -> do
      helpers <- parserBindings local
      unless (length helpers == 2) (Left "unexpected layout helpers")
      placedLines <- pageVariable ls
      diagnostics <- pageVariable ds
      tagged <- parserHelper helpers "placed" >>= continuousItems key ("line","lineJson",placedLines)
      reported <- parserHelper helpers "reported" >>= continuousItems key ("diagnostic","diagnosticJson",diagnostics)
      let prepend group prior = baseTerm "++" [Primitive "GHC.Internal.List.reverse" [group],prior]
      expectRead "accumulated document rows" call (Bound recur
        [grid,prepend tagged rows,prepend reported notes,rest])
    _ -> Left "missing tagged layout"
continuousResult _ _ _ = Left "unexpected continuous layout result"

-- | The base case reverses both accumulators once and leaves the spread list empty.
continuousLayout :: Name -> Name -> [LMatch GhcRn (LHsExpr GhcRn)] -> Either String ()
continuousLayout composer recur [L _ Match {m_pats=first,m_grhss=end},L _ Match {m_pats=second,m_grhss=step}]
  | [geometry,output,reported,done] <- unLoc first, emptyListPattern done
  , [grid,rows,notes,remaining] <- unLoc second = do
      size <- pageVariable geometry
      lineItems <- pageVariable output
      messages <- pageVariable reported
      let restore items = protocolTerm "Array" [Primitive "GHC.Internal.List.reverse" [items]]
          fields = replyObject [("grid",size),("lines",restore lineItems),("spreads",protocolTerm "Array" [emptyListTerm]),
            ("diagnostics",restore messages)]
      result <- unguarded end
      expectRead "continuous response" result (Primitive "GHC.Internal.Data.Either.Right" [fields])
      (block,tailItems) <- consPattern remaining
      case unLoc block of
        TuplePat _ [idPat,L _ (WildPat _),input] Boxed -> do
          args <- (,,,,) <$> pageVariable grid <*> pageVariable rows <*> pageVariable notes <*>
            pageVariable idPat <*> pageVariable tailItems
          request <- pageVariable input
          unguarded step >>= envelopeCase (Bound composer [request]) >>= continuousResult recur args
        _ -> Left "unexpected continuous block"
continuousLayout _ _ _ = Left "missing continuous layout equations"

-- | A malformed array takes priority over the page requirement on its first element.
pagedInputs :: (Name,Name,Name,ReadTerm) -> [ParserStmt] -> Either String (ReadTerm,ReadTerm,[ParserStmt])
pagedInputs (arrayReader,field,explain,plan) steps = case steps of
  pictures : requirePicture : figures : tables : requireTable : rows : checks -> do
    drawings <- array ("illustrations","an illustration","readPicture","invalid illustration") pictures requirePicture figures
    parsed <- array ("tables","a table","readTable","invalid table") tables requireTable rows
    pure (drawings,parsed,checks)
  _ -> Left "missing attachment arrays"
  where
    array :: (String,String,String,String) -> ParserStmt -> ParserStmt -> ParserStmt -> Either String ReadTerm
    array (name,label,readerName,failure) input (BodyStmt _ present _ _) output = do
      values <- pageBind input (Bound arrayReader [Message name])
      let ready = comparisonTerm "||" [pageNull values,notePresent plan]
          readItem = baseTerm "." [Bound field [Message failure],recordedName readerName]
      expectRead "attachment page" present (envelopeGuard explain (label ++ " requires a page") ready)
      pageBind output (Primitive "GHC.Internal.Data.Traversable.traverse" [readItem,values])
    array _ _ _ _ = Left "missing attachment page guard"

-- | The same nonempty target and its original byte identify both kinds of attachment.
attachmentInput :: HsGroup GhcRn -> (String,String,[String]) ->
  Either String ((ReadTerm,ReadTerm,ReadTerm,ReadTerm),[ParserStmt])
attachmentInput group (readerName,label,keys) = do
  (args,body) <- functionBodyNamed group ("Protocol." ++ readerName) 1
  case (args,readerStatements body) of
    ([value],object : name : BodyStmt _ valid _ _ : anchor : target : BodyStmt _ present _ _ : offset : rest) -> do
      fields <- pageBind object (protocolTerm "object" [blockKeys keys,variable value])
      key <- pageBind name (blockRequired "id" (recordedName "stringValue") fields)
      expectRead "attachment id" valid (protocolTerm "ensure" [pageNot (pageNull key),Message (label ++ " id must be non-empty")])
      mark <- pageBind anchor (blockRequired "anchor" (protocolTerm "object" [blockKeys ["block_id","offset"]]) fields)
      reference <- pageBind target (blockRequired "block_id" (recordedName "stringValue") mark)
      expectRead "attachment target" present (protocolTerm "ensure" [pageNot (pageNull reference),Message "Missing target."])
      index <- pageBind offset (blockRequired "offset" (recordedName "offset") mark)
      pure ((fields,key,reference,index),rest)
    _ -> Left "missing attachment identity or mark"

-- | The caption and header are indivisible, while individual row depths remain ordered.
tableInput :: HsGroup GhcRn -> Either String ()
tableInput group = do
  let keys = ["id","anchor","inline","caption","header","rows","gap","repeat_header","split_rule"]
  ((fields,key,target,index),steps) <- attachmentInput group ("readTable","table",keys)
  case steps of
    [size,caption,header,rows,BodyStmt _ present _ _,space,repeatAt,rule,LastStmt _ result _ _] -> do
      let positive = recordedName "positive"
          depths = protocolTerm "array" [positive]
          total list = Primitive "GHC.Internal.Data.Foldable.sum" [list]
          option name fallback convert = protocolTerm "defaulted" [Message name,fallback,convert,fields]
          linesOf name = option name (Primitive "GHC.Internal.Types.[]" []) depths
          flag name a b = option name (readBoolean False) (protocolTerm "enum"
            [ReadList [ReadPair (Message a) (readBoolean False),ReadPair (Message b) (readBoolean True)]])
      width <- pageBind size (blockRequired "inline" positive fields)
      titles <- pageBind caption (linesOf "caption")
      labels <- pageBind header (linesOf "header")
      dataRows <- pageBind rows (blockRequired "rows" depths fields)
      expectRead "table rows" present (protocolTerm "ensure" [pageNot (pageNull dataRows),Message "a table needs a data row"])
      gap <- pageBind space (protocolTerm "optional" [Message "gap",recordedName "nonNegative",fields])
      every <- pageBind repeatAt (flag "repeat_header" "page" "every")
      both <- pageBind rule (flag "split_rule" "continuation" "both")
      expectRead "table" result (readPure (protocolTerm "Dividable"
        [key,target,index,width,total titles,total labels,dataRows,gap,every,both]))
    _ -> Left "unexpected table settings"

-- | The wrapping edge, optional distance and minimum whole characters come from the nested object.
pictureWrap :: ReadTerm -> ParserStmt -> Either String ReadTerm
pictureWrap fields (BindStmt _ pat body)
  | Just (optional,[name,readerExpr,outer]) <- applicationView (stripExpression (unLoc body))
  , qualified optional == "Protocol.optional"
  , HsLam _ LamSingle (MG _ choices) <- stripExpression (unLoc readerExpr)
  , [L _ Match {m_pats=params,m_grhss=rhs}] <- unLoc choices
  , [value] <- unLoc params = do
      expectRead "wrap key" name (Message "wrap")
      expectRead "wrap fields" outer fields
      input <- pageVariable value
      steps <- readerStatements <$> unguarded rhs
      case steps of
        [object,position,BodyStmt _ choice _ _,gap,least,LastStmt _ result _ _] -> do
          opts <- pageBind object (protocolTerm "object" [blockKeys ["side","gap","minimum_cells"],input])
          side <- pageBind position (blockRequired "side" (recordedName "stringValue") opts)
          let known = Primitive "GHC.Internal.Data.Foldable.elem" [side,blockKeys ["inline-start","inline-end"]]
          expectRead "wrap edge" choice (protocolTerm "ensure" [known,Message "invalid illustration side"])
          spacing <- pageBind gap (protocolTerm "optional" [Message "gap",recordedName "nonNegative",opts])
          cells <- pageBind least (protocolTerm "defaulted" [Message "minimum_cells",Decimal "9",recordedName "positive",opts])
          expectRead "wrap settings" result (readPure (Triple side spacing cells))
          pageVariable pat
        _ -> Left "missing wrap settings"
pictureWrap _ _ = Left "missing optional wrap reader"

-- | Figure placement uses the supplied positive pair or the two-to-one default.
pictureInput :: HsGroup GhcRn -> Either String ()
pictureInput group = do
  let keys = ["id","anchor","size","weight","wrap"]
  ((fields,key,target,index),steps) <- attachmentInput group ("readPicture","illustration",keys)
  case steps of
    [size,ratio,setting,LastStmt _ result _ _] -> do
      dimensions <- pageBind size (blockRequired "size" (recordedName "size") fields)
      let defaults = ReadList [Decimal "2",Decimal "1"]
      weights <- pageBind ratio (protocolTerm "defaulted"
        [Message "weight",defaults,protocolTerm "array" [recordedName "positive"],fields])
      wrap <- pictureWrap fields setting
      choices <- envelopeCase weights result
      case choices of
        [(L _ (ListPat _ [first,second]),pair),(L _ (WildPat _),other)] -> do
          inside <- pageVariable first
          outside <- pageVariable second
          unguarded pair >>= \value -> expectRead "illustration" value
            (readPure (protocolTerm "Picture" [key,target,index,dimensions,inside,outside,wrap]))
          unguarded other >>= \value -> expectRead "weight count" value (blockFailure "expected two illustration weights")
        _ -> Left "unexpected illustration weights"
    _ -> Left "missing illustration settings"

-- | A field error covers the closed note and its mark, up to the inline dimension.
noteInputs :: (ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
noteInputs (input,invalid) expression = case stripExpression (unLoc expression) of
  OpApp _ lhs op rhs | Just apply <- expressionName op, qualified apply == "GHC.Internal.Base.$" -> do
    expectRead "note diagnostic" lhs (protocolTerm "documentField" [invalid])
    case readerStatements rhs of
      [object,BindStmt _ (L _ (WildPat _)) kind,name,anchor,reference,BodyStmt _ present _ _,index,content,
          BindStmt _ em cell,LastStmt _ result _ _] -> do
        let unit = Primitive (qualified (getName unitDataCon)) []
            choices = protocolTerm "enum" [ReadList [ReadPair (Message label) unit | label <- ["footnote","sidenote","parallel"]]]
        fields <- pageBind object (protocolTerm "object" [blockKeys ["kind","id","text","anchor"],input])
        expectRead "note kind" kind (blockRequired "kind" choices fields)
        key <- pageBind name (blockRequired "id" (recordedName "stringValue") fields)
        mark <- pageBind anchor (blockRequired "anchor" (protocolTerm "object" [blockKeys ["block_id","offset"]]) fields)
        target <- pageBind reference (blockRequired "block_id" (recordedName "stringValue") mark)
        let empty = comparisonTerm "||" [pageNull key,pageNull target]
        expectRead "note identifiers" present (protocolTerm "ensure" [pageNot empty,invalid])
        byte <- pageBind index (blockRequired "offset" (recordedName "offset") mark)
        value <- pageBind content (blockRequired "text" (Primitive "GHC.Internal.Data.Either.Right" []) fields)
        (members,size) <- noteObject value cell
        case applicationView (stripExpression (unLoc size)) of
          Just (required,[field,selector,scope]) | qualified required == "Protocol.required"
            , HsLam _ LamSingle (MG _ clauses) <- stripExpression (unLoc selector)
            , [L _ Match {m_pats=arguments,m_grhss=scoped}] <- unLoc clauses
            , [argument] <- unLoc arguments -> do
              expectRead "note size" field (Message "size")
              expectRead "note text" scope members
              dimension <- pageVariable argument
              (dimensions,inline) <- unguarded scoped >>= noteObject dimension
              expectRead "note cell" inline (blockRequired "inline" (recordedName "positive") dimensions)
          _ -> Left "unexpected note size"
        width <- pageVariable em
        expectRead "note fields" result (readPure (RecordTuple [key,target,byte,value,width]))
      _ -> Left "unexpected note fields"
  _ -> Left "missing note field validation"
  where
    noteObject :: ReadTerm -> LHsExpr GhcRn -> Either String (ReadTerm,LHsExpr GhcRn)
    noteObject value body = do
      arms <- envelopeCase value body
      case arms of
        [(object,found),(L _ (WildPat _),other)] -> do
          unguarded other >>= \failure -> expectRead "invalid note" failure (Primitive "GHC.Internal.Data.Either.Left" [invalid])
          (,) <$> (variable <$> pageObject object) <*> unguarded found
        _ -> Left "unexpected note object"

-- | Only a parallel note can take its measure from the reserved area.
noteWidth :: (ReadTerm,ReadTerm,ReadTerm) -> (ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
noteWidth (band,parallel,invalid) (em,measure) body = do
  arms <- envelopeCase band body
  case arms of
    [(found,use),(L _ (WildPat _),other)] -> do
      pat <- constructorField "GHC.Internal.Maybe.Just" found
      case pat of
        L _ (ParPat _ (L _ ConPat {pat_con=ctor,pat_args=PrefixCon fields}))
          | qualified (unWithUserRdr (unLoc ctor)) == "Protocol.ParallelArea"
          , [L _ (WildPat _),cell,extent,L _ (WildPat _),L _ (WildPat _),L _ (WildPat _),L _ (WildPat _)] <- fields -> do
            expected <- pageVariable cell
            width <- pageVariable extent
            let check = protocolTerm "ensure" [comparisonTerm "==" [em,expected],invalid]
            recordedGuard "parallel cell" use parallel (baseTerm ">>" [check,readPure width])
        _ -> Left "missing parallel area width"
      unguarded other >>= \fallback -> expectRead "note measure" fallback (readPure measure)
    _ -> Left "unexpected note measure"

-- | Decide page availability before looking inside a note and measure the synthetic paragraph.
documentNote :: HsGroup GhcRn -> Either String ()
documentNote group = do
  (args,body) <- functionBodyNamed group "Protocol.readFootnote" 4
  case (args,readerStatements body) of
    ([explain,measure,grid,input],
      [LetStmt _ local,BodyStmt _ allowed _ _,BindStmt _ (L _ (TuplePat _ members Boxed)) fields,
       BindStmt _ spanPat spanExpr,LetStmt _ placement,
       BindStmt _ (L _ (TuplePat _ [L _ (WildPat _),L _ (WildPat _),request] Boxed)) paragraph,
       BodyStmt _ nonempty _ _,bytes,LastStmt _ result _ _]) | length members == 5 -> do
      conditions <- parserBindings local
      unless (length conditions == 6) (Left "unexpected note settings")
      (kind,params,selection) <- parserHelper conditions "kind"
      choices <- envelopeCase (variable input) selection
      case (params,choices) of
        ([],[(object,found),(L _ (WildPat _),other)]) -> do
          items <- pageObject object
          unguarded found >>= \value -> expectRead "note kind lookup" value
            (Primitive "GHC.Internal.List.lookup" [Message "kind",variable items])
          unguarded other >>= \value -> expectRead "missing note kind" value (Primitive "GHC.Internal.Maybe.Nothing" [])
        _ -> Left "unexpected note selection"
      let setting = noteBinder conditions
          matches tag = comparisonTerm "==" [variable kind,noteJust (protocolTerm "StringValue" [Message tag])]
          ifGrid predicate = Primitive "GHC.Internal.Data.Maybe.maybe" [readBoolean False,predicate,variable grid]
      side <- setting "side" (matches "sidenote")
      parallel <- setting "parallel" (matches "parallel")
      let name = Branch side (Message "invalid sidenote") (Message "invalid footnote")
      invalid <- setting "invalid" (Bound explain [Branch parallel (Message "invalid parallel note") name])
      mode <- setting "mode" (Branch (ifGrid (recordedName "verticalPage")) (Message "vertical-rl") (Message "horizontal-tb"))
      band <- setting "band" (baseTerm ">>=" [variable grid,recordedName "noteArea"])
      let direction = baseTerm "." [ReadSection side,recordedName "verticalPage"]
          missing = Branch side (Message "a sidenote requires a vertical page") (Message "a footnote requires a horizontal page")
          available = envelopeGuard explain "a parallel note requires a reserved area on the page" (notePresent band)
      expectRead "note page" allowed (Branch parallel available (protocolTerm "ensure" [ifGrid direction,Bound explain [missing]]))
      noteInputs (variable input,invalid) fields
      values <- traverse pageVariable members
      case values of
        [key,target,index,value,em] -> do
          noteWidth (band,parallel,invalid) (em,variable measure) spanExpr
          width <- pageVariable spanPat
          settings <- parserBindings placement
          unless (length settings == 2) (Left "unexpected note placement bindings")
          inset <- noteBinder settings "inset" (Primitive "GHC.Internal.Real.mod" [width,em])
          let string v = protocolTerm "StringValue" [v]
          block <- noteBinder settings "block" (replyObject [("kind",string (Message "paragraph")),("id",string key),("text",value)])
          let extent = comparisonTerm "max" [Decimal "1",numberTerm "-" [width,inset]]
          expectRead "note body" paragraph (protocolTerm "measuredBlock" [variable explain,mode,extent,block])
          content <- pageVariable request
          let shaped = modelTerm "requestText" [content]
              present = pageNot (pageNull (modelTerm "shapedClusters" [shaped]))
              chars = Primitive "Data.Text.Show.unpack" [modelTerm "shapedSource" [shaped]]
              total = Primitive "GHC.Internal.Data.Foldable.sum" [baseTerm "map" [recordedName "utf8Width",chars]]
          expectRead "nonempty note" nonempty (protocolTerm "ensure" [present,invalid])
          (count,parameters,sumExpr) <- pageLocal bytes "bytes"
          unless (null parameters) (Left "unexpected note length parameters")
          expectRead "note length" sumExpr total
          expectRead "measured note" result (readPure (protocolTerm "Footnote"
            [key,target,index,inset,variable count,content,Decimal "0",parallel]))
        _ -> Left "missing note components"
    _ -> Left "missing note reader"

-- | Keep the target, byte, optional first-line measure and note settings in constructor order.
endnoteInput :: HsGroup GhcRn -> Either String ()
endnoteInput group = do
  (_,keys) <- functionBodyNamed group "Protocol.endnoteFields" 0
  expectRead "endnote fields" keys (blockKeys ["anchor","first_line_characters","continuation_indent","line_gap"])
  (args,body) <- functionBodyNamed group "Protocol.readEndnote" 1
  case (args,readerStatements body) of
    ([value],[members,anchor,name,BodyStmt _ nonempty _ _,byte,first,amount,BodyStmt _ bound _ _,gap,LastStmt _ result _ _]) -> do
      let allowed = baseTerm "++" [blockKeys ["id","kind","text"],recordedName "endnoteFields"]
          mark = protocolTerm "object" [blockKeys ["block_id","offset"]]
          required key decode = blockRequired key (recordedName decode)
      fields <- pageBind members (protocolTerm "object" [allowed,variable value])
      target <- pageBind anchor (blockRequired "anchor" mark fields)
      identifier <- pageBind name (required "block_id" "stringValue" target)
      expectRead "anchor identifier" nonempty (protocolTerm "ensure" [pageNot (pageNull identifier),Message "Empty endnote anchor."])
      offset <- pageBind byte (required "offset" "offset" target)
      count <- pageBind first (protocolTerm "optional" [Message "first_line_characters",recordedName "positive",fields])
      indent <- pageBind amount (protocolTerm "defaulted" [Message "continuation_indent",Decimal "2",recordedName "positive",fields])
      expectRead "endnote indent" bound (protocolTerm "ensure" [comparisonTerm "<=" [indent,Decimal "2"],Message "Invalid endnote indent."])
      distance <- pageBind gap (protocolTerm "optional" [Message "line_gap",recordedName "nonNegative",fields])
      let format = protocolTerm "EndFormat" [identifier,offset,count,indent,distance]
      expectRead "endnote" result (readPure (protocolTerm "Endnote" [format]))
    _ -> Left "unexpected endnote reader"

-- | The Boolean and both spacing members belong to the same cut-in heading.
inlineInput :: HsGroup GhcRn -> Either String ()
inlineInput group = do
  (args,body,local) <- localReader group "readInlineTitle"
  (flag,patterns,boolean) <- foldEquation local "flag" (blockFailure "expected a Boolean")
  (spacing,inputs,parts) <- documentHelper local "readSpacing"
  case (patterns,inputs,readerStatements parts) of
    ([wrapped],[item],[selection,LastStmt _ answer _ _]) -> do
      value <- constructorField "Protocol.Boolean" wrapped >>= patternVariable
      rightField value boolean
      fields <- pageBind selection (protocolTerm "object" [blockKeys ["indent","line_gap"],variable item])
      let distance key = blockRequired key (recordedName "nonNegative") fields
          pair = Primitive (qualified (getName (tupleDataCon Boxed 2))) []
      expectRead "spacing" answer (baseTerm "<*>" [readMap pair (distance "indent"),distance "line_gap"])
    _ -> Left "missing inline heading fields"
  case (args,readerStatements body) of
    ([cut,input],[members,after,inside,foot,LastStmt _ result _ _]) -> do
      let later = Branch (variable cut) (blockKeys ["spacing","compact_foot"]) (Primitive (qualified (getName nilDataCon)) [])
          allowed = baseTerm "++" [blockKeys ["kind","id","text","gap"],later]
      fields <- pageBind members (protocolTerm "object" [allowed,variable input])
      gap <- pageBind after (protocolTerm "optional" [Message "gap",recordedName "nonNegative",fields])
      pair <- pageBind inside (protocolTerm "optional" [Message "spacing",variable spacing,fields])
      compact <- pageBind foot (protocolTerm "defaulted" [Message "compact_foot",readBoolean False,variable flag,fields])
      let settings = protocolTerm "InlineTitle" [variable cut,gap,pair,compact]
      expectRead "inline heading" result (readPure (protocolTerm "Shared" [settings]))
    _ -> Left "unexpected inline heading reader"

-- | Every required heading field and both column selectors refer to the same closed object.
blockSpan :: (ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
blockSpan (input,fields) body = case readerStatements body of
  [BindStmt _ (L _ (WildPat _)) keys,depth,evenEnd,whereTo,breadth,begin,BodyStmt _ valid _ _,LastStmt _ result _ _] -> do
    let allowed = blockKeys ["kind","id","text","line_span","column_span","first_column","even_page_end","break_before"]
        choices xs = protocolTerm "enum" [ReadList [ReadPair (Message name) item | (name,item) <- xs]]
        evenPage = choices [("keep",readBoolean False),("move",readBoolean True)]
        boundary = choices (zip ["auto","column","page","recto","verso"] (map recordedName ["Automatic","NewColumn","NewPage","Recto","Verso"]))
    expectRead "heading fields" keys (protocolTerm "object" [allowed,input])
    slots <- pageBind depth (blockRequired "line_span" (recordedName "positive") fields)
    move <- pageBind evenEnd (protocolTerm "defaulted" [Message "even_page_end",readBoolean False,evenPage,fields])
    at <- pageBind whereTo (protocolTerm "defaulted" [Message "break_before",recordedName "Automatic",boundary,fields])
    columns <- pageBind breadth (protocolTerm "optional" [Message "column_span",recordedName "positive",fields])
    first <- pageBind begin (protocolTerm "optional" [Message "first_column",recordedName "nonNegative",fields])
    let ordinary = pageNot (notePresent first)
        legal = Primitive "GHC.Internal.Data.Maybe.maybe" [ordinary,RightOperand "GHC.Internal.Classes.>=" (Decimal "2"),columns]
        placement = ReadLambda 1 (protocolTerm "ColumnSpan" [readParameter 0,first])
        width = baseTerm "fmap" [placement,columns]
    expectRead "heading span" valid (protocolTerm "ensure" [legal,Message "Invalid column span."])
    expectRead "block heading" result (readPure (protocolTerm "PageTitle" [protocolTerm "Heading" [slots,move,at,width]]))
  _ -> Left "missing block heading alternatives"

-- | Decode the literal alternatives of the case that constructs the block role.
blockChoice :: (Name,ReadTerm) -> (ReadTerm,ReadTerm,ReadTerm) -> ParserStmt -> Either String ReadTerm
blockChoice (field,end) (input,block,kind) (BindStmt XBindStmtRn {xbsrn_bindOp=SyntaxExprRn op} pat expression)
  | Just (bind,[]) <- applicationView op, qualified bind == "GHC.Internal.Base.>>="
  , OpApp _ wrapped operator cases <- stripExpression (unLoc expression)
  , Just applied <- expressionName operator, qualified applied == "GHC.Internal.Base.$" = do
      let label = Branch end (Message "invalid endnote") (Message "invalid block")
          paragraph = protocolTerm "object" [blockKeys ["kind","id","text"],input]
          shared cut = readMap (recordedName "PageTitle") (protocolTerm "readInlineTitle" [readBoolean cut,input])
      expectRead "block role error" wrapped (Bound field [label])
      alternatives <- envelopeCase kind cases
      case alternatives of
        [note,body,run,cut,title,(L _ (WildPat _),other)] -> do
          arm "endnote" note (protocolTerm "readEndnote" [input])
          arm "paragraph" body (baseTerm "<$" [recordedName "BodyText",paragraph])
          arm "run-in-heading" run (shared False)
          arm "cut-in-heading" cut (shared True)
          expressionOf "heading" title >>= blockSpan (input,block)
          unguarded other >>= \value -> expectRead "unknown kind" value (blockFailure "Unknown block kind.")
          pageVariable pat
        _ -> Left "unexpected block choices"
  where
    expressionOf :: String -> EnvelopeArm -> Either String (LHsExpr GhcRn)
    expressionOf key (L _ (LitPat _ (HsString _ text)),rhs) | unpackFS text == key = unguarded rhs
    expressionOf key _ = Left ("missing block alternative " ++ key)
    arm key item expected = expressionOf key item >>= \value -> expectRead key value expected
blockChoice _ _ _ = Left "missing block role case"

-- | Identify the endnote branch from the original object before reporting a field error.
blockTag :: ReadTerm -> ParserStmt -> Either String ReadTerm
blockTag input flag = do
  (name,args,body) <- pageLocal flag "end"
  cases <- envelopeCase input body
  case (args,cases) of
    ([],[(object,yes),(L _ (WildPat _),no)]) -> do
      fields <- constructorField "Protocol.Object" object >>= patternVariable
      let tag = noteJust (protocolTerm "StringValue" [Message "endnote"])
      unguarded yes >>= \value -> expectRead "endnote kind" value (pageEq (envelopeMember fields "kind") tag)
      unguarded no >>= \value -> expectRead "non-object block" value (readBoolean False)
      pure (variable name)
    _ -> Left "unexpected endnote alternatives"

-- | Inline paragraph fields cannot override the two values inserted by the document.
blockObject :: HsLocalBinds GhcRn -> Either String ReadTerm
blockObject local = do
  (name,patterns,body) <- foldEquation local "textFields" (blockFailure "Invalid block text.")
  case (patterns,readerStatements body) of
    ([item],[BodyStmt _ test _ _,LastStmt _ result _ _]) -> do
      fields <- constructorField "Protocol.Object" item >>= pageVariable
      let fresh = RightOperand "GHC.Internal.Data.Foldable.notElem" (blockKeys ["line_extent","writing_mode"])
          allowed = baseTerm "." [fresh,Primitive "GHC.Internal.Data.Tuple.fst" []]
      expectRead "inherited geometry" test (protocolTerm "ensure" [pageAll allowed fields,Message "Conflicting document settings."])
      expectRead "text fields" result (readPure fields)
      pure (variable name)
    _ -> Left "missing text fields"

-- | A shared title changes the alignment of justified text while retaining every other field.
preparedBlock :: ReadTerm -> ReadTerm -> ParserStmt -> Either String ReadTerm
preparedBlock heading request statement = do
  (name,args,body) <- pageLocal statement "prepared"
  case (args,stripExpression (unLoc body)) of
    ([],HsIf _ guard changed original) -> do
      let shared = protocolTerm "sharesLine" [protocolTerm "asTitle" [heading]]
          justified = pageEq (Primitive "Model.requestAlignment" [request]) (Primitive "Model.Justify" [])
      expectRead "shared paragraph" guard (pageBoth shared justified)
      expectRead "unmodified alignment" original request
      case stripExpression (unLoc changed) of
        RecordUpd {rupd_expr=source,rupd_flds=RegularRecUpdFields {recUpdFields=[L _ HsFieldBind
          {hfbLHS=L _ FieldOcc {foLabel=label},hfbRHS=rhs}]}}
          | qualified (unLoc label) == "Model.requestAlignment" -> do
              expectRead "alignment source" source request
              expectRead "start alignment" rhs (Primitive "Model.Start" [])
              pure (variable name)
        _ -> Left "unexpected shared alignment change"
    _ -> Left "missing shared alignment"

-- | Retain the caller's settings through the paragraph reader and the endnote source check.
blockInput :: HsGroup GhcRn -> Either String ()
blockInput group = do
  endnoteInput group
  inlineInput group
  (args,body,local) <- localReader group "measuredBlock"
  readText <- blockObject local
  case (args,readerStatements body) of
    ([explain,mode,measure,input],[wrapper,flag,members,role,tagged,identifier,BodyStmt _ nonempty _ _,content,
        parsed,BodyStmt _ usable _ _,alignment,LastStmt _ result _ _]) -> do
      (field,parameters,action) <- pageLocal wrapper "field"
      case parameters of
        [reason] -> expectRead "block fields" action (protocolTerm "documentField" [Bound explain [variable reason]])
        _ -> Left "missing field name"
      end <- blockTag (variable input) flag
      let keys = baseTerm "++" [blockKeys ["kind","id","text"],recordedName "endnoteFields"]
          common = blockKeys ["kind","id","text","line_span","column_span","first_column","even_page_end","break_before","gap","spacing","compact_foot"]
          object fields = protocolTerm "object" [fields,variable input]
          guarded reason expression = Bound field [Message reason,expression]
      block <- pageBind members (Branch end (guarded "invalid endnote" (object keys))
        (baseTerm "$" [Bound field [Message "invalid block"],object common]))
      let required key convert = blockRequired key convert block
          string = recordedName "stringValue"
      kind <- pageBind role (guarded "invalid block" (required "kind" string))
      heading <- blockChoice (field,end) (variable input,block,kind) tagged
      key <- pageBind identifier (guarded "invalid block id" (required "id" string))
      expectRead "block identifier" nonempty (envelopeGuard explain "invalid block id" (pageNot (pageNull key)))
      fields <- pageBind content (guarded "invalid block text" (required "text" readText))
      let prepend name value rest = Primitive (qualified (getName consDataCon)) [ReadPair (Message name) value,rest]
          extent = prepend "line_extent" (protocolTerm "Number" [variable measure]) fields
          text = protocolTerm "Object" [prepend "writing_mode" (protocolTerm "StringValue" [variable mode]) extent]
      request <- pageBind parsed (protocolTerm "requestValue" [readBoolean True,variable explain,text])
      let positive = comparisonTerm ">" [Primitive "Spacing.sourceEnd" [request],Decimal "0"]
          valid = comparisonTerm "||" [pageNot (protocolTerm "isEndnote" [heading]),positive]
      expectRead "endnote text" usable (envelopeGuard explain "invalid endnote" valid)
      prepared <- preparedBlock heading request alignment
      expectRead "measured block" result (readPure (Triple key heading prepared))
    _ -> Left "unexpected block input"

-- | Recover the four byte counts and strict scalar cutoffs in their guarded order.
scalarWidths :: HsGroup GhcRn -> Either String ()
scalarWidths group =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol.utf8Width"] of
    [[L _ Match {m_pats=parameters,m_grhss=GRHSs {grhssGRHSs=arms,grhssLocalBinds=EmptyLocalBinds _}}]]
      | [one] <- unLoc parameters, [a,b,c,d] <- NonEmpty.toList arms -> do
          input <- patternVariable one
          let below upper = comparisonTerm "<" [baseTerm "ord" [variable input],Decimal upper]
          guardWidth a (below "128") "1"
          guardWidth b (below "2048") "2"
          guardWidth c (below "65536") "3"
          guardWidth d (baseTerm "otherwise" []) "4"
    _ -> Left "unexpected scalar width cases"
  where
    guardWidth (L _ (GRHS _ [L _ (BodyStmt _ predicate _ _)] result)) wanted size = do
      expectRead "scalar limit" predicate wanted
      expectRead "scalar width" result (Decimal size)
    guardWidth _ _ _ = Left "unexpected scalar guard"

-- | Keep every cluster end except an interior two-scalar key and append the unpaired terminal flag.
layoutBoundaries :: HsGroup GhcRn -> Either String ()
layoutBoundaries group = do
  (args,body,local) <- localReader group "boundaries"
  helpers <- parserBindings local
  (ends,params,positions) <- parserHelper helpers "ends"
  case args of
    [source] | null params && length helpers == 1 -> do
      let field = baseTerm "." [Primitive "Model.rangeEnd" [],Primitive "Model.clusterRange" []]
          clusters = Primitive "Model.shapedClusters" [variable source]
          paired = Primitive "Core.pairedEdges" [variable source]
          flags = baseTerm "++" [paired,ReadList [readBoolean False]]
          entries = Primitive "GHC.Internal.List.zip" [variable ends,flags]
          keep = baseTerm "." [comparisonTerm "not" [],Primitive "GHC.Internal.Data.Tuple.snd" []]
          valid = Primitive "GHC.Internal.List.filter" [keep,entries]
          offsets = baseTerm "map" [Primitive "GHC.Internal.Data.Tuple.fst" [],valid]
      expectRead "cluster ends" positions (baseTerm "map" [field,clusters])
      expectRead "layout boundaries" body (Primitive (qualified (getName consDataCon)) [Decimal "0",offsets])
    _ -> Left "layout boundaries must use one shaped text"

-- | Resolve the count and the table lookup against the same slice at every position.
clusterAdmission :: HsGroup GhcRn -> Either String ()
clusterAdmission group = do
  (args,guard) <- functionBodyNamed group "Protocol.clusterKeyAdmitted" 3
  case args of
    [frame,count,listed] -> do
      let width n = pageEq (variable count) (Decimal n)
          flexible = pageEq (variable frame) (modelTerm "Proportional" [])
          pair = pageBoth (width "2") (variable listed)
      expectRead "cluster key alternatives" guard
        (comparisonTerm "||" [flexible,comparisonTerm "||" [width "1",pair]])
    _ -> Left "unexpected key parameters"
  (inputs,body,local) <- localReader group "validateShaped"
  helpers <- parserBindings local
  (source,params,prepare) <- parserHelper helpers "source"
  (callback,items,check) <- parserHelper helpers "validateKey"
  case (inputs,items,readerStatements body,readerStatements check) of
    ([input],[cluster],[LastStmt _ run _ _],[LetStmt _ slice,LastStmt _ result _ _])
      | null params && length helpers == 2 -> do
        let field name = modelTerm name [variable input]
            member name = modelTerm name [variable cluster]
        expectRead "prepared cluster source" prepare (Primitive "Normalize.prepareSource" [field "shapedSource"])
        expectRead "complete key traversal" run
          (Primitive "GHC.Internal.Data.Foldable.mapM_" [variable callback,field "shapedClusters"])
        pieces <- parserBindings slice
        (piece,parameters,rhs) <- parserHelper pieces "piece"
        unless (null parameters && length pieces == 1) (Left "unexpected cluster slice helpers")
        expectRead "cluster slice" rhs (Primitive "Normalize.preparedSlice" [variable source,member "clusterRange"])
        let frame = Primitive "GHC.Internal.Data.Maybe.fromMaybe" [field "shapedFrame",member "clusterFrame"]
            count = Primitive "GHC.Internal.Real.toInteger" [Primitive "Data.Text.length" [variable piece]]
            listed = Primitive "Data.Map.Internal.member" [variable piece,Primitive "Spec.listings" []]
            allowed = protocolTerm "clusterKeyAdmitted" [frame,count,listed]
            failure = "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key"
        expectRead "cluster key rejection" result (protocolTerm "ensure" [allowed,Message failure])
    _ -> Left "unexpected key traversal"

-- | Both cursors advance in the source order of the original run array.
associationStep :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> ReadTerm -> Either String ReadTerm
associationStep (HsValBinds _ (XValBindsLR (NValBinds groups []))) limit extent edges = case
    [(unLoc key,unLoc params,rhs) | (NonRecursive,values) <- groups,
      L _ FunBind {fun_id=key,fun_matches=MG _ defs} <- values, occurrence (unLoc key) == "advance",
      [L _ Match {m_pats=params,m_grhss=rhs}] <- [unLoc defs]] of
  [(step,[L _ (TuplePat _ [base,mark] Boxed),run],rhs)] -> do
    position <- pageVariable base
    offset <- pageVariable mark
    ranges <- modelPattern "RubyRun" run
    body <- unguarded rhs
    case (ranges,readerStatements body) of
      ([text,reading],[BodyStmt _ first _ _,BodyStmt _ second _ _,LastStmt _ next _ _]) -> do
        (a,b) <- rangePattern text
        (c,e) <- rangePattern reading
        let ordered x y = comparisonTerm "<" [x,y]
            within x y = comparisonTerm "<=" [x,y]
            member x = Primitive "GHC.Internal.Data.Foldable.elem" [x,edges]
            valid = pageBoth (pageEq a position) (pageBoth (ordered a b) (within b limit))
            complete = pageBoth (within e extent) (pageBoth (member c) (member e))
            covered = pageBoth (pageEq c offset) (pageBoth (ordered c e) complete)
        expectRead "base coverage" first (protocolTerm "ensure" [valid,
          Message "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order"])
        expectRead "reading coverage" second (protocolTerm "ensure" [covered,
          Message "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation"])
        expectRead "advanced ruby cursors" next (readPure (ReadPair b e))
        pure (variable step)
      _ -> Left "ruby step must check both ranges before advancing"
  _ -> Left "ruby traversal requires a single local step"
associationStep _ _ _ _ = Left "unexpected ruby bindings"

-- | Read the original measured annotation before inspecting the number or coverage of the runs.
associationCheck :: LMatch GhcRn (LHsExpr GhcRn) -> Either String ()
associationCheck (L _ Match {m_pats=parameters,m_grhss=rhs})
  | [item] <- unLoc parameters = do
      fields <- modelPattern "Ruby" item
      body <- directResult rhs
      case (fields,readerStatements body) of
        ([base,tag,annotation,items],[BodyStmt _ measured _ _,BodyStmt _ present _ _,BodyStmt _ group _ _,
                                       folded,LastStmt _ final _ _]) -> do
          (first,limit) <- rangePattern base
          kind <- pageVariable tag
          reading <- pageVariable annotation
          runs <- pageVariable items
          let local = grhssLocalBinds rhs
              constant name expected = do
                (key,args,value) <- documentHelper local name
                unless (null args) (Left "constant ruby helper has parameters")
                expectRead name value expected
                pure (variable key)
              chars = Primitive "Data.Text.Show.unpack" [modelTerm "shapedSource" [reading]]
              widths = baseTerm "map" [recordedName "utf8Width",chars]
              single = pageEq (pageLength runs) (Decimal "1")
              valid = comparisonTerm "||" [comparisonTerm "/=" [kind,modelTerm "Group" []],single]
          extent <- constant "extent" (Primitive "GHC.Internal.Data.Foldable.sum" [widths])
          edges <- constant "edges" (protocolTerm "boundaries" [reading])
          step <- associationStep local limit extent edges
          expectRead "ruby measurements" measured (protocolTerm "validateShaped" [reading])
          expectRead "nonempty ruby runs" present (protocolTerm "ensure" [pageNot (pageNull runs),
            Message "input.ruby-without-runs: ruby must contain at least one base-to-annotation run"])
          expectRead "group ruby count" group (protocolTerm "ensure" [valid,
            Message "input.group-ruby-run-count: group ruby has exactly one run"])
          finish <- pageBind folded (pageFold step (ReadPair first (Decimal "0")) runs)
          expectRead "complete ruby coverage" final (protocolTerm "ensure" [pageEq finish (ReadPair limit extent),
            Message "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely"])
        _ -> Left "unexpected order of ruby association checks"
associationCheck _ = Left "unexpected ruby clause"

annotationChecks :: HsGroup GhcRn -> Either String ()
annotationChecks group = case [unLoc arms | (name,MG _ arms) <- functions group,
                                qualified name == "Protocol.validateAnnotation"] of
  [[ruby,script,mark,L _ Match {m_pats=others,m_grhss=fallback}]]
    | [L _ (WildPat _)] <- unLoc others -> do
        associationCheck ruby
        checked "Script" script
        checked "ReferenceMark" mark
        unguarded fallback >>= \value -> expectRead "unannotated construct" value validationDone
  _ -> Left "unexpected annotation dispatch"
  where
    checked :: String -> LMatch GhcRn (LHsExpr GhcRn) -> Either String ()
    checked name (L _ Match {m_pats=parameters,m_grhss=rhs})
      | [pat] <- unLoc parameters = do
          fields <- modelPattern name pat
          annotation <- case fields of
            [L _ (WildPat _),item,L _ (WildPat _)] | name == "Script" -> pageVariable item
            [L _ (WildPat _),item] | name == "ReferenceMark" -> pageVariable item
            _ -> Left ("unexpected annotation fields for " ++ name)
          unguarded rhs >>= \value -> expectRead name value (protocolTerm "validateShaped" [annotation])
    checked _ _ = Left "unexpected annotation clause"

validationDone :: ReadTerm
validationDone = readPure (Primitive (qualified (getName unitDataCon)) [])

-- | Enforce both edges before testing a mono run against an entire cluster.
baseChecks :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String Name
baseChecks local text edges = do
  (name,args,body) <- documentHelper local "validateBase"
  case (args,readerStatements body) of
    ([kind,run],[definition,BodyStmt _ split _ _,LastStmt _ mono _ _]) -> do
      (base,params,source) <- pageLocal definition "base"
      unless (null params) (Left "unexpected base arguments")
      expectRead "base range" source (modelTerm "rubyBase" [variable run])
      let spanTerm = variable base
          ranges = baseTerm "map" [modelTerm "clusterRange" [],modelTerm "shapedClusters" [text]]
          whole = Primitive "GHC.Internal.Data.Foldable.elem" [spanTerm,ranges]
          valid = comparisonTerm "||" [comparisonTerm "/=" [variable kind,modelTerm "Mono" []],whole]
      expectRead "ruby base boundaries" split (protocolTerm "ensure" [wholeSpan spanTerm edges,
        Message "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries"])
      expectRead "mono ruby cluster" mono (protocolTerm "ensure" [valid,
        Message "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster"])
      pure name
    _ -> Left "unexpected ruby base checks"

wholeSpan :: ReadTerm -> ReadTerm -> ReadTerm
wholeSpan interval edges =
  let boundary name = Primitive "GHC.Internal.Data.Foldable.elem" [modelTerm name [interval],edges]
  in pageBoth (boundary "rangeStart") (boundary "rangeEnd")

-- | Compare each declared range to the strictly later members of its own suffix.
crossingChecks :: HsLocalBinds GhcRn -> ReadTerm -> LHsExpr GhcRn -> Either String ()
crossingChecks local items assertion = do
  test <- case local of
    HsValBinds _ (XValBindsLR (NValBinds groups [])) -> case
      [(unLoc name,unLoc alternatives) | (NonRecursive,bindings) <- groups,
        L _ FunBind {fun_id=name,fun_matches=MG _ alternatives} <- bindings, occurrence (unLoc name) == "uncrossed"] of
      [(name,[L _ Match {m_pats=inputs,m_grhss=rhs}])]
        | [L _ (TuplePat _ [left,right] Boxed)] <- unLoc inputs -> do
            (a,b) <- rangePattern left
            (c,d) <- rangePattern right
            let lt x y = comparisonTerm "<" [x,y]
                interleaves x y u v = pageBoth (lt x u) (pageBoth (lt u y) (lt y v))
            body <- unguarded rhs
            expectRead "crossing ranges" body (pageNot (comparisonTerm "||" [interleaves a b c d,interleaves c d a b]))
            pure name
      _ -> Left "expected a pair of ranges"
    _ -> Left "missing crossing predicate"
  case applicationView (unLoc assertion) of
    Just (ensure,[valid,reason])
      | qualified ensure == "Protocol.ensure"
      , Just (every,[predicate,pairs]) <- applicationView (unLoc valid)
      , qualified every == "GHC.Internal.Data.Foldable.all"
      , expressionName predicate == Just test
      , HsDo _ ListComp steps <- stripExpression (unLoc pairs)
      , [BindStmt _ row suffixes,BindStmt _ later rest,LastStmt _ ranges _ _] <- map unLoc (unLoc steps) -> do
          expectRead "crossing diagnostic" reason
            (Message "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross")
          expectRead "construct suffixes" suffixes (Primitive "GHC.Internal.Data.OldList.tails" [items])
          (first,tailPat) <- consPattern row
          earlier <- pageVariable first
          remaining <- pageVariable tailPat
          other <- pageVariable later
          expectRead "remaining constructs" rest remaining
          let interval entry = modelTerm "constructRange" [entry]
          expectRead "ordered range pairs" ranges (ReadPair (interval earlier) (interval other))
    _ -> Left "expected all pairs of construct ranges"

-- | Count measurements before comparing the declared interior positions to the subline count.
furiwakeChecks :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> Either String Name
furiwakeChecks local text offsets = do
  (name,patterns,body) <- foldEquation local "validateFuriwake" validationDone
  case (patterns,readerStatements body) of
    ([pat],[LetStmt _ declarations,BodyStmt _ enough _ _,LastStmt _ exact _ _]) -> do
      fields <- modelPattern "Furiwake" pat
      bindings <- parserBindings declarations
      (inside,args,test) <- parserHelper bindings "inside"
      (ends,params,points) <- parserHelper bindings "ends"
      case (fields,args,params) of
        ([interval,count,L _ (WildPat _)],[position],[]) | length bindings == 2 -> do
          range <- pageVariable interval
          columns <- pageVariable count
          let atByte = variable position
              left = comparisonTerm "<" [modelTerm "rangeStart" [range],atByte]
              right = comparisonTerm "<" [atByte,modelTerm "rangeEnd" [range]]
              lastByte = baseTerm "." [modelTerm "rangeEnd" [],modelTerm "clusterRange" []]
              total xs = pageLength (Primitive "GHC.Internal.List.filter" [variable inside,xs])
              clusters = numberTerm "+" [Decimal "1",total (variable ends)]
              splits = numberTerm "-" [columns,Decimal "1"]
          expectRead "strict subline interior" test (pageBoth left right)
          expectRead "measured cluster ends" points (baseTerm "map" [lastByte,modelTerm "shapedClusters" [text]])
          expectRead "nonempty sublines" enough (protocolTerm "ensure" [comparisonTerm "<=" [columns,clusters],
            Message "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"])
          expectRead "declared subline count" exact (protocolTerm "ensure" [comparisonTerm "==" [total offsets,splits],
            Message "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"])
          pure name
        _ -> Left "unexpected subline range or count"
    _ -> Left "missing subline checks"

-- | A literal Appendix A key suppresses the width fallback even when its classes are not mathematical.
listedKeyChecks :: HsGroup GhcRn -> Either String ()
listedKeyChecks group =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Spec.listedKey"] of
    [[L _ Match {m_pats=literal,m_grhss=direct},L _ Match {m_pats=other,m_grhss=fallback}]]
      | [a] <- unLoc literal,[b] <- unLoc other -> do
          key <- pageVariable a
          raw <- pageVariable b
          recordedGuard "listed key" direct
            (Primitive "Data.Map.Internal.member" [key,Primitive "Spec.listings" []]) key
          expr <- unguarded fallback
          expectRead "width fold" expr
            (Primitive "Data.Map.Internal.findWithDefault" [raw,raw,Primitive "Spec.foldings" []])
    _ -> Left "expected a literal guard followed by width folding"

-- | Read the listings, the two admitted classes and the first element of the ordered result.
mathClassChecks :: HsGroup GhcRn -> Either String ()
mathClassChecks group = do
  listedKeyChecks group
  (args,body) <- functionBodyNamed group "Spec.mathClass" 1
  case (args,stripExpression (unLoc body)) of
    ([text],HsCase _ classes (MG _ arms))
      | Just (order,[entries]) <- applicationView (unLoc classes)
      , qualified order == "GHC.Internal.Data.OldList.sort"
      , HsDo _ ListComp steps <- stripExpression (unLoc entries)
      , [BindStmt _ pair rows,BodyStmt _ test _ _,LastStmt _ result _ _] <- map unLoc (unLoc steps)
      , TuplePat _ [field,L _ WildPat {}] Boxed <- unLoc pair
      , [L _ Match {m_pats=found,m_grhss=yes},L _ Match {m_pats=missing,m_grhss=no}] <- unLoc arms
      , [pattern'] <- unLoc found,[absent] <- unLoc missing,emptyListPattern absent -> do
          number <- pageVariable field
          let key = Primitive "Spec.listedKey" [variable text]
              matches n = pageEq number (Decimal n)
          expectRead "math listing" rows
            (Primitive "Data.Map.Internal.findWithDefault" [emptyListTerm,key,Primitive "Spec.listings" []])
          expectRead "math classes" test (comparisonTerm "||" [matches "17",matches "18"])
          expectRead "selected math class" result number
          (first,rest) <- consPattern pattern'
          case unLoc rest of
            WildPat {} -> pure ()
            _ -> Left "expected the first available math class"
          chosen <- pageVariable first
          unguarded yes >>= \value -> expectRead "admitted token" value (Primitive "GHC.Internal.Maybe.Just" [chosen])
          unguarded no >>= \value -> expectRead "absent token" value (Primitive "GHC.Internal.Maybe.Nothing" [])
    _ -> Left "unexpected math class lookup"

-- | Resolve the exact loop and the fields consumed by the formula predicate.
measuredAtoms :: HsGroup GhcRn -> Either String ()
measuredAtoms normalize = do
  (parameters,loop,_) <- scopedEquation normalize "Normalize.normalize"
  shape <- namedOuter normalize "Normalize.normalize" "shape"
  shapeValue <- bindingBody normalize shape
  case parameters of
    [request] | projectionOf "Model.requestText" request shapeValue -> pure ()
    _ -> Left "prepared atom owner must be the actual request text"
  atom <- namedOuter normalize "Normalize.normalize" "atom"
  let clusters = modelTerm "shapedClusters" [variable shape]
  expectRead "measured atom loop" loop
    (Primitive "GHC.Internal.List.zipWith" [variable atom,Indices (Decimal "0"),clusters])
  case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings normalize, unLoc name == atom] of
    [MG _ alternatives] -> case unLoc alternatives of
      [L _ Match {m_pats=patterns,m_grhss=rhs}] -> do
        arguments <- traverse patternVariable (unLoc patterns)
        body <- case NonEmpty.toList (grhssGRHSs rhs) of
          [L _ (GRHS _ [] expression)] -> Right expression
          _ -> Left "prepared atom must return its native constructor"
        (spanName,text) <- case applicationView (unLoc body) of
          Just (constructor,[index,span',value,_size,_frame,_role,_class,_own,_raw,_trims,_constructs])
            | qualified constructor == "Normalize.Atom", [ordinal,_] <- arguments, expressionName index == Just ordinal
            , Just edge <- expressionName span', Just identity <- expressionName value -> (,) edge <$> bindingBody normalize identity
          _ -> Left "prepared atom must return its native text field"
        case (arguments,applicationView (unLoc text)) of
          ([_,cluster],Just (slice,[source,range])) | qualified slice == "Normalize.preparedSlice", Just cache <- expressionName source, Just rangeName <- expressionName range, rangeName == spanName -> do
            preparedOwner normalize "Normalize.normalize" cache shape
            value <- bindingBody normalize rangeName
            unless (projectionOf "Model.clusterRange" cluster value) (Left "prepared atom must use its actual cluster range")
          _ -> Left "prepared atom source call differs"
      _ -> Left "prepared atom equations differ"
    _ -> Left "prepared atom binding differs"

-- | Both bounds are open even for the first and last declared breaks.
interiorChecks :: HsGroup GhcRn -> Either String ()
interiorChecks group =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Normalize.inside"] of
    [[L _ Match {m_pats=args,m_grhss=rhs}]] | [pos,span'] <- unLoc args -> do
      point <- pageVariable pos
      fields <- modelPattern "Range" span'
      case fields of
        [a,b] -> do
          start <- pageVariable a
          stop <- pageVariable b
          unguarded rhs >>= \body -> expectRead "construct interior" body
            (pageBoth (comparisonTerm "<" [start,point]) (comparisonTerm "<" [point,stop]))
        _ -> Left "expected both range bounds"
    _ -> Left "missing interior test"

-- | Match a ruby run by its base end, resolving both the written section and its expansion.
rubyEndpoint :: Name -> EnvelopeArm -> Either String ()
rubyEndpoint offset (pat,rhs) = do
  fields <- modelPattern "Ruby" pat
  body <- unguarded rhs
  case (fields,applicationView (unLoc body)) of
    ([L _ WildPat {},L _ WildPat {},L _ WildPat {},runs],Just (search,[test,items]))
      | qualified search == "GHC.Internal.Data.Foldable.any"
      , OpApp _ section compose field <- stripExpression (unLoc test)
      , membershipSection offset (stripExpression (unLoc section)) -> do
          source <- pageVariable runs
          expectRead "ruby runs" items source
          expectRead "ruby composition" compose (baseTerm "." [])
          expectRead "ruby endpoint" field (baseTerm "." [modelTerm "rangeEnd" [],modelTerm "rubyBase" []])
    _ -> Left "unexpected ruby split"

-- | Only a matching neighbor or an admitted ruby boundary releases a held point.
splitChecks :: HsGroup GhcRn -> Either String ()
splitChecks group = do
  interiorChecks group
  measuredAtoms group
  (args,body) <- functionBodyNamed group "Normalize.canSplitConstruct" 3
  case args of
    [atoms,item,offset] -> do
      arms <- envelopeCase (variable item) body
      case arms of
        [dots,warichu,furiwake,grouped,ruby,formula,fallback] -> do
          simple ["EmphasisDots"] True dots
          simple ["Warichu"] True warichu
          simple ["Furiwake"] False furiwake
          simple ["RubyGroup"] False grouped
          rubyEndpoint offset ruby
          let field key = Primitive ("Normalize." ++ key) [ReadParameter 0 []]
              matches key = pageEq (modelTerm key [field "atomRange"]) (variable offset)
              touches = comparisonTerm "||" [matches "rangeStart",matches "rangeEnd"]
              token = comparisonTerm "/=" [Primitive "Spec.mathClass" [field "atomText"],Primitive "GHC.Internal.Maybe.Nothing" []]
              check = ReadLambda 1 (pageBoth touches token)
          splitArm ["Formula"] (Primitive "GHC.Internal.Data.Foldable.any" [check,variable atoms]) formula
          simple classConstructs False fallback
        _ -> Left "unexpected construct split alternatives"
    _ -> Left "expected split inputs"
  where
    simple kinds flag = splitArm kinds (readBoolean flag)
    splitArm kinds expected (pat,rhs) = do
      actual <- classPattern pat
      unless (kinds == actual) (Left "changed split pattern")
      unguarded rhs >>= \expression -> expectRead "split result" expression expected

-- | Follow every constructor from the envelope to the compact string.
compactWriter :: HsGroup GhcRn -> Either String ()
compactWriter group = do
  (args,body) <- functionBodyNamed group "Protocol.render" 1
  arms <- case args of
    [value] -> envelopeCase (variable value) body
    _ -> Left "expected a single output value"
  case arms of
    [object,array,text,integer,literal,yes,no,(L _ ConPat {pat_con=tag,pat_args=PrefixCon []},nil)]
      | qualified (unWithUserRdr (unLoc tag)) == "Protocol.Null" -> do
          (fields,members) <- payload "Object" object
          renderMembers fields members
          (items,ordered) <- payload "Array" array
          let contents = interleave (baseTerm "map" [protocolTerm "render" [],items])
          expectRead "array order" ordered (append (Message "[") (append contents (Message "]")))
          (input,quoted) <- payload "StringValue" text
          expectRead "quoted string" quoted (protocolTerm "quote" [input])
          (number,decimal) <- payload "Number" integer
          expectRead "decimal integer" decimal (Primitive "GHC.Internal.Show.show" [number])
          (token,verbatim) <- payload "OtherNumber" literal
          expectRead "other number" verbatim token
          boolean yes (getName trueDataCon) "true"
          boolean no (getName falseDataCon) "false"
          unguarded nil >>= \result -> expectRead "null" result (Message "null")
    _ -> Left "missing compact JSON alternatives"
  quotedString group
  where
    payload name (pattern,rhs) = (,) <$> (constructorField ("Protocol." ++ name) pattern >>= pageVariable) <*> unguarded rhs
    boolean :: EnvelopeArm -> Name -> String -> Either String ()
    boolean (pattern,rhs) expected bytes = do
      field <- constructorField "Protocol.Boolean" pattern
      case field of
        L _ ConPat {pat_con=tag,pat_args=PrefixCon []} | unWithUserRdr (unLoc tag) == expected ->
          unguarded rhs >>= \result -> expectRead "Boolean" result (Message bytes)
        _ -> Left "unexpected Boolean output"
    append x y = baseTerm "++" [x,y]
    interleave items = Primitive "GHC.Internal.Data.OldList.intercalate" [Message ",",items]
    renderMembers fields expression = case stripExpression (unLoc expression) of
      OpApp _ left first rest
        | OpApp _ contents second right <- stripExpression (unLoc rest)
        , all (refers "GHC.Internal.Base.++") [first,second]
        , Just (join,[comma,entries]) <- applicationView (unLoc contents)
        , qualified join == "GHC.Internal.Data.OldList.intercalate"
        , HsDo _ ListComp steps <- stripExpression (unLoc entries)
        , [BindStmt _ (L _ (TuplePat _ [key,item] Boxed)) source,LastStmt _ member _ _]
            <- map unLoc (unLoc steps) -> do
            k <- pageVariable key
            v <- pageVariable item
            expectRead "object start" left (Message "{")
            expectRead "object end" right (Message "}")
            expectRead "field separator" comma (Message ",")
            expectRead "decoded key order" source
              (Primitive "GHC.Internal.Data.OldList.sortOn" [Primitive "GHC.Internal.Data.Tuple.fst" [],fields])
            expectRead "object member" member
              (append (protocolTerm "quote" [k]) (append (Message ":") (protocolTerm "render" [v])))
      _ -> Left "invalid object writer"

-- | Resolve the local escape function and the hexadecimal padding through the same binder.
quotedString :: HsGroup GhcRn -> Either String ()
quotedString group = do
  (args,body,local) <- localReader group "quote"
  case (args,local) of
    ([text],HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive,[L _ FunBind {fun_id=escape,fun_matches=MG _ matches}])] [])))
      | [a,b,c,d,e,f,g,h] <- unLoc matches -> do
          let contents = Primitive "GHC.Internal.Data.Foldable.concatMap" [variable (unLoc escape),variable text]
              tailBytes = baseTerm "++" [contents,Message "\""]
          expectRead "quote delimiters" body (Primitive (qualified (getName consDataCon)) [ReadChar '\x22',tailBytes])
          sequence_ (zipWith escaped [a,b,c,d,e,f,g] (zip "\"\\\b\t\n\f\r" ["\\\"","\\\\","\\b","\\t","\\n","\\f","\\r"]))
          general h
    _ -> Left "missing escape equations"
  where
    escaped :: LMatch GhcRn (LHsExpr GhcRn) -> (Char,String) -> Either String ()
    escaped (L _ Match {m_pats=patterns,m_grhss=rhs}) (expected,bytes)
      | [L _ (LitPat _ (HsChar _ c))] <- unLoc patterns, c == expected =
          unguarded rhs >>= \value -> expectRead "short escape" value (Message bytes)
      | otherwise = Left "unexpected escaped character"
    general :: LMatch GhcRn (LHsExpr GhcRn) -> Either String ()
    general (L _ Match {m_pats=patterns,m_grhss=GRHSs {grhssLocalBinds=EmptyLocalBinds _,grhssGRHSs=arms}})
      | [input] <- unLoc patterns
      , [L _ (GRHS _ [L _ (BodyStmt _ control _ _)] encode),L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] raw)] <- NonEmpty.toList arms
      , HsLet _ bindings result <- stripExpression (unLoc encode) = do
          c <- pageVariable input
          let code = baseTerm "ord" [c]
          expectRead "control range" control (comparisonTerm "<" [code,Decimal "32"])
          expectRead "ordinary scalar" fallback (baseTerm "otherwise" [])
          expectRead "literal scalar" raw (ReadList [c])
          helpers <- parserBindings bindings
          case helpers of
            [(digits,[],hex)] -> do
              expectRead "lowercase hexadecimal" hex (Primitive "GHC.Internal.Numeric.showHex" [code,Message ""])
              let count = numberTerm "-" [Decimal "4",pageLength (variable digits)]
                  zeros = Primitive "GHC.Internal.List.replicate" [count,ReadChar '0']
              expectRead "four hexadecimal digits" result
                (baseTerm "++" [Message "\\u",baseTerm "++" [zeros,variable digits]])
            _ -> Left "missing hexadecimal digits"
    general _ = Left "unexpected control escape guards"

-- | Follow the exact constructor and each field of the successful paragraph response.
paragraphOutput :: HsGroup GhcRn -> Either String ()
paragraphOutput group = do
  (_,units) <- functionBodyNamed group "Protocol.unitJson" 0
  let lower = Primitive "GHC.Internal.Num.negate" [Decimal "2147483648"]
      bound = baseTerm "." [Primitive "GHC.Internal.Classes.max" [lower],
                            Primitive "GHC.Internal.Classes.min" [Decimal "2147483647"]]
  expectRead "coordinate limits" units (baseTerm "." [protocolTerm "Number" [],bound])
  size <- replyEquation group "sizeJson" "Size" 1
  case size of
    ([width,height],body) -> expectRead "output size" body (replyObject
      [("inline",unit width),("block",unit height)])
    _ -> Left "expected an output size"
  labels "frameJson" [("FullEm","full-em"),("Proportional","proportional"),("HalfEm","half-em")]
  labels "writingJson" [("HorizontalTb","horizontal-tb"),("VerticalRl","vertical-rl")]
  labels "transformJson" [("Identity","identity"),("RotateClockwise","rotate-clockwise"),
                          ("TateChuYokoTransform","tate-chu-yoko")]
  origin 0 "ClusterOrigin" "cluster"
  origin 1 "ConstructOrigin" "construct"
  record "placementJson" $ \get ->
    [("origin",emit "originJson" (get "placementOrigin"))] ++ dimensions get "placement" ++
    [("frame",emit "frameJson" (get "placementFrame"))] ++ axes get "placement"
  record "attachmentJson" $ \get ->
    let symbol = baseTerm "." [protocolTerm "StringValue" [],SingletonSection]
    in [("construct",index (get "attachmentConstruct"))] ++ dimensions get "attachment" ++
       axes get "attachment" ++ [("symbol",nullable symbol (get "attachmentSymbol"))]
  record "trimJson" $ \get ->
    let side = BranchLabels (get "trimSide") [("Model.Before","before"),("Model.After","after")]
    in [("cluster",index (get "trimCluster")),("amount",unit (get "trimAmount")),
        ("side",string side),("rule",text (get "trimRule"))]
  record "lineJson" $ \get ->
    [("range",emit "rangeJson" (get "lineRange")),("inline_origin",unit (get "lineInlineOrigin")),
     ("block_origin",unit (get "lineBlockOrigin")),("inline_extent",unit (get "lineInlineExtent")),
     ("block_extent",unit (get "lineBlockExtent")),("clusters",many "placementJson" (get "lineClusters")),
     ("attachments",many "attachmentJson" (get "lineAttachments")),("trims",many "trimJson" (get "lineTrims"))]
  record "diagnosticJson" $ \get ->
    let severity = BranchLabels (get "diagnosticSeverity")
          [("Model.Info","info"),("Model.Warning","warning"),("Model.Error","error")]
    in [("code",text (get "diagnosticCode")),("severity",string severity),
        ("range",nullable (protocolTerm "rangeJson" []) (get "diagnosticRange")),("jlreq",text (get "diagnosticJlreq"))]
  response <- outputEquation group "responseJson" "Layout" 2 1
  case response of
    ([rows,notes],body) -> expectRead "paragraph layout" body (replyObject
      [("lines",many "lineJson" rows),("diagnostics",many "diagnosticJson" notes)])
    _ -> Left "expected lines and diagnostics"
  where
    emit name x = protocolTerm name [x]
    unit = emit "unitJson"
    index = emit "indexJson"
    string = emit "StringValue"
    text x = string (Primitive "Data.Text.Show.unpack" [x])
    nullable f x = Primitive "GHC.Internal.Data.Maybe.maybe" [protocolTerm "Null" [],f,x]
    many name xs = emit "Array" (baseTerm "map" [protocolTerm name [],xs])
    dimensions get key = [("range",emit "rangeJson" (get (key ++ "Range"))),
      ("inline",unit (get (key ++ "Inline"))),("block",unit (get (key ++ "Block"))),
      ("advance",unit (get (key ++ "Advance"))),("size",emit "sizeJson" (get (key ++ "Size")))]
    axes get key = [("writing_mode",emit "writingJson" (get (key ++ "WritingMode"))),
                    ("transform",emit "transformJson" (get (key ++ "Transform")))]
    record key fields = do
      (args,body) <- functionBodyNamed group ("Protocol." ++ key) 1
      case args of
        [arg] -> expectRead key body (replyObject (fields (\name -> modelTerm name [variable arg])))
        _ -> Left ("unexpected record input in " ++ key)
    origin position tag key = do
      choice <- outputEquation group "originJson" tag 2 position
      case choice of
        ([value],body) -> expectRead "placement origin" body (replyObject [(key,index value)])
        _ -> Left "missing placement origin"
    labels key choices = forM_ (zip [0..] choices) $ \(position,(tag,value)) -> do
      (items,body) <- outputEquation group key tag (length choices) position
      unless (null items) (Left "unexpected output tag argument")
      expectRead key body (string (Message value))

-- | Both the constructor and its literal must be resolved for every local label.
outputLabel :: LMatch GhcRn (LHsExpr GhcRn) -> Either String (String,String)
outputLabel (L _ Match {m_pats=pats,m_grhss=rhs})
  | [L _ ConPat {pat_con=name,pat_args=PrefixCon []}] <- unLoc pats = do
      value <- unguarded rhs
      case textLiteral value of
        Just label -> pure (qualified (unWithUserRdr (unLoc name)),label)
        _ -> Left "expected a literal output label"
outputLabel _ = Left "expected a nullary output tag"

-- | Read the four named fields and the protocol for a standalone paragraph.
replyEnvelope :: HsGroup GhcRn -> Either String ()
replyEnvelope group = do
  compactWriter group
  paragraphOutput group
  (args,body) <- functionBodyNamed group "Protocol.encodeEnvelope" 3
  let string x = protocolTerm "StringValue" [x]
  case args of
    [version,identifier,response] -> do
      let fields = [("protocol",string (variable version)),("spec",string (Message "jlreq-2020-08-11+unicode-17.0.0")),
                    ("id",string (variable identifier)),("response",variable response)]
      expectRead "response envelope" body (protocolTerm "render" [replyObject fields])
    _ -> Left "expected three envelope inputs"
  (params,answer) <- functionBodyNamed group "Protocol.encodeResponse" 2
  case params of
    [identifier,response] -> expectRead "paragraph response" answer
      (protocolTerm "encodeEnvelope" [Message "jlreq.conformance.paragraph/1",variable identifier,
                                      protocolTerm "responseJson" [variable response]])
    _ -> Left "expected a response and its identifier"
  (_,index) <- functionBodyNamed group "Protocol.indexJson" 0
  expectRead "byte index" index (baseTerm "." [protocolTerm "Number" [],Primitive "GHC.Internal.Real.toInteger" []])
  range <- replyEquation group "rangeJson" "Range" 1
  encodeRange range
  alternatives <- replyEquation group "responseJson" "Refusal" 2
  case alternatives of
    ([reason,offset],response) -> do
      let code = string reason
          content = replyObject [("code",code),("range",protocolTerm "rangeJson" [offset])]
      expectRead "refusal body" response (replyObject [("refusal",content)])
    _ -> Left "expected one refused range"
  where
    encodeRange ([start,end],body) = expectRead "refusal endpoints" body
      (protocolTerm "Array" [ReadList [protocolTerm "indexJson" [start],protocolTerm "indexJson" [end]]])
    encodeRange _ = Left "expected both refusal endpoints"

replyObject :: [(String,ReadTerm)] -> ReadTerm
replyObject fields = protocolTerm "Object" [ReadList [ReadPair (Message key) value | (key,value) <- fields]]

-- | The first equation must handle the expected constructor without a guard or a prior alternative.
replyEquation :: HsGroup GhcRn -> String -> String -> Int -> Either String ([ReadTerm],LHsExpr GhcRn)
replyEquation group key tag count = outputEquation group key tag count 0

outputEquation :: HsGroup GhcRn -> String -> String -> Int -> Int -> Either String ([ReadTerm],LHsExpr GhcRn)
outputEquation group key tag count position =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol." ++ key] of
    [matches]
      | length matches == count, L _ Match {m_pats=pats,m_grhss=rhs}:_ <- drop position matches
      , [pat] <- unLoc pats -> do
          fields <- modelPattern tag pat
          (,) <$> traverse pageVariable fields <*> unguarded rhs
    _ -> Left ("unexpected equations for " ++ key)

-- | Read one local equation by its renamed identity, including the guards and any nested bindings.
searchLocal :: HsGroup GhcRn -> Name -> Either String ([LPat GhcRn],GRHSs GhcRn (LHsExpr GhcRn))
searchLocal group key =
  case [unLoc ms | FunBind {fun_id=name,fun_matches=MG _ ms} <- renamedBindings group, unLoc name == key] of
    [[L _ Match {m_pats=patterns,m_grhss=rhs}]] -> pure (unLoc patterns,rhs)
    _ -> Left ("expected a single equation for " ++ occurrence key)

lineTerm :: String -> [ReadTerm] -> ReadTerm
lineTerm key = Primitive ("Core." ++ key)

-- | The sorted map is allowed to have arbitrary earlier keys, but its final insertion must be mandatory.
candidateOrder :: HsGroup GhcRn -> Either String ()
candidateOrder group = do
  let entry = "Core.choices"
      local = namedOuter group entry
  (args,body,_) <- scopedEquation group entry
  records <- local "candidates"
  permit <- local "permitted"
  convert <- local "makeCandidate"
  positions <- local "positions"
  stop <- local "end"
  case args of
    [request,_] -> bindingBody group stop >>= \value ->
      expectRead "choice endpoint" value (Primitive "Spacing.sourceEnd" [variable request])
    _ -> Left "unexpected candidate inputs"
  expectRead "permitted candidates" body (Primitive "GHC.Internal.List.filter" [variable permit,variable records])
  values <- bindingBody group positions
  case applicationView (unLoc values) of
    Just (insert,[key,kind,_]) | qualified insert == "Data.Map.Strict.Internal.insert" -> do
      expectRead "mandatory endpoint" key (variable stop)
      expectRead "mandatory insertion" kind (modelTerm "Mandatory" [])
    _ -> Left "missing mandatory insertion"
  let origin = lineTerm "Candidate" [Decimal "0",modelTerm "Mandatory" [],readBoolean False]
      ordered = Primitive "Data.Map.Internal.toAscList" [variable positions]
  bindingBody group records >>= \value -> expectRead "candidate order" value
    (Primitive "GHC.Internal.Types.:" [origin,baseTerm "map" [variable convert,ordered]])
  (params,conversion) <- searchLocal group convert
  make <- unguarded conversion
  case (params,applicationView (unLoc make)) of
    ([L _ (TuplePat _ [key,kind] Boxed)],Just (constructor,[offset,tag,_]))
      | qualified constructor == "Core.Candidate" -> do
        pageVariable key >>= expectRead "ordered byte offset" offset
        pageVariable kind >>= expectRead "ordered break kind" tag
    _ -> Left "changed ordered candidate"
  (filters,conditions) <- searchLocal group permit
  case (filters,NonEmpty.toList (grhssGRHSs conditions)) of
    ([input],[L _ (GRHS _ [L _ (BodyStmt _ test _ _)] result),L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] edge)])
      | refers "GHC.Internal.Base.otherwise" fallback, [request,atoms] <- args -> do
          item <- pageVariable input
          let required = comparisonTerm "==" [lineTerm "candidateKind" [item],modelTerm "Mandatory" []]
          expectRead "mandatory filter" test (comparisonTerm "||" [required,lineTerm "candidateTab" [item]])
          expectRead "mandatory decision" result (readBoolean True)
          st <- local "st"
          bindingBody group st >>= \value -> expectRead "break style" value (modelTerm "requestStyle" [variable request])
          let section = ReadSection (lineTerm "candidateOffset" [item])
              neighborAt key = Primitive "GHC.Internal.Data.Foldable.find" [baseTerm "." [section,
                baseTerm "." [modelTerm key [],workTerm "atomRange" []]],variable atoms]
          sides <- envelopeCase (ReadPair (neighborAt "rangeEnd") (neighborAt "rangeStart")) edge
          case sides of
            [(L _ (TuplePat _ [left,right] Boxed),yes),(L _ WildPat {},no)] -> do
              a <- constructorField "GHC.Internal.Maybe.Just" left >>= pageVariable
              b <- constructorField "GHC.Internal.Maybe.Just" right >>= pageVariable
              unguarded yes >>= \e -> expectRead "ordinary line edge" e (workTerm "breakLegal" [variable st,a,b])
              unguarded no >>= \e -> expectRead "missing neighbor" e (readBoolean False)
            _ -> Left "unexpected candidate neighbors"
    _ -> Left "missing mandatory filter"

-- | Common prohibitions still apply when a math symbol or operator has no cell in Table 2.
mathBreakChecks :: HsGroup GhcRn -> Either String ()
mathBreakChecks group = do
  let key = "Normalize.breakLegal"
  args <- functionArguments group key
  case (args,[unLoc ms | (name,MG _ ms) <- functions group,qualified name == key]) of
    ([_,left,right],[[L _ Match {m_grhss=guards}]])
      | L _ (GRHS _ [L _ (BodyStmt _ prohibited _ _)] no)
          : L _ (GRHS _ [L _ (BodyStmt _ mathTokens _ _)] yes) : _ <- NonEmpty.toList (grhssGRHSs guards) -> do
          let inspect = workValue group (grhssLocalBinds guards)
              member x ns = Primitive "GHC.Internal.Data.Foldable.elem" [x,ReadList (map Decimal ns)]
          a <- inspect "ca" (workTerm "atomClass" [variable left])
          b <- inspect "cb" (workTerm "atomClass" [variable right])
          let eitherSide xs ys = comparisonTerm "||" [member a xs,member b ys]
          expectRead "common line prohibitions" prohibited (eitherSide ["1","28"] ["2","6","7","29"])
          expectRead "prohibited line edge" no (readBoolean False)
          expectRead "math token classes" mathTokens (eitherSide ["17","18"] ["17","18"])
          expectRead "math token edge" yes (readBoolean True)
    _ -> Left "unexpected break guards"

-- | The counters must retain arbitrary precision in their declared constructor order.
checkWorkType :: HsGroup GhcRn -> Ghc ()
checkWorkType group = do
  name <- declaredType group "Normalize.SearchWork"
  found <- lookupName name
  let selectors = ["workUsed","rawStarts","activeStarts","spanTotal","tabStarts","tabSpanTotal"]
  case found of
    Just (ATyCon ty) | [ctor] <- tyConDataCons ty
      , qualified (getName ctor) == "Normalize.SearchWork"
      , map (qualified . flSelector) (dataConFieldLabels ctor) == map ("Normalize." ++) selectors
      , length (dataConOrigArgTys ctor) == length selectors
      , all ((`eqType` integerTy) . scaledThing) (dataConOrigArgTys ctor) -> pure ()
    _ -> liftIO (fail "reader: incorrect search counters")
  slot <- check "SearchSlot" ["slotOffset","slotWidth","slotReachable","slotCost"]
    [intTy,integerTy,boolTy,integerTy]
  _ <- check "RegularWork"
    ["regularUsed","regularRaw","regularMinimum","partitionMinimum","previousTerminator","regularSlots"]
    [integerTy,integerTy,integerTy,integerTy,boolTy,mkListTy slot]
  pure ()
  where
    check label fields expected = do
      let target = "Normalize." ++ label
      tyName <- declaredType group target
      info <- lookupName tyName
      case info of
        Just (ATyCon ty) | [ctor] <- tyConDataCons ty
          , qualified (getName ctor) == target
          , map (qualified . flSelector) (dataConFieldLabels ctor) == map ("Normalize." ++) fields
          , length (dataConOrigArgTys ctor) == length expected
          , and (zipWith eqType (map scaledThing (dataConOrigArgTys ctor)) expected) -> pure (mkTyConTy ty)
        _ -> liftIO (fail ("reader: incorrect search fields in " ++ label))

workTerm :: String -> [ReadTerm] -> ReadTerm
workTerm name = Primitive ("Normalize." ++ name)

-- | Match a value to its local declaration and retain the renamed identifier.
workValue :: HsGroup GhcRn -> HsLocalBinds GhcRn -> String -> ReadTerm -> Either String ReadTerm
workValue group local key expected = do
  binder <- searchName local key
  bindingBody group binder >>= \value -> expectRead ("search work " ++ key) value expected
  pure (variable binder)

-- | An admitted end charges raw starts, both span sums and the extra tab inspection.
chargeChecks :: HsGroup GhcRn -> Either String ()
chargeChecks group = do
  (params,initial) <- functionBodyNamed group "Normalize.startPartition" 1
  let zero = Decimal "0"
      one = Decimal "1"
      stats = workTerm "SearchWork"
  case params of
    [spent] -> expectRead "mandatory partition" initial (stats [variable spent,zero,one,zero,zero,zero])
    _ -> Left "missing partition cost"
  (args,body,local) <- scopedEquation group "Normalize.chargeCluster"
  case map variable args of
    [constructs,declared,admitted,forced,tab,work] -> do
      let check = workValue group local
          field key = workTerm key [work]
          before = field "activeStarts"
          total = field "workUsed"
          starts = field "rawStarts"
          extra = numberTerm "*" [before,constructs]
      raw <- check "raw" (Branch (comparisonTerm "||" [admitted,declared]) (pagePlus starts one) starts)
      spanSum <- check "spans" (pagePlus (field "spanTotal") before)
      tagged <- check "tagged" (Branch tab before (field "tabStarts"))
      tabSpans <- check "tabSpans" (Branch tab spanSum (pagePlus (field "tabSpanTotal") tagged))
      active <- check "active" (Branch admitted (pagePlus before one) before)
      charge <- check "charge" (foldl pagePlus raw [spanSum,extra,tabSpans,tagged])
      used <- check "used" (Branch admitted (pagePlus total charge) total)
      expectRead "work after a cluster" body (Branch forced (workTerm "startPartition" [used])
        (stats [used,raw,active,spanSum,tagged,tabSpans]))
    _ -> Left "incorrect cluster work inputs"

-- | Only strict interiors of furiwake disappear from the list of raw starts.
workInterior :: HsGroup GhcRn -> Name -> Either String ()
workInterior group key = do
  bindings <- outerBindings group "Normalize.paragraphSearchWork"
  case [unLoc ms | FunBind {fun_id=name,fun_matches=MG _ ms} <- bindings,unLoc name == key] of
    [[L _ Match {m_pats=first,m_grhss=yes},L _ Match {m_pats=second,m_grhss=no}]]
      | [point,tag] <- unLoc first,[L _ WildPat {},L _ WildPat {}] <- unLoc second -> do
          fields <- modelPattern "Furiwake" tag
          case fields of
            [spanPat,L _ WildPat {},L _ WildPat {}] -> do
              offset <- pageVariable point
              area <- pageVariable spanPat
              unguarded yes >>= \e -> expectRead "furiwake subline" e (workTerm "inside" [offset,area])
              unguarded no >>= \e -> expectRead "ordinary start" e (readBoolean False)
            _ -> Left "unexpected furiwake fields"
    _ -> Left "missing furiwake interior checks"

-- | Read the overrun projection and the strict stopping test on the updated minimum.
inspectionChecks :: HsGroup GhcRn -> Either String ()
inspectionChecks group = do
  (args,body,local) <- scopedEquation group "Normalize.inspectSlot"
  case args of
    [width,line,finish,minimumWidth,record,rest,prior] -> do
      let check = workValue group local
          zero = Decimal "0"
          one = Decimal "1"
          slot = variable record
          field name = workTerm name [slot]
          best = variable prior
          reachable = field "slotReachable"
          positive x = comparisonTerm "max" [zero,x]
          reduce x = numberTerm "-" [x,variable line]
          cap x = Primitive "Arithmetic.costBound" [x]
          measured = Bound width [field "slotOffset",variable finish]
      bound <- check "bound" (cap (positive (reduce (numberTerm "-" [variable minimumWidth,field "slotWidth"]))))
      overrun <- check "overrun" (positive (reduce measured))
      total <- check "total" (cap (pagePlus (field "slotCost") overrun))
      let price = pageBoth reachable (comparisonTerm ">" [best,zero])
      next <- check "next" (Branch price (comparisonTerm "min" [best,total]) best)
      later <- check "later" (Bound rest [next])
      let stop = pageBoth reachable (comparisonTerm "<" [next,bound])
          count = pagePlus one (Primitive "GHC.Internal.Data.Tuple.fst" [later])
          value = Branch (pageEq next zero) zero (Primitive "GHC.Internal.Data.Tuple.snd" [later])
      expectRead "inspection threshold" body (Branch stop (ReadPair one next) (ReadPair count value))
    _ -> Left "incorrect slot inputs"

-- | Check the raw predecessor list, including its reset and the width before the last cluster.
regularWorkChecks :: HsGroup GhcRn -> Either String ()
regularWorkChecks group = do
  inspectionChecks group
  (_,initial) <- functionBodyNamed group "Normalize.regularStart" 0
  let zero = Decimal "0"
      work = workTerm "RegularWork"
      start = workTerm "SearchSlot" [zero,zero,readBoolean True,zero]
  expectRead "initial regular search" initial (work [zero,zero,zero,zero,readBoolean False,ReadList [start]])
  (args,body,local) <- scopedEquation group "Normalize.chargeRegular"
  case map variable args of
    [width,available,stated,permitted,prior,atom] -> do
      let check = workValue group local
          field name = workTerm name [prior]
          oldSlots = field "regularSlots"
          both = pageBoth
          eitherOf a b = comparisonTerm "||" [a,b]
          belongs key = pageEq (workTerm "atomClass" [atom]) (Decimal key)
      end <- check "end" (modelTerm "rangeEnd" [workTerm "atomRange" [atom]])
      admitted <- check "admitted" (Primitive "Data.Set.Internal.member" [end,permitted])
      let kind = Primitive "Data.Map.Internal.lookup" [end,stated]
          must = Primitive "GHC.Internal.Maybe.Just" [modelTerm "Mandatory" []]
      forced <- check "forced" (both admitted (pageEq kind must))
      candidate <- check "candidate" (eitherOf admitted (Primitive "Data.Map.Internal.member" [end,stated]))
      raw <- check "raw" (Branch candidate (pagePlus (field "regularRaw") (Decimal "1")) (field "regularRaw"))
      let sentence = pageEq (workTerm "atomRole" [atom]) (modelTerm "SentenceTerminator" [])
      terminator <- check "terminator" (both (belongs "4") sentence)
      carried <- check "carried" (both (belongs "14") (field "previousTerminator"))
      own <- check "own" (Branch (eitherOf (workTerm "isWordSpace" [atom]) carried) zero (workTerm "atomOwn" [atom]))
      before <- check "before" (field "regularMinimum")
      through <- check "through" (pagePlus before own)
      base <- check "base" (field "partitionMinimum")
      let step = workTerm "inspectSlot" [width,available,end,before]
          lastSlot = ReadLambda 1 (ReadPair zero (readParameter 0))
          ceilingCost = Primitive "Arithmetic.costBound" [Decimal "9223372036854775807"]
      result <- check "result" (Primitive "GHC.Internal.Data.Foldable.foldr" [step,lastSlot,oldSlots,ceilingCost])
      let fits = comparisonTerm "<=" [numberTerm "-" [before,base],available]
          count = Primitive "GHC.Internal.Data.Tuple.fst" [result]
          cost = Primitive "GHC.Internal.Data.Tuple.snd" [result]
          paid = field "regularUsed"
      charge <- check "charge" (Branch fits raw count)
      used <- check "used" (Branch admitted (pagePlus paid charge) paid)
      slot <- check "slot" (workTerm "SearchSlot" [end,through,admitted,cost])
      let added = Primitive (qualified (getName consDataCon)) [slot,oldSlots]
      slots <- check "slots" (Branch candidate added oldSlots)
      expectRead "regular partition" body (Branch forced
        (work [used,zero,through,through,terminator,ReadList [slot]])
        (work [used,raw,through,base,terminator,slots]))
    _ -> Left "incorrect regular work inputs"

-- | Check the strict left fold and its input maps against the normalized source.
workChecks :: HsGroup GhcRn -> Either String ()
workChecks group = do
  chargeChecks group
  mathBreakChecks group
  regularWorkChecks group
  (args,body,local) <- scopedEquation group "Normalize.paragraphSearchWork"
  case map variable args of
    [request,atoms,ends,width] -> do
      let get = workValue group local
          each = Primitive "GHC.Internal.Data.Foldable.any"
          lineTab = workTerm "lineTabAtom"
          pair = ReadLambda 1 (ReadPair (modelTerm "breakOffset" [readParameter 0]) (modelTerm "breakKind" [readParameter 0]))
      structures <- get "structures" (modelTerm "requestConstructs" [request])
      count <- get "count" (Primitive "GHC.Internal.Real.toInteger" [pageLength structures])
      permitted <- get "permitted" (Primitive "Data.Set.Internal.fromList" [ends])
      declared <- get "declared" (Primitive "Data.Map.Strict.Internal.fromList"
        [baseTerm "map" [pair,modelTerm "requestBreaks" [request]]])
      internal <- searchName local "internal"
      workInterior group internal
      visit <- searchName local "visit"
      let initial = workTerm "startPartition" [Decimal "0"]
          ordinary = pageBoth (pageNull structures) (pageNot (each [lineTab [request],atoms]))
          accumulated = Primitive "GHC.Internal.Data.Foldable.foldl'" [variable visit,initial,atoms]
          regularStep = workTerm "chargeRegular" [width,modelTerm "requestLineExtent" [request],declared,permitted]
          folded = Primitive "GHC.Internal.Data.Foldable.foldl'" [regularStep,workTerm "regularStart" [],atoms]
      expectRead "paragraph work" body (Branch ordinary (workTerm "regularUsed" [folded]) (workTerm "workUsed" [accumulated]))
      (params,rhs) <- searchLocal group visit
      let check = workValue group (grhssLocalBinds rhs)
      case params of
        [prior,cluster] -> do
          work <- pageVariable prior
          atom <- pageVariable cluster
          offset <- check "offset" (modelTerm "rangeEnd" [workTerm "atomRange" [atom]])
          admitted <- check "admitted" (Primitive "Data.Set.Internal.member" [offset,permitted])
          let kind = Primitive "Data.Map.Internal.lookup" [offset,declared]
              mandatory = Primitive "GHC.Internal.Maybe.Just" [modelTerm "Mandatory" []]
          forced <- check "forced" (pageBoth (pageEq kind mandatory) admitted)
          stated <- check "stated" (pageBoth (Primitive "Data.Map.Internal.member" [offset,declared])
            (pageNot (each [Bound internal [offset],structures])))
          step <- directResult rhs
          expectRead "charge cluster inputs" step (workTerm "chargeCluster"
            [count,stated,admitted,forced,lineTab [request,atom],work])
        _ -> Left "incorrect work accumulator"
    _ -> Left "incorrect work inputs"

-- | Follow the validated request into the exact candidate producer.
searchChecks :: HsGroup GhcRn -> Either String ()
searchChecks group = do
  candidateOrder group
  let entry = "Core.layoutValidated"
  args <- functionArguments group entry
  atoms <- namedOuter group entry "atoms"
  records <- namedOuter group entry "candidates"
  stop <- namedOuter group entry "end"
  case args of
    [request] -> do
      bindingBody group atoms >>= \value ->
        expectRead "refusal atoms" value (Primitive "Normalize.normalize" [variable request])
      bindingBody group records >>= \value ->
        expectRead "visited candidates" value (lineTerm "choices" [variable request,variable atoms])
      bindingBody group stop >>= \value ->
        expectRead "search endpoint" value (Primitive "Spacing.sourceEnd" [variable request])
      searchFold group request atoms records stop
    _ -> Left "unexpected layout arguments"

-- | Match the search table, its initial entry and both outcomes of the final lookup.
searchFold :: HsGroup GhcRn -> Name -> Name -> Name -> Name -> Either String ()
searchFold group request atoms records stop = do
  search <- namedOuter group "Core.layoutValidated" "search"
  searchCalls group search (variable request) (variable atoms)
  (params,body) <- searchLocal group search
  widow <- case params of
    [input] -> pageVariable input
    _ -> Left "missing widow parameter"
  let local = grhssLocalBinds body
  visit <- searchName local "visit"
  let empty = lineTerm "Kept" [Decimal "0",Decimal "0",emptyListTerm]
      initial = Primitive "Data.Map.Strict.Internal.singleton" [Decimal "0",empty]
      endpoints = Primitive "GHC.Internal.List.drop" [Decimal "1",variable records]
      table = Primitive "GHC.Internal.Data.Foldable.foldl" [variable visit,initial,endpoints]
  dispatch <- directResult body
  arms <- envelopeCase (Primitive "Data.Map.Internal.lookup" [variable stop,table]) dispatch
  case arms of
    [(success,ok),(L _ ConPat {pat_con=ctor,pat_args=PrefixCon []},bad)]
      | qualified (unWithUserRdr (unLoc ctor)) == "GHC.Internal.Maybe.Nothing" -> do
        answer <- constructorField "GHC.Internal.Maybe.Just" success >>= pageVariable
        unguarded ok >>= \value ->
          expectRead "complete line search" value (Primitive "GHC.Internal.Data.Either.Right" [answer])
        let failure = modelTerm "EngineError" [Message "no admissible arrangement"]
        unguarded bad >>= \value ->
          expectRead "missing endpoint" value (Primitive "GHC.Internal.Data.Either.Left" [failure])
    _ -> Left "changed line search outcomes"
  searchVisit group (variable request) (variable atoms) (variable records) widow visit

searchName :: HsLocalBinds GhcRn -> String -> Either String Name
searchName (HsValBinds _ (XValBindsLR (NValBinds binds _))) key =
  case [unLoc name | (NonRecursive,values) <- binds, L _ FunBind {fun_id=name} <- values, occurrence (unLoc name) == key] of
    [keyName] -> pure keyName
    _ -> Left ("missing local search function " ++ key)
searchName _ _ = Left "missing search bindings"

-- | A visit may skip insertion only if the ordered predecessor list is empty.
searchVisit :: HsGroup GhcRn -> ReadTerm -> ReadTerm -> ReadTerm -> ReadTerm -> Name -> Either String ()
searchVisit group request atoms records widow visit = do
  (params,body) <- searchLocal group visit
  let local = grhssLocalBinds body
  (stop,noArgs,endpoint) <- documentHelper local "e"
  (previous,noParams,edges) <- documentHelper local "contenders"
  case (params,noArgs,noParams,NonEmpty.toList (grhssGRHSs body)) of
    ([before,current],[],[],[L _ (GRHS _ [L _ (BodyStmt _ missing _ _)] skip),
                             L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] winner)])
      | refers "GHC.Internal.Base.otherwise" fallback -> do
        kept <- pageVariable before
        item <- pageVariable current
        expectRead "visited offset" endpoint (lineTerm "candidateOffset" [item])
        expectRead "empty predecessor test" missing (pageNull (variable previous))
        expectRead "empty predecessor result" skip kept
        searchEdges (request,atoms,widow) (kept,records,item,variable stop) edges
        searchWinner (variable stop) kept (variable previous) winner
    _ -> Left "changed search step"

-- | The ordering key is accumulated overrun, badness and then the byte offset of the earlier break.
searchWinner :: ReadTerm -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
searchWinner stop kept earlier result = case stripExpression (unLoc result) of
  HsLet _ (HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive,[binding])] []))) answer
    | L _ PatBind {pat_lhs=L _ (TuplePat _ [L _ WildPat {},L _ WildPat {},L _ WildPat {},lastField] Boxed),
                   pat_rhs=value} <- binding -> do
        best <- pageVariable lastField
        expectRead "new search entry" answer (Primitive "Data.Map.Strict.Internal.insert" [stop,best,kept])
        selection <- unguarded value
        case applicationView (unLoc selection) of
          Just (choose,[order,items]) | qualified choose == "GHC.Internal.Data.Foldable.minimumBy"
            , Just (compareKey,[key]) <- applicationView (unLoc order)
            , qualified compareKey == "GHC.Internal.Data.Ord.comparing"
            , HsLam _ LamSingle (MG _ alternatives) <- stripExpression (unLoc key)
            , [L _ Match {m_pats=parameters,m_grhss=rhs}] <- unLoc alternatives
            , [L _ (TuplePat _ [v,r,s,L _ WildPat {}] Boxed)] <- unLoc parameters -> do
                expectRead "line choices" items earlier
                triple <- Triple <$> pageVariable v <*> pageVariable r <*> pageVariable s
                unguarded rhs >>= \expr -> expectRead "line ordering key" expr triple
          _ -> Left "changed line comparison"
  _ -> Left "missing minimum entry"

-- | The line cost stays abstract, with all inputs resolved to their original bindings.
searchEdges :: (ReadTerm,ReadTerm,ReadTerm) -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
searchEdges (request,atoms,widow) (kept,records,item,stop) expression = case stripExpression (unLoc expression) of
  HsDo _ ListComp statements
    | [BindStmt _ (L _ (TuplePat _ [start,entry] Boxed)) table,BodyStmt _ advancing _ _,
       BodyStmt _ free _ _,LastStmt _ result _ _] <- map unLoc (unLoc statements) -> do
        s <- pageVariable start
        prefix <- pageVariable entry
        let lt a b = comparisonTerm "<" [a,b]
            kind c = lineTerm "candidateKind" [c]
            point = ReadParameter 0 []
            offset = lineTerm "candidateOffset" [point]
            forced = comparisonTerm "==" [kind point,modelTerm "Mandatory" []]
            inside = pageBoth forced (pageBoth (lt s offset) (lt offset stop))
            blocked = Primitive "GHC.Internal.Data.Foldable.any" [ReadLambda 1 inside,records]
        expectRead "ordered prefixes" table (Primitive "Data.Map.Internal.toAscList" [kept])
        expectRead "forward line edge" advancing (lt s stop)
        expectRead "mandatory line interior" free (pageNot blocked)
        case stripExpression (unLoc result) of
          HsLet _ local@(HsValBinds _ (XValBindsLR (NValBinds bindings []))) answer
            | [L _ PatBind {pat_lhs=L _ (TuplePat _ [v,r] Boxed),pat_rhs=cost}] <-
                [b | (NonRecursive,values) <- bindings,b@(L _ PatBind {}) <- values] -> do
              let check key expected = do
                    (name,args,body) <- documentHelper local key
                    unless (null args) (Left ("changed line input " ++ key))
                    expectRead key body expected
                    pure (variable name)
                  total key addition = Primitive "Arithmetic.costBound"
                    [numberTerm "+" [lineTerm key [prefix],addition]]
                  extended = baseTerm "++" [lineTerm "keptLines" [prefix],ReadList [ReadPair s stop]]
              segment <- check "selected" (lineTerm "slice" [atoms,s,stop])
              geometry <- check "geometry" (lineTerm "measure" [request,atoms,segment,s,stop,readBoolean False])
              let price = lineTerm "lineCost" [request,atoms,segment,geometry,stop,kind item,widow]
              unguarded cost >>= \value -> expectRead "line cost" value price
              overflow <- pageVariable v >>= check "totalV" . total "keptOverrun"
              badness <- pageVariable r >>= check "totalR" . total "keptBadness"
              let value = lineTerm "Kept" [overflow,badness,extended]
              expectRead "extended line path" answer (RecordTuple [overflow,badness,s,value])
          _ -> Left "missing line score"
  _ -> Left "missing ordered line choices"

-- | Only a short final line can request a second pass, and both calls use the same search.
searchCalls :: HsGroup GhcRn -> Name -> ReadTerm -> ReadTerm -> Either String ()
searchCalls group search request atoms = do
  let key = "Core.layoutValidated"
  count <- namedOuter group key "lastCount"
  lastLineCount group atoms count
  draw <- namedOuter group key "renderLines"
  candidates <- namedOuter group key "candidates"
  work <- namedOuter group key "work"
  refused <- namedOuter group key "exhausted"
  end <- namedOuter group key "end"
  let offsets = baseTerm "map" [lineTerm "candidateOffset" [],variable candidates]
      exceeds units = comparisonTerm ">" [units,Decimal "8000000"]
      source = modelTerm "Range" [Decimal "0",variable end]
      failure = modelTerm "Refusal" [Message "compose.transition-limit",source]
      segment = lineTerm "slice" [atoms,readParameter 0,readParameter 1]
      geometry = lineTerm "measure" [request,atoms,segment,readParameter 0,readParameter 1,readBoolean False]
      width = ReadLambda 2 (lineTerm "measuredWidth" [geometry])
  bindingBody group work >>= \value ->
    expectRead "work for selected candidates" value (workTerm "paragraphSearchWork" [request,atoms,offsets,width])
  bindingBody group refused >>= \value ->
    expectRead "search limit response" value (Primitive "GHC.Internal.Data.Either.Right" [failure])
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == key] of
    [[L _ Match {m_grhss=GRHSs {grhssGRHSs=branches}}]]
      | [L _ (GRHS _ [L _ (BindStmt _ reason test)] refusal),
          L _ (GRHS _ [L _ (BodyStmt _ empty _ _)] blank),
          L _ (GRHS _ [L _ (BodyStmt _ excess _ _)] limit),
          L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] action)] <- NonEmpty.toList branches
      , refers "GHC.Internal.Base.otherwise" fallback -> do
          expectRead "line admission" test (lineTerm "paragraphRefusal" [request,atoms])
          (code,range) <- refusalPair reason
          expectRead "line refusal" refusal (Primitive "GHC.Internal.Data.Either.Right" [modelTerm "Refusal" [code,range]])
          expectRead "empty layout test" empty (pageNull atoms)
          expectRead "empty layout" blank (Primitive "GHC.Internal.Data.Either.Right"
            [modelTerm "Layout" [emptyListTerm,emptyListTerm]])
          expectRead "work for the first search" excess (exceeds (variable work))
          expectRead "first search limit" limit (variable refused)
          steps <- parserSteps action
          case steps of
            [BindStmt _ natural initial,LastStmt _ follow _ _]
              | HsIf _ retryLimit stop proceed <- stripExpression (unLoc follow) -> do
                  first <- pageVariable natural
                  expectRead "ordinary line search" initial (Bound search [readBoolean False])
                  let twice = pagePlus (variable work) (variable work)
                      short = ReadLambda 1 (comparisonTerm "<" [Bound count [first],readParameter 0])
                      needed = Primitive "GHC.Internal.Data.Maybe.maybe"
                        [readBoolean False,short,modelTerm "requestWidowMinimum" [request]]
                  expectRead "widow search cost" retryLimit (pageBoth (exceeds twice) needed)
                  expectRead "widow search limit" stop (variable refused)
                  remaining <- parserSteps proceed
                  case remaining of
                    [BindStmt _ choice retry,LetStmt _ local,LastStmt _ result _ _] -> do
                      chosen <- pageVariable choice
                      retrySearch search count request first retry
                      renderSearch draw chosen local result
                    _ -> Left "unexpected second search sequence"
            _ -> Left "unexpected line search sequence"
    _ -> Left "changed layout guards"

retrySearch :: Name -> Name -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
retrySearch search count request first retry = do
  arms <- envelopeCase (modelTerm "requestWidowMinimum" [request]) retry
  let inject output = baseTerm "pure" [output]
      lineCount item = pageLength (lineTerm "keptLines" [item])
  case arms of
    [(present,condition),(L _ WildPat {},other)]
      | EmptyLocalBinds _ <- grhssLocalBinds condition
      , [L _ (GRHS _ [L _ (BodyStmt _ short _ _)] action)] <- NonEmpty.toList (grhssGRHSs condition) -> do
          limit <- constructorField "GHC.Internal.Maybe.Just" present >>= pageVariable
          expectRead "widow trigger" short (comparisonTerm "<" [Bound count [first],limit])
          unguarded other >>= \value -> expectRead "no widow" value (inject first)
          steps <- parserSteps action
          case steps of
            [BindStmt _ candidate next,LastStmt _ result _ _] -> do
              second <- pageVariable candidate
              expectRead "widow search" next (Bound search [readBoolean True])
              let same = comparisonTerm "==" [lineCount second,lineCount first]
                  enough = comparisonTerm ">=" [Bound count [second],limit]
              expectRead "widow replacement" result (inject (Branch (pageBoth same enough) second first))
            _ -> Left "unexpected widow sequence"
    _ -> Left "changed widow condition"

renderSearch :: Name -> ReadTerm -> HsLocalBinds GhcRn -> LHsExpr GhcRn -> Either String ()
renderSearch draw chosen local@(HsValBinds _ (XValBindsLR (NValBinds groups []))) result
  | [L _ PatBind {pat_lhs=L _ (TuplePat _ [rows,reports] Boxed),pat_rhs=rhs}] <-
      [b | (NonRecursive,values) <- groups,b@(L _ PatBind {}) <- values] = do
      linesOut <- pageVariable rows
      diagnostics <- pageVariable reports
      warning <- searchName local "widow"
      unguarded rhs >>= \value -> expectRead "rendered line path" value
        (Bound draw [lineTerm "keptLines" [chosen]])
      let messages = baseTerm "++" [diagnostics,variable warning]
      expectRead "rendered layout" result (baseTerm "pure" [modelTerm "Layout" [linesOut,messages]])
renderSearch _ _ _ _ = Left "changed layout result"

-- | The last line uses the full half-open interval of the selected path.
lastLineCount :: HsGroup GhcRn -> ReadTerm -> Name -> Either String ()
lastLineCount group atoms count = do
  (params,rhs) <- searchLocal group count
  case params of
    [input] -> do
      kept <- pageVariable input
      let backwards = Primitive "GHC.Internal.List.reverse" [lineTerm "keptLines" [kept]]
      arms <- unguarded rhs >>= envelopeCase backwards
      case arms of
        [(nonempty,number),(empty,zero)] | emptyListPattern empty -> do
          pair <- consPattern nonempty
          case pair of
            (L _ (TuplePat _ [left,right] Boxed),L _ WildPat {}) -> do
              first <- pageVariable left
              stop <- pageVariable right
              unguarded number >>= \value -> expectRead "last line size" value
                (pageLength (lineTerm "slice" [atoms,first,stop]))
              unguarded zero >>= \value -> expectRead "empty last line" value (Decimal "0")
            _ -> Left "different last line endpoints"
        _ -> Left "changed last line alternatives"
    _ -> Left "changed last line parameter"

-- | Both components use the same cost ceiling before lexicographic comparison.
searchCeiling :: HsGroup GhcRn -> Either String ()
searchCeiling costModule = do
  (_,body) <- functionBodyNamed costModule "Arithmetic.costBound" 0
  case applicationView (unLoc body) of
    Just (limit,[value]) | qualified limit == "GHC.Internal.Classes.min"
      , HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral literal} <- stripExpression (unLoc value)
      , unLoc from == fromIntegerName, il_value literal == 4611686018427387903 -> pure ()
    _ -> Left "changed line cost limit"

-- | Read the first guard and the exact comprehension that supplies its ordered offsets.
refusalChecks :: HsGroup GhcRn -> Either String ()
refusalChecks group = do
  let entry = "Core.paragraphRefusal"
  names <- functionArguments group entry
  offsets <- namedOuter group entry "refusals"
  end <- namedOuter group entry "end"
  blocks <- namedOuter group entry "refuses"
  case (names,[unLoc ms | (name,MG _ ms) <- functions group,qualified name == entry]) of
    ([request,atoms],[[L _ Match {m_grhss=GRHSs {grhssGRHSs=branches}}]])
      | [L _ (GRHS _ [L _ (BindStmt _ pat source)] response),
          L _ (GRHS _ [L _ (BodyStmt _ tooManyConstructs _ _)] constructError),
          L _ (GRHS _ [L _ (BodyStmt _ tooManyStops _ _)] stopError),
          L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] success)] <- NonEmpty.toList branches
      , refers "GHC.Internal.Base.otherwise" fallback -> do
          (headPat,tailPat) <- consPattern pat
          case unLoc tailPat of
            WildPat {} -> pure ()
            _ -> Left "a single refused break must suffice"
          point <- pageVariable headPat
          expectRead "refusal guard" source (variable offsets)
          let refusal code range = Primitive "GHC.Internal.Maybe.Just" [ReadPair (Message code) range]
              limitTest field = comparisonTerm ">" [pageLength (modelTerm field [variable request]),Decimal "4096"]
              whole = modelTerm "Range" [Decimal "0",variable end]
          expectRead "refused range" response (refusal "input.break-inside-construct" (modelTerm "Range" [point,point]))
          bindingBody group end >>= \value ->
            expectRead "refusal endpoint" value (Primitive "Spacing.sourceEnd" [variable request])
          expectRead "construct count" tooManyConstructs (limitTest "requestConstructs")
          expectRead "construct limit" constructError (refusal "compose.construct-limit" whole)
          expectRead "tab stop count" tooManyStops (limitTest "requestTabStops")
          expectRead "tab stop limit" stopError (refusal "compose.tab-stop-limit" whole)
          expectRead "accepted paragraph" success (Primitive "GHC.Internal.Maybe.Nothing" [])
          refusalCases group blocks atoms
          bindingBody group offsets >>= refusalOffsets request blocks
    _ -> Left "missing first break refusal"

-- | A furiwake split controls sublines and never produces an indivisibility refusal.
refusalCases :: HsGroup GhcRn -> Name -> Name -> Either String ()
refusalCases group blocks atoms = do
  bindings <- outerBindings group "Core.paragraphRefusal"
  case [unLoc ms | FunBind {fun_id=name,fun_matches=MG _ ms} <- bindings,unLoc name == blocks] of
    [[L _ Match {m_pats=first,m_grhss=no},L _ Match {m_pats=second,m_grhss=other}]]
      | [tag,L _ WildPat {}] <- unLoc first,[item,at] <- unLoc second -> do
          kinds <- classPattern tag
          unless (kinds == ["Furiwake"]) (Left "unexpected refusal exception")
          unguarded no >>= \body -> expectRead "furiwake refusal" body (readBoolean False)
          one <- pageVariable item
          edge <- pageVariable at
          let allowed = Primitive "Normalize.canSplitConstruct" [variable atoms,one,edge]
          unguarded other >>= \body -> expectRead "indivisible construct" body (pageNot allowed)
    _ -> Left "missing construct refusal cases"

-- | The ordered list retains every blocked break even when several constructs overlap.
refusalOffsets :: Name -> Name -> LHsExpr GhcRn -> Either String ()
refusalOffsets request blocks expression = case applicationView (unLoc expression) of
  Just (order,[key,entries])
    | qualified order == "GHC.Internal.Data.OldList.sortOn"
    , HsDo _ ListComp steps <- stripExpression (unLoc entries)
    , [BindStmt _ br breaks,BodyStmt _ positive _ _,BindStmt _ item items,
        BodyStmt _ inside _ _,BodyStmt _ blocked _ _,LastStmt _ result _ _] <- map unLoc (unLoc steps) -> do
        expectRead "refusal order" key (baseTerm "id" [])
        fields <- modelPattern "Break" br
        case fields of
          [position,L _ WildPat {}] -> do
            point <- pageVariable position
            one <- pageVariable item
            expectRead "refusal opportunities" breaks (modelTerm "requestBreaks" [variable request])
            expectRead "positive offset" positive (comparisonTerm ">" [point,Decimal "0"])
            expectRead "refusal constructs" items (modelTerm "requestConstructs" [variable request])
            expectRead "strict interior" inside (Primitive "Normalize.inside" [point,modelTerm "constructRange" [one]])
            expectRead "blocked opportunity" blocked (Bound blocks [one,point])
            expectRead "refused offset" result point
          _ -> Left "unexpected refusal break pattern"
  _ -> Left "missing refusal order or comprehension"

-- | A tab inside a stacked lane consumes no stop on the parent line.
modelTabChecks :: HsGroup GhcRn -> Either String ()
modelTabChecks group = do
  categories <- classifier group
  let rule name = case name of
        "Warichu" -> "true"
        "Furiwake" -> "true"
        "TateChuYoko" -> "vertical"
        _ -> "false"
  unless (sort categories == sort [key ++ "\t" ++ rule key | key <- constructors])
    (Left "unexpected off-line construct classification")
  (args,body,local) <- scopedEquation group "Model.offLineAt"
  (holds,params,test) <- documentHelper local "holds"
  case (args,params,stripExpression (unLoc test)) of
    ([request,offset],[item],HsLet _ bindings predicate) -> do
      expectRead "off-line search" body (Primitive "GHC.Internal.Data.Foldable.any"
        [variable holds,modelTerm "requestConstructs" [variable request]])
      (range,empty,projection) <- documentHelper bindings "range"
      unless (null empty) (Left "unexpected range parameters")
      expectRead "off-line range" projection (modelTerm "constructRange" [variable item])
      let edge name = modelTerm name [variable range]
          stacked = modelTerm "offLineConstruct" [modelTerm "requestWritingMode" [variable request],variable item]
      expectRead "off-line membership" predicate (pageBoth (comparisonTerm "<=" [edge "rangeStart",variable offset])
        (pageBoth (comparisonTerm "<" [variable offset,edge "rangeEnd"]) stacked))
    _ -> Left "unexpected off-line membership"

-- | Bind the count of unique positions to the checked adjacent-pair recursion.
positionChecks :: HsGroup GhcRn -> Either String ()
positionChecks group = do
  steps <- adjacent group
  order <- distinct group
  unless (steps == ["adjacentEmpty\ttrue","adjacentSingleton\ttrue",
    "adjacentStep\t(decide (first ≠ second) && productionAdjacent (second :: rest))"] &&
    order == ["distinctPositions\tsorted"]) (Left "unexpected tab position uniqueness test")

-- | The selected offsets belong to whole clusters on the parent line.
tabOffsets :: ReadTerm -> ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
tabOffsets request text source expression = case stripExpression (unLoc expression) of
  HsDo _ ListComp steps
    | [BindStmt _ item clusters,assign,BodyStmt _ sign _ _,BodyStmt _ visible _ _,LastStmt _ result _ _]
        <- map unLoc (unLoc steps) -> do
        entry <- pageVariable item
        expectRead "tab measurements" clusters (modelTerm "shapedClusters" [text])
        (range,args,project) <- pageLocal assign "r"
        unless (null args) (Left "unexpected tab range parameters")
        expectRead "tab cluster range" project (modelTerm "clusterRange" [entry])
        let first = modelTerm "rangeStart" [variable range]
            piece = Primitive "Normalize.preparedSlice" [source,variable range]
        expectRead "tab sign" sign (pageEq piece (Primitive "Data.Text.Show.singleton" [ReadChar '\t']))
        expectRead "tab visibility" visible (pageNot (modelTerm "offLineAt" [request,first]))
        expectRead "tab offset" result first
  _ -> Left "unexpected tab offset selection"

-- | Ignore the initial sentinel and sort only the mandatory offsets.
tabEdges :: ReadTerm -> LHsExpr GhcRn -> Either String ()
tabEdges breaks expression = case stripExpression (unLoc expression) of
  OpApp _ start append rest
    | expressionName append == Just (getName consDataCon)
    , Just (order,[entries]) <- applicationView (unLoc rest)
    , qualified order == "GHC.Internal.Data.OldList.sort"
    , HsDo _ ListComp steps <- stripExpression (unLoc entries)
    , [BindStmt _ point source,BodyStmt _ test _ _,BodyStmt _ positive _ _,LastStmt _ offset _ _]
        <- map unLoc (unLoc steps) -> do
        entry <- pageVariable point
        let value = modelTerm "breakOffset" [entry]
        expectRead "first tab edge" start (Decimal "0")
        expectRead "break list" source breaks
        expectRead "mandatory condition" test (pageEq (modelTerm "breakKind" [entry]) (modelTerm "Mandatory" []))
        expectRead "positive break" positive (comparisonTerm ">" [value,Decimal "0"])
        expectRead "mandatory offset" offset value
  _ -> Left "unexpected mandatory edges"

-- | Check positions before the per-span count, including a last span ending at the source length.
tabChecks :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> [ParserStmt] -> Either String ()
tabChecks local request text steps = case steps of
  [BodyStmt _ valid _ _,BodyStmt _ unique _ _,LastStmt _ enough _ _] -> do
    let field name = modelTerm name [request]
        input = modelTerm "shapedSource" [text]
        binding name = do
          (key,args,value) <- documentHelper local name
          unless (null args) (Left ("unexpected parameters of " ++ name))
          pure (variable key,value)
    (positions,project) <- binding "positions"
    expectRead "tab positions" project (baseTerm "map" [modelTerm "tabPosition" [],field "requestTabStops"])
    let interior = RightOperand "GHC.Internal.Classes.<" (field "requestLineExtent")
    expectRead "interior stops" valid (protocolTerm "ensure" [pageAll interior positions,
      Message "input.tab-stop-outside-line: tab stops must be inside the line extent"])
    expectRead "distinct stops" unique (protocolTerm "ensure" [protocolTerm "distinctPositions" [positions],
      Message "input.duplicate-tab-stop: tab stop positions must be unique"])
    (source,prepare) <- binding "source"
    expectRead "tab text" prepare (Primitive "Normalize.prepareSource" [input])
    (offsets,chosen) <- binding "tabOffsets"
    tabOffsets request text source chosen
    (edges,cuts) <- binding "mandatoryEdges"
    tabEdges (field "requestBreaks") cuts
    (intervals,paired) <- binding "mandatorySpans"
    let chars = Primitive "Data.Text.Show.unpack" [input]
        total = Primitive "GHC.Internal.Data.Foldable.sum" [baseTerm "map" [recordedName "utf8Width",chars]]
        ends = baseTerm "++" [Primitive "GHC.Internal.List.drop" [Decimal "1",edges],ReadList [total]]
    expectRead "mandatory spans" paired (Primitive "GHC.Internal.List.zip" [edges,ends])
    let included = ReadLambda 1 (pageBoth (comparisonTerm "<=" [readParameter 1,readParameter 0])
          (comparisonTerm "<" [readParameter 0,readParameter 2]))
        count = pageLength (Primitive "GHC.Internal.List.filter" [included,offsets])
        fits = ReadPairLambda (comparisonTerm "<=" [count,pageLength positions])
    expectRead "available tab stops" enough (protocolTerm "ensure" [pageAll fits intervals,
      Message "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line"])
  _ -> Left "unexpected tab validation order"

-- | Preserve the order of nesting, boundary, duplicate and subline diagnostics.
breakChecks :: HsLocalBinds GhcRn -> ReadTerm -> ReadTerm -> ReadTerm -> [ParserStmt] -> Either String ()
breakChecks local request text edges steps = case steps of
  BodyStmt _ nested _ _:BodyStmt _ valid _ _:BodyStmt _ unique _ _:BodyStmt _ split _ _:remaining -> do
    let items = modelTerm "requestConstructs" [request]
        breaks = modelTerm "requestBreaks" [request]
        points = baseTerm "map" [modelTerm "breakOffset" [],breaks]
        positive = RightOperand "GHC.Internal.Classes./=" (Decimal "0")
    crossingChecks local items nested
    (name,params,source) <- documentHelper local "offsets"
    unless (null params) (Left "unexpected break parameters")
    expectRead "stated offsets" source (Primitive "GHC.Internal.List.filter" [positive,points])
    let offsets = variable name
        size = noteSet "size" [noteSet "fromList" [offsets]]
    expectRead "break boundaries" valid (protocolTerm "ensure" [pageAll (ReadSection edges) offsets,
      Message "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"])
    expectRead "break uniqueness" unique (protocolTerm "ensure" [comparisonTerm "==" [pageLength offsets,size],
      Message "input.duplicate-break: each byte offset may carry only one break kind"])
    furiwake <- furiwakeChecks local text offsets
    expectRead "subline pass" split (Primitive "GHC.Internal.Data.Foldable.mapM_" [variable furiwake,items])
    tabChecks local request text remaining
  _ -> Left "unexpected break validation order"

-- | All annotations must be accepted before validation of the first base begins.
constructChecks :: HsGroup GhcRn -> Either String ()
constructChecks group = do
  annotationChecks group
  (args,body,local) <- localReader group "validateRequest"
  (text,textArgs,source) <- documentHelper local "text"
  (edges,edgeArgs,positions) <- documentHelper local "edges"
  (check,inputs,validate) <- documentHelper local "validateConstruct"
  base <- baseChecks local (variable text) (variable edges)
  case (args,inputs,readerStatements body,readerStatements validate) of
    ([request],[item],BodyStmt _ measured _ _:BodyStmt _ indent _ _:BodyStmt _ annotations _ _:BodyStmt _ shapes _ _:remaining,
      [definition,BodyStmt _ range _ _,LastStmt _ dispatch _ _])
      | null textArgs && null edgeArgs -> do
        let field name = modelTerm name [variable request]
            walkAll f xs = Primitive "GHC.Internal.Data.Foldable.mapM_" [f,xs]
            constructs = field "requestConstructs"
            small = comparisonTerm "<" [field "requestFirstLineIndent",field "requestLineExtent"]
        expectRead "paragraph text" source (field "requestText")
        expectRead "paragraph edges" positions (protocolTerm "boundaries" [variable text])
        expectRead "paragraph clusters" measured (protocolTerm "validateShaped" [variable text])
        expectRead "paragraph indent" indent (protocolTerm "ensure"
          [small,Message "First-line indent must be smaller than line extent."])
        expectRead "annotation pass" annotations (walkAll (protocolTerm "validateAnnotation" []) constructs)
        expectRead "construct pass" shapes (walkAll (variable check) constructs)
        breakChecks local (variable request) (variable text) (variable edges) remaining
        (interval,params,declared) <- pageLocal definition "r"
        unless (null params) (Left "unexpected construct range parameters")
        expectRead "construct range" declared (modelTerm "constructRange" [variable item])
        expectRead "construct edges" range (protocolTerm "ensure" [wholeSpan (variable interval) (variable edges),
          Message "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"])
        cases <- envelopeCase (variable item) dispatch
        case cases of
          [(pat,ruby),(L _ (WildPat _),other)] -> do
            fields <- modelPattern "Ruby" pat
            case fields of
              [L _ (WildPat _),kind,L _ (WildPat _),runs] -> do
                tag <- pageVariable kind
                items <- pageVariable runs
                unguarded ruby >>= \value -> expectRead "base pass" value (walkAll (Bound base [tag]) items)
                unguarded other >>= \value -> expectRead "non-ruby base" value validationDone
              _ -> Left "unexpected base fields"
          _ -> Left "unexpected base cases"
    _ -> Left "unexpected paragraph validation order"

-- | Keep the ranges and scalar positions separate throughout the zip and both sums.
clusterCoverage :: HsGroup GhcRn -> Either String ()
clusterCoverage group = do
  scalarWidths group
  (args,body) <- functionBodyNamed group "Protocol.validateCoverage" 1
  case (args,readerStatements body) of
    ([input],[LetStmt _ local,BodyStmt _ checked _ _,LastStmt _ complete _ _]) -> do
      helpers <- parserBindings local
      unless (length helpers == 4) (Left "unexpected coverage definitions")
      let get name expected = do
            (binder,params,rhs) <- parserHelper helpers name
            unless (null params) (Left "unexpected coverage parameters")
            expectRead name rhs expected
            pure (variable binder)
          model name operand = Primitive ("Model." ++ name) [operand]
          over f xs = baseTerm "map" [f,xs]
          source = Primitive "Data.Text.Show.unpack" [model "shapedSource" (variable input)]
          widths = over (recordedName "utf8Width") source
          scan = Primitive "GHC.Internal.List.scanl" [numberTerm "+" [],Decimal "0",widths]
          foldTerm name operand = Primitive ("GHC.Internal.Data.Foldable." ++ name) [operand]
          guardTerm test reason = protocolTerm "ensure" [test,Message reason]
      positions <- get "scalarBoundaries" scan
      scalars <- get "scalarEnds" (Primitive "Data.Set.Internal.fromList" [positions])
      covered <- get "ranges" (over (Primitive "Model.clusterRange" []) (model "shapedClusters" (variable input)))
      ends <- get "ends" (Primitive (qualified (getName consDataCon)) [Decimal "0",over (Primitive "Model.rangeEnd" []) covered])
      let start = model "rangeStart" (readParameter 1)
          stop = model "rangeEnd" (readParameter 1)
          boundary = Primitive "Data.Set.Internal.member" [stop,scalars]
          ordered = pageBoth (pageEq (readParameter 0) start) (pageBoth (comparisonTerm "<" [start,stop]) boundary)
          pairs = Primitive "GHC.Internal.List.zipWith" [ReadLambda 2 ordered,ends,covered]
          extent = ReadLambda 1 (numberTerm "-" [model "rangeEnd" (readParameter 0),model "rangeStart" (readParameter 0)])
          lengthCheck = pageEq (foldTerm "sum" (over extent covered)) (foldTerm "sum" widths)
      expectRead "scalar coverage" checked (guardTerm (foldTerm "and" pairs) "Clusters must cover UTF-8 scalars contiguously with nonempty ranges.")
      expectRead "complete coverage" complete (guardTerm lengthCheck "Clusters must cover the entire source.")
    _ -> Left "unexpected cluster traversal"

-- | Follow the first four branches of natural spacing into the shared formula case.
formulaSpacing :: HsGroup GhcRn -> Either String ()
formulaSpacing group = do
  let key = "Spacing.naturalGap"
      spacingFunction name = Primitive ("Spacing." ++ name)
      zero = Decimal "0"
  args <- functionArguments group key
  case (map variable args,[unLoc ms | (name,MG _ ms) <- functions group,qualified name == key]) of
    ([request,left,next],[[L _ Match {m_grhss=guards}]])
      | L _ (GRHS _ [L _ (BodyStmt _ tabs _ _)] tabResult)
        : L _ (GRHS _ [L _ (BindStmt _ peer first),L _ (BodyStmt _ same _ _)] solid)
        : L _ (GRHS _ [L _ (BodyStmt _ vertical _ _)] verticalResult)
        : L _ (GRHS _ [L _ (BindStmt _ pat second),L _ (BodyStmt _ test _ _)] amount)
        : _ <- NonEmpty.toList (grhssGRHSs guards) -> do
          let local = grhssLocalBinds guards
              get = workValue group local
              option = Primitive "GHC.Internal.Data.Maybe.maybe"
              tab args' = workTerm "lineTabAtom" (request:args')
              eitherClass x y = comparisonTerm "||" [x,y]
              equals x n = pageEq x (Decimal n)
              justAtom pattern = constructorField "GHC.Internal.Maybe.Just" pattern >>= pageVariable
          expectRead "line tab pair" tabs (eitherClass (tab [left]) (option [readBoolean False,tab [],next]))
          expectRead "solid tab" tabResult zero
          expectRead "complex neighbor" first next
          other <- justAtom peer
          expectRead "same complex" same (spacingFunction "sameComplex" [left,other])
          expectRead "solid complex" solid zero
          st <- get "st" (modelTerm "requestStyle" [request])
          a <- get "ca" (workTerm "atomClass" [left])
          b <- get "cb" (option [Decimal "31",spacingFunction "trailingClass" [st,a,workTerm "atomClass" []],next])
          ea <- get "ea" (modelTerm "sizeInline" [workTerm "atomSize" [left]])
          eb <- get "eb" (option [ea,baseTerm "." [modelTerm "sizeInline" [],workTerm "atomSize" []],next])
          let parts em n = Primitive "Arithmetic.parts" [em,Decimal n]
              run = eitherClass (Primitive "GHC.Internal.Data.Foldable.elem" [a,ReadList (map Decimal ["2","6","7"])]) (equals b "1")
          expectRead "vertical pair" vertical (eitherClass (equals a "30") (equals b "30"))
          expectRead "vertical gap" verticalResult (Branch run (Branch (equals a "30") (parts eb "360") (parts ea "360")) zero)
          expectRead "formula neighbor" second next
          after <- justAtom pat
          boundary <- searchName local "mathBoundary"
          expectRead "common formula" test (Bound boundary [left,after])
          gap <- searchName local "formulaGap"
          expectRead "formula distance" amount (variable gap)
          display <- searchName local "displayFormula"
          formulaDomain group request display boundary
          (params,body) <- searchLocal group gap
          case (params,NonEmpty.toList (grhssGRHSs body)) of
            ([],[L _ (GRHS _ [L _ (BodyStmt _ embedded _ _)] noGap),
                 L _ (GRHS _ [L _ (BodyStmt _ start _ _)] before),
                 L _ (GRHS _ [L _ (BodyStmt _ stop _ _)] following),
                 L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] rest)])
              | refers "GHC.Internal.Base.otherwise" fallback -> do
                  let operand x = Primitive "GHC.Internal.Data.Foldable.elem" [x,ReadList (map Decimal ["21","24","27"])]
                  expectRead "embedded formula" embedded (pageNot (variable display))
                  expectRead "embedded gap" noGap zero
                  expectRead "leading symbol" start (pageBoth (equals a "17") (operand b))
                  expectRead "leading symbol em" before (parts ea "180")
                  expectRead "trailing symbol" stop (pageBoth (equals b "17") (operand a))
                  expectRead "trailing symbol em" following (parts eb "180")
                  expectRead "solid math pair" rest zero
            _ -> Left "unexpected formula gap"
    _ -> Left "unexpected formula spacing branches"

-- | The display range covers the measured source and both atoms share a formula.
formulaDomain :: HsGroup GhcRn -> ReadTerm -> Name -> Name -> Either String ()
formulaDomain group request display boundary = do
  whole <- bindingBody group display
  case applicationView (unLoc whole) of
    Just (some,[predicate,items])
      | qualified some == "GHC.Internal.Data.Foldable.any"
      , HsLam _ LamSingle (MG _ matches) <- stripExpression (unLoc predicate)
      , [L _ Match {m_pats=pats,m_grhss=body}] <- unLoc matches
      , [item] <- unLoc pats -> do
          expectRead "formula constructs" items (modelTerm "requestConstructs" [request])
          value <- pageVariable item
          arms <- unguarded body >>= envelopeCase value
          case arms of
            [(pat,yes),(L _ WildPat {},no)] -> do
              field <- constructorField "Model.Formula" pat >>= pageVariable
              let complete = modelTerm "Range" [Decimal "0",Primitive "Spacing.sourceEnd" [request]]
              unguarded yes >>= \e -> expectRead "display range" e (pageEq field complete)
              unguarded no >>= \e -> expectRead "other construct" e (readBoolean False)
            _ -> Left "unexpected display formula"
    _ -> Left "missing display condition"
  (params,body) <- searchLocal group boundary
  case params of
    [x,y] -> do
      atoms <- traverse pageVariable [x,y]
      arms <- unguarded body >>= envelopeCase (workTerm "sharedConstruct" atoms)
      case arms of
        [(pat,yes),(L _ WildPat {},no)] -> do
          found <- constructorField "GHC.Internal.Maybe.Just" pat >>= classPattern
          unless (found == ["Formula"]) (Left "unexpected formula pattern")
          unguarded yes >>= \e -> expectRead "formula member" e (readBoolean True)
          unguarded no >>= \e -> expectRead "unrelated atoms" e (readBoolean False)
        _ -> Left "unexpected shared construct"
    _ -> Left "unexpected shared formula inputs"

-- | The endnote emptiness test uses the final covered byte or zero on an empty list.
spacingEnd :: HsGroup GhcRn -> Either String ()
spacingEnd group = do
  formulaSpacing group
  (args,body) <- functionBodyNamed group "Spacing.sourceEnd" 1
  case args of
    [request] -> do
      let field key value = Primitive ("Model." ++ key) [value]
          items = field "shapedClusters" (field "requestText" (variable request))
          step = IgnoreAccumulator (field "rangeEnd" (field "clusterRange" (readParameter 0)))
      expectRead "source endpoint" body (Primitive "GHC.Internal.Data.Foldable.foldl" [step,Decimal "0",items])
    _ -> Left "missing source argument"

-- | Check the native conversion and the exact order of the two decoded offsets.
clusterRangeReader :: HsGroup GhcRn -> Either String ()
clusterRangeReader group = do
  (params,offset) <- functionBodyNamed group "Protocol.offset" 1
  case params of
    [argument] -> do
      let bound = Primitive "GHC.Internal.Real.toInteger" [IntMaximum]
      expectRead "native offset" offset (readMap (numberTerm "fromInteger" [])
        (protocolTerm "integer" [Decimal "0",bound,variable argument]))
    _ -> Left "missing offset input"
  (patterns,rhs) <- recordedEquation group "range" 1
    (Primitive "GHC.Internal.Data.Either.Left" [Message "Expected a two-element range."])
  case patterns of
    [pat] -> do
      pair <- constructorField "Protocol.Array" pat
      steps <- readerStatements <$> unguarded rhs
      case (unLoc pair,steps) of
        (ListPat _ [a,b],[convert,BodyStmt _ guardExpr _ _,LastStmt _ result _ _]) -> do
          first <- pageVariable a
          lastByte <- pageVariable b
          let endpoint value = protocolTerm "offset" [value]
              start = readMap (Primitive "Model.Range" []) (endpoint first)
          bounds <- pageBind convert (baseTerm "<*>" [start,endpoint lastByte])
          let less = comparisonTerm "<" [Primitive "Model.rangeStart" [bounds],Primitive "Model.rangeEnd" [bounds]]
          expectRead "ordered range" guardExpr (protocolTerm "ensure" [less,Message "Reversed range."])
          expectRead "checked range" result (readPure bounds)
        _ -> Left "expected a pair of cluster offsets"
    _ -> Left "missing cluster range"

-- | The cluster constructor receives the checked range, advance, overrides and resolved role.
clusterReader :: HsGroup GhcRn -> Either String ()
clusterReader group = do
  clusterRangeReader group
  (args,body) <- functionBodyNamed group "Protocol.cluster" 1
  case (args,readerStatements body) of
    ([value],[object,LastStmt _ result _ _]) -> do
      let keys = ReadList (map Message ["range","advance","size","frame","role"])
      fields <- pageBind object (protocolTerm "object" [keys,variable value])
      let make key = Primitive ("Model." ++ key) []
          role key tag = ReadPair (Message key) (make tag)
          choices = [role "text" "TextRole",role "decimal-point" "DecimalPoint",
            role "digit-group-separator" "DigitGroupSeparator",role "sentence-medial" "SentenceMedial",
            role "sentence-terminator" "SentenceTerminator",role "grouped-numeral" "GroupedNumeral",
            role "unit-symbol" "UnitSymbol",role "quantity-symbol" "QuantitySymbol",
            role "formula" "FormulaRole",role "warichu-bracket" "WarichuBracket"]
          readRole = protocolTerm "defaulted"
            [Message "role",make "TextRole",protocolTerm "enum" [ReadList choices],fields]
          start = readMap (make "Cluster") (blockRequired "range" (recordedName "range") fields)
          stated key = protocolTerm "optional" [Message key,recordedName key,fields]
          values = [blockRequired "advance" (recordedName "nonNegative") fields,stated "size",stated "frame",readRole]
      expectRead "cluster measurements" result (foldl (\f x -> baseTerm "<*>" [f,x]) start values)
    _ -> Left "unexpected cluster constructor"

emptyListTerm :: ReadTerm
emptyListTerm = Primitive (qualified (getName nilDataCon)) []

-- | Applicative constructor fields retain the parser selected by each wire key.
modelTerm :: String -> [ReadTerm] -> ReadTerm
modelTerm name = Primitive ("Model." ++ name)

modelTable :: [(String,String)] -> ReadTerm
modelTable entries = ReadList [ReadPair (Message key) (modelTerm name []) | (key,name) <- entries]

modelChoices :: [(String,String)] -> ReadTerm
modelChoices entries = protocolTerm "enum" [modelTable entries]

-- | Annotation decoding calls the same cluster reader and coverage check as a body paragraph.
annotationReader :: HsGroup GhcRn -> Either String ()
annotationReader group = do
  (args,body) <- functionBodyNamed group "Protocol.shapedFields" 1
  case args of
    [value] -> do
      let entry name parse = blockRequired name parse (variable value)
          source = readMap (Primitive "Data.Text.Internal.pack" []) (entry "source" (recordedName "stringValue"))
          fields = [entry "size" (recordedName "size"),entry "frame" (recordedName "frame"),
                    entry "clusters" (protocolTerm "array" [recordedName "cluster"])]
      expectRead "annotation fields" body (foldl (\f x -> baseTerm "<*>" [f,x]) (readMap (modelTerm "ShapedText" []) source) fields)
    _ -> Left "missing annotation object"
  (values,parse) <- functionBodyNamed group "Protocol.shaped" 1
  case (values,readerStatements parse) of
    ([value],[input,BodyStmt _ coverage _ _,LastStmt _ result _ _]) -> do
      let keys = blockKeys ["source","size","frame","clusters"]
      text <- pageBind input (baseTerm ">>=" [protocolTerm "object" [keys,variable value],recordedName "shapedFields"])
      expectRead "annotation coverage" coverage (protocolTerm "validateCoverage" [text])
      expectRead "checked annotation" result (readPure text)
    _ -> Left "unexpected annotation validation"
  (params,run) <- functionBodyNamed group "Protocol.rubyRun" 1
  case (params,readerStatements run) of
    ([value],[input,LastStmt _ result _ _]) -> do
      fields <- pageBind input (protocolTerm "object" [blockKeys ["base","annotation"],variable value])
      let spanField key = blockRequired key (recordedName "range") fields
          make = readMap (modelTerm "RubyRun" []) (spanField "base")
      expectRead "ruby ranges" result (baseTerm "<*>" [make,spanField "annotation"])
    _ -> Left "missing ruby ranges"

-- | Each alternative admits its own payload after the common kind and range.
constructCases :: (ReadTerm,Name,ReadTerm,ReadTerm) -> [EnvelopeArm] -> Either String ()
constructCases (document,checked,fields,bounds) alternatives = case alternatives of
  [ruby,tate,warichu,formula,dots,furiwake,jidori,reference,script,(L _ (WildPat _),other)] -> do
    let required key decoder = blockRequired key decoder fields
        apply make args = foldl (\f x -> baseTerm "<*>" [f,x]) make args
        first name = readMap (modelTerm name [bounds])
        kind = modelChoices [("mono","Mono"),("group","Group"),("jukugo","Jukugo")]
        reading = required "annotation" (recordedName "shaped")
        runs = required "runs" (protocolTerm "array" [recordedName "rubyRun"])
        count key = required key (recordedName "smallPositive")
        side = modelChoices [("superscript","Superscript"),("subscript","Subscript")]
        position = protocolTerm "defaulted" [Message "position",modelTerm "Superscript" [],side,fields]
        keys = Branch document (blockKeys ["annotation","position"]) (blockKeys ["annotation"])
    check ruby "ruby" ["ruby_kind","annotation","runs"] (apply (first "Ruby" (required "ruby_kind" kind)) [reading,runs])
    check tate "tate-chu-yoko" [] (readPure (modelTerm "TateChuYoko" [bounds]))
    check warichu "warichu" [] (readPure (modelTerm "Warichu" [bounds]))
    check formula "formula" [] (readPure (modelTerm "Formula" [bounds]))
    check dots "emphasis-dots" ["mark"] (first "EmphasisDots" (required "mark" (recordedName "scalarValue")))
    check furiwake "furiwake" ["columns","line_gap"]
      (apply (first "Furiwake" (count "columns")) [required "line_gap" (recordedName "nonNegative")])
    check jidori "jidori" ["cells"] (first "Jidori" (count "cells"))
    check reference "reference-mark" ["annotation"] (first "ReferenceMark" reading)
    alternative script "script" (baseTerm "$" [Bound checked [keys],apply (first "Script" reading) [position]])
    unguarded other >>= \result -> expectRead "unknown construct" result (blockFailure "Unknown construct kind.")
  _ -> Left "expected all nine construct kinds"
  where
    check item key keys value = alternative item key (Bound checked [if null keys then emptyListTerm else blockKeys keys,value])
    alternative :: EnvelopeArm -> String -> ReadTerm -> Either String ()
    alternative (L _ (LitPat _ (HsString _ name)),rhs) key expected
      | unpackFS name == key = unguarded rhs >>= \expr -> expectRead key expr expected
    alternative _ key _ = Left ("missing construct " ++ key)

-- | Follow the common object into the per-kind check, retaining the document flag.
constructReader :: HsGroup GhcRn -> Either String ()
constructReader group = do
  annotationReader group
  rubySource group
  (args,body) <- functionBodyNamed group "Protocol.construct" 2
  case (args,readerStatements body) of
    ([document,value],[object,tag,local,spanField,LastStmt _ cases _ _]) -> do
      let keys = blockKeys ["kind","range","ruby_kind","annotation","runs","mark","columns","line_gap","cells","position"]
      fields <- pageBind object (protocolTerm "object" [keys,variable value])
      kind <- pageBind tag (blockRequired "kind" (recordedName "stringValue") fields)
      (checked,params,guardExpr) <- pageLocal local "checked"
      case params of
        [allowed,action] -> do
          let prepend key xs = Primitive (qualified (getName consDataCon)) [Message key,xs]
              accepted = prepend "kind" (prepend "range" (variable allowed))
          expectRead "per-kind fields" guardExpr (baseTerm ">>" [protocolTerm "object" [accepted,variable value],variable action])
        _ -> Left "missing local construct check"
      bounds <- pageBind spanField (blockRequired "range" (recordedName "range") fields)
      envelopeCase kind cases >>= constructCases (variable document,checked,fields,bounds)
    _ -> Left "unexpected construct dispatch"

-- | Read only positional fields of the resolved data constructor.
modelPattern :: String -> LPat GhcRn -> Either String [LPat GhcRn]
modelPattern tag (L _ (ParPat _ pat)) = modelPattern tag pat
modelPattern tag (L _ ConPat {pat_con=ctor,pat_args=PrefixCon fields})
  | qualified (unWithUserRdr (unLoc ctor)) == "Model." ++ tag = pure fields
modelPattern tag _ = Left ("missing model pattern " ++ tag)

rangePattern :: LPat GhcRn -> Either String (ReadTerm,ReadTerm)
rangePattern pat = do
  fields <- modelPattern "Range" pat
  case fields of
    [a,b] -> (,) <$> pageVariable a <*> pageVariable b
    _ -> Left "expected two offsets"

bytePositions :: ReadTerm -> ReadTerm
bytePositions chars = Primitive "GHC.Internal.List.scanl"
  [numberTerm "+" [],Decimal "0",baseTerm "map" [recordedName "utf8Width",chars]]

-- | The reading has its own set of byte offsets, independent of the base string.
rubyRanges :: (ReadTerm,ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
rubyRanges (scalars,first,limit,annotation,runs) expression
  | HsLet _ (HsValBinds _ (XValBindsLR (NValBinds groups []))) result <- stripExpression (unLoc expression)
  , all ((== NonRecursive) . fst) groups
  , let helpers = [v | (_,values) <- groups,L _ v <- values]
  , length helpers == 4 = do
      let get name = case [(unLoc key,unLoc args,rhs) | FunBind {fun_id=key,fun_matches=MG _ clauses} <- helpers,
                            occurrence (unLoc key) == name,
                            [L _ Match {m_pats=args,m_grhss=rhs}] <- [unLoc clauses]] of
            [(key,args,rhs)] -> (,,) key args <$> unguarded rhs
            _ -> Left ("missing ruby helper " ++ name)
          constant name expected = do
            (key,args,rhs) <- get name
            unless (null args) (Left "unexpected ruby parameters")
            expectRead name rhs expected
            pure (variable key)
          chars = Primitive "Data.Text.Show.unpack" [modelTerm "shapedSource" [annotation]]
      offsets <- constant "offsets" (bytePositions chars)
      reading <- constant "reading" (noteSet "fromList" [offsets])
      (valid,params,test) <- get "valid"
      (covered,arguments,rangeTest) <- get "covered"
      case (params,arguments) of
        ([edges,spanPat],[entry]) -> do
          positions <- pageVariable edges
          (a,b) <- rangePattern spanPat
          let contains n = noteSet "member" [n,positions]
          expectRead "ruby scalar ends" test (pageBoth (comparisonTerm "<" [a,b]) (pageBoth (contains a) (contains b)))
          item <- pageVariable entry
          let base = modelTerm "rubyBase" [item]
              inner = comparisonTerm "<=" [first,modelTerm "rangeStart" [base]]
              outer = comparisonTerm "<=" [modelTerm "rangeEnd" [base],limit]
              ends = pageBoth (Bound valid [scalars,base]) (Bound valid [reading,modelTerm "rubyAnnotation" [item]])
          expectRead "ruby range checks" rangeTest (pageBoth inner (pageBoth outer ends))
          expectRead "all ruby runs" result (pageAll (variable covered) runs)
        _ -> Left "unexpected ruby predicates"
rubyRanges _ _ = Left "missing the four ruby range helpers"

rubySource :: HsGroup GhcRn -> Either String ()
rubySource group = do
  (args,rhs) <- recordedEquation group "coveredRuns" 2 (readBoolean True)
  case args of
    [source,construct] -> do
      boundaries <- pageVariable source
      fields <- modelPattern "Ruby" construct
      case fields of
        [spanPat,L _ (WildPat _),value,items] -> do
          (first,limit) <- rangePattern spanPat
          annotation <- pageVariable value
          runs <- pageVariable items
          unguarded rhs >>= rubyRanges (boundaries,first,limit,annotation,runs)
        _ -> Left "unexpected ruby binding"
    _ -> Left "missing ruby source"

-- | Every construct is nonempty, has scalar endpoints, and includes only valid run slices.
constructPositions :: ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
constructPositions scalars item expression
  | HsLet _ (HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive,bindings)] []))) result <- stripExpression (unLoc expression)
  , [L _ PatBind {pat_lhs=pat,pat_rhs=rhs}] <- bindings = do
      (a,b) <- rangePattern pat
      unguarded rhs >>= \select -> expectRead "construct span" select (modelTerm "constructRange" [item])
      let member n = noteSet "member" [n,scalars]
          runs = protocolTerm "coveredRuns" [scalars,item]
          ordered = comparisonTerm "<" [a,b]
      expectRead "construct and ruby ends" result (pageBoth ordered (pageBoth (member a) (pageBoth (member b) runs)))
constructPositions _ _ _ = Left "missing construct range pattern"

-- | Compare the actual embedded text, including the column delimiters, with the derivation.
profileSource :: HsGroup GhcRn -> SourceBytes.ByteString -> Either String ()
profileSource group table = do
  (_,source) <- functionBodyNamed group "Spec.specSources" 0
  case applicationView (unLoc source) of
    Just (make,[_,_,_,_,_,field]) | qualified make == "Spec.SpecSources"
      , HsUntypedSplice HsUntypedSpliceTop {utsplice_result=expanded} _ <- stripExpression (unLoc field)
      , HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIsString _ value} <- stripExpression expanded
      , qualified (unLoc from) == "GHC.Internal.Data.String.fromString"
      , Encoding.encodeUtf8 (Text.pack (unpackFS value)) == table -> pure ()
    _ -> Left "expected the embedded questions table"
  (_,rows) <- functionBodyNamed group "Spec.rows" 0
  let compose left right = baseTerm "." [left,right]
      text name = Primitive ("Data.Text." ++ name)
      chars = ReadParameter 0 []
      keep = pageBoth (pageNot (text "null" [chars])) (pageNot (text "isPrefixOf" [Message "#",chars]))
      split = baseTerm "map" [text "splitOn" [Message "\t"]]
      select = Primitive "GHC.Internal.List.filter" [ReadLambda 1 keep]
      linesOf = compose (text "lines" []) (Primitive "Data.Text.Internal.pack" [])
  expectRead "question splitting" rows (compose split (compose select linesOf))

-- | Verify the header guard and the index relative to the row tail.
profileEntry :: LMatch GhcRn (LHsExpr GhcRn) -> LMatch GhcRn (LHsExpr GhcRn) -> Either String ()
profileEntry (L _ Match {m_pats=parameters,m_grhss=rhs}) (L _ Match {m_pats=emptyArgs,m_grhss=fallback})
  | [column,row] <- unLoc parameters
  , [L _ (WildPat _),blank] <- unLoc emptyArgs, emptyListPattern blank = do
      index <- patternVariable column
      (first,rest) <- consPattern row
      key <- patternVariable first
      fields <- patternVariable rest
      let offset = numberTerm "-" [variable index,Decimal "1"]
          lookupTerm = Primitive "GHC.Internal.List.drop" [offset,variable fields]
          none = Primitive "GHC.Internal.Maybe.Nothing" []
      unguarded fallback >>= \body -> expectRead "empty question" body none
      arms <- unguarded rhs >>= envelopeCase lookupTerm
      case arms of
        [(pair,answer),(L _ (WildPat _),missing)] -> do
          (value,tailPat) <- consPattern pair
          case unLoc tailPat of WildPat _ -> pure (); _ -> Left "expected unused profile suffix"
          choice <- patternVariable value
          recordedGuard "question header" answer (comparisonTerm "/=" [variable key,Message "question"])
            (noteJust (ReadPair (variable key) (variable choice)))
          unguarded missing >>= \body -> expectRead "missing profile column" body none
        _ -> Left "expected question and fallback"
profileEntry _ _ = Left "unexpected profile entry equations"

-- | Both maps use the renamed local helpers bound by the profile equation.
profileColumns :: HsGroup GhcRn -> Either String ()
profileColumns group = case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Spec.profiles"] of
  [[L _ Match {m_pats=parameters,m_grhss=rhs}]]
    | null (unLoc parameters)
    , HsValBinds _ (XValBindsLR (NValBinds bindings _)) <- grhssLocalBinds rhs
    , let locals = [(unLoc name,unLoc ms) | (NonRecursive,values) <- bindings,
                    L _ FunBind {fun_id=name,fun_matches=MG _ ms} <- values]
    , [(entry,[readRow,missing])] <- filter ((== "entry") . occurrence . fst) locals
    , [(rows,[L _ Match {m_pats=arguments,m_grhss=source}])] <- filter ((== "questionRecords") . occurrence . fst) locals
    , null (unLoc arguments), length locals == 2 -> do
        profileEntry readRow missing
        unguarded source >>= \body -> expectRead "questions source" body
          (Primitive "Spec.rows" [Primitive "Spec.sourcesQuestions" [Primitive "Spec.specSources" []]])
        body <- directResult rhs
        case applicationView (unLoc body) of
          Just (make,[pairs]) | qualified make == "Data.Map.Strict.Internal.fromList"
            , HsDo _ ListComp statements <- stripExpression (unLoc pairs)
            , [BindStmt _ (L _ (TuplePat _ [a,b] Boxed)) table,LastStmt _ item _ _] <- map unLoc (unLoc statements) -> do
                key <- patternVariable a
                index <- patternVariable b
                let names = ["jlreq-2020","jis-reading-2020","book-2020","magazine-2020","newspaper-2020"]
                    column label i = ReadPair (Message label) (Decimal (show i))
                    collect = Primitive "GHC.Internal.Data.Maybe.mapMaybe" [Bound entry [variable index],variable rows]
                expectRead "profile columns" table (ReadList (zipWith column names [10::Int ..]))
                expectRead "profile map" item (ReadPair (variable key) (Primitive (qualified make) [collect]))
          _ -> Left "unexpected profile traversal"
  _ -> Left "unexpected profile definitions"

-- | A stated setting takes precedence over the matching question of the selected profile.
profileSetting :: HsGroup GhcRn -> Either String ()
profileSetting group = do
  profileColumns group
  (args,body) <- functionBodyNamed group "Spec.setting" 2
  case args of
    [style,key] -> do
      let get = Primitive "Data.Map.Internal.findWithDefault"
          field label = modelTerm label [variable style]
          lookupTerm = Primitive "Data.Map.Internal.lookup" [field "styleProfile",Primitive "Spec.profiles" []]
          defaultValue = Primitive "GHC.Internal.Data.Maybe.maybe" [Message "",get [Message "",variable key],lookupTerm]
      expectRead "style lookup" body (get [defaultValue,variable key,field "styleSettings"])
    _ -> Left "expected a style and a question"

-- | Read the production vocabulary against the same rows used by the profile lookup.
styleVocabulary :: HsGroup GhcRn -> SourceBytes.ByteString -> Either String ()
styleVocabulary group table = do
  (_,profiles) <- functionBodyNamed group "Protocol.profiles" 0
  (_,options) <- functionBodyNamed group "Protocol.styleOptions" 0
  let names = ["jlreq-2020","book-2020","magazine-2020","newspaper-2020","jis-reading-2020"]
      rows = [map SourceBytes.unpack (SourceBytes.split '\t' row) | row <- SourceBytes.lines table,
              Just (first,_) <- [SourceBytes.uncons row],first /= '#']
      choices = [ReadPair (Message key) (blockKeys (words allowed)) |
                 key:_:_:_:_:allowed:_ <- rows,key /= "question"]
      profile = ReadPair (Message "profile") (recordedName "profiles")
  unless (length choices == 23) (Left "unexpected style questions")
  expectRead "style profiles" profiles (blockKeys names)
  actual <- readTerm options
  case actual of
    ReadList items -> unless (length items == 24 && all (`elem` items) (profile:choices))
      (Left "changed profile or answer vocabulary")
    _ -> Left "expected style table"

-- | Both exclusion edges must use the final override list.
styleExclusions :: HsGroup GhcRn -> Either String ()
styleExclusions group = do
  (args,expression) <- functionBodyNamed group "Protocol.compatibleKinsoku" 1
  case args of
    [settings] -> do
      let test op key value = comparisonTerm op
            [Primitive "GHC.Internal.List.lookup" [Message key,variable settings],noteJust (Message value)]
          other = test "/=" "kinsoku.level" "very-strict"
          numeral = test "==" "kinsoku.grouped_numeral_before_western" "unbreakable"
          relax = test "==" "kinsoku.relaxation_mechanism" "matrix"
      expectRead "style exclusions" expression (comparisonTerm "||" [other,pageBoth numeral relax])
    _ -> Left "missing style exclusions"

-- | A named profile has no overrides.
profileValue :: LPat GhcRn -> LHsExpr GhcRn -> Either String ()
profileValue pat body = do
  name <- constructorField "Protocol.StringValue" pat >>= patternVariable
  case readerStatements body of
    [BodyStmt _ guardExpr _ _,LastStmt _ result _ _] -> do
      let known = Primitive "GHC.Internal.Data.Foldable.elem" [variable name,recordedName "profiles"]
          fields = Primitive "Data.Map.Internal.empty" []
      expectRead "known profile" guardExpr (protocolTerm "ensure" [known,Message "Unknown style profile."])
      expectRead "named profile" result (readPure (modelTerm "Style"
        [Primitive "Data.Text.Internal.pack" [variable name],fields]))
    _ -> Left "unexpected profile guard"

-- | Check each answer against the choices of its own question.
overrideReader :: HsLocalBinds GhcRn -> Either String Name
overrideReader (HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive,[L _ FunBind {fun_id=local,fun_matches=MG _ matches}])] [])))
  | [L _ Match {m_pats=L _ [L _ (TuplePat _ [key,input] Boxed)],m_grhss=rhs}] <- unLoc matches = do
      question <- patternVariable key
      chosen <- patternVariable input
      body <- unguarded rhs
      case readerStatements body of
        [parse,BodyStmt _ guardExpr _ _,LastStmt _ result _ _] -> do
          value <- pageBind parse (protocolTerm "stringValue" [variable chosen])
          let allowed = Primitive "GHC.Internal.List.lookup" [variable question,recordedName "styleOptions"]
              validate = Primitive "GHC.Internal.Data.Maybe.maybe" [readBoolean False,Primitive "GHC.Internal.Data.Foldable.elem" [value],allowed]
          expectRead "permitted answer" guardExpr (protocolTerm "ensure" [validate,Message "Unknown style setting."])
          expectRead "setting pair" result (readPure (ReadPair (variable question) value))
          pure (unLoc local)
        _ -> Left "unexpected setting guard"
overrideReader _ = Left "missing style setting reader"

-- | Only the profile field is removed from the map of checked overrides.
styleMap :: ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
styleMap profile settings result
  | Just (inject,[built]) <- applicationView (unLoc result), qualified inject == "GHC.Internal.Base.pure"
  , Just (style,[stated,overrides]) <- applicationView (unLoc built), qualified style == "Model.Style"
  , Just (make,[pairs]) <- applicationView (unLoc overrides)
  , HsDo _ ListComp statements <- stripExpression (unLoc pairs)
  , [BindStmt _ (L _ (TuplePat _ [left,right] Boxed)) items,BodyStmt _ condition _ _,LastStmt _ item _ _]
      <- map unLoc (unLoc statements) = do
      unless (qualified make == "Data.Map.Strict.Internal.fromList") (Left ("changed style map " ++ qualified make))
      key <- patternVariable left
      value <- patternVariable right
      let pack text = Primitive "Data.Text.Internal.pack" [text]
      expectRead "selected profile" stated (pack profile)
      expectRead "supplied answers" items settings
      expectRead "profile removal" condition (comparisonTerm "/=" [variable key,Message "profile"])
      expectRead "override entry" item (ReadPair (pack (variable key)) (pack (variable value)))
styleMap _ _ _ = Left "missing style map"

styleObject :: Name -> Name -> LHsExpr GhcRn -> Either String ()
styleObject input setting body = case readerStatements body of
  [parse,decode,BodyStmt _ check _ _,select,LastStmt _ result _ _] -> do
    let options = recordedName "styleOptions"
        keys = baseTerm "map" [Primitive "GHC.Internal.Data.Tuple.fst" [],options]
    fields <- pageBind parse (protocolTerm "object" [keys,variable input])
    settings <- pageBind decode (Primitive "GHC.Internal.Data.Traversable.traverse" [variable setting,fields])
    let compatible = protocolTerm "compatibleKinsoku" [settings]
    expectRead "combined settings" check (protocolTerm "ensure" [compatible,Message "Incompatible kinsoku settings."])
    (profile,args,value) <- pageLocal select "profile"
    unless (null args) (Left "unexpected profile arguments")
    let override = Primitive "GHC.Internal.List.lookup" [Message "profile",settings]
    expectRead "default profile" value (Primitive "GHC.Internal.Data.Maybe.maybe"
      [Message "jlreq-2020",baseTerm "id" [],override])
    styleMap (variable profile) settings result
  _ -> Left "unexpected style fields"

styleEquations :: HsGroup GhcRn -> Either String ()
styleEquations group =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol.style"] of
    [[L _ Match {m_pats=L _ [named],m_grhss=profile},
      L _ Match {m_pats=L _ [object],m_grhss=options}]] -> do
      unguarded profile >>= profileValue named
      input <- patternVariable object
      setting <- overrideReader (grhssLocalBinds options)
      directResult options >>= styleObject input setting
    _ -> Left "unexpected style equations"

-- | Keep the input kind and byte offset in the same break record.
breakReader :: HsGroup GhcRn -> Either String ()
breakReader group = do
  (params,body) <- functionBodyNamed group "Protocol.breakValue" 1
  case (params,readerStatements body) of
    ([input],[object,LastStmt _ result _ _]) -> do
      fields <- pageBind object (protocolTerm "object" [blockKeys ["offset","kind"],variable input])
      let begin = readMap (modelTerm "Break" []) (blockRequired "offset" (recordedName "offset") fields)
          choices = modelChoices [("allowed","Allowed"),("mandatory","Mandatory"),("discretionary","Discretionary")]
      expectRead "break constructor" result (baseTerm "<*>" [begin,blockRequired "kind" choices fields])
    _ -> Left "missing break constructor"

-- | Each alignment either consumes one Unicode scalar or forbids a character field.
tabChoice :: ReadTerm -> ReadTerm -> LHsExpr GhcRn -> Either String ()
tabChoice fields alignment expression
  | HsIf _ test yes no <- stripExpression (unLoc expression)
  , [BodyStmt _ guardExpr _ _,LastStmt _ decode _ _] <- readerStatements no = do
      expectRead "character tab" test (pageEq alignment (Message "character"))
      expectRead "alignment scalar" yes (readMap (modelTerm "TabCharacter" [])
        (blockRequired "character" (recordedName "scalarValue") fields))
      let found = Primitive "GHC.Internal.List.lookup" [Message "character",fields]
          absent = pageEq found (Primitive "GHC.Internal.Maybe.Nothing" [])
          names = [("start","TabStart"),("center","TabCenter"),("end","TabEnd")]
      expectRead "no tab character" guardExpr (protocolTerm "ensure" [absent,Message "Unexpected tab character."])
      expectRead "tab alignment" decode (protocolTerm "enum" [modelTable names,protocolTerm "StringValue" [alignment]])
tabChoice _ _ _ = Left "unexpected tab alignment"

tabStopReader :: HsGroup GhcRn -> Either String ()
tabStopReader group = do
  (params,body) <- functionBodyNamed group "Protocol.tabStop" 1
  case (params,readerStatements body) of
    ([input],[object,measure,option,BindStmt XBindStmtRn {xbsrn_bindOp=SyntaxExprRn op} positioned choice,LastStmt _ result _ _])
      | Just (bind,[]) <- applicationView op, qualified bind == "GHC.Internal.Base.>>=" -> do
        fields <- pageBind object (protocolTerm "object" [blockKeys ["position","alignment","character"],variable input])
        position <- pageBind measure (blockRequired "position" (recordedName "positive") fields)
        alignment <- pageBind option (blockRequired "alignment" (recordedName "stringValue") fields)
        tabChoice fields alignment choice
        actual <- pageVariable positioned
        expectRead "tab stop" result (readPure (modelTerm "TabStop" [position,actual]))
    _ -> Left "missing tab stop fields"

-- | Exclude both source endpoints before looking up the offset in the scalar set.
breakInputs :: [ParserBinding] -> (ReadTerm,ReadTerm,ReadTerm) -> (Name,Name) ->
               ParserStmt -> LHsExpr GhcRn -> Either String ReadTerm
breakInputs helpers (fields,source,scalars) (field,describe) parse check = do
  (limit,args,total) <- parserHelper helpers "limit"
  (internal,params,predicate) <- parserHelper helpers "internal"
  case params of
    [n] | null args -> do
      let widths = baseTerm "map" [recordedName "utf8Width",source]
          first = comparisonTerm ">" [variable n,Decimal "0"]
          lastByte = comparisonTerm "<" [variable n,variable limit]
          edge = noteSet "member" [variable n,scalars]
          itemsReader = protocolTerm "array" [recordedName "breakValue"]
          decode = protocolTerm "defaulted" [Message "breaks",emptyListTerm,itemsReader,fields]
          reason = Message "invalid breaks"
      expectRead "break limit" total (Primitive "GHC.Internal.Data.Foldable.sum" [widths])
      expectRead "internal break" predicate (pageBoth first (pageBoth lastByte edge))
      values <- pageBind parse (Bound field [reason,decode])
      let valid = baseTerm "." [variable internal,modelTerm "breakOffset" []]
      expectRead "checked breaks" check (protocolTerm "ensure" [pageAll valid values,Bound describe [reason]])
      pure values
    _ -> Left "missing internal break predicate"

-- | Distinguish an invalid mode string from a field of the wrong type.
modeMessage :: ReadTerm -> ParserStmt -> Either String ReadTerm
modeMessage fields step = do
  (reason,args,body) <- pageLocal step "modeReason"
  unless (null args) (Left "unexpected mode arguments")
  arms <- envelopeCase (Primitive "GHC.Internal.List.lookup" [Message "writing_mode",fields]) body
  case arms of
    [(present,invalid),(L _ (WildPat _),wrong)] -> do
      value <- constructorField "GHC.Internal.Maybe.Just" present >>= constructorField "Protocol.StringValue"
      case unLoc value of
        WildPat _ -> do
          unguarded invalid >>= \item -> expectRead "invalid writing mode" item (Message "invalid writing_mode")
          unguarded wrong >>= \item -> expectRead "mode type" item (Message "writing_mode must be a string")
          pure (variable reason)
        _ -> Left "mode check must accept every string"
    _ -> Left "unexpected mode type branches"

-- | The remaining options must reach the request in the same order and with their original values.
requestOptions :: (Name,Name) -> ReadTerm -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> [ParserStmt] -> Either String ()
requestOptions (field,describe) fields (text,extent,breaks,constructs) steps = case steps of
  [tabs,initial,BodyStmt _ check _ _,align,minimumStep,diagnose,direction,profile,LastStmt _ result _ _] -> do
    let fallback key initialValue decoder = protocolTerm "defaulted" [Message key,initialValue,decoder,fields]
        option step key parse = pageBind step (Bound field [Message ("invalid " ++ key),parse])
        tab = protocolTerm "array" [recordedName "tabStop"]
        choices = modelChoices [("start","Start"),("center","Center"),("end","End"),("justify","Justify")]
        modes = modelChoices [("horizontal-tb","HorizontalTb"),("vertical-rl","VerticalRl")]
        defaultStyle = modelTerm "Style" [Primitive "Data.Text.Internal.pack" [Message "jlreq-2020"],
          Primitive "Data.Map.Internal.empty" []]
    stops <- option tabs "tab_stops" (fallback "tab_stops" emptyListTerm tab)
    indent <- option initial "first_line_indent" (fallback "first_line_indent" (Decimal "0") (recordedName "nonNegative"))
    expectRead "indent limit" check (envelopeGuard describe "invalid first_line_indent" (comparisonTerm "<" [indent,extent]))
    alignment <- option align "alignment" (fallback "alignment" (modelTerm "Justify" []) choices)
    let key = "widow_minimum_clusters"
    widow <- option minimumStep key (protocolTerm "optional" [Message key,recordedName "smallPositive",fields])
    message <- modeMessage fields diagnose
    mode <- pageBind direction (Bound field [message,fallback "writing_mode" (modelTerm "HorizontalTb" []) modes])
    settings <- option profile "style" (fallback "style" defaultStyle (recordedName "style"))
    expectRead "measured request" result (readPure (modelTerm "Request"
      [text,extent,breaks,constructs,stops,indent,alignment,widow,mode,settings]))
  _ -> Left "unexpected paragraph options"

-- | The construct list uses the original input and the document flag supplied by its caller.
constructInputs :: (Name,Name,Name) -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> [ParserStmt] -> Either String ()
constructInputs (document,field,describe) (fields,source,text,extent)
    (LetStmt _ local : breakStep : BodyStmt _ check _ _ : values : BodyStmt _ guardExpr _ _ : tailSteps) = do
  helpers <- parserBindings local
  unless (length helpers == 5) (Left "unexpected paragraph settings")
  (bytes,empty,offsets) <- parserHelper helpers "bytes"
  (scalars,args,points) <- parserHelper helpers "scalars"
  (covered,params,body) <- parserHelper helpers "covered"
  case params of
    [item] | null empty && null args -> do
      expectRead "source positions" offsets (bytePositions source)
      expectRead "source boundaries" points (noteSet "fromList" [variable bytes])
      breaks <- breakInputs helpers (fields,source,variable scalars) (field,describe) breakStep check
      constructPositions (variable scalars) (variable item) body
      let message = Message "invalid constructs"
          parse = protocolTerm "array" [protocolTerm "construct" [variable document]]
          optional = protocolTerm "defaulted" [Message "constructs",emptyListTerm,parse,fields]
      items <- pageBind values (Bound field [message,optional])
      expectRead "construct preflight" guardExpr (protocolTerm "ensure" [pageAll (variable covered) items,Bound describe [message]])
      requestOptions (field,describe) fields (text,extent,breaks,items) tailSteps
    _ -> Left "missing construct validator"
constructInputs _ _ _ = Left "missing construct input"

-- | The standalone request uses the same decoder without enabling document-only constructs.
standaloneReader :: HsGroup GhcRn -> Either String ()
standaloneReader group = do
  (args,body) <- functionBodyNamed group "Protocol.paragraphAt" 2
  case (args,readerStatements body) of
    ([describe,value],[parse,BodyStmt _ check _ _,LastStmt _ result _ _]) -> do
      paragraph <- pageBind parse (protocolTerm "requestValue" [readBoolean False,variable describe,variable value])
      expectRead "paragraph preflight" check (protocolTerm "validateRequest" [paragraph])
      expectRead "validated request" result (readPure paragraph)
    _ -> Left "unexpected standalone request"

-- | Match each measured field to its own diagnostic before optional settings can run.
measuredReader :: HsGroup GhcRn -> Either String ()
measuredReader group = do
  standaloneReader group
  (args,body) <- functionBodyNamed group "Protocol.requestValue" 3
  case (args,readerStatements body) of
    ([document,describe,value],local : object : text : size : width : depth : frame : clusters :
        shaped : BodyStmt _ coverage _ _ : extent : options) -> do
      (field,params,report) <- pageLocal local "field"
      case params of
        [reason] -> do
          let failure = Primitive "GHC.Internal.Data.Either.Left" [Bound describe [variable reason]]
          expectRead "paragraph diagnostic" report (Primitive "GHC.Internal.Data.Either.either"
            [baseTerm "const" [failure],Primitive "GHC.Internal.Data.Either.Right" []])
        _ -> Left "missing paragraph diagnostic"
      let keys = blockKeys ["source","size","frame","clusters","line_extent","breaks","constructs",
            "tab_stops","first_line_indent","alignment","widow_minimum_clusters","writing_mode","style"]
          convert step message key decoder fields =
            pageBind step (Bound field [Message message,blockRequired key decoder fields])
          positive = recordedName "positive"
      fields <- pageBind object (baseTerm "$" [Bound field [Message "unexpected request field"],
        protocolTerm "object" [keys,variable value]])
      source <- convert text "request source must be a string" "source" (recordedName "stringValue") fields
      dimensions <- convert size "invalid request size" "size" (protocolTerm "object" [blockKeys ["inline","block"]]) fields
      inline <- convert width "invalid size inline" "inline" positive dimensions
      block <- convert depth "invalid size block" "block" positive dimensions
      metrics <- convert frame "invalid request frame" "frame" (recordedName "frame") fields
      items <- convert clusters "invalid request clusters" "clusters" (protocolTerm "array" [recordedName "cluster"]) fields
      (measured,parameters,make) <- pageLocal shaped "measured"
      unless (null parameters) (Left "unexpected paragraph parameters")
      expectRead "shaped paragraph" make (Primitive "Model.ShapedText"
        [Primitive "Data.Text.Internal.pack" [source],Primitive "Model.Size" [inline,block],metrics,items])
      expectRead "measurement coverage" coverage (Bound field
        [Message "invalid request clusters",protocolTerm "validateCoverage" [variable measured]])
      measure <- convert extent "invalid line_extent" "line_extent" positive fields
      constructInputs (document,field,describe) (fields,source,variable measured,measure) options
    _ -> Left "unexpected measurement order"

-- | Follow the caller's line and payload into the checks on the single complete parse.
jsonChecks :: String -> HsGroup GhcRn -> Either String String
jsonChecks mode group = do
  valueGrammar group
  axes <- requestedPage group
  documentInputs group
  blockInput group
  clusterCoverage group
  clusterAdmission group
  constructChecks group
  positionChecks group
  layoutBoundaries group
  clusterReader group
  constructReader group
  breakReader group
  tabStopReader group
  measuredReader group
  stringGrammar group
  rulePredicates group
  lower <- recordedParagraph group
  (heading,empty,column) <- documentResult group
  label <- recordedPartition group
  (leading,separator) <- recordedObjects group
  width <- numberWidth group
  jsonTraversal group "Protocol.uniqueKeys"
  jsonTraversal group "Protocol.integerValues"
  (guardArgs,guardBody) <- functionBodyNamed group "Protocol.ensure" 2
  case guardArgs of
    [test,message] -> expectRead "guard" guardBody
      (Primitive "GHC.Internal.Control.Monad.unless"
        [variable test,Primitive "GHC.Internal.Data.Either.Left" [variable message]])
    _ -> Left "unexpected validation helper"
  (caller,handler) <- functionBodyNamed group "Protocol.respondWith" 3
  case (caller,readerStatements handler) of
    ([compose,line,input],[BindStmt _ (L _ (TuplePat _ fields Boxed)) decoder,LastStmt _ result _ _])
      | length fields == 3 -> do
          envelopeDispatch (compose,line) fields result
          expectRead "envelope caller" decoder (Primitive "Protocol.decodeEnvelope" [variable line,variable input])
    _ -> Left "missing envelope dispatch"
  (args,body) <- functionBodyNamed group "Protocol.decodeEnvelope" 2
  case (args,readerStatements body) of
    ([line,input], LetStmt _ (HsValBinds _ (XValBindsLR (NValBinds bindings []))) :
      BindStmt _ payload parse : BodyStmt _ first _ _ : BodyStmt _ second _ _ :
      rest@(BindStmt _ _ envelope : _))
      | [FunBind {fun_id=diagnose,fun_matches=MG _ local}] <- [v | (_,vs) <- bindings,L _ v <- vs]
      , [L _ Match {m_pats=parameters,m_grhss=message}] <- unLoc local
      , [reason] <- unLoc parameters
      , HsCase _ record _ <- stripExpression (unLoc envelope) -> do
          argument <- patternVariable reason
          let append a b = Primitive "GHC.Internal.Base.++" [a,b]
              shown = Primitive "GHC.Internal.Show.show" [variable line]
              rendered = append (Message "line ") (append shown (append (Message ": ") (variable argument)))
          format <- unguarded message
          expectRead "numbered diagnostic" format rendered
          value <- patternVariable payload
          expectRead "envelope value" record (variable value)
          presenceCode <- envelopeFields (unLoc diagnose,value) rest
          limit <- jsonResult (unLoc diagnose) input parse
          order <- traverse (jsonGuard (unLoc diagnose) value) [first,second]
          unless (sort order == ["1","2"]) (Left "missing JSON guard")
          case (mode,lower) of
            ("page-direction","0") | column == "0", separator == "0", leading == "0", label == "0", empty == "0", heading == "0", presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("page-direction\t" ++ axes)
            _ | axes /= "0" -> Left "changed vertical page axes"
            ("column-limit","0") | separator == "0", leading == "0", label == "0", empty == "0", heading == "0", presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("column-limit\t" ++ column)
            _ | column /= "0" -> Left "changed column limit"
            ("first-separator","0") | leading == "0", label == "0", empty == "0", heading == "0", presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("first-separator\t" ++ separator)
            _ | separator /= "0" -> Left "changed separator condition"
            ("leading-rule","0") | label == "0", empty == "0", heading == "0", presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("leading-rule\t" ++ leading)
            _ | leading /= "0" -> Left "changed leading rule"
            ("blank-label","0") | empty == "0", heading == "0", presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("blank-label\t" ++ label)
            _ | label /= "0" -> Left "changed blank label check"
            ("empty-spreads","0") | heading == "0", presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("empty-spreads\t" ++ empty)
            _ | empty /= "0" -> Left "changed spread check"
            ("heading-start","0") | presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("heading-start\t" ++ heading)
            _ | heading /= "0" -> Left "changed heading comparison"
            ("line-width",_) | presenceCode == "1", limit == "127", order == ["1","2"], width == "19" -> pure ("line-width\t" ++ lower)
            ("metadata","0") | limit == "127", order == ["1","2"], width == "19" -> pure ("metadata\t" ++ presenceCode)
            ("decimal","0") | presenceCode == "1", limit == "127", order == ["1","2"] -> pure ("decimal\t" ++ width)
            ("json","0") | presenceCode == "1", width == "19" -> pure ("json\t" ++ limit ++ concatMap ('\t':) order)
            _ -> Left "unexpected parser guard"
    _ -> Left "unsupported JSON validation sequence"

-- | Keep each case pattern with its guards and the selected result.
type EnvelopeArm = (LPat GhcRn, GRHSs GhcRn (LHsExpr GhcRn))

envelopeCase :: ReadTerm -> LHsExpr GhcRn -> Either String [EnvelopeArm]
envelopeCase expected expression = case stripExpression (unLoc expression) of
  HsCase _ input (MG _ alternatives) -> do
    expectRead "envelope case input" input expected
    traverse arm (unLoc alternatives)
  _ -> Left "expected an envelope case"
  where
    arm :: LMatch GhcRn (LHsExpr GhcRn) -> Either String EnvelopeArm
    arm (L _ Match {m_pats=patterns,m_grhss=rhs}) = case unLoc patterns of
      [item] -> pure (item,rhs)
      _ -> Left "expected a single case pattern"

constructorField :: String -> LPat GhcRn -> Either String (LPat GhcRn)
constructorField wanted (L _ (ParPat _ pattern)) = constructorField wanted pattern
constructorField wanted (L _ ConPat {pat_con=ctor,pat_args=PrefixCon [field]})
  | qualified (unWithUserRdr (unLoc ctor)) == wanted = pure field
constructorField wanted _ = Left ("expected a single field of " ++ wanted)

envelopeMember :: Name -> String -> ReadTerm
envelopeMember fields key = Primitive "GHC.Internal.List.lookup" [Message key,variable fields]

envelopeGuard :: Name -> String -> ReadTerm -> ReadTerm
envelopeGuard diagnose reason test = protocolTerm "ensure" [test,Bound diagnose [Message reason]]

envelopeFailure :: Name -> String -> EnvelopeArm -> Either String ()
envelopeFailure diagnose reason (L _ (WildPat _),rhs) = do
  rejected <- unguarded rhs
  expectRead reason rejected (Primitive "GHC.Internal.Data.Either.Left" [Bound diagnose [Message reason]])
envelopeFailure _ reason _ = Left ("missing fallback for " ++ reason)

rightField :: Name -> LHsExpr GhcRn -> Either String ()
rightField name expression =
  expectRead "returned field" expression (Primitive "GHC.Internal.Data.Either.Right" [variable name])

-- | The protocol and identifier cases both test a decoded string and return the same binding.
envelopeString :: (Name,Name) -> (String,String) -> (Name -> ReadTerm) -> LHsExpr GhcRn -> Either String ()
envelopeString (diagnose,fields) (key,reason) predicate expression = do
  cases <- envelopeCase (envelopeMember fields key) expression
  case cases of
    [(found,GRHSs {grhssGRHSs=guards,grhssLocalBinds=EmptyLocalBinds _}),failure]
      | [L _ (GRHS _ [L _ (BodyStmt _ condition _ _)] success)] <- NonEmpty.toList guards -> do
          name <- constructorField "GHC.Internal.Maybe.Just" found >>= constructorField "Protocol.StringValue" >>= patternVariable
          expectRead key condition (predicate name)
          rightField name success
          envelopeFailure diagnose reason failure
    _ -> Left ("missing string guard for " ++ key)

-- | Distinguish an absent request from a present value of the wrong type.
envelopeBody :: Name -> Name -> LHsExpr GhcRn -> Either String ()
envelopeBody diagnose fields expression = do
  cases <- envelopeCase (envelopeMember fields "request") expression
  case cases of
    [(L _ ConPat {pat_con=ctor,pat_args=PrefixCon []},missing),(found,success),bad]
      | qualified (unWithUserRdr (unLoc ctor)) == "GHC.Internal.Maybe.Nothing" -> do
          failure <- unguarded missing
          expectRead "missing request" failure (Primitive "GHC.Internal.Data.Either.Left" [Bound diagnose [Message "request is required"]])
          binding <- constructorField "GHC.Internal.Maybe.Just" found
          case unLoc binding of
            AsPat _ name pattern -> do
              child <- constructorField "Protocol.Object" pattern
              case unLoc child of
                WildPat _ -> unguarded success >>= rightField (unLoc name)
                _ -> Left "restricted request pattern"
            _ -> Left "missing request binding"
          envelopeFailure diagnose "request must be an object" bad
    _ -> Left "missing request cases"

hasCharacters :: Name -> ReadTerm
hasCharacters name = comparisonTerm "not" [Primitive "GHC.Internal.Data.Foldable.null" [variable name]]

-- | Inspect the operator only after resolving both applications of the presence test.
metadataComparison :: Name -> Name -> LHsExpr GhcRn -> Either String String
metadataComparison diagnose carries expression = do
  actual <- readTerm expression
  let member field = Bound carries [Message field]
      check op = envelopeGuard diagnose "expected and rules must occur together"
        (comparisonTerm op [member "expected",member "rules"])
  if actual == check "==" then pure "1"
  else if actual == check "/=" then pure "0"
  else Left "unknown field presence comparison"

-- | Check the result for the requested protocol after the rule list succeeds.
recordedFields :: (Name,Name) -> (Name,Name) -> LHsExpr GhcRn -> Either String ()
recordedFields (diagnose,fields) (version,body) expression = do
  cases <- envelopeCase (ReadPair (envelopeMember fields "rules") (envelopeMember fields "expected")) expression
  case cases of
    [(L _ (TuplePat _ [names,answer] Boxed),some),(L _ (WildPat _),other)] -> do
      labels <- constructorField "GHC.Internal.Maybe.Just" names >>= patternVariable
      result <- constructorField "GHC.Internal.Maybe.Just" answer >>= patternVariable
      let isParagraph = comparisonTerm "==" [variable version,Message "jlreq.conformance.paragraph/1"]
          paragraph = protocolTerm "suiteResponse" [variable result]
          document = protocolTerm "suiteDocument" [variable body,variable result]
      selectedChecks <- unguarded some
      case readerStatements selectedChecks of
        [BodyStmt _ first _ _,LastStmt _ second _ _] -> do
          expectRead "rule guard" first (envelopeGuard diagnose "invalid suite rules" (protocolTerm "suiteRules" [variable labels]))
          expectRead "response guard" second (envelopeGuard diagnose "invalid expected response" (Branch isParagraph paragraph document))
        _ -> Left "missing recording guards"
      skipped <- unguarded other
      expectRead "ordinary request" skipped (readPure (Primitive (qualified (getName unitDataCon)) []))
    _ -> Left "unexpected recording branch"

-- | Recover a constructor equation and its wildcard fallback without losing the binders.
recordedEquation :: HsGroup GhcRn -> String -> Int -> ReadTerm
  -> Either String ([LPat GhcRn],GRHSs GhcRn (LHsExpr GhcRn))
recordedEquation group function arity rejected =
  case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol." ++ function] of
    [[L _ Match {m_pats=patterns,m_grhss=rhs},L _ Match {m_pats=others,m_grhss=fallback}]]
      | length (unLoc patterns) == arity, length (unLoc others) == arity
      , all wildcard (unLoc others) -> do
          other <- unguarded fallback
          expectRead (function ++ " fallback") other rejected
          pure (unLoc patterns,rhs)
    _ -> Left ("unexpected cases for " ++ function)
  where
    wildcard (L _ (WildPat _)) = True
    wildcard _ = False

-- | Preserve the resolved comparison in a single guarded equation.
recordedGuard :: String -> GRHSs GhcRn (LHsExpr GhcRn) -> ReadTerm -> ReadTerm -> Either String ()
recordedGuard label GRHSs {grhssGRHSs=alternatives,grhssLocalBinds=EmptyLocalBinds _} predicate result =
  case NonEmpty.toList alternatives of
    [L _ (GRHS _ [L _ (BodyStmt _ guardExpr _ _)] expression)] -> do
      expectRead (label ++ " guard") guardExpr predicate
      expectRead (label ++ " result") expression result
    _ -> Left ("unsupported guard in " ++ label)
recordedGuard label _ _ _ = Left ("unexpected local definitions in " ++ label)

-- | Check the selectors of each typed field and the lookup used by the record traversal.
recordedContainers :: HsGroup GhcRn -> Either String ()
recordedContainers group = do
  check "everyItem" "Array" (\test items -> foldable "all" [variable test,variable items])
  check "oneOfNames" "StringValue" (\names label -> foldable "elem" [variable label,variable names])
  check "exactFields" "Object" fieldsTest
  (patterns,rhs) <- recordedEquation group "suiteOrdinal" 1 (readBoolean False)
  case patterns of
    [number] -> do
      n <- constructorField "Protocol.Number" number >>= patternVariable
      termBody <- unguarded rhs
      expectRead "ordinal" termBody (comparisonTerm ">=" [variable n,Decimal "0"])
    _ -> Left "missing ordinal"
  where
    foldable name = Primitive ("GHC.Internal.Data.Foldable." ++ name)
    check function kind expected = do
      (patterns,rhs) <- recordedEquation group function 2 (readBoolean False)
      case patterns of
        [parameter,argument] -> do
          first <- patternVariable parameter
          second <- constructorField ("Protocol." ++ kind) argument >>= patternVariable
          termBody <- unguarded rhs
          expectRead function termBody (expected first second)
        _ -> Left ("missing arguments of " ++ function)
    fieldsTest checks fields =
      let len x = foldable "length" [variable x]
          found = Primitive "GHC.Internal.List.lookup" [readParameter 0,variable fields]
          verify = Primitive "GHC.Internal.Data.Maybe.maybe" [readBoolean False,readParameter 1,found]
      in comparisonTerm "&&" [comparisonTerm "==" [len fields,len checks],
                               foldable "all" [ReadPairLambda verify,variable checks]]

-- | Resolve the two integer patterns and the relation supplied at the range call site.
recordedOffsets :: HsGroup GhcRn -> Either String ()
recordedOffsets group = do
  (patterns,rhs) <- recordedEquation group "orderedOffsets" 2 (readBoolean False)
  case patterns of
    [parameter,argument] -> do
      relation <- patternVariable parameter
      pair <- constructorField "Protocol.Array" argument
      case unLoc pair of
        ListPat _ [a,b] -> do
          start <- constructorField "Protocol.Number" a >>= patternVariable
          stop <- constructorField "Protocol.Number" b >>= patternVariable
          let lower = comparisonTerm "<=" [Decimal "0",variable start]
              ordered = comparisonTerm "<=" [variable start,variable stop]
              finalCheck = Bound relation [variable start,variable stop]
          termBody <- unguarded rhs
          expectRead "offset bounds" termBody (comparisonTerm "&&" [lower,comparisonTerm "&&" [ordered,finalCheck]])
        _ -> Left "expected exactly two offsets"
    _ -> Left "missing order relation"

-- | Preserve the inclusive integer interval and the single-character requirement.
recordedScalars :: HsGroup GhcRn -> Either String ()
recordedScalars group = do
  (patterns,rhs) <- recordedEquation group "integer" 3 (failure "Expected an integer within the allowed range.")
  case patterns of
    [lo,hi,number] -> do
      low <- patternVariable lo
      high <- patternVariable hi
      value <- constructorField "Protocol.Number" number >>= patternVariable
      let within = comparisonTerm "&&" [comparisonTerm "<=" [variable low,variable value],
                                       comparisonTerm "<=" [variable value,variable high]]
      recordedGuard "integer" rhs within (success value)
    _ -> Left "missing integer bounds"
  measure "positive" "1"
  measure "nonNegative" "0"
  (chars,guarded) <- recordedEquation group "scalarValue" 1 (failure "Expected one Unicode scalar.")
  case chars of
    [symbol] -> do
      list <- constructorField "Protocol.StringValue" symbol
      case unLoc list of
        ListPat _ [item] -> do
          c <- patternVariable item
          recordedGuard "scalar" guarded (protocolTerm "scalar" [variable c]) (success c)
        _ -> Left "expected one scalar"
    _ -> Left "missing symbol"
  where
    failure reason = Primitive "GHC.Internal.Data.Either.Left" [Message reason]
    success name = Primitive "GHC.Internal.Data.Either.Right" [variable name]
    measure name low = do
      (_,termBody) <- functionBodyNamed group ("Protocol." ++ name) 0
      expectRead name termBody (protocolTerm "integer" [Decimal low,Decimal "2147483647"])

-- | Resolve a required member or reject the lookup before invoking the field parser.
recordedLookup :: String -> Name -> ReadTerm -> Name -> ReadTerm
recordedLookup reason key check fields =
  let missing = Primitive "GHC.Internal.Data.Either.Left" [baseTerm "++" [Message reason,variable key]]
      found = Primitive "GHC.Internal.List.lookup" [variable key,variable fields]
  in Primitive "GHC.Internal.Data.Maybe.maybe" [missing,check,found]

-- | Sizes reuse the request object reader and its positive unit parser.
recordedSize :: HsGroup GhcRn -> Either String ()
recordedSize group = do
  let failure = Primitive "GHC.Internal.Data.Either.Left" [Message "Expected an object."]
  (patterns,rhs) <- recordedEquation group "object" 2 failure
  case patterns of
    [names,object] -> do
      allowed <- patternVariable names
      fields <- constructorField "Protocol.Object" object >>= patternVariable
      let key = Primitive "GHC.Internal.Data.Tuple.fst" []
          member = baseTerm "." [ReadSection (variable allowed),key]
          allKeys = Primitive "GHC.Internal.Data.Foldable.all" [member,variable fields]
      actions <- readerStatements <$> unguarded rhs
      case actions of
        [BodyStmt _ test _ _,LastStmt _ result _ _] -> do
          expectRead "size keys" test (protocolTerm "ensure" [allKeys,Message "Unknown object field."])
          expectRead "size object" result (readPure (variable fields))
        _ -> Left "missing size object guard"
    _ -> Left "missing allowed keys"
  (required,lookupBody) <- functionBodyNamed group "Protocol.required" 3
  case required of
    [key,check,fields] -> expectRead "required field" lookupBody (recordedLookup "Missing field: " key (variable check) fields)
    _ -> Left "missing required field"
  (arguments,body) <- functionBodyNamed group "Protocol.size" 1
  steps <- parserSteps body
  case (arguments,steps) of
    ([value],[BindStmt _ fieldPattern object,LastStmt _ result _ _]) -> do
      fields <- patternVariable fieldPattern
      let positive key = protocolTerm "required" [Message key,protocolTerm "positive" [],variable fields]
          first = readMap (Primitive "Model.Size" []) (positive "inline")
      expectRead "size members" object (protocolTerm "object" [ReadList [Message "inline",Message "block"],variable value])
      expectRead "two positive dimensions" result (baseTerm "<*>" [first,positive "block"])
    _ -> Left "unexpected size parser"

-- | Accept a frame only through the three names in the resolved table.
recordedFrame :: HsGroup GhcRn -> Either String ()
recordedFrame group = do
  let failure = Primitive "GHC.Internal.Data.Either.Left" [Message "Expected a string."]
  (patterns,rhs) <- recordedEquation group "stringValue" 1 failure
  case patterns of
    [string] -> do
      name <- constructorField "Protocol.StringValue" string >>= patternVariable
      body <- unguarded rhs
      expectRead "string value" body (Primitive "GHC.Internal.Data.Either.Right" [variable name])
    _ -> Left "missing string value"
  (arguments,body) <- functionBodyNamed group "Protocol.enum" 2
  steps <- parserSteps body
  case (arguments,steps) of
    ([choices,value],[BindStmt _ key text,LastStmt _ result _ _]) -> do
      name <- patternVariable key
      let right = Primitive "GHC.Internal.Data.Either.Right" []
      expectRead "enum string" text (protocolTerm "stringValue" [variable value])
      expectRead "enum member" result (recordedLookup "Unknown enum value: " name right choices)
    _ -> Left "unexpected enumeration parser"
  (_,table) <- functionBodyNamed group "Protocol.frame" 0
  let entry key constructor = ReadPair (Message key) (Primitive ("Model." ++ constructor) [])
      frames = [entry "full-em" "FullEm",entry "proportional" "Proportional",entry "half-em" "HalfEm"]
  expectRead "recorded frames" table (protocolTerm "enum" [ReadList frames])

-- | Keep each recorded key with the predicate to which the value flows.
predicateFields :: [(String,ReadTerm)] -> ReadTerm
predicateFields fields = ReadList [ReadPair (Message key) check | (key,check) <- fields]

recordedObject :: [(String,ReadTerm)] -> [ReadTerm] -> ReadTerm
recordedObject fields args = protocolTerm "exactFields" (predicateFields fields : args)

recordedName :: String -> ReadTerm
recordedName name = protocolTerm name []

recordedChoice :: [String] -> ReadTerm
recordedChoice names = protocolTerm "oneOfNames" [ReadList (map Message names)]

recordedItems :: String -> ReadTerm
recordedItems name = protocolTerm "everyItem" [recordedName name]

recordedOrder :: String -> ReadTerm
recordedOrder op = protocolTerm "orderedOffsets" [comparisonTerm op []]

recordedMeasure :: ReadTerm -> ReadTerm
recordedMeasure check = baseTerm "." [Primitive "GHC.Internal.Data.Either.isRight" [],check]

recordedSigned, recordedLength, recordedNumber :: ReadTerm
recordedSigned = recordedMeasure (protocolTerm "integer" [numberTerm "negate" [Decimal "2147483648"],Decimal "2147483647"])
recordedLength = recordedMeasure (recordedName "nonNegative")
recordedNumber = recordedName "suiteOrdinal"

-- | Check the shared field list and the singleton alternatives for the origin.
recordedPlacement :: HsGroup GhcRn -> Either String ()
recordedPlacement group = do
  (_,placement) <- functionBodyNamed group "Protocol.placementFields" 0
  expectRead "placement" placement (predicateFields
    [("inline",recordedSigned),("block",recordedSigned),("size",recordedMeasure (recordedName "size")),
     ("advance",recordedLength),("writing_mode",recordedChoice ["horizontal-tb","vertical-rl"]),
     ("transform",recordedChoice ["identity","rotate-clockwise","tate-chu-yoko"])])
  (_,cluster) <- functionBodyNamed group "Protocol.suiteCluster" 0
  let alternative key = recordedObject [(key,recordedNumber)] [readParameter 0]
      origin = ReadLambda 1 (comparisonTerm "||" [alternative "cluster",alternative "construct"])
      extra = predicateFields [("origin",origin),("frame",recordedMeasure (recordedName "frame")),
                              ("range",recordedOrder "<")]
      fields = baseTerm "++" [extra,recordedName "placementFields"]
  expectRead "recorded cluster" cluster (baseTerm "$" [recordedName "exactFields",fields])

-- | Select the empty range only when the symbol is not the null literal.
recordedAttachment :: HsGroup GhcRn -> Either String ()
recordedAttachment group = do
  (patterns,rhs) <- recordedEquation group "suiteAttachment" 1 (readBoolean False)
  body <- unguarded rhs
  case (patterns,stripExpression (unLoc body)) of
    ([L _ (AsPat _ value object)],HsLet _ local result) -> do
      fields <- constructorField "Protocol.Object" object >>= patternVariable
      bindings <- parserBindings local
      unless (length bindings == 2) (Left "unexpected symbol helpers")
      repeated <- parserHelper bindings "repeatedMark"
      symbol <- parserHelper bindings "symbolOk"
      case (repeated,symbol) of
        ((flag,[],test),(check,[arg],validation)) -> do
          let none = recordedName "Null"
              present = Primitive "GHC.Internal.Maybe.Just" [none]
              mark = Primitive "GHC.Internal.Data.Either.isRight" [protocolTerm "scalarValue" [variable arg]]
              valid = comparisonTerm "||" [comparisonTerm "==" [variable arg,none],mark]
              order = Branch (variable flag) (comparisonTerm "==" []) (comparisonTerm "<" [])
              extra = predicateFields [("construct",recordedNumber),("range",protocolTerm "orderedOffsets" [order]),
                                      ("symbol",variable check)]
              members = baseTerm "++" [extra,recordedName "placementFields"]
          expectRead "symbol presence" test (comparisonTerm "/=" [envelopeMember fields "symbol",present])
          expectRead "symbol value" validation valid
          expectRead "recorded attachment" result (protocolTerm "exactFields" [members,variable (unLoc value)])
        _ -> Left "unexpected symbol predicate"
    _ -> Left "missing attachment object"

-- | Retain both independent ordinals of a continuation and the null case.
recordedAddress :: HsGroup GhcRn -> Either String ()
recordedAddress group = case [unLoc cases | (name,MG _ cases) <- functions group,
                                           qualified name == "Protocol.suiteAddress"] of
  [[L _ Match {m_pats=absent,m_grhss=yes},L _ Match {m_pats=pair,m_grhss=rhs},
    L _ Match {m_pats=others,m_grhss=no}]]
    | [L _ ConPat {pat_con=ctor,pat_args=PrefixCon []}] <- unLoc absent
    , qualified (unWithUserRdr (unLoc ctor)) == "Protocol.Null"
    , [item] <- unLoc pair, [L _ (WildPat _)] <- unLoc others -> do
        empty <- unguarded yes
        expectRead "absent link" empty (readBoolean True)
        fallback <- unguarded no
        expectRead "address fallback" fallback (readBoolean False)
        fields <- constructorField "Protocol.Array" item
        case unLoc fields of
          ListPat _ [a,b] -> do
            p <- pageVariable a
            c <- pageVariable b
            valid <- unguarded rhs
            let ordinal value = protocolTerm "suiteOrdinal" [value]
            expectRead "continuation address" valid (pageBoth (ordinal p) (ordinal c))
          _ -> Left "expected an address pair"
  _ -> Left "unexpected address clauses"

-- | Keep the two link lookups and the Boolean pattern local to the table being checked.
fragmentChecks :: Name -> HsLocalBinds GhcRn -> Either String (ReadTerm,ReadTerm,ReadTerm)
fragmentChecks fields local = do
  (boolean,patterns,yes) <- foldEquation local "boolean" (readBoolean False)
  case patterns of
    [flag] -> do
      value <- constructorField "Protocol.Boolean" flag
      case unLoc value of
        WildPat _ -> expectRead "Boolean field" yes (readBoolean True)
        _ -> Left "expected both Boolean values"
    _ -> Left "unexpected Boolean arity"
  (other,args,prior) <- documentHelper local "other"
  (trailing,params,later) <- documentHelper local "trailing"
  unless (null args && null params) (Left "unexpected link parameters")
  let none = Primitive "GHC.Internal.Maybe.Just" [recordedName "Null"]
  expectRead "table predecessor" prior (comparisonTerm "/=" [envelopeMember fields "previous",none])
  expectRead "table successor" later (pageEq (envelopeMember fields "next") none)
  pure (variable boolean,variable other,variable trailing)

-- | Extract the polarity of the leading rule from the renamed equality section.
recordedTable :: HsGroup GhcRn -> Either String String
recordedTable group = do
  (patterns,rhs) <- recordedEquation group "suiteTable" 1 (readBoolean False)
  body <- unguarded rhs
  case (patterns,stripExpression (unLoc body)) of
    ([L _ (AsPat _ value object)],HsLet _ local result) -> do
      fields <- pageObject object
      (boolean,other,trailing) <- fragmentChecks fields local
      let a = readParameter 0
          b = readParameter 1
          range = pageBoth (comparisonTerm "<" [a,b]) (pageEq (comparisonTerm ">" [a,Decimal "0"]) other)
          valid = protocolTerm "orderedOffsets" [ReadLambda 2 range]
          link = recordedName "suiteAddress"
          flag required = ReadSection (protocolTerm "Boolean" [readBoolean required])
          table wanted = recordedObject
            [("anchor",recordedName "suiteMark"),("size",recordedMeasure (recordedName "size")),
             ("rows",valid),("previous",link),("next",link),("caption",Branch other (flag False) boolean),
             ("header",boolean),("leading_rule",flag wanted),("trailing_rule",Branch trailing (flag True) boolean)]
            [variable (unLoc value)]
      actual <- readTerm result
      if actual == table True then pure "0"
        else if actual == table False then pure "1"
        else Left "unexpected table fragment checks"
    _ -> Left "missing table field checks"

-- | Keep the page number and each note channel in the incoming row state.
data NoteRow = NoteRow
  { rowFields :: Name, rowKey :: ReadTerm, rowTop :: ReadTerm, rowAddress :: ReadTerm
  , rowMarks :: ReadTerm, rowBody :: ReadTerm, rowIds :: ReadTerm
  , rowMargin :: ReadTerm, rowEnding :: ReadTerm, rowParallel :: ReadTerm
  , rowPending :: ReadTerm, rowPageNumber :: ReadTerm }

-- | The text alternative binds the complete line and its field list to separate names.
data TextRow = TextRow
  { textRow :: NoteRow, textLine :: Name, textEnd :: ReadTerm, textSide :: ReadTerm
  , textPrior :: ReadTerm, textOpen :: ReadTerm, textMeasure :: ReadTerm, textBand :: ReadTerm }

noteMaybe :: ReadTerm -> ReadTerm -> ReadTerm
noteMaybe test value = Primitive "GHC.Internal.Data.Maybe.maybe" [readBoolean True,test,value]

notePresent :: ReadTerm -> ReadTerm
notePresent field = Primitive "GHC.Internal.Data.Maybe.isJust" [field]

noteAnd :: [ReadTerm] -> ReadTerm -> ReadTerm
noteAnd tests end = foldr pageBoth end tests

noteSet :: String -> [ReadTerm] -> ReadTerm
noteSet operation = Primitive ("Data.Set.Internal." ++ operation)

noteJust :: ReadTerm -> ReadTerm
noteJust value = Primitive "GHC.Internal.Maybe.Just" [value]

noteNumber :: LPat GhcRn -> Either String ReadTerm
noteNumber pat = constructorField "Protocol.Number" pat >>= pageVariable

noteBinder :: [ParserBinding] -> String -> ReadTerm -> Either String ReadTerm
noteBinder helpers name expected = do
  (binding,args,expression) <- parserHelper helpers name
  unless (null args) (Left ("unexpected arguments of " ++ name))
  expectRead name expression expected
  pure (variable binding)

noteElsewhere :: NoteRow -> ReadTerm -> ReadTerm
noteElsewhere row = noteMaybe (PartLambda 3 (comparisonTerm "/=" [readParameter 0,rowAddress row]))

-- | A tuple selector must bind exactly one component of the six-field part.
partSelector :: [LPat GhcRn] -> Either String (Int,Name)
partSelector fields = case [(i,unLoc name) | (i,L _ (VarPat _ name)) <- zip [0..] fields] of
  [(index,binding)] | length fields == 6, all simple fields -> pure (index,binding)
  _ -> Left "unexpected note part selector"
  where
    simple (L _ (VarPat _ _)) = True
    simple (L _ (WildPat _)) = True
    simple _ = False

-- | Only a missing successor closes a previously opened part.
notePredicates :: HsGroup GhcRn -> Either String ()
notePredicates group = do
  (_,closed) <- functionBodyNamed group "Protocol.closedPart" 0
  let test = PartLambda 4 (pageEq (readParameter 0) (recordedName "Null"))
  expectRead "closed part" closed (Primitive "GHC.Internal.Data.Maybe.maybe" [readBoolean True,test])
  noteRule group True
  noteRule group False

-- | Distinguish the axis and keep the widened sum on the correct side of the limit.
noteRule :: HsGroup GhcRn -> Bool -> Either String ()
noteRule group side = do
  let (name,axis) = if side then ("recordedSideRule","x") else ("recordedRule","y")
  (patterns,rhs) <- recordedEquation group name 2 (readBoolean False)
  expression <- unguarded rhs
  case patterns of
    [position,L _ (AsPat _ value object)] -> do
      top <- pageVariable position
      fields <- pageObject object
      arms <- envelopeCase (ReadPair (envelopeMember fields axis) (envelopeMember fields "thickness")) expression
      case arms of
        [(L _ (TuplePat _ [one,two] Boxed),result),(L _ (WildPat _),other)] -> do
          coord <- constructorField "GHC.Internal.Maybe.Just" one >>= noteNumber
          width <- constructorField "GHC.Internal.Maybe.Just" two >>= noteNumber
          let dimension = recordedMeasure (recordedName "positive")
              shape = recordedObject [("x",recordedLength),("y",recordedLength),
                                      ("length",dimension),("thickness",dimension)] [variable (unLoc value)]
              edge = pagePlus coord width
              bounded = comparisonTerm "<=" [edge,Decimal "2147483647"]
              bounds = if side then [comparisonTerm ">=" [coord,top],bounded] else [comparisonTerm "<=" [edge,top]]
          unguarded result >>= \answer -> expectRead name answer (noteAnd bounds shape)
          unguarded other >>= \answer -> expectRead "invalid separator" answer (readBoolean False)
        _ -> Left "unexpected separator alternatives"
    _ -> Left "unexpected separator arguments"

-- | Retain the choice of channel, field count and both optional positive lengths.
textAlternative :: NoteRow -> LHsExpr GhcRn -> Either String String
textAlternative row expression = case readerStatements expression of
  [BindStmt _ (L _ (AsPat _ payload object)) target,LetStmt _ local,BodyStmt _ order _ _,
   BodyStmt _ checked _ _,LastStmt _ select _ _] -> do
    line <- pageObject object
    let field = envelopeMember (rowFields row)
        present = notePresent . field
        maybeLength = noteMaybe (recordedMeasure (recordedName "positive"))
        count value = Primitive "GHC.Internal.Enum.fromEnum" [notePresent value]
    expectRead "text line" target (field "line")
    helpers <- parserBindings local
    unless (length helpers == 8) (Left "unexpected text row bindings")
    ending <- noteBinder helpers "end" (present "endnote")
    side <- noteBinder helpers "side" (present "sidenote")
    band <- noteBinder helpers "band" (present "parallel_note")
    let key = Branch band (Message "parallel_note")
                (Branch ending (Message "endnote") (Branch side (Message "sidenote") (Message "footnote")))
    note <- noteBinder helpers "note" (Primitive "GHC.Internal.List.lookup" [key,variable (rowFields row)])
    prior <- noteBinder helpers "prior" (Branch band (rowParallel row) (Branch ending (rowEnding row) (rowMargin row)))
    expectRead "parallel note order" order (pageGuard (comparisonTerm "||" [band,noteElsewhere row (rowParallel row)]))
    opened <- noteBinder helpers "bodyOpen" (noteElsewhere row (rowMargin row))
    width <- noteBinder helpers "measure" (field "measure")
    extra <- noteBinder helpers "interlinear" (field "interlinear_before")
    let size = foldl pagePlus (Decimal "6") (map count [note,width,extra])
        valid = noteAnd [protocolTerm "suiteLine" [variable (unLoc payload)],maybeLength width,maybeLength extra]
                        (pageEq (pageLength (variable (rowFields row))) size)
    expectRead "line shape" checked (pageGuard valid)
    arms <- envelopeCase note select
    case arms of
      [(L _ ConPat {pat_con=ctor,pat_args=PrefixCon []},plain),(attached,part),(L _ (WildPat _),other)]
        | qualified (unWithUserRdr (unLoc ctor)) == "GHC.Internal.Maybe.Nothing" -> do
          let text = TextRow row line ending side prior opened width band
          fields <- constructorField "GHC.Internal.Maybe.Just" attached >>= pageObject
          unguarded other >>= \answer -> expectRead "malformed note" answer (Primitive "GHC.Internal.Maybe.Nothing" [])
          unguarded plain >>= bodyAlternative text
          unguarded part >>= noteAlternative text fields
      _ -> Left "unexpected note alternatives"
  _ -> Left "unexpected text fields"

-- | The comprehension projects the first byte of each cluster with the same block name.
clusterMarks :: (ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String ()
clusterMarks (key,source) expression = case stripExpression (unLoc expression) of
  HsDo _ ListComp statements
    | [BindStmt _ object items,BindStmt _ some ranges,LastStmt _ pair _ _] <- map unLoc (unLoc statements) -> do
        cell <- pageObject object
        bounds <- constructorField "GHC.Internal.Maybe.Just" some >>= constructorField "Protocol.Array"
        expectRead "cluster source" items source
        expectRead "cluster offsets" ranges (ReadList [envelopeMember cell "range"])
        case unLoc bounds of
          ListPat _ [a,L _ (WildPat _)] -> do
            start <- noteNumber a
            expectRead "cluster start" pair (ReadPair key start)
          _ -> Left "unexpected cluster interval"
  _ -> Left "unexpected cluster comprehension"

-- | A body line extends both source sets while retaining any pending margin note.
bodyAlternative :: TextRow -> LHsExpr GhcRn -> Either String ()
bodyAlternative text expression = case readerStatements expression of
  [BodyStmt _ test _ _,BindStmt _ array target,LetStmt _ local,LastStmt _ result _ _] -> do
    let row = textRow text
        key = rowKey row
        fresh = noteSet "notMember" [key,rowIds row]
        closed = protocolTerm "closedPart" [rowEnding row]
    expectRead "body line" test (pageGuard (noteAnd [fresh,textOpen text] closed))
    clusters <- constructorField "Protocol.Array" array >>= pageVariable
    expectRead "clusters" target (envelopeMember (textLine text) "clusters")
    bindings <- parserBindings local
    case bindings of
      [(name,[],starts)] -> do
        clusterMarks (key,clusters) starts
        let marks = noteSet "union" [rowMarks row,noteSet "fromList" [variable name]]
            names = noteSet "insert" [key,rowBody row]
            missing = Primitive "GHC.Internal.Maybe.Nothing" []
            onPage = ReadLambda 1 (ReadPair (rowPageNumber row) (readParameter 0))
            resolved = Primitive "GHC.Internal.Base.map" [onPage,variable name]
            waiting = noteSet "difference" [rowPending row,noteSet "fromList" [resolved]]
        expectRead "body sources" result
          (readPure (RecordTuple [marks,names,rowIds row,rowMargin row,missing,rowParallel row,waiting]))
      _ -> Left "unexpected cluster mark binding"
  _ -> Left "unexpected body alternative"

-- | Retain the first byte, incoming link and change of column for the same mark.
data LinkedNote = LinkedNote
  { noteText :: TextRow, noteStart :: ReadTerm, noteLink :: ReadTerm
  , noteBack :: ReadTerm, noteFirst :: ReadTerm }

-- | A continuation uses the old and new addresses in opposite directions.
priorPart :: LinkedNote -> LHsExpr GhcRn -> Either String ()
priorPart note expression = do
  let text = noteText note
      row = textRow text
      key = rowKey row
      link = noteLink note
      start = noteStart note
      none = recordedName "Null"
      address at = Branch (noteFirst note) at none
  arms <- envelopeCase (textPrior text) expression
  case arms of
    [(previous,matched),(L _ (WildPat _),fresh)] -> do
      part <- constructorField "GHC.Internal.Maybe.Just" previous
      case unLoc part of
        TuplePat _ [identifier,ref,stop,here,after,L _ (WildPat _)] Boxed -> do
          prior <- pageVariable identifier
          mark <- pageVariable ref
          byte <- pageVariable stop
          old <- pageVariable here
          next <- pageVariable after
          let checks = [pageEq mark link,pageEq byte start,pageEq next (address (rowAddress row))]
              reciprocal = pageEq (noteBack note) (address old)
          recordedGuard "note continuation" matched (pageEq prior key) (pageGuard (noteAnd checks reciprocal))
          let unused set = noteSet "notMember" [key,set]
              origin = [protocolTerm "closedPart" [textPrior text],pageEq start (Decimal "0"),
                        pageEq (noteBack note) none,unused (rowBody row),unused (rowIds row)]
          result <- unguarded fresh
          let parity = Primitive "GHC.Internal.Real.mod" [rowPageNumber row,Decimal "2"]
              facing = pageBoth (textBand text) (pageEq parity (Decimal "0"))
              found = comparisonTerm "||" [noteSet "member" [link,rowMarks row],facing]
          expectRead "fresh note" result (pageGuard (noteAnd origin found))
        _ -> Left "missing prior note fields"
    _ -> Left "unexpected prior note alternatives"

-- | A margin separator is required exactly on a change of address.
marginPart :: LinkedNote -> Name -> LHsExpr GhcRn -> Either String String
marginPart note fields expression = case readerStatements expression of
  [BodyStmt _ same _ _,BindStmt _ pattern target,BindStmt _ left position,BindStmt _ block depth,
   BodyStmt _ extent _ _,LetStmt _ local,LastStmt _ result _ _] -> do
    let text = noteText note
        row = textRow text
        side = textSide text
        was = PartLambda 5 (pageEq (readParameter 0) side)
    expectRead "margin kind" same (pageGuard (noteMaybe was (rowMargin row)))
    rule <- pageVariable pattern
    x <- noteNumber left
    size <- noteNumber block
    expectRead "separator" target (envelopeMember fields "rule")
    expectRead "sidenote origin" position (envelopeMember (rowFields row) "x")
    expectRead "sidenote depth" depth (envelopeMember (textLine text) "block_extent")
    let edge = pagePlus x size
        valid = pageBoth (comparisonTerm ">" [size,Decimal "0"]) (comparisonTerm "<=" [edge,Decimal "2147483647"])
    expectRead "sidenote edge" extent (pageGuard (comparisonTerm "||" [pageNot side,valid]))
    bindings <- parserBindings local
    case bindings of
      [(check,[],choice)] -> do
        let vertical = protocolTerm "recordedSideRule" [edge]
            horizontal = protocolTerm "recordedRule" [rowTop row]
            count = pageEq (pageLength (variable fields)) (Decimal "4")
            conditional predicate = Branch predicate (Bound check [rule]) (pageEq rule (recordedName "Null"))
            guardRule predicate = pageGuard (pageBoth count (conditional predicate))
            first = noteFirst note
        expectRead "separator axis" choice (Branch side vertical horizontal)
        test <- readTerm result
        if test == guardRule first then pure "0"
          else if test == guardRule (pageNot first) then pure "1"
          else Left "unexpected separator condition"
      _ -> Left "unexpected separator bindings"
  _ -> Left "unexpected margin note actions"

-- | An endnote requires a measure and no rule, with no change to the margin channel.
noteShape :: LinkedNote -> Name -> LHsExpr GhcRn -> Either String String
noteShape note fields choice = case stripExpression (unLoc choice) of
  HsIf _ condition yes no -> do
    let text = noteText note
        shape = pageEq (pageLength (variable fields)) (Decimal "3")
        checks = noteAnd [shape,textOpen text] (notePresent (textMeasure text))
        height = envelopeMember (textLine text) "block_extent"
        positive = Primitive "GHC.Internal.Data.Maybe.maybe"
          [readBoolean False,recordedMeasure (recordedName "positive"),height]
    expectRead "parallel note flag" condition (textBand text)
    expectRead "parallel note fields" yes (pageGuard (noteAnd [shape,notePresent (textMeasure text)] positive))
    case stripExpression (unLoc no) of
      HsIf _ ending final margin -> do
        expectRead "endnote flag" ending (textEnd text)
        expectRead "endnote fields" final (pageGuard checks)
        marginPart note fields margin
      _ -> Left "missing endnote fields"
  _ -> Left "missing note shape choice"

-- | Bind each projected interval, mark and continuation to the values used in the final tuple.
noteAlternative :: TextRow -> Name -> LHsExpr GhcRn -> Either String String
noteAlternative text fields expression = case readerStatements expression of
  [BindStmt _ array interval,BindStmt _ (L _ (AsPat _ mark descriptor)) target,
   BindStmt _ name label,BindStmt _ number offset,BindStmt _ before incoming,BindStmt _ later outgoing,
   LetStmt _ local,BodyStmt _ valid _ _,BodyStmt _ shape _ _,BodyStmt _ prior _ _,
   LetStmt _ update,LastStmt _ result _ _] -> do
    pair <- constructorField "Protocol.Array" array
    (start,stop) <- case unLoc pair of
      ListPat _ [a,b] -> (,) <$> noteNumber a <*> noteNumber b
      _ -> Left "missing note byte interval"
    anchor <- pageObject descriptor
    identifier <- constructorField "Protocol.StringValue" name >>= pageVariable
    byte <- noteNumber number
    previous <- pageVariable before
    next <- pageVariable later
    expectRead "note interval" interval (envelopeMember (textLine text) "range")
    expectRead "note mark" target (envelopeMember fields "anchor")
    expectRead "marked block" label (envelopeMember anchor "block_id")
    expectRead "marked offset" offset (envelopeMember anchor "offset")
    expectRead "previous" incoming (envelopeMember fields "previous")
    expectRead "next" outgoing (envelopeMember fields "next")
    let row = textRow text
        address part = protocolTerm "suiteAddress" [part]
        source = protocolTerm "suiteMark" [variable (unLoc mark)]
    bindings <- parserBindings local
    unless (length bindings == 2) (Left "unexpected link bindings")
    link <- noteBinder bindings "link" (ReadPair identifier byte)
    first <- noteBinder bindings "first" (noteElsewhere row (textPrior text))
    expectRead "note addresses" valid (pageGuard (noteAnd [source,address previous] (address next)))
    let note = LinkedNote text start link previous first
    polarity <- noteShape note fields shape
    priorPart note prior
    helpers <- parserBindings update
    unless (length helpers == 3) (Left "unexpected part binding")
    let members = [rowKey row,link,stop,rowAddress row,next,textSide text]
    piece <- noteBinder helpers "piece" (noteJust (RecordTuple members))
    let changed = PartLambda 0 (comparisonTerm "/=" [readParameter 0,rowKey row])
    fresh <- noteBinder helpers "fresh" (noteMaybe changed (textPrior text))
    let needed = noteAnd [textBand text,fresh] (noteSet "notMember" [link,rowMarks row])
        due = ReadPair (pagePlus (rowPageNumber row) (Decimal "1")) link
        add = noteSet "insert" [due,rowPending row]
    waiting <- noteBinder helpers "waiting" (Branch needed add (rowPending row))
    let ids = noteSet "insert" [rowKey row,rowIds row]
        margin = Branch (comparisonTerm "||" [textEnd text,textBand text]) (rowMargin row) piece
        ending = Branch (textEnd text) piece (rowEnding row)
        parallel = Branch (textBand text) piece (rowParallel row)
    expectRead "updated note state" result
      (readPure (RecordTuple [rowMarks row,rowBody row,ids,margin,ending,parallel,waiting]))
    pure polarity
  _ -> Left "unexpected note reader"

-- | The object alternatives leave both note channels and all collected marks alone.
objectCases :: (ReadTerm,NoteRow) -> LHsExpr GhcRn -> Either String String
objectCases (state,context) expression = do
  let row = rowFields context
  arms <- envelopeCase (ReadPair (envelopeMember row "illustration") (envelopeMember row "table")) expression
  case arms of
    [(L _ (TuplePat _ [plate,L _ (WildPat _)] Boxed),picture),
     (L _ (TuplePat _ [L _ (WildPat _),table] Boxed),fragment),
     (L _ (WildPat _),other)] -> do
       check "suitePicture" plate picture
       check "suiteTable" table fragment
       unguarded other >>= textAlternative context
    _ -> Left "unexpected object alternatives"
  where
    check name pattern rhs = do
      field <- constructorField "GHC.Internal.Maybe.Just" pattern >>= pageVariable
      let count = pageEq (pageLength (variable (rowFields context))) (Decimal "6")
          test = pageGuard (pageBoth count (protocolTerm name [field]))
      result <- unguarded rhs
      expectRead name result (readThen test (readPure state))

-- | Preserve both nonnegative page coordinates before selecting the object kind.
objectRows :: HsGroup GhcRn -> Either String String
objectRows group = do
  (patterns,rhs) <- recordedEquation group "recordedRow" 2 (Primitive "GHC.Internal.Maybe.Nothing" [])
  body <- unguarded rhs
  case (patterns,readerStatements body) of
    ([L _ (AsPat _ state (L _ (TuplePat _ [marks,bodyNames,notes,margin,ending,parallel,pending] Boxed))),object],
     [BindStmt _ name target,BindStmt _ (L _ (AsPat _ page number)) pageField,BindStmt _ col columnField,
      BindStmt _ y yField,BodyStmt _ check _ _,LetStmt _ local,LastStmt _ select _ _]) -> do
        row <- pageObject object
        key <- constructorField "Protocol.StringValue" name >>= pageVariable
        let p = variable (unLoc page)
        leaf <- noteNumber number
        c <- pageVariable col
        top <- constructorField "Protocol.Number" y >>= pageVariable
        expectRead "row name" target (envelopeMember row "block_id")
        expectRead "row page" pageField (envelopeMember row "page")
        expectRead "row column" columnField (envelopeMember row "column")
        expectRead "row origin" yField (envelopeMember row "y")
        let depth = protocolTerm "nonNegative" [protocolTerm "Number" [top]]
            yOk = Primitive "GHC.Internal.Data.Either.isRight" [depth]
            xOk = Primitive "GHC.Internal.Data.Maybe.maybe" [readBoolean False,recordedLength,envelopeMember row "x"]
        expectRead "object row" check (pageGuard (pageBoth (pageNot (pageNull key)) (pageBoth yOk xOk)))
        helpers <- parserBindings local
        case helpers of
          [(binding,[],address)] -> do
            expectRead "row address" address (protocolTerm "Array" [ReadList [p,c]])
            context <- NoteRow row key top (variable binding) <$> pageVariable marks <*> pageVariable bodyNames
              <*> pageVariable notes <*> pageVariable margin <*> pageVariable ending
              <*> pageVariable parallel <*> pageVariable pending <*> pure leaf
            objectCases (variable (unLoc state),context) select
          _ -> Left "unexpected row address"
    _ -> Left "unexpected row prelude"

-- | Read the constructors used by the two object alternatives of the row fold.
recordedObjects :: HsGroup GhcRn -> Either String (String,String)
recordedObjects group = do
  notePredicates group
  separator <- objectRows group
  recordedAddress group
  (_,mark) <- functionBodyNamed group "Protocol.suiteMark" 0
  expectRead "anchor" mark (recordedObject [("block_id",recordedName "hasText"),("offset",recordedNumber)] [])
  (_,picture) <- functionBodyNamed group "Protocol.suitePicture" 0
  let places = recordedChoice ["after-reference","column-foot","next-column","inline-start","inline-end"]
  expectRead "picture" picture (recordedObject
    [("anchor",recordedName "suiteMark"),("size",recordedMeasure (recordedName "size")),("placement",places)] [])
  leading <- recordedTable group
  pure (leading,separator)

-- | Keep the exact binder of each local fold and the final wildcard equation.
type FoldEquation = (Name,[LPat GhcRn],LHsExpr GhcRn)

foldEquation :: HsLocalBinds GhcRn -> String -> ReadTerm -> Either String FoldEquation
foldEquation (HsValBinds _ (XValBindsLR (NValBinds bindings []))) wanted fallback =
  case [(unLoc name,unLoc matches) | (NonRecursive,values) <- bindings,
          L _ FunBind {fun_id=name,fun_matches=MG _ matches} <- values, occurrence (unLoc name) == wanted] of
    [(name,[L _ Match {m_pats=params,m_grhss=rhs},L _ Match {m_pats=other,m_grhss=bad}])]
      | length (unLoc params) == length (unLoc other), all wildcard (unLoc other) -> do
          failure <- unguarded bad
          expectRead (wanted ++ " fallback") failure fallback
          (,,) name (unLoc params) <$> unguarded rhs
    _ -> Left ("missing page fold " ++ wanted)
  where
    wildcard (L _ (WildPat _)) = True
    wildcard _ = False
foldEquation _ _ _ = Left "unexpected page fold declarations"

-- | Name the resolved operators common to the three folds.
pageGuard, pageNot, pageNull, pageLength, pageNumber :: ReadTerm -> ReadTerm
pageGuard predicate = Primitive "GHC.Internal.Control.Monad.guard" [predicate]
pageNot predicate = comparisonTerm "not" [predicate]
pageNull predicate = Primitive "GHC.Internal.Data.Foldable.null" [predicate]
pageLength predicate = Primitive "GHC.Internal.Data.Foldable.length" [predicate]
pageNumber predicate = Primitive "GHC.Internal.Maybe.Just" [protocolTerm "Number" [predicate]]

pageBoth, pageEq, pageAll, pagePlus :: ReadTerm -> ReadTerm -> ReadTerm
pageBoth a b = comparisonTerm "&&" [a,b]
pageEq a b = comparisonTerm "==" [a,b]
pageAll a b = Primitive "GHC.Internal.Data.Foldable.all" [a,b]
pagePlus a b = numberTerm "+" [a,b]

pageFold :: ReadTerm -> ReadTerm -> ReadTerm -> ReadTerm
pageFold step initial items = Primitive "GHC.Internal.Control.Monad.foldM" [step,initial,items]

pageObject :: LPat GhcRn -> Either String Name
pageObject pat = constructorField "Protocol.Object" pat >>= patternVariable

pageVariable :: LPat GhcRn -> Either String ReadTerm
pageVariable pat = variable <$> patternVariable pat

-- | Follow both folds through the final suffix check and both note channels.
recordedPartition :: HsGroup GhcRn -> Either String String
recordedPartition group = case [unLoc defs | (name,MG _ defs) <- functions group,
                                              qualified name == "Protocol.recordedLayout"] of
  [[L _ Match {m_pats=params,m_grhss=rhs}]] -> do
    body <- directResult rhs
    let local = grhssLocalBinds rhs
        missing = Primitive "GHC.Internal.Maybe.Nothing" []
        empty = Primitive "Data.Set.Internal.empty" []
        closed value = protocolTerm "closedPart" [value]
    spread@(spreadName,_,_) <- foldEquation local "spreadPart" missing
    page@(pageName,_,_) <- foldEquation local "pagePart" missing
    column@(columnName,_,_) <- foldEquation local "columnPart" missing
    case (unLoc params,readerStatements body) of
      ([ss,rs],
       [BindStmt _ (L _ (TuplePat _ [L _ (WildPat _),L _ (WildPat _),L _ (WildPat _),suffix] Boxed)) pages,
        BodyStmt _ final _ _,
        BindStmt _ (L _ (TuplePat _ [L _ (WildPat _),L _ (WildPat _),L _ (WildPat _),m,e,p,w] Boxed)) notes,
        LastStmt _ done _ _]) -> do
          spreads <- pageVariable ss
          rows <- pageVariable rs
          rest <- pageVariable suffix
          margin <- pageVariable m
          ending <- pageVariable e
          parallel <- pageVariable p
          pending <- pageVariable w
          let initial = RecordTuple [Decimal "1",recordedName "Null",Decimal "0",rows]
              numbered = Primitive "GHC.Internal.List.zip" [Indices (Decimal "0"),spreads]
              sources = RecordTuple [empty,empty,empty,missing,missing,missing,empty]
          expectRead "spread fold" pages (pageFold (variable spreadName) initial numbered)
          expectRead "remaining rows" final (pageGuard (pageNull rest))
          expectRead "note fold" notes (pageFold (recordedName "recordedRow") sources rows)
          expectRead "closed note channels" done
            (pageGuard (noteAnd [closed margin,closed ending,closed parallel] (noteSet "null" [pending])))
          spreadStep pageName spread
          columnStep column
          pageStep columnName page
      _ -> Left "changed document folds"
  _ -> Left "missing recorded layout"

-- | Each numbered spread supplies its index and the previous state to the page fold.
spreadStep :: Name -> FoldEquation -> Either String ()
spreadStep page (_,patterns,body) = case (patterns,readerStatements body) of
  ([seed,L _ (TuplePat _ [key,object] Boxed)],
   [BindStmt _ array getPages,BodyStmt _ test _ _,LastStmt _ result _ _]) -> do
     state <- pageVariable seed
     index <- pageVariable key
     fields <- pageObject object
     pages <- constructorField "Protocol.Array" array >>= pageVariable
     let count = pageEq (pageLength (variable fields)) (Decimal "2")
         correct = pageEq (envelopeMember fields "index") (pageNumber index)
     expectRead "spread pages" getPages (envelopeMember fields "pages")
     expectRead "nonempty spread" test (pageGuard (pageBoth count (pageBoth correct (pageNot (pageNull pages)))))
     expectRead "page fold" result (pageFold (Bound page [index]) state pages)
  _ -> Left "unsupported spread fold"

-- | Resolve the pair from genericSplitAt and the predicate over the prefix.
rowGroup :: HsLocalBinds GhcRn -> (ReadTerm,ReadTerm,ReadTerm,ReadTerm)
         -> Either String (Name,ReadTerm,ReadTerm)
rowGroup local@(HsValBinds _ (XValBindsLR (NValBinds bindings []))) (page,index,count,rows)
  | [L _ PatBind {pat_lhs=L _ (TuplePat _ [prefix,suffix] Boxed),pat_rhs=pair}] <-
      [v | (NonRecursive,values) <- bindings, v@(L _ PatBind {}) <- values] = do
      split <- unguarded pair
      expectRead "column prefix" split (Primitive "GHC.Internal.Data.OldList.genericSplitAt" [count,rows])
      (belongs,params,test) <- foldEquation local "belongs" (readBoolean False)
      case params of
        [object] -> do
          row <- pageObject object
          let matches key value = pageEq (envelopeMember row key) (pageNumber value)
          expectRead "column address" test (pageBoth (matches "page" page) (matches "column" index))
          (,,) belongs <$> pageVariable prefix <*> pageVariable suffix
        _ -> Left "missing row object"
rowGroup _ _ = Left "missing column split"

-- | The lower bound can skip empty columns but the global cursor is exact.
columnStep :: FoldEquation -> Either String ()
columnStep (_,patterns,body) = case (patterns,readerStatements body) of
  ([n,L _ (TuplePat _ [low,offset,rest] Boxed),object],
   [BindStmt _ number key,BindStmt _ array endpoints,BodyStmt _ order _ _,
    LetStmt _ local,BodyStmt _ full _ _,LastStmt _ advance _ _]) -> do
      page <- pageVariable n
      lower <- pageVariable low
      cursor <- pageVariable offset
      rows <- pageVariable rest
      fields <- pageObject object
      expectRead "column index" key (envelopeMember fields "index")
      expectRead "column range" endpoints (envelopeMember fields "lines")
      let integer pat = constructorField "Protocol.Number" pat >>= pageVariable
      index <- integer number
      pair <- constructorField "Protocol.Array" array
      case unLoc pair of
        ListPat _ [first,lastPat] -> do
          start <- integer first
          stop <- integer lastPat
          let size = pageEq (pageLength (variable fields)) (Decimal "2")
              bounds = pageBoth (pageEq start cursor) (comparisonTerm "<" [start,stop])
              amount = numberTerm "-" [stop,start]
          expectRead "column order" order (pageGuard (pageBoth size (pageBoth (comparisonTerm "<=" [lower,index]) bounds)))
          (belongs,items,remaining) <- rowGroup local (page,index,amount,rows)
          let complete = pageEq (Primitive "GHC.Internal.Real.toInteger" [pageLength items]) amount
          expectRead "complete column" full (pageGuard (pageBoth complete (pageAll (variable belongs) items)))
          expectRead "next column" advance (readPure (Triple (pagePlus index (Decimal "1")) stop remaining))
        _ -> Left "missing column endpoints"
  _ -> Left "unsupported column fold"

-- | A list comprehension may select only the two optional page labels.
labelComprehension :: Name -> LHsExpr GhcRn -> Either String ()
labelComprehension fields expression = case stripExpression (unLoc expression) of
  HsDo _ ListComp statements
    | [BindStmt _ (L _ (TuplePat _ [key,item] Boxed)) source,BodyStmt _ test _ _,LastStmt _ result _ _]
        <- map unLoc (unLoc statements) -> do
        name <- pageVariable key
        value <- pageVariable item
        expectRead "page fields" source (variable fields)
        let keys = ReadList (map Message ["running_head","page_number"])
        expectRead "page label names" test (Primitive "GHC.Internal.Data.Foldable.elem" [name,keys])
        expectRead "page label value" result value
  _ -> Left "unexpected label comprehension"

-- | Inspect the coordinate parser and return the polarity of the empty column test.
pageLabels :: (Name,ReadTerm) -> HsLocalBinds GhcRn -> LHsExpr GhcRn -> Either String (ReadTerm,String)
pageLabels (fields,columns) local expression = do
  helpers <- parserBindings local
  (labels,_,select) <- parserHelper helpers "labels"
  (coordinate,_,bounds) <- parserHelper helpers "coordinate"
  (valid,_,shape) <- parserHelper helpers "valid"
  unless (length helpers == 3 && all (\(_,params,_) -> null params) helpers) (Left "changed label helpers")
  labelComprehension fields select
  expectRead "label coordinate" bounds recordedSigned
  let mode = recordedChoice ["horizontal-tb","vertical-rl"]
      axis = variable coordinate
      items = variable labels
      present test = comparisonTerm "||" [pageNull items,test]
      checked test = pageGuard (pageBoth (present test) (pageAll (variable valid) items))
  expectRead "page label" shape (recordedObject [("text",recordedName "hasText"),
    ("size",recordedMeasure (recordedName "size")),("writing_mode",mode),("x",axis),("y",axis)] [])
  predicate <- readTerm expression
  case () of
    _ | predicate == checked (pageNot (pageNull columns)) -> pure (items,"0")
      | predicate == checked (pageNull columns) -> pure (items,"1")
      | otherwise -> Left "unexpected label validation"

-- | Validate the cursor handoff across pages and the reset of the physical column bound.
pageStep :: Name -> FoldEquation -> Either String String
pageStep column (_,patterns,body) = case (patterns,readerStatements body) of
  ([key,L _ (TuplePat _ [number,prior,offset,rest] Boxed),object],
   [BindStmt _ physical getSide,BindStmt _ array getColumns,LetStmt _ local,BodyStmt _ printed _ _,
    BodyStmt _ progression _ _,BindStmt _ (L _ (TuplePat _ [L _ (WildPat _),at,suffix] Boxed)) foldColumns,
    LastStmt _ advance _ _]) -> do
      spread <- pageVariable key
      page <- pageVariable number
      previous <- pageVariable prior
      cursor <- pageVariable offset
      rows <- pageVariable rest
      fields <- pageObject object
      side <- pageVariable physical
      columns <- constructorField "Protocol.Array" array >>= pageVariable
      finish <- pageVariable at
      remaining <- pageVariable suffix
      expectRead "page side" getSide (envelopeMember fields "side")
      expectRead "page columns" getColumns (envelopeMember fields "columns")
      (labels,operator) <- pageLabels (fields,columns) local printed
      let count = pageEq (pageLength (variable fields)) (pagePlus (Decimal "3") (pageLength labels))
          actual = pageEq (envelopeMember fields "number") (pageNumber page)
          index = pageEq spread (Primitive "GHC.Internal.Real.div" [page,Decimal "2"])
          sides = protocolTerm "oneOfNames" [ReadList (map Message ["left","right"]),side]
          alternating = pageBoth (comparisonTerm "/=" [side,previous]) sides
          reset = Triple (Decimal "0") cursor rows
      expectRead "page order" progression (pageGuard (pageBoth count (pageBoth actual (pageBoth index alternating))))
      expectRead "column fold" foldColumns (pageFold (Bound column [page]) reset columns)
      expectRead "next page" advance (readPure (RecordTuple [pagePlus page (Decimal "1"),side,finish,remaining]))
      pure operator
  _ -> Left "unsupported page fold"

-- | Resolve the selected local equation without confusing a sibling with the same arity.
documentHelper :: HsLocalBinds GhcRn -> String -> Either String ParserBinding
documentHelper (HsValBinds _ (XValBindsLR (NValBinds bindings []))) wanted = case
    [unLoc matches | (NonRecursive,values) <- bindings,
      L _ FunBind {fun_id=name,fun_matches=MG _ matches} <- values, occurrence (unLoc name) == wanted] of
  [[L _ Match {m_ctxt=FunRhs {mc_fun=name},m_pats=parameters,m_grhss=rhs}]] ->
    (,,) (unLoc name) <$> traverse patternVariable (unLoc parameters) <*> unguarded rhs
  _ -> Left ("missing document helper " ++ wanted)
documentHelper _ _ = Left "unexpected document bindings"

-- | Extract the comparison at the resolved page selector and require both malformed cases to fail.
rowLimit :: HsLocalBinds GhcRn -> Either String (Name,String)
rowLimit local = do
  (within,patterns,body) <- foldEquation local "within" (readBoolean False)
  case patterns of
    [page,object] -> do
      settings <- pageVariable page
      fields <- pageObject object
      arms <- envelopeCase (envelopeMember fields "column") body
      case arms of
        [(number,valid),(L _ (WildPat _),bad)] -> do
          index <- constructorField "GHC.Internal.Maybe.Just" number >>= noteNumber
          unguarded bad >>= \result -> expectRead "invalid column" result (readBoolean False)
          test <- unguarded valid >>= readTerm
          let lower = comparisonTerm ">=" [index,Decimal "0"]
              limit op = pageBoth lower (comparisonTerm op [index,protocolTerm "pageColumns" [settings]])
          case () of
            _ | test == limit "<" -> pure (within,"0")
              | test == limit "<=" -> pure (within,"1")
              | otherwise -> Left "unexpected column comparison"
        _ -> Left "missing saved column"
    _ -> Left "unexpected column arguments"

-- | Unreadable requests still require exactly three positive lengths or a null grid.
gridDimensions :: HsLocalBinds GhcRn -> Either String Name
gridDimensions local = do
  (valid,parameters,body) <- documentHelper local "validDimensions"
  case (parameters,stripExpression (unLoc body)) of
    ([grid],OpApp _ missing op required)
      | Just (exact,[checks,value]) <- applicationView (unLoc required)
      , qualified exact == "Protocol.exactFields"
      , HsDo _ ListComp statements <- stripExpression (unLoc checks)
      , [BindStmt _ binding items,LastStmt _ result _ _] <- map unLoc (unLoc statements) -> do
          name <- pageVariable binding
          expectRead "missing grid" missing (pageEq (variable grid) (recordedName "Null"))
          expectRead "grid alternative" op (comparisonTerm "||" [])
          expectRead "recorded grid" value (variable grid)
          expectRead "dimension names" items (ReadList (map Message ["width","height","line_extent"]))
          expectRead "positive dimension" result (ReadPair name (recordedMeasure (recordedName "positive")))
          pure valid
    _ -> Left "missing dimensions"

-- | Both lookups must read the request object that was passed to the document predicate.
documentGrid :: Name -> HsLocalBinds GhcRn -> Either String (Name,String)
documentGrid request local = do
  (within,operator) <- rowLimit local
  valid <- gridDimensions local
  (matches,parameters,body) <- documentHelper local "matchesGrid"
  let field = envelopeMember request
  arms <- envelopeCase (ReadPair (field "page") (field "writing_mode")) body
  case (parameters,arms) of
    ([grid,rows],[(L _ (TuplePat _ [L _ ConPat {pat_con=none,pat_args=PrefixCon []},L _ (WildPat _)] Boxed),empty),
                  (L _ (TuplePat _ [L _ (WildPat _),present] Boxed),paginated),(L _ (WildPat _),other)])
      | qualified (unWithUserRdr (unLoc none)) == "GHC.Internal.Maybe.Nothing"
      , EmptyLocalBinds _ <- grhssLocalBinds paginated
      , [L _ (GRHS _ [L _ (BodyStmt _ test _ _)] result)] <- NonEmpty.toList (grhssGRHSs paginated) -> do
          mode <- constructorField "GHC.Internal.Maybe.Just" present >>= constructorField "Protocol.StringValue" >>= pageVariable
          let continuous = pageEq (variable grid) (recordedName "Null")
              fallback = Bound valid [variable grid]
              modes = ReadList (map Message ["horizontal-tb","vertical-rl"])
          unguarded empty >>= \expr -> expectRead "continuous grid" expr continuous
          unguarded other >>= \expr -> expectRead "unreadable mode" expr fallback
          expectRead "known writing mode" test (Primitive "GHC.Internal.Data.Foldable.elem" [mode,modes])
          geometry <- envelopeCase (protocolTerm "pageGeometry" [variable request,mode]) result
          gridGeometry (variable grid,variable rows) within fallback geometry
          pure (matches,operator)
    _ -> Left "unexpected request grid alternatives"

-- | Keep the dimensions and optional page from the same call to the page reader.
gridGeometry :: (ReadTerm,ReadTerm) -> Name -> ReadTerm -> [EnvelopeArm] -> Either String ()
gridGeometry (grid,rows) within fallback [(ok,yes),(bad,no)] = do
  value <- constructorField "GHC.Internal.Data.Either.Right" ok
  reason <- constructorField "GHC.Internal.Data.Either.Left" bad
  case (unLoc value,unLoc reason) of
    (TuplePat _ [L _ (WildPat _),actual,page] Boxed,WildPat _) -> do
      wanted <- pageVariable actual
      settings <- pageVariable page
      let display item = protocolTerm "render" [item]
          dimensions = pageEq (display grid) (display wanted)
          limits = ReadLambda 1 (pageAll (Bound within [readParameter 0]) rows)
      unguarded yes >>= \expr -> expectRead "matching grid" expr (pageBoth dimensions (noteMaybe limits settings))
      unguarded no >>= \expr -> expectRead "unreadable page" expr fallback
    _ -> Left "unexpected geometry patterns"
gridGeometry _ _ _ _ = Left "missing page geometry alternatives"

-- | Follow the three successful lookups and the empty array predicate into the selected branch.
documentRows :: (Name,Name) -> HsLocalBinds GhcRn -> LHsExpr GhcRn -> Either String (String,String)
documentRows (request,fields) local expression = do
  (diagnostic,args,check) <- documentHelper local "diagnostic"
  (matches,operator) <- documentGrid request local
  unless (null args) (Left "changed document helper arity")
  let field = envelopeMember fields
      block key test = recordedObject [("block_id",recordedName "hasText"),(key,recordedName test)] []
  expectRead "document diagnostic" check (block "diagnostic" "suiteDiagnostic")
  arms <- envelopeCase (Triple (field "grid") (field "lines") (field "spreads")) expression
  case arms of
    [(L _ (TuplePat _ [first,second,third] Boxed),success),(L _ (WildPat _),fallback)] -> do
      let present = constructorField "GHC.Internal.Maybe.Just"
          items pat = present pat >>= constructorField "Protocol.Array" >>= patternVariable
      grid <- present first >>= patternVariable
      rows <- items second
      spreads <- items third
      other <- unguarded fallback
      expectRead "invalid document rows" other (readBoolean False)
      actual <- unguarded success >>= readTerm
      let foldable name = Primitive ("GHC.Internal.Data.Foldable." ++ name)
          both a b = comparisonTerm "&&" [a,b]
          count = comparisonTerm "==" [foldable "length" [variable fields],Decimal "4"]
          diagnostics = Primitive "GHC.Internal.Data.Maybe.maybe"
            [readBoolean False,protocolTerm "everyItem" [variable diagnostic],field "diagnostics"]
          layout = Bound matches [variable grid,variable rows]
          continuous = comparisonTerm "==" [variable grid,recordedName "Null"]
          checked = foldable "all" [block "line" "suiteLine",variable rows]
          paged = Primitive "GHC.Internal.Data.Maybe.isJust"
            [protocolTerm "recordedLayout" [variable spreads,variable rows]]
          expected test = both count (both diagnostics (both layout (Branch continuous (both test checked) paged)))
          empty = foldable "null" [variable spreads]
      case () of
        _ | actual == expected empty -> pure ("0",operator)
          | actual == expected (comparisonTerm "not" [empty]) -> pure ("1",operator)
          | otherwise -> Left "unexpected document row checks"
    _ -> Left "missing document rows"

-- | A present refusal must reach the complete object predicate through the same binding.
documentResult :: HsGroup GhcRn -> Either String (String,String,String)
documentResult group = do
  (patterns,rhs) <- recordedEquation group "suiteDocument" 2 (readBoolean False)
  (empty,operator) <- case (patterns,NonEmpty.toList (grhssGRHSs rhs)) of
    ([input,L _ (AsPat _ value object)],[L _ (GRHS _ [] expression)]) -> do
      request <- pageObject input
      fields <- constructorField "Protocol.Object" object >>= patternVariable
      arms <- envelopeCase (envelopeMember fields "refusal") expression
      case arms of
        [(found,rejection),(L _ ConPat {pat_con=ctor,pat_args=PrefixCon []},success)]
          | qualified (unWithUserRdr (unLoc ctor)) == "GHC.Internal.Maybe.Nothing" -> do
              item <- constructorField "GHC.Internal.Maybe.Just" found
              case unLoc item of
                WildPat _ -> do
                  result <- unguarded rejection
                  expectRead "document refusal" result
                    (recordedObject [("refusal",recordedName "recordedRefusal")] [variable (unLoc value)])
                  unguarded success >>= documentRows (request,fields) (grhssLocalBinds rhs)
                _ -> Left "restricted refusal payload"
        _ -> Left "missing refusal alternative"
    _ -> Left "missing document response"
  (args,checks) <- recordedEquation group "recordedRefusal" 1 (readBoolean False)
  body <- unguarded checks
  heading <- case (args,stripExpression (unLoc body)) of
    ([L _ (AsPat _ value object)],HsLet _ local result) -> do
      fields <- constructorField "Protocol.Object" object >>= patternVariable
      bindings <- parserBindings local
      case bindings of
        [(range,[],choice)] -> do
          let text = recordedName "hasText"
          expectRead "refusal fields" result (recordedObject
            [("block_id",text),("code",text),("range",variable range)] [variable (unLoc value)])
          envelopeCase (envelopeMember fields "code") choice >>= refusalRanges
        _ -> Left "unexpected refusal checks"
    _ -> Left "missing refusal object"
  pure (heading,empty,operator)
-- | Read the code, each membership guard and the rejection of unknown codes.
refusalRanges :: [EnvelopeArm] -> Either String String
refusalRanges [(first,construct),(named,other),(L _ (WildPat _),fallback)] = do
  literal first "input.break-inside-construct"
  ordered <- unguarded construct
  expectRead "construct range" ordered (recordedOrder "<=")
  name <- code named >>= patternVariable
  failure <- unguarded fallback
  expectRead "unknown refusal" failure (baseTerm "const" [readBoolean False])
  refusalGroups name other
  where
    code item = constructorField "GHC.Internal.Maybe.Just" item >>= constructorField "Protocol.StringValue"
    literal item expected = do
      field <- code item
      case unLoc field of
        LitPat _ (HsString _ text) | unpackFS text == expected -> pure ()
        _ -> Left ("missing refusal code " ++ expected)
refusalRanges _ = Left "unexpected refusal code alternatives"

refusalGroups :: Name -> GRHSs GhcRn (LHsExpr GhcRn) -> Either String String
refusalGroups name GRHSs {grhssGRHSs=guards,grhssLocalBinds=EmptyLocalBinds _} =
  case NonEmpty.toList guards of
    [L _ (GRHS _ [L _ (BodyStmt _ whole _ _)] heading),
     L _ (GRHS _ [L _ (BodyStmt _ passage _ _)] nonempty),
     L _ (GRHS _ [L _ (BodyStmt _ object _ _)] empty)] -> do
      let member codes = Primitive "GHC.Internal.Data.Foldable.elem" [variable name,ReadList (map Message codes)]
          zero = protocolTerm "Number" [Decimal "0"]
          pair = protocolTerm "Array" [ReadList [zero,zero]]
      expectRead "whole paragraph codes" whole (member
        ["compose.transition-limit","compose.construct-limit","compose.tab-stop-limit","layout.heading-does-not-fit"])
      expectRead "passage codes" passage (member
        ["layout.footnote-does-not-fit","layout.sidenote-does-not-fit","layout.line-does-not-fit"])
      expectRead "passage range" nonempty (recordedOrder "<")
      expectRead "object codes" object (member
        ["layout.illustration-does-not-fit","layout.table-does-not-fit","layout.label-does-not-fit"])
      case stripExpression (unLoc empty) of
        XExpr ExpandedThingRn {xrn_orig=OrigExpr (SectionR _ operator literal),xrn_expanded=expanded}
          | expressionName operator == Just eqName
          , Just (section,[resolved,operand]) <- applicationView expanded
          , samePackage section eqName, qualified section == "GHC.Internal.Prim.rightSection"
          , expressionName resolved == Just eqName -> do
              expectRead "object range" literal pair
              expectRead "expanded object range" operand pair
        _ -> Left "unexpected object range comparison"
      headingRange heading
    _ -> Left "missing refusal guards"
refusalGroups _ _ = Left "unexpected local refusal helpers"

-- | Preserve the comparison on the first endpoint while ignoring the second ordered offset.
headingRange :: LHsExpr GhcRn -> Either String String
headingRange value = case applicationView (stripExpression (unLoc value)) of
  Just (callee,[check]) | qualified callee == "Protocol.orderedOffsets"
    , HsLam _ LamSingle (MG _ alternatives) <- stripExpression (unLoc check)
    , [L _ Match {m_pats=parameters,m_grhss=rhs}] <- unLoc alternatives
    , [first,L _ (WildPat _)] <- unLoc parameters -> do
        start <- patternVariable first
        test <- unguarded rhs >>= readTerm
        let bound op = comparisonTerm op [variable start,Decimal "0"]
        if test == bound "==" then pure "0"
          else if test == bound "/=" then pure "1"
          else Left "unknown heading comparison"
  _ -> Left "missing ordered heading offsets"

-- | Check both alternatives and recover the minimum allowed inline extent.
recordedParagraph :: HsGroup GhcRn -> Either String String
recordedParagraph group = do
  recordedContainers group
  recordedOffsets group
  recordedScalars group
  recordedSize group
  recordedFrame group
  recordedPlacement group
  recordedAttachment group
  (_,trim) <- functionBodyNamed group "Protocol.suiteTrim" 0
  expectRead "recorded trim" trim (recordedObject
    [("cluster",recordedNumber),("amount",recordedLength),("side",recordedChoice ["before","after"]),
     ("rule",recordedName "hasText")] [])
  (_,diagnostic) <- functionBodyNamed group "Protocol.suiteDiagnostic" 0
  let range = ReadLambda 1 (comparisonTerm "||"
        [comparisonTerm "==" [readParameter 0,recordedName "Null"],
         protocolTerm "orderedOffsets" [comparisonTerm "<" [],readParameter 0]])
  expectRead "recorded diagnostic" diagnostic (recordedObject
    [("code",recordedName "hasText"),("jlreq",recordedName "hasText"),
     ("severity",recordedChoice ["info","warning","error"]),("range",range)] [])
  (_,limit) <- functionBodyNamed group "Protocol.limitOffsets" 0
  op <- headingRange limit
  unless (op == "0") (Left "unexpected paragraph limit comparison")
  (args,response) <- functionBodyNamed group "Protocol.suiteResponse" 1
  case args of
    [value] -> do
      let success = recordedObject
            [("lines",recordedItems "suiteLine"),("diagnostics",recordedItems "suiteDiagnostic")] [variable value]
          refusal = recordedObject
            [("code",recordedChoice ["input.break-inside-construct"]),("range",recordedOrder "<=")] []
          rejected = recordedObject [("refusal",refusal)] [variable value]
          limited = recordedObject
            [("code",recordedChoice ["compose.transition-limit","compose.construct-limit","compose.tab-stop-limit"]),
             ("range",recordedName "limitOffsets")] []
          excess = recordedObject [("refusal",limited)] [variable value]
      expectRead "recorded response" response (comparisonTerm "||" [success,comparisonTerm "||" [rejected,excess]])
    _ -> Left "missing recorded response"
  (_,line) <- functionBodyNamed group "Protocol.suiteLine" 0
  actual <- readTerm line
  let row width = recordedObject
        [("range",recordedOrder "<"),("inline_origin",recordedSigned),("block_origin",recordedSigned),
         ("inline_extent",width),("block_extent",recordedLength),("clusters",recordedItems "suiteCluster"),
         ("attachments",recordedItems "suiteAttachment"),("trims",recordedItems "suiteTrim")] []
  if actual == row recordedLength then pure "0"
  else if actual == row (recordedMeasure (recordedName "positive")) then pure "1"
  else Left "unsupported line checks"

-- | Recover the nonempty string test and the exact set cardinality comparison.
rulePredicates :: HsGroup GhcRn -> Either String ()
rulePredicates group = do
  check "Protocol.hasText" "Protocol.StringValue" hasCharacters
  check "Protocol.suiteRules" "Protocol.Array" array
  where
    check function kind expected = do
      equations <- case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == function] of
        [matches] -> traverse (jsonEquation . unLoc) matches
        _ -> Left ("missing " ++ function)
      case equations of
        [Children tag name termBody,Scalar bad]
          | tag == kind, termBody == expected name, bad == readBoolean False -> pure ()
        _ -> Left ("unsupported predicate " ++ function)
    array names =
      let allText = Primitive "GHC.Internal.Data.Foldable.all" [protocolTerm "hasText" [],variable names]
          labels = Primitive "Data.Set.Internal.fromList" [StringItems (variable names)]
          cardinality = Primitive "Data.Set.Internal.size" [labels]
          size = Primitive "GHC.Internal.Data.Foldable.length" [variable names]
      in comparisonTerm "&&" [hasCharacters names,comparisonTerm "&&" [allText,comparisonTerm "==" [cardinality,size]]]

-- | Follow the parsed object into every lookup, the key policy, the two recorded fields and the returned triple.
envelopeFields :: (Name,Name) -> [ParserStmt] -> Either String String
envelopeFields (diagnose,value) statements = case statements of
  [BindStmt _ envelope object,BindStmt _ version protocol,BodyStmt _ revision _ _,BindStmt _ identifier name,
   BindStmt _ body request,BodyStmt _ closed _ _,LetStmt _ bindings,BodyStmt _ paired _ _,BodyStmt _ recording _ _,LastStmt _ result _ _] -> do
    fields <- patternVariable envelope
    choices <- envelopeCase (variable value) object
    case choices of
      [(pattern,success),failure] -> do
        members <- constructorField "Protocol.Object" pattern >>= patternVariable
        unguarded success >>= rightField members
        envelopeFailure diagnose "message must be an object" failure
      _ -> Left "missing object check"
    let known v = Primitive "GHC.Internal.Data.Foldable.elem"
          [variable v,ReadList (map Message ["jlreq.conformance.paragraph/1","jlreq.conformance.document/1"])]
        spec = Primitive "GHC.Internal.Maybe.Just" [protocolTerm "StringValue" [Message "jlreq-2020-08-11+unicode-17.0.0"]]
        equal = comparisonTerm "==" [envelopeMember fields "spec",spec]
        keys = ReadList (map Message ["protocol","spec","id","request","expected","rules"])
        permitted = baseTerm "." [ReadSection keys,Primitive "GHC.Internal.Data.Tuple.fst" []]
        complete = Primitive "GHC.Internal.Data.Foldable.all" [permitted,variable fields]
    envelopeString (diagnose,fields) ("protocol","unsupported protocol") known protocol
    expectRead "revision" revision (envelopeGuard diagnose "unsupported specification" equal)
    envelopeString (diagnose,fields) ("id","id must be a non-empty string") hasCharacters name
    envelopeBody diagnose fields request
    expectRead "extra field guard" closed (envelopeGuard diagnose "unexpected envelope field" complete)
    helpers <- parserBindings bindings
    operator <- case helpers of
      [(carries,[field],presence)] -> do
        let member = Primitive "GHC.Internal.List.lookup" [variable field,variable fields]
        expectRead "presence test" presence (Primitive "GHC.Internal.Data.Maybe.isJust" [member])
        metadataComparison diagnose carries paired
      _ -> Left "missing presence test"
    v <- patternVariable version
    key <- patternVariable identifier
    payload <- patternVariable body
    recordedFields (diagnose,fields) (v,payload) recording
    expectRead "envelope triple" result (readPure (Triple (variable v) (variable key) (variable payload)))
    pure operator
  _ -> Left "missing or reordered envelope checks"

-- | Preserve both destinations of the triple returned by the envelope reader.
envelopeDispatch :: (Name,Name) -> [LPat GhcRn] -> LHsExpr GhcRn -> Either String ()
envelopeDispatch (compose,line) fields expression = case (fields,stripExpression (unLoc expression)) of
  ([version,identifier,body],HsIf _ predicate document paragraph) -> do
    v <- patternVariable version
    key <- patternVariable identifier
    payload <- patternVariable body
    expectRead "document protocol" predicate (comparisonTerm "==" [variable v,Message "jlreq.conformance.document/1"])
    let encode = protocolTerm "encodeEnvelope" [variable v,variable key]
        compute = protocolTerm "documentResponse" [variable compose,variable line,variable payload]
    expectRead "document dispatch" document (readMap encode compute)
    case readerStatements paragraph of
      [BindStmt _ request checked,LastStmt _ reply _ _] -> do
        let append a b = baseTerm "++" [a,b]
            number = Primitive "GHC.Internal.Show.show" [variable line]
            message = ReadLambda 1 (append (Message "line ") (append number (append (Message ": ") (readParameter 0))))
        expectRead "paragraph input" checked (protocolTerm "paragraphAt" [message,variable payload])
        parsed <- patternVariable request
        responses <- envelopeCase (Bound compose [variable parsed]) reply
        case responses of
          [(failure,bad),(success,good)] -> do
            problem <- constructorField "GHC.Internal.Data.Either.Left" failure >>= constructorField "Model.EngineError" >>= patternVariable
            result <- constructorField "GHC.Internal.Data.Either.Right" success >>= patternVariable
            rejected <- unguarded bad
            accepted <- unguarded good
            let unpack = Primitive "Data.Text.Show.unpack" [variable problem]
                encoded = protocolTerm "encodeResponse" [variable key,variable result]
            expectRead "paragraph failure" rejected (Primitive "GHC.Internal.Data.Either.Left" [unpack])
            expectRead "paragraph response" accepted (Primitive "GHC.Internal.Data.Either.Right" [encoded])
          _ -> Left "unsupported paragraph result"
      _ -> Left "missing paragraph dispatch"
  _ -> Left "missing version dispatch"

-- | Restrict parser sequences to the ordinary monadic bind and a single final result.
type ParserStmt = StmtLR GhcRn GhcRn (LHsExpr GhcRn)

parserSteps :: LHsExpr GhcRn -> Either String [ParserStmt]
parserSteps body = case stripExpression (unLoc body) of
  HsDo _ (DoExpr Nothing) statements ->
    let steps = map unLoc (unLoc statements)
    in if all ordinary steps then Right steps else Left "rebound parser action"
  _ -> Left "expected a parser sequence"
  where
    ordinary :: ParserStmt -> Bool
    ordinary (BindStmt XBindStmtRn {xbsrn_bindOp=SyntaxExprRn op} _ _) = case applicationView op of
      Just (name,[]) -> qualified name == "GHC.Internal.Base.>>="
      _ -> False
    ordinary LetStmt {} = True
    ordinary LastStmt {} = True
    ordinary _ = False

-- | Capture only the helpers attached to the selected equation.
type ParserBinding = (Name,[Name],LHsExpr GhcRn)

parserBindings :: HsLocalBinds GhcRn -> Either String [ParserBinding]
parserBindings (EmptyLocalBinds _) = Right []
parserBindings (HsValBinds _ (XValBindsLR (NValBinds bindings []))) =
  traverse equation [v | (NonRecursive,values) <- bindings,L _ v <- values] <*
    unless (all ((== NonRecursive) . fst) bindings) (Left "recursive parser helper")
  where
    equation :: HsBind GhcRn -> Either String ParserBinding
    equation FunBind {fun_id=name,fun_matches=MG _ local}
      | [L _ Match {m_pats=parameters,m_grhss=rhs}] <- unLoc local =
          (,,) (unLoc name) <$> traverse patternVariable (unLoc parameters) <*> unguarded rhs
    equation _ = Left "unsupported parser helper"
parserBindings _ = Left "unexpected declarations in parser"

parserHelper :: [ParserBinding] -> String -> Either String ParserBinding
parserHelper helpers wanted = case [v | v@(name,_,_) <- helpers, occurrence name == wanted] of
  [item] -> Right item
  _ -> Left ("missing parser helper " ++ wanted)

parserBody :: HsGroup GhcRn -> String -> Int -> Either String (LHsExpr GhcRn,[ParserBinding])
parserBody group wanted count = case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol." ++ wanted] of
  [[L _ Match {m_pats=parameters,m_grhss=rhs}]] | null (unLoc parameters) -> do
    expression <- directResult rhs
    bindings <- parserBindings (grhssLocalBinds rhs)
    unless (length bindings == count) (Left ("unexpected helpers of " ++ wanted))
    pure (expression,bindings)
  _ -> Left ("missing parser definition " ++ wanted)

readP, protocolTerm, baseTerm, numberTerm, comparisonTerm :: String -> [ReadTerm] -> ReadTerm
readP name = Primitive ("GHC.Internal.Text.ParserCombinators.ReadP." ++ name)
protocolTerm name = Primitive ("Protocol." ++ name)
baseTerm name = Primitive ("GHC.Internal.Base." ++ name)
numberTerm name = Primitive ("GHC.Internal.Num." ++ name)
comparisonTerm name = Primitive ("GHC.Internal.Classes." ++ name)

readChar :: Char -> ReadTerm
readChar c = readP "char" [ReadChar c]

readPure :: ReadTerm -> ReadTerm
readPure item = baseTerm "pure" [item]

readBoolean :: Bool -> ReadTerm
readBoolean flag = Primitive ("GHC.Internal.Types." ++ show flag) []

readThen, readAlternative, readMap :: ReadTerm -> ReadTerm -> ReadTerm
readThen a b = baseTerm ">>" [a,b]
readAlternative a b = readP "<++" [a,b]
readMap f x = Primitive "GHC.Internal.Data.Functor.<$>" [f,x]

readRange :: ReadTerm -> ReadTerm -> ReadTerm -> ReadTerm
readRange n lo hi = comparisonTerm "&&" [comparisonTerm ">=" [n,lo],comparisonTerm "<=" [n,hi]]

readParameter :: Int -> ReadTerm
readParameter n = ReadParameter n []

-- | Both the exponent marker and the optional sign accept two distinct characters.
eitherChar :: Char -> Char -> ReadTerm
eitherChar x y =
  let matches c = comparisonTerm "==" [readParameter 0,ReadChar c]
  in readP "satisfy" [ReadLambda 1 (comparisonTerm "||" [matches x,matches y])]

-- | Check the nonempty integer, fraction and exponent, preserving the returned whole-number flag.
numberParts :: Name -> Name -> LHsExpr GhcRn -> Either String ()
numberParts digit skipSign expression = do
  steps <- parserSteps expression
  case steps of
    [BindStmt _ neg sign,BindStmt _ whole headDigits,BindStmt _ point fraction,BindStmt _ expn power,LastStmt _ full _ _] -> do
      let flag action = readAlternative (readThen action (readPure (readBoolean True))) (readPure (readBoolean False))
          one = readP "satisfy" [ReadLambda 1 (readRange (readParameter 0) (ReadChar '1') (ReadChar '9'))]
          rest = readP "munch" [variable digit]
          nonzero = baseTerm "<*>" [readMap (Primitive (qualified (getName consDataCon)) []) one,rest]
          digits = readAlternative (readThen (readChar '0') (readPure (Message "0"))) nonzero
          tailDigits = readP "munch1" [variable digit]
          prefix = readThen (eitherChar 'e' 'E') (variable skipSign)
      expectRead "minus sign" sign (flag (readChar '-'))
      expectRead "integer digits" headDigits digits
      expectRead "fraction digits" fraction (flag (readThen (readChar '.') tailDigits))
      expectRead "exponent digits" power (flag (readThen prefix tailDigits))
      negative <- variable <$> patternVariable neg
      integral <- variable <$> patternVariable whole
      fractional <- variable <$> patternVariable point
      exponential <- variable <$> patternVariable expn
      let isWhole = comparisonTerm "not" [comparisonTerm "||" [fractional,exponential]]
      expectRead "decimal components" full (readPure (Triple negative integral isWhole))
    _ -> Left "incomplete decimal parser"

-- | Resolve the fold, sign and asymmetric endpoints in the successful conversion branch.
numberRange :: (Name,Name,Name) -> LHsExpr GhcRn -> Either String ()
numberRange (literal,negative,digits) expression = do
  steps <- parserSteps expression
  case steps of
    [LetStmt _ definitions,LastStmt _ result _ _] -> do
      local <- parserBindings definitions
      magnitude <- parserHelper local "magnitude"
      signed <- parserHelper local "value"
      case (magnitude,signed) of
        ((n,[],accumulate),(z,[],applySign)) | length local == 2 -> do
          let ordinal c = baseTerm "ord" [c]
              next = numberTerm "-" [ordinal (readParameter 1),ordinal (ReadChar '0')]
              place = numberTerm "*" [readParameter 0,Decimal "10"]
              step = numberTerm "+" [place,Primitive "GHC.Internal.Real.toInteger" [next]]
              foldDigits = Primitive "GHC.Internal.Data.Foldable.foldl'" [ReadLambda 2 step,Decimal "0",variable digits]
              negateTerm x = numberTerm "negate" [x]
              below = comparisonTerm "<" [variable z,negateTerm (Decimal "9223372036854775808")]
              above = comparisonTerm ">" [variable z,Decimal "9223372036854775807"]
              outside = protocolTerm "OtherNumber" [variable literal]
              integer = protocolTerm "Number" [variable z]
          expectRead "decimal magnitude" accumulate foldDigits
          expectRead "signed integer" applySign (Branch (variable negative) (negateTerm (variable n)) (variable n))
          expectRead "signed range" result (readPure (Branch (comparisonTerm "||" [below,above]) outside integer))
        _ -> Left "unexpected integer conversion"
    _ -> Left "missing integer computation"

-- | Extract the digit limit from the branch reached with the gathered token and its parsed parts.
numberWidth :: HsGroup GhcRn -> Either String String
numberWidth group = do
  (expression,helpers) <- parserBody group "numberParser" 3
  partBinding <- parserHelper helpers "parts"
  digitBinding <- parserHelper helpers "digit"
  signBinding <- parserHelper helpers "skipSign"
  steps <- parserSteps expression
  case (partBinding,digitBinding,signBinding,steps) of
    ((parts,[],parse),(digit,[c],isDigit),(skipSign,[],sign),
     [BindStmt _ (L _ (TuplePat _ [source,L _ (TuplePat _ [neg,wholeDigits,wholeFlag] Boxed)] Boxed)) gather,
      LastStmt _ decision _ _]) | HsIf _ test rejected accepted <- stripExpression (unLoc decision) -> do
        literal <- patternVariable source
        negative <- patternVariable neg
        digits <- patternVariable wholeDigits
        whole <- patternVariable wholeFlag
        let unit = readPure (Primitive (qualified (getName unitDataCon)) [])
            skip = readAlternative (readThen (eitherChar '+' '-') unit) unit
            size = Primitive "GHC.Internal.Data.Foldable.length" [variable digits]
            tooLong limit = comparisonTerm "||" [comparisonTerm "not" [variable whole],comparisonTerm ">" [size,limit]]
        expectRead "digit predicate" isDigit (readRange (variable c) (ReadChar '0') (ReadChar '9'))
        expectRead "exponent sign" sign skip
        numberParts digit skipSign parse
        expectRead "number gathering" gather (readP "gather" [variable parts])
        expectRead "non-integer" rejected (readPure (protocolTerm "OtherNumber" [variable literal]))
        numberRange (literal,negative,digits) accepted
        widthTest <- readTerm test
        case widthTest of
          Primitive _ [_,Primitive _ [_,Decimal width]] | widthTest == tooLong (Decimal width) -> Right width
          _ -> Left "unexpected integer digit limit"
    _ -> Left "expected the gathered number and its components"

-- | A container consumes one nesting level and rejects the opening delimiter at zero.
containerParser :: HsGroup GhcRn -> String -> Either String (Name,LHsExpr GhcRn,[ParserBinding])
containerParser group wanted = case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == "Protocol." ++ wanted] of
  [[L _ Match {m_pats=zero,m_grhss=denied},L _ Match {m_pats=positive,m_grhss=body}]]
    | [L _ (NPat _ (L _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral literal}) Nothing (SyntaxExprRn equals))] <- unLoc zero
    , unLoc from == fromIntegerName, il_value literal == 0
    , Just (operator,[]) <- applicationView equals, operator == eqName
    , [arg] <- unLoc positive -> do
        rejected <- unguarded denied
        expectRead "container depth limit" rejected (readP "pfail" [])
        (,,) <$> patternVariable arg <*> directResult body <*> parserBindings (grhssLocalBinds body)
  _ -> Left ("unsupported nesting check of " ++ wanted)

tokenTerm :: ReadTerm -> ReadTerm
tokenTerm x = protocolTerm "token" [x]

separated :: ReadTerm -> ReadTerm
separated element = readP "sepBy" [element,tokenTerm (readChar ',')]

descendJson :: Name -> ReadTerm
descendJson depth = protocolTerm "json" [numberTerm "-" [variable depth,Decimal "1"]]

-- | Require each field to use its own quoted key and the next nested value.
objectFields :: Name -> LHsExpr GhcRn -> Either String ()
objectFields depth body = do
  steps <- parserSteps body
  case steps of
    [BindStmt _ k name,BindStmt _ (L _ (WildPat _)) colon,BindStmt _ v child,LastStmt _ result _ _] -> do
      key <- variable <$> patternVariable k
      value <- variable <$> patternVariable v
      expectRead "object key" name (tokenTerm (protocolTerm "quoted" []))
      expectRead "field separator" colon (tokenTerm (readChar ':'))
      expectRead "object value" child (descendJson depth)
      expectRead "object pair" result (readPure (ReadPair key value))
    _ -> Left "unsupported JSON field parser"

objectGrammar :: HsGroup GhcRn -> Either String ()
objectGrammar group = do
  (depth,body,helpers) <- containerParser group "objectParser"
  steps <- parserSteps body
  case (helpers,steps) of
    ([(field,[],member)],[BindStmt _ (L _ (WildPat _)) open,BindStmt _ fields entries,
                         BindStmt _ (L _ (WildPat _)) close,LastStmt _ result _ _]) -> do
      items <- variable <$> patternVariable fields
      expectRead "opening brace" open (tokenTerm (readChar '{'))
      expectRead "object members" entries (separated (variable field))
      expectRead "closing brace" close (readChar '}')
      expectRead "object constructor" result (readPure (protocolTerm "Object" [items]))
      objectFields depth member
    _ -> Left "unsupported JSON object parser"

arrayGrammar :: HsGroup GhcRn -> Either String ()
arrayGrammar group = do
  (depth,body,helpers) <- containerParser group "arrayParser"
  unless (null helpers) (Left "unexpected array helper")
  let items = readP "between" [tokenTerm (readChar '['),readChar ']',separated (descendJson depth)]
  expectRead "array items" body (readMap (protocolTerm "Array" []) items)

-- | Follow the ordered alternatives from the complete parser and after each delimiter.
valueGrammar :: HsGroup GhcRn -> Either String ()
valueGrammar group = do
  (_,whitespace) <- functionBodyNamed group "Protocol.spaces" 0
  let unit = Primitive (qualified (getName unitDataCon)) []
      skip = readP "munch" [ReadSection (Message " \t\r\n")]
  expectRead "JSON whitespace" whitespace (baseTerm "<$" [unit,skip])
  (args,token) <- functionBodyNamed group "Protocol.token" 1
  (parameters,body) <- functionBodyNamed group "Protocol.json" 1
  case (args,parameters) of
    ([inner],[depth]) -> do
      expectRead "token boundary" token (baseTerm "<*" [variable inner,protocolTerm "spaces" []])
      let container name = protocolTerm name [variable depth]
          keyword name result = readThen (readP "string" [Message name]) (readPure result)
          boolean flag = protocolTerm "Boolean" [readBoolean flag]
          quoted = readMap (protocolTerm "StringValue" []) (protocolTerm "quoted" [])
          alternatives = [container "objectParser",container "arrayParser",quoted,protocolTerm "numberParser" [],
                          keyword "true" (boolean True),keyword "false" (boolean False)]
          nullValue = keyword "null" (protocolTerm "Null" [])
      expectRead "JSON alternatives" body (tokenTerm (foldr readAlternative nullValue alternatives))
      arrayGrammar group
      objectGrammar group
    _ -> Left "unsupported JSON value parser"

-- | The same hexadecimal reader supplies both halves of an escaped surrogate pair.
unicodeGrammar :: Name -> LHsExpr GhcRn -> Either String ()
unicodeGrammar hexCode body = do
  steps <- parserSteps body
  case steps of
    [BindStmt _ a firstHex,LastStmt _ split _ _]
      | HsIf _ isHigh paired single <- stripExpression (unLoc split) -> do
          first <- variable <$> patternVariable a
          let high n = readRange n (Decimal "55296") (Decimal "56319")
              low n = readRange n (Decimal "56320") (Decimal "57343")
              done n = readPure (Primitive "GHC.Internal.Char.chr" [n])
              reject = readP "pfail" []
          expectRead "first code unit" firstHex (variable hexCode)
          expectRead "high surrogate" isHigh (high first)
          expectRead "unpaired code unit" single (Branch (low first) reject (done first))
          pair <- parserSteps paired
          case pair of
            [BindStmt _ (L _ (WildPat _)) mark,BindStmt _ b secondHex,LastStmt _ result _ _] -> do
              second <- variable <$> patternVariable b
              let top = numberTerm "*" [numberTerm "-" [first,Decimal "55296"],Decimal "1024"]
                  base = numberTerm "+" [Decimal "65536",top]
                  code = numberTerm "-" [numberTerm "+" [base,second],Decimal "56320"]
              expectRead "second escape" mark (readP "string" [Message "\\u"])
              expectRead "second code unit" secondHex (variable hexCode)
              expectRead "paired scalar" result (Branch (low second) (done code) reject)
            _ -> Left "missing second code unit"
    _ -> Left "expected escaped Unicode character"

hexGrammar :: LHsExpr GhcRn -> Either String ()
hexGrammar body = do
  let place = numberTerm "*" [readParameter 0,Decimal "16"]
      digit = Primitive "Data.Char.digitToInt" [readParameter 1]
      step = ReadLambda 2 (numberTerm "+" [place,digit])
      decode = Primitive "GHC.Internal.Data.Foldable.foldl" [step,Decimal "0"]
      one = readP "satisfy" [Primitive "GHC.Internal.Unicode.isHexDigit" []]
  expectRead "hexadecimal digits" body (readMap decode (readP "count" [Decimal "4",one]))

escapeGrammar :: Name -> LHsExpr GhcRn -> Either String ()
escapeGrammar unicode body = do
  let direct (x,y) = readThen (readChar x) (readPure (ReadChar y))
      pairs = zip "\x22\\/bfnrt" "\x22\\/\b\f\n\r\t"
      variableWidth = baseTerm "*>" [readChar 'u',variable unicode]
      choices = map direct pairs ++ [variableWidth]
  expectRead "escape alternatives" body (readP "choice" [ReadList choices])

characterGrammar :: Name -> LHsExpr GhcRn -> Either String ()
characterGrammar escaped body = do
  let c = readParameter 0
      ordinary delimiter = comparisonTerm "/=" [c,ReadChar delimiter]
      printable = comparisonTerm ">=" [baseTerm "ord" [c],Decimal "32"]
      valid = foldr (\a rest -> comparisonTerm "&&" [a,rest])
              (protocolTerm "scalar" [c]) [ordinary '\x22',ordinary '\\',printable]
      plain = readP "satisfy" [ReadLambda 1 valid]
      escape = baseTerm "*>" [readChar '\\',variable escaped]
  expectRead "unescaped or escaped scalar" body (readAlternative plain escape)

-- | Resolve every local helper of the quoted string reached by values and object keys.
stringGrammar :: HsGroup GhcRn -> Either String ()
stringGrammar group = do
  (args,scalarBody) <- functionBodyNamed group "Protocol.scalar" 1
  case args of
    [arg] -> do
      let code = baseTerm "ord" [variable arg]
          below = comparisonTerm "<" [code,Decimal "55296"]
          above = comparisonTerm ">" [code,Decimal "57343"]
      expectRead "scalar range" scalarBody (comparisonTerm "||" [below,above])
    _ -> Left "missing scalar argument"
  (body,bindings) <- parserBody group "quoted" 4
  helpers <- traverse (parserHelper bindings) ["character","escaped","unicode","hexCode"]
  case helpers of
    [(character,[],item),(escaped,[],alternatives),(unicode,[],pair),(hexCode,[],hexBody)] -> do
      let quote = readChar '\x22'
      expectRead "quoted text" body (readP "between" [quote,quote,readP "many" [variable character]])
      characterGrammar escaped item
      escapeGrammar unicode alternatives
      unicodeGrammar hexCode pair
      hexGrammar hexBody
    _ -> Left "unsupported quoted text parser"

-- | Retain constructor order and the identity of each field or element list.
data JsonEquation
  = Children String Name ReadTerm
  | OtherNumber ReadTerm
  | Scalar ReadTerm

jsonEquation :: Match GhcRn (LHsExpr GhcRn) -> Either String JsonEquation
jsonEquation Match {m_pats=patterns,m_grhss=rhs} = do
  termBody <- unguarded rhs >>= readTerm
  case unLoc patterns of
    [L _ (WildPat _)] -> pure (Scalar termBody)
    [L _ (ParPat _ (L _ ConPat {pat_con=ctor,pat_args=PrefixCon [arg]}))] ->
      let tag = qualified (unWithUserRdr (unLoc ctor))
      in case unLoc arg of
        WildPat _ | tag == "Protocol.OtherNumber" -> pure (OtherNumber termBody)
        VarPat _ name -> pure (Children tag (unLoc name) termBody)
        _ -> Left "unsupported JSON guard argument"
    _ -> Left "unsupported JSON guard pattern"

-- | Match the resolved field projection, set construction, and cardinality comparison.
distinctNames :: Name -> ReadTerm
distinctNames fields =
  let names = Primitive "GHC.Internal.Base.map" [Primitive "GHC.Internal.Data.Tuple.fst" [],variable fields]
      keys = Primitive "Data.Set.Internal.fromList" [names]
      count = Primitive "Data.Set.Internal.size" [keys]
      size = Primitive "GHC.Internal.Data.Foldable.length" [variable fields]
  in Primitive "GHC.Internal.Classes.==" [size,count]

-- | Require both recursive descents and the scalar outcomes used by the tree proof.
jsonTraversal :: HsGroup GhcRn -> String -> Either String ()
jsonTraversal group function = do
  equations <- case [unLoc ms | (name,MG _ ms) <- functions group,qualified name == function] of
    [matches] -> traverse (jsonEquation . unLoc) matches
    _ -> Left "missing JSON guard definition"
  let recursive = Primitive function []
      project = Primitive "GHC.Internal.Data.Tuple.snd" []
      child = Primitive "GHC.Internal.Base.." [recursive,project]
      every test xs = Primitive "GHC.Internal.Data.Foldable.all" [test,variable xs]
      fieldsCheck xs = case function of
        "Protocol.uniqueKeys" -> Primitive "GHC.Internal.Classes.&&" [distinctNames xs,every child xs]
        _ -> every child xs
      remaining [Scalar yes] = function == "Protocol.uniqueKeys" && yes == Primitive "GHC.Internal.Types.True" []
      remaining [OtherNumber no,Scalar yes] = function == "Protocol.integerValues"
        && no == Primitive "GHC.Internal.Types.False" [] && yes == Primitive "GHC.Internal.Types.True" []
      remaining _ = False
  case equations of
    Children "Protocol.Object" fields objectCheck : Children "Protocol.Array" items arrayCheck : rest
      | objectCheck == fieldsCheck fields, arrayCheck == every recursive items, remaining rest -> pure ()
    _ -> Left ("unsupported JSON traversal in " ++ function)

jsonGuard :: Name -> Name -> LHsExpr GhcRn -> Either String String
jsonGuard diagnose value expression = do
  guard <- readTerm expression
  let matches name message = guard == Primitive "Protocol.ensure"
        [Primitive name [variable value], Bound diagnose [Message message]]
  if matches "Protocol.uniqueKeys" "object key appears more than once" then pure "1"
  else if matches "Protocol.integerValues" "expected a protocol integer" then pure "2"
  else Left "unsupported JSON check or diagnostic"

jsonResult :: Name -> Name -> LHsExpr GhcRn -> Either String String
jsonResult diagnose input parse = case stripExpression (unLoc parse) of
  HsCase _ readInput (MG _ alternatives)
    | [L _ Match {m_pats=unique,m_grhss=success},L _ Match {m_pats=other,m_grhss=failure}] <- unLoc alternatives
    , [L _ (ListPat _ [L _ (TuplePat _ [result,L _ (LitPat _ (HsString _ rest))] Boxed)])] <- unLoc unique
    , null (unpackFS rest), [L _ (WildPat _)] <- unLoc other -> do
        parsed <- patternVariable result
        good <- unguarded success
        bad <- unguarded failure
        expectRead "complete parse" good (Primitive "GHC.Internal.Data.Either.Right" [variable parsed])
        expectRead "syntax failure" bad (Primitive "GHC.Internal.Data.Either.Left" [Bound diagnose [Message "invalid JSON"]])
        readTerm readInput >>= jsonLimit input
  _ -> Left "the reader must accept only one complete parse"

jsonLimit :: Name -> ReadTerm -> Either String String
jsonLimit input program =
  let pre = "GHC.Internal.Text.ParserCombinators.ReadP."
      spaces = Primitive "Protocol.spaces" []
      before a b = Primitive "GHC.Internal.Base.<*" [a,b]
      padded bound = Primitive "GHC.Internal.Base.*>" [spaces, Primitive "Protocol.json" [bound]]
      whole bound = before (before (padded bound) spaces) (Primitive (pre ++ "eof") [])
  in case program of
    Primitive _ [Primitive _ [Primitive _ [Primitive _ [_,Primitive _ [Decimal depth]],_],_],_]
      | program == Primitive (pre ++ "readP_to_S") [whole (Decimal depth),variable input] -> Right depth
    _ -> Left "the reader must consume the entire string"

readerStatements :: LHsExpr GhcRn -> [StmtLR GhcRn GhcRn (LHsExpr GhcRn)]
readerStatements body = case stripExpression (unLoc body) of
  HsDo _ (DoExpr _) statements -> map unLoc (unLoc statements)
  _ -> []

refers :: String -> LHsExpr GhcRn -> Bool
refers target operand = (qualified <$> expressionName operand) == Just target

readerRecord :: Name -> Name -> LHsExpr GhcRn -> Either String (Name,LHsExpr GhcRn)
readerRecord line record recordCase = case stripExpression (unLoc recordCase) of
  HsCase _ actual (MG _ alternatives)
    | expressionName actual == Just record
    , [L _ Match {m_pats=stop,m_grhss=eof}, L _ Match {m_pats=present,m_grhss=result}] <- unLoc alternatives
    , [L _ ConPat {pat_con=absent,pat_args=PrefixCon []}] <- unLoc stop
    , qualified (unWithUserRdr (unLoc absent)) == "GHC.Internal.Maybe.Nothing"
    , [L _ ConPat {pat_con=found,pat_args=PrefixCon [L _ (TuplePat _ [input,consumed,suffix] Boxed)]}] <- unLoc present
    , qualified (unWithUserRdr (unLoc found)) == "GHC.Internal.Maybe.Just" -> do
        end <- unguarded eof
        case applicationView (unLoc end) of
          Just (inject,[unit]) | qualified inject == "GHC.Internal.Base.pure"
            , expressionName unit == Just (getName unitDataCon) -> pure ()
          _ -> Left "end of input must return normally"
        bytes <- patternVariable input
        actions <- unguarded result
        total <- patternVariable consumed
        rest <- patternVariable suffix
        decoded <- readerTail (line,total,rest) actions
        pure (bytes,decoded)
  _ -> Left "expected the actual record returned by readOne"

-- | Compare the resolved output functions and the local response and counter bindings.
data OutputFunctions = OutputFunctions Name Name Name Name Name Name

checkDelivery :: OutputFunctions -> Name -> MatchGroup GhcRn (LHsExpr GhcRn) -> Either String (String,Int)
checkDelivery writers count (MG _ cases) = case unLoc cases of
  [L _ Match {m_pats=bad,m_grhss=diagnostic}, L _ Match {m_pats=ok,m_grhss=send}]
    | [L _ ConPat {pat_con=failure,pat_args=PrefixCon [message]}] <- unLoc bad
    , qualified (unWithUserRdr (unLoc failure)) == "GHC.Internal.Data.Either.Left"
    , [L _ ConPat {pat_con=success,pat_args=PrefixCon [reply]}] <- unLoc ok
    , qualified (unWithUserRdr (unLoc success)) == "GHC.Internal.Data.Either.Right" -> do
        problem <- patternVariable message
        abort <- unguarded diagnostic
        expectRead "request failure" abort (Primitive "Main.fatal" [variable problem])
        response <- patternVariable reply
        action <- unguarded send
        outputOperands writers count response action
  _ -> Left "the answer must either fail or send exactly one response"

outputOperands :: OutputFunctions -> Name -> Name -> LHsExpr GhcRn -> Either String (String,Int)
outputOperands (OutputFunctions write pack encode out flush inject) count response action =
  case readerStatements action of
    [BodyStmt _ send _ _, BodyStmt _ commit _ _, LastStmt _ charge _ _]
      | Just (put,[handle,bytes]) <- applicationView (unLoc send)
      , put == write, expressionName handle == Just out
      , Just (encoder,[chars]) <- applicationView (unLoc bytes), encoder == encode
      , Just (convert,[terminated]) <- applicationView (unLoc chars), convert == pack
      , OpApp _ prefix concatenate end <- stripExpression (unLoc terminated)
      , refers "GHC.Internal.Base.++" concatenate, expressionName prefix == Just response
      , Just [lastChar] <- textLiteral end
      , Just (force,[target]) <- applicationView (unLoc commit)
      , force == flush, expressionName target == Just out
      , Just (returning,[balance]) <- applicationView (unLoc charge), returning == inject
      , OpApp _ before op amount <- stripExpression (unLoc balance)
      , expressionName before == Just count, expressionName op == Just minusName
      , Just debit <- classInteger amount -> pure (debit,fromEnum lastChar)
    _ -> Left "unverified response destination, encoding, delimiter, flush, or quota update"

checkDecodeFailure :: Name -> LHsExpr GhcRn -> Either String ()
checkDecodeFailure line abort =
  let append a b = Primitive "GHC.Internal.Base.++" [a,b]
      number = Primitive "GHC.Internal.Show.show" [variable line]
      problem = append (Message "line ") (append number (Message ": input is not UTF-8"))
  in expectRead "UTF-8 failure" abort (Primitive "Main.fatal" [problem])

textGuard :: OutputFunctions -> (Name,Name,Name,Name,Name,Name) -> (Name,Name,Name) -> LHsExpr GhcRn -> Either String (String,String,Int)
textGuard output (decode,every,member,inject,unpack,alternative) (line,count,bytes) action = case stripExpression (unLoc action) of
  HsCase _ actual (MG _ alternatives)
    | Just (decoder,[input]) <- applicationView (unLoc actual), decoder == decode, expressionName input == Just bytes
    , [L _ Match {m_pats=bad,m_grhss=failure}, L _ Match {m_pats=good,m_grhss=GRHSs {grhssGRHSs=guards,grhssLocalBinds=EmptyLocalBinds _}}] <- unLoc alternatives
    , [L _ ConPat {pat_con=invalid,pat_args=PrefixCon [L _ (WildPat _)]}] <- unLoc bad
    , qualified (unWithUserRdr (unLoc invalid)) == "GHC.Internal.Data.Either.Left"
    , [L _ ConPat {pat_con=valid,pat_args=PrefixCon [decoded]}] <- unLoc good
    , qualified (unWithUserRdr (unLoc valid)) == "GHC.Internal.Data.Either.Right" -> do
        unguarded failure >>= checkDecodeFailure line
        text <- patternVariable decoded
        case NonEmpty.toList guards of
          [L _ (GRHS _ [L _ (BodyStmt _ condition _ _)] skipped),
           L _ (GRHS _ [L _ (BodyStmt _ limit _ _)] exhausted),
           L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] answered)]
            | Just (pureName,[remaining]) <- applicationView (unLoc skipped), pureName == inject, expressionName remaining == Just count
            , OpApp _ left equal zero <- stripExpression (unLoc limit), expressionName equal == Just eqName
            , expressionName left == Just count, classInteger zero == Just "0"
            , expressionName fallback == Just alternative
            , HsCase _ handle cases <- stripExpression (unLoc answered)
            , Just (respond,[compose,number,payload]) <- applicationView (unLoc handle)
            , qualified respond == "Protocol.respondWith", refers "Core.layoutValidated" compose, expressionName number == Just line
            , Just (expand,[source]) <- applicationView (unLoc payload), expand == unpack, expressionName source == Just text
            , Just (test,[predicate,checked]) <- applicationView (unLoc condition), test == every
            , expressionName checked == Just text -> do
                expectRead "message limit" exhausted
                  (Primitive "Main.fatal" [Message "input exceeds the 200000 message limit"])
                alphabet <- readAlphabet member predicate
                (debit,end) <- checkDelivery output count cases
                pure (alphabet,debit,end)
          _ -> Left "the decoded text must reach the blank guard and response"
  _ -> Left "expected UTF-8 decoding of the input record"

readAlphabet :: Name -> LHsExpr GhcRn -> Either String String
readAlphabet member predicate = case stripExpression (unLoc predicate) of
  XExpr ExpandedThingRn {xrn_orig=OrigExpr original,xrn_expanded=expanded}
    | SectionR _ operator literal <- original
    , expressionName operator == Just member, Just alphabet <- textLiteral literal
    , Just (section,[resolved,characters]) <- applicationView expanded
    , samePackage section eqName, qualified section == "GHC.Internal.Prim.rightSection"
    , expressionName resolved == Just member, textLiteral characters == Just alphabet -> Right alphabet
  _ -> Left "expected a section over the resolved membership test"

-- | Preserve lexical identities for every bound value in the chunk loop.
data ReadTerm
  = Bound Name [ReadTerm] | Primitive String [ReadTerm] | Decimal String | Message String
  | Branch ReadTerm ReadTerm ReadTerm | Triple ReadTerm ReadTerm ReadTerm | Delimiter String
  | ReadChar Char | ReadPair ReadTerm ReadTerm | ReadList [ReadTerm] | ReadSection ReadTerm
  | ReadLambda Int ReadTerm | ReadParameter Int [ReadTerm] | StringItems ReadTerm
  | RecordTuple [ReadTerm] | Indices ReadTerm | RightOperand String ReadTerm
  | ReadPairLambda ReadTerm | PartLambda Int ReadTerm | IgnoreAccumulator ReadTerm | IntMaximum
  | BlockRole ReadTerm | BlockRequest ReadTerm | BlockNames ReadTerm
  | SingletonSection | BranchLabels ReadTerm [(String,String)]
  deriving Eq

readTerm :: LHsExpr GhcRn -> Either String ReadTerm
readTerm = readWithin []

-- | Refer to lambda arguments by position after resolving each use to its GHC binder.
readWithin :: [Name] -> LHsExpr GhcRn -> Either String ReadTerm
readWithin scope value
  | Just number <- classInteger value = pure (Decimal number)
  | Just literal <- textLiteral value = pure (Message literal)
  | Just (callee,args) <- applicationView body = apply callee <$> traverse nested args
  | otherwise = case body of
      HsLit _ (HsChar _ c) -> pure (ReadChar c)
      HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIsString _ text}
        | qualified (unLoc from) == "GHC.Internal.Data.String.fromString" -> pure (Message (unpackFS text))
      ExprWithTySig _ bound (HsWC [] (L _ (HsSig _ (HsOuterImplicit []) (L _ (HsTyVar _ _ native)))))
        | refers "GHC.Internal.Enum.maxBound" bound
        , qualified (unWithUserRdr (unLoc native)) == "GHC.Internal.Types.Int" -> pure IntMaximum
      HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral literal}
        | unLoc from == fromIntegerName, il_value literal `elem` [2147483648,9223372036854775807,9223372036854775808] ->
            pure (Decimal (show (il_value literal)))
      NegApp _ magnitude (SyntaxExprRn (HsVar _ minus)) ->
        apply (unWithUserRdr (unLoc minus)) <$> traverse nested [magnitude]
      OpApp _ lhs op rhs | Just callee <- expressionName op -> apply callee <$> traverse nested [lhs,rhs]
      HsIf _ cond yes no -> Branch <$> nested cond <*> nested yes <*> nested no
      HsCase _ input (MG _ options) -> BranchLabels <$> nested input <*> traverse outputLabel (unLoc options)
      HsDo _ ListComp statements
        | [BindStmt _ (L _ (TuplePat _ [key,L _ (WildPat _),L _ (WildPat _)] Boxed)) items,LastStmt _ result _ _]
            <- map unLoc (unLoc statements) -> do
            name <- patternVariable key
            unless (expressionName result == Just name) (Left "changed block identifier")
            BlockNames <$> nested items
        | [BindStmt _ binding items,LastStmt _ result _ _] <- map unLoc (unLoc statements) -> do
            name <- constructorField "Protocol.StringValue" binding >>= patternVariable
            unless (expressionName result == Just name) (Left "changed rule name in comprehension")
            StringItems <$> nested items
      ExplicitList _ items -> ReadList <$> traverse nested items
      ArithSeq _ Nothing (From start) -> Indices <$> nested start
      ExplicitTuple _ fields Boxed | length fields `elem` [4,5,6,7] -> RecordTuple <$> (tupleExpressions value >>= traverse nested)
      ExplicitTuple _ [Present _ a,Present _ b] Boxed -> ReadPair <$> nested a <*> nested b
      ExplicitTuple _ [Present _ a,Present _ b,Present _ c] Boxed -> Triple <$> nested a <*> nested b <*> nested c
      HsLam _ LamSingle (MG _ alternatives)
        | [L _ Match {m_pats=parameters,m_grhss=rhs}] <- unLoc alternatives -> do
            expression <- unguarded rhs
            case unLoc parameters of
              [L _ (WildPat _),parameter] -> do
                name <- patternVariable parameter
                IgnoreAccumulator <$> readWithin (name:scope) expression
              [L _ (TuplePat _ [a,b] Boxed)] -> do
                left <- patternVariable a
                right <- patternVariable b
                ReadPairLambda <$> readWithin (left:right:scope) expression
              [L _ (TuplePat _ [L _ (WildPat _),L _ (WildPat _),request] Boxed)] -> do
                name <- patternVariable request
                BlockRequest <$> readWithin (name:scope) expression
              [L _ (TuplePat _ [L _ (WildPat _),role,L _ (WildPat _)] Boxed)] -> do
                name <- patternVariable role
                BlockRole <$> readWithin (name:scope) expression
              [L _ (TuplePat _ fields Boxed)] -> do
                (index,name) <- partSelector fields
                PartLambda index <$> readWithin (name:scope) expression
              _ -> do
                names <- traverse patternVariable (unLoc parameters)
                ReadLambda (length names) <$> readWithin (names ++ scope) expression
      XExpr ExpandedThingRn {xrn_orig=OrigExpr original,xrn_expanded=expanded}
        | SectionL _ item operator <- original
        , Just (test,[operand]) <- applicationView expanded
        , expressionName operator == Just test, qualified test == "GHC.Internal.Data.Foldable.elem" -> do
            before <- nested item
            after <- nested operand
            unless (before == after) (Left "expanded answer differs")
            pure (Primitive (qualified test) [before])
      XExpr ExpandedThingRn {xrn_orig=OrigExpr original,xrn_expanded=expanded}
        | SectionR _ operator literal <- original
        , Just (section,[resolved,operand]) <- applicationView expanded
        , samePackage section eqName, qualified section == "GHC.Internal.Prim.rightSection"
        , expressionName resolved == expressionName operator ->
            case expressionName operator of
              Just op | op == getName consDataCon -> do
                before <- nested literal
                after <- nested operand
                unless (before == emptyListTerm && after == before) (Left "expected the empty list in a singleton")
                pure SingletonSection
              Just op | op == eqName, Just n <- classInteger literal, classInteger operand == Just n -> pure (Delimiter n)
              Just op | op == eqName -> do
                before <- nested literal
                after <- nested operand
                unless (before == after) (Left "expanded Boolean section differs")
                case before of
                  Primitive "Protocol.Boolean" [b] | b == readBoolean True || b == readBoolean False ->
                    pure (ReadSection before)
                  Bound _ [] -> pure (ReadSection before)
                  Primitive "Core.candidateOffset" [Bound _ []] -> pure (ReadSection before)
                  _ -> Left "unexpected comparison operand"
              Just op | qualified op `elem` ["GHC.Internal.Classes.>","GHC.Internal.Classes.>=","GHC.Internal.Classes.<","GHC.Internal.Classes./=","GHC.Internal.Data.Foldable.notElem"] -> do
                before <- nested literal
                after <- nested operand
                unless (before == after) (Left "expanded block predicate differs")
                pure (RightOperand (qualified op) before)
              Just op | qualified op == "GHC.Internal.Data.Foldable.elem" -> do
                before <- nested literal
                after <- nested operand
                unless (before == after) (Left "expanded membership section differs")
                case before of
                  Message _ -> pure (ReadSection before)
                  Bound _ [] -> pure (ReadSection before)
                  ReadList keys | all isKey keys -> pure (ReadSection before)
                  _ -> Left "expected a string or a list of field names"
              _ -> Left "unsupported reader section"
      _ -> Left "unsupported expression in the record reader"
  where
    body = stripExpression (unLoc value)
    nested = readWithin scope
    isKey (Message _) = True
    isKey _ = False
    apply callee = case nameModule_maybe callee of
      Nothing -> case elemIndex callee scope of
        Nothing -> Bound callee
        Just index -> ReadParameter index
      Just _ -> Primitive (qualified callee)

variable :: Name -> ReadTerm
variable name = Bound name []

expectRead :: String -> LHsExpr GhcRn -> ReadTerm -> Either String ()
expectRead label actual expected = do
  program <- readTerm actual
  unless (program == expected) (Left ("unexpected " ++ label))

-- | Check stderr, exit status, and the unique recursive call with its unused suffix.
checkFatal :: HsGroup GhcRn -> Either String ()
checkFatal entry = do
  (args,body) <- functionBodyNamed entry "Main.fatal" 1
  case (args,readerStatements body) of
    ([message],[BodyStmt _ write _ _,LastStmt _ abort _ _]) -> do
      expectRead "diagnostic" write (Primitive "GHC.Internal.IO.Handle.Text.hPutStrLn"
        [Primitive "GHC.Internal.IO.StdHandles.stderr" [], Primitive "GHC.Internal.Base.++" [Message "jlreq: ",variable message]])
      expectRead "exit status" abort (Primitive "GHC.Internal.System.Exit.exitWith"
        [Primitive "GHC.Internal.IO.Exception.ExitFailure" [Decimal "2"]])
    _ -> Left "unverified error handling"

readerTail :: (Name,Name,Name) -> LHsExpr GhcRn -> Either String (LHsExpr GhcRn)
readerTail (line,total,suffix) actions = case readerStatements actions of
  [BindStmt _ result decoded, LetStmt _ (HsValBinds _ (XValBindsLR (NValBinds bindings []))),LastStmt _ call _ _]
    | [FunBind {fun_id=following,fun_matches=MG _ matches}] <- [v | (_,vs) <- bindings, L _ v <- vs]
    , [L _ Match {m_pats=patterns,m_grhss=increment}] <- unLoc matches, null (unLoc patterns) -> do
        left <- patternVariable result
        successor <- unguarded increment
        expectRead "line counter" successor (Primitive "GHC.Internal.Num.+" [variable line, Decimal "1"])
        let force a b = Primitive "GHC.Internal.Prim.seq" [variable a,b]
            next = unLoc following
        expectRead "loop arguments" call (force next (force left (Primitive "Main.loop" (map variable [next,total,left,suffix]))))
        pure decoded
  _ -> Left "expected line and budget updates after decoding"

-- | Extract the two guards, including the local bindings scoped over their actions.
chunkReader :: HsGroup GhcRn -> Either String String
chunkReader entry = do
  checkFatal entry
  outer <- outerBindings entry "Main.readOne"
  case ([matches | (name,matches) <- functions entry, qualified name == "Main.readOne"],outer) of
    ([MG _ clauses],[FunBind {fun_id=local,fun_matches=MG _ gather}])
      | [L _ Match {m_pats=arguments,m_grhss=body}] <- unLoc clauses, [amount] <- unLoc arguments
      , [L _ Match {m_pats=parameters,m_grhss=GRHSs {grhssGRHSs=guards,grhssLocalBinds=EmptyLocalBinds _}}] <- unLoc gather
      , [size,pieces,buffer] <- unLoc parameters
      , [L _ (GRHS _ [L _ (BodyStmt _ empty _ _)] refill),L _ (GRHS _ [L _ (BodyStmt _ fallback _ _)] consume)] <- NonEmpty.toList guards
      , refers "GHC.Internal.Base.otherwise" fallback -> do
          start <- directResult body
          let recurse = Bound (unLoc local)
          expectRead "initial accumulator" start (recurse [Decimal "0",Primitive (qualified (getName nilDataCon)) []])
          total <- variable <$> patternVariable amount
          count <- variable <$> patternVariable size
          parts <- variable <$> patternVariable pieces
          rest <- variable <$> patternVariable buffer
          expectRead "empty buffer guard" empty (noInput rest)
          request <- readMore (recurse,total,count,parts) refill
          chargeChunk (recurse,total,count,parts,rest) request consume
    _ -> Left "unsupported record recursion"

noInput :: ReadTerm -> ReadTerm
noInput value = Primitive "Data.ByteString.null" [value]

recordBytes :: ReadTerm -> ReadTerm -> ReadTerm -> ReadTerm
recordBytes parts used suffix = Primitive "GHC.Internal.Maybe.Just"
  [Triple (Primitive "Data.ByteString.concat" [Primitive "GHC.Internal.List.reverse" [parts]]) used suffix]

emptyBytes :: ReadTerm
emptyBytes = Primitive "Data.ByteString.Internal.Type.empty" []

plusBytes :: ReadTerm -> ReadTerm -> ReadTerm
plusBytes a b = Primitive "GHC.Internal.Num.+" [a,b]

readMore :: ([ReadTerm] -> ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> LHsExpr GhcRn -> Either String String
readMore (recurse,total,count,parts) refill = case readerStatements refill of
  [BindStmt _ incoming fetch,LastStmt _ action _ _]
    | Just (obtain,[handle,quantity]) <- applicationView (unLoc fetch), qualified obtain == "Data.ByteString.hGetSome"
    , refers "GHC.Internal.IO.StdHandles.stdin" handle, Just request <- classInteger quantity -> do
        more <- variable <$> patternVariable incoming
        let eof = Branch (Primitive "GHC.Internal.Classes.==" [count,Decimal "0"])
              (Primitive "GHC.Internal.Maybe.Nothing" []) (recordBytes parts (plusBytes total count) emptyBytes)
        expectRead "EOF branch" action (Branch (noInput more) (Primitive "GHC.Internal.Base.pure" [eof]) (recurse [count,parts,more]))
        pure request
  _ -> Left "unverified input source"

chargeChunk :: ([ReadTerm] -> ReadTerm,ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> String -> LHsExpr GhcRn -> Either String String
chargeChunk (recurse,total,size,parts,buffer) request consume = case readerStatements consume of
  [LetStmt _ (HsValBinds _ (XValBindsLR (NValBinds bindings []))),LastStmt _ action _ _]
    | [PatBind {pat_lhs=L _ (TuplePat _ [input,tailPat] Boxed),pat_rhs=values},
       FunBind {fun_id=countId,fun_matches=MG _ counts}, FunBind {fun_id=usedId,fun_matches=MG _ totals}] <- [v | (_,vs) <- bindings, L _ v <- vs]
    , [L _ Match {m_pats=p,m_grhss=measure}] <- unLoc counts, null (unLoc p)
    , [L _ Match {m_pats=q,m_grhss=addition}] <- unLoc totals, null (unLoc q) -> do
        part <- variable <$> patternVariable input
        suffix <- variable <$> patternVariable tailPat
        let count = variable (unLoc countId)
            used = variable (unLoc usedId)
            chunks = Primitive (qualified (getName consDataCon)) [part,parts]
            bytes = recordBytes chunks used (Primitive "Data.ByteString.drop" [Decimal "1",suffix])
            accept = Branch (noInput suffix) (recurse [count,chunks,emptyBytes]) (Primitive "GHC.Internal.Base.pure" [bytes])
        splitAtByte <- unguarded values >>= readTerm
        payload <- unguarded measure
        charged <- unguarded addition
        expectRead "record length" payload (plusBytes size (Primitive "Data.ByteString.length" [part]))
        expectRead "stream length" charged (plusBytes (plusBytes total count) (Branch (noInput suffix) (Decimal "0") (Decimal "1")))
        case splitAtByte of
          Primitive "Data.ByteString.break" [Delimiter byte,actual] | actual == buffer ->
            readTerm action >>= chargeGuards (request,byte,count,total,used,accept)
          _ -> Left "expected a break on the first delimiter"
  _ -> Left "missing chunk split and byte counts"

chargeGuards :: (String,String,ReadTerm,ReadTerm,ReadTerm,ReadTerm) -> ReadTerm -> Either String String
chargeGuards (request,byte,count,total,used,accept) program = case program of
  Branch (Primitive "GHC.Internal.Classes.&&"
           [Primitive "GHC.Internal.Classes.>" [amount,Decimal limit],
            Primitive op [threshold,Decimal maximumBytes]])
         (Primitive "Main.fatal" [Message onLine])
         (Branch (Primitive "GHC.Internal.Classes.>" [charged,Decimal stream])
                 (Primitive "Main.fatal" [Message onStream]) result)
    | amount == count, threshold == plusBytes total (Decimal limit), maximumBytes == stream
    , charged == used, result == accept
    , onLine == "input message exceeds the " ++ limit ++ " byte line limit"
    , onStream == "input exceeds the " ++ stream ++ " byte total limit"
    , Just cmp <- lookup op [("GHC.Internal.Classes.<","<"),("GHC.Internal.Classes.<=","<=")] ->
        Right ("chunks\t" ++ request ++ "\t" ++ byte ++ "\t" ++ limit ++ "\t" ++ stream ++ "\t" ++ cmp)
  _ -> Left "unverified limit precedence, record output, or suffix"

extractClassification :: HsGroup GhcRn -> [ModSummary] -> Ghc ()
extractClassification modelGroup summaries = do
  group <- selected summaries "Constructs" >>= parseModule >>= typecheckModule >>= renamed
  normalizeParsed <- selected summaries "Normalize" >>= parseModule
  normalize <- typecheckModule normalizeParsed >>= renamed
  protocol <- selected summaries "Protocol" >>= parseModule >>= typecheckModule >>= renamed
  core <- selected summaries "Core" >>= parseModule >>= typecheckModule >>= renamed
  coreSummary <- selected summaries "Core"
  mapM_ (uncurry (checkIntegerType group))
    [("Constructs.tabGap", 3), ("Constructs.extentResidual", 2), ("Constructs.reservedEndGap", 5), ("Constructs.reservedCenterGap", 5), ("Constructs.centeredBlockOffset", 2), ("Constructs.tateChuYokoRightMargin", 1)]
  mapM_ (\name -> checkIntegerType normalize ("Normalize." ++ name) 1) ["middleDotTrimBefore", "middleDotTrimAfter"]
  mapM_ (\name -> checkFunctionType protocol ("Protocol." ++ name) (mkVisFunTysMany [mkListTy integerTy] boolTy)) ["adjacentDifferent", "distinctPositions"]
  checkKeyType modelGroup protocol
  checkFunctionType group "Constructs.rubySolidBoundary" (mkVisFunTysMany [intTy,intTy] boolTy)
  checkFunctionType group "Constructs.rubyWeights" (mkVisFunTysMany [integerTy,mkListTy intTy] (mkListTy integerTy))
  checkAnnotationType modelGroup group
  checkTcyType modelGroup normalize group
  checkClassTypes modelGroup normalize
  sourceNames <- checkSourceTypes modelGroup normalize normalizeParsed
  mapMName <- externalName "Prelude" "mapM_" False
  singletonName <- externalName "Data.Text" "singleton" False
  packName <- externalName "Data.Text" "pack" False
  wireOperators <- (,) <$> externalName "Prelude" "<$>" False <*> externalName "Prelude" "<*>" False
  lists <- ListBindings <$> externalName "Prelude" "map" False <*> externalName "Prelude" "zip" False <*> externalName "Prelude" "drop" False <*> externalName "Prelude" "any" False <*> externalName "Prelude" "." False <*> externalName "Prelude" "concatMap" False
  classPrimitives <- (,) <$> externalName "Prelude" "zipWith" False <*> externalName "Prelude" "snd" False
  liftIO $ either fail pure (classCallerBindings lists classPrimitives normalize)
  liftIO $ either fail pure (preparedCallers (mapMName,singletonName) normalize protocol)
  liftIO $ either fail pure (callerBindings group normalize protocol)
  liftIO $ either fail pure (rubyCallerBindings lists group)
  liftIO $ either fail pure (pairSourceBindings lists packName core)
  liftIO $ either fail pure (tcyCallerBindings lists wireOperators normalize protocol group)
  liftIO $ either fail pure (classRangeProducer modelGroup)
  costSharing coreSummary
  liftIO $ case sequence [classifier modelGroup, arithmetic group "tabGap" 3, arithmetic group "extentResidual" 2, reserved group "reservedEndGap", reserved group "reservedCenterGap", scalar group "Constructs.centeredBlockOffset" ["lineDepth", "blockDepth"], scalar group "Constructs.tateChuYokoRightMargin" ["surplus"], scalar normalize "Normalize.middleDotTrimBefore" ["surplus"], scalar normalize "Normalize.middleDotTrimAfter" ["surplus"], adjacent protocol, distinct protocol, clusterKey protocol, rubySolid group, rubyWeight group, annotationOrientation group, tcyAggregate group, classFragments lists normalize, classCoverage lists normalize, sourceFragments sourceNames normalize] of
    Left problem -> fail problem
    Right branches -> mapM_ putStrLn (concat branches)
  liftIO (putStrLn "costSharing\tchecked")
  liftIO (putStrLn "tcyConsumers\tchecked")
  liftIO (putStrLn "classConsumers\tchecked")

-- | Align pair handling, refusal guards, script rotation and spacing before comparing line costs.
pairContext :: SourceBytes.ByteString -> Either String SourceBytes.ByteString
pairContext archived = do
  let original = lines (SourceBytes.unpack archived)
      (beforeSearch,searchTail) = break (== "      chosen <- case requestWidowMinimum req of") original
      (selection,afterSearch) = break (== "  where") searchTail
      tests = take 4 (dropWhile (not . isPrefixOf "    refusals = ") original)
      admission =
        [ "paragraphRefusal :: Request -> [Atom] -> Maybe (String,Range)"
        , "paragraphRefusal req atoms"
        , "  | refused:_ <- refusals = Just (\"input.break-inside-construct\",Range refused refused)"
        , "  | length (requestConstructs req) > 4096 = Just (\"compose.construct-limit\",Range 0 end)"
        , "  | length (requestTabStops req) > 4096 = Just (\"compose.tab-stop-limit\",Range 0 end)"
        , "  | otherwise = Nothing"
        , "  where"
        , "    end = sourceEnd req"
        ] ++ tests ++ ["","layoutValidated :: Request -> Either EngineError Response","layoutValidated req"]
      edits =
        [ ("module Core (layout, Candidate (..), choices, renderAt, renderPageAt, measure, measuredHeight, pageDepth, interlinearBefore, bodyDepth, lineCost, slice) where",["module Core (layout, layoutValidated, paragraphRefusal, Candidate (..), choices, renderAt, renderPageAt, measure, measuredHeight, pageDepth, interlinearBefore, bodyDepth, lineCost, slice, pairedEdges) where"])
        , ("  | splitPair = Left (EngineError \"a shaped boundary splits an Appendix A pair\")",["  | splitPair = Left (EngineError \"a shaped boundary splits an Appendix A pair\")","  | otherwise = layoutValidated req","  where","    splitPair = any (or . pairedEdges) (requestText req : [text | construct <- requestConstructs req, text <- case construct of Ruby _ _ annotation _ -> [annotation]; Script _ annotation _ -> [annotation]; ReferenceMark _ annotation -> [annotation]; _ -> []])",""] ++ admission)
        , ("    splitPair = any shapedPairSplit (requestText req : [text | construct <- requestConstructs req, text <- case construct of Ruby _ _ annotation _ -> [annotation]; Script _ annotation _ -> [annotation]; ReferenceMark _ annotation -> [annotation]; _ -> []])",[])
        , ("  | refused:_ <- refusals = Right (Refusal (Range refused refused))",["  | Just (code,range) <- paragraphRefusal req atoms = Right (Refusal code range)"])
        , ("  | null atoms = Right (Layout [] [])",["  | null atoms = Right (Layout [] [])","  | work > 8000000 = exhausted"])
        , ("      first <- search False",["      first <- search False","      if work + work > 8000000 && maybe False (\\limit -> lastCount first < limit) (requestWidowMinimum req)","        then exhausted","        else do"])
        , ("    candidates = choices req atoms",["    candidates = choices req atoms","    work = paragraphSearchWork req atoms (map candidateOffset candidates)","      (\\s e -> measuredWidth (measure req atoms (slice atoms s e) s e False))","    exhausted = Right (Refusal \"compose.transition-limit\" (Range 0 end))"])
        , ("shapedPairSplit :: ShapedText -> Bool",["pairedEdges :: ShapedText -> [Bool]"])
        , ("shapedPairSplit shape = any splits (zip texts (drop 1 texts))",["pairedEdges shape = map splits (zip texts (drop 1 texts))"])
        , ("    gaps = zipWith gap pieces (map Just (drop 1 pieces) ++ [Nothing])",["    gaps = holdReadings req atoms pieces (zipWith gap pieces (map Just (drop 1 pieces) ++ [Nothing]))"])
        , ("    carriedSpace a = atomClass a == 14 && any (\\b -> rangeEnd (atomRange b) == rangeStart (atomRange a) && atomClass b == 4 && atomRole b == SentenceTerminator) allAtoms",
           ["    carriedSpace a = atomClass a == 14 && any precedingMark allAtoms"
           ,"      where"
           ,"        precedingMark :: Atom -> Bool"
           ,"        precedingMark b = rangeEnd (atomRange b) == rangeStart (atomRange a)"
           ,"          && atomClass b == 4 && atomRole b == SentenceTerminator && sameLineContext req b a"
           ])
        , ("                   | requestWritingMode req == VerticalRl && placementFrame q == Proportional = RotateClockwise",["                   | requestWritingMode req == VerticalRl &&","                     (placementFrame q == Proportional || or [contains r (placementRange q) | Script r _ _ <- requestConstructs req]) = RotateClockwise"])
        ]
      uniqueLine (line,_) = length (filter (== line) original) == 1
      adjust line
        | line `elem` tests = []
        | otherwise = maybe [line] id (lookup line edits)
  unless (length selection == 10 && length tests == 4 && all uniqueLine edits) (Left "archived pair declarations differ")
  pure (SourceBytes.pack (unlines (concatMap adjust beforeSearch ++ map ("    " ++) selection ++ concatMap adjust afterSearch)))

costSharing :: ModSummary -> Ghc ()
costSharing summary = do
  let baseline = "engines/haskell/proof/LineCostBefore.hs"
  historicalSource <- liftIO (SourceBytes.readFile baseline >>= either fail pure . pairContext)
  let buffer = stringToStringBuffer (SourceBytes.unpack historicalSource)
  historicalParsed <- parseModule summary { ms_hspp_file = baseline, ms_hspp_buf = Just buffer, ms_parsed_mod = Nothing }
  currentParsed <- parseModule summary
  currentSource <- liftIO (SourceBytes.readFile "engines/haskell/src/Core.hs")
  liftIO $ either fail pure $ do
    oldContext <- costContext historicalParsed historicalSource
    newContext <- costContext currentParsed currentSource
    unless (oldContext == newContext) (Left "Core source outside the authenticated cost and layout functions changed")
  historical <- typecheckModule historicalParsed >>= desugarModule
  current <- typecheckModule currentParsed >>= desugarModule
  flags <- getSessionDynFlags
  let before = mg_binds (coreModule historical)
      after = mg_binds (coreModule current)
  liftIO $ either fail pure $ do
    lintProgram flags before
    lintProgram flags after
    (oldCost,oldBody) <- coreFunction before "Core.lineCost"
    (newCost,newBody) <- coreFunction after "Core.lineCost"
    lifted <- liftCost oldBody
    lintCore flags before lifted
    unless (eqType (CoreUtils.exprType lifted) (CoreUtils.exprType newBody) && eqCoreExpr lifted newBody)
      (Left "complete lineCost Core differs from the authenticated let lift")
    (_,oldLayout) <- coreFunction before "Core.layoutValidated"
    (_,newLayout) <- coreFunction after "Core.layoutValidated"
    undone <- undoCostCaller oldCost newCost newLayout
    lintCore flags before undone
    unless (eqType (CoreUtils.exprType oldLayout) (CoreUtils.exprType undone) && eqCoreExpr oldLayout undone)
      (Left "complete layout Core differs beyond the authenticated shared argument")

costContext :: ParsedModule -> SourceBytes.ByteString -> Either String [SourceBytes.ByteString]
costContext parsed source = do
  let declarations = hsmodDecls (unLoc (pm_parsed_source parsed))
      selectedDeclarations = [(label,getLocA declaration) | declaration@(L _ body) <- declarations,Just label <- [selectedDeclaration body]]
  unless (sort (map fst selectedDeclarations) == ["layoutValidated","lineCost","lineCost-signature"])
    (Left "authenticated cost source declaration inventory differs")
  intervals <- traverse sourceLines (map snd selectedDeclarations)
  pure [line | (index,line) <- zip [1..] (SourceBytes.lines source),not (any (\(start,end) -> start <= index && index <= end) intervals)]
  where
    selectedDeclaration (ValD _ FunBind {fun_id=name})
      | let label = occNameString (rdrNameOcc (unLoc name)),label `elem` ["layoutValidated","lineCost"] = Just label
    selectedDeclaration (SigD _ (TypeSig _ [name] _))
      | occNameString (rdrNameOcc (unLoc name)) == "lineCost" = Just "lineCost-signature"
    selectedDeclaration _ = Nothing
    sourceLines (RealSrcSpan span' _)
      | srcSpanStartCol span' == 1
      , [lastLine] <- take 1 (drop (srcSpanEndLine span'-1) (SourceBytes.lines source))
      , srcSpanEndCol span' == SourceBytes.length lastLine+1 = Right (srcSpanStartLine span',srcSpanEndLine span')
      | otherwise = Left "authenticated cost declaration must occupy complete source lines"
    sourceLines _ = Left "authenticated cost source location is unavailable"

lintProgram :: DynFlags -> Core.CoreProgram -> Either String ()
lintProgram flags bindings = mapM_ (lintCore flags bindings) [expression | binding <- bindings,(_,expression) <- Core.flattenBinds [binding]]

lintCore :: DynFlags -> Core.CoreProgram -> Core.CoreExpr -> Either String ()
lintCore flags bindings expression = case CoreLint.lintExpr (initLintConfig flags (Core.bindersOfBinds bindings)) expression of
  Nothing -> pure ()
  Just diagnostics -> Left ("authenticated Core lint failed: " ++ showSDocUnsafe (ppr diagnostics))

coreFunction :: Core.CoreProgram -> String -> Either String (Id,Core.CoreExpr)
coreFunction bindings wanted = case [(name,body) | Core.NonRec name body <- bindings,qualified (getName name) == wanted] of
  [entry] -> Right entry
  _ -> Left "authenticated Core function must have one nonrecursive binding"

liftCost :: Core.CoreExpr -> Either String Core.CoreExpr
liftCost expression = case Core.collectBinders expression of
  (request:arguments,Core.Let (Core.NonRec cache producer) body) | length arguments == 5 ->
    case producer of
      Core.App (Core.Var normalize) (Core.Var owner) | qualified (getName normalize) == "Normalize.normalize", owner == request ->
        let parameter = setIdInfo cache vanillaIdInfo
            scope = mkInScopeSet (exprFreeVars expression `unionVarSet` exprFreeVars body)
            substitution = CoreSubst.extendIdSubst (CoreSubst.mkEmptySubst scope) cache (Core.Var parameter)
        in Right (Core.mkLams (request:parameter:arguments) (CoreSubst.substExpr substitution body))
      _ -> Left "historical cost cache must normalize the same request"
  _ -> Left "historical cost must retain its unique outer normalization let"

undoCostCaller :: Id -> Id -> Core.CoreExpr -> Either String Core.CoreExpr
undoCostCaller oldCost newCost expression = case expression of
  Core.Lam request body -> do
    cache <- case [name | (name,Core.App (Core.Var normalize) (Core.Var owner)) <- outerCoreLets body
                        ,qualified (getName normalize) == "Normalize.normalize",owner == request] of
      [name] -> Right name
      _ -> Left "layout must share its unique outer normalization of the same request"
    (count,restored) <- replaceCostCall oldCost newCost request cache body
    unless (count == 1) (Left "layout must have one actual complete cost call")
    pure (Core.Lam request restored)
  _ -> Left "layout must bind its actual request"

outerCoreLets :: Core.CoreExpr -> [(Id,Core.CoreExpr)]
outerCoreLets (Core.Let binding body) = Core.flattenBinds [binding] ++ outerCoreLets body
outerCoreLets _ = []

replaceCostCall :: Id -> Id -> Id -> Id -> Core.CoreExpr -> Either String (Int,Core.CoreExpr)
replaceCostCall oldCost newCost request cache expression = case Core.collectArgs expression of
  (Core.Var callee,arguments) | callee == newCost -> case arguments of
    [Core.Var owner,Core.Var supplied,selectedAtoms,geometry,end,kind,widow]
      | owner == request,supplied == cache,eqType (varType callee) (varType newCost) ->
          Right (1,Core.mkApps (Core.Var oldCost) [Core.Var owner,selectedAtoms,geometry,end,kind,widow])
    _ -> Left "actual layout cost call must receive the same request and full shared atoms"
  _ -> descend expression
  where
    recur = replaceCostCall oldCost newCost request cache
    pair constructor left right = do
      (a,x) <- recur left
      (b,y) <- recur right
      pure (a+b,constructor x y)
    descend value = case value of
      Core.Var {} -> Right (0,value)
      Core.Lit {} -> Right (0,value)
      Core.Type {} -> Right (0,value)
      Core.Coercion {} -> Right (0,value)
      Core.App function argument -> pair Core.App function argument
      Core.Lam binder body -> do (count,result) <- recur body; pure (count,Core.Lam binder result)
      Core.Let (Core.NonRec binder rhs) body -> pair (Core.Let . Core.NonRec binder) rhs body
      Core.Let (Core.Rec bindings) body -> do
        transformed <- traverse (\(binder,rhs) -> do (count,result) <- recur rhs; pure (count,(binder,result))) bindings
        (count,result) <- recur body
        pure (count+sum (map fst transformed),Core.Let (Core.Rec (map snd transformed)) result)
      Core.Case scrutinee binder resultType alternatives -> do
        (count,result) <- recur scrutinee
        transformed <- traverse (\(Core.Alt constructor binders rhs) -> do (n,r) <- recur rhs; pure (n,Core.Alt constructor binders r)) alternatives
        pure (count+sum (map fst transformed),Core.Case result binder resultType (map snd transformed))
      Core.Cast body coercion -> do (count,result) <- recur body; pure (count,Core.Cast result coercion)
      Core.Tick tick body -> do (count,result) <- recur body; pure (count,Core.Tick tick result)

renamed :: TypecheckedModule -> Ghc (HsGroup GhcRn)
renamed checked = case tm_renamed_source checked of
  Nothing -> liftIO (fail "production renamed AST is absent")
  Just (group, _, _, _, _) -> pure group

selected :: [ModSummary] -> String -> Ghc ModSummary
selected summaries wanted = case filter ((== wanted) . moduleNameString . moduleName . ms_mod) summaries of
  [summary] -> pure summary
  _ -> liftIO (fail ("module identity differs: " ++ wanted))

checkGraph :: [ModSummary] -> IO ()
checkGraph summaries = do
  let expected = ["Arithmetic", "Constructs", "Core", "Embed", "Main", "Model", "Normalize", "Protocol", "Spacing", "Spec"]
      names = map (moduleNameString . moduleName . ms_mod) summaries
  unless (sort names == expected) (fail "production module inventory differs")
  mapM_ check summaries
  where
    check summary = do
      let name = moduleNameString (moduleName (ms_mod summary))
          directory = if name == "Main" then "app" else "src"
          expected = "engines/haskell" </> directory </> name ++ ".hs"
      unless (fmap normalise (ml_hs_file (ms_location summary)) == Just expected)
        (fail ("production source identity differs: " ++ name))
      unless (null (pluginModNames (ms_hspp_opts summary))) (fail "compiler plugins are outside the fragment")

normalized :: Outputable a => a -> String
normalized = unwords . words . showSDocUnsafe . ppr

expressions :: Data a => a -> [HsExpr GhcPs]
expressions value = maybe [] pure (cast value) ++ concat (gmapQ expressions value)

renamedExpressions :: Data a => a -> [HsExpr GhcRn]
renamedExpressions value = maybe [] pure (cast value) ++ concat (gmapQ renamedExpressions value)

renamedBindings :: Data a => a -> [HsBind GhcRn]
renamedBindings value = maybe [] pure (cast value) ++ concat (gmapQ renamedBindings value)

checkReflection :: ParsedModule -> IO ()
checkReflection parsed = do
  let source = unLoc (pm_parsed_source parsed)
  unless (null [() | L _ (SpliceD {}) <- hsmodDecls source]) (fail "declaration splices are outside the fragment")
  mapM_ check (expressions source)
  where
    paths = ["spec/derived/" ++ name ++ ".tsv" | name <- ["appendix-a", "folding", "ideographs", "scripts", "questions"]]
      ++ ["spec/captured/table" ++ show index ++ ".en.tsv" | index <- [1 :: Int .. 6]]
    allowed = ["$(embed " ++ show path ++ ")" | path <- paths]
    check :: HsExpr GhcPs -> IO ()
    check expression = case expression of
      HsUntypedSplice {} -> unless (normalized expression `elem` allowed) (fail ("unsupported splice: " ++ normalized expression))
      HsTypedSplice {} -> fail "typed splices are outside the fragment"
      HsTypedBracket {} -> fail "typed quotations are outside the fragment"
      HsUntypedBracket {} -> fail "quotations are outside the fragment"
      _ -> pure ()

checkDomains :: ParsedModule -> IO ()
checkDomains parsed = do
  let declarations = hsmodDecls (unLoc (pm_parsed_source parsed))
      named wanted = [normalized declaration | L _ (TyClD _ declaration@DataDecl {tcdLName = name}) <- declarations, normalized name == wanted]
      mode = "data WritingMode = HorizontalTb | VerticalRl deriving (Eq, Show)"
      frame = "data Frame = FullEm | Proportional | HalfEm deriving (Eq, Ord, Show)"
      transform = "data Transform = Identity | RotateClockwise | TateChuYokoTransform deriving (Eq, Show)"
      construct = "data Construct = Ruby !Range !RubyKind !ShapedText ![RubyRun] | TateChuYoko !Range | Warichu !Range | Formula !Range | EmphasisDots !Range !Char | Furiwake !Range !Int !Unit | Jidori !Range !Int | ReferenceMark !Range !ShapedText | Script !Range !ShapedText !ScriptPosition deriving (Eq, Show)"
      rubyKind = "data RubyKind = Mono | Group | Jukugo deriving (Eq, Show)"
  unless (named "WritingMode" == [mode]) (fail "WritingMode domain or derived equality differs")
  unless (named "Frame" == [frame]) (fail "Frame domain or derived equality differs")
  unless (named "Transform" == [transform]) (fail "Transform domain differs")
  unless (named "ScriptPosition" == ["data ScriptPosition = Superscript | Subscript deriving (Eq, Show)"]) (fail "ScriptPosition domain differs")
  unless (named "Construct" == [construct]) (fail "Construct domain differs")
  unless (named "RubyKind" == [rubyKind]) (fail "RubyKind domain differs")
  unless (null [() | L _ (InstD {}) <- declarations]) (fail "explicit Model instances are outside the fragment")

checkUnit :: TypecheckedModule -> IO ()
checkUnit checked = case tm_renamed_source checked of
  Just (group, _, _, _, _) -> case [rhs | declarations <- hs_tyclds group, L _ SynDecl {tcdLName = name, tcdRhs = rhs} <- group_tyclds declarations, qualified (unLoc name) == "Model.Unit"] of
    [L _ (HsTyVar _ _ integer)] | unWithUserRdr (unLoc integer) == integerTyConName -> pure ()
    _ -> fail "Model.Unit must resolve to builtin Integer"
  Nothing -> fail "Model renamed AST is absent"

functions :: HsGroup GhcRn -> [(Name, MatchGroup GhcRn (LHsExpr GhcRn))]
functions group = case hs_valds group of
  XValBindsLR (NValBinds bindings _) -> [(unLoc name, matches) | (_, values) <- bindings, L _ FunBind {fun_id = name, fun_matches = matches} <- values]
  _ -> []

externalNames :: String -> Ghc [Name]
externalNames moduleName' = do
  owner <- findModule (mkModuleName moduleName') Nothing
  information <- getModuleInfo owner
  case information of
    Just info -> pure (modInfoExports info)
    Nothing -> liftIO (fail ("native module information absent: " ++ moduleName'))

externalName :: String -> String -> Bool -> Ghc Name
externalName owner wanted typeName = do
  names <- externalNames owner
  case [name | name <- names, occurrence name == wanted, isTcOcc (nameOccName name) == typeName] of
    [name] -> pure name
    _ -> liftIO (fail ("native export identity differs: " ++ owner ++ "." ++ wanted))

resolvedType :: Name -> Ghc Type
resolvedType name = do
  found <- lookupName name
  case found of
    Just (ATyCon constructor) | tyConArity constructor == 0 -> pure (mkTyConTy constructor)
    _ -> liftIO (fail "source primitive type identity differs")

declaredType :: HsGroup GhcRn -> String -> Ghc Name
declaredType group wanted = case [unLoc name | declarations <- hs_tyclds group, L _ DataDecl {tcdLName=name} <- group_tyclds declarations, qualified (unLoc name) == wanted] of
  [name] -> pure name
  _ -> liftIO (fail ("source type declaration differs: " ++ wanted))

checkSourceTypes :: HsGroup GhcRn -> HsGroup GhcRn -> ParsedModule -> Ghc [(Name,String)]
checkSourceTypes model group parsed = do
  let declarations = hsmodDecls (unLoc (pm_parsed_source parsed))
      shapes = [normalized declaration | L _ (TyClD _ declaration@DataDecl {tcdLName=name}) <- declarations, normalized name == "PreparedSource"]
  unless (shapes == ["newtype PreparedSource = PreparedSource BS.ByteString"])
    (liftIO (fail "prepared source must be a private single ByteString newtype"))
  bytes <- externalName "Data.ByteString" "ByteString" True >>= resolvedType
  text <- externalName "Data.Text" "Text" True >>= resolvedType
  rangeName <- declaredType model "Model.Range"
  range <- resolvedType rangeName
  rangeInformation <- lookupName rangeName
  case rangeInformation of
    Just (ATyCon constructor) -> case tyConDataCons constructor of
      [held] | [start,finish] <- dataConOrigArgTys held
        , eqType (scaledThing start) intTy && eqType (scaledThing finish) intTy
        , map (qualified . flSelector) (dataConFieldLabels held) == ["Model.rangeStart","Model.rangeEnd"] -> pure ()
      _ -> liftIO (fail "source range offsets must retain builtin Int")
    _ -> liftIO (fail "source range native type differs")
  preparedName <- declaredType group "Normalize.PreparedSource"
  prepared <- resolvedType preparedName
  information <- lookupName preparedName
  exports <- externalNames "Normalize"
  case information of
    Just (ATyCon constructor) | isNewTyCon constructor -> case tyConDataCons constructor of
      [held] | null (dataConFieldLabels held), getName held `notElem` exports
        , [field] <- dataConOrigArgTys held, eqType (scaledThing field) bytes -> pure ()
      _ -> liftIO (fail "prepared source representation or constructor export differs")
    _ -> liftIO (fail "prepared source must retain native newtype representation")
  atomName <- declaredType group "Normalize.Atom"
  atomType <- lookupName atomName
  case atomType of
    Just (ATyCon constructor) -> case tyConDataCons constructor of
      [held] | map (qualified . flSelector) (dataConFieldLabels held) == map ("Normalize." ++) ["atomIndex","atomRange","atomText","atomSize","atomFrame","atomRole","atomClass","atomOwn","atomRaw","atomTrims","atomConstructs"] -> pure ()
      _ -> liftIO (fail "prepared atom native field layout differs")
    _ -> liftIO (fail "prepared atom native constructor differs")
  checkFunctionType group "Normalize.prepareSource" (mkVisFunTysMany [text] prepared)
  checkFunctionType group "Normalize.preparedSlice" (mkVisFunTysMany [prepared,range] text)
  checkFunctionType group "Normalize.sourceSlice" (mkVisFunTysMany [text,range] text)
  sequence [do name <- externalName owner function False; pure (name,translation)
           | (owner,function,translation) <- [("Data.Text.Encoding","encodeUtf8","encode"),("Data.Text.Encoding","decodeUtf8","decode"),("Data.ByteString","take","take"),("Data.ByteString","drop","drop")]]

data SourceSort = SourceText | SourceBytes | SourceOffset | SourcePrepared | SourceRange deriving Eq

sourcePattern :: SourceSort -> String -> LPat GhcRn -> Either String [(Name,(SourceSort,String))]
sourcePattern kind value (L _ (ParPat _ nested)) = sourcePattern kind value nested
sourcePattern kind value (L _ (VarPat _ name)) = Right [(unLoc name,(kind,value))]
sourcePattern SourcePrepared value (L _ ConPat {pat_con=name,pat_args=PrefixCon [bytes]})
  | qualified (unWithUserRdr (unLoc name)) == "Normalize.PreparedSource" = sourcePattern SourceBytes (value ++ ".bytes") bytes
sourcePattern SourceRange value (L _ ConPat {pat_con=name,pat_args=PrefixCon [start,finish]})
  | qualified (unWithUserRdr (unLoc name)) == "Model.Range" =
      (++) <$> sourcePattern SourceOffset (value ++ ".start") start <*> sourcePattern SourceOffset (value ++ ".finish") finish
sourcePattern _ _ _ = Left "source helper pattern is outside the native fragment"

sourceTerm :: [(Name,String)] -> [(Name,(SourceSort,String))] -> HsExpr GhcRn -> Either String (SourceSort,String)
sourceTerm primitives environment expression = case stripExpression expression of
  HsVar _ name | Just value <- lookup (unWithUserRdr (unLoc name)) environment -> Right value
  OpApp _ left (L _ (HsVar _ operator)) right | unWithUserRdr (unLoc operator) == minusName -> do
    a <- argument SourceOffset left
    b <- argument SourceOffset right
    pure (SourceOffset,"(ops.difference " ++ a ++ " " ++ b ++ ")")
  value | Just (function,arguments) <- applicationView value -> do
    (parameters,result,operation) <- case lookup function primitives of
      Just "encode" -> Right ([SourceText],SourceBytes,"ops.encode")
      Just "decode" -> Right ([SourceBytes],SourceText,"ops.decode")
      Just "take" -> Right ([SourceOffset,SourceBytes],SourceBytes,"ops.take")
      Just "drop" -> Right ([SourceOffset,SourceBytes],SourceBytes,"ops.drop")
      _ -> case qualified function of
        "Normalize.PreparedSource" -> Right ([SourceBytes],SourcePrepared,"PreparedBytes.mk")
        "Normalize.prepareSource" -> Right ([SourceText],SourcePrepared,"productionPrepareSource ops")
        "Normalize.preparedSlice" -> Right ([SourcePrepared,SourceRange],SourceText,"productionPreparedSlice ops")
        _ -> Left "source operation binding is outside the native fragment"
    unless (length parameters == length arguments) (Left "source operation arity differs")
    values <- sequence (zipWith argument parameters arguments)
    pure (result,"(" ++ unwords (operation:values) ++ ")")
  _ -> Left "source expression is outside the native fragment"
  where
    argument expected value = do
      (actual,rendered) <- sourceTerm primitives environment (unLoc value)
      unless (actual == expected) (Left "source expression domain differs")
      pure rendered

sourceFragments :: [(Name,String)] -> HsGroup GhcRn -> Either String [String]
sourceFragments primitives group = sequence
  [extractSource "prepareSource" [(SourceText,"text")] SourcePrepared
  ,extractSource "preparedSlice" [(SourcePrepared,"source"),(SourceRange,"range")] SourceText
  ,extractSource "sourceSlice" [(SourceText,"text"),(SourceRange,"range")] SourceText]
  where
    extractSource wanted arguments result = case [matches | (name,matches) <- functions group, qualified name == "Normalize." ++ wanted] of
      [MG _ alternatives] -> case unLoc alternatives of
        [L _ Match {m_pats=patterns,m_grhss=rhs}] -> do
          unless (length (unLoc patterns) == length arguments) (Left "source helper argument count differs")
          environment <- concat <$> sequence (zipWith (uncurry sourcePattern) arguments (unLoc patterns))
          body <- unguarded rhs
          (actual,term') <- sourceTerm primitives environment (unLoc body)
          unless (actual == result) (Left "source helper result domain differs")
          pure ("source." ++ wanted ++ "\t" ++ term')
        _ -> Left "source helper equations differ"
      _ -> Left "source helper binding absent or ambiguous"

checkIntegerType :: HsGroup GhcRn -> String -> Int -> Ghc ()
checkIntegerType group function arity = checkFunctionType group function (mkVisFunTysMany (replicate arity integerTy) integerTy)

checkFunctionType :: HsGroup GhcRn -> String -> Type -> Ghc ()
checkFunctionType group function expected = case [name | (name, _) <- functions group, qualified name == function] of
  [name] -> do
    found <- lookupName name
    case found of
      Just (AnId identifier) | eqType (varType identifier) expected -> pure ()
      _ -> liftIO (fail (function ++ " must have the builtin Integer domain"))
  _ -> liftIO (fail (function ++ " binding is absent or ambiguous"))

checkKeyType :: HsGroup GhcRn -> HsGroup GhcRn -> Ghc ()
checkKeyType model protocol = case [unLoc name | declarations <- hs_tyclds model, L _ DataDecl {tcdLName = name} <- group_tyclds declarations, qualified (unLoc name) == "Model.Frame"] of
  [name] -> do
    found <- lookupName name
    case found of
      Just (ATyCon constructor) -> checkFunctionType protocol "Protocol.clusterKeyAdmitted" (mkVisFunTysMany [mkTyConTy constructor, integerTy, boolTy] boolTy)
      _ -> liftIO (fail "Frame type identity differs")
  _ -> liftIO (fail "Frame type binding differs")

checkClassTypes :: HsGroup GhcRn -> HsGroup GhcRn -> Ghc ()
checkClassTypes model group = do
  construct <- declaredType model "Model.Construct" >>= resolvedType
  mode <- declaredType model "Model.WritingMode" >>= resolvedType
  maybeName <- externalName "Prelude" "Maybe" True
  information <- lookupName maybeName
  optional <- case information of
    Just (ATyCon constructor) | tyConArity constructor == 1 -> pure (mkTyConApp constructor [intTy])
    _ -> liftIO (fail "annotation optional class must retain native Maybe Int")
  checkFunctionType group "Normalize.annotationClass" (mkVisFunTysMany [construct] optional)
  checkFunctionType group "Normalize.firstAnnotationClass" (mkVisFunTysMany [mkListTy construct] optional)
  mapM_ (\name -> checkFunctionType group ("Normalize." ++ name) (mkVisFunTysMany [construct] boolTy)) ["isTateChuYoko","isFormula"]
  checkFunctionType group "Normalize.constructClass" (mkVisFunTysMany [mode,intTy,optional,mkListTy construct] intTy)
  exports <- externalNames "Normalize"
  unless (null [name | (name,_) <- functions group,occurrence name `elem` ["annotationClass","firstAnnotationClass","isTateChuYoko","isFormula","constructClass"],name `elem` exports])
    (liftIO (fail "annotation priority helpers must remain private"))

classConstructs :: [String]
classConstructs = ["RubyMono","RubyGroup","RubyJukugo","TateChuYoko","Warichu","Formula","EmphasisDots","Furiwake","Jidori","ReferenceMark","Script"]

classPattern :: LPat GhcRn -> Either String [String]
classPattern (L _ (WildPat _)) = Right classConstructs
classPattern (L _ ConPat {pat_con=constructor,pat_args=RecCon (HsRecFields _ [] Nothing)})
  | qualified name == "Model.Ruby" = Right ["RubyMono","RubyGroup","RubyJukugo"]
  | qualified name == "Model." ++ occurrence name,occurrence name `elem` constructors = Right [occurrence name]
  where name = unWithUserRdr (unLoc constructor)
classPattern (L _ ConPat {pat_con=constructor,pat_args=PrefixCon [L _ (WildPat _),L _ ConPat {pat_con=kind,pat_args=PrefixCon []},L _ (WildPat _),L _ (WildPat _)]})
  | qualified (unWithUserRdr (unLoc constructor)) == "Model.Ruby",qualified name `elem` ["Model.Mono","Model.Group","Model.Jukugo"] = Right ["Ruby" ++ occurrence name]
  where name = unWithUserRdr (unLoc kind)
classPattern _ = Left "annotation patterns must preserve RubyKind and ignore only unused payloads"

classCase :: HsGroup GhcRn -> String -> (LHsExpr GhcRn -> Either String String) -> Either String [String]
classCase group wanted render = do
  (parameters,body) <- functionBodyNamed group wanted 1
  case (parameters,stripExpression (unLoc body)) of
    ([construct],HsCase _ actual (MG _ alternatives)) | expressionName actual == Just construct -> do
      branches <- traverse branchValue (unLoc alternatives)
      traverse (select branches) classConstructs
    _ -> Left "annotation leaf must scrutinize its actual Construct argument"
  where
    branchValue (L _ Match {m_pats=patterns,m_grhss=rhs}) = case unLoc patterns of
      [pattern] -> (,) <$> classPattern pattern <*> (unguarded rhs >>= render)
      _ -> Left "annotation leaf branch inventory differs"
    select branches kind = case [value | (patterns,value) <- branches,kind `elem` patterns] of
      value:_ -> Right ("class." ++ occurrenceName ++ "." ++ kind ++ "\t" ++ value)
      _ -> Left "annotation leaf constructor coverage differs"
    occurrenceName = reverse (takeWhile (/='.') (reverse wanted))

classInteger :: LHsExpr GhcRn -> Maybe String
classInteger expression = case stripExpression (unLoc expression) of
  HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral value}
    | unLoc from == fromIntegerName,0 <= il_value value,il_value value <= 2147483647 -> Just (show (il_value value))
  _ -> Nothing

classOption :: LHsExpr GhcRn -> Either String String
classOption expression = case applicationView (unLoc expression) of
  Just (constructor,[]) | qualified constructor == "GHC.Internal.Maybe.Nothing" -> Right "none"
  Just (constructor,[value]) | qualified constructor == "GHC.Internal.Maybe.Just",Just number <- classInteger value -> Right ("some " ++ number)
  _ -> Left "annotation class leaf is outside the native Maybe Int fragment"

classBoolean :: LHsExpr GhcRn -> Either String String
classBoolean expression = case expressionName expression of
  Just constructor | constructor == getName trueDataCon -> Right "true"
  Just constructor | constructor == getName falseDataCon -> Right "false"
  _ -> Left "annotation kind leaf must return a native Boolean constructor"

classFragments :: ListBindings -> HsGroup GhcRn -> Either String [String]
classFragments lists group = do
  annotations <- classCase group "Normalize.annotationClass" classOption
  tcy <- classCase group "Normalize.isTateChuYoko" classBoolean
  formula <- classCase group "Normalize.isFormula" classBoolean
  first <- firstClassFragments group
  (parameters,body) <- functionBodyNamed group "Normalize.constructClass" 4
  case parameters of
    [mode,ordinary,math,constructs] -> do
      (result,value) <- classTerm lists [(mode,(ClassMode,"mode")),(ordinary,(ClassInt,"ordinary")),(math,(ClassOption,"math")),(constructs,(ClassList,"constructs"))] (unLoc body)
      unless (result == ClassInt) (Left "annotation assembly must return the native class value")
      Right (annotations ++ tcy ++ formula ++ first ++ ["class.assembly\t" ++ value])
    _ -> Left "annotation assembly parameter inventory differs"

firstClassFragments :: HsGroup GhcRn -> Either String [String]
firstClassFragments group = case [(identity,matches) | (identity,matches) <- functions group,qualified identity == "Normalize.firstAnnotationClass"] of
  [(identity,MG _ alternatives)] -> case unLoc alternatives of
    [L _ Match {m_pats=emptyPatterns,m_grhss=emptyRhs},L _ Match {m_pats=stepPatterns,m_grhss=stepRhs}] -> do
      case unLoc emptyPatterns of [pattern] | emptyListPattern pattern -> pure (); _ -> Left "annotation search must handle the empty builtin list"
      empty <- unguarded emptyRhs >>= classOption
      (construct,rest) <- case unLoc stepPatterns of
        [pattern] -> consPattern pattern >>= \(first,tailPattern) -> (,) <$> patternVariable first <*> patternVariable tailPattern
        _ -> Left "annotation search must recurse over actual list members"
      body <- unguarded stepRhs
      case stripExpression (unLoc body) of
        HsCase _ classified branches | Just (leaf,[actual]) <- applicationView (unLoc classified),qualified leaf == "Normalize.annotationClass",expressionName actual == Just construct -> do
          (value,yes,no) <- classMaybeBranches branches
          some <- firstTerm identity rest value yes
          none <- firstTerm identity rest value no
          Right ["class.firstEmpty\t" ++ empty,"class.firstSome\t" ++ some,"class.firstNone\t" ++ none]
        _ -> Left "annotation search must classify its actual head construct"
    _ -> Left "annotation search equation inventory differs"
  _ -> Left "annotation search binding is absent or ambiguous"
  where
    firstTerm identity rest value expression = case applicationView (unLoc expression) of
      Just (constructor,[actual]) | qualified constructor == "GHC.Internal.Maybe.Just",expressionName actual == Just value -> Right "some value"
      Just (constructor,[choice]) | qualified constructor == "GHC.Internal.Maybe.Just" -> case applicationView (unLoc choice) of
        Just (optional,[fallback,recur]) | samePackage optional eqName,qualified optional == "GHC.Internal.Data.Maybe.fromMaybe",expressionName fallback == Just value
          , Just (recursive,[actual]) <- applicationView (unLoc recur),recursive == identity,expressionName actual == Just rest -> Right "some ((productionFirstAnnotation rest).getD value)"
        _ -> Left "annotation search result must preserve its selected head class or actual tail recursion"
      Just (recursive,[actual]) | recursive == identity,expressionName actual == Just rest -> Right "productionFirstAnnotation rest"
      _ -> Left "annotation search result must preserve its selected head class or actual tail recursion"

classMaybeBranches :: MatchGroup GhcRn (LHsExpr GhcRn) -> Either String (Name,LHsExpr GhcRn,LHsExpr GhcRn)
classMaybeBranches (MG _ alternatives) = case unLoc alternatives of
  [L _ Match {m_pats=somePatterns,m_grhss=someRhs},L _ Match {m_pats=nonePatterns,m_grhss=noneRhs}] -> do
    value <- case unLoc somePatterns of
      [L _ ConPat {pat_con=constructor,pat_args=PrefixCon [pattern]}] | qualified (unWithUserRdr (unLoc constructor)) == "GHC.Internal.Maybe.Just" -> patternVariable pattern
      _ -> Left "annotation optional result must preserve its actual Just payload"
    case unLoc nonePatterns of
      [L _ ConPat {pat_con=constructor,pat_args=PrefixCon []}] | qualified (unWithUserRdr (unLoc constructor)) == "GHC.Internal.Maybe.Nothing" -> pure ()
      _ -> Left "annotation optional result must handle actual Nothing"
    (,,) value <$> unguarded someRhs <*> unguarded noneRhs
  _ -> Left "annotation optional result branch inventory differs"

data ClassSort = ClassMode | ClassInt | ClassOption | ClassList | ClassBool deriving Eq

classTerm :: ListBindings -> [(Name,(ClassSort,String))] -> HsExpr GhcRn -> Either String (ClassSort,String)
classTerm lists environment expression = case stripExpression expression of
  HsVar _ name | Just value <- lookup (unWithUserRdr (unLoc name)) environment -> Right value
  HsIf _ condition yes no -> do
    conditionValue <- argument ClassBool condition
    (result,yesValue) <- recur yes
    noValue <- argument result no
    pure (result,"(if " ++ conditionValue ++ " then " ++ yesValue ++ " else " ++ noValue ++ ")")
  HsCase _ classified branches -> do
    option <- argument ClassOption classified
    (value,yes,no) <- classMaybeBranches branches
    (result,yesValue) <- classTerm lists ((value,(ClassInt,"value")):environment) (unLoc yes)
    noValue <- argument result no
    pure (result,"(match " ++ option ++ " with | some value => " ++ yesValue ++ " | none => " ++ noValue ++ ")")
  OpApp _ left (L _ (HsVar _ operator)) right
    | standard name eqName "&&" || standard name eqName "||" -> do
        a <- argument ClassBool left
        b <- argument ClassBool right
        pure (ClassBool,"(" ++ a ++ " " ++ occurrence name ++ " " ++ b ++ ")")
    | name == eqName,Just constructor <- expressionName right,qualified constructor `elem` ["Model.HorizontalTb","Model.VerticalRl"] -> do
        actual <- argument ClassMode left
        pure (ClassBool,"decide (" ++ actual ++ " = ." ++ (if occurrence constructor == "VerticalRl" then "vertical" else "horizontal") ++ ")")
    | standard name eqName "<=" || standard name eqName "<" -> do
        a <- argument ClassInt left
        b <- argument ClassInt right
        pure (ClassBool,"decide (" ++ a ++ " " ++ occurrence name ++ " " ++ b ++ ")")
    where name = unWithUserRdr (unLoc operator)
  expression' | Just number <- classInteger (noLocA expression') -> Right (ClassInt,number)
  expression' | Just (callee,arguments) <- applicationView expression' -> case arguments of
    [predicate,constructs] | callee == nativeAny lists,Just kind <- expressionName predicate,qualified kind `elem` ["Normalize.isTateChuYoko","Normalize.isFormula"] -> do
      members <- argument ClassList constructs
      pure (ClassBool,"(" ++ members ++ ".any " ++ (if occurrence kind == "isFormula" then "productionFormulaKind" else "productionTcyKind") ++ ")")
    [constructs] | qualified callee == "Normalize.firstAnnotationClass" -> do
      members <- argument ClassList constructs
      pure (ClassOption,"(productionFirstAnnotation " ++ members ++ ")")
    [ordinary,math] | samePackage callee eqName,qualified callee == "GHC.Internal.Data.Maybe.fromMaybe" -> do
      fallback <- argument ClassInt ordinary
      option <- argument ClassOption math
      pure (ClassInt,"(" ++ option ++ ".getD " ++ fallback ++ ")")
    _ -> Left "annotation assembly operation is outside the native scalar fragment"
  _ -> Left "annotation assembly expression is outside the native scalar fragment"
  where
    recur = classTerm lists environment . unLoc
    argument expected value = do
      (actual,result) <- recur value
      unless (actual == expected) (Left "annotation assembly native argument sort differs")
      pure result

classCallerBindings :: ListBindings -> (Name,Name) -> HsGroup GhcRn -> Either String ()
classCallerBindings lists (zipWithName,secondName) group = do
  request <- case functionArguments group "Normalize.normalize" of Right [value] -> Right value; _ -> Left "annotation caller request binding differs"
  shape <- namedOuter group "Normalize.normalize" "shape"
  callback <- namedOuter group "Normalize.normalize" "atom"
  entry <- directFunctionResult group "Normalize.normalize"
  case applicationView (unLoc entry) of
    Just (mapper,[actual,indexes,clusters]) | mapper == zipWithName,expressionName actual == Just callback,nativeIndexes indexes,projectionOf "Model.shapedClusters" shape clusters -> pure ()
    _ -> Left "annotation class must be consumed by the actual normalized cluster loop"
  arguments <- bindingArguments group callback
  result <- case [rhs | FunBind {fun_id=name,fun_matches=MG _ alternatives} <- renamedBindings group,unLoc name == callback,L _ Match {m_grhss=rhs} <- unLoc alternatives] of
    [rhs] -> directResult rhs
    _ -> Left "annotation actual Atom producer differs"
  case (arguments,applicationView (unLoc result)) of
    ([index,cluster],Just (constructor,[actualIndex,range,text,size,frame,role,classification,_own,_raw,_trims,constructs])) | qualified constructor == "Normalize.Atom",expressionName actualIndex == Just index -> do
      (rangeName,textName,sizeName,frameName,roleName,className,constructsName) <- case map expressionName [range,text,size,frame,role,classification,constructs] of
        [Just r,Just t,Just s,Just f,Just ro,Just cl,Just cs] -> Right (r,t,s,f,ro,cl,cs)
        _ -> Left "annotation class must be the actual returned Atom field"
      rangeBody <- bindingBody group rangeName
      unless (projectionOf "Model.clusterRange" cluster rangeBody) (Left "annotation coverage must use the actual cluster range")
      roleBody <- bindingBody group roleName
      unless (projectionOf "Model.clusterRole" cluster roleBody) (Left "annotation ordinary role must use the actual cluster role")
      classBody <- bindingBody group className
      ordinaryName <- case applicationView (unLoc classBody) of
        Just (helper,[mode,ordinary,math,members]) | qualified helper == "Normalize.constructClass",projectionOf "Model.requestWritingMode" request mode
          , Just ordinaryIdentity <- expressionName ordinary,Just (mathName,[actualText]) <- applicationView (unLoc math),qualified mathName == "Spec.mathClass",expressionName actualText == Just textName
          , Just (mapper,[second,input]) <- applicationView (unLoc members),mapper == nativeMap lists,expressionName second == Just secondName,expressionName input == Just constructsName -> Right ordinaryIdentity
        _ -> Left "annotation consumed class must use actual mode, ordinary class, math text and memberships"
      ordinary <- bindingBody group ordinaryName
      case applicationView (unLoc ordinary) of
        Just (classifierName,[style,mode,f,s,ro,t]) | qualified classifierName == "Spec.classify",projectionOf "Model.requestStyle" request style,projectionOf "Model.requestWritingMode" request mode
          , map expressionName [f,s,ro,t] == map Just [frameName,sizeName,roleName,textName] -> pure ()
        _ -> Left "annotation ordinary fallback must classify the actual Atom inputs"
      members <- bindingBody group constructsName
      checkClassMembership lists request rangeName members
    _ -> Left "annotation class must reach its actual native Atom class field"
  where
    nativeIndexes value = case stripExpression (unLoc value) of ArithSeq _ _ (From initial) -> isZero (unLoc initial); _ -> False

checkClassMembership :: ListBindings -> Name -> Name -> LHsExpr GhcRn -> Either String ()
checkClassMembership lists request range value = case stripExpression (unLoc value) of
  HsDo _ ListComp parts -> case map unLoc (unLoc parts) of
    [BindStmt _ (L _ (TuplePat _ [indexPattern,constructPattern] Boxed)) input,BodyStmt _ condition _ _,LastStmt _ result _ _] -> do
      index <- patternVariable indexPattern
      construct <- patternVariable constructPattern
      case applicationView (unLoc input) of
        Just (zipName,[indexes,source]) | zipName == nativeZip lists,projectionOf "Model.requestConstructs" request source -> case stripExpression (unLoc indexes) of
          ArithSeq _ _ (From initial) | isZero (unLoc initial) -> pure ()
          _ -> Left "annotation declaration indexes must preserve their original enumeration"
        _ -> Left "annotation memberships must traverse actual request declarations in order"
      case stripExpression (unLoc condition) of
        OpApp _ covering (L _ (HsVar _ containment)) actual | qualified (unWithUserRdr (unLoc containment)) == "Normalize.contains",projectionOf "Model.constructRange" construct covering,expressionName actual == Just range -> pure ()
        _ -> Left "annotation memberships must retain actual covering construct ranges"
      fields <- tupleExpressions result
      unless (map expressionName fields == map Just [index,construct]) (Left "annotation memberships must preserve the actual declaration and index pair")
    _ -> Left "annotation membership comprehension must preserve its actual generator, coverage and pair result"
  _ -> Left "annotation memberships must remain the actual filtered declaration comprehension"

classRangeProducer :: HsGroup GhcRn -> Either String ()
classRangeProducer group = do
  (parameters,body) <- functionBodyNamed group "Model.constructRange" 1
  case (parameters,stripExpression (unLoc body)) of
    ([construct],HsCase _ actual (MG _ alternatives)) | expressionName actual == Just construct -> do
      found <- traverse branchRange (unLoc alternatives)
      unless (sort found == sort constructors) (Left "annotation range projection constructor inventory differs")
    _ -> Left "annotation ranges must project from their actual construct"
  where
    branchRange (L _ Match {m_pats=patterns,m_grhss=rhs}) = case unLoc patterns of
      [L _ ConPat {pat_con=constructor,pat_args=PrefixCon (first:rest)}] | qualified name == "Model." ++ occurrence name,occurrence name `elem` constructors -> do
        range <- patternVariable first
        unless (all wildcard rest && length rest == payloads (occurrence name)) (Left "annotation range projection must ignore only its actual remaining payloads")
        result <- unguarded rhs
        unless (expressionName result == Just range) (Left "annotation range projection must return its actual first range field")
        Right (occurrence name)
        where name = unWithUserRdr (unLoc constructor)
      _ -> Left "annotation range projection pattern differs"
    wildcard (L _ (WildPat _)) = True
    wildcard _ = False
    payloads name = case name of "Ruby" -> 3; "Furiwake" -> 2; "EmphasisDots" -> 1; "Jidori" -> 1; "ReferenceMark" -> 1; "Script" -> 2; _ -> 0

classCoverage :: ListBindings -> HsGroup GhcRn -> Either String [String]
classCoverage lists group = case [(matches) | (name,matches) <- functions group,qualified name == "Normalize.contains"] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats=patterns,m_grhss=rhs}] -> case unLoc patterns of
      [outer,inner] -> do
        (start,finish) <- rangeParameters outer
        (innerStart,innerFinish) <- rangeParameters inner
        body <- unguarded rhs
        (result,value) <- classTerm lists [(start,(ClassInt,"start")),(finish,(ClassInt,"finish")),(innerStart,(ClassInt,"innerStart")),(innerFinish,(ClassInt,"innerFinish"))] (unLoc body)
        unless (result == ClassBool) (Left "annotation containment must return its native Boolean comparison")
        Right ["class.coverage\t" ++ value]
      _ -> Left "annotation containment range argument inventory differs"
    _ -> Left "annotation containment equation inventory differs"
  _ -> Left "annotation containment binding differs"
  where
    rangeParameters (L _ (ParPat _ nested)) = rangeParameters nested
    rangeParameters (L _ ConPat {pat_con=constructor,pat_args=PrefixCon [start,finish]}) | qualified (unWithUserRdr (unLoc constructor)) == "Model.Range" = (,) <$> patternVariable start <*> patternVariable finish
    rangeParameters _ = Left "annotation containment must use actual native Range fields"

checkTcyType :: HsGroup GhcRn -> HsGroup GhcRn -> HsGroup GhcRn -> Ghc ()
checkTcyType model normalize group = case [unLoc name | declarations <- hs_tyclds normalize,L _ DataDecl {tcdLName=name} <- group_tyclds declarations,qualified (unLoc name) == "Normalize.Atom"] of
  [name] -> do
    found <- lookupName name
    case found of
      Just (ATyCon constructor) -> do
        checkFunctionType group "Constructs.tateChuYokoExtent" (mkVisFunTysMany [mkListTy (mkTyConTy constructor)] integerTy)
        sizeName <- declaredType model "Model.Size"
        size <- lookupName sizeName
        case size of
          Just (ATyCon sizeType) -> case tyConDataCons sizeType of
            [held] | map (qualified . flSelector) (dataConFieldLabels held) == ["Model.sizeInline","Model.sizeBlock"]
              , all ((`eqType` integerTy) . scaledThing) (dataConOrigArgTys held),length (dataConOrigArgTys held) == 2 -> pure ()
            _ -> liftIO (fail "TCY Size native axis layout or Integer domain differs")
          _ -> liftIO (fail "TCY Size native constructor differs")
        pieceName <- declaredType group "Constructs.Piece"
        piece <- lookupName pieceName
        case piece of
          Just (ATyCon productType) -> case tyConDataCons productType of
            [held] | map (qualified . flSelector) (dataConFieldLabels held) == map ("Constructs." ++) ["pieceAtoms","piecePlacements","pieceWidth","pieceHeight","pieceFirst","pieceLast","pieceStructure","pieceJidoriPlan","pieceInteriorSpacing","pieceBlockCentering"] -> pure ()
            _ -> liftIO (fail "TCY Piece native field layout differs")
          _ -> liftIO (fail "TCY Piece native constructor differs")
      _ -> liftIO (fail "TCY atom type identity differs")
  _ -> liftIO (fail "TCY atom type domain differs")

tcyAggregate :: HsGroup GhcRn -> Either String [String]
tcyAggregate group = case [(identity,matches) | (identity,matches) <- functions group,qualified identity == "Constructs.tateChuYokoExtent"] of
  [(identity,MG _ alternatives)] -> case unLoc alternatives of
    [L _ Match {m_pats=emptyPatterns,m_grhss=emptyRhs},L _ Match {m_pats=stepPatterns,m_grhss=stepRhs}] -> do
      case unLoc emptyPatterns of
        [pattern] | emptyListPattern pattern -> pure ()
        _ -> Left "TCY aggregate must handle the empty builtin list"
      empty <- unguarded emptyRhs
      unless (isZero (unLoc empty)) (Left "TCY aggregate empty result must be zero")
      (atom,rest) <- case unLoc stepPatterns of
        [pattern] -> do
          (first,tailPattern) <- consPattern pattern
          (,) <$> patternVariable first <*> patternVariable tailPattern
        _ -> Left "TCY aggregate must recurse over builtin list members"
      body <- unguarded stepRhs
      case applicationView (unLoc body) of
        Just (operator,[block,tailResult]) | standard operator eqName "max" || standard operator eqName "min" -> do
          unless (case applicationView (unLoc block) of
            Just (axis,[size]) -> qualified axis == "Model.sizeBlock" && projectionOf "Normalize.atomSize" atom size
            _ -> False) (Left "TCY aggregate must read the actual member effective block size")
          unless (case applicationView (unLoc tailResult) of
            Just (recursive,[tailValue]) -> recursive == identity && expressionName tailValue == Just rest
            _ -> False) (Left "TCY aggregate recursion must consume the strict actual tail")
          Right ["tcyEmpty\t0","tcyStep\t" ++ occurrence operator ++ " block (productionTcyExtent rest)"]
        _ -> Left "TCY aggregate is outside the native Integer maximum fragment"
    _ -> Left "TCY aggregate equation inventory differs"
  _ -> Left "TCY aggregate binding is absent or ambiguous"

tcyCallerBindings :: ListBindings -> (Name,Name) -> HsGroup GhcRn -> HsGroup GhcRn -> HsGroup GhcRn -> Either String ()
tcyCallerBindings lists wireOperators normalize protocol group = do
  checkTcyWireSize wireOperators protocol
  checkTcyMetrics normalize
  parameters <- functionArguments group "Constructs.renderStructure"
  body <- directFunctionResult group "Constructs.renderStructure"
  case (parameters,stripExpression (unLoc body)) of
    ([_request,construct,atoms,_pressure],HsCase _ scrutinee (MG _ alternatives)) | expressionName scrutinee == Just construct ->
      case [rhs | L _ Match {m_pats=patterns,m_grhss=rhs} <- unLoc alternatives,
        [L _ ConPat {pat_con=constructor,pat_args=RecCon (HsRecFields _ [] Nothing)}] <- [unLoc patterns],qualified (unWithUserRdr (unLoc constructor)) == "Model.TateChuYoko"] of
        [rhs] -> do
          result <- unguarded rhs
          fields <- tupleExpressions result
          case fields of
            [_placements,width,_height,_centering] -> unless (case applicationView (unLoc width) of
              Just (helper,[members]) -> qualified helper == "Constructs.tateChuYokoExtent" && expressionName members == Just atoms
              _ -> False) (Left "TCY returned width must consume its actual members' aggregate")
            _ -> Left "TCY returned geometry tuple differs"
        _ -> Left "TCY render branch must be unique and consume its actual construct"
    _ -> Left "TCY rendering must scrutinize its actual construct"
  checkTcyStructure lists group
  checkTcyMargin group

checkTcyMargin :: HsGroup GhcRn -> Either String ()
checkTcyMargin group = do
  let caller = "Constructs.annotate"
  arguments <- functionArguments group caller
  depth <- namedOuter group caller "baseHeight"
  values <- consumedExpressions group caller
  case (arguments,namedCalls "Constructs.tateChuYokoRightMargin" 1 values) of
    ([_request,atoms,_placements],[[input]])
      | Just (clamp,[zero,difference]) <- applicationView (unLoc input)
      , standard clamp eqName "max",isZero (unLoc zero)
      , OpApp _ line (L _ (HsVar _ minus)) width <- stripExpression (unLoc difference)
      , unWithUserRdr (unLoc minus) == minusName,expressionName line == Just depth
      , Just (total,[members]) <- applicationView (unLoc width)
      , samePackage total eqName,occurrence total == "sum"
      , HsDo _ ListComp parts <- stripExpression (unLoc members)
      , [BindStmt _ pattern source,BodyStmt _ condition _ _,LastStmt _ advance _ _] <- map unLoc (unLoc parts)
      , expressionName source == Just atoms,Right atom <- patternVariable pattern
      , projectionOf "Normalize.atomRaw" atom advance
      , Just (contains,[range,member]) <- applicationView (unLoc condition)
      , qualified contains == "Normalize.contains",projectionOf "Normalize.atomRange" atom member
      , Just selectedRange <- expressionName range
      , [selectedRange] == [name | HsCase _ _ (MG _ alternatives) <- values
          , L _ Match {m_pats=patterns} <- unLoc alternatives
          , [L _ ConPat {pat_args=PrefixCon [L _ (ParPat _ (L _ ConPat {pat_con=constructor,pat_args=PrefixCon [field]}))]}] <- [unLoc patterns]
          , qualified (unWithUserRdr (unLoc constructor)) == "Model.TateChuYoko"
          , Right name <- [patternVariable field]] -> pure ()
    _ -> Left "TCY right margin must consume the line depth and the selected members' raw advances"

checkTcyWireSize :: (Name,Name) -> HsGroup GhcRn -> Either String ()
checkTcyWireSize (mapper,apply) protocol = do
  identity <- case [name | (name,_) <- functions protocol,qualified name == "Protocol.size"] of
    [name] -> Right name
    _ -> Left "TCY protocol Size producer differs"
  result <- finalDoResult protocol identity
  case stripExpression (unLoc result) of
    OpApp _ (L _ (OpApp _ constructor (L _ (HsVar _ mapped)) inline)) (L _ (HsVar _ applied)) block
      | Just productName <- expressionName constructor,qualified productName == "Model.Size",unWithUserRdr (unLoc mapped) == mapper,unWithUserRdr (unLoc applied) == apply -> do
          fields <- case (wireField "inline" inline,wireField "block" block) of
            (Just first,Just second) | first == second -> Right first
            _ -> Left "TCY protocol Size must consume its actual inline and block wire fields"
          parameters <- functionArguments protocol "Protocol.size"
          statements <- doStatements protocol identity
          case (parameters,[input | BindStmt _ pattern input <- statements,Right name <- [patternVariable pattern],name == fields]) of
            ([value],[input]) -> case applicationView (unLoc input) of
              Just (objectName,[keys,owner]) | qualified objectName == "Protocol.object",expressionName owner == Just value ->
                case stripExpression (unLoc keys) of
                  ExplicitList _ [a,b] | textLiteral a == Just "inline",textLiteral b == Just "block" -> pure ()
                  _ -> Left "TCY Size field validation vocabulary differs"
              _ -> Left "TCY Size fields must come from its actual input object"
            _ -> Left "TCY Size object binding differs"
    _ -> Left "TCY protocol Size constructor must preserve actual wire axis order"
  where
    wireField key expression = case applicationView (unLoc expression) of
      Just (requiredName,[label,positive,fields]) | qualified requiredName == "Protocol.required",textLiteral label == Just key
        , Just validator <- expressionName positive,qualified validator == "Protocol.positive" -> expressionName fields
      _ -> Nothing

textLiteral :: LHsExpr GhcRn -> Maybe String
textLiteral expression = case stripExpression (unLoc expression) of
  HsLit _ (HsString _ value) -> Just (unpackFS value)
  _ -> Nothing

doStatements :: HsGroup GhcRn -> Name -> Either String [StmtLR GhcRn GhcRn (LHsExpr GhcRn)]
doStatements group identity = case [matches | (name,matches) <- functions group,name == identity] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_grhss=rhs}] -> do
      body <- unguarded rhs
      case stripExpression (unLoc body) of HsDo _ (DoExpr _) statements -> Right (map unLoc (unLoc statements)); _ -> Left "TCY Size producer must be the actual native do result"
    _ -> Left "TCY Size producer equations differ"
  _ -> Left "TCY Size producer binding differs"

directFunctionResult :: HsGroup GhcRn -> String -> Either String (LHsExpr GhcRn)
directFunctionResult group wanted = case [matches | (name,matches) <- functions group,qualified name == wanted] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_grhss=rhs}] -> directResult rhs
    _ -> Left "TCY caller equation inventory differs"
  _ -> Left "TCY caller binding differs"

directResult :: GRHSs GhcRn (LHsExpr GhcRn) -> Either String (LHsExpr GhcRn)
directResult GRHSs {grhssGRHSs=alternatives} = case NonEmpty.toList alternatives of
  [L _ (GRHS _ [] body)] -> Right body
  _ -> Left "TCY caller must return one unguarded expression"

tupleExpressions :: LHsExpr GhcRn -> Either String [LHsExpr GhcRn]
tupleExpressions expression = case stripExpression (unLoc expression) of
  ExplicitTuple _ fields _ -> traverse present fields
  _ -> Left "TCY geometry must be a complete tuple"
  where
    present (Present _ value) = Right value
    present _ = Left "TCY geometry may not use tuple sections"

checkTcyMetrics :: HsGroup GhcRn -> Either String ()
checkTcyMetrics normalize = do
  shape <- namedOuter normalize "Normalize.normalize" "shape"
  callback <- namedOuter normalize "Normalize.normalize" "atom"
  parameters <- bindingArguments normalize callback
  case (parameters,[rhs | FunBind {fun_id=name,fun_matches=MG _ alternatives} <- renamedBindings normalize,unLoc name == callback,L _ Match {m_grhss=rhs} <- unLoc alternatives]) of
    ([_index,cluster],[rhs]) -> do
      result <- directResult rhs
      case applicationView (unLoc result) of
        Just (constructor,[_index,_range,_text,size,frame,_role,_class,_own,_raw,_trims,_constructs]) | qualified constructor == "Normalize.Atom",Just identity <- expressionName size,Just frameIdentity <- expressionName frame -> do
          effective <- bindingBody normalize identity
          effectiveFrame <- bindingBody normalize frameIdentity
          unless (effectiveOf "Model.shapedSize" "Model.clusterSize" shape cluster effective)
            (Left "TCY member metrics must retain actual cluster size overrides")
          unless (effectiveOf "Model.shapedFrame" "Model.clusterFrame" shape cluster effectiveFrame)
            (Left "TCY member metrics must retain actual cluster frame overrides")
        _ -> Left "TCY member size must be the actual returned Atom field"
    _ -> Left "TCY normalized atom metric producer differs"

checkTcyStructure :: ListBindings -> HsGroup GhcRn -> Either String ()
checkTcyStructure lists group = do
  parameters <- functionArguments group "Constructs.structuralPieces"
  go <- namedOuter group "Constructs.structuralPieces" "go"
  outer <- namedOuter group "Constructs.structuralPieces" "outerStructure"
  structural <- namedOuter group "Constructs.structuralPieces" "structural"
  entry <- directFunctionResult group "Constructs.structuralPieces"
  request <- case parameters of
    [req,source] -> case applicationView (unLoc entry) of
      Just (callback,[input]) | callback == go && expressionName input == Just source -> Right req
      _ -> Left "TCY structure entry must consume its actual source atoms"
    _ -> Left "TCY structure argument inventory differs"
  case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group,unLoc name == go] of
    [MG _ alternatives] -> case unLoc alternatives of
      [_empty,L _ Match {m_pats=patterns,m_grhss=rhs}] -> case unLoc patterns of
        [L _ (AsPat _ allAtoms pattern)] -> do
          (first,_) <- consPattern pattern
          atom <- patternVariable first
          body <- directResult rhs
          case stripExpression (unLoc body) of
            HsCase _ scrutinee (MG _ branches) | Just (selection,[constructs]) <- applicationView (unLoc scrutinee),selection == outer,projectionOf "Normalize.atomConstructs" atom constructs ->
              case [alternative | L _ alternative@Match {m_pats=casePatterns} <- unLoc branches,
                [L _ ConPat {pat_con=constructor}] <- [unLoc casePatterns],qualified (unWithUserRdr (unLoc constructor)) == "GHC.Internal.Maybe.Just"] of
                [alternative] -> checkTcyPiece lists group request (unLoc allAtoms) alternative
                _ -> Left "TCY selected group branch differs"
            _ -> Left "TCY group selection must consume actual atom membership"
        _ -> Left "TCY group traversal must retain its actual atom list"
      _ -> Left "TCY group traversal equation inventory differs"
    _ -> Left "TCY group traversal binding differs"
  case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group,unLoc name == outer] of
    [MG _ alternatives] -> case unLoc alternatives of
      [L _ Match {m_pats=patterns,m_grhss=rhs}] -> do
        source <- case unLoc patterns of [pattern] -> patternVariable pattern; _ -> Left "TCY group filter argument differs"
        body <- unguarded rhs
        case stripExpression (unLoc body) of
          HsCase _ filtered alternatives' -> do
            checkTcyOuterResult alternatives'
            case applicationView (unLoc filtered) of
              Just (filterName,[predicate,input]) | samePackage filterName eqName,occurrence filterName == "filter",expressionName input == Just source -> case stripExpression (unLoc predicate) of
                OpApp _ classifyValue (L _ (HsVar _ compose)) secondField | expressionName classifyValue == Just structural,unWithUserRdr (unLoc compose) == nativeCompose lists,Just selector <- expressionName secondField,samePackage selector eqName,occurrence selector == "snd" -> pure ()
                _ -> Left "TCY group filtering must consume its actual structural predicate"
              _ -> Left "TCY group filter must consume actual construct membership"
          _ -> Left "TCY outer structure must select from its actual filtered memberships"
      _ -> Left "TCY outer structure equations differ"
    _ -> Left "TCY outer structure binding differs"
  case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group,unLoc name == structural] of
    [MG _ alternatives] -> case unLoc alternatives of
      [L _ Match {m_pats=patterns,m_grhss=rhs}] -> do
        member <- case unLoc patterns of [pattern] -> patternVariable pattern; _ -> Left "TCY structural predicate argument differs"
        body <- unguarded rhs
        case stripExpression (unLoc body) of
          OpApp _ condition (L _ (HsVar _ operator)) jidori | standard (unWithUserRdr (unLoc operator)) eqName "||" -> do
            checkTcyJidori member jidori
            case applicationView (unLoc condition) of
              Just (classifyName,[mode,construct]) | qualified classifyName == "Model.offLineConstruct",projectionOf "Model.requestWritingMode" request mode,expressionName construct == Just member -> pure ()
              _ -> Left "TCY structure mode must come from its actual request"
          _ -> Left "TCY structure selection must retain the native mode classifier"
      _ -> Left "TCY structural predicate equations differ"
    _ -> Left "TCY structural predicate binding differs"

checkTcyOuterResult :: MatchGroup GhcRn (LHsExpr GhcRn) -> Either String ()
checkTcyOuterResult (MG _ alternatives) = case unLoc alternatives of
  [L _ Match {m_pats=empty,m_grhss=emptyRhs},L _ Match {m_pats=members,m_grhss=memberRhs}] -> do
    case unLoc empty of [pattern] | emptyListPattern pattern -> pure (); _ -> Left "TCY outer group must handle empty filtered membership"
    emptyResult <- unguarded emptyRhs
    unless (maybe False ((=="GHC.Internal.Maybe.Nothing") . qualified) (expressionName emptyResult))
      (Left "TCY empty filtered membership must return Nothing")
    (first,rest) <- case unLoc members of [pattern] -> consPattern pattern >>= \(a,b) -> (,) <$> patternVariable a <*> patternVariable b; _ -> Left "TCY outer group must retain filtered members"
    result <- unguarded memberRhs
    folded <- case applicationView (unLoc result) of
      Just (constructor,[value]) | qualified constructor == "GHC.Internal.Maybe.Just" -> Right value
      _ -> Left "TCY outer group must return the selected complete membership pair"
    case applicationView (unLoc folded) of
      Just (folder,[callback,initial,input]) | samePackage folder eqName,occurrence folder == "foldl",expressionName initial == Just first,expressionName input == Just rest -> case stripExpression (unLoc callback) of
        HsLam _ LamSingle (MG _ matches) -> case unLoc matches of
          [L _ Match {m_pats=patterns,m_grhss=rhs}] -> do
            (old,new) <- case unLoc patterns of [a,b] -> (,) <$> patternVariable a <*> patternVariable b; _ -> Left "TCY outer membership selector arguments differ"
            body <- unguarded rhs
            case stripExpression (unLoc body) of
              HsIf _ condition yes no | expressionName yes == Just new,expressionName no == Just old ->
                case stripExpression (unLoc condition) of
                  OpApp _ left (L _ (HsVar _ containment)) right | qualified (unWithUserRdr (unLoc containment)) == "Normalize.contains",membershipRange new left,membershipRange old right -> pure ()
                  _ -> Left "TCY outer membership must compare its actual construct ranges"
              _ -> Left "TCY outer membership selection must preserve the actual index and construct pair"
          _ -> Left "TCY outer membership selector equations differ"
        _ -> Left "TCY outer group must fold actual membership pairs"
      _ -> Left "TCY outer group must select from the actual filtered memberships"
  _ -> Left "TCY outer group result inventory differs"
  where
    membershipRange owner value = case applicationView (unLoc value) of
      Just (range,[construct]) | qualified range == "Model.constructRange" -> case applicationView (unLoc construct) of
        Just (second,[pair]) -> samePackage second eqName && occurrence second == "snd" && expressionName pair == Just owner
        _ -> False
      _ -> False

checkTcyJidori :: Name -> LHsExpr GhcRn -> Either String ()
checkTcyJidori member expression = case stripExpression (unLoc expression) of
  HsCase _ value (MG _ alternatives) | expressionName value == Just member -> case unLoc alternatives of
    [L _ Match {m_pats=first,m_grhss=firstRhs},L _ Match {m_pats=second,m_grhss=secondRhs}] -> do
      case (unLoc first,unLoc second) of
        ([L _ ConPat {pat_con=constructor,pat_args=RecCon (HsRecFields _ [] Nothing)}],[L _ WildPat {}])
          | qualified (unWithUserRdr (unLoc constructor)) == "Model.Jidori" -> pure ()
        _ -> Left "TCY structural selection may add only the Jidori exception"
      yes <- unguarded firstRhs
      no <- unguarded secondRhs
      unless (expressionName yes == Just (getName trueDataCon) && expressionName no == Just (getName falseDataCon))
        (Left "TCY structural selection may add only the Jidori exception")
    _ -> Left "TCY structural selection exception inventory differs"
  _ -> Left "TCY structural selection must inspect its actual construct"

checkTcyPiece :: ListBindings -> HsGroup GhcRn -> Name -> Name -> Match GhcRn (LHsExpr GhcRn) -> Either String ()
checkTcyPiece lists group request allAtoms Match {m_pats=patterns,m_grhss=rhs} = do
  (index,construct) <- case unLoc patterns of
    [L _ ConPat {pat_args=PrefixCon [L _ (TuplePat _ [left,right] _)]}] -> (,) <$> patternVariable left <*> patternVariable right
    _ -> Left "TCY group branch must bind its actual index and construct"
  body <- unguarded rhs
  (bindings,result) <- case stripExpression (unLoc body) of
    HsLet _ local value -> Right (renamedBindings local,value)
    _ -> Left "TCY piece must retain its actual member and geometry bindings"
  arguments <- case stripExpression (unLoc result) of
    OpApp _ piece (L _ (HsVar _ constructor)) _remaining | unWithUserRdr (unLoc constructor) == getName consDataCon ->
      case applicationView (unLoc piece) of
        Just (productName,args) | qualified productName == "Constructs.Piece",length args == 10 -> Right args
        _ -> Left "TCY returned Piece constructor differs"
    _ -> Left "TCY group must return the consumed Piece"
  (members,placements,width,height) <- case arguments of
    memberValue:placementValue:widthValue:heightValue:_ ->
      case traverse expressionName [memberValue,placementValue,widthValue,heightValue] of
        Just [m,p,w,h] -> Right (m,p,w,h)
        _ -> Left "TCY returned Piece fields must consume actual geometry names"
    _ -> Left "TCY returned Piece field inventory differs"
  geometry <- case [value | PatBind {pat_lhs=L _ (TuplePat _ fields _),pat_rhs=values} <- bindings,
    Right names <- [traverse patternVariable fields],take 3 names == [placements,width,height],Right value <- [unguarded values]] of
      [value] -> Right value
      _ -> Left "TCY returned width must come from its actual render tuple"
  stripped <- case applicationView (unLoc geometry) of
    Just (render,[req,actualConstruct,input,_pressure]) | qualified render == "Constructs.renderStructure",expressionName req == Just request,expressionName actualConstruct == Just construct,Just name <- expressionName input -> Right name
    _ -> Left "TCY piece geometry must render its actual request, construct and members"
  memberSource <- case [value | PatBind {pat_lhs=L _ (TuplePat _ fields _),pat_rhs=values} <- bindings,
    Right (name:_) <- [traverse patternVariable fields],name == members,Right value <- [unguarded values]] of
      [value] -> Right value
      _ -> Left "TCY member list must come from the actual span"
  case applicationView (unLoc memberSource) of
    Just (spanName,[predicate,input]) | samePackage spanName eqName,occurrence spanName == "span",expressionName input == Just allAtoms ->
      unless (membershipPredicate lists index (unLoc predicate)) (Left "TCY member span must test its actual construct index")
    _ -> Left "TCY member span must consume the actual current atom list"
  strippedBody <- bindingBody group stripped
  case applicationView (unLoc strippedBody) of
    Just (mapper,[callback,input]) | mapper == nativeMap lists,expressionName input == Just members -> case stripExpression (unLoc callback) of
      HsLam _ LamSingle (MG _ alternatives) -> case unLoc alternatives of
        [L _ Match {m_pats=lambdaPatterns,m_grhss=lambdaRhs}] -> do
          atom <- case unLoc lambdaPatterns of [pattern] -> patternVariable pattern; _ -> Left "TCY stripping lambda differs"
          updated <- unguarded lambdaRhs
          case stripExpression (unLoc updated) of
            RecordUpd {rupd_expr=value,rupd_flds=RegularRecUpdFields {recUpdFields=[L _ HsFieldBind {hfbLHS=L _ FieldOcc {foLabel=label}}]}}
              | expressionName value == Just atom,qualified (unLoc label) == "Normalize.atomConstructs" -> pure ()
            _ -> Left "TCY member stripping must preserve every effective metric field"
        _ -> Left "TCY stripping lambda equation inventory differs"
      _ -> Left "TCY stripping must map actual records"
    _ -> Left "TCY geometry must retain its actual member list when stripping ownership"

membershipPredicate :: ListBindings -> Name -> HsExpr GhcRn -> Bool
membershipPredicate lists index expression = case stripExpression expression of
  OpApp _ anyCall (L _ (HsVar _ composition)) field | unWithUserRdr (unLoc composition) == nativeCompose lists,Just selector <- expressionName field,qualified selector == "Normalize.atomConstructs" ->
    case applicationView (unLoc anyCall) of
      Just (anyName,[predicate]) | anyName == nativeAny lists -> case stripExpression (unLoc predicate) of
        OpApp _ compared (L _ (HsVar _ compose)) firstField | unWithUserRdr (unLoc compose) == nativeCompose lists,Just first <- expressionName firstField,samePackage first eqName,occurrence first == "fst" ->
          membershipSection index (stripExpression (unLoc compared))
        _ -> False
      _ -> False
  _ -> False

membershipSection :: Name -> HsExpr GhcRn -> Bool
membershipSection index expression = case expression of
  XExpr ExpandedThingRn {xrn_orig=OrigExpr original,xrn_expanded=expanded} ->
    originalSection original && case applicationView expanded of
      Just (section,[equal,actual]) -> samePackage section eqName && qualified section == "GHC.Internal.Prim.rightSection"
        && expressionName equal == Just eqName && expressionName actual == Just index
      _ -> False
  _ -> False
  where
    originalSection (SectionR _ (L _ (HsVar _ equal)) actual) = unWithUserRdr (unLoc equal) == eqName && expressionName actual == Just index
    originalSection _ = False

emptyListPattern :: LPat GhcRn -> Bool
emptyListPattern (L _ (ListPat _ [])) = True
emptyListPattern (L _ ConPat {pat_con=constructor,pat_args=PrefixCon []}) = unWithUserRdr (unLoc constructor) == getName nilDataCon
emptyListPattern _ = False

checkAnnotationType :: HsGroup GhcRn -> HsGroup GhcRn -> Ghc ()
checkAnnotationType model group = do
  types <- mapM domain ["WritingMode", "Frame", "Transform"]
  case types of
    [mode,frame,result] -> checkFunctionType group "Constructs.annotationTransform" (mkVisFunTysMany [mode,frame] result)
    _ -> liftIO (fail "annotation type inventory differs")
  where
    domain wanted = case [unLoc name | declarations <- hs_tyclds model, L _ DataDecl {tcdLName=name} <- group_tyclds declarations, qualified (unLoc name) == "Model." ++ wanted] of
      [name] -> do
        found <- lookupName name
        case found of
          Just (ATyCon constructor) -> pure (mkTyConTy constructor)
          _ -> liftIO (fail "annotation type identity differs")
      _ -> liftIO (fail "annotation type domain differs")

rubySolid :: HsGroup GhcRn -> Either String [String]
rubySolid group = do
  (arguments,body) <- functionBody group "rubySolidBoundary" 2
  term' <- classPredicate (zip arguments ["before","after"]) (unLoc body)
  pure ["rubySolid\t" ++ term']

classPredicate :: [(Name,String)] -> HsExpr GhcRn -> Either String String
classPredicate environment expression = case stripExpression expression of
  OpApp _ left (L _ (HsVar _ operator)) right
    | let name = unWithUserRdr (unLoc operator)
    , standard name eqName "&&" || standard name eqName "||" -> do
        a <- recur left
        b <- recur right
        pure ("(" ++ a ++ " " ++ occurrence name ++ " " ++ b ++ ")")
    | unWithUserRdr (unLoc operator) == eqName
    , Just name <- expressionName left, Just argument <- lookup name environment -> case stripExpression (unLoc right) of
        HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral literal}
          | unLoc from == fromIntegerName && il_value literal `elem` [24,25,27,28] -> Right ("decide (" ++ argument ++ " = (" ++ show (il_value literal) ++ " : Int))")
        _ -> Left "ruby class literal is outside the fragment"
  HsVar _ name | unWithUserRdr (unLoc name) == getName falseDataCon -> Right "false"
  _ -> Left "ruby boundary predicate is outside the native fragment"
  where recur = classPredicate environment . unLoc

rubyWeight :: HsGroup GhcRn -> Either String [String]
rubyWeight group = do
  parameters <- functionArguments group "Constructs.rubyWeights"
  expressions' <- callerExpressions group "Constructs.rubyWeights"
  case (parameters,[arguments | expression@HsApp {} <- expressions', Just (name,arguments) <- [applicationView expression], samePackage name eqName, qualified name == "GHC.Internal.List.zipWith", length arguments == 3]) of
    ([weight,classes],[[function,left,right]]) | expressionName left == Just classes, Just boundary <- expressionName function -> do
      case applicationView (unLoc right) of
        Just (dropName,[one,input]) | samePackage dropName eqName, qualified dropName == "GHC.Internal.List.drop", integralLiteral 1 (unLoc one), expressionName input == Just classes -> pure ()
        _ -> Left "ruby weights must pair each class with its immediate successor"
      case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group, unLoc name == boundary] of
        [MG _ alternatives] -> case unLoc alternatives of
          [L _ Match {m_pats=patterns,m_grhss=rhs}] -> do
            args <- traverse patternVariable (unLoc patterns)
            body <- unguarded rhs
            case (args,stripExpression (unLoc body)) of
              ([before,after],HsIf _ condition yes no)
                | Just (predicate,[a,b]) <- applicationView (unLoc condition), qualified predicate == "Constructs.rubySolidBoundary"
                , expressionName a == Just before, expressionName b == Just after, expressionName no == Just weight
                , integralLiteral 0 (unLoc yes) || integralLiteral 1 (unLoc yes) ->
                  Right ["rubyWeight\t(if productionRubySolid before after then " ++ (if integralLiteral 0 (unLoc yes) then "0" else "1") ++ " else weight)"]
              _ -> Left "ruby weight must select zero or its supplied weight through the solid predicate"
          _ -> Left "ruby boundary equations differ"
        _ -> Left "ruby boundary binding differs"
    _ -> Left "ruby weights must use native zipWith over neighboring classes"

integralLiteral :: Integer -> HsExpr GhcRn -> Bool
integralLiteral expected (HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral literal}) = unLoc from == fromIntegerName && il_value literal == expected
integralLiteral _ _ = False

annotationOrientation :: HsGroup GhcRn -> Either String [String]
annotationOrientation group = do
  (arguments,body) <- functionBody group "annotationTransform" 2
  case arguments of
    [mode,frame] -> sequence
      [do value <- orientationTerm [(mode,"Model." ++ modeName),(frame,"Model." ++ frameName)] (unLoc body)
          pure ("annotation." ++ modeTag ++ "." ++ frameTag ++ "\t" ++ value)
      | (modeTag,modeName) <- [("horizontal","HorizontalTb"),("vertical","VerticalRl")]
      , (frameTag,frameName) <- [("full","FullEm"),("proportional","Proportional"),("half","HalfEm")]]
    _ -> Left "annotation parameters differ"

orientationTerm :: [(Name,String)] -> HsExpr GhcRn -> Either String String
orientationTerm environment expression = case stripExpression expression of
  HsIf _ condition yes no -> do
    decision <- orientationCondition environment (unLoc condition)
    a <- orientationTerm environment (unLoc yes)
    b <- orientationTerm environment (unLoc no)
    pure (if decision then a else b)
  HsVar _ name -> case qualified (unWithUserRdr (unLoc name)) of
    "Model.Identity" -> Right ".identity"
    "Model.RotateClockwise" -> Right ".clockwise"
    _ -> Left "annotation result is outside the transform fragment"
  _ -> Left "annotation expression is outside the native fragment"

orientationCondition :: [(Name,String)] -> HsExpr GhcRn -> Either String Bool
orientationCondition environment expression = case stripExpression expression of
  OpApp _ left (L _ (HsVar _ operator)) right
    | unWithUserRdr (unLoc operator) == eqName
    , Just name <- expressionName left, Just actual <- lookup name environment
    , Just constructor <- expressionName right
    , qualified constructor `elem` ["Model.VerticalRl","Model.HorizontalTb","Model.Proportional","Model.FullEm","Model.HalfEm"] -> Right (actual == qualified constructor)
    | standard (unWithUserRdr (unLoc operator)) eqName "&&" -> (&&) <$> recur left <*> recur right
  _ -> Left "annotation condition is outside the native fragment"
  where recur = orientationCondition environment . unLoc

arithmetic :: HsGroup GhcRn -> String -> Int -> Either String [String]
arithmetic group function arity = do
  (arguments, body) <- functionBody group function arity
  shape <- gapTerm arguments (unLoc body)
  pure [function ++ "\t" ++ shape]

functionBody :: HsGroup GhcRn -> String -> Int -> Either String ([Name], LHsExpr GhcRn)
functionBody group function = functionBodyNamed group ("Constructs." ++ function)

functionBodyNamed :: HsGroup GhcRn -> String -> Int -> Either String ([Name], LHsExpr GhcRn)
functionBodyNamed group function arity = case [matches | (name, matches) <- functions group, qualified name == function] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats = patterns, m_grhss = rhs}] -> do
      arguments <- traverse argument (unLoc patterns)
      unless (length arguments == arity) (Left (function ++ " argument count differs"))
      body <- unguarded rhs
      pure (arguments, body)
    _ -> Left (function ++ " equations differ")
  _ -> Left (function ++ " binding differs")
  where
    argument :: LPat GhcRn -> Either String Name
    argument (L _ (VarPat _ name)) = Right (unLoc name)
    argument _ = Left (function ++ " arguments must be variables")

reserved :: HsGroup GhcRn -> String -> Either String [String]
reserved group function = do
  (arguments, body) <- functionBody group function 5
  expression <- integerExpression group (zip arguments ["position", "cursor", "inner", "outer", "reserve"]) (unLoc body)
  pure [function ++ "\t" ++ expression]

scalar :: HsGroup GhcRn -> String -> [String] -> Either String [String]
scalar group function names = do
  (arguments, body) <- functionBodyNamed group function (length names)
  expression <- integerExpression group (zip arguments names) (unLoc body)
  pure [function ++ "\t" ++ expression]

adjacent :: HsGroup GhcRn -> Either String [String]
adjacent group = case [(name, matches) | (name, matches) <- functions group, qualified name == "Protocol.adjacentDifferent"] of
  [(identity, MG _ alternatives)] -> case unLoc alternatives of
    [empty, singleton, recursive] -> do
      emptyValue <- base [] (unLoc empty)
      singletonValue <- base [()] (unLoc singleton)
      recursiveValue <- step identity (unLoc recursive)
      pure ["adjacentEmpty\t" ++ emptyValue, "adjacentSingleton\t" ++ singletonValue, "adjacentStep\t" ++ recursiveValue]
    _ -> Left "adjacent checker equations differ"
  _ -> Left "adjacent checker binding differs"
  where
    base :: [()] -> Match GhcRn (LHsExpr GhcRn) -> Either String String
    base expected Match {m_pats = patterns, m_grhss = rhs} = case unLoc patterns of
      [L _ ConPat {pat_con = constructor, pat_args = PrefixCon []}]
        | null expected && unWithUserRdr (unLoc constructor) == getName nilDataCon -> unguarded rhs >>= boolean . unLoc
      [L _ (ListPat _ members)] | length members == length expected && all wildcard members ->
        unguarded rhs >>= boolean . unLoc
      _ -> Left "adjacent checker base pattern differs"
    wildcard :: LPat GhcRn -> Bool
    wildcard (L _ WildPat {}) = True
    wildcard _ = False
    boolean :: HsExpr GhcRn -> Either String String
    boolean (HsVar _ name)
      | unWithUserRdr (unLoc name) == getName trueDataCon = Right "true"
      | unWithUserRdr (unLoc name) == getName falseDataCon = Right "false"
    boolean _ = Left "adjacent checker base expression differs"
    step :: Name -> Match GhcRn (LHsExpr GhcRn) -> Either String String
    step identity Match {m_pats = patterns, m_grhss = rhs} = do
      (first, second, rest) <- case unLoc patterns of
        [pattern] -> do
          (a, tailPattern) <- consPattern pattern
          (b, tailVariable) <- consPattern tailPattern
          aName <- patternVariable a
          bName <- patternVariable b
          restName <- patternVariable tailVariable
          pure (aName, bName, restName)
        _ -> Left "adjacent checker recursive pattern differs"
      body <- unguarded rhs
      case unLoc body of
        OpApp _ (L _ (OpApp _ left (L _ (HsVar _ comparisonName)) right)) (L _ (HsVar _ conjunction)) call
          | expressionName left == Just first && expressionName right == Just second
          , standard (unWithUserRdr (unLoc conjunction)) eqName "&&" -> do
              let operator = unWithUserRdr (unLoc comparisonName)
              comparisonSymbol <- if operator == eqName then Right "="
                else if standard operator eqName "/=" then Right "≠"
                else Left "adjacent equality does not resolve to builtin Integer equality"
              case stripExpression (unLoc call) of
                HsApp _ function argument | expressionName function == Just identity ->
                  case stripExpression (unLoc argument) of
                    OpApp _ headValue (L _ (HsVar _ constructor)) tailValue
                      | unWithUserRdr (unLoc constructor) == getName consDataCon
                      , expressionName headValue == Just second && expressionName tailValue == Just rest ->
                        Right ("(decide (first " ++ comparisonSymbol ++ " second) && productionAdjacent (second :: rest))")
                    _ -> Left "adjacent recursive argument must be the strict list tail"
                _ -> Left "adjacent recursive callee differs"
        _ -> Left "adjacent checker comparison or conjunction differs"

consPattern :: LPat GhcRn -> Either String (LPat GhcRn, LPat GhcRn)
consPattern (L _ (ParPat _ nested)) = consPattern nested
consPattern (L _ ConPat {pat_con = constructor, pat_args = InfixCon headPattern tailPattern})
  | unWithUserRdr (unLoc constructor) == getName consDataCon = Right (headPattern, tailPattern)
consPattern _ = Left "adjacent checker must inspect builtin list constructors"

patternVariable :: LPat GhcRn -> Either String Name
patternVariable (L _ (VarPat _ name)) = Right (unLoc name)
patternVariable _ = Left "adjacent checker arguments must bind variables"

stripExpression :: HsExpr GhcRn -> HsExpr GhcRn
stripExpression (HsPar _ value) = stripExpression (unLoc value)
stripExpression value = value

expressionName :: LHsExpr GhcRn -> Maybe Name
expressionName value = case stripExpression (unLoc value) of
  HsVar _ name -> Just (unWithUserRdr (unLoc name))
  XExpr (HsRecSelRn FieldOcc {foLabel = name}) -> Just (unLoc name)
  _ -> Nothing

distinct :: HsGroup GhcRn -> Either String [String]
distinct group = do
  (arguments, body) <- functionBodyNamed group "Protocol.distinctPositions" 1
  let checker = [name | (name, _) <- functions group, qualified name == "Protocol.adjacentDifferent"]
  case (arguments, stripExpression (unLoc body)) of
    ([argument], HsApp _ callee input) | maybe False (`elem` checker) (expressionName callee) ->
      case stripExpression (unLoc input) of
        HsApp _ (L _ (HsVar _ sorter)) values
          | let name = unWithUserRdr (unLoc sorter)
          , samePackage name eqName && qualified name == "GHC.Internal.Data.OldList.sort"
          , expressionName values == Just argument -> Right ["distinctPositions\tsorted"]
        _ | expressionName input == Just argument -> Right ["distinctPositions\tinput"]
        _ -> Left "distinct checker must use the standard sort over its input"
    _ -> Left "distinct checker composition differs"

clusterKey :: HsGroup GhcRn -> Either String [String]
clusterKey group = do
  (arguments, body) <- functionBodyNamed group "Protocol.clusterKeyAdmitted" 3
  case arguments of
    [frame, count, listed] -> sequence
      [do expression <- keyExpression (frame, count, listed) proportional member (unLoc body)
          pure ("key." ++ name ++ "." ++ flag ++ "\t" ++ expression)
      | (name, proportional) <- [("full", False), ("proportional", True), ("half", False)]
      , (flag, member) <- [("false", False), ("true", True)]]
    _ -> Left "cluster key arguments differ"

keyExpression :: (Name, Name, Name) -> Bool -> Bool -> HsExpr GhcRn -> Either String String
keyExpression environment@(frame, count, listed) proportional member expression = case stripExpression expression of
  HsVar _ name | unWithUserRdr (unLoc name) == listed -> Right (boolean member)
  OpApp _ left (L _ (HsVar _ operator)) right
    | let name = unWithUserRdr (unLoc operator)
    , standard name eqName "||" || standard name eqName "&&" -> do
        a <- recur left
        b <- recur right
        pure ("(" ++ a ++ " " ++ occurrence name ++ " " ++ b ++ ")")
    | unWithUserRdr (unLoc operator) == eqName
    , expressionName left == Just frame
    , Just constructor <- expressionName right
    , qualified constructor == "Model.Proportional" -> Right (boolean proportional)
    | unWithUserRdr (unLoc operator) == eqName
    , expressionName left == Just count -> case stripExpression (unLoc right) of
        HsOverLit _ OverLit {ol_ext = OverLitRn False from, ol_val = HsIntegral literal}
          | unLoc from == fromIntegerName && il_value literal `elem` [1, 2, 3] -> Right ("decide (count = (" ++ show (il_value literal) ++ " : Int))")
        _ -> Left "cluster key scalar literal differs"
  _ -> Left "cluster key expression is outside the native fragment"
  where
    recur = keyExpression environment proportional member . unLoc
    boolean value = if value then "true" else "false"

applicationView :: HsExpr GhcRn -> Maybe (Name, [LHsExpr GhcRn])
applicationView = collect [] . stripExpression
  where
    collect arguments (HsApp _ callee argument) = collect (argument:arguments) (stripExpression (unLoc callee))
    collect arguments (HsVar _ name) = Just (unWithUserRdr (unLoc name), arguments)
    collect arguments (XExpr (HsRecSelRn FieldOcc {foLabel = name})) = Just (unLoc name, arguments)
    collect _ _ = Nothing

callerExpressions :: HsGroup GhcRn -> String -> Either String [HsExpr GhcRn]
callerExpressions group wanted = case [matches | (name, matches) <- functions group, qualified name == wanted] of
  [matches] -> Right (renamedExpressions matches)
  _ -> Left ("production caller is absent or ambiguous: " ++ wanted)

visibleExpressions :: Data a => a -> [HsExpr GhcRn]
visibleExpressions value = case cast value :: Maybe (HsLocalBinds GhcRn) of
  Just _ -> []
  Nothing -> maybe [] pure (cast value) ++ concat (gmapQ visibleExpressions value)

consumedExpressions :: HsGroup GhcRn -> String -> Either String [HsExpr GhcRn]
consumedExpressions group wanted = case [matches | (name,matches) <- functions group, qualified name == wanted] of
  [matches] -> Right (walk [] (visibleExpressions matches) (renamedBindings matches))
  _ -> Left "consumed caller binding differs"
  where
    walk :: [Name] -> [HsExpr GhcRn] -> [HsBind GhcRn] -> [HsExpr GhcRn]
    walk _ [] _ = []
    walk seen (value:rest) bindings = value : case value of
      HsVar _ reference | let identity = unWithUserRdr (unLoc reference), identity `notElem` seen ->
        let bodies = [matches | FunBind {fun_id=name,fun_matches=matches} <- bindings, unLoc name == identity]
        in walk (identity:seen) (rest ++ concatMap visibleExpressions bodies) bindings
      _ -> walk seen rest bindings

namedCalls :: String -> Int -> [HsExpr GhcRn] -> [[LHsExpr GhcRn]]
namedCalls wanted arity expressions' = [arguments | expression@HsApp {} <- expressions', Just (name, arguments) <- [applicationView expression], qualified name == wanted, length arguments == arity]

callerBindings :: HsGroup GhcRn -> HsGroup GhcRn -> HsGroup GhcRn -> Either String ()
callerBindings constructs normalize protocol = do
  request <- callerExpressions protocol "Protocol.validateRequest"
  case namedCalls "Protocol.distinctPositions" 1 request of
    [[argument]] | Just identity <- expressionName argument -> checkPositions protocol identity
    _ -> Left "distinct checker production call differs"
  sequence_ [do values <- callerExpressions constructs caller
                unless (length (namedCalls "Constructs.centeredBlockOffset" 2 values) == 1) (Left "centered offset production call differs")
            | caller <- ["Constructs.centeredPiecePlacements", "Constructs.annotate"]]
  atoms <- callerExpressions normalize "Normalize.normalize"
  case (namedCalls "Normalize.middleDotTrimBefore" 1 atoms, namedCalls "Normalize.middleDotTrimAfter" 1 atoms) of
    ([[before]], [[after]]) | Just identity <- expressionName before, expressionName after == Just identity ->
      case [binding | binding@FunBind {fun_id = name} <- renamedBindings normalize, unLoc name == identity] of
        [FunBind {fun_matches = MG _ alternatives}] -> case unLoc alternatives of
          [L _ Match {m_grhss = rhs}] -> do
            value <- unguarded rhs
            case applicationView (unLoc value) of
              Just (name, [L _ zero, _]) | standard name eqName "max" && isZero zero -> pure ()
              _ -> Left "middle-dot surplus must be clamped nonnegative"
          _ -> Left "middle-dot surplus binding differs"
        _ -> Left "middle-dot surplus identity differs"
    _ -> Left "middle-dot trim callers must share the same surplus"
  callback <- namedOuter protocol "Protocol.validateShaped" "validateKey"
  checked <- finalDoResult protocol callback
  case applicationView (unLoc checked) of
    Just (ensureName,[condition,_message]) | qualified ensureName == "Protocol.ensure" ->
      case applicationView (unLoc condition) of
        Just (name,[effective,count,member]) | qualified name == "Protocol.clusterKeyAdmitted" -> checkKeyCaller protocol effective count member
        _ -> Left "cluster key production call differs"
    _ -> Left "cluster key production call differs"

checkKeyCaller :: HsGroup GhcRn -> LHsExpr GhcRn -> LHsExpr GhcRn -> LHsExpr GhcRn -> Either String ()
checkKeyCaller group effective count member = do
  (text, cluster) <- case applicationView (unLoc effective) of
    Just (name, [fallback, override]) | samePackage name eqName && qualified name == "GHC.Internal.Data.Maybe.fromMaybe" ->
      case (applicationView (unLoc fallback), applicationView (unLoc override)) of
        (Just (base, [shaped]), Just (own, [one])) | qualified base == "Model.shapedFrame" && qualified own == "Model.clusterFrame"
          , Just text <- expressionName shaped, Just cluster <- expressionName one -> Right (text, cluster)
        _ -> Left "effective frame sources differ"
    _ -> Left "effective frame must use standard fromMaybe"
  ownerArguments <- functionArguments group "Protocol.validateShaped"
  callback <- namedOuter group "Protocol.validateShaped" "validateKey"
  clusterArguments <- bindingArguments group callback
  unless (ownerArguments == [text] && clusterArguments == [cluster])
    (Left "cluster key must inspect the actual shaped owner and callback cluster")
  piece <- case applicationView (unLoc count) of
    Just (convert, [width]) | samePackage convert eqName && qualified convert == "GHC.Internal.Real.toInteger" ->
      case applicationView (unLoc width) of
        Just (lengthName, [value]) | qualified lengthName == "Data.Text.length", Just identity <- expressionName value -> Right identity
        _ -> Left "cluster scalar count must use native Text.length"
    _ -> Left "cluster scalar count must widen native Text.length"
  case applicationView (unLoc member) of
    Just (name, [value, listing]) | qualified name == "Data.Map.Internal.member"
      , expressionName value == Just piece
      , Just table <- expressionName listing, qualified table == "Spec.listings" -> pure ()
    _ -> Left "cluster key membership must use the same text and actual Appendix A listings"
  sliced <- bindingBody group piece
  case applicationView (unLoc sliced) of
    Just (slice, [source, range]) | qualified slice == "Normalize.preparedSlice"
      , Just cache <- expressionName source, projectionOf "Model.clusterRange" cluster range ->
          preparedOwner group "Protocol.validateShaped" cache text
    _ -> Left "cluster key must inspect the actual prepared source and cluster range"

outerBindings :: HsGroup GhcRn -> String -> Either String [HsBind GhcRn]
outerBindings group wanted = case [matches | (name,matches) <- functions group, qualified name == wanted] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_grhss=GRHSs {grhssLocalBinds=HsValBinds _ (XValBindsLR (NValBinds bindings _))}}] ->
      Right [binding | (_,values) <- bindings,L _ binding <- values]
    _ -> Left "prepared source caller must retain its outer bindings"
  _ -> Left "prepared source caller binding differs"

preparedOwner :: HsGroup GhcRn -> String -> Name -> Name -> Either String ()
preparedOwner group caller cache owner = do
  bindings <- outerBindings group caller
  unless (length [() | FunBind {fun_id=name} <- bindings, unLoc name == cache] == 1)
    (Left "prepared source must be shared outside the cluster loop")
  value <- bindingBody group cache
  case applicationView (unLoc value) of
    Just (prepare,[source]) | qualified prepare == "Normalize.prepareSource", projectionOf "Model.shapedSource" owner source -> pure ()
    _ -> Left "prepared source must encode the actual shaped owner"

namedOuter :: HsGroup GhcRn -> String -> String -> Either String Name
namedOuter group caller wanted = do
  bindings <- outerBindings group caller
  case [unLoc name | FunBind {fun_id=name} <- bindings, occurrence (unLoc name) == wanted] of
    [name] -> pure name
    _ -> Left "prepared caller producer absent or ambiguous"

renamedStatements :: Data a => a -> [StmtLR GhcRn GhcRn (LHsExpr GhcRn)]
renamedStatements value = maybe [] pure (cast value) ++ concat (gmapQ renamedStatements value)

bindingArguments :: HsGroup GhcRn -> Name -> Either String [Name]
bindingArguments group identity = case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group, unLoc name == identity] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats=patterns}] -> traverse patternVariable (unLoc patterns)
    _ -> Left "prepared callback equations differ"
  _ -> Left "prepared callback identity differs"

finalDoResult :: HsGroup GhcRn -> Name -> Either String (LHsExpr GhcRn)
finalDoResult group identity = case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group, unLoc name == identity] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_grhss=rhs}] -> case NonEmpty.toList (grhssGRHSs rhs) of
      [L _ (GRHS _ [] (L _ (HsDo _ (DoExpr _) statements)))] ->
        case [result | L _ (LastStmt _ result _ _) <- unLoc statements] of
          [result] -> pure result
          _ -> Left "prepared key callback must be the actual validation result"
      _ -> Left "prepared key callback must be the actual validation result"
    _ -> Left "prepared key callback must be the actual validation result"
  _ -> Left "prepared key callback must be the actual validation result"

preparedCallers :: (Name,Name) -> HsGroup GhcRn -> HsGroup GhcRn -> Either String ()
preparedCallers (mapMName,singletonName) normalize protocol = do
  keyArguments <- functionArguments protocol "Protocol.validateShaped"
  keyValues <- callerExpressions protocol "Protocol.validateShaped"
  callback <- namedOuter protocol "Protocol.validateShaped" "validateKey"
  keyIdentity <- case [name | (name,_) <- functions protocol, qualified name == "Protocol.validateShaped"] of
    [name] -> pure name
    _ -> Left "prepared key callback must be the actual validation result"
  keyResult <- finalDoResult protocol keyIdentity
  case (keyArguments,applicationView (unLoc keyResult)) of
    ([owner],Just (name,[function,clusters])) | name == mapMName, expressionName function == Just callback, projectionOf "Model.shapedClusters" owner clusters -> pure ()
    _ -> Left "prepared key callback must traverse the actual shaped clusters"
  case (keyArguments,namedCalls "Normalize.preparedSlice" 2 keyValues) of
    ([owner],[[cache,_]]) | Just identity <- expressionName cache -> preparedOwner protocol "Protocol.validateShaped" identity owner
    _ -> Left "prepared key source call inventory differs"
  measuredAtoms normalize
  checkTabs
  where
    checkTabs = do
      parameters <- functionArguments protocol "Protocol.validateRequest"
      text <- namedOuter protocol "Protocol.validateRequest" "text"
      textValue <- bindingBody protocol text
      case parameters of
        [request] | projectionOf "Model.requestText" request textValue -> pure ()
        _ -> Left "prepared tab owner must be the actual request text"
      offsets <- namedOuter protocol "Protocol.validateRequest" "tabOffsets"
      value <- bindingBody protocol offsets
      statements <- case stripExpression (unLoc value) of
        HsDo _ ListComp parts -> Right (map unLoc (unLoc parts))
        _ -> Left "prepared tab offsets must be a native list comprehension"
      case namedCalls "Normalize.preparedSlice" 2 (renamedExpressions value) of
        [[source,range]] | Just cache <- expressionName source, Just rangeName <- expressionName range -> do
          preparedOwner protocol "Protocol.validateRequest" cache text
          case [condition | BodyStmt _ condition _ _ <- statements, containsPrepared condition] of
            [L _ (OpApp _ sliced (L _ (HsVar _ equality)) marker)] | unWithUserRdr (unLoc equality) == eqName
              , Just (slice,[actualSource,actualRange]) <- applicationView (unLoc sliced), qualified slice == "Normalize.preparedSlice"
              , expressionName actualSource == Just cache, expressionName actualRange == Just rangeName
              , Just (singleton,[L _ (HsLit _ (HsChar _ '\t'))]) <- applicationView (unLoc marker), singleton == singletonName -> pure ()
            _ -> Left "prepared tab predicate must consume the sliced text"
          case [result | LastStmt _ result _ _ <- statements] of
            [result] | projectionOf "Model.rangeStart" rangeName result -> pure ()
            _ -> Left "prepared tab output must use the filtered range"
          bound <- bindingBody protocol rangeName
          case applicationView (unLoc bound) of
            Just (project,[one]) | qualified project == "Model.clusterRange", Just cluster <- expressionName one ->
              case [(pattern,clusters) | BindStmt _ pattern clusters <- renamedStatements value] of
                [(pattern,clusters)] | Right actual <- patternVariable pattern, actual == cluster, projectionOf "Model.shapedClusters" text clusters -> pure ()
                _ -> Left "prepared tab must use the actual cluster producer"
            _ -> Left "prepared tab must use its actual cluster range"
        _ -> Left "prepared tab source call differs"
    containsPrepared expression = not (null (namedCalls "Normalize.preparedSlice" 2 (renamedExpressions expression)))

bindingBody :: HsGroup GhcRn -> Name -> Either String (LHsExpr GhcRn)
bindingBody group identity = case [matches | FunBind {fun_id = name, fun_matches = matches} <- renamedBindings group, unLoc name == identity] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats = patterns, m_grhss = rhs}] | null (unLoc patterns) -> unguarded rhs
    _ -> Left "caller local binding must be a nullary expression"
  _ -> Left "caller local binding absent or ambiguous"

functionArguments :: HsGroup GhcRn -> String -> Either String [Name]
functionArguments group wanted = case [matches | (name,matches) <- functions group, qualified name == wanted] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats=patterns}] -> traverse patternVariable (unLoc patterns)
    _ -> Left "production caller equations differ"
  _ -> Left "production caller binding differs"

projectionOf :: String -> Name -> LHsExpr GhcRn -> Bool
projectionOf wanted owner expression = case applicationView (unLoc expression) of
  Just (name,[argument]) -> qualified name == wanted && expressionName argument == Just owner
  _ -> False

effectiveOf :: String -> String -> Name -> Name -> LHsExpr GhcRn -> Bool
effectiveOf fallback override shape cluster expression = case applicationView (unLoc expression) of
  Just (name,[base,own]) -> samePackage name eqName && qualified name == "GHC.Internal.Data.Maybe.fromMaybe"
    && projectionOf fallback shape base && projectionOf override cluster own
  _ -> False

data ListBindings = ListBindings { nativeMap :: Name, nativeZip :: Name, nativeDrop :: Name, nativeAny :: Name, nativeCompose :: Name, nativeConcatMap :: Name }

rubyCallerBindings :: ListBindings -> HsGroup GhcRn -> Either String ()
rubyCallerBindings lists group = do
  (arguments,body) <- functionBody group "rubyTextClass" 4
  case (arguments,applicationView (unLoc body)) of
    ([req,shape,cache,cluster],Just (classifierName,[style,mode,frame,size,role,text]))
      | qualified classifierName == "Spec.classify"
      , projectionOf "Model.requestStyle" req style && projectionOf "Model.requestWritingMode" req mode
      , effectiveOf "Model.shapedFrame" "Model.clusterFrame" shape cluster frame
      , effectiveOf "Model.shapedSize" "Model.clusterSize" shape cluster size
      , Just roleName <- expressionName role, qualified roleName == "Model.TextRole" ->
          case applicationView (unLoc text) of
            Just (slice,[source,range]) | qualified slice == "Normalize.preparedSlice"
              , expressionName source == Just cache && projectionOf "Model.clusterRange" cluster range -> pure ()
            _ -> Left "ruby classification must read the actual neighboring source cluster"
    _ -> Left "ruby classification must use ordinary TextRole and effective cluster metrics"
  mapM_ (checkRubyInput lists group) ["Constructs.rubyPlan","Constructs.annotate"]
  parameters <- functionArguments group "Constructs.attach"
  expressions' <- callerExpressions group "Constructs.attach"
  case (parameters,namedCalls "Model.Attachment" 9 expressions') of
    (req:_:shape:_,[[_index,range,_inline,_block,advance,size,mode,transform,_symbol]]) ->
      case applicationView (unLoc range) of
        Just (rangeName,[one]) | qualified rangeName == "Model.clusterRange", Just cluster <- expressionName one
          , projectionOf "Model.clusterAdvance" cluster advance
          , effectiveOf "Model.shapedSize" "Model.clusterSize" shape cluster size
          , projectionOf "Model.requestWritingMode" req mode ->
            case applicationView (unLoc transform) of
              Just (helper,[writing,frame]) | qualified helper == "Constructs.annotationTransform"
                , projectionOf "Model.requestWritingMode" req writing
                , effectiveOf "Model.shapedFrame" "Model.clusterFrame" shape cluster frame -> pure ()
              _ -> Left "annotation transform must use paragraph mode and the actual cluster effective frame"
        _ -> Left "annotation transform source cluster differs"
    _ -> Left "annotation attachment constructor differs"

checkRubyInput :: ListBindings -> HsGroup GhcRn -> String -> Either String ()
checkRubyInput lists group caller = do
  parameters <- functionArguments group caller
  local <- localParameters group (if caller == "Constructs.rubyPlan" then "lowerRun" else "ruby")
  expressions' <- consumedExpressions group caller
  case (parameters,namedCalls "Constructs.rubyWeights" 2 expressions') of
    (request:_,[[_,classes]]) -> case applicationView (unLoc classes) of
      Just (mapper,[function,input]) | mapper == nativeMap lists ->
        case applicationView (unLoc function) of
          Just (classifierName,[req,shape,source]) | qualified classifierName == "Constructs.rubyTextClass", expressionName req == Just request, Just cache <- expressionName source -> do
            (expectedShape,run) <- case (caller,local) of
              ("Constructs.rubyPlan",[_kind,_annotation,run]) | projectionOf "Model.requestText" request shape -> do
                bindings <- outerBindings group caller
                unless (length [() | FunBind {fun_id=name} <- bindings,unLoc name == cache] == 1)
                  (Left "ruby base cache must be shared outside the run loop")
                cachedShape group cache shape
                Right (shape,run)
              ("Constructs.annotate",[_index,_kind,annotation,prepared,run]) | expressionName shape == Just annotation, cache == prepared -> do
                annotationCache lists group expressions'
                Right (shape,run)
              _ -> Left "ruby classification must use its actual base or annotation shaped text"
            resolved <- case expressionName input of Just identity -> bindingBody group identity; Nothing -> Right input
            case applicationView (unLoc resolved) of
              Just (selection,[owner,range]) | qualified selection == "Constructs.annotationClusters", sameExpression owner expectedShape ->
                case applicationView (unLoc range) of
                  Just (selector,[actualRun]) | qualified selector == (if caller == "Constructs.rubyPlan" then "Model.rubyBase" else "Model.rubyAnnotation"), expressionName actualRun == Just run -> pure ()
                  _ -> Left "ruby slots must use the actual run range"
              _ -> Left "ruby slots must classify the same selected shaped clusters"
          _ -> Left "ruby slots must use the ordinary text classifier"
      _ -> Left "ruby slot class sequence must map actual clusters"
    _ -> Left "ruby slot production call differs"

localParameters :: HsGroup GhcRn -> String -> Either String [Name]
localParameters group wanted = case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group, occurrence (unLoc name) == wanted] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats=patterns}] -> traverse patternVariable (unLoc patterns)
    _ -> Left "ruby local caller equations differ"
  _ -> Left "ruby local caller binding differs"

cachedShape :: HsGroup GhcRn -> Name -> LHsExpr GhcRn -> Either String ()
cachedShape group cache shape = do
  value <- bindingBody group cache
  case applicationView (unLoc value) of
    Just (prepare,[source]) | qualified prepare == "Normalize.prepareSource" ->
      case applicationView (unLoc source) of
        Just (project,[owner]) | qualified project == "Model.shapedSource", sameExpression owner shape -> pure ()
        _ -> Left "ruby prepared cache must encode its actual shaped owner"
    _ -> Left "ruby prepared cache must encode its actual shaped owner"

annotationCache :: ListBindings -> HsGroup GhcRn -> [HsExpr GhcRn] -> Either String ()
annotationCache lists group values = do
  parameters <- functionArguments group "Constructs.annotate"
  callback <- namedOuter group "Constructs.annotate" "ruby"
  case [(patterns,rhs) | HsCase _ _ (MG _ alternatives) <- values,L _ Match {m_pats=patterns,m_grhss=rhs} <- unLoc alternatives
       , [L _ ConPat {pat_con=name}] <- [unLoc patterns], qualified (unWithUserRdr (unLoc name)) == "Model.Ruby"] of
    [(patterns,rhs)] -> case unLoc patterns of
      [L _ ConPat {pat_args=PrefixCon [_range,kind,shape,runs]}] -> do
        identities <- traverse patternVariable [kind,shape,runs]
        case (parameters,identities,[expression | L _ (GRHS _ _ expression@(L _ HsLet {})) <- NonEmpty.toList (grhssGRHSs rhs)]) of
          ([request,atoms,_],[kindName,shapeName,runsName],[L _ (HsLet _ (HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive,[L _ FunBind {fun_id=cacheName}])] []))) result)]) ->
            case applicationView (unLoc result) of
              Just (mapper,[function,input]) | mapper == nativeConcatMap lists ->
                case (applicationView (unLoc function),applicationView (unLoc input)) of
                  (Just (callee,[_index,actualKind,actualShape,source]),Just (selection,[req,as,runKind,runShape,actualRuns]))
                    | callee == callback, expressionName actualKind == Just kindName, expressionName actualShape == Just shapeName
                    , expressionName source == Just (unLoc cacheName), qualified selection == "Constructs.rubyRuns"
                    , map expressionName [req,as,runKind,runShape,actualRuns] == map Just [request,atoms,kindName,shapeName,runsName] ->
                        cachedShape group (unLoc cacheName) actualShape
                  _ -> Left "ruby run callback must receive its actual reading cache and run producer"
              _ -> Left "ruby reading cache must surround the actual run map"
          _ -> Left "ruby reading cache must be bound outside the actual run callback"
      _ -> Left "ruby reading owner pattern differs"
    _ -> Left "ruby reading branch is absent or ambiguous"

pairSourceBindings :: ListBindings -> Name -> HsGroup GhcRn -> Either String ()
pairSourceBindings lists packName group = do
  parameters <- functionArguments group "Core.pairedEdges"
  texts <- namedOuter group "Core.pairedEdges" "texts"
  predicate <- namedOuter group "Core.pairedEdges" "splits"
  body <- case [matches | (name,matches) <- functions group,qualified name == "Core.pairedEdges"] of
    [MG _ alternatives] -> case unLoc alternatives of
      [L _ Match {m_grhss=rhs}] -> case NonEmpty.toList (grhssGRHSs rhs) of
        [L _ (GRHS _ [] value)] -> Right value
        _ -> Left "pair validation must return its actual predicate"
      _ -> Left "pair validation must return its actual predicate"
    _ -> Left "pair validation must return its actual predicate"
  case applicationView (unLoc body) of
    Just (each,[test,pairs]) | each == nativeMap lists, expressionName test == Just predicate ->
      case applicationView (unLoc pairs) of
        Just (zipName,[first,tailValues]) | zipName == nativeZip lists, expressionName first == Just texts ->
          case applicationView (unLoc tailValues) of
            Just (dropName,[amount,rest]) | dropName == nativeDrop lists, literalOne (unLoc amount), expressionName rest == Just texts -> pure ()
            _ -> Left "pair validation must compare immediate text neighbors"
        _ -> Left "pair validation must zip the actual sliced texts"
    _ -> Left "pair validation must return its actual predicate"
  value <- bindingBody group texts
  case (parameters,applicationView (unLoc value)) of
    ([owner],Just (mapper,[function,clusters])) | mapper == nativeMap lists, projectionOf "Model.shapedClusters" owner clusters ->
      case stripExpression (unLoc function) of
        OpApp _ slice (L _ (HsVar _ compose)) project | unWithUserRdr (unLoc compose) == nativeCompose lists
          , Just selector <- expressionName project, qualified selector == "Model.clusterRange" ->
            case applicationView (unLoc slice) of
              Just (callee,[source]) | qualified callee == "Normalize.preparedSlice", Just cache <- expressionName source ->
                preparedOwner group "Core.pairedEdges" cache owner
              _ -> Left "pair validation must consume its prepared source"
        _ -> Left "pair validation must slice each actual cluster range"
    _ -> Left "pair validation must map its actual shaped clusters"
  pairPredicate packName group predicate

pairPredicate :: Name -> HsGroup GhcRn -> Name -> Either String ()
pairPredicate packName group identity = case [matches | FunBind {fun_id=name,fun_matches=matches} <- renamedBindings group,unLoc name == identity] of
  [MG _ alternatives] -> case unLoc alternatives of
    [L _ Match {m_pats=patterns,m_grhss=rhs}] -> case unLoc patterns of
      [L _ (TuplePat _ [first,second] _)] -> do
        a <- patternVariable first
        b <- patternVariable second
        body <- unguarded rhs
        case stripExpression (unLoc body) of
          HsCase _ (L _ (ExplicitTuple _ [Present _ ending,Present _ beginning] _)) (MG _ cases)
            | projectionOf "Data.Text.unsnoc" a ending, projectionOf "Data.Text.uncons" b beginning ->
              case unLoc cases of
                [L _ Match {m_pats=present,m_grhss=found},L _ Match {m_pats=absent,m_grhss=missing}] -> do
                  (left,right) <- case unLoc present of
                    [L _ (TuplePat _ [L _ ConPat {pat_con=one,pat_args=PrefixCon [L _ (TuplePat _ [L _ (WildPat _),x] _)]},L _ ConPat {pat_con=two,pat_args=PrefixCon [L _ (TuplePat _ [y,L _ (WildPat _)] _)]}] _)]
                      | qualified (unWithUserRdr (unLoc one)) == "GHC.Internal.Maybe.Just", qualified (unWithUserRdr (unLoc two)) == "GHC.Internal.Maybe.Just" ->
                          (,) <$> patternVariable x <*> patternVariable y
                    _ -> Left "pair predicate must bind the actual boundary scalars"
                  result <- unguarded found
                  case applicationView (unLoc result) of
                    Just (member,[key,listing]) | qualified member == "Data.Map.Internal.member", Just table <- expressionName listing, qualified table == "Spec.listings" ->
                      case applicationView (unLoc key) of
                        Just (pack,[L _ (ExplicitList _ [x,y])]) | pack == packName, map expressionName [x,y] == map Just [left,right] -> pure ()
                        _ -> Left "pair predicate must inspect the actual boundary key"
                    _ -> Left "pair predicate must return actual Appendix A membership"
                  fallback <- unguarded missing
                  case (unLoc absent,expressionName fallback) of
                    ([L _ (WildPat _)],Just name) | name == getName falseDataCon -> pure ()
                    _ -> Left "pair predicate empty-text result differs"
                _ -> Left "pair predicate alternatives differ"
          _ -> Left "pair predicate must inspect both actual sliced texts"
      _ -> Left "pair predicate parameters differ"
    _ -> Left "pair predicate equations differ"
  _ -> Left "pair predicate identity differs"

literalOne :: HsExpr GhcRn -> Bool
literalOne (HsOverLit _ OverLit {ol_ext=OverLitRn False from,ol_val=HsIntegral value}) = unLoc from == fromIntegerName && il_value value == 1
literalOne _ = False

sameExpression :: LHsExpr GhcRn -> LHsExpr GhcRn -> Bool
sameExpression left right = case (applicationView (unLoc left),applicationView (unLoc right)) of
  (Just (a,xs),Just (b,ys)) -> a == b && length xs == length ys && and (zipWith sameExpression xs ys)
  _ -> False

checkPositions :: HsGroup GhcRn -> Name -> Either String ()
checkPositions group identity = do
  value <- bindingBody group identity
  request <- case [matches | (name, matches) <- functions group, qualified name == "Protocol.validateRequest"] of
    [MG _ alternatives] -> case unLoc alternatives of
      [L _ Match {m_pats = patterns}] -> case unLoc patterns of
        [L _ (VarPat _ name)] -> Right (unLoc name)
        _ -> Left "request validator parameter differs"
      _ -> Left "request validator equations differ"
    _ -> Left "request validator binding differs"
  case applicationView (unLoc value) of
    Just (mapper, [projection, stops]) | samePackage mapper eqName && qualified mapper == "GHC.Internal.Base.map"
      , Just position <- expressionName projection, qualified position == "Model.tabPosition" ->
        case applicationView (unLoc stops) of
          Just (selector, [owner]) | qualified selector == "Model.requestTabStops", expressionName owner == Just request -> pure ()
          _ -> Left "duplicate validation must read the actual request tab stops"
    _ -> Left "duplicate validation must map actual tab positions"

integerExpression :: HsGroup GhcRn -> [(Name, String)] -> HsExpr GhcRn -> Either String String
integerExpression group environment expression = case expression of
  HsPar _ nested -> recur nested
  HsVar _ name -> maybe (Left "unbound arithmetic name") Right (lookup (unWithUserRdr (unLoc name)) environment)
  HsOverLit _ OverLit {ol_ext = OverLitRn False from, ol_val = HsIntegral literal}
    | unLoc from == fromIntegerName && il_value literal `elem` [0, 2] -> Right ("(" ++ show (il_value literal) ++ " : Int)")
  OpApp _ left (L _ (HsVar _ operator)) right -> do
    a <- recur left
    b <- recur right
    let name = unWithUserRdr (unLoc operator)
        binary symbol = "(" ++ a ++ " " ++ symbol ++ " " ++ b ++ ")"
    if name == minusName then Right (binary "-")
    else if standard name minusName "+" then Right (binary "+")
    else if standard name minusName "*" && (literalTwo (unLoc left) || literalTwo (unLoc right)) then Right (binary "*")
    else if samePackage name minusName && qualified name == "GHC.Internal.Real.quot" && literalTwo (unLoc right) then Right ("(Int.tdiv " ++ a ++ " " ++ b ++ ")")
    else Left "unsupported arithmetic operator or divisor"
  HsApp _ (L _ (HsApp _ (L _ (HsVar _ name)) left)) right
    | standard (unWithUserRdr (unLoc name)) eqName "max" -> do
        a <- recur left
        b <- recur right
        pure ("(max " ++ a ++ " " ++ b ++ ")")
  HsApp _ (L _ (HsVar _ name)) argument
    | unWithUserRdr (unLoc name) `elem` [binding | (binding, _) <- functions group, qualified binding == "Normalize.middleDotTrimBefore"] -> do
        value <- recur argument
        pure ("(productionTrimBefore " ++ value ++ ")")
  HsApp _ (L _ (HsApp _ (L _ (HsApp _ (L _ (HsVar _ name)) position)) cursor)) field
    | unWithUserRdr (unLoc name) `elem` [binding | (binding, _) <- functions group, qualified binding == "Constructs.tabGap"] -> do
        values <- traverse recur [position, cursor, field]
        pure ("(gapEvaluate productionGap " ++ unwords values ++ ")")
  HsIf _ condition yes no -> do
    test <- comparison group environment (unLoc condition)
    a <- recur yes
    b <- recur no
    pure ("(if " ++ test ++ " then " ++ a ++ " else " ++ b ++ ")")
  HsLet _ (HsValBinds _ (XValBindsLR (NValBinds [(NonRecursive, [L _ FunBind {fun_id = name, fun_matches = MG _ alternatives}])] []))) body ->
    case unLoc alternatives of
      [L _ Match {m_pats = patterns, m_grhss = rhs}] | null (unLoc patterns) -> do
        definition <- unguarded rhs >>= recur
        integerExpression group ((unLoc name, definition):environment) (unLoc body)
      _ -> Left "arithmetic let must bind one nullary expression"
  _ -> Left "unsupported reserved arithmetic expression"
  where
    recur = integerExpression group environment . unLoc

comparison :: HsGroup GhcRn -> [(Name, String)] -> HsExpr GhcRn -> Either String String
comparison group environment (OpApp _ left (L _ (HsVar _ operator)) right)
  | let name = unWithUserRdr (unLoc operator)
  , standard name eqName "<=" || standard name eqName ">=" = do
      a <- integerExpression group environment (unLoc left)
      b <- integerExpression group environment (unLoc right)
      let symbol = if occurrence name == "<=" then " ≤ " else " ≥ "
      pure (a ++ symbol ++ b)
comparison _ _ _ = Left "unsupported arithmetic condition"

literalTwo :: HsExpr GhcRn -> Bool
literalTwo (HsOverLit _ OverLit {ol_ext = OverLitRn False from, ol_val = HsIntegral literal}) =
  unLoc from == fromIntegerName && il_value literal == 2
literalTwo _ = False

standard :: Name -> Name -> String -> Bool
standard name owner expected = nameModule_maybe name == nameModule_maybe owner && occurrence name == expected

samePackage :: Name -> Name -> Bool
samePackage name owner = fmap moduleUnit (nameModule_maybe name) == fmap moduleUnit (nameModule_maybe owner)

gapTerm :: [Name] -> HsExpr GhcRn -> Either String String
gapTerm arguments (HsApp _ (L _ (HsApp _ (L _ (HsVar _ maximumName)) (L _ zero))) (L _ difference))
  | let name = unWithUserRdr (unLoc maximumName)
  , nameModule_maybe name == nameModule_maybe eqName && occurrence name == "max"
  , isZero zero
  , isDifference arguments difference = Right "clamped"
gapTerm arguments expression | isDifference arguments expression = Right "unclamped"
gapTerm _ _ = Left "expression is outside the arithmetic fragment"

isZero :: HsExpr GhcRn -> Bool
isZero (HsOverLit _ OverLit {ol_ext = OverLitRn False from, ol_val = HsIntegral value}) =
  unLoc from == fromIntegerName && il_value value == 0
isZero _ = False

isDifference :: [Name] -> HsExpr GhcRn -> Bool
isDifference arguments (HsPar _ body) = isDifference arguments (unLoc body)
isDifference [target, measured] (OpApp _ (L _ (HsVar _ left)) (L _ (HsVar _ operator)) (L _ (HsVar _ right))) =
  map (unWithUserRdr . unLoc) [left, right] == [target, measured]
    && unWithUserRdr (unLoc operator) == minusName
isDifference [position, cursor, field] (OpApp _ (L _ (OpApp _ (L _ (HsVar _ left)) (L _ (HsVar _ first)) (L _ (HsVar _ middle)))) (L _ (HsVar _ second)) (L _ (HsVar _ right))) =
  map (unWithUserRdr . unLoc) [left, middle, right] == [position, cursor, field]
    && all ((== minusName) . unWithUserRdr . unLoc) [first, second]
isDifference _ _ = False

classifier :: HsGroup GhcRn -> Either String [String]
classifier group = case hs_valds group of
  XValBindsLR (NValBinds bindings _) ->
    case [matches | (_, values) <- bindings, L _ FunBind {fun_id = name, fun_matches = matches} <- values, qualified (unLoc name) == "Model.offLineConstruct"] of
      [MG _ alternatives] -> case unLoc alternatives of
        [L _ Match {m_pats = patterns, m_grhss = rhs}] -> case unLoc patterns of
          [L _ (VarPat _ mode), L _ (VarPat _ construct)] -> do
            body <- unguarded rhs
            case unLoc body of
              HsCase _ (L _ (HsVar _ scrutinee)) (MG _ cases)
                | unWithUserRdr (unLoc scrutinee) == unLoc construct -> do
                    branches <- traverse (branch (unLoc mode) . unLoc) (unLoc cases)
                    unless (sort (map fst branches) == sort constructors) (Left "classifier constructor coverage differs")
                    pure [name ++ "\t" ++ expression | (name, expression) <- branches]
              _ -> Left "classifier must scrutinize its Construct argument directly"
          _ -> Left "classifier arguments differ"
        _ -> Left "classifier equations differ"
      _ -> Left "classifier binding is absent or ambiguous"
  _ -> Left "renamed binding representation differs"

constructors :: [String]
constructors = ["Ruby", "TateChuYoko", "Warichu", "Formula", "EmphasisDots", "Furiwake", "Jidori", "ReferenceMark", "Script"]

unguarded :: GRHSs GhcRn (LHsExpr GhcRn) -> Either String (LHsExpr GhcRn)
unguarded GRHSs {grhssGRHSs = alternatives, grhssLocalBinds = EmptyLocalBinds _} =
  case NonEmpty.toList alternatives of
    [L _ (GRHS _ [] expression)] -> Right expression
    _ -> Left "guards are outside the classifier fragment"
unguarded _ = Left "local bindings are outside the classifier fragment"

branch :: Name -> Match GhcRn (LHsExpr GhcRn) -> Either String (String, String)
branch mode Match {m_pats = patterns, m_grhss = rhs} = case unLoc patterns of
  [L _ ConPat {pat_con = name, pat_args = RecCon (HsRecFields _ [] Nothing)}]
    | qualified (unWithUserRdr (unLoc name)) == "Model." ++ occurrence (unWithUserRdr (unLoc name)) -> do
        body <- unguarded rhs
        expression <- term mode (unLoc body)
        pure (occurrence (unWithUserRdr (unLoc name)), expression)
  _ -> Left "classifier patterns must ignore every payload"

term :: Name -> HsExpr GhcRn -> Either String String
term _ (HsVar _ name)
  | unWithUserRdr (unLoc name) == getName trueDataCon = Right "true"
  | unWithUserRdr (unLoc name) == getName falseDataCon = Right "false"
term mode (OpApp _ (L _ (HsVar _ left)) (L _ (HsVar _ operator)) (L _ (HsVar _ right)))
  | unWithUserRdr (unLoc left) == mode
  , unWithUserRdr (unLoc operator) == eqName
  , qualified (unWithUserRdr (unLoc right)) == "Model.VerticalRl" = Right "vertical"
term _ (HsVar _ name) = Left ("unsupported classifier name: " ++ qualified (unWithUserRdr (unLoc name)))
term _ _ = Left "expression is outside the classifier fragment"

occurrence :: Name -> String
occurrence = occNameString . nameOccName

unWithUserRdr :: WithUserRdr a -> a
unWithUserRdr (WithUserRdr _ value) = value

qualified :: Name -> String
qualified name = case nameModule_maybe name of
  Nothing -> occurrence name
  Just owner -> moduleNameString (moduleName owner) ++ "." ++ occurrence name
