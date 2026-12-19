# idiomatic-rust 0.1.19

Resolve local Rust module imports before classifying calls to a client library. Keep external aliases and ambiguous imports visible.

# idiomatic-rust 0.1.18

Places three interface-guardrail rules across production Rust code and contract fixtures: `no-unwrap-or-default@0.1.0` (no silent error/escape swallowing via `.unwrap_or_default()` or `Result::unwrap_or_default`), `no-ignored-port-params@0.1.0` (no `_`/`_name` ignored parameters in implementations of `interface.rs` traits), and `no-conditional-contract-test@0.1.0` (no one-armed `if` guarding assertions or fallible calls in `**/fixtures/contract.rs` or `**/fixtures/contract/**/*.rs`). Everything else is as in 0.1.17.

# idiomatic-rust 0.1.17

Places two rules on every Rust file but parser fixtures: `no-path-attribute` (no `#[path]` but the template conventions) and `executable-written-in-process` (an executable mode is set by an `executable.rs` child writer alone, so no launch fails with ETXTBSY). Everything else is as in 0.1.16.

## Moving up from 0.1.16

- Delete every `#[path]` that is not a template convention, and write every executable file through the crate's `executable.rs` child writer.

# idiomatic-rust 0.1.16

The merge of 0.1.15 and the 0.1.16 made apart (claude/int-batch and claude/tastemaker-layers): places `client-at-adapter@0.3.0`, which admits the command line's `languages` edge (the file the cli spec's `languages` template places) as it admits a composition: it links the language providers and hands them to the analysis factory; and everything 0.1.15 places. Nothing else changes. 0.1.15 is removed with this version.

# idiomatic-rust 0.1.15

Places `io-at-boundary@0.3.0`, which no longer exempts a benchmark linter's `host.rs`; nothing else changes.

## 0.1.14

The application's `import-directions` entry (`directions-application`) and `no-temp-in-use-cases` leave out the test roles of the grouped layout as they left out `*_test.rs`: a group's `test.rs` and every file beneath a `*_test/` directory (`service_test/<group>/test.rs`, its `fixtures.rs`). Every other rule that left out `*_test.rs` leaves out the same test roles too, `**/test.rs` and `**/*_test/**`, with the fixtures roles `**/fixtures.rs` and `**/fixtures/**` (except `fixtures-reach`, whose subject is the files the `fixtures` feature builds, which keeps reading fixtures). A production file whose name only looks like a test, `test_helpers.rs`, is still read. No rule that read `*_test.rs` before changes. Scenarios `production-service-turning-a-result-into-an-option-is-refused` and `group-test-turning-a-result-into-an-option-passes`. Scenarios `test-roles-of-the-new-layout-are-left-out` and `production-file-named-like-a-test-is-checked`. 0.1.13 is removed with this version, not kept as published: no lock names it, nothing has been released, and an unreleased version keeps no copy for compatibility.

Edited in place: places `repeated-string-literals@0.4.0`, which leaves out a string written where Rust admits only a literal (an attribute's arguments, a `cfg` predicate, an ABI): no constant can stand in for it.

Edited in place: the module file of a directory is `<dir>.rs` beside it, never `<dir>/mod.rs` (owner, 2026-11-11; `mod_module_files` denied by cargo-workspace 0.13.0); the scenarios name module files `<dir>.rs`.

Edited in place: `no-string-literals` treats a group `test.rs` as test code when `<dir>.rs` declares it gated (was `<dir>/mod.rs`), its scenarios in the `<dir>.rs` form; `test-names-nothing-beside`'s description no longer names `foo/mod.rs`; `module-declares` is placed at 0.2.0, whose help names one module-file form.

Edited in place: `test-names-nothing-beside` reads a namespace `foo_test.rs` with what the files beneath `foo_test/` name (scenarios `namespace-test-names-through-its-groups`, `namespace-test-whose-groups-name-nothing`); places `parallel-members@0.2.0`, which counts no file beneath a test role, and `client-at-adapter@0.2.0`, whose entry no longer excludes `**/adapters/**`, `**/factory.rs` and `**/composition.rs`: the rule admits them itself; the test-role, benches and `{apart}` excludes stay, and `**/schemas.rs` and `**/src/languages.rs` are no longer excluded (production files no entry needs left out).

Edited in place: `no-hardcoded-paths` no longer leaves out `**/fixtures.rs`, and `no-panicking-closure` and `no-sentinel-values` no longer leave out `**/fixtures.rs` and `**/fixtures/**`: the fixtures globs this version added to them are removed, since each reports nothing in fixtures, so reading them costs nothing. `directions-root` no longer lists `**/fixtures/**`, which cannot match its `**/src/*.rs` include.

Edited in place: `test-names-nothing-beside` no longer pairs a `tests.rs` with a `mod.rs` in its directory: the module file of a directory is `<dir>.rs`, so that join read nothing; `tests.rs` beside `<dir>.rs` stays paired.

Edited in place: `module-cycles` counts no edge written only inside `#[cfg(test)]` code (owner, checkpoint 336: "An edge written only inside `#[cfg(test)]` code is no part of a module cycle"). A written path or `use` tree inside an item whose `cfg` arguments are exactly `test`, as `decorates` reads them, is excluded by its file and span; `cfg(not(test))` and `cfg(any(test, ..))` code still counts. Scenarios `edge-only-in-cfg-test-code-is-no-part-of-a-cycle`, `test-only-import-is-no-part-of-a-cycle`, `production-edge-beside-test-code-still-closes-the-cycle` and `negated-test-cfg-edge-still-closes-the-cycle`.

Edited in place: `no-env-reads` is placed at 0.1.1, which reports a read inside a macro's arguments once, at the path, where the language reads those arguments as expressions as well as tokens; 0.1.0 is removed.

# idiomatic-rust 0.1.13

`directions-domain` forbids a domain to name the SDK's re-exports of the parse and project traits, `ParseUseCase as Parse` and `ProjectUseCase as Project`, in these spellings: the full path (`ryo::languages::Parse`, imported or written in a signature), the path through the module the house style imports (`use ryo::languages;` then `languages::Parse`), and a glob of the module (`use ryo::languages::*;`), which would bring the traits in unnamed. The patterns are `languages::Parse`, `languages::Project`, `*::languages::Parse`, `*::languages::Project` and `*::languages::\*`. The types beside the traits (`languages::ParseRequest`, `languages::ProjectRequest`, …) and `use ryo::languages;` itself stay open. Not covered: the module under another name (`use ryo::languages as l;` then `l::Parse`). 0.1.12 refuses a use case's `interface` module alias with the pattern `*::inbound::use_cases::*::interface`, which matches the import's target and so refuses the plain import too; here the plain `use ryo::languages;` must stay, and the target is `ryo::languages` whatever name it is bound to, so no pattern can tell the two apart (`*::Parse` and `*::Project` instead gave 98 false positives). No domain uses the alias form today (0 uses). The follow-up is a binding-name check in `import-directions`, a new version of that rule. The trait named bare after a glob is found at the glob itself. The SDK's `ryo::resources::languages::…` spelling is private to the SDK crate and unreachable from a provider. Everything else is as in 0.1.12, which forbids a domain to name a use-case trait by the paths `*::inbound::use_cases::*::interface::*UseCase` and any path ending `UseCase`, the `interface` module itself (`use …::interface as m;`) and a glob of it (`use …::interface::*;`), and `directions-root` forbids a crate's root modules (`src/*.rs`, `main.rs` aside) to name a use-case trait.
