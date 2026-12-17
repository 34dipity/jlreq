-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
module CoreCheck (coreChecks) where

import Control.Monad (forM_, unless)
import qualified Data.ByteString as Bytes
import qualified Data.Map.Strict as Map
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import System.Timeout (timeout)
import Arithmetic
import Constructs (tabGap)
import Core (layout, lineCost, measure, slice)
import Model
import Normalize (atomClass, atomOwn, normalize, paragraphSearchWork)

constructPriorityChecks :: IO ()
constructPriorityChecks = do
  let reading = ShapedText "に" (Size 500 500) FullEm [Cluster (Range 0 3) 500 Nothing Nothing TextRole]
      base = ShapedText "日日" (Size 1000 1000) FullEm [Cluster (Range 0 3) 1000 Nothing Nothing TextRole,Cluster (Range 3 6) 1000 Nothing Nothing TextRole]
      range = Range 3 6
      ruby = Ruby range Mono reading [RubyRun range (Range 0 3)]
      emphasis = EmphasisDots range '•'
      input mode constructs = Request base 5000 [] constructs [] 0 Start Nothing mode (Style "jlreq-2020" Map.empty)
      classes mode constructs = map atomClass (normalize (input mode constructs))
  check "The first declared overlapping ruby governs classification." (classes HorizontalTb [ruby,emphasis] == [19,22])
  check "The first declared overlapping emphasis governs classification." (classes HorizontalTb [emphasis,ruby] == [19,21])
  forM_ [([ruby,emphasis],2000),([emphasis,ruby],2250)] $ \(constructs,expected) -> case layout (input HorizontalTb constructs) of
    Right (Layout [line] []) -> check "Overlapping annotation priority reaches the observable line width." (lineInlineExtent line == expected)
    other -> fail ("Unexpected overlapping annotation layout: " ++ show other)
  let preceding = Ruby (Range 0 3) Mono reading [RubyRun (Range 0 3) (Range 0 3)]
  check "An earlier declaration covering another cluster does not consume this cluster's annotation slot."
    (classes HorizontalTb [preceding,emphasis] == [22,21])
  let annotations = [(Ruby range kind reading [RubyRun range (Range 0 3)],if kind == Jukugo then 23 else 22) | kind <- [Mono,Group,Jukugo]]
        ++ [(emphasis,21),(Script range reading Superscript,21),(ReferenceMark range reading,20)]
      ignored = [Warichu range,Formula range,Furiwake range 1 0,Jidori range 2]
      tcy = TateChuYoko range
  forM_ [HorizontalTb,VerticalRl] $ \mode ->
    forM_ annotations $ \(first,expected) ->
      forM_ annotations $ \(second,_) -> do
        check "Every annotation kind preserves the earliest eligible declared annotation." (classes mode [first,second] == [19,expected])
        forM_ ignored $ \prefix -> check "An ordinary construct prefix does not consume the annotation priority slot." (classes mode [prefix,first,second] == [19,expected])
        check "Horizontal tate-chu-yoko has no classification precedence, while vertical tate-chu-yoko dominates."
          (classes mode [first,tcy,second] == [19,if mode == VerticalRl then 30 else expected])
  let operatorShape = base { shapedSource="日+",shapedClusters=[Cluster (Range 0 3) 1000 Nothing Nothing TextRole,Cluster (Range 3 4) 1000 Nothing Nothing TextRole] }
      operatorRuby = Ruby (Range 3 4) Mono reading [RubyRun (Range 3 4) (Range 0 3)]
      formula = Formula (Range 3 4)
      operatorClasses mode constructs = map atomClass (normalize ((input mode constructs) { requestText=operatorShape }))
  forM_ [HorizontalTb,VerticalRl] $ \mode -> do
    check "Formula tokens preserve their existing fallback without an annotation." (operatorClasses mode [formula] == [19,18])
    check "A formula preceding ruby does not consume the annotation slot." (operatorClasses mode [formula,operatorRuby] == [19,22])
    check "A formula following ruby cannot replace its annotation class." (operatorClasses mode [operatorRuby,formula] == [19,22])
    check "Vertical tate-chu-yoko dominates a following formula token."
      (operatorClasses mode [TateChuYoko (Range 3 4),formula] == [19,if mode == VerticalRl then 30 else 18])

