-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
module ConstructsCheck (constructChecks) where

import Control.Monad (forM_, unless)
import qualified Data.Map.Strict as Map
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import qualified Data.ByteString as BS
import Constructs
import Core (layout)
import Model
import Normalize

constructChecks :: IO ()
constructChecks = do
  check "An empty structural stream yields no partial piece." (null (structuralPieces (sample 0 []) []))
  preparedRubyChecks
  annotationOrientationChecks
  westernRubyChecks
  forM_ [1..8] $ \count -> do
    let req = sample count [Warichu (Range 0 (count*3))]
        atoms = normalize req
        pieces = structuralPieces req atoms
        ps = concatMap piecePlacements pieces
    check "Stacking preserves every source occurrence exactly once." (map placementRange ps == map atomRange atoms)
    check "A stacked note reports the paragraph height." (all ((==1000) . pieceHeight) pieces)
    check "Balanced equal-size notes occupy the ceiling of half their advances." (sum (map pieceWidth pieces) == toInteger ((count+1) `quot` 2)*1000)
    let jidori = req { requestConstructs=[Jidori (Range 0 (count*3)) (count+2)] }
        jidoriPs = structuralPieces jidori (normalize jidori)
    check "Jidori fills its declared cells even with no internal boundary." (sum (map pieceWidth jidoriPs) == toInteger (count+2)*1000)
  forM_ [HorizontalTb,VerticalRl] $ \mode -> do
    let req = (sample 2 [EmphasisDots (Range 0 6) '•']) { requestWritingMode=mode }
        atoms = normalize req
        placements = concatMap piecePlacements (structuralPieces req atoms)
        (base,marks,height) = annotate req atoms placements
    check "Emphasis reserves one common annotation band." (height == 1500 && all ((==500) . placementBlock) base)
    check "Each emphasized occurrence has its own mark inside the annotation band." (length marks == 2 && all ((==0) . attachmentBlock) marks)
    check "A repeated symbol has an empty annotation-source range." (all ((==Range 0 0) . attachmentRange) marks)
  let shape = ShapedText "にほんごかな" (Size 500 500) FullEm [Cluster (Range (n*3) ((n+1)*3)) 500 Nothing Nothing TextRole | n <- [0..5]]
      ruby = Ruby (Range 0 6) Group shape [RubyRun (Range 0 6) (Range 0 18)]
      req = sample 2 [ruby]
      pads = rubySpacing req (normalize req)
  check "Long group ruby distributes precisely its surplus to the base." (sum [a+b | (_,a,b) <- pads] == 1000)
  check "JIS group distribution gives its end gaps half an internal gap." (pads == [(0,250,500),(1,0,250)])
  let monoShape = ShapedText "にほんごかなかん" (Size 500 500) FullEm [Cluster (Range (n*3) ((n+1)*3)) 500 Nothing Nothing TextRole | n <- [0..7]]
      mono = sample 2 [Ruby (Range 0 6) Mono monoShape [RubyRun (Range 0 3) (Range 0 12),RubyRun (Range 3 6) (Range 12 24)]]
      monoPads = rubySpacing mono (normalize mono)
  check "Two mono-ruby requests for one separation combine by maximum." (sum [a+b | (_,a,b) <- monoPads] == 1500)
  let tcy = (sample 3 [TateChuYoko (Range 0 6),TateChuYoko (Range 6 9)]) { requestWritingMode=VerticalRl }
      tcyAtoms = normalize tcy
      (tcyBase,_,tcyHeight) = annotate tcy tcyAtoms (concatMap piecePlacements (structuralPieces tcy tcyAtoms))
  check "Every tate-chu-yoko run centers inside the common line depth." (tcyHeight == 2000 && map placementBlock tcyBase == [1000,0,500])
  let spaceBase = sample 3 []
      spaceShape = (requestText spaceBase) { shapedSource="　日日" }
      shortRuby = shape { shapedSource="にほん", shapedClusters=take 3 (shapedClusters shape) }
      spaceRuby = spaceBase { requestText=spaceShape,requestConstructs=[Ruby (Range 3 6) Group shortRuby [RubyRun (Range 3 6) (Range 0 9)]] }
  check "An ideographic space permits a ruby character of overhang." (sum [a+b | (_,a,b) <- rubySpacing spaceRuby (normalize spaceRuby)] == 250)
  forM_ [Allowed,Mandatory,Discretionary] $ \kind -> do
    let furiwake = (sample 3 [Furiwake (Range 0 9) 2 200]) { requestBreaks=[Break 3 kind] }
        furiwakePieces = structuralPieces furiwake (normalize furiwake)
    check "Each stated furiwake boundary starts a subline, regardless of break kind." (map placementBlock (concatMap piecePlacements furiwakePieces) == [0,1200,1200])
  let outer = Warichu (Range 0 9)
      inner = TateChuYoko (Range 0 6)
      nested cs = let request = (sample 3 cs) { requestWritingMode=VerticalRl } in concatMap piecePlacements (structuralPieces request (normalize request))
  check "Nested structure geometry follows containment rather than declaration order." (nested [inner,outer] == nested [outer,inner])
  let offline = (sample 3 [Warichu (Range 0 5)]) { requestText=ShapedText "\ta日" (Size 1000 1000) FullEm
        [ Cluster (Range 0 1) 10 Nothing Nothing TextRole
        , Cluster (Range 1 2) 1000 Nothing (Just Proportional) TextRole
        , Cluster (Range 2 5) 1000 Nothing Nothing TextRole
        ] }
      offlineAtoms = normalize offline
      offlinePieces = structuralPieces offline offlineAtoms
      (offlinePlacements,_,_) = annotate offline offlineAtoms (concatMap piecePlacements offlinePieces)
  check "An off-line tab keeps the ordinary quarter-em spacing inside a note." (map pieceWidth offlinePieces == [1260] && map placementInline offlinePlacements == [0,260,0] && map placementAdvance offlinePlacements == [260,1000,1000])
  check "A full-size note centers both sublines in the paragraph's line depth." (map placementBlock offlinePlacements == [-500,-500,500])
  let word = (sample 3 [Warichu (Range 0 3)]) { requestText=ShapedText "\tab" (Size 1000 1000) FullEm
        [ Cluster (Range 0 1) 10 Nothing Nothing TextRole
        , Cluster (Range 1 2) 1000 Nothing (Just Proportional) TextRole
        , Cluster (Range 2 3) 1000 Nothing (Just Proportional) TextRole
        ] }
      wordAtoms = normalize word
      wordPieces = structuralPieces word wordAtoms
      (wordPlacements,_,_) = annotate word wordAtoms (concatMap piecePlacements wordPieces)
  check "A warichu keeps the Western word intact after a tab."
    (map pieceWidth wordPieces == [2000] && map placementInline wordPlacements == [0,0,1000]
      && map placementAdvance wordPlacements == [10,1000,1000] && map placementBlock wordPlacements == [-500,500,500])
  putStrLn "ConstructsCheck: structural conservation, annotation bands, and ruby distribution passed."

