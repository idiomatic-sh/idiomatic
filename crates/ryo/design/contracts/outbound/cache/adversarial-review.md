# Adversarial review: outbound/cache (bead ryo-fmx3.1.13.23.4.64, 28 Nov)
Reviewer: fresh; wrote nothing here. Read: COMMON.md, this sheet.md and api.txt in full, review.md (A, B6, the cache
rows), perf-gains.tsv rows 2, 10, 14, 48, 50, 51, 53, domain/table/spike.md, and the sheets the interface meets:
inbound/lint (api.txt:36-39, 172; sheet.md:224, 245-295, 391), edges/sdk (sheet.md:178-190, 276, 375-385; api.txt:178),
edges/cli (sheet.md:213, 284), outbound/corpus (api.txt 1-70), application/project (api.txt:84), domain/programs.
Code read at K ba657e79b (`sdk/.../lint/kept.rs` 1-480, 636-735), TIP 2a207464c (`stored.rs` 440-470, `entry.rs`
290-300), MAIN f4ae3bd802 (`lint_store/{errors,types,interface}.rs`).

## Blocking
**A1. The SDK cannot compose the port with lint as drafted.** api.txt:63-65 (before this review): `discard()`,
`file(..)`, `memory()` each return `impl CachePort`, three opaque types. lint api.txt:39 makes the cache a generic
`Ca: ryo_cache::CachePort`, fixed at compile time; the SDK's `Cache` switch picks `discard` or `file` at run time
(sdk sheet.md:183), and sdk sheet.md:380 assumes "one private enum over `discard` and `file`". An `impl Trait` return
type cannot be named in a field or an enum variant on stable Rust, and `Box<dyn CachePort>` does not implement
`CachePort` without a forwarding impl. Sheet 5d meanwhile said lint holds `Arc<dyn CachePort>` (Appendix A 3.16),
which contradicts lint's generic. **Fix (applied):** api.txt gains `impl<C: CachePort + ?Sized> CachePort for Box<C>`;
the port is object safe (three `&self` calls, no generics, `Send + Sync` supertraits, so `Box<dyn CachePort>` is
`Send + Sync`); sheet 5a, 5d and 9 say lint is generic and the SDK fixes `Ca = Box<dyn CachePort>`, crossed once per
lint call. A port case runs the case table through `Box<dyn CachePort>` over each adapter.

**A2. The scope key needs a tree walk that no port offers.** Sheet 5e (before) sent K's `tree` (`kept.rs:373`, `:428`:
a `read_dir` of the whole tree below the root, every run) to "outbound/corpus, called by lint". The corpus listing
(corpus api.txt:14-19) has `inventory`, `observe_entry`, `observed`, `read`, `stat`: nothing lists a tree, and lint
may do no I/O of its own. A builder would have to invent a corpus call. **Fix (applied):** the walk goes; lint records
in `KeptScope.whole` every entry `CorpusPort::observed` reports ("for the kept store's proof", corpus api.txt:17) with
its state, and the scope hits only while each re-observes the same through `observe_entry`, as K's `dependencies` do
for files read (sheet 5c, 5e). No cache line changes; it is cheaper than K's walk. Residual risk in "Needs other
sheets" N3.

**A3 (perf). An unchanged rerun must write nothing; the draft did not say so and pushed the other way.** Sheet 5a and
section 6 required `keep` to be atomic and fsynced ("keep without fsync and rename -> the atomic case") with no
exception. K's measured warm cells (row 53: fastapi 23 ms, Django 87 ms) are taken with K's skip: `publish` compares the
new body's checksum with the file's and returns before the temp file, `sync_all` and rename (`kept.rs:714`, `:726`). A
builder following the draft writes and fsyncs file and directory on every warm run, a cost of the same order as the
whole fastapi warm run, so rows 14 and 53 would lose their gain. **Fix (applied):** api.txt `keep` and sheet 5a: a
snapshot whose encoding equals the file it was read from writes nothing; `Kept` holds that checksum privately, so the
adapter skips K's second read of the file too. New port case "keeping the snapshot just read writes nothing"
(modification time and inode stay), planted bug "always write" (section 6).

