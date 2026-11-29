# ryo-fmx3.1.13.23.4.166.14: outbound/cache

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]

OWNS: "Keeps what one run learned (each file's findings, filed under keys) so the next run can replay them instead of
checking unchanged files again. It reads its store once at the start of a run and writes it once at the end."
(cache/summary.md:3-4)

INJECTED TODAY:
- `pub fn ryo_cache::outbound::cache::factory::file(ryo_cache::CacheLocation) -> impl ryo_cache::outbound::cache::interface::CachePort` (api.txt:94): the directory and the build identity the edge made.
- `pub fn ryo_cache::outbound::cache::factory::memory() -> impl ryo_cache::outbound::cache::interface::CachePort` (api.txt:95): nothing.
- `pub fn ryo_cache::outbound::cache::factory::discard() -> impl ryo_cache::outbound::cache::interface::CachePort` (api.txt:93): nothing.
- The record format (`RecordsService`, the crate-internal `Records { key, read, write }`, moves.tsv rows for `domain/records/`): built privately by the adapters.
- `KeyWriter::new()`, `RecordWriter::new()`, `RecordReader::new(&KeptRecord)`: values, nothing injected.

Where the code is: the mechanism moved is K's findings-only store, `ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs`
(not at TIP; mechanisms.md M26 KEEP). Each row gives K's line and build 139's own store at TIP (the whole-session store,
dropped by decision 1, the same calls in the same places of a run).

