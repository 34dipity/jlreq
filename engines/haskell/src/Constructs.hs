-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
{-# LANGUAGE TemplateHaskell #-}
module Constructs (Piece (..), TabTarget (..), FieldPhase (..), offLineConstruct, offLineAt, lineTabAtom, tabBreakAllowed, tabGap, extentResidual, reservedEndGap, reservedCenterGap, centeredBlockOffset, tabAdvance, tabTargets, pieceAt, bindPieceField, plainPiece, structuralPieces, rubySolidBoundary, annotationTransform, rubySpacing, holdReadings, clearTabFields, annotationBands, annotate) where

import Data.List (find, minimumBy, sortOn)
import qualified Data.Map.Strict as Map
import Data.Maybe (fromMaybe, mapMaybe)
import Data.Ord (comparing)
import qualified Data.Text as Text
import Numeric (readHex)
import Arithmetic
import Embed (embed)
import Model
import Normalize
import Spacing
import Spec

data Piece = Piece
  { pieceAtoms :: ![Atom], piecePlacements :: ![Placement]
  , pieceWidth :: !Unit, pieceHeight :: !Unit
  , pieceFirst :: !Atom, pieceLast :: !Atom
  , pieceStructure :: !(Maybe (Construct,[Atom]))
  , pieceJidoriPlan :: !(Maybe JidoriPlan)
  , pieceInteriorSpacing :: ![Unit]
  , pieceBlockCentering :: !(Maybe BlockCentering)
  } deriving (Eq, Show)

data BlockCentering = BlockCentering
  { centeredMembers :: ![Range], centeredDepth :: !Unit
  } deriving (Eq, Show)

data JidoriPlan = JidoriPlan
  { jidoriFloor :: !Unit, jidoriHasRoom :: !Bool
  , jidoriTerms :: ![(Atom,Unit)], jidoriInitialField :: ![TabTarget]
  , jidoriInitialCursor :: !Unit
  , jidoriUnits :: ![Piece]
  } deriving (Eq, Show)

tabBreakAllowed :: Request -> [Atom] -> Atom -> Bool
tabBreakAllowed req atoms atom = lineTabAtom req atom && all permits (requestConstructs req)
  where
    offset = rangeStart (atomRange atom)
    permits k = not (inside offset (constructRange k)) || canSplitConstruct atoms k offset

data TabTarget = TabBoundary | TabText !Text.Text !Unit deriving (Eq, Show)

data FieldPhase = Unpositioned | Positioned deriving (Eq, Show)

tabGap :: Unit -> Unit -> Unit -> Unit
tabGap position cursor field = max 0 (position-cursor-field)

extentResidual :: Unit -> Unit -> Unit
extentResidual target measured = max 0 (target-measured)

centeredBlockOffset :: Unit -> Unit -> Unit
centeredBlockOffset lineDepth blockDepth = (lineDepth-blockDepth) `quot` 2

blockStartMargin :: WritingMode -> Unit -> Unit -> Unit
blockStartMargin HorizontalTb _ low = low
blockStartMargin VerticalRl surplus low = surplus - low

tateChuYokoRightMargin :: Unit -> Unit
tateChuYokoRightMargin surplus = surplus - surplus `quot` 2

reservedEndGap :: Unit -> Unit -> Unit -> Unit -> Unit -> Unit
reservedEndGap position cursor innerWidth outerWidth reserve =
  if position-cursor-outerWidth <= reserve then 0 else tabGap position cursor (innerWidth+outerWidth)

reservedCenterGap :: Unit -> Unit -> Unit -> Unit -> Unit -> Unit
reservedCenterGap position cursor innerWidth outerWidth reserve =
  let ordinary = tabGap position cursor ((innerWidth+outerWidth) `quot` 2)
  in if ordinary+innerWidth >= reserve then ordinary else max 0 (2*(position-cursor)-reserve-outerWidth)

tabField :: [TabTarget] -> [(Text.Text,Unit)]
tabField [] = []
tabField (TabBoundary:_) = []
tabField (TabText text width:rest) = (text,width) : tabField rest

tabAdvance :: Request -> Unit -> [TabTarget] -> Maybe Unit
tabAdvance req cursor following = case sortOn tabPosition (filter ((>cursor) . tabPosition) (requestTabStops req)) of
  [] -> Nothing
  stop:_ -> Just (tabGap (tabPosition stop) cursor (aligned (tabAlignment stop)))
  where
    field = tabField following
    width = sum (map snd field)
    aligned TabStart = 0
    aligned TabEnd = width
    aligned TabCenter = width `quot` 2
    aligned (TabCharacter ch) = sum (map snd (takeWhile (not . Text.isInfixOf (Text.singleton ch) . fst) field))

jidoriTabAdvance :: Request -> Unit -> Unit -> [TabTarget] -> [TabTarget] -> Maybe Unit
jidoriTabAdvance req cursor reserve internal following
  | TabBoundary `elem` internal || all (Text.null . fst) outer = tabAdvance req cursor (internal ++ following)
  | otherwise = case sortOn tabPosition (filter ((>cursor) . tabPosition) (requestTabStops req)) of
      [] -> Nothing
      stop:_ -> Just (aligned stop)
  where
    inner = tabField internal
    outer = tabField following
    innerWidth = sum (map snd inner)
    outerWidth = sum (map snd outer)
    aligned stop = case tabAlignment stop of
      TabStart -> tabGap (tabPosition stop) cursor 0
      TabEnd -> reservedEndGap (tabPosition stop) cursor innerWidth outerWidth reserve
      TabCenter -> reservedCenterGap (tabPosition stop) cursor innerWidth outerWidth reserve
      TabCharacter ch
        | any (Text.isInfixOf (Text.singleton ch) . fst) inner -> tabGap (tabPosition stop) cursor (sum (map snd (takeWhile (not . Text.isInfixOf (Text.singleton ch) . fst) inner)))
        | otherwise -> reservedEndGap (tabPosition stop) cursor innerWidth (sum (map snd (takeWhile (not . Text.isInfixOf (Text.singleton ch) . fst) outer))) reserve

plainPiece :: Piece -> Bool
plainPiece piece = case pieceStructure piece of Nothing -> True; Just _ -> False

tabTargets :: FieldPhase -> Request -> Piece -> Unit -> [TabTarget]
tabTargets phase req piece trailing = case pieceStructure piece of
  Just (Jidori {},atoms)
    | any (parallelAtom req) atoms && not (any (lineTabAtom req) atoms) ->
        [TabText (Text.concat (map atomText atoms)) (pieceWidth piece+trailing)]
  Just (Jidori {},atoms)
    | phase == Unpositioned && any (lineTabAtom req) atoms -> [target atom (atomOwn atom+naturalGap req atom next+pressure) | (atom,next,pressure) <- zip3 atoms (map Just (drop 1 atoms) ++ [Nothing]) (pieceInteriorSpacing piece)]
    | otherwise -> [target atom (placementAdvance placement+if atomIndex atom == atomIndex (pieceLast piece) then trailing else 0) | (atom,placement) <- zip (pieceAtoms piece) (piecePlacements piece)]
  Nothing -> [target (pieceFirst piece) (pieceWidth piece+trailing)]
  _ -> [TabText (Text.concat (map atomText (pieceAtoms piece))) (pieceWidth piece+trailing)]
  where
    target atom width = if lineTabAtom req atom then TabBoundary else TabText (atomText atom) width

pieceAt :: Request -> Unit -> [TabTarget] -> Piece -> Piece
pieceAt req cursor following piece = case pieceStructure piece of
  Just (Jidori _ cells,atoms) ->
    let plan = planJidori req cursor following cells atoms (pieceInteriorSpacing piece)
        (placements,width,height) = renderJidoriPlan req cursor following 0 plan
    in piece { piecePlacements=placements,pieceWidth=width,pieceHeight=height,pieceJidoriPlan=Just plan }
  _ -> piece

bindPieceField :: Request -> Unit -> [TabTarget] -> Piece -> Piece
bindPieceField req cursor following piece = case pieceJidoriPlan piece of
  Just plan | cursor /= jidoriInitialCursor plan || tabField following /= tabField (jidoriInitialField plan) ->
    let (placements,width,height) = renderJidoriPlan req cursor following (jidoriFloor plan) plan
    in piece { piecePlacements=placements,pieceWidth=width,pieceHeight=height }
  _ -> piece

plainPlacement :: Request -> Atom -> Placement
plainPlacement req a = Placement (ClusterOrigin (atomIndex a)) (atomRange a) 0 0 (atomOwn a) (atomSize a) (atomFrame a) (requestWritingMode req) Identity

movePlacement :: Unit -> Unit -> Placement -> Placement
movePlacement x y p = p { placementInline = placementInline p+x, placementBlock = placementBlock p+y }

structuralPieces :: Request -> [Atom] -> [Piece]
structuralPieces req sourceAtoms = go sourceAtoms
  where
    pads = Map.fromListWith (\(a,b) (c,d) -> (a+c,b+d)) [(i,(a,b)) | (i,a,b) <- rubySpacing req sourceAtoms]
    interior :: [Atom] -> [Unit]
    interior atoms = [maybe 0 snd (Map.lookup (atomIndex a) pads)+maybe 0 fst (Map.lookup (atomIndex b) pads) | (a,b) <- zip atoms (drop 1 atoms)] ++ [0 | not (null atoms)]
    go :: [Atom] -> [Piece]
    go [] = []
    go allAtoms@(a:rest) = case outerStructure (atomConstructs a) of
      Nothing -> Piece [a] [plainPlacement req a] (atomOwn a) (sizeBlock (atomSize a)) a a Nothing Nothing [0] Nothing : go rest
      Just (index,k) ->
        let (members,remaining) = span (any ((==index) . fst) . atomConstructs) allAtoms
            keepInRow (i,child) = i /= index && case (k,child) of
              (Warichu {},Warichu {}) -> False
              _ -> True
            stripped = map (\x -> x { atomConstructs = filter keepInRow (atomConstructs x) }) members
            lastAtom = foldl (\_ x -> x) a members
            pressure = interior members
            (ps,w,h,centering) = renderStructure req k stripped pressure
        in Piece members ps w h a lastAtom (Just (k,stripped)) Nothing pressure centering : go remaining
    outerStructure :: [(Int,Construct)] -> Maybe (Int,Construct)
    outerStructure cs = case filter (structural . snd) cs of
      [] -> Nothing
      c:rest -> Just (foldl (\outer candidate -> if constructRange (snd candidate) `contains` constructRange (snd outer) then candidate else outer) c rest)
    structural :: Construct -> Bool
    structural k = offLineConstruct (requestWritingMode req) k || case k of Jidori {} -> True; _ -> False

renderStructure :: Request -> Construct -> [Atom] -> [Unit] -> ([Placement],Unit,Unit,Maybe BlockCentering)
renderStructure req k atoms pressure = case k of
  TateChuYoko {} -> (zipWith tcy atoms (tailSums (map atomRaw atoms)),tateChuYokoExtent atoms,max baseHeight (sum (map atomRaw atoms)),Nothing)
  Warichu range -> warichu range
  Furiwake _ columns gap ->
    let sublines = declaredRows columns atoms
        rendered = map (row req) sublines
        heights = map (\(_,_,h) -> h) rendered
        offsets = scanl (+) 0 (map (+gap) heights)
        depth = sum heights + toInteger (max 0 (length sublines-1))*gap
    in (concat (zipWith (\y (ps,_,_) -> map (movePlacement 0 y) ps) offsets rendered),maximum (0:[w | (_,w,_) <- rendered]),depth,Just (BlockCentering (map atomRange atoms) depth))
  Jidori _ cells -> let (ps,w,h) = jidoriAt req 0 [] cells atoms pressure in (ps,w,h,Nothing)
  _ -> let (ps,w,h) = row req atoms in (ps,w,h,Nothing)
  where
    baseHeight = sizeBlock (shapedSize (requestText req))
    tcy :: Atom -> Unit -> Placement
    tcy a y = (plainPlacement req a) { placementBlock = y, placementAdvance = atomRaw a, placementWritingMode = HorizontalTb, placementTransform = TateChuYokoTransform }
    declaredRows :: Int -> [Atom] -> [[Atom]]
    declaredRows columns xs
      | null xs = []
      | columns <= 1 = [xs]
      | otherwise = case [i | (i,a) <- zip [1..] xs, i < length xs, any (\b -> breakOffset b == rangeEnd (atomRange a)) (requestBreaks req)] of
          i:_ -> take i xs : declaredRows (columns-1) (drop i xs)
          [] -> let n = (length xs+columns-1) `quot` columns in take n xs : declaredRows (columns-1) (drop n xs)
    warichu :: Range -> ([Placement],Unit,Unit,Maybe BlockCentering)
    warichu range = (openingPs ++ insidePs ++ closingPs,openingWidth+insideWidth+closingWidth,baseHeight,Just (BlockCentering (map atomRange interior) (h1+h2)))
      where
        (opening,withoutOpening) = case atoms of a:as | atomRole a == WarichuBracket && rangeStart (atomRange a) == rangeStart range -> ([a],as); _ -> ([],atoms)
        (closing,interior) = case reverse withoutOpening of a:as | atomRole a == WarichuBracket && rangeEnd (atomRange a) == rangeEnd range -> ([a],reverse as); _ -> ([],withoutOpening)
        openingWidth = sum (map atomOwn opening)
        closingWidth = sum (map atomOwn closing)
        openingPs = map (plainPlacement req) opening
        (firstRow,secondRow) = splitNote req interior
        (ps1,w1,h1) = row req firstRow
        (ps2,w2,h2) = row req secondRow
        insideWidth = max w1 w2
        insidePs = map (movePlacement openingWidth 0) ps1 ++ map (movePlacement openingWidth h1) ps2
        closingPs = map (movePlacement (openingWidth+insideWidth) 0 . plainPlacement req) closing

tateChuYokoExtent :: [Atom] -> Unit
tateChuYokoExtent [] = 0
tateChuYokoExtent (atom:rest) = max (sizeBlock (atomSize atom)) (tateChuYokoExtent rest)

jidoriAt :: Request -> Unit -> [TabTarget] -> Int -> [Atom] -> [Unit] -> ([Placement],Unit,Unit)
jidoriAt req cursor following cells atoms pressure = renderJidoriPlan req cursor following 0 (planJidori req cursor following cells atoms pressure)

planJidori :: Request -> Unit -> [TabTarget] -> Int -> [Atom] -> [Unit] -> JidoriPlan
planJidori req cursor following cells members pressure = JidoriPlan
  { jidoriFloor=target, jidoriHasRoom=surplus > 0
  , jidoriTerms=zip atoms (zipWith (+) gaps extras), jidoriInitialField=following
  , jidoriInitialCursor=cursor, jidoriUnits=units
  }
  where
    em = sizeInline (shapedSize (requestText req))
    units = structuralPieces req members
    projected piece
      | plainPiece piece = pieceFirst piece
      | otherwise = (pieceFirst piece) { atomOwn=pieceWidth piece,atomText=Text.concat (map atomText (pieceAtoms piece)) }
    atoms = map projected units
    pairs = zip (map pieceLast units) (drop 1 atoms)
    pads = Map.fromList (zip (map atomIndex members) pressure)
    gaps = [naturalGap req a (Just b)+Map.findWithDefault 0 (atomIndex a) pads | (a,b) <- pairs] ++ [0 | not (null atoms)]
    natural = measureJidori req cursor following 0 False (zip atoms gaps)
    target = max (sum natural) (toInteger cells*em)
    surplus = extentResidual target (sum natural)
    eligible = [not (lineTabAtom req a || lineTabAtom req b) && breakLegal (requestStyle req) a b | (a,b) <- pairs]
    shares = weighted req surplus [if ok then 1 else 0 | ok <- eligible]
    extras = shares ++ [0 | not (null atoms)]

measureJidori :: Request -> Unit -> [TabTarget] -> Unit -> Bool -> [(Atom,Unit)] -> [Unit]
measureJidori req cursor following target reserved = walk cursor
  where
    em = sizeInline (shapedSize (requestText req))
    walk :: Unit -> [(Atom,Unit)] -> [Unit]
    walk _ [] = []
    walk at ((atom,gap):rest) = width : walk (at+width) rest
      where
        internal = TabText "" gap : [if lineTabAtom req a then TabBoundary else TabText (atomText a) (atomOwn a+g) | (a,g) <- rest]
        advance = if reserved then jidoriTabAdvance req at (target-(at-cursor)) internal following else tabAdvance req at (internal ++ following)
        own = if lineTabAtom req atom then fromMaybe em advance else atomOwn atom
        width = own+gap

renderJidoriPlan :: Request -> Unit -> [TabTarget] -> Unit -> JidoriPlan -> ([Placement],Unit,Unit)
renderJidoriPlan req cursor following reservedExtent plan = (snd (foldl place (0,[]) (zip units advances)),sum advances,depth)
  where
    terms = jidoriTerms plan
    units = jidoriUnits plan
    depth = maximum (sizeBlock (shapedSize (requestText req)):map pieceHeight units)
    target = max (jidoriFloor plan) reservedExtent
    allocated = measureJidori req cursor following target (jidoriHasRoom plan || reservedExtent > 0) terms
    advances = case reverse allocated of
      [] -> []
      lastAdvance:rest -> reverse ((lastAdvance+extentResidual target (sum allocated)):rest)
    place :: (Unit,[Placement]) -> (Piece,Unit) -> (Unit,[Placement])
    place (x,ps) (piece,w) = (x+w,ps ++ local)
      where
        local | plainPiece piece = [(plainPlacement req (pieceFirst piece)) { placementInline=x, placementAdvance=w }]
              | otherwise = map (movePlacement x 0) (centeredPiecePlacements (requestWritingMode req) depth piece)

parallelAtom :: Request -> Atom -> Bool
parallelAtom req = any (offLineConstruct (requestWritingMode req) . snd) . atomConstructs

tailSums :: [Unit] -> [Unit]
tailSums xs = drop 1 (scanr (+) 0 xs)

row :: Request -> [Atom] -> ([Placement],Unit,Unit)
row req atoms = foldl place ([],0,0) (zip pieces (drop 1 (map Just pieces) ++ [Nothing]))
  where
    edged = zipWith collapse [0..] atoms
    collapse :: Int -> Atom -> Atom
    collapse i a | isWordSpace a && (i == 0 || i == length atoms-1) = a { atomOwn=0 }
                 | otherwise = a
    pieces = structuralPieces req edged
    rowDepth = maximum (0:map pieceHeight pieces)
    place :: ([Placement],Unit,Unit) -> (Piece,Maybe Piece) -> ([Placement],Unit,Unit)
    place (ps,x,h) (p,next) = (ps ++ map (movePlacement x 0) added,x+pieceWidth p+gap,max h (pieceHeight p))
      where
        gap = if isWordSpace (pieceLast p) && atomOwn (pieceLast p) == 0 then 0 else maybe 0 (\n -> naturalGap req (pieceLast p) (Just (pieceFirst n))) next
        centered = centeredPiecePlacements (requestWritingMode req) rowDepth p
        added = case reverse centered of
          z:zs | plainPiece p -> reverse (z { placementAdvance=placementAdvance z+gap }:zs)
          _ -> centered

centeredPiecePlacements :: WritingMode -> Unit -> Piece -> [Placement]
centeredPiecePlacements mode lineDepth piece = map shift (piecePlacements piece)
  where
    shift placement = movePlacement 0 (offsetFor placement) placement
    offsetFor placement = case pieceBlockCentering piece of
      Just centering | placementRange placement `elem` centeredMembers centering ->
        let depth = centeredDepth centering
        in blockStartMargin mode (lineDepth-depth) (centeredBlockOffset lineDepth depth)
      _ -> 0

splitNote :: Request -> [Atom] -> ([Atom],[Atom])
splitNote req atoms = case candidates of
  [] -> (atoms,[])
  _ -> let (_,n) = minimumBy (comparing fst) candidates in splitAt n atoms
  where
    boundaries = [n | n <- [1..length atoms-1], let (before,after) = splitAt n atoms, not (crossesTcy before after)]
    declared = [n | n <- boundaries, any (\b -> breakOffset b == endAt n) (requestBreaks req)]
    selected = if null declared then boundaries else declared
    candidates = [(rank n,n) | n <- selected]
    endAt :: Int -> Int
    endAt n = foldl (\_ a -> rangeEnd (atomRange a)) 0 (take n atoms)
    rank :: Int -> (Bool,Bool,Unit,Int)
    rank n = (not permitted,b>a,abs (a-b),n)
      where
        (before,after) = splitAt n atoms
        (_,a,_) = row req before
        (_,b,_) = row req after
        permitted = case (reverse before,after) of
          (x:_,y:_) -> breakLegal (requestStyle req) x y
          _ -> False
    crossesTcy :: [Atom] -> [Atom] -> Bool
    crossesTcy xs ys = case (reverse xs,ys) of
      (a:_,b:_) -> any (\(i,k) -> case k of TateChuYoko {} -> any ((==i) . fst) (atomConstructs b); _ -> False) (atomConstructs a)
      _ -> False

weighted :: Request -> Unit -> [Unit] -> [Unit]
weighted req amount weights = distribute (setting (requestStyle req) "adjustment.remainder" == "trailing") amount [(w,if w > 0 then amount else 0) | w <- weights]

annotationClusters :: ShapedText -> Range -> [Cluster]
annotationClusters shape range = filter (contains range . clusterRange) (shapedClusters shape)

rubySolidBoundary :: Int -> Int -> Bool
rubySolidBoundary before after = (before == 27 && after == 27) || (before == 24 && after == 24)

rubyTextClass :: Request -> ShapedText -> PreparedSource -> Cluster -> Int
rubyTextClass req shape source cluster = classify (requestStyle req) (requestWritingMode req) (fromMaybe (shapedFrame shape) (clusterFrame cluster)) (fromMaybe (shapedSize shape) (clusterSize cluster)) TextRole (preparedSlice source (clusterRange cluster))

rubyWeights :: Unit -> [Int] -> [Unit]
rubyWeights weight classes = zipWith boundary classes (drop 1 classes)
  where
    boundary before after = if rubySolidBoundary before after then 0 else weight

annotationTransform :: WritingMode -> Frame -> Transform
annotationTransform mode frame = if mode == VerticalRl && frame == Proportional then RotateClockwise else Identity

rubyRuns :: Request -> [Atom] -> RubyKind -> ShapedText -> [RubyRun] -> [RubyRun]
rubyRuns req atoms kind shape runs
  | kind == Jukugo && setting (requestStyle req) "ruby.jukugo_layout" /= "phonetic" && any ((>2) . length . annotationClusters shape . rubyAnnotation) present = case present of
      r:rs -> [RubyRun (Range (rangeStart (rubyBase r)) (foldl (\_ x -> rangeEnd (rubyBase x)) (rangeEnd (rubyBase r)) rs)) (Range (rangeStart (rubyAnnotation r)) (foldl (\_ x -> rangeEnd (rubyAnnotation x)) (rangeEnd (rubyAnnotation r)) rs))]
      [] -> []
  | otherwise = present
  where present = filter (\r -> any (contains (rubyBase r) . atomRange) atoms) runs

phoneticJukugo :: Request -> RubyKind -> ShapedText -> [RubyRun] -> Bool
phoneticJukugo req kind shape runs =
  kind == Jukugo && setting (requestStyle req) "ruby.jukugo_layout" == "phonetic" && any needsPlan runs
  where
    needsPlan r = length (annotationClusters (requestText req) (rubyBase r)) /= 1
               || length (annotationClusters shape (rubyAnnotation r)) > 2

rubySpacing :: Request -> [Atom] -> [(Int,Unit,Unit)]
rubySpacing req atoms = rubyPads (rubyPlan req atoms)

-- | Every side is the space before and after the atom at an index.
-- | A pad is space that the base gains, and a need is space already there that its reading stands over.
data RubyPlan key = RubyPlan { rubyPads :: [(Int,Unit,Unit)], rubyNeeds :: [(Int,Unit,Unit)], rubyLeads :: [(key,Unit)] }

rubyPlan :: Request -> [Atom] -> RubyPlan (Int,Range)
rubyPlan req atoms = RubyPlan (concatMap rubyPads others ++ mergedMono) (concatMap rubyNeeds monos ++ concatMap rubyNeeds others) (concatMap rubyLeads others)
  where
    source = prepareSource (shapedSource (requestText req))
    monos = concat [lower k | k@(Ruby _ Mono _ _) <- requestConstructs req]
    others = [plan { rubyLeads = [((index,base),lead) | (base,lead) <- rubyLeads plan] }
             | (index,k@(Ruby _ kind _ _)) <- zip [0..] (requestConstructs req), kind /= Mono, plan <- lower k]
    boundaries = Map.fromListWith max (concatMap boundary (concatMap rubyPads monos))
    boundary :: (Int,Unit,Unit) -> [(Int,Unit)]
    boundary (index,before,after) = case find ((==index) . atomIndex) atoms of
      Just a -> [(rangeStart (atomRange a),before),(rangeEnd (atomRange a),after)]
      Nothing -> []
    mergedMono = [(atomIndex a,before,after) | (n,a) <- zip [0 :: Int ..] atoms, let before = if n == 0 then Map.findWithDefault 0 (rangeStart (atomRange a)) boundaries else 0, let after = Map.findWithDefault 0 (rangeEnd (atomRange a)) boundaries, before > 0 || after > 0]
    lower :: Construct -> [RubyPlan Range]
    lower (Ruby _ kind shape runs)
      | phoneticJukugo req kind shape runs =
          let present = rubyRuns req atoms kind shape runs
              pads = phoneticSpacing req atoms shape present
          in [RubyPlan pads (phoneticNeeds req atoms shape present pads) []]
      | otherwise = map (lowerRun kind shape) (rubyRuns req atoms kind shape runs)
    lower _ = []
    lowerRun :: RubyKind -> ShapedText -> RubyRun -> RubyPlan Range
    lowerRun kind shape r = case bases of
      [] -> RubyPlan [] [] []
      first:rest
        | excess <= 0 -> RubyPlan [] [] []
        | any (lineTabAtom req) atoms && all (parallelAtom req) bases -> RubyPlan [] [] []
        | kind == Mono && (singleTabField req atoms (rubyBase r) || initialReserved first) -> RubyPlan [] [] []
        | kind == Mono, Just (base,lead,tailSpace,Nothing) <- initialMono req atoms
        , base == atomRange first -> RubyPlan [(atomIndex first,lead,tailSpace)] [] []
        | any (>0) internal && kind /= Mono ->
            let weights = if jis then 1:internal ++ [1] else 0:internal ++ [0]
                shares = weighted req excess weights
                padding = zipWith3 (\a before after -> (atomIndex a,before,after)) bases (take 1 shares ++ replicate (length rest) 0) (drop 1 shares)
            in RubyPlan padding [] [(rubyBase r,valueAt 0 shares)]
        | otherwise ->
            let shares = weighted req excess [1,1]
                before = valueAt 0 shares
                after = valueAt 1 shares
                lastBase = foldl (\_ a -> a) first rest
                leading = max 0 (before-overhang req atoms True first rubyEm)
                trailing = max 0 (after-overhang req atoms False lastBase rubyEm)
                needs = [(atomIndex first,spaceUnder atoms True first rubyEm (before-leading),0),(atomIndex lastBase,0,spaceUnder atoms False lastBase rubyEm (after-trailing))]
            in RubyPlan [(atomIndex first,leading,0),(atomIndex lastBase,0,trailing)] needs []
      where
        initialReserved first = case initialMono req atoms of
          Just (base,_,_,Just _) -> base == atomRange first
          _ -> False
        bases = filter (contains (rubyBase r) . atomRange) atoms
        cs = annotationClusters shape (rubyAnnotation r)
        rubyEm = maximum (0:map (sizeInline . fromMaybe (shapedSize shape) . clusterSize) cs)
        excess = sum (map clusterAdvance cs)-sum (map atomOwn bases)
        jis = kind == Jukugo || setting (requestStyle req) "ruby.group_distribution" /= "flush"
        internal = rubyWeights (if jis then 2 else 1) (map (rubyTextClass req (requestText req) source) (annotationClusters (requestText req) (rubyBase r)))

singleTabField :: Request -> [Atom] -> Range -> Bool
singleTabField req atoms range = any precedes atoms && all endsField atoms
  where
    precedes a = rangeEnd (atomRange a) == rangeStart range && lineTabAtom req a
    endsField a = rangeStart (atomRange a) /= rangeEnd range || lineTabAtom req a

-- | A reading before the first tab has two exterior clearances.
-- | Inside jidori the tab and the run floor are first measured without either clearance.
initialMono :: Request -> [Atom] -> Maybe (Range,Unit,Unit,Maybe Range)
initialMono req atoms@(a:sign:_) | lineTabAtom req sign, not (parallelAtom req a) =
  case demands of
    [] -> Nothing
    xs -> let lead = maximum (map fst xs)
              tailSpace = maximum (map snd xs)
              run = find (\r -> r `contains` atomRange sign) [r | (_,Jidori r _) <- atomConstructs a]
          in Just (atomRange a,lead,tailSpace,run)
  where
    demands = [(max 0 (center-overhang req atoms True a rubyEm),excess-center)
              | Ruby _ Mono shape runs <- requestConstructs req, r <- runs, rubyBase r == atomRange a
              , let cs = annotationClusters shape (rubyAnnotation r)
              , let rubyEm = maximum (0:map (sizeInline . fromMaybe (shapedSize shape) . clusterSize) cs)
              , let excess = sum (map clusterAdvance cs)-atomOwn a
              , excess > 0, let center = excess `quot` 2]
initialMono _ _ = Nothing

clearTabFields :: Request -> [Atom] -> [Placement] -> ([Placement],Unit)
clearTabFields req atoms placements
  | Map.null demands && initial == Nothing = (placements,0)
  | otherwise = walk 0 placements
  where
    initial = initialMono req atoms
    demands = Map.fromListWith max
      [(rubyBase r,excess) | Ruby _ Mono shape runs <- requestConstructs req, r <- runs
      , singleTabField req atoms (rubyBase r)
      , a <- atoms, atomRange a == rubyBase r
      , let excess = sum (map clusterAdvance (annotationClusters shape (rubyAnnotation r)))-atomOwn a
      , excess > 0]
    signs = Map.fromList [(atomRange a,()) | a <- atoms, lineTabAtom req a]
    bodies = Map.fromList [(atomRange a,atomOwn a) | a <- atoms]
    labels = Map.fromList [(atomRange a,atomText a) | a <- atoms]
    fieldAfter :: Range -> [Placement] -> [TabTarget]
    fieldAfter sign = field
      where
        field [] = []
        field (q:qs)
          | Map.member at signs = [TabBoundary]
          | otherwise = TabText (Map.findWithDefault "" at labels) width : field qs
          where
            at = placementRange q
            final = case qs of
              [] -> True
              next:_ -> Map.member (placementRange next) signs
            endsRun (Jidori run _) = run `contains` sign && rangeEnd run == rangeEnd at
            endsRun _ = False
            width
              | final && any endsRun (requestConstructs req) = Map.findWithDefault (placementAdvance q) at bodies
              | otherwise = placementAdvance q
    walk :: Unit -> [Placement] -> ([Placement],Unit)
    walk displacement [] = ([],displacement)
    walk displacement (p:ps) = (adjusted:rest,total)
      where
        (rest,total) = walk held ps
        held = case initial of
          Just (_,lead,_,Just run) | rangeEnd run == rangeEnd range -> max lead next
          _ -> next
        range = placementRange p
        raw = placementAdvance p
        shifted = p { placementInline=placementInline p+displacement }
        leading = case ps of
          q:_ -> Map.findWithDefault 0 (placementRange q) demands `quot` 2
          _ -> 0
        crossed stop = placementInline p < tabPosition stop && tabPosition stop <= placementInline shifted
        gap
          | displacement > 0 && any crossed (requestTabStops req) =
              fromMaybe (sizeInline (shapedSize (requestText req)))
                (tabAdvance req (placementInline shifted) (fieldAfter range ps))
          | otherwise = max 0 (raw-displacement)
        excess = Map.findWithDefault 0 range demands
        trailing = excess-excess `quot` 2
        body = Map.findWithDefault 0 range bodies
        (adjusted,next)
          | Just (base,lead,tailSpace,run) <- initial, base == range =
              case run of
                Nothing -> (shifted { placementAdvance=raw-tailSpace },displacement)
                Just _ -> (shifted { placementInline=placementInline shifted+lead },displacement+lead+tailSpace)
          | Map.member range signs =
              (shifted { placementAdvance=if gap < leading then 0 else gap }, displacement+max gap leading-raw)
          | excess > 0 = (shifted,displacement+max 0 (body+trailing-raw))
          | otherwise = (shifted,displacement)

valueAt :: Int -> [Unit] -> Unit
valueAt n xs = case drop n xs of a:_ -> a; [] -> 0

scriptRanges :: [(Int,Int,Text.Text)]
scriptRanges = foldr entry [] (rows $(embed "spec/derived/scripts.tsv"))
  where
    entry :: [Text.Text] -> [(Int,Int,Text.Text)] -> [(Int,Int,Text.Text)]
    entry (s:a:b:_) rest = case (hex a,hex b) of (Just x,Just y) -> (x,y,s):rest; _ -> rest
    entry _ rest = rest
    hex :: Text.Text -> Maybe Int
    hex t = case readHex (Text.unpack t) of [(n,"")] -> Just n; _ -> Nothing

overhang :: Request -> [Atom] -> Bool -> Atom -> Unit -> Unit
overhang req atoms before base rubyEm = min rubyEm $ case neighborOf atoms before base of
  Nothing -> if before && rangeStart (atomRange base) == 0 && setting st "ruby.overhang_indent" == "permitted" then requestFirstLineIndent req else 0
  Just a
    | spacedTowards before a, space <- gap a, space > 0 -> space
    | atomClass a == 5 -> gap a + parts rubyEm 360
    | before && atomClass a == 1 || not before && atomClass a `elem` [2,6,7] -> atomOwn a
    | atomClass a `elem` [8,14] -> atomOwn a
    | overhangKana == "any" -> atomOwn a
    | kana a && overhangKana /= "none" && (overhangKana /= "jis" || kanaScript a == "Hiragana") -> atomOwn a
    | otherwise -> 0
  where
    st = requestStyle req
    overhangKana = setting st "ruby.overhang_kana"
    gap a = if before then naturalGap req a (Just base) else naturalGap req base (Just a)
    kana a = kanaScript a `elem` ["Hiragana","Katakana"]
    kanaScript a = case Text.uncons (atomText a) of Just (c,_) -> fromMaybe "" (lookup True [(fromEnum c >= lo && fromEnum c <= hi,s) | (lo,hi,s) <- scriptRanges]); _ -> ""

neighborOf :: [Atom] -> Bool -> Atom -> Maybe Atom
neighborOf atoms before base = if before then find ((==rangeStart (atomRange base)) . rangeEnd . atomRange) atoms else find ((==rangeEnd (atomRange base)) . rangeStart . atomRange) atoms

-- | A comma, full stop or closing bracket before a base and an opening bracket after it hold their space on the side of the base.
spacedTowards :: Bool -> Atom -> Bool
spacedTowards before a = if before then atomClass a `elem` [2,6,7] else atomClass a == 1

-- | A reading covers half a ruby character of a middle dot and none of the other marks, so the rest of its reach stands over their space.
spaceUnder :: [Atom] -> Bool -> Atom -> Unit -> Unit -> Unit
spaceUnder atoms before base rubyEm reach = case neighborOf atoms before base of
  Just a | atomClass a == 5 -> max 0 (reach-parts rubyEm 360)
         | spacedTowards before a -> reach
  _ -> 0

-- | Leave each reading the space that it stands over (§3.3.8, rules 2 and 4).
-- | The two sides of a final middle dot are one choice (§D.2 note 5), so a reading that needs a part of the first side keeps both.
holdReadings :: Request -> [Atom] -> [Piece] -> [Gap] -> [Gap]
holdReadings req atoms pieces gaps = case (reverse gaps,reverse held) of
  (end:before:_,_:narrowed:rest)
    | [(3,quarter,True)] <- gapReductions end, paired quarter narrowed < paired quarter before ->
        reverse (end { gapReductions = [] }:narrowed { gapReductions = [] }:rest)
  _ -> held
  where
    needs = Map.fromListWith (\(a,b) (c,d) -> (max a c,max b d)) [(i,(a,b)) | (i,a,b) <- rubyNeeds (rubyPlan req atoms)]
    held = zipWith3 hold pieces (map Just (drop 1 pieces) ++ [Nothing]) gaps
    hold :: Piece -> Maybe Piece -> Gap -> Gap
    hold p next g = g { gapReductions = [(stage,if stage == 1 then cap else min cap free,discrete) | (stage,cap,discrete) <- gapReductions g] }
      where free = max 0 (gapNatural g-max (need snd (pieceLast p)) (maybe 0 (need fst . pieceFirst) next))
    need side a = maybe 0 side (Map.lookup (atomIndex a) needs)
    paired quarter g = min quarter (sum [cap | (4,cap,_) <- gapReductions g])

isTrailing :: Request -> Attachment -> Bool
isTrailing req = (\mark -> Map.member (attachmentConstruct mark) trailing)
  where trailing = Map.fromList [(i,()) | (i,Script _ _ Subscript) <- zip [0..] (requestConstructs req)]

annotationBands :: Request -> [Attachment] -> (Unit,Unit)
annotationBands req marks = (depth False,depth True)
  where
    trailing = isTrailing req
    depth side = maximum (0:[sizeBlock (attachmentSize a) | a <- marks, trailing a == side])

annotate :: Request -> [Atom] -> [Placement] -> ([Placement],[Attachment],Unit)
annotate req atoms placements = (map shiftBase placements,map raise raw,baseHeight+room+after)
  where
    leadingShares = rubyLeads (rubyPlan req atoms)
    raw = concatMap annotation (zip [0..] (requestConstructs req))
    (room,after) = annotationBands req raw
    trailing = isTrailing req
    pieces = structuralPieces req atoms
    baseHeight = maximum (sizeBlock (shapedSize (requestText req)) : map pieceHeight pieces)
    noteCenters = mapMaybe pieceBlockCentering pieces
    shiftBase :: Placement -> Placement
    shiftBase p = movePlacement 0 (room+centering+noteCentering) p
      where
        noteCentering = case find ((placementRange p `elem`) . centeredMembers) noteCenters of
          Just note -> let depth = centeredDepth note
                       in blockStartMargin (requestWritingMode req) (baseHeight-depth) (centeredBlockOffset baseHeight depth)
          Nothing -> 0
        tcy = find (\k -> case k of TateChuYoko r -> contains r (placementRange p); _ -> False) (requestConstructs req)
        centering = case tcy of
          Just (TateChuYoko r) | placementTransform p == TateChuYokoTransform ->
            tateChuYokoRightMargin (max 0 (baseHeight-sum [atomRaw a | a <- atoms,contains r (atomRange a)]))
          _ -> 0
    raise a = a { attachmentBlock=if trailing a then room+baseHeight else room-sizeBlock (attachmentSize a) }
    selected range = filter (contains range . placementRange) placements
    inlineSpan :: Placement -> Unit
    inlineSpan p
      | placementTransform p == TateChuYokoTransform = sizeBlock (placementSize p)
      | otherwise = placementAdvance p
    annotation :: (Int,Construct) -> [Attachment]
    annotation (i,k) = case k of
      EmphasisDots range mark -> [Attachment i (Range 0 0) (placementInline p+(inlineSpan p-sizeInline size) `quot` 2) 0 0 size (requestWritingMode req) Identity (Just mark) | p <- selected range, let size = Size (parts (sizeInline (placementSize p)) 360) (parts (sizeBlock (placementSize p)) 360)]
      Script range shape _ -> map (\a -> a { attachmentTransform = scriptTurn range }) (centered i range shape)
      ReferenceMark range shape -> centered i range shape
      Ruby _ kind shape runs
        | phoneticJukugo req kind shape runs -> phoneticAttachments req atoms placements i shape (rubyRuns req atoms kind shape runs)
        | otherwise -> let source = prepareSource (shapedSource shape)
                       in concatMap (ruby i kind shape source) (rubyRuns req atoms kind shape runs)
      _ -> []
    scriptTurn :: Range -> Transform
    scriptTurn range
      | requestWritingMode req == VerticalRl && not (or [contains r range | TateChuYoko r <- requestConstructs req]) = RotateClockwise
      | otherwise = Identity
    centered :: Int -> Range -> ShapedText -> [Attachment]
    centered i range shape = case selected range of
      [] -> []
      p:ps -> let end x = placementInline x+inlineSpan x
                  width = foldl max (end p) (map end ps)-placementInline p
                  total = sum (map clusterAdvance (shapedClusters shape))
              in attach req i shape (placementInline p+(width-total) `quot` 2) (shapedClusters shape) []
    ruby :: Int -> RubyKind -> ShapedText -> PreparedSource -> RubyRun -> [Attachment]
    ruby i kind shape source r = case selected (rubyBase r) of
      [] -> []
      p:ps -> let cs = annotationClusters shape (rubyAnnotation r)
                  lastP = foldl (\_ x -> x) p ps
                  ownLast = maybe (placementAdvance lastP) atomOwn (find ((==placementRange lastP) . atomRange) atoms)
                  baseWidth = placementInline lastP+ownLast-placementInline p
                  width = sum (map clusterAdvance cs)
                  jis = kind == Jukugo || setting (requestStyle req) "ruby.group_distribution" /= "flush"
                  mono = kind == Mono || kind == Jukugo && length ps == 0 || null ps && width > baseWidth
                  katatsuki = requestWritingMode req == VerticalRl && setting (requestStyle req) "ruby.alignment" == "katatsuki"
                  delta = baseWidth-width
                  internal = rubyWeights (if jis then 2 else 1) (map (rubyTextClass req shape source) cs)
                  shares = if jis || not (null internal) && not (any (>0) internal) then weighted req (max 0 delta) (1:internal ++ [1]) else 0:weighted req (max 0 delta) internal ++ [0]
                  shift | Just leading <- lookup (i,rubyBase r) leadingShares = negate leading
                        | mono && delta >= 0 = if katatsuki then 0 else delta `quot` 2
                        | mono = negate ((negate delta) `quot` 2)
                        | delta < 0 = negate ((negate delta) `quot` 2)
                        | otherwise = valueAt 0 shares
                  gaps = if mono || delta < 0 then [] else drop 1 shares
              in attach req i shape (placementInline p+shift) cs gaps

attach :: Request -> Int -> ShapedText -> Unit -> [Cluster] -> [Unit] -> [Attachment]
attach req index shape start clusters gaps = snd (foldl place (start,[]) (zip clusters (gaps ++ repeat 0)))
  where
    place :: (Unit,[Attachment]) -> (Cluster,Unit) -> (Unit,[Attachment])
    place (x,as) (c,gap) = (x+clusterAdvance c+gap,as ++ [Attachment index (clusterRange c) x 0 (clusterAdvance c) (fromMaybe (shapedSize shape) (clusterSize c)) (requestWritingMode req) (annotationTransform (requestWritingMode req) (fromMaybe (shapedFrame shape) (clusterFrame c))) Nothing])

phoneticSpacing :: Request -> [Atom] -> ShapedText -> [RubyRun] -> [(Int,Unit,Unit)]
phoneticSpacing req atoms shape runs = phoneticAllocations req atoms shape runs (least 0 upper)
  where
    upper = sum [sum (map clusterAdvance (annotationClusters shape (rubyAnnotation r))) | r <- runs]
    fits n = fst (phoneticPositions req atoms shape runs (phoneticAllocations req atoms shape runs n))
    least :: Unit -> Unit -> Unit
    least lo hi | fits lo = lo
                | hi-lo <= 1 = hi
                | fits mid = least lo mid
                | otherwise = least mid hi
      where mid = (lo+hi) `quot` 2

phoneticAllocations :: Request -> [Atom] -> ShapedText -> [RubyRun] -> Unit -> [(Int,Unit,Unit)]
phoneticAllocations req atoms shape runs amount = concat (zipWith allocation runs shares)
  where
    weights = [if length cs > 2 then sum (map clusterAdvance cs) else 0 | r <- runs, let cs = annotationClusters shape (rubyAnnotation r)]
    shares = weighted req amount weights
    allocation :: RubyRun -> Unit -> [(Int,Unit,Unit)]
    allocation r n = case filter (contains (rubyBase r) . atomRange) atoms of
      [] -> []
      a:as -> let z = foldl (\_ x -> x) a as
                  atHead = case atoms of x:_ -> atomIndex x == atomIndex a; [] -> False
                  atEnd = case reverse atoms of x:_ -> atomIndex x == atomIndex z; [] -> False
                  halves = weighted req n [1,1]
                  before = if atHead && not atEnd then 0 else if atEnd && not atHead then n else valueAt 0 halves
              in [(atomIndex a,before,0),(atomIndex z,0,n-before)]

phoneticPositions :: Request -> [Atom] -> ShapedText -> [RubyRun] -> [(Int,Unit,Unit)] -> (Bool,[Unit])
phoneticPositions req atoms shape runs additions = solvePhonetic (phoneticBounds req atoms shape runs additions)

-- | The first reading of a compound can reach back from it, and the last one can reach on.
phoneticNeeds :: Request -> [Atom] -> ShapedText -> [RubyRun] -> [(Int,Unit,Unit)] -> [(Int,Unit,Unit)]
phoneticNeeds req atoms shape runs additions = take 1 (concatMap leading placed) ++ take 1 (concatMap trailing (reverse placed))
  where
    bounds = phoneticBounds req atoms shape runs additions
    placed = zip3 runs bounds (snd (solvePhonetic bounds))
    bases r = filter (contains (rubyBase r) . atomRange) atoms
    rubyEm r = maximum (0:map (sizeInline . fromMaybe (shapedSize shape) . clusterSize) (annotationClusters shape (rubyAnnotation r)))
    leading, trailing :: (RubyRun,(Unit,Unit,Unit,Unit),Unit) -> [(Int,Unit,Unit)]
    leading (r,(lo,_,_,_),at) = [(atomIndex a,spaceUnder atoms True a (rubyEm r) (max 0 (lo+overhang req atoms True a (rubyEm r)-at)),0) | a <- take 1 (bases r)]
    trailing (r,(_,hi,_,_),at) = [(atomIndex z,0,spaceUnder atoms False z (rubyEm r) (max 0 (at-hi+overhang req atoms False z (rubyEm r)))) | z <- take 1 (reverse (bases r))]

phoneticBounds :: Request -> [Atom] -> ShapedText -> [RubyRun] -> [(Int,Unit,Unit)] -> [(Unit,Unit,Unit,Unit)]
phoneticBounds req atoms shape runs additions = map boundsFor (zip [0..] runs)
  where
    positioned = snd (foldl place (0,[]) atoms)
    place :: (Unit,[(Atom,Unit)]) -> Atom -> (Unit,[(Atom,Unit)])
    place (x,ps) a =
      let before = sum [b | (i,b,_) <- additions,i == atomIndex a]
          after = sum [b | (i,_,b) <- additions,i == atomIndex a]
      in (x+before+atomOwn a+after,ps ++ [(a,x+before)])
    boundsFor :: (Int,RubyRun) -> (Unit,Unit,Unit,Unit)
    boundsFor (index,r) = case filter (contains (rubyBase r) . atomRange . fst) positioned of
      [] -> (0,0,0,0)
      (a,x):rest ->
        let (z,end) = foldl (\_ p -> p) (a,x) rest
            cs = annotationClusters shape (rubyAnnotation r)
            width = sum (map clusterAdvance cs)
            rubyEm = maximum (0:map (sizeInline . fromMaybe (shapedSize shape) . clusterSize) cs)
            beforeGap = sum [b | (i,b,_) <- additions,i == atomIndex a] + sum [b | (i,_,b) <- additions,any (\n -> atomIndex n == i && rangeEnd (atomRange n) == rangeStart (atomRange a)) atoms]
            afterGap = sum [b | (i,_,b) <- additions,i == atomIndex z] + sum [b | (i,b,_) <- additions,any (\n -> atomIndex n == i && rangeStart (atomRange n) == rangeEnd (atomRange z)) atoms]
            before = beforeGap + if index > 0 then rubyEm else overhang req atoms True a rubyEm
            after = afterGap + if index+1 < length runs then rubyEm else overhang req atoms False z rubyEm
        in (x-before,end+atomOwn z+after-width,x,width)
solvePhonetic :: [(Unit,Unit,Unit,Unit)] -> (Bool,[Unit])
solvePhonetic bounds = (valid,positions)
  where
    forward = snd (foldl forwardOne (Nothing,[]) bounds)
    forwardOne :: (Maybe Unit,[Unit]) -> (Unit,Unit,Unit,Unit) -> (Maybe Unit,[Unit])
    forwardOne (end,ps) (lo,hi,want,width) = let p = maybe id max end (max lo (min want hi)) in (Just (p+width),ps ++ [p])
    positions = snd (foldr backward (Nothing,[]) (zip bounds forward))
    backward :: ((Unit,Unit,Unit,Unit),Unit) -> (Maybe Unit,[Unit]) -> (Maybe Unit,[Unit])
    backward ((_,hi,_,width),p) (next,ps) = let x = min hi (maybe p (\n -> min p (n-width)) next) in (Just x,x:ps)
    valid = and [x>=lo && x<=hi | ((lo,hi,_,_),x) <- zip bounds positions] && and [a+w<=b | ((_,_,_,w),a,b) <- zip3 bounds positions (drop 1 positions)]

phoneticAttachments :: Request -> [Atom] -> [Placement] -> Int -> ShapedText -> [RubyRun] -> [Attachment]
phoneticAttachments req atoms placements index shape runs = concat (zipWith render runs starts)
  where
    additions = phoneticSpacing req atoms shape runs
    (_,starts) = solvePhonetic (map bounds (zip [0..] runs))
    positioned = [(a,p) | a <- atoms,p <- placements, placementRange p == atomRange a]
    bounds :: (Int,RubyRun) -> (Unit,Unit,Unit,Unit)
    bounds (runIndex,r) = case filter (contains (rubyBase r) . atomRange . fst) positioned of
      [] -> (0,0,0,0)
      (a,p):rest ->
        let (z,q) = foldl (\_ item -> item) (a,p) rest
            cs = annotationClusters shape (rubyAnnotation r)
            width = sum (map clusterAdvance cs)
            rubyEm = maximum (0:map (sizeInline . fromMaybe (shapedSize shape) . clusterSize) cs)
            beforeExtra = case find ((==rangeStart (atomRange a)) . rangeEnd . atomRange . fst) positioned of
              Just (n,prev) -> max 0 (placementInline p-placementInline prev-atomOwn n-naturalGap req n (Just a))
              Nothing -> sum [b | (i,b,_) <- additions,i == atomIndex a]
            afterExtra = case find ((==rangeEnd (atomRange z)) . rangeStart . atomRange . fst) positioned of
              Just (n,next) -> max 0 (placementInline next-placementInline q-atomOwn z-naturalGap req z (Just n))
              Nothing -> sum [b | (i,_,b) <- additions,i == atomIndex z]
            before = beforeExtra + if runIndex > 0 then rubyEm else overhang req atoms True a rubyEm
            after = afterExtra + if runIndex+1 < length runs then rubyEm else overhang req atoms False z rubyEm
        in (placementInline p-before,placementInline q+atomOwn z+after-width,placementInline p,width)
    render :: RubyRun -> Unit -> [Attachment]
    render r x = attach req index shape x (annotationClusters shape (rubyAnnotation r)) []
