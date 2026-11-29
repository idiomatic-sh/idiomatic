DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 6: the store translates a lent Symbol column (`Tables::write_filled` with execute's `WordMap`); execute builds the map from `Dictionary::base` and `FrozenDictionary::same`. Pick 8: both values keep the parked one-buffer form.
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.143, review.md): MOVE applied to the work order: `Dictionary::seeded` and `Dictionary::share` added (M12, the tip's `install`/`share_words`), `same`/`base`/`BodyMatch` public (M13, the tip's `base_changed`/`base_count` for the translating caller), answers out of this crate (M2); DECISIONS.md 3.6 (the private layout) is open and this work order follows its recommendation (A), the parked one-buffer layout.
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M2 answers keep build 139's `answer::Words` inside the store's packed rows (decision 5); M12 each worker's dictionary is seeded with the declared words (decision 2); M13 a language keeps its per-file words and the store translates on lend (decision 3). Each is stated in the sheet's decision (its MOVE line) and the listing.
# Work order: domain/symbols (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: ryo-fmx3.1.13.23.5.6            WORKTREE: /workspaces/ryo-build/symbols   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-symbols
1. MOVE (moves.tsv, 39 rows: 3 path-only, 8 signature, 23 rewritten (two land in the store: answer::Words), 2 from b4210de05c, 3 left behind)  [changed: REVIEW 29 Nov: I2: recounted; population.rs:12-35 now lands here] [changed: RECHECK 29 Nov: N22: + tests/allocations.rs, the last row]
   2a207464c  language facts/types.rs BaseWords+BaseSet           -> lookup/frozen_dictionary/value.rs (FrozenDictionary)   signature
   2a207464c  language facts/types.rs FileWords+WordsEngine       -> intern/dictionary/value.rs (Dictionary)               signature
   2a207464c  language facts/service.rs file_words -> layer; clear_words -> clear; base_count -> base() (public);
              base_changed -> same -> BodyMatch (public); words_end -> Lookup::count; text -> Lookup::text; intern -> Intern::intern
   2a207464c  executor finish.rs:360-369 Run::sym, :379-381 Run::text; reader.rs:33-41 (reserved pushes) -> intern/, lookup/   rewritten
   2a207464c  executor finish/population.rs:12-35 SharedWords, share_words, install -> Dictionary::share, Dictionary::seeded
              (intern/dictionary/value.rs; reserved marks kept; their callers closed_workers.rs:249, :267 are cross_file's)   rewritten
   b4210de05c engine/benches/vec/finish.rs 365-400 (Texts: byte buffer + HashTable<u32>), 457-464 (lookup_word)
                                                                   -> dictionary layout, Lookup::find -> TextLookup        from-branch (parked, no branch)
   new        TextId, TextBytes, TextCount, TextLookup, BodyMatch; Lookup, Intern; module files; value tests
   LEFT BEHIND executor Run's other fields and links/lower_symbol (to execute, operators), base_word_sym and the translation
              (packet.rs:107-120, its caller's: M13), answer::Words (to the store, M2), reader.rs public_words/symbol (execute)
2. BUILD TO api.txt (39 public lines above # NO LONGER PUBLIC: USE CASES 39). The built crate's generated listing must equal it.
   Nothing is pub(crate) from the listing.  [changed: REVIEW 29 Nov: A5: was 31 lines with same, base, BodyMatch pub(crate)]
   `seeded(words)` builds an own dictionary holding every word of `words` in order under the same number, each reserved word
   reserved (the tip's `install`), base the empty `FrozenDictionary`; `share(&self)` copies every word of `self` in order,
   each marked interned or reserved, into a new `FrozenDictionary` (the tip's `share_words`) and leaves `self` as it was.
3. MAY IMPORT: no Ryo crate. Outside: hashbrown, rustc-hash. Dev: idiomatic-sh-ryo-measure ([changed: RECHECK-SHARED 29 Nov: O3: no feature: `CountingAllocator` is in the crate proper; was with features ["fixtures"]])
   (`CountingAllocator`, the one counting allocator, settlement 4: tests/allocations.rs only), divan (the bench).
   [changed: RECHECK 29 Nov: N22, N36: the dev-dependencies of the allocation binary and the bench]
4. TESTS (tests.tsv, 18 rows): 7 restated (six layered-dictionary rows of language facts/service_test.rs, the absent-symbol
   test of executor pair_checks.rs), 11 new (layers agree below the frozen count, reserve survives freeze/layer, reserve and
   numbers survive share/seeded, TextId scope, clear reuses ids, same by identity, foreign id panics, find never adds,
   Send/Sync, layout compile_fail, intern_allocations_independent_of_n).  [changed: REVIEW 29 Nov: I3: the share/seeded row added]
   [changed: RECHECK 29 Nov: N22, F3: the allocation test at N and 4N words added (profiling.md section 6.2), alone in tests/allocations.rs]
   The four fixed-word rows stay in outbound/language with `fixed`.
5. PERF TO HOLD: rows 21 and 22 (TextId dense from zero, one text one id within the worker's seeded dictionary, never
   cleared: what the answer pages index); row 39 as build 139 has it (M13: the caller translates a lent Symbol column through
   the word cache, reading `base().count()` and asking `same` once per column); room for row 13 (FrozenDictionary Send + Sync,
   Clone shares, `layer` without a copy; not used by workers in this build, M8/M12). A lookup hashes once (FxBuildHasher, as
   `Run::sym`) and probes one table in a seeded dictionary, two in a file's layer (as `facts::intern`).
   [changed: REVIEW 29 Nov: F4: was row 39 under decision 3 (A) and a layer per worker, both withdrawn by MOVE] Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: CPU on Python (four repos), TypeScript, Rust and Tastemaker at build 139 or better beyond noise (Tastemaker the
   floor only); peak memory on the same cells; the ten-worker wall column on the eight benches; instructions for ryo_symbols no
   more than +0.2% (gate-nocopy.md G1); allocator calls per bench no more than +0.5% (G3). A miss is a perf bead on this crate.
   EXPECTED IMPROVEMENTS this crate carries: none of its own in this build. gate-outcome.md's row-13 line (the frozen prepared
   set shared by every worker: ten-worker wall targets 0.276 / 0.842 / 1.090 / 1.668 s on fastapi / Django / pandas / dagster,
   fastapi prep 1.637 -> 0.351 CPU-s) still names this crate, but mechanisms.md M8 and M12 make it a later perf iteration, so
   the ten-worker wall cells hold the bar (build 139 beyond NF) and nothing is OWED here (review.md: Needs other crates).
   [changed: REVIEW 29 Nov: F4: was "FrozenDictionary shared by every worker, part of row 13's gain" and decision 3's bar]
6. TASTEMAKER: crate-symbols, domain-symbols, internal-package-allowlist (symbols, allowed-packages = []);
   workspace rules static-domain-interfaces, no-cell-copies.
7. DONE WHEN:
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-symbols --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-symbols -sss > /tmp/ryo_symbols.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_symbols /tmp/ryo_symbols.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo nextest run -p idiomatic-sh-ryo-symbols --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo test --doc -p idiomatic-sh-ryo-symbols --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      tail -n +3 $SHEETS/domain/symbols/tests.tsv | cut -f3 | while read n; do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-symbols || echo "MISSING $n"; done   prints nothing
      cargo clippy -p idiomatic-sh-ryo-symbols --all-targets -- -D warnings   passes
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo nextest run -p idiomatic-sh-ryo-symbols   passes
      cargo test --doc -p idiomatic-sh-ryo-symbols   passes
      cargo tree -p idiomatic-sh-ryo-symbols -e normal --depth 1   lists hashbrown and rustc-hash only
      (cd crates/ryo && tm check)   with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-symbols
      git grep -n -E '\b(BaseWords|FileWords|SharedWords)\b' -- crates/ryo   prints nothing  [changed: REVIEW 29 Nov: F1: `share_words` and `base_word_sym` dropped from the pattern: under M12/M13 the translation cache and the closed workers' seed stay with their callers]
      for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 $E/build/one-engine/scripts/price-root-split.py $TAG || echo "BREACH $p"; done   prints a CRATE ryo_symbols line within +0.2% for each project and no BREACH line ($TAG: the integrator's price-line-run.py tag, gate-nocopy.md G1; run by the integrator)  [changed: REVIEW 29 Nov: I1, I4: was prose]
8. DO NOT: add `mint`, `lowered`, `hash`, `TextHash` or any item not on api.txt; seal Lookup/Intern; give either a default
   body or a dyn use; answer Option anywhere; return the empty text for a foreign id; give a worker's run dictionary a frozen
   base under it (M12: `seeded` copies, its base is empty); make one `Dictionary` both a file's words and the run's; remove a
   contract.  [changed: REVIEW 29 Nov: was "or copy the frozen dictionary into a worker", which `seeded` does by M12]
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/3-symbols.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: none: **takes no `I: Instruments`.** `Intern` and `Lookup` are crossed per token (`intern`, `find`, `text`, `count`): no point (B rule 4). The value calls that do real work once per worker, file or phase (`seeded`, `share`, `freeze`, `clear`, `layer`) are made by services that hold the kit (execute, project, outbound/language, lint), and a point at that call site measures exactly that span. Holding a kit in `Dictionary` would put a type parameter on the one value every language, operators' `prepare`, programs' `bind` and the screen are lent per call (`&mut Dictionary`), for no reading a caller's point does not give. Below the callers' points `ryo_symbols` is measured out of process by crate (Callgrind `CRATE ryo_symbols`, allocator calls). (its once-per-file work is called by services that hold the kit, which place the point at the call)
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      `Intern::intern` (`Run::sym`, the language's `intern`): none: per-token
      `Intern::reserve` (the absent word, each unresolved name): none: per-token
      `Lookup::find` (the one probe, never adds): none: per-token
      `Lookup::text` (a number's text back): none: per-cell
      `Lookup::count`: none: per-token
   SWAPPABLE PARTS: swap the dictionary's layout (a per-file arena, a frozen base with a layer per worker) -> already: callers take `&impl Lookup` / `&mut impl Intern`, and both shapes are on the listing (`seeded` and `l
   OWNS: none
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public values (`FrozenDictionary::default`, `Dictionary::seeded`, `FrozenDictionary::layer`; no `new` takes a kit: the crate takes none): one bench per method of `Intern` (`intern`, `reserve`) and `Lookup` (`count`, `find`, `text`) and per value call (`layer`, `same`, `base`, `clear`, `freeze`, `seeded`, `share`), over N and 4N words, each printing ns-per-element, ns-per-element-4n, growth-percent [changed: RECHECK 29 Nov: N36: every public use case and value method covered; was `intern`, `find`, `freeze`, `seeded`]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: nothing in [dependencies] (the crate takes no kit); dev only: idiomatic-sh-ryo-measure (CountingAllocator, item 3; no feature: it is in the crate proper) [changed: RECHECK-SHARED 29 Nov: O3: was with features ["fixtures"]]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-symbols --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_symbols --by-crate --observers all --out /tmp/ryo_symbols-profile   exits 0 and writes /tmp/ryo_symbols-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/symbols && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_symbols-profile --crate ryo_symbols   prints nothing
DECIDED: DECISIONS.md 3.2, accepted 29 Nov, withdrawn by MOVE 29 Nov (mechanisms.md M12): each worker's dictionary is seeded (`Dictionary::seeded`), no frozen base under it
DECIDED: DECISIONS.md 3.3, made 28 Nov, withdrawn by MOVE 29 Nov (mechanisms.md M13): two dictionaries as build 139; the caller translates a lent column
DECIDED: DECISIONS.md 3.4, accepted 29 Nov (owner: accept all picks for now): drop mint
DECIDED: DECISIONS.md 3.5, accepted 29 Nov, withdrawn by MOVE 29 Nov (mechanisms.md M2): answers keep build 139's `answer::Words` in the store
```

`$SHEETS` is `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`; `$E` is `/workspaces/ryo-poc-evidence/next`. Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision, read with `git -C .. show "REV:PATH"`.
