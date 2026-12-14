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
        matchesGrid grid && if grid == Null
          then null spreads && all (exactFields [("block_id",hasText),("line",suiteLine)]) rows
          else isJust (recordedLayout spreads rows)
      _ -> False
  where
    diagnostic = exactFields [("block_id",hasText), ("diagnostic",suiteDiagnostic)]
    matchesGrid grid = case (lookup "page" body, lookup "writing_mode" body) of
      (Nothing, _) -> grid == Null
      (_, Just (StringValue mode)) -> case pageGeometry body mode of
        Right (_, actual, _) -> render grid == render actual
        Left _ -> validDimensions grid
      _ -> validDimensions grid
    validDimensions grid = grid == Null ||
      exactFields [(name, isRight . positive) | name <- ["width","height","line_extent"]] grid
suiteDocument _ _ = False

recordedRefusal :: Check
recordedRefusal value@(Object fields) =
  let validRange = case lookup "code" fields of
        Just (StringValue "input.break-inside-construct") -> orderedOffsets (<=)
        Just (StringValue "layout.heading-does-not-fit") -> orderedOffsets (\start _ -> start == 0)
        Just (StringValue name)
          | name `elem` ["layout.footnote-does-not-fit","layout.line-does-not-fit"] -> orderedOffsets (<)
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
  (_,_,_,prior) <- foldM recordedRow (Set.empty,Set.empty,Set.empty,Nothing) rows
  guard (maybe True (\(_,_,_,_,later) -> later == Null) prior)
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
      (at,remaining) <- foldM (columnPart n) (cursor,rest) (zip [0..] cols)
      pure (n+1,side,at,remaining)
    pagePart _ _ _ = Nothing
    columnPart n (cursor,rest) (i,Object fields) = do
      Array [Number a, Number b] <- lookup "lines" fields
      guard (length fields == 2 && lookup "index" fields == Just (Number i) && a == cursor && a < b)
      let (group,remaining) = genericSplitAt (b-a) rest
          belongs (Object row) = lookup "page" row == Just (Number n) && lookup "column" row == Just (Number i)
          belongs _ = False
      guard (toInteger (length group) == b-a && all belongs group)
      pure (b,remaining)
    columnPart _ _ _ = Nothing

type SuiteMark = (String,Integer)
type SuitePart = (String,SuiteMark,Integer,Json,Json)
type SuiteNotes = (Set.Set SuiteMark,Set.Set String,Set.Set String,Maybe SuitePart)

recordedRow :: SuiteNotes -> Json -> Maybe SuiteNotes
recordedRow state@(marks,body,ids,prior) (Object row) = do
  StringValue key <- lookup "block_id" row
  page <- lookup "page" row
  col <- lookup "column" row
  Number top <- lookup "y" row
  guard (not (null key) && isRight (nonNegative (Number top)) && maybe False (isRight . nonNegative) (lookup "x" row))
  let at = Array [page,col]
  case (lookup "illustration" row, lookup "table" row) of
    (Just plate,_) -> guard (length row == 6 && suitePicture plate) >> pure state
    (_,Just table) -> guard (length row == 6 && suiteTable table) >> pure state
    _ -> do
      field@(Object line) <- lookup "line" row
      let note = lookup "footnote" row
          measure = lookup "measure" row
      guard (suiteLine field && maybe True (isRight . positive) measure &&
             length row == 6 + fromEnum (isJust note) + fromEnum (isJust measure))
      case note of
        Nothing -> do
          guard (Set.notMember key ids && maybe True (\(_,_,_,here,_) -> here /= at) prior)
          Array clusters <- lookup "clusters" line
          let starts = [(key,a) | Object cell <- clusters, Just (Array [Number a,_]) <- [lookup "range" cell]]
          pure (Set.union marks (Set.fromList starts),Set.insert key body,ids,prior)
        Just (Object fields) -> do
          Array [Number a,Number b] <- lookup "range" line
          mark@(Object anchor) <- lookup "anchor" fields
          StringValue target <- lookup "block_id" anchor
          Number byte <- lookup "offset" anchor
          before <- lookup "previous" fields
          later <- lookup "next" fields
          rule <- lookup "rule" fields
          let link = (target,byte)
              first = maybe True (\(_,_,_,here,_) -> here /= at) prior
          guard (length fields == 4 && suiteMark mark && suiteAddress before && suiteAddress later &&
                 (if first then recordedRule top rule else rule == Null))
          case prior of
            Just (old,ref,end,here,after) | old == key ->
              guard (ref == link && end == a && after == (if first then at else Null) &&
                     before == (if first then here else Null))
            _ -> guard (maybe True (\(_,_,_,_,after) -> after == Null) prior && a == 0 && before == Null &&
                        Set.notMember key body && Set.notMember key ids && Set.member link marks)
          pure (marks,body,Set.insert key ids,Just (key,link,b,at,later))
        _ -> Nothing
recordedRow _ _ = Nothing

recordedRule :: Integer -> Check
recordedRule top value@(Object fields) =
  case (lookup "y" fields, lookup "thickness" fields) of
    (Just (Number y),Just (Number depth)) ->
      y + depth <= top && exactFields [("x",isRight . nonNegative),("y",isRight . nonNegative),
        ("length",isRight . positive),("thickness",isRight . positive)] value
    _ -> False
recordedRule _ _ = False

suiteResponse :: Check
suiteResponse value =
  exactFields [("lines",everyItem suiteLine),("diagnostics",everyItem suiteDiagnostic)] value ||
  exactFields [("refusal",exactFields
    [ ("code",oneOfNames ["input.break-inside-construct"]), ("range",orderedOffsets (<=)) ])] value

paragraphRequest :: Json -> Either String Request
paragraphRequest = paragraphAt id

paragraphAt :: (String -> String) -> Json -> Either String Request
paragraphAt describe body = do
  request <- requestValue describe body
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
  ensure (null noteValues || maybe False (not . verticalPage) plan) (explain "a footnote requires a horizontal page")
  footnotes <- traverse (readFootnote explain measure) noteValues
  pictures <- items "illustrations"
  ensure (null pictures || isJust plan) (explain "an illustration requires a page")
  figures <- traverse (field "invalid illustration" . readPicture) pictures
  tableValues <- items "tables"
  ensure (null tableValues || isJust plan) (explain "a table requires a page")
  tables <- traverse (field "invalid table" . readTable) tableValues
  ensure (isJust plan || all (\(_, heading, _) -> heading == Nothing) paragraphs)
    (explain "a block heading needs a page grid")
  let ids = [key | (key,_,_) <- paragraphs] ++ map noteKey footnotes ++ map plateId figures ++ map tableId tables
  ensure (length ids == Set.size (Set.fromList ids)) "duplicate block identifier"
  let marks = Set.fromList [(key,rangeStart (clusterRange c)) | (key,_,req) <- paragraphs, c <- shapedClusters (requestText req)]
  ensure (all (\p -> Set.member (plateTarget p,plateOffset p) marks) figures) "an illustration must reference the start of a body cluster"
  ensure (all (\t -> Set.member (tableTarget t,tableByte t) marks) tables) "a table must reference the start of a body cluster"
  ensure (all (\n -> Set.member (noteTarget n,noteByte n) marks) footnotes) "a footnote must reference the start of a body cluster"
  mapM_ (\(_,_,request) -> validateRequest request) paragraphs
  mapM_ (validateRequest . noteRequest) footnotes
  result <- case (footnotes,plan) of
    (_,Just settings) | any (isJust . wrapSpec) figures ->
      paginatedResponse compose settings grid paragraphs figures footnotes tables
    (_,Just settings) | not (null paragraphs) ->
      paginatedResponse compose settings grid paragraphs figures footnotes tables
    ([],Just settings) | not (null figures && null tables) -> composeNotes compose settings grid paragraphs [] figures tables
    ([],Nothing) | not (null tables) -> Left "a table requires a page"
    ([],Nothing) | not (null figures) -> Left "an illustration requires a page"
    ([],_) -> assemble plan grid 0 0 [] [] paragraphs
    (_,Just settings) | not (verticalPage settings) -> do
      composeNotes compose settings grid paragraphs footnotes figures tables
    _ -> Left "A footnote needs a horizontal page."
  pure (labelDocument plan result)
  where
    assemble plan grid start slot rows notes [] =
      let ordered = reverse (balanceEnding plan start slot rows)
          spreads = maybe [] (\settings -> documentSpreads settings ordered) plan
      in Right (Object [("grid", grid), ("lines", Array (map snd ordered)), ("spreads", Array spreads), ("diagnostics", Array (reverse notes))])
    assemble plan grid start slot rows notes ((key, heading, request):rest) =
      let refusal code r = Right (Object [("refusal", Object [("block_id", StringValue key), ("code", StringValue code), ("range", rangeJson r)])])
          sourceEnd = sum (map utf8Width (Text.unpack (shapedSource (requestText request))))
      in case compose request of
        Left (EngineError message) -> Left (Text.unpack message)
        Right (Refusal r) -> refusal "input.break-inside-construct" r
        Right (Layout ls ds) ->
          let newNotes = [Object [("block_id", StringValue key), ("diagnostic", diagnosticJson one)] | one <- ds]
          in case placeBlock plan slot key heading ls of
            Nothing -> refusal "layout.heading-does-not-fit" (Range 0 sourceEnd)
            Just (next, placed) ->
              let begin = maybe start (const next) heading
                  prior = case heading of
                    Just (Heading _ _ b) | b `elem` [NewPage, Recto, Verso] -> balanceEnding plan start slot rows
                    _ -> rows
              in assemble plan grid begin next (reverse placed ++ prior) (reverse newNotes ++ notes) rest

