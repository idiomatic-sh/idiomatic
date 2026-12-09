# QA: engine

Unified `domain-adapter@0.2.0` contract dossier for `crates/ryo/crates/engine` (`idiomatic-sh-ryo-engine`, library `ryo_engine`), superseding the split `application/screen`, `application/execute`, and `application/project` crates.

## Build QA & Independent Review Disposition (`claude/ryo-tree-engine`)

Built `crates/ryo/crates/engine` combining `screen`, `scan`, and `cross_file` with zero `ryo_corpus` and zero `ryo_scheduler` dependencies.

### Soundness & Architecture Fixes (`61492c7d15`)
- **B1**: Narrowed content prerequisite clauses and witness roots strictly to `Gate::AllOf` required upstream inputs (never `Gate::AnyOf`, `Gate::Always`, subtracted `Antijoin`/`Difference` right sides, or `Worklist` edge/lattice inputs).
- **B2**: Restricted whole-word prerequisite clauses to wildcard-free `Function::GlobAny` on unmodified `SyntaxTree.text`.
- **B3**: Resolved witness column typing against step input shapes rather than output shapes and rejected derived columns (e.g. `lower(text)`) from text-domain witnesses or exact provenance.
- **B4**: Enforced Option A identity-preserving exact-certificate propagation (`Project`, `Order`, `Distinct`, arity-1 `Gate::AllOf` `Select` with zero uncaptured conditions only).
- **B5**: Scoped `AnswerWords` per worker group / cross-file shard so `RuleAnswer::Rows` decode cleanly without cross-group symbol ID collisions.
- **B6**: Wired `IncompleteRead` assembly and `restrict_uncertain` across both `scan` and `cross_file` before rule evaluation and publication.
- **B7**: Canonicalized `join_handovers` for worker-order-independent results and capped `ClosedPopulations` at `CLOSED_POPULATION_LIMIT` (64 entries).

### Contract & Listing Verification
- `listing-diff.py ryo_engine /workspaces/ryo-build/target-programs/doc/ryo_engine.json`: **exit 0, 0 diff**.
- `pytest ci/scripts/checks/contract_listings_test.py`: **11/11 passed** (including `templates.py --qa` covering `engine/spec.md` and `engine/qa.md`).
- `check-di.py engine`: **exit 0**; `check-types.py engine`: **148 types, 0 defined twice, exit 0**.
