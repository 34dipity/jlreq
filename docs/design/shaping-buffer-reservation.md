# Shaping buffer reservation

The shaping adapter takes the engine's Unicode buffer before clearing and reserving it.
HarfRust's reservation result is a native boundary: failure must stop shaping and return `LayoutError::ShapingBufferReservation`, retaining the requested Unicode codepoint count.
The stable code is `shaping.buffer-reservation`.
This refusal describes the shaping backend rather than a configured `ResourceLimits` maximum.

The pure `reservation_result` decision accepts exactly native success and gives native failure its own typed error and original request count.
Its production-importing Kani harness quantifies both boolean results and every target `usize`, without assumptions or loops.
Its covers reach success, refusal, the maximum requested count, and an empty successful request.
Reversing the production acceptance branch must fail the reservation acceptance assertion.

The adapter leaves its buffer slot `None` while the local loan is in flight.
On refusal the unsuccessful native buffer drops, and the next request creates a fresh buffer.
Only successful shaping returns a cleared buffer to the engine's slot.
The native regression warms the engine, requests `usize::MAX` from the same private adapter, requires the typed refusal and the empty slot, and checks that the next layout equals both a fresh engine's layout and the earlier successful layout.

HarfRust 0.13.3 refuses this witness before allocating because the request exceeds its internal maximum length.
This integration check exercises the actual dependency result, rather than replacing it with an injected boolean.
Kani proves the decision under native results; it does not prove HarfRust's allocation behavior or all of its shaping semantics.

The error catalogue now lives beside the shaping adapter under `cfg(test)` so it can call the private producer directly.
It checks the native witness together with all prior published-code witnesses and diagnostic addresses, without exempting this error or adding a public injection API.
`just test-ci`, `just kani`, and the repository's error-code reference gate enforce these boundaries.