data HeadingStart = Automatic | NewColumn | NewPage | Recto | Verso deriving Eq
data Heading = Heading Integer Bool HeadingStart deriving Eq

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

measuredBlock :: (String -> String) -> String -> Unit -> Json -> Either String (String, Maybe Heading, Request)
measuredBlock explain mode measure input = do
  let field name = documentField (explain name)
  block <- field "invalid block" $ object ["kind", "id", "text", "line_span", "even_page_end", "break_before"] input
  kind <- field "invalid block" (required "kind" stringValue block)
  heading <- field "invalid block" $ case kind of
    "paragraph" -> Nothing <$ object ["kind", "id", "text"] input
    "heading" -> do
      slots <- required "line_span" positive block
      moveEven <- defaulted "even_page_end" False (enum [("keep",False),("move",True)]) block
      boundary <- defaulted "break_before" Automatic (enum [("auto",Automatic),("column",NewColumn),("page",NewPage),("recto",Recto),("verso",Verso)]) block
      pure (Just (Heading slots moveEven boundary))
    _ -> Left "Unknown block kind."
  key <- field "invalid block id" (required "id" stringValue block)
  ensure (not (null key)) (explain "invalid block id")
  fields <- field "invalid block text" (required "text" textFields block)
  request <- requestValue explain (Object (("writing_mode", StringValue mode) : ("line_extent", Number measure) : fields))
  pure (key, heading, request)
  where
    textFields (Object fields) = do
      ensure (all ((`notElem` ["line_extent", "writing_mode"]) . fst) fields) "Conflicting document settings."
      pure fields
    textFields _ = Left "Invalid block text."

data LabelEdge = TopOuter | TopCenter | BottomOuter | BottomCenter | ForeEdge deriving Eq

data PageCopy = PageCopy
  { oddTitle :: Maybe (String,Size), evenTitle :: Maybe (String,Size), numeralSize :: Maybe Size
  , headEdge :: LabelEdge, numberEdge :: LabelEdge, marginGap :: Maybe Unit
  , insetLabels :: Maybe Bool, narrowPair :: Bool }

readPageCopy :: Json -> Either String PageCopy
readPageCopy value = do
  fields <- object ["odd_head","even_head","page_number","head_position","number_position","gap","inset","pair_spacing"] value
  recto <- optional "odd_head" title fields
  verso <- optional "even_head" title fields
  folio <- optional "page_number" size fields
  ensure (isJust recto || (not (isJust verso) && isJust folio)) "missing running head"
  PageCopy recto verso folio <$> defaulted "head_position" TopOuter edge fields
    <*> defaulted "number_position" BottomOuter edge fields <*> optional "gap" nonNegative fields
    <*> optional "inset" flag fields <*> defaulted "pair_spacing" False spacing fields
  where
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
      spanI = (pageColumns grid - 1) * columnStep grid + pageMeasure grid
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

labelDocument :: Maybe PageGrid -> Json -> Json
labelDocument (Just grid) result@(Object fields)
  | Just copy <- pageCopy grid, Just (Array rows) <- lookup "lines" fields =
      let leaf item@(Object page)
            | Just (Number number) <- lookup "number" page, Just (Array (_:_)) <- lookup "columns" page =
              maybe (Left number) (Right . Object . (++ page)) (printLabels grid copy number)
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

data PageGrid = PageGrid
  { verticalPage :: Bool, pageColumns :: Integer, columnLines :: Integer
  , columnStep :: Unit, lineStep :: Unit, pageEm :: Unit, pageMeasure :: Unit
  , orphanLines :: Int, widowLines :: Int, pageCopy :: Maybe PageCopy }

type PlacedRow = (Integer, Json)

headingFirst :: PageGrid -> Integer -> Heading -> Maybe Integer
headingFirst grid start (Heading slots moveEven boundary) = do
  let cap = columnLines grid
      fits i = let (col, slot) = i `divMod` cap
                   keep = verticalPage grid && pageColumns grid == 1 && odd col && not moveEven
               in slot + slots < cap || (slot + slots == cap && keep)
      initial = headingStart grid start boundary
      first = if fits initial || boundary /= Automatic then initial else initial + cap - initial `mod` cap
  guard (fits first)
  pure first

placeBlock :: Maybe PageGrid -> Integer -> String -> Maybe Heading -> [Line] -> Maybe (Integer, [PlacedRow])
placeBlock plan start key heading ls =
  let fields one = [("block_id", StringValue key), ("line", lineJson one)]
      after = start + toInteger (length ls)
  in case plan of
    Nothing -> Just (after, [(0, Object (fields one)) | one <- ls])
    Just grid ->
      let step = lineStep grid
          cap = columnLines grid
          cols = pageColumns grid
          gap = step - pageEm grid
          position ordinal at depth one =
            let (page, column) = ordinal `divMod` cols
                inline = column * columnStep grid
                (x, y) = if verticalPage grid then (cap * step - gap - at - depth, inline) else (inline, at)
                values = [("page", Number (page + 1)), ("column", Number column), ("x", Number x), ("y", Number y)]
            in (ordinal, Object (values ++ fields one))
          normal i = position (i `div` cap) ((i `mod` cap) * step) (pageEm grid)
      in case heading of
        Nothing -> Just (after, zipWith normal [start..] ls)
        Just title@(Heading slots _ _) -> do
          first <- headingFirst grid start title
          let sizes = map lineBlockExtent ls
              spare = slots * step - sum (map (+ gap) sizes)
              begin = first `mod` cap * step + spare `div` 2
              offsets = scanl (+) begin (map (+ gap) sizes)
              placed = zipWith3 (position (first `div` cap)) offsets sizes ls
          guard (not (null ls) && all (>0) sizes && spare >= 0)
          pure (first + slots, placed)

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

data PageItem = TextLine String Line | Title String Heading [Line] Int
  | NoteLine Footnote Line | Plate Picture | GridTable Dividable

