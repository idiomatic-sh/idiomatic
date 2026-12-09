# idiomatic-sh-ryo-query

Runs RyoQL query requests (`QueryUseCase`) and tabular `query run` evaluations (`RowsUseCase`) over repository corpora using the pure in-memory `ryo_engine` and explicit outbound ports.

## Domains

### admit

Validates request host relations, parameter bindings, language admission, and load refusals.

### answer_codec

Encodes and decodes cached scope payloads and derives deterministic scope and file keys.

### decode

Decodes engine `RuleAnswer` rows into public cells, skips, unknowns, and tabular projections.

### route

Merges repository overlays, partitions files into balanced shards, and normalizes hosted rows.