check :: String -> Bool -> IO ()
check message result = unless result (fail message)

sample :: Int -> [Construct] -> Request
sample count constructs = Request shape 20000 [] constructs [] 0 Start Nothing HorizontalTb (Style "jlreq-2020" Map.empty)
  where
    shape = ShapedText (Text.replicate count "日") (Size 1000 1000) FullEm [Cluster (Range (n*3) ((n+1)*3)) 1000 Nothing Nothing TextRole | n <- [0..count-1]]

shaped :: Text.Text -> Unit -> Frame -> Role -> ShapedText
shaped text advance frame role = ShapedText text (Size advance advance) frame (snd (foldl next (0,[]) (Text.unpack text)))
  where
    next (offset,clusters) character = let end = offset+BS.length (Encoding.encodeUtf8 (Text.singleton character)) in (end,clusters ++ [Cluster (Range offset end) advance Nothing Nothing role])

rubyRequest :: ShapedText -> ShapedText -> Request
rubyRequest base reading = (sample 1 []) { requestText=base, requestConstructs=[Ruby baseRange Group reading [RubyRun baseRange readingRange]] }
  where
    baseRange = Range 0 (BS.length (Encoding.encodeUtf8 (shapedSource base)))
    readingRange = Range 0 (BS.length (Encoding.encodeUtf8 (shapedSource reading)))

renderAnnotations :: Request -> ([Placement],[Attachment],Unit)
renderAnnotations req = case layout req of
  Right (Layout [line] []) -> (lineClusters line,lineAttachments line,lineBlockExtent line)
  _ -> ([],[],0)

preparedRubyChecks :: IO ()
preparedRubyChecks = forM_ [HorizontalTb,VerticalRl] $ \mode -> do
  let base = shaped "日日日日" 1000 FullEm TextRole
      reading = shaped "ａｂあい" 500 Proportional UnitSymbol
      runs = [RubyRun (Range 0 6) (Range 0 6),RubyRun (Range 6 12) (Range 6 12)]
      requestFor :: ShapedText -> Request
      requestFor annotation = (rubyRequest base annotation) { requestWritingMode=mode,requestConstructs=[Ruby (Range 0 12) Jukugo annotation runs] }
      positions :: ShapedText -> [Unit]
      positions annotation = let (_,marks,_) = renderAnnotations (requestFor annotation) in map attachmentInline marks
  check "Each Unicode ruby run classifies its own reading clusters." (positions reading == [500,1000,2250,3250])
  check "A same-sized Japanese reading retains its own distribution." (positions (reading { shapedSource="あいうえ" }) == [250,1250,2250,3250])
  check "A same-sized Latin reading retains both solid run interiors." (positions (reading { shapedSource="ａｂｃｄ" }) == [500,1000,2500,3000])
  let solidBase = shaped "ａｂ" 500 Proportional UnitSymbol
      longer = shaped "あい" 1000 FullEm TextRole
      (placements,marks,_) = renderAnnotations ((rubyRequest solidBase longer) { requestWritingMode=mode })
  check "Base classification reads the same-sized base source before role and construct overrides." (map placementInline placements == [500,1000] && map attachmentInline marks == [0,1000])

