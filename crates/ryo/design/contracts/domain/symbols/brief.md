DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M2 answers keep build 139's `answer::Words` inside the store's packed rows (decision 5); M12 each worker's dictionary is seeded with the declared words (decision 2); M13 a language keeps its per-file words and the store translates on lend (decision 3). Each is stated in the sheet's decision (its MOVE line) and the listing.
# Work order: domain/symbols (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: <id>            WORKTREE: <the new branch's worktree>
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-symbols
1. MOVE (moves.tsv, 38 rows: 3 path-only, 8 signature, 19 rewritten, 2 from b4210de05c, 6 left behind)
   2a207464c  language facts/types.rs BaseWords+BaseSet           -> lookup/frozen_dictionary/value.rs (FrozenDictionary)   signature
   2a207464c  language facts/types.rs FileWords+WordsEngine       -> intern/dictionary/value.rs (Dictionary)               signature
   2a207464c  language facts/service.rs file_words -> layer; clear_words -> clear; base_count -> base() (private);
              base_changed -> same -> BodyMatch (private); words_end -> Lookup::count; text -> Lookup::text; intern -> Intern::intern
   2a207464c  executor finish.rs:360-369 Run::sym, :379-381 Run::text; reader.rs:33-41 (reserved pushes) -> intern/, lookup/   rewritten
   b4210de05c engine/benches/vec/finish.rs 365-400 (Texts: byte buffer + HashTable<u32>), 457-464 (lookup_word)
                                                                   -> dictionary layout, Lookup::find -> TextLookup        from-branch (parked, no branch)
   new        TextId, TextBytes, TextCount, TextLookup, BodyMatch; Lookup, Intern; module files; value tests
   LEFT BEHIND executor Run's other fields and links/lower_symbol (to execute, operators), population.rs SharedWords/install
              (replaced by layer, no copy), answer::Words (decision 5), reader.rs public_words/symbol (execute)
2. BUILD TO api.txt (31 public lines above # NO LONGER PUBLIC: USE CASES 31). The built crate's generated listing must equal it.
   FrozenDictionary::same, Dictionary::base, BodyMatch are pub(crate).
3. MAY IMPORT: no Ryo crate. Outside: hashbrown, rustc-hash.
4. TESTS (tests.tsv, 16 rows): 7 restated (six layered-dictionary rows of language facts/service_test.rs, the absent-symbol
   test of executor pair_checks.rs), 9 new (layers agree below the frozen count, reserve survives freeze/layer, TextId scope,
   clear reuses ids, same by identity, foreign id panics, find never adds, Send/Sync, layout compile_fail).
   The four fixed-word rows stay in outbound/language with `fixed`.
5. PERF TO HOLD: rows 21 and 22 (TextId dense from zero, one text one id within the worker's layer: what the answer pages
   index); row 39 under decision 3 (A) (languages intern straight into the worker's layer, no translation); room for row 13
   (FrozenDictionary Send + Sync, Clone shares, layer per worker without a copy). A lookup hashes once and probes at most two
   tables. Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells: decision 3's bar, CPU on Python (four repos), TypeScript, Rust and Tastemaker at build 139 or better beyond noise
   (a miss is a perf bead on the intern probe, never a switch to option B); instructions per crate no more than +0.2%
   (gate-nocopy.md G1); the ten-worker wall column for row 13.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): FrozenDictionary shared by every worker, part of row 13's
   ten-worker wall gain (targets 0.276 / 0.842 / 1.090 / 1.668 s on fastapi / Django / pandas / dagster).
6. TASTEMAKER: crate-symbols, domain-symbols, internal-package-allowlist (symbols, allowed-packages = []);
   workspace rules static-domain-interfaces, no-cell-copies.
7. DONE WHEN:
   cargo public-api -p idiomatic-sh-ryo-symbols -sss > /tmp/ryo_symbols.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_symbols /tmp/ryo_symbols.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
   cargo nextest run -p idiomatic-sh-ryo-symbols   passes
   cargo test --doc -p idiomatic-sh-ryo-symbols   passes
   tail -n +3 $SHEETS/domain/symbols/tests.tsv | cut -f3 | while read n; do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-symbols || echo "MISSING $n"; done   prints nothing
   cargo clippy -p idiomatic-sh-ryo-symbols --all-targets -- -D warnings   passes
   cargo tree -p idiomatic-sh-ryo-symbols -e normal --depth 1   lists hashbrown and rustc-hash only
   (cd crates/ryo && tm check)   with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-symbols
   git grep -n -E '\b(BaseWords|FileWords|SharedWords|share_words|base_word_sym)\b' -- crates/ryo   prints nothing
   price-root-split.py by crate (gate-nocopy.md G1): ryo_symbols no more than +0.2%   (run by the integrator)
8. DO NOT: add `mint`, `lowered`, `hash`, `TextHash` or any item not on api.txt; seal Lookup/Intern; give either a default
   body or a dyn use; answer Option anywhere; return the empty text for a foreign id; share one frozen base across workers (M12: each worker's dictionary is seeded) or copy the frozen dictionary into a
   worker; remove a contract.
DECIDED: DECISIONS.md 3.2, accepted 29 Nov (owner: accept all picks for now): frozen dictionary plus a layer per worker
DECIDED: DECISIONS.md 3.4, accepted 29 Nov (owner: accept all picks for now): drop mint
DECIDED: DECISIONS.md 3.5, accepted 29 Nov (owner: accept all picks for now): answers keep a frozen dictionary of only the texts they name
```

`$SHEETS` is `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision, read with `git -C .. show "REV:PATH"`.
