# idiomatic-sh-ryo-plan

Lower checked RyoQL rule packs into per-rule plans, cuts, merged logical programs, and typed judgments.

## Domains

### expansion

Expand parsed RyoQL rules and fragments into hash-consed operator steps and reader adjacency.

### kind_check

Verify syntax-tree kind comparisons and patterns against the linked language vocabularies.

### lower

Orchestrate pack lowering, per-rule splitting, logical program merging, and query judgment.

### partition

Compute each rule's file-local or cross-file cut, crossing columns, keys, bounds, and file slice.

### passes

Mark expanded steps with semijoin, count, axis, and filtered-probe optimizations.

### typing

Validate column kinds, scopes, closed vocabularies, and literal patterns during query judgment.
