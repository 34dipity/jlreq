-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
{-# LANGUAGE BangPatterns #-}
module Main (main) where

import Control.Exception (IOException, catch)
import Control.Monad (unless)
import qualified Data.ByteString as Bytes
import qualified Data.ByteString.Char8 as ByteLines
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import Core (layout)
import Model (EngineError (..))
import Protocol (decodeRequest, encodeResponse)
import Spec (validateSpec)
import System.Environment (getArgs)
import System.Exit (ExitCode (ExitFailure), exitWith)
import System.IO (BufferMode (LineBuffering), hFlush, hIsEOF, hPutStrLn, hSetBinaryMode, hSetBuffering, stderr, stdin, stdout)

main :: IO ()
main = run `catch` ioFailure

run :: IO ()
run = do
  args <- getArgs
  unless (null args) (fatal "This engine takes no arguments.")
  case validateSpec of
    Left message -> fatal ("Invalid embedded specification: " ++ message)
    Right () -> pure ()
  hSetBinaryMode stdin True
  hSetBinaryMode stdout True
  hSetBuffering stdout LineBuffering
  loop 1

loop :: Int -> IO ()
loop !line = do
  done <- hIsEOF stdin
  unless done $ do
    bytes <- ByteLines.hGetLine stdin
    case Encoding.decodeUtf8' bytes of
      Left _ -> fatal ("line " ++ show line ++ ": input is not UTF-8")
      Right text -> unless (Text.all (`elem` " \t\r") text) $ case decodeRequest (Text.unpack text) of
        Left message -> fatal message
        Right (identifier, request) -> case layout request of
          Left (EngineError message) -> fatal (Text.unpack message)
          Right response -> do
            Bytes.hPut stdout (Encoding.encodeUtf8 (Text.pack (encodeResponse identifier response ++ "\n")))
            hFlush stdout
    loop (line + 1)

fatal :: String -> IO a
fatal message = do
  hPutStrLn stderr ("jlreq: " ++ message)
  exitWith (ExitFailure 2)

ioFailure :: IOException -> IO ()
ioFailure exception = fatal (show exception)
