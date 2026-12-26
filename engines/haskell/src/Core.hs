-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
module Core (layout, layoutValidated, paragraphRefusal, Candidate (..), choices, renderAt, renderPageAt, measure, measuredHeight, pageDepth, interlinearBefore, bodyDepth, lineCost, slice, pairedEdges) where

import Data.List (find, minimumBy, sortOn)
import qualified Data.Map.Strict as Map
import Data.Ord (comparing)
import qualified Data.Text as Text
import Arithmetic
import Constructs
import Model
import Normalize
import Spacing
import Spec

data Measured = Measured
  { measuredPlacements :: ![Placement], measuredWidth :: !Unit
  , measuredHeight :: !Unit, measuredAttachments :: ![Attachment]
  , measuredValid :: !Bool
  } deriving (Eq,Show)

interlinearBefore :: Request -> [Attachment] -> Unit
interlinearBefore req = fst . annotationBands req

bodyDepth :: Request -> Unit -> [Attachment] -> Unit
bodyDepth req height marks = clamp32 (height-before-after)
  where (before,after) = annotationBands req marks

pageDepth :: Request -> Measured -> Unit
pageDepth req geometry = bodyDepth req (measuredHeight geometry) (measuredAttachments geometry)

data Candidate = Candidate { candidateOffset :: !Int, candidateKind :: !BreakKind, candidateTab :: !Bool } deriving (Eq,Show)
data Kept = Kept { keptOverrun :: !Unit, keptBadness :: !Unit, keptLines :: ![(Int,Int)] } deriving (Eq,Show)

layout :: Request -> Either EngineError Response
layout req
  | splitPair = Left (EngineError "a shaped boundary splits an Appendix A pair")
  | otherwise = layoutValidated req
  where
    splitPair = any (or . pairedEdges) (requestText req : [text | construct <- requestConstructs req, text <- case construct of Ruby _ _ annotation _ -> [annotation]; Script _ annotation _ -> [annotation]; ReferenceMark _ annotation -> [annotation]; _ -> []])

paragraphRefusal :: Request -> [Atom] -> Maybe (String,Range)
paragraphRefusal req atoms
  | refused:_ <- refusals = Just ("input.break-inside-construct",Range refused refused)
  | length (requestConstructs req) > 4096 = Just ("compose.construct-limit",Range 0 end)
  | length (requestTabStops req) > 4096 = Just ("compose.tab-stop-limit",Range 0 end)
  | otherwise = Nothing
  where
    end = sourceEnd req
    refusals = sortOn id [o | Break o _ <- requestBreaks req, o > 0, k <- requestConstructs req, inside o (constructRange k), refuses k o]
    refuses :: Construct -> Int -> Bool
    refuses Furiwake {} _ = False
    refuses k o = not (canSplitConstruct atoms k o)

