-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE TemplateHaskell #-}
module Embed (embed) where

import Language.Haskell.TH (Exp, Q, litE, stringL, runIO, location, loc_filename)
import Language.Haskell.TH.Syntax (addDependentFile)
import qualified Data.ByteString as Bytes
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import System.Directory (makeAbsolute)
import System.FilePath ((</>), takeDirectory)

embed :: FilePath -> Q Exp
embed path = do
  source <- loc_filename <$> location
  absolute <- runIO (makeAbsolute source)
  let repository = takeDirectory (takeDirectory (takeDirectory (takeDirectory absolute)))
      input = repository </> path
  addDependentFile input
  bytes <- runIO (Bytes.readFile input)
  case Encoding.decodeUtf8' bytes of
    Left problem -> fail ("Invalid UTF-8 in " ++ input ++ ": " ++ show problem)
    Right content -> litE (stringL (Text.unpack content))
