-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
module Normalize
  ( Atom (..), PreparedSource, prepareSource, preparedSlice
  , contains, inside, sourceSlice, normalize, sameKind
  , reclassified, sharedConstruct, canSplitConstruct, breakLegal, isWordSpace, quantityOrNumeral
  , lineTabAtom, paragraphSearchWork, middleDotTrimBefore, middleDotTrimAfter
  ) where

import qualified Data.ByteString as BS
import Data.List (find)
import qualified Data.Map.Strict as Map
import Data.Maybe (fromMaybe)
import qualified Data.Set as Set
import Data.Text (Text)
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import Arithmetic
import Model
import Spec

data Atom = Atom
  { atomIndex :: !Int, atomRange :: !Range, atomText :: !Text
  , atomSize :: !Size, atomFrame :: !Frame, atomRole :: !Role
  , atomClass :: !Int, atomOwn :: !Unit, atomRaw :: !Unit
  , atomTrims :: ![Trim], atomConstructs :: ![(Int,Construct)]
  } deriving (Eq,Show)

contains :: Range -> Range -> Bool
contains (Range a b) (Range c d) = a <= c && d <= b

inside :: Int -> Range -> Bool
inside x (Range a b) = a < x && x < b

newtype PreparedSource = PreparedSource BS.ByteString

prepareSource :: Text -> PreparedSource
prepareSource txt = PreparedSource (Encoding.encodeUtf8 txt)

preparedSlice :: PreparedSource -> Range -> Text
preparedSlice (PreparedSource bytes) (Range a b) = Encoding.decodeUtf8 (BS.take (b-a) (BS.drop a bytes))

sourceSlice :: Text -> Range -> Text
sourceSlice txt range = preparedSlice (prepareSource txt) range

isWordSpace :: Atom -> Bool
isWordSpace a = atomText a == " " && atomFrame a == Proportional && atomRole a == TextRole

quantityOrNumeral :: Atom -> Bool
quantityOrNumeral a = atomRole a == QuantitySymbol || case Text.uncons (atomText a) of
  Just (c,rest) -> '0' <= c && c <= '9' && Text.null rest
  Nothing -> False

lineTabAtom :: Request -> Atom -> Bool
lineTabAtom req atom = atomText atom == "\t" && not (offLineAt req (rangeStart (atomRange atom)))

-- | The four totals describe every reachable start and the subset whose line contains a tab.
-- The raw count also includes forbidden starts since the previous mandatory break.
data SearchWork = SearchWork
  { workUsed :: !Integer, rawStarts :: !Integer
  , activeStarts :: !Integer, spanTotal :: !Integer
  , tabStarts :: !Integer, tabSpanTotal :: !Integer
  }

startPartition :: Integer -> SearchWork
startPartition used = SearchWork used 0 1 0 0 0

-- | Charge an admitted end after extending each pending span by one cluster.
-- A tab in the current cluster reaches every active start.
chargeCluster :: Integer -> Bool -> Bool -> Bool -> Bool -> SearchWork -> SearchWork
chargeCluster constructs declared admitted forced tab work =
  if forced then startPartition used else SearchWork used raw active spans tagged tabSpans
  where
    raw = if admitted || declared then rawStarts work + 1 else rawStarts work
    spans = spanTotal work + activeStarts work
    tagged = if tab then activeStarts work else tabStarts work
    tabSpans = if tab then spans else tabSpanTotal work + tagged
    active = if admitted then activeStarts work + 1 else activeStarts work
    charge = raw + spans + activeStarts work * constructs + tabSpans + tagged
    used = if admitted then workUsed work + charge else workUsed work

-- | Store the normalized width through a raw start and its best prefix overrun.
-- Unreachable starts still occupy a slot but never trigger the stopping criterion.
data SearchSlot = SearchSlot
  { slotOffset :: !Int, slotWidth :: !Unit, slotReachable :: !Bool, slotCost :: Unit }

-- | The prefix bound excludes the final cluster.
-- A tie can improve the secondary score, so the stopping test is strict.
inspectSlot :: (Int -> Int -> Unit) -> Unit -> Int -> Unit -> SearchSlot
  -> (Unit -> (Integer,Unit)) -> Unit -> (Integer,Unit)
inspectSlot width available end before slot rest best =
  if slotReachable slot && next < bound then (1,next)
  else (1 + fst later,if next == 0 then 0 else snd later)
  where
    bound = costBound (max 0 (before - slotWidth slot - available))
    overrun = max 0 (width (slotOffset slot) end - available)
    total = costBound (slotCost slot + overrun)
    next = if slotReachable slot && best > 0 then min best total else best
    later = rest next

