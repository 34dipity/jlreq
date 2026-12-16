-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
module Main (main) where

import Control.Exception (IOException, catch)
import Control.Monad (unless)
import qualified Data.ByteString as Bytes
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import Core (layoutValidated)
import Protocol (respondWith)
import Spec (validateSpec)
import System.Environment (getArgs)
import System.Exit (ExitCode (ExitFailure), exitWith)
import System.IO (BufferMode (LineBuffering), hFlush, hPutStrLn, hSetBinaryMode, hSetBuffering, stderr, stdin, stdout)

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
  loop 1 0 200000 Bytes.empty

loop :: Int -> Int -> Int -> Bytes.ByteString -> IO ()
loop line total remaining rest = do
  next <- readOne total rest
  case next of
    Nothing -> pure ()
    Just (bytes, consumed, suffix) -> do
      left <- case Encoding.decodeUtf8' bytes of
        Left _ -> fatal ("line " ++ show line ++ ": input is not UTF-8")
        Right text
          | Text.all (`elem` " \t\r") text -> pure remaining
          | remaining == 0 -> fatal "input exceeds the 200000 message limit"
          | otherwise -> case respondWith layoutValidated line (Text.unpack text) of
              Left message -> fatal message
              Right response -> do
                Bytes.hPut stdout (Encoding.encodeUtf8 (Text.pack (response ++ "\n")))
                hFlush stdout
                pure (remaining - 1)
      let following = line + 1
      following `seq` left `seq` loop following consumed left suffix

-- | Read through LF or the end of input, counting the delimiter only in the stream.
readOne :: Int -> Bytes.ByteString -> IO (Maybe (Bytes.ByteString, Int, Bytes.ByteString))
readOne total = gather 0 []
  where
    gather size pieces buffer
      | Bytes.null buffer = do
          more <- Bytes.hGetSome stdin 16384
          if Bytes.null more
            then pure (if size == 0 then Nothing else Just (Bytes.concat (reverse pieces), total + size, Bytes.empty))
            else gather size pieces more
      | otherwise = do
          let (part, end) = Bytes.break (== 10) buffer
              count = size + Bytes.length part
              used = total + count + if Bytes.null end then 0 else 1
          if count > 1048576 && total + 1048576 < 268435456
            then fatal "input message exceeds the 1048576 byte line limit"
            else if used > 268435456
              then fatal "input exceeds the 268435456 byte total limit"
              else if Bytes.null end
                then gather count (part : pieces) Bytes.empty
                else pure (Just (Bytes.concat (reverse (part : pieces)), used, Bytes.drop 1 end))

fatal :: String -> IO a
fatal message = do
  hPutStrLn stderr ("jlreq: " ++ message)
  exitWith (ExitFailure 2)

ioFailure :: IOException -> IO ()
ioFailure exception = fatal (show exception)