layoutValidated :: Request -> Either EngineError Response
layoutValidated req
  | Just (code,range) <- paragraphRefusal req atoms = Right (Refusal code range)
  | null atoms = Right (Layout [] [])
  | work > 8000000 = exhausted
  | otherwise = do
      first <- search False
      if work + work > 8000000 && maybe False (\limit -> lastCount first < limit) (requestWidowMinimum req)
        then exhausted
        else do
          chosen <- case requestWidowMinimum req of
            Just minimumClusters | lastCount first < minimumClusters -> do
              second <- search True
              pure (if length (keptLines second) == length (keptLines first) && lastCount second >= minimumClusters then second else first)
            _ -> pure first
          let (lines',diagnostics) = renderLines (keptLines chosen)
              widow = case (requestWidowMinimum req,reverse lines') of
                (Just n,l:_) | lastCount chosen < n -> [Diagnostic "layout.widow" Warning (Just (lineRange l)) "3.5.4"]
                _ -> []
          pure (Layout lines' (diagnostics ++ widow))
  where
    atoms = normalize req
    end = sourceEnd req
    candidates = choices req atoms
    work = paragraphSearchWork req atoms (map candidateOffset candidates)
      (\s e -> measuredWidth (measure req atoms (slice atoms s e) s e False))
    exhausted = Right (Refusal "compose.transition-limit" (Range 0 end))
    search :: Bool -> Either EngineError Kept
    search widow = case Map.lookup end (foldl visit (Map.singleton 0 (Kept 0 0 [])) (drop 1 candidates)) of
      Just answer -> Right answer
      Nothing -> Left (EngineError "no admissible arrangement")
      where
        visit :: Map.Map Int Kept -> Candidate -> Map.Map Int Kept
        visit kept c
          | null contenders = kept
          | otherwise = let (_,_,_,answer) = minimumBy (comparing (\(v,r,s,_) -> (v,r,s))) contenders in Map.insert e answer kept
          where
            e = candidateOffset c
            contenders = [let selected = slice atoms s e
                              geometry = measure req atoms selected s e False
                              (v,r) = lineCost req atoms selected geometry e (candidateKind c) widow
                              totalV = costBound (keptOverrun prefix+v)
                              totalR = costBound (keptBadness prefix+r)
                          in (totalV,totalR,s,Kept totalV totalR (keptLines prefix ++ [(s,e)]))
                         | (s,prefix) <- Map.toAscList kept, s < e, not (any (\m -> candidateKind m == Mandatory && s < candidateOffset m && candidateOffset m < e) candidates)]
    lastCount :: Kept -> Int
    lastCount kept = case reverse (keptLines kept) of (s,e):_ -> length (slice atoms s e); [] -> 0
    renderLines :: [(Int,Int)] -> ([Line],[Diagnostic])
    renderLines spans = let (_,ls,ds) = foldl render (0,[],[]) spans in (ls,ds)
    render :: (Unit,[Line],[Diagnostic]) -> (Int,Int) -> (Unit,[Line],[Diagnostic])
    render = renderAt req atoms

choices :: Request -> [Atom] -> [Candidate]
choices req atoms = filter permitted candidates
  where
    st = requestStyle req
    end = sourceEnd req
    candidates = Candidate 0 Mandatory False : map makeCandidate (Map.toAscList positions)
    positions = Map.insert end Mandatory (Map.fromList ([(o,k) | Break o k <- requestBreaks req, o > 0, not (inFuriwake o)] ++ [(rangeStart (atomRange a),Allowed) | a <- atoms, lineTab a, rangeStart (atomRange a) > 0, not (any ((==rangeStart (atomRange a)) . breakOffset) (requestBreaks req))]))
    makeCandidate :: (Int,BreakKind) -> Candidate
    makeCandidate (o,k) = Candidate o k (any (\a -> rangeStart (atomRange a) == o && lineTab a) atoms)
    inFuriwake :: Int -> Bool
    inFuriwake o = any (\k -> case k of Furiwake r _ _ -> inside o r; _ -> False) (requestConstructs req)
    lineTab :: Atom -> Bool
    lineTab = tabBreakAllowed req atoms
    permitted :: Candidate -> Bool
    permitted c
      | candidateKind c == Mandatory || candidateTab c = True
      | otherwise = case (find ((==candidateOffset c) . rangeEnd . atomRange) atoms,find ((==candidateOffset c) . rangeStart . atomRange) atoms) of
          (Just a,Just b) -> breakLegal st a b
          _ -> False

renderAt :: Request -> [Atom] -> (Unit,[Line],[Diagnostic]) -> (Int,Int) -> (Unit,[Line],[Diagnostic])
renderAt = renderWith False

renderPageAt :: Request -> [Atom] -> (Unit,[Line],[Diagnostic]) -> (Int,Int) -> (Unit,[Line],[Diagnostic])
renderPageAt = renderWith True

renderWith :: Bool -> Request -> [Atom] -> (Unit,[Line],[Diagnostic]) -> (Int,Int) -> (Unit,[Line],[Diagnostic])
renderWith onGrid req atoms (blockOrigin,ls,ds) (s,e) = (blockOrigin+height,ls ++ [line],ds ++ contradictions ++ overfull)
  where
    selected = slice atoms s e
    geometry = measure req atoms selected s e True
    extent = measuredWidth geometry
    height = measuredHeight geometry
    delta = max 0 (requestLineExtent req-extent)
    origin = case requestAlignment req of Center -> delta `quot` 2; End -> delta; _ -> 0
    sign = if requestWritingMode req == VerticalRl then -1 else 1
    placed = map (place sign origin blockOrigin) (measuredPlacements geometry)
    marks = measuredAttachments geometry
    attachments = map (attach sign origin blockOrigin . align) marks
    align a = case Map.lookup (attachmentConstruct a) displacements of
      Just d -> a { attachmentInline=attachmentInline a+d }
      Nothing -> a
    starts = Map.fromListWith min [(attachmentConstruct a,attachmentInline a) | a <- marks]
    displacements
      | not onGrid = Map.empty
      | otherwise = Map.fromList
          [(i,max (-origin) (foldl max first rest-total)-start)
          | (i,ReferenceMark r shape) <- zip [0..] (requestConstructs req)
          , Just start <- [Map.lookup i starts]
          , let ends = [placementInline p+placementAdvance p | p <- measuredPlacements geometry, contains r (placementRange p)]
          , first:rest <- [ends]
          , let total = sum (map clusterAdvance (shapedClusters shape))]
    line = Line (Range s e) (clamp32 origin) (clamp32 (sign*blockOrigin)) (clamp32 extent) (if onGrid then height else clamp32 height) placed attachments (concatMap atomTrims selected)
    contradictions = [Diagnostic "layout.frame-contradicts-advance" Warning (Just (atomRange a)) "3.1.2" | a <- selected, atomClass a `elem` [1,2,5,6,7], atomFrame a == FullEm, atomRaw a <= parts (sizeInline (atomSize a)) 360]
    overfull = [Diagnostic "layout.overfull" Warning (Just (Range s e)) "3.8.1" | extent > requestLineExtent req]

slice :: [Atom] -> Int -> Int -> [Atom]
slice atoms s e = filter (contains (Range s e) . atomRange) atoms

pairedEdges :: ShapedText -> [Bool]
pairedEdges shape = map splits (zip texts (drop 1 texts))
  where
    source = prepareSource (shapedSource shape)
    texts = map (preparedSlice source . clusterRange) (shapedClusters shape)
    splits :: (Text.Text,Text.Text) -> Bool
    splits (a,b) = case (Text.unsnoc a,Text.uncons b) of
      (Just (_,left),Just (right,_)) -> Map.member (Text.pack [left,right]) listings
      _ -> False

place :: Unit -> Unit -> Unit -> Placement -> Placement
place sign origin blockOrigin p = p
  { placementInline = clamp32 (placementInline p+origin)
  , placementBlock = clamp32 (sign*(placementBlock p+blockOrigin))
  , placementAdvance = clamp32 (placementAdvance p)
  }

attach :: Unit -> Unit -> Unit -> Attachment -> Attachment
attach sign origin blockOrigin a = a
  { attachmentInline = clamp32 (attachmentInline a+origin)
  , attachmentBlock = clamp32 (sign*(attachmentBlock a+blockOrigin))
  , attachmentAdvance = clamp32 (attachmentAdvance a)
  }

lineCost :: Request -> [Atom] -> [Atom] -> Measured -> Int -> BreakKind -> Bool -> (Unit,Unit)
lineCost req allAtoms atoms geometry end kind widow = (overrun,costBound (badness+discretionary+warichu+formula+widowCharge))
  where
    measureWidth = requestLineExtent req
    width = measuredWidth geometry
    em = sizeInline (shapedSize (requestText req))
    final = end == sourceEnd req
    overrun | measuredValid geometry = costBound (max 0 (width-measureWidth))
            | otherwise = costBound (2^ (62 :: Int))
    miss = if measuredValid geometry then min (max 0 (measureWidth-width)) (1000*em) else 0
    shortfall = (1440*miss+em) `quot` (2*em)
    multiplier | final = 1
               | setting (requestStyle req) "adjustment.preference" == "even-texture" = 200
               | otherwise = 100
    badness = multiplier*shortfall*shortfall
    discretionary = if kind == Discretionary && not final then 5184000 else 0
    warichu = sum [51840000*abs (toInteger (length (filter ((<=end) . rangeEnd . atomRange) members))-toInteger (length (filter ((>=end) . rangeStart . atomRange) members))) | Warichu r <- requestConstructs req, inside end r, let members = filter (contains r . atomRange) allAtoms]
    formula = let whole = Range 0 (sourceEnd req) in
      if inside end whole && Formula whole `elem` requestConstructs req
      then case find ((==end) . rangeStart . atomRange) allAtoms >>= mathClass . atomText of
        Just 17 -> 0
        Just 18 -> 5184000000
        _ -> 10368000000
      else 0
    widowCharge = if widow && final then maybe 0 (\n -> 51840000000*toInteger (max 0 (n-length atoms))) (requestWidowMinimum req) else 0

measure :: Request -> [Atom] -> [Atom] -> Int -> Int -> Bool -> Measured
measure req allAtoms original start end expanding = Measured annotated occupiedWidth height attachments valid
  where
    st = requestStyle req
    em = sizeInline (shapedSize (requestText req))
    atoms = map edgeAtom original
    edgeAtom :: Atom -> Atom
    edgeAtom a
      | isWordSpace a && (rangeStart (atomRange a) == start || rangeEnd (atomRange a) == end) = a { atomOwn = 0 }
      | rangeStart (atomRange a) == start && carriedSpace a = a { atomOwn = 0 }
      | otherwise = a
    carriedSpace :: Atom -> Bool
    carriedSpace a = atomClass a == 14 && any precedingMark allAtoms
      where
        precedingMark :: Atom -> Bool
        precedingMark b = rangeEnd (atomRange b) == rangeStart (atomRange a)
          && atomClass b == 4 && atomRole b == SentenceTerminator && sameLineContext req b a
    collapsed :: Atom -> Bool
    collapsed a = atomOwn a == 0 && (isWordSpace a || carriedSpace a)
    pieces = structuralPieces req atoms
    pads = Map.fromListWith (\(a,b) (c,d) -> (a+c,b+d)) [(i,(a,b)) | (i,a,b) <- rubySpacing req atoms]
    before p = maybe 0 fst (Map.lookup (atomIndex (pieceFirst p)) pads)
    after p = maybe 0 snd (Map.lookup (atomIndex (pieceLast p)) pads)
    gaps = holdReadings req atoms pieces (zipWith gap pieces (map Just (drop 1 pieces) ++ [Nothing]))
    padAfter p = after p + maybe 0 before (find (\q -> rangeStart (atomRange (pieceFirst q)) == rangeEnd (atomRange (pieceLast p))) pieces)
    gap :: Piece -> Maybe Piece -> Gap
    gap p Nothing
      | Just (TateChuYoko {},_) <- pieceStructure p
      , Just following <- find ((==end) . rangeStart . atomRange) allAtoms =
          (solid (sizeInline (atomSize following))) { gapNatural = naturalGap req (pieceLast p) (Just following) }
      | Just (k,_) <- pieceStructure p, offLineConstruct (requestWritingMode req) k =
          solid (sizeInline (atomSize (pieceLast p)))
    gap p next
      | collapsed (pieceLast p) = solid (sizeInline (atomSize (pieceLast p)))
      | maybe False (collapsed . pieceFirst) next = (solid (sizeInline (atomSize (pieceLast p)))) { gapNatural = naturalGap req (pieceLast p) (pieceFirst <$> next) }
      | otherwise = spacing req (pieceLast p) (pieceFirst <$> next)
    indent = case find (not . collapsed) atoms of
      Just a | atomClass a == 1 -> case setting st "spacing.line_head_opening_bracket" of
        "pattern-2" -> ordinaryIndent+parts (sizeInline (atomSize a)) 360
        "pattern-3" -> if start == 0 then max 0 (ordinaryIndent-parts (sizeInline (atomSize a)) 360) else 0
        _ -> ordinaryIndent
      _ -> ordinaryIndent
    ordinaryIndent = if start == 0 then requestFirstLineIndent req else 0
    (_,_,plannedPieces) = walk Unpositioned indent (zip pieces gaps)
    plannedLine = [p | (p,_,_) <- plannedPieces]
    (valid,occupied,naturalPieces) = walk Positioned indent (zip plannedLine gaps)
    sentenceSpace = case reverse atoms of
      a:_ | atomClass a == 4, atomRole a == SentenceTerminator
          , not (offLineAt req (rangeStart (atomRange a)))
          , Just following <- find ((==end) . rangeStart . atomRange) allAtoms
          , atomClass following /= 2, not (offLineAt req end)
          , let widthOfMark = sizeInline (atomSize a)
          , occupied + widthOfMark <= requestLineExtent req -> widthOfMark
      _ -> 0
    natural = occupied + sentenceSpace
    walk :: FieldPhase -> Unit -> [(Piece,Gap)] -> (Bool,Unit,[(Piece,Unit,Unit)])
    walk _ cursor [] = (True,cursor,[])
    walk phase cursor ((originalPiece,g):rest) = (ok && restValid,remaining,(planned,at,own):following)
      where
        at = cursor+before originalPiece
        field = TabText "" (gapNatural g+after originalPiece) : concat [TabText "" (before q) : tabTargets phase req q (gapNatural h+after q) | (q,h) <- rest]
        planned = case phase of
          Unpositioned -> pieceAt req at field originalPiece
          Positioned -> bindPieceField req at field originalPiece
        isTab = plainPiece planned && lineTabAtom req (pieceFirst planned)
        exhausted = tabBreakAllowed req allAtoms (pieceFirst planned)
          && start < rangeStart (atomRange (pieceFirst planned))
          && tabAdvance req at field == Nothing
        (ok,own) | not isTab = (not exhausted,pieceWidth planned)
                 | Just advance <- tabAdvance req at field = (True,advance)
                 | not exhausted = (True,em)
                 | otherwise = (False,em)
        (restValid,remaining,following) = walk phase (at+own+gapNatural g+after planned) rest
    reductions = reduceGaps st (max 0 (natural-requestLineExtent req)) gaps
    rebind = any (>0) reductions && any (lineTabAtom req) atoms
    shortened = zipWith (\g n -> g { gapNatural = gapNatural g-n }) gaps reductions
    (_,physical,physicalPieces) = walk Positioned indent (zip plannedLine shortened)
    reduced
      | rebind = physical
      | expanding = natural-sum reductions
      | otherwise = natural-min (max 0 (natural-requestLineExtent req)) (sum [capacity | g <- gaps, (_,capacity,_) <- gapReductions g])
    hanging = case reverse atoms of
      a:_ | setting st "adjustment.hanging_punctuation" == "hanging" && atomClass a `elem` [6,7] -> min (atomOwn a) (max 0 (reduced-requestLineExtent req))
      _ -> 0
    reducedWidth = reduced-hanging
    need = requestLineExtent req-reducedWidth
    justify = expanding && not rebind && requestAlignment req == Justify && end /= sourceEnd req && need > 0
    zeros = replicate (length gaps) 0
    stopAfter at = find ((>at) . tabPosition) (sortOn tabPosition (requestTabStops req))
    isSign p = plainPiece p && lineTabAtom req (pieceFirst p)
    signs = [(i,at,own) | (i,(p,at,own)) <- zip [0..] naturalPieces, isSign p]
    markerAfter i ch = find matches (takeWhile within (drop (i+1) (zip [0..] naturalPieces)))
      where
        within (_, (p,_,_)) = not (isSign p)
        matches (_, (p,_,_)) = Text.isInfixOf (Text.singleton ch) (atomText (pieceFirst p))
    hardStart = foldl cutoff 0 signs
    cutoff first (i,at,own) = case stopAfter at of
      Just (TabStop stop TabStart) | at+own == stop -> i+1
      Just (TabStop stop (TabCharacter ch))
        | Just (j,(_,pos,_)) <- markerAfter i ch, pos == stop -> j
      _ -> first
    prefixStart [] = Just 0
    prefixStart ((i,at,own):_)
      | own == 0 = Just (i+1)
      | otherwise = case stopAfter at of
          Nothing -> Just (i+1)
          Just (TabStop _ TabStart) -> Just (i+1)
          Just (TabStop _ (TabCharacter ch)) -> fst <$> markerAfter i ch
          _ -> Nothing
    expansionPlan = case reverse signs of
      (i,at,own):previous
        | Just (TabStop stop TabCenter) <- stopAfter at
        , let fieldWidth = occupied-at-own
        , fieldWidth >= 0, at+own+fieldWidth `quot` 2 == stop ->
          let closed = need+own
              amount = min closed (2*need-1+fieldWidth `rem` 2)
              suffix = expandGaps st amount (drop (i+1) gaps)
              used = sum suffix
              limit = min (stop-at-1) (closed-used)
              validPrefix = indent >= 0 && at >= 0 && all (\(p,_,n) -> n >= 0 && after p >= 0) (take (i+1) naturalPieces)
              prefix = case max hardStart <$> prefixStart previous of
                Just first | validPrefix && used < amount && first < i-1 ->
                  replicate first 0 ++ expandGaps st limit (drop first (take (i-1) gaps))
                _ -> []
          in take (i+1) (prefix ++ repeat 0) ++ suffix
      _ -> replicate hardStart 0 ++ expandGaps st need (drop hardStart gaps)
    expansions = if justify then expansionPlan else zeros
    widened = zipWith (\g n -> g { gapNatural = gapNatural g+n }) gaps expansions
    (_,extent,rendered) = walk Positioned indent (zip plannedLine widened)
    (width,positioned,adjustments)
      | rebind = (reducedWidth,physicalPieces,zeros)
      | justify, not (null signs) = (extent+sentenceSpace,rendered,zeros)
      | otherwise = (reducedWidth+sum expansions,naturalPieces,zipWith (-) expansions reductions)
    (placed,extraWidth) = clearTabFields req atoms (snd (foldl position (0,[]) (zip3 positioned placedGaps adjustments)))
    placedGaps = case reverse gaps of
      g:rest | sentenceSpace > 0 -> reverse (g { gapNatural = gapNatural g + sentenceSpace }:rest)
      _ -> gaps
    position :: (Unit,[Placement]) -> ((Piece,Unit,Unit),Gap,Unit) -> (Unit,[Placement])
    position (delta,ps) ((p,at,own),g,adjustment) = (delta+adjustment,ps ++ local)
      where
        local = map translate (piecePlacements p)
        translate q = q { placementInline = placementInline q+at+delta
                        , placementAdvance = advance q
                        , placementTransform = rotation q }
        advance q
          | plainPiece p && lineTabAtom req (pieceFirst p) = own+padAfter p
          | placementOrigin q /= ClusterOrigin (atomIndex (pieceLast p)) = placementAdvance q
          | plainPiece p = placementAdvance q+gapNatural g+padAfter p
          | Just (Jidori {},_) <- pieceStructure p = placementAdvance q+gapNatural g+padAfter p
          | otherwise = placementAdvance q
        rotation q | placementTransform q /= Identity = placementTransform q
                   | requestWritingMode req == VerticalRl &&
                     (placementFrame q == Proportional || or [contains r (placementRange q) | Script r _ _ <- requestConstructs req]) = RotateClockwise
                   | otherwise = Identity
    (annotated,attachments,annotationHeight) = annotate req atoms placed
    occupiedWidth
      | any (lineTabAtom req) atoms = maximum ((width+extraWidth):readingEnds)
      | otherwise = width
    readings = Map.fromList [(i,()) | (i,Ruby {}) <- zip [0..] (requestConstructs req)]
    readingEnds = [attachmentInline a+attachmentAdvance a | a <- attachments, Map.member (attachmentConstruct a) readings]
    height = maximum (sizeBlock (shapedSize (requestText req)) : annotationHeight : map pieceHeight pieces)
