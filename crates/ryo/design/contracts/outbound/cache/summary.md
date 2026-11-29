# cache: one page

**What it does.** Keeps what one run learned (each file's findings, filed under keys) so the next run can replay them
instead of checking unchanged files again. It reads its store once at the start of a run and writes it once at the end.

**Where that code is today.** On the perf branch it is a whole-session store inside the executor: four files, 2,949
lines, 160 public declarations, no interface; it grows to 290 MB on Django and 518 MB on dagster. A small findings-only
store exists on a parked branch: one 762-line SDK file (`kept.rs`), 2.6 MB on Django. The new crate is that small store
behind an interface; the whole-session store is not carried.



**How it is measured.** Its services take the measuring kit through `new` (`factory::discard`, `factory::file`, `factory::memory`) and call it at 7 named points (`cache.keeps`, `cache.read`, `cache.read.io`, `cache.read.decode`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public `new`. [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// none: the cache offers no use case; lint holds its port directly (PICKS 29 Nov, pick 5; was `CacheUseCase` here)
```

### PORTS

```rust
// The one port, declared here, used by `lint` directly (as the scheduler's): one interface every store implements.
// ryo_cache::outbound::cache::interface::CachePort (PICKS 29 Nov, pick 5)
pub trait CachePort: Send + Sync {
    /// Once per lint call, first: does this store keep anything? If not, `lint` makes no key and reads nothing.
    fn keeps(&self) -> CacheKeeping;                       // Keeps | Discards
    /// Once per lint call: the whole store as a value. Nothing kept, another build's or a damaged store reads empty.
    fn read(&self) -> Result<Kept, CacheError>;
    /// Once per lint call, at the end: write it all, atomically, on disk before it returns; unchanged writes nothing.
    fn keep(&self, kept: &Kept) -> Result<(), CacheError>;
}
impl<C: CachePort + ?Sized> CachePort for Box<C> { .. }   // one value for an edge that picks a store at run time
impl Kept {
    /// Once per request: did the last run keep this request's scope?
    pub fn find(&self, key: &KeptKey) -> ScopeLookup<'_>;
    /// Once per request that ran: store its scope as the most recent.
    pub fn put(&mut self, key: KeptKey, scope: KeptScope);
}
pub enum ScopeLookup<'k> { Found(&'k KeptScope), Missing }
pub struct KeptScope { pub whole: KeptRecord, pub files: BTreeMap<KeptKey, KeptRecord> }
pub struct KeptKey(pub [u8; 16]);
pub struct KeptRecord(pub Box<[u8]>);                     // bytes; what they say is lint's
// Keys: the one way a key is made (once per request, once per file).
impl KeyWriter { pub fn new() -> Self; pub fn field(&mut self, bytes: KeyField<'_>); pub fn key(self) -> KeptKey; }
// Records: the one way a record is written and read (per finding field).
impl RecordWriter { pub fn new() -> Self; pub fn number(&mut self, n: RecordNumber); pub fn bytes(&mut self, b: RecordBytes<'_>);
                    pub fn record(self) -> KeptRecord; }
impl<'r> RecordReader<'r> { pub fn new(record: &'r KeptRecord) -> Self;
                            pub fn number(&mut self) -> Result<RecordNumber, RecordTruncated>;
                            pub fn bytes(&mut self) -> Result<RecordBytes<'r>, RecordTruncated>; }   // REVIEW 29 Nov: J3, was &'r [u8]
pub enum CacheError { Unreadable { .. }, Unwritable { .. } }      // each names the CacheDirectory and a CacheFailure
// The case table every store runs sits beside the trait (src/outbound/cache/fixtures/contract.rs). PICKS 29 Nov: pick 5
```

### FACTORIES (not a contract)

```rust
// How an edge builds one, once.
// The factories, at ryo_cache::outbound::cache::factory (TM 28 Nov: no flat factory; only an edge calls them).
// Each takes the measuring kit (PROFILING 29 Nov). [changed: RECHECK 29 Nov: J3: was `file(at)`, `memory()`, `discard()`]
pub fn file<I: Instruments>(at: CacheLocation, instruments: I) -> impl CachePort;   // CacheLocation { directory, build }
pub fn memory<I: Instruments>(instruments: I) -> impl CachePort;
pub fn discard<I: Instruments>(instruments: I) -> impl CachePort;
```

And the point type every measured place names (USE CASES section of api.txt): `pub enum CachePoint { Keeps, Read, ReadIo,
ReadDecode, Keep, KeepEncode, KeepIo }`, each with its stable name (`cache.read`, ..). [changed: RECHECK 29 Nov: J3: not shown before]

## The contract: what it promises

1. **Read once, kept once.** A lint call touches the store twice: one `read` at the start, one `keep` at the end.
2. **Nothing kept costs nothing.** With `discard`, `keeps` says so: no key is made and no file is read.
3. **A bad store is an empty store.** A missing, damaged or other-build store reads as empty, never as old findings.
4. **A keep is all or nothing**, on disk before it returns, and an unchanged rerun writes nothing at all.
5. **It knows only bytes under keys.** No rule, file, finding, plan or table type crosses it, so none can be kept.

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `cache` depends on one Ryo crate, `measure` (the measuring kit), and one outside crate (`blake3`); any other import fails to build. [changed: RECHECK 29 Nov: J3: was "no Ryo crate"] Thread-safety (`Send`/`Sync`) is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-cache` and `nu-hex-cache` (inside: `inbound` → `application` → `domain`/`outbound`, never back); `one-cache-one-engine` and `digest-not-stamp-alone`. | pre-commit and CI |
| Contract tests in the crate | One case table run against `file`, `memory` and `discard`: 4 carried from main, 2 from the perf branch (a damaged store reads empty; a kept record reads back byte for byte), 8 new (another build reads empty, the scope limit drops the oldest, `discard` reads empty, key field boundaries, a truncated record, an atomic keep, an unchanged keep writes nothing, the `Box` form passes all). The SDK's 11 end-to-end cache tests stay. | the crate's tests |
| The gate against build 139 | Same findings on all twelve workloads; no speed, memory or start-up figure worse than build 139 beyond its measured noise floor (gate-outcome.md); the warm and one-edit runs measured. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. The perf branch's whole-session store (the 290 MB one): keep it behind a bench switch, or drop it? **Drop it**:
   one store, 2,949 lines gone. Its 32 ms Django warm run is recovered by decision 3.
   Accepted 29 Nov (owner: accept all picks for now): the whole-session store is dropped: one store.
2. Who makes the build identity that stops one build replaying another's findings? **The edge, once, from the
   binary's build id** (hash the binary only if a host strips the id), handed to `file`.
   Accepted 29 Nov (owner: accept all picks for now): the edge makes the build identity once, from the binary's build id (a hash of the binary only if a host strips the id), handed to `file`.
3. On an unchanged rerun, also replay the rules that read across files (the small store reruns them every time: 87 ms
   against 32 ms on Django)? **Yes**, with a test that editing any one file reruns them all.
   Accepted 29 Nov (owner: accept all picks for now): an unchanged rerun also replays the cross-file rules, with a test that editing any one file reruns them all.
4. Records are plain bytes the cache frames, and `lint` decides what they say. **Bytes**, with the test that the store
   holds findings and nothing else.
   Accepted 29 Nov (owner: accept all picks for now): records are plain bytes the cache frames; `lint` decides what they say; a test that the store holds findings and nothing else.
5. Confirm no file's cross-file contribution is kept (keeping them breaks the 2.48 MB size bar; not keeping them leaves
   one edit on Django at 475 ms against 177 ms). Made 28 Nov (owner: make it now): **confirm.** Measured at the
   gate: one edit on Django no worse than build 139's own 2,469 ms CPU beyond its noise floor (gate-outcome.md; measured 28 Nov, stub-compile.md; the stage-3 bar is 177 ms; K measured 475 ms).
6. The warm and one-edit runs on the small store plus decision 3. Measured at the gate: **Django warm rerun and one edit no worse than build 139's own figures (68.8 ms and 2,469 ms CPU, one worker, measured 28 Nov with window-warm.py, stub-compile.md) beyond their measured noise floor, build 139 re-measured in the same window (gate-outcome.md)** (STUB 28 Nov: the gate compares with build 139's own cells; 32 ms and 177 ms are the stage-3 bars).
7. Ten tests of the store this sheet drops. **They go with it.**
   Accepted 29 Nov (owner: sure.): they go with it.
   REVIEW 29 Nov: an eleventh joins them, the old store's stamp test (both of a file's times before the run started): it was
   pointed at a stamp rule no work order carries, since the small store hashes every file and keeps no stamp.
8. Where are the cache's three calls (keeps, read, keep) declared? Today the cache offers them as a use case and `lint`
   declares the same three again with an adapter in between; inside the cache that makes its stores implement an
   inbound trait, which the hex layering forbids, and the use case has no body, test or scenario of its own. Options: the
   cache declares one port and `lint` uses it directly (as the scheduler does); or keep the use case and add a third
   copy of the trait to satisfy the layers; or a rule exception. **The cache declares the port, `lint` uses it** (one
   trait in place of two, no forwarding adapter; changes lint, the SDK, the command line and the probe; corpus has the
   same shape).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the cache declares one port, `ryo_cache::outbound::cache::interface::CachePort` (keeps, read, keep), under PORTS; lint holds it as `Arc<dyn CachePort>` directly, as it holds the scheduler's; lint's `CachePort` and its forwarding adapter go, and the edges compose cache's factories straight into `LintPorts.cache`.
9. The key maker and the record writer and reader are public because `lint` needs them to make keys and write
   records, but no use-case call names them, and the checklist (A2) allows only what the calls reach. **Count the one
   builder and reader of a reachable type as reachable, and keep them public** (otherwise `lint` hashes and frames on
   its own: the frame defined twice).
   Accepted 29 Nov (owner: "sure whatever those look fine"): the key maker and the record writer and reader stay public: checklist A2 counts the one builder and reader of a reachable type as reachable, so `lint` neither hashes nor frames on its own.

## Callers to update

Applied 28 Nov (reconcile). lint step 2: `Kept::find` -> `ScopeLookup::{Found, Missing}`, a record's `RecordTruncated` makes its scope `Missing`; perf-gains.tsv row 14: `Kept::find`.

Applied 28 Nov (domain reconcile): no rename reaches it; `src/domain/records/` is a concept with interface `Records` (nu-hex 0.4.0).

**Full detail for a builder:** `sheet.md` (662 lines; RECHECK 29 Nov: J3: was 634) and `api.txt` (153 lines, 64 of them public). You don't need them to decide. [changed: RECHECK 29 Nov: J3: was 131 and 50, before the PROFILING lines] [changed: REVIEW 29 Nov: J3: was 555 and 111]