-- | Accumulate inspection counts separately from the prefix costs.
-- A fitting partition needs no measurements until a later endpoint can prune.
data RegularWork = RegularWork
  { regularUsed :: !Integer, regularRaw :: !Integer, regularMinimum :: !Unit
  , partitionMinimum :: !Unit, previousTerminator :: !Bool, regularSlots :: ![SearchSlot] }

regularStart :: RegularWork
regularStart = RegularWork 0 0 0 0 False [SearchSlot 0 0 True 0]

chargeRegular :: (Int -> Int -> Unit) -> Unit -> Map.Map Int BreakKind -> Set.Set Int
  -> RegularWork -> Atom -> RegularWork
chargeRegular width available stated permitted prior atom =
  if forced then RegularWork used 0 through through terminator [slot]
  else RegularWork used raw through base terminator slots
  where
    end = rangeEnd (atomRange atom)
    admitted = Set.member end permitted
    forced = admitted && Map.lookup end stated == Just Mandatory
    candidate = admitted || Map.member end stated
    raw = if candidate then regularRaw prior + 1 else regularRaw prior
    terminator = atomClass atom == 4 && atomRole atom == SentenceTerminator
    carried = atomClass atom == 14 && previousTerminator prior
    own = if isWordSpace atom || carried then 0 else atomOwn atom
    before = regularMinimum prior
    through = before + own
    base = partitionMinimum prior
    result = foldr (inspectSlot width available end before) (\v -> (0,v)) (regularSlots prior) (costBound 9223372036854775807)
    charge = if before - base <= available then raw else fst result
    used = if admitted then regularUsed prior + charge else regularUsed prior
    slot = SearchSlot end through admitted (snd result)
    slots = if candidate then slot : regularSlots prior else regularSlots prior

