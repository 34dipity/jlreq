-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
module Protocol (decodeRequest, encodeResponse, respondWith, adjacentDifferent, distinctPositions, clusterKeyAdmitted) where

import Control.Monad (unless)
import Arithmetic (costBound)
import Control.Monad (foldM, guard)
import qualified Core
import qualified Spacing
import Data.Ord (comparing)
import Data.Either (isRight)
import Data.Char (chr, digitToInt, isHexDigit, ord)
import Data.List (minimumBy, genericSplitAt, groupBy, intercalate, sort, sortOn, tails)
import Data.Maybe (fromMaybe, isJust, listToMaybe)
import qualified Data.Map.Strict as Map
import qualified Data.Set as Set
import qualified Data.Text as Text
import Model
import Numeric (showHex)
import Normalize (normalize, prepareSource, preparedSlice)
import Spec (listings)
import Text.ParserCombinators.ReadP hiding (optional)

data Json = Object [(String, Json)] | Array [Json] | StringValue String | Number Integer | OtherNumber String | Boolean Bool | Null deriving (Eq, Show)

decodeRequest :: String -> Either String (String, Request)
decodeRequest input = do
  (version, identifier, body) <- decodeEnvelope 1 input
  ensure (version == "jlreq.conformance/1") "Expected a paragraph."
  request <- paragraphRequest body
  pure (identifier, request)

decodeEnvelope :: Int -> String -> Either String (String, String, Json)
decodeEnvelope line input = do
  let failure reason = "line " ++ show line ++ ": " ++ reason
  value <- case readP_to_S (spaces *> json 127 <* spaces <* eof) input of
    [(result, "")] -> Right result
    _ -> Left (failure "invalid JSON")
  ensure (uniqueKeys value) (failure "object key appears more than once")
  ensure (integerValues value) (failure "expected a protocol integer")
  envelope <- case value of
    Object fields -> Right fields
    _ -> Left (failure "message must be an object")
  protocol <- case lookup "protocol" envelope of
    Just (StringValue version) | version `elem` ["jlreq.conformance/1", "jlreq.conformance/2"] -> Right version
    _ -> Left (failure "unsupported protocol")
  ensure (lookup "spec" envelope == Just (StringValue "jlreq-2020-08-11+unicode-17.0.0"))
    (failure "unsupported specification")
  identifier <- case lookup "id" envelope of
    Just (StringValue name) | not (null name) -> Right name
    _ -> Left (failure "id must be a non-empty string")
  body <- case lookup "request" envelope of
    Nothing -> Left (failure "request is required")
    Just request@(Object _) -> Right request
    _ -> Left (failure "request must be an object")
  ensure (all ((`elem` ["protocol", "spec", "id", "request", "expected", "rules"]) . fst) envelope)
    (failure "unexpected envelope field")
  let carries field = isJust (lookup field envelope)
  ensure (carries "expected" == carries "rules") (failure "expected and rules must occur together")
  case (lookup "rules" envelope, lookup "expected" envelope) of
    (Just labels, Just result) -> do
      ensure (suiteRules labels) (failure "invalid suite rules")
      ensure (if protocol == "jlreq.conformance/1" then suiteResponse result else suiteDocument body result) (failure "invalid expected response")
    _ -> pure ()
  pure (protocol, identifier, body)

type Check = Json -> Bool

suiteRules :: Check
suiteRules (Array labels) =
  not (null labels) && all hasText labels &&
    Set.size (Set.fromList [label | StringValue label <- labels]) == length labels
suiteRules _ = False

hasText :: Check
hasText (StringValue label) = not (null label)
hasText _ = False

everyItem :: Check -> Check
everyItem check (Array items) = all check items
everyItem _ _ = False

exactFields :: [(String, Check)] -> Check
exactFields checks (Object fields) =
  length fields == length checks && all (\(key, check) -> maybe False check (lookup key fields)) checks
exactFields _ _ = False

oneOfNames :: [String] -> Check
oneOfNames names (StringValue label) = label `elem` names
oneOfNames _ _ = False

orderedOffsets :: (Integer -> Integer -> Bool) -> Check
orderedOffsets relation (Array [Number start, Number stop]) =
  0 <= start && start <= stop && relation start stop
orderedOffsets _ _ = False

suiteOrdinal :: Check
suiteOrdinal (Number number) = number >= 0
suiteOrdinal _ = False

placementFields :: [(String,Check)]
placementFields =
  [ ("inline", isRight . integer (-2147483648) 2147483647)
  , ("block", isRight . integer (-2147483648) 2147483647)
  , ("size", isRight . size)
  , ("advance", isRight . nonNegative)
  , ("writing_mode", oneOfNames ["horizontal-tb","vertical-rl"])
  , ("transform", oneOfNames ["identity","rotate-clockwise","tate-chu-yoko"]) ]

suiteCluster :: Check
suiteCluster = exactFields $
  [ ("origin", \value -> exactFields [("cluster",suiteOrdinal)] value ||
                         exactFields [("construct",suiteOrdinal)] value)
  , ("frame", isRight . frame)
  , ("range", orderedOffsets (<)) ] ++ placementFields

suiteAttachment :: Check
suiteAttachment value@(Object fields) =
  let repeatedMark = lookup "symbol" fields /= Just Null
      symbolOk symbol = symbol == Null || isRight (scalarValue symbol)
  in exactFields ([ ("construct", suiteOrdinal)
                  , ("range", orderedOffsets (if repeatedMark then (==) else (<)))
                  , ("symbol", symbolOk) ] ++ placementFields) value
suiteAttachment _ = False

suiteTrim :: Check
suiteTrim = exactFields
  [ ("cluster",suiteOrdinal), ("amount", isRight . nonNegative)
  , ("side",oneOfNames ["before","after"]), ("rule",hasText) ]

suiteLine :: Check
suiteLine = exactFields
  [ ("range",orderedOffsets (<))
  , ("inline_origin", isRight . integer (-2147483648) 2147483647)
  , ("block_origin", isRight . integer (-2147483648) 2147483647)
  , ("inline_extent", isRight . nonNegative)
  , ("block_extent", isRight . nonNegative)
  , ("clusters", everyItem suiteCluster), ("attachments", everyItem suiteAttachment)
  , ("trims", everyItem suiteTrim) ]

suiteDiagnostic :: Check
suiteDiagnostic = exactFields
  [ ("code",hasText), ("jlreq",hasText)
  , ("severity",oneOfNames ["info","warning","error"])
  , ("range",\value -> value == Null || orderedOffsets (<) value) ]

suiteDocument :: Json -> Check
suiteDocument (Object body) value@(Object result) =
  case lookup "refusal" result of
    Just _ -> exactFields [("refusal", recordedRefusal)] value
    Nothing -> case (lookup "grid" result, lookup "lines" result, lookup "spreads" result) of
      (Just grid, Just (Array rows), Just (Array spreads)) ->
        length result == 4 && maybe False (everyItem diagnostic) (lookup "diagnostics" result) &&
        matchesGrid grid rows && if grid == Null
          then null spreads && all (exactFields [("block_id",hasText),("line",suiteLine)]) rows
          else isJust (recordedLayout spreads rows)
      _ -> False
  where
    diagnostic = exactFields [("block_id",hasText), ("diagnostic",suiteDiagnostic)]
    within page (Object row) = case lookup "column" row of
      Just (Number index) -> index >= 0 && index < pageColumns page
      _ -> False
    within _ _ = False
    matchesGrid grid rows = case (lookup "page" body, lookup "writing_mode" body) of
      (Nothing, _) -> grid == Null
      (_, Just (StringValue mode)) | mode `elem` ["horizontal-tb", "vertical-rl"] ->
        case pageGeometry body mode of
          Right (_, actual, page) -> render grid == render actual && maybe True (\p -> all (within p) rows) page
          Left _ -> validDimensions grid
      _ -> validDimensions grid
    validDimensions grid = grid == Null ||
      exactFields [(name, isRight . positive) | name <- ["width","height","line_extent"]] grid
suiteDocument _ _ = False

recordedRefusal :: Check
recordedRefusal value@(Object fields) =
  let validRange = case lookup "code" fields of
        Just (StringValue "input.break-inside-construct") -> orderedOffsets (<=)
        Just (StringValue name)
          | name `elem` ["compose.construct-limit","compose.tab-stop-limit","layout.heading-does-not-fit"] -> orderedOffsets (\start _ -> start == 0)
          | name `elem` ["layout.footnote-does-not-fit","layout.sidenote-does-not-fit","layout.line-does-not-fit"] -> orderedOffsets (<)
          | name `elem` ["layout.illustration-does-not-fit","layout.table-does-not-fit","layout.label-does-not-fit"] -> (== Array [Number 0,Number 0])
        _ -> const False
  in exactFields [("block_id",hasText), ("code",hasText), ("range",validRange)] value
recordedRefusal _ = False

suiteMark :: Check
suiteMark = exactFields [("block_id",hasText), ("offset",suiteOrdinal)]

suiteAddress :: Check
suiteAddress Null = True
suiteAddress (Array [a,b]) = suiteOrdinal a && suiteOrdinal b
suiteAddress _ = False

suitePicture :: Check
suitePicture = exactFields [("anchor",suiteMark), ("size", isRight . size),
  ("placement",oneOfNames ["after-reference","column-foot","next-column","inline-start","inline-end"])]

suiteTable :: Check
suiteTable value@(Object fields) =
  let boolean (Boolean _) = True
      boolean _ = False
      other = lookup "previous" fields /= Just Null
      trailing = lookup "next" fields == Just Null
  in exactFields
      [ ("anchor",suiteMark), ("size",isRight . size)
      , ("rows",orderedOffsets (\a b -> a < b && (a > 0) == other))
      , ("previous",suiteAddress), ("next",suiteAddress)
      , ("caption",if other then (== Boolean False) else boolean)
      , ("header",boolean), ("leading_rule",(== Boolean True))
      , ("trailing_rule",if trailing then (== Boolean True) else boolean) ] value
suiteTable _ = False

recordedLayout :: [Json] -> [Json] -> Maybe ()
recordedLayout spreads rows = do
  (_,_,_,rest) <- foldM spreadPart (1,Null,0,rows) (zip [0..] spreads)
  guard (null rest)
  (_,_,_,margin,ending,parallel,pending) <- foldM recordedRow (Set.empty,Set.empty,Set.empty,Nothing,Nothing,Nothing,Set.empty) rows
  guard (closedPart margin && closedPart ending && closedPart parallel && Set.null pending)
  where
    spreadPart state (i,Object fields) = do
      Array pages <- lookup "pages" fields
      guard (length fields == 2 && lookup "index" fields == Just (Number i) && not (null pages))
      foldM (pagePart i) state pages
    spreadPart _ _ = Nothing
    pagePart i (n,previous,cursor,rest) (Object fields) = do
      side <- lookup "side" fields
      Array cols <- lookup "columns" fields
      let labels = [value | (name,value) <- fields, name `elem` ["running_head","page_number"]]
          coordinate = isRight . integer (-2147483648) 2147483647
          valid = exactFields [("text",hasText),("size",isRight . size),
            ("writing_mode",oneOfNames ["horizontal-tb","vertical-rl"]),("x",coordinate),("y",coordinate)]
      guard ((null labels || not (null cols)) && all valid labels)
      guard (length fields == 3 + length labels && lookup "number" fields == Just (Number n) &&
             i == n `div` 2 && side /= previous && oneOfNames ["left","right"] side)
      (_,at,remaining) <- foldM (columnPart n) (0,cursor,rest) cols
      pure (n+1,side,at,remaining)
    pagePart _ _ _ = Nothing
    columnPart n (lower,cursor,rest) (Object fields) = do
      Number i <- lookup "index" fields
      Array [Number a, Number b] <- lookup "lines" fields
      guard (length fields == 2 && lower <= i && a == cursor && a < b)
      let (group,remaining) = genericSplitAt (b-a) rest
          belongs (Object row) = lookup "page" row == Just (Number n) && lookup "column" row == Just (Number i)
          belongs _ = False
      guard (toInteger (length group) == b-a && all belongs group)
      pure (i+1,b,remaining)
    columnPart _ _ _ = Nothing

type SuiteMark = (String,Integer)
type SuitePart = (String,SuiteMark,Integer,Json,Json,Bool)
type SuiteNotes = (Set.Set SuiteMark,Set.Set String,Set.Set String,Maybe SuitePart,Maybe SuitePart,
                   Maybe SuitePart,Set.Set (Integer,SuiteMark))

closedPart :: Maybe SuitePart -> Bool
closedPart = maybe True (\(_,_,_,_,later,_) -> later == Null)

recordedRow :: SuiteNotes -> Json -> Maybe SuiteNotes
recordedRow state@(marks,body,ids,margin,ending,parallel,pending) (Object row) = do
  StringValue key <- lookup "block_id" row
  page@(Number leaf) <- lookup "page" row
  col <- lookup "column" row
  Number top <- lookup "y" row
  guard (not (null key) && isRight (nonNegative (Number top)) && maybe False (isRight . nonNegative) (lookup "x" row))
  let at = Array [page,col]
  case (lookup "illustration" row, lookup "table" row) of
    (Just plate,_) -> guard (length row == 6 && suitePicture plate) >> pure state
    (_,Just table) -> guard (length row == 6 && suiteTable table) >> pure state
    _ -> do
      field@(Object line) <- lookup "line" row
      let end = isJust (lookup "endnote" row)
          side = isJust (lookup "sidenote" row)
          band = isJust (lookup "parallel_note" row)
          note = lookup (if band then "parallel_note" else if end then "endnote" else if side then "sidenote" else "footnote") row
          prior = if band then parallel else if end then ending else margin
          bodyOpen = maybe True (\(_,_,_,here,_,_) -> here /= at) margin
          measure = lookup "measure" row
          interlinear = lookup "interlinear_before" row
      guard (band || maybe True (\(_,_,_,here,_,_) -> here /= at) parallel)
      guard (suiteLine field && maybe True (isRight . positive) measure &&
             maybe True (isRight . positive) interlinear &&
             length row == 6 + fromEnum (isJust note) + fromEnum (isJust measure) +
                           fromEnum (isJust interlinear))
      case note of
        Nothing -> do
          guard (Set.notMember key ids && bodyOpen && closedPart ending)
          Array clusters <- lookup "clusters" line
          let starts = [(key,a) | Object cell <- clusters, Just (Array [Number a,_]) <- [lookup "range" cell]]
          pure (Set.union marks (Set.fromList starts),Set.insert key body,ids,margin,Nothing,parallel,
                Set.difference pending (Set.fromList (map (\source -> (leaf,source)) starts)))
        Just (Object fields) -> do
          Array [Number a,Number b] <- lookup "range" line
          mark@(Object anchor) <- lookup "anchor" fields
          StringValue target <- lookup "block_id" anchor
          Number byte <- lookup "offset" anchor
          before <- lookup "previous" fields
          later <- lookup "next" fields
          let link = (target,byte)
              first = maybe True (\(_,_,_,here,_,_) -> here /= at) prior
          guard (suiteMark mark && suiteAddress before && suiteAddress later)
          if band then guard (length fields == 3 && isJust measure && maybe False (isRight . positive) (lookup "block_extent" line))
          else if end then guard (length fields == 3 && bodyOpen && isJust measure)
          else do
            guard (maybe True (\(_,_,_,_,_,wasSide) -> wasSide == side) margin)
            rule <- lookup "rule" fields
            Number x <- lookup "x" row
            Number extent <- lookup "block_extent" line
            guard (not side || (extent > 0 && x + extent <= 2147483647))
            let ruleCheck = if side then recordedSideRule (x+extent) else recordedRule top
            guard (length fields == 4 && (if first then ruleCheck rule else rule == Null))
          case prior of
            Just (old,ref,stop,here,after,_) | old == key ->
              guard (ref == link && stop == a && after == (if first then at else Null) &&
                     before == (if first then here else Null))
            _ -> guard (closedPart prior && a == 0 && before == Null &&
                        Set.notMember key body && Set.notMember key ids && (Set.member link marks || band && leaf `mod` 2 == 0))
          let piece = Just (key,link,b,at,later,side)
              fresh = maybe True (\(old,_,_,_,_,_) -> old /= key) prior
              waiting = if band && fresh && Set.notMember link marks then Set.insert (leaf + 1,link) pending else pending
          pure (marks,body,Set.insert key ids,if end || band then margin else piece,if end then piece else ending,
                if band then piece else parallel,waiting)
        _ -> Nothing
recordedRow _ _ = Nothing

recordedSideRule :: Integer -> Check
recordedSideRule edge value@(Object fields) =
  case (lookup "x" fields,lookup "thickness" fields) of
    (Just (Number x),Just (Number width)) ->
      x >= edge && x+width <= 2147483647 && exactFields
        [("x",isRight . nonNegative),("y",isRight . nonNegative),
         ("length",isRight . positive),("thickness",isRight . positive)] value
    _ -> False
