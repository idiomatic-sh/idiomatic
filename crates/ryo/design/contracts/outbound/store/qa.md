# QA: outbound/store

Current verdict: **PASS**. Bar (owner, 4 Dec): "high level we just need to know we're abiding to the
arhctiecutre and deicsions we agreed on"; compile-level defects go to the build. Bead `ryo-fmx3.1.13.23.4.178.28.11`.

| Round | Checked | Reviewer verdict | Failing items |
|---|---|---|---|
| 4 | round 3's architecture-section failures, its unagreed mechanism changes, H3, D1 to D8, the upgrades | FAIL |  |
| 4b | round 4's failures, and self-containment as the owner tightened it | FAIL |  |
| 4c | round 4b's remaining items (qa.md left out) | FAIL |  |
| 4d | the last item | PASS |  |

Round 3 graded every line of `REVIEW-CHECKLIST.md` before the fixes of 4 Dec; its table is the record
in `build/codex/review3/store.md` of the evidence repository (lines re-checked since are in the table above).

## Implementation review, 9 December

Independent build review conducted via Claude Code CLI (`claude --model opus --permission-mode plan`) against `claude/ryo-layout-v2..HEAD` (`crates/ryo/crates/kernel/table/adapters/store`, `idiomatic-sh-ryo-store` / `ryo_store`) and `outbound/store/{spec.md,api.txt,tests.tsv}`:

- **BLOCKING findings fixed (2/2):**
  1. Nested `find` on a population piece panicked with `BorrowMutError` because `PieceBlock::postings` held a `RefCell` borrow across `hit(row)`: replaced with `OnceCell<Box<[OnceCell<Posting>]>>` (and lazy `identity_rows: OnceCell<Box<[RowNumber]>>`), eliminating any `RefCell` borrow during callbacks; added regression test `nested_find_on_population_piece_does_not_panic` covering same-piece and cross-population shared-block probes.
  2. `WorkerReader::rows_of` on `ReaderSource::Piece` always returned empty (`MatchedRows(&[])`): implemented `worker_room::service::rows_of_piece` over all six `Words` encodings (`Constant`, `Sequence`, `Byte`, `Short`, `Int`, `Full`) using O(log N) binary-searched `PiecePostingBounds` and lazy `identity_rows`; added regression test `piece_rows_of_matches_every_encoding`.
- **MAJOR findings fixed (3/3):**
  3. `WorkerWriter` opened via `Tables::write` displaced and freed pre-acquired pooled columns on `TableFill::take`/`column` (and `take` asked for `self.rows()` = 0): tracked `pre_acquired`, `next_take`, and `room_hint` so `TableFill::take` hands out pre-acquired buffers via `mem::take` (acquiring tail columns sized to `rows().max(room_hint)` on `write_prefix`), and `column` returns any displaced non-empty buffer to `ColumnPool::give`; added regression test `write_take_column_reuses_pre_acquired_buffer_and_returns_displaced` and updated `stores_take_and_give_columns_through_the_injected_pool`.
  4. `Tables::distinct` cloned `scratch.kept` on every call and materialized `FilledInner` columns even when rows were already distinct: moved `scratch.kept` via `mem::take` (restoring capacity on exit) and compared `FilledInner` cells in place via `filled_cell_at`; added regression test `distinct_filled_table_compares_in_place_without_copying_when_already_distinct`.
  5. `Tables::renumber` mapped out-of-range `Node` file halves to file `0` instead of `NULL_WORD`: returned `NULL_WORD` matching `File`/`Symbol` arms; added regression test `renumber_maps_out_of_range_node_file_to_null`.
- **MINOR findings fixed (8/8):**
  - `column_pool::take_column` now peeks `floor_class` only when the top column fits `requested` and scans `ceil_class..=end` (preventing undersized reallocation), and `PoolShare` tracks active `ShareEntry` guards on a thread-local stack so out-of-order drops restore the exact limit (`take_avoids_undersized_class_and_pool_share_handles_out_of_order_drop`).
  - `WorkerFiller` returns unused `available` columns on `into_parts`/`Drop` (preserving column order), and `prepared_shape::return_spare` appends instead of overwriting (`prepare_take_and_return_spare_preserve_allocation`).
  - `population::find_in_population` and `piece_offsets` use checked/saturating `u32` arithmetic instead of `wrapping_add`; `same_population` compares `original_schema` without rejecting two empty populations built against different prepared shapes.
  - `Tables::bind_words` guards against late binding after a `Symbol` cache/index is materialized on an unbound fill.
  - `packed_words::{at, append}` and `PackedTable::cell` / `WorkerReader::cell` agree on returning/padding `NULL_WORD` for out-of-range rows across all six encodings (`out_of_range_at_and_append_agree_across_encodings`).
  - `packed_table::renumber` asserts width parity and bulk-decodes columns with `packed_words::append` before remapping in place.
  - Updated `outbound/store/tests.tsv` destination paths to `crates/ryo/crates/kernel/table/adapters/store/`, split `a_worker_finished_on_its_own_holds_what_it_kept` and `packed_words_come_back_as_the_words_kept`, and clarified the `#[expect(clippy::expl_impl_clone_on_copy)]` reason on `WorkerReader`.
  - Noted `outbound/store/api.txt` adjustments: reordered trait impl grouping (`impl Tables for Store` / `impl StoredRead for WorkerReader`) so `stub-workspace.py` parses trait vs inherent items accurately, and recorded `[derives: Debug]` on `DistinctKeys` required by workspace `missing_debug_implementations`.
- **Verification gates:** `cargo fmt --check`, strict workspace `clippy --all-targets --all-features -- -D warnings` (0 warnings), 53 unit + 5 isolated DHAT allocation + 4 contract + 8 compile-fail doctests passing, `tm --root crates/ryo check` (0 findings, 0 suppressed across all 9 kernel crates), B2 `listing-diff.py ryo_store` (0 diff), `contract_listings_test.py` (11/11), `check-types.py` (0 duplicates), `check-graph.py` (0 failures), and 4-corpus replay + Divan growth benchmarks green.
