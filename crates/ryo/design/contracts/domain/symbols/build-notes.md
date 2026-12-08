# Symbols implementation evidence

The two production ports are `Intern` and `Lookup`. Dictionary state, identifiers and byte views live
in the concept's `types.rs`. Local service functions perform layering, seeding, freezing, sharing and
clearing. The layer stores a frozen prefix, contiguous spelling bytes, exclusive ends and an index of
ordinary slots. Reserving a spelling bypasses that index. Incoming bytes are hashed once per intern.

## Django capture

The pinned inputs and their hashes are in the crate's `tests/fixtures/intern/django-words/case.toml`.
Capture on AArch64 with the certified build-139 image, the build-139 Ruff pack and the recorded Django
request. Set `PACK` to the pack root and `VEC` to the build-139 executable. Set `DJANGO_REQUEST` to the
413-rule request, with its root pointing at the pinned Django checkout. Run from the repository root.

```bash
jq '.files = ["django/db/models/query.py"] | .query_modules = null' "$DJANGO_REQUEST" > /tmp/django-symbols.json
SYMBOLS_CAPTURE=/tmp/django-words.bin taskset -c 4 gdb -q -batch \
  -x crates/ryo/design/contracts/domain/symbols/capture-reference.gdb \
  --args "$VEC" "$PACK" /tmp/django-symbols.json /tmp/django-findings.json
sha256sum /tmp/django-words.bin
```

The capture begins with 306 base words and 1,170 file words, followed by 11,075 calls with their
reference-returned IDs. The lookup workload restores the first 9,347 calls, then checks `Lookup::find`
on the longest consecutive hit sequence (1,218 calls). Its operation selection is derived from genuine
intern hits in the reference capture. Both replay cases verify results outside the timed interval. The intern oracle also reads each recorded ID back and compares the spelling byte for byte. Those reads are outside the measured intern operation.

Each captured intern sample prints `oracle.assigned-ids` for the ordered ID sequence and `oracle.spelling-roundtrip` for reading every returned ID back as the original bytes. The lookup sample prints `oracle.lookup-replies` for its independently captured answers. The default benchmark runs the other selected cases and N/4N measurements even when one oracle fails. Use `--case symbols.intern --samples 1` to reproduce a single sample.

The separate Cargo case `django_workers_preserve_snapshot_hits_and_misses` constructs seeded and layered siblings from the shared captured starting dictionary. It replays all 11,075 calls on each sibling and retains immutable snapshots across batches. The captured IDs independently determine expected membership: an ID at the next unassigned slot is absent before insertion. Each sibling sees 431 such misses. Run `--case symbols.snapshot --samples 1` to reproduce the derived history replay. Its seven named checks cover membership before each insert, assigned IDs, final spelling round-trips, the visible prefix size of each retained snapshot, membership and bytes inside each prefix, and the number of first insertions on each worker. These reads and forks are derived controls. The original capture contains a single worker; the timed lookup case still uses the 1,218-hit interval.

## Retained snapshot cost