recordedSideRule _ _ = False

recordedRule :: Integer -> Check
recordedRule top value@(Object fields) =
  case (lookup "y" fields, lookup "thickness" fields) of
    (Just (Number y),Just (Number depth)) ->
      y + depth <= top && exactFields [("x",isRight . nonNegative),("y",isRight . nonNegative),
        ("length",isRight . positive),("thickness",isRight . positive)] value
    _ -> False
recordedRule _ _ = False

limitOffsets :: Check
limitOffsets = orderedOffsets (\first _ -> first == 0)

suiteResponse :: Check
suiteResponse value =
  exactFields [("lines",everyItem suiteLine),("diagnostics",everyItem suiteDiagnostic)] value ||
  exactFields [("refusal",exactFields
    [ ("code",oneOfNames ["input.break-inside-construct"]), ("range",orderedOffsets (<=)) ])] value ||
  exactFields [("refusal",exactFields
    [ ("code",oneOfNames ["compose.construct-limit","compose.tab-stop-limit"]), ("range",limitOffsets) ])] value

paragraphRequest :: Json -> Either String Request
paragraphRequest = paragraphAt id

paragraphAt :: (String -> String) -> Json -> Either String Request
paragraphAt describe body = do
  request <- requestValue False describe body
  validateRequest request
  pure request

respondWith :: (Request -> Either EngineError Response) -> Int -> String -> Either String String
respondWith compose line input = do
  (version, identifier, body) <- decodeEnvelope line input
  if version == "jlreq.conformance/2" then
    encodeEnvelope version identifier <$> documentResponse compose line body
  else do
    request <- paragraphAt (\reason -> "line " ++ show line ++ ": " ++ reason) body
    case compose request of
      Left (EngineError message) -> Left (Text.unpack message)
      Right response -> Right (encodeResponse identifier response)

gridSpan :: Unit -> Unit -> Unit -> Either String Unit
gridSpan cell countCells gap = do
  let extent = countCells * cell + (countCells - 1) * gap
  ensure (extent <= 2147483647) "page dimension exceeds i32"
  pure extent

documentField :: String -> Either String a -> Either String a
documentField reason = either (const (Left reason)) Right

documentResponse :: (Request -> Either EngineError Response) -> Int -> Json -> Either String Json
documentResponse compose line input = do
  let explain reason = "line " ++ show line ++ ": " ++ reason
      field reason = documentField (explain reason)
  document <- field "unexpected document field" $
    object ["page","line_extent","writing_mode","blocks","notes","illustrations","tables"] input
  mode <- field "writing_mode must be a string" (required "writing_mode" stringValue document)
  ensure (mode `elem` ["horizontal-tb", "vertical-rl"]) (explain "invalid writing_mode")
  (measure, grid, plan) <- case (lookup "page" document, lookup "line_extent" document) of
    (Just _, Nothing) -> either (Left . explain) Right (pageGeometry document mode)
    (Nothing, Just extent) -> do
      width <- field "invalid line_extent" (positive extent)
      pure (width, Null, Nothing)
    _ -> Left (explain "expected a page grid or a line extent")
  let items key = field ("invalid " ++ key) (defaulted key [] (array Right) document)
  blocks <- field "invalid blocks" (required "blocks" (array Right) document)
  paragraphs <- traverse (measuredBlock explain mode measure) blocks
  noteValues <- items "notes"
  footnotes <- traverse (readFootnote explain measure plan) noteValues
  pictures <- items "illustrations"
  ensure (null pictures || isJust plan) (explain "an illustration requires a page")
  figures <- traverse (field "invalid illustration" . readPicture) pictures
  tableValues <- items "tables"
  ensure (null tableValues || isJust plan) (explain "a table requires a page")
  tables <- traverse (field "invalid table" . readTable) tableValues
  ensure (isJust plan || all (\(_, heading, _) -> asTitle heading == Nothing) paragraphs)
    (explain "a block heading needs a page grid")
  ensure (isJust plan || all (\(_,role,_) -> not (isEndnote role)) paragraphs) (explain "an endnote needs a page grid")
  let ids = [key | (key,_,_) <- paragraphs] ++ map noteKey footnotes ++ map plateId figures ++ map tableId tables
  ensure (length ids == Set.size (Set.fromList ids)) "duplicate block identifier"
  marks <- bodyMarks paragraphs
  ensure (all (\p -> Set.member (plateTarget p,plateOffset p) marks) figures) "an illustration must reference the start of a body cluster"
  ensure (all (\t -> Set.member (tableTarget t,tableByte t) marks) tables) "a table must reference the start of a body cluster"
  let checkMark n = ensure (Set.member (noteTarget n,noteByte n) marks)
        (if noteParallel n then "a parallel note must reference the start of a body cluster"
         else if mode == "vertical-rl" then "a sidenote must reference the start of a body cluster"
         else "a footnote must reference the start of a body cluster")
  mapM_ checkMark footnotes
  mapM_ (\(_,_,request) -> validateRequest request) paragraphs
  mapM_ (validateRequest . noteRequest) footnotes
  result <- case plan of
    Just settings | not (null paragraphs) ->
      paginatedResponse compose settings grid paragraphs figures footnotes tables
    _ -> continuous grid [] [] paragraphs
  pure (labelDocument plan result)
  where
    continuous grid rows notes [] =
      Right (Object [("grid",grid),("lines",Array (reverse rows)),("spreads",Array []),("diagnostics",Array (reverse notes))])
    continuous grid rows notes ((key,_,request):rest) = case compose request of
      Left (EngineError message) -> Left (Text.unpack message)
      Right (Refusal r) -> Right (Object [("refusal",Object [("block_id",StringValue key),
                            ("code",StringValue "input.break-inside-construct"),("range",rangeJson r)])])
      Right (Layout ls ds) ->
        let placed = [Object [("block_id",StringValue key),("line",lineJson one)] | one <- ls]
            reported = [Object [("block_id",StringValue key),("diagnostic",diagnosticJson one)] | one <- ds]
        in continuous grid (reverse placed ++ rows) (reverse reported ++ notes) rest

data HeadingStart = Automatic | NewColumn | NewPage | Recto | Verso deriving Eq
data Heading = Heading Integer Bool HeadingStart (Maybe ColumnSpan) | Shared InlineTitle deriving Eq
data ColumnSpan = ColumnSpan Integer (Maybe Integer) deriving Eq

data PageRole = BodyText | PageTitle Heading | Endnote EndFormat deriving Eq
data EndFormat = EndFormat String Int (Maybe Unit) Unit (Maybe Unit) deriving Eq

asTitle :: PageRole -> Maybe Heading
asTitle (PageTitle title) = Just title
asTitle _ = Nothing

isEndnote :: PageRole -> Bool
isEndnote (Endnote _) = True
isEndnote _ = False

endnoteFields :: [String]
endnoteFields = ["anchor","first_line_characters","continuation_indent","line_gap"]

readEndnote :: Json -> Either String PageRole
readEndnote input = do
  fields <- object (["id","kind","text"] ++ endnoteFields) input
  mark <- required "anchor" (object ["block_id","offset"]) fields
  target <- required "block_id" stringValue mark
  ensure (not (null target)) "Empty endnote anchor."
  at <- required "offset" offset mark
  first <- optional "first_line_characters" positive fields
  indent <- defaulted "continuation_indent" 2 positive fields
  ensure (indent <= 2) "Invalid endnote indent."
  gap <- optional "line_gap" nonNegative fields
  pure (Endnote (EndFormat target at first indent gap))

bodyMarks :: [(String, PageRole, Request)] -> Either String (Set.Set (String,Int))
bodyMarks = foldM visit Set.empty
  where
    visit marks (key, BodyText, req) =
      Right (foldr Set.insert marks [(key,rangeStart (clusterRange c)) | c <- shapedClusters (requestText req)])
    visit marks (_, Endnote (EndFormat key at _ _ _), _) = do
      ensure (Set.member (key,at) marks) "an endnote must reference the start of an earlier body cluster"
      pure marks
    visit marks (_, PageTitle _, _) = Right marks

spanning :: Maybe Heading -> Maybe ColumnSpan
spanning (Just (Heading _ _ _ width)) = width
spanning _ = Nothing

spanMeasure :: PageGrid -> ColumnSpan -> Unit
spanMeasure grid (ColumnSpan columnCount _) = pageMeasure grid + (columnCount-1) * columnStep grid

fitsColumns :: PageGrid -> Maybe Heading -> Bool
fitsColumns grid title = case spanning title of
  Just (ColumnSpan width start) -> fromMaybe 0 start + width <= pageColumns grid
  Nothing -> True

data InlineTitle = InlineTitle Bool (Maybe Unit) (Maybe (Unit,Unit)) Bool deriving Eq

sharesLine :: Maybe Heading -> Bool
sharesLine (Just (Shared _)) = True
sharesLine _ = False

readInlineTitle :: Bool -> Json -> Either String Heading
readInlineTitle cut input = do
  fields <- object (["kind","id","text","gap"] ++ if cut then ["spacing","compact_foot"] else []) input
  gap <- optional "gap" nonNegative fields
  spacing <- optional "spacing" readSpacing fields
  compact <- defaulted "compact_foot" False flag fields
  pure (Shared (InlineTitle cut gap spacing compact))
  where
    flag (Boolean b) = Right b
    flag _ = Left "expected a Boolean"
    readSpacing value = do
      parts <- object ["indent","line_gap"] value
      (,) <$> required "indent" nonNegative parts <*> required "line_gap" nonNegative parts

titleRanges :: InlineTitle -> Request -> [(Int,Int)]
titleRanges (InlineTitle cut _ _ _) req =
  let glyphs = shapedClusters (requestText req)
      characters = length glyphs
      rows | not cut || characters <= 6 = 1
           | characters <= 20 = 2
           | otherwise = 3
      stride = (characters+rows-1) `div` rows
      divide [] = []
      divide (one:rest) =
        let (same,next) = splitAt (stride-1) rest
            end = foldl (\_ item -> rangeEnd (clusterRange item)) (rangeEnd (clusterRange one)) same
        in (rangeStart (clusterRange one),end) : divide next
  in divide glyphs

titleFrame :: PageGrid -> Integer -> InlineTitle -> Request -> (Integer,Unit,Unit)
titleFrame grid slot title@(InlineTitle cut _ spacing compact) req =
  let rows = length (titleRanges title req)
      slots | not cut = 1
            | rows == 1 || (compact && rows == 2 && columnLines grid-slot == 2) = 2
            | otherwise = 3
      em = sizeBlock (shapedSize (requestText req))
      (inset,gap) = fromMaybe ((pageEm grid+1) `div` 2,(em+3) `div` 4) spacing
  in if cut then (slots,inset,gap) else (1,0,0)

headingStart :: PageGrid -> Integer -> HeadingStart -> Integer
headingStart grid start boundary =
  let capacity = columnLines grid
      perPage = capacity * pageColumns grid
      align step = (start + step - 1) `div` step * step
      first = align perPage
      recto = even (first `div` perPage)
  in case boundary of
    Automatic -> start
    NewColumn -> align capacity
    NewPage -> first
    Recto -> if recto then first else first + perPage
    Verso -> if recto then first + perPage else first

measuredBlock :: (String -> String) -> String -> Unit -> Json -> Either String (String, PageRole, Request)
measuredBlock explain mode measure input = do
  let field name = documentField (explain name)
  let end = case input of
        Object fields -> lookup "kind" fields == Just (StringValue "endnote")
        _ -> False
  block <- if end then field "invalid endnote" (object (["kind","id","text"] ++ endnoteFields) input)
           else field "invalid block" $ object ["kind","id","text","line_span","column_span","first_column","even_page_end","break_before","gap","spacing","compact_foot"] input
  kind <- field "invalid block" (required "kind" stringValue block)
  heading <- field (if end then "invalid endnote" else "invalid block") $ case kind of
    "endnote" -> readEndnote input
    "paragraph" -> BodyText <$ object ["kind", "id", "text"] input
    "run-in-heading" -> PageTitle <$> readInlineTitle False input
    "cut-in-heading" -> PageTitle <$> readInlineTitle True input
    "heading" -> do
      _ <- object ["kind","id","text","line_span","column_span","first_column","even_page_end","break_before"] input
      slots <- required "line_span" positive block
      moveEven <- defaulted "even_page_end" False (enum [("keep",False),("move",True)]) block
      boundary <- defaulted "break_before" Automatic (enum [("auto",Automatic),("column",NewColumn),("page",NewPage),("recto",Recto),("verso",Verso)]) block
      width <- optional "column_span" positive block
      start <- optional "first_column" nonNegative block
      ensure (maybe (not (isJust start)) (>= 2) width) "Invalid column span."
      pure (PageTitle (Heading slots moveEven boundary (fmap (\n -> ColumnSpan n start) width)))
    _ -> Left "Unknown block kind."
  key <- field "invalid block id" (required "id" stringValue block)
  ensure (not (null key)) (explain "invalid block id")
  fields <- field "invalid block text" (required "text" textFields block)
  request <- requestValue True explain (Object (("writing_mode", StringValue mode) : ("line_extent", Number measure) : fields))
  ensure (not (isEndnote heading) || Spacing.sourceEnd request > 0) (explain "invalid endnote")
  let prepared = if sharesLine (asTitle heading) && requestAlignment request == Justify then request { requestAlignment = Start } else request
  pure (key, heading, prepared)
  where
    textFields (Object fields) = do
      ensure (all ((`notElem` ["line_extent", "writing_mode"]) . fst) fields) "Conflicting document settings."
      pure fields
    textFields _ = Left "Invalid block text."

data LabelEdge = TopOuter | TopCenter | BottomOuter | BottomCenter | ForeEdge deriving Eq

data PageCopy = PageCopy
  { oddTitle :: Maybe (String,Size), evenTitle :: Maybe (String,Size), numeralSize :: Maybe Size
  , headEdge :: LabelEdge, numberEdge :: LabelEdge, marginGap :: Maybe Unit
  , insetLabels :: Maybe Bool, narrowPair :: Bool, allowAdjacent :: Bool
  , hiddenHeads :: Set.Set Integer, hiddenNumbers :: Set.Set Integer, centeredNumbers :: Set.Set Integer }

readPageCopy :: Json -> Either String PageCopy
readPageCopy value = do
  fields <- object ["odd_head","even_head","page_number","head_position","number_position","gap","inset","pair_spacing","number_clearance",
                    "omit_heads_on","omit_numbers_on","bottom_center_numbers_on"] value
  recto <- optional "odd_head" title fields
  verso <- optional "even_head" title fields
  folio <- optional "page_number" size fields
  ensure (isJust recto || (not (isJust verso) && isJust folio)) "missing running head"
  PageCopy recto verso folio <$> defaulted "head_position" TopOuter edge fields
    <*> defaulted "number_position" BottomOuter edge fields <*> optional "gap" nonNegative fields
    <*> optional "inset" flag fields <*> defaulted "pair_spacing" False spacing fields
    <*> defaulted "number_clearance" False (enum [("adjacent",False),("overlap",True)]) fields
    <*> defaulted "omit_heads_on" Set.empty leaves fields
    <*> defaulted "omit_numbers_on" Set.empty leaves fields
    <*> defaulted "bottom_center_numbers_on" Set.empty leaves fields
  where
    leaves item = do
      physical <- array positive item
      let chosen = Set.fromList physical
      ensure (Set.size chosen == length physical) "repeated page number"
      pure chosen
    edge = enum [("top-outer",TopOuter),("top-center",TopCenter),("bottom-outer",BottomOuter),
                 ("bottom-center",BottomCenter),("fore-edge",ForeEdge)]
    spacing = enum [("double",False),("one-and-half",True)]
    flag (Boolean enabled) = Right enabled
    flag _ = Left "invalid inset"
    title item = do
      fields <- object ["text","size"] item
      text <- required "text" stringValue fields
      ensure (not (null text)) "empty running head"
      extent <- required "size" size fields
      pure (text,extent)

