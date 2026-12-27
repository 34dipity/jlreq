-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
module ProtocolCheck (main, protocolChecks, protocolProcessChecks) where

import Control.Monad (forM_, unless)
import Control.Exception (evaluate, try)
import qualified Data.ByteString as Bytes
import Data.List (isInfixOf)
import qualified Data.Map.Strict as Map
import qualified Data.Text as Text
import qualified Data.Text.Encoding as Encoding
import Data.Text.Encoding.Error (UnicodeException)
import Model
import Normalize (atomText, normalize, prepareSource, preparedSlice, sourceSlice)
import Protocol (adjacentDifferent, clusterKeyAdmitted, decodeRequest, distinctPositions, encodeResponse, respondWith)
import System.Directory (getTemporaryDirectory, makeAbsolute)
import System.Environment (getArgs)
import System.Exit (ExitCode (..))
import System.IO (hClose, hSetBinaryMode)
import System.Process (CreateProcess (..), StdStream (CreatePipe), proc, waitForProcess, withCreateProcess)
import System.Timeout (timeout)

main :: IO ()
main = do
  protocolChecks
  arguments <- getArgs
  case arguments of
    [] -> pure ()
    [executable] -> protocolProcessChecks executable
    _ -> fail "Expected at most one engine executable path."

protocolChecks :: IO ()
protocolChecks = do
  sourceChecks
  pageAdmissionChecks
  mapM_ accepted
    [ ("empty source", request "" [] "")
    , ("JSON whitespace", " \t\r\n" ++ oneCluster "" ++ " \t\r\n")
    , ("object whitespace", "{ \"protocol\" : \"jlreq.conformance.paragraph/1\" , \"spec\" : \"jlreq-2020-08-11+unicode-17.0.0\" , \"id\" : \"space\" , \"request\" : { \"source\" : \"\" , \"size\" : { \"inline\" : 1 , \"block\" : 1 } , \"frame\" : \"full-em\" , \"clusters\" : [ ] , \"line_extent\" : 1 } }")
    , ("UTF-8 coverage", request "漢字" ["{\"range\":[0,3],\"advance\":1000}", "{\"range\":[3,6],\"advance\":1000}"] "")
    , ("surrogate pair", envelope (body "\\ud83d\\ude00" "[{\"range\":[0,4],\"advance\":0}]" ""))
    , ("internal break", request "ab" ["{\"range\":[0,1],\"advance\":1000}", "{\"range\":[1,2],\"advance\":1000}"] ",\"breaks\":[{\"offset\":1,\"kind\":\"discretionary\"}]")
    , ("style profile", oneCluster ",\"style\":\"book-2020\"")
    , ("style settings", oneCluster ",\"style\":{\"profile\":\"jis-reading-2020\",\"adjustment.remainder\":\"trailing\"}")
    , ("character tab", oneCluster ",\"tab_stops\":[{\"position\":1000,\"alignment\":\"character\",\"character\":\".\"}]")
    , ("descending tabs", oneCluster ",\"tab_stops\":[{\"position\":2000,\"alignment\":\"start\"},{\"position\":1000,\"alignment\":\"end\"}]")
    , ("proportional cluster containing a tab is ordinary text", request "a\\t" ["{\"range\":[0,2],\"advance\":1000,\"frame\":\"proportional\"}"] "")
    , ("a captured Appendix A pair is one full-em key", request "か゚" ["{\"range\":[0,6],\"advance\":1000}"] "")
    , ("all construct variants", constructsRequest)
    , ("two mono runs", rubyRequest "mono" "[{\"base\":[0,1],\"annotation\":[0,1]},{\"base\":[1,2],\"annotation\":[1,2]}]")
    , ("one group run", rubyRequest "group" "[{\"base\":[0,2],\"annotation\":[0,2]}]")
    , ("tab inside off-line structure", request "\\t" ["{\"range\":[0,1],\"advance\":1000}"] ",\"constructs\":[{\"kind\":\"warichu\",\"range\":[0,1]}]")
    , ("vertical tate-chu-yoko tab is off-line", request "\\t" ["{\"range\":[0,1],\"advance\":10}"] ",\"writing_mode\":\"vertical-rl\",\"constructs\":[{\"kind\":\"tate-chu-yoko\",\"range\":[0,1]}]")
    , ("tab count resets at mandatory break", request "\\t\\t" ["{\"range\":[0,1],\"advance\":1000}", "{\"range\":[1,2],\"advance\":1000}"] ",\"tab_stops\":[{\"position\":1000,\"alignment\":\"start\"}],\"breaks\":[{\"offset\":1,\"kind\":\"mandatory\"}]")
    ]
  mapM_ rejected
    [ ("missing field", envelope "{}")
    , ("unknown envelope field", "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"x\",\"request\":{},\"extra\":0}")
    , ("duplicate envelope field", "{\"id\":\"x\",\"id\":\"y\"}")
    , ("escaped duplicate field", "{\"id\":\"x\",\"\\u0069d\":\"y\"}")
    , ("trailing input", oneCluster "" ++ "null")
    , ("trailing comma", envelope (body "a" "[{\"range\":[0,1],\"advance\":0}]" ","))
    , ("wrong version", "{\"protocol\":\"jlreq.conformance.paragraph/999\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"x\",\"request\":{}}")
    , ("empty identifier", "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"\",\"request\":{}}")
    , ("unknown request field", oneCluster ",\"mystery\":1")
    , ("unknown size field", envelope "{\"source\":\"\",\"size\":{\"inline\":1000,\"block\":1000,\"depth\":0},\"frame\":\"full-em\",\"clusters\":[],\"line_extent\":1000}")
    , ("duplicate nested field", request "a" ["{\"range\":[0,1],\"advance\":0,\"advance\":1}"] "")
    , ("negative advance", request "a" ["{\"range\":[0,1],\"advance\":-1}"] "")
    , ("advance over i32", request "a" ["{\"range\":[0,1],\"advance\":2147483648}"] "")
    , ("floating advance", request "a" ["{\"range\":[0,1],\"advance\":1.0}"] "")
    , ("exponent advance", request "a" ["{\"range\":[0,1],\"advance\":1e0}"] "")
    , ("leading-zero advance", request "a" ["{\"range\":[0,1],\"advance\":01}"] "")
    , ("boolean advance", request "a" ["{\"range\":[0,1],\"advance\":true}"] "")
    , ("null optional field", oneCluster ",\"writing_mode\":null")
    , ("unknown role", request "a" ["{\"range\":[0,1],\"advance\":0,\"role\":\"unknown\"}"] "")
    , ("empty cluster", request "" ["{\"range\":[0,0],\"advance\":0}"] "")
    , ("uncovered source", request "a" [] "")
    , ("cluster gap", request "ab" ["{\"range\":[1,2],\"advance\":1}"] "")
    , ("mid-scalar boundary", request "漢" ["{\"range\":[0,1],\"advance\":1}", "{\"range\":[1,3],\"advance\":1}"] "")
    , ("reversed range", request "a" ["{\"range\":[1,0],\"advance\":1}"] "")
    , ("offset overflow", request "a" ["{\"range\":[0,999999999999999999999999999999],\"advance\":0}"] "")
    , ("lone high surrogate", envelope (body "\\ud800" "[]" ""))
    , ("lone low surrogate", envelope (body "\\udfff" "[]" ""))
    , ("unescaped control", envelope (body "\n" "[]" ""))
    , ("indent consumes line", oneCluster ",\"first_line_indent\":4000")
    , ("unknown style", oneCluster ",\"style\":\"unknown\"")
    , ("unknown setting", oneCluster ",\"style\":{\"unknown\":\"strict\"}")
    , ("unknown setting choice", oneCluster ",\"style\":{\"kinsoku.level\":\"unknown\"}")
    , ("invalid widow minimum", oneCluster ",\"widow_minimum_clusters\":0")
    , ("breaks at the start", oneCluster ",\"breaks\":[{\"offset\":0,\"kind\":\"allowed\"},{\"offset\":0,\"kind\":\"mandatory\"}]")
    , ("break at the end", oneCluster ",\"breaks\":[{\"offset\":1,\"kind\":\"discretionary\"}]")
    , ("duplicate breaks", request "ab" ["{\"range\":[0,1],\"advance\":1000}", "{\"range\":[1,2],\"advance\":1000}"] ",\"breaks\":[{\"offset\":1,\"kind\":\"allowed\"},{\"offset\":1,\"kind\":\"mandatory\"}]")
    , ("duplicate tab positions", oneCluster ",\"tab_stops\":[{\"position\":1000,\"alignment\":\"start\"},{\"position\":1000,\"alignment\":\"end\"}]")
    , ("non-proportional cluster covers two Appendix A keys", request "ab" ["{\"range\":[0,2],\"advance\":1000}"] "")
    , ("half-em cluster covers two Appendix A keys", request "ab" ["{\"range\":[0,2],\"advance\":1000,\"frame\":\"half-em\"}"] "")
    , ("an unlisted scalar pair is not one full-em key", request "か日" ["{\"range\":[0,6],\"advance\":1000}"] "")
    , ("a pair followed by another key is not one full-em cluster", request "か゚日" ["{\"range\":[0,9],\"advance\":1000}"] "")
    , ("break outside source", oneCluster ",\"breaks\":[{\"offset\":2,\"kind\":\"allowed\"}]")
    , ("tab at measure", oneCluster ",\"tab_stops\":[{\"position\":4000,\"alignment\":\"start\"}]")
    , ("tab without stop", request "\\t" ["{\"range\":[0,1],\"advance\":1000}"] "")
    , ("horizontal tate-chu-yoko tab remains on-line", request "\\t" ["{\"range\":[0,1],\"advance\":10}"] ",\"constructs\":[{\"kind\":\"tate-chu-yoko\",\"range\":[0,1]}]")
    , ("jidori tabs require line stops", request "\\t" ["{\"range\":[0,1],\"advance\":10}"] ",\"constructs\":[{\"kind\":\"jidori\",\"range\":[0,1],\"cells\":1}]")
    , ("missing tab character", oneCluster ",\"tab_stops\":[{\"position\":1000,\"alignment\":\"character\"}]")
    , ("unexpected tab character", oneCluster ",\"tab_stops\":[{\"position\":1000,\"alignment\":\"start\",\"character\":\".\"}]")
    , ("empty construct", oneCluster ",\"constructs\":[{\"kind\":\"formula\",\"range\":[0,0]}]")
    , ("wrong construct fields", oneCluster ",\"constructs\":[{\"kind\":\"formula\",\"range\":[0,1],\"cells\":1}]")
    , ("non-scalar mark", oneCluster ",\"constructs\":[{\"kind\":\"emphasis-dots\",\"range\":[0,1],\"mark\":\"ab\"}]")
    , ("furiwake missing boundary", oneCluster ",\"constructs\":[{\"kind\":\"furiwake\",\"range\":[0,1],\"columns\":2,\"line_gap\":0}]")
    , ("ruby without runs", rubyRequest "group" "[]")
    , ("ruby incomplete base", rubyRequest "group" "[{\"base\":[0,1],\"annotation\":[0,2]}]")
    , ("ruby incomplete annotation", rubyRequest "group" "[{\"base\":[0,2],\"annotation\":[0,1]}]")
    , ("mono multiple base clusters", rubyRequest "mono" "[{\"base\":[0,2],\"annotation\":[0,2]}]")
    , ("group multiple runs", rubyRequest "group" "[{\"base\":[0,1],\"annotation\":[0,1]},{\"base\":[1,2],\"annotation\":[1,2]}]")
    , ("crossing constructs", request "abc" ["{\"range\":[0,1],\"advance\":1000}", "{\"range\":[1,2],\"advance\":1000}", "{\"range\":[2,3],\"advance\":1000}"] ",\"constructs\":[{\"kind\":\"formula\",\"range\":[0,2]},{\"kind\":\"formula\",\"range\":[1,3]}]")
    ]
  case decodeRequest (oneCluster "") of
    Left message -> fail message
    Right (identifier, value) -> do
      check "identifier preserved" (identifier == "case")
      check "default alignment" (requestAlignment value == Justify)
      check "default style" (requestStyle value == Style (Text.pack "jlreq-2020") Map.empty)
  check "refusal exact format" (encodeResponse "case" (Refusal "input.break-inside-construct" (Range 4 4)) == "{\"id\":\"case\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"response\":{\"refusal\":{\"code\":\"input.break-inside-construct\",\"range\":[4,4]}},\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\"}")
  check "empty layout exact format" (encodeResponse "case" (Layout [] []) == "{\"id\":\"case\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"response\":{\"diagnostics\":[],\"lines\":[]},\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\"}")
  check "control character escaping" ("\"id\":\"\\n\\\"\\\\\"" `isInfixOf` encodeResponse "\n\"\\" (Layout [] []))
  let wide = Line (Range 0 0) 2147483648 (-2147483649) 4294967294 0 [] [] []
  check "output integer clamp" ("\"block_origin\":-2147483648,\"clusters\":[],\"inline_extent\":2147483647,\"inline_origin\":2147483647" `isInfixOf` encodeResponse "edge" (Layout [wide] []))
  let placement = Placement (ConstructOrigin 0) (Range 0 1) 0 0 1000 (Size 1000 1000) HalfEm VerticalRl TateChuYokoTransform
      attachment = Attachment 0 (Range 0 1) (-250) (-500) 500 (Size 500 500) HorizontalTb RotateClockwise (Just '・')
      trim = Trim 0 500 Before (Text.pack "3.1.2")
      diagnostic = Diagnostic (Text.pack "layout.overfull") Warning Nothing (Text.pack "3.8")
      complete = encodeResponse "complete" (Layout [Line (Range 0 1) 0 0 1000 1500 [placement] [attachment] [trim]] [diagnostic])
  check "construct origin serialization" ("\"origin\":{\"construct\":0}" `isInfixOf` complete)
  check "placement transform serialization" ("\"frame\":\"half-em\",\"inline\":0,\"origin\":{\"construct\":0},\"range\":[0,1],\"size\":{\"block\":1000,\"inline\":1000},\"transform\":\"tate-chu-yoko\",\"writing_mode\":\"vertical-rl\"" `isInfixOf` complete)
  check "attachment scalar serialization" ("\"symbol\":\"・\"" `isInfixOf` complete)
  check "trim serialization" ("\"trims\":[{\"amount\":500,\"cluster\":0,\"rule\":\"3.1.2\",\"side\":\"before\"}]" `isInfixOf` complete)
  check "diagnostic serialization" ("\"diagnostics\":[{\"code\":\"layout.overfull\",\"jlreq\":\"3.8\",\"range\":null,\"severity\":\"warning\"}]" `isInfixOf` complete)
  forM_ (concat [sequence (replicate n [-1,0,1]) | n <- [0..5]]) $ \positions -> do
    let unique = all (\one -> length (filter (==one) positions) == 1) positions
    check "Tab position uniqueness is independent of declaration order." (distinctPositions positions == unique && distinctPositions (reverse positions) == unique)
    check "The adjacent check describes every neighboring pair." (adjacentDifferent positions == and (zipWith (/=) positions (drop 1 positions)))
  forM_ [FullEm,HalfEm] $ \metricsFrame -> do
    check "An unlisted second scalar makes a fixed-frame cluster invalid." ([clusterKeyAdmitted metricsFrame n False | n <- [0..4]] == [False,True,False,False,False])
    check "A listed pair permits exactly two scalars in a fixed-frame cluster." ([clusterKeyAdmitted metricsFrame n True | n <- [0..4]] == [False,True,True,False,False])
  check "Proportional shaping accepts a stream of multiple keys." (all (\n -> clusterKeyAdmitted Proportional n False) [1..4])
  putStrLn "Protocol checks passed."