Before the snapshot capacity change, a package-only DHAT observation on `27a235135b` used distinct four-byte spellings and one snapshot after every 32 insertions. It measured live growth after opening the dictionary and reserving the snapshot-handle vector. At 256 spellings, dropping each snapshot left 16,736 bytes live and retaining all eight left 21,328 bytes. At 1,024 spellings, the corresponding totals were 75,264 and 138,960 bytes. A repeated hit after the final snapshot made zero allocation calls; the first new spelling made four in all four runs. The [package review receipts](https://github.com/idiomatic-sh/idiomatic/pull/76) include the standalone DHAT probe and reproduction command. These are observations from the debug build on this host. The widths of real words, worker scheduling and snapshot lifetimes belong to the .26 integration profile and .27 G2/G3 comparisons.

## Local proof

The package benchmarks use the Ryo runner at `crates/ryo/tools/benchmark` through the symbols manifest's dev dependency. All three cases implement `ReplayCase<I>` for any `I: Instruments`. Restoring and running these dictionary operations consumes only the captured inputs. The benchmarks depend on the shared instrumentation trait to declare the generic contract.
The shipped library has only the hashbrown and rustc-hash dependencies. Intern and lookup run on each symbol; their
isolated cases time one block of genuine operations. The caller enclosing those operations owns the whole-program
instrumentation span. The package's frozen payload and signed public interface survive this tooling migration unchanged. The external fit probe calls the public functions in `intern::service` and `lookup::service`; the earlier probe still referred to inherent dictionary methods already absent from the signed API.

The symbols package passes the strict compiler and Clippy checks for all targets and features,
the pinned public API comparison, 24 unit cases, five contract cases, the allocation case and both
doctests. Full scoped Tastemaker reports zero findings and zero suppressions. Its external Rust
module registries keep contract and allocator cases in distinct native executables.

From the symbols crate, run `cargo test --locked --offline` and `cargo bench --locked --offline --bench performance`.
Cargo resolves the symbols manifest to the checked-in `crates/ryo/tmp/Cargo.lock`. The default benchmark verifies all three Django replays,
then runs the 16 paired Divan growth checks at 256 and 1,024 words using spellings from the same capture.
Append `-- --case symbols.intern`, `-- --case symbols.lookup` or `-- --case symbols.snapshot` to replay one workload,
`-- --samples 3` for three samples of every case, or `-- --sample-count 3` to run growth alone.
The allocation test checks zero blocks and bytes at both sizes after warming and clearing a dictionary.

Cargo runs the external `fit` integration target during the ordinary symbols package test.
The design dossier links to that same packaged Rust source for stub validation.
The external tests exercise the public service calls and reserved IDs. The compact capacity case models
the two integer-conversion boundaries locally without allocating over four billion entries.

On AArch64, each optimized binary ran on CPU 4 with the same fixture. Ten rotating,
interleaved samples per binary produced these median thread CPU times per complete batch.
The previous PR version was `015f035ce6`. The candidate was `90f673a0e`, built with
Rust 1.100.0 in a separate target directory.

| Operation | Build 139 | Previous PR | Candidate |
|---|---:|---:|---:|
| Intern 11,075 captured spellings | 236.31 µs | 216.33 µs | 213.19 µs |
| Look up 1,218 existing spellings | 20.90 µs | 19.60 µs | 20.17 µs |

The reference used the build-139 `facts::service::intern` and `FileWords`. For the read-only comparison its
intern-hit path returns the existing ID without changing the dictionary. This is a package comparison.
The integrated CPU, heap and instruction gates require the joined engine.

## Shared worker spellings

`shared_spelling_bytes_survive_independent_workers` checks addresses in the original, seed and shared
snapshot. The workers append different bytes under the same next ID, clear independently, and retain
the original IDs and reserved slots through 32 further freezes. A subsequent write starts a fresh
packed suffix, and unchanged workers return their cached snapshots.

The retained-history case checks all 1,024 frozen versions after subsequent writes, including
ordinary and reserved slots and stable byte addresses. Fork tests exercise 16 siblings,
1,024 successive children, concurrent publishers and nested forks checked against independent
ordinary and reserved ID histories. Additional controls force full-hash collisions, read an
older page after later publication and release later spelling storage while an early view lives.

The following historical reference and candidate timings predate the page-based index.

Five Divan samples per size measured these batch times, in microseconds. Both builds used the
same benchmark source. The single-share case takes one snapshot at each size. The shared-seed
case uses N−1 seed slots and performs 128 private publications at both sizes. The single-child
case starts with the same 256-slot seed and adds N generations. Preparation and retained
snapshot destruction run outside the interval.

| Workload | Previous, N=256 | Candidate, N=256 | Previous, 4N=1,024 | Candidate, 4N=1,024 |
|---|---:|---:|---:|---:|
| One uncached share | 1.145 | 0.032 | 3.208 | 0.024 |
| Retain every snapshot in one worker | 136.300 | 79.120 | 4,282.000 | 339.200 |
| 16 workers sharing one seed | 276.000 | 41.080 | 1,193.000 | 71.830 |
| One child per worker generation | 897.100 | 87.910 | 9,978.000 | 360.000 |

## Tooling migration replay comparison

The original symbols PR at `7eb67d82f6` and the migrated candidate at `ff8f3ac7df` each ran 42 samples per operation.
Both release binaries used the same toolchain, one pinned CPU and the same Django manifest
(`bbbd499dde5b7f88634c9ea84b818a3cdc5a2a363254ee9bad2a8b037b1de92b`). Two batches of 21 samples ran in
baseline, candidate, candidate, baseline order. Each sample restored the captured initial state and verified all returned IDs.

| Operation | Historical runner median thread CPU | Migrated runner median thread CPU |
| --- | ---: | ---: |
| 11,075 intern calls | 196,375 ns | 194,437.5 ns |
| 1,218 lookups | 18,520.5 ns | 17,834 ns |

These numbers describe the two isolated workloads on this machine. The shipped dictionary implementation was
byte-identical. The linked application retains its own whole-program performance contract.

## Compare package growth in one session

The registered `joined-build` check runs this command from `crates/ryo` on Linux:

```sh
bash scripts/compare-domain-growth.sh idiomatic-sh-ryo-symbols 27a235135be48817af9c81ece297625042830a24
```

Start in a clean checkout containing the reference commit and the locked Cargo dependencies. The script builds
the same named package bench in each worktree, pins both measurements to the first kernel-isolated CPU permitted by the process (or the first allowed CPU when none is isolated) and records both
revisions, executable hashes, toolchain and per-pair observations in the printed receipt directory.

Each of two blocks alternates seven pairs of independent processes; the starting arm reverses in the second block.
Each process takes a 31-sample Divan median at 256 and 1,024 inputs. A size regresses if all candidate costs exceed
all reference costs in both blocks. A higher 4N/N ratio alone can result from faster work at N.

For each operation, all fourteen candidate observations must show at most 2% more time per element at 4N than
at N. Exactly 2% qualifies. If every observation exceeds 2%, the operation misses. If only some observations exceed 2%,
it is inconclusive. Both outcomes block package qualification. The frozen-reference checks keep
their original thresholds.
A passing package comparison cannot establish the [engine release budgets](../../BUILD.md#2-success-criteria).

## Retained snapshot diagnosis

These workloads take the first distinct Django spellings in encounter order. At N=256 and 4N=1,024, `retained_shares` interns a new spelling and retains a snapshot on every iteration. `single_child_layers` opens a worker over its predecessor, interns one new spelling, freezes it and retains its parent, starting above the same 256-word seed at both sizes. The denominator is the number of completed steps. Preparation and dropping the held snapshots are outside the timed closure.

| Workload | Input bytes at N / 4N | Entries reinserted during consolidation at N / 4N |
| --- | --- | --- |
| Retain each shared view | 3,559 / 27,960 | 896 / 4,608 |
| Retain each parent | 3,894 / 27,703 | 896 / 4,608 |

The entry counts came from incrementing an observation counter for each actual posting traversed by `add_run` on the frozen production source. A larger batch crosses additional size classes and includes longer spellings. Per-step cost includes hashing those bytes and building the merged index. The signed limit on the number of lookup runs bounds probes but does not establish flat per-step timings.

The earlier binary-carry worker allocated the exact number of parts and ordinary entries for a consolidation and built the surviving run list at its final length. Reserved-only slots add no ordinary entries. The selection of runs, hashes, IDs, and lifetime of previously published buffers are unchanged. Seven alternating exploratory pairs of 31 samples on the same real inputs gave the following median nanoseconds per completed step.

| Workload | Previous N | Revised N | Previous 4N | Revised 4N |
| --- | ---: | ---: | ---: | ---: |
| Retain each shared view | 303.0 | 228.7 | 328.3 | 240.8 |
| Retain each parent | 316.7 | 238.9 | 332.4 | 248.3 |
| Common seed with multiple workers | 148.8 | 119.3 | 66.1 | 50.0 |

For the separate four-byte-word DHAT control above, holding snapshots at 1,024 keys reduced live growth from 138,960 B to 137,552 B. A post-share hit still made zero allocation calls and the first new write made four. These observations measure absolute cost changes. Package acceptance comes from the per-subject two-block qualification. The linked engine targets and peak lifetimes still require .26 and .27.

## Mutable spelling lookup

After the untimed spelling oracle added a caller of the public `Dictionary::text`, the pre-hint binary measured roughly 2.20 ns per lookup against 1.70 ns in the frozen reference. The implementation now gives the compiler an inline hint on the mutable reader. Its frozen fallback and the benchmark’s timed operation are unchanged.

The post-change joined check compared candidate `a899993078` with frozen reference `27a235135b`. Each cell is the range across seven alternating pairs, in ns per lookup, rounded to three decimal places.

| Block | Reference N | Candidate N | Reference 4N | Candidate 4N |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1.707–1.769 | 1.707–1.759 | 1.688–1.749 | 1.688–1.800 |
| 2 | 1.698–1.850 | 1.707–1.880 | 1.688–1.789 | 1.698–1.830 |

The relative comparison reported zero regressions across the package. The candidate’s own time per lookup increased in some pairs and decreased in others, so its N-to-4N target remains inconclusive.

## Fragmented snapshot index

The binary-carry implementation at `0196fb55b5` reinserted 896 posting entries for 256 retained
Django spellings and 4,608 for 1,024. Separate per-operation Callgrind windows on those original
prefixes attributed 105 of the extra 137 instructions per spelling to publishing a snapshot.
The immutable capture contains 3,559 and 27,960 spelling bytes at those sizes.

The replacement caches the first ordinary slot's hash and shares version-bounded metadata pages.
A full page splits by the next four hash bits. Old snapshots retain their own route and exclusive
ID bound. On a fork, the new writer cannot append to a foreign page. A protected common index
keeps sibling creation independent of total seed size. A reserved ID occupies a segment slot and
can be read by ID while remaining invisible to membership lookups.

The private prototype at `2695e12910` ran the existing seven-pair comparison twice on one CPU.
Its retained-view cost per spelling fell 7.02–8.05% from N to 4N in the first block and
3.38–9.66% in confirmation. Sequential-child and common-seed workloads also observed their
targets. Keeping all 1,024 views alive retained 682,759 bytes, down from 844,663 on the previous
implementation. This receipt covers the package and this machine. Whole-engine G1/G2/G3 and
independent workload budgets still require the joined engine. Re-run the registered comparison
for each proposed implementation revision.

### Historical package qualification and retained memory at 48de93b36a

The checked-in comparison ran revision `48de93b36a` against frozen reference `27a235135b` on one CPU, using two blocks of seven paired runs and 31 samples per size. Thirteen of sixteen subjects met the then-current 0% N-to-4N target. No subject showed a confirmed reference regression or a confirmed scaling miss. For `count`, `find` and `text`, at least one block included both faster and slower per-element times. The command exited 1, leaving the draft unqualified. Both blocks observed lower time per step for retained snapshots (7.33–8.68% and 7.80–9.88%) and sequential child layers (9.66–11.94% and 9.37–10.71%).

The allocation probe used the original distinct Django spellings in encounter order. It held each result live through measurement and observed zero bytes left after dropping the views. These are process-local allocator observations for the changed package.

| Live bytes | Previous draft at 256 | 48de93b36a at 256 | Previous draft at 1,024 | 48de93b36a at 1,024 |
| --- | ---: | ---: | ---: | ---: |
| Retain a view after each write | 182,563 | 140,091 | 844,663 | 578,263 |
| Retain a view every two writes | 106,440 | 97,432 | 519,263 | 409,455 |
| Retain a view every eight writes | 48,016 | 48,000 | 268,513 | 238,105 |
| Prepare the common seed before any workers start | 62,254 | 86,386 | 257,919 | 329,579 |
| Peak with seed and sixteen edited workers | 155,590 | 148,866 | 452,463 | 387,667 |

The seed alone costs more memory. Its spelling ranges, segment owners and ID directory stay live while workers borrow it. In a 1,024-word seed, 248 of 250 membership pages held eight entries or fewer. Allocating the second eight slots only on demand reduced the seed by 43,616 bytes relative to the preceding sixteen-inline implementation. Smaller allocations also increased allocation calls for eight-write batches at 1,024 spellings, from 1,768 on the previous draft to 2,885. Whole-engine peak memory and allocation counts must pass their own .26/.27 checks.


### Ordinary spelling index experiment

A packed segment originally stored only the local ID in its ordinary hash table. After a hash match,
finding the spelling required loading the ID's range and following it into the byte buffer. Revision
`d150ca34ed` gives small segments a four-byte ID, length and byte-address entry. A promoted segment
uses sixteen bytes per entry. Short spellings compare inline, and long spellings compare at their
packed address. Forced equal-hash probes and direct byte reads exercise both forms.

The isolated allocator probe kept the original ID-boundary representation and used the same distinct
Django spellings in encounter order. At 1,024 spellings, live bytes for a view after each write rose
from 578,263 to 587,023. Holding a view every eight writes cost 241,041 bytes versus 238,105.
Whole-process peak with a fragmented seed and sixteen workers rose from 387,667 to 397,451 bytes.
With one large multiword tail and sixteen children, it rose from 79,915 to 104,635 bytes.
Each arm released all measured bytes on drop. These figures apply to the index change alone.
The package performance gate and joined-engine peak-memory checks use their own workloads.

### Combined spelling reads and construction

Revision `2adc2006cf` combines direct ordinary locators with one native-width byte boundary per
slot plus a terminal boundary per populated segment. A writable dictionary keeps its next ID.
Against `f47964fa2b`, eight alternating A/B blocks on isolated CPU 9 used the same Django capture,
Rust 1.100 and fat LTO. The reader used each recorded ID on both the writer and its frozen view,
consuming the byte length and first byte. The short prefixes start empty. The full run restores
the 306 base and 1,170 initial local spellings, then checks all 11,075 observed IDs.

| Input calls | Final slots | Live heap before → after | Median paired reader time change |
| ---: | ---: | ---: | ---: |
| 256 | 153 | 7,536 → 5,496 bytes | −4.6% |
| 1,024 | 404 | 19,056 → 21,112 bytes | −4.2% |
| 11,075 | 1,907 | 118,632 → 128,888 bytes | −3.8% |

For the full input all eight reader pairs improved (−14.4% to −2.4%). Constructing the local
dictionary and checking every observed ID took 7.4% more time at the median across 24 process
pairs. The full worker took two additional allocation calls (60 → 62); its inline handle grew
from 48 to 56 bytes. A separate diagnostic forked 512 workers from that one seed and retained
a checkpoint from each. The forks consumed 458,896 → 438,416 additional bytes in 5,640 allocation
calls on either revision. Traversing their complete spelling bytes took 14.34 → 15.14 ms at
the median. The signed package qualification measures its own operation and size pairs separately.

### Widening the ordinary index during growth

The old compact table rehashed its 224 entries into 448 slots, then hashed them again when a
local ID outgrew one byte. The writer now widens at the first expansion that would exceed its
addressable IDs. It reads each compact entry’s bytes directly during that move. The same
rule covers binary words, early promotion by offset or length, and workers with reserved IDs.

The isolated Django construction control restored 306 base and 1,170 worker spellings and then
consumed all 11,075 captured calls. Median times per captured call were 18.63 ns for the natural
capacity transition, 18.64 ns for frozen reference `27a235135b`, and 20.48 ns for the previous
published representation used by the control. For an initially empty worker at 1,024 calls,
the new writer measured 14.16 ns per call versus 15.58 ns before the capacity change and
13.31 ns on the frozen reference. The registered package comparison judges the measured
operations against the reference separately.

The allocation probe held snapshots of 1,024 distinct Django spellings. Its numbers include
the prepared inputs and all live views at the process peak. All three arms released every
measured allocation after the final drop.

| Process peak, bytes | Frozen `27a235135b` | Previous `48de93b36a` | Writer `5aeff563d7` |
| --- | ---: | ---: | ---: |
| Retain each snapshot | 935,303 | 586,695 | 546,311 |
| Retain every eighth snapshot | 277,137 | 239,369 | 231,049 |
| Fork sixteen workers from a fragmented seed | 458,543 | 387,667 | 342,203 |
| Fork sixteen workers from one large packed tail | 143,713 | 79,915 | 91,539 |

The large packed tail increased peak memory by 11,624 bytes versus the previous draft.
The workers’ incremental live bytes in that case fell from 5,470 to 4,830. The whole-engine
peak must be measured at its assembled-program gate.

### First write and dormant workers

At `9649e6cfb0`, a dormant dictionary on the measured AArch64 host occupies 48 bytes,
down from 56. Moving the first global ID onto its packed suffix removed a duplicate
address from published segment handles. The first write still obtains one suffix owner.
Growing the byte address width and resuming after publication have separate slow paths.
The allocation, near-maximum-ID, clear, fork and snapshot tests exercise those transitions.

Restoring the same 306 base and 1,170 worker entries and executing the same 11,075 calls
cost 18.96 ns per call at the median, compared with 18.85 on frozen `27a235135b` and
20.80 on the previous published representation. The resulting 1,907-slot worker held
113,552 bytes. Two seven-pair blocks measured the 1,218 captured hits against the previous
published representation, with median savings of 47.29% and 46.25%. These external
diagnostics preserve the real spellings, query order and returned IDs.

Using the snapshot inputs in the preceding table, peak bytes at 1,024 spellings changed
from 546,311 to 526,919 for retaining every snapshot, from 231,049 to 229,201 for
retaining every eighth, and from 342,203 to 335,679 for the sixteen workers sharing a
fragmented seed. The large packed tail with sixteen children used 91,471 bytes,
11,556 above the preceding published draft. Each measured workload returned to zero
live bytes after its final drop.

### Publication lifetime and writable handle size

The writer at `7683819140` occupies 32 bytes on the measured AArch64 host, down from
48 at `aa35fa064f`. A new layer retains its file base. The first write still allocates
one suffix owner alongside the spelling and membership buffers. An exclusive append
checks ownership once. A published segment holds a strong reference to the frozen body;
the writer takes that reference when it resumes, clears, freezes or drops. External
frozen handles keep the original buffers alive. The ownership tests exercise all four
transitions, unwinding, concurrent readers of one writer, and allocation reuse after clear.

The cost of that cached view is 24 bytes per retained segment on this host. The private
allocation probe used the same six snapshot shapes and 1,024 captured spellings for each
revision. The operation's allocation-call count stayed the same in every shape compared
with `aa35fa064f`. Each of the twelve N and 4N runs released all its tracked allocations.

| Snapshot workload | Frozen peak bytes | Previous draft peak bytes | Strong-cache peak bytes |
| --- | ---: | ---: | ---: |
| Keep every snapshot | 935,303 | 526,919 | 551,495 |
| Keep each parent in a chain | 943,961 | 537,489 | 562,089 |
| Sixteen workers over a shared seed | 458,543 | 335,679 | 363,303 |
| Sixteen children of a large packed tail | 143,713 | 91,471 | 91,903 |
| Keep every second snapshot | 560,719 | 386,279 | 398,567 |
| Keep every eighth snapshot | 277,137 | 229,201 | 232,273 |

A separate timing of the source prototype restored the original 306 base entries,
1,170 worker entries and 11,075 interning calls. Its median was 18.18 ns per call
against 18.47 ns on frozen `27a235135b`. The registered package comparison supplies
the pass/fail result for each signed operation.

After sharing a 256- or 1,024-entry writer, re-interning its last word allocated zero
bytes on both revisions. The next distinct word made four allocation calls whether
the outside reader kept its view or released it. At N those calls requested 201 bytes
versus 177 at `aa35fa064f`, and at 4N they requested 196 versus 172. All eight runs
released the tracked allocations when their owners dropped.

A separate 12-process alternating probe timed repeated share-and-drop on the same
already-published writer. Median costs were 10.87 ns on the new writer, 9.78 on the
previous draft and 9.72 on frozen. The first write to a fresh worker over a 256-entry
seed took 86.20, 83.68 and 73.67 ns respectively. The new writer and previous draft
had overlapping first-write timing ranges. These diagnostics exercise different
lifetimes from the registered growth check.