printLabels :: PageGrid -> PageCopy -> Integer -> Maybe [(String,Json)]
printLabels grid copy number = do
  let vertical = verticalPage grid
      em = pageEm grid
      spanI = physicalSpan grid
      spanB = (columnLines grid - 1) * lineStep grid + em
      (width,height) = if vertical then (spanB,spanI) else (spanI,spanB)
      left = odd number == vertical
      inset = if fromMaybe vertical (insetLabels copy) then em else 0
      start = headEdge copy
      end = numberEdge copy
      top p = p == TopCenter || p == TopOuter
      center p = p == TopCenter || p == BottomCenter
      title = if odd number then oddTitle copy else evenTitle copy
      folio = numeralSize copy
      fore = (isJust title && start == ForeEdge) || (isJust folio && end == ForeEdge)
      empty = not (isJust title || isJust folio)
      lineGap = lineStep grid - em
      gap = fromMaybe (if fore then lineGap else if vertical then em else em + (em+1) `div` 2) (marginGap copy)
      align p w = if center p then (width-w) `div` 2 else inset
      separation = case (title,folio) of
        (Just (_,Size w h),Just (Size m _))
          | fore -> guard (w+m+9*em <= height) >> pure 0
          | top start == top end -> case (center start,center end) of
              (True,True) -> Nothing
              (True,False) -> guard (inset + m <= align start w) >> pure 0
              (False,True) -> guard (inset + w <= align end m) >> pure 0
              (False,False) -> pure (m + h + if narrowPair copy then (h+1) `div` 2 else h)
        _ -> pure 0
      box isHead p extra (text,extent@(Size w h)) = do
        let margin = if fore then (if isHead then 4 else 5) * em else align p w + extra
            limit = if fore then height else width
            distance = if (if fore then isHead else left) then margin else limit - margin - w
            across = if (if fore then left else top p) then -gap-h else (if fore then width else height)+gap
            (x,y) = if fore then (across,distance) else (distance,across)
        guard ((p == ForeEdge) == fore && margin >= 0 && margin + w <= limit)
        guard (across >= -2147483648 && across+h <= 2147483647 && gap <= 2147483647)
        pure (Object [("text",StringValue text),("size",sizeJson extent),
          ("writing_mode",StringValue (if fore then "vertical-rl" else "horizontal-tb")),("x",Number x),("y",Number y)])
  guard (empty || if fore then vertical && gap >= lineGap else gap > em || (vertical && gap == em))
  shift <- separation
  heading <- traverse (box True start shift) title
  numeral <- traverse (\extent -> box False end 0 (show number,extent)) folio
  pure [(name,run) | (name,Just run) <- [("running_head",heading),("page_number",numeral)]]

type MarginBox = (Integer,Integer,Integer,Integer)

marginBoxes :: PageGrid -> [Json] -> Map.Map Integer [MarginBox]
marginBoxes grid rows = Map.fromListWith (++)
  [ (number, [(x,y,w,h)])
  | Object row <- rows, Just (Number number) <- [lookup "page" row]
  , Just (Number x) <- [lookup "x" row], Just (Number y) <- [lookup "y" row]
  , kind <- ["illustration","table"], Just (Object item) <- [lookup kind row]
  , Just (Object extent) <- [lookup "size" item]
  , Just (Number i) <- [lookup "inline" extent], Just (Number b) <- [lookup "block" extent]
  , let (w,h) = if verticalPage grid then (b,i) else (i,b) ]

visibleCopy :: PageGrid -> Integer -> PageCopy -> [MarginBox] -> Maybe PageCopy
visibleCopy grid number copy objects@(_:_) | not (allowAdjacent copy), Just (Size len _) <- numeralSize copy = do
  only <- printLabels grid (copy { oddTitle = Nothing, evenTitle = Nothing }) number
  Object box <- lookup "page_number" only
  Number px <- lookup "x" box
  Number py <- lookup "y" box
  let fore = numberEdge copy == ForeEdge
      em = pageEm grid
      long = physicalSpan grid
      short = (columnLines grid - 1) * lineStep grid + em
      (start,across) = if fore then (py,px) else (px,py)
      edge | across < 0 = 0
           | fore == verticalPage grid = short - 1
           | otherwise = long - 1
      touches (x,y,w,h) =
        let (u,v,a,b) = if fore then (y,x,h,w) else (x,y,w,h)
        in v <= edge && edge < v+b && max u start < min (u+a) (start+len)
  pure (if any touches objects then copy { numeralSize = Nothing } else copy)
visibleCopy _ _ copy _ = Just copy

labelDocument :: Maybe PageGrid -> Json -> Json
labelDocument (Just grid) result@(Object fields)
  | Just copy <- pageCopy grid, Just (Array rows) <- lookup "lines" fields =
      let objects = marginBoxes grid rows
          displayed n = do
            let headOn x = if Set.member n (hiddenHeads copy) then Nothing else x
                settings = copy
                  { oddTitle = headOn (oddTitle copy), evenTitle = headOn (evenTitle copy)
                  , numeralSize = if Set.member n (hiddenNumbers copy) then Nothing else numeralSize copy
                  , numberEdge = if Set.member n (centeredNumbers copy) then BottomCenter else numberEdge copy }
            chosen <- visibleCopy grid n settings (Map.findWithDefault [] n objects)
            printLabels grid chosen n
          leaf item@(Object page)
            | Just (Number number) <- lookup "number" page, Just (Array (_:_)) <- lookup "columns" page =
              maybe (Left number) (Right . Object . (++ page)) (displayed number)
            | otherwise = Right item
          leaf item = Right item
          spread (Object pairs) = Object <$> traverse (edit "pages" leaf) pairs
          spread item = Right item
          edit key f (name,Array items) | key == name = (,) name . Array <$> traverse f items
          edit _ _ pair = Right pair
      in case traverse (edit "spreads" spread) fields of
           Right updated -> Object updated
           Left n -> case [key | Object row <- rows, lookup "page" row == Just (Number n), Just key <- [lookup "block_id" row]] of
             key:_ -> Object [("refusal",Object [("block_id",key),("code",StringValue "layout.label-does-not-fit"),
                                        ("range",Array [Number 0,Number 0])])]
             [] -> result
labelDocument _ result = result

data ParallelArea = ParallelArea String Unit Unit Unit Unit Unit Bool

parallelWidth :: ParallelArea -> Unit
parallelWidth (ParallelArea _ _ measure _ _ clearance _) = measure + clearance

readParallelArea :: Bool -> Unit -> Unit -> Json -> Either String ParallelArea
readParallelArea vertical em across item = do
  fields <- object ["edge","em","characters_per_line","line_gap","note_gap","clearance","adjustment"] item
  side <- required "edge" stringValue fields
  ensure (if vertical then side == "head" || side == "foot" else side == "right" || side == "fore-edge") "parallel edge"
  cell <- required "em" positive fields
  chars <- required "characters_per_line" positive fields
  lineGap <- defaulted "line_gap" ((cell + 1) `div` 2) nonNegative fields
  noteGap <- defaulted "note_gap" lineGap nonNegative fields
  clearance <- defaulted "clearance" (em + em) nonNegative fields
  setting <- defaulted "adjustment" "page" stringValue fields
  ensure (setting == "page" || (vertical && setting == "spread")) "parallel adjustment"
  ensure (cell < em && across + cell * chars + clearance <= 2147483647) "parallel size"
  pure (ParallelArea side cell (cell * chars) lineGap noteGap clearance (setting == "spread"))

bodyColumn :: PageGrid -> Integer -> Integer -> Unit
bodyColumn grid page column =
  let before = case noteArea grid of
        Just area@(ParallelArea edge _ _ _ _ _ _)
          | edge == "head" || (edge == "fore-edge" && odd page) -> parallelWidth area
        _ -> 0
  in before + column * columnStep grid

physicalSpan :: PageGrid -> Unit
physicalSpan grid = (pageColumns grid - 1) * columnStep grid + pageMeasure grid + maybe 0 parallelWidth (noteArea grid)

data PageGrid = PageGrid
  { verticalPage :: Bool, pageColumns :: Integer, columnLines :: Integer
  , columnStep :: Unit, lineStep :: Unit, pageEm :: Unit, pageMeasure :: Unit
  , orphanLines :: Int, widowLines :: Int, pageCopy :: Maybe PageCopy, noteArea :: Maybe ParallelArea }

type PlacedRow = (Integer, Json)

headingFirst :: PageGrid -> Integer -> Heading -> Maybe Integer
headingFirst _ start (Shared _) = pure start
headingFirst _ start (Heading _ _ _ (Just _)) = pure start
headingFirst grid start (Heading slots moveEven boundary Nothing) = do
  let cap = columnLines grid
      fits i = let (col, slot) = i `divMod` cap
                   keep = verticalPage grid && pageColumns grid == 1 && odd col && not moveEven
               in slot + slots < cap || (slot + slots == cap && keep)
      initial = headingStart grid start boundary
      first = if fits initial || boundary /= Automatic then initial else initial + cap - initial `mod` cap
  guard (fits first)
  pure first

pageFields :: String -> Request -> Line -> [(String,Json)]
pageFields key req one = [("block_id", StringValue key), ("line", lineJson one)] ++
  [("interlinear_before",Number before) | before > 0]
  where before = Core.interlinearBefore req (lineAttachments one)

reservedDepth :: Request -> Line -> Unit
reservedDepth req one = Core.bodyDepth req (lineBlockExtent one) (lineAttachments one)

placeHeading :: PageGrid -> Integer -> String -> Heading -> Request -> [Line] -> Maybe [PlacedRow]
placeHeading grid start key title req ls = do
  first <- headingFirst grid start title
  let fields one = pageFields key req one ++
                   [("measure",Number (spanMeasure grid width)) | Just width <- [spanning (Just title)]]
      step = lineStep grid
      cap = columnLines grid
      cols = pageColumns grid
      leading = step - pageEm grid
      (slots,inset,gap) = case title of
        Heading reserved _ _ _ -> (reserved,0,leading)
        Shared details -> titleFrame grid (first `mod` cap) details req
      position at depth one =
        let (page, column) = (first `div` cap) `divMod` cols
            inline = bodyColumn grid page column + inset
            (x, y) = if verticalPage grid then (cap * step - leading - at - depth, inline) else (inline, at)
            values = [("page", Number (page + 1)), ("column", Number column), ("x", Number x), ("y", Number y)]
        in (first `div` cap, Object (values ++ fields one))
      sizes = map (reservedDepth req) ls
      spare = slots * step - leading + gap - sum (map (+ gap) sizes)
      begin = first `mod` cap * step + spare `div` 2
      offsets = scanl (+) begin (map (+ gap) sizes)
  guard (not (null ls) && all (>0) sizes && spare >= 0)
  pure (zipWith3 position offsets sizes ls)

data Dividable = Dividable
  { tableId :: String, tableTarget :: String, tableByte :: Int, tableWidth :: Unit
  , tableCaption :: Unit, tableHeader :: Unit, tableRows :: [Unit], tableGap :: Maybe Unit
  , everyHeader :: Bool, bothRules :: Bool }

readTable :: Json -> Either String Dividable
readTable value = do
  fields <- object ["id","anchor","inline","caption","header","rows","gap","repeat_header","split_rule"] value
  key <- required "id" stringValue fields
  ensure (not (null key)) "table id must be non-empty"
  mark <- required "anchor" (object ["block_id","offset"]) fields
  target <- required "block_id" stringValue mark
  ensure (not (null target)) "Missing target."
  index <- required "offset" offset mark
  width <- required "inline" positive fields
  caption <- defaulted "caption" [] (array positive) fields
  header <- defaulted "header" [] (array positive) fields
  rows <- required "rows" (array positive) fields
  ensure (not (null rows)) "a table needs a data row"
  gap <- optional "gap" nonNegative fields
  every <- defaulted "repeat_header" False (enum [("page",False),("every",True)]) fields
  both <- defaulted "split_rule" False (enum [("continuation",False),("both",True)]) fields
  pure (Dividable key target index width (sum caption) (sum header) rows gap every both)


data Picture = Picture
  { plateId :: String, plateTarget :: String, plateOffset :: Int, plateSize :: Size
  , insideWeight :: Integer, outsideWeight :: Integer
  , wrapSpec :: Maybe (String, Maybe Unit, Integer) }

readPicture :: Json -> Either String Picture
readPicture value = do
  fields <- object ["id","anchor","size","weight","wrap"] value
  key <- required "id" stringValue fields
  ensure (not (null key)) "illustration id must be non-empty"
  mark <- required "anchor" (object ["block_id","offset"]) fields
  target <- required "block_id" stringValue mark
  ensure (not (null target)) "Missing target."
  index <- required "offset" offset mark
  dimensions <- required "size" size fields
  weights <- defaulted "weight" [2,1] (array positive) fields
  wrap <- optional "wrap" (\body -> do
    opts <- object ["side","gap","minimum_cells"] body
    side <- required "side" stringValue opts
    ensure (side `elem` ["inline-start","inline-end"]) "invalid illustration side"
    spacing <- optional "gap" nonNegative opts
    cells <- defaulted "minimum_cells" 9 positive opts
    pure (side,spacing,cells)) fields
  case weights of
    [a,b] -> pure (Picture key target index dimensions a b wrap)
    _ -> Left "expected two illustration weights"

type Strip = (Integer,Integer,Maybe (Unit,Unit),Bool)
type PageState = (Integer,Integer,Int,[Strip],[Int],Unit,Bool,Maybe Unit,Bool)
data PageCut = PageCut Int Int Integer Integer Unit Unit [(Picture,Integer)] [(Integer,Row)] [PlacedRow]
type PathCost = (Unit,Unit,Unit)
type PagePath = (PathCost,[(Int,PageCut)])

lineStrip :: PageGrid -> [Picture] -> PageState -> (Int,Int,Unit) -> Maybe (PageState,PageCut)
lineStrip grid pictures (column,slot,totalLines,active,thresholds,_,keep,room,_) (first,after,depth) = do
  let width = pageMeasure grid
      step = lineStep grid
      cell = pageEm grid
      slots height = (height + step - cell + step - 1) `div` step
      capacity = columnLines grid
      reserve (edge,open,added) item =
        let Size breadth height = plateSize item
            stop = edge + slots height
            interval = do
              (side,spacing,least) <- wrapSpec item
              let measure = ((width - breadth - fromMaybe cell spacing) `div` cell)*cell
              if measure < least*cell || measure*4 <= width then Nothing
                else Just (if side == "inline-start" then (width-measure,width) else (0,measure))
        in (stop,open ++ [(edge,stop,interval,False)],added ++ [(item,edge)])
      firstFree = maximum (slot:[end | (_,end,_,_) <- active])
      released = [item | item <- pictures, first <= plateOffset item, plateOffset item < after]
      (bottom,bands,new) = foldl reserve (firstFree,active,[]) released
      seek at =
        let stop = at + slots depth
            fit edges [] = Right edges
            fit edges@(left,right) ((a,b,limits,_):rest)
              | b <= at || stop <= a = fit edges rest
              | Just (lo,hi) <- limits, max left lo < min right hi = fit (max left lo,min right hi) rest
              | otherwise = Left b
        in if stop > capacity || (keep && not (null active) && at /= slot) then Nothing else case fit (0,width) bands of
          Left b -> seek b
          Right (lo,hi) -> Just ((column,stop,totalLines+1,filter (\(_,b,_,_) -> stop < b) bands,filter (> totalLines+1) thresholds,0,any (\(_,b,_,held) -> held && stop < b) bands,room,False),
                                  PageCut first after column at lo (hi-lo) new [] [])
  if bottom > capacity then Nothing else seek slot

endGap :: PageGrid -> EndFormat -> Unit
endGap grid (EndFormat _ _ _ _ gap) = fromMaybe ((lineStep grid - pageEm grid + 1) `div` 2) gap

endSlots :: PageGrid -> Unit -> Integer
endSlots grid depth = (depth + lineStep grid - pageEm grid + lineStep grid - 1) `div` lineStep grid

endStrip :: PageGrid -> Request -> EndFormat -> PageState -> (Int,Int,Unit) -> Maybe (PageState,PageCut)
endStrip grid req noteFormat@(EndFormat _ _ first indent _) (column,slot,total,bands,limits,prior,_,room,_) (s,e,depth) = do
  let measure = pageMeasure grid
      cell = sizeInline (shapedSize (requestText req))
      target = max 0 (measure - 2*pageEm grid)
      (whole,remainder) = target `divMod` cell
      nearest = if 2*remainder > cell && (whole+1)*cell <= measure then whole+1 else max 1 whole
      start = fromMaybe nearest first * cell
      width = if total == 0 then start else start - indent*cell
      used = maximum (slot:[edge | (_,edge,_,_) <- bands])
      at = if prior == 0 then used else slot - endSlots grid prior
      taken = prior + depth + if prior == 0 then 0 else endGap grid noteFormat
      stop = at + endSlots grid taken
  guard (start <= measure && width > 0 && at >= 0 && stop <= columnLines grid && vacancy grid stop room >= 0)
  pure ((column,stop,total+1,[],filter (> total+1) limits,taken,False,room,False),
        PageCut s e column at (measure-width) width [] [] [])

sharedStrip :: PageGrid -> Request -> InlineTitle -> PageState -> (Int,Int,Unit) -> Bool -> Maybe (PageState,PageCut)
sharedStrip grid req title@(InlineTitle cut clearance _ _) (column,slot,total,bands,limits,prior,_,room,_) (s,e,depth) final = do
  let ranges = titleRanges title req
      at = maximum (slot:[end | (_,end,_,_) <- bands])
      (slots,inset,gap) = titleFrame grid at title req
      cell = pageEm grid
      stop = at + slots
      taken = prior + depth + if total == 0 then 0 else gap
      atoms = normalize req
      extent bounds = let (_,ls,_) = Core.renderAt req atoms (0,[],[]) bounds
                      in maximum (0:[lineInlineOrigin one + lineInlineExtent one | one <- ls])
      needed = inset + maximum (0:map extent ranges) + fromMaybe cell clearance
      occupied = if cut then ((needed+cell-1) `div` cell)*cell else needed
      open = [(at,stop,Just (occupied,pageMeasure grid),True) | final]
  guard ((s,e) `elem` ranges && stop <= columnLines grid)
  guard (taken <= (slots-1)*lineStep grid + cell && vacancy grid stop room >= 0)
  guard (occupied < pageMeasure grid)
  pure ((column,at,total+1,open,filter (> total+1) limits,if final then 0 else taken,final,room,False),
        PageCut s e column at 0 (pageMeasure grid) [] [] [])

