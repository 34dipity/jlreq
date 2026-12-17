-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

import Jlreq.Appendix
import Jlreq.Bidi
import Jlreq.Bisect
import Jlreq.CenterCapacity
import Jlreq.CenterGrowth
import Jlreq.CenterPrefix
import Jlreq.Contract.Basic
import Jlreq.Contract.Int
import Jlreq.Distribute
import Jlreq.Expansion
import Jlreq.Jidori
import Jlreq.LineComposition
import Jlreq.NativeCenter
import Jlreq.NativeLevel
import Jlreq.NativeStep
import Jlreq.NativeSum
import Jlreq.Occurrence
import Jlreq.PageGrid
import Jlreq.Partition
import Jlreq.Remainder
import Jlreq.Ruby
import Jlreq.Search
import Jlreq.Wire.DisplayFormula

/-!
# The jlreq theorem layer

The root of the library: it imports every module whose theorems `THEOREMS.toml` exports, and `xtask lean` refuses a module under `Jlreq/` that this file does not reach.
`README.md` beside this file says what is proved and what the proofs trust.
-/
