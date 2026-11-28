# Adversarial review: domain/symbols (bead ryo-fmx3.1.13.23.4.53, 28 Nov)
Reviewer: fresh, wrote nothing here. Read: COMMON.md, symbols sheet.md and api.txt in full, review.md, perf-gains.tsv,
table/spike.md, and the sheets that name this crate (execute, project, screen, operators, programs, outbound/language,
languages, lint). Code read at TIP 2a207464c only through `git show` (finish.rs:295-380, finish/population.rs:1-35,
finish/answer.rs:15-75 and 260-290, finish/symbol_predicate.rs:1-80, reader_run/packet.rs:85-130,
replay/closed_workers.rs:235-300, language facts/types.rs:150-300, facts/service.rs:30-280, walk/numbered.rs:40-140,
python model/names/service.rs:218). Checks before: quotes 1,510/0, types 552/0, graph 21/0.

## Blocking
**A1. `TextId`'s guarantee is false under the drafted structure, and gains 21/22 depend on it.** api.txt:40 and
sheet.md:261-262 promise "dense from zero and never reused within a run". The draft itself makes three numberings that
reuse numbers: every worker's `layer()` numbers its additions from the same frozen count (two workers, same id, two
texts); `Dictionary::clear` (api.txt:29) renumbers a layer's additions from the frozen count again (the language's
`clear_words` doctest asserts exactly that reuse: `intern(b) == first` after a clear); and `freeze` for answers makes a
fourth. The row 21/22 answer pages (`symbol_predicate.rs:43`, "shares answers for immutable symbols within its reader",
line 1) are indexed by id and are wrong the moment an id is reused under them. Failure: a builder who caches by `TextId`
across a `clear`, or across workers, gets wrong answers that no type catches.
Fix (applied): state the real scope. A `TextId` names a text in the dictionary that gave it; ids below a frozen
dictionary's `count` mean the same text in every layer over it; ids at or above are the layer's own and are reused by a
`clear`. A cache by `TextId` (answer pages, bound tests) lives with one layer that is never cleared (the worker's); a
holder of ids that crosses layers (answers, carried tables) holds the dictionary with them. `clear` documents that it
invalidates every id at or above the frozen count.

**A2. Decision 3's "merge the type now, decide direct interning later" is a half-way state, and it breaks `fixed`.**
sheet.md:374-380 and :256-257: a language's file layer is "`layer()` again, `clear()`ed per file" over the run's frozen
dictionary, while the worker's own layer is another `layer()` of the same frozen dictionary. Both answer `TextId`, both
number additions from the same count, so a file code and a run id share a type but not a numbering (today they are
different types: `CellWord` against the run's `u32`, translated at packet.rs:108-116). Second, sheet.md:254 interns
"every language's fixed names" into one frozen dictionary, but the language's `fixed` is arithmetic, place + 1
(`facts/service.rs:32`), valid only when one language's fixed names sit at 1..N; Python calls it per name
(`python/.../model/names/service.rs:218`). Today the base is per language, fixed names only (`numbered.rs:62`).
Fix (applied, decision 3 rewritten, owner to rule): (A) a language interns straight into the worker's one layer (no
per-file layer, no translation, lent symbol columns carry `TextId`s and the per-cell id map in `Columns::Lent` goes);
`fixed` becomes a per-language `[TextId]` table built at link; gated on all four families before it lands. (B) if A
loses, the language keeps its own word set type (`FileWords`/`CellWord`, not `Dictionary`/`TextId`) and execute
translates as today. Never the merged type with two numberings. Recommend A, measured. The language sheet's row 39 line
already assumes A without the measurement (Needs other sheets).

**A3. Two live contracts are mapped onto items a caller cannot reach.** api.txt:95 maps `base_count` to "the frozen
part's `count`", but a `Dictionary` gives no way to its frozen part; api.txt:96 drops `base_changed` (live, doctested,
called at packet.rs:108) "with the translation cache", which survives under decision 3 (B), and under (A) for any caller
that must know whether two layers share numbers below the count (project's `receive` translates only cells above the
frozen dictionary: project api.txt:27). Fix (applied): `Dictionary::base(&self) -> &FrozenDictionary` and
`FrozenDictionary::same(&self, &FrozenDictionary) -> bool` (one shared body; the tip's `Arc::ptr_eq`). 15 -> 17 items.

**A4. Decision 5 as drafted keeps every worker's whole dictionary until the report.** sheet.md:384-388: "a worker's
layer `freeze`s at its end and the answers keep that `FrozenDictionary`". Today `answer::Words` keeps "Only strings
named by a retained answer" (answer.rs:15). Under row 13's many workers, retained memory becomes the sum of every
worker's distinct texts (common words once per worker), scaling with the workspace, against row 19 (retained answer rows
329 -> 58 MB) and the owner's "memory must not scale with the workspace". Fix (applied, decision 5 reworded): a worker
keeps a second small layer over the load-time frozen dictionary for answers; at delivery it re-interns each kept answer
cell at or above the frozen count into it (`text` then `intern`, per finding cell, not per scanned cell), and freezes
that at its end. No new item; no lock.