tateChuYokoMetricChecks :: IO ()
tateChuYokoMetricChecks = do
  let shape = ShapedText "12" (Size 1000 1500) Proportional
        [Cluster (Range 0 1) 500 Nothing Nothing TextRole,Cluster (Range 1 2) 500 Nothing Nothing TextRole]
      input text = Request text 4000 [] [TateChuYoko (Range 0 2)] [] 0 Start Nothing VerticalRl (Style "jlreq-2020" Map.empty)
      extent label text expected = case layout (input text) of
        Right (Layout [line] []) -> check label (lineInlineExtent line == expected)
        other -> fail (label ++ ": " ++ show other)
      overridden = shape { shapedSize=Size 1000 1000,shapedClusters=
        [Cluster (Range 0 1) 500 Nothing Nothing TextRole,Cluster (Range 1 2) 500 (Just (Size 750 2000)) Nothing TextRole] }
  extent "Vertical tate-chu-yoko consumes the effective block axis of an anisotropic default." shape 1500
  extent "Vertical tate-chu-yoko consumes the largest effective member block override." overridden 2000
  let smaller = shape { shapedClusters=
        [Cluster (Range 0 1) 500 (Just (Size 700 1200)) Nothing TextRole,Cluster (Range 1 2) 500 (Just (Size 400 800)) Nothing TextRole] }
  extent "A tate-chu-yoko run below its default size has no paragraph-em floor." smaller 1200
  case layout ((input shape) { requestWritingMode=HorizontalTb }) of
    Right (Layout [line] []) -> check "Horizontal tate-chu-yoko preserves ordinary supplied advances and transforms."
      (lineInlineExtent line == 1000 && map placementInline (lineClusters line) == [0,500] && all ((==Identity) . placementTransform) (lineClusters line))
    other -> fail ("Unexpected horizontal tate-chu-yoko layout: " ++ show other)
  let multiple = ShapedText "日12日34日" (Size 1000 1500) FullEm
        [Cluster (Range 0 3) 1000 Nothing Nothing TextRole
        ,Cluster (Range 3 4) 500 Nothing (Just Proportional) TextRole
        ,Cluster (Range 4 5) 500 (Just (Size 750 2000)) (Just Proportional) TextRole
        ,Cluster (Range 5 8) 1000 Nothing Nothing TextRole
        ,Cluster (Range 8 9) 500 (Just (Size 700 1200)) (Just Proportional) TextRole
        ,Cluster (Range 9 10) 500 (Just (Size 400 800)) (Just Proportional) TextRole
        ,Cluster (Range 10 13) 1000 Nothing Nothing TextRole]
      many = (input multiple) { requestConstructs=[TateChuYoko (Range 3 5),TateChuYoko (Range 8 10)],requestLineExtent=10000 }
  case layout many of
    Right (Layout [line] []) -> check "Each tate-chu-yoko run consumes its own member maximum before the next neighbor."
      (lineInlineExtent line == 6200 && map placementInline (lineClusters line) == [0,1000,1000,3000,4000,4000,5200])
    other -> fail ("Unexpected multiple tate-chu-yoko layout: " ++ show other)
  case layout ((input overridden) { requestLineExtent=1500 }) of
    Right (Layout [line] diagnostics) -> check "An oversized tate-chu-yoko run reports its exact width and overfull diagnostic."
      (lineInlineExtent line == 2000 && map diagnosticCode diagnostics == ["layout.overfull"])
    other -> fail ("Unexpected overfull tate-chu-yoko layout: " ++ show other)
  case layout ((input overridden) { requestConstructs=[EmphasisDots (Range 0 2) '•',TateChuYoko (Range 0 2)] }) of
    Right (Layout [line] []) -> check "Nested annotations retain the member block maximum of their tate-chu-yoko owner."
      (lineInlineExtent line == 2000 && map placementInline (lineClusters line) == [0,0])
    other -> fail ("Unexpected annotated tate-chu-yoko layout: " ++ show other)

groupedSignChecks :: IO ()
groupedSignChecks = do
  forM_ ["%","％","℃"] $ \sign ->
    forM_ ["strict","loose","very-loose"] $ \level ->
      forM_ ["table-3","table-4","table-5"] $ \table ->
        forM_ [(Start,2000,750),(Justify,1600,625),(Justify,2000,1000)] $ \(alignment,extent,adjusted) -> do
          let end = 1 + Bytes.length (Encoding.encodeUtf8 sign)
              shape = ShapedText ("1" <> sign <> "末") (Size 1000 1000) FullEm
                [ Cluster (Range 0 1) 500 Nothing (Just HalfEm) GroupedNumeral
                , Cluster (Range 1 end) 1000 Nothing Nothing TextRole
                , Cluster (Range end (end+3)) 1000 Nothing Nothing TextRole ]
              style = Style "jlreq-2020" (Map.fromList [("kinsoku.level",level),("adjustment.reduction_table",table)])
              input = Request shape extent [Break end Mandatory] [] [] 0 alignment Nothing HorizontalTb style
              expected | level == "strict" || sign == "℃" = 500
                       | table == "table-5" = 750
                       | otherwise = adjusted
          case layout input of
            Right (Layout [line,_] _) -> check (show (sign,level,table,alignment,extent))
              (map placementInline (lineClusters line) == [0,expected])
            other -> fail ("Unexpected grouped numeral layout " ++ show other)

unitDigitChecks :: IO ()
unitDigitChecks =
  forM_ [HorizontalTb, VerticalRl] $ \mode ->
    forM_ ["lowest-class","highest-class"] $ \tie ->
      forM_ ['0'..'9'] $ \digit ->
        forM_ [False,True] $ \unitFirst -> do
          let source = Text.pack (if unitFirst then ['k',digit] else [digit,'k'])
              glyph i c = Cluster (Range i (i+1)) 4 Nothing (Just (if c == 'k' then Proportional else HalfEm)) UnitSymbol
              shape = ShapedText source (Size 8 8) Proportional (zipWith glyph [0..] (Text.unpack source))
              style = Style "jlreq-2020" (Map.fromList
                [("classification.ambiguous_context",tie),("classification.grouped_numeral_qualification","by-role")])
              input = Request shape 8 [Break 1 Allowed] [] [] 0 Start Nothing mode style
              expected = if digit `elem` ['1'..'4'] then [8] else [4,4]
          case layout input of
            Right (Layout actual warnings) ->
              check (show (source,mode,tie,expected,map lineInlineExtent actual)) (null warnings && map lineInlineExtent actual == expected)
            other -> fail ("Unexpected unit symbol layout " ++ show other)

commaDotChecks :: IO ()
commaDotChecks =
  forM_ [VerticalRl, HorizontalTb] $ \mode ->
    forM_ [DigitGroupSeparator, TextRole] $ \comma ->
      forM_ [TextRole, DecimalPoint] $ \dot ->
        forM_ [(t,w) | t <- ["table-3","table-4","table-5"], w <- [4,8,12,16]] $ \(table,em) -> do
          let shape = ShapedText "、・" (Size 8 8) FullEm
                [Cluster (Range 0 3) 8 Nothing Nothing comma, Cluster (Range 3 6) em (Just (Size em 8)) Nothing dot]
              style = Style "jlreq-2020" (Map.singleton "adjustment.reduction_table" table)
              request = Request shape 4 [] [] [] 0 Start Nothing mode style
              retained mark solid amount = if table == "table-5" && not (mode == VerticalRl && mark == solid) then amount else 0
              quarter = retained dot DecimalPoint (em `div` 4)
              origin = 4 + retained comma DigitGroupSeparator 2 + quarter
              expected = ([0,origin],origin + em `div` 2 + quarter)
          case layout request of
            Right (Layout [line] _) -> do
              let actual = (map placementInline (lineClusters line),lineInlineExtent line)
              check ("D.2#3 and D.2#5 " ++ show (mode,comma,dot,table,em,expected,actual)) (actual == expected)
            other -> fail ("Unexpected comma and middle dot layout " ++ show other)