data Column = Column Integer Integer Unit [Row] [PlacedRow] (Maybe Picture)

pageItems :: [(String,Maybe Heading,Request)] -> Map.Map String [Line] -> [Footnote] -> [Picture] -> [Dividable] -> [PageItem]
pageItems paragraphs layouts notes figures tables =
  let marks = [(noteTarget n,(noteByte n,[NoteLine n ln | ln <- rows (noteKey n)])) | n <- notes]
           ++ [(plateTarget p,(plateOffset p,[Plate p])) | p <- figures]
           ++ [(tableTarget t,(tableByte t,[GridTable t])) | t <- tables]
      groups = Map.fromListWith (++) [(key,[item]) | (key,item) <- reverse marks]
      rows key = Map.findWithDefault [] key layouts
      body _ _ [] = []
      body key pending (ln:rest) =
        let (here,later) = span ((< rangeEnd (lineRange ln)) . fst) pending
        in TextLine key ln : concatMap snd here ++ body key later rest
      block (key,heading,request) =
        let refs = sortOn fst (Map.findWithDefault [] key groups)
            bytes = sum (map utf8Width (Text.unpack (shapedSource (requestText request))))
        in case heading of
          Just title -> Title key title (rows key) bytes : concatMap snd refs
          Nothing -> body key refs (rows key)
  in concatMap block paragraphs

combinedRows :: PageGrid -> [PageItem] -> Either (String,String,Range) [PlacedRow]
combinedRows grid = walk (Column 0 0 capacity [] [] Nothing)
  where
    cap = columnLines grid
    step = lineStep grid
    gap = step - pageEm grid
    capacity = cap * step - gap
    used n = if n == 0 then 0 else n*step-gap
    cells n = 1+(n+gap-1) `div` step
    edge (Column _ _ space notes _ _) = if null notes then space else space-gap
    address n = Array [Number (n `div` pageColumns grid+1),Number (n `mod` pageColumns grid)]
    position ordinal at depth inset fields =
      let (page,column) = ordinal `divMod` pageColumns grid
          inline = column * columnStep grid + inset
          (x,y) = if verticalPage grid then (capacity-at-depth,inline) else (inline,at)
      in (ordinal,Object ([("page",Number (page+1)),("column",Number column),("x",Number x),("y",Number y)] ++ fields))
    picture ordinal at pic kind =
      let Size width depth = plateSize pic
          mark = Object [("block_id",StringValue (plateTarget pic)),("offset",indexJson (plateOffset pic))]
          meta = Object [("anchor",mark),("size",sizeJson (plateSize pic)),("placement",StringValue kind)]
      in position ordinal at depth ((pageMeasure grid-width) `div` 2)
           [("block_id",StringValue (plateId pic)),("illustration",meta)]
    finish (Column ordinal _ _ notes acc _) = reverse (renderColumn grid ordinal [] notes) ++ acc
    advance state@(Column ordinal _ _ _ _ pending) =
      let next = ordinal+1
          prior = finish state
      in case pending of
        Nothing -> Column next 0 capacity [] prior Nothing
        Just pic -> Column next (cells (sizeBlock (plateSize pic))) capacity []
                    (picture next 0 pic "next-column":prior) Nothing
    walk state = scanItems state []
    scanItems state@(Column _ _ _ _ _ (Just _)) _ [] = walk (advance state) []
    scanItems state _ [] = Right (reverse (finish state))
    scanItems state@(Column ordinal slot space notes acc pending) trail allItems@(event:rest) = case event of
      TextLine key ln ->
        let depth = lineBlockExtent ln
            after = slot + cells depth
            row = position ordinal (slot*step) depth 0 [("block_id",StringValue key),("line",lineJson ln)]
        in if depth <= 0 || depth > capacity then Left (key,"layout.line-does-not-fit",lineRange ln)
           else if after > cap || used after > edge state then walk (advance state) allItems
           else scanItems (Column ordinal after space notes (row:acc) pending) ((slot,event):trail) rest
      NoteLine note ln ->
        let depth = lineBlockExtent ln
            cost = depth + (depth+1) `div` 2
            after = space - cost - (if null notes then 2 else 0)
            key = noteKey note
        in if depth <= 0 || cost+2 > capacity || noteIndent note >= pageMeasure grid
           then Left (key,"layout.footnote-does-not-fit",lineRange ln)
           else if after < used slot + (if slot == 0 then 0 else gap) then walk (advance state) allItems
           else walk (Column ordinal slot after (Row key ln (Just note):notes) acc pending) rest
      _ | Just _ <- pending -> walk (advance state) allItems
      Title key title ls bytes ->
        case placeBlock (Just grid) (ordinal*cap+slot) key (Just title) ls of
          Nothing -> Left (key,"layout.heading-does-not-fit",Range 0 bytes)
          Just (end,placed) ->
            let dest = (end-1) `div` cap
                after = end - dest*cap
            in if dest /= ordinal then walk (Column dest after capacity [] (reverse placed ++ finish state) Nothing) rest
               else if not (null notes) && used after >= edge state then walk (advance state) allItems
               else walk (Column ordinal after space notes (reverse placed ++ acc) Nothing) rest
      Plate pic ->
        let Size width depth = plateSize pic
            room = max 0 (edge state - slot*step)
            reserved = cells depth
            at = slot*step + (min room (used reserved)-depth) `div` 2
        in if width > pageMeasure grid || depth > capacity then Left (plateId pic,"layout.illustration-does-not-fit",Range 0 0)
           else if depth > room && room * outsideWeight pic >= (depth-room) * insideWeight pic
             then displace state pic trail acc [] rest
           else if depth > room then walk (Column ordinal slot space notes acc (Just pic)) rest
           else walk (Column ordinal (slot+reserved) space notes (picture ordinal at pic "after-reference":acc) Nothing) rest
      GridTable item -> fragment state item 0 (tableRows item) rest
    displace state@(Column ordinal slot space notes acc _) pic trail rows moved rest =
      let at = edge state - sizeBlock (plateSize pic)
      in case (trail,rows) of
        ((before,event):earlier,_:prior)
          | before*step <= at ->
              let here = picture ordinal at pic "column-foot"
              in walk (advance (Column ordinal before space notes (here:prior) Nothing)) (event:moved ++ rest)
          | otherwise -> displace state pic earlier prior (event:moved) rest
        _ -> walk (Column ordinal slot space notes acc (Just pic)) rest
    fragment state@(Column ordinal slot space notes acc _) item start remaining rest =
      let page = ordinal `div` pageColumns grid + 1
          at = if slot == 0 then 0 else used slot + fromMaybe gap (tableGap item)
          caption = if start == 0 then tableCaption item else 0
          shown = start == 0 || everyHeader item || not (verticalPage grid) || even page
          header = if shown then tableHeader item else 0
          room = edge state - at - caption - header
          (end,unused,tailRows) = takeRows room start remaining
          depth = edge state - at - unused
          lastPart = null tailRows
          mark = Object [("block_id",StringValue (tableTarget item)),("offset",indexJson (tableByte item))]
          dataFields = Object [("anchor",mark),("rows",Array [Number start,Number end]),
            ("size",sizeJson (Size (tableWidth item) depth)),("header",Boolean (header > 0)),
            ("caption",Boolean (caption > 0)),("leading_rule",Boolean True),
            ("trailing_rule",Boolean (bothRules item || lastPart)),
            ("previous",if start == 0 then Null else address (ordinal-1)),
            ("next",if lastPart then Null else address (ordinal+1))]
          part = position ordinal at depth 0 [("block_id",StringValue (tableId item)),("table",dataFields)]
          placed = Column ordinal (cells (at+depth)) space notes (part:acc) Nothing
      in if tableWidth item > pageMeasure grid || (end == start && slot == 0 && null notes)
         then Left (tableId item,"layout.table-does-not-fit",Range 0 0)
         else if end == start then fragment (advance state) item start remaining rest
         else if lastPart then walk placed rest
         else fragment (advance placed) item end tailRows rest
    takeRows space index (h:hs) | h <= space = takeRows (space-h) (index+1) hs
    takeRows space index hs = (index,space,hs)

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