titleStrip :: PageGrid -> Columns -> Request -> Heading -> PageState -> (Int,Int,Unit) -> Bool -> Maybe (PageState,PageCut)
titleStrip grid _ req (Shared details) state spanInfo final = sharedStrip grid req details state spanInfo final
titleStrip grid columns _ title@(Heading slots _ boundary _) (column,slot,total,bands,limits,prior,_,room,_) (s,e,depth) final = do
  let cap = columnLines grid
      used = maximum (slot:[end | (_,end,_,_) <- bands])
      taken = prior + depth + lineStep grid - pageEm grid
  first <- headingFirst grid (column*cap+used) title
  guard (depth > 0 && taken <= slots*lineStep grid)
  let available (col,row)
        | edge <= row = (col,row)
        | boundary == Automatic && edge+slots < cap = (col,edge)
        | otherwise = available (afterReserved columns col edge Nothing,0)
        where edge = spanFloor columns col
      (ordinal,at) = available (first `divMod` cap)
      stop = if final then at+slots else at
      retained = if ordinal == column then room else Nothing
  guard (not (isJust retained) || vacancy grid (at+slots) retained > 0)
  pure ((ordinal,stop,total+1,[],filter (> total+1) limits,if final then 0 else taken,final && stop < cap,retained,False),
        PageCut s e ordinal at 0 (pageMeasure grid) [] [] [])

columnDepth :: PageGrid -> Unit
columnDepth grid = (columnLines grid-1) * lineStep grid + pageEm grid

vacancy :: PageGrid -> Integer -> Maybe Unit -> Unit
vacancy grid used remaining =
  let step = lineStep grid
      empty = fromMaybe (columnDepth grid) remaining
  in if used == 0 then empty else empty - used*step + if isJust remaining then 0 else step - pageEm grid

noteDepth :: Bool -> Line -> Unit
noteDepth leading one = let depth = lineBlockExtent one
                        in depth + (depth+1) `div` 2 + if leading then 2 else 0