lineHeadExpansionChecks :: IO ()
lineHeadExpansionChecks = do
  forM_ ["reclassify","matrix"] $ \method ->
    forM_ [("strict","permitted"),("strict","prohibited"),("very-loose","prohibited"),("very-strict","permitted")] $ \(level,iteration) ->
      unless (level == "very-strict" && method == "reclassify") $ do
        let style = Style "jlreq-2020" (Map.fromList
              [ ("kinsoku.relaxation_mechanism",method), ("kinsoku.level",level)
              , ("kinsoku.iteration_mark_at_line_head",iteration)
              , ("kinsoku.grouped_numeral_before_western","unbreakable") ])
            checkGap source extent expected = do
              let shape = ShapedText source (Size 1000 1000) FullEm
                    [Cluster (Range i (i+3)) 1000 Nothing Nothing TextRole | i <- [0,3,6,9]]
                  input = Request shape extent [Break 9 Mandatory] [] [] 0 Justify Nothing HorizontalTb style
              case layout input of
                Right (Layout [line,_] []) -> check (show (source,level,method,iteration))
                  (map placementInline (lineClusters line) == [0,expected,extent-1000])
                other -> fail ("Unexpected line head layout " ++ show other)
        forM_ ["々","ー","ぁ","ァ","〻"] $ \mark -> do
          let permitted = level /= "very-strict" && mark /= "〻" &&
                (mark /= "々" || iteration /= "prohibited" || level == "very-loose")
              expected = if permitted then 1125 else 1000
          checkGap (mark <> "—日末") 3250 expected
          checkGap ("。" <> mark <> "日末") 3500 expected

postfixChecks :: IO ()
postfixChecks = do
  let digits = [(Text.singleton digit,TextRole,2000) | digit <- ['0'..'9']]
      controls = [("A",TextRole,2250),("A",QuantitySymbol,2000),("１",TextRole,2250),("1x",TextRole,2250)]
  forM_ (digits ++ controls) $ \(prefix,role,expected) -> do
    let offset = Bytes.length (Encoding.encodeUtf8 prefix)
        end = offset + 3
        shape = ShapedText (prefix <> "％末") (Size 1000 1000) FullEm
          [ Cluster (Range 0 offset) 1000 Nothing (Just Proportional) role
          , Cluster (Range offset end) 1000 Nothing Nothing TextRole
          , Cluster (Range end (end+3)) 1000 Nothing Nothing TextRole
          ]
        input = Request shape 2250 [Break end Mandatory] [] [] 0 Justify Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
    case layout input of
      Right (Layout [line,_] []) -> check ("Postfix expansion for " ++ show (prefix,role)) (lineInlineExtent line == expected)
      other -> fail ("Unexpected postfix layout " ++ show other)
    let narrow = input { requestLineExtent = 1000, requestAlignment = Start
                       , requestBreaks = [Break offset Allowed, Break end Mandatory] }
        firstEnd = if expected == 2000 then end else offset
    case layout narrow of
      Right (Layout (line:_) _) -> check ("Postfix break for " ++ show (prefix,role)) (lineRange line == Range 0 firstEnd)
      other -> fail ("Unexpected narrow layout " ++ show other)

-- | The work counter visits forbidden starts but can stop only at a reachable slot.
regularWorkChecks :: IO ()
regularWorkChecks = do
  let shape = ShapedText "日日日日日日" (Size 8 8) FullEm
        [Cluster (Range (n-3) n) 8 Nothing Nothing TextRole | n <- [3,6..18]]
      charge extent forced ends =
        let kind n = if n == forced then Mandatory else Allowed
            breaks = [Break n (kind n) | n <- [3,6..15]]
            req = Request shape extent breaks [] [] 0 Start Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
            atoms = normalize req
        in paragraphSearchWork req atoms ends (\s e -> 8 * toInteger ((e-s) `quot` 3))
      allEnds = [0,3..18]
  check "A fitting partition charges every raw slot." (charge 48 0 allEnds == 21)
  check "A forbidden end still costs an inspection at each later end." (charge 48 0 [0,3,6,12,15,18] == 18)
  check "A mandatory end resets the raw interval and preserves prior work." (charge 48 9 allEnds == 12)
  check "An equal floor keeps the earlier predecessor in the search." (charge 8 0 allEnds == 15)
  check "Earlier overruns lift the stopping threshold." (charge 1 0 allEnds == 21)
  check "A forbidden slot cannot stop a scan." (charge 8 0 [0,3,6,12,15,18] == 15)

