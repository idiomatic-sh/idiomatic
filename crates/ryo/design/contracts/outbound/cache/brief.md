# Build outbound/cache

BEAD: ryo-fmx3.1.13.23.5.17            WORKTREE: /workspaces/ryo-build/cache
BRANCH: claude/ryo-tree-cache            PR BASE: claude/ryo-tree-store
CRATE: crates/ryo/crates/outbound/idiomatic-sh-ryo-cache  (library ryo_cache)

C = /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts. REV = the branch head under test. OUTDIR = its
   images,
built by /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/build.sh REV OUTDIR.

The cache keeps what one lint run learned (each file's findings, filed under keys) so the next run replays them instead
of checking unchanged files again. A nonempty keeping call reads once and attempts publication before returning.
It knows a record only as bytes under a key: no rule, file, finding, plan or table type crosses it. It declares one
port, `CachePort` (`read`, `keep`); inbound/lint's kept-run adapter `kept_run::factory::cached(C)` is the only caller of
`read` and `keep`, and the product composes `memory` or `file` into it; `discard` is the tests' null store (owner D4:
one path). An edge builds one store through a factory (`file`, `memory`, `discard`), handing it the measuring adapter
`I: Instruments` and, for `file`, the directory and the identity `running_build()` answers (build 139's read). The code
is the findings-only store of branch `claude/kept-cache-findings-only` (ba657e79b, SDK `lint/kept.rs`) behind main's
`lint_store` port; build 139's whole-session store is not carried.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.5.17 | this build (the BEAD line above) | open |
| ryo-fmx3.1.13.23.4.171.18 | the spec this build follows (spec.md section 0) | open |
| ryo-fmx3.1.13.23.4.15 | the crate's contract sheet (sheet.md) | open |

## 1. Inputs

| File | What it gives you |
|---|---|
| spec.md | what the crate is: contract, requirements, behaviour, decisions 1 to 15 |
| api.txt | the exact public interface (76 public lines: 13 USE CASES, 57 PORTS, 6 FACTORIES) your built crate must equal |
| moves.tsv | every file or range to move, from where, and how it changes (93 rows) |
| tests.tsv | every test that must pass (57 rows: 8 carried, 8 restated, 30 new, 11 dropped; 1 not run in this build) |
| sheet.md | the evidence: sections 5a-5e (port, snapshot, 5b' full-hit replay, keys and records, how it is built), 5u and 5t (files), 6 (proof), 7 (perf), 8 (benchmarks), 9 (checks), Profiling |
| ../../BUILD.md | the shared rules, the stubs (section 3 step 3), the lint settings, the PR stack |

Your dependencies are the generated stubs (BUILD.md section 3 step 3):

1. `git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > <scratch>/Cargo.lock`
2. `STUB_LOCK=<scratch>/Cargo.lock python3 $C/checks/stub-workspace.py $C <out>`
3. The crate is its own workspace root (empty `[workspace]`), Ryo dependencies as absolute paths into `<out>`, build
   139's lock beside it, resolved offline.

Ryo crates imported: `idiomatic-sh-ryo-measure` only (the `Instruments` trait). Outside crates (build 139's versions):
`blake3 =1.8.6`, `object =0.37.3` (`default-features = false, features = ["read", "std"]`), `thiserror =2.0.20`,
`tempfile =3.27.0`. Dev:
`divan =0.1.21`, `dhat =0.3.3`, `idiomatic-sh-ryo-measure` with `features = ["fixtures"]` (the
stubs carry it, ledger L61).

## 2. Success criteria

Use three passes per arm in the same quiet window. Timing must be at most median(build 139) x (1 + NF).
Store size must be at most median(build 139) + NF bytes. Expected improvements that do not show are owed.

| Criterion | Measure | Pass | Checked by | When |
|---|---|---|---|---|
| Compiles clean | `cargo check --all-targets --all-features` with `-D warnings` | exits 0, no warning | Builder | section 5 Builder checks |
| Public interface | `cargo public-api` against api.txt | `listing-diff.py ryo_cache` prints nothing (76 public lines) | Builder | section 5 Builder checks |
| Tests | tests.tsv, 57 rows | the 28 in-crate rows pass, none ignored; the 16 rows held by other crates and the listing check pass when they join; the Tastemaker row is not run in this build | Builder (stub-free), Integrator | section 5 |
| Checklist | REVIEW-CHECKLIST.md A1-N59 | every applicable line PASS (section 4) | Builder, Integrator | section 4 |
| Same findings | 12 workloads of short-check.sh; warm and one-edit outputs equal to the cold run | identical to build 139; window-warm.py's "equals cold" true on every run | Integrator, gate | per layer, gate |
| G1 instructions, this crate | Callgrind exclusive Ir of `ryo_cache` (gate-nocopy.md:13) | +0.2% or less against build 139 (below 1% of the total it is judged inside the total) on fastapi, dagster, hono, ripgrep, root | Integrator | section 5 |
| G1 instructions, program total | total Ir, gate-nocopy.md:13 | +0.2% or less on fastapi, dagster, hono, ripgrep, root | Integrator, gate | section 5 |
| G3 allocator calls | Callgrind malloc calls (gate-nocopy.md:15) | +0.5% or less on fastapi, dagster, hono, ripgrep, root | Integrator | section 5 |
| Bar cells: warm rerun, one edit, store size | window-warm.py, one worker, 8 benches: table below | timing <= b139 x (1 + NF); bytes <= b139 + NF bytes | Integrator, gate | section 5 |
| Landing-gate line | per-step points | none: the crate has no per-step point | - | - |
| Expected improvements | table below (gate-outcome.md:472, :476, :448-458) | each shows in its own cell; one that does not is OWED | Integrator, gate | section 5 |
| Tastemaker kept store | 2,482,937 B (gate-outcome.md) | gate-outcome.md's cell; no line of this page waives it (owner D4) | gate | gate |

Bar cells this crate answers for (gate-outcome.md:174-226; build 139 = nf139 median; NF = noise floor):

| Bench | Warm rerun b139 / NF | One edit b139 / NF | Store size b139 / NF |
|---|---|---|---|
| Django | 85.8 ms / 6.67% (:181) | 2,313.2 ms / 6.05% (:182) | 304,275,484 B / 21,172 B (:184) |
| pandas | 77.5 ms / 28.35% (:188) | 2,524.6 ms / 9.25% (:189) | 389,562,656 B / 257 B (:191) |
| fastapi | 33.9 ms / 21.43% (:195) | 835.8 ms / 1.77% (:196) | 58,810,561 B / 328 B (:198) |
| dagster | 225.2 ms / 8.98% (:174) | 5,384.0 ms / 5.16% (:175) | 576,177,274 B / 119,097 B (:177) |
| hono | 7.0 ms / 12.61% (:202) | 55.9 ms / 25.57% (:203) | 85,407 B / 0 B (:205) |
| vite | 14.0 ms / 5.67% (:209) | 70.2 ms / 8.94% (:210) | 298,822 B / 0 B (:212) |
| ripgrep | 4.9 ms / 10.20% (:216) | 58.7 ms / 25.49% (:217) | 35,989 B / 0 B (:219) |
| clap | 5.6 ms / 4.33% (:223) | 55.4 ms / 13.63% (:224) | 50,900 B / 0 B (:226) |

Expected improvements this crate carries (perf row 53, K at ba657e79b; gate-outcome.md:472, :448-458):

| Cell | Expected | Source |
|---|---|---|
| store Django / pandas / fastapi | 305 MB -> 2.6 MB / 390 MB -> 2.7 MB / 59 MB -> 0.84 MB | row 53, gate-outcome.md:472 |
| one edit Django / pandas / fastapi | 2,313.2 ms (nf139) -> 475 ms (K) / 389 ms / 301 ms | row 53 |
| warm fastapi / pandas | 23 ms / 51 ms (outcome cells: -32.1% and -34.2% against floors 21.43% and 28.35%) | gate-outcome.md:451 |
| warm Django | at build 139 within its floor (K 87 ms, +1.35% against 85.8 ms, NF 6.67%) | gate-outcome.md:452-456 |
| dagster warm / one edit / store | below build 139 (look-up before any preparation) / about 1.8 s (Django's ratio) / a few MB (findings only); not measured on K | gate-outcome.md:457 |
| hono, vite, ripgrep, clap one edit | below build 139 (K keeps no session); not measured | gate-outcome.md:457 |
| hono, vite, ripgrep, clap warm rerun | at build 139 within the floor (7.0 / 14.0 / 4.9 / 5.6 ms); K not measured on these cells (spec.md section 11) | gate-outcome.md |
| perf row 10: one key per distinct rule text; a one-call process makes no key (lint's `off()`) | the +600 M instructions of per-request hashing gone (Root go; the check after the move; benches not measured) | gate-outcome.md:476 |
| Best measured, not restored | 5e10c3cbd's store (0.69 MB Django) and one edit (154 ms): they replayed cross-file findings (decision 5) | sheet.md section 7 |

## 3. Steps

1. CREATE THE CRATE
   Cargo.toml (moves.tsv row 3):
   - `[package] name = "idiomatic-sh-ryo-cache"`, `[lib] name = "ryo_cache"`.
   - `[dependencies]` tempfile, blake3, object, thiserror, idiomatic-sh-ryo-measure.
   - `[dev-dependencies]` divan, dhat, idiomatic-sh-ryo-measure with `features = ["fixtures"]`
     (RecordingInstruments).
   - `[[bench]] name = "performance"`, `harness = false`. No `[features]` table.
   src tree:

   ```text
   idiomatic-sh-ryo-cache/
   ├── Cargo.toml   # the manifest
   ├── benches/   # benchmarks only; never built into the product
   │   ├── performance.rs   # the bench main (divan)
   │   └── performance/   # the bench workloads
   │       └── cache/   # the `cache` concept
   │           └── bench.rs   # the bench workload
   ├── tests/   # integration tests, each its own binary
   │   ├── allocations.rs   # the dhat allocation test
   │   └── points.rs   # every point entered and left
   └── src/   # the crate's code, laid out by concept
       ├── lib.rs   # the crate root and its flat re-exports
       ├── cases.rs   # the case-table harness, test-only
       ├── outbound.rs   # module file: `mod` lines
       ├── outbound/   # the outbound port and its adapters
       │   ├── cache.rs   # module file: `mod` lines
       │   └── cache/   # the `cache` concept
       │       ├── interface.rs   # CachePort + Box<C> forwarding impl
       │       ├── types.rs   # CacheLocation, CacheDirectory, BuildIdentity, CacheFailure, CachePoint + From<CachePoint> for PointName
       │       ├── errors.rs   # CacheError
       │       ├── factory.rs   # discard, file, memory, running_build
       │       ├── fixtures.rs   # module file: `mod` lines
       │       ├── fixtures/   # test fakes and the contract cases
       │       │   ├── contract.rs   # the case table every store runs
       │       │   ├── fake.rs   # the test fakes
       │       │   └── fake_test.rs   # the fakes' tests
       │       ├── adapters.rs   # module file: `mod` lines
       │       └── adapters/   # one directory per adapter
       │           ├── discard.rs   # module file: `mod` lines
       │           ├── discard/   # the `discard` concept
       │           │   ├── adapter.rs   # CacheDiscardAdapter
       │           │   └── adapter_test.rs   # the adapter's tests
       │           ├── memory.rs   # module file: `mod` lines
       │           ├── memory/   # the `memory` concept
       │           │   ├── adapter.rs   # CacheMemoryAdapter
       │           │   └── adapter_test.rs   # the adapter's tests
       │           ├── file.rs   # module file: `mod` lines
       │           └── file/   # the `file` concept
       │               ├── adapter.rs   # CacheFileAdapter
       │               ├── adapter_test.rs   # the adapter's tests
       │               ├── constants.rs   # FILE, MAGIC
       │               ├── schemas.rs   # the on-disk form
       │               └── schemas_test.rs   # the on-disk form's tests
       ├── domain.rs   # module file: `mod` lines
       └── domain/   # the domain concepts
           ├── records.rs   # module file: `mod` lines
           └── records/   # the `records` concept
               ├── interface.rs   # Records (pub(crate))
               ├── service.rs   # RecordsService
               ├── service_test.rs   # the service's tests
               ├── types.rs   # KeptKey, KeptRecord, KeptScope, ScopeLookup, RecordTruncated, KeyField, RecordBytes, RecordNumber, RecordTag
               ├── kept.rs   # module file: `mod` lines
               ├── kept/   # the `kept` concept
               │   ├── constants.rs   # SCOPES
               │   ├── value.rs   # Kept
               │   └── value_test.rs   # the value's tests
               ├── key_writer.rs   # module file: `mod` lines
               ├── key_writer/   # the `key_writer` concept
               │   ├── value.rs   # KeyWriter
               │   └── value_test.rs   # the value's tests
               ├── record_reader.rs   # module file: `mod` lines
               ├── record_reader/   # the `record_reader` concept
               │   ├── value.rs   # RecordReader
               │   └── value_test.rs   # the value's tests
               ├── record_writer.rs   # module file: `mod` lines
               └── record_writer/   # the `record_writer` concept
                   ├── value.rs   # RecordWriter
                   └── value_test.rs   # the value's tests
   ```

   `lib.rs`: `pub mod outbound; pub mod domain; #[cfg(test)] mod cases;` and the flat `pub use` of every PORTS type not
      under
   `outbound::cache::interface` (moves.tsv row 4). No `src/inbound/`.

2. MOVE THE CODE (moves.tsv, 93 rows)
   Counts: 1 path-only, 5 signature, 26 rewritten, 1 restored-main, 9 from-branch, 51 left-behind = 93.
   Revisions: main = f4ae3bd802, K = ba657e79b (branch claude/kept-cache-findings-only), tip = 2a207464c (build 139).
   K path = crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs. Main path =
      crates/ryo/crates/core/src/outbound/lint_store.

   | Destination concept | Source -> destination | Kind | What changes |
   |---|---|---|---|
   | crate root | - -> Cargo.toml, src/lib.rs | rewritten (2) | as item 1 |
   | crate root | tip core/src/cases.rs -> src/cases.rs | path-only | the case harness, copied per crate, `#[cfg(test)]` |
   | outbound/cache port | main lint_store/interface.rs:26-39,95-106 -> cache/interface.rs | rewritten | `CachePort: Send + Sync { read, keep }`; `read` answers a `Kept` value; `keeps` is not built (spec.md section 9) |
   | outbound/cache port | - -> cache/interface.rs | rewritten | new `impl<C: CachePort + ?Sized> CachePort for Box<C>` forwarding both calls |
   | outbound/cache modules | main lint_store.rs -> src/outbound/cache.rs; - -> src/outbound.rs | rewritten (2) | `pub mod interface; pub mod types; pub mod errors; pub mod factory; pub(crate) mod adapters; #[cfg(test)] mod fixtures;` |
   | outbound/cache types | main lint_store/types.rs -> cache/types.rs | signature | `Store` renamed `CacheLocation`; CacheDirectory(PathBuf), build: Result<BuildIdentity, CacheError>; adds `CacheFailure`, `CachePoint`; `CacheKeeping` is not built (F4) |
   | outbound/cache errors | main lint_store/errors.rs -> cache/errors.rs | signature | `LintStoreError` -> `CacheError { Unreadable, Unwritable, Unidentified }` with `CacheDirectory`, `CacheFailure`; `NothingRead` goes |
   | outbound/cache factory | main lint_store/factory.rs -> cache/factory.rs | signature | `postcard(Store)` -> `file(CacheLocation, I)`; `memory(I)`, `discard(I)`; each returns `impl CachePort` |
   | outbound/cache factory | tip executor replay/stored.rs:446-454 -> cache/factory.rs | rewritten | `running_build() -> Result<BuildIdentity, CacheError>`: the build id through `object`, else blake3 of the executable, as hex text; a failed read answers `CacheError::Unidentified` (ledger L57, L79) |
   | adapters | main adapters.rs -> cache/adapters.rs | rewritten | three `pub(super) mod` lines: discard, file, memory |
   | adapters/discard | main adapters/discard.rs, discard/adapter.rs, discard/adapter_test.rs -> same names | signature, rewritten (2) | `CacheDiscardAdapter<I>` stores instruments: I through new; `read` -> empty `Kept`, `keep` -> Ok without writing; test runs the contract |
   | adapters/memory | main adapters/memory.rs, memory/adapter.rs, memory/adapter_test.rs -> same names | signature, rewritten (2) | `CacheMemoryAdapter<I>` takes instruments: I through new, holding `Arc<Mutex<Kept>>`: read clones, keep merges changed scopes under the instance lock then trims |
   | adapters/file | - -> cache/adapters/file.rs | rewritten | `pub(crate) mod adapter; mod constants; mod schemas;` + the two test modules |
   | adapters/file | K:640-728 -> file/adapter.rs | from-branch | CacheFileAdapter<I> takes location and instruments through new. Read retains identity/open failures. Lock the native directory, merge changed scopes into latest valid scopes, trim, compare complete bytes, sync unique temp, persist and sync directory. A failure before replacement leaves the previous file intact. If directory sync fails after replacement, the complete new file is visible and its crash durability is unknown. Both errors return Unwritable. Lint emits `publish completed session: {e}` and returns the computed answers. |
   | adapters/file | K:25-29 -> file/constants.rs | from-branch | `FILE` ("findings.bin"), `MAGIC` (b"ryo-kept") |
   | adapters/file | K:640-728 -> file/schemas.rs | from-branch | the on-disk form as moves.tsv states it: checksum (blake3, 32 bytes), magic, build (length-prefixed text), scope count, then per scope (least recent first) key, `whole`, file count and per file key and record; this crate's form, not K's bytes |
   | domain/records modules | - -> src/domain.rs, records.rs, kept.rs, key_writer.rs, record_reader.rs, record_writer.rs | rewritten (6) | module files holding only `mod` lines |
   | domain/records interface | - -> records/interface.rs | rewritten | new `pub(crate) trait Records { read, write }` |
   | domain/records service | K:640-728 -> records/service.rs | from-branch | `RecordsService` (stateless): the scope encoding K's load and publish do inline, called by the file adapter's schemas |
   | domain/records types | K:43,47-69 -> records/types.rs | from-branch | `KeptKey(pub [u8; 16])`, `KeptRecord`, `KeptScope { whole, files }`, `ScopeLookup`, `RecordTruncated`, `KeyField`, `RecordBytes`, `RecordNumber`, `RecordTag` |
   | domain/records kept | K:65-69,179-186,376-381 -> kept/value.rs | from-branch | `Kept` (Clone, Debug, Default, PartialEq, Eq): `find -> ScopeLookup` (no Option), `put` (evicts nothing), crate-visible `recent` (the last `SCOPES`) |
   | domain/records kept | - -> kept/constants.rs | rewritten | `pub(crate) const SCOPES: ScopeLimit = ScopeLimit(8)` with crate-visible inner usize (K's `SCOPES`) |
   | domain/records key_writer | K:374,422-425 -> key_writer/value.rs | from-branch | `KeyWriter`: `new`, `field(KeyField)` (length then bytes), `key -> KeptKey` (first 16 bytes); `#[inline]` |
   | domain/records record_reader | K:525-542 -> record_reader/value.rs | from-branch | `RecordReader`: `tag` (one byte), `number` (8 bytes, little-endian), `bytes` (a number, then the bytes) -> `Result<_, RecordTruncated>`; `#[inline]` |
   | domain/records record_writer | K:479-488 -> record_writer/value.rs | from-branch | `RecordWriter` (Default): `new`, `tag` (one byte), `number` (8 bytes, little-endian), `bytes`, `record`; `#[inline]` |
   | fixtures | main fixtures.rs, fixtures/{contract,fake,fake_test}.rs -> cache/fixtures/ same names | rewritten (4) | `#[cfg(test)]`; crate-visible contract/check and fake, retaining and discard cases, separate file fixture; a recording fake |
   | bench | main core/benches/performance/lint_store/bench.rs -> benches/performance/cache/bench.rs | restored-main | over `file`, `memory`, `discard` (was postcard): read and keep of N scopes and M records, and an unchanged keep |
   | bench | - -> benches/performance.rs | rewritten | the divan main with the cache module |

   LEFT BEHIND (51 rows; each stays out of this crate):

   | Source | Why |
   |---|---|
   | main lint_store/interface.rs:1-25,40-94 (`ReadStore`, `OldRowBatch`) | old engine's kept tables and words; no table or word is kept (decisions 14.1, 14.4) |
   | main adapters/discard/types.rs, memory/types.rs, memory/constants.rs | second trait objects and old-table holders; `read` answers a value |
   | main adapters/postcard.rs and adapters/postcard/** (2 rows) | the postcard tables; replaced by K's one-file form |
   | main fixtures/handed.rs, fixtures/tables.rs | no word, no table kept |
   | main values/src/domain/stores.rs | the 24 data types of main's port; their fate is the values split |
   | K:489-524,544-567,568-639 | what a record says (text, slot, answer codecs) is inbound/lint's |
   | K:70-94,95-327,328-403,404-421 | Plan, execute, remember, replay, plan, dependencies_current, file_of: inbound/lint's; 5b' replay is lint's |
   | K:428-462 (`tree`, `normalized`) | the tree walk into the scope key is dropped |
   | K:463-478 (`build_identity`) | not carried: the identity is build 139's read, `running_build` (decision 14.2) |
   | K:32-41 (`files_evaluated`) | stays with the SDK's hooks |
   | K:729-762 (dependency test) | lint's |
   | tip executor replay/stored.rs (but :446-454), stored/request_answers.rs:1-28,61-653, stored/shards.rs | the whole-session store, dropped (decision 14.1); `Stamp` is corpus's |
   | tip sdk lint/session/call_cache.rs:1-12,115-160,216-338 | its key digests become `KeyWriter`; the whole-call memo is lint's (dropped) |
   | tip values domain/observations.rs and observations/** (9 rows) | persisted frontier readiness: findings only are kept |
   | tip values domain/records.rs, records/service.rs, records/types.rs, stored_findings.rs, stored_findings/types.rs, stores.rs, stores/service.rs, stores/service_test.rs, stores/types.rs (9 rows) | what a run kept, old form; this crate builds from main's and K's |
   | tip values domain/stored_facts/types.rs, 14 ranges (10-12 .. 98-100) | the whole-session store's kept-fact words; `ReadFailure` is lint's, `LanguageNumber` programs' |

3. MATCH THE PUBLIC INTERFACE (api.txt, 76 public lines: 13 USE CASES, 57 PORTS, 6 FACTORIES)
   - USE CASES (13): no use-case trait. `CachePoint` and its 6 variants (`Read`, `ReadIo`, `ReadDecode`, `Keep`,
     `KeepEncode`, `KeepIo`), 5 derive impls, `From<CachePoint> for ryo_measure::instruments::types::PointName`.
   - PORTS (57): `ryo_cache::outbound::cache::interface::CachePort: Send + Sync` with `read`, `keep`; the `Box<C>` impl;
     `Kept` (`find`, `put`); `KeptKey` and its 8 impl lines (Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord);
     `KeptRecord`; `KeptScope`; `ScopeLookup` (`Found`, `Missing`); `KeyWriter` (`new`, `field`, `key`); `RecordReader`
     (`new`, `tag`, `number`, `bytes`); `RecordTruncated`; `RecordWriter` (`new`, `tag`, `number`, `bytes`, `record`);
     `KeyField`,
     `RecordBytes`, `RecordNumber`, `RecordTag`; their From and AsRef impls; `CacheError` (`Unreadable`, `Unwritable`,
     `Unidentified`) with its `Display` and
     `Error` impls (open/identity errors display their underlying reason); `CacheFailure`; `CacheDirectory`.
   - FACTORIES (6): `factory::discard<I>(I)`, `factory::file<I>(CacheLocation, I)`, `factory::memory<I>(I)`, each
     `-> impl CachePort`; `factory::running_build() -> Result<BuildIdentity, CacheError>`; `BuildIdentity`;
     `CacheLocation { directory: CacheDirectory, build: Result<BuildIdentity, CacheError> }`.
   - Derives: write `[derives: ..]` from api.txt as `#[derive(..)]`; derive impls are not listing lines except where
      listed.
   - NOT public: `CachePort::keeps`, `CacheKeeping` and its variants, `CachePoint::Keeps` (removed, F4); the adapters
     (`pub(crate)`); `Records`, `RecordsService`; every fixture (`#[cfg(test)]`); the old factories without the kit. No
     public line returns or holds an `Option`.

4. WIRE ITS DEPENDENCIES
   a) Constructors:

   | Constructor / factory | What it is handed | Who calls it |
   |---|---|---|
   | `factory::file<I: Instruments>(CacheLocation, I)` | the directory and `running_build()`'s identity; the measuring adapter | edges/sdk `ryo::linter::cache::at(path)`, as `cached(file(..))` (build 139's `Cache::At(dir)`: Tastemaker's check, metered warm/edit use at_with(path, kit.clone())) |
   | `factory::memory<I: Instruments>(I)` | the measuring adapter | edges/sdk `ryo::linter::cache::memory()`, as `cached(memory(..))` (a reusable linter); tests |
   | `factory::discard<I: Instruments>(I)` | the measuring adapter | tests only (the null `CachePort`); a one-call process composes lint's `off()` |
   | `factory::running_build()` | nothing | edges/sdk `cache::at`, once per `at`, which retains the Result for read |

   `I` is generic, never `dyn`. inbound/lint's `kept_run::factory::cached(C)` is the only caller of `read` and `keep`
   for cacheable batches. One lookup opens a call, scope runs once per request, port.keep consumes the call.
   Off performs zero underlying I/O; empty skips lookup; failed open refuses each request and never publishes.
   b) Never built or reached for inside the crate: the build identity (the file adapter is handed it; only
      `running_build` reads the executable, when the edge calls it); a clock, allocator
      counter
      or tracing span; a measuring adapter; a store, scheduler or another crate's service; a global or static (the
         memory
      adapter's state lives in its own `Arc<Mutex<Kept>>`); a walk of the tree.
   c) No config flags. No cargo feature (the test-only `fixtures` is on measure's dev-dependency, not this crate), no
      environment read, no mode or boolean argument, no `cfg` switch beyond `#[cfg(test)]`. Flags build 139 had here:

   | Build 139, main or K flag | What replaces it |
   |---|---|
   | F4 (main): `CachePort::keeps` / `StoreKeeping` (lint asked and branched) | removed; lint is handed a kept-run adapter (`kept_run::factory::off()` makes no key and reads nothing, `cached(C)` wraps this crate's port) and asks it on each nonempty batch |
   | F5 (build 139): the SDK's `Cache { None, At(PathBuf) }` enum | the SDK's `cache::off()`, `cache::memory()`, `cache::at(path)` (edges/sdk) |
   | K: `Cache::Session` under `bench-hooks` (the whole-session store) | dropped (decision 14.1): one store |
   | F1 (K): `bench-hooks` counter `files_evaluated` | stays with the SDK's hooks (session-report adapter), not here |

   Swappable part taken instead: the store itself (file, memory, discard), picked by the edge.
   Default compositions pass `InstrumentsOff`.

5. WRITE THE TESTS (tests.tsv, 57 rows: 8 carried, 8 restated, 30 new, 11 dropped)
   In this crate: 28 rows. Held by other crates' work orders (must pass before this crate is done): 16, plus the listing
   check. Not run in this build: 1 (Tastemaker). Dropped: 11.

   | Group | Tests (file) |
   |---|---|
   | Contract cases, direct and boxed | All: fresh empty. Retaining file, memory and fake: round-trip, merge, eviction. Discard: empty after keep. File fixture with tempdir: open/identity refusal, damage and repair, inode, atomicity with overlapping instances and readers. |
   | Adapters | restated `succeeds` (discard/adapter_test.rs), `succeeds` (memory/adapter_test.rs), `succeeds` (fixtures/fake_test.rs); new `succeeds` (with `running_build_names_this_binary_alike_twice`), `refuses` (file/adapter_test.rs), `succeeds` (file/schemas_test.rs: the stated on-disk form round-trips) |
   | Records and values | new `succeeds` (records/service_test.rs), `two_field_lists_split_at_a_boundary_give_two_keys`, `a_record_reads_back_field_by_field`, `a_record_is_its_fields_in_order`, `find_and_put_keep_the_most_recent_order`; restated `succeeds` (key_writer/value_test.rs, from values hosted/service_test.rs) |
   | Allocation (N22) | new `a_read_and_a_keep_allocate_by_scope_not_by_finding_field` (tests/allocations.rs, `dhat::Alloc`, N and 4N records) |
   | Points (N42) | new `cache_enters_every_point` (tests/points.rs, `RecordingInstruments::new()`) |
   | Bench | restated `cache workload (divan: file, memory, discard read and keep)` (benches/performance/cache/bench.rs) |
   | Held by edges/sdk (`tests/lint_cache.rs`, 11: the tip's 7 and K's 4, on edges/sdk's tests.tsv by ledger L43) | `cold_warm_and_edited_runs_answer_as_a_cold_run_over_the_same_files`, `a_lint_leaves_what_the_cache_keeps_on_disk_before_it_returns`, `a_file_that_cannot_be_read_is_unread_cold_and_warm_over_a_kept_cache`, `a_deleted_file_has_no_finding_in_the_next_run`, `a_refused_run_leaves_the_store_as_it_was`, `a_damaged_store_answers_as_if_there_were_none`, `a_rule_that_needs_accepted_syntax_answers_alike_cold_and_warm`, `the_store_holds_the_findings_and_no_session`, `a_finding_that_depends_on_another_files_content_is_never_replayed`, `a_request_of_both_kinds_answers_as_a_cold_lint_after_an_edit`, `an_unchanged_rerun_evaluates_no_file_and_one_edit_evaluates_one` |
   | Held by inbound/lint (use_case_test.rs, 3, on inbound/lint's tests.tsv by ledger L43) | `an_unchanged_rerun_replays_the_cross_file_rules_and_any_edit_reruns_them_all`, `a_record_is_current_only_while_the_files_the_project_read_observed_are_as_they_were`, `a_lint_call_reads_once_and_keeps_once` (a counting `CachePort` fake) |
   | Held by edges/cli (tests/replay/filesystem.rs, 2) | `public_sdk_cache_tracks_given_source_edits_deletion_and_filters`, `a_kept_walk_finds_what_a_whole_walk_finds_after_each_edit` |
   | Not run in this build (1) | `the_lint_store_holds_every_file_read_and_one_edit_keeps_the_rest` (Tastemaker cli check/command_test.rs; ledger L43: Tastemaker measures the old SDK until it moves) |
   | Listing check (1) | `listing: only bytes under keys` (listing-diff.py at every gate) |
   | Dropped with the whole-session store (11; decisions 14.1, 14.4, 7) | `mapped_replay_copies_untouched_rows_into_a_changed_file_record`, `contextual_proofs_recheck_absence_and_reject_unknown_entries`, `answers_replay_after_publish_with_each_requests_inputs`, `interleaved_requests_keep_their_own_effective_inputs`, `prior_leaf_proves_only_one_physical_change_in_the_same_scope`, `both_timestamps_must_precede_the_snapshot_tick`, observations `succeeds`, `refuses`, validated_frontiers `succeeds`, `refuses`, stores `succeeds` |

6. PROFILE
   TAKES INSTRUMENTS: `factory::discard`, `factory::file`, `factory::memory`, each `I:
      ryo_measure::instruments::interface::Instruments`
      (generic, never dyn); the edge hands a clone of its adapter (`ryo_measure::InstrumentsOff` in the product and gate
         images)
   POINTS: `cache.read` (`Read`); `cache.read.io` (`ReadIo`); `cache.read.decode` (`ReadDecode`); `cache.keep` (`Keep`);
      `cache.keep.encode` (`KeepEncode`); `cache.keep.io` (`KeepIo`). No `cache.keeps` point (`keeps` removed, F4).
   OUTCOMES: each counted at its point through `Instruments::outcome`, each `OutcomeName` a constant in types.rs:
      `cache.read` found / empty / unreadable; `cache.keep` written / unchanged / unwritable
   NOT MEASURED AT A POINT: per element, measured out of process by crate:
      `Kept::find` (a scope looked up): none: per-element
      `Kept::put`: none: per-element
      `KeyWriter::field` / `key` (blake3 over key fields): none: per-element
      `RecordWriter` and `RecordReader` methods `tag`, `number` and `bytes`: none: per-element
   SWAPPABLE PARTS: the store itself (file, memory, discard): the edge picks a factory and lint's `cached(C)` holds it
      the record format (`Records`, crate-internal) stays private: every call on it is per row or element (`read` per
      record, `write` per scope; K kept.rs:640-683, :684-728)
   OWNS: P5 `warm_cpu warm_wall edit_cpu edit_wall` (window-warm.py; Asymptote `warm-cpu-s`, `edited-cpu-s`); P31 the
      `store`
      cell (gate-window.py; Asymptote `store-bytes`, `store-files` seeded); each unchanged from build 139
   BENCH: benches/performance.rs (divan, harness = false) through the public factories with `InstrumentsOff::new()` and
      the
      fixtures: `cache/read`, `cache/keep`, `cache/keep_unchanged`, each over `file`, `memory`, `discard`, each at N and
         4N
      scopes printing ns-per-element, ns-per-element-4n, growth-percent
   LANDING GATE: none (no per-step point)
   MAY IMPORT: measure (idiomatic-sh-ryo-measure); dev: idiomatic-sh-ryo-measure with features ["fixtures"]
      (RecordingInstruments), dhat
   DONE WHEN: I11, I12, I13

7. HOLD THE PERFORMANCE

   | Perf gain it carries | Where it lives in this crate | What in the interface it depends on |
   |---|---|---|
   | row 2: the store holds findings only (no plan, table or frontier block crosses) | `KeptRecord` bytes; `file/schemas.rs` | no public signature names a rule, file, finding, plan or table type |
   | row 10: one key per distinct rule text; a one-call process makes no key | `KeyWriter` (`#[inline]`); lint's `off()` | `KeyWriter::field(KeyField)`, `key()` |
   | row 14: read once, look-ups before any program is prepared; unchanged keep writes nothing; full scope hit replays the cross-file rules | `CacheFileAdapter::read`/`keep` (complete-byte comparison); `KeptScope.whole` | `CachePort::read`, `keep(&Kept)`, `Kept::find -> ScopeLookup`, `KeptScope.whole` |
   | row 53: K, the findings-only kept store, behind the port | the whole crate | the port and the record codecs |
   | row 48: compiled program cached | nothing here: programs are never kept between runs | - |

   Mechanisms not to change (mechanisms.md): M26 (findings only, KEEP), M28 (unchanged rerun replays every rule's last
   answers, the cross-file ones too, RELOCATE), M29 (build identity made once: the edge calls `running_build`,
   RELOCATE), M30 (no hash in a corpus read: only a keeping run's `KeyWriter` hashes every listed file's bytes, as K).
   How each Success perf criterion is measured (all Integrator):

   | Criterion | Command (section 5) | Workload |
   |---|---|---|
   | bar cells warm / one edit / store | window-warm.py cache-gate-new $OUTDIR, three repetitions, compare both arms from the same gate window | django pandas fastapi dagster hono vite ripgrep clap check |
   | G1 | price-line-run.py then price-root-split.py with `PRICE_BY_CRATE=1` | fastapi, dagster, hono, ripgrep, root |
   | G3 | price-malloc-calls.py cache-gate | fastapi, dagster, hono, ripgrep, root |
   | growth | cargo bench ... --sample-count 3 | the crate's bench at N and 4N |

   The benchmarks that prove it:

   | Benchmark | What it proves for this crate | Command | Pass | Builder or Integrator |
   |---|---|---|---|---|
   | `benches/performance.rs` (divan) | read, keep, unchanged keep over each store, linear growth; Asymptote `performance/cache` lock | `cargo bench -p idiomatic-sh-ryo-cache --bench performance --no-run`; then `-- --sample-count 3` | builds; prints ns-per-element, ns-per-element-4n, growth-percent per bench | Builder compiles (BUILDER `cargo check --all-targets`), Integrator runs |
   | lint images `vec`, `vec_ts`, `vec_rust` with `--retain-findings` (window-warm.py) | warm, one-edit and store cells against build 139 on 8 benches; outputs equal the cold run | `bash /workspaces/ryo-poc-evidence/next/build/codex/lane.sh timing python3 /workspaces/ryo-poc-evidence/next/build/tm-int/scripts/window-warm.py cache-gate-new $OUTDIR django pandas fastapi dagster hono vite ripgrep clap check` | same-window timing and additive store bounds in section 2; expected improvements shown | Integrator, gate |
   | the gate window (warm, one edit and store size are part of every arm-pass) | the same cells judged at the gate | `bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate<rev> b139=$R new=<images>@<rev>"`, then `python3 -IB $E/build/tm-int/scripts/gate-compare.py gate<rev>` (gate-outcome.md:71-78) | exit 0: no cell FAILs | gate |
   | retention matrix `crates/ryo/benchmarks/retention/edit_matrix.py` | one-edit reruns over the file the `file` adapter writes (`.ryo_cache/findings.bin`, benchmarks' moves row) | run by the gate (benchmarks/sheet.md:112) | equals ordinary evaluation after each edit | gate |
   | 12-workload findings (short-check.sh) | replayed findings equal build 139's | `bash /workspaces/ryo-poc-evidence/next/build/ports/short-check.sh $REV --images $OUTDIR` | exits 0, every step PASS | Integrator per layer, gate |
   | price-line instructions by crate | G1 for `ryo_cache` and the total | `PRICE_BY_CRATE=1 MECH_PROJECT=fastapi python3 .../price-root-split.py cache-gate` (section 5) | CRATE ryo_cache within +0.2% or below floor | Integrator |
   | price-malloc-calls | G3 | section 5 | MALLOC delta +0.5% or less | Integrator |
   | allocation test | linear bound over setup at N and 4N; zero additional blocks per decoded field | `cargo test -p idiomatic-sh-ryo-cache --test allocations` | passes | Integrator |
   | Tastemaker `store_matrix.py`, `tm --tm-batch-retained` | no gate; meaning changes (no carried rows kept) | - | - | not run in this build |
   | Ruff, Oxlint, Clippy parity suites | reach this crate only through the store benchmarks' pages name (owner D4) | - | - | - |

8. TASTEMAKER

   | Entry | What it holds |
   |---|---|
   | `crate-cache` (tm-entries.md outbound/cache) | package idiomatic-sh-ryo-cache, library ryo_cache, at crates/outbound/idiomatic-sh-ryo-cache |
   | `nu-hex-cache` | nu-hex 0.4.0 layers inside the crate |
   | `internal-package-allowlist` | the crate's Cargo.toml: `allowed-packages = ["idiomatic-sh-ryo-measure"]` |
   | `one-cache-one-engine`, `digest-not-stamp-alone` | shared rules as they are; the SDK spec's `ryo::linter::Cache` re-export unchanged |
   | `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `factory-calls`, `static-domain-interfaces`, `test-only-features`, `no-cell-copies` | shared profiling and pattern rules that reach it |

## 4. Checklist

"outputs" = `python3 $C/checks/profiling.py outputs /tmp/ryo_cache-profile --crate ryo_cache` prints nothing for the
   line's
measure (Integrator). Lines marked n/a: profiling.md section 3 gives `n` for cache.

| # | Check | How you verify it for this crate | Who |
|---|---|---|---|
| A1 | api.txt has USE CASES, PORTS, FACTORIES, NO LONGER PUBLIC | api.txt sections; `listing-diff.py` | Builder |
| A2 | use cases are traits named like their directory; nothing else public but reachable types | no use case (pick 5); `CachePoint` is the point type; key and record codecs reachable (pick 3) | Builder |
| A3 | each port declared by the crate that uses it | `CachePort` declared here, called only by lint's `cached(C)` (decision 8) | Builder |
| A4 | everything an implementer needs is public | adapters and fixtures build against the public port | Builder |
| A5 | everything else private, reasons listed | adapters `pub(crate)`, `Records` `pub(crate)`, fixtures `#[cfg(test)]` | Builder |
| A6 | one factory per adapter, only edges call them | `factory::{discard, file, memory}`; Tastemaker `factory-calls` | Integrator |
| A7 | public API equals api.txt line for line | `cargo public-api ... -sss` + `listing-diff.py ryo_cache` prints nothing | Builder |
| B1 | no public `Option` | `python3 $C/checks/check-plain.py` prints nothing for cache; `Kept::find -> ScopeLookup` | Builder |
| B2 | no bare primitives in public signatures | check-plain.py; `KeyField`, `RecordBytes`, `RecordNumber`, `RecordTag`, `CacheFailure` | Builder |
| B3 | one definition per concept | `python3 $C/checks/check-types.py` | Builder |
| B4 | every enum lists variants, every struct fields | the crate compiles against api.txt | Builder |
| B5 | no layout word in a signature | no table, column, row or plan type on the listing | Builder |
| C1 | long-lived dependencies through `new` | location and adapter through the factories, once | Builder |
| C2 | no store type in a method | `python3 $C/checks/check-di.py` prints nothing | Builder |
| C3 | methods take only what they act on | `read()`, `keep(&Kept)` | Builder |
| C4 | injected types generic; env trait past three deps | `I` generic; at most two collaborators | Builder |
| C5 | `dyn` only once per call or file | `cached(C)` is generic over the store; lint's `Arc<dyn KeptRunPort>` per nonempty keeping batch | Builder |
| C6 | only edges name concrete implementations | factories return `impl CachePort` | Integrator (`tm check`) |
| C7 | a fixture implements each port in a few lines; a fake drives a test | `fixtures/fake.rs` runs the case table; lint's counting fake | Builder |
| D1 | spec matches namespace | `nu-hex` for outbound (`nu-hex-cache`) | Integrator (`tm check`) |
| D2 | every file a concept dir plus primitive name | `python3 $C/checks/check-files.py $C` prints nothing; the tree of item 1 | Builder |
| D3 | behaviour one trait in interface.rs, impl in service.rs, no I/O in domain | `records/interface.rs` + `service.rs`; I/O only in `adapters/file` | Builder |
| D4 | no file over the length rule, no catch-all names | file sizes; names in item 1 | Integrator (`tm check`) |
| D5 | imports only what directions allow | `python3 $C/checks/check-graph.py`; Cargo.toml has measure alone | Builder |
| E1 | no open tm-entries.md section 5.15 row | tm-entries.md section 5.15 cache row reads present | Builder |
| E2 | `crate-cache` and spec entry exist at the new path | step 8 entries; `tm check crates/ryo` | Integrator |
| E3 | rules hard-coding old paths have new versions | none: new crate | Builder |
| E4 | new rules relied on are drafted | tm-entries.md `service-takes-instruments`, `instruments-composed-at-edge`, `no-local-timing`, `test-only-features`, `static-domain-interfaces` | Builder |
| F1 | every live gain names a listing item | step 7 table | Builder |
| F2 | hot data stays in the store | touches no cell | Builder |
| F3 | allocation tests where hot data is touched | `a_read_and_a_keep_allocate_by_scope_not_by_finding_field` | Integrator |
| F4 | PERF names cells, bar rule, G1, improvements | Success tables of this page | Builder |
| G1 | benchmarks reaching the crate still build | `cargo bench -p idiomatic-sh-ryo-cache --bench performance --no-run`; lint images unchanged (benchmarks/sheet.md:383) | Integrator |
| G2 | stderr keys and events the gate reads still produced | the gate reads only the store's size (`.ryo_cache/findings.bin`) | Integrator |
| H1 | "Owns" is one thing | "what a run keeps for the next run" | Builder |
| H2 | each lever changeable inside this crate | L37 ONE-CRATE (levers.md) | Builder |
| I1 | no open choice; DONE WHEN lines are commands | `python3 $C/checks/check-workorders.py $C` prints nothing for cache | Builder |
| I2 | moves.tsv covers every file | `python3 $C/checks/coverage.py` 0 failures | Builder |
| I3 | tests.tsv carries every old test or says why | step 5 | Builder |
| I4 | DONE WHEN commands run as written, results stated | section 5 | Builder |
| I5 | contracts compile together | stub workspace `cargo check` 0 errors 0 warnings | Builder |
| J1 | quoted signatures match the code | `python3 $C/checks/check-quotes.py` | Builder |
| J2 | no trait without a fate | `python3 $C/checks/check-ledger.py` | Builder |
| J3 | spec matches listing | spec.md section 5 against api.txt | Builder |
| K1 | dataflow.dot nodes match listing | port, three factories, lint's calls in dataflow.dot | Builder |
| K2 | dataflow.py passes | `python3 $C/checks/dataflow.py` 0 failures | Builder |
| K3 | composition probe type-checks | `cargo check -p idiomatic-sh-ryo-probe` in the stub workspace with `-D warnings` | Builder |
| L1 | no language concept | `python3 $C/checks/leaks.py` 0 leaks | Builder |
| L2 | no linter or benchmark rule concept | leaks.py | Builder |
| L3 | engine names no hard-coded relation or word | the listing names none | Builder |
| L4 | no Ryo crate reads benchmark packs | leaks.py, check-graph.py | Builder |
| M1 | a semantic family can be added without changing the contract | records are bytes under keys | Builder |
| M2 | no relation assumed filled by the parser | none named | Builder |
| M3 | repository-wide answers reach rules | `KeptScope.whole` keeps scope-wide answers | Builder |
| M4 | a whole-program phase could be added first | read once per call, before any phase | Builder |
| M5 | nothing semantic folded or dropped | records opaque | Builder |
| N1 | wall time P1 | outputs `P1-wall` | Integrator |
| N2 | CPU time P2 | outputs `P2-cpu` | Integrator |
| N3 | phase clocks P3 | n/a: cache produces no phase clock | - |
| N4 | start-up P4 | n/a: cache owns no start-up | - |
| N5 | warm and one edit P5 | window-warm.py cells (section 5) | Integrator |
| N6 | CPU samples P6 | outputs `P6-samples` | Integrator |
| N7 | off-CPU P7 | outputs: `off_cpu_ns` per point | Integrator |
| N8 | call time P8 | outputs: clock row per point | Integrator |
| N9 | latency P9 | outputs: p50/p90/p99/max per point | Integrator |
| N10 | thread utilisation P11 | n/a: runs no workers | - |
| N11 | start-up by crate P12 | n/a: no start-up work | - |
| N12 | instructions P13, G1, `PRICE_BY_CRATE=1` command | price-root-split.py line of section 5 | Integrator |
| N13 | inclusive instructions P14 | outputs `P14-inclusive` | Integrator |
| N14 | cache misses P15 | outputs `P15-cache-misses` | Integrator |
| N15 | branch misses P16 | outputs `P16-branch-misses` | Integrator |
| N16 | hardware counters P17 | outputs (cycles/IPC, or `unsupported`) | Integrator |
| N17 | peak RSS P18 | outputs `P18-peak-rss` | Integrator |
| N18 | peak heap P19 | outputs `P19-peak-heap` | Integrator |
| N19 | heap at peak P20 | outputs `P20-heap-at-peak` | Integrator |
| N20 | allocator calls P21, G3 | outputs `P21-alloc-calls`; price-malloc-calls.py (section 5) | Integrator |
| N21 | allocated bytes P22 | outputs `P22-alloc-bytes` | Integrator |
| N22 | A(4N) <= A(0) + 4 × (A(N) − A(0)); zero extra per decoded field | tests.tsv `a_read_and_a_keep_allocate_by_scope_not_by_finding_field` (N and 4N) | Integrator |
| N23 | cell crossings P24 | n/a: touches no cell | - |
| N24 | retained bytes P25 | n/a: execute's | - |
| N25 | page faults P26 | outputs | Integrator |
| N26 | context switches P27 | outputs | Integrator |
| N27 | CPU migrations P28 | outputs | Integrator |
| N28 | syscalls by crate P29 | outputs `P29-syscalls` (outbound: I/O expected) | Integrator |
| N29 | file bytes P30 | outputs `P30-io-bytes` | Integrator |
| N30 | kept-store size P31 | the `store` cells (window-warm.py); Asymptote `store-bytes`, `store-files` | Integrator |
| N31 | session counters P32 | n/a: feeds none | - |
| N32 | node counters P33 | n/a: counts no node runs | - |
| N33 | rows in and out P34 | n/a: makes no rows | - |
| N34 | outcomes P35 | OUTCOMES line of step 6; outputs counts rows | Integrator |
| N35 | growth P36 | bench prints the three growth measures at N and 4N | Integrator |
| N36 | micro-bench P37 covers every port method | `cache/read`, `cache/keep`, `cache/keep_unchanged` over each factory | Builder (compiles), Integrator |
| N37 | per-rule compile times P38 | n/a: compiles no rules | - |
| N38 | binary size by crate P39 | outputs `P39-binary-bytes` | Integrator |
| N39 | compile time by crate P40 | outputs `P40-compile-s` | Integrator |
| N40 | tool: clock | outputs: clock row per point; none with `InstrumentsOff` | Integrator |
| N41 | tool: allocations | outputs: allocations row per point | Integrator |
| N42 | tool: counts; `cache_enters_every_point` | tests/points.rs passes | Integrator |
| N43 | tool: trace | outputs: a span per point | Integrator |
| N44 | tool: instructions | outputs | Integrator |
| N45 | tool: samples | outputs: point markers | Integrator |
| N46 | tool: heap | outputs: heap row per point | Integrator |
| N47 | tool: hardware | outputs (or `unsupported`) | Integrator |
| N48 | run counters read through the adapter only | n/a: reads none of build 139's run counters | - |
| N49 | every crossed constructor takes `I: Instruments` | the three factories (api.txt FACTORIES) | Builder |
| N50 | `CachePoint` enum and `From<CachePoint> for PointName` | api.txt USE CASES; POINTS line | Builder |
| N51 | no point in a per-element loop | NOT MEASURED AT A POINT lines | Builder |
| N52 | every part worth swapping is injected | SWAPPABLE PARTS lines (store injected, record format per row) | Builder |
| N53 | no engine crate names a real tool or times itself | Cargo.toml has no ryo_profile; `cargo tree` prints 2 (section 5) | Integrator |
| N54 | zero cost off: product and gate pass `InstrumentsOff` | G1 line of section 5; edges compose | Integrator |
| N55 | per-step points have landing-gate lines | none: no per-step point | Builder |
| N56 | PROFILE item complete | `python3 $C/checks/profiling.py static outbound/cache` prints nothing | Builder |
| N57 | IMPORTS names measure | sheet IMPORTS `measure` = MAY IMPORT | Builder |
| N58 | no withdrawn profiling design | profiling.py static | Builder |
| N59 | crate in every per-crate measure's output | outputs prints no `MISSING` line | Integrator |

## 5. Done when

9. DONE WHEN:

### Builder checks (in your worktree, against the stubs; these finish the bead)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| B1 | the crate compiles with every warning as an error | `RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-cache --all-targets --all-features --offline` | exits 0 with no warning |
| B2 | the public interface equals api.txt (76 lines) | see B2 below | prints nothing (rustdoc JSON of the crate may stand in for the text) |
| B3 | every test that reaches no stub body passes | `cargo test -p idiomatic-sh-ryo-cache --no-fail-fast` | none ignored; each test that panics at a stub's `todo!()` is listed by name as STUB-GAP in build-notes.md |
| B4 | the PROFILE item and the listing agree | `python3 $C/checks/profiling.py static outbound/cache` | prints nothing |

```bash
# B2: list the built crate's public items and compare them with api.txt.
cargo public-api -p idiomatic-sh-ryo-cache -sss > /tmp/ryo_cache.api && \
  python3 $C/checks/listing-diff.py ryo_cache /tmp/ryo_cache.api
```

### Integrator checks (bead .26, when the crate joins the integration branch; not yours)

| ID | Proves | Command | Passes when |
|---|---|---|---|
| I1 | the in-crate tests.tsv rows pass against the real crates | `cargo test -p idiomatic-sh-ryo-cache` | the 27 in-crate test rows pass; I3/I11 cover the bench |
| I2 | the SDK's end-to-end cache tests pass | `cargo test -p idiomatic-sh-ryo-sdk --test lint_cache` | the 11 SDK rows pass |
| I3 | the restored bench builds over file, memory and discard | `cargo bench -p idiomatic-sh-ryo-cache --bench performance --no-run` | exits 0 |
| I4 | the crate imports one Ryo crate, measure | `cargo tree -p idiomatic-sh-ryo-cache --edges normal --depth 1 \| grep -c 'idiomatic-sh-ryo'` | prints 2 (itself and idiomatic-sh-ryo-measure) |
| I5 | build 139's whole-session store and main's lint-store port are gone | see I5 below | prints nothing |
| I6 | warm, edit and store cells | see I6 below | same-window comparator exits zero for both arms |
| I7 | Tastemaker passes on the crate | `tm check crates/ryo` | passes crate-cache, nu-hex-cache and the allowlist with no new violation |
| I8 | findings equal build 139's on the five gate workloads | see I8 below | writes the old and entry traces, three passes each; exits 0 (findings equal) |
| I9 | instructions within +0.2% of build 139 (gate G1) | see I9 below | prints CRATE ryo_cache within +0.2% or below floor on each; exits 0 |
| I10 | allocator calls within +0.5% of build 139 (gate G3) | see I10 below | prints MALLOC delta no more than +0.5% on each; exits 0 |
| I11 | the crate bench runs at N and 4N | `cargo bench -p idiomatic-sh-ryo-cache --bench performance -- --sample-count 3` | exits 0 and prints the three growth measures for each bench |
| I12 | the crate appears in every per-crate measure | `benchmark-collector profile crate:ryo_cache --by-crate --observers all --out /tmp/ryo_cache-profile` | exits 0 and writes /tmp/ryo_cache-profile/by-crate.json |
| I13 | no per-crate measure is missing | `python3 $C/checks/profiling.py outputs /tmp/ryo_cache-profile --crate ryo_cache` | prints nothing |

```bash
# I5: no caller still names the whole-session store or main's lint-store port.
if git grep -n -E 'check_session::replay::stored|stored_block|Cache::Session|LintStorePort|ReadStore' \
  -- ':(glob)crates/ryo/crates/**/*.rs' ':(glob)crates/ryo/cli/**/*.rs'; then exit 1; else test "$?" -eq 1 || exit 1; fi
# I6: collect both arms in the shared gate window; compare store bytes additively.
bash -c "$W python3 -IB $E/build/tm-int/scripts/gate-window.py gate$REV b139=$R new=$OUTDIR@$REV" &&
  python3 -IB "$E/build/tm-int/scripts/gate-compare.py" "gate$REV"
# I8: Callgrind traces of both arms on the five gate workloads.
PRICE_COMPARE_TAG=cache-gate python3 $S/price-line-run.py $REV $OUTDIR cg fastapi dagster hono ripgrep root
# I9: instruction counts by crate, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $S/price-root-split.py cache-gate
done
# I10: allocator calls, compared with build 139.
for p in fastapi dagster hono ripgrep root; do
  python3 $S/price-malloc-calls.py cache-gate $p
done
```

## 6. If the work order is wrong

1. Stop on that item only.
2. Write the exact fix (file, line, replacement text) in `build-notes.md` beside this brief.
3. Carry on with the rest. The PM folds the fix into the contracts; never edit them yourself.

## 7. Do not

10. DO NOT:

| Rule |
|---|
| Keep a table, column, plan, frontier block or cross-file contribution (decision 14.5) |
| Add a second store or a bench-hooks session mode (decision 14.1) |
| Type a record: records are bytes; what they say is lint's (decision 14.4) |
| Hash inside a corpus read (M30): only a keeping run's `KeyWriter` hashes, every listed file's bytes into its key, as K |
| Keep a stamp shortcut (sheet.md section 11; M26) |
| Build `keeps`, `CacheKeeping` or a `cache.keeps` point (F4) |
| Walk the tree into a scope key |
| Read the executable anywhere but `running_build`, or call `running_build` inside the crate (the edge calls it once; decision 14.2, ledger L57) |
| Hold the read checksum in `Kept`: compare the entire merged encoding with the current file (decision 10) |
| Write on an unchanged keep |
| Import a Ryo crate other than measure |
| Add a public item or an `Option` |
| Time, count or trace anything outside the injected adapter; import `ryo_profile`; build an adapter or a tool inside the crate |
| Put a point inside a per-cell, per-row, per-element or per-token loop |
| Touch any file outside this crate's folder, the files moves.tsv names, and build-notes.md (BUILD.md section 7) |
| Edit a contracts page: write a wrong instruction's fix in build-notes.md and carry on (BUILD.md "When a work order is wrong") |
| use `Option` in a public signature or a bare primitive; silence a lint or check in any form (`#[allow]`, `#[expect]`, an allow list) |