## Parts (one row each; every candidate considered, including the ones that stay private)

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `CachePort::keeps` | crates/ryo/crates/executor/src/check_session/replay/stored.rs:442 (TIP opens its store per call); K: ba657e79b kept.rs:328 (`plan` asks the store) | lint call | point | `cache.keeps` (`CachePoint::Keeps`) | - (the answer `Keeps`/`Discards` counted as the outcome) | - |
| `CachePort::read`: the whole store read | crates/ryo/crates/executor/src/check_session/replay/stored.rs:428-441 (`load`); K: ba657e79b kept.rs:640-683 | lint call | point | `cache.read` (`CachePoint::Read`); outcome found / empty / unreadable | out: scopes read | L37, L38 |
| read: the file's bytes from disk | K: ba657e79b kept.rs:641 (`std::fs::read`); TIP crates/ryo/crates/executor/src/check_session/replay/stored/shards.rs:46 | lint call | point | `cache.read.io` (`CachePoint::ReadIo`) | - | L37 |
| read: checksum and decode into `Kept` (the record format's `read`) | K: ba657e79b kept.rs:643-682; TIP crates/ryo/crates/executor/src/check_session/replay/stored.rs:428 | lint call | point | `cache.read.decode` (`CachePoint::ReadDecode`) | out: scopes, in: records | L37 |
| `CachePort::keep`: the whole store written | crates/ryo/crates/executor/src/check_session/replay/stored.rs:541 (`publish`); K: ba657e79b kept.rs:684-728 | lint call | point | `cache.keep` (`CachePoint::Keep`); outcome written / unchanged / unwritable | in: scopes kept | L37, L38 |
| keep: encode and checksum (the record format's `write`) | K: ba657e79b kept.rs:686-712 | lint call | point | `cache.keep.encode` (`CachePoint::KeepEncode`) | in: scopes | L37 |
| keep: unchanged check, temporary file, fsync, rename | K: ba657e79b kept.rs:714-727; TIP crates/ryo/crates/executor/src/check_session/replay/stored/shards.rs:84 | lint call | point | `cache.keep.io` (`CachePoint::KeepIo`) | - | L37, L38 |
| the record format (`Records { key, read, write }`) | K: ba657e79b kept.rs:640-728 (inside `load`, `publish`) | row (`key` per key, `read` per record, `write` per scope) [changed: VERIFY 29 Nov: was "lint call", contradicting this row's N52 annotation] | none: per-row, kept private [changed: VERIFY 29 Nov: was "point"] | none of its own: the decode and encode points above are the `CachePort` adapter's; kept private: one implementation, and lever L37 (shards, short-key digest, append only the changed records) lands inside the crate with no seam (levers.md L37: ONE-CRATE) | - | L37 |  [changed: RECHECK-SHARED 29 Nov: N52: private because every call on it is per row or element: `key` per key, `read` per record, `write` per scope (K kept.rs:640-683 `load` reads each scope and each file's record in a loop, `read_answer` per record; :684-728 `publish` writes per scope); the whole-store read and write once per lint call are the `CachePort` adapter's (`cache.read.decode`, `cache.keep.encode`), not the record format's; this, not "one implementation, lever inside the crate", is the reason it stays private (PATTERN.md section 9 rule 5)]
| `Kept::find` (a scope looked up) | K: ba657e79b kept.rs:179-186; TIP crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:584 (the scope key a lookup uses) | element (one comparison per kept scope; `Kept` is a value, it holds no kit: lint's own point around its call times it) | none: per-element | - | - | - |
| `Kept::put` | K: ba657e79b kept.rs:376-381 | element (per request that ran; a value's list edit) | none: per-element | - | - | - |
| `KeyWriter::field` / `key` (blake3 over key fields) | K: ba657e79b kept.rs:422-425; TIP crates/ryo/crates/executor/src/check_session/replay/stored.rs:35 | element (per key field) | none: per-element | - | - | - |
| `RecordWriter::number`/`bytes`, `RecordReader::number`/`bytes` | K: ba657e79b kept.rs:481-488, :528-542 | element (per finding field) | none: per-element | - | - | - |
| the store itself (file, memory, discard) | f4ae3bd802 crates/ryo/crates/core/src/outbound/lint_store/factory.rs (main; not at TIP) | run | inject (swappable) | already: the edge picks a factory and lint holds `Arc<dyn CachePort>` (decision 8) | - | L37 |

## Constructors after

```
pub fn ryo_cache::outbound::cache::factory::file<I: ryo_measure::Instruments>(ryo_cache::CacheLocation, I) -> impl ryo_cache::outbound::cache::interface::CachePort  [changed: PROFILING-DI 29 Nov: the kit through the factory into `CacheFileAdapter::new` (service-takes-instruments); was `file(CacheLocation)`]
pub fn ryo_cache::outbound::cache::factory::memory<I: ryo_measure::Instruments>(I) -> impl ryo_cache::outbound::cache::interface::CachePort  [changed: PROFILING-DI 29 Nov: was `memory()`; its `read` clones the kept value, its `keep` replaces it: `cache.read` and `cache.keep` points]
pub fn ryo_cache::outbound::cache::factory::discard<I: ryo_measure::Instruments>(I) -> impl ryo_cache::outbound::cache::interface::CachePort  [changed: PROFILING-DI 29 Nov: was `discard()`; the three calls still counted (outcome `Discards`), so a run shows it kept nothing]
```

`impl<C: CachePort + ?Sized> CachePort for Box<C>` (api.txt:49) forwards; it places no point (the boxed adapter does).
`KeyWriter`, `RecordWriter`, `RecordReader` keep their `new`: values crossed per element.

## Traits added

None.

## Composition (the edge)

```rust
// product and every gate image
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let cache: std::sync::Arc<dyn ryo_cache::outbound::cache::interface::CachePort> = match keeping {
    Keeping::Kept(location) => std::sync::Arc::new(ryo_cache::outbound::cache::factory::file(location, instruments.clone())),
    Keeping::Discarded => std::sync::Arc::new(ryo_cache::outbound::cache::factory::discard(instruments.clone())),
};

// the *_metered images: the same lines over
let instruments = profile_tools::all_on(); // Kit::all_on()
```

## Points (the crate's point type, api.txt form)

```
pub enum ryo_cache::CachePoint  [new: PROFILING-DI 29 Nov: src/outbound/cache/types.rs; every place this crate drives the kit]
pub ryo_cache::CachePoint::Keeps  [new: cache.keeps]
pub ryo_cache::CachePoint::Read  [new: cache.read]
pub ryo_cache::CachePoint::ReadIo  [new: cache.read.io]
pub ryo_cache::CachePoint::ReadDecode  [new: cache.read.decode]
pub ryo_cache::CachePoint::Keep  [new: cache.keep]
pub ryo_cache::CachePoint::KeepEncode  [new: cache.keep.encode]
pub ryo_cache::CachePoint::KeepIo  [new: cache.keep.io]
impl core::clone::Clone for ryo_cache::CachePoint  [new]
impl core::marker::Copy for ryo_cache::CachePoint  [new]
impl core::fmt::Debug for ryo_cache::CachePoint  [new]
impl core::cmp::PartialEq for ryo_cache::CachePoint  [new]
impl core::cmp::Eq for ryo_cache::CachePoint  [new]
impl ryo_measure::Point for ryo_cache::CachePoint  [new: the stable name above; the trait name is domain/measure's]
```

IMPORTS changes from "no Ryo crate" (api.txt:18) to `measure` alone (domain/measure imports nothing, so no loop).

## Landing-gate lines

None: every point is crossed once per lint call, none per step. The warm and one-edit cells (P5, decision 6) and the
`store` cell (P31) hold at build 139 or better beyond the noise floor, with AllOff.

## Removed profiling code

- profiling.md section 6.2, outbound/cache row: METERED `CachePort`, OUTCOME "the read answer (found, missing)" as a `ryo_measure::Outcome` derive, and the test `cache_read_outcomes_counted` "in METER outcomes": no attribute and no derive under B; the outcome is counted by the kit's `Counts` slot at `cache.read` (the test becomes `read_outcomes_counted` over a counting kit).
- Not this crate's, named so it is not lost: K's `files_evaluated` (bench-hooks counter, moves.tsv:47, "stays with the SDK's hooks") is a local count outside the kit; under `no-local-timing` and B it becomes a point of the crate that evaluates files (edges/sdk or inbound/lint bead).
- No `Profile` slot, ledger call, `Timed` wrapper or measure import is on this crate's pages today.

## Done when

- api.txt carries the three factory lines of "Constructors after", the `CachePoint` lines, and IMPORTS `measure`.
- The case table (src/outbound/cache/fixtures/contract.rs) runs each adapter built over a counting kit and finds `cache.read` once per read and `cache.keep` once per keep, with the outcome counted; over `discard` the outcome is `Discards` and no `cache.read.io` is entered.
- The unchanged-keep case finds `cache.keep.io` entered and no file written (decision: an unchanged keep writes nothing).
- `grep -rn -E 'Instant|cpu_time|tracing::span|read_bytes' crates/ryo/crates/outbound/idiomatic-sh-ryo-cache/src` prints nothing.
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust`, release `ryo`.
- Tastemaker rules that hold this crate: `service-takes-instruments` (the three adapters' `new` take `I`, generic, through the factories), `instruments-composed-at-edge` (no `profile_tools` dependency), `no-local-timing` (no clock or counter of its own: build 139's `read_bytes` counter, shards.rs:55, is not carried). `measure-is-pure` and `every-tool-has-off` hold domain/measure.

## Not checked

- `service-takes-instruments` names `<Concept>Service::new`; the adapters here are `Cache<Name>Adapter`, built by factories. That the rule reaches adapters is assumed (the BRIEF's "every service that does measurable work"); `discard` takes the kit so no adapter is an exception.
- K's line numbers are at ba657e79b (the parked branch), not at TIP: the store is not in build 139. The TIP rows are the whole-session store's equivalent calls.
- `ryo_measure::Point`, `Kit::all_off`, `profile_tools::all_on` are domain/measure's and tools/profile_tools' names.
- Nothing compiled or measured.
