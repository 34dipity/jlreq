-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0

/-!
# Centered field expansion over mathematical integers

The response is the smaller of the center and floor inverse candidates.
The rendered end retains both the moving center target and the fixed origin floor.
These arithmetic theorems require separate refinements to the Rust source helpers.
All divisions below have nonnegative content numerators on the admitted domain.
-/

namespace Jlreq.CenterGrowth

/-- The unexpanded end when the center target is attained. -/
def naturalEnd (width stop excluded : Int) : Int :=
  stop + width / 2 + width % 2 + excluded

/-- The positive frame domain with an attained natural target and a strict deficit. -/
def admitted (width floor excluded stop measure : Int) : Prop :=
  0 ≤ width ∧ 0 ≤ floor ∧ 0 ≤ excluded ∧ 0 < stop ∧
    floor ≤ stop - width / 2 ∧ naturalEnd width stop excluded < measure

/-- The smaller of the center and floor inverse candidates. -/
def response (width floor excluded stop measure : Int) : Int :=
  min (2 * (measure - naturalEnd width stop excluded) + width % 2 - 1)
    (measure - naturalEnd width stop excluded + (stop - width / 2 - floor))

/-- The center target after adding the physical expansion amount. -/
def target (width stop amount : Int) : Int :=
  stop - (width + amount) / 2

/-- The rendered origin constrained by the fixed frame floor. -/
def origin (width floor stop amount : Int) : Int :=
  max floor (target width stop amount)

/-- The rendered end including expanded content and excluded terminal width. -/
def renderedEnd (width floor excluded stop amount : Int) : Int :=
  origin width floor stop amount + width + amount + excluded

/-- The response is positive and its expanded content fits within the measure. -/
theorem response_fits (width floor excluded stop measure : Int)
    (valid : admitted width floor excluded stop measure) :
    1 ≤ response width floor excluded stop measure ∧
      width + response width floor excluded stop measure + excluded ≤ measure := by
  unfold admitted naturalEnd at valid
  unfold response naturalEnd
  omega

/-- Every smaller nonnegative amount satisfies the same content fitting bound. -/
theorem smaller_fits (width floor excluded stop measure amount : Int)
    (valid : admitted width floor excluded stop measure)
    (_nonnegative : 0 ≤ amount)
    (smaller : amount < response width floor excluded stop measure) :
    width + amount + excluded ≤ measure := by
  have fit := response_fits width floor excluded stop measure valid
  omega

/-- The response reaches the measure exactly in either inverse partition. -/
theorem response_reaches (width floor excluded stop measure : Int)
    (_valid : admitted width floor excluded stop measure) :
    renderedEnd width floor excluded stop
      (response width floor excluded stop measure) = measure := by
  unfold admitted naturalEnd at _valid
  unfold renderedEnd origin target response naturalEnd
  omega

/-- Every smaller nonnegative amount leaves the rendered end strictly short. -/
theorem every_smaller_is_short (width floor excluded stop measure amount : Int)
    (_valid : admitted width floor excluded stop measure)
    (_nonnegative : 0 ≤ amount)
    (smaller : amount < response width floor excluded stop measure) :
    renderedEnd width floor excluded stop amount < measure := by
  unfold admitted naturalEnd at _valid
  unfold response naturalEnd at smaller
  unfold renderedEnd origin target
  omega

/-- A native measure bounds the content, signed target, origin, and end through the response. -/
theorem native_ranges (width floor excluded stop measure amount : Int)
    (_valid : admitted width floor excluded stop measure)
    (_bounded : measure ≤ 2147483647)
    (_nonnegative : 0 ≤ amount)
    (_atMost : amount ≤ response width floor excluded stop measure) :
    (0 ≤ width + amount ∧ width + amount ≤ 2147483647) ∧
      (-2147483648 ≤ target width stop amount ∧ target width stop amount ≤ 2147483647) ∧
      (0 ≤ origin width floor stop amount ∧ origin width floor stop amount ≤ 2147483647) ∧
      (0 ≤ renderedEnd width floor excluded stop amount ∧
        renderedEnd width floor excluded stop amount ≤ measure) := by
  unfold admitted naturalEnd at _valid
  unfold response naturalEnd at _atMost
  unfold renderedEnd origin target
  omega

/-- A native measure keeps the deficit, gap, and both inverse candidates within native arithmetic bounds. -/
theorem inverse_intermediates_fit_native_wide (width floor excluded stop measure : Int)
    (_valid : admitted width floor excluded stop measure)
    (_bounded : measure ≤ 2147483647) :
    (1 ≤ measure - naturalEnd width stop excluded ∧
      measure - naturalEnd width stop excluded ≤ 2147483647) ∧
      (0 ≤ stop - width / 2 - floor ∧ stop - width / 2 - floor ≤ 2147483647) ∧
      (1 ≤ 2 * (measure - naturalEnd width stop excluded) + width % 2 - 1 ∧
        2 * (measure - naturalEnd width stop excluded) + width % 2 - 1 ≤ 9223372036854775807) ∧
      (1 ≤ measure - naturalEnd width stop excluded + (stop - width / 2 - floor) ∧
        measure - naturalEnd width stop excluded + (stop - width / 2 - floor) ≤ 2147483647) := by
  unfold admitted naturalEnd at _valid
  unfold naturalEnd
  omega

/-- Saturation to the signed 32-bit integer range. -/
def clamp32 (value : Int) : Int := min 2147483647 (max (-2147483648) value)

/-- Saturation to the signed 64-bit integer range. -/
def clamp64 (value : Int) : Int :=
  min 9223372036854775807 (max (-9223372036854775808) value)

