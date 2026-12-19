-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

namespace Jlreq

/-- The end from which units left by an integer division are assigned. -/
inductive Remainder where
  /-- Inline start first. -/
  | leading
  /-- Inline end first. -/
  | trailing
  deriving DecidableEq

end Jlreq
