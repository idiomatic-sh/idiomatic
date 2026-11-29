# outbound/cache: re-review against REVIEW-CHECKLIST.md (29 Nov, bead ryo-fmx3.1.13.23.4.154)

Brief: `briefs/rereview.md`. Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M26 KEEP, M28 and M29 RELOCATE),
checks/review-prechecks.md (one finding for this crate: I1), dataflow.md and dataflow.dot (nodes n7-n10, n107, n118),
leaks.md, gate-outcome.md, stub-compile.md, tm-entries.md, tm-violations.md, the use-case 0.1.4 and nu-hex 0.4.0 specs in
tm-assets, and this crate's sheet.md, api.txt, summary.md, brief.md, moves.tsv and tests.tsv. Code read only through git at
2a207464c, f4ae3bd802 and ba657e79b.

## Scripted checks (run 29 Nov, before and after the edits)

| Script | Before (this crate) | After (this crate) |
|---|---|---|
| check-plain | 0 | 0 |
| check-types | 0 | 0 (3 findings of the whole run are execute's, screen's and ryoql's, in flight) |
| check-quotes | 0 of 1,666 | 0 of 1,676 |
| check-graph | 0 | 0 |
| check-di | 0 (3 findings, execute and operators) | 0 |
| check-files | 0 | 0 (the moved fixtures' destinations pass) |
| check-workorders | 1: brief.md:55, a DONE WHEN line that is no command | 0 |
| coverage | 0 | 0 (1 finding of the whole run: execute and scheduler both claim `bench_support.rs`) |
| tests-coverage | 0 | 0 |
| leaks | 0 | 0 (2 of the whole run are relations') |
| dataflow | 0 | 0 naming cache (14 of the whole run, from other crates' edits in flight) |
| decisions | 0 | 0 (14.8 and 14.9 open; screen's and store's numbering fail, theirs) |
| check-ledger | 0 | 0 |

Not run, as the brief says: `checks/stub-workspace.py` and cargo. A4, A5, B4, I5 and K3 are judged from the last result,
dataflow.md:3 ("passing (0 failures; the probe 0 errors, 0 warnings)") and stub-compile.md:5 (0 errors, 0 warnings), and from
reading. Since that run this crate's listing changed one line's section (`CacheDirectory` from FACTORIES to USE CASES) and
comments; no signature changed. The reconcile pass's stub run confirms.

## A1..L4

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS (api.txt:42, :89, :92, :99) | header count corrected (50 lines: 45, 0, 5) | PASS |
| A2 one method per use case; nothing public but what it reaches | FAIL: `CacheUseCase` has three methods, none named `cache`, and its contract sat at `src/outbound/cache/fixtures/contract.rs`, not beside it (use-case 0.1.4 `use-case-methods`: exempt only with `fixtures/contract.rs` beside the use case); `KeyWriter`, `RecordWriter`, `RecordReader`, `KeyField`, `RecordBytes`, `RecordNumber`, `RecordTruncated` appear in no use-case signature; `CacheDirectory` sat under FACTORIES though `CacheError` reaches it | contract, fake and fake_test moved to `src/inbound/use_cases/cache/fixtures/` (moves.tsv rows 8, 12, 52-55; tests.tsv; brief MOVE; sheet 5t), as tm-violations V41 fixed corpus; `CacheDirectory` listed under USE CASES; the codecs put to the owner (summary decision 9) | PASS for the methods and `CacheDirectory`; OPEN on decision 9 for the codecs |
| A3 port declared by its user | PASS: no port here; lint declares `ryo_lint::CachePort` (lint api.txt:158) | none here; the layout behind it is decision 8 | PASS (decision 8 bears on it) |
| A4 implementer can build each port | PASS (last stub compile and probe, 0/0) | none | PASS, pending the reconcile stub run |
| A5 everything else private | PASS: adapters `pub(crate)` (sheet 5t), NO LONGER PUBLIC lines each with a reason (api.txt:99-131) | none | PASS, pending the reconcile stub run |
| A6 one factory per adapter; only edges call them | PASS: `discard`, `file`, `memory` for three adapters; built only by entries n3, n5, n13 (dataflow.dot:989, :1018-1019, :1049) | none | PASS |
| A7 listing equals api.txt | PASS: brief DONE WHEN line 1 runs listing-diff.py | none | PASS |
| B1 no Option | PASS (check-plain) | none | PASS |
| B2 no bare primitive | PASS (check-plain; `KeyField`, `RecordBytes`, `RecordNumber`, `CacheFailure`, `CacheDirectory`) | none | PASS |
| B3 one definition per concept | PASS (check-types) | none | PASS |
| B4 enums list variants, structs fields | PASS (stub compile; api.txt variants listed, opaque values marked) | none | PASS, pending the reconcile stub run |
| B5 no layout word | PASS: no table, row, column or slot type; records are bytes | none | PASS |
| C1 long-lived dependencies through `new` | PASS: each adapter is built once by its factory from `CacheLocation` | none | PASS |
| C2 no store across a method | PASS (check-di) | none | PASS |
| C3 methods take what they act on | PASS: `keep(&Kept)`, `find(&KeptKey)`, `put(KeptKey, KeptScope)` | none | PASS |
| C4 injected types generic; env when needed | PASS: no service here holds a collaborator | none | PASS |
| C5 `dyn` only once per call | PASS in effect, but the `Box` impl's stated reason was stale (lint is no longer generic over `Ca`; it holds `Arc<dyn ryo_lint::CachePort>`, lint api.txt:186) | reason restated on api.txt:46, sheet 5a, 5d, 9; the impl kept (contracts are not dead code) | PASS |
| C6 only edges name concrete types | PASS (factories called by entries only) | none | PASS |
| C7 fixture in a few lines; a test through fakes | PASS: tests.tsv `fake_test.rs` and lint's `a_lint_call_reads_once_and_keeps_once` over a counting fake | none | PASS |
| D1 crate spec matches namespace | FAIL: `nu-hex-cache` places nu-hex 0.4.0, whose layer rule says "domain and outbound → no other architectural layers" (tm-assets nu-hex/0.4.0/spec.toml:1), yet the adapters under `src/outbound/cache/adapters/` implement the inbound trait and `factory.rs` returns it; and the use-case part has no body struct, no `use_case_test.rs`, no `acceptance.{feature,rs}` (use-case 0.1.4 requires them) | no fix inside this crate keeps the paths lint, the SDK and the probe name; summary decision 8 (pick: cache declares `CachePort` under PORTS, as scheduler does) | FAIL until decision 8 |
| D2 files named by primitive | FAIL: sheet 5t's Files list still described the pre-SURFACE crate (`src/lib.rs` without `inbound`, `cache/interface.rs` (`CachePort`) and `cache/fixtures/` under outbound, no `src/inbound/**`) | 5t rewritten to the SURFACE layout with the fixtures beside the use case | PASS (check-files and reading) |
| D3 one trait per concept in interface.rs; no I/O in domain | PASS: `records/interface.rs` (`Records`, crate-internal), `records/service.rs`; I/O only in `adapters/file` | none | PASS |
| D4 file length; no catch-all names | PASS: no catch-all name; `src/cases.rs` is the shared harness check-files admits | none | PASS |
| D5 imports within the directions | FAIL inside the crate (outbound → inbound, as D1); PASS across crates (check-graph; IMPORTS none = MAY IMPORT no Ryo crate) | decision 8 | FAIL until decision 8 |
| E1 no open tm-violations row | PASS: V12, V67, V85 FIXED; tm-violations.md:193's missing entries are tm-entries.md:126-132; :225 is an allowance | none | PASS |
| E2 crate entries exist at the new path | PASS: `crate-cache`, `nu-hex-cache`, the allowlist (tm-entries.md:129-131) | none | PASS |
| E3 old-path rules re-versioned | PASS: `one-cache-one-engine` and `digest-not-stamp-alone` include `**/*.rs` and name calls, not paths (f4ae3bd802 idiomatic-rust 0.1.17 spec.toml:97, :108) | none | PASS |
| E4 new rules drafted | PASS: `static-domain-interfaces` (tm-entries 5c), `test-only-features` (6c) for the counting allocator; `no-cell-copies` and `env-beside-struct` do not reach it | none | PASS |
| F1 every live gain names a listing item | PASS: sheet section 7, rows 2, 10, 14, 48, 53 | none | PASS |
| F2 hot data stays in the store | PASS: no cell crosses; `Kept` read once per call | none | PASS |
| F3 allocation tests where hot data is touched | PASS: `a_read_and_a_keep_allocate_by_scope_not_by_finding_field` | none | PASS |
| F4 PERF TO HOLD complete | FAIL: gate-outcome.md assigns dagster warm, one edit and store (:99-102), hono, vite, ripgrep, clap one edit (:128, :135, :142, :149) and "keys only when the cache keeps" (:171) to this crate; the brief listed none of them | brief line 5 lists each with its expected figure and cell | PASS |
| G1 benchmarks still build and measure the same | PASS for the crate's own: lint images, `tm`, the local engine adapter (unchanged `Cache::At`), the restored adapter bench; the retention matrix reads `findings.postcard`, which nothing writes at build 139 either | sheet 8 names the file it must read (`.ryo_cache/findings.bin`); the change is benchmarks' (below) | PASS here; benchmarks' row listed |
| G2 stderr keys and events the gate reads | PASS (no key or event of this crate is read; window-warm.py reads the `.ryo_cache` bytes) | stated in sheet 8 | PASS |
| H1 owns one thing | PASS: sheet 1, "What a run keeps for the next run" | none | PASS |
| H2 each lever changeable here alone | PASS: file form, scope limit, unchanged-keep skip and key hash are internal (sheet 7 history); replay policy is lint's | none | PASS |
| I1 no open choice; DONE WHEN lines are commands | FAIL: brief.md:55 "gate-nocopy.md G1 and G3 lines .. print PASS" (precheck); DO NOT "hash every read or keep a stamp shortcut" left no way to key a file, and api.txt:123 and sheet 5e said the digest is made "only for a file whose stamp moved", a stamp shortcut M26 does not have | the G1 and G3 commands written out (price-line-run.py, price-root-split.py with PRICE_BY_CRATE=1, price-malloc-calls.py); the DO NOT line and the two "stamp moved" lines corrected to K's way (every listed file's bytes into its key on a keeping run; no hash in a corpus read, M30) | PASS (check-workorders prints nothing) |
| I2 moves cover every file | PASS (coverage.py) | brief's row count corrected (94 rows, 51 left-behind; was 80 and 37) | PASS |
| I3 tests carried or reasoned | FAIL: tests.tsv:49 restated to "(its work order: the stamp rule)" and :56 to "(its work order: KeyWriter)", neither a path; the stamp rule is drafted nowhere (sheet 11, FACT 29 Nov) | :49 dropped on decision 14.1's and decision 7's owner words; :56 restated into `domain/records/key_writer/value_test.rs`; brief line 4's counts corrected (56 rows; 27 here) | PASS (tests-coverage prints nothing) |
| I4 DONE WHEN commands run as written | FAIL: the bench line stated no result; window-warm.py took `<tag>-new OUTDIR` placeholders; the G1/G3 line was prose | results stated; `cache-gate-new $OUTDIR`, with REV and OUTDIR defined in the DONE WHEN heading | PASS |
| I5 the contracts compile together | PASS (stub-compile.md:5; dataflow.md:3) | none | PASS, pending the reconcile stub run |
| J1 quotes match | PASS (check-quotes) | none | PASS |
| J2 ledger | PASS (check-ledger) | none | PASS |
| J3 summary matches the listing | FAIL: summary's `RecordReader::bytes -> Result<&'r [u8], ..>` (api.txt:67 says `RecordBytes<'r>`); "sheet.md (555 lines), api.txt (111 lines)"; api.txt's own COUNT said 40 lines, sheet 5 and brief 44 (the listing has 50) | corrected in summary, api.txt header, sheet Surface paragraph, brief line 2 | PASS |
| K1 dataflow nodes match | PASS: n7 `CacheUseCase` (use case), n8-n10 factories with `implements` edges to n7 (dataflow.dot:819-821), lint's n118 `calls` n7 (:847), entries `builds` (:989, :1018-1019, :1049) | none | PASS |
| K2 dataflow.py | PASS (0 failures naming cache, before and after) | none | PASS |
| K3 the probe type-checks | PASS (dataflow.md:3, 0 errors 0 warnings; D4 applied 29 Nov) | none | PASS, pending the reconcile probe run |
| L1 no language concept | PASS (leaks.py) | none | PASS |
| L2 no rule or linter concept | PASS (leaks.py); records are bytes | none | PASS |
| L3 every relation and word from a language | PASS: the crate names none | none | PASS |
| L4 benchmark packs only under tools/ and languages/ | PASS: no pack is read; IMPORTS none | none | PASS |

Fails before: A2, D1, D2, D5, F4, I1, I3, I4, J3 (9). Fails after: D1, D5 (decision 8); A2 open on decision 9 for the codecs.

## Needs other crates (for the reconcile pass)

1. If decision 8 goes (a): inbound/lint drops `ryo_lint::CachePort` (api.txt:158-161) and `outbound::cache::factory::cache`
   (:198) with its adapter, and `LintPorts.cache` becomes `Arc<dyn ryo_cache::CachePort>` (:186); edges/sdk and edges/cli compose
   `ryo_cache::outbound::cache::factory::{file, discard}` straight into it; `checks/dataflow_paths.py` (`sdk_cache`, the command
   line's `cache`, lines 329-330 and 637-640) follows; this crate's listing then moves the three calls from USE CASES to PORTS as
   `ryo_cache::outbound::cache::interface::CachePort` and drops `src/inbound/**`. outbound/corpus has the same shape
   (`CorpusUseCase` implemented by its outbound adapters) and needs the same ruling.
2. edges/sdk still names the pre-SURFACE port: api.txt:41 and :188 (`ryo_cache::CachePort`, `Box<dyn CachePort>`) and
   sheet.md:7, :11, :188 (`Ca = Box<dyn CachePort>`); inbound/lint sheet.md:337 says the cache sheet adds a forwarding impl for
   `Box<dyn CachePort>`, and lint api.txt:224 lists `ryo_cache::CachePort` among its imports. Since SURFACE the cache offers
   `CacheUseCase`, wrapped by lint's `factory::cache` and held as `Arc<dyn ryo_lint::CachePort>`.
3. benchmarks: moves.tsv:1166 moves `crates/ryo/benchmarks/retention/edit_matrix.py` path-only, still reading
   `.ryo_cache/findings.postcard`; it should read `.ryo_cache/findings.bin`, the file adapter's `FILE` (G1, aim 2).
4. outbound/corpus: its decision 3 says the content digest is made "only for a file whose stamp moved"; mechanisms.md M26 (KEEP)
   and this sheet's section 11 (FACT 29 Nov) say a keeping run hashes every listed file's bytes into its key, with no stamp
   shortcut (corrected here in api.txt:123, sheet 5e and brief DO NOT).
5. stub-compile.md:389's row for this crate reads 44 / 38 / 0 / 6; the listing has 50 lines (45 / 0 / 5). The reconcile stub run
   and probe confirm A4, A5, B4, I5 and K3 after this crate's section move.

## Owner questions (summary decisions 8 and 9; DECISIONS.md 14.8, 14.9)

- 14.8 Where the three calls are declared. SURFACE made them a use case that lint wraps in a second, identical port, which puts
  an inbound trait under this crate's outbound adapters (nu-hex 0.4.0 forbids it) and leaves a use-case part with no body, test
  or scenario. Pick: (a) the cache declares `CachePort` under PORTS, as scheduler does, and lint uses it directly: one trait in
  place of two, no forwarding adapter. Alternatives: (b) a `CacheUseCaseImpl<P>` hop over a crate-internal port (three copies of
  the trait); (c) a nu-hex exception.
- 14.9 Whether A2's "reachable" takes in the one builder and reader of a reachable type (`KeyWriter` for `KeptKey`,
  `RecordWriter`/`RecordReader` for `KeptRecord`). Pick: yes, keep them public; otherwise lint frames and hashes on its own and the
  frame is defined twice.
