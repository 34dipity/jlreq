-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
module Model
  ( Unit, Range (..), Size (..), Frame (..), WritingMode (..), Transform (..)
  , Role (..), Cluster (..), ShapedText (..), BreakKind (..), Break (..)
  , RubyKind (..), RubyRun (..), ScriptPosition (..), Construct (..), TabAlignment (..), TabStop (..)
  , Alignment (..), Style (..), Request (..), Origin (..), Placement (..)
  , Attachment (..), Side (..), Trim (..), Line (..), Severity (..)
  , Diagnostic (..), Response (..), EngineError (..), constructRange
  , offLineConstruct, offLineAt
  ) where

import Data.Map.Strict (Map)
import Data.Text (Text)

type Unit = Integer
data Range = Range { rangeStart :: !Int, rangeEnd :: !Int } deriving (Eq, Ord, Show)
data Size = Size { sizeInline :: !Unit, sizeBlock :: !Unit } deriving (Eq, Show)
data Frame = FullEm | Proportional | HalfEm deriving (Eq, Ord, Show)
data WritingMode = HorizontalTb | VerticalRl deriving (Eq, Show)
data Transform = Identity | RotateClockwise | TateChuYokoTransform deriving (Eq, Show)
data Role = TextRole | DecimalPoint | DigitGroupSeparator | SentenceMedial | SentenceTerminator | GroupedNumeral | UnitSymbol | QuantitySymbol | FormulaRole | WarichuBracket deriving (Eq, Show)
data Cluster = Cluster { clusterRange :: !Range, clusterAdvance :: !Unit, clusterSize :: !(Maybe Size), clusterFrame :: !(Maybe Frame), clusterRole :: !Role } deriving (Eq, Show)
data ShapedText = ShapedText { shapedSource :: !Text, shapedSize :: !Size, shapedFrame :: !Frame, shapedClusters :: ![Cluster] } deriving (Eq, Show)
data BreakKind = Allowed | Mandatory | Discretionary deriving (Eq, Show)
data Break = Break { breakOffset :: !Int, breakKind :: !BreakKind } deriving (Eq, Show)
data RubyKind = Mono | Group | Jukugo deriving (Eq, Show)
data RubyRun = RubyRun { rubyBase :: !Range, rubyAnnotation :: !Range } deriving (Eq, Show)
data ScriptPosition = Superscript | Subscript deriving (Eq, Show)
data Construct
  = Ruby !Range !RubyKind !ShapedText ![RubyRun]
  | TateChuYoko !Range
  | Warichu !Range
  | Formula !Range
  | EmphasisDots !Range !Char
  | Furiwake !Range !Int !Unit
  | Jidori !Range !Int
  | ReferenceMark !Range !ShapedText
  | Script !Range !ShapedText !ScriptPosition
  deriving (Eq, Show)
data TabAlignment = TabStart | TabCenter | TabEnd | TabCharacter !Char deriving (Eq, Show)
data TabStop = TabStop { tabPosition :: !Unit, tabAlignment :: !TabAlignment } deriving (Eq, Show)
data Alignment = Start | Center | End | Justify deriving (Eq, Show)
data Style = Style { styleProfile :: !Text, styleSettings :: !(Map Text Text) } deriving (Eq, Show)
data Request = Request
  { requestText :: !ShapedText
  , requestLineExtent :: !Unit
  , requestBreaks :: ![Break]
  , requestConstructs :: ![Construct]
  , requestTabStops :: ![TabStop]
  , requestFirstLineIndent :: !Unit
  , requestAlignment :: !Alignment
  , requestWidowMinimum :: !(Maybe Int)
  , requestWritingMode :: !WritingMode
  , requestStyle :: !Style
  } deriving (Eq, Show)
data Origin = ClusterOrigin !Int | ConstructOrigin !Int deriving (Eq, Show)
data Placement = Placement
  { placementOrigin :: !Origin, placementRange :: !Range
  , placementInline :: !Unit, placementBlock :: !Unit, placementAdvance :: !Unit
  , placementSize :: !Size, placementFrame :: !Frame
  , placementWritingMode :: !WritingMode, placementTransform :: !Transform
  } deriving (Eq, Show)
data Attachment = Attachment
  { attachmentConstruct :: !Int, attachmentRange :: !Range
  , attachmentInline :: !Unit, attachmentBlock :: !Unit, attachmentAdvance :: !Unit
  , attachmentSize :: !Size, attachmentWritingMode :: !WritingMode
  , attachmentTransform :: !Transform, attachmentSymbol :: !(Maybe Char)
  } deriving (Eq, Show)
data Side = Before | After deriving (Eq, Show)
data Trim = Trim { trimCluster :: !Int, trimAmount :: !Unit, trimSide :: !Side, trimRule :: !Text } deriving (Eq, Show)
data Line = Line
  { lineRange :: !Range, lineInlineOrigin :: !Unit, lineBlockOrigin :: !Unit
  , lineInlineExtent :: !Unit, lineBlockExtent :: !Unit
  , lineClusters :: ![Placement], lineAttachments :: ![Attachment], lineTrims :: ![Trim]
  } deriving (Eq, Show)
data Severity = Info | Warning | Error deriving (Eq, Show)
data Diagnostic = Diagnostic { diagnosticCode :: !Text, diagnosticSeverity :: !Severity, diagnosticRange :: !(Maybe Range), diagnosticJlreq :: !Text } deriving (Eq, Show)
data Response = Layout ![Line] ![Diagnostic] | Refusal !String !Range deriving (Eq, Show)
newtype EngineError = EngineError Text deriving (Eq, Show)

constructRange :: Construct -> Range
constructRange c = case c of
  Ruby r _ _ _ -> r
  TateChuYoko r -> r
  Warichu r -> r
  Formula r -> r
  EmphasisDots r _ -> r
  Furiwake r _ _ -> r
  Jidori r _ -> r
  ReferenceMark r _ -> r
  Script r _ _ -> r

offLineConstruct :: WritingMode -> Construct -> Bool
offLineConstruct mode construct = case construct of
  Ruby {} -> False
  TateChuYoko {} -> mode == VerticalRl
  Warichu {} -> True
  Formula {} -> False
  EmphasisDots {} -> False
  Furiwake {} -> True
  Jidori {} -> False
  ReferenceMark {} -> False
  Script {} -> False

offLineAt :: Request -> Int -> Bool
offLineAt req offset = any holds (requestConstructs req)
  where
    holds construct = let range = constructRange construct in rangeStart range <= offset && offset < rangeEnd range && offLineConstruct (requestWritingMode req) construct