type Strip = (Integer,Integer,Maybe (Unit,Unit))
type PageState = (Integer,Integer,Int,[Strip],[Int],Unit,Bool,Maybe Unit,Bool)
data PageCut = PageCut Int Int Integer Integer Unit Unit [(Picture,Integer)] [(Integer,Row)] [PlacedRow]
type PathCost = (Unit,Unit,Unit)
type PagePath = (PathCost,[(Int,PageCut)])

lineStrip :: PageGrid -> [Picture] -> PageState -> (Int,Int,Unit) -> Maybe (PageState,PageCut)
lineStrip grid pictures (column,slot,totalLines,active,thresholds,_,_,room,_) (first,after,depth) = do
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
        in (stop,open ++ [(edge,stop,interval)],added ++ [(item,edge)])
      firstFree = maximum (slot:[end | (_,end,_) <- active])
      released = [item | item <- pictures, first <= plateOffset item, plateOffset item < after]
      (bottom,bands,new) = foldl reserve (firstFree,active,[]) released
      seek at =
        let stop = at + slots depth
            fit edges [] = Right edges
            fit edges@(left,right) ((a,b,limits):rest)
              | b <= at || stop <= a = fit edges rest
              | Just (lo,hi) <- limits, max left lo < min right hi = fit (max left lo,min right hi) rest
              | otherwise = Left b
        in if stop > capacity then Nothing else case fit (0,width) bands of
          Left b -> seek b
          Right (lo,hi) -> Just ((column,stop,totalLines+1,filter (\(_,b,_) -> stop < b) bands,filter (> totalLines+1) thresholds,0,False,room,False),
                                  PageCut first after column at lo (hi-lo) new [] [])
  if bottom > capacity then Nothing else seek slot

titleStrip :: PageGrid -> Heading -> PageState -> (Int,Int,Unit) -> Bool -> Maybe (PageState,PageCut)
titleStrip grid title@(Heading slots _ _) (column,slot,total,bands,limits,prior,_,room,_) (s,e,depth) final = do
  let cap = columnLines grid
      used = maximum (slot:[end | (_,end,_) <- bands])
      taken = prior + depth + lineStep grid - pageEm grid
  first <- headingFirst grid (column*cap+used) title
  guard (depth > 0 && taken <= slots*lineStep grid)
  let (ordinal,at) = first `divMod` cap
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