## Not blocking
**A5. Probe depth (perf).** `freeze` then `layer()` stacks levels (load frozen; the cross-file phase freezes the main
layer for its workers, closed_workers.rs:249,267; a worker's end). A naive chain makes `find`/`intern` probe one table
per level, per cell. Fix (applied, section 5 and 9): invariant "at most two tables per lookup (one frozen, one own)";
a freeze or a layer may flatten, once per set (load, the cross-file phase, a worker's end), never per file or cell. The
copy is bounded by today's `share_words`/`install`, which copies every word into every shard.
**A6. Two probes per new word.** Today `Run::sym` is one `FxHashMap` probe (finish.rs:360-368); a layer probes frozen
then own. Fix (applied, section 9): one hash per call, shared by both tables (the parked `HashTable<u32>` form allows
`find(hash, eq)`); a measurement line is added to "Not checked".
**A7. "`Dictionary`: Send, not Sync"** (sheet.md:251, api.txt:36) would need a negative marker for no reason; its body
(Arc + vectors + table) is Sync by itself. Fix (applied): Send asserted; Sync neither promised nor forbidden.
**A8. `text` of a foreign id.** api.txt:45-46 says `text` is total "for a TextId this dictionary gave" and leaves the
rest open; the language's `facts::text` answers the empty text, the tip's `Run::text` panics. A silent empty text hides
exactly the wrong-dictionary bug of A1. Fix (applied): panics, documented under `# Panics`.
**A9. `layer()` is once per worker, not per file** (an atomic count per call); per file is `clear` (B) or nothing (A).
Stated in section 5.

## Performance trace (live rows 21, 22, 39; parked 13)
| Row | Hot path through the draft | Survives? |
|---|---|---|
| 21 | glob bound once at load (operators); per cell `Bound::answer(id)` indexes pages by `TextId` | yes, if the pages belong to one never-cleared worker layer (A1); a shared frozen prepared set cannot hold the `RefCell` pages: per worker, or pages for ids below the frozen count precomputed at load |
| 22 | symbol tests bound once per distinct text: same property | yes, same condition |
| 39 | per file: own words interned (today per-file table, then `Run::sym` once per distinct word); per lent cell: `ids[code]` map | (A) removes the per-cell map and the per-file translation but probes the worker's larger table per occurrence: must be measured; (B) unchanged from today |
| 13 | constants interned at load, frozen, `layer()` per worker: no copy, constants valid everywhere | yes; reads stay two-level (A5) |
Per-cell crossings: `intern` (per own text in fills), `text` (string kernels). Both on concrete types, inlined; no reader
value or state built per call (`TextBytes` is a slice newtype): the spike's F8 cost does not arise here.

## Needs other sheets
- outbound/language: `fixed` cannot stay place + 1 over a run-wide frozen dictionary of several languages; becomes a
  per-language `[TextId]` table built at link (its test `a_fixed_word_is_its_place_after_the_empty_text` restated). Its
  row 39 line ("removes the per-file translation") holds only under symbols decision 3 (A), after the measurement.
  `NumberedFile.fact_words` is the worker's layer under (A), today's `FileWords` under (B).
- domain/operators: row 21 line "`TextId` stable for the run" becomes "for the worker's layer, which is never cleared";
  answer pages stay per worker (they already sit in `FileBuffers`).
- application/execute: `ScanScratch::symbols` (api.txt:47) is the worker's layer; the answers' dictionary is the small
  kept layer of decision 5, not the worker's whole layer.
- application/project: consistent already (api.txt:27 translates only cells above the frozen dictionary); it may use
  `FrozenDictionary::same` to skip the translation when the handover and the file share a layer.
- languages: the Python fillers bench (`clear_words`, bench.rs:61) calls `Dictionary::clear` under (B), a fresh
  `layer()` per iteration under (A).