coreChecks :: IO ()
coreChecks = do
  regularWorkChecks
  groupedSignChecks
  unitDigitChecks
  commaDotChecks
  lineHeadExpansionChecks
  postfixChecks
  constructPriorityChecks
  tateChuYokoMetricChecks
  constructCostChecks
  displayFormulaChecks
  preparedPairChecks
  check "ceil half em" (parts 999 360 == 500)
  check "positive saturation" (clamp32 2147483648 == 2147483647)
  check "negative saturation" (clamp32 (-2147483649) == -2147483648)
  check "whole shares take no remainder" (distribute False 6 [(2,100),(1,100),(1,100)] == [3,2,1])
  check "trailing fractional remainder" (distribute True 6 [(2,100),(1,100),(1,100)] == [3,1,2])
  check "saturated weighted level" (distribute False 40 [(1,1),(1,100),(2,100)] == [1,13,26])
  check "saturated weighted remainder" (distribute False 41 [(1,1),(1,100),(2,100)] == [1,14,26])
  check "zero weights" (distribute False 100 [(0,100),(0,100)] == [0,0])
  mapM_ (\(position,cursor,field,expected) -> check ("tab gap " ++ show (position,cursor,field)) (tabGap position cursor field == expected))
    [ (3000,1000,500,1500), (1500,1000,500,0), (1499,1000,500,0)
    , (0,-10,-5,15), (-10,-20,5,5), (-10,20,-5,0), (-10,-20,-5,15)
    , (9223372036854775808,-9223372036854775808,-1,18446744073709551617)
    ]
  let shape = ShapedText "日本" (Size 1000 1000) FullEm [Cluster (Range 0 3) 1000 Nothing Nothing TextRole,Cluster (Range 3 6) 1000 Nothing Nothing TextRole]
      request = Request shape 1000 [Break 3 Allowed] [] [] 0 Justify Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
  case layout request of
    Right (Layout ls ds) -> check "two shaped lines preserve source" (map lineRange ls == [Range 0 3,Range 3 6] && null ds)
    other -> fail ("unexpected layout: " ++ show other)
  let split = ShapedText "aか゚" (Size 1000 1000) FullEm [Cluster (Range 0 4) 1000 Nothing Nothing TextRole,Cluster (Range 4 7) 1000 Nothing Nothing TextRole]
      pairRequest = request { requestText = split, requestBreaks = [] }
      annotationRequest = request { requestConstructs = [ReferenceMark (Range 0 3) split,TateChuYoko (Range 0 6)] }
  check "a pair crossing a multi-scalar cluster boundary is invalid" (isFailure (layout pairRequest))
  check "annotation pair validity precedes construct refusal" (isFailure (layout annotationRequest))
  let large = 2147483647
      wideShape = ShapedText "日本語" (Size 1 large) FullEm [Cluster (Range 0 3) 1 Nothing Nothing TextRole,Cluster (Range 3 6) 1 Nothing Nothing TextRole,Cluster (Range 6 9) 1 Nothing Nothing TextRole]
      wideRequest = request { requestText = wideShape, requestLineExtent = 1, requestBreaks = [Break 3 Mandatory,Break 6 Mandatory], requestWritingMode = VerticalRl }
  case layout wideRequest of
    Right (Layout ls _) -> check "block coordinates clamp independently from exact origins" (map lineBlockOrigin ls == [0,negate large,-2147483648])
    other -> fail ("unexpected large layout: " ++ show other)
  let comma = Cluster (Range 0 3) 1000 Nothing Nothing TextRole
      space = Cluster (Range 3 4) 333 Nothing (Just Proportional) TextRole
      spaced role = request { requestText = ShapedText "、 " (Size 1000 1000) FullEm [comma,space { clusterRole = role }], requestLineExtent = 2000, requestBreaks = [], requestAlignment = Start }
  case layout (spaced TextRole) of
    Right (Layout [line] []) -> check "a collapsed trailing word space preserves its preceding punctuation boundary" (lineInlineExtent line == 1000 && map placementAdvance (lineClusters line) == [1000,0])
    other -> fail ("unexpected trailing-space layout: " ++ show other)
  case layout (spaced GroupedNumeral) of
    Right (Layout [line] []) -> check "a structural space role prevents word-space collapse" (lineInlineExtent line == 1333)
    other -> fail ("unexpected structural-space layout: " ++ show other)
  forM_ [HorizontalTb,VerticalRl] $ \mode -> forM_ [(2,2,0,1),(7,7,1,2),(999,999,249,250),(1000,1000,250,250)] $ \(em,raw,before,after) -> do
    let dot = request { requestText=ShapedText "・" (Size em em) FullEm [Cluster (Range 0 3) raw Nothing Nothing TextRole],requestLineExtent=em*3,requestBreaks=[],requestAlignment=Start,requestWritingMode=mode }
        expected = [Trim 0 amount side "3.1.2" | (side,amount) <- [(Before,before),(After,after)],amount > 0]
    case layout dot of
      Right (Layout [line] []) -> check "A middle dot gives the odd trim unit to the after side and reports positive trims." (lineTrims line == expected)
      other -> fail ("unexpected middle-dot trim layout: " ++ show other)
  tabGeometryChecks
  rubyTabChecks
  multiRunChecks
  stackedCenterChecks
  putStrLn "CoreCheck: arithmetic boundaries and source coverage passed."

displayFormulaChecks :: IO ()
displayFormulaChecks = do
  let sign = Range 0 1
      mark = EmphasisDots sign '•'
      math = Formula sign
      body declarations = map atomOwn (normalize (tabRequest "=" [1700] declarations []))
  check "An ordinary sign keeps its measured advance." (body [] == [1700])
  check "A formula sign uses its inline em even under emphasis."
    (all ((== [1000]) . body) [[math],[mark,math],[math,mark]])
  let cost source point declarations =
        let input = (tabRequest source (replicate 3 1000) declarations [])
              { requestLineExtent=1000 * toInteger point }
            atoms = normalize input
            selected = slice atoms 0 point
            geometry = measure input atoms selected 0 point False
        in lineCost input atoms selected geometry point Allowed False
      full = Formula (Range 0 3)
      inline = Formula (Range 0 2)
  forM_ [[full],[full,full],[inline,full,full]] $ \declared -> do
    check "A display break before a symbol has no charge." (cost "a=b" 1 declared == (0,0))
    check "A display break before an operator has one charge." (cost "a+b" 1 declared == (0,5184000000))
    check "A display break after the operator has one fallback charge." (cost "a+b" 2 declared == (0,10368000000))
  check "Repeated inline formulas add no display charge." (cost "a+b" 1 [inline,inline] == (0,0))