releaseNotes :: PageGrid -> [(Int,Row)] -> (PageState,PageCut) -> Maybe (PageState,PageCut,Unit)
releaseNotes grid marks (state@(base,slot,total,bands,limits,_,_,room,_),cut@(PageCut s e col at inset width images _ _)) = do
  let used = maximum (slot:[end | (_,end,_) <- bands])
      reserve (ordinal,edge,left,price,placed) row@(Row _ line _) =
        let after = fromMaybe (columnDepth grid) left - noteDepth (not (isJust left)) line
            slack = vacancy grid edge left
        in if vacancy grid edge (Just after) >= 0
           then (ordinal,edge,Just after,price,(ordinal,row):placed)
           else (ordinal+1,0,Just (columnDepth grid - noteDepth True line),price+slack*slack,(ordinal+1,row):placed)
      released = [row | (offset',row) <- marks, s <= offset', offset' < e]
  guard (vacancy grid used room >= 0)
  case released of
    [] -> pure (state,cut,0)
    _ -> let (dest,_,space,charge,items) = foldl reserve (base,used,room,0,[]) released
             (next,active) = if dest == base then (slot,bands) else (0,[])
         in pure ((dest,next,total,active,limits,0,False,space,False),
                  PageCut s e col at inset width images (reverse items) [],charge)

releaseTables :: PageGrid -> [Dividable] -> (PageState,PageCut,Unit) -> Either (Int,String) (PageState,PageCut,Unit)
releaseTables grid tables original@(state,cut,initial) =
  let (column,slot,total,bands,limits,_,_,room,_) = state
      PageCut s e origin row inset width images notes entries = cut
      marked = [table | table <- tables, s <= tableByte table, tableByte table < e]
      cap = columnLines grid
      cols = pageColumns grid
      step = lineStep grid
      gap = step-pageEm grid
      used = maximum (slot:[end | (_,end,_) <- bands])
      address n = Array [Number (n `div` cols+1),Number (n `mod` cols)]
      advance (ordinal,at,free,price,placed) =
        let slack = max 0 (vacancy grid at free)
        in (ordinal+1,0,Nothing,price+slack*slack,placed)
      consume space index (h:hs) | h <= space = consume (space-h) (index+1) hs
      consume space index hs = (index,space,hs)
      insert here (order,item) = maybe (Left (order,tableId item)) Right (fragment here item 0 (tableRows item))
      fragment here@(ordinal,at,free,price,placed) item start rows =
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
            fields = Object [("anchor",mark),("rows",Array [Number start,Number end]),
              ("size",sizeJson (Size (tableWidth item) depth)),("header",Boolean (header > 0)),
              ("caption",Boolean (caption > 0)),("leading_rule",Boolean True),
              ("trailing_rule",Boolean (bothRules item || lastPart)),
              ("previous",if start == 0 then Null else address (ordinal-1)),
              ("next",if lastPart then Null else address (ordinal+1))]
            inline = col*columnStep grid
            (x,y) = if verticalPage grid then (columnDepth grid-top-depth,inline) else (inline,top)
            entry = (ordinal,Object [("page",Number (page+1)),("column",Number col),("x",Number x),("y",Number y),
                                    ("block_id",StringValue (tableId item)),("table",fields)])
            next = (ordinal,(top+depth+gap+step-1) `div` step,free,price,entry:placed)
        in if at >= cap || end == start then
             if at == 0 && not (isJust free) then Nothing else fragment (advance here) item start rows
           else if lastPart then Just next else fragment (advance next) item end later
  in if null marked then Right original else do
    (dest,after,left,fee,parts) <- foldM insert (column,used,room,initial,[]) (zip [0..] marked)
    pure ((dest,after,total,[],limits,0,False,left,dest /= origin),
          PageCut s e origin row inset width images notes (entries ++ reverse parts),fee)

type Trail = [(Integer,Int,Int)]
type SpreadState = (PageState,Trail,Maybe Integer)

plateEntry :: PageGrid -> Picture -> Integer -> Integer -> String -> PlacedRow
plateEntry grid pic ordinal top wherePlaced =
  let (page,col) = ordinal `divMod` pageColumns grid
      Size breadth height = plateSize pic
      inline = col * columnStep grid + (pageMeasure grid - breadth) `div` 2
      (x,y) = if verticalPage grid then (columnDepth grid - top - height,inline) else (inline,top)
      mark = Object [("block_id",StringValue (plateTarget pic)),("offset",indexJson (plateOffset pic))]
      meta = Object [("anchor",mark),("size",sizeJson (plateSize pic)),("placement",StringValue wherePlaced)]
  in (ordinal,Object [("page",Number (page+1)),("column",Number col),("x",Number x),("y",Number y),
                       ("block_id",StringValue (plateId pic)),("illustration",meta)])

type PlateFlow = (SpreadState,Unit,[PlacedRow],Maybe Integer)

enterBooking :: PageGrid -> PlateFlow -> PlateFlow
enterBooking grid (((col,slot,total,bands,limits,_,_,room,_),_,Just next),fee,rows,shift) =
  let used = maximum (slot:[end | (_,end,_) <- bands])
      slack = max 0 (vacancy grid used room)
  in (((col+1,next,total,[],limits,0,False,Nothing,True),[],Nothing),fee+slack*slack,rows,shift)
enterBooking _ flow = flow

placePlate :: PageGrid -> Int -> Bool -> PlateFlow -> Picture -> PlateFlow
placePlate grid index final flow pic =
  let (((col,slot,total,bands,limits,prior,keep,room,split),trail,_),fee,parts,shift) = enterBooking grid flow
      step = lineStep grid
      gap = step - pageEm grid
      height = sizeBlock (plateSize pic)
      slots = (height+gap+step-1) `div` step
      used = maximum (slot:[end | (_,end,_) <- bands])
      bottom = maybe (columnDepth grid) (max 0 . subtract gap) room
      free = max 0 (bottom - used*step)
      top = used*step + (min (slots*step-gap) free-height) `div` 2
      draw ordinal at placement = plateEntry grid pic ordinal at placement : parts
      moves = free*outsideWeight pic >= (height-free)*insideWeight pic
      enough (at,_,_) = bottom-at*step >= height
      endSlot = used + slots
      penalty = 1000000000
      next = (((col,slot,total,bands,limits,prior,keep,room,split),[],Just slots),
              fee,draw (col+1) 0 "next-column",shift)
  in if height <= free
    then (((col,endSlot,total,[],limits,prior,keep && endSlot < columnLines grid,room,split),[],Nothing),
          fee,draw col top "after-reference",shift)
    else case filter enough trail of
      (at,source,before):_ | moves ->
        let short = length [() | (n,i,_) <- trail, n >= at, i == source] < widowLines grid
            open = source == index && not final
            untilLine = before + widowLines grid
            pending = [untilLine | before > 0 && open && untilLine > total] ++ limits
            orphan = if before > 0 && before < orphanLines grid then penalty else 0
            widow = if before > 0 && not open && short then penalty else 0
        in (((col+1,used-at,total,[],pending,prior,keep,Nothing,split),[],Nothing),
            fee+orphan+widow,draw col (bottom-height) "column-foot",Just at)
      _ -> next

moveSuffix :: Integer -> Maybe Integer -> [(Int,PageCut)] -> [(Int,PageCut)]
moveSuffix _ Nothing rows = rows
moveSuffix ordinal (Just start) rows =
  let relocate (i,PageCut s e col at x w pics notes entries)
        | col == ordinal && at >= start = (i,PageCut s e (col+1) (at-start) x w pics notes entries)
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

pageSearch :: PageGrid -> [(String,Maybe Heading,Request)] -> [Picture] -> Map.Map String [(Int,Row)] -> [Dividable] -> Set.Set Int -> Either (Int,Maybe String) [[PageCut]]
pageSearch grid paragraphs figures registrations tables widows = do
  steps <- visit (Set.singleton (zero,(0,0),initial)) (Map.singleton ((0,0),initial) [(zero,[])]) Nothing
  let bySource = Map.fromListWith (++) [(index,[cut]) | (index,cut) <- reverse steps]
  pure [Map.findWithDefault [] i bySource | i <- Map.keys sources]
  where
    zero = (0,0,0)
    initial = ((0,0,0,[],[],0,False,Nothing,False),[],Nothing)
    lastPlate = maximum (Nothing:[Just (i,plateOffset p) | (i,(_,_,_,_,pics,_,_)) <- Map.toList sources,
                                            p <- pics, not (isJust (wrapSpec p))])
    records = Map.map (sortOn tableByte) (Map.fromListWith (++) [(tableTarget t,[t]) | t <- reverse tables])
    groups = Map.fromListWith (++) [(plateTarget p,[p]) | p <- reverse figures]
    prepare (key,title,req) =
      let atoms = normalize req
          pictures = sortOn plateOffset (Map.findWithDefault [] key groups)
      in (req,title,atoms,Core.choices req atoms,pictures,Map.findWithDefault [] key registrations,Map.findWithDefault [] key records)
    sources = Map.fromList (zip [0..] (map prepare paragraphs))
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
            let ((col,slot,_,bands,_,_,keep,space,_),history,waiting) = state
                options = reachable (dropWhile ((<= s) . Core.candidateOffset) candidates)
                edges
                  | s == Spacing.sourceEnd req = [Right ((index+1,0),((col,slot,0,bands,[],0,keep,space,False),history,waiting),(score,steps))]
                  | otherwise = concatMap (transitions index req title atoms pictures marks tabular s state (score,steps)) options
                (next,cache,failedAt) = foldl retain (tailQueue,paths,failures) edges
            in visit next cache failedAt
    retain (queue,paths,failures) (Left failure) = (queue,paths,max failures (Just failure))
    retain (queue,paths,failures) (Right (e,state,edge)) =
      let winners = pageWinners (edge:Map.findWithDefault [] (e,state) paths)
          pending = if any ((== fst edge) . fst) winners then Set.insert (fst edge,e,state) queue else queue
      in (pending,Map.insert (e,state) winners paths,failures)
    transitions index req title atoms pictures marks tabular s ((column,slot,totalLines,bands,limits,prior,keep,room,split),trail,booked) ((a,b,c),steps) candidate =
      let e = Core.candidateOffset candidate
          selected = Core.slice atoms s e
          depth = Core.measuredHeight (Core.measure req atoms selected s e True)
          used = maximum (slot:[stop | (_,stop,_) <- bands])
          slack = max 0 (vacancy grid used room)
          carried = split || (slot == 0 && isJust room)
          penalty = 1000000000
          orphan = if 0 < totalLines && totalLines < orphanLines grid then penalty else 0
          pending = [totalLines + widowLines grid | totalLines > 0] ++ limits
          allowBreak = case title of
            Nothing -> (slot > 0 || isJust room) && not keep
            Just (Heading _ _ boundary) -> (used > 0 || isJust room) && prior == 0 && (isJust booked || boundary == Automatic)
          here = (column,slot,totalLines,bands,if carried then pending else limits,prior,keep,room,False)
          nextSlot = fromMaybe 0 booked
          attempts = here : [(col,startAt,totalLines,[],pending,0,False,Nothing,False)
            | (col,startAt) <- [(column+1,nextSlot) | allowBreak] ++ [(column+2,0) | not (isJust title) && isJust booked]]
          final = e == Spacing.sourceEnd req
          place start = do
            (raw@(dest,_,_,held,_,_,_,_,_),cut@(PageCut _ _ ordinal at inset measure images notes _),price) <- case title of
              Nothing -> lineStrip grid (filter (isJust . wrapSpec) pictures) start (s,e,depth) >>= releaseNotes grid marks
              Just group -> do
                (after,one) <- titleStrip grid group start (s,e,depth) final
                pure (after,one,0)
            let same = ordinal == column
                waiting = if same then booked else Nothing
                bare = not (isJust title || keep) && (not same || null bands) && null held && null images && null notes
                past = if bare && Just (index,s) <= lastPlate
                       then (at,index,totalLines) : (if same then trail else []) else []
                first = if isJust title then 0 else s
                relative = [p | p <- pictures, not (isJust (wrapSpec p)), not (isJust title) || final,
                                first <= plateOffset p, plateOffset p < e]
                tab = any (\item -> s <= tableByte item && tableByte item < e) tabular
                drawn = foldl (placePlate grid index final) ((raw,past,waiting),price,[],Nothing) relative
                ((step,history,reserved),cost,entries,shift) = if tab then enterBooking grid drawn else drawn
                PageCut aStart _ _ _ _ _ _ _ _ = cut
                stamped = PageCut aStart e ordinal at inset measure images notes (reverse entries)
            guard (not (isJust waiting) || dest == ordinal)
            guard (ordinal /= column+1 || at >= nextSlot)
            pure $ do
              (target,placed,charge) <- releaseTables grid tabular (step,stamped,cost)
              pure ((target,if tab then [] else history,reserved),placed,charge,shift)
          advance (Left (order,key)) = Left ((index,s),order,key)
          advance (Right (target@((_,_,_,_,unpaid,_,_,_,_),_,_),cut@(PageCut _ _ ordinal _ _ measure _ _ _),charge,shift)) =
            let fee | column /= ordinal && (slot > 0 || isJust room) = slack*slack+orphan
                    | carried = orphan
                    | otherwise = 0
                extra = max 0 (vacancy grid nextSlot Nothing)
                skipped = if isJust booked && ordinal > column+1 then extra*extra else 0
                short = if final then penalty * toInteger (length unpaid) else 0
                narrowed = req { requestLineExtent = measure }
                geometry = Core.measure narrowed atoms selected s e False
                (v,r) = Core.lineCost narrowed atoms selected geometry e (Core.candidateKind candidate) (Set.member index widows)
                moved = moveSuffix ordinal shift (steps++[(index,cut)])
            in Right ((index,e),target,((costBound (a+v),costBound (b+r),c+fee+short+charge+skipped),moved))
      in [advance result | start <- attempts, Just result <- [place start]]

shortFinal :: Request -> [PageCut] -> Bool
shortFinal req steps = case (requestWidowMinimum req,reverse steps) of
  (Just limit,PageCut s e _ _ _ _ _ _ _:_) -> length (Core.slice (normalize req) s e) < limit
  _ -> False

paginatedResponse :: (Request -> Either EngineError Response) -> PageGrid -> Json
                -> [(String,Maybe Heading,Request)] -> [Picture] -> [Footnote] -> [Dividable] -> Either String Json
paginatedResponse compose grid geometry paragraphs figures footnotes tables =
  let refused key code r = Right (Object [("refusal", Object [("block_id", StringValue key), ("code", StringValue code), ("range",rangeJson r)])])
      oversized pic = sizeInline (plateSize pic) > pageMeasure grid ||
        sizeBlock (plateSize pic) > (columnLines grid - 1)*lineStep grid + pageEm grid
      invalid pic = oversized pic || (isJust (wrapSpec pic) && Set.member (plateTarget pic) titles)
      failed = case filter invalid figures of
        p:_ -> refused (plateId p) "layout.illustration-does-not-fit" (Range 0 0)
        [] -> Left "missing illustration"
      titles = Set.fromList [key | (key,Just _,_) <- paragraphs]
      violations groups = Set.fromList [i | (i,((_,_,req),cuts)) <- zip [0::Int ..] (zip paragraphs groups), shortFinal req cuts]
      chosen registrations = do
        let search = pageSearch grid paragraphs figures registrations tables
        natural <- search Set.empty
        let short = violations natural
        if Set.null short then pure natural else do
          bought <- search short
          pure (if map length bought == map length natural && Set.null (violations bought) then bought else natural)
      renderParagraph (key,title,req) steps =
        let atoms = normalize req
            position ordinal slot inset depth fields =
              let (page,column) = ordinal `divMod` pageColumns grid
                  inline = column*columnStep grid + inset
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
              let (next,ls,more) = Core.renderAt (req {requestLineExtent=width}) atoms (origin,[],[]) (s,e)
                  fields one = [("block_id",StringValue key),("line",lineJson one)] ++
                               [("measure",Number width) | any (isJust . wrapSpec) figures]
                  body = [position col at inset (pageEm grid) (fields one) | one <- ls]
              in (next,acc ++ map (picture col) new ++ body ++ parts,ds ++ more,linesSoFar ++ ls)
            (_,placed,notes,measured) = foldl row (0,[],[],[]) steps
            shallow = all ((<= pageEm grid) . lineBlockExtent) measured
            widow = [Diagnostic (Text.pack "layout.widow") Warning (Just (Range s e)) (Text.pack "3.5.4")
                    | shortFinal req steps, PageCut s e _ _ _ _ _ _ _ <- take 1 (reverse steps)]
        in do
          rows <- case (title,steps) of
            (Nothing,_) -> Right placed
            (Just _,PageCut _ _ col slot _ _ _ _ _:_) ->
              maybe (Left "invalid heading positions")
                (\(_,body) -> Right (body ++ concat [entries | PageCut _ _ _ _ _ _ _ _ entries <- steps]))
                (placeBlock (Just grid) (col*columnLines grid+slot) key title measured)
            (Just _,[]) -> Left "missing heading"
          pure ((title,steps,rows,shallow),
                [Object [("block_id",StringValue key),("diagnostic",diagnosticJson d)] | d <- notes ++ widow])
      balance parts =
        let (ordinary,remaining) = span (\(title,_,_,_) -> title == Nothing) parts
            ordered = concat [rows | (_,_,rows,_) <- ordinary]
            starts = [col*columnLines grid+at | (_,cuts,_,_) <- ordinary, PageCut _ _ col at _ _ _ _ _ <- take 1 cuts]
            closing = case remaining of
              (Just (Heading _ _ b),_,_,_):_ -> b `elem` [NewPage,Recto,Verso]
              _ -> True
            body = case starts of
              start:_ | closing && null figures && null footnotes && null tables && orphanLines grid == 1 && widowLines grid == 1 &&
                        and [fits | (_,_,_,fits) <- ordinary] ->
                  reverse (balanceEnding (Just grid) start (start + toInteger (length ordered)) (reverse ordered))
              _ -> ordered
        in body ++ case remaining of
          [] -> []
          (_,_,headingRows,_):rest -> headingRows ++ balance rest
      validate ((key,title,req):rest) = case compose req of
        Left (EngineError message) -> Left (Text.unpack message)
        Right (Refusal r) -> refused key "input.break-inside-construct" r
        Right Layout {} | isJust title && Spacing.sourceEnd req == 0 ->
          refused key "layout.heading-does-not-fit" (Range 0 0)
        Right Layout {} -> validate rest
      validate [] = register [] [] footnotes
      register blocks reports (note:rest) =
        let key = noteKey note
        in case compose (noteRequest note) of
          Left (EngineError message) -> Left (Text.unpack message)
          Right (Refusal r) -> refused key "input.break-inside-construct" r
          Right (Layout ls ds) ->
            let rows = [(noteByte note,Row key ln (Just note)) | ln <- ls]
                tagged = [Object [("block_id",StringValue key),("diagnostic",diagnosticJson d)] | d <- ds]
            in register ((noteTarget note,rows):blocks) (tagged:reports) rest
      register blocks reports [] =
        let byTarget = Map.map (sortOn fst) (Map.fromListWith (++) blocks)
            ordered = [(key,row) | (key,_,_) <- paragraphs, (_,row) <- Map.findWithDefault [] key byTarget]
            overflow = [(key,ln) | (_,Row key ln (Just n)) <- ordered,
                        noteIndent n >= pageMeasure grid || noteDepth True ln > columnDepth grid]
            onTitle = [(key,ln) | (source,Row key ln _) <- ordered, Set.member source titles]
        in case overflow ++ onTitle of
          (key,ln):_ -> refused key "layout.footnote-does-not-fit" (lineRange ln)
          [] -> case filter invalidTable tables of
            t:_ -> refused (tableId t) "layout.table-does-not-fit" (Range 0 0)
            [] -> finish (concat (reverse reports)) (chosen byTarget)
      invalidTable t = Set.member (tableTarget t) titles || tableWidth t > pageMeasure grid ||
        any (> columnDepth grid) (tableRows t) ||
        tableCaption t + tableHeader t + sum (take 1 (tableRows t)) > columnDepth grid
      finish noteReports result = case result of
        Left (_,Just key) -> refused key "layout.table-does-not-fit" (Range 0 0)
        Left (index,Nothing) -> case drop index paragraphs of
          (key,title,req):_ -> refused key (if isJust title then "layout.heading-does-not-fit" else "layout.line-does-not-fit")
                                (Range 0 (Spacing.sourceEnd req))
          [] -> Left "missing paragraph"
        Right groups -> do
          rendered <- sequence (zipWith renderParagraph paragraphs groups)
          let (placed,reports) = unzip rendered
              released = Map.fromListWith (++) [(col,[one]) | group <- groups, PageCut _ _ _ _ _ _ _ items _ <- group, (col,one) <- items]
              foot = concat [renderColumn grid col [] backwards | (col,backwards) <- Map.toAscList released]
              rows = sortOn fst (balance placed ++ foot)
          Right (Object [("grid",geometry),("lines",Array (map snd rows)),
               ("spreads",Array (documentSpreads grid rows)),("diagnostics",Array (concat reports ++ noteReports))])
  in if any invalid figures then failed else validate paragraphs

illustratedRows :: PageGrid -> [Row] -> [Picture] -> Either String [PlacedRow]
illustratedRows grid source figures = do
  let locations = Map.fromList [((key,rangeStart (lineRange ln)),i) | (i,Row key ln _) <- zip [0..] source]
      mark pic = case Map.lookupLE (plateTarget pic,plateOffset pic) locations of
        Just ((key,_),i) | key == plateTarget pic -> Right (i, pic)
        _ -> Left "unplaced illustration mark"
  anchors <- traverse mark figures
  fill 0 0 source (sortOn (\(i,p) -> (i,plateOffset p)) anchors)
  where
    cap = columnLines grid
    step = lineStep grid
    gap = step - pageEm grid
    capacity = step * cap - gap
    place ordinal at depth inset fields =
      let (page,column) = ordinal `divMod` pageColumns grid
          inline = column * columnStep grid + inset
          (x,y) = if verticalPage grid then (capacity - at - depth, inline) else (inline,at)
      in (ordinal,Object ([("page",Number (page+1)),("column",Number column),("x",Number x),("y",Number y)] ++ fields))
    normal i (Row key ln _) = place (i `div` cap) ((i `mod` cap)*step) (pageEm grid) 0
      [("block_id",StringValue key),("line",lineJson ln)]
    fill slot _ rows [] = Right (zipWith normal [slot..] rows)
    fill slot taken rows ((index,pic):rest) =
      let Size width depth = plateSize pic
          after = max slot (index + 1 + slot - taken)
          edge = ((after - 1) `div` cap + 1) * cap
          room = max 0 ((edge - after) * step - gap)
          cells = (depth + gap - 1) `div` step + 1
          center = (cells * step - gap - depth) `div` 2
          (first,at,kind)
            | depth <= room = (after,(after `mod` cap) * step + center,"after-reference")
            | room * outsideWeight pic >= (depth - room) * insideWeight pic && edge - cells >= slot =
                (edge-cells,capacity-depth,"column-foot")
            | otherwise = (edge,0,"next-column")
          anchor = Object [("block_id",StringValue (plateTarget pic)),("offset",indexJson (plateOffset pic))]
          meta = Object [("anchor",anchor),("placement",StringValue kind),("size",sizeJson (plateSize pic))]
          item = place (first `div` cap) at depth ((pageMeasure grid-width) `div` 2)
                 [("block_id",StringValue (plateId pic)),("illustration",meta)]
          (before,later) = genericSplitAt (first-slot) rows
      in if width > pageMeasure grid || depth > capacity then Left (plateId pic)
         else do
           tailRows <- fill (first+cells) (taken + toInteger (length before)) later rest
           pure (zipWith normal [slot..] before ++ item:tailRows)

data Footnote = Footnote
  { noteKey :: String, noteTarget :: String, noteByte :: Int
  , noteIndent :: Unit, noteEnd :: Int, noteRequest :: Request }

data Row = Row String Line (Maybe Footnote)

readFootnote :: (String -> String) -> Unit -> Json -> Either String Footnote
readFootnote explain measure value = do
  let invalid = explain "invalid footnote"
  (key,target,index,text,em) <- documentField invalid $ do
    fields <- object ["kind","id","text","anchor"] value
    _ <- required "kind" (enum [("footnote",())]) fields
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
  let inset = measure `mod` em
      block = Object [("kind",StringValue "paragraph"),("id",StringValue key),("text",text)]
  (_,_,request) <- measuredBlock explain "horizontal-tb" (max 1 (measure - inset)) block
  ensure (not (null (shapedClusters (requestText request)))) invalid
  let bytes = sum (map utf8Width (Text.unpack (shapedSource (requestText request))))
  pure (Footnote key target index inset bytes request)

footnoteEvents :: [(String, Maybe Heading, Request)] -> [Footnote] -> Map.Map String [Line] -> [Row]
footnoteEvents paragraphs notes layouts =
  let byTarget = Map.fromListWith (++) [(noteTarget n,[n]) | n <- reverse notes]
      lookupLines key = Map.findWithDefault [] key layouts
      rows (key,_,_) = walk key (sortOn noteByte (Map.findWithDefault [] key byTarget)) (lookupLines key)
      walk _ _ [] = []
      walk key refs (row:rest) =
        let (now,later) = span ((< rangeEnd (lineRange row)) . noteByte) refs
            added = [Row (noteKey n) ln (Just n) | n <- now, ln <- lookupLines (noteKey n)]
        in Row key row Nothing : added ++ walk key later rest
  in concatMap rows paragraphs

columnRows :: PageGrid -> [Row] -> ([Row],[Row],[Row])
columnRows grid =
  let gap = lineStep grid - pageEm grid
      cap = columnLines grid * lineStep grid - gap
      fill body foot _ [] = (reverse body,foot,[])
      fill body foot room remaining@(entry@(Row _ ln mark):rest) =
        let first = null body && null foot
            depth = lineBlockExtent ln
            cost = case mark of
              Nothing -> max depth (pageEm grid) + if first then 0 else gap
              Just _ -> depth + (depth+1) `div` 2 +
                if null foot then 2 + (if null body then 0 else gap) else 0
            valid = maybe True (\n -> depth > 0 && noteIndent n < pageMeasure grid) mark
        in if cost > room || not valid then (reverse body,foot,remaining)
           else case mark of
             Nothing -> fill (entry:body) foot (room-cost) rest
             Just _ -> fill body (entry:foot) (room-cost) rest
  in fill [] [] cap

renderColumn :: PageGrid -> Integer -> [Row] -> [Row] -> [PlacedRow]
renderColumn grid ordinal body foot =
  let cols = pageColumns grid
      (page,col) = ordinal `divMod` cols
      left = col * columnStep grid
      address n = Array [Number (n `div` cols + 1),Number (n `mod` cols)]
      gap = lineStep grid - pageEm grid
      cap = lineStep grid * columnLines grid - gap
      row key ln x y meta = (ordinal, Object ([("block_id",StringValue key),("line",lineJson ln),
        ("page",Number (page+1)),("column",Number col),("x",Number x),("y",Number y)] ++ meta))
      upper _ [] = []
      upper y (Row key ln _:rest) =
        row key ln left y [] : upper (y + max (pageEm grid) (lineBlockExtent ln) + gap) rest
      lower _ placed [] = placed
      lower bottom placed (Row key ln mark:rest) =
        let depth = lineBlockExtent ln
            y = bottom - depth
            after = y - (depth+1) `div` 2
            rule = Object [("x",Number left),("y",Number (after-2)),
              ("length",Number (max 1 (pageMeasure grid `div` 3))),("thickness",Number 1)]
            annotate n = [("footnote",Object [
              ("anchor",Object [("block_id",StringValue (noteTarget n)),("offset",indexJson (noteByte n))]),
              ("previous",if null rest && rangeStart (lineRange ln) > 0 then address (ordinal-1) else Null),
              ("next",if null placed && rangeEnd (lineRange ln) < noteEnd n then address (ordinal+1) else Null),
              ("rule",if null rest then rule else Null)])]
            here = row key ln (left + maybe 0 noteIndent mark) y (maybe [] annotate mark)
        in lower after (here:placed) rest
  in upper 0 body ++ lower cap [] foot

composeNotes :: (Request -> Either EngineError Response) -> PageGrid -> Json
  -> [(String,Maybe Heading,Request)] -> [Footnote] -> [Picture] -> [Dividable] -> Either String Json
composeNotes compose grid geometry paragraphs notes figures tables =
  let blocks = [(key,request) | (key,_,request) <- paragraphs] ++ [(noteKey n,noteRequest n) | n <- notes]
      refusal key code r = Right (Object [("refusal",Object [("block_id",StringValue key),("code",StringValue code),("range", rangeJson r)])])
      prepare results ds [] =
        let events = footnoteEvents paragraphs notes results
            rowCount = sum (map length (Map.elems results))
            hasHead = any (\(_,heading,_) -> heading /= Nothing) paragraphs
            together = not (null tables) || hasHead || not (null figures || null notes)
        in if length events /= rowCount then Left "Unplaced footnote mark."
           else if together then case combinedRows grid (pageItems paragraphs results notes figures tables) of
             Left (key,code,r) -> refusal key code r
             Right placed -> layout ds 0 (reverse placed) []
           else if null figures then layout ds 0 [] events
           else case illustratedRows grid events figures of
             Left key -> refusal key "layout.illustration-does-not-fit" (Range 0 0)
             Right placed -> layout ds 0 (reverse placed) []
      prepare results ds ((key,request):rest) = case compose request of
        Left (EngineError message) -> Left (Text.unpack message)
        Right (Refusal r) -> refusal key "input.break-inside-construct" r
        Right (Layout ls reports) ->
          let details = [Object [("block_id",StringValue key),("diagnostic",diagnosticJson d)] | d <- reports]
          in prepare (Map.insert key ls results) (reverse details ++ ds) rest
      layout ds _ placed [] =
        let ordered = reverse placed
        in Right (Object [("grid",geometry),("lines",Array (map snd ordered)),
          ("spreads",Array (documentSpreads grid ordered)),("diagnostics",Array (reverse ds))])
      layout ds ordinal placed events@(Row key ln _:_) =
        case columnRows grid events of
          ([],[],_) -> refusal key "layout.footnote-does-not-fit" (lineRange ln)
          (body,foot,remaining) ->
            let here = renderColumn grid ordinal body foot
            in layout ds (ordinal+1) (reverse here ++ placed) remaining
  in prepare Map.empty [] blocks

balanceEnding :: Maybe PageGrid -> Integer -> Integer -> [PlacedRow] -> [PlacedRow]
balanceEnding (Just grid) start end rows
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
                inline = column * columnStep grid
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
                               "orphan_minimum_lines", "widow_minimum_lines","labels"]) document
  let field name check = documentField ("invalid page " ++ name) (required name check fields)
  em <- field "em" positive
  characters <- field "characters_per_line" positive
  linesPerColumn <- field "lines_per_column" positive
  columns <- field "columns" positive
  lineGap <- field "line_gap" nonNegative
  columnGap <- field "column_gap" nonNegative
  measure <- gridSpan em characters 0
  inline <- gridSpan measure columns columnGap
  block <- gridSpan em linesPerColumn lineGap
  let limit key = documentField ("invalid page " ++ key) (defaulted key 1 smallPositive fields)
  orphans <- limit "orphan_minimum_lines"
  widows <- limit "widow_minimum_lines"
  copy <- documentField "invalid page labels" (optional "labels" readPageCopy fields)
  let (width, height) = if mode == "vertical-rl" then (block, inline) else (inline, block)
      grid = Object [("width", Number width), ("height", Number height), ("line_extent", Number measure)]
      settings = PageGrid (mode == "vertical-rl") columns linesPerColumn (measure + columnGap) (em + lineGap) em measure orphans widows copy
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

