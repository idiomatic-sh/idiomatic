# ryo-fmx3.1.13.23.4.166.2: domain/tree

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Holds the syntax tree of one file (its nodes and tokens in order, with their kinds, fields, spans, parents and children, and the one-pass writer a language's parser fills it with), and places an offset of the file as a line and a column (`Locate`).
INJECTED TODAY: none. The crate's one service is a unit: `pub struct ryo_tree::locate::service::LocateService` with `impl core::default::Default for ryo_tree::locate::service::LocateService` (api.txt:259, :261), no `new`. `FileTree` and `FileTreeWriter` are values: `pub fn ryo_tree::tree_read::file_tree::value::FileTree::default() -> ryo_tree::FileTree` (api.txt:103), `FileTree::writer(&mut self, ryo_table::Count)` (api.txt:105), `FileTreeWriter::finished(&mut self) -> &ryo_tree::FileTree` (api.txt:132).

Decision for the crate: **takes no `I: Instruments`.** Every call of `TreeRead` and `TreeWrite` is per element and `Locate::place_of` is per finding row (B rule 4: no point). The calls made once per file or per worker (`default`, `writer`, `finished`, `classify_written_fields`, `next_file`) are made by a service that holds the kit (the language's walk, execute, project), and a point at that call site measures exactly the same span; giving the values a kit would make `FileTree` generic in nine languages, operators and the screen for no extra reading, and a kit the crate never calls is a hollow field. Below those points `ryo_tree` is measured out of process by crate (Callgrind `CRATE ryo_tree`, perf, heap, allocator calls).

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `TreeRead` on `FileTree` (`kind_of`, `parent_of`, `span_of`, `children_of`, `form_of`, `decoded_of`, `property_of`, `ordinal_of`, ..) | crates/ryo/crates/language/src/domain/node_table/service.rs:929 | element | none: per-element | `tree_read/interface.rs` `TreeRead` | - | L26 |
| `TreeWrite` on `FileTreeWriter` (`enter_node`, `token`, `leave_node`, `enter_implied_node`, ..) | crates/ryo/crates/language/src/domain/node_table/service.rs:278 | element | none: per-element | `tree_write/interface.rs` `TreeWrite` | - | L26 |
| `FileTree::writer` (opens the file, columns cleared, room kept) | crates/ryo/crates/language/src/domain/node_table/service.rs:28 | file | point | at the caller: the walk's per-file point (outbound/language's point type, its bead) | - | L26 |
| `FileTree::structured_writer` | crates/ryo/crates/language/src/domain/node_table/service.rs:95 | file | point | at the caller: the walk's per-file point | - | L26 |
| `FileTreeWriter::finished` (children placed, kind buckets written) | crates/ryo/crates/language/src/domain/node_table/service.rs:846 | file | point | at the caller: a point around the call in the walk (the walk's point type, its bead); rows out = the tree's elements, read from `element_count` there | out: elements | L26 |
| `FileTreeWriter::classify_written_fields` (go's walk) | crates/ryo/crates/language/src/domain/node_table/service.rs:876 | file | point | at the caller: go's walk point (languages bead) | - | L26 |
| `FileTree::kind_codes` (the kind column, whole) | crates/ryo/crates/language/src/domain/node_table/service.rs:1167 | file (one slice handed to the walk) | point | at the caller: inside the walk's per-file point (a slice borrow, no work) | - | - |
| per-file reads (`acceptance_of`, `kinds_present`, `node_count`, `element_count`) | crates/ryo/crates/language/src/domain/node_table/service.rs:1269 | file (field reads) | point | at the caller: inside the screen's and execute's per-file points | - | L22 |
| `TreeRead::diagnostics` (the diagnostics column as rows) | crates/ryo/crates/language/src/domain/facts/service.rs:287 | file (an iterator the fill drains per element) | point | at the caller: the language's fill point for the diagnostics relation (its bead) | - | L27 |
| `starting_at` / `ending_at` and the start/end probes | crates/ryo/crates/language/src/domain/node_table/service.rs:1229 | row (a keyed read per probe key) | none: per-row | `TreeRead` | - | L26 |
| the probes' build, once per file version (today lazily inside the first keyed read) | crates/ryo/crates/executor/src/finish.rs:1059 | file version, triggered inside a per-row read | none: per-row | - (the build runs inside the first `starting_at`; out of process it is `Index::build` under `CRATE ryo_tree`) | - | L26 |
| `KindSet` (an enclosing column's kinds) | crates/ryo/crates/language/src/domain/node_table/types.rs:87 | element | none: per-element | - | - | - |
| `ElementSets` (private, one cache line per element) | crates/ryo/crates/language/src/domain/node_table/types.rs:99 | element | none: per-element | - | - | - |
| `FileTree::default` (one tree per worker) | crates/ryo/crates/language/src/domain/node_table/types.rs:13 | worker | point | at the caller: execute's worker-open point (its bead) | - | - |
| `Locate::place_of` (`FindingCoordinates::at`) | crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:16 | finding row | none: per-row | `locate/interface.rs` `Locate` | - | - |
| the line starts, filled on a file's first `place_of` (`fill_line_starts`) | crates/ryo/crates/core/src/domain/finish/service.rs:24 | file, triggered inside the first per-row `place_of` | none: per-row | - (inside the first `place_of`) | - | - |
| `Locate::next_file` (clears the line starts, keeps the room) | crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:11 | file | point | at the caller: execute's and project's per-file points (their beads) | - | - |  [superseded: RECHECK-SHARED 29 Nov: N49: `LocateService<I>::new(I)` takes the kit (`Locate` is crossed per file) and enters `tree.locate.next_file` itself; execute's `execute.scan.next_file` and project's `cross_file.locate.next_file` also name the call (decision 2)]
| swap the tree (a second `TreeRead`/`TreeWrite` backend, e.g. kinds present only, for a screen) | crates/ryo/crates/language/src/domain/node_table/types.rs:13 | element | inject (swappable) | already generic at every reader (`ryo_screen::ScreenFile::Tree: ryo_tree::TreeRead`, operators' `PlanInputs::Tree`); the tree's maker (execute's scratch, the walk) takes it through its own `new` in its bead | - | L26 |

No-point lines for the sheet (rule 4): every `TreeRead` and `TreeWrite` method is per element (no point inside the walk's element loop); `starting_at`, `ending_at` and `Locate::place_of` are per row, and the probe build and the line-start fill they trigger once per file run inside that first per-row call.

## Constructors after
none: no constructor changes. `LocateService` stays a unit with `Default` (no `new` to take a kit); `FileTree::default`, `FileTree::writer`, `FileTree::structured_writer` keep their lines.

## Traits added
none. `TreeRead`, `TreeWrite` and `Locate` keep every line.

## Composition (the edge)
Nothing of this crate is composed by an edge: `FileTree::default()` is made by its holder once per worker and `LocateService::default()` by execute and project, as today. The kit their callers hold is composed at the edge as for every service: `ryo_measure::Kit::all_off()` in the product and gate images, `Kit::all_off().with_clock(clock).with_allocations(allocations).with_counts(counts)` (tools from `tools/profile_tools`) in the `*_metered` images.  [superseded: RECHECK-SHARED 29 Nov: N49: `LocateService::new(kit)` by the edges, composed into execute's `ScanEnv::Locate` and the cross-file environment]

## Points (the crate's point type, api.txt form)
none: no `TreePoint`. The per-file tree calls are points of their callers (outbound/language's walk, the languages, execute, project, screen).  [superseded: RECHECK-SHARED 29 Nov: N49: `TreePoint::{NextFile, LineStarts}` (`tree.locate.next_file`, `tree.locate.line_starts`) in `locate/types.rs`]

## Landing-gate lines
none of its own (no seam is added to this crate).

## Removed profiling code
- profiling.md:414 (section 6.2, row `domain/tree`): UNMETERED `TreeRead`, `TreeWrite`, `Locate` (PerElement) as `#[ryo_measure::unmetered(..)]` attributes; extra row `tree_reads_cross_no_owned_cell`. Gone under B: no attribute, no `ryo_measure` import. (The crossings row was a NOCOPY contract test, not profiling; it stays with the sheet's tests if the sheet takes it.)
- profiling.md:277-279 (the "`n` in P7-P9 and P35 for tree" note: "rule 2 forbids a span"): restated by B rule 4 and the no-point lines above.
- CONFLICT, not removed here: the restated allocation binary uses `dhat::Alloc` as `#[global_allocator]` (sheet.md:315, :330, :355; brief.md:23, :38-39 "dev: dhat and libtest-mimic"). Under `no-local-timing` an allocator counter in an engine crate belongs in the kit's tool, and one definition per concept puts the allocation counter in `tools/profile_tools`. Pick: `tests/allocations.rs` counts through that one counter as a dev-dependency of the test binary only (bead .1's "Removed" pick), and `dhat` leaves the dev-dependencies.

## Done when
- `git grep -n -E 'Instruments|ryo_measure|Instant::now|cpu_time|tracing::|dhat' -- crates/ryo/crates/domain/idiomatic-sh-ryo-tree`   prints nothing  [superseded: RECHECK-SHARED 29 Nov: N49: only `locate/` names the kit: `git grep -n -E 'Instruments|ryo_measure' -- crates/ryo/crates/domain/idiomatic-sh-ryo-tree/src | grep -v -e '/locate/' -e 'lib.rs'` prints nothing, and `git grep -n -E 'Instant::now|cpu_time|tracing::|dhat'` over the crate prints nothing]
- `cargo tree -p idiomatic-sh-ryo-tree -e normal --depth 1`   lists idiomatic-sh-ryo-table and memchr only (unchanged; no `profile_tools`, no `ryo_measure`)
- `cargo public-api -p idiomatic-sh-ryo-tree -sss > /tmp/ryo_tree.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_tree /tmp/ryo_tree.api`   prints nothing (no line added by this bead)
- `cargo nextest run -p idiomatic-sh-ryo-tree --features fixtures`   passes, `allocations` included, counting through the one allocation counter
- `(cd crates/ryo && tm check)` with the tree-built tm: no finding under `crates/domain/idiomatic-sh-ryo-tree` from the rules that hold this crate: `no-local-timing` (no clock, allocator counter or span, `dhat` gone), `instruments-composed-at-edge` (no `profile_tools` in `[dependencies]`), `service-takes-instruments` (holds: `LocateService` has no `new`; the crate has no `<Concept>Service::new`)
- the callers' beads name the points this file assigns them: `git grep -n -E 'finished|writer|next_file|FileTree::default' /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/profiling-beads/`   finds each tree call above in a caller's Parts table
- gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`

## Not checked
- Whether the new `FileTree` builds its probes in `finished` (inside the caller's per-file point) or lazily on the first keyed read as build 139 does (finish.rs:1059); either way no tree point is placed.
- The callers' bead numbers and point names (outbound/language, languages, execute, project, screen) were not read; this file names the call each must measure.
- Whether the owner wants a kit even in a unit service with no measurable work (`LocateService`); this file says no (a held kit never called is hollow).