-- | Ordinary lines use the fitted width to project the first cost component.
-- Constructs and line tabs disable pruning and charge their full spans.
paragraphSearchWork :: Request -> [Atom] -> [Int] -> (Int -> Int -> Unit) -> Integer
paragraphSearchWork req atoms ends width =
  if null structures && not (any (lineTabAtom req) atoms)
  then regularUsed (foldl' (chargeRegular width (requestLineExtent req) declared permitted) regularStart atoms)
  else workUsed (foldl' visit (startPartition 0) atoms)
  where
    structures = requestConstructs req
    count = toInteger (length structures)
    permitted = Set.fromList ends
    declared = Map.fromList (map (\b -> (breakOffset b,breakKind b)) (requestBreaks req))
    visit :: SearchWork -> Atom -> SearchWork
    visit work atom =
      chargeCluster count stated admitted forced (lineTabAtom req atom) work
      where
        offset = rangeEnd (atomRange atom)
        admitted = Set.member offset permitted
        forced = Map.lookup offset declared == Just Mandatory && admitted
        stated = Map.member offset declared && not (any (internal offset) structures)
    internal :: Int -> Construct -> Bool
    internal offset (Furiwake r _ _) = inside offset r
    internal _ _ = False

middleDotTrimBefore :: Unit -> Unit
middleDotTrimBefore surplus = surplus `quot` 2

middleDotTrimAfter :: Unit -> Unit
middleDotTrimAfter surplus = surplus-middleDotTrimBefore surplus

annotationClass :: Construct -> Maybe Int
annotationClass construct = case construct of
  Ruby _ Jukugo _ _ -> Just 23
  Ruby {} -> Just 22
  EmphasisDots {} -> Just 21
  Script {} -> Just 21
  ReferenceMark {} -> Just 20
  _ -> Nothing

firstAnnotationClass :: [Construct] -> Maybe Int
firstAnnotationClass [] = Nothing
firstAnnotationClass (construct:rest) = case annotationClass construct of
  Just value -> Just value
  Nothing -> firstAnnotationClass rest

isTateChuYoko :: Construct -> Bool
isTateChuYoko construct = case construct of
  TateChuYoko {} -> True
  _ -> False

isFormula :: Construct -> Bool
isFormula construct = case construct of
  Formula {} -> True
  _ -> False

constructClass :: WritingMode -> Int -> Maybe Int -> [Construct] -> Int
constructClass mode ordinary math constructs =
  if mode == VerticalRl && any isTateChuYoko constructs then 30
  else case firstAnnotationClass constructs of
    Just value -> value
    Nothing -> if any isFormula constructs then fromMaybe ordinary math else ordinary

normalize :: Request -> [Atom]
normalize request = zipWith atom [0..] (shapedClusters shape)
  where
    shape = requestText request
    source = prepareSource (shapedSource shape)
    atom :: Int -> Cluster -> Atom
    atom index c = Atom index r txt size frame role class' own raw trims constructs
      where
        r = clusterRange c
        txt = preparedSlice source r
        size = fromMaybe (shapedSize shape) (clusterSize c)
        frame = fromMaybe (shapedFrame shape) (clusterFrame c)
        role = clusterRole c
        constructs = [(i,k) | (i,k) <- zip [0..] (requestConstructs request), constructRange k `contains` r]
        ordinary = classify (requestStyle request) (requestWritingMode request) frame size role txt
        class' = constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd constructs)
        raw = clusterAdvance c
        half = parts (sizeInline size) 360
        surplus = max 0 (raw-half)
        own | class' /= 30, any (isFormula . snd) constructs, Just _ <- mathClass txt = sizeInline size
            | class' `elem` [1,2,5,6,7] && frame == FullEm = min raw half
            | otherwise = raw
        trims
          | frame /= FullEm || surplus == 0 = []
          | class' == 1 = [Trim index surplus Before "3.1.2"]
          | class' `elem` [2,6,7] = [Trim index surplus After "3.1.2"]
          | class' == 5 = [Trim index amount side "3.1.2" | (amount,side) <- [(middleDotTrimBefore surplus,Before),(middleDotTrimAfter surplus,After)],amount > 0]
          | otherwise = []

sameKind :: Style -> Atom -> Atom -> Bool
sameKind st a b = atomText a == atomText b || setting st "spacing.inseparable_kind" == "mark-family" && all (`elem` ["〳","〴","〵"]) [atomText a,atomText b]

reclassified :: Style -> Atom -> Int
reclassified st a
  | setting st "kinsoku.level" == "very-strict" = n
  | n == 9 && atomText a == "々" && setting st "kinsoku.iteration_mark_at_line_head" /= "prohibited" = 19
  | setting st "kinsoku.relaxation_mechanism" == "matrix" = n
  | n == 10 = 16
  | n == 11 = if atomText a < "゠" then 15 else 16
  | otherwise = n
  where n = atomClass a

sharedConstruct :: Atom -> Atom -> Maybe Construct
sharedConstruct a b = snd <$> find (\(i,_) -> any ((==i) . fst) (atomConstructs b)) (atomConstructs a)

canSplitConstruct :: [Atom] -> Construct -> Int -> Bool
canSplitConstruct atoms k offset = case k of
  EmphasisDots {} -> True
  Warichu {} -> True
  Furiwake {} -> False
  Ruby _ Group _ _ -> False
  Ruby _ _ _ runs -> any ((==offset) . rangeEnd . rubyBase) runs
  Formula {} -> any (\a -> (rangeStart (atomRange a) == offset || rangeEnd (atomRange a) == offset) && mathClass (atomText a) /= Nothing) atoms
  _ -> False

breakLegal :: Style -> Atom -> Atom -> Bool
breakLegal st a b
  | ca `elem` [1,28] || cb `elem` [2,6,7,29] = False
  | ca `elem` [17,18] || cb `elem` [17,18] = True
  | relaxed a || relaxed b || relaxedPair = True
  | ca == 8 && cb == 8 = (atomText a,atomText b) `notElem`
      [("—","—"),("…","…"),("‥","‥"),("〳","〵"),("〴","〵")]
  | ca == 24 && cb == 27 = setting st "kinsoku.grouped_numeral_before_western" == "breakable"
  | ca == 27 && cb == 13 && quantityOrNumeral a = False
  | ca == cb && ca `elem` [21,22,23,30] = case sharedConstruct a b of
      Nothing -> True
      Just k -> canSplitConstruct [a,b] k (rangeEnd (atomRange a))
  | otherwise = cell 2 (reclassified st a) (reclassified st b) == "blank"
  where
    ca = atomClass a
    cb = atomClass b
    level = setting st "kinsoku.level"
    relaxed :: Atom -> Bool
    relaxed x
      | level == "very-strict" = False
      | level == "very-loose" && atomClass x `elem` [3,4,5,9,12,13] = True
      | level == "loose" && (atomClass x == 3 || atomClass x == 5 && listedKey (atomText x) == "・" || atomClass x == 13 && listedKey (atomText x) == "%") = True
      | setting st "kinsoku.relaxation_mechanism" == "matrix" = atomClass x `elem` [10,11] || atomClass x == 9 && atomText x == "々" && setting st "kinsoku.iteration_mark_at_line_head" /= "prohibited"
      | otherwise = False
    relaxedPair = ca == 8 && cb == 8 && (level == "very-loose" && sameKind st a b || level == "loose" && atomText a == atomText b && atomText a `elem` ["…","‥"])
