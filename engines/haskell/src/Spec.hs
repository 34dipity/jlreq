-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE OverloadedStrings #-}
{-# LANGUAGE TemplateHaskell #-}
module Spec
  ( SpecSources (..), specSources, validateSources
  , tableSources, rows, classNumber, tableCells, tables, validateSpec, cell
  , listings, foldings, ideographs, profiles, setting, listedKey, mathClass, classify
  ) where

import Control.Monad (unless)
import Data.Char (chr, isHexDigit)
import Data.List (sort)
import Data.Map.Strict (Map)
import qualified Data.Map.Strict as Map
import qualified Data.Set as Set
import Data.Maybe (mapMaybe)
import Data.Text (Text)
import qualified Data.Text as Text
import Numeric (readHex)
import Text.Read (readMaybe)
import Embed (embed)
import Model

data SpecSources = SpecSources
  { sourcesTables :: [String], sourcesAppendix :: String, sourcesFolding :: String
  , sourcesIdeographs :: String, sourcesScripts :: String, sourcesQuestions :: String
  } deriving (Eq, Show)

specSources :: SpecSources
specSources = SpecSources tableSources
  $(embed "spec/derived/appendix-a.tsv")
  $(embed "spec/derived/folding.tsv")
  $(embed "spec/derived/ideographs.tsv")
  $(embed "spec/derived/scripts.tsv")
  $(embed "spec/derived/questions.tsv")

tableSources :: [String]
tableSources =
  [ $(embed "spec/captured/table1.en.tsv")
  , $(embed "spec/captured/table2.en.tsv")
  , $(embed "spec/captured/table3.en.tsv")
  , $(embed "spec/captured/table4.en.tsv")
  , $(embed "spec/captured/table5.en.tsv")
  , $(embed "spec/captured/table6.en.tsv")
  ]

rows :: String -> [[Text]]
rows = map (Text.splitOn "\t") . filter (\x -> not (Text.null x) && not ("#" `Text.isPrefixOf` x)) . Text.lines . Text.pack

classNumber :: Text -> Maybe Int
classNumber "line-head" = Just 0
classNumber "line-end" = Just 31
classNumber t = Text.stripPrefix "cl-" t >>= readMaybe . Text.unpack

tableCells :: String -> Map (Int, Int) Text
tableCells = Map.fromList . mapMaybe parseCell . rows
  where
    parseCell :: [Text] -> Maybe ((Int, Int), Text)
    parseCell (_:_:a:b:t:_) = do
      x <- classNumber a
      y <- classNumber b
      pure ((x,y),t)
    parseCell _ = Nothing

tables :: Map Int (Map (Int, Int) Text)
tables = Map.fromList (zip [1..] (map tableCells tableSources))

validateSpec :: Either String ()
validateSpec = validateSources specSources

validateSources :: SpecSources -> Either String ()
validateSources sources = do
  require (length (sourcesTables sources) == 6) "Exactly six captured tables are required."
  mapM_ (uncurry validateTable) (zip [1..] (sourcesTables sources))
  appendix <- records ["class", "key", "remark-en", "remark-ja"] (sourcesAppendix sources)
  require (length appendix == 1687) "The dated Appendix A row inventory is incomplete."
  appendixKeys <- traverse validateListing appendix
  require (Set.size (Set.fromList (map snd appendixKeys)) == 1133) "The dated Appendix A key inventory is incomplete."
  require (Map.toList (Map.filter (> (1 :: Int)) (Map.fromListWith (+) [(key,1) | key <- appendixKeys])) == [((19,"Ⅻ"),2)]) "Unexpected duplicate Appendix A class and key."
  folding <- records ["source", "target", "frame"] (sourcesFolding sources)
  require (length folding == 226) "The dated folding row inventory is incomplete."
  foldingKeys <- traverse validateFolding folding
  require (unique foldingKeys) "Duplicate folding source."
  unified <- records ["first", "last"] (sourcesIdeographs sources)
  require (length unified == 16) "The dated ideograph range inventory is incomplete."
  unifiedRanges <- traverse validateRange unified
  orderedRanges unifiedRanges
  scripts <- records ["script", "first", "last"] (sourcesScripts sources)
  require (length scripts == 22) "The dated script range inventory is incomplete."
  scriptRanges <- traverse validateScript scripts
  orderedRanges scriptRanges
  questions <- records ["question", "constant", "address", "permission", "locale", "permits", "rule", "answer_rules", "statements", "preferred", "jlreq", "jis_reading", "book", "magazine", "newspaper", "excludes", "evidence"] (sourcesQuestions sources)
  names <- traverse validateQuestion questions
  require (sort names == sort settingNames) "Style question names differ from the protocol vocabulary."
  where
    validateListing :: [Text] -> Either String (Int,Text)
    validateListing [cl,key,_,_] = do
      case (classNumber cl,keyText key) of
        (Just n,Just decoded) | n >= 1 && n <= 30 && cl == classLabel n && not (Text.null decoded) -> Right (n,decoded)
        _ -> Left "Invalid Appendix A class or Unicode key."
    validateListing _ = Left "Malformed Appendix A row."
    validateFolding :: [Text] -> Either String Text
    validateFolding [source,target,frame] = do
      require (maybe False ((==1) . Text.length) (keyText source)) "Invalid folding source scalar."
      require (maybe False (not . Text.null) (keyText target)) "Invalid folding target."
      require (frame `elem` ["full-em", "half-em"]) "Unknown folding frame."
      maybe (Left "Invalid folding source scalar.") Right (keyText source)
    validateFolding _ = Left "Malformed folding row."
    validateScript :: [Text] -> Either String (Int,Int)
    validateScript [script,first,lastCode] = do
      require (script `elem` ["Hiragana", "Katakana"]) "Unknown kana script."
      validateRange [first,lastCode]
    validateScript _ = Left "Malformed script range row."
    validateQuestion :: [Text] -> Either String Text
    validateQuestion [name,_,_,_,_,permits,_,_,_,preferred,jlreq,jis,book,magazine,newspaper,_,_] = do
      let choices = Text.words permits
      require (not (null choices) && unique choices) "Empty or duplicate style answers."
      require (Just (sort choices) == (sort <$> Map.lookup name settingAnswers)) "Style answers differ from the protocol vocabulary."
      require (preferred == "none" || preferred `elem` choices) "Unknown preferred style answer."
      require (all (`elem` choices) [jlreq,jis,book,magazine,newspaper]) "A profile selects an undeclared style answer."
      pure name
    validateQuestion _ = Left "Malformed style question row."

require :: Bool -> String -> Either String ()
require condition message = unless condition (Left message)

unique :: Ord a => [a] -> Bool
unique values = length values == Set.size (Set.fromList values)

records :: [Text] -> String -> Either String [[Text]]
records expected source = case rows source of
  header:body | header == expected -> Right body
  _ -> Left "Specification table header is missing or malformed."

classLabel :: Int -> Text
classLabel n = Text.pack ("cl-" ++ (if n < 10 then "0" else "") ++ show n)

validateRange :: [Text] -> Either String (Int,Int)
validateRange [first,lastCode] = case (hex first,hex lastCode) of
  (Just low,Just high) | low <= high && (high < 0xd800 || low > 0xdfff) -> Right (low,high)
  _ -> Left "Invalid Unicode scalar range."
validateRange _ = Left "Malformed Unicode range row."

orderedRanges :: [(Int,Int)] -> Either String ()
orderedRanges ranges = require (and (zipWith (\(_,end) (start,_) -> end < start) ranges (drop 1 ranges))) "Unicode ranges overlap or are out of order."

validateTable :: Int -> String -> Either String ()
validateTable number source = do
  body <- records ["source", "table", "before", "after", "token", "note"] source
  coordinates <- traverse validateCell body
  let axes = map classLabel ([1..16] ++ [19..30])
      before = if number `elem` [2,6] then axes else "line-head":axes
      after = if number `elem` [2,6] then axes else axes ++ ["line-end"]
  require (sort coordinates == sort [(a,b) | a <- before,b <- after]) "Captured table cells are missing, duplicated, or outside their axes."
  where
    validateCell :: [Text] -> Either String (Text,Text)
    validateCell [provenance,ordinal,before,after,token,_] = do
      require (provenance == Text.pack ("table_en" ++ show (number+1) ++ ".pdf") || provenance == Text.pack ("table_ja" ++ show (number+1) ++ ".pdf")) "Captured table provenance is invalid."
      require (ordinal == Text.pack (show number)) "Captured table number is inconsistent."
      require (validToken number token) "Captured table contains an unsupported legend token."
      require (not (number `elem` [3,4,5] && before == "line-head" && "stage" `Text.isInfixOf` token)) "A reduction stage occurs at the line head."
      require (not (number == 4 && after == "line-end" && "stage" `Text.isInfixOf` token)) "Table 4 reduces a line-end site."
      pure (before,after)
    validateCell _ = Left "Malformed captured table row."

validToken :: Int -> Text -> Bool
validToken number token
  | token `elem` ["blank", "×"] = True
  | number == 1 = token `elem` ["ruby hang", "1/2 af", "1/2 af hang", "1/2 be", "1/2 be hang", "1/2 be + 1/4 af", "1/4 af", "1/4 af hang", "1/4 be", "1/4 be hang", "1/4 be + 1/4 af"]
  | number == 2 = token == "not"
  | number == 6 = token `elem` ["residual", "0-1/4 stage 3", "1/4-1/2 stage 2"]
  | number `elem` [3,4,5] = token `elem` ["1/2", "1/4", "1/2-0 stage 2", "1/2-0 stage 3", "1/2-0 stage 4", "1/2-0 stage 5", "1/2-1/4 stage 3", "1/2=0 stage 2", "1/4-0 stage 2", "1/4-0 stage 3", "1/4-0 stage 4", "1/4-1/8 stage 4", "1/4-1/8 stage 6", "3/4-0 stage 5", "3/4-1/2 stage 2", "3/4-1/2 stage 4"]
  | otherwise = False

settingNames :: [Text]
settingNames = Map.keys settingAnswers

settingAnswers :: Map Text [Text]
settingAnswers = Map.fromList
  [ ("kinsoku.level", ["very-loose", "loose", "strict", "very-strict"])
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

cell :: Int -> Int -> Int -> Text
cell n a b = maybe "×" (Map.findWithDefault "×" (a,b)) (Map.lookup n tables)

hex :: Text -> Maybe Int
hex t = case readHex (Text.unpack t) :: [(Integer,String)] of
  [(n,"")] | not (Text.null t) && Text.all isHexDigit t && n <= 0x10ffff && (n < 0xd800 || n > 0xdfff) -> Just (fromInteger n)
  _ -> Nothing

keyText :: Text -> Maybe Text
keyText value
  | Text.null value = Nothing
  | otherwise = fmap (Text.pack . map chr) (traverse hex (Text.words value))

listings :: Map Text [(Int,Text)]
listings = Map.fromListWith (++) (mapMaybe entry (rows (sourcesAppendix specSources)))
  where
    entry :: [Text] -> Maybe (Text,[(Int,Text)])
    entry (cl:key:en:ja:_) = do
      n <- classNumber cl
      k <- keyText key
      pure (k,[(n,en <> " " <> ja)])
    entry _ = Nothing

foldings :: Map Text Text
foldings = Map.fromList (mapMaybe entry (rows (sourcesFolding specSources)))
  where
    entry :: [Text] -> Maybe (Text,Text)
    entry (a:b:_) = (,) <$> keyText a <*> keyText b
    entry _ = Nothing

ideographs :: [(Int,Int)]
ideographs = mapMaybe entry (rows (sourcesIdeographs specSources))
  where
    entry :: [Text] -> Maybe (Int,Int)
    entry [a,b] = (,) <$> hex a <*> hex b
    entry _ = Nothing

profiles :: Map Text (Map Text Text)
profiles = Map.fromList [(p,Map.fromList (mapMaybe (entry i) questionRecords)) | (p,i) <- [("jlreq-2020",10),("jis-reading-2020",11),("book-2020",12),("magazine-2020",13),("newspaper-2020",14)]]
  where
    questionRecords = rows (sourcesQuestions specSources)
    entry :: Int -> [Text] -> Maybe (Text,Text)
    entry i (name:fields) = case drop (i-1) fields of
      value:_ | name /= "question" -> Just (name,value)
      _ -> Nothing
    entry _ [] = Nothing

setting :: Style -> Text -> Text
setting st key = Map.findWithDefault (maybe "" (Map.findWithDefault "" key) (Map.lookup (styleProfile st) profiles)) key (styleSettings st)

listedKey :: Text -> Text
listedKey t | Map.member t listings = t
listedKey t = Map.findWithDefault t t foldings

mathClass :: Text -> Maybe Int
mathClass t = case sort [n | (n,_) <- Map.findWithDefault [] (listedKey t) listings, n == 17 || n == 18] of
  n:_ -> Just n
  [] -> Nothing

classify :: Style -> WritingMode -> Frame -> Size -> Role -> Text -> Int
classify st mode frame _size role text
  | role == FormulaRole, Just n <- mathClass text = n
  | frame == HalfEm && setting st "classification.grouped_numeral_qualification" == "by-role" && role == TextRole && Text.all (\c -> c >= '0' && c <= '9') text = 27
  | not (null explicit) = choose explicit
  | not (null ordinary) = choose ordinary
  | not (null eligible) = choose eligible
  | not (null originalOrdinary) = choose originalOrdinary
  | Text.length text == 1, Just (c,_) <- Text.uncons text, any (\(a,b) -> fromEnum c >= a && fromEnum c <= b) ideographs = 19
  | frame == Proportional && setting st "classification.unlisted_code_point" /= "ideographic" = 27
  | otherwise = 19
  where
    key = listedKey text
    eligible = [n | (n,r) <- Map.findWithDefault [] key listings, matches n r]
    originalOrdinary = [n | (n,_) <- Map.findWithDefault [] key listings, n `notElem` [17,18,24,25,28,29]]
    matches :: Int -> Text -> Bool
    matches n remark = direction && width && qualification
      where
        direction = not ("horizontal composition" `Text.isInfixOf` remark) || mode == HorizontalTb
        width
          | n `elem` [1,2,5,6,7] = frame /= Proportional
          | n == 19 && any ((`elem` [24,27]) . fst) (Map.findWithDefault [] key listings) = frame == FullEm
          | "half-width or proportional" `Text.isInfixOf` remark = frame == HalfEm || frame == Proportional
          | "proportional" `Text.isInfixOf` remark = frame == Proportional
          | "half-width" `Text.isInfixOf` remark = frame == HalfEm
          | "quarter em width" `Text.isInfixOf` remark = False
          | "full-width" `Text.isInfixOf` remark = frame == FullEm
          | otherwise = True
        qualification = n /= 24 || setting st "classification.grouped_numeral_qualification" /= "by-role" || role `elem` [GroupedNumeral,DecimalPoint,DigitGroupSeparator]
    explicit = filter (\n -> case role of
      GroupedNumeral -> n == 24
      DecimalPoint -> n == 24 || mode == VerticalRl && n == 5
      DigitGroupSeparator -> n == 24 || mode == VerticalRl && n == 7
      UnitSymbol -> n == 25
      QuantitySymbol -> n == 27
      FormulaRole -> n == 17 || n == 18
      WarichuBracket -> n == 28 || n == 29
      _ -> False) eligible
    ordinary = filter (`notElem` [17,18,24,25,28,29]) eligible
    choose :: [Int] -> Int
    choose ns = let n = if setting st "classification.ambiguous_context" == "highest-class" then maximum ns else minimum ns
                in if mode == VerticalRl && frame /= Proportional && n == 27 then 19 else n
