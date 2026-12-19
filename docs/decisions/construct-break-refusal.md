<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Report the first prohibited construct break

## Context

JLReq gives no protocol response for an explicit break inside an indivisible construct.

## Decision

Validate the entire request first.
For valid input, examine each boundary between the endpoints in every covering construct.
Return `input.break-inside-construct` with an empty range at the earliest refused offset.
Continue reading requests.

## Alternatives

Dropping an explicit break would conceal a conflicting request.
Treating it as malformed would prevent the next request from running.

## Consequences

A formula permits an internal break beside a math token.
A covering ruby base can still forbid it.
Invalid input remains a protocol failure.

## Confirmation

Test overlapping constructs and endpoint breaks, then send a valid request.
Revisit refusal if the protocol gives precedence to caller breaks.

[Full reading](../readings/construct-break-refusal.md)