construct :: Json -> Either String Construct
construct value = do
  fields <- object ["kind", "range", "ruby_kind", "annotation", "runs", "mark", "columns", "line_gap", "cells"] value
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
    "script" -> checked ["annotation"] (Script r <$> required "annotation" shaped fields)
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

style :: Json -> Either String Style
style (StringValue name) = do
  ensure (name `elem` profiles) "Unknown style profile."
  pure (Style (Text.pack name) Map.empty)
style value = do
  fields <- object (map fst styleOptions) value
  settings <- traverse setting fields
  let profile = maybe "jlreq-2020" id (lookup "profile" settings)
  pure (Style (Text.pack profile) (Map.fromList [(Text.pack key, Text.pack chosen) | (key, chosen) <- settings, key /= "profile"]))
  where
    setting (key, chosen) = do
      name <- stringValue chosen
      ensure (maybe False (name `elem`) (lookup key styleOptions)) "Unknown style setting."
      pure (key, name)

requestValue :: (String -> String) -> Json -> Either String Request
requestValue describe value = do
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
                     in a < b && Set.member a scalars && Set.member b scalars
  breaks <- field "invalid breaks" (defaulted "breaks" [] (array breakValue) fields)
  ensure (all (internal . breakOffset) breaks) (describe "invalid breaks")
  items <- field "invalid constructs" (defaulted "constructs" [] (array construct) fields)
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
boundaries text = 0 : map (rangeEnd . clusterRange) (shapedClusters text)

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

