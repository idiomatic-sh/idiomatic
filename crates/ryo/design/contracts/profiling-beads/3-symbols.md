# ryo-fmx3.1.13.23.4.166.3: domain/symbols

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: The run's dictionary: every distinct text (a name, a string) gets one small number, and a number gives its text back.
INJECTED TODAY: none. The crate has no service and no constructor taking a collaborator: two concepts (`lookup/`, `intern/`) implemented on two values, `FrozenDictionary` and `Dictionary` (api.txt FACTORIES: none). The values are made by `Dictionary::seeded(&FrozenDictionary)`, `FrozenDictionary::layer(&self)`, `Dictionary::share(&self)` and `Dictionary::freeze(self)`.

Decision for the crate: **takes no `I: Instruments`.** `Intern` and `Lookup` are crossed per token (`intern`, `find`, `text`, `count`): no point (B rule 4). The value calls that do real work once per worker, file or phase (`seeded`, `share`, `freeze`, `clear`, `layer`) are made by services that hold the kit (execute, project, outbound/language, lint), and a point at that call site measures exactly that span. Holding a kit in `Dictionary` would put a type parameter on the one value every language, operators' `prepare`, programs' `bind` and the screen are lent per call (`&mut Dictionary`), for no reading a caller's point does not give. Below the callers' points `ryo_symbols` is measured out of process by crate (Callgrind `CRATE ryo_symbols`, allocator calls).

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `Intern::intern` (`Run::sym`, the language's `intern`) | crates/ryo/crates/executor/src/finish.rs:360 | token | none: per-token | `intern/interface.rs` `Intern` | - | L24 |
| `Intern::reserve` (the absent word, each unresolved name) | crates/ryo/crates/executor/src/reader.rs:33 | token (one per special word, at run start) | none: per-token | `Intern` | - | - |
| `Lookup::find` (the one probe, never adds) | crates/ryo/crates/executor/src/finish.rs:360 | token | none: per-token | `lookup/interface.rs` `Lookup` | - | L17 |
| `Lookup::text` (a number's text back) | crates/ryo/crates/language/src/domain/facts/service.rs:225 | cell | none: per-cell | `Lookup` | - | L43 |
| `Lookup::count` | crates/ryo/crates/language/src/domain/facts/service.rs:201 | token (an O(1) read beside each translation) | none: per-token | `Lookup` | - | - |
| `Dictionary::seeded` (a worker's own words, a copy of the declared words) | crates/ryo/crates/executor/src/check_session/project.rs:291 | worker | point | at the caller: execute's worker-open point (its point type, its bead); rows out = `count()` after | out: words | L7, L8 |
| `FrozenDictionary::layer` (a file's words over a language base, shared, not copied) | crates/ryo/crates/language/src/domain/facts/service.rs:119 | worker | point | at the caller: the language connection's per-worker point (outbound/language, its bead) | - | L8 |
| `Dictionary::clear` (between files) | crates/ryo/crates/language/src/domain/facts/service.rs:140 | file | point | at the caller: the per-file fill point (outbound/language, execute) | - | - |
| `Dictionary::share` (every word frozen for the closed workers) | crates/ryo/crates/executor/src/finish/population.rs:15 | cross-file phase | point | at the caller: project's cross-file prepare point (its bead) | out: words | L7 |
| `Dictionary::freeze` (a language base, the declared words, the decode's words) | crates/ryo/crates/language/src/domain/facts/service.rs:36 | once per base (start-up) | point | at the caller: outbound/language's base point and execute's declare point (their beads) | out: words | - |
| `Dictionary::base` (the frozen base read below the count) | crates/ryo/crates/language/src/domain/facts/service.rs:159 | file (a borrow for the word map) | point | at the caller: execute's per-file word-map point (inside it; a borrow, no work) | - | L25 |
| `FrozenDictionary::same` (`Shared` or `Separate`) | crates/ryo/crates/language/src/domain/facts/service.rs:179 | translated column (a pointer compare) | point | at the caller: inside execute's per-file word-map point | - | L25 |
| swap the dictionary's layout (a per-file arena, a frozen base with a layer per worker) | crates/ryo/crates/language/src/domain/facts/types.rs:204 | token | inject (swappable) | already: callers take `&impl Lookup` / `&mut impl Intern`, and both shapes are on the listing (`seeded` and `layer`), so the caller picks one (levers.md L8: ONE-CRATE, no line changes) | - | L7, L8 |

No-point lines for the sheet (rule 4): `Intern::intern`, `Intern::reserve`, `Lookup::find` and `Lookup::count` are per token and `Lookup::text` per cell; no point inside any of them.

## Constructors after
none: no constructor changes. `Dictionary::seeded`, `FrozenDictionary::layer`, `Dictionary::share`, `Dictionary::freeze` keep their lines and take no kit.

## Traits added
none. `Lookup` and `Intern` keep every line.

## Composition (the edge)
Nothing of this crate is composed by an edge; its values are made by their holders as today. The holders' kit: `ryo_measure::Kit::all_off()` in the product and gate images, `Kit::all_off().with_clock(clock).with_allocations(allocations).with_counts(counts)` (tools from `tools/profile_tools`) in the `*_metered` images.

## Points (the crate's point type, api.txt form)
none: no `SymbolsPoint`. The calls worth seeing are points of their callers (execute, project, outbound/language).

## Landing-gate lines
none of its own (no seam is added to this crate).

## Removed profiling code
- profiling.md:415 (section 6.2, row `domain/symbols`): UNMETERED `Intern`, `Lookup` (PerToken) as `#[ryo_measure::unmetered(..)]` attributes; BENCH `intern`, `find`, `freeze`, `seeded`; extra row `intern_allocations_independent_of_n` over `ryo_measure::CountingAllocator`. Gone under B: no attribute, no `ryo_measure` import. The amended `domain/measure` holds no allocation counter, so that row, if the sheet takes it, counts through the one counter in `tools/profile_tools` as a test binary's dev-dependency (bead .1's pick).
- profiling.md:277 (the "`n` in P7-P9 and P35 for symbols" note): restated by B rule 4 and the no-point lines above.
- The crate's own pages (summary.md, sheet.md, api.txt, brief.md, moves.tsv) carry no profiling item: no ledger, attribute, wrapper or Env slot (grep of the five pages for `metered|ryo_measure|Profile|ledger|CountingAllocator`: no hit).

## Done when
- `git grep -n -E 'Instruments|ryo_measure|Instant::now|cpu_time|tracing::' -- crates/ryo/crates/domain/idiomatic-sh-ryo-symbols`   prints nothing
- `cargo tree -p idiomatic-sh-ryo-symbols -e normal --depth 1`   lists hashbrown and rustc-hash only (unchanged; no `profile_tools`, no `ryo_measure`)
- `cargo public-api -p idiomatic-sh-ryo-symbols -sss > /tmp/ryo_symbols.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_symbols /tmp/ryo_symbols.api`   prints nothing (no line added by this bead)
- `(cd crates/ryo && tm check)` with the tree-built tm: no finding under `crates/domain/idiomatic-sh-ryo-symbols` from the rules that hold this crate: `no-local-timing`, `instruments-composed-at-edge` (no `profile_tools` in `[dependencies]`), `service-takes-instruments` (holds: the crate has no `<Concept>Service::new`)
- the callers' bead files name a point at each `point` row above (`seeded`, `layer`, `clear`, `share`, `freeze`)
- gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`

## Not checked
- `Lookup::find`'s build-139 site: the listing's `find` comes from the parked branch b4210de05c (`lookup_word`); the TIP row cites `Run::sym` (finish.rs:360), whose probe is the same lookup.
- Which caller makes each value call after the rebuild (taken from symbols' summary and moves.tsv, not from the callers' sheets); the callers' bead numbers were not read.
