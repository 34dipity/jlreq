-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
module Main (main) where

import CoreCheck (coreChecks)
import AssuranceCheck (assuranceChecks)
import ConstructsCheck (constructChecks)
import ProtocolCheck (protocolChecks, protocolProcessChecks)
import SpecCheck (specChecks)
import System.Environment (getArgs)

main :: IO ()
main = do
  specChecks
  coreChecks
  assuranceChecks
  constructChecks
  protocolChecks
  args <- getArgs
  case args of
    [] -> pure ()
    [executable] -> protocolProcessChecks executable
    _ -> fail "Expected at most one executable path."