validateRequest :: Request -> Either String ()
validateRequest request = do
  validateShaped text
  ensure (requestFirstLineIndent request < requestLineExtent request) "First-line indent must be smaller than line extent."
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
    within allowed (Range start end) = ensure (start < end && start `elem` allowed && end `elem` allowed) "Range must have nonempty shaped-cluster coverage."
    annotation value = validateShaped value >> ensure (not (null (shapedClusters value))) "Annotation must not be empty."
    uncrossed (Range a b, Range c d) = not ((a < c && c < b && b < d) || (c < a && a < d && d < b))
    covers (Range start end) ranges = and (zipWith (\previous r -> previous == rangeStart r) (start : map rangeEnd ranges) ranges) && case reverse ranges of
      [] -> start == end
      lastRange : _ -> rangeEnd lastRange == end
    validateFuriwake (Furiwake r columns _) = do
      let inside o = rangeStart r < o && o < rangeEnd r
      ensure (columns <= 1 + length (filter inside edges)) "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"
      ensure (length (filter inside offsets) == columns - 1) "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"
    validateFuriwake _ = pure ()
    validateConstruct value = do
      let r = constructRange value
      ensure (rangeStart r `elem` edges && rangeEnd r `elem` edges) "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"
      case value of
        Ruby _ kind ruby runs -> do
          annotation ruby
          ensure (not (null runs)) "Ruby requires runs."
          mapM_ (\run -> within (filter (\edge -> rangeStart r <= edge && edge <= rangeEnd r) edges) (rubyBase run) >> within (boundaries ruby) (rubyAnnotation run)) runs
          ensure (covers r (map rubyBase runs) && covers (Range 0 (sum (map utf8Width (Text.unpack (shapedSource ruby))))) (map rubyAnnotation runs)) "Ruby runs must cover base and annotation in order."
          case kind of
            Group -> ensure (length runs == 1) "Group ruby requires one run."
            Mono -> ensure (all (\run -> rubyBase run `elem` map clusterRange (shapedClusters text)) runs) "Mono ruby requires one base cluster per run."
            Jukugo -> pure ()
        Script _ mark -> annotation mark
        ReferenceMark _ mark -> annotation mark
        _ -> pure ()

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
