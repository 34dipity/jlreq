-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
module Spacing (Gap (..), solid, sameLineContext, naturalGap, spacing, sourceEnd, reduceGaps, expandGaps) where

import Data.Maybe (fromMaybe)
import Data.Text (Text)
import qualified Data.Text as Text
import Text.Read (readMaybe)
import Arithmetic
import Model
import Normalize
import Spec

data Gap = Gap { gapNatural :: !Unit, gapReductions :: ![(Int,Unit,Bool)], gapExpansion :: !Int, gapCeiling :: !Unit, gapWeight :: !Unit, gapResidual :: !Bool } deriving (Eq,Show)

solid :: Unit -> Gap
solid em = Gap 0 [] 0 0 em False

fraction :: Text -> Unit
fraction x = case x of
  "1/8" -> 90
  "1/4" -> 180
  "1/2" -> 360
  "3/4" -> 540
  "1" -> 720
  _ -> 0

tokenSpace :: Unit -> Unit -> Text -> Unit
tokenSpace before after token = sum (map component (Text.splitOn " + " token))
  where
    component :: Text -> Unit
    component t = case Text.words t of
      [amount,"be"] -> parts before (fraction amount)
      [amount,"af"] -> parts after (fraction amount)
      [amount,"be","hang"] -> parts before (fraction amount)
      [amount,"af","hang"] -> parts after (fraction amount)
      _ -> 0

sameComplex :: Atom -> Atom -> Bool
sameComplex a b = case sharedConstruct a b of
  Just (EmphasisDots {}) -> False
  Just (Ruby _ Mono _ runs) -> any (\r -> rubyBase r `contains` atomRange a && rubyBase r `contains` atomRange b) runs
  Just (Ruby {}) -> True
  Just (Script {}) -> True
  Just (ReferenceMark {}) -> True
  Just (TateChuYoko {}) -> True
  Just (Jidori {}) -> True
  _ -> False

trailingClass :: Style -> Int -> (Atom -> Int) -> Atom -> Int
trailingClass st before classifyAfter b
  | before == 24 && atomClass b == 13 && listedKey (atomText b) == "%" &&
    setting st "kinsoku.level" `elem` ["loose","very-loose"] = 19
  | otherwise = classifyAfter b

spacingEm :: Request -> Atom -> Unit
spacingEm req x
  | requestWritingMode req == VerticalRl && verticalDigitMark = 0
  | atomClass x == 5 && atomRole x `elem` [UnitSymbol,GroupedNumeral,FormulaRole] = 0
  | atomRole x == WarichuBracket && atomClass x `elem` [1,2,28,29] = 0
  | otherwise = sizeInline (atomSize x)
  where
    verticalDigitMark = (atomClass x,atomRole x) `elem` [(5,DecimalPoint),(7,DigitGroupSeparator)]

-- | The stacked constructs that contain a sentence mark also contain its neighbor.
sameLineContext :: Request -> Atom -> Atom -> Bool
sameLineContext req a b = context a == context b
  where
    context :: Atom -> [Int]
    context atom = [i | (i,k) <- atomConstructs atom, offLineConstruct (requestWritingMode req) k]

naturalGap :: Request -> Atom -> Maybe Atom -> Unit
naturalGap req a next
  | lineTabAtom req a || maybe False (lineTabAtom req) next = 0
  | Just b <- next, sameComplex a b = 0
  | ca == 30 || cb == 30 = if ca `elem` [2,6,7] || cb == 1 then if ca == 30 then parts eb 360 else parts ea 360 else 0
  | Just b <- next, mathBoundary a b = formulaGap
  | ca == 4, atomRole a == SentenceTerminator, maybe True (sameLineContext req a) next =
      if cb `elem` [2,14,31] then 0 else ea
  | cb == 31 && ca == 2 && setting st "spacing.line_end_punctuation" == "solid" = 0
  | cb == 31 && ca == 5 && setting st "adjustment.reduction_table" == "table-4" = 0
  | cb == 31 && ca == 7 && setting st "spacing.line_end_full_stop_comma" == "jis" = 0
  | ca == 7 && cb == 5 && setting st "adjustment.reduction_table" == "table-4" = parts (maybe ea tableEm next) 180
  | cell 1 ca cb == "blank" && setting st "spacing.sentence_medial_dividing_mark" == "quarter-em" = medial
  | otherwise = tableAmount
  where
    st = requestStyle req
    ca = atomClass a
    cb = maybe 31 (trailingClass st ca atomClass) next
    ea = sizeInline (atomSize a)
    eb = maybe ea (sizeInline . atomSize) next
    tableEm = spacingEm req
    tableAmount = tokenSpace (tableEm a) (maybe ea tableEm next) (cell 1 ca cb)
    medial = (if ca == 4 && atomRole a == SentenceMedial && cb /= 31 then parts ea 180 else 0) + (if maybe False (\b -> atomClass b == 4 && atomRole b == SentenceMedial) next then parts eb 180 else 0)
    displayFormula = any (\k -> case k of Formula r -> r == Range 0 (sourceEnd req); _ -> False) (requestConstructs req)
    formulaGap
      | not displayFormula = 0
      | ca == 17 && cb `elem` [21,24,27] = parts ea 180
      | cb == 17 && ca `elem` [21,24,27] = parts eb 180
      | otherwise = 0
    mathBoundary :: Atom -> Atom -> Bool
    mathBoundary x y = case sharedConstruct x y of Just Formula {} -> True; _ -> False

sourceEnd :: Request -> Int
sourceEnd req = foldl (\_ c -> rangeEnd (clusterRange c)) 0 (shapedClusters (requestText req))