constructCostChecks :: IO ()
constructCostChecks = do
  let warichu = (tabRequest "日日日日日" (replicate 5 1000) [Warichu (Range 0 15)] [])
        { requestLineExtent=1000,requestBreaks=[Break offset Allowed | offset <- [3,6,9,12]] }
      formula = (tabRequest "a=b+c" (replicate 5 1000) [Formula (Range 0 5)] [])
        { requestLineExtent=4250,requestBreaks=[Break 1 Allowed,Break 3 Allowed] }
      western = formula { requestText=(requestText formula) { shapedFrame=Proportional } }
      changed = formula { requestText=(requestText formula) { shapedSource="a+b+c" } }
  forM_
    [ ("Warichu costs count both complete sides of each candidate break.",warichu,[Range 0 6,Range 6 9,Range 9 15],[1000,1000,1000])
    , ("Formula costs inspect the next cluster outside the selected line.",formula,[Range 0 1,Range 1 5],[1000,4000])
    , ("A proportional operand takes a quarter em beside the symbol.",western,[Range 0 1,Range 1 5],[1000,4250])
    , ("A same-sized Formula source update uses its current operator text.",changed,[Range 0 3,Range 3 5],[3000,2000])
    ] $ \(label,input,ranges,widths) -> case layout input of
      Right (Layout lines' diagnostics) -> check label (map lineRange lines' == ranges && map lineInlineExtent lines' == widths && null diagnostics)
      other -> fail (label ++ " " ++ show other)

preparedPairChecks :: IO ()
preparedPairChecks = do
  let shape = ShapedText "aか゚" (Size 1000 1000) Proportional [Cluster (Range 0 4) 1000 Nothing Nothing TextRole,Cluster (Range 4 7) 1000 Nothing Nothing TextRole]
      changed = shape { shapedSource="aか日" }
      input :: ShapedText -> Request
      input text = Request text 4000 [] [] [] 0 Start Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
  check "The actual source pair is rejected at its shaped boundary." (isFailure (layout (input shape)))
  case layout (input changed) of
    Right (Layout [line] []) -> check "A same-sized source update cannot retain an earlier pair decision." (map placementRange (lineClusters line) == [Range 0 4,Range 4 7])
    other -> fail ("Unexpected same-sized source layout: " ++ show other)
  let base = ShapedText "日本" (Size 1000 1000) FullEm [Cluster (Range 0 3) 1000 Nothing Nothing TextRole,Cluster (Range 3 6) 1000 Nothing Nothing TextRole]
      annotations = [ReferenceMark (Range 0 3) shape,Script (Range 0 3) shape Superscript,Ruby (Range 0 3) Group shape [RubyRun (Range 0 3) (Range 0 7)]]
  forM_ annotations $ \annotation ->
    check "Pair validation reads each annotation's actual source before layout." (isFailure (layout ((input base) { requestConstructs=[annotation] })))

stackedCenterChecks :: IO ()
stackedCenterChecks = do
  let whole = Warichu (Range 0 4)
      inner = Warichu (Range 0 2)
  forM_ [[whole,whole],[whole,inner],[inner,whole]] $ \notes ->
    case layout (tabRequest "abcd" (replicate 4 1000) notes []) of
      Right (Layout [line] []) -> check "A nested note uses only the two outer sublines."
        (lineInlineExtent line == 2000 && map placementInline (lineClusters line) == [0,1000,0,1000])
      other -> fail ("unexpected nested note: " ++ show other)
  let base = Request (ShapedText "（ab）" (Size 1000 1000) FullEm [Cluster (Range 0 3) 1000 Nothing Nothing WarichuBracket,Cluster (Range 3 4) 1000 Nothing (Just Proportional) TextRole,Cluster (Range 4 5) 1000 Nothing (Just Proportional) TextRole,Cluster (Range 5 8) 1000 Nothing Nothing WarichuBracket]) 10000 [] [Warichu (Range 0 8)] [] 0 Start Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
      mixed = base { requestText=ShapedText "日ab" (Size 1000 1000) FullEm [Cluster (Range 0 3) 1000 (Just (Size 1000 2000)) Nothing TextRole,Cluster (Range 3 4) 1000 Nothing (Just Proportional) TextRole,Cluster (Range 4 5) 1000 Nothing (Just Proportional) TextRole],requestConstructs=[Warichu (Range 3 5)] }
  forM_ [HorizontalTb,VerticalRl] $ \mode -> do
    let sign = if mode == VerticalRl then -1 else 1
    forM_ [(base,[0,-500,500,0],1000),(mixed,[0,0,1000],2000)] $ \(request,blocks,depth) -> case layout (request { requestWritingMode=mode }) of
      Right (Layout [line] []) -> check "A note centers in the common depth while its brackets stay on the line." (map placementBlock (lineClusters line) == map (sign*) blocks && lineBlockExtent line == depth)
      other -> fail ("unexpected centered-note layout: " ++ show other)
    let tall = base { requestText=ShapedText "日日ab日" (Size 1000 1000) FullEm [Cluster (Range 0 3) 1000 (Just (Size 1000 1073741824)) Nothing TextRole,Cluster (Range 3 6) 1000 (Just (Size 1000 1073741824)) Nothing TextRole,Cluster (Range 6 7) 1000 (Just (Size 1000 1073741823)) (Just Proportional) TextRole,Cluster (Range 7 8) 1000 (Just (Size 1000 1073741823)) (Just Proportional) TextRole,Cluster (Range 8 11) 1000 Nothing Nothing TextRole],requestBreaks=[Break 3 Mandatory,Break 6 Mandatory],requestConstructs=[Warichu (Range 6 8)],requestWritingMode=mode }
    case layout tall of
      Right (Layout [_,_,line] []) -> check "A note can return inside the coordinate range from an exact origin past i32." (map placementBlock (lineClusters line) == map (clamp32 . (sign*)) [1073742325,2147484148,2147483648])
      other -> fail ("unexpected tall centered-note layout: " ++ show other)

tabGeometryChecks :: IO ()
tabGeometryChecks = do
  let failures = [name ++ ": " ++ show answer | (name,request,positions,advances,width) <- cases, let answer = layout request, not (matches positions advances width answer)]
  unless (null failures) (fail (unlines failures))
  let exhausted = tabRequest "a\tb" [4000,10,1000] [Jidori (Range 1 3) 1] [TabStop 3000 TabStart]
  case layout exhausted of
    Right (Layout lines' []) -> check "A tab opening jidori retains its line boundary when stops are exhausted" (map lineRange lines' == [Range 0 1,Range 1 3])
    other -> fail ("unexpected exhausted jidori tab: " ++ show other)
  let indented text widths = (tabRequest text widths [] [TabStop 499 TabStart]) { requestFirstLineIndent=500 }
  case layout (indented "a\tb" [0,10,500]) of
    Right (Layout [prefix,target] []) ->
      check "A zero-width prefix still precedes the tab." (lineRange prefix == Range 0 1 && lineRange target == Range 1 3 && map placementInline (lineClusters target) == [0,499])
    other -> fail ("The tab follows a zero-width character: " ++ show other)
  case layout (indented "\tb" [10,500]) of
    Right (Layout [line] []) ->
      check "A tab at the source start stays on its line." (map placementInline (lineClusters line) == [500,1500])
    other -> fail ("The tab starts the line: " ++ show other)
  where
    matches positions advances width (Right (Layout [line] [])) = map placementInline (lineClusters line) == positions && map placementAdvance (lineClusters line) == advances && lineInlineExtent line == width
    matches _ _ _ _ = False
    cases = naturalCases ++
      [(name ++ " " ++ show mode,request { requestWritingMode=mode },positions,advances,width)
      | (name,request,positions,advances,width) <- surplusCases, mode <- [HorizontalTb,VerticalRl]]
    naturalCases =
      [("A single tab in warichu keeps its shaped advance " ++ show (mode,stops),
        (tabRequest "\t" [10] [Warichu (Range 0 1)] stops) { requestWritingMode=mode },[0],[10],10)
      | mode <- [HorizontalTb,VerticalRl], stops <- [[],[TabStop 3000 TabStart]]]
      ++ [("A single tab in vertical tate-chu-yoko keeps its shaped advance",
        (tabRequest "\t" [10] [TateChuYoko (Range 0 1)] []) { requestWritingMode=VerticalRl },[0],[10],1000)]
      ++ [("A tab in furiwake keeps its shaped advance " ++ show mode,
        (tabRequest "\ta" [10,1000] [Furiwake (Range 0 2) 2 200] [TabStop 3000 TabStart]) { requestWritingMode=mode,requestBreaks=[Break 1 Allowed] },[0,0],[10,1000],1000)
      | mode <- [HorizontalTb,VerticalRl]]
      ++ [("Jidori resolves each tab alignment " ++ show alignment,
        tabRequest "a\tbc" [1000,10,500,500] [Jidori (Range 0 4) 1] [TabStop 3000 alignment],
        [0,1000,start,start+500],[1000,start-1000,500,500],start+1000)
      | (alignment,start) <- [(TabStart,3000),(TabEnd,2000),(TabCenter,2500),(TabCharacter 'c',2500)]]
      ++ [("Jidori measures a target continuing outside its range",
        tabRequest "a\tbc" [1000,10,500,500] [Jidori (Range 0 3) 1] [TabStop 3000 TabEnd],
        [0,1000,2000,2500],[1000,1000,500,500],3000)]
      ++ [("Jidori resolves a stop from the paragraph cursor",
        tabRequest "pa\tb" [1000,1000,10,1000] [Jidori (Range 1 4) 1] [TabStop 3000 TabStart],
        [0,1000,2000,3000],[1000,1000,1000,1000],4000)
      , ("Jidori resolves a stop after paragraph indentation",
        (tabRequest "pa\tb" [500,1000,10,1000] [Jidori (Range 1 4) 1] [TabStop 3000 TabStart]) { requestFirstLineIndent=500 },
        [500,1000,2000,3000],[500,1000,1000,1000],4000)
      , ("Jidori inside warichu keeps tabs off the paragraph line",
        (tabRequest "a\tbc" [1000,10,1000,500] [Warichu (Range 0 4),Jidori (Range 0 3) 1] [TabStop 3000 TabStart]) { requestBreaks=[Break 3 Allowed] },
        [0,1000,1010,0],[1000,10,1000,500],2010)
      , ("A line tab after warichu starts from the structure width",
        tabRequest "aa\tb" [1000,1000,10,1000] [Warichu (Range 0 2)] [TabStop 3000 TabStart],
        [0,0,1000,3000],[1000,1000,2000,1000],4000)
      , ("An off-line tab remains part of the preceding tab target",
        tabRequest "\t\t" [10,10] [Warichu (Range 1 2)] [TabStop 3000 TabEnd],
        [0,2990],[2990,10],3000)
      , ("A tab target ends at the next on-line tab inside jidori",
        tabRequest "\ta\tb" [10,500,10,1000] [Jidori (Range 1 4) 1] [TabStop 2000 TabEnd,TabStop 4000 TabStart],
        [0,1500,2000,4000],[1500,500,2000,1000],5000)
      , ("A tab inside jidori keeps one em after exhausting stops",
        tabRequest "a\tb" [4000,10,1000] [Jidori (Range 0 3) 1] [TabStop 3000 TabStart],
        [0,4000,5000],[4000,1000,1000],6000)]
    surplusCases =
      [("Jidori reserves surplus after a tab-aligned target " ++ show alignment,
        tabRequest "a\tb" [1000,10,1000] [Jidori (Range 0 3) 6] [TabStop 3000 alignment],
        [0,1000,target],[1000,target-1000,6000-target],6000)
      | (alignment,target) <- [(TabStart,3000),(TabEnd,2000),(TabCenter,2500),(TabCharacter 'b',3000)]]
      ++ [("Jidori ending in a tab reserves its length before outside text " ++ show (alignment,raw),
        (tabRequest "a\tb" [1000,raw,1000] [Jidori (Range 0 2) 6] [TabStop 3000 alignment]) { requestLineExtent=10000 },
        [0,1000,6000],[1000,5000,1000],7000)
      | alignment <- [TabStart,TabEnd,TabCenter,TabCharacter 'b'], raw <- [0,10,1000,9000]]
      ++ [("Jidori remeasures adjusted character fields " ++ show alignment,
        (tabRequest "あい\tうえ" [1000,1000,10,1000,1000] [Jidori (Range 0 13) 8] [TabStop 5000 alignment]) { requestLineExtent=10000 },
        positions,advances,8000)
      | (alignment,positions,advances) <-
          [(TabStart,[0,1500,2500,5000,6500],[1500,1000,2500,1500,1500])
          ,(TabEnd,[0,2500,3500,3500,6000],[2500,1000,0,2500,2000])
          ,(TabCenter,[0,2000,3000,3500,5500],[2000,1000,500,2000,2500])
          ,(TabCharacter 'え',[0,2000,3000,3000,5000],[2000,1000,0,2000,3000])]]
      ++ [("Jidori keeps both absolute stops while reserving surplus",
        (tabRequest "a\tb\tc" [1000,10,1000,10,1000] [Jidori (Range 0 5) 8] [TabStop 3000 TabStart,TabStop 5000 TabStart]) { requestLineExtent=10000 },
        [0,1000,3000,4000,5000],[1000,2000,1000,1000,3000],8000)
      , ("Jidori reserves surplus relative to its own start",
        (tabRequest "pa\tb" [500,1000,10,1000] [Jidori (Range 1 4) 6] [TabStop 3000 TabStart]) { requestLineExtent=10000 },
        [0,500,1500,3000],[500,1000,1500,3500],6500)]
      ++ [("A later jidori measures tabs from the preceding reserved run " ++ show reversed,
        (tabRequest "abc\td" [1000,1000,1000,10,1000]
          (if reversed then reverse runs else runs) [TabStop 6000 TabStart]) { requestLineExtent=10000 },
        [0,3000,4000,5000,6000],[3000,1000,1000,1000,2000],8000)
      | reversed <- [False,True], let runs = [Jidori (Range 0 2) 4,Jidori (Range 2 5) 4]]
      ++ [("A following jidori's spacing preserves a preceding center stop",
        (tabRequest "a\tbあい\tc" [1000,10,1000,1000,1000,10,1000]
          [Jidori (Range 0 3) 7,Jidori (Range 3 11) 6]
          [TabStop 6000 TabCenter,TabStop 10000 TabStart]) { requestLineExtent=20000 },
        [0,1000,1000,7000,10000,11000,12000],[1000,0,6000,3000,1000,1000,1000],13000)
      , ("An ordinary following jidori contributes its complete prepared extent",
        (tabRequest "a\tbあい" [1000,10,1000,1000,1000]
          [Jidori (Range 0 3) 7,Jidori (Range 3 9) 6]
          [TabStop 6000 TabCenter]) { requestLineExtent=20000 },
        [0,1000,1000,7000,12000],[1000,0,6000,5000,1000],13000)
      , ("A plain tab uses the frozen spacing of a later jidori",
        (tabRequest "a\tbあい\tc" [1000,10,1000,1000,1000,10,1000]
          [Jidori (Range 3 11) 6]
          [TabStop 6000 TabCenter,TabStop 10000 TabStart]) { requestLineExtent=20000 },
        [0,1000,4250,5250,6750,7750,10000],[1000,3250,1000,1500,1000,2250,1250],11250)]
      ++ [("Jidori accounts for reserved tail before an outside target " ++ show (position,alignment),
        (tabRequest "a\tbc" [1000,10,500,500] [Jidori (Range 0 3) 6] [TabStop position alignment]) { requestLineExtent=10000 },
        [0,1000,start,6000],[1000,start-1000,6000-start,500],6500)
      | (position,alignment,start) <- [(3000,TabStart,3000),(3000,TabEnd,1000),(5000,TabCenter,3500),(3000,TabCenter,1000),(3000,TabCharacter 'c',1000),(6000,TabCharacter 'c',5500)]]

rubyTabChecks :: IO ()
rubyTabChecks = do
  let failures = [name ++ " " ++ show mode ++ ": " ++ show answer
        | (name,input,positions,advances,width) <- cases, mode <- [HorizontalTb,VerticalRl]
        , let answer = layout (input { requestWritingMode=mode }), not (matches positions advances width answer)]
  unless (null failures) (fail (unlines failures))
  mapM_ checkLineEdge [HorizontalTb,VerticalRl]
  where
    matches positions advances width (Right (Layout [line] [])) = map placementInline (lineClusters line) == positions && map placementAdvance (lineClusters line) == advances && lineInlineExtent line == width
    matches _ _ _ _ = False
    ruby start = Ruby (Range start (start+1)) Mono annotation [RubyRun (Range start (start+1)) (Range 0 6)]
    annotation = ShapedText "abcdef" (Size 500 500) FullEm [Cluster (Range i (i+1)) 500 Nothing Nothing TextRole | i <- [0..5]]
    request start constructs stop = (tabRequest "a\tb" [1000,10,1000] (ruby start:constructs) [stop]) { requestLineExtent=20000 }
    checkLineEdge mode = case layout ((tabRequest "a\tbc" [1000,10,1000,1000] [ruby 2,ruby 3] [TabStop 5000 TabEnd]) { requestLineExtent=20000,requestBreaks=[Break 3 Mandatory],requestWritingMode=mode }) of
      Right (Layout [first,second] []) -> check ("Ruby pressure stays within its mandatory line " ++ show mode) (map placementInline (lineClusters first) == [0,1000,4000] && lineInlineExtent first == 6000 && map placementInline (lineClusters second) == [1000] && lineInlineExtent second == 3000)
      answer -> fail ("Unexpected ruby line boundary: " ++ show answer)
    cases =
      [("Ruby pressure before a plain tab reaches its actual cursor",request 0 [] (TabStop 5000 TabStart),[1000,3000,5000],[1000,2000,1000],6000)
      ,("Ruby pressure inside jidori reaches its tab cursor",request 0 [Jidori (Range 0 3) 6] (TabStop 5000 TabStart),[1000,3000,5000],[1000,2000,1000],7000)
      ,("End alignment keeps the trailing reading outside the tab field",request 2 [] (TabStop 3000 TabEnd),[0,1000,2000],[1000,1000,1000],4000)
      ,("Ruby pressure inside jidori participates in end alignment",request 2 [Jidori (Range 0 3) 6] (TabStop 3000 TabEnd),[0,1000,2000],[1000,1000,4000],6000)
      ,("Ruby pressure after a plain tab is counted once",request 2 [] (TabStop 5000 TabEnd),[0,1000,4000],[1000,3000,1000],6000)
      ,("Jidori retains both outer ruby spaces",(tabRequest "a" [1000] [ruby 0,Jidori (Range 0 1) 6] []) { requestLineExtent=20000 },[1000],[7000],8000)
      ,("Group ruby contributes its distinct leading and trailing shares to the field",
         (tabRequest "a\tbc" [1000,10,1000,1000] [Ruby (Range 2 4) Group annotation [RubyRun (Range 2 4) (Range 0 6)]] [TabStop 5000 TabEnd]) { requestLineExtent=20000 },
         [0,1000,2250,3750],[1000,1250,1500,1250],5000)
      ]
      ++ [("Ruby field pressure respects each alignment " ++ show (alignment,jidori),request 2 [Jidori (Range 0 3) 6 | jidori] (TabStop 5000 alignment),[0,1000,position],[1000,position-1000,lastAdvance],width)
         | (alignment,position) <- [(TabStart,5000),(TabEnd,4000),(TabCenter,4500),(TabCharacter 'b',5000)]
         , jidori <- [False,True]
         , let lastAdvance = if jidori then max 1000 (6000-position) else 1000
         , let width = position+max lastAdvance 2000]
      ++ [("An outside ruby base contributes to a tab field before jidori",request 2 [Jidori (Range 2 3) 3] (TabStop 7000 TabEnd),[0,1000,4000],[1000,3000,3000],7000)]
      ++ [("Ruby pressure cannot cross the next tab " ++ show jidori,
          (tabRequest "a\tb\tc" [1000,10,1000,10,1000] ([ruby 2,ruby 4] ++ [Jidori (Range 0 5) 10 | jidori]) [TabStop 5000 TabEnd,TabStop 9000 TabStart]) { requestLineExtent=20000 },
          [0,1000,4000,6000,9000],[1000,3000,1000,3000,1000],11000)
         | jidori <- [False,True]]

tabRequest :: String -> [Unit] -> [Construct] -> [TabStop] -> Request
tabRequest source advances constructs stops = Request shape 6000 [] constructs stops 0 Start Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
  where
    boundaries = scanl (+) 0 [Bytes.length (Encoding.encodeUtf8 (Text.singleton character)) | character <- source]
    shape = ShapedText (Text.pack source) (Size 1000 1000) FullEm [Cluster (Range start end) advance Nothing Nothing TextRole | (start,end,advance) <- zip3 boundaries (drop 1 boundaries) advances]

multiRunChecks :: IO ()
multiRunChecks = do
  result <- timeout 5000000 (mapM_ verify requests)
  case result of
    Just () -> putStrLn "CoreCheck: 720 bounded multi-run tab constraints passed."
    Nothing -> fail "Multi-run tab constraints exceeded their five-second budget."
  where
    requests =
      [(a,b,first,second,alignment,mode,
        (tabRequest "a\tbあい\tc" [1000,10,1000,1000,1000,10,1000]
          (maybe [] (\cells -> [Jidori (Range 0 3) cells]) a ++ [Jidori (Range 3 11) b])
          [TabStop first alignment,TabStop second TabStart]) { requestLineExtent=100000,requestWritingMode=mode })
      | a <- [Nothing,Just 3,Just 5,Just 7,Just 9], b <- [4,6,8], first <- [4000,6000,8000], second <- [10000,12000]
      , alignment <- [TabStart,TabEnd,TabCenter,TabCharacter 'い'], mode <- [HorizontalTb,VerticalRl]]
    verify (a,b,first,second,alignment,mode,request) = case layout request of
      Right (Layout [line] []) -> case lineClusters line of
        [_,tab,target,next,character,delimiter,lastCluster] -> do
          let at = placementInline tab
              stop = if first > at then first else second
              anchor = case alignment of
                TabStart -> placementInline target
                TabEnd -> placementInline delimiter
                TabCenter -> placementInline target+(placementInline delimiter-placementInline target) `quot` 2
                TabCharacter _ -> placementInline character
              aligned = if placementAdvance tab == 0 then anchor >= stop else anchor == stop
              covers = placementInline target+placementAdvance target == placementInline next
                && placementInline next >= maybe 0 ((1000*) . toInteger) a
                && lineInlineExtent line-placementInline next >= toInteger b*1000
                && placementInline lastCluster+placementAdvance lastCluster == lineInlineExtent line
              context = show (a,b,first,second,alignment,mode,line)
          check ("multi-run alignment: " ++ context) aligned
          check ("multi-run reserved coverage: " ++ context) covers
        other -> fail ("unexpected multi-run placements: " ++ show other)
      other -> fail ("unexpected multi-run layout: " ++ show other)

check :: String -> Bool -> IO ()
check name = flip unless (fail name)

isFailure :: Either EngineError Response -> Bool
isFailure (Left _) = True
isFailure (Right _) = False