-- | Continuous composition runs for body text in a flow and for notes on a page.
pageAdmissionChecks :: IO ()
pageAdmissionChecks = do
  let block = "{\"id\":\"p\",\"kind\":\"paragraph\",\"text\":{\"source\":\"日\",\"size\":{\"inline\":8,\"block\":8},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":8}]}}"
      page = "{\"em\":8,\"characters_per_line\":2,\"lines_per_column\":4,\"columns\":1,\"line_gap\":4,\"column_gap\":0}"
      notes = "[{\"id\":\"n\",\"kind\":\"footnote\",\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"text\":{\"source\":\"日\",\"size\":{\"inline\":6,\"block\":6},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":6}]}}]"
      message fields = "{\"protocol\":\"jlreq.conformance.document/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"calls\",\"request\":{\"writing_mode\":\"horizontal-tb\",\"blocks\":[" ++ block ++ "]," ++ fields ++ "}}"
      stop _ = Right (Refusal "compose.transition-limit" (Range 0 3))
      run fields = either fail pure (respondWith stop 1 (message fields))
  paged <- run ("\"page\":" ++ page)
  check "the page search measures its own lines" ("\"lines\":[{\"block_id\":\"p\"" `isInfixOf` paged && not ("\"refusal\"" `isInfixOf` paged))
  note <- run ("\"page\":" ++ page ++ ",\"notes\":" ++ notes)
  check "the note uses its own paragraph budget" ("\"refusal\":{\"block_id\":\"n\",\"code\":\"compose.transition-limit\",\"range\":[0,3]}" `isInfixOf` note)
  flow <- run "\"line_extent\":16"
  check "the continuous block uses its paragraph budget" ("\"refusal\":{\"block_id\":\"p\",\"code\":\"compose.transition-limit\",\"range\":[0,3]}" `isInfixOf` flow)

