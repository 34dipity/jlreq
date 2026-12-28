# SPDX-FileCopyrightText: 2026 jlreq contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Apply to each record in suite.ndjson with compact output.
select(.protocol == "jlreq.conformance.paragraph/1")
| .protocol = "jlreq.conformance.document/1"
| .id = "paragraph/" + .id
| .request |= {
    "writing_mode": (.writing_mode // "horizontal-tb"),
    "line_extent": .line_extent,
    "blocks": [{"id": "p", "kind": "paragraph", "text": del(.writing_mode, .line_extent)}]
}
| .expected |= (
    if has("refusal") then
        {"refusal": {"block_id": "p", "code": .refusal.code, "range": .refusal.range}}
    else
        {
            "grid": null,
            "spreads": [],
            "lines": [.lines[] | {"block_id": "p", "line": .}],
            "diagnostics": [.diagnostics[] | {"block_id": "p", "diagnostic": .}]
        }
    end
)