/-- The relevant content, target, end, and response clamps preserve admitted values through the response. -/
theorem native_clamps_exact (width floor excluded stop measure amount : Int)
    (valid : admitted width floor excluded stop measure)
    (bounded : measure ≤ 2147483647)
    (nonnegative : 0 ≤ amount)
    (atMost : amount ≤ response width floor excluded stop measure) :
    clamp64 (width + amount) = width + amount ∧
      clamp32 (width + amount) = width + amount ∧
      clamp64 (target width stop amount) = target width stop amount ∧
      clamp32 (target width stop amount) = target width stop amount ∧
      clamp64 (origin width floor stop amount + width + amount) =
        origin width floor stop amount + width + amount ∧
      clamp64 (renderedEnd width floor excluded stop amount) =
        renderedEnd width floor excluded stop amount ∧
      clamp64 (response width floor excluded stop measure) =
        response width floor excluded stop measure := by
  have ranges := native_ranges width floor excluded stop measure amount
    valid bounded nonnegative atMost
  have fit := response_fits width floor excluded stop measure valid
  unfold admitted at valid
  unfold renderedEnd at ranges ⊢
  unfold clamp32 clamp64
  omega

/-- The fitting theorem applied to an even field in the pinned partition. -/
private theorem response_fits_witness :
    1 ≤ response 4 0 1 5 10 ∧ 4 + response 4 0 1 5 10 + 1 ≤ 10 :=
  response_fits 4 0 1 5 10 (by unfold admitted naturalEnd; decide)

/-- The smaller fitting theorem applied to an interior nonnegative amount. -/
private theorem smaller_fits_witness : 4 + (1 : Int) + 1 ≤ 10 :=
  smaller_fits 4 0 1 5 10 1 (by unfold admitted naturalEnd; decide) (by decide) (by decide)

/-- Exact reach for an even field in the pinned partition. -/
private theorem response_reaches_witness :
    renderedEnd 4 0 1 5 (response 4 0 1 5 10) = 10 :=
  response_reaches 4 0 1 5 10 (by unfold admitted naturalEnd; decide)

/-- Strict shortfall at an interior amount below the response. -/
private theorem every_smaller_is_short_witness : renderedEnd 4 0 1 5 1 < 10 :=
  every_smaller_is_short 4 0 1 5 10 1 (by unfold admitted naturalEnd; decide) (by decide) (by decide)

/-- Exact reach for an odd field in the pinned partition. -/
private theorem pinned_odd_reaches_witness :
    renderedEnd 5 0 1 5 (response 5 0 1 5 11) = 11 :=
  response_reaches 5 0 1 5 11 (by unfold admitted naturalEnd; decide)

/-- Exact reach for an even field in the floor partition. -/
private theorem floor_even_reaches_witness :
    renderedEnd 4 1 0 3 (response 4 1 0 3 8) = 8 :=
  response_reaches 4 1 0 3 8 (by unfold admitted naturalEnd; decide)

/-- Exact reach for an odd field in the floor partition. -/
private theorem floor_odd_reaches_witness :
    renderedEnd 5 1 0 3 (response 5 1 0 3 8) = 8 :=
  response_reaches 5 1 0 3 8 (by unfold admitted naturalEnd; decide)

/-- Native ranges at the response of an odd field in the floor partition. -/
private theorem native_ranges_witness :
    (0 ≤ (5 : Int) + 2 ∧ (5 : Int) + 2 ≤ 2147483647) ∧
      (-2147483648 ≤ target 5 3 2 ∧ target 5 3 2 ≤ 2147483647) ∧
      (0 ≤ origin 5 1 3 2 ∧ origin 5 1 3 2 ≤ 2147483647) ∧
      (0 ≤ renderedEnd 5 1 0 3 2 ∧ renderedEnd 5 1 0 3 2 ≤ 8) :=
  native_ranges 5 1 0 3 8 2 (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide)

/-- Native inverse bounds for an even field with nonzero excluded width. -/
private theorem inverse_intermediates_fit_native_wide_witness :
    (1 ≤ (10 : Int) - naturalEnd 4 5 1 ∧ (10 : Int) - naturalEnd 4 5 1 ≤ 2147483647) ∧
      (0 ≤ (5 : Int) - 4 / 2 - 0 ∧ (5 : Int) - 4 / 2 - 0 ≤ 2147483647) ∧
      (1 ≤ 2 * ((10 : Int) - naturalEnd 4 5 1) + 4 % 2 - 1 ∧
        2 * ((10 : Int) - naturalEnd 4 5 1) + 4 % 2 - 1 ≤ 9223372036854775807) ∧
      (1 ≤ (10 : Int) - naturalEnd 4 5 1 + (5 - 4 / 2 - 0) ∧
        (10 : Int) - naturalEnd 4 5 1 + (5 - 4 / 2 - 0) ≤ 2147483647) :=
  inverse_intermediates_fit_native_wide 4 0 1 5 10 (by unfold admitted naturalEnd; decide) (by decide)

/-- Exact clamps at the response of an odd field in the floor partition. -/
private theorem native_clamps_exact_witness :
    clamp64 ((5 : Int) + 2) = (5 : Int) + 2 ∧
      clamp32 ((5 : Int) + 2) = (5 : Int) + 2 ∧
      clamp64 (target 5 3 2) = target 5 3 2 ∧
      clamp32 (target 5 3 2) = target 5 3 2 ∧
      clamp64 (origin 5 1 3 2 + 5 + 2) = origin 5 1 3 2 + 5 + 2 ∧
      clamp64 (renderedEnd 5 1 0 3 2) = renderedEnd 5 1 0 3 2 ∧
      clamp64 (response 5 1 0 3 8) = response 5 1 0 3 8 :=
  native_clamps_exact 5 1 0 3 8 2 (by unfold admitted naturalEnd; decide) (by decide) (by decide) (by decide)

end Jlreq.CenterGrowth