westernRubyChecks :: IO ()
westernRubyChecks = do
  let positions req = let (_,marks,_) = renderAnnotations req in map attachmentInline marks
      japanese count = shaped (Text.replicate count "日") 1000 FullEm TextRole
      latin text role = shaped text 500 Proportional role
  check "A shorter Latin reading preserves its solid word and centers it." (positions (rubyRequest (japanese 2) (latin "ab" TextRole)) == [500,1000])
  let flush = rubyRequest (japanese 2) (latin "ab" TextRole)
  check "Flush distribution centers a solid reading with no adjustable internal boundary." (positions (flush { requestStyle=Style "jlreq-2020" (Map.singleton "ruby.group_distribution" "flush") }) == [500,1000])
  check "Role overrides do not expand Latin letters inside a reading." (positions (rubyRequest (japanese 2) (latin "cm" UnitSymbol)) == [500,1000])
  check "Accented Latin letters retain their supplied advances." (positions (rubyRequest (japanese 3) (latin "café" TextRole)) == [500,1000,1500,2000])
  forM_ ["a'b","a‐b","a-b"] $ \text -> check "Western punctuation inside a word remains solid." (positions (rubyRequest (japanese 3) (latin text TextRole)) == [750,1250,1750])
  check "Mixed ruby retains Japanese distribution while protecting the Latin pair." (positions (rubyRequest (japanese 3) (latin "abあ" TextRole)) == [375,875,2125])
  let spaced = positions (rubyRequest (japanese 4) (latin "ab cd" TextRole))
  case spaced of
    [a,b,_,c,d] -> check "Word spaces remain adjustable between solid Latin words." (b-a == 500 && d-c == 500 && c-b > 1000)
    _ -> fail "The word-space fixture lost its reading glyphs."
  check "Proportional Japanese glyphs retain Japanese ruby distribution." (positions (rubyRequest (japanese 3) (latin "あい" TextRole)) == [500,2000])
  let req = rubyRequest (latin "ab" TextRole) (shaped "あいうえ" 500 FullEm TextRole)
      (base,marks,_) = renderAnnotations req
  check "A longer Japanese reading adds room outside a solid Latin base." (map placementInline base == [500,1000] && map attachmentInline marks == [0,500,1000,1500])
  check "The outer room completes the longer reading extent without an internal base gap." (case layout req of Right (Layout [line] []) -> lineInlineExtent line == 2000; _ -> False)

annotationOrientationChecks :: IO ()
annotationOrientationChecks = forM_ [HorizontalTb,VerticalRl] $ \mode ->
  forM_ [FullEm,Proportional,HalfEm] $ \frame ->
    forM_ [Nothing,Just FullEm,Just Proportional,Just HalfEm] $ \override -> do
      let reading = (shaped "a" 500 frame TextRole) { shapedClusters=[Cluster (Range 0 1) 500 Nothing override TextRole] }
          effective = case override of Nothing -> frame; Just value -> value
          expected = if mode == VerticalRl && effective == Proportional then RotateClockwise else Identity
          base = (sample 1 []) { requestStyle=Style "jlreq-2020" (Map.singleton "ruby.jukugo_layout" "phonetic") }
      forM_ [Ruby (Range 0 3) Group reading [RubyRun (Range 0 3) (Range 0 1)],Ruby (Range 0 3) Jukugo reading [RubyRun (Range 0 3) (Range 0 1)],Script (Range 0 3) reading Superscript,ReferenceMark (Range 0 3) reading] $ \construct -> do
        let (placements,marks,height) = renderAnnotations (base { requestWritingMode=mode,requestConstructs=[construct] })
        let turn = case construct of Script {} | mode == VerticalRl -> RotateClockwise; _ -> expected
        check "A vertical script turns with its base." (map attachmentTransform marks == [turn] && map attachmentWritingMode marks == [mode])
        check "Centered shaped annotations retain the half-em reading position." (case construct of Ruby _ Jukugo _ _ -> True; _ -> map attachmentInline marks == [250])
        check "Shaped annotations preserve their source and reserved band." (map attachmentRange marks == [Range 0 1] && map attachmentBlock marks == [0] && map placementBlock placements == [if mode == VerticalRl then -500 else 500] && height == 1500)
        let (_,nested,_) = renderAnnotations (base { requestWritingMode=mode,requestConstructs=[construct,TateChuYoko (Range 0 3)] })
        let upright = case construct of Script {} -> Identity; _ -> expected
        check "An explicit horizontal base keeps the script upright." (map attachmentTransform nested == [upright] && map attachmentWritingMode nested == [mode])
      let (_,dots,_) = renderAnnotations (base { requestWritingMode=mode,requestConstructs=[EmphasisDots (Range 0 3) '•'] })
      check "Decorative emphasis dots remain upright." (map attachmentTransform dots == [Identity])