sourceChecks :: IO ()
sourceChecks = do
  forM_ (map Text.pack ["", "a", "é", "日", "😀", "か゚", "aé日😀か゚", "日日"]) $ \source -> do
    let prepared = prepareSource source
        ends = scanl (+) 0 (map (Bytes.length . Encoding.encodeUtf8 . Text.singleton) (Text.unpack source))
    forM_ (zip [0..] ends) $ \(first, start) ->
      forM_ (zip [0..] ends) $ \(lastScalar, end) -> unless (first > lastScalar) $ do
        let range' = Range start end
            expected = Text.take (lastScalar-first) (Text.drop first source)
        check "Prepared slices preserve every scalar-boundary substring in the fixture." (preparedSlice prepared range' == expected)
        check "The compatibility wrapper preserves every scalar-boundary substring in the fixture." (sourceSlice source range' == expected)
  let oldSource = Text.pack "a日"
      newSource = Text.pack "b本"
      oldPrepared = prepareSource oldSource
      newPrepared = prepareSource newSource
      shape = ShapedText oldSource (Size 1000 1000) FullEm [Cluster (Range 0 1) 1000 Nothing Nothing TextRole, Cluster (Range 1 4) 1000 Nothing Nothing TextRole]
      changed = shape { shapedSource = newSource }
      input :: ShapedText -> Request
      input shapedText = Request shapedText 4000 [] [] [] 0 Start Nothing HorizontalTb (Style (Text.pack "jlreq-2020") Map.empty)
  check "Separate prepared sources retain their own same-sized bytes." (preparedSlice oldPrepared (Range 1 4) == Text.pack "日" && preparedSlice newPrepared (Range 1 4) == Text.pack "本")
  check "Normalization prepares the current source after a shaped-source record update." (map atomText (normalize (input changed)) == map Text.pack ["b", "本"])
  forM_ [(Range (-1) 1,"ab"),(Range 1 0,""),(Range 1 7,"bc"),(Range 6 10,""),(Range minBound maxBound,""),(Range maxBound minBound,"")] $ \(range', expected) -> do
    let source = Text.pack "abc"
    check "Prepared slices preserve the legacy invalid-range clamp and subtraction behavior." (preparedSlice (prepareSource source) range' == Text.pack expected)
    check "The compatibility wrapper preserves the legacy invalid-range clamp and subtraction behavior." (sourceSlice source range' == Text.pack expected)
  forM_ [Range 0 1,Range 1 3] $ \range' -> do
    prepared <- sliceOutcome (preparedSlice (prepareSource (Text.pack "漢")) range')
    legacy <- sliceOutcome (sourceSlice (Text.pack "漢") range')
    case (prepared,legacy) of
      (Left _,Left _) -> pure ()
      _ -> fail "A mid-scalar slice must retain its strict Unicode exception."

sliceOutcome :: Text.Text -> IO (Either UnicodeException Text.Text)
sliceOutcome piece = try $ do
  _ <- evaluate (Text.length piece)
  pure piece

protocolProcessChecks :: FilePath -> IO ()
protocolProcessChecks executable = do
  temporary <- getTemporaryDirectory
  resolved <- makeAbsolute executable
  let input value = Encoding.encodeUtf8 (Text.pack value)
      run arguments bytes = withDeadline $ withCreateProcess (proc resolved arguments) { cwd = Just temporary, std_in = CreatePipe, std_out = CreatePipe, std_err = CreatePipe } $ \childInput childOutput childError child -> case (childInput, childOutput, childError) of
        (Just inputHandle, Just outputHandle, Just errorHandle) -> do
          mapM_ (`hSetBinaryMode` True) [inputHandle, outputHandle, errorHandle]
          Bytes.hPut inputHandle bytes
          hClose inputHandle
          output <- Bytes.hGetContents outputHandle
          errors <- Bytes.hGetContents errorHandle
          status <- waitForProcess child
          pure (status, output, errors)
        _ -> fail "The process test did not receive its requested pipes."
      emptyRequest identifier = envelopeWithId identifier (body "" "[]" "")
  (streamStatus, streamOutput, streamErrors) <- run [] (input (" \t\r\n" ++ emptyRequest "first" ++ "\r\n\n" ++ emptyRequest "second"))
  check "stream process success" (streamStatus == ExitSuccess && Bytes.null streamErrors)
  check "stream handles blank lines, CRLF, and final line without newline" (streamOutput == input (encodeResponse "first" (Layout [] []) ++ "\n" ++ encodeResponse "second" (Layout [] []) ++ "\n"))
  let refused = request "ab" ["{\"range\":[0,1],\"advance\":1000}", "{\"range\":[1,2],\"advance\":1000}"] ",\"breaks\":[{\"offset\":1,\"kind\":\"allowed\"}],\"constructs\":[{\"kind\":\"tate-chu-yoko\",\"range\":[0,2]}]"
  (refusalStatus, refusalOutput, refusalErrors) <- run [] (input (refused ++ "\n" ++ emptyRequest "after-refusal" ++ "\n"))
  check "refusal keeps stream running" (refusalStatus == ExitSuccess && Bytes.null refusalErrors && refusalOutput == input (encodeResponse "case" (Refusal "input.break-inside-construct" (Range 1 1)) ++ "\n" ++ encodeResponse "after-refusal" (Layout [] []) ++ "\n"))
  (invalidStatus, invalidOutput, invalidErrors) <- run [] (input (emptyRequest "before-error" ++ "\n{}\n" ++ emptyRequest "unanswered" ++ "\n"))
  check "malformed request ends stream with status 2" (invalidStatus == ExitFailure 2 && invalidOutput == input (encodeResponse "before-error" (Layout [] []) ++ "\n") && not (Bytes.null invalidErrors))
  let duplicateTabs = oneCluster ",\"tab_stops\":[{\"position\":1000,\"alignment\":\"start\"},{\"position\":1000,\"alignment\":\"end\"}]"
  (tabsStatus,tabsOutput,tabsErrors) <- run [] (input (duplicateTabs ++ "\n" ++ emptyRequest "after-duplicate-tabs" ++ "\n"))
  check "Duplicate positions end the native stream before producing a layout." (tabsStatus == ExitFailure 2 && Bytes.null tabsOutput && not (Bytes.null tabsErrors))
  (utf8Status, utf8Output, utf8Errors) <- run [] (Bytes.pack [0xff, 0x0a])
  check "malformed UTF-8 ends stream with status 2" (utf8Status == ExitFailure 2 && Bytes.null utf8Output && not (Bytes.null utf8Errors))
  (argsStatus, argsOutput, argsErrors) <- run ["unexpected"] Bytes.empty
  check "unexpected arguments fail without protocol output" (argsStatus == ExitFailure 2 && Bytes.null argsOutput && not (Bytes.null argsErrors))
  putStrLn "Protocol process checks passed."

withDeadline :: IO a -> IO a
withDeadline action = do
  result <- timeout 5000000 action
  maybe (fail "Protocol process check exceeded five seconds.") pure result

check :: String -> Bool -> IO ()
check label condition = unless condition (fail label)

accepted :: (String, String) -> IO ()
accepted (label, input) = case decodeRequest input of
  Right _ -> pure ()
  Left message -> fail (label ++ ": " ++ message)

rejected :: (String, String) -> IO ()
rejected (label, input) = check label (case decodeRequest input of Left _ -> True; Right _ -> False)

envelope :: String -> String
envelope = envelopeWithId "case"

envelopeWithId :: String -> String -> String
envelopeWithId identifier contents = "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"" ++ identifier ++ "\",\"request\":" ++ contents ++ "}"

body :: String -> String -> String -> String
body source clusters extra = "{\"source\":\"" ++ source ++ "\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":" ++ clusters ++ ",\"line_extent\":4000" ++ extra ++ "}"

request :: String -> [String] -> String -> String
request source clusters extra = envelope (body source ("[" ++ joinComma clusters ++ "]") extra)

joinComma :: [String] -> String
joinComma [] = ""
joinComma [value] = value
joinComma (value : rest) = value ++ "," ++ joinComma rest

oneCluster :: String -> String
oneCluster = request "a" ["{\"range\":[0,1],\"advance\":1000}"]

rubyRequest :: String -> String -> String
rubyRequest kind runs = request "ab" clusters (",\"constructs\":[{\"kind\":\"ruby\",\"range\":[0,2],\"ruby_kind\":\"" ++ kind ++ "\",\"annotation\":" ++ annotation ++ ",\"runs\":" ++ runs ++ "}]")
  where
    clusters = ["{\"range\":[0,1],\"advance\":1000}", "{\"range\":[1,2],\"advance\":1000}"]
    annotation = "{\"source\":\"ab\",\"size\":{\"inline\":500,\"block\":500},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,1],\"advance\":500},{\"range\":[1,2],\"advance\":500}]}"

constructsRequest :: String
constructsRequest = oneCluster (",\"constructs\":[" ++ joinComma constructs ++ "]")
  where
    annotation = "{\"source\":\"a\",\"size\":{\"inline\":500,\"block\":500},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,1],\"advance\":500}]}"
    constructs =
      [ "{\"kind\":\"ruby\",\"range\":[0,1],\"ruby_kind\":\"mono\",\"annotation\":" ++ annotation ++ ",\"runs\":[{\"base\":[0,1],\"annotation\":[0,1]}]}"
      , "{\"kind\":\"tate-chu-yoko\",\"range\":[0,1]}"
      , "{\"kind\":\"warichu\",\"range\":[0,1]}"
      , "{\"kind\":\"formula\",\"range\":[0,1]}"
      , "{\"kind\":\"emphasis-dots\",\"range\":[0,1],\"mark\":\"・\"}"
      , "{\"kind\":\"furiwake\",\"range\":[0,1],\"columns\":1,\"line_gap\":0}"
      , "{\"kind\":\"jidori\",\"range\":[0,1],\"cells\":1}"
      , "{\"kind\":\"reference-mark\",\"range\":[0,1],\"annotation\":" ++ annotation ++ "}"
      , "{\"kind\":\"script\",\"range\":[0,1],\"annotation\":" ++ annotation ++ "}"
      ]
