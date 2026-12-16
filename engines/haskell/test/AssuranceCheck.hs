-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
module AssuranceCheck (assuranceChecks) where

import Control.Monad (unless)
import Data.List (sort)
import qualified Data.Map.Strict as Map
import qualified Data.Text as Text
import Arithmetic (costBound)
import Core (layout)
import Model

assuranceChecks :: IO ()
assuranceChecks = do
  mapM_ inspectRequest boundedRequests
  expectRanges "Equal zero-cost arrangements choose the earliest last-line start."
    (request [1,0,1] [Break 3 Allowed,Break 6 Allowed] 1 HorizontalTb) [Range 0 3,Range 3 9]
  let bracketed = (request [1,1,1] [Break 3 Allowed,Break 6 Allowed] 1 HorizontalTb)
        { requestText = ShapedText "「日」" (Size 1 1) FullEm (clusters [1,1,1]) }
  expectRanges "Ordinary breaks never split after an opening bracket or before a closing bracket."
    bracketed [Range 0 9]
  expectRanges "Mandatory boundaries override ordinary punctuation prohibitions."
    (bracketed { requestBreaks = [Break 3 Mandatory,Break 6 Mandatory] }) [Range 0 3,Range 3 6,Range 6 9]
  check "The ceiling remains a reachable nonnegative cost." (costBound 0 == 0 && costBound 4611686018427387903 == 4611686018427387903 && costBound 4611686018427387904 == 4611686018427387903)
  putStrLn ("AssuranceCheck: " ++ show (length boundedRequests) ++ " bounded source and geometry cases passed.")

boundedRequests :: [Request]
boundedRequests =
  [ request advances (at 3 first ++ at 6 second) extent mode
  | advances <- sequence (replicate 3 [0,1,2147483647])
  , first <- [Nothing,Just Allowed,Just Mandatory,Just Discretionary]
  , second <- [Nothing,Just Allowed,Just Mandatory,Just Discretionary]
  , extent <- [1,2,2147483647]
  , mode <- [HorizontalTb,VerticalRl]
  ]
  where
    at :: Int -> Maybe BreakKind -> [Break]
    at _ Nothing = []
    at offset (Just kind) = [Break offset kind]

request :: [Unit] -> [Break] -> Unit -> WritingMode -> Request
request advances breaks extent mode = Request
  (ShapedText "日本語" (Size 1 1) FullEm (clusters advances))
  extent breaks [] [] 0 Justify Nothing mode (Style "jlreq-2020" Map.empty)

clusters :: [Unit] -> [Cluster]
clusters advances = zipWith (\index advance -> Cluster (Range (index*3) ((index+1)*3)) advance Nothing Nothing TextRole) [0..] advances

inspectRequest :: Request -> IO ()
inspectRequest input = case layout input of
  Left reason -> fail ("A valid simple paragraph has no answer: " ++ show reason)
  Right (Refusal _ _) -> fail "A paragraph without constructs was refused."
  Right (Layout output diagnostics) -> do
    let ranges = map lineRange output
        placements = concatMap lineClusters output
        originals = shapedClusters (requestText input)
        expectedPairs = zip [0..] (map clusterRange originals)
        actualPairs = [(index,placementRange placement) | placement <- placements, ClusterOrigin index <- [placementOrigin placement]]
        edges = 0 : map (rangeEnd . clusterRange) originals
        joins = zip (map rangeEnd ranges) (drop 1 (map rangeStart ranges))
        mandatory = [breakOffset b | b <- requestBreaks input, breakKind b == Mandatory]
    check "Output lines cover the source from its first byte through its last byte." (case ranges of first:rest -> rangeStart first == 0 && rangeEnd (foldl (\_ r -> r) first rest) == 9; [] -> False)
    check "Output line ranges meet without gaps or overlaps." (all (uncurry (==)) joins)
    check "Output line boundaries are ordered shaped boundaries." (all (\r -> rangeStart r < rangeEnd r && rangeStart r `elem` edges && rangeEnd r `elem` edges) ranges)
    check "No output line crosses a mandatory boundary." (all (\r -> all (\boundary -> boundary <= rangeStart r || boundary >= rangeEnd r) mandatory) ranges)
    check "Every shaped cluster appears once with its original attribution." (length placements == length originals && sort actualPairs == expectedPairs)
    check "Cluster placements stay within their source line." (all (\line -> all (contained (lineRange line) . placementRange) (lineClusters line)) output)
    check "Caller-unit output scalars stay inside i32." (all inI32 (concatMap lineUnits output))
    check "Nonnegative extents and advances stay nonnegative." (all (\line -> lineInlineExtent line >= 0 && lineBlockExtent line >= 0 && all ((>=0) . placementAdvance) (lineClusters line)) output)
    check "Logical block origins follow the writing direction." (and (zipWith (direction (requestWritingMode input)) (map lineBlockOrigin output) (drop 1 (map lineBlockOrigin output))))
    let overfull = [lineRange line | line <- output, sum [clusterAdvance c | c <- originals, contained (lineRange line) (clusterRange c)] > requestLineExtent input]
        reported = [r | Diagnostic code _ (Just r) _ <- diagnostics, code == "layout.overfull"]
    check "Overfull reports use exact widths, including widths beyond i32." (sort overfull == sort reported)
    check "A simple ideographic paragraph emits no unrelated diagnostics." (all ((==Text.pack "layout.overfull") . diagnosticCode) diagnostics)

contained :: Range -> Range -> Bool
contained (Range start end) (Range first lastByte) = start <= first && lastByte <= end

inI32 :: Unit -> Bool
inI32 value = -2147483648 <= value && value <= 2147483647

lineUnits :: Line -> [Unit]
lineUnits line = [lineInlineOrigin line,lineBlockOrigin line,lineInlineExtent line,lineBlockExtent line] ++ concatMap placementUnits (lineClusters line)
  where
    placementUnits :: Placement -> [Unit]
    placementUnits p = [placementInline p,placementBlock p,placementAdvance p,sizeInline (placementSize p),sizeBlock (placementSize p)]

direction :: WritingMode -> Unit -> Unit -> Bool
direction HorizontalTb before after = before < after
direction VerticalRl before after = before > after

expectRanges :: String -> Request -> [Range] -> IO ()
expectRanges label input expected = case layout input of
  Right (Layout output _) -> check label (map lineRange output == expected)
  other -> fail (label ++ " " ++ show other)

check :: String -> Bool -> IO ()
check label condition = unless condition (fail label)
