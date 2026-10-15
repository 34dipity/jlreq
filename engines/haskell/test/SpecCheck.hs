-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE TemplateHaskell #-}
{-# LANGUAGE OverloadedStrings #-}
module SpecCheck (specChecks) where

import Control.Monad (unless)
import qualified Data.Map.Strict as Map
import qualified Data.Text as Text
import Embed (embed)
import Spec (SpecSources (..), specSources, tableCells, tables, validateSources, validateSpec)

japaneseSources :: [String]
japaneseSources =
  [ $(embed "spec/captured/table1.ja.tsv")
  , $(embed "spec/captured/table2.ja.tsv")
  , $(embed "spec/captured/table3.ja.tsv")
  , $(embed "spec/captured/table4.ja.tsv")
  , $(embed "spec/captured/table5.ja.tsv")
  , $(embed "spec/captured/table6.ja.tsv")
  ]

specChecks :: IO ()
specChecks = do
  either fail pure validateSpec
  unless (Map.fromList (zip [1..] (map tableCells japaneseSources)) == tables) (fail "Independent Japanese and English table transcriptions differ.")
  rejects "an unknown legend token" specSources { sourcesTables = firstTable (replace "\tblank\t" "\tunsupported\t") }
  rejects "a duplicate captured coordinate" specSources { sourcesTables = firstTable (++ "\ntable_en2.pdf\t1\tcl-01\tcl-01\tblank\t\n") }
  rejects "an invalid scalar in the final Appendix rows" specSources { sourcesAppendix = replace "\t32BF\t" "\t110000\t" (sourcesAppendix specSources) }
  rejects "an invalid Unicode range" specSources { sourcesIdeographs = replace "3400" "D800" (sourcesIdeographs specSources) }
  rejects "an undeclared profile answer" specSources { sourcesQuestions = replace "nakatsuki" "unsupported-alignment" (sourcesQuestions specSources) }
  putStrLn "SpecCheck: all six independently captured transcriptions agree."

firstTable :: (String -> String) -> [String]
firstTable change = case sourcesTables specSources of
  first:rest -> change first:rest
  [] -> []

replace :: Text.Text -> Text.Text -> String -> String
replace old new = Text.unpack . Text.replace old new . Text.pack

rejects :: String -> SpecSources -> IO ()
rejects name sources = case validateSources sources of
  Left _ -> pure ()
  Right () -> fail ("Specification validation accepted " ++ name)
