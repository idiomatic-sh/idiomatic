# Ryo Synthetic Engine-Edge Stress Pack

Self-contained synthetic RyoQL pack covering every engine primitive and dispatch edge so `(N, 4N)` torture benchmarks catch any `O(N^2)` regression in the Ryo engine itself, independent of real linter pack coverage.

## Python (`python/rules/`, 19 rules)

1. `edge-parent-multivalued-field` — `Parent` ascent into multi-valued `Field` (`dict.keys`)
2. `edge-parent-single-field` — `Parent` ascent into single-valued `Field` (`call.func`) + `StaticName` split
3. `edge-parent-multistep` — 3-step `Parent` ascent chain (`constant` -> `tuple` -> `dict` -> `assign`)
4. `edge-child-kind-fanout` — `TrieNode::ChildKind` dedup on wide containers (`dict` with `has tuple, has constant`)
5. `edge-multivalued-field-existence` — `TrieNode::Field` existence-leaf short-circuit (`tuple.elts: constant`)
6. `edge-nested-field-split` — nested `Field -> Split` (`call.func -> attribute.attr -> identifier`)
7. `edge-through-wrapper` — `step` + `through(...)*` wrapper traversal
8. `edge-text-and-affix-split` — exact `text in [...]`, `starts_with`, `ends_with`, and ASCII case-insensitive `matches`
9. `edge-static-and-qualified-screen` — file-level `QualifiedName` screening
10. `edge-ancestor-screen` — positive `ancestor` literal screening
11. `edge-keyed-sibling-join` — keyed sibling hash join (`expression_key`) on wide dicts
12. `edge-not-exists-child` — `not exists` quantifier over multi-valued field (`function-def.body`)
13. `edge-count-aggregate` — `count(...)` aggregate on wide containers
14. `edge-prior-count-in-file` — file-wide `prior_count_in_file(string_decoded)` windowing
15. `edge-descendant-outside` — `contains outside(...)` barriered descendant scan
16. `edge-token-and-between` — lexical `token lpar`/`token rpar` + `between(lp, rp)` predicate
17. `edge-semantic-binding-and-decl` — semantic `declaration` edge + `binding_reads` / `binding_depth`
18. `edge-nearest-and-sibling` — `nearest outside(...)` scope ascent + `last after` sibling ordering
19. `edge-suppression-storm` — `suppress comments(...)` matching on 10k `# noqa` directive storms

## JSON (`json/rules/`, 4 rules)

1. `edge-json-wide-keyed-dup` — keyed duplicate member join (`after member by static_name`)
2. `edge-json-parent-multivalued` — `Parent` -> multi-valued sibling scan (`object { has member }`)
3. `edge-json-ancestor-screen` — positive `ancestor` literal screening on deep/wide JSON
4. `edge-json-prior-count` — file-wide `prior_count_in_file(string_decoded)` on JSON member values

## TypeScript (`typescript/rules/`, 2 rules)

> Note: Python's adapter intentionally returns `WalkError::Unsupported` from `flow_region()`, so CFG `flow_reachable` and `flow_path` edges are exercised via the TypeScript adapter against 500-diamond CFGs (`ts/cfg_500_diamonds.ts`).

1. `edge-flow-cfg` — CFG `flow_reachable = 0` reachability
2. `edge-flow-path` — CFG `flow_path = void()` path analysis
