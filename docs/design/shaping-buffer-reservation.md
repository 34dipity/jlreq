# Shaping buffer reservation

`LayoutEngine` keeps one shaper buffer.
Before each run it empties the buffer and reserves room for the codepoints of the run.
The engine empties its buffer again before the next run, so a refused run leaves the engine usable.

A run ends in `LayoutError::ShapingBufferReservation` in three cases.
The shaper refuses the reservation, rejects the request, or runs out of room while it shapes the text.
If the buffer fills up during shaping, HarfRust can return a partial result without an error.
The engine checks `Buffer::allocation_successful` before it reads the result.
The error keeps the requested codepoint count and has the stable code `shaping.buffer-reservation`.

HarfRust bounds the glyphs and the operations of a run by the length of its text.
That bound belongs to the shaper, so `ResourceLimits` doesn't change it.

`reservation_result` turns each of the three outcomes into the typed error.
Its Kani harness covers success and refusal for every codepoint count, and leaves the shaper's own limits to tests.
`a_refused_reservation_leaves_the_buffer_usable` asks the shaper for the largest count and then for one codepoint.
`a_run_that_outgrows_the_shaper_is_refused` lays out a font whose substitutions outgrow the shaper between two fonts that fit.