releaseNotes :: PageGrid -> Columns -> [(Int,Row)] -> (PageState,PageCut) -> Maybe (PageState,PageCut,Unit)
releaseNotes grid columns marks (state@(base,slot,total,bands,limits,_,keep,room,_),cut@(PageCut s e col at inset width images _ _)) = do
  let used = maximum (slot:[end | (_,end,_,_) <- bands])
      reserve (ordinal,edge,left,price,placed) row@(Row _ line _) =
        let after = fromMaybe (columnDepth grid) left - noteDepth (not (isJust left)) line
            slack = vacancy grid edge left
        in if vacancy grid edge (Just after) >= 0
           then (ordinal,edge,Just after,price,(ordinal,row):placed)
           else let dest = afterReserved columns ordinal edge left
                in reserve (dest,spanFloor columns dest,Nothing,price+(dest-ordinal)*slack*slack,placed) row
      released = [row | (offset',row) <- marks, s <= offset', offset' < e]
  guard (vacancy grid used room >= 0)
  case released of
    [] -> pure (state,cut,0)
    _ -> let (dest,top,space,charge,items) = foldl reserve (base,used,room,0,[]) released
             (next,active) = if dest == base then (slot,bands) else (top,[])
         in pure ((dest,next,total,active,limits,0,keep,space,dest /= base),
                  PageCut s e col at inset width images (reverse items) [],charge)

releaseTables :: PageGrid -> Columns -> [Dividable] -> (PageState,PageCut,Unit) -> Either (Int,String) ((PageState,PageCut,Unit),Map.Map Integer Integer)
releaseTables grid columns tables original@(state,cut,initial) =
  let (column,slot,total,bands,limits,_,_,room,_) = state
      PageCut s e origin row inset width images notes entries = cut
      marked = [table | table <- tables, s <= tableByte table, tableByte table < e]
      cap = columnLines grid
      cols = pageColumns grid
      step = lineStep grid
      gap = step-pageEm grid
      used = maximum (slot:[end | (_,end,_,_) <- bands])
      address n = Array [Number (n `div` cols+1),Number (n `mod` cols)]
      advance (ordinal,at,free,price,placed,closed) =
        let slack = max 0 (vacancy grid at free)
            dest = afterReserved columns ordinal at free
            history = if verticalPage grid then Map.insert ordinal at closed else closed
        in (dest,spanFloor columns dest,Nothing,price+(dest-ordinal)*slack*slack,placed,history)
      link _ [] = []
      link later ((n,build):rest) =
        let previous = maybe Null (address . fst) (listToMaybe rest)
        in (n,build previous later):link (address n) rest
      consume space index (h:hs) | h <= space = consume (space-h) (index+1) hs
      consume space index hs = (index,space,hs)
      insert here (order,item) = maybe (Left (order,tableId item)) Right (fragment here item 0 (tableRows item))
      fragment here@(ordinal,at,free,price,placed,closed) item start rows =
        let (page,col) = ordinal `divMod` cols
            caption = if start == 0 then tableCaption item else 0
            shown = start == 0 || everyHeader item || not (verticalPage grid) || odd page
            header = if shown then tableHeader item else 0
            top = if at == 0 then 0 else at*step-gap+fromMaybe gap (tableGap item)
            edge = maybe (columnDepth grid) (subtract gap) free
            (end,unused,later) = consume (edge-top-caption-header) start rows
            depth = edge-top-unused
            lastPart = null later
            mark = Object [("block_id",StringValue (tableTarget item)),("offset",indexJson (tableByte item))]
            fields previous following = Object [("anchor",mark),("rows",Array [Number start,Number end]),
              ("size",sizeJson (Size (tableWidth item) depth)),("header",Boolean (header > 0)),
              ("caption",Boolean (caption > 0)),("leading_rule",Boolean True),
              ("trailing_rule",Boolean (bothRules item || lastPart)),
              ("previous",if start == 0 then Null else previous),
              ("next",if lastPart then Null else following)]
            inline = bodyColumn grid page col
            (x,y) = if verticalPage grid then (columnDepth grid-top-depth,inline) else (inline,top)
            entry = (ordinal,\previous following -> Object
                     [("page",Number (page+1)),("column",Number col),("x",Number x),("y",Number y),
                      ("block_id",StringValue (tableId item)),("table",fields previous following)])
            next = (ordinal,(top+depth+gap+step-1) `div` step,free,price,entry:placed,closed)
        in if at >= cap || end == start then
             if at == 0 && not (isJust free) then Nothing else fragment (advance here) item start rows
           else if lastPart then Just next else fragment (advance next) item end later
  in if null marked then Right (original,Map.empty) else do
    (dest,after,left,fee,parts,closed) <- foldM insert (column,used,room,initial,[],Map.empty) (zip [0..] marked)
    pure (((dest,after,total,[],limits,0,False,left,dest /= origin),
          PageCut s e origin row inset width images notes (entries ++ reverse (link Null parts)),fee),closed)

type Trail = [(Integer,Int,Int)]
-- | Track preceding unit lines and the area occupied by earlier headings on this page.
data Columns = Columns [(Integer,Int)] (Maybe (Integer,Integer)) [(Integer,Integer,Integer)] deriving (Eq,Ord)
data Turn = Turn Integer Integer Integer Integer Int

spanFloor :: Columns -> Integer -> Integer
spanFloor (Columns _ _ walls) col =
  maximum (0:[edge | (a,b,edge) <- walls, a <= col, col < b])

afterReserved :: Columns -> Integer -> Integer -> Maybe Unit -> Integer
afterReserved history@(Columns _ _ walls) col at left
  | at > 0 && at == spanFloor history col && not (isJust left) =
    case [n | (a,b,_) <- walls, n <- [a,b], n > col] of
      n:ns -> foldl min n ns
      [] -> col+1
  | otherwise = col+1

afterSpan :: Columns -> PageState -> PageState
afterSpan columns (col,slot,n,bands,limits,taken,keep,room,split) =
  (col,max slot (spanFloor columns col),n,bands,limits,taken,keep,room,split)

turnColumns :: PageGrid -> Columns -> Maybe (Integer,Integer) -> Heading -> PageState -> Maybe Turn
turnColumns grid (Columns loose fixed walls) booked (Heading height _ policy (Just (ColumnSpan width requested)))
            (col,slot,_,bands,_,_,_,_,_) =
  let cap = columnLines grid
      columnCount = pageColumns grid
      used = maximum (slot:[end | (_,end,_,_) <- bands])
      (natural,row) = headingStart grid (col*cap+used) policy `divMod` cap
      local = natural `mod` columnCount
      base = natural-local
      limit = base+columnCount
      stride = if policy == Recto || policy == Verso then 2*columnCount else columnCount
      retry = base+stride+fromMaybe 0 requested
      earlier = if local > 0 && row*2 < cap then local-1 else local
      initial = if policy == NewColumn then natural else base+min earlier (columnCount-width)
      starts = case requested of
        Just x -> [base+x]
        Nothing -> [initial,initial+1,natural+1]
      try first =
        let end = first+width
            taken = sum [n | (column,n) <- loose,column >= first]
            linesAbove = (toInteger taken+width-1) `div` width
            below = maximum (0:[h | (a,b,h) <- walls,a < end,first < b] ++ [h | Just (c,h) <- [fixed],c == first] ++
                             [h | Just (c,h) <- [booked],first <= c,c < end])
            at = below+linesAbove
        in Turn first end below linesAbove taken <$ guard
              (maybe True ((<= first) . fst) fixed && at+height < cap &&
               (policy == Automatic || (at == 0 && first >= natural)))
  in listToMaybe [turn | first <- filter (\c -> c+width <= limit) starts ++ [retry,retry+stride], Just turn <- [try first]]
turnColumns _ _ _ _ _ = Nothing

turnPrefix :: Int -> Turn -> [(Int,PageCut)] -> [(Int,PageCut)]
turnPrefix block (Turn first _ floorAt height n) steps =
  let (prefix,title) = span ((< block) . fst) steps
      (frozen,flow) = splitAt (length prefix - n) prefix
      place i (key,PageCut s e _ _ x w pics notes entries) =
        let (column,row) = i `divMod` height
        in (key,PageCut s e (first+column) (floorAt+row) x w pics notes entries)
  in frozen ++ zipWith place [0..] flow ++ title

columnHistory :: PageGrid -> Maybe ColumnSpan -> Columns -> Maybe Turn -> Bool -> PageCut -> PageState -> Columns
columnHistory grid upcoming (Columns loose fixed walls) action clear (PageCut _ _ ordinal at _ _ _ _ _)
              (col,slot,_,bands,_,_,_,_,_) =
  let start = col - col `mod` pageColumns grid
      remaining = filter (\(_,b,_) -> b > start) walls
      closed = Just (col,maximum (slot:[end | (_,end,_,_) <- bands]))
      track (ColumnSpan width requested) =
        let lastStart = pageColumns grid-width
            local = col-start
            retreat = if local > 0 && 2*slot < columnLines grid then local-1 else local
            lower = start+fromMaybe (min lastStart retreat) requested
            key = min col (start+fromMaybe lastStart requested)
            prior = takeWhile ((>= lower) . fst) loose
        in if col < lower then [] else case prior of
          (k,n):rest | k == key -> (k,n+1):rest
          _ -> (key,1):prior
  in case action of
    Just (Turn first end _ _ _) -> Columns [] closed ((first,end,slot):remaining)
    Nothing | Nothing <- upcoming -> Columns [] Nothing remaining
    Nothing | clear && ordinal == col && slot == at+1 ->
      Columns (maybe [] track upcoming) (fixed >>= \p -> p <$ guard (fst p >= start)) remaining
    Nothing -> Columns [] closed remaining

spanStrip :: PageGrid -> Turn -> Heading -> PageState -> (Int,Int,Unit) -> Bool -> Maybe (PageState,PageCut)
spanStrip grid (Turn first _ base height _) (Heading slots _ _ (Just width))
          (col,slot,total,_,limits,prior,_,room,_) (s,e,depth) final = do
  let row = base+height
      taken = prior + depth + lineStep grid - pageEm grid
      retained = if first == col then room else Nothing
      due = if final && first > col && total > 0 then total+widowLines grid:limits else limits
      (dest,used) = if final then (first,row+slots) else (col,slot)
  guard (depth > 0 && taken <= slots * lineStep grid)
  guard (not (isJust retained) || vacancy grid (row+slots) retained > 0)
  pure ((dest,used,total+1,[],filter (> total+1) due,if final then 0 else taken,final,
         if final && first > col then Nothing else room,False),
        PageCut s e first row 0 (spanMeasure grid width) [] [] [])
spanStrip _ _ _ _ _ _ = Nothing

type SpreadState = (PageState,Trail,Maybe (Integer,Integer))

plateEntry :: PageGrid -> Picture -> Integer -> Integer -> String -> PlacedRow
plateEntry grid pic ordinal top wherePlaced =
  let (page,col) = ordinal `divMod` pageColumns grid
      Size breadth height = plateSize pic
      inline = bodyColumn grid page col + (pageMeasure grid - breadth) `div` 2
      (x,y) = if verticalPage grid then (columnDepth grid - top - height,inline) else (inline,top)
      mark = Object [("block_id",StringValue (plateTarget pic)),("offset",indexJson (plateOffset pic))]
      meta = Object [("anchor",mark),("size",sizeJson (plateSize pic)),("placement",StringValue wherePlaced)]
  in (ordinal,Object [("page",Number (page+1)),("column",Number col),("x",Number x),("y",Number y),
                       ("block_id",StringValue (plateId pic)),("illustration",meta)])

type PlateFlow = (SpreadState,Unit,[PlacedRow],Maybe (Integer,Integer))

enterBooking :: PageGrid -> PlateFlow -> PlateFlow
enterBooking grid (((_,slot,total,bands,limits,_,_,room,_),_,Just (col,next)),fee,rows,shift) =
  let used = maximum (slot:[end | (_,end,_,_) <- bands])
      slack = max 0 (vacancy grid used room)
  in (((col,next,total,[],limits,0,False,Nothing,True),[],Nothing),fee+slack*slack,rows,shift)
enterBooking _ flow = flow

placePlate :: PageGrid -> Columns -> Int -> Bool -> PlateFlow -> Picture -> PlateFlow
placePlate grid columns index final flow pic =
  let (((col,slot,total,bands,limits,prior,keep,room,split),trail,_),fee,parts,shift) = enterBooking grid flow
      step = lineStep grid
      gap = step - pageEm grid
      height = sizeBlock (plateSize pic)
      slots = (height+gap+step-1) `div` step
      used = maximum (slot:[end | (_,end,_,_) <- bands])
      bottom = maybe (columnDepth grid) (max 0 . subtract gap) room
      free = max 0 (bottom - used*step)
      top = used*step + (min (slots*step-gap) free-height) `div` 2
      draw ordinal at placement = plateEntry grid pic ordinal at placement : parts
      moves = free*outsideWeight pic >= (height-free)*insideWeight pic
      enough (at,_,_) = bottom-at*step >= height
      endSlot = used + slots
      penalty = 1000000000
      floorSlot = spanFloor columns (col+1)
      next target =
        let start = spanFloor columns target
        in if start > 0 && start+slots > columnLines grid
           then next (afterReserved columns target start Nothing)
           else (((col,slot,total,bands,limits,prior,keep,room,split),[],Just (target,start+slots)),
                 fee,draw target (start*step) "next-column",shift)
  in if height <= free
    then (((col,endSlot,total,[],limits,prior,keep && endSlot < columnLines grid,room,split),[],Nothing),
          fee,draw col top "after-reference",shift)
    else case filter enough trail of
      (at,source,before):_ | moves && floorSlot+used-at <= columnLines grid ->
        let short = length [() | (n,i,_) <- trail, n >= at, i == source] < widowLines grid
            open = source == index && not final
            untilLine = before + widowLines grid
            pending = [untilLine | before > 0 && open && untilLine > total] ++ limits
            orphan = if before > 0 && before < orphanLines grid then penalty else 0
            widow = if before > 0 && not open && short then penalty else 0
        in (((col+1,floorSlot+used-at,total,[],pending,prior,keep,Nothing,split),[],Nothing),
            fee+orphan+widow,draw col (bottom-height) "column-foot",Just (at,floorSlot))
      _ -> next (col+1)

moveSuffix :: Integer -> Maybe (Integer,Integer) -> [(Int,PageCut)] -> [(Int,PageCut)]
moveSuffix _ Nothing rows = rows
moveSuffix ordinal (Just (start,floorSlot)) rows =
  let relocate (i,PageCut s e col at x w pics notes entries)
        | col == ordinal && at >= start = (i,PageCut s e (col+1) (floorSlot+at-start) x w pics notes entries)
      relocate item = item
  in map relocate rows

pageRank :: Bool -> Bool -> PagePath -> (PathCost,[(Int,Int,Integer)],[Integer])
pageRank over rest ((a,b,c),steps) =
  ((if over then 0 else a,if rest then 0 else b,c),
   [(i,e,negate col) | (i,PageCut _ e col _ _ _ _ _ _) <- steps],
   [col | (_,PageCut _ _ _ _ _ _ _ _ rows) <- steps, (col,Object row) <- rows, isJust (lookup "illustration" row)])

pageWinners :: [PagePath] -> [PagePath]
pageWinners [] = []
pageWinners paths = Map.elems (Map.fromList [(pageRank False False best,best)
  | a <- [False,True], b <- [False,True], let best = minimumBy (comparing (pageRank a b)) paths])

type SideQueue = Maybe (Integer,Int)

-- | Collect pending marks in reading order before taking any from the new spread.
sideLines :: Map.Map Integer Integer -> PageGrid -> [(Int,Int,Row)] -> SideQueue -> (Int,Int,Int) -> Bool -> Bool
          -> (PageState,PageCut,Unit) -> (PageState,PageCut,Unit,SideQueue,[(Integer,Unit)])
sideLines closed grid marks held (source,start,end) forced done (current,cut,cost)
  | not (verticalPage grid) || null marks = (current,cut,cost,Nothing,[])
  | otherwise = visit first pending []
  where
    (base,slot,n,bands,limits,taken,keep,room,split) = current
    PageCut s e col at x w pics _ entries = cut
    used = maximum (slot:[stop | (_,stop,_,_) <- bands])
    cols = pageColumns grid
    target ordinal = let page = ordinal `div` cols in (page + page `mod` 2 + 1)*cols-1
    (first,countHeld) = fromMaybe (target base,0) held
    known = [r | (i,a,r) <- marks, (i,a) < (source,start)]
    new = [r | (i,a,r) <- marks, i == source, start <= a, a < end]
    pending = drop (length known - countHeld) known ++ new
    fill ordinal height vacant rest = case rest of
      [] -> ([],vacant,[])
      one@(Row _ ln _):xs ->
        let space = fromMaybe (columnDepth grid) vacant - noteDepth (not (isJust vacant)) ln
        in if vacancy grid height (Just space) < 0 then ([],vacant,rest)
           else let (here,after,more) = fill ordinal height (Just space) xs
                in ((ordinal,one):here,after,more)
    completed next items price todo shifts =
      (next,PageCut s e col at x w pics items entries,price,todo,shifts)
    visit ordinal work items
      | ordinal < base && not (null work) =
          let (here,_,more) = fill ordinal (Map.findWithDefault 0 ordinal closed) Nothing work
          in visit (target (ordinal+1)) more (items ++ here)
      | otherwise =
          let (here,left,rest) = if ordinal == base || forced
                                   then fill base used room work else ([],room,work)
              filled = items ++ here
              next = (base,slot,n,bands,limits,taken,keep,left,split)
              dest = if ordinal > base then ordinal else target (base+1)
              free = vacancy grid used left
              offsets = [(base,free) | forced && isJust left]
          in case rest of
              [] -> completed next filled cost Nothing offsets
              _ | forced -> overflow ((base `div` cols+1)*cols) rest filled (cost+free*free) offsets
                | done -> completed next (filled ++ flush dest rest) cost Nothing []
                | otherwise -> completed next filled cost (Just (dest,length rest)) []
    flush _ [] = []
    flush ordinal rest =
      let (here,_,more) = fill ordinal 0 Nothing rest
      in here ++ flush (target (ordinal+1)) more
    overflow ordinal rest items fee offsets =
      let (here,left,more) = fill ordinal 0 Nothing rest
          spare = vacancy grid 0 left
          charge = fee + spare*spare
          shifted = (ordinal,spare):offsets
          filled = items ++ here
      in if null more
         then completed (ordinal,columnLines grid,n,[],limits,taken,keep,Nothing,split) filled charge Nothing shifted
         else overflow (ordinal+1) more filled charge shifted

-- | Move all notes already in the closing column when the body ends early.
sideOffsets :: [(Integer,Unit)] -> [(Int,PageCut)] -> [(Int,PageCut)]
sideOffsets [] steps = steps
sideOffsets offsets steps = map shiftCut steps
  where
    shifts = Map.fromList offsets
    shiftRow (ordinal,Row key ln note) =
      let surplus = Map.findWithDefault (noteSurplus note) ordinal shifts
      in (ordinal,Row key ln (note { noteSurplus = surplus }))
    shiftCut (i,PageCut a b c d x w pics items entries) =
      (i,PageCut a b c d x w pics (map shiftRow items) entries)

pageSearch :: PageGrid -> [(String,PageRole,Request)] -> [Picture] -> Map.Map String [(Int,Row)] -> [Dividable] -> Set.Set Int -> Either (Int,Maybe String) [[PageCut]]
pageSearch grid paragraphs figures registrations tables widows = do
  steps <- visit (Set.singleton (zero,(0,0),initial)) (Map.singleton ((0,0),initial) [(zero,[])]) Nothing
  let bySource = Map.fromListWith (++) [(index,[cut]) | (index,cut) <- reverse steps]
  pure [Map.findWithDefault [] i bySource | i <- Map.keys sources]
  where
    zero = (0,0,0)
    initial = ((0,0,0,[],[],0,False,Nothing,False),[],Nothing,Columns [] Nothing [],Nothing)
    spans = Map.mapMaybe (\(_,title,_,_,_,_,_) -> spanning (asTitle title)) sources
    lastPlate = maximum (Nothing:[Just (i,plateOffset p) | (i,(_,_,_,_,pics,_,_)) <- Map.toList sources,
                                            p <- pics, not (isJust (wrapSpec p))])
    records = Map.map (sortOn tableByte) (Map.fromListWith (++) [(tableTarget t,[t]) | t <- reverse tables])
    groups = Map.fromListWith (++) [(plateTarget p,[p]) | p <- reverse figures]
    prepare (key,title,req) =
      let atoms = normalize req
          pictures = sortOn plateOffset (Map.findWithDefault [] key groups)
      in (req,title,atoms,Core.choices req atoms,pictures,Map.findWithDefault [] key registrations,Map.findWithDefault [] key records)
    sources = Map.fromList (zip [0..] (map prepare paragraphs))
    sideMarks = [(i,a,r) | (i,(_,_,_,_,_,marks,_)) <- Map.toAscList sources, (a,r) <- marks]
    lastBody = maximum (-1:[i | (i,(p,_,_,_,_,_,_)) <- Map.toList sources, Spacing.sourceEnd p > 0])
    closes i = case Map.lookup (i+1) sources of
      Just (_,PageTitle (Heading _ _ boundary _),_,_,_,_,_) -> boundary `elem` [NewPage,Recto,Verso]
      _ -> False
    reachable [] = []
    reachable (c:cs) = c : if Core.candidateKind c == Mandatory then [] else reachable cs
    visit queue paths failures = do
      let lastSource = maybe (0,0) (fst . fst) (Map.lookupMax paths)
          failed = case failures of
            Just (source,_,key) | source == lastSource -> Just key
            _ -> Nothing
          blocked = (fst lastSource,failed)
      ((score,at@(index,s),state),tailQueue) <- maybe (Left blocked) Right (Set.minView queue)
      let allPaths = Map.findWithDefault [] (at,state) paths
      case Map.lookup index sources of
        Nothing -> do
          let answers = [p | ((i,_),ps) <- Map.toList paths, i == at, p <- ps]
          maybe (Left blocked) (Right . snd) (listToMaybe (sortOn (pageRank False False) answers))
        Just (req,title,atoms,candidates,pictures,marks,tabular) -> case [steps | (cost,steps) <- allPaths, score == cost] of
          [] -> visit tailQueue paths failures
          steps:_ ->
            let ((col,slot,_,bands,_,_,keep,space,_),history,waiting,columns,side) = state
                paired = case Map.lookup (index+1) sources of
                  Just (body,BodyText,_,_,_,_,_) -> Spacing.sourceEnd body > 0
                  _ -> False
                options = reachable (dropWhile ((<= s) . Core.candidateOffset) candidates)
                edges
                  | sharesLine (asTitle title) && not paired = []
                  | s == Spacing.sourceEnd req = [Right ((index+1,0),((col,slot,0,bands,[],0,keep,space,False),history,waiting,columns,side),(score,steps))]
                  | otherwise = concatMap (transitions index req title atoms pictures marks tabular s state (score,steps)) options
                (next,cache,failedAt) = foldl retain (tailQueue,paths,failures) edges
            in visit next cache failedAt
    retain (queue,paths,failures) (Left failure) = (queue,paths,max failures (Just failure))
    retain (queue,paths,failures) (Right (e,state,edge)) =
      let winners = pageWinners (edge:Map.findWithDefault [] (e,state) paths)
          pending = if any ((== fst edge) . fst) winners then Set.insert (fst edge,e,state) queue else queue
      in (pending,Map.insert (e,state) winners paths,failures)
    transitions index req role atoms pictures marks tabular s ((column,slot,totalLines,bands,limits,prior,keep,room,split),trail,booked,columns,side) ((a,b,c),steps) candidate =
      let title = asTitle role
          body = role == BodyText
          e = Core.candidateOffset candidate
          selected = Core.slice atoms s e
          depth = Core.pageDepth req (Core.measure req atoms selected s e True)
          used = maximum (slot:[stop | (_,stop,_,_) <- bands])
          slack = max 0 (vacancy grid used room)
          carried = split || (slot == 0 && isJust room)
          penalty = 1000000000
          orphan = if 0 < totalLines && totalLines < orphanLines grid then penalty else 0
          pending = [totalLines + widowLines grid | totalLines > 0] ++ limits
          allowBreak = case role of
            BodyText -> (slot > 0 || isJust room) && not keep
            Endnote _ -> (used > 0 || isJust room) && not keep
            PageTitle (Shared _) -> prior == 0 && (used > 0 || isJust room)
            PageTitle (Heading _ _ _ (Just _)) -> False
            PageTitle (Heading _ _ boundary Nothing) -> (used > 0 || isJust room) && prior == 0 && (isJust booked || boundary == Automatic)
          here = (column,slot,totalLines,bands,if carried then pending else limits,prior,keep,room,False)
          (reservedColumn,reservedSlot) = fromMaybe (column,0) booked
          adjacent = reservedColumn == column+1
          nextSlot = if adjacent then reservedSlot else 0
          attempts = here : [(col,startAt,totalLines,[],pending,0,False,Nothing,False)
            | (col,startAt) <- [(column+1,nextSlot) | allowBreak] ++ [(column+2,0) | body && adjacent && (not keep || null bands)]]
          final = e == Spacing.sourceEnd req
          turning = isJust (spanning title)
          action = title >>= \group -> turnColumns grid columns booked group here
          place proposed = do
            let start = afterSpan columns proposed
            (raw@(dest,_,_,held,_,_,_,_,_),cut@(PageCut _ _ ordinal at inset measure images notes _),price) <- case role of
              BodyText -> lineStrip grid (filter (isJust . wrapSpec) pictures) start (s,e,depth) >>= releaseNotes grid columns (if verticalPage grid then [] else marks)
              Endnote noteFormat -> do
                (after,one) <- endStrip grid req noteFormat start (s,e,depth)
                pure (after,one,0)
              PageTitle group -> do
                (after,one) <- if turning then do
                  turn <- action
                  spanStrip grid turn group here (s,e,depth) final
                  else titleStrip grid columns req group start (s,e,depth) final
                pure (after,one,0)
            let same = ordinal == column
                waiting = case action of
                  Just (Turn _ lastColumn _ _ _) | not final || lastColumn <= reservedColumn -> booked
                  Nothing | ordinal < reservedColumn -> booked
                  _ -> Nothing
                bare = body && not keep && (not same || null bands) && null held && null images && null notes
                past = if bare && Just (index,s) <= lastPlate
                       then (at,index,totalLines) : (if same then trail else []) else []
                first = if isJust title then 0 else s
                relative = [p | p <- pictures, not (isJust (wrapSpec p)), not (isJust title) || final,
                                first <= plateOffset p, plateOffset p < e]
                tab = any (\item -> s <= tableByte item && tableByte item < e) tabular
                drawn = foldl (placePlate grid columns index final) ((raw,past,waiting),price,[],Nothing) relative
                ((step,history,reserved),cost,entries,shift) = if tab then enterBooking grid drawn else drawn
                PageCut aStart _ _ _ _ _ _ _ _ = cut
                stamped = PageCut aStart e ordinal at inset measure images notes (reverse entries)
            guard (turning || not (isJust waiting) || dest == ordinal)
            guard (turning || ordinal /= reservedColumn || at >= reservedSlot)
            pure $ do
              ((target,placed,charge),closed) <- releaseTables grid columns tabular (step,stamped,cost)
              let (_,_,_,active,_,_,_,remaining,_) = target
                  free = body && not (isJust remaining || isJust reserved || tab) &&
                         (not same || null bands) && null active && null images && null notes && null relative
                  layout = if Map.null spans || (isJust title && not final)
                           then columns else columnHistory grid (snd <$> Map.lookupGE index spans) columns action free placed target
                  (next,out,paid,pendingSide,offsets) = sideLines closed grid sideMarks side (index,s,e)
                    (final && closes index) (final && index == lastBody) (target,placed,charge)
                  (after,_,_,_,_,_,_,_,_) = target
                  (actual,_,_,_,_,_,_,_,_) = next
              pure ((next,if tab || actual /= after then [] else history,reserved,layout,pendingSide),out,paid,shift,offsets)
          advance (Left (order,key)) = Left ((index,s),order,key)
          advance (Right (target@((_,_,_,_,unpaid,_,_,_,_),_,_,_,_),cut@(PageCut _ _ ordinal _ _ measure _ _ _),charge,shift,offsets)) =
            let moving = if turning then final && ordinal > column else ordinal /= column
                fee | moving && (slot > 0 || isJust room) = slack*slack+orphan
                    | carried = orphan
                    | otherwise = 0
                extra = max 0 (vacancy grid reservedSlot Nothing)
                skipped = if moving && isJust booked && ordinal > reservedColumn then extra*extra else 0
                short = if final then penalty * toInteger (length unpaid) else 0
                narrowed = req { requestLineExtent = measure }
                geometry = Core.measure narrowed atoms selected s e False
                (v,r) = Core.lineCost narrowed atoms selected geometry e (Core.candidateKind candidate) (Set.member index widows)
                earlier = case action of
                  Just turn | final -> turnPrefix index turn steps
                  _ -> steps
                moved = sideOffsets offsets (moveSuffix ordinal shift (earlier++[(index,cut)]))
            in Right ((index,e),target,((costBound (a+v),costBound (b+r),c+fee+short+charge+skipped),moved))
      in [advance result | start <- attempts, Just result <- [place start]]

shortFinal :: Request -> [PageCut] -> Bool
shortFinal req steps = case (requestWidowMinimum req,reverse steps) of
  (Just limit,PageCut s e _ _ _ _ _ _ _:_) -> length (Core.slice (normalize req) s e) < limit
  _ -> False

placeEndnote :: PageGrid -> String -> EndFormat -> Request -> [PageCut] -> [Line] -> Either String [PlacedRow]
placeEndnote grid key noteFormat@(EndFormat target byte _ _ _) req steps measured = do
  ensure (length steps == length measured) "incomplete endnote"
  let grouped = groupRuns [(col,(at,inset,width,reservedDepth req one,one)) |
                           (PageCut _ _ col at inset width _ _ _,one) <- zip steps measured]
  pure (fragments Null grouped)
  where
    columns = pageColumns grid
    gap = endGap grid noteFormat
    mark = Object [("block_id",StringValue target),("offset",indexJson byte)]
    address col = Array [Number (col `div` columns+1),Number (col `mod` columns)]
    fragments _ [] = []
    fragments previous ((col,rows):rest) =
      let (page,column) = col `divMod` columns
          next = maybe Null (address . fst) (listToMaybe rest)
          sizes = [depth+gap | (_,_,_,depth,_) <- rows]
          total = sum sizes - gap
          first = maybe 0 (\(at,_,_,_,_) -> at) (listToMaybe rows)
          start = if first+endSlots grid total == columnLines grid
                  then columnDepth grid - total else first * lineStep grid
          placeLine (_,inset,width,depth,one) offsetInColumn =
            let inline = bodyColumn grid page column + inset
                (x,y) = if verticalPage grid then (columnDepth grid-offsetInColumn-depth,inline) else (inline,offsetInColumn)
                dataFields = Object [("anchor",mark),("previous",if offsetInColumn == start then previous else Null),
                              ("next",if offsetInColumn + depth == start + total then next else Null)]
                fields = [("page",Number (page+1)),("column",Number column),("x",Number x),("y",Number y),
                          ("measure",Number width),("endnote",dataFields)] ++ pageFields key req one
            in (col,Object fields)
      in zipWith placeLine rows (scanl (+) start sizes) ++ fragments (address col) rest

paginatedResponse :: (Request -> Either EngineError Response) -> PageGrid -> Json
                -> [(String,PageRole,Request)] -> [Picture] -> [Footnote] -> [Dividable] -> Either String Json
paginatedResponse compose grid geometry paragraphs figures footnotes tables =
  let shared = any (\(_,group,_) -> sharesLine (asTitle group)) paragraphs
      ends = any (\(_,role,_) -> isEndnote role) paragraphs
      refused key code r = Right (Object [("refusal", Object [("block_id", StringValue key), ("code", StringValue code), ("range",rangeJson r)])])
      oversized pic = sizeInline (plateSize pic) > pageMeasure grid ||
        sizeBlock (plateSize pic) > (columnLines grid - 1)*lineStep grid + pageEm grid
      invalid pic = oversized pic || (isJust (wrapSpec pic) && Set.member (plateTarget pic) titles)
      failed = case filter invalid figures of
        p:_ -> refused (plateId p) "layout.illustration-does-not-fit" (Range 0 0)
        [] -> Left "missing illustration"
      titles = Set.fromList [key | (key,role,_) <- paragraphs, role /= BodyText]
      violations groups = Set.fromList [i | (i,((_,_,req),cuts)) <- zip [0::Int ..] (zip paragraphs groups), shortFinal req cuts]
      chosen registrations = do
        let search = pageSearch grid paragraphs figures registrations tables
        natural <- search Set.empty
        let short = violations natural
        if Set.null short then pure natural else do
          bought <- search short
          pure (if map length bought == map length natural && Set.null (violations bought) then bought else natural)
      renderParagraph (key,role,req) steps =
        let title = asTitle role
            atoms = normalize req
            position ordinal slot inset depth fields =
              let (page,column) = ordinal `divMod` pageColumns grid
                  inline = bodyColumn grid page column + inset
                  at = slot*lineStep grid
                  (x,y) = if verticalPage grid
                    then ((columnLines grid-1)*lineStep grid+pageEm grid-at-depth,inline)
                    else (inline,at)
              in (ordinal,Object ([("page",Number (page+1)),("column",Number column),("x",Number x),("y",Number y)] ++ fields))
            picture col (pic,at) =
              let Size breadth depth = plateSize pic
                  side = maybe "inline-start" (\(edge,_,_) -> edge) (wrapSpec pic)
                  mark = Object [("block_id",StringValue key),("offset",indexJson (plateOffset pic))]
                  meta = Object [("anchor",mark),("placement",StringValue side),("size",sizeJson (plateSize pic))]
              in position col at (if side == "inline-start" then 0 else pageMeasure grid-breadth) depth
                   [("block_id",StringValue (plateId pic)),("illustration",meta)]
            row (origin,acc,ds,linesSoFar) (PageCut s e col at inset width new _ parts) =
              let (next,ls,more) = Core.renderPageAt (req {requestLineExtent=width}) atoms (origin,[],[]) (s,e)
                  fields one = pageFields key req one ++
                               [("measure",Number width) | shared || any (isJust . wrapSpec) figures]
                  body = [position col at inset (pageEm grid) (fields one) | one <- ls]
              in (next,acc ++ map (picture col) new ++ body ++ parts,ds ++ more,linesSoFar ++ ls)
            (_,placed,notes,measured) = foldl row (0,[],[],[]) steps
            shallow = all ((<= pageEm grid) . reservedDepth req) measured
            widow = [Diagnostic (Text.pack "layout.widow") Warning (Just (Range s e)) (Text.pack "3.5.4")
                    | shortFinal req steps, PageCut s e _ _ _ _ _ _ _ <- take 1 (reverse steps)]
        in do
          rows <- case (role,steps) of
            (BodyText,_) -> Right placed
            (Endnote noteFormat,_) -> placeEndnote grid key noteFormat req steps measured
            (PageTitle heading,PageCut _ _ col slot _ _ _ _ _:_) ->
              maybe (Left "invalid heading positions")
                (\body -> Right (body ++ concat [entries | PageCut _ _ _ _ _ _ _ _ entries <- steps]))
                (placeHeading grid (col*columnLines grid+slot) key heading req measured)
            (PageTitle _,[]) -> Left "missing heading"
          pure ((title,steps,rows,shallow),
                [Object [("block_id",StringValue key),("diagnostic",diagnosticJson d)] | d <- notes ++ widow])
      balance protected parts =
        let (ordinary,remaining) = span (\(title,_,_,_) -> title == Nothing) parts
            (frozen,ordered) = span ((< protected) . fst) (concat [rows | (_,_,rows,_) <- ordinary])
            starts = [col*columnLines grid+at | (_,cuts,_,_) <- ordinary, PageCut _ _ col at _ _ _ _ _ <- cuts, col >= protected]
            closing = case remaining of
              (Just (Heading _ _ b width),cuts,_,_):_ ->
                b `elem` [NewPage,Recto,Verso] || case (width,cuts) of
                  (Just (ColumnSpan columnCount _),PageCut _ _ _ 0 _ _ _ _ _:_) -> columnCount == pageColumns grid
                  _ -> False
              _ -> True
            body = case starts of
              start:_ | closing && not (shared || ends) && null figures && all noteParallel footnotes && null tables && orphanLines grid == 1 && widowLines grid == 1 &&
                        and [fits | (_,_,_,fits) <- ordinary] ->
                  reverse (balanceEnding grid start (start + toInteger (length ordered)) (reverse ordered))
              _ -> ordered
        in frozen ++ body ++ case remaining of
          [] -> []
          (title,cuts,headingRows,_):rest ->
            let limit = case (spanning title,cuts) of
                  (Just _,PageCut _ _ col _ _ _ _ _ _:_) -> (col `div` pageColumns grid+1)*pageColumns grid
                  _ -> protected
            in headingRows ++ balance limit rest
      validate ((key,title,req):rest) = case compose req of
        Left (EngineError message) -> Left (Text.unpack message)
        Right (Refusal r) -> refused key "input.break-inside-construct" r
        Right Layout {} | isJust (asTitle title) && (Spacing.sourceEnd req == 0 || not (fitsColumns grid (asTitle title))) ->
          refused key "layout.heading-does-not-fit" (Range 0 (Spacing.sourceEnd req))
        Right Layout {} -> validate rest
      validate [] = register [] [] footnotes
      register blocks reports (note:rest) =
        let key = noteKey note
        in case compose (noteRequest note) of
          Left (EngineError message) -> Left (Text.unpack message)
          Right (Refusal r) -> refused key "input.break-inside-construct" r
          Right (Layout ls ds) ->
            let rows = [(noteByte note,Row key ln note) | ln <- ls]
                tagged = [Object [("block_id",StringValue key),("diagnostic",diagnosticJson d)] | d <- ds]
            in register ((noteTarget note,rows):blocks) (tagged:reports) rest
      register blocks reports [] =
        let byTarget = Map.map (sortOn fst) (Map.fromListWith (++) blocks)
            ordinary (_,Row _ _ n) = not (noteParallel n)
            released = Map.filter (not . null) (Map.map (filter ordinary) byTarget)
            ordered = [(key,row) | (key,_,_) <- paragraphs, (_,row) <- Map.findWithDefault [] key byTarget]
            band = [row | row@(_,Row _ _ n) <- ordered, noteParallel n]
            deep = [(key,ln,"layout.line-does-not-fit") | (_,Row key ln _) <- band, lineBlockExtent ln > columnDepth grid]
            code = if verticalPage grid then "layout.sidenote-does-not-fit" else "layout.footnote-does-not-fit"
            overflow = [(key,ln,code) | (_,Row key ln n) <- ordered, not (noteParallel n),
                        noteIndent n >= pageMeasure grid || noteDepth True ln > columnDepth grid]
            onTitle = [(key,ln,code) | (source,Row key ln _) <- ordered, Set.member source titles]
        in case deep ++ overflow ++ onTitle of
          (key,ln,problem):_ -> refused key problem (lineRange ln)
          [] -> case filter invalidTable tables of
            t:_ -> refused (tableId t) "layout.table-does-not-fit" (Range 0 0)
            [] -> finish band (concat (reverse reports)) (chosen released)
      invalidTable t = Set.member (tableTarget t) titles || tableWidth t > pageMeasure grid ||
        any (> columnDepth grid) (tableRows t) ||
        tableCaption t + tableHeader t + sum (take 1 (tableRows t)) > columnDepth grid
      finish band noteReports result = case result of
        Left (_,Just key) -> refused key "layout.table-does-not-fit" (Range 0 0)
        Left (index,Nothing) -> case drop index paragraphs of
          (key,title,req):_ -> refused key (if isJust (asTitle title) then "layout.heading-does-not-fit" else "layout.line-does-not-fit")
                                (Range 0 (Spacing.sourceEnd req))
          [] -> Left "missing paragraph"
        Right groups -> do
          rendered <- sequence (zipWith renderParagraph paragraphs groups)
          let (placed,reports) = unzip rendered
              released = Map.fromListWith (++) [(col,[one]) | group <- groups, PageCut _ _ _ _ _ _ _ items _ <- group, (col,one) <- items]
              foot = concat [renderColumn grid released col backwards | (col,backwards) <- Map.toAscList released]
              body = balance 0 placed
          parallel <- placeParallel grid body band
          let rows = sortOn fst (body ++ foot ++ parallel)
          Right (Object [("grid",geometry),("lines",Array (map snd rows)),
               ("spreads",Array (documentSpreads grid rows)),("diagnostics",Array (concat reports ++ noteReports))])
  in if any invalid figures then failed else validate paragraphs


data Footnote = Footnote
  { noteKey :: String, noteTarget :: String, noteByte :: Int
  , noteIndent :: Unit, noteEnd :: Int, noteRequest :: Request, noteSurplus :: Unit, noteParallel :: Bool }

data Row = Row String Line Footnote

readFootnote :: (String -> String) -> Unit -> Maybe PageGrid -> Json -> Either String Footnote
readFootnote explain measure grid value = do
  let kind = case value of
        Object items -> lookup "kind" items
        _ -> Nothing
      side = kind == Just (StringValue "sidenote")
      parallel = kind == Just (StringValue "parallel")
      invalid = explain (if parallel then "invalid parallel note" else if side then "invalid sidenote" else "invalid footnote")
      mode = if maybe False verticalPage grid then "vertical-rl" else "horizontal-tb"
      band = grid >>= noteArea
  if parallel then ensure (isJust band) (explain "a parallel note requires a reserved area on the page")
    else ensure (maybe False ((== side) . verticalPage) grid)
      (explain (if side then "a sidenote requires a vertical page" else "a footnote requires a horizontal page"))
  (key,target,index,text,em) <- documentField invalid $ do
    fields <- object ["kind","id","text","anchor"] value
    _ <- required "kind" (enum [("footnote",()),("sidenote",()),("parallel",())]) fields
    key <- required "id" stringValue fields
    mark <- required "anchor" (object ["block_id","offset"]) fields
    target <- required "block_id" stringValue mark
    ensure (not (null key || null target)) invalid
    index <- required "offset" offset mark
    text <- required "text" Right fields
    em <- case text of
      Object members -> required "size" (\sizeValue -> case sizeValue of
        Object dimensions -> required "inline" positive dimensions
        _ -> Left invalid) members
      _ -> Left invalid
    pure (key,target,index,text,em)
  width <- case band of
    Just (ParallelArea _ cell spanWidth _ _ _ _) | parallel -> ensure (em == cell) invalid >> pure spanWidth
    _ -> pure measure
  let inset = width `mod` em
      block = Object [("kind",StringValue "paragraph"),("id",StringValue key),("text",text)]
  (_,_,request) <- measuredBlock explain mode (max 1 (width - inset)) block
  ensure (not (null (shapedClusters (requestText request)))) invalid
  let bytes = sum (map utf8Width (Text.unpack (shapedSource (requestText request))))
  pure (Footnote key target index inset bytes request 0 parallel)


data BandLine = BandLine Integer Unit Unit Unit Row

-- | Leave no gap before the first line on a page.
packBand :: Unit -> Integer -> [BandLine] -> ([BandLine],[BandLine])
packBand limit lastPage = go limit []
  where
    go _ acc [] = (reverse acc,[])
    go free acc rows@(row@(BandLine source _ depth gap _):rest)
      | source > lastPage || need > free = (reverse acc,rows)
      | otherwise = go (free - need) (row:acc) rest
      where need = depth + if null acc then 0 else gap

-- | Charge the gap of the following line when filling the second leaf backwards.
frontMinimum :: Unit -> [BandLine] -> Int
frontMinimum limit rows = fill limit 0 (reverse rows)
  where
    fill _ _ [] = 0
    fill free gap rest@(BandLine _ _ depth before _:more)
      | depth + gap > free = length rest
      | otherwise = fill (free - gap - depth) before more

alignBand :: Unit -> Integer -> Bool -> [BandLine] -> [(Integer,Unit,Row)]
alignBand limit page full rows = shift 0 packed
  where
    start (used,acc) one@(BandLine _ _ depth gap _) =
      let startAt = used + if null acc then 0 else gap
      in (startAt + depth,(startAt,one):acc)
    (total,backwards) = foldl start (0,[]) rows
    packed = reverse backwards
    shift _ [] = []
    shift before ((at,BandLine source target _ _ row):rest) =
      let goal | full || source < page = 0
               | source > page = limit
               | otherwise = target
          delta = min (limit-total) (max before (goal-at))
      in (page,at+delta,row) : shift delta rest

adjustBand :: Unit -> Bool -> Integer -> [BandLine] -> [(Integer,Unit,Row)]
adjustBand _ _ _ [] = []
adjustBand limit spread earlier rows@(BandLine source _ _ _ _:_) =
  let page = max source (earlier+1)
      first = if spread && page > 1 then page - page `mod` 2 else page
      lastPage = if spread && page > 1 then first+1 else first
      (front,remaining) = packBand limit lastPage rows
      (back,rest) = if first == lastPage then ([],remaining) else packBand limit lastPage remaining
      here = front ++ back
      full = case rest of
        BandLine later _ _ _ _:_ -> later <= lastPage
        _ -> False
      local = length (takeWhile (\(BandLine p _ _ _ _) -> p <= first) here)
      cut = if full || first == lastPage then length front
            else max (frontMinimum limit here) (min local (length front))
      (a,b) = splitAt cut here
  in alignBand limit first full a ++ alignBand limit lastPage full b ++ adjustBand limit spread lastPage rest

placeParallel :: PageGrid -> [PlacedRow] -> [(String,Row)] -> Either String [PlacedRow]
placeParallel _ _ [] = pure []
placeParallel grid body notes = do
  ParallelArea edge _ width leading noteGap _ spread <- maybe (Left "missing parallel area") Right (noteArea grid)
  let limit = columnDepth grid
      cols = pageColumns grid
      references = Map.fromList [((key,start),(end,p,if verticalPage grid then limit-x-pageEm grid else y)) |
        (_,Object fields) <- body, Just (StringValue key) <- [lookup "block_id" fields],
        Just (Object line) <- [lookup "line" fields], Just (Array [Number start,Number end]) <- [lookup "range" line],
        Just (Number p) <- [lookup "page" fields], Just (Number x) <- [lookup "x" fields], Just (Number y) <- [lookup "y" fields]]
      bind (key,row@(Row _ ln n)) =
        let byte = toInteger (noteByte n)
            first = rangeStart (lineRange ln) == 0
        in case Map.lookupLE (key,byte) references of
          Just ((source,_),(end,page,goal)) | source == key && byte < end ->
            Right (BandLine page (if first then goal else 0) (lineBlockExtent ln) (if first then noteGap else leading) row)
          _ -> Left "missing parallel reference"
      drawRows _ [] = []
      drawRows previous ((page,at,Row key ln n):rest) =
        let along = if edge == "head" || (edge == "fore-edge" && even page) then 0 else physicalSpan grid-width
            (x,y) = if verticalPage grid then (limit-at-lineBlockExtent ln,along) else (along,at)
            address neighbor = if neighbor == page then Null else Array [Number neighbor,Number (cols-1)]
            anchor = Object [("block_id",StringValue (noteTarget n)),("offset",indexJson (noteByte n))]
            next = case rest of
              (p,_,Row other _ _):_ | other == key -> address p
              _ -> Null
            prior = if rangeStart (lineRange ln) > 0 then address previous else Null
            meta = Object [("anchor",anchor),("previous",prior),("next",next)]
            item = Object [("block_id",StringValue key),("measure",Number width),("parallel_note",meta),
              ("line",lineJson ln),("page",Number page),("column",Number (cols-1)),("x",Number x),("y",Number y)]
        in (page*cols-1,item) : drawRows page rest
  measured <- traverse bind notes
  pure (drawRows 0 (adjustBand limit spread 0 measured))

renderColumn :: PageGrid -> Map.Map Integer [Row] -> Integer -> [Row] -> [PlacedRow]
renderColumn grid notes ordinal foot =
  let cols = pageColumns grid
      (page,col) = ordinal `divMod` cols
      left = bodyColumn grid page col
      address n = Array [Number (n `div` cols + 1),Number (n `mod` cols)]
      gap = lineStep grid - pageEm grid
      cap = lineStep grid * columnLines grid - gap
      row key ln x y meta = (ordinal, Object ([("block_id",StringValue key),("line",lineJson ln),
        ("page",Number (page+1)),("column",Number col),("x",Number x),("y",Number y)] ++ meta))

      lower _ placed [] = placed
      lower bottom placed (Row key ln mark:rest) =
        let depth = lineBlockExtent ln
            y = bottom - depth
            after = y - (depth+1) `div` 2
            side = verticalPage grid
            x = cap - bottom + noteSurplus mark
            inline = left + noteIndent mark
            (ruleX,ruleY) = if side then (cap-after+1+noteSurplus mark,left) else (left,after-2)
            rule = Object [("x",Number ruleX),("y",Number ruleY),
              ("length",Number (max 1 (pageMeasure grid `div` 3))),("thickness",Number 1)]
            annotate n = [(if side then "sidenote" else "footnote",Object [
              ("anchor",Object [("block_id",StringValue (noteTarget n)),("offset",indexJson (noteByte n))]),
              ("previous",if null rest && rangeStart (lineRange ln) > 0 then maybe Null (address . fst) (Map.lookupLT ordinal notes) else Null),
              ("next",if null placed && rangeEnd (lineRange ln) < noteEnd n then maybe Null (address . fst) (Map.lookupGT ordinal notes) else Null),
              ("rule",if null rest then rule else Null)])]
            here = if side then row key ln x inline (annotate mark) else row key ln inline y (annotate mark)
        in lower after (here:placed) rest
  in lower cap [] foot


balanceEnding :: PageGrid -> Integer -> Integer -> [PlacedRow] -> [PlacedRow]
balanceEnding grid start end rows
  | pageColumns grid > 1 && start < end =
      let cap = columnLines grid
          columns = pageColumns grid
          perPage = cap * columns
          first = max start ((end - 1) `div` perPage * perPage)
          (base, prefix) = first `divMod` cap
          remaining = columns - base `mod` columns
          used = prefix + end - first
          height = max (prefix + 1) ((used + remaining - 1) `div` remaining)
          (tailRows, before) = genericSplitAt (end - start) rows
          move i (_, Object fields) =
            let (ordinal,line)
                  | verticalPage grid || i < first = i `divMod` cap
                  | otherwise = let (delta,slot) = (i-first+prefix) `divMod` height in (base+delta,slot)
                (page,column) = ordinal `divMod` columns
                keep (key,_) = key `notElem` ["page","column","x","y"]
                inline = bodyColumn grid page column
                (x,y) = if verticalPage grid then ((cap-1-line)*lineStep grid,inline) else (inline,line*lineStep grid)
                coords = [("page",Number (page+1)),("column",Number column),("x",Number x),("y",Number y)]
            in (ordinal, Object (coords ++ filter keep fields))
          move _ row = row
      in zipWith move [end - 1, end - 2..] tailRows ++ before
balanceEnding _ _ _ rows = rows

groupRuns :: [(Integer, a)] -> [(Integer, [a])]
groupRuns pairs = [(k, map snd run) | run@((k,_):_) <- groupBy (\a b -> fst a == fst b) pairs]

documentSpreads :: PageGrid -> [PlacedRow] -> [Json]
documentSpreads grid rows =
  let columns = groupRuns (zip (map fst rows) [0 :: Integer ..])
      column (ordinal, indices) =
        let (p, i) = ordinal `divMod` pageColumns grid
            begin = fromMaybe 0 (listToMaybe indices)
            end = begin + toInteger (length indices)
        in (p + 1, Object [("index", Number i), ("lines", Array [Number begin,Number end])])
      page (number, occupied) =
        let side = if odd number == verticalPage grid then "left" else "right"
        in (number `div` 2, Object [("number",Number number),("side",StringValue side),("columns",Array occupied)])
      fill _ [] = []
      fill n remaining@((p,occupied):rest)
        | n < p = (n,[]) : fill (n+1) remaining
        | otherwise = (p,occupied) : fill (p+1) rest
      pages = fill 1 (groupRuns (map column columns))
  in [Object [("index",Number i), ("pages", Array spread)] | (i,spread) <- groupRuns (map page pages)]

pageGeometry :: [(String, Json)] -> String -> Either String (Unit, Json, Maybe PageGrid)
pageGeometry document mode = do
  fields <- documentField "invalid page" $
    required "page" (object ["em", "characters_per_line", "lines_per_column", "columns", "line_gap", "column_gap",
                               "parallel_area", "orphan_minimum_lines", "widow_minimum_lines","labels"]) document
  let field name check = documentField ("invalid page " ++ name) (required name check fields)
  em <- field "em" positive
  characters <- field "characters_per_line" positive
  linesPerColumn <- field "lines_per_column" positive
  columns <- field "columns" positive
  lineGap <- field "line_gap" nonNegative
  columnGap <- field "column_gap" nonNegative
  measure <- gridSpan em characters 0
  across <- gridSpan measure columns columnGap
  block <- gridSpan em linesPerColumn lineGap
  let limit key = documentField ("invalid page " ++ key) (defaulted key 1 smallPositive fields)
  orphans <- limit "orphan_minimum_lines"
  widows <- limit "widow_minimum_lines"
  area <- documentField "invalid parallel note area" (optional "parallel_area" (readParallelArea (mode == "vertical-rl") em across) fields)
  let inline = across + maybe 0 parallelWidth area
  copy <- documentField "invalid page labels" (optional "labels" readPageCopy fields)
  let (width, height) = if mode == "vertical-rl" then (block, inline) else (inline, block)
      grid = Object [("width", Number width), ("height", Number height), ("line_extent", Number measure)]
      settings = PageGrid (mode == "vertical-rl") columns linesPerColumn (measure + columnGap) (em + lineGap) em measure orphans widows copy area
  pure (measure, grid, Just settings)

spaces :: ReadP ()
spaces = () <$ munch (`elem` " \t\r\n")

token :: ReadP a -> ReadP a
token parser = parser <* spaces

uniqueKeys :: Json -> Bool
uniqueKeys (Object fields) =
  length fields == Set.size (Set.fromList (map fst fields)) && all (uniqueKeys . snd) fields
uniqueKeys (Array items) = all uniqueKeys items
uniqueKeys _ = True

json :: Int -> ReadP Json
json depth = token (objectParser depth <++ arrayParser depth <++ (StringValue <$> quoted) <++ numberParser <++ (string "true" >> pure (Boolean True)) <++ (string "false" >> pure (Boolean False)) <++ (string "null" >> pure Null))

objectParser :: Int -> ReadP Json
objectParser 0 = pfail
objectParser depth = do
  _ <- token (char '{')
  fields <- sepBy field (token (char ','))
  _ <- char '}'
  pure (Object fields)
  where
    field = do
      key <- token quoted
      _ <- token (char ':')
      value <- json (depth - 1)
      pure (key, value)

arrayParser :: Int -> ReadP Json
arrayParser 0 = pfail
arrayParser depth = Array <$> between (token (char '[')) (char ']') (sepBy (json (depth - 1)) (token (char ',')))

integerValues :: Json -> Bool
integerValues (Object fields) = all (integerValues . snd) fields
integerValues (Array items) = all integerValues items
integerValues (OtherNumber _) = False
integerValues _ = True

numberParser :: ReadP Json
numberParser = do
  (literal, (negative, digits, whole)) <- gather parts
  if not whole || length digits > 19 then pure (OtherNumber literal) else do
    let magnitude = foldl' (\n c -> n * 10 + toInteger (ord c - ord '0')) 0 digits
        value = if negative then negate magnitude else magnitude
    pure (if value < (-9223372036854775808) || value > 9223372036854775807
          then OtherNumber literal else Number value)
  where
    digit c = c >= '0' && c <= '9'
    parts = do
      negative <- (char '-' >> pure True) <++ pure False
      digits <- (char '0' >> pure "0") <++ ((:) <$> satisfy (\c -> c >= '1' && c <= '9') <*> munch digit)
      fraction <- (char '.' >> munch1 digit >> pure True) <++ pure False
      power <- (satisfy (\c -> c == 'e' || c == 'E') >> skipSign >> munch1 digit >> pure True) <++ pure False
      pure (negative, digits, not (fraction || power))
    skipSign = (satisfy (\c -> c == '+' || c == '-') >> pure ()) <++ pure ()

quoted :: ReadP String
quoted = between (char '\x22') (char '\x22') (many character)
  where
    character = satisfy (\c -> c /= '\x22' && c /= '\\' && ord c >= 32 && scalar c) <++ (char '\\' *> escaped)
    escaped = choice [char '\x22' >> pure '\x22', char '\\' >> pure '\\', char '/' >> pure '/', char 'b' >> pure '\b', char 'f' >> pure '\f', char 'n' >> pure '\n', char 'r' >> pure '\r', char 't' >> pure '\t', char 'u' *> unicode]
    unicode = do
      first <- hexCode
      if first >= 0xd800 && first <= 0xdbff then do
        _ <- string "\\u"
        second <- hexCode
        if second >= 0xdc00 && second <= 0xdfff then pure (chr (0x10000 + (first - 0xd800) * 1024 + second - 0xdc00)) else pfail
      else if first >= 0xdc00 && first <= 0xdfff then pfail else pure (chr first)
    hexCode = foldl (\n c -> n * 16 + digitToInt c) 0 <$> count 4 (satisfy isHexDigit)

scalar :: Char -> Bool
scalar c = ord c < 0xd800 || ord c > 0xdfff

ensure :: Bool -> String -> Either String ()
ensure condition message = unless condition (Left message)

object :: [String] -> Json -> Either String [(String, Json)]
object allowed (Object fields) = do
  ensure (all ((`elem` allowed) . fst) fields) "Unknown object field."
  pure fields
object _ _ = Left "Expected an object."

required :: String -> (Json -> Either String a) -> [(String, Json)] -> Either String a
required key parser fields = maybe (Left ("Missing field: " ++ key)) parser (lookup key fields)

optional :: String -> (Json -> Either String a) -> [(String, Json)] -> Either String (Maybe a)
optional key parser fields = traverse parser (lookup key fields)

defaulted :: String -> a -> (Json -> Either String a) -> [(String, Json)] -> Either String a
defaulted key fallback parser fields = maybe fallback id <$> optional key parser fields

stringValue :: Json -> Either String String
stringValue (StringValue value) = Right value
stringValue _ = Left "Expected a string."

enum :: [(String, a)] -> Json -> Either String a
enum alternatives value = do
  name <- stringValue value
  maybe (Left ("Unknown enum value: " ++ name)) Right (lookup name alternatives)

integer :: Integer -> Integer -> Json -> Either String Integer
integer low high (Number value) | low <= value && value <= high = Right value
integer _ _ _ = Left "Expected an integer within the allowed range."

positive :: Json -> Either String Integer
positive = integer 1 2147483647

nonNegative :: Json -> Either String Integer
nonNegative = integer 0 2147483647

offset :: Json -> Either String Int
offset value = fromInteger <$> integer 0 (toInteger (maxBound :: Int)) value

smallPositive :: Json -> Either String Int
smallPositive value = fromInteger <$> integer 1 65535 value

array :: (Json -> Either String a) -> Json -> Either String [a]
array parser (Array values) = traverse parser values
array _ _ = Left "Expected an array."

range :: Json -> Either String Range
range (Array [start, end]) = do
  result <- Range <$> offset start <*> offset end
  ensure (rangeStart result < rangeEnd result) "Reversed range."
  pure result
range _ = Left "Expected a two-element range."

size :: Json -> Either String Size
size value = do
  fields <- object ["inline", "block"] value
  Size <$> required "inline" positive fields <*> required "block" positive fields

frame :: Json -> Either String Frame
frame = enum [("full-em", FullEm), ("proportional", Proportional), ("half-em", HalfEm)]

cluster :: Json -> Either String Cluster
cluster value = do
  fields <- object ["range", "advance", "size", "frame", "role"] value
  Cluster <$> required "range" range fields <*> required "advance" nonNegative fields <*> optional "size" size fields <*> optional "frame" frame fields <*> defaulted "role" TextRole (enum [("text", TextRole), ("decimal-point", DecimalPoint), ("digit-group-separator", DigitGroupSeparator), ("sentence-medial", SentenceMedial), ("sentence-terminator", SentenceTerminator), ("grouped-numeral", GroupedNumeral), ("unit-symbol", UnitSymbol), ("quantity-symbol", QuantitySymbol), ("formula", FormulaRole), ("warichu-bracket", WarichuBracket)]) fields

shapedFields :: [(String, Json)] -> Either String ShapedText
shapedFields fields = ShapedText <$> (Text.pack <$> required "source" stringValue fields) <*> required "size" size fields <*> required "frame" frame fields <*> required "clusters" (array cluster) fields

shaped :: Json -> Either String ShapedText
shaped value = do
  text <- object ["source", "size", "frame", "clusters"] value >>= shapedFields
  validateCoverage text
  pure text

breakValue :: Json -> Either String Break
breakValue value = do
  fields <- object ["offset", "kind"] value
  Break <$> required "offset" offset fields <*> required "kind" (enum [("allowed", Allowed), ("mandatory", Mandatory), ("discretionary", Discretionary)]) fields

rubyRun :: Json -> Either String RubyRun
rubyRun value = do
  fields <- object ["base", "annotation"] value
  RubyRun <$> required "base" range fields <*> required "annotation" range fields

scalarValue :: Json -> Either String Char
scalarValue (StringValue [c]) | scalar c = Right c
scalarValue _ = Left "Expected one Unicode scalar."

construct :: Bool -> Json -> Either String Construct
construct document value = do
  fields <- object ["kind", "range", "ruby_kind", "annotation", "runs", "mark", "columns", "line_gap", "cells", "position"] value
  kind <- required "kind" stringValue fields
  let checked allowed action = object ("kind" : "range" : allowed) value >> action
  r <- required "range" range fields
  case kind of
    "ruby" -> checked ["ruby_kind", "annotation", "runs"] (Ruby r <$> required "ruby_kind" (enum [("mono", Mono), ("group", Group), ("jukugo", Jukugo)]) fields <*> required "annotation" shaped fields <*> required "runs" (array rubyRun) fields)
    "tate-chu-yoko" -> checked [] (pure (TateChuYoko r))
    "warichu" -> checked [] (pure (Warichu r))
    "formula" -> checked [] (pure (Formula r))
    "emphasis-dots" -> checked ["mark"] (EmphasisDots r <$> required "mark" scalarValue fields)
    "furiwake" -> checked ["columns", "line_gap"] (Furiwake r <$> required "columns" smallPositive fields <*> required "line_gap" nonNegative fields)
    "jidori" -> checked ["cells"] (Jidori r <$> required "cells" smallPositive fields)
    "reference-mark" -> checked ["annotation"] (ReferenceMark r <$> required "annotation" shaped fields)
    "script" -> checked (if document then ["annotation","position"] else ["annotation"]) $
      Script r <$> required "annotation" shaped fields
               <*> defaulted "position" Superscript (enum [("superscript",Superscript),("subscript",Subscript)]) fields
    _ -> Left "Unknown construct kind."

tabStop :: Json -> Either String TabStop
tabStop value = do
  fields <- object ["position", "alignment", "character"] value
  position <- required "position" positive fields
  alignment <- required "alignment" stringValue fields
  selected <- if alignment == "character" then TabCharacter <$> required "character" scalarValue fields else do
    ensure (lookup "character" fields == Nothing) "Unexpected tab character."
    enum [("start", TabStart), ("center", TabCenter), ("end", TabEnd)] (StringValue alignment)
  pure (TabStop position selected)

profiles :: [String]
profiles = ["jlreq-2020", "book-2020", "magazine-2020", "newspaper-2020", "jis-reading-2020"]

styleOptions :: [(String, [String])]
styleOptions =
  [("profile", profiles)
  , ("kinsoku.level", ["very-loose", "loose", "strict", "very-strict"])
  , ("adjustment.reduction_table", ["table-3", "table-4", "table-5"])
  , ("spacing.line_end_punctuation", ["half-em", "solid"])
  , ("spacing.line_end_full_stop_comma", ["preferred", "jis"])
  , ("spacing.line_head_opening_bracket", ["pattern-1", "pattern-2", "pattern-3"])
  , ("ruby.overhang_kana", ["kana", "jis", "any", "none"])
  , ("ruby.overhang_indent", ["permitted", "prohibited"])
  , ("ruby.alignment", ["nakatsuki", "katatsuki"])
  , ("ruby.group_distribution", ["jis", "flush"])
  , ("ruby.jukugo_layout", ["group", "phonetic"])
  , ("kinsoku.iteration_mark_at_line_head", ["prohibited", "permitted", "replaced"])
  , ("adjustment.hanging_punctuation", ["none", "hanging"])
  , ("kinsoku.grouped_numeral_before_western", ["breakable", "unbreakable"])
  , ("spacing.inseparable_kind", ["mark-family", "member"])
  , ("spacing.sentence_medial_dividing_mark", ["solid", "quarter-em"])
  , ("adjustment.japanese_latin_expansion_ceiling", ["half-em", "third-em", "rigid"])
  , ("adjustment.expansion_order", ["jis", "implementation"])
  , ("adjustment.preference", ["least-adjustment", "even-texture"])
  , ("adjustment.remainder", ["leading", "trailing"])
  , ("classification.unlisted_code_point", ["by-frame", "ideographic"])
  , ("classification.ambiguous_context", ["lowest-class", "highest-class"])
  , ("classification.grouped_numeral_qualification", ["by-width", "by-role"])
  , ("kinsoku.relaxation_mechanism", ["reclassify", "matrix"])
  ]

-- | All five profiles need both overrides when the strictest level is selected.
compatibleKinsoku :: [(String, String)] -> Bool
compatibleKinsoku settings =
  lookup "kinsoku.level" settings /= Just "very-strict" ||
    (lookup "kinsoku.grouped_numeral_before_western" settings == Just "unbreakable" &&
     lookup "kinsoku.relaxation_mechanism" settings == Just "matrix")

style :: Json -> Either String Style
style (StringValue name) = do
  ensure (name `elem` profiles) "Unknown style profile."
  pure (Style (Text.pack name) Map.empty)
style value = do
  fields <- object (map fst styleOptions) value
  settings <- traverse setting fields
  ensure (compatibleKinsoku settings) "Incompatible kinsoku settings."
  let profile = maybe "jlreq-2020" id (lookup "profile" settings)
  pure (Style (Text.pack profile) (Map.fromList [(Text.pack key, Text.pack chosen) | (key, chosen) <- settings, key /= "profile"]))
  where
    setting (key, chosen) = do
      name <- stringValue chosen
      ensure (maybe False (name `elem`) (lookup key styleOptions)) "Unknown style setting."
      pure (key, name)

-- | A ruby run uses absolute offsets for the base and local offsets for the annotation.
coveredRuns :: Set.Set Int -> Construct -> Bool
coveredRuns scalars (Ruby (Range first limit) _ annotation runs) =
  let offsets = scanl (+) 0 (map utf8Width (Text.unpack (shapedSource annotation)))
      reading = Set.fromList offsets
      valid edges (Range a b) = a < b && Set.member a edges && Set.member b edges
      covered run = first <= rangeStart (rubyBase run) && rangeEnd (rubyBase run) <= limit
                    && valid scalars (rubyBase run) && valid reading (rubyAnnotation run)
  in all covered runs
coveredRuns _ _ = True

requestValue :: Bool -> (String -> String) -> Json -> Either String Request
requestValue document describe value = do
  let field reason = either (const (Left (describe reason))) Right
  fields <- field "unexpected request field" $ object ["source", "size", "frame", "clusters", "line_extent", "breaks", "constructs", "tab_stops", "first_line_indent", "alignment", "widow_minimum_clusters", "writing_mode", "style"] value
  source <- field "request source must be a string" (required "source" stringValue fields)
  dimensions <- field "invalid request size" (required "size" (object ["inline","block"]) fields)
  width <- field "invalid size inline" (required "inline" positive dimensions)
  depth <- field "invalid size block" (required "block" positive dimensions)
  metrics <- field "invalid request frame" (required "frame" frame fields)
  clusters <- field "invalid request clusters" (required "clusters" (array cluster) fields)
  let measured = ShapedText (Text.pack source) (Size width depth) metrics clusters
  field "invalid request clusters" (validateCoverage measured)
  measure <- field "invalid line_extent" (required "line_extent" positive fields)
  let bytes = scanl (+) 0 (map utf8Width source)
      scalars = Set.fromList bytes
      limit = sum (map utf8Width source)
      internal n = n > 0 && n < limit && Set.member n scalars
      covered item = let Range a b = constructRange item
                     in a < b && Set.member a scalars && Set.member b scalars && coveredRuns scalars item
  breaks <- field "invalid breaks" (defaulted "breaks" [] (array breakValue) fields)
  ensure (all (internal . breakOffset) breaks) (describe "invalid breaks")
  items <- field "invalid constructs" (defaulted "constructs" [] (array (construct document)) fields)
  ensure (all covered items) (describe "invalid constructs")
  stops <- field "invalid tab_stops" (defaulted "tab_stops" [] (array tabStop) fields)
  indent <- field "invalid first_line_indent" (defaulted "first_line_indent" 0 nonNegative fields)
  ensure (indent < measure) (describe "invalid first_line_indent")
  alignment <- field "invalid alignment" (defaulted "alignment" Justify
    (enum [("start", Start), ("center", Center), ("end", End), ("justify", Justify)]) fields)
  widow <- field "invalid widow_minimum_clusters" (optional "widow_minimum_clusters" smallPositive fields)
  let modeReason = case lookup "writing_mode" fields of
        Just (StringValue _) -> "invalid writing_mode"
        _ -> "writing_mode must be a string"
  mode <- field modeReason (defaulted "writing_mode" HorizontalTb
    (enum [("horizontal-tb", HorizontalTb), ("vertical-rl", VerticalRl)]) fields)
  settings <- field "invalid style" (defaulted "style" (Style (Text.pack "jlreq-2020") Map.empty) style fields)
  pure (Request measured measure breaks items stops indent alignment widow mode settings)

utf8Width :: Char -> Int
utf8Width c | ord c < 0x80 = 1
            | ord c < 0x800 = 2
            | ord c < 0x10000 = 3
            | otherwise = 4

boundaries :: ShapedText -> [Int]
boundaries text =
  0 : map fst (filter (not . snd) (zip ends (Core.pairedEdges text ++ [False])))
  where ends = map (rangeEnd . clusterRange) (shapedClusters text)

adjacentDifferent :: [Unit] -> Bool
adjacentDifferent [] = True
adjacentDifferent [_] = True
adjacentDifferent (a:b:rest) = a /= b && adjacentDifferent (b:rest)

distinctPositions :: [Unit] -> Bool
distinctPositions positions = adjacentDifferent (sort positions)

clusterKeyAdmitted :: Frame -> Unit -> Bool -> Bool
clusterKeyAdmitted metricsFrame scalarCount listed = metricsFrame == Proportional || scalarCount == 1 || scalarCount == 2 && listed

validateCoverage :: ShapedText -> Either String ()
validateCoverage text = do
  let scalarBoundaries = scanl (+) 0 (map utf8Width (Text.unpack (shapedSource text)))
      scalarEnds = Set.fromList scalarBoundaries
      ranges = map clusterRange (shapedClusters text)
      ends = 0 : map rangeEnd ranges
  ensure (and (zipWith (\previous r -> previous == rangeStart r && rangeStart r < rangeEnd r && Set.member (rangeEnd r) scalarEnds) ends ranges)) "Clusters must cover UTF-8 scalars contiguously with nonempty ranges."
  ensure (sum (map (\r -> rangeEnd r - rangeStart r) ranges) == sum (map utf8Width (Text.unpack (shapedSource text)))) "Clusters must cover the entire source."

validateShaped :: ShapedText -> Either String ()
validateShaped text = do
  mapM_ validateKey (shapedClusters text)
  where
    source = prepareSource (shapedSource text)
    validateKey one = do
      let piece = preparedSlice source (clusterRange one)
      ensure (clusterKeyAdmitted (fromMaybe (shapedFrame text) (clusterFrame one)) (toInteger (Text.length piece)) (Map.member piece listings)) "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key"

validateAnnotation :: Construct -> Either String ()
validateAnnotation (Ruby (Range first limit) kind reading runs) = do
  validateShaped reading
  ensure (not (null runs)) "input.ruby-without-runs: ruby must contain at least one base-to-annotation run"
  ensure (kind /= Group || length runs == 1) "input.group-ruby-run-count: group ruby has exactly one run"
  finish <- foldM advance (first,0) runs
  ensure (finish == (limit,extent)) "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely"
  where
    extent = sum (map utf8Width (Text.unpack (shapedSource reading)))
    edges = boundaries reading
    advance (baseCursor,markCursor) (RubyRun (Range a b) (Range c e)) = do
      ensure (a == baseCursor && a < b && b <= limit) "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order"
      ensure (c == markCursor && c < e && e <= extent && c `elem` edges && e `elem` edges)
        "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation"
      pure (b,e)
validateAnnotation (Script _ mark _) = validateShaped mark
validateAnnotation (ReferenceMark _ mark) = validateShaped mark
validateAnnotation _ = pure ()

validateRequest :: Request -> Either String ()
validateRequest request = do
  validateShaped text
  ensure (requestFirstLineIndent request < requestLineExtent request) "First-line indent must be smaller than line extent."
  mapM_ validateAnnotation (requestConstructs request)
  mapM_ validateConstruct (requestConstructs request)
  ensure (all uncrossed [(constructRange left, constructRange right) | left : rest <- tails (requestConstructs request), right <- rest])
    "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross"
  ensure (all (`elem` edges) offsets) "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"
  ensure (length offsets == Set.size (Set.fromList offsets)) "input.duplicate-break: each byte offset may carry only one break kind"
  mapM_ validateFuriwake (requestConstructs request)
  ensure (all (< requestLineExtent request) positions) "input.tab-stop-outside-line: tab stops must be inside the line extent"
  ensure (distinctPositions positions) "input.duplicate-tab-stop: tab stop positions must be unique"
  ensure (all (\(start, end) -> length (filter (\o -> start <= o && o < end) tabOffsets) <= length positions) mandatorySpans)
    "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line"
  where
    text = requestText request
    source = prepareSource (shapedSource text)
    edges = boundaries text
    offsets = filter (/= 0) (map breakOffset (requestBreaks request))
    positions = map tabPosition (requestTabStops request)
    tabOffsets = [rangeStart r | one <- shapedClusters text,let r=clusterRange one,preparedSlice source r == Text.singleton '\t',not (offLineAt request (rangeStart r))]
    mandatoryEdges = 0 : sort [breakOffset b | b <- requestBreaks request, breakKind b == Mandatory, breakOffset b > 0]
    mandatorySpans = zip mandatoryEdges (drop 1 mandatoryEdges ++ [sum (map utf8Width (Text.unpack (shapedSource text)))])
    uncrossed (Range a b, Range c d) = not ((a < c && c < b && b < d) || (c < a && a < d && d < b))
    validateFuriwake (Furiwake r columns _) = do
      let inside o = rangeStart r < o && o < rangeEnd r
          ends = map (rangeEnd . clusterRange) (shapedClusters text)
      ensure (columns <= 1 + length (filter inside ends)) "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"
      ensure (length (filter inside offsets) == columns - 1) "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"
    validateFuriwake _ = pure ()
    validateConstruct value = do
      let r = constructRange value
      ensure (rangeStart r `elem` edges && rangeEnd r `elem` edges) "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"
      case value of
        Ruby _ kind _ runs -> mapM_ (validateBase kind) runs
        _ -> pure ()
    validateBase kind run = do
      let base = rubyBase run
      ensure (rangeStart base `elem` edges && rangeEnd base `elem` edges)
        "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries"
      ensure (kind /= Mono || base `elem` map clusterRange (shapedClusters text))
        "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster"

encodeResponse :: String -> Response -> String
encodeResponse identifier response = encodeEnvelope "jlreq.conformance/1" identifier (responseJson response)

encodeEnvelope :: String -> String -> Json -> String
encodeEnvelope version identifier response = render (Object [("protocol", StringValue version), ("spec", StringValue "jlreq-2020-08-11+unicode-17.0.0"), ("id", StringValue identifier), ("response", response)])

render :: Json -> String
render value = case value of
  Object fields -> "{" ++ intercalate "," [quote key ++ ":" ++ render item | (key, item) <- sortOn fst fields] ++ "}"
  Array values -> "[" ++ intercalate "," (map render values) ++ "]"
  StringValue contents -> quote contents
  Number number -> show number
  OtherNumber literal -> literal
  Boolean True -> "true"
  Boolean False -> "false"
  Null -> "null"

quote :: String -> String
quote contents = '\x22' : concatMap escaped contents ++ "\""
  where
    escaped '\x22' = "\\\""
    escaped '\\' = "\\\\"
    escaped '\b' = "\\b"
    escaped '\t' = "\\t"
    escaped '\n' = "\\n"
    escaped '\f' = "\\f"
    escaped '\r' = "\\r"
    escaped c | ord c < 32 = let digits = showHex (ord c) "" in "\\u" ++ replicate (4 - length digits) '0' ++ digits
              | otherwise = [c]

unitJson :: Unit -> Json
unitJson = Number . max (-2147483648) . min 2147483647

indexJson :: Int -> Json
indexJson = Number . toInteger

rangeJson :: Range -> Json
rangeJson (Range start end) = Array [indexJson start, indexJson end]

sizeJson :: Size -> Json
sizeJson (Size inline block) = Object [("inline", unitJson inline), ("block", unitJson block)]

frameJson :: Frame -> Json
frameJson FullEm = StringValue "full-em"
frameJson Proportional = StringValue "proportional"
frameJson HalfEm = StringValue "half-em"

writingJson :: WritingMode -> Json
writingJson HorizontalTb = StringValue "horizontal-tb"
writingJson VerticalRl = StringValue "vertical-rl"

transformJson :: Transform -> Json
transformJson Identity = StringValue "identity"
transformJson RotateClockwise = StringValue "rotate-clockwise"
transformJson TateChuYokoTransform = StringValue "tate-chu-yoko"

responseJson :: Response -> Json
responseJson (Refusal r) = Object [("refusal", Object [("code", StringValue "input.break-inside-construct"), ("range", rangeJson r)])]
responseJson (Layout outputLines diagnostics) = Object [("lines", Array (map lineJson outputLines)), ("diagnostics", Array (map diagnosticJson diagnostics))]

lineJson :: Line -> Json
lineJson line = Object [("range", rangeJson (lineRange line)), ("inline_origin", unitJson (lineInlineOrigin line)), ("block_origin", unitJson (lineBlockOrigin line)), ("inline_extent", unitJson (lineInlineExtent line)), ("block_extent", unitJson (lineBlockExtent line)), ("clusters", Array (map placementJson (lineClusters line))), ("attachments", Array (map attachmentJson (lineAttachments line))), ("trims", Array (map trimJson (lineTrims line)))]

placementJson :: Placement -> Json
placementJson placement = Object [("origin", originJson (placementOrigin placement)), ("range", rangeJson (placementRange placement)), ("inline", unitJson (placementInline placement)), ("block", unitJson (placementBlock placement)), ("advance", unitJson (placementAdvance placement)), ("size", sizeJson (placementSize placement)), ("frame", frameJson (placementFrame placement)), ("writing_mode", writingJson (placementWritingMode placement)), ("transform", transformJson (placementTransform placement))]

originJson :: Origin -> Json
originJson (ClusterOrigin index) = Object [("cluster", indexJson index)]
originJson (ConstructOrigin index) = Object [("construct", indexJson index)]

attachmentJson :: Attachment -> Json
attachmentJson attachment = Object [("construct", indexJson (attachmentConstruct attachment)), ("range", rangeJson (attachmentRange attachment)), ("inline", unitJson (attachmentInline attachment)), ("block", unitJson (attachmentBlock attachment)), ("advance", unitJson (attachmentAdvance attachment)), ("size", sizeJson (attachmentSize attachment)), ("writing_mode", writingJson (attachmentWritingMode attachment)), ("transform", transformJson (attachmentTransform attachment)), ("symbol", maybe Null (StringValue . (: [])) (attachmentSymbol attachment))]

trimJson :: Trim -> Json
trimJson trim = Object [("cluster", indexJson (trimCluster trim)), ("amount", unitJson (trimAmount trim)), ("side", StringValue (case trimSide trim of Before -> "before"; After -> "after")), ("rule", StringValue (Text.unpack (trimRule trim)))]

diagnosticJson :: Diagnostic -> Json
diagnosticJson diagnostic = Object [("code", StringValue (Text.unpack (diagnosticCode diagnostic))), ("severity", StringValue (case diagnosticSeverity diagnostic of Info -> "info"; Warning -> "warning"; Error -> "error")), ("range", maybe Null rangeJson (diagnosticRange diagnostic)), ("jlreq", StringValue (Text.unpack (diagnosticJlreq diagnostic)))]