## Not blocking (fixed in place unless noted)
**N-a. Row 51 regresses if lint copies K's file keys.** K stats each listed file and then reads it (`kept.rs:386`).
The draft already takes the mode from `Stamp.executable`; sheet 5c now says the `FileVersion` read for the key is the
one the scan is handed (row 50: read once) and no stat is added (row 51). The mode becomes `ExecutablePermission`, not
K's full mode bits: a chmod no rule can see no longer misses (stated).
**N-b. Row 10: per-request rehash of every rule text.** K feeds each rule's text into each request's scope key
(`kept.rs:346-361`) and the request's other fields as `format!("{:?}")` (`:340-344`), the debug-text cost
`ba657e79b9` removed for rules. Sheet row 10 now says lint makes one `KeptKey` per distinct rule text once per load and
feeds its 16 bytes to each scope key, other fields as bytes. `KeptKey` gets the derives a map key and that memo need
(api.txt). Lint's sheet already says "one field per distinct rule text per call" (lint sheet.md:391): consistent.
**N-c. Row 14 ordering.** A full hit before preparation needs every file's key, so every file's bytes, before
`load`. Lint sheet.md:250-264 keys files in step 5 (after load, step 3) and step 2 answers full hits "without loading
anything"; both hold only if the step-2 reads are the scan's reads. Sheet row 14 states it; lint must too (N2).
**N-d. Build identity cost.** Decision 2 picks the tip's identity (build id, else blake3 of the whole executable,
`stored.rs:450-454`). The edge makes it once per process; a command-line run is one process, so the fallback lands in
every warm run. Added to decision 2: require the build id, keep the fallback for stripped hosts, time the warm cell
with it (decision 6). Owner's call; recommendation recorded.
**N-e. Records cross a crate boundary per finding field.** `RecordReader::number/bytes`, `RecordWriter::*`,
`KeyWriter::field` are concrete, non-generic, and called from lint per finding field and per key field: without
`#[inline]` (or LTO) each is a call. Not a measured loss (warm decodes thousands of findings, not millions of cells,
so the spike's per-cell lesson costs microseconds here), but free to avoid: api.txt marks them `#[inline]`.
**N-f. `Kept::scope` returns a reference, so lint clones each hit record into the new scope.** K clones the whole held
scope and each hit `Answer` too (`kept.rs:376-381`, `plan.held.clone()` in `execute`), so this loses nothing measured.
Not changed: a by-value `take` would be one more public item for an unmeasured gain; adding it later is one new
method, not a break.
**N-g. Many lint calls in one process re-read and re-decode the file each call.** The tip opens its store once per
`Linter` directory (`entry.rs:294-297`); K and the draft read per lint call. Tastemaker's call count per check is not
traced. A file adapter may keep the last snapshot in memory behind a stamp check: inside this crate, no signature
changes. Not changed.

## Perf rows traced through the draft
| Row | Path through the draft | Survives? |
|---|---|---|
| 2 | records are bytes; no plan, table or frontier type in any signature; K's `the_store_holds_the_findings_and_no_session` carried | yes |
| 10 | `keeps()` first, keys only when `Keeps`; per-rule key once per load (N-b) | yes, once lint follows N-b |
| 14 | one `read`, scope look-up and per-file `BTreeMap` look-up on an owned value before load; full hit replays `whole` (5b'); no write when unchanged (A3) | yes after A3 and N-c; unmeasured (decision 6) |
| 48 | nothing kept of programs | n/a (lost before) |
| 50/51 | key from the scan's own `FileVersion`, mode from its stamp (N-a) | yes |
| 53 | K behind a port, minus K's stat and tree walk, plus its write skip | yes; each cell expected at K's or below, unmeasured |
Crossings: `keeps`, `read`, `keep` once per lint call; no per-file, per-row or per-cell port call; one `dyn` hop per
call (A1). No table type anywhere, so the table spike's failure does not reach this sheet.

## Contract viability, other points checked
Every type the listing names is its own (IMPORTS none; check-types passes). Signatures compile in principle:
`RecordReader<'r>` borrows the record, `bytes` returns `&'r [u8]`; `Kept`, `KeptScope` plain owned data, `Send + Sync`.
Every caller can call it: lint (generic `Ca`), SDK (`Box<dyn>`, A1), CLI (`query run`), the contract case table (`&dyn
Fn() -> Box<dyn CachePort>`, as main's `contract.rs:293`). Main's ten contract cases: four carried, one restated in lint,
five dropped with the words and tables they test (a designed contract over a concept that goes, not dropped for lack of
a caller). `memory()` is kept as a contract adapter though no product caller remains once `query run` takes `discard()`.

## Needs other sheets
- N1 edges/sdk sheet.md:380: the cache is `Box<dyn CachePort>` through `ryo_cache`'s forwarding impl, not "one
  private enum over `discard` and `file`" (cannot name the opaque types). inbound/lint sheet.md:224, 291 still cite
  Appendix A's `Arc<dyn CachePort>`: say generic `Ca`, SDK passes `Box<dyn CachePort>`.
- N2 inbound/lint sheet.md:250-264: state that the file reads made for the keys in step 2 (before `load`) are the reads
  step 5 hands the scan (rows 14, 50, 51); record the corpus's `observed` entries in `whole` and re-observe them before a
  hit (A2), instead of K's tree walk; one `KeptKey` per distinct rule text per load (N-b).
- N3 outbound/corpus: if the project read ever enumerates a directory (a new sibling must miss), `observed` per path is
  not enough and corpus needs a call proving a directory's population (the tip's `population_proof`, `stored.rs:1472`,
  suggests such reads exist). Not traced here.
- N4 edges/cli sheet.md:213, 284: `query run` keeps nothing, so it composes `ryo_cache::discard()`, not `memory()`.