expansionClass :: Style -> Atom -> Int
expansionClass st a
  | level == "very-strict" = n
  | n == 9 && atomText a == "々" &&
    (level == "very-loose" || setting st "kinsoku.iteration_mark_at_line_head" /= "prohibited") = 19
  | n == 10 = 16
  | n == 11 = if atomText a < "゠" then 15 else 16
  | otherwise = n
  where
    n = atomClass a
    level = setting st "kinsoku.level"

spacing :: Request -> Atom -> Maybe Atom -> Gap
spacing req a next
  | lineTabAtom req a || maybe False (lineTabAtom req) next = solid em
  | Just b <- next, sameComplex a b = solid em
  | otherwise = Gap natural (wordReduction ++ reductions) expansion expansionLimit em (expansionToken == "residual")
  where
    st = requestStyle req
    ca = atomClass a
    cb = maybe 31 (trailingClass st ca atomClass) next
    em = if "af" `Text.isInfixOf` spaceToken && not ("be" `Text.isInfixOf` spaceToken) then maybe beforeEm (sizeInline . atomSize) next else beforeEm
    beforeEm = sizeInline (atomSize a)
    spaceToken = cell 1 ca cb
    natural = naturalGap req a next
    reducible = min natural (tokenSpace beforeEm (maybe beforeEm (sizeInline . atomSize) next) spaceToken)
    wordReduction = [(1,max 0 (atomOwn a-parts em 180),False) | isWordSpace a]
    table = case setting st "adjustment.reduction_table" of "table-4" -> 4; "table-5" -> 5; _ -> 3
    token = cell table ca cb
    stage = case reverse (Text.words token) of s:_ -> fromMaybe 0 (readMaybe (Text.unpack s)); _ -> 0
    comma = min natural (parts (spacingEm req a) 360)
    reductions
      | ca == 7 && cb == 5 && table == 3 = [(4,natural - comma,False),(5,comma,False)]
      | ca == 7 && cb == 5 && table == 5 = [(stage,max 0 (comma - parts beforeEm 180),False)]
      | Text.isInfixOf "=" token = [(stage,reducible,True)]
      | Text.isInfixOf "-" token && stage > 0 = [(stage,max 0 (reducible-floorAmount),False)]
      | otherwise = []
    floorAmount = case Text.splitOn "-" (Text.takeWhile (/=' ') token) of
      [_,f] -> parts em (fraction f)
      _ -> natural
    left = expansionClass st a
    right = maybe 31 (trailingClass st ca (expansionClass st)) next
    expansionToken = cell 6 left right
    blocked = cb == 31 || maybe False (\b -> ca == 8 && cb == 8 && sameKind st a b || ca == 27 && cb == 13 && quantityOrNumeral a) next
    expansion
      | blocked = 0
      | isWordSpace a = 1
      | expansionToken == "residual" = 4
      | expansionToken == "0-1/4 stage 3" = 3
      | expansionToken == "1/4-1/2 stage 2" && table /= 5 && expansionLimit > 0 = 2
      | ca == 27 && cb == 27 && setting st "adjustment.expansion_order" == "implementation" = 4
      | otherwise = 0
    expansionLimit
      | isWordSpace a = max 0 (parts em 360-atomOwn a)
      | expansionToken == "0-1/4 stage 3" = parts em 180
      | expansionToken == "1/4-1/2 stage 2" = max 0 (parts em maxParts - natural)
      | otherwise = 2147483647
    maxParts
      | (left,right) `elem` [(19,27),(27,19)] = case setting st "adjustment.japanese_latin_expansion_ceiling" of "third-em" -> 240; "rigid" -> 180; _ -> 360
      | otherwise = 360

reduceGaps :: Style -> Unit -> [Gap] -> [Unit]
reduceGaps st excess original = snd (foldl stage (excess,replicate (length gaps) 0) [1..6])
  where
    gaps = case reverse original of
      end:before:rest | [(3,quarter,True)] <- gapReductions end, quarter > 0 ->
        let split (4,cap,_) = [(3,min cap quarter,True),(4,max 0 (cap-quarter),False)]
            split site = [site]
            paired = before { gapReductions = concatMap split (gapReductions before) }
        in reverse (end:paired:rest)
      _ -> original
    stage :: (Unit,[Unit]) -> Int -> (Unit,[Unit])
    stage (left,values) n
      | left <= 0 = (left,values)
      | otherwise = (max 0 (left-sum taken),zipWith (+) values taken)
      where
        caps = [sum [cap | (order,cap,_) <- gapReductions g, order == n] | g <- gaps]
        discrete = [any (\(order,_,d) -> order == n && d) (gapReductions g) | g <- gaps]
        weight = if n == 1 then const 1 else gapWeight
        taken = if or discrete then caps else distribute trailing left (zip (map weight gaps) caps)
    trailing = setting st "adjustment.remainder" == "trailing"

expandGaps :: Style -> Unit -> [Gap] -> [Unit]
expandGaps st shortfall gaps = finish (foldl stage (shortfall,replicate (length gaps) 0) [1..3])
  where
    trailing = setting st "adjustment.remainder" == "trailing"
    stage :: (Unit,[Unit]) -> Int -> (Unit,[Unit])
    stage (left,values) n = (left-sum taken,zipWith (+) values taken)
      where taken = distribute trailing left [(gapWeight g,if gapExpansion g == n then gapCeiling g else 0) | g <- gaps]
    finish :: (Unit,[Unit]) -> [Unit]
    finish (left,values)
      | left <= 0 = values
      | otherwise = zipWith (+) values (distribute trailing left [(gapWeight g,if active g then 4611686018427387903 else 0) | g <- gaps])
      where
        active g = gapExpansion g `elem` [2,3,4] || gapExpansion g == 1 && gapResidual g
