-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
-- | Arithmetic follows the integer contract in docs/design/conformance.md.
module Arithmetic (clamp32, parts, costBound, distribute) where

import Model (Unit)

clamp32 :: Unit -> Unit
clamp32 = max (-2147483648) . min 2147483647

parts :: Unit -> Unit -> Unit
parts em n = (em * n + 719) `quot` 720

costBound :: Unit -> Unit
costBound = min 4611686018427387903

distribute :: Bool -> Unit -> [(Unit, Unit)] -> [Unit]
distribute trailing amount sites
  | trailing = reverse (distribute False amount (reverse sites))
  | amount <= 0 = replicate (length sites) 0
  | totalWeight <= 0 = replicate (length sites) 0
  | any saturated active = zipWith (+) fixed (distribute False (target-sum fixed) remaining)
  | otherwise = zipWith (+) shares (snd (foldl allocate (target-sum shares,[]) fractions))
  where
    active = [(w,c) | (w,c) <- sites, c > 0]
    totalWeight = sum (map fst active)
    target = min amount (sum [c | (w,c) <- sites, w > 0])
    saturated (w,c) = w > 0 && c > 0 && c*totalWeight <= target*w
    fixed = [if saturated s then snd s else 0 | s <- sites]
    remaining = [if saturated s then (0,0) else s | s <- sites]
    shares = [if c > 0 then target*w `quot` totalWeight else 0 | (w,c) <- sites]
    fractions = [c > 0 && (target*w) `rem` totalWeight /= 0 | (w,c) <- sites]
    allocate :: (Unit, [Unit]) -> Bool -> (Unit, [Unit])
    allocate (n,acc) fractional = let a = if fractional && n > 0 then 1 else 0 in (n-a,acc ++ [a])
