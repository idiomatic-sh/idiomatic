# Ryo enforcement and performance plan

The stack stays open. Open one ready PR per issue and check it against its parent. Keep its implementation, tests, documentation, evidence and review fixes together as commits on that PR. Use a new PR for a separate issue. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

Update the [Tastemaker feedback log](TASTEMAKER.md) when a batch exposes a tool or template defect or a recurring manual step. Fix bugs immediately and save usability improvements for after Ryo.

## Exit criteria before performance work

1. Lock the workspace and six crate specs, including generated factories, public contracts, test and replay obligations. Keep Ryo’s manifest limited to workspace discovery, shared rules, spec assignments and necessary fixture boundaries. Discover instances from layout. Record the per-rule and per-crate baseline before migrating production code.
2. Migrate all crates through those checks. Require **zero findings and zero suppressions** across Ryo. Run the full Asymptote suite locally and verify the same required checks on each PR. A clean diff or an unchanged count does not satisfy this gate.
3. Prove the actual production path uses edge-selected dependencies and instruments. Verify each component replay against an independent expected result and prove incorrect answers fail. Exercise whole-program time, CPU and memory attribution. Record what each gate protects and what remains unverified.
4. Verify the seven workloads, including the full 418-rule Ruff cases, fast and one-file checks. Resolve reference disagreements before claiming parity. Establish quiet one- and ten-worker baselines, then evaluate #194, #195 and #196 separately on the updated stack.

## Parallel migration across all 25 crates

Once the specs and baseline are verified, assign independent crate changes to agents in separate worktrees. Start with the shared contracts and the first independent consumers. Keep the available agents busy by splitting large families by crate and taking the next unblocked crate as each finishes. Publish each shared signature once before changing its callers.

| Scope | Crates | Ownership |
|---|---:|---|
| Kernel | 8 | Tree, symbols, relations, table interface, RyoQL, plan, programs and operators |
| Adapters | 4 | Store, column pool, engine and shared language interface |
| Providers | 9 | CSS, Go, HTML, JSON, Markdown, Python, Rust, TOML and TypeScript |
| Workflows | 2 | Query and validate |
| Edges | 2 | CLI and SDK |

The integration owner coordinates shared contracts, workspace files, edge wiring and the PR stack. One agent owns each changed path at a time. Agents use the same scaffolds and run scoped TM, Asymptote, behavioral tests and replays for their changes. Integrate by dependency order and run the full workspace checks on the combined revision. Record findings, suppressions, replay evidence, Opus review and CI separately for each batch. Keep PRs scoped to issues and avoid duplicate full builds on this machine.

## Enforcement checkpoint

**Operator allocation isolation.** The [TM workflow](https://github.com/idiomatic-sh/idiomatic/pull/1031) documents one integration scan per stable batch, product and repository scopes and full CI per PR. The operator suite intermittently reported retained bytes in different cases with default parallelism. An initial failure poisoned the shared lock and masked the other six results. Running serially passed. Each case now reruns itself in its own single-thread child. The parent serializes child processes and preserves measurement output. Opus review prompted the peak-memory and output safeguards.

**Local evidence.** On `d4b075898`, five seven-thread runs passed all seven cases each with unchanged limits. Strict Clippy passed for the allocation target. A deliberately missing child name exited successfully with zero cases, which the parent rejected. Full integration and remote CI remain pending. The last full architecture count is unchanged until the integrated scan completes.

**Worker-owned table and syntax services.** The [integrated checkpoint](https://github.com/idiomatic-sh/idiomatic/tree/012255476) builds on [#1029](https://github.com/idiomatic-sh/idiomatic/pull/1029). Store, table and syntax operations use the worker's selected resources. CLI and SDK choose the column pool and instrumentation. The pool is a separate adapter, discovered by the existing crate pattern. The table below tracks 25 crates at `012255476`.

**Local comparison.** Against 9,880 findings on the preceding batch, the first integrated TM scan at `dc48418ae` removed 682 and added 856 for 10,054 active and 30 suppressed. The table interface and column pool have zero findings. Tree has six. After the provider and worker ownership fixes, the scan at `012255476` removed 683 and added 851 against the preceding batch, for 10,048 active and 30 suppressed. Operators added 297 dependency-parameter findings alone. The worker's file buffers implement a store contract, so operations taking those buffers now expose their dependency on the store. Separate the selected store from passive scratch. Check visibility before treating unrelated data with the same name as a service.

**Defects and review.** Opus review and focused tests caught incorrect spare accounting after an index clone, premature capacity release before a worker dropped its buffers, invalid classification transitions and a successful visit without the worker core. Regression checks cover retained capacity, drop order, the classification state machine, isolation of the concrete storage and the refused visit. Engine audit passed 4,172 checks and the single-sample run passed 3,992. Table and store passed 3,997 replay checks and 24 measurements. All nine providers passed allocation and conformance tests. Local verification passed 3,212 tests and doctests in 110 harness summaries, strict all-target workspace Clippy, formatting and the Asymptote formatting and Clippy tools. TM validated 395 definitions. The repository check caught missing release group and changelog entries for the pool. It passed after both were added. The full architecture check is red. Remote CI and full workload comparisons remain unverified.

**Injected symbol operations.** Published base [#1028](https://github.com/idiomatic-sh/idiomatic/pull/1028). The previous baseline was the local full scan at `f9dee11e3`. Active findings fell from 9,973 to **9,880**, with 30 suppressions unchanged. Exactly 255 prior findings cleared and 162 appeared at changed call sites. Symbols passed with zero findings and zero suppressions. The remaining 23 crates include test support placement, worker wiring and other existing obligations. Keep the migration open.

**Verified locally.** All 395 TM definitions and the locked all-target workspace build passed. The combined CLI, SDK, engine, query and symbols run passed 636 tests and doctests. The engine passed 11,502 checks, query 9,412 and symbols 686, including growth collection. Asymptote formatting and Clippy passed. After moving the two TypeScript recorder assertions into the provider case table, all 95 provider tests and strict Clippy passed. The final full scan removed exactly the two test-shape findings without additions.

**Review and caller changes.** Opus review found an operator contract that rebound the default Rows case. A test now detects substitution of the selected payload. Direct dictionary reads keep their measurements, while snapshot serialization uses its internal membership probe. The SDK now takes an explicit recorder even for silent operation. See the [migration example](specs/sdk.md#migrating-existing-sdk-callers). Production providers still depend on the language contract alone.

**Remote checks and next batch.** Ryo CI on [#1025](https://github.com/idiomatic-sh/idiomatic/pull/1025) reported four public API failures and two timing failures across 1,596 named captures. Ryo jobs for #1026–#1028 were still running. The separate table, store and tree integration must update its remaining engine, query and edge consumers, then repeat the checks. No performance claim or baseline update.

**Query benchmark isolation.** Published base [#1027](https://github.com/idiomatic-sh/idiomatic/pull/1027). The report rejected a provider name as a batch size. Real stock-worker tests also reproduced unrelated operations entering a single scheduled pair, including a provider without arguments. Keep the strict report and run the five provider groups separately, with their original names and the requested sample count. The default run passed 9,408 checks, all four growth measurements and all five provider groups. The three worker tests, a five-sample growth run, the paired-only run, two scheduled stock requests, formatting and Clippy passed locally. Opus review exposed the argument-free case. Strict Clippy also caught ordinary warnings outside the repository’s deny-level report. The replay library and stock worker passed 76 unit and three integration tests with paired inputs, plus strict all-target Clippy on the runner and strict Clippy on the query bench. The repository gate rejected the new provider test module until the runner spec owned it. The root spec now requires both registrations and the module link. Removing either registration or disconnecting the provider fails a native scenario. These checks establish collection correctness only.

**Local migration snapshot.** The first integration at `081d75699` passed a locked all-target workspace check. A full TM comparison removed 255 findings and added 165, leaving 9,883 and 30 suppressions. All 81 symbols findings cleared. Provider test placement, edge dependencies and other new findings need resolution. These results are outside the published table. Ryo CI was still running on #1025–#1027 at this checkpoint.

**Shared service behavior.** Published base [#1026](https://github.com/idiomatic-sh/idiomatic/pull/1026). With the revised rule, the local full scan fell from 9,976 to **9,973 findings** and held at **30 suppressions**. Three Rust file-view operations now have verified shared tests. No new findings appeared. All 395 TM versions validated. Opus review prompted sibling-file shadowing checks and explicit expected results in positive cases. The checker count already selects top-level functions.

**Work in parallel.** The worker migration remains outside those counts. The engine passed 11,502 checks after binding the literal preparer to the worker’s measured dictionary. Query tests and strict Clippy pass locally. The query load replay still reports a symbol probe on a miss. The growth report also receives unexpected provider rows. Resolve and verify both independently before accepting the migration.

**Remote checks.** Ryo CI failed on #1021–#1024, including public API checks on the default and all-feature builds. Component timing also failed on #1022 and #1023. Ryo jobs on #1025 and #1026 were still running at this checkpoint. Keep the checks enabled and recheck after integration.

**Construction of associated results.** Published base [#1025](https://github.com/idiomatic-sh/idiomatic/pull/1025). The final full scan removed only the report on Python’s inventory resolver. Ryo went from 9,977 to 9,976 findings and kept 30 suppressions. Opus found additional ways to hide inputs or create the same output without a receiver. The corresponding negative scenarios failed before the fixes. All 395 asset versions now validate and the migrated store, table, pool and tree have zero construction findings in the focused check. This is an asset change. No Ryo implementation edits are included.

**Parallel work, outside the published baseline.** All nine language providers passed 553 unit tests and provider Clippy checks. The CLI and SDK passed 120 tests and five doctests on the local symbols migration. Engine and query test targets still require caller updates. [#1020 CI](https://github.com/idiomatic-sh/idiomatic/pull/1020/checks) reported eight timing failures across 1,596 component comparisons and four failures in the consumer and signature checks with default and all features. Keep these gates enabled and verify on the integrated tree.

**Associated handles and mutable scratch.** Published base [#1024](https://github.com/idiomatic-sh/idiomatic/pull/1024). Opus identified an unchecked second producer and an insufficient single observation. Both prompted negative cases. A scan of the unchanged Ryo tree exposed 54 additional reports across 27 files when the selector guard was also applied to ordinary commands. After correcting its scope the full rerun matched all 9,977 baseline findings by path, rule and message, with 30 suppressions. All 395 versions validate. The reduced table and store workspace matched all 497 published findings before substitution. The migration snapshot had zero findings and zero suppressions in table and column pool, and 131 findings in store at that checkpoint. These changes are still on local and backup branches. SDK tests and edge integration are tracked separately from the asset baseline.

**Binding replay services.** Published base [#1023](https://github.com/idiomatic-sh/idiomatic/pull/1023). A case can now receive the service returned by an opaque factory. The runner builds it with a fresh recorder before measurement and independently for each wrong-answer challenge. Tests reject disconnected recorders on either run, preparation failures and a second input type on the same selector. Local verification passed 75 unit tests, two integration tests, two doctests, strict Clippy, 323 root asset versions and the root TM scan with no suppressions. A scratch scaffold passed with all 48 files. In separate migration worktrees, store passed 2,756 replay checks and column pool passed 488. These counts measure checks, not distinct operations or clean crate scans. Continue on wiring and contract evidence before performance work.

**Mixed service contracts.** Published base [#1022](https://github.com/idiomatic-sh/idiomatic/pull/1022). The local table migration fell from 129 findings to 14, then to nine with the standard hash correction and zero with the mixed contract fix. This is a focused scan of unpublished code. The full unchanged Ryo tree still has 9,977 findings and 30 suppressions with the mixed proof, with no change in finding paths, rules or messages. Opus suggested challenging multi-output calls. The additional failing fixture reproduced an unchecked second mutation. The tightened rule rejects it, all 395 versions validate and the focused table check remains clean. Remote Ryo jobs on the prior PRs were still running at this checkpoint. Continue with service binding in the replay harness and the kernel migrations.

**Domain test scaffolding.** Reproduced the invalid `--set subject` instruction on the published TM 0.1.8 CLI. The diagnostic now gives the working command from the affected crate directory. On both the domain and adapter fixtures, it generated the contract suite, allocation suite and their two module files. Repeating the command preserved all edits. Four affected specs and all 395 definitions validated. The change affects diagnostic help only. The last integrated baseline remains 9,977 findings and 30 suppressions.

**Standard hash protocol on 9c94d3c76.** [#1021](https://github.com/idiomatic-sh/idiomatic/pull/1021) carries the hash correction. TM classified the accumulator Rust supplies to a hash implementation as an injected collaborator. The shared Rust rule now resolves the implemented trait, method and accumulator bound. The focused test failed before the correction and passed afterward. Custom implementations, unrelated methods and additional collaborators still fail. The change propagates through the Rust and workspace specs.

The integrated scan removed precisely nine findings across table interface (5), RyoQL (2), operators (1) and relations (1). All nine locations were standard hash methods. No new findings or changed suppressions. All 395 definitions passed. The table below reflects this scan. Production code is unchanged.

[The consumer pin update](https://github.com/idiomatic-sh/idiomatic/pull/1020) is published. The symbols, table and store migrations remain local. Publish each verified migration with the required consumer updates. Keep the store’s independent pool behind its own adapter contract so callers can choose the pool without naming its implementation.

**Release verification on 3020ad6da.** [Ryo 0.2.3](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-ryo-v0.2.3) and [TM 0.1.8](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-tastemaker-v0.1.8) shipped. Both installed Linux ARM64 archives matched the release checksums and GitHub digests. All nine TM manifests now require 0.1.8. The [feedback log](TASTEMAKER.md) has six verified tool fixes and 68 verified asset fixes. Requested improvements remain separate.

| Check | Verified result |
|---|---|
| Published binaries | The Ryo CLI returned the exact eight diagnostic paths and spans across four scenarios. The original query and its control each returned 0, 4, 0 and 4 findings across the four TM scenarios. All 32 edits agreed with clean scans, up from 26. |
| Definitions and workspace checks | All 395 Ryo definitions validated without cached proofs. All eight other pinned roots validated. The repository root had zero findings and zero suppressions. Running `asymptote check --tool tastemaker` passed in both the Asymptote and Tastemaker projects. |
| Local Ryo baseline | 9,986 findings and 30 suppressions across 24 crates. No changes by path, rule, message or multiplicity from #1017. The new checker is verified. Ryo still fails the architecture gate. |
| Focused checks | Repeating all 24 isolated scans on 0.1.8 again lost 417 entries and added 1,676. Only symbols and the table interface matched exactly. Their combined scan also matched all 210 target findings. Disconnecting a test, restoring it, removing its file and restoring it again gave identical warm and fresh results. Only use a reduced workspace after comparing its results with the full scan. |
| Remote Ryo checks | [#1016](https://github.com/idiomatic-sh/idiomatic/actions/runs/49456484508/job/152242813164), [#1017](https://github.com/idiomatic-sh/idiomatic/actions/runs/49457081805/job/152244837910) and [#1018](https://github.com/idiomatic-sh/idiomatic/actions/runs/49465589647/job/152273222416) failed TM and public API checks. Timing flagged 6, 29 and 17 measurements respectively across 1,596 captures in each run. Keep these distinct from the green tool release checks. |
| Next | Migrate symbols and the table interface independently. Coordinate the store adapter with the table interface. Keep performance tuning paused. Track remote results on [#1020](https://github.com/idiomatic-sh/idiomatic/pull/1020). |

**Provisional local checks on c8167cef2 with TM 0.1.7.** For each of the 24 crates, copy its files, workspace metadata, member manifests, locks, definitions and proof fixtures to a disposable Git repository. Compare only that crate's findings and suppressions to the full report by path, rule, message and multiplicity. Across the 24 separate scans, 417 entries disappeared and 1,676 appeared when other crate sources were absent. Among the 22 mismatches, TypeScript lost two and gained two while keeping the same total of 328.

Only symbols (81) and the table interface (129) matched exactly. A third scan with both crates present also matched all 210 entries. In that copy, disconnecting the symbols crate’s history test module added two findings. Removing its file separately triggered the required-file check and 12 other reports. Restoring each change reproduced the baseline. Cached and fresh scans agreed on all four edits (disconnect, restore, remove, restore). Cached checks took 1.29–1.52 seconds and fresh checks took 8.98–9.48 seconds. For the other 22 crates, include missing dependencies and verify the comparison or iterate with focused tests. Use a full integrated scan for every migration count.

**Release and CI evidence.** The full scan on [#1017](https://github.com/idiomatic-sh/idiomatic/pull/1017) matched the preceding 9,986 active and 30 suppressed findings, including multiplicities by rule, path and message. TM 0.1.7 reproduced six stale results in 32 edits and failed the four-scenario cross-file query while its control passed. [#1015](https://github.com/idiomatic-sh/idiomatic/actions/runs/49455751287) passed remote CI.

| Run | Observed result | Follow-up |
|---|---|---|
| [Ryo 0.2.2 macOS first attempt](https://github.com/idiomatic-sh/idiomatic/actions/runs/49435664218/job/152171832175) and [retry](https://github.com/idiomatic-sh/idiomatic/actions/runs/49435664218/job/152213537337) | The physical plan growth test failed in test-core and then test-default. Both logs omit the ratio. | Leave 0.2.2 unpublished. Preserve the growth threshold. |
| [Ryo 0.2.3 maintenance PR](https://github.com/idiomatic-sh/idiomatic/actions/runs/49444226449) | All 15 jobs passed on bdd39dce. The commit fixes edit invalidation and cross-file projections. The growth test is unchanged. | The earlier failure remains unexplained. The [publication run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49457608077) and installed executable verification passed. |
| [#1012](https://github.com/idiomatic-sh/idiomatic/actions/runs/49452717169/job/152230078497), [#1013](https://github.com/idiomatic-sh/idiomatic/actions/runs/49454353898/job/152235662357) and [#1014](https://github.com/idiomatic-sh/idiomatic/actions/runs/49454881553/job/152237425584) | Linux failed TM and public API checks on each PR. The timing gate flagged 2, 53 and 20 measurements respectively across 1,596 captures. Planning growth also failed on #1014. The runner named the test and preserved both streams. Only eight of the 20 timing pairs were visible. | The Rust sources, Cargo inputs and timing driver were unchanged. Keep all gates and thresholds intact. Retain all timing pairs in the CI evidence. |

**Timing controls on c8167cef2.** The local CI driver compared the same revision in two worktrees with separate optimized builds. Three runs over 192 Python and 145 query captures flagged 0, 0 and 4 Python measurements and 0, 8 and 8 query measurements. Both wall and thread CPU clocks can flag the same operation and nested measurement. Three more runs sharing one checkout and build directory passed. The two sets differ in checkout and build paths, so they do not isolate a cause. Inspect both before attributing a failure to a source change.

The unchanged planning growth test failed 2 of 50 local debug runs. The median wall ratio was 4.06× and the maximum was 16.42×. Pinned to CPU 4, the same executable passed 50 of 50 with a 4.07× median and a 4.17× maximum. This does not diagnose the remote failures. Preserve the strict 8× threshold.

- [ ] Retain all timing pairs and both planning clock ratios in downloadable CI logs. Verify on a failing job.
- [x] Recheck the isolated comparisons with the official TM 0.1.8 binary. See the release results above.

**Standalone port contracts.** Before this change, an independent port accepted an active fake test calling another port’s checker. Placing the existing contract rule directly on the discovered fake and test fixed both negative controls. All 11 existing workflow port fakes passed. In a generated workflow, switching only the archive fake to the catalog checker raised exactly one finding on the archive fake. The archive and catalog adapter tests both passed the contract check once the scaffold import blanks were filled.

The focused port, Nu-Hex and workflow checks passed, followed by 395 validated definitions and the four scoped Asymptote checks. Opus reviewed ownership, duplicate diagnostics and the negative fixture. This batch has focused evidence. The [last integrated scan](https://github.com/idiomatic-sh/idiomatic/pull/1016) remains 9,986 active and 30 suppressed. Repeat the full comparison with the published tools. Keep production work paused for the engine and TM release checks.

**Provider adapters and migration inventory.** Three provider selections now generate all four files and preserve edits. Both direct and parent selections passed. The 25 non-syntax adapters contain 56 active methods. Of these, 29 measure work, nine return constant metadata, and 18 in 16 adapters still need measurement. Python accounts for seven, TypeScript for six and Rust for five. Opus review prompted the per-method check and a regression with a measured sibling.

TM 0.1.7 validated 395 packages after two specialized specs were replaced by the common provider spec. Six fresh designs preserved all 280 files on a second generation. Asymptote 0.2.4 passed the four scoped repository checks. [#1013](https://github.com/idiomatic-sh/idiomatic/pull/1013) has 9,953 active findings and 30 suppressed. [#1014](https://github.com/idiomatic-sh/idiomatic/pull/1014) added the 18 missing measurements and removed no findings, bringing the count to 9,971 with 30 suppressed.

**Migration order.** Cargo metadata confirms that symbols and the table interface have no production dependencies on other Ryo crates. They can migrate independently once the gates clear. Tree and store depend on table. Preserve the shared contracts when integrating the next callers. Track active counts, suppressions and clean crates after each batch.

**Provider test support.** The support root, relation registry, expected reading types and provider factory tests now have shared declarations in generation and validation. Checking the nine real provider root tests in a complete scenario exposed the Python case-table gap. Removing the required case rule or runner rule separately broke the native negative scenario. Opus reviewed the declarations and control cases.

Local TM 0.1.7 validated 395 packages. Across the six designs, repeating scaffold generation preserved 280 files including edits to 20 factories. A filled shared expectation compiled with warnings denied and an edited span failed. The following table covers the combined local workspace scan with these changes. Asymptote 0.2.4 passed EditorConfig, merge-conflict, typos and Taplo. [#1015](https://github.com/idiomatic-sh/idiomatic/pull/1015) documents the focused check and coordinated full scan. The two cold definition checks took 2.97 seconds together. A cached repeat took 0.06 seconds. The last published tool releases are tracked separately from asset verification.

| Area | Crate path under `crates/` | Active | Suppressed |
|---|---|---:|---:|
| Adapters | `engine` | 1,389 | 9 |
| Adapters | `languages/interface` | 810 | 10 |
| Adapters | `kernel/table/adapters/store` | 45 | 0 |
| Adapters | `kernel/table/adapters/column_pool` | 0 | 0 |
| Edges | `edges/sdk` | 579 | 3 |
| Edges | `edges/cli` | 346 | 2 |
| Kernel | `kernel/operators` | 2,492 | 5 |
| Kernel | `kernel/plan` | 590 | 0 |
| Kernel | `kernel/ryoql` | 313 | 0 |
| Kernel | `kernel/programs` | 169 | 0 |
| Kernel | `kernel/relations` | 163 | 0 |
| Kernel | `kernel/table/interface` | 0 | 0 |
| Kernel | `kernel/tree` | 6 | 0 |
| Kernel | `kernel/symbols` | 0 | 0 |
| Providers | `languages/adapters/python` | 1,017 | 0 |
| Providers | `languages/adapters/rust` | 591 | 0 |
| Providers | `languages/adapters/typescript` | 331 | 0 |
| Providers | `languages/adapters/go` | 265 | 0 |
| Providers | `languages/adapters/toml` | 93 | 0 |
| Providers | `languages/adapters/html` | 90 | 0 |
| Providers | `languages/adapters/css` | 81 | 0 |
| Providers | `languages/adapters/markdown` | 65 | 0 |
| Providers | `languages/adapters/json` | 19 | 0 |
| Workflows | `workflows/query` | 558 | 1 |
| Workflows | `workflows/validate` | 36 | 0 |
| **Total** | **22 crates with remaining work** | **10,048** | **30** |

The original inventory had 15,251 findings. Before the asset work the [same production sources](https://github.com/idiomatic-sh/idiomatic/commit/5cebd2ec9) had 8,289. The checks have changed since then. These are diagnostic counts across 1,634 reported paths. They cannot measure percentage of engineering work completed. The 311 directories with a shared service declaration finding contain 5,960 findings across all rules.

Keep the production refactor paused until the released binaries pass the reproductions and the remaining asset verification is complete. Then migrate shared contracts and factories first, split independent owners across agents, and compare each scan against its immediate parent. Keep the full workspace and suppression gates.

**Provider syntax comparisons.** A comment-only comparison file and a comparator discarding both inputs previously passed. TM now requires the canonical oracle declaration and checks that the comparator uses both inputs. Opus review prompted tests for shadowing and nested helper reads. The combined rule and template rejected all three unconditional-success production helpers (Markdown, Python and TypeScript). HTML compares against a pinned reference under the name `against`. Its only new finding is the canonical name. Retain its independent comparison when renaming the function and updating the caller.

All 397 packages validated locally. Ryo moved from 9,949 to 9,953 active findings with 30 suppressed. Across six fresh designs the second generation preserved all 280 files, including edits to 20 factories. Asymptote passed the four scoped repository checks. [#1012](https://github.com/idiomatic-sh/idiomatic/pull/1012) passed its repository, pull request, Tastemaker and Asymptote jobs. Its Ryo Linux job was still running at the checkpoint. Neither engine patch has been published. The production migration remains paused.

**CLI commands and SDK entries.** Each edge operation now requires its own port, implementation, constructor and composition. Two completed operations passed and 16 altered declarations failed. Opus raised questions about qualified and mismatched implementations, Send bounds and Result wrappers. All eight probes failed as required under the combined specs. Both documentation examples compiled with warnings denied, ran and rejected private imports with E0603.

TM 0.1.7 validated 397 packages. The full Ryo scan rose from 9,914 to 9,949 active findings with 30 suppressed. The 35 additional findings comprise 15 SDK service declarations, 10 command declarations, six composition violations and four missing command composition declarations. No production code changed. Remote checks and published releases are tracked separately.

**Optional collection and vocabulary factories.** The parent scaffold now writes executable member factories for domain and adapter crates. The catalog still emits declarations only. Rendering a second time preserved authored factories and added no files. An Opus review prompted checks for duplicate placement. A custom provider concept now has one factory plus separate factories for the walk and project readers. Adding each CSS vocabulary service to a fresh provider wrote only its own missing factory. The five targeted definitions and all 395 active definitions passed. The workspace scan moved from 9,912 to 9,914 findings, exactly two additional missing factories in CSS, with 30 suppressions unchanged. The specialized adapter scaffold defect is tracked separately in the [ledger](TASTEMAKER.md#asset-bugs).

**Hosted checks.** [#993 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49437791975) and [#995 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49439386860) reported component timing failures and public boundary failures with default and full features. The first run flagged CLI row rendering and Rust manifest parsing. The second flagged Django query counters. Both compared 1,596 component captures. Keep the timing evidence open pending controlled reruns. No baselines changed.

**Combined workspace evidence after [#1008](https://github.com/idiomatic-sh/idiomatic/pull/1008), [#1009](https://github.com/idiomatic-sh/idiomatic/pull/1009) and the public error fix.** TM 0.1.7 found 9,912 active findings and 30 suppressions. Compared with [#1004](https://github.com/idiomatic-sh/idiomatic/pull/1004), the full difference is 98 newly detected concrete selections in 34 files, 64 missing syntax declarations in eight providers and one cleared false positive in JSON. No product sources changed. The architecture gate remains red.

| Local view | Result |
|---|---|
| TM SARIF | 9,942 records including 30 suppressed |
| Asymptote 0.2.4 SARIF | 9,884 new and 58 unchanged. All current records match TM by rule, path, line, column and message. Of the 30 suppressions, 11 are new and 19 unchanged. |
| GitHub formatter | 10,251 error annotations include 367 resolved baseline entries. These still require baseline cleanup. No lock was adjusted. |

All 58 recorded asset defects have local checks. Broader generation coverage in [update 28](TASTEMAKER.md#verification-for-asset-update-28) remains partial. Keep the refactor paused for the published tool verification.

**Runner and release evidence.** Asymptote 0.2.4 passed EditorConfig, merge-conflict, spelling and Taplo checks locally. Isolated failed commands verified GitHub annotations for a named JUnit failure and for diagnostic output split between stderr and stdout. [The release job](https://github.com/idiomatic-sh/idiomatic/actions/runs/49435664218/job/152171832175) ran the maintenance branch’s 0.1.3 runner. Its log identified the planner growth test, but the artifact contained only BDD output. The test passed 100 local repeats. The macOS retry keeps the original threshold and commit. Remote CI, release publication and checks with the installed binaries are separate gates.

**Public error declarations.** The SDK entry, inbound use case and outbound port now render and verify the same public error declaration. The author supplies variants and messages. The equality derives used by the scaffold’s tests are preserved. TM passed all 395 definitions and all three completed examples. Removing the error derive triggered all three checks. Regenerating six crate trees with a replay case preserved 280 files including 20 edited factories. The unfinished provider still requires Cargo bindings, fixture inputs and frozen results. This checks generated structure, not readiness of a new product.

**Provider declarations · [asset update 28](TASTEMAKER.md#verification-for-asset-update-28).** All three focused specs and 395 active definitions passed locally. In two isolated provider copies, declaration checks distinguished the edited provider from its unchanged sibling. The enclosing rules caught dropped constructor dependencies. Opus correctly distinguished name checks from signature checks. Rust and the enclosing checks retain responsibility for the full contract. The migration inventory still includes 64 missing declarations across eight syntax providers. These remain open.

**Construction in macro arguments · [asset 25](TASTEMAKER.md#asset-bugs).** Stacked on [#1007](https://github.com/idiomatic-sh/idiomatic/pull/1007). The enum follow-up reproduced 9,751 findings and 30 suppressions. The first combined comparison removed the one JSON false positive and found 98 missed selections involving 13 service types. The injected clock fixture produced 2 then 7 with the same operation. Opus prompted extra foreign-owner and pattern checks. All three focused suites and 395 definitions passed. The combined scan below is recorded separately. Macro syntax without references cannot prove all custom implementation identities. No waiver was added.

**Expected answers · [asset 18](TASTEMAKER.md#asset-bugs).** Stacked on [#1006](https://github.com/idiomatic-sh/idiomatic/pull/1006). The focused checker and evidence suites passed. All 395 definitions passed locally. Comparing the isolated candidate before and after this change removed one service-contract finding in the JSON provider and added none. Opus identified nested expressions and shadowing, now covered by the rule. Separate macro work exposed 98 construction sites across 34 files in a provisional combined scan. These are outside the expected-answer change.

**Shared adapter dependencies · [asset 24](TASTEMAKER.md#asset-bugs).** Stacked on [#1005](https://github.com/idiomatic-sh/idiomatic/pull/1005). The two focused suites and all 395 active definitions passed. The comparison with the earlier enum candidate changed no workspace findings. The integrated scan remains separate. Opus prompted the additional import controls. These checks establish identity and placement. The contract tests still own the behavioral proof.

**Enum payload ownership · [asset 19](TASTEMAKER.md#asset-bugs).** The first candidate incorrectly cleared six parameter findings on an axis traversal whose reader is constrained on the method. Requiring proof for every payload restored all six and reproduced the parent’s 9,751 findings and 30 suppressions. After Opus review, the focused scenario also distinguishes two local scalar records by the capability one implements. All 395 definitions passed locally. The final scan reproduced the parent’s findings and suppressions exactly. No production code changed.

**Cross-crate record ownership · [asset 13](TASTEMAKER.md#asset-bugs).** Only a proven local record can clear a same-name construction finding. Direct and aliased external selections, nested declarations, gated modules and foreign implementations still fail. The construction rule alone missed a renamed public re-export. In disposable TM scenarios, appending direct, renamed and grouped re-exports of an implementation to the six crate roots failed all 18 times. Five roles used `crate-public-surface` and the SDK used `reexport-boundary`. Opus prompted the foreign-implementation regression. All 395 definitions validated, and the Ryo scan matched [#1001](https://github.com/idiomatic-sh/idiomatic/pull/1001) exactly at **9,751 findings and 30 suppressions**. The intervening [#1003](https://github.com/idiomatic-sh/idiomatic/pull/1003) only changed documentation.

**Migration inventory at this checkpoint.** The 311 directories with a shared service declaration finding contain 5,960 diagnostics across all rules. Fixing the template alone cannot clear them all. Service locations include 68 in providers, 58 in operators, 40 in the engine, 38 in plan and 30 in the shared language interface. Publish shared contracts first, then migrate disjoint consumers as complete components. Keep dependencies, tests, replay and instrumentation with each component. Rescan the final assets before resuming production edits. The earlier drop from 15,251 to 8,289 used a different set of checks.

**Release evidence.** On the local [Ryo planner patch](https://github.com/idiomatic-sh/idiomatic/pull/1002), the compiler suite passed 112 tests, the engine replay passed and the CLI returned both expected diagnostics. TM built with that Ryo head passed 135 CLI tests, four contract scenarios and 32 incremental comparisons. Hosted release checks and verification on installed release binaries remain pending.

**Focused asset validation.** The [authoring skill](../../../.agents/skills/enforce-with-tools/SKILL.md#writing-tastemaker-specs-templates-and-rules) and [TM guide](../../../projects/tastemaker/README.md#validate-as-you-edit) now distinguish definition filters from source reporting filters. TM 0.1.7 selected both requested definitions for `tm validate rule/service-contract-test spec/component-evidence`. A disposable rule took 684 ms cold, 33 ms cached, 656 ms after an edit and 26 ms cached again. The edited run reported zero reused proofs. These are local observations. Full workspace checking remains required. No tool feature or release is needed for this workflow.

**Service contracts · [asset update 28](TASTEMAKER.md#verification-for-asset-update-28).** Applied one shared rule to application services, domain concepts with local interfaces, nested services and reader placements. The proof selects a service and its own port by directory. A valid sibling cannot satisfy it. A passive interface can declare associated data alone. The application placement still requires its implementation. Opus review prompted direct reader, parent visibility, supertrait and missing-service controls. TM 0.1.7 validated all 395 definitions.

Relative to [#1000](https://github.com/idiomatic-sh/idiomatic/pull/1000), the local full report gained **412 diagnostics across 260 files** with no removals. Of 231 service-contract findings, 100 report missing interfaces and 131 concern an existing interface. Another 181 concern naming. Total **9,751 findings and 30 suppressions**. These are migration findings. Keep the production refactor paused. The engine agent reproduced a project query failure separately and verified a local planner fix against a CLI reproducer and four TM scenarios. Release verification is pending.

**Data modules · [asset bugs](TASTEMAKER.md#asset-bugs).** Applied the existing `hollow-types` rule to concepts and private sub-concepts. A fresh scaffold in both roles failed on the deliberate type blank. A comment still failed after removing the blank. A real declaration passed. Conversions in a private child passed, and native tests rejected a hollow module inside an application service and a workflow. TM 0.1.7 validated 394/394 definitions after Claude Opus review.

The full scan added one finding to [#999](https://github.com/idiomatic-sh/idiomatic/pull/999), removing none. [The declared manifest](../../../projects/ryo/crates/languages/interface/src/connection/concepts/declared/types.rs) holds a trait in the data role. Move that trait to its interface during migration. Total **9,339 findings and 30 suppressions**. The production refactor stays paused. Separately the tool agent reproduced a second Ryo engine issue in project queries. See [TM tool bugs](TASTEMAKER.md#tm-tool-bugs).

**The application proof is now enforced at its own placement.** The standalone service and enclosing workflow both rejected eight substitutions across interface, implementation, factory and test. Rust alone still compiled both test-file replacements. The workflow also rejected a disconnected checker. The generated, filled service passed TM and three compiled tests. Reopening each of the 22 required slots failed both Rust and TM. Two further controls failed the substitution test when the service ignored its dependency or its recorder. Claude Opus reviewed the patch. The [workflow example](specs/workflow.md#computing-a-weight) shows an injected fake and independent answers.

All 394 definitions validated. The local workspace report was unchanged from [#998](https://github.com/idiomatic-sh/idiomatic/pull/998) at **9,338 findings and 30 suppressions**. No production edits. The [ledger](TASTEMAKER.md#asset-bugs) separates locally verified fixes from open issues and proposed improvements.

**Shared concept declarations · [asset update 28](TASTEMAKER.md#asset-updates).** The generated service type, constructor and imported port implementation are mandatory for the owning concept. TM 0.1.7 validated 394/394 definitions. A filled nested scaffold passed TM and its compiled test. All three unfilled slots failed both gates. A substituted port failed the template. Claude Opus reviewed the change.

Compared with [#997](https://github.com/idiomatic-sh/idiomatic/pull/997), the full report gained **1,099 diagnostics in 311 files** and lost none. TM reports each missing declaration separately. The additions cover 297 structs or visibilities, 201 inherent implementation blocks, 294 constructors and 307 port implementations. In 13 files, a qualified trait path was the only mismatch. The canonical spelling imports the port explicitly. Total **9,338 findings and 30 suppressions**. These counts describe local migration work. No production code or baseline changed.

**Ledger triage.** Native scenarios reproduced four problems spanning asset entries 13, 18, 19, 24 and 25. Moved those entries from proposals to open defects. The duplicate-name issue spans 13 and 19. Keep optional features separate. The enclosing workflow accepted a comment-only data module. Both missing service tests and the data module are tracked in [asset bugs](TASTEMAKER.md#asset-bugs).

**Factory declarations · [asset update 28](TASTEMAKER.md#asset-updates).** The component, command, SDK entry, relation member and public crate templates now check the same constructor they emit. TM 0.1.7 validated 394/394 definitions. Renaming `new`, widening a component constructor or exporting a second constructor failed the relevant checks. Distinct typed inputs passed. The full scan added **2 findings** on the language interface’s public walk and connection constructors. Both already failed the independent visibility rule. No finding disappeared. Total **8,239 findings and 30 suppressions**. Claude Opus reviewed the patch. All 92 spec links to assets resolve. Remote CI is separate.

**Omissions found while checking the ledger.** The enclosing workflow caught all eight substitutions across four application roles, while an unrelated type in the standalone service test passed. Replacing a workflow domain types file with a comment also passed. Track both defects independently of the remaining audit. The production refactor stays paused. [Ryo #943](https://github.com/idiomatic-sh/idiomatic/pull/943) passed 15 checks. [The patch release](https://github.com/idiomatic-sh/idiomatic/pull/989) still needs remote verification.

**Scaffold and enforcement agreement.** On TM 0.1.7 the application service template now shares its type, constructor and implemented port between rendering and checking. Two generated operations and the three actual query services matched those declarations. A disposable service with all blanks filled passed TM and three compiled tests. Reopening each of 22 slots independently failed both TM and Rust. Hardwiring the dependency and skipping its measurement both failed the substitution test. All 394 definitions validated and the complete report matched [#995](https://github.com/idiomatic-sh/idiomatic/pull/995) exactly at **8,237 findings and 30 suppressions**. The Ryo migration remains paused.

**Audit in progress.** Of 335 pinned template files, a preliminary source scan flagged 62 for generation-only declarations. In isolated TM scenarios, 60 of these accepted both a comment and an unrelated struct. That alone does not establish a missing check in the composed spec. The application spec rejected both substitutions for its interface, factory and implementation. An unrelated struct passed in the test file. Verify that case in the enclosing workflow. Track the rest in [asset update 28](TASTEMAKER.md#asset-updates). Release verification and remote CI remain separate.

**Fill replay attribution.** A fresh TM 0.1.7 workspace check on the completed [associated-operation rule](https://github.com/idiomatic-sh/idiomatic/pull/994) and provider-fill-replays 0.1.1 held at **8,237 findings and 30 suppressions**. All 394 definitions validated, including 37 replay identity scenarios. All 147 actual provider items passed the isolated identity check. Forging the point for every item failed all 147. In copied Go and Python inputs, the alternate header went from 59 false reports to zero. Using the macro prefix as the measured name failed all 59. This checks attribution only. Rust compilation and runtime replay are independent gates. The TM release still depends on Ryo 0.2.2. The Ryo migration stays paused.

**Associated operations.** The first full workspace check for role-construction-at-root 0.3.5 reported **8,237 findings and 30 suppressions** against 8,264 and 30 on [#993](https://github.com/idiomatic-sh/idiomatic/pull/993). Exactly three declarations per walk provider stopped matching across all nine languages. No findings were added and suppressions were unchanged. Opus review prompted separate checks for named lifetimes, qualified visitors and concrete dependencies nested in an owner. All 50 role scenarios and 394 definitions passed locally. Verify the final workspace again with the replay identity fix.

**Worker and reader rule verification.** TM 0.1.7 validated 394 definitions. The full Ryo scan with the [local import](https://github.com/idiomatic-sh/idiomatic/pull/990), [enum ownership](https://github.com/idiomatic-sh/idiomatic/pull/992) and reader rules returned **8,264 findings and 30 suppressions** against 8,289 and 30 on #988. The 25 removals were 17 Bound variants, three Query variants and five valid conversions borrowing a worker and a buffer. Nothing was added. Suppressions were identical. The 54 missing service proofs and one component replay finding remain.

The two reader rules have 183 native scenarios, including the final repeated-call negative control added after the scan. In isolated CSS, HTML, JSON, Markdown and TOML fixtures, seven construction mutations and nine checker mutations failed for all five providers. Direct assertions on bound readers passed. The original helper-only assertions still fail. Fourteen negative assertions were also run individually to exclude interference. No production Rust changes. CI on #990 through #992 was queued. Remote verification and the Ryo cache release remain pending.

**Local enum ownership.** The isolated role check on the affected module trees fell from 126 to 109. All 17 removals were uses of the local Bound variant. A re-export remains visible, as does the genuine constructor. TM 0.1.7 passed all 39 native scenarios including aliases, gates, unrelated qualified paths and shadowing. Full workspace verification follows the shared rule batch. See [asset update 19](TASTEMAKER.md#asset-updates).

**Local adapter imports.** The shared rule and three consumer locks follow [#988](https://github.com/idiomatic-sh/idiomatic/pull/988). TM 0.1.7 validated the rule and its consuming specs in Ryo, Tastemaker and Asymptote. Both original providers passed the isolated rule, and both external-client controls failed as expected. The [#981 workaround](https://github.com/idiomatic-sh/idiomatic/pull/981) remains in Ryo. Do not subtract those four findings again. Asymptote and Tastemaker kept the same 39 and 45 findings respectively. Only the version text of the existing outdated-spec notices changed. The full Ryo scan and remote results are pending.

### Check CSS references, application contracts and grammar tables · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [5cebd2ec9](https://github.com/idiomatic-sh/idiomatic/commit/5cebd2ec9). Compare this batch with [#984](https://github.com/idiomatic-sh/idiomatic/pull/984). [#985](https://github.com/idiomatic-sh/idiomatic/pull/985) moves the CSS projection into the test, [#986](https://github.com/idiomatic-sh/idiomatic/pull/986) tries a borrowed parser state, [#987](https://github.com/idiomatic-sh/idiomatic/pull/987) adds contract proofs. The Python follow-up corrects eight case table findings with the same three case tables. |
| Local | The integrated CSS, query and validation suites passed, including 22, 157 and 24 units respectively and 27 query and validation scenarios. Formatting and strict Clippy passed for these crates and both edges. Strict Python Clippy and four grammar cases passed. The intermediate Asymptote run on 1d7cb2f6a reported 12 held metrics and no new regressions. It predates the final wiring, so it cannot certify this stack. |
| Review | Opus identified missing-source failures without paths. Permanent CSS checks cover missing and empty directories, a missing source and an invalid dump. All 37 real pairs were read. Query checks now observe denied publication, warm reuse after publication, exact shard failures and zero extra budget lookups. The engine owns the spread inputs. Its indirect behavior test still lacks a direct TM proof. |
| Workspace | TM found 8,289 violations (11 net cleared since #984, 6,962 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 18 findings and added 7. Suppressions moved from 30 to 30. |
| CSS decision | The parser state experiment cleared four construction findings in isolation. The full scan found five template mismatches, a naming conflict and one worker-state diagnostic. Keep the original distinct reader shape in the eventual repair. The production migration is paused while the rules are checked. |
| Next | Address confirmed TM rule bugs separately. Track the cached incremental defect in [#943](https://github.com/idiomatic-sh/idiomatic/pull/943) and [#944](https://github.com/idiomatic-sh/idiomatic/pull/944). No performance tuning, no rule suppressions and no release claim. |
| Remote | [#987 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49433427104) was in progress at this checkpoint. The Python follow-up has a separate CI run. |

### Hide query construction and translate wiring at the boundary · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [ee367b01b](https://github.com/idiomatic-sh/idiomatic/commit/ee367b01b) on [#983](https://github.com/idiomatic-sh/idiomatic/pull/983). One opaque constructor replaces the public builder. Findings reuse pipeline inputs including the recorder. The application takes ownership of a private record. The same operation runs with an externally supplied pipeline. |
| Local | Strict all-target Clippy on query, CLI and SDK. The query suite passed 154 units, 14 scenarios, allocation, point and documentation tests. Verified 24 outbound implementations, five workflows, 49 component operations and 165 capture audits including wrong answers. |
| Review | Opus identified an application import of inbound types. The factory now translates at construction, moving all 11 values. Send and Sync are supertraits of the budget, spread and pipeline contracts. Instruments already requires Clone. Maintaining duplicate input fields across that boundary triggers mirrored-types. Budget replays now prepare the raw inputs and construct the private wrapper in the sample. No timing claim. |
| Boundary | Relative to #980, consumer violations fell from 2,792 to 2,769, factory violations from 27 to 14 and signature references outside the contract from 2,776 to 2,698. Default and all-feature scans agree for all 24 libraries. All three counts are still failures. |
| Workspace | TM found 8,300 violations (21 net added since #983, 6,951 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 24 findings and added 45. Suppressions moved from 30 to 30. |
| Remaining | The factory selector trait in the query inbound interface conflicts with the single-operation rule and imports another use case. Five test imports point inward from application tests. The shared name Query triggers unrelated role diagnostics. Resolve ownership before using this construction pattern elsewhere. |
| Remote | [#983 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49431826828) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Construct validation collaborators behind a single factory · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [dbcd691bf](https://github.com/idiomatic-sh/idiomatic/commit/dbcd691bf) on [#982](https://github.com/idiomatic-sh/idiomatic/pull/982). The CLI and SDK bind the checker, judge, resolver and validator via the same opaque factory. Its consuming methods take no dependencies. The public contracts move to their owners. The concrete resolver is private and callers can substitute it. |
| Migration | The validation README shows the contract paths and the new tuple inputs. Construction of the validator can no longer be used in a const context. The factory trait and public visibility of internal contracts still need boundary verification. |
| Local | Formatting and strict all-target Clippy passed for validation, SDK and CLI. The validation suite passed 24 units, 13 scenarios, one allocation test, two points tests and both doctests. Replay passed 295 assertions. |
| Review | Opus queried inference and lifetimes. Consumers compile with the selected ports and the actual adapter bounds. Restored unused-result warnings on each of the four construction methods and reran strict validation Clippy. |
| Follow-up | The private factory state name Bound caused 18 role findings in unrelated files plus one in validation itself. The rule matches by final identifier across crates. The domain resolver has a validate.declarations replay pointing to its new source. TM still rejects its placement. Inspect the bench layout and direct proofs and correct the constant mapping. The public factory trait, SDK exports and composition sites also remain flagged. |
| Workspace | TM found 8,279 violations (11 net added since #982, 6,972 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 29 findings and added 40. Suppressions moved from 30 to 30. |
| Remote | [#982 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49431808460) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Inject Python brace and percent grammars · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [cca1fe7dd](https://github.com/idiomatic-sh/idiomatic/commit/cca1fe7dd) on [#981](https://github.com/idiomatic-sh/idiomatic/pull/981). The Python root now supplies the two format adapters with worker-owned domain services. The adapter contracts can run against refusing and unavailable grammars. |
| Local | Formatting, strict all-target Clippy and the all-feature Python package suite passed, including 153 units. Replay verified all 2,640 assertions with the same point names, dispatch checks and wrong-answer controls. Two component source paths changed. |
| Review | Opus asked about derives, stale imports, capture hashes and measurement names. Strict compilation and the real capture audit passed. The existing points are explicitly named so moving parsing between modules does not rename a recorded operation. |
| Placement | Removed 17 findings including four module cycles. The eight new findings require the canonical case table aliases in the two new domain service tests. Keep the negative cases when correcting their layout. |
| Workspace | TM found 8,268 violations (9 net cleared since #981, 6,983 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 17 findings and added 8. Suppressions moved from 30 to 30. |
| Remote | [#981 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49431794747) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Disambiguate local Postcard adapters · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [22bbd6dfe](https://github.com/idiomatic-sh/idiomatic/commit/22bbd6dfe) on [#980](https://github.com/idiomatic-sh/idiomatic/pull/980). Four Go and Python constructor calls now name the local adapter module explicitly. This distinguishes it from the external Postcard crate in the Rust client rule. No change to adapter selection or recorder ownership. |
| Local | Formatting, strict all-target and all-feature Clippy, 227 unit tests, seven point tests and both provider conformance runs passed. |
| Review | Opus checked the wiring and asked about stale imports and consistency. Both providers compile. The change is limited to paths that collide with a client library name. The existing client rule remains in force. |
| Workspace | TM found 8,277 violations (4 net cleared since #980, 6,974 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 4 findings and added 0. Suppressions moved from 30 to 30. |
| Remote | [#980 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49429537175) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Resolve selector variables in the compiled collection gate · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [d812c0353](https://github.com/idiomatic-sh/idiomatic/commit/d812c0353) on [#979](https://github.com/idiomatic-sh/idiomatic/pull/979). Read placement variables from the same pinned spec or product manifest as each include and exclude. Resolve both sides of the comparison. Undefined and malformed references fail before placement. An empty list has the same meaning as in Tastemaker. Existing anti-removal checks stay active. |
| Discovery | The old checker crashed on the catalog exclusion. The corrected checker selected 78 contracts in eight collections across six crates. It resolved 349 historical Ryo manifest and spec blobs. The focused tests cover exact exclusions, literal and variable selectors, empty lists, malformed inputs and the removal guard. |
| Review | Opus requested checks for malformed tables, empty values and malformed spec references. The three malformed reference regressions extend the focused suite to 72 tests. Resolution is deliberately scoped to the Ryo selectors consumed by the checker. |
| Verification | Ruff lint and formatting passed. Asymptote passed collection-contracts and ci-tests on the integrated tree. Direct pytest passed 651 tests and seven subtests. The first local run had CI scripts on PYTHONPATH, so commitizen.py shadowed the installed package. Removing that environment override restored the same command environment as CI. |
| Earlier failure | [#969](https://github.com/idiomatic-sh/idiomatic/actions/runs/49421080933/job/152121745022) reported 38 timing failures including SDK report writing and validation dispatch, plus public API failures. Investigate timing under quiet conditions. No thresholds changed. |
| Workspace | The Ryo tree and shared assets are identical to #979. Its full workspace scan applies unchanged with 8,281 findings and 30 suppressions. |
| Remote | [#979 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49429485921) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Put query application services and both workflows behind factories · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [3372d3653](https://github.com/idiomatic-sh/idiomatic/commit/3372d3653) on [#978](https://github.com/idiomatic-sh/idiomatic/pull/978). Budget, spread and pipeline now have private implementations with local factories and interfaces. The query and rows operations also have private factories. The CLI, SDK, tests and replay callers use one crate constructor. The three services change the same public factory, query environments and SDK composition so the commits travel together. |
| Public migration | The old concrete constructors are gone. For production ports use `factory::new((ports, kit)).bind_pipeline().query()` or finish with `.rows()`. Callers can supply their own pipeline to `factory::new((pipeline, kit)).query()` and `factory::new((pipeline, memory, headings, kit)).rows()`. Only the binding step selects the pipeline. The operation implementations are shared. |
| Review | Opus identified a pipeline that was private to the assembly function even though its contract was exported. The external points test now passes a borrowed offline pipeline through both operations and checks replies, the selected recorder and the pre-publication gate. Three samples of both budget outcomes across four corpora confirmed each sample gets a fresh preparation. The harness passed 100 assertions per outcome. |
| Coverage | All three application placements now have a factory and interface. This does not establish complete inversion. The default pipeline assembly still selects six concrete domain collaborators. The rows gate is still a per-call callback. Further work must keep the publication check at the correct point in the session. |
| Local | Strict all-target and all-feature Clippy passed for query, SDK and CLI. The integrated tests and doctests passed with 286 test results in 17 groups. All 24 query outbound contracts, five workflows, 49 individual component operations and 165 wrong-answer audits passed. The independent performance runner compiled offline with all targets. |
| Boundary | Both feature modes checked 24 libraries. The consumer check fell from 2,802 to 2,792 findings. The factory check rose from 14 to 27 and the signature check from 2,769 to 2,776. The current public builder returns a concrete construction scope and exports environment and input types, which conflicts with the opaque factory requirement. Replace the builder exposure without sacrificing caller substitution. The public pipeline contract still names application types. Do not treat it as the final workflow API. |
| Migration debt | The additional findings include seven module-cycle reports, seven public surface reports, four missing service contract proofs and three operation parameter reports. Across all roles, 164 of 471 service files have a sibling factory. The dependency parameter rule still reports 1,174 findings. Resolve the workflow boundary and those proofs before expanding this construction pattern. |
| Workspace | TM found 8,281 violations (1 net cleared since #978, 6,970 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 45 findings and added 44. Suppressions moved from 30 to 30. |
| Remote | [#978 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49428398836) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Run provider wiring checks through the standard case runners · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [ea6424855](https://github.com/idiomatic-sh/idiomatic/commit/ea6424855) on [#977](https://github.com/idiomatic-sh/idiomatic/pull/977). Each of eight adapter tests now names the wiring case, builds the selected worker dependencies in its fixture and checks an independent expected value through the crate runner. The Ryo tree matches the scanned source at 242a75118. |
| Review | Opus challenged a draft that put bare helper calls ahead of the contract. The revised dispatch runs the port contract and behavior cases before a separate named wiring row. A failed earlier group can still prevent the row from running. The individual production replays remain independent. |
| Verification | All 21 selected Go, Python and Rust adapter success tests and strict Clippy passed. In an isolated checkout, disconnecting the worker recorder for six Rust adapters, substituting a different Go counter and bypassing the selected Python resolver failed exactly the eight expected tests. |
| Integration | On dca231973 Asymptote reported a failure in collection-contracts. The directory selector parser rejected the catalog variable in a nested exclusion. The other nine selected tools reported no failures and all 12 allocation comparisons held. Keep the contract check in place and verify the fix against both sides of the change. |
| Workspace | TM found 8,282 violations (8 net cleared since #977, 6,969 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 8 findings and added 0. Suppressions moved from 30 to 30. |
| Remote | [#977 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49427395460) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Finish locating factories beside outbound adapters · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [bc4a751eb](https://github.com/idiomatic-sh/idiomatic/commit/bc4a751eb) on [#976](https://github.com/idiomatic-sh/idiomatic/pull/976). Two Go and five Python factories now return opaque outbound contracts. Python module context binds its inventory recorder at construction. Both format grammars run on the worker adapter. |
| Discovery | The same filesystem inventory at #973 found 21 of 51 outbound adapters with sibling factories. It now finds 51 of 51. The query application services for budget, spread and pipeline still lack both factory and interface files. Across all roles 311 of 471 service files lack a sibling factory. These counts describe files only. |
| Local | All-feature suites passed for both providers, including 79 Go and 150 Python unit tests. Replay audits passed 756 Go and 2,640 Python assertions. Opus questioned schema test imports and requested stronger swap checks. Compilation validated the imports. The decoder probe now verifies the exact escaped token and both swaps check observed calls. Strict Clippy and the targeted tests passed again. |
| Boundaries | On dca231973 before the last test assertion change, both feature modes reported 2,802 public contract violations, 14 factory violations and 2,769 references outside the admitted signatures across 24 libraries. The public count fell by two. Full migration remains open. |
| Integrated | Ten selected Asymptote 0.2.4 checks on dca231973 are still running. Record the final result with the provider case migration. The full suite remains open. |
| Remaining | The scan still flags Python grammar module cycles, module-context contracts and constructor checks, worker selection in Go and two provider tests outside the case runner. Four findings confuse a local adapter module with the external Postcard library. Keep the client isolation check enabled. |
| Workspace | TM found 8,290 violations (124 net cleared since #976, 6,961 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 151 findings and added 27. Suppressions moved from 30 to 30. |
| Remote | [#976 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49427000765) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Construct query adapters behind their outbound contracts · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [6bdd32f11](https://github.com/idiomatic-sh/idiomatic/commit/6bdd32f11) on [#975](https://github.com/idiomatic-sh/idiomatic/pull/975). All 15 query adapters now have local factories. The old port-level selectors still delegate and remain to be moved to the edge. Each production corpus owns its own observation cache. Tests can inject a borrowed cache to verify the cap. |
| Migration | Breaking change. Use the OutboundPort suffix on nine query traits. Update custom SDK schedulers, report sinks and the ryo_query::CacheOutboundPort implementation required by KeptRun. The SDK, CLI and benchmark runner imports were updated. No compatibility aliases. |
| Local | Strict Clippy across all features and targets of query, CLI and SDK passed. Query passed 150 unit tests, allocation, points, 14 scenarios and documentation tests. Verified 24 outbound contracts, five workflow operations, 49 component operations and 165 capture audits. The external runner was format-checked only. |
| Review | Opus checked the combined diff after changes for disabled and unavailable caches and failed output. The report test compares the full bytes to an independent expectation before failure and after retry. Partial-write handling is still untested. |
| Remaining | Of 66 added findings, 30 flag implementation names after the trait renames, 17 flag port-level selector calls, six flag operation parameters and 13 cover ignored inputs, public fields, ownership, file length and tuple usage. Keep all checks enabled. |
| Workspace | TM found 8,414 violations (177 net cleared since #975, 6,837 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 243 findings and added 66. Suppressions moved from 30 to 30. |
| Remote | [#975 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49426724942) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Bind validation dependencies and check recorder identity · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [adb42a0e4](https://github.com/idiomatic-sh/idiomatic/commit/adb42a0e4) on [#974](https://github.com/idiomatic-sh/idiomatic/pull/974). Both validation adapters now have a local factory returning an opaque outbound port. Their existing public selectors call those factories. Move the public selection paths to the edge with the workflow composition migration. |
| Local | All 29 tests, strict Clippy and formatting passed. Verified four outbound contracts, three workflow operations, four component operations and 28 replay audits with negative controls. In a disposable checkout, substituting a no-op recorder failed both adapter tests with zero calls against one expected. Restoring the real worker passed both. |
| Review | Opus questioned the visibility of the two types modules. They contain only crate-private point enums. The port signatures use external query and planning contracts. The replay dependency was already present. |
| Remaining | Two port-module templates expect a public types module while these private point enums are internal. Two factory-calls findings flag the old selectors. Migrate both with the public validation boundary. |
| Workspace | TM found 8,591 violations (14 net cleared since #974, 6,660 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 18 findings and added 4. Suppressions moved from 30 to 30. |
| Remote | [#974 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49426544225) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Bind Rust outbound implementations at their own factories · 2026-12-15

| Evidence | Result |
|---|---|
| Stack | [20fca2b9b](https://github.com/idiomatic-sh/idiomatic/commit/20fca2b9b) on [#973](https://github.com/idiomatic-sh/idiomatic/pull/973). Six adapter factories now own construction for Cargo platforms, Rayon, globsets, TOML, Postcard and native repositories. Removed the parent selectors. The worker supplies the instruments. |
| Local | Strict Clippy, format, 105 Rust unit tests including six recorder checks, integration and documentation tests passed. Independently selected 85 component operations, checked 11 outbound contracts and rejected wrong answers across 85 captures. |
| Review | Opus questioned visibility, trait bounds and scaffold compatibility. The crate compiled with all features. The existing provider implementation template already places the factory beside the adapter. |
| Test structure | Six standalone recorder tests trigger the case-runner rule. Move those assertions into the shared success runner alongside the provider swap checks. |
| Workspace | TM found 8,605 violations (108 net cleared since #973, 6,646 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 114 findings and added 6. Suppressions moved from 30 to 30. |
| Remote | [#973 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49424055423) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |
| Earlier failure | [#966](https://github.com/idiomatic-sh/idiomatic/actions/runs/49413003967/job/152093274453) failed the public contract and signature checks and two Django relation-input wall-time comparisons. No threshold changes. |

### Bind file-view readers to reusable buffers · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [ddb543a24](https://github.com/idiomatic-sh/idiomatic/commit/ddb543a24) on [#972](https://github.com/idiomatic-sh/idiomatic/pull/972). The CSS, HTML, JSON, Markdown and TOML file views borrow their worker and its scratch when constructing each short-lived reader. Opening a view consumes the reader and takes only the completed tree and request. Worker and scratch have independent lifetimes. The returned file never holds the worker. Each provider has one FileViewService. Its worker state owns the selected ports, and the short-lived state borrows instruments and scratch. |
| Coverage | The syntax readers already used constructor binding. Rule 0.1.3 found the same leak in the next operation on these five file paths. Keep the existing worker factories, the shared Rust constructor pattern, and the generic domain concept placement. No per-language exception. Go's second dictionary operation and TypeScript's projection work have different lifetimes and remain open. |
| Local | Formatting, strict Clippy across all targets and features, and 149 tests passed. The CSS regression resets and reuses the same buffer, then checks that the previous decoding disappeared. Opus checked ownership and asked about visibility, imports and the measuring point. All five compile. The stable FileViewService.open name is intentional because five capture manifests require it. The 112 independently selected replays matched their answers and rejected mutated answers. Each provider recorded exactly one production entry at view.open. |
| Defect proof | The walk owner performs reset. Removing the explicit reset from the test made the CSS test read the previous decoded comment at the same span. Restoring it made the test pass. The port runner verified ten outbound implementations. Opus questioned reader visibility and observation coverage. Strict compilation and the five captured calls verified both. Asymptote ran workspace formatting, Clippy, documentation and doctests on the integrated reader branch with zero new issues. |
| Earlier CI | [#964](https://github.com/idiomatic-sh/idiomatic/actions/runs/49412679954/job/152092147615) reported 112 timing failures plus both consumer and signature configurations. [#965](https://github.com/idiomatic-sh/idiomatic/actions/runs/49412724063/job/152092276981) failed 11 component timings plus both consumer and signature configurations. |
| Remaining | All ten worker-state diagnostics on open disappeared. Five are now on From, where the rule treats a worker and a reader with distinct type arguments as the same owner. Five new contract findings require direct proof of open on the borrowed port. No suppressions or rule exemptions. The earlier two-struct version added 78 findings and lost attribution for 53 existing method checks. The single service restored that coverage. |
| Workspace | TM found 8,713 violations (0 net cleared since #972, 6,538 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 5 findings and added 5. Suppressions moved from 30 to 30. |
| Remote | [#972 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49421933965) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Scaffold passive relation declarations separately · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [3df6eb56d](https://github.com/idiomatic-sh/idiomatic/commit/3df6eb56d) on [#971](https://github.com/idiomatic-sh/idiomatic/pull/971). Domain-structure supplies concept and file placement checks. Standalone domain adds executable collections. The Ryo domain crate places relation declarations separately and still discovers executable collections including vocabularies. No new project settings. |
| Scaffold | A new catalog entry gets private descriptors, column names and a row proof. Scaffolding two siblings reported eight unfilled slots and no unrelated errors. A repeat preserved existing content. All 82 real declarations passed in isolation. Changing a callback, removing a proof or adding a factory failed. Ordinary executable items still require factories. |
| Review | Opus questioned standalone coverage, stale pins and executable members. All eight relevant spec versions validated, including standalone domain 0.4.10. Ryo only locks what its own placements consume. The lock and table resolve all 57 versions. No old TOML pin remains. Taplo passed. |
| Workspace | TM found 8,713 violations (0 net cleared since #971, 6,538 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 5 findings and added 5. Suppressions moved from 30 to 30. The five renamed diagnostics match exactly by location, wording and multiplicity after accounting for the new domain-structure namespace. The scan preceded two whitespace-only TOML corrections and documentation edits. Both parsed definitions were checked for equality. |
| Remote | [#971 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49421721802) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Bind scalar implementations and verify selected items · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [6ed72b449](https://github.com/idiomatic-sh/idiomatic/commit/6ed72b449) on [#970](https://github.com/idiomatic-sh/idiomatic/pull/970). Replace ScalarSelection and ScalarFunction with ScalarSelectionServicePort over the closed Function vocabulary. Callers retain the ability to remap built-ins. The old callback fields were crate-private. Each of 14 private item factories borrows its owner's instrumentation. Prepared operands stay passive. |
| Review | Opus identified gaps in glob coverage and item identity. The shared contract now verifies the selected bind point and member for predicates, checks the declared kind and mode, and exercises both glob alternatives. The first integrated Asymptote run failed to discover the collection after its identity was removed. Restoring NAME made the actual CI runner discover and verify all 48 compiled operator contracts. |
| Local | All 666 operator unit tests and strict Clippy passed. In a disposable worktree, substituting lossy UTF-8 prefix matching and signed wrapping addition failed both new negative tests. Both passed again with the production implementation restored. |
| Integration | Asymptote 0.2.4 passed ten selected checks locally against the planner parent. Formatting, Clippy, documentation, doctests, operator baseline, component replays, replay audit, port and collection contracts, and allocations reported zero new findings, 12 held. Public API checks and component timings are separate gates. |
| Limits | Both modes of the 24-library checks found 2,804 public import violations, 14 factory violations and 2,769 signature violations. The scalar change removes 10 signature violations. Named scalar defaults and concrete selector wiring still need a coordinated public factory change. The private factories currently borrow the selected worker during dispatch. No timing, allocation or full-workload parity claim. |
| Migration debt | Nine net additions include new construction sites and missing contract tests. The later scalar code has two more worker-state findings than the rule-only checkpoint. Across this batch, 187 net findings were cleared by product changes under each parent’s checks. The stricter rule added 164. |
| Workspace | TM found 8,713 violations (9 net added since #970, 6,538 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 28 findings and added 37. Suppressions moved from 30 to 30. |
| Remote | [#970 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49421088371) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Let the lowering caller supply merge sessions · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [d6061a658](https://github.com/idiomatic-sh/idiomatic/commit/d6061a658) on [#969](https://github.com/idiomatic-sh/idiomatic/pull/969). LowerEnv asks its caller for a merge session. The final caller can choose normalization and provide a different merge port. Construct sessions through `factory::new` and select the operation there. The typing selector is no longer const. Callers now supply the environment and session contract instead of the removed associated types. |
| Review | Opus found public storage types on the first draft. Move the contracts to the immediate lower interface, keep the pooled sets and graph records internal, and expose opaque results. The external proof decorates the standard service and checks normalizing and building a graph. It does not prove constructing an arbitrary graph independently, or the rewritten-rule path. A fully independent implementation needs a public result construction contract. The public Steps type is still used by normalization. The external instrumentation tests use the typing factory, although the const constructor test now covers the private service. |
| Local | 149 planner tests, formatting and strict all-target all-feature Clippy across all seven affected crates passed. Standard session construction still repeats across caller environments. The planner factory now exposes Planner. After Python and this change, both modes of the 24-library consumer gate found 2,804 violations, up one from the catalog checkpoint. The signature gate found 14 invalid factories and 2,779 invalid references, up one each. |
| Migration debt | The 49 net new findings include 18 construction-site and 11 replay findings. Exercise these operations through their public contracts and consolidate construction at the edge. |
| Workspace | TM found 8,704 violations (49 net added since #969, 6,547 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 17 findings and added 66. Suppressions moved from 30 to 30. |
| Remote | [#969 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49420657138) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Bind Python manifest readers once per format · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [8e92faf26](https://github.com/idiomatic-sh/idiomatic/commit/8e92faf26) on [#968](https://github.com/idiomatic-sh/idiomatic/pull/968). Each of the five formats now owns a private factory. The four readers of requirements share the same package and dependency policies. Store both names together or a single unknown symbol. The unknown symbol no longer occupies every wiring row. |
| Review | Opus challenged policy copied across rows and the independent unknown oracle. The revised cases pin reason 22 separately and check a direct path produces two unknown fields. Pipenv and uv exercise their schema operations directly. Symbol interning uses the same project pool and primitive as the original reader. |
| Local | Formatting, all-target all-feature strict Clippy, Python tests and doctests passed. The project item test includes the unnamed-requirement path. The shared reader contract still ties storage to Symbols. Replace the inherent manifest method with the selected interning operation across all providers in a coordinated change. |
| Workspace | TM found 8,655 violations (87 net cleared since #968, 6,596 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 88 findings and added 1. Suppressions moved from 30 to 30. |
| Remote | [#968 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49420605859) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Keep worker-owned state out of operation arguments · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [6d07e38c7](https://github.com/idiomatic-sh/idiomatic/commit/6d07e38c7) on [#967](https://github.com/idiomatic-sh/idiomatic/pull/967). The shared Rust rule no-operation-dependency-params 0.1.3 reserves `*Scratch` and `*WorkerState` types, plus `scratch`, `*_scratch`, `worker_state` and `*_worker_state` bindings. Bind those dependencies at construction, including short-lived borrows. A plain per-call output may still be mutable. |
| Reproduction | The old rule flagged only the writer in the [former CSS read](https://github.com/idiomatic-sh/idiomatic/blob/cc2519260/projects/ryo/crates/languages/adapters/css/src/outbound/syntax/interface.rs#L14-L15). The new rule flags both lines. The [shared reader](https://github.com/idiomatic-sh/idiomatic/blob/6d07e38c7/projects/ryo/crates/languages/interface/src/walk/interface.rs#L61-L81) binds both and accepts only a request. [CSS file_view::open](https://github.com/idiomatic-sh/idiomatic/blob/6d07e38c7/projects/ryo/crates/languages/adapters/css/src/domain/file_view/interface.rs#L42-L47) still takes reusable scratch and now fails. |
| Coverage | The rule adds 164 findings, including all 27 identified scratch parameters in interface files. Operators account for 58, language adapters 49, the engine 48, query 4, SDK 3 and CLI 2. The 1,007 previous diagnostics changed wording only. All nine syntax adapters have factories. Of 51 outbound adapters, 35 still lack factories. TM rejects 29 through placement and six through their modules. The following Python change supplies five of those factories. All three application services lack factories and fail. Of 471 service files, 157 have sibling factories, 293 fail factory or module checks and 21 are in forbidden locations. Counts overlap across roles. |
| Review | Opus asked for positive constructor and From cases plus an explicit failure for the previous scratch table. All passed under TM 0.1.7, including the shared Rust and workspace scenarios. The repository's locks do not reference the replaced versions. The [first root check](https://github.com/idiomatic-sh/idiomatic/actions/runs/49420605859/job/152119714958) rejected spacing in the new scenario. [Corrected the formatting and skill](https://github.com/idiomatic-sh/idiomatic/commit/593bf5f2c), checked parsed TOML equality, and verified [the root rerun passed](https://github.com/idiomatic-sh/idiomatic/actions/runs/49421055431/job/152121542661). A worker buffer with an unrelated binding and a neutral type is indistinguishable from runtime data by this check. No claim of borrow or lifetime inference. |
| Workspace | TM found 8,742 violations (164 net added since #967, 6,509 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 1007 findings and added 1171. Suppressions moved from 30 to 30. |
| Remote | [#967 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49420424911) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Publish catalog data through one public contract · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [dd105ebe3](https://github.com/idiomatic-sh/idiomatic/commit/dd105ebe3) on [#966](https://github.com/idiomatic-sh/idiomatic/pull/966). Each of 82 relation declarations now supplies the marker, row and column under `catalog::types`. Import `RelationsItem` from `catalog::interface` and `CatalogMembership` from `catalog::types`. Remove the old module aliases and close the collection tree. This breaks imports. |
| Structure | TM 0.1.7 validated both revised definitions. Workspace 0.3.20 removes the previous exception for the collection. Registered-relation-trait 0.1.1 rejects a private owner, a parallel owner and a generator importing the private copy. The first scan found 82 detached proofs and 82 sibling-test findings. An intermediate Schema alias produced 499 additional diagnostics and was discarded. Each entry now binds its column lookup and its encoder proof to the same internal Declaration through RelationDeclaration::Item. |
| Compiled boundary | In both feature modes, an external rustc caller accepted all 248 canonical imports and rejected all 496 former or internal paths. The separate 24-library consumer checks fell from 3,220 to 2,803 violations, all 417 removed in relations. Rustdoc saw 337 admitted relation items, up from 89. Signature references outside contracts fell from 4,221 to 2,778. The 13 factory violations remain. |
| Correctness | Strict Clippy and 466 tests across relations and language passed, including the seal and two wrong manifest route or sink failures. Three diagnostic snapshots changed paths while retaining their trait failures. Opus requested an external proof, checked seal visibility and flagged the remaining receiverless operations. The witness field is visible within catalog only. The private ordinal operation now takes its column by value. Opus also asked about duplicate identities. The existing catalog service test checks all 82 ordinals against their positions. Rust checks each member’s column type at the call site. The internal declaration trait still permits overriding its default ID. |
| Limits | The declaration scaffold still emits a stray factory and a duplicate local contract. A separate scaffold patch passed an isolated 82-member check and awaits integration. The public schema still has static methods. Keep them in the lint count until their caller contract migrates. |
| Workspace | TM found 8,578 violations (158 net cleared since #966, 6,673 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 170 findings and added 12. Suppressions moved from 30 to 30. |
| Remote | [#966 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49413003967) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |
| Earlier CI | [#959](https://github.com/idiomatic-sh/idiomatic/actions/runs/49403001508/job/152057808672) failed 18 component timings and the two consumer and two signature gates. [#960](https://github.com/idiomatic-sh/idiomatic/actions/runs/49405787138/job/152067714965) and [#961](https://github.com/idiomatic-sh/idiomatic/actions/runs/49406965835/job/152071827276) failed those same gates with 5 and 16 timing failures respectively. [#962](https://github.com/idiomatic-sh/idiomatic/actions/runs/49407077727/job/152072289655) reported 32 timing failures and 3,279 public contract violations, [#963](https://github.com/idiomatic-sh/idiomatic/actions/runs/49410948333/job/152085963835) reported 54 and 3,220. Both also failed both signature gates. |

### Bind normalization and logical merge through planner service contracts · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [5ea9a0436](https://github.com/idiomatic-sh/idiomatic/commit/5ea9a0436) on [#965](https://github.com/idiomatic-sh/idiomatic/pull/965). The canonical service supplies ordered predicates, alias normalization and projection rewrites through typed contracts. The selected catalog, operators and recorder bind to the private merge service through its factory. Its session interface returns an opaque port. |
| Review | Opus flagged a concrete return type and a recorder accessor in the initial design. Both are gone. A second review checked singleton source selection, unwritten aliases and scope promotion. Ordering comparisons are private implementation helpers. The canonical contract has one root. |
| Proof | All 147 planner tests passed. The suite checks the empty-shape and multi-source cases, real stored aliases, equal node IDs across different bindings and scope promotion. The production replay runner exercised six workflow operations and 51 component operations. The audit challenged 228 captures. |
| Limits | The public LowerParts graph still chooses the standard normalization and merge implementation internally. Alternate normalization can be bound at the merge factory. The external caller cannot yet supply it through LowerParts. A rewritten rule constructs a borrowed session from existing parts. Debug output groups dependencies under parts. No runtime speed claim. |
| Integration | Asymptote passed all ten selected checks on the assembled code. Formatting, Clippy, documentation, doctests, the operator baseline, component replays, replay audits, port contracts, collection contracts and memory allocations reported zero new issues and zero regressions, with 12 measures held. This excludes the failing workspace architecture and API gates and does not establish timing parity. |
| Public contracts | The assembled code failed both default and all-feature checks across 24 libraries. Each reported 3,220 public contract violations, 13 factory violations and 4,221 signature references outside their contracts. Compared with #963 the first two counts held steady and the last fell by 17. Two old public ShapePreparationService paths disappeared and two ShapesServicePort paths appeared. |
| Earlier CI | [#956](https://github.com/idiomatic-sh/idiomatic/actions/runs/49396602877/job/152034983488) failed five timing comparisons and [#958](https://github.com/idiomatic-sh/idiomatic/actions/runs/49399145853/job/152044120833) failed twelve. Both failed consumer and signature checks under both feature configurations. |
| Remaining findings | Of 13 new findings, six concern construction of LowerParts and one concerns its implementation name. Three tests repeat the normalization point name. Two items in canonical/types.rs carry behavior and that file lacks the required behavioral proof. Move those operations onto the service and finish composition through the selected port. No rule was suppressed. |
| Workspace | TM found 8,736 violations (18 net cleared since #965, 6,515 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 31 findings and added 13. Suppressions moved from 30 to 30. |
| Remote | [#965 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49412724063) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Bind Rust shape and module fact readers to the worker · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [54dc51d5b](https://github.com/idiomatic-sh/idiomatic/commit/54dc51d5b) on [#964](https://github.com/idiomatic-sh/idiomatic/pull/964). Private component factories bind module facts and shape readers. Rust supplies a narrow interning operation backed by the selected file view. The shared language factory can build a measured shape index independently of project inputs. |
| Breaking API | Replace ShapePreparationService and Shapes.prepare_shapes with factory::new(kit).shapes() through ProjectInputsServicePort. Use ShapesServicePort for preparation. The service owns the instruments and can be retained by a worker. |
| Review | Opus questioned whether index preparation was billed to the selector. All four corpora produced one call for each separate replay. The reported wall and thread CPU numbers matched their own named points exactly, including when the returned service built the index to verify the representatives. The existing index clock stayed unchanged. |
| Local | Formatting, strict Clippy, 352 unit tests, 18 shared contracts, eight Rust points tests, conformance and doctests passed. The first language audit reported a capture mismatch while manifests were being edited. A clean rerun on the stable manifests verified all 108 language and 85 Rust captures including wrong-answer controls. |
| Finding comparison | All 20 removed findings disappeared without adding any new ones. The public API change still requires downstream migration. |
| Workspace | TM found 8,754 violations (20 net cleared since #964, 6,497 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 20 findings and added 0. Suppressions moved from 30 to 30. |
| Remote | [#964 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49412679954) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Inject Python package, dependency and workspace behavior · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [9122d268b](https://github.com/idiomatic-sh/idiomatic/commit/9122d268b) on [#963](https://github.com/idiomatic-sh/idiomatic/pull/963). Bind the package reader, dependency reader and workspace matcher when assembling the project. The manifest adapters share these choices. Resolve only requested row families and emit them through the standard typed manifest items. |
| Correctness | Opus raised a stale ID risk. The grouped path borrows the same request for resolve and emission, then discards the derived rows. The per-file path supports namespace membership only. The repeated-request regression changes the inventory and demand. A second test changes the normalization policy and checks the resulting dependency. |
| Review | Workspace patterns now accept borrowed entries without importing package types. Keep the two independently measured membership operations when both relations are requested. A reader uses the instruments bound to its project. The existing replay names stay stable. The three derived row families may now be live together during emission. No speed or memory improvement is claimed. |
| Local | Formatting, strict all-target Clippy and the provider suite including 151 unit tests passed. The independent runner verified 192 component operations and the audit verified 192 captures and wrong-answer controls. After review, four focused case runners, formatting and strict Clippy passed on the final service revision. The extended factory regression verifies all three requested and unrequested relations and exact recorder counts across three requests. |
| Remaining findings | Four new findings remain. The Poetry, Pipenv and PEP 621 adapters have identical dependency fields. Package dependency emission still constructs SymbolTableService locally. Move interning behind the selected service and resolve the shared adapter shape without suppressions. |
| Workspace | TM found 8,774 violations (97 net cleared since #963, 6,477 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 101 findings and added 4. Suppressions moved from 30 to 30. |
| Remote | [#963 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49410948333) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Give planner contract types one import path · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [ba6fcc351](https://github.com/idiomatic-sh/idiomatic/commit/ba6fcc351) on [#962](https://github.com/idiomatic-sh/idiomatic/pull/962). Retire 59 duplicate root paths to planner types, errors and interfaces. This breaks those imports. Use the declaring capability’s types, errors or interface module. The planner README, benches, fixtures, examples and production consumers now use those paths. The concrete service exports and private expansion concepts need separate construction changes. |
| External callers | The default and all-feature consumer checks each went from 3,279 to 3,220 violations across 24 libraries. The complete difference in both cases is the 59 retired exports. Independent rustc queries compiled all 59 replacement imports and rejected every root alias with E0432 in both configurations. The full signature outputs matched byte for byte in both configurations. They still flag 13 factory violations and 4,238 references outside their contracts. |
| Review | Opus flagged direct references, visibility, scaffold regeneration and release compatibility. TM 0.1.7 generated a fresh crate root without aliases. The workspace search found zero retired references in code, documentation, macros and snapshots. The PR marks the breaking import change for the workspace release process. |
| Local | The plan, programs, engine, query and validate suites passed 666 tests including doctests. Asymptote 0.2.4 passed workspace formatting, Clippy, the pinned documentation tests and the documentation build. All eight selected integration checks passed, including component replay, wrong-answer audit and 12 allocation comparisons. Four files crossed the length guideline in the first scan. Grouping the imports removed the extra lines. Clippy identified two now-redundant nested imports. The final formatting and workspace Clippy rerun passed after removing them. |
| Workspace | TM found 8,871 violations (11 net cleared since #962, 6,380 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 11 findings and added 0. Suppressions moved from 30 to 30. |
| Remote | [#962 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49407077727) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. [#955](https://github.com/idiomatic-sh/idiomatic/actions/runs/49394538144/job/152027667333) failed both public consumer and signature configurations plus five timing comparisons in query scheduler spread and TypeScript primary role. [#957](https://github.com/idiomatic-sh/idiomatic/actions/runs/49397600368/job/152038567099) reported 20 timing comparisons over threshold, including query counters and Rust field classification. Its consumer and signature checks also failed. |

### Inject declaration, definition and resolution services into the Python model · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [f1ab81730](https://github.com/idiomatic-sh/idiomatic/commit/f1ab81730) on [#961](https://github.com/idiomatic-sh/idiomatic/pull/961). The model builder, schedule, flow passes and readers share the selected lookups. Each service binds its direct dependencies and recorder once. The private model builder accepts a replacement lexical reader. |
| Correction | Recording every inner lookup in the outer replay produced extra telemetry in fill.resolves and fill.resolves.key. The new points use the existing opt-in measure_leaf API. The separate all-points recorder checks the counts for loads, the augmented store and nonlocal redirection. Opus prompted a nested deletion test that checks both active recorders and the outer binding. |
| Proof | The provider suite, strict Clippy and formatting passed. Its 192 component replays ran 2,448 checks. The shared reader probe covers the model builder, lexical facts and lookups. Public registration still fixes PythonSemantics::Builder. A different lexical reader cannot yet be substituted by a caller of that public registration. |
| Remaining | Three factories still expose named types. The component rules also report three direct construction sites and twelve role selections. The shared model builder and reader types still constrain the public registration path. |
| Review follow-up | Opus flagged nested leaf events, the worker binding and the possibility of mismatched lookup and fact inputs. Default instrumentation skips leaf recording. Named replay selects its own point. A recorder that enables all points still needs a single-recorder deletion probe and a trace-volume check. The type system does not prove separately supplied facts came from the same lookup graph. |
| Workspace | TM found 8,882 violations (67 net cleared since #961, 6,369 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 85 findings and added 18. Suppressions moved from 30 to 30. |
| Integration | Asymptote 0.2.4 passed cargo-fmt, cargo-clippy, operator-baseline, component-replays, replay-audit, port-contracts, collection-contracts and memory-allocation on the assembled code. All 12 allocation comparisons held. This selection excludes component timing, signature and external API gates. TM 0.1.7 still exits 1. The 30 suppressions cover 16 file lengths, 12 dynamic trait uses and two static interface violations. |
| Local storage | Check free space between batches. Retire generated caches and obsolete binaries only when idle. Remove a scratch checkout only after verifying it is clean, unused and identical to its published branch. Preserve local changes, unpushed commits, captures and measurement evidence. |
| Remote | [#961 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49406965835) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Bind TypeScript package assembly and manifest policies · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [9981a7539](https://github.com/idiomatic-sh/idiomatic/commit/9981a7539) on [#960](https://github.com/idiomatic-sh/idiomatic/pull/960). Supply the declaration merge policy to the package factory. Use the bound path policy in catalog and link resolution. Project only requested rows from the borrowed package view. |
| Proof | The same pnpm inputs go through the production project constructor with two merge policies and produce different memberships. The workspace-only request skips notes and links. Opus requested a positive control. With a source dependency request the same recorder sees two note reads and one link and checks the resolved import. |
| Local | Formatting, strict Clippy, provider tests and 1,095 replay checks passed. The added positive control passed alongside the other two focused tests and strict Clippy. |
| Limits | The pure projections convert borrowed data without carrying a service. Static manifest item callbacks still cannot capture a stateful per-instance projection policy. The cross-package role matcher also classified unchanged Python PackagesService calls. These are distinct implementations. Keep the raw counts and address the Python choices separately. |
| Test boundaries | Each path contract uses the local KeepPrimary policy. Neither contract imports the manifest service. The project-level test exercises real manifest assembly and the policy swap. Both nested test modules carry explicit test guards. TM confirmed that all eight cycle reports and both test guard reports cleared. All 95 unit tests, three integration tests and one doctest passed. |
| Review follow-up | The production policy shares the worker recorder type. Opus also noted that the item paths need direct tests for partial results on refused inputs and derived package symbols. The swap and demand checks exercise different behavior. |
| Workspace | TM found 8,949 violations (3 net cleared since #960, 6,302 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 29 findings and added 26. Suppressions moved from 30 to 30. |
| Remote | [#960 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49405787138) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Share the Rust worker decoder across parsing and file readers · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [24d07fe92](https://github.com/idiomatic-sh/idiomatic/commit/24d07fe92) on [#959](https://github.com/idiomatic-sh/idiomatic/pull/959). One decoder selection supplies number spelling and precision, strings, shapes and module paths. The worker shares it at construction. Numeric rows stream in syntax order. The established NumberWriter.numeric_literal_rows point and replay expectations remain intact. |
| Proof | Opus flagged independent decoder selections. A worker swap now checks the tree spelling, exactness, string value and unchanged integer. Separate shape and module-note tests use the same production factories. The provider suite passed 109 tests, formatting and strict Clippy. All 85 selected operations passed the replay audit and wrong-answer controls on the final production code before the last two test-only changes. |
| Limits | Internal fixtures may substitute a failing parser. The production worker binds the selection. The test-double change is private to Rust. Two direct selections of RustShapesService and FactExtractionService in the Rust factory still need component factories. The role check also matched NumericLiteralsService in unchanged Python code. |
| Workspace | TM found 8,952 violations (38 net cleared since #959, 6,299 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 41 findings and added 3. Suppressions moved from 30 to 30. |
| Remote | [#959 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49403001508) was in progress when this checkpoint was written. Workspace public contracts and component timings remain open. |

### Remove duplicate relation API paths · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [e121478a0](https://github.com/idiomatic-sh/idiomatic/commit/e121478a0) on [#958](https://github.com/idiomatic-sh/idiomatic/pull/958). The relations crate no longer forwards 65 data types and seven traits at the crate root. Import them from catalog, cells, description, row_writer or terms in the owning types or interface module. This breaks the duplicate root paths. The types, implementations and wire representations are unchanged. |
| Independent consumer | Against #958, the default and all-feature consumer probes went from 3,351 to 3,279 findings over 24 Rust libraries. All 72 removals match the deleted exports, with zero additions. The relations crate alone went from 549 to 477 violations. Separate rustc probes accepted every new import and rejected each old alias with E0432 in both configurations. |
| Local | The API migration passed strict workspace Clippy, 466 tests in the relations and language suites (including both UI runners) and 158 stable doctests. Opus flagged potentially mismatched import groups, diagnostics and links. The import groups are separate in the source and the existing snapshots passed unchanged. Asymptote passed the pinned nightly doctests, documentation build and eight selected integration checks including allocation, replays and replay audit. The only follow-up grouped three import statements in the query benchmark to stay within the file-length limit. |
| Workspace | TM found 8,990 violations (72 net cleared since #958, 6,261 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 72 findings and added 0. Suppressions moved from 30 to 30. |
| Remote | [#958 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49399145853) pending at publication. [#954](https://github.com/idiomatic-sh/idiomatic/actions/runs/49389250858/job/152008823654) failed the public consumer checks, signatures and 22 timing comparisons including Python indent and bytes rows. No gates were relaxed. |
| Next | Keep the collection item and implementation exports separate from these duplicate type paths. The remaining consumer and signature violations still require contract changes and real caller migrations. |

### Validate the numbered walk at the schema boundary · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [55529ce39](https://github.com/idiomatic-sh/idiomatic/commit/55529ce39) on [#957](https://github.com/idiomatic-sh/idiomatic/pull/957). NumberedWalk::try_from takes the worker factory, dictionaries, a one-use function that selects a table, and instruments. The schema validates and freezes the vocabulary before table selection. A module-private constructor binds the registration worker and its dependencies. |
| Review | TM rejected the intermediate CheckedWalk design because its public record carried three collaborators. That record and export are gone. CheckedVocabulary holds only the vocabulary and frozen dictionary. The link macro calls the supplied registrar inside that function. The Pending conversion requires Self::Table. Direct callers can supply another instance of that type. |
| API | Breaking Rust API change. Import `ryo_language::NumberedWalk` instead of the nested `walk::concepts::numbered::types` path and call `try_from` instead of the public fallible `new`. The link macro still reports FixedNamesError. Updated the crate example, language design and repository callers. |
| Local | Opus requested failure checks at the public macro and in the checked conversion. Empty and duplicate names never select a table or publish a registration. The success control selects exactly one table. All 821 tests, formatting and strict all-feature Clippy passed across language, engine, query, CLI and SDK. |
| Integration | Asymptote 0.2.4 ran cargo-fmt, cargo-clippy, operator-baseline, component-replays, replay-audit, port-contracts, collection-contracts and memory-allocation on the same Ryo sources. All eight passed, with 12 held metrics. This selection excludes component timings and public API checks. |
| Workspace | TM found 9,062 violations (0 net cleared since #957, 6,189 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 3 findings and added 3. Suppressions moved from 31 to 30. The fallible-constructor suppression is gone. The same three dependency findings on the walk moved from types.rs to schema.rs. No public surface reduction is credited here. The remaining 30 suppressions cover 16 file lengths, 12 uses of dyn and two static interfaces. |
| Remote | [#957 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49397600368) is pending. [#952](https://github.com/idiomatic-sh/idiomatic/actions/runs/49385051336/job/151993959328) and [#953](https://github.com/idiomatic-sh/idiomatic/actions/runs/49387491632/job/152002622233) failed signature checks and the public consumer check (3,351 findings in each feature configuration). #952 also reported 25 timing failures including TypeScript comment reads and walks. |

### Restrict each manifest reader to its declared relation · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [46704ea78](https://github.com/idiomatic-sh/idiomatic/commit/46704ea78) on [#956](https://github.com/idiomatic-sh/idiomatic/pull/956). ManifestReader selects the typed row sink statically. A borrowed ManifestSink exposes only the row type declared by the registered item and forwards each write, partial and partial_at immediately. The single callback selecting the reader remains. No intermediate collection is needed. |
| API | ManifestItem retains READER and gains a sink parameter defaulting to ProjectFileRows. Relation and Derived now belong to its Manifest supertrait. ManifestRoute takes a sink type too. The standard reads macro supplies the declarations. The declaration prerequisite alone does not seal that trait against all handwritten implementations. |
| Regression | Opus identified that the production sink can accept several row types. A handwritten package-dependency reader writing a workspace member compiled before the correction. The same program now fails at out.write with E0308. Both the direct route replay check and measured run use ProjectFileRows. The expected row count is unchanged. |
| Local | The full language suite passed 273 tests including the 30-case UI runner with Rust 1.100. All 107 focused project and manifest tests passed across language, Go, Python, Rust and TypeScript. Strict all-target Clippy and formatting passed across those five crates before the last replay preparation edit. The integrated run on local commit `0659e1d40` passed all 720 tests across those five packages, including the 30 UI cases. That tree contains this final manifest implementation plus the initial walk validation change. |
| Workspace | TM found 9,062 violations (1 net cleared since #956, 6,189 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 1 findings and added 0. Suppressions moved from 32 to 31. The scan includes the final sink types and private fixture aliases. A TypeScript fixture now names the defining module directly. Strict Clippy passed on the corrected fixtures in all three affected adapters. |
| Next | Keep the connection prototype local. Returning an opaque connector and converting it straight back to the private implementation still couples the caller to that implementation. Resolve heterogeneous worker and facts dispatch without moving dependency selection into operation arguments. |
| Remote | [#956 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49396602877) is pending. Public boundaries, timings and workspace enforcement remain open. |

### Scaffold the bound parser call in every walk · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [dc7e69a5a](https://github.com/idiomatic-sh/idiomatic/commit/dc7e69a5a) on [#955](https://github.com/idiomatic-sh/idiomatic/pull/955). Contract 0.8.21, language 0.5.48 and language-crate 0.4.39 now bind the syntax reader to the parser, writer and scratch before passing the single file request. The old reference example passed all three to read. No application code changed. |
| Local | TM 0.1.7 validated the three definitions from scratch. A fresh provider generated the typed reader construction and propagated parse failure before tree publication and visitation. Rerendering all six designs preserved all 20 edited factories. Opus review kept scratch selection explicit and removed a parser scratch constraint from the fill implementation. |
| Limits | Rust’s shared reader trait checks the operation signature. The template supplies the pattern and leaves model projection to the provider. No claim of TM data-flow verification. |
| Workspace | TM found 9,063 violations (0 net cleared since #955, 6,188 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 0 findings and added 0. Suppressions moved from 32 to 32. |
| Remote | [#955 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49394538144) is pending. [#951](https://github.com/idiomatic-sh/idiomatic/actions/runs/49382411559/job/151984575257) failed the Django scheduler spread thread CPU gate, signature checks and public consumer checks (3,351 findings in each feature configuration). |

### Build operator buffers from the worker’s store · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [ff57aa874](https://github.com/idiomatic-sh/idiomatic/commit/ff57aa874) on [#954](https://github.com/idiomatic-sh/idiomatic/pull/954). Engine workers use the store factory already injected at construction. The operators crate accepts the resulting owned store through FileBuffers::from. Both production consumers keep their existing worker share and measurement points. |
| API | Removed run::service::open and the private worker helper. Callers must open the store on its owning thread. All repository callers migrated. This changes the public Rust API. The number of stores per group is unchanged. |
| Local | Operators and engine passed 983 tests, strict all-target Clippy and formatting. Two loaded runs exceeded the planning growth wall guard at 8.50× and 8.05×. The unchanged final run passed at 5.08× wall and 3.94× CPU. Keep this variance visible. The conversion test checks empty counters and an absent row before the first write. Opus raised shared fake store semantics. The test StoreFactory::worker ignores its share and returns Self::default() for both counted and uncounted stores. Production still calls the injected factory. |
| Workspace | TM found 9,063 violations (3 net cleared since #954, 6,188 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 4 findings and added 1. Suppressions moved from 33 to 32. The suppressed StoreFactory parameter is gone. The added message is the same existing run service length warning, updated from 845 to 834 lines. |
| Remote | [#954 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49389250858) is pending. On [#949](https://github.com/idiomatic-sh/idiomatic/actions/runs/49380950098/job/151979948337), both consumer checks reported 3,351 public contract violations across 24 libraries. Both signature checks failed. Timing logs include CLI Markdown rendering, Python binding resolution and TypeScript syntax. [#950](https://github.com/idiomatic-sh/idiomatic/actions/runs/49382156664/job/151983647135) had the same consumer count, two failed signature checks and two timing regressions in Python qualified-name lookup. These gates remain open alongside #942. Do not add their counts to TM. |

### Bind code readers to one file · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [cfbcc1585](https://github.com/idiomatic-sh/idiomatic/commit/cfbcc1585) on [#953](https://github.com/idiomatic-sh/idiomatic/pull/953). Go, Python, Rust and TypeScript complete the shared parser migration across nine providers. Python lends the parsed module once. TypeScript binds host dialects to one reader. Rust accepts a single read per writer. |
| Local | All four crate suites passed, including 419 unit tests. Opus flagged repeat reads, script selection, byte recovery and measurement lifetime. The Rust real and fake tests both failed before the error correction. Python checks genuine replacement characters and invalid bytes together on both readers. Valid Python source still incurs a second UTF-8 check to borrow the original request. |
| Replay | Inventory across 24 packages stayed at 938 components, 61 workflows, 1,592 component and case pairs and 3,680 positive point expectations. No saved fixture manifests changed. |
| Workspace | TM found 9,066 violations (43 net cleared since #953, 6,185 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 91 findings and added 48. Suppressions moved from 33 to 33. The final scan adds no cycle or validation placement findings. The first combined scan flagged Python and Rust cycles. Python now keeps the parsed module and annotation buffers with the semantic model view. Rust keeps token bits with parser scratch. TypeScript resolves the optional dialect before returning a walk error at the reader boundary. Concrete type references, outer engine visitor wiring and whole-program measurement remain open. |
| Added | 18 `role-construction-at-root`, 6 `kind-suffix`, 5 `interface-shape`, 3 `behavior-implementation-name`, 3 `component-factory-shape`, 3 `service-operations-on-traits`, 3 `no-bare-tuples`, 2 `contract-operation-receiver`, 2 `file-length`, 1 `no-bare-text`, 1 `behavior-role-name`, 1 `component-construction-at-root`. |
| Checks | Asymptote passed cargo-fmt, cargo-clippy, operator-baseline, component-replays, replay-audit, port-contracts, collection-contracts and memory-allocation. All 12 allocation measurements held. From #951 through this batch, 189 findings cleared and 64 appeared, a net reduction of 125. |
| Remote | [#953 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49387491632) is pending. No timing win is claimed. The timing failures on #942 remain open. |

### Bind document readers to one file · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [201e28f78](https://github.com/idiomatic-sh/idiomatic/commit/201e28f78) on [#952](https://github.com/idiomatic-sh/idiomatic/pull/952). CSS, HTML, Markdown and TOML now use the same syntax port as JSON. A short-lived reader borrows the writer and parser scratch. The request carries file data. |
| Local | All 104 unit tests and the four crates’ integration and doc tests passed. Opus review led to checks for failure timing, reuse after a rejected file and mixed UTF-8. The earlier TOML assertion failed on both real and fake parsers because the expected integer text was empty. Both now require the decimal value. Asymptote passed formatting, strict Clippy, port and collection contracts before the last Markdown test change. The new first-child assertion for rejected files also passed the Markdown suite and strict Clippy. |
| Workspace | TM found 9,109 violations (66 net cleared since #952, 6,142 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 82 findings and added 16. Suppressions moved from 33 to 33. The new role findings include concrete adapter references in reader fields, conversions and associated types. Keep these open for the ownership work. No fixture manifests or suppressions changed. |
| Remote | [#952 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49385051336) is pending. The timing failures on #942 remain open. |

### Share an immutable factory result between service tests · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [cd4074285](https://github.com/idiomatic-sh/idiomatic/commit/cd4074285) on [#951](https://github.com/idiomatic-sh/idiomatic/pull/951). The shared service-contract-test rule follows a direct immutable constructor result to a single borrowed checker input. The shared spec, six crate specs, kernel discovery and lock file carry the rule. The root manifest stays unchanged. |
| Local | The two valid binding scenarios failed before the fix. Opus identified a macro shadow and a field label misclassified as a binding. Both reproduced. TM now passes all 141 rule scenarios and validated all nine updated specs. A fresh six-crate render preserved author edits in 20 factory files on regeneration. |
| Boundaries | Reassignment, wrong constructors, substitutions, inactive and nested checks, shadowing and constant answers cannot prove coverage. Use the borrowed check before a statement macro receives the subject. A macro can introduce a binding. Checks with an observer still require the paired inline constructor. |
| Workspace | TM found 9,175 violations (16 net cleared since #951, 6,076 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 16 findings and added 0. Suppressions moved from 33 to 33. All 16 were Rust service contract proofs. The final shorthand shadow scenario and ledger entry added after the scan change no query or application code. |
| Remote | [#951 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49382411559) is still running. No migration PR has merged. Keep the provider timing regression on #942 open. |

### Bind parser readers and grammar operations in the language contract · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [76e052353](https://github.com/idiomatic-sh/idiomatic/commit/76e052353) on [#950](https://github.com/idiomatic-sh/idiomatic/pull/950). JSON implements the shared syntax and parser contracts. The worker keeps the configured parser and encoder. Each short-lived reader borrows the writer and reusable parser buffers. Only a borrowed WalkRequest reaches read. [Code and examples](specs/language.md#syntax-adapter). |
| Enforcement | Language 0.5.47 and language-crate 0.4.37 passed TM validation with no cached proofs. A fresh scaffold generated 106 files including real and fake bound readers and three measured vocabulary operations. A missing read, missing associated reader or missing schema on a data-bearing bound reader fails validation. A scaffold still requires its domain blanks to be filled. |
| Corrections | Opus reviewed the parser and follow-up. The production writer cleared its stack at the start of each file but left the file frame there on close. Both parsers now prove an empty stack after each read, including malformed input. The worker reset test covers large capacities. JSON probes select node, kind and token_text explicitly. The storage recorder stays separate. A pointer check verifies borrowed bytes. The new checks failed before the fixes. |
| Local | Strict Clippy, 24 JSON tests, 250 language tests and both doc tests passed. The combined run with Python and Rust passed 522 unit tests. Asymptote 0.2.4 passed formatting, workspace Clippy, operator baseline, port and collection contracts, component replays, wrong-answer audit and allocation checks. All 12 allocation comparisons held. This run did not test component timing. |
| Replay | The inventory includes 938 component and 61 workflow operations in 24 packages, 1,592 component and capture pairs and 3,680 positive point expectations. No fixture files changed since #947. This declaration count does not establish that every operation is independently measured in an end-to-end run. |
| Workspace | TM found 9,191 violations (78 net added since #950, 6,060 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 49 findings and added 127. Suppressions moved from 33 to 33. JSON removed 33 findings and added 12. The other eight providers removed 16 obsolete declarations from the report and gained 108 missing reader declarations. The remaining seven new reports concern WalkVocabulary ownership, nested test functions, and SyntaxService names in the CLI, SDK and query crate. Across the four changes since #947, 176 findings disappeared and 155 appeared. Migrate the other eight providers and resolve the placement and checker conflicts before tuning. |
| Remote | [#950 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49382156664) started. Checks on the latest migration PRs are pending. [TM maintenance CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49373384930) passed. [Ryo maintenance CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49372322725) was running. Neither maintenance patch is installed in this migration. Scans used released TM 0.1.7 with fresh caches. Keep architecture, API, allocation and timing checks enabled. Resolve the provider timing failure in #942 before claiming a speed improvement. |

### Bind Rust references and stream relation rows · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [6a3e259cf](https://github.com/idiomatic-sh/idiomatic/commit/6a3e259cf) on [#949](https://github.com/idiomatic-sh/idiomatic/pull/949). Rust readers use the selected worker view and symbol operations. Six relations stream rows. Declarations reuse path lookup. The existing ReferenceWriter points include iteration and close when a consumer stops early. |
| Local | All 99 Rust unit tests and strict Clippy passed again with the combined source. Opus review led to fresh dictionaries for import tests. Tests decode the returned spellings, check raw identifiers, nested absolute imports, glob, self and aliases, count the eight new names and require stable IDs on a second read. The test entry and contract checker use the same injected instance. |
| Workspace | TM found 9,113 violations (49 net cleared since #949, 6,138 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 64 findings and added 15. Suppressions moved from 33 to 33. 12 new contract findings, two closure reports and one NamesService construction remain visible. Moving run from the checker to the test entry removed ten runner and shape reports but cost 16 contract proofs versus the draft. See [TM ledger item 20](TASTEMAKER.md). |
| Remote | [Python CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49380950098) was running. Verification for this change is pending. |
| Earlier failure | [#942 Linux](https://github.com/idiomatic-sh/idiomatic/actions/runs/49369813134/job/151939543594) failed architecture checks and reported both wall and thread CPU regressions on cross_file.population.provider for Dagster, Django, Ruff and VS Code. The parent span includes the new collection work. Isolate the cost of collection and recording against the base before drawing a conclusion. The allocation result alone cannot clear this. No tolerances changed. |

### Bind Python manifest and import services at construction · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [059ddaae5](https://github.com/idiomatic-sh/idiomatic/commit/059ddaae5) on [#948](https://github.com/idiomatic-sh/idiomatic/pull/948). Bind project demand, package merge, namespace and import linking through ports. Five readers use the selected resolver. The linker borrows derived state and keeps the LinkResolver.linked measurement. |
| Local | All 149 unit tests, formatting and strict Clippy passed. After Opus review, the table exercises the injected resolver through its factory and checks duplicate module precedence. A substitute checks paths, IDs and spans. A package-only request must skip linking. Namespace observation callbacks remain separate work. |
| Workspace | TM found 9,162 violations (46 net cleared since #948, 6,089 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 59 findings and added 13. Suppressions moved from 33 to 33. All 59 removals were in Python. Six new reports refer to the unrelated kernel Links enum. Seven refer to existing LinksService constructions in Go, Rust and TypeScript. The affected files are unchanged. The rule joins and next verification steps are in [the TM ledger](TASTEMAKER.md). No check was disabled. |
| Remote | [Parent CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49379463637) was running at the last check. The shared integration run and this change’s CI remain pending. |

### Collect engine project rows in typed batches · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [4739d8ccf](https://github.com/idiomatic-sh/idiomatic/commit/4739d8ccf) on [#947](https://github.com/idiomatic-sh/idiomatic/pull/947). Project engines, linked dispatch, SDK, workflow and replay consumers use ProjectFileRows. A failed provider or invalid receipt cannot publish a partial batch or clobber the caller's prior batch. Direct raw collectors can still observe rows written before failure. |
| Local | 249 shared library tests and strict Clippy across the affected packages passed. Opus reviewed the failure and reuse paths. The earlier combined draft passed nine Asymptote checks including all 12 allocation checks. The final stack needs a fresh run. |
| Workspace | TM found 9,208 violations (4 net cleared since #947, 6,043 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 4 findings and added 0. Suppressions moved from 35 to 33. Two dynamic dispatch suppressions and two operation dependency findings cleared. Per-relation manifest readers still need migration. |
| Remote | [Parent CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49375350721) was pending at the last check. CI for this change has yet to report. |

### Attribute Go assignment, reference and directive reads to the selected recorder · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [3c4aaae39](https://github.com/idiomatic-sh/idiomatic/commit/3c4aaae39) on [#946](https://github.com/idiomatic-sh/idiomatic/pull/946). Worker factories bind three reader ports and their iterators record populated and empty calls. The independent recorder test distinguishes the worker and projection sinks. Production uses the same recorder. Existing point names remain stable. |
| Regression | Opus found that raw directive classification could change an invalid UTF-8 comment. The new test on a supplied comment span failed against the draft. Restoring decoded text classification made it pass. Opus reviewed the correction and the final checker naming change. The expected option now has a name distinct from the operator method. See the TM feedback log for the isolated reproduction. |
| Local | The production revision passed 78 unit tests including the slow parser case, both integration tests and the 756-check audit including 71 wrong-answer rejections. The final Go checker revision passed all 78 unit tests, the numbered and point targets, the doc test and strict Clippy. |
| Combined | The capture inventory retained 938 operations in 24 packages, 1,592 operation and capture pairs and 3,680 positive point checks. No output obligations disappeared. Asymptote reported zero new findings for formatting, Clippy, operator baseline, component replays, wrong-answer audit, port contracts, collection contracts and memory allocation. All 12 allocation checks held. |
| Workspace | TM found 9,212 violations (48 net cleared since #946, 6,039 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 48 findings and added 0. Suppressions moved from 35 to 35. This batch cleared 96 net since #942 across Python (45), the planner (3) and Go (48). |
| Remote | [#946 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49375277664) started. Verify this head separately. Remaining architecture findings, suppressions, CI and the maintenance release are open. |

### Close the unchecked planner rule identifier path · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [3aef39457](https://github.com/idiomatic-sh/idiomatic/commit/3aef39457) on [#945](https://github.com/idiomatic-sh/idiomatic/pull/945). The planner schema owns the private string. User text goes through RuleId::try_from, which rejects blank input including Unicode whitespace. The internal BuiltinRule::Query is the sole spelling for standalone queries. |
| Compatibility | Display preserves the existing spelling. Debug omits the former RuleIdText wrapper. The crate-wide conversion from an arbitrary String is gone. |
| Local | 137 unit tests, three integration tests, two doc tests, formatting and strict Clippy passed. Opus reviewed the revision after the first design still allowed unchecked construction. |
| Workspace | TM found 9,260 violations (3 net cleared since #945, 5,991 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 3 findings and added 0. Suppressions moved from 35 to 35. Two module cycles and one re-export cleared. |
| Remote | [#945 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49375214035) started. Check the planner head separately. |

### Bind Python layout and token readers to the worker · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [c87fef934](https://github.com/idiomatic-sh/idiomatic/commit/c87fef934) on [#942](https://github.com/idiomatic-sh/idiomatic/pull/942). Python selects the layout scanner, indentation reader and token-link reader during construction. Walk and relation readers keep the selected dependencies. Iterators carry token links in traversal order. Each step advances at least one token. The final iterator caps steps at the token count. Opus reviewed the bound under the forward-link invariant. |
| Local | The Python package passed 149 unit tests, two numbered tests, five point tests and a doc test. All 192 samples passed 2,448 conformance checks and rejected the wrong answers in 2,640 audit checks. After bounding the iterator, the combined source passed the unit, numbered, point and doc tests again with strict Clippy. Opus reviewed ordering and injection. The swap tests exercise the scanner and direct path. They do not independently replace every reader. |
| Workspace | TM found 9,263 violations (45 net cleared since #942, 5,988 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 46 findings and added 1. Suppressions moved from 35 to 35. The one added message replaces the same existing file-length finding for Python walk, now 1,496 lines from 1,482. It remains open without an ignore. |
| Cache defect | [Ryo #943](https://github.com/idiomatic-sh/idiomatic/pull/943) and [TM #944](https://github.com/idiomatic-sh/idiomatic/pull/944) are separate maintenance branches. Three new regressions failed before the fix and the patched core passed 138 tests. When changed file records are incomplete Ryo can recompute the entire cross-file result. The locked Rust TM build matched clean results in all 32 comparisons. Released TM 0.1.7 missed six. Keep checking clean until release. Opus reviewed both patches. The dependency revision needs to remain reachable through release. |
| Remote | [#942 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49369813134), [Ryo maintenance CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49372322725) and [TM maintenance CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49373384930) are pending. The migration still uses released TM 0.1.7 and Asymptote 0.2.4. |

### Publish project rows after validating the observation receipt · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [c91cee5fd](https://github.com/idiomatic-sh/idiomatic/commit/c91cee5fd) on [#941](https://github.com/idiomatic-sh/idiomatic/pull/941). LanguagePort::project accepts a typed ProjectFileRows output. CLI, SDK, workers, workflow doubles and benchmarks now use the same boundary. The underlying heterogeneous ProjectEngine and file reader paths still need work. |
| Compatibility | Custom port implementers must use the typed output. Callers that need a custom sink drain it after success. The shared output is data, while sink selection belongs to the consumer. A first delivery can transfer the existing buffer. The append path preserves earlier rows and reuses sufficient capacity. Refusal and mismatched receipts leave the caller’s prior data intact. |
| Measurement | Opus flagged delivery attribution and metadata lifetime. Both engine paths now validate before conversion, release temporary inputs first and measure conversion under cross_file.population.collect within the existing provider span. language.project.delivery now measures publication of a validated batch. Its old duration included the drain and cannot serve as an equivalent timing baseline for that point. The project benchmark includes the drain. |
| Local | Asymptote passed workspace formatting, all-target Clippy and allocation checks on the combined source. The shared language crate passed 249 unit tests. The integrated operator baseline, component replays, wrong-answer audit, port contracts and collection contracts passed. A final test-only change moved Rust assertions into the checker body. Rust unit tests, formatting, Clippy and both contract checks were rerun. New checks cover prior output, failed publication, compact row counts, emission order and reuse. The four engine captures require two new collection calls each. The inventory retained 938 operations and 1,592 operation and capture pairs. The positive point checks increased from 3,676 to 3,680. No prior output obligation was lost. The new point needs a timing baseline. |
| Allocation | The first draft raised the 256-row peak from 22,450 to 40,592 bytes. Each repeated row was paying for the widest variant. Storing a repeated leading relation at its native width returned the peak to 22,450 bytes. All 12 allocation checks held with the original limits. A relation change or partial report switches to ordered individual entries. This result covers the measured workloads only. |
| Workspace | TM found 9,308 violations (12 net cleared since #941, 5,943 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 12 findings and added 0. Suppressions moved from 40 to 35. Six operation parameter findings, five forbidden suppressions and one exposed operation cleared. The patch removes 25 uses of dyn RowWriter. |
| Remote | [#941](https://github.com/idiomatic-sh/idiomatic/actions/runs/49369743981) started CI. Verify this head separately. |

### Exercise Rust comments and diagnostics through the syntax service · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [be4d41097](https://github.com/idiomatic-sh/idiomatic/commit/be4d41097) on [#940](https://github.com/idiomatic-sh/idiomatic/pull/940). Comment and syntax-error readers use the injected syntax row port. The expression-shape reader uses its selected element reader. Other navigation helpers in the syntax module still need migration. |
| Placement | The initial draft put adapter-specific behavior under the reserved syntax vocabulary and took an output writer per call. A separate domain service returns measured iterators. The two relation items own delivery. The recorder span lasts until the iterator drops. |
| Review | Opus questioned delimiter handling, root detection and symbol ownership. The tests resolve the emitted symbols and check spans, rustdoc exceptions and nested nodes. Parent equality still selects the root. The file view delegates interning to the selected symbol table. Its recorder now sees the three derived spellings previously hidden by direct table calls. The expression reader uses the same flag conversion through its selected reader. |
| Local | Rust formatting, strict all-target Clippy, 99 unit tests, the provider integration suites and its doctest passed. The Rust audit passed 915 checks. Two independently selectable production operations, rows.comment and rows.syntax_error, take the total from 936 to 938. The independent operation checks use the original expected rows. The new nested measurements require their first timing baseline. The independent contract checker verifies both empty streams. Positive cases decode the real rows and check text and spans. |
| Workspace | TM found 9,320 violations (7 net cleared since #940, 5,931 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 7 findings and added 0. Suppressions moved from 40 to 40. Six exposed operations and one construction finding cleared. No new findings. The full scan and a separate clean checkout agreed on the count. |
| Tooling | An isolated two-file reproduction on TM 0.1.7 retained two stale findings after restoring a passing checker. See the [Tastemaker ledger](TASTEMAKER.md). The released Ryo implementation may omit changed files without reusable records when deciding which cross-file rules to rerun. Verify both edit directions before releasing a fix. |
| Remote | On [#940](https://github.com/idiomatic-sh/idiomatic/actions/runs/49366800047) the root check passed and Ryo was running. Verify this head separately. |

### Bind Python child classification to the worker · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [9d98eb579](https://github.com/idiomatic-sh/idiomatic/commit/9d98eb579) on [#939](https://github.com/idiomatic-sh/idiomatic/pull/939). The assigns, annotates and static_call readers now receive a classifier constructed with the worker recorder. The node port has direct coverage for indexed lookups and file coordinates. |
| Review | Opus questioned recorder ownership. A probe configured to require a storage event could not check that storage was silent. Tests now count the classifier independently on worker and storage while comparing each reader’s output with pinned rows. Each runs on the worker and produces zero storage calls. |
| Local | Python passed strict all-target Clippy and all 149 unit tests. The inventory retained all 936 component operations across 24 packages, 1,590 component and capture pairs and 3,672 positive point checks. The worker and storage proofs run inside the existing case runner. |
| Remaining | IndexedFile still names the node service. Identifier writing still takes a recorder per call, and label and cell choices remain inside the node implementation. |
| Workspace | TM found 9,327 violations (33 net cleared since #939, 5,924 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 33 findings and added 0. Suppressions moved from 40 to 40. All 33 removals were in Python, including 19 service contract findings and four per-call dependency findings. |
| Remote | On [#939](https://github.com/idiomatic-sh/idiomatic/actions/runs/49364454881) the root check passed and Ryo was running. Verify this head separately. |

### Give typed operator calls public owners for their inputs · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [9d4bb821e](https://github.com/idiomatic-sh/idiomatic/commit/9d4bb821e) on [#938](https://github.com/idiomatic-sh/idiomatic/pull/938). The steps and operands concepts now own the shared graph positions and authored operands. The catalog owns SelectArguments and OperatorName. RegexReason is part of the comparison vocabulary. Construction, representation and dispatch are unchanged. |
| Compatibility | All 265 capitalized names in the explicit root reexports remain. The new steps and operands paths cover 28 previously exported types. Secondary paths through prepare::types and operator_catalog::types for forwarded data have changed. Import from the defining concept instead. Removing root forwarding is still open. |
| Review | Opus reviewed both revisions. A separate rustc caller accepted StepInputs, SourceOrdinal, StepNumber and SelectArguments and rejected FileDomain, ItemStorage and NodeAddress with E0603. All three storage details remain crate-private. The public README example tests lookup and preserves the order of two nonconsecutive input steps. |
| Local | Formatting, strict all-target and all-feature operator Clippy, 664 unit tests, seven allocation tests, 17 integration tests and 24 doctests passed. The inventory retained all 1,590 component and capture pairs and 3,672 positive measurements. |
| Workspace | TM found 9,360 violations (113 net cleared since #938, 5,891 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 114 findings and added 1. Suppressions moved from 40 to 40. All 107 cleared contract ownership findings and six public surface findings were in operators. One existing length diagnostic changed when the import lines moved. No new rule or suppression was introduced. |
| Remote | [#938](https://github.com/idiomatic-sh/idiomatic/actions/runs/49361094685) passed its root check and started Ryo CI. Verify this head separately. |

### Borrow operator arguments through 34 member factories · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [7dc7c0258](https://github.com/idiomatic-sh/idiomatic/commit/7dc7c0258) on [#937](https://github.com/idiomatic-sh/idiomatic/pull/937). Typed calls borrow their arguments. The member implementations stay private. Each contract selects its fixture independently of the production lookup. Added a focused regression for an open-ended capture slot. |
| Review | Opus flagged opaque lifetimes, base argument copying, contract identity and fixture coverage. The workspace uses Rust 2024, RelationInput implements Copy and the compiled receipt verifier checks the concrete borrowed items. The catalog still selects its members statically. Full replacement at the edge remains open. |
| Local | The combined branch passed formatting, strict Clippy for six crates, 1,063 library tests, 21 SDK contracts and the validation suite. The operator checks include 48 compiled contracts, 17 integration tests and 36 catalog replay controls. All eight selected Asymptote tools passed, including independent component execution, replay audit, port and collection contracts and memory allocation. The replay audit inventory contains 1,813 captures in 24 packages. The separate component inventory retained 936 operations, 1,590 component and capture pairs and 3,672 positive measurements. Asymptote reported 12 held comparisons and zero regressions. |
| Workspace | TM found 9,473 violations (110 net cleared since #937, 5,778 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 186 findings and added 76. Suppressions moved from 40 to 40. All 34 item implementation and 34 member construction findings for this change cleared. The 76 additions are in operators, including 62 contract ownership findings. Of those, 42 refer to StepNumber. No new cycle finding appeared. Across the batch from #933 the scan removed 308 findings and added 100, clearing 208 net. |
| Priorities | Across all crates, the largest findings are 1,574 service operations outside traits, 1,091 operations receiving dependencies and 856 components constructed outside the root. Operators and Python account for 1,644 and 1,358 source findings. Reconcile the public argument types with their owners before moving more contracts. The 40 suppressions include 20 dynamic dispatch, 16 file length, two static interface, one collaborator parameter and one edge validation exception. |
| Remote | [#937](https://github.com/idiomatic-sh/idiomatic/actions/runs/49361013998) started CI. The root checks passed on #929 through #936. Ryo jobs and the checks for this head are separate from the local results. |

### Bind the six vocabulary projections to the selected reader · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [c69b3311b](https://github.com/idiomatic-sh/idiomatic/commit/c69b3311b) on [#936](https://github.com/idiomatic-sh/idiomatic/pull/936). Private item factories borrow the projection service. Each member selects its own measurement point. No callback or heap allocation is needed for dispatch. The crate factory exposes an opaque Terms implementation. |
| Local | Opus reviewed the measurement identity again after the correction. Strict Clippy, 154 unit tests, seven integration tests and 30 doctests passed. The point checks exercise each member and verify where the measurement originated. |
| Workspace | TM found 9,583 violations (27 net cleared since #936, 5,668 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 34 findings and added 7. Suppressions moved from 40 to 40. The seven added diagnostics cover five collection placement findings in terms/types.rs and two trait role names in the collection interface. |
| Remaining | The public VocabularyReader constructor still serves consumers that name its associated type. Migrate those consumers with the reader. The crate factory still maps the six types to their modules. The 82 schema declarations remain unchanged. [Tastemaker feedback](TASTEMAKER.md) records why adding a dummy constructor would obscure a separate privacy problem. |
| Remote | [#936](https://github.com/idiomatic-sh/idiomatic/actions/runs/49360367438) passed the root check and started the Ryo job. Check this head separately. |

### Return the validation use case through one factory · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [b9aa377df](https://github.com/idiomatic-sh/idiomatic/commit/b9aa377df) on [#935](https://github.com/idiomatic-sh/idiomatic/pull/935). Both CLI and both SDK compositions pass the checker, judge, declaration resolver and recorder to ryo_validate::factory::new. The SDK entry binds the completed workflow through its own private factory. The same request returns three or seven steps with different injected validators. In both cases the caller sees exactly one SDK dispatch measurement. |
| Compatibility | Replace ValidateUseCaseImpl::new and its phantom ValidateEnv and ValidatePorts parameters with the public factory. The three contracts are now CheckOutboundPort, JudgeOutboundPort and ValidationLanguagesServicePort. The returned validator retains redacted Debug and const construction. A compile-fail doctest protects the private implementation. |
| Local | Opus reviewed the change twice. Checked external imports and migrated tests, benchmarks and edge compositions. Strict Clippy passed for all targets and features. All 97 library tests, 13 validation scenarios, allocation and point tests and SDK and validation doctests passed. All 28 validation and four SDK captures passed with wrong-answer controls. The case descriptions changed while the workload and expected bytes were retained. |
| Workspace | TM found 9,610 violations (37 net cleared since #935, 5,641 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 53 findings and added 16. Suppressions moved from 40 to 40. The SDK cycle changes removed four cycle findings. External Rust callers can import both contracts and get E0603 for both hidden implementations. Remaining work includes four resolver selections, three factory signature ownership findings, two uncovered resolver methods, two shared checks and five SDK placement, import and recorder findings. |
| Remote | [#935](https://github.com/idiomatic-sh/idiomatic/actions/runs/49358817363) passed the root check and started the Ryo job. Verify this head separately. |

### Bind Python annotation and key services to the selected reader · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [1f6adec93](https://github.com/idiomatic-sh/idiomatic/commit/1f6adec93) on [#934](https://github.com/idiomatic-sh/idiomatic/pull/934). Python now constructs the annotation evaluator, key classifier and numeric normalizer through their own service ports and factories. The relation reader retains these services. The annotation iterator borrows the tree and scratch and keeps the measurement open until the consumer releases it. |
| Review | Opus reviewed both the original and corrected patch. The prior callback already ran inside the annotation span. Production point tests confirm annotation traversal under its reader, key classification under the constant reader and one float normalization during combined demand. The integer path does not run that normalization. A partially consumed iterator closes its measurement and the next traversal reuses the scratch with no stale exclusions. Further work includes direct model and key choices inside the classifier and concrete services on the file view. |
| Local | Strict all-target, all-feature Clippy and Python tests passed, including 148 unit tests, two numbered traversal tests, five point tests and the doctest. Independently selected all 192 Python component operations. All 192 captures accepted their stored answers and rejected their changed answers. |
| Workspace | TM found 9,647 violations (34 net cleared since #934, 5,604 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 35 findings and added 1. Suppressions moved from 40 to 40. The one added diagnostic is a changed message for the existing length finding. The walk implementation shrank from 1,497 lines to 1,482. No new suppression was added. |
| Remote | [#934](https://github.com/idiomatic-sh/idiomatic/actions/runs/49357526323) passed the root check. Its product checks and verification of this head are separate. |

### Match borrowed Rust members in the collection verifier · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [ec3ce0c23](https://github.com/idiomatic-sh/idiomatic/commit/ec3ce0c23) on [#933](https://github.com/idiomatic-sh/idiomatic/pull/933). The operator migration produced real libtest receipts with an anonymous lifetime on the private item. CI previously rejected the type before it checked the receipt. The verifier now accepts this Rust spelling and requires the same full type on both sides. |
| Local | The regression case failed before the change. All 61 verifier tests passed after it. Opus requested reverse mismatches and coverage of both function and method checkers. Both cases now reject a borrowed subject paired with a non-borrowed checker or vice versa. Both repository Asymptote groups passed. In an integration checkout with the pending operators, the production gate verified 48 compiled receipts after restoring the typed NAME used to discover their checker. The operator migration still needs structural corrections before publication. |
| Workspace | Ryo source, manifests, fixtures and TM definitions are unchanged. The last Ryo enforcement scan found 9,681 findings and 40 suppressions. |
| Remote | [#933](https://github.com/idiomatic-sh/idiomatic/actions/runs/49356670318) restarted CI after the formatting correction. Verify this verifier change separately. |

### Distinguish marked identifiers from ambiguous prose · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [2f797f39d](https://github.com/idiomatic-sh/idiomatic/commit/2f797f39d) on [#932](https://github.com/idiomatic-sh/idiomatic/pull/932). The engine’s buffer lifetime comment exposed a false positive in no-language-names. Updated the shared rule to 0.4.2 and Ryo workspace to 0.3.19. Only Ryo’s lock changed. Asymptote and Tastemaker both pin 0.4.0. |
| Regression | Before the fix, TM flagged two comments using an English verb and missed three normalized literal names when configured with written forms alone. After the fix, controls protect literal identifiers, aliases, code-marked names, file suffixes and build names while allowing ordinary prose comments. |
| Review | Opus flagged ambiguity in messages and casing. String literal words remain checked, as they were for Ryo before this change. This can report an English message containing a standalone ambiguous word. The shared feedback log records this limitation. |
| Local | All 319 root definitions and 393 Ryo definitions passed TM validation. Both locks are current and the root check found no errors or suppressions. |
| Workspace | TM found 9,681 violations (1 net cleared since #932, 5,570 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 1 findings and added 0. Suppressions moved from 40 to 40. The scan cleared the engine buffer-lifetime comment finding without adding any findings. |
| CI correction | [The initial root check](https://github.com/idiomatic-sh/idiomatic/actions/runs/49354558594/job/151884745296) failed Taplo formatting in the new workspace spec. Reproduced with taplo fmt --check and formatted only that spec. Parsed TOML is identical, the lock is current and the repository Asymptote groups passed locally. Recheck the replacement head. |
| Remote | [#932](https://github.com/idiomatic-sh/idiomatic/actions/runs/49354141120) started CI. Verify this head separately. The full language matrix, native reference parity, system profiling and performance hypotheses remain gated by enforcement. |

### Make statement typing a caller-selected session · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [e577361fe](https://github.com/idiomatic-sh/idiomatic/commit/e577361fe) on [#931](https://github.com/idiomatic-sh/idiomatic/pull/931). The CLI, SDK, query, validation, engine, plan and program call sites now supply a session to ryo_plan::factory::new. Nine typing components use individual static ports and factories. The prepared query owns private lookup state. The caller can replace the statement session without depending on the internal worker or its mutable state. |
| Review | Opus identified a split between outer and nested recorders in the first draft. The session now owns one instrument instance, and the outer service borrows it. Tested with a recorder whose clones have independent event logs. Successes and refusals both carry completed step counts. The custom session and resolver tests exercise the real service path. The extra refusal case checks that a hosted declaration contributes exactly one completed step. All 22 fallible operations have checks against explicit expected results. Opus reviewed the corrected recorder and counts. |
| Compatibility | This replaces the old public TypingService::new constructor. Existing LowerEnv implementations must update the named Typing type and supply their chosen provider. The crate still exposes the concrete type for that associated type. Reducing the remaining public surface and making every nested production selection swappable from the edge remain open. |
| Local | The seven affected crates passed strict all-target Clippy and 686 unit tests. The eight selected Asymptote tools passed with 12 held metrics and no regressions. The subsequent hosted-count test, replay fixture cleanup and rustdoc example were verified separately with 137 plan unit tests, three contracts, two doctests, strict Clippy, and 393 plan and query replay controls. All 1,590 prior capture pairs and 3,672 positive observations survived across 24 packages. The full suite and workload matrix remain open. |
| Workspace | TM found 9,682 violations (23 net cleared since #931, 5,569 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 54 findings and added 31. Suppressions moved from 40 to 40. The 22 operation checks and the implementation name collisions from the draft are resolved. Remaining findings include factory ownership, interface shape, instrument binding and the missing direct benchmark call to StatementTypingServicePort::run_typing. The plan check replay reaches that operation indirectly. |
| Remote | [#931](https://github.com/idiomatic-sh/idiomatic/actions/runs/49352791182) started CI. Verify this head separately. |

### Scoped engine dispatch and evaluation · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [217187c34](https://github.com/idiomatic-sh/idiomatic/commit/217187c34) on [#930](https://github.com/idiomatic-sh/idiomatic/pull/930). Each active rule binds file access, location lookup, worker state and outputs through the dispatch factory. File lending and evaluation receive a statically selected node factory from scan construction. The scoped execution borrows buffers only while resolving its node. |
| Review | Opus found that dispatch chose the concrete evaluator. Moved the choice to scan construction and exercised an alternate factory through the dispatch loop. The public scan contract still selects the runner and operator catalog. The node factory swap is internal to the engine. Exposing a swap to the edge will require a public contract protecting private frames. |
| Regression | Checked exact counts and frontier effects for skipped, certified, refused, absent and active cut paths with a production and substitute factory. Exercised a late antijoin restriction when a claimed provider is absent, verified no output rows, and checked memo invalidation and restoration. |
| Local | Strict Clippy and 271 engine tests passed. The engine selector exercised 45 components. All 180 captured answers and changed-answer controls passed. |
| Workspace | TM found 9,705 violations (30 net cleared since #930, 5,546 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 63 findings and added 33. Suppressions moved from 40 to 40. Removed 50 dependency-in-data findings and five operation dependency findings. New obligations include constructor ownership, instrument binding and three contract proofs. The language rule also mistook a lowercase English verb in a buffer lifetime comment for the name of a language. Fix the workspace matching rule with positive and negative scenarios. |
| Remote | [#930](https://github.com/idiomatic-sh/idiomatic/actions/runs/49352233027) started CI. Verify this head separately. |

### Query pack byte ownership · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [483ab0942](https://github.com/idiomatic-sh/idiomatic/commit/483ab0942) on [#929](https://github.com/idiomatic-sh/idiomatic/pull/929). Each codec consumes a typed borrowed suffix or appends to the owned payload. PackWire still supplies the validation, depth and allocation limits. No extra cursor or copy of the unread bytes is needed. |
| Review | Opus flagged possible cursor copies and requested tests for incomplete and excess input. Removed Copy and Clone from WireBytes. Checked fixed-width reads against literal little-endian bytes. Verified that a truncated string consumes only its length prefix and that adding a byte to a complete hand-authored program payload causes rejection. Preserved timing labels. |
| Local | Strict all-target query Clippy and the full query test suite passed, including 147 unit tests and 14 scenarios. The replay checks selected 49 components and five workflows and verified 165 captures with changed-answer controls. |
| Workspace | TM found 9,735 violations (280 net cleared since #929, 5,516 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 280 findings and added 0. Suppressions moved from 40 to 40. All 280 cleared findings concerned injected dependencies on operations. Six higher-order collection callbacks remain. Replacing the shared helpers with repeated handwritten loops added substantial duplication, so that experiment is excluded. |
| Remote | [#929](https://github.com/idiomatic-sh/idiomatic/actions/runs/49352158795) started CI. Verify this head separately. |

### Native replay indexes for operators, plan and programs · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [c9180d7f3](https://github.com/idiomatic-sh/idiomatic/commit/c9180d7f3) on [#928](https://github.com/idiomatic-sh/idiomatic/pull/928). Registered all six operator replay modules through the benchmark suite index. Moved fixture builders, capture restoration and oracle helpers out of the three indexes into each package’s existing benchmark fixtures module. Production code, capture payloads, selectors and measurement names are unchanged. |
| Review | Opus queried the support placement, plan visibility and benchmark coverage. TM exposed 27 calls outside the benchmark scan when a draft used integration test builders. Scaffolded the existing bench-fixtures role and documented its import in the domain guide. Corrected the misplaced comment. Each package’s performance target compiles and runs the moved helpers. |
| Local | Strict all-feature benchmark Clippy passed for the three packages. Repeat scaffolding retained the six authored indexes and fixtures. The independent selectors exercised 165 component and 13 workflow operations. Every changed-answer audit passed across 152 operator, 228 plan and 32 program captures. Regenerating all six crate designs preserved all 280 files, including the edited constructors. |
| Workspace | TM found 10,015 violations (108 net cleared since #928, 5,236 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 108 findings and added 0. Suppressions moved from 40 to 40. Cleared 102 non-module declarations and six missing index links. The plan fixtures own their lowering environment so the suites have no circular imports. |
| Remote | [#928](https://github.com/idiomatic-sh/idiomatic/actions/runs/49347039502) passed the three initial jobs. Its Ryo job was running. Verify this head separately. |

### Bind Go name projection to the worker · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [5b59422a8](https://github.com/idiomatic-sh/idiomatic/commit/5b59422a8) on [#927](https://github.com/idiomatic-sh/idiomatic/pull/927). The worker binds terms, token lookup, string decoding, enclosing scopes and instruments once. One private GoNamesService implements the port used by the walk. Relation readers drain the projections into the supplied output. |
| Review | Opus flagged timing label continuity and the separate project path. Keep the four existing NameWriter labels so replay comparisons retain their original keys. The original spans included writing each row. The new spans last until the iterator drops, and production drains each iterator immediately. |
| Remaining | The Go provider factory still selects TermsService. The shared reads! declaration still builds static manifest readers. Project-level name interning still selects SymbolTableService inside LinksService. Move this decision to the edge when the shared manifest contract can own injected collaborators. This PR covers the per-file walk. |
| Local | 78 Go unit tests, the adapter integrations and doctest, formatting and strict Clippy passed. Combined local run passed 863 unit tests across 12 crates, 31 provider and 22 SDK integration tests, plus the locked end-to-end runner check. Asymptote 0.2.4 passed the seven selected tools for formatting, component replays, replay audit, port and collection contracts, allocations and PR Clippy. Twelve metrics held. All 1,590 capture pairs and 3,672 positive observations remained in the inventory. The full suite and workload matrix are outstanding. |
| Workspace | TM found 10,123 violations (26 net cleared since #927, 5,128 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 28 findings and added 2. Suppressions moved from 40 to 40. Ten per-operation dependency findings cleared. The two newly reported construction findings identify the TermsService and SymbolTableService selections above. Of 40 remaining workspace suppressions, 20 cover dynamic dispatch, 16 file length, two static domain interfaces, one collaborator parameter and one validation rule. |
| Remote | [#927](https://github.com/idiomatic-sh/idiomatic/actions/runs/49346675621) queued CI. Verify this head separately. Do not begin tuning before the remaining enforcement and full workload checks. |

### Verify borrowed script blocks before parsing embedded TypeScript · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [8ef06dbaf](https://github.com/idiomatic-sh/idiomatic/commit/8ef06dbaf) on [#926](https://github.com/idiomatic-sh/idiomatic/pull/926). Vue and Svelte replace the contents of the worker's range buffer. The worker reuses one masked byte buffer across visits, clears both after a failed visit and releases oversized storage on reset. No provider state travels in the ranges. |
| Regression | Invalid ranges produced a partial visit. The new cases failed on that behavior before the fix. Inverted, overlapping and out-of-host ranges must stop the walk before the parser sees partial input. The mixed TS and TSX cases use real Vue, Svelte and Oxc adapters and compare masked bytes through non-ASCII text and CRLF boundaries. |
| Review | Opus prompted the real host cases and the invalid offset checks. Multiple script sections still share a single parse and lexical scope as before. This work makes no claim of independent module semantics. |
| Local | The provider suite, formatting and strict Clippy passed. All 1,590 replay pairs and 3,672 positive point observations were retained. |
| Workspace | TM found 10,149 violations (2 net cleared since #926, 5,102 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 2 findings and added 0. Suppressions moved from 40 to 40. Both the caller-owned buffer contract and service operation findings cleared. |
| Remote | [#926](https://github.com/idiomatic-sh/idiomatic/actions/runs/49346600083) queued CI. Verify this head separately. |

### Python grammar and projection ownership · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [d7e0fce6f](https://github.com/idiomatic-sh/idiomatic/commit/d7e0fce6f) on [#925](https://github.com/idiomatic-sh/idiomatic/pull/925). Shape classification belongs to the injected shape service. The literal service extracts raw bodies and the percent parser consumes flags. The segment index is a typed ordinal. |
| Review | Opus questioned a conversion to Option that duplicated validation outside the service. Replaced it with operations on the existing services and a private grammar helper. Added cases for empty and mismatched token envelopes, shape names and the actual format cursor after flags. Opus reviewed the revised implementation. |
| Local | The Python adapter passed 148 unit tests, seven integration tests, one doctest, strict Clippy and formatting. The inventory retained every prior capture and positive point. |
| Workspace | TM found 10,151 violations (10 net cleared since #925, 5,100 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 10 findings and added 0. Suppressions moved from 40 to 40. The ten cleared findings covered validation, discarded errors, untyped integers and service operations. |
| Remote | [#925](https://github.com/idiomatic-sh/idiomatic/actions/runs/49346534186) queued CI. Verify this head separately. The length of the Python walk still needs a cohesion review. |

### Direct numbered-file handoff at the edges · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [b4a4d03fe](https://github.com/idiomatic-sh/idiomatic/commit/b4a4d03fe) on [#924](https://github.com/idiomatic-sh/idiomatic/pull/924). The CLI and SDK now forward the borrowed numbered file directly. Both copies of the six-method fact-source adapter and their eight suppressions are gone. The registry callback also uses a generic type and loses its own suppression. |
| Contract | NumberedConsumer implementations now accept a possibly unsized borrowed source. This is a source change for downstream implementors. Updated the engine, all nine provider benches, their scaffold and the contract suites. The standard From conversion borrows a concrete source for the file lifetime. The existing registry view uses identity conversion. Arbitrary unsized types outside those forms are unsupported. The registry itself still uses dynamic dispatch. |
| Review | Opus flagged compatibility and suggested forwarding all fact-source methods via a blanket reference implementation. Dropped the experimental second delivery port after TM identified interface and role violations. Opus checked coherence and lifetimes in the final implementation. All six fact operations have explicit implementations. Both delivery paths now exercise the same consumer, including duplicate delivery rejection and reader reuse. |
| Local | Strict all-target Clippy passed for language, engine, SDK and CLI, along with 556 unit tests. TM validated 393 assets and the root check passed. All six fresh scaffolds preserved 280 files across regeneration. The 1,590 prior capture pairs and 3,672 positive observations survived. |
| Workspace | TM found 10,161 violations (13 net cleared since #924, 5,090 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 13 findings and added 0. Suppressions moved from 49 to 40. Nine forbidden suppressions and four operation dependency findings cleared. Seven of the removed ignores covered dynamic dispatch and two covered static domain interfaces. |
| Remote | [#924](https://github.com/idiomatic-sh/idiomatic/actions/runs/49341602722) was running. Verify this head separately. Continue to replace the remaining erased registration and project boundaries. |

### Provider service contracts and outbound factories · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [86f8540d1](https://github.com/idiomatic-sh/idiomatic/commit/86f8540d1) on [#923](https://github.com/idiomatic-sh/idiomatic/pull/923). Go separates lookup ports from row projections. Python’s six projections have one port each and fixtures use the worker’s associated node type. Rust uses one fields port with borrowed file data. TypeScript has a word assembly port and a factory per outbound adapter. |
| Review | Opus reviewed all four migrations. Removed a second source of Go lookup selection and added leaf recorder checks. Python seeds fixture symbols independently. The Rust input now carries the element position so the parent and element cannot disagree. The expanded parsed-source test checks order and spans, including both operators, the loop binding and both forms of impl. TypeScript checks fresh and existing dotted targets. |
| Failures and fixes | A Python expected token missed one syntax node. Corrected its test coordinates. Go replay caught incorrect component paths and extra spans. Restored the original writer paths and use opt-in leaf measurements inside them. In an isolated mutation, changing the TypeScript separator to a hyphen kept the point count at one but failed `words.selection` on the decoded target. Restored the separator, then verified the replay and wrong-answer audit. |
| Local | 863 unit tests across the providers, language interface, engine and SDK passed. All 45 provider test targets ran successfully, with 31 tests, plus 22 SDK tests and the benchmark runner check. Asymptote 0.2.4 passed formatting, strict PR Clippy, component replays, replay audit, port and collection contracts and allocation checks. Twelve allocation measurements held. The final Go relation assertion passed 78 unit tests and strict Clippy. |
| Coverage | The 24-package inventory grew from 930 to 936 operations and 1,584 to 1,590 operation and capture pairs. All 3,663 previously positive measurement observations still fired. Five new Go lookups and TypeScript word selection run independently. Three existing TypeScript cases now time a different body and need new comparisons. No speedup claimed. |
| Regression | Added each Go lookup to the unit fixture registry. The production lookup must return the catalog relation and decoded rows expected for that file. Opus flagged the missing relation identity check. The registry covers 28 fixtures across 23 distinct relations. |
| Workspace | TM found 10,174 violations (267 net cleared since #923, 5,077 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 279 findings and added 12. Suppressions moved from 49 to 49. TypeScript cleared 121 net, Python 95, Go 45 and Rust six. No component-replay finding remains. Of the 12 additions, Python accounts for six validation placement findings, two discarded errors, one bare integer and a soft file length finding. Go needs a service implementation and TypeScript returns an owned buffer. Keep these visible for the next pass. |
| Remote | [The earlier check on #918](https://github.com/idiomatic-sh/idiomatic/actions/runs/49326512729) failed workspace enforcement, both consumer and signature configurations and eight timing comparisons in prepare-union and prepare.graph. [#921](https://github.com/idiomatic-sh/idiomatic/actions/runs/49337215545), [#922](https://github.com/idiomatic-sh/idiomatic/actions/runs/49337431218) and [#923](https://github.com/idiomatic-sh/idiomatic/actions/runs/49340962430) were running. Verify this head separately. |
| Remaining | The shared structural key service still needs a worker-owned factory and removal of the per-call batch constructor. Keep the role match on Rust’s cross-file `Field::Base` visible pending verified owner resolution. Continue the unproved service behaviors and construction fixes before performance work. |

### Discover a constructor for each outbound provider adapter · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [d5e98254e](https://github.com/idiomatic-sh/idiomatic/commit/d5e98254e) on [#922](https://github.com/idiomatic-sh/idiomatic/pull/922). Provider-port 0.1.1 owns the shared module and registry. Provider-implementation 0.1.1 owns ordinary constructors, implementations, tests and local data. Language 0.5.45 places the manifest and embedded templates beside their port contracts. Language-crate 0.4.35 checks the whole layout. |
| Defect | Seven valid TypeScript constructors in the pending migration produced 14 findings. A first fix put a spec for just the factory at the implementation directory. That hid six registry and four schema findings without changing source. Discarded that approach. The new scenario requires both diagnostics to survive when a valid factory is present. A sibling constructor cannot stand in for a missing one. |
| Review | Opus identified stale placement counts and questioned sibling scopes. The shared port and its specialized sibling contribute different files. Opus reviewed the revised module ownership. The inventory now covers 57 resolved specs. |
| Local | TM 0.1.7 validated 393 assets. The repository root passed. All six scratch scaffolds preserved 280 files on repeat, including edits to 20 factories. Rendered ordinary, manifest and embedded adapters and rejected a misplaced factory, an unknown file, a wrong registry and a missing schema test in each shape. |
| Workspace | TM found 10,441 violations (9 net added since #922, 4,810 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 75 findings and added 84. Suppressions moved from 49 to 49. The 75 removals were unplaced-file errors. The new checks found 35 missing manifest declarations, 25 module errors, 13 missing constructors, eight embedded declarations and three registry errors. No registry or schema finding disappeared. |
| Remote | [#921](https://github.com/idiomatic-sh/idiomatic/actions/runs/49337215545) and [#922](https://github.com/idiomatic-sh/idiomatic/actions/runs/49337431218) started CI. Verify this head separately. |

### Cargo dependency table depth · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [c6e37ccb6](https://github.com/idiomatic-sh/idiomatic/commit/c6e37ccb6) on [#921](https://github.com/idiomatic-sh/idiomatic/pull/921). Cargo table fields now live directly in the detailed variant of the untagged dependency enum. String and table forms normalize once. Branch, tag and revision move into the dependency without cloning. |
| Review | Opus found no concrete behavioral defect. The regression exercises conditional normal and build dependencies, workspace aliases, registry and repository sources, shorthand and optional flags. The test helper now borrows or owns its input without leaking a box. |
| Local | Formatting, strict Clippy, 98 Rust provider unit tests, nine integration tests, one doctest and 83 audited captures passed. |
| Workspace | TM found 10,432 violations (0 net cleared since #921, 4,819 cleared since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 0 findings and added 0. Suppressions moved from 50 to 49. Removed the deep stored type suppression on the manifest parser. The scan confirmed no replacement diagnostic. |
| Remote | Verify this head separately. The next spec change addresses discovery of provider factories. |

### Rust declaration vocabulary and executable collection ownership · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [0dc346c47](https://github.com/idiomatic-sh/idiomatic/commit/0dc346c47) on [#920](https://github.com/idiomatic-sh/idiomatic/pull/920). Workspace 0.3.18 and language-crate 0.4.34 remove a path exception. Every provider collection item inherits the executable role, factory, test and replay checks. The Rust worker’s measured service owns the exhaustive mapping from 24 typed declarations to their spellings. Three parameter names remain typed constants. |
| Before migration | The two spec changes alone brought the total to 10,596 findings. All 27 additions were replay obligations on Rust declarations. No other path changed. Both the missing implementation and free operation scenarios fail in the former exception directory. The inventory now has 173 executable provider items including all 147 relation readers. |
| Review | Opus identified a potential bypass through a derived public conversion. Replaced it with the service’s private exhaustive match. The ordered spelling test iterates the enum and compares the output with frozen words. A separate table checks every variant and three parameter spellings against the previous item tests. The lookup still runs once per declaration on the selected recorder. |
| Local | Hosted TM 0.1.7 validated all 391 Ryo versions. The root check passed. All six fresh scaffolds regenerated without overwriting any of the 280 files including 20 edited factories. Asymptote passed formatting and Rust provider tests. Strict Clippy, 98 unit tests, nine integration tests, one doctest and 83 replays with wrong-answer controls passed. Consolidating 27 item tests into the service runner lowers the number of test entry points. The expected values and replay answers remain independent. |
| Workspace | TM found 10,432 violations (137 net cleared since #920, 4,819 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 137 findings and added 0. All 50 suppressions remain. All 137 removals were in the Rust provider. |
| Remote | [#920](https://github.com/idiomatic-sh/idiomatic/actions/runs/49331122343) passed root, Tastemaker and Asymptote. Ryo was still running. Check this PR separately. Next address provider ownership and shared contract failures. |

### Direct contract checks of returned functions · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [5a5aee34b](https://github.com/idiomatic-sh/idiomatic/commit/5a5aee34b) on [#919](https://github.com/idiomatic-sh/idiomatic/pull/919). The shared service-contract-test rule 0.1.4 recognizes a direct call to a returned opaque function and a comparison with independent data. The inherited evidence spec, six crate specs, kernel and lock move together. The Ryo implementation and expectations match the parent. |
| Review | Opus found that a function parameter’s own return type could mask a missing answer. The check now follows the outer signature. Added coverage for nested inputs, shadowing, local aliases, wrong receivers, fake subjects, dependent answers, transformations, FnMut and FnOnce. This is syntax evidence. Arbitrary external aliases are unresolved and non-opaque callables stay outside this extension. |
| Local | All 119 rule scenarios passed. The isolated classifier and label case dropped from one finding to zero. TM 0.1.7 validated 319 root versions and 391 in Ryo, including cached proofs. The repository root check passed. Asymptote’s workspace Tastemaker check failed in Ryo with 10,538 new and 346 resolved against its baseline. Root, Asymptote and Tastemaker each had zero new findings. Six fresh scaffolds produced 274 files, growing to 280 with one case each. A second render preserved all hashes including 20 edited factories. |
| Workspace | TM found 10,569 violations (1 net cleared since #919, 4,682 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 1 findings and added 0. All 50 suppressions remain. The sole change against the parent is the Rust classifier’s direct comparison. The 11 new Python contract findings from the parent still need work. |
| Remote | [The parent CI run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49331001193) started on the published commit. Verify both heads separately. Keep all other contract and construction findings visible. |

### Worker-owned grammar traversal and field classification · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [19d336065](https://github.com/idiomatic-sh/idiomatic/commit/19d336065) on [#918](https://github.com/idiomatic-sh/idiomatic/pull/918). Python projection writers use the worker’s node reader. Go readers share the selected roles and declaration dependencies. Rust binds label lookup and a field classifier at construction. TypeScript uses one selection of keys for writing and clearing shape indexes. Capture selection and frozen answers did not change. |
| Review | Opus flagged competing lookup instances, read-only callers depending on writer traits and the lifetime of the classifier clock. The follow-up shares the lookup selections, splits Go read and write bounds and exercises real Rust field spans on, off and on again. Opus reviewed the combined follow-up. TypeScript clears model indexes before and after normal visits. A panic can postpone cleanup until the next walk. Python still specifies the concrete associated node type. |
| Local | Passed 890 library tests, 45 provider suite invocations, 22 SDK tests and the runner build. Asymptote 0.2.4 passed formatting, PR Clippy, component replays, wrong-answer audits, port and collection contracts and memory allocation. All 12 allocation comparisons held. |
| Workspace | TM found 10,570 violations (290 net cleared since #918, 4,681 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 364 findings and added 74. All 50 suppressions remain. All changes were in these four providers. The migration removed 202 construction and 55 operation parameter findings. The additions include 23 naming and 18 interface findings, mainly from colocated traits, and 12 contract findings. Separate the interfaces through their owning components and exercise each writer against independent rows. |
| Remote | [#918](https://github.com/idiomatic-sh/idiomatic/actions/runs/49326512729) passed root and started Ryo. Check this head independently. |
| Next | TM 0.1.7 with service-contract-test 0.1.3 missed a direct assertion on the Rust classifier’s returned function. Reproduced with just the classifier and label contracts. Fix the shared proof and retain the independent result. Continue the outstanding tests and construction fixes before profiling. |

### Case runners for Python and TypeScript · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [16c150f4e](https://github.com/idiomatic-sh/idiomatic/commit/16c150f4e) on [#917](https://github.com/idiomatic-sh/idiomatic/pull/917). Each active runner invokes its case table directly. The TypeScript row collector lives with the contract fixtures so it no longer imports project fixtures. The fixture uses the permitted element path. No changes to production entry points, capture selection or expected answers. |
| Review | Opus confirmed all checks and cases remain reachable. The direct factory assertion and case runner in TypeScript build separate test subjects with the same quiet readers. Their inputs, dictionaries and output rows belong to each case. Python probes use fresh recorders but share a test name, so a panic can stop later probes in that runner. The individual component replays remain selectable. |
| Local | Strict provider Clippy and package tests passed. Integration passed 887 library tests, 45 provider suite invocations, 22 SDK tests and the runner build. Python consolidated 11 test entry points into case runners. Asymptote 0.2.4 passed formatting, PR Clippy, component replays, wrong-answer audits, port and collection contracts and memory allocation. All 12 allocation comparisons held. |
| Workspace | TM found 10,860 violations (43 net cleared since #917, 4,391 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 43 findings and added 0. All 50 suppressions remain. The changes resolved 22 test shape findings, 18 runner findings, two fixture cycle findings and one import finding. All five outstanding shared proof findings from the parent remain visible. |
| Remote | [#917](https://github.com/idiomatic-sh/idiomatic/actions/runs/49326018112) passed root and started Ryo. Check this PR separately. The shared proof obligations for word assembly, callback and row outputs still need work. |

### Worker-owned syntax and declaration readers · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [04b235e90](https://github.com/idiomatic-sh/idiomatic/commit/04b235e90) on [#916](https://github.com/idiomatic-sh/idiomatic/pull/916). The worker selects the Go grammar and result spans, Python lexical and binding services, Rust declaration spellings and TypeScript syntax and file views. Existing capture names and expected rows are unchanged. |
| Review | Opus reviewed the four provider diffs and follow-ups. Replaced a duplicate Go node index with the assembly order. The injected Go writer now changes the expected result spans on two files. Rust verifies leaf calls inside each declaration batch. Python shares its four projections through worker-owned handles. TypeScript ties the reader recorder types to the worker. Its fixture exercises a second read of the published table. |
| Failure and fix | The first combined run expected a Python leaf event without selecting that leaf. The test now selects the point explicitly and checks the unknown origin on its own input. The rerun passed. |
| Local | Strict Clippy, 898 library tests, 45 provider suite invocations, 22 SDK tests and the runner build passed. Asymptote 0.2.4 passed formatting, PR Clippy, component replays, wrong-answer audits, port and collection contracts, and memory allocation. All 12 allocation comparisons held. |
| Workspace | TM found 10,903 violations (797 net cleared since #916, 4,348 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 939 findings and added 142. All 50 suppressions remain. All changes were in these four providers. Of the additions, 49 concern construction, 40 concern test runners and five concern shared contract checks. Some construction findings appeared at unchanged references that share implementation names across providers. |
| Remaining | TM still reports three TypeScript word assembly methods checked by a separate helper and two Python methods checked through callbacks or output rows. Keep the findings. Separate word assembly from reading, then make the two Python results independently observable to the shared checker. See the [TM ledger](TASTEMAKER.md) for the grouped test and passive item issues. |
| Remote | [#916](https://github.com/idiomatic-sh/idiomatic/actions/runs/49319900902) passed root and started Ryo. [#910](https://github.com/idiomatic-sh/idiomatic/actions/runs/49309002294) failed four SDK validation timing comparisons, both boundary signature checks and both consumer scans. The older consumer scans stopped on the numbered factory addressed in #916. Verify the timing issue separately and check this PR on GitHub. Public contracts, suppressions and workspace compliance remain open. Performance tuning is still gated. |

### Public API inventory for higher-ranked returns · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [4b750908d](https://github.com/idiomatic-sh/idiomatic/commit/4b750908d) on [#915](https://github.com/idiomatic-sh/idiomatic/pull/915). The [#908 consumer run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49303847906) stopped before completing its inventory. The pinned Rust grammar rejects a valid higher-ranked trait after another bound in an opaque return. |
| Fix | Inventory now recognizes only complete higher-ranked bound groups in that return position. It blanks the binder in a private parsing buffer, preserves names and byte offsets and requires a clean second parse. Unknown or malformed forms still fail. Rust compilation and signature checks use the original source. |
| Review | Opus challenged a workaround that reordered Ryo’s bounds. Reverted it. A temporary crate now exercises the original order, a public leak, trait signatures, qualified and chained bounds, and malformed inputs. |
| Local | Ruff formatting and lint passed. The boundary suite passed 41 tests with 66 subtests. Asymptote ran the tests and both consumer checks. Both checks finished all 24 libraries and correctly failed with 3,431 public contract violations each, including 3,411 forbidden paths and 20 missing publications. Default and all-feature output matched. This is separate from TM. |
| Workspace | The Ryo subtree matches the parent exactly. TM found 11,700 violations (0 net cleared since #915, 3,551 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 0 findings and added 0. All 50 suppressions remain. |
| Remote | [#915](https://github.com/idiomatic-sh/idiomatic/actions/runs/49319069922) passed root and started Ryo. Verify this PR on GitHub. Continue reducing the exposed API through the owning factories, preserving the consumer gate. |

### CSS, HTML, JSON, Markdown and TOML worker views · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [7fe8f739f](https://github.com/idiomatic-sh/idiomatic/commit/7fe8f739f) on [#914](https://github.com/idiomatic-sh/idiomatic/pull/914). The five workers now own tree publication and bind file views, row readers and lazy model services through 16 component factories. Each view takes the finished tree by reference. The provider’s existing completion clock still includes tree publication. A new nested clock and independently selectable replay measure each view opening. |
| Regression | The first combined run exposed JSON and TOML tests expecting the worker finish point after calling just the view. Check the view point directly and require it inside the finish span on the worker in all five providers. The clocks close on scope exit. Preserve separate worker and storage recorders. |
| Review | Opus reviewed each provider and the combined publication change. Strengthened alternate encoder and parser proofs, derived Markdown owners through the same encoder as row IDs, selected TOML key slots at worker creation and removed the second document graph from the value reader. The CSS port’s factory already requires a cloneable binding. Its concrete implementation compiled and passed the alternate encoder checks. |
| Local | Strict Clippy and 149 package tests passed. Consolidated assertion helpers into the existing case runners. All 112 selected component operations passed 1,127 checks, and all 112 rejected wrong answers. The five added operations reuse independently authored comment rows. On the preceding revision, 884 library tests, 45 provider suite invocations and 22 SDK tests passed. Asymptote passed formatting, Clippy, component replays, replay audit, port contracts, collection contracts and allocation checks with 12 baselines held. The gate runner needed its ignored lockfile from the prior worktree. After matching the manifest and restoring that file, the locked offline build passed on the final revision. |
| Workspace | TM found 11,700 violations (586 net cleared since #914, 3,551 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 664 findings and added 78. All 50 suppressions remain. Of the added findings, 46 appeared in unchanged providers. Twenty-four concern `Output`, 15 concern `ModelService` and seven concern `LabelsService`. Keep these in the raw result until declaration identity and local wiring are checked. |
| Remote | [Go](https://github.com/idiomatic-sh/idiomatic/actions/runs/49317183929) passed root and started Ryo. [#908](https://github.com/idiomatic-sh/idiomatic/actions/runs/49303847906) failed six timing comparisons. The signature gate found 14 factory violations and 4,529 references outside contracts. Both consumer modes stopped parsing the numbered walk factory before inventory completed. Follow up with a regression test and a complete inventory. Verify this PR separately. |
| Next | Keep the findings visible. Address CSS writer contracts, the HTML and TOML test runners and the outstanding per-call collaborators. Provide an owning factory for shared cell encoding, finish the remaining provider service boundaries and verify cross-package identity in TM. TypeScript still needs a worker view migration. Whole-program profiling and optimization remain gated. |

### Go worker file view · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [f666a8488](https://github.com/idiomatic-sh/idiomatic/commit/f666a8488) on [#913](https://github.com/idiomatic-sh/idiomatic/pull/913). The worker finishes the syntax tree, then opens the borrowed file through the injected view. Relation readers keep the selected view and the edge selects coordinate encoding. |
| Regression | Moving tree completion to the worker exposed a stale production entry in the comment capture. Updated the entry to the actual walk call site, kept the published point and added a worker check for the finish event. |
| Review | Opus identified the lost recorder type constraint and weak substitution checks. Bind the recorder through the port’s worker type parameter, supply an alternate encoder and verify two CRLF rows. A distinct storage recorder checks attribution. |
| Local | Formatting, strict Clippy, 68 unit tests, three integration checks and one doctest passed. All 66 component replays passed and rejected wrong answers. |
| Workspace | TM found 12,286 violations (23 net cleared since #913, 2,965 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 24 findings and added 1. All 50 suppressions remain. The remaining new location is `CellsService` in the provider factory. The shared relations crate still exposes the concrete codec without an owning factory. Keep this visible until that surface is migrated. |
| Remote | The [parent](https://github.com/idiomatic-sh/idiomatic/actions/runs/49315738805) passed root and Tastemaker while Ryo and Asymptote were running. Verify this PR on GitHub. Continue the five format providers and address remaining shared collaborator construction at its owning boundary. |

### Worker measurement scopes · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [223cbf96f](https://github.com/idiomatic-sh/idiomatic/commit/223cbf96f) on [#912](https://github.com/idiomatic-sh/idiomatic/pull/912) adds a same-thread guard to the instrumentation contract. Iterators can keep production work under the selected clock until consumed or dropped. Nested guards must close in reverse order. Unwinding closes a span without recording a successful outcome. |
| Local | Both Asymptote instrumentation checks passed. Recording and disabled builds passed contract tests and strict Clippy. The iterator probe took 45,073 instructions and allocated nothing with instrumentation off, matching the bare loop in this check. This is a component result only. |
| Review | Opus prompted a separate iterator benchmark, recording tests for unwind and invalid nesting, and a compile-fail check with an unambiguous point argument. Making the guard transferable broke that check. Retained the explicit drop contract. Both API snapshots also needed five previously present measurement methods. |
| Workspace | The Ryo tree is byte-identical to the parent, so its scan applies here. TM found 12,309 violations (0 net cleared since #912, 2,942 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 0 findings and added 0. All 50 suppressions remain. |
| Remote | Asymptote’s saved Ryo TM comparison on #912 remains red with 12,278 introduced and 346 resolved. Verify the instrumentation jobs on GitHub. Next use this scope for streaming file views and verify that the worker receives the production points. |

### Borrowed results and mutable outputs · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [f3c76c7db](https://github.com/idiomatic-sh/idiomatic/commit/f3c76c7db) on [#911](https://github.com/idiomatic-sh/idiomatic/pull/911). The service test rule recognizes a direct result field, an untransformed iterator collected in order, and the before and after state of the same mutable output. The rule checks Rust syntax. The claim covers only the asserted projection. Runtime checks and replay mutations remain necessary. |
| Local | TM validated 319 root and 391 Ryo versions. All 100 service rule scenarios passed. Fresh renders of all six crate specs preserved edits to 20 generated factories on a second run. The isolated HTML, CSS and JSON examples passed. |
| Review | Opus found expected values mutated by the service and locally redefined iterator and vector names. Added rejection scenarios for those paths as well as changed outputs, borrowed substitutes and reordered results. |
| Workspace | TM found 12,309 violations (0 net cleared since #911, 2,942 since the 15,251 baseline). Comparing rule, path, message and multiplicity removed 0 findings and added 0. All 50 suppressions remain. |
| Remote | [#911](https://github.com/idiomatic-sh/idiomatic/actions/runs/49310052628) passed root checks while Ryo was running. [#907](https://github.com/idiomatic-sh/idiomatic/actions/runs/49297934540) failed 19 timing comparisons. Its boundary checks reported 3,439 consumer violations, 14 factory violations and 4,534 references outside contracts across 24 crates. These checks overlap and must stay separate from the TM count. Verify this PR on GitHub and continue the provider migration. |

### Project input clocks · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#910](https://github.com/idiomatic-sh/idiomatic/pull/910). The [selector](../../../projects/ryo/crates/languages/interface/src/project/concepts/inputs/service.rs) measures only the selected constructor. One recorder clone before the clock preserves the original handle for the constructor. Each port retains its original behavior and its own replay. |
| Evidence | Both new [captures](../../../projects/ryo/crates/languages/interface/tests/fixtures/project_inputs) first matched their independent answers and failed three recording checks each without the production clocks. With the clocks present, each selector ran exactly once and matched its own entry. The downstream behavior still runs to verify the answer. Removing an expected output or changing it must fail. |
| Review | Opus initially questioned whether the replay bypassed selection or relabeled a downstream clock. On review of the complete run methods, named-point selection and negative logs, it confirmed that both production calls run and only the requested point supplies the timing. |
| Local | Language verification passed 246 unit tests, contracts, compile and allocation checks, 1,426 replay checks across 40 component and four workflow operations and 104 wrong-answer controls. Both focused replays matched their named point’s wall and thread CPU times exactly. Combined integration passed 882 library tests across 12 crates, 45 provider integration targets, 22 SDK tests, nine provider capture controls, the standalone workload runner and strict Clippy. The integration run of Asymptote covered format, Clippy, replay, audit, port, collection and allocation checks. All 12 allocation comparisons held. These are correctness results. They do not establish a performance gain. |
| Workspace | [Source at 23d5e923a](https://github.com/idiomatic-sh/idiomatic/commit/23d5e923a) ran through the full workspace check. TM found 12,309 violations, down 1 from 12,310 on #910 and 2,942 from the original 15,251. Comparing rule, path, message and multiplicity cleared 1 findings and added 0. All 50 suppressions remain. |
| Remote | GitHub passed the root jobs on [#909](https://github.com/idiomatic-sh/idiomatic/actions/runs/49308649681) and [#910](https://github.com/idiomatic-sh/idiomatic/actions/runs/49309002294), plus the Tastemaker and Asymptote jobs on #909. Both Ryo jobs are running. This branch requires its own remote result. |
| Next | Start with the file-view and walked-value dependencies. On #908 the two construction rules reported 283 and 281 uses of FileViewService respectively, with overlapping call sites. Seven providers need 14 file-view and walked-service factories across 59 relation items. TM dry runs resolved all 14 missing factories and preserved the existing HTML and CSS comment reader factories. The item template already takes dependencies. Preserve the dispatcher signature and the worker and storage measurement split. HTML and CSS have a direct worker-to-item path. JSON, Markdown and TOML also carry a view in file data. Preserve lazy materialization while moving that collaborator to the owning service. TypeScript and Go need both worker and relation wiring. Rust already has a file-view factory. Python has no matching service. Prove the construction pattern against the reader and collection templates before migrating any provider. |

### Project entry collector · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#909](https://github.com/idiomatic-sh/idiomatic/pull/909). The [language root](../../../projects/ryo/crates/languages/interface/src/factory.rs) selects project inputs directly and binds a provider’s entry source and recorder behind the entry collector contract. The sole public crate factory remains `factory::new`. The concrete `ProjectEntryService` export is gone. External callers of this helper must use the linked project’s `project_entries`. |
| Scope | A linked project owns its recorder and provider. The collector borrows them after the demand check, avoiding a self-reference. Three fields of the linked project and dispatcher became crate-visible to allow those borrows at the root. The collector remains private. A repository search found no direct construction outside its component factory. |
| Proof | Opus found three calls skipped by empty demand and Python fixtures that called the append callback directly. HTML, JSON and Markdown now check that the source is absent. Python sends supported demand through the linked production port. The shared collector test verifies zero calls, the transition to one, preserved entries, ordering, duplicates and recorder counts. |
| Local | The first scan found two new recorder issues. Constraining the constructor itself to Instruments cleared both in isolation. Strict all-target Clippy, 471 library tests across five packages, 1,408 interface replay checks and 102 negative controls passed. The existing append captures exercise the collector through the linked project. |
| Workspace | [Source at a660e827d](https://github.com/idiomatic-sh/idiomatic/commit/a660e827d) ran through the full workspace check. TM found 12,310 violations, down 5 from 12,315 on #909 and 2,941 from the original 15,251. Comparing rule, path, message and multiplicity cleared 5 findings and added 0. All 50 suppressions remain. |
| Remote | [#909](https://github.com/idiomatic-sh/idiomatic/actions/runs/49308649681) is running. This branch requires a separate remote result. |
| Next | Verify both project input constructor clocks independently of the returned ports. |

### Returned service contracts · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#908](https://github.com/idiomatic-sh/idiomatic/pull/908). The six crate designs and the kernel resolver now select [service-contract-test 0.1.2](../../../tastemaker/rules/service-contract-test/0.1.2/rule.toml) through the shared evidence and injected component specs. No manifest registration is required. |
| Behavior | The checker must receive every consumed subject from the sibling factory in one call. It can prove an opaque returned port by comparing one of that port’s local, infallible value operations against an independent answer. The rule matches the implemented contract by crate and module path. Borrowed selectors and direct methods on the same service also have coverage. Unit and fallible operations retain their dedicated effect and result obligations. |
| Negative controls | The prototype missed mixed fake and real constructors, an answer from a sibling, and a nested placeholder. Review found file-local assertion replacements, compound writes and two mutations in bindings. The corresponding scenarios now reject all of them. A third independently consumed subject works. A circular direct answer and a second implementation failed even before the additional guard tying both proofs to the same checker and service. |
| Local | TM 0.1.7 validated 391 definitions, including 67 scenarios in the shared rule. All six fresh crate designs generated with 20 edited factories preserved. The real nested checker passed in isolation. All nine provider checks initially misclassified a helper calling assert_eq! as a replacement macro. A regression failed before restricting the check to the declared macro name, then passed alongside the nine real fill checkers. Root Asymptote checks covered TM, TOML formatting, editor configuration, spelling and merge markers. Claude Opus reviewed the changes and the first follow-up. |
| Workspace | [Source at b9c6fa23f](https://github.com/idiomatic-sh/idiomatic/commit/b9c6fa23f) ran through the full workspace check. TM found 12,315 violations, down 2 from 12,317 on #908 and 2,936 from the original 15,251. Comparing rule, path, message and multiplicity cleared 2 findings and added 0. All 50 suppressions remain. |
| Remote | [#906](https://github.com/idiomatic-sh/idiomatic/actions/runs/49290822830) failed architecture and the scheduler job wall clock in the Ruff query capture. No timing baseline changed. The checks on [#907](https://github.com/idiomatic-sh/idiomatic/actions/runs/49297934540) and [#908](https://github.com/idiomatic-sh/idiomatic/actions/runs/49303847906) were running at this checkpoint. This PR needs its own result. |
| Next | Move the nested input constructor to the crate root. Give both selections their own independently measured replay. Keep direct service contracts and their downstream captures. |

### Private project inputs across all providers · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#907](https://github.com/idiomatic-sh/idiomatic/pull/907). All nine providers, CLI, SDK, the workload runner and generated examples now reach the two project inputs through [one factory](../../../projects/ryo/crates/languages/interface/src/factory.rs). Callers import `ProjectInputsServicePort` to select one dependency. The classifier contract is now `FilesServicePort`. |
| Scaffolds first | TM 0.1.7 validated 391 definitions. All six crate designs rendered and all 20 edited factories survived regeneration. The starting inventory found ten diagnostics in the two components and 73 caller files. |
| Construction | A single-use binding moves the caller’s recorder into the selected constructor. A counter test verifies that its sibling stays unbuilt. Callers can substitute either port at registration. The existing registration policy owns the pending publication. The compiler proved that an external caller can substitute a classifier and cannot reach either private factory or the file service directly. |
| Review | Claude Opus flagged a second public registration path and a redundant service. Both were removed. Follow-up review found that a macro could shadow a caller’s `prepare()`. The focused regression failed with E0061, then passed with the helper scoped to its own initializer. Rustdoc separately compiled and ran the README example. |
| Measurement | The replay harness selects the component point when one is present. The manifest replay reported the same wall and CPU times as its production point. Candidate normalization now reuses the linked language’s recorder. Four fixture owner paths changed, with the same input and expected values. |
| Local | All 882 library tests across 12 crates, 45 provider integration targets, 22 SDK integration tests and the language UI, contracts and allocations passed. The workload runner checked offline and locked. Strict Clippy passed for all 12 crates. All 25 focused captures passed 224 checks, and all 25 incorrect answers were rejected. Asymptote passed doctests, formatting, Clippy, component replay, audit, port and collection contracts and allocation gates. All 12 allocation comparisons held. The normalization test now asserts allocation identity through the port. Opus found no further regressions on review of this change and the final macro fix. |
| Workspace | [Source at 1748c84df](https://github.com/idiomatic-sh/idiomatic/commit/1748c84df) was held fixed for the scan. TM found 12,317 violations, down 8 from 12,325 on #907 and 2,934 from the original 15,251. Matching rule, path, message and multiplicity cleared 12 findings and added 4. 50 suppressions remain. |
| Remote | At publication the Ryo jobs on [#906](https://github.com/idiomatic-sh/idiomatic/actions/runs/49290822830) and [#907](https://github.com/idiomatic-sh/idiomatic/actions/runs/49297934540) were still running. This branch needs a separate remote result. |
| Next | Bind the nested input factory directly at the edge. Measure each selection independently and add the corresponding captures. Teach the shared contract rule to follow an opaque returned port while rejecting unrelated transformations and dependent expectations. The existing 25 replays cover the downstream work and registration. They do not measure the selector itself. |

### Project context at registration · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#906](https://github.com/idiomatic-sh/idiomatic/pull/906). The [provider call](specs/language.md#project-construction-in-the-providers) now takes typed `ProjectDependencies` with the classifier and observation policy. All nine providers, CLI and SDK registration, test builders and the workload runner use the new signature. Existing callers that supply only the classifier must update. |
| Scaffolds first | TM 0.1.7 validated 391 definitions. Each of the six crate designs generated in isolation and all 20 authored factory edits survived regeneration. The new forwarding check rejects replacing or shadowing the selected project inputs. Before migration the workspace went from 12,345 to 12,354 findings with 50 suppressions. Each provider needed the new receipt method. |
| Compiler | Generated project files in an isolated JSON provider hit 16 required blanks. Filling them and binding the associated types passed its project test. Removing the receipt method then failed with E0046. The generated walk selector still needs a shared implementation. |
| Substitution | Each provider in both registration paths returned the deliberately truncated receipt selected by the test, including unmatched requests and supported per-file reads. The host compared against its original observations and rejected the incomplete answer. Valid results reuse the verified vector. When no provider runs the host supplies its own batch. |
| Measurement | TM rejected a separate top-level project-context suite because the service is nested. Both cases use the existing project request support and run individually through the performance target. The shared contract checks borrowed identity and ordered values, including duplicates. Both project operations use the recorder selected by the caller. Five new captures cover receipts and four lookups on identical input. All 45 checks passed and all five wrong answers failed. The nine existing classifier captures and their negative controls also passed. |
| Local | All 878 library tests in the 12 affected crates, 45 provider integration targets and 22 SDK integration tests passed. Language and CLI library tests passed again after review. Strict Clippy passed across these 12 crates. The standalone workload runner initially lacked its ignored lockfile. Offline resolution followed by locked all-target checking passed. Asymptote passed workspace doctests and the selected formatting, Clippy, replay, audit, port, collection and allocation checks. |
| Review | Claude Opus reviewed the templates, implementation and follow-up. Added independent lookup answers and demonstrated the host rejection. The performance target already declares the project request module. The final build, strict Clippy and executed replays resolved the review questions about reachability and trait bounds. Kept the same clock naming convention as the classifier. Exact capture comparisons guard against spelling changes. |
| Workspace | [Source at 5c5161784](https://github.com/idiomatic-sh/idiomatic/commit/5c5161784) has 12,325 findings, down 20 from #906 and 2,926 from 15,251. Matching rule, path, message and multiplicity removed 23 diagnostics and added 3 on the public project-context factory. All 50 suppressions remain. A scan interrupted by a source edit was discarded. |
| Remote | [#903](https://github.com/idiomatic-sh/idiomatic/actions/runs/49280437630) failed architecture and timing, including float-text binding, a query load hit and session reporting. [#904](https://github.com/idiomatic-sh/idiomatic/actions/runs/49281593515) failed architecture. [#905](https://github.com/idiomatic-sh/idiomatic/actions/runs/49284801426) flagged Python timings for `analysis.expression_shape`, `fill.constant_key.key` and `parser.pep621.valid` in addition to the same boundary checks. [#906](https://github.com/idiomatic-sh/idiomatic/actions/runs/49290822830) was running at the last check. This branch still needs its own CI verdict. |
| Next | The shared language crate exposes its classifier and context component factories across crates. Resolve access through the single crate boundary while retaining independent substitution. Candidate inventory normalization still bypasses its contract. Full workspace enforcement, whole-program profiling and workload parity remain open. |

### Private project factories across nine providers · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#905](https://github.com/idiomatic-sh/idiomatic/pull/905). The [project factories](specs/language.md#project-construction-in-the-providers) bind the caller’s classifier and instruments. Each provider exposes its project use case through a private implementation and one crate-visible constructor. The public provider signature is unchanged. |
| Discovery | The parent has 273 findings in project modules and their children. Nine missing factories, nine exposed implementation modules and nine mismatched owner names generated multiple diagnostics each. Count findings separately from defects. |
| Scaffolds | TM 0.1.7 validated all 391 Ryo definitions. All six designs generated in isolated workspaces. Repeating the commands preserved edits to 20 factories. The generated project reader in a JSON provider checkout failed on all 13 author blanks. Filling those blanks and specifying the provider’s associated types passed the JSON project unit suite. The planned walk selector still needs a shared implementation. The live factory receives the classifier directly. |
| Compiler | The clean control compiled. Importing the private use case from each provider root failed with E0603 in all nine crates. Requiring the wrong derived model on the Go, Python, Rust and TypeScript manifest plans failed with E0271 in all four. The plans accept alternate implementations that supply the same private model and required per-file capabilities. |
| Local | The CLI replaced the file classifier across the entire registry and verified both changed and unchanged paths. Strict Clippy across all nine providers and all targets passed. All 564 provider library tests and 45 integration targets passed, including conformance, allocation, numbered reads, points and routes. |
| Review | Claude Opus reviewed construction, routing, static constraints and the scaffolds. Follow-ups preserved the fixture capabilities, put manifest markers with provider types, wired the classifier in the template and retained the existing clock identifiers. The TypeScript reader now owns the same adapter order and refusal handling previously in the crate root. Rust uses the same port binding for production and fixtures. |
| Remote | [#900](https://github.com/idiomatic-sh/idiomatic/actions/runs/49278064442) failed the UI test repaired in #901, architecture checks and timing. All nine `walk.comment` clocks changed paths, losing comparison with #898. The job reported 3,439 public contract violations, 14 factory violations and 4,526 out-of-contract signature references. These overlap with TM findings. Reconcile timing identities without dropping the old comparison. |
| Remote follow-up | [#901](https://github.com/idiomatic-sh/idiomatic/actions/runs/49278084800) reported timing regressions for Python comment reads and query session counters. [#902](https://github.com/idiomatic-sh/idiomatic/actions/runs/49279653276) flagged Rust TOML parsing and SDK validation. Both retain failing architecture checks. Reproduce the paired timings before attributing them to a change. |
| Regression | The TypeScript fixture accepted `otherpackage.json` by suffix. Production compares the full basename. Removed the fixture dispatcher, injected the four readers separately and added a regression case that combines an unclaimed basename with a refusal. The same input ran through the real reader and fake. Applied to #905, the fake returned one package and one refusal. It now returns zero packages and one refusal. TM rejected the initial stand-alone test and the final case runs in the required table. |
| Replays | All nine `project.primary_role` captures reached production, matched the expected path classification and verified the original named point and call count. All nine wrong-answer controls failed as required. No capture was regenerated. |
| Context inventory | Five providers choose `ProjectContextService` inside operations. CSS and JSON copy observations directly. Rust and TypeScript accept a context but their provider factories choose it. The shared [linked dispatcher](../../../projects/ryo/crates/languages/interface/src/project/concepts/linked/service.rs) can skip resolution entirely when no demand matches. Prove edge selection on both paths and on Python’s per-file lookups. Keep the [receipt check](../../../projects/ryo/crates/languages/interface/src/connection/concepts/language_port/service.rs) independent so a bad substitute cannot validate its own answer. |
| Scaffold follow-up | The generated test has a required construction blank. The example used outside scaffold mode still calls `crate::build_project(QuietKit)` in the contract-test template and in 39 embedded examples in the language spec. Update the example and its scenarios when binding the context alongside the classifier. |
| Asymptote | The seven selected checks for formatting, Clippy, component replays, replay audit, port and collection contracts and allocation passed with 12 held performance checks. The final test-table edit also passed the nine provider library suites, strict Clippy and formatting. Workspace timing and architecture remain separate gates. |
| TM | On [the integrated revision](https://github.com/idiomatic-sh/idiomatic/commit/fae2d2989), **12,345 findings, 50 suppressions and zero undecided**. Compared by rule, path, message and multiplicity with #905, 266 findings disappeared and none appeared. Project paths went from 273 to 31. Overall this is 2,906 fewer findings than the [15,251 baseline](specs/inventory.md), including corrections to rules. |
| Next | Move remaining context, symbol and module choices out of project operations. Normalize Python’s helper service and six fixture placements and repair Rust’s project port naming and parameter leak. Check this PR’s own remote run separately. No performance lift has started. |

### Adopt the published Tastemaker patch · 2026-12-14

| Evidence | Result |
|---|---|
| Scope | Stacked on [#904](https://github.com/idiomatic-sh/idiomatic/pull/904). All nine tool manifests request 0.1.7. The root installer derives its version from the root manifest. Ryo 0.2.1 already supplies the language adapters used by the released TM engine. Both defects were in TM. |
| Published | [#854](https://github.com/idiomatic-sh/idiomatic/pull/854) fixed nested selections and empty parent groups. [#889](https://github.com/idiomatic-sh/idiomatic/pull/889) fixed stale check results during edits. [#899](https://github.com/idiomatic-sh/idiomatic/pull/899) published the version change for the [0.1.7 release](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-tastemaker-v0.1.7). |
| Installed | Verified the commit and GitHub artifact digest for the Linux ARM64 [release build](https://github.com/idiomatic-sh/idiomatic/actions/runs/49272804060). The public archive passed the official checksum and its executable matched the tested build byte for byte. Its SHA-256 was `2380adc628f16a4985282ffdcfcf6d157bdc2e16a114af0e05bdc7854c1c6e25`. |
| Local | All 319 shared and 391 Ryo definitions validated. The five example projects matched all 75 expected finding paths and rules with exact multiplicity. Each of the six [crate examples](specs/README.md) generated its selected children in one command. There were 274 files, 280 with six selected captures. Running the commands again preserved all 280 files including edits to 20 factories. All six also worked from empty parents. |
| Cache | In an isolated workspace, add an unplaced source file during a 14-second scan. The completed report showed all four new diagnostics. Two warm runs of 0.11 seconds each and a full rebuild without the cache reproduced the same report byte for byte in that directory. Removing a service during a second scan made that in-flight report incomplete. The next two checks each reproduced the clean 993-finding result. A scan interrupted by edits must be repeated. |
| Remote | The [benchmark migration](https://github.com/idiomatic-sh/idiomatic/actions/runs/49281593515) and this patch adoption each need a separate remote verdict. Claude Opus reviewed the pin changes and adoption documentation. |
| Remaining | Full Ryo scans on 0.1.6 and 0.1.7 matched exactly by rule, path, message and multiplicity. **12,611 findings and 50 suppressions** remain. The Asymptote Tastemaker check still fails, reporting 12,580 introduced and 346 resolved against its saved comparison. Those are different comparisons. No baseline was reset. |

### Typed provider benchmarks · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | Based on [#903](https://github.com/idiomatic-sh/idiomatic/pull/903). [Provider implementation](https://github.com/idiomatic-sh/idiomatic/commit/53025eff1). [Contract and scaffold](specs/language.md). The nine Divan targets bind the typed reader at registration and pin supported non-tree relations. They keep the workload names, sizes, real input order and output assertions. Historical timings include the erased reader. Establish fresh baselines before comparing optimizations. |
| TM | Declaration changes raised the original 297 template findings to 324 on unchanged provider source, 36 per language. On the final revision all 324 cleared with zero new findings. **12,611 findings, 50 suppressions and zero undecided** remain. The first scan found one Python corpus access hidden inside a vector macro. Moving the real file read outside the macro made it visible. |
| Local checks | All nine provider benchmark smoke tests and strict benchmark Clippy passed. Asymptote reported zero new benchmark Clippy findings against #903. A shared Cargo target produced a missing-file error in the collection-contract documentation build. With a clean isolated target, the five selected checks passed, including both contract checks. |
| Review | Claude Opus identified growth-state reuse and a possible stale TypeScript row count. Preserve independent workers for seven providers, fresh per-size storage on Python and the existing shared TypeScript worker. Clear TypeScript rows before each visit. The sampler starts wall time after reading thread CPU and stops it before the second CPU reading. |
| Remote | [#902](https://github.com/idiomatic-sh/idiomatic/actions/runs/49279653276) and [#903](https://github.com/idiomatic-sh/idiomatic/actions/runs/49280437630) have CI runs. Check this benchmark PR independently, including the newly selected Clippy job. |

#### Growth findings

The gate compares the fastest of five reads for 2,500 and 10,000 generated items against a fivefold limit. Invoking the binaries with `--bench` and a filter selecting no Divan samples runs their mandatory growth checks. These local diagnostic runs shared the machine with other work. They do not establish a quiet baseline.

| Provider | Parent test build | Typed test build | Typed Cargo bench profile |
|---|---:|---:|---:|
| Rust | 28.78× | 26.60× | 34.58× |
| Go | 9.00× | 8.59× | 9.15× |
| TypeScript | 7.30× | 7.05× | 7.59× |
| JSON | Unchecked | Passed | 5.15× once, then five passes |
| CSS, HTML, Markdown, Python, TOML | Unchecked | Passed | Passed |

Both test builds used optimization level 2 with debug assertions. Investigate the three repeated failures separately. Start by counting visits to sibling nodes for Go’s [documentation lookup](../../../projects/ryo/crates/languages/adapters/go/src/domain/go_names/service.rs). For TypeScript compare parser and flow passes, including the decoded-name fallback. Profile Rust first by relation. Keep the threshold, investigate JSON variability and repeat on an idle machine. The full cold, warm and incremental comparisons remain pending.

### PR Clippy coverage for provider benchmarks · 2026-12-14

| Evidence | Result |
|---|---|
| Defect | Asymptote 0.2.4 skipped `clippy-benches` for a CSS provider benchmark under `benchmarks/` while running it for `benches/`. The old CI assertion required the narrower path. |
| Protection | Use a single Git glob for both layouts. Check the selected tracked file set against the two expected directories, require nonempty coverage, and reject overmatches. Ryo has 144 files under `benches` and 2,156 under `benchmarks`. Tastemaker still uses its existing target for 18 files. |
| Proof | The plan selected each Ryo provider and the real Go and Rust diff. A CI-only diff skipped the tool. 653 CI tests and seven subtests passed. The final Asymptote `ci-tests` check passed again. Claude Opus reviewed the selection and test. |
| Publication | Stacked on [#902](https://github.com/idiomatic-sh/idiomatic/pull/902) before the nine benchmark migrations. Verify the benchmark PR runs the check remotely. |

### Scoped concrete-role checks · 2026-12-14

| Evidence | Result |
|---|---|
| Problem | An operator item named `Rows` made other crates' generic parameters with the same spelling appear to be concrete implementations. Enum variants could collide too. Type references to an actual implementation remain subject to the rule. |
| Fix | [Resolve generic parameters and bound names](https://github.com/idiomatic-sh/idiomatic/commit/2ec661e69) and [limit variant proof to the same file](https://github.com/idiomatic-sh/idiomatic/commit/c3bd17fc5). Keep diagnostics under ambiguous imports, conditional declarations and uncertain cross-file ownership. |
| Review | Claude Opus found possible false negatives from path-based ownership across independent crate roots, disabled modules and shadowed names. Removed the path inference and added regressions for lexical scope and shadowing. All 33 rule scenarios, 319 shared definitions and 391 Ryo definitions passed on hosted TM 0.1.6. |
| Local | The final provider implementation on [#900](https://github.com/idiomatic-sh/idiomatic/pull/900) passed the eight scoped Asymptote checks again. The run held 12 performance checks. It did not run the full timing suite. |
| Remote | [#897](https://github.com/idiomatic-sh/idiomatic/actions/runs/49266734175) and [#898](https://github.com/idiomatic-sh/idiomatic/actions/runs/49269022599) failed the architecture and relation fixture gates. #898 also flagged the two Rust TOML parser cases and TypeScript syntax reading. [#900](https://github.com/idiomatic-sh/idiomatic/actions/runs/49278064442) and [#901](https://github.com/idiomatic-sh/idiomatic/actions/runs/49278084800) have separate runs. |
| TM | A clean scan changed 12,934 findings to **12,908**, with 50 suppressions and zero undecided. Only the role rule changed, from 1,129 to 1,103 diagnostic records. These 26 resolved findings are rule corrections. There are no production changes. |

### Relation membership compile-fail fixture · 2026-12-14

| Evidence | Result |
|---|---|
| Failure | [PR #896’s Ryo job](https://github.com/idiomatic-sh/idiomatic/actions/runs/49265350113) reported a failed `idiomatic-sh-ryo-relations::compile_fail::ui`. The local Rust 1.100.0 run reproduced an unintended E0046 in addition to the expected E0277. |
| Fix | `RelationsItem` gained `COLUMNS`. The [external implementation](../../../projects/ryo/crates/kernel/relations/tests/ui/fail_relation_defined_by_a_language.rs) now supplies the same columns as the catalog item it models. It still lacks membership. |
| Verified locally | The original stderr snapshot rejects only the missing `CatalogMembership: From<[Local; 0]>` bound. Cargo and the CI Nextest profile passed. Claude Opus reviewed the change. No snapshot or expected diagnostic changed. |
| Remaining | An independent [query and SDK timing failure](https://github.com/idiomatic-sh/idiomatic/actions/runs/49265350113), the architecture migration and the new PR’s CI verdict remain open. |

### Worker-owned relation readers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | Stacked on [#898](https://github.com/idiomatic-sh/idiomatic/pull/898). [Contract](https://github.com/idiomatic-sh/idiomatic/commit/23d9fdfa9), [measurement rule](https://github.com/idiomatic-sh/idiomatic/commit/b39194bfe), [provider implementation](https://github.com/idiomatic-sh/idiomatic/commit/d75ab99f3). |
| Baseline | The stricter contract raised 117 findings on unchanged code, 13 per provider. Two clean scans matched at 13,394 findings, 50 suppressions and zero undecided. Hosted TM 0.1.6 validated 391 definitions. |
| Protection | All nine providers now bind the selected typed readers and recorder once per walk worker. The [dispatch contract](specs/language.md#worker-dispatch-contract) checks 147 relations and a measured comment replay per provider. Each replay still has the same selector, inputs and expected results. Only the dispatch source and point moved. |
| Negative evidence | In disposable copies each of the nine worker tests rejected a storage recorder substituted for the worker and an incorrect expected row count. All 18 deliberate failures were detected. These probes target the measured comment path. They do not prove every specialized operation has a separate timing span. |
| Review | Claude Opus flagged grammar code and name drift and premature publication of Python analysis state. The interrupted Python case failed before the fix. Its follow-up checks direct and lazy reads in the standard case suite. Go, Rust and TypeScript compare the worker’s published names against their field codes. Typed borrowed projections keep lazy index creation inside relation timing. Python’s specialized format reads, notes and rendering still need separate attribution checks. |
| TM | The [last implementation scan](https://github.com/idiomatic-sh/idiomatic/commit/d041e28d7) found **12,934 findings, 50 suppressions and zero undecided**. By rule and path, 490 diagnostics disappeared and 30 appeared relative to the locked contract. This is a net reduction of 460 for this migration and 2,317 from the original 15,251 including rule changes. Remaining findings include Python’s special operations and Rust worker construction. |
| Local | Strict Clippy, all-target workspace check, 1,485 library tests on the integrated revision and 45 provider test targets passed. The final Python and TypeScript reruns passed 148 and 97 library tests after moving assertions into shared case tables. The eight selected Asymptote checks passed during integration, including both replay gates and allocations. Final revision and remote checks are tracked separately. |
| Remote | [#896](https://github.com/idiomatic-sh/idiomatic/actions/runs/49265350113) is red on architecture, the relation compile-fail fixture and query and SDK replay timing. [#897](https://github.com/idiomatic-sh/idiomatic/actions/runs/49266734175) and [#898](https://github.com/idiomatic-sh/idiomatic/actions/runs/49269022599) were still running. This PR requires its own checks. |
| Next | Repair the missing member of the negative relation fixture. Verify shared role resolution and typed benchmark scaffolds before changing the nine provider workloads. Keep performance tuning on hold. |

### Walk reader discovery · 2026-12-14

| Evidence | Result |
|---|---|
| Scope | Stacked on [#897](https://github.com/idiomatic-sh/idiomatic/pull/897). [Check the assigned contract](https://github.com/idiomatic-sh/idiomatic/commit/7d488313f), [isolate nested readers](https://github.com/idiomatic-sh/idiomatic/commit/30c8f9f5a) and [check deletion of the entire walk](https://github.com/idiomatic-sh/idiomatic/commit/6ab89b1ea). No Rust implementation changes. |
| Baseline | The missing walk factory previously hid 53 missing files. All nine providers lack the fills module, factory, interface, service and test. Eight also lack the reader list. Two independent workspace scans found 13,277 findings, up from 13,224. No prior finding disappeared. Suppressions held at 50 and undecided checks at zero. |
| Scaffold | With one named replay per example, TM 0.1.6 generated 31 domain, 29 domain adapter, 46 CLI, 19 SDK, 107 provider and 21 workflow files in one command per crate. All 253 matched the completed render. The [workflow issue](https://github.com/idiomatic-sh/idiomatic/pull/854) required three more commands for the other 27 files. A second render preserved 280 files including 20 hand-edited factories. |
| Proof | Hosted TM validated 391 versions. Removing a walk factory and its entire reader tree from the generated provider produced all six reader count failures. Removing the walk produced the parent contract failure. Regeneration restored the missing reader tree. The six unfinished scaffolds still had 997 findings. Generated files alone do not establish behavior or measured coverage. |
| Review | Claude Opus reviewed the rule and scenarios. The revised checks cover partial scopes, sibling and nested readers, non-Rust project files and the missing walk. |
| Checks | The final local scan agreed at 13,277. That is 1,974 fewer open diagnostics than the [15,251 pre-migration baseline](specs/inventory.md), including rule corrections. The Asymptote run of formatting, gate checks and TM remained red on TM. [#897 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49266734175) was still running. This branch needs its own verdict. |
| Next | Align the [walk reader template](specs/language.md#worker-dispatch-contract) with the worker's existing typed relation methods before migrating providers. Retain engine control of lazy reads and independent fixture checks. |

### Shared provider fixture expectations · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [#896](https://github.com/idiomatic-sh/idiomatic/pull/896) introduced measured keyed checks. The next branch contains [external modules](https://github.com/idiomatic-sh/idiomatic/commit/26b6db2fc), [three provider migrations](https://github.com/idiomatic-sh/idiomatic/commit/dfa40bcd6), [fixture update checks](https://github.com/idiomatic-sh/idiomatic/commit/c75f2879e), [private imports](https://github.com/idiomatic-sh/idiomatic/commit/a688dddef) and [verified hashes](https://github.com/idiomatic-sh/idiomatic/commit/e249daa79). |
| Baseline | Python lacked 52 fixture files and 52 declarations, TypeScript 36 and 36, Rust two and two. The two placeholder files also failed their templates and ownership checks. Total 184 findings. No inline registries in existing providers. |
| Coverage | All nine providers have 196 typed fixture folders and 196 matching unit modules. Each unit module includes its own pinned rows. Python and TypeScript now compare the complete set of fixture folders on disk with the unit registry. Rust tests also exercise the separate extern-crate and mention inputs. |
| Local | Hosted TM validated 391 versions. Regeneration preserved all 280 files, including 20 edited factories. The 365 library tests passed in normal builds and in fixture update mode. The three providers passed strict Clippy and all 15 allocation, conformance, numbered, point and route suite invocations. Six Asymptote checks reported no new issues and 12 held performance baselines. |
| Failures caught | The initial combined scan removed 184 findings but exposed two reexports, two panicking closures and two module template mismatches. The Rust fixture update build exposed 24 compilation errors. Keeping typed unit cases available during updates fixed that build and exposed two analogous TM findings in Rust. Use private imports and keep update-mode selection in the fixture bundle. Unit tests still need syntactically valid typed answers. At a688dddef TM found 13,224 workspace findings, 50 suppressions and zero undecided. All 184 target findings cleared with zero new findings by rule and path. This snapshot precedes the verified manifest hashes and documentation. |
| Replay | Import edits correctly invalidated 142 Python selectors on the first run. Verified all 90 changed row files byte for byte against the parent after only the module import substitution. Checked every referencing manifest against the old and new hashes. Only 48 Python and 35 TypeScript SHA-256 values changed. All 192 Python, 99 TypeScript and 83 Rust selectors then passed, as did all 374 replay audits. |
| Review | Opus identified path redirects around the external module, missing checks on the directory inventory, and the broken Rust update mode. Disabling the redirect check in a disposable copy failed both negative scenarios. Restoring it passed them, including the documentation string control. |
| Remote | [#896 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49265350113) had passed root, Tastemaker and Asymptote jobs. The Ryo job was running. This branch needs its own remote verdict. |
| Next | Finish the provider fill services and the remaining constructor boundaries. Keep profiling and tuning behind the workspace gates. |

### Keyed reader attribution and independent answers · 2026-12-14

| Evidence | Result |
|---|---|
| Stack | [Member contract](https://github.com/idiomatic-sh/idiomatic/commit/5a14bb6a4), [compiled checks](https://github.com/idiomatic-sh/idiomatic/commit/46b13ebfc), [fixture ownership](https://github.com/idiomatic-sh/idiomatic/commit/9080eb8f0) and [factory matching](https://github.com/idiomatic-sh/idiomatic/commit/8253833db) follow [#895](https://github.com/idiomatic-sh/idiomatic/pull/895). No production implementation changed. |
| Before migration | Confirmed 13,408 findings, 50 suppressions and zero undecided at the published #895 head. Requiring measured keyed calls raised the count to 13,420. Exactly 12 members lacked proofs, all Python. Token links have two keyed columns. |
| Assets | Hosted TM 0.1.6 validated 391 versions, including 35 scenarios for measured reads. Across 147 members the isolated result changed from 12 findings to zero. The six scaffolds still reproduce 280 files and preserve 20 edited factories. Hosted workflow generation still requires [the child commands](specs/workflow.md). |
| Exercise | A disposable run counted 86 pinned hits, one additional boundary hit and 33 misses across the 13 columns. Each call checked independent rows and evidence, ordinal, key count and one worker span with no storage or whole-fill fallback. Swapping the keyed recorders alone failed all 12 tests. Dropping an expected row after selecting the keys also failed all 12. |
| Local | Strict Clippy, 1,465 library tests, 45 provider suite invocations, 72 integration checks and workspace compilation passed. Seven Asymptote tools passed, including component replays and 12 held performance baselines. All 1,795 replay audits passed across 24 crates. These checks establish correctness of the sampled inputs. They do not establish workload parity. |
| Review | Claude Opus prompted disjoint file ownership, an injected cell encoder, tighter callback and factory matching and a multiple-bound scenario. The catalog declares expected order independently of the provider macro. The shared checker requires exactly one owning path on the file-local fixtures. |
| Workspace | A full scan then found two cycle findings and a prohibited replay import. [The test edge](https://github.com/idiomatic-sh/idiomatic/commit/6805cf4ad) now converts the catalog position to a replay slot and the shared checker uses only catalog types. After this correction the 40 Python relation tests and strict package Clippy passed again. At 6805cf4ad the full scan returned to 13,408 with no change by rule and path, 50 suppressions and zero undecided. This scan preceded the scaffold comment and equivalent if-let cleanup. The final Python replay run verified all 192 individually selected operations. |
| Remote | [#895 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49261238014) was running during the local checks. This PR still needs its own remote result. |
| Next | Address 90 missing unit modules, 90 registry declarations, two placeholder modules and their two ownership findings across Python, Rust and TypeScript. Keep the existing independent expected rows as the single source for both suites. |

### Catalog fill discovery and four missing readers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Placement rule](https://github.com/idiomatic-sh/idiomatic/commit/b0e6b1a7d), [provider migrations](https://github.com/idiomatic-sh/idiomatic/commit/5dab8561e), [macro checks and local oracles](https://github.com/idiomatic-sh/idiomatic/commit/b51b39380), [shared fixtures](https://github.com/idiomatic-sh/idiomatic/commit/bef3ac206) and [replay and token corrections](https://github.com/idiomatic-sh/idiomatic/commit/9b860d73e) build on [#894](https://github.com/idiomatic-sh/idiomatic/pull/894). |
| Baseline | The previous rule matched legacy readers. It missed three macro implementations and one direct Rust implementation outside the collection. The new rule added exactly four findings before migration, from 13,420 to 13,424. Python and TypeScript source locations, Rust source locations and Python token links now share the collection layout. |
| Contracts | All 147 reader tests passed. [Swapping recorders](https://github.com/idiomatic-sh/idiomatic/commit/b51b39380) in a disposable tree failed all 147 with worker zero and storage one. In another run altering one expected file value per reader failed all 147 at row comparison. |
| Failures caught | The first provider suite rejected all four fixtures left in the catalog-only group. Moving the same references into the item group restored coverage. TM also caught the stale Rust replay path. The new Rust source-location example, function and scope each own their expected rows. Token-link partial results are reported by the fill itself. |
| Local | Hosted TM validated 391 versions. The six scaffolds retained 280 files on rerender. Strict Clippy, 1,459 library tests, 72 integration checks and workspace check passed. Repeated all five provider suites for each affected language after correcting the fixture group. The other six providers passed on the first run. Seven Asymptote tools passed including component replays, with 12 performance baselines held. |
| Replays | All 1,795 audits passed across 24 crates. Repeated the 192 Python, 83 Rust and 99 TypeScript selectors individually through the component runner. Both token-link key selectors matched decoded rows and recorded exactly one fill with distinct ordinals 1 and 2. The root check does not yet distinguish separate worker and storage recorders for keyed requests. |
| Remote | [#891 failed](https://github.com/idiomatic-sh/idiomatic/actions/runs/49250251329/job/151518388548) on 3,439 public contract findings, 14 factory findings, 4,526 signature references and eight timing comparisons. The [#893](https://github.com/idiomatic-sh/idiomatic/actions/runs/49256679548) and [#894](https://github.com/idiomatic-sh/idiomatic/actions/runs/49257930736) Ryo jobs were pending while the other product jobs passed. This change needs its own CI run. |
| Workspace | At [9b860d73e](https://github.com/idiomatic-sh/idiomatic/commit/9b860d73e), findings went from 13,420 to 13,408 with 50 suppressions and zero undecided. Comparing rule and path counts, 17 cleared and five appeared. Two concern Python collaborator construction, one concerns the collaborator-bearing indexed file and two concern the missing Rust and TypeScript walk reader modules. The two old reader list findings disappeared when the old modules were removed. Complete the required fills service for both. The separate unit-oracle inventory still has 90 missing files and two template findings. |
| Review | Claude Opus reviewed the rule, all three provider groups and the fixes. [The final guard](https://github.com/idiomatic-sh/idiomatic/commit/2e303479a) rejects wrapper definitions even in an allowed module. All 23 placement scenarios passed, including both macro forms and an intervening comment. The final isolated scan over all nine providers had zero placement findings, zero undecided and the same four unrelated ignore diagnostics as its isolated baseline. The whole-workspace count above predates this last guard. |
| Next | Measure both hit and miss on the 13 keyed columns with distinct worker and storage recorders. Resolve the provider oracle and composition gaps above before tuning. |

### Collection fixture ownership · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Generic rule 0.2.1, language 0.5.35 and language-crate 0.4.21](https://github.com/idiomatic-sh/idiomatic/commit/96b808c10) build on [#893](https://github.com/idiomatic-sh/idiomatic/pull/893). Existing consumers remain pinned to 0.2.0. No provider source, suppression or benchmark changed. |
| Local | TM 0.1.6 validated 391 versions from scratch. After adding five more scenarios it validated all 391 again, reusing 387. The 16 new scenarios cover declarations, gate inheritance, production siblings and redirects. The workspace scan removed exactly 30 fixture findings, from 13,450 to 13,420 overall, with 50 suppressions, zero undecided and zero additions. CSS, HTML, JSON, Markdown, Rust and TOML each cleared four. Go, Python and TypeScript each cleared two. |
| Rejection | Repeated the six scaffolds and preserved 280 edited-tree hashes. In a Cargo workspace the new provider had zero fixture-rule findings. Removing the parent test gate produced two. Adding an import to an adjacent production item instead produced one, at that import. A workspace without Cargo metadata could not prove ownership. The [scaffold instructions](specs/language.md) explain the prerequisite. Other unfilled slots still fail. |
| Review | Claude Opus flagged the scope of the redirect guard and missing scenarios. Covered custom crate roots, simultaneous local test roles, feature gates, literal includes, unrelated path overrides and production siblings. A production redirect in analyzed files still conservatively prevents the fixture exemption. |
| Remote | [#893 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49256679548) passed root, PR, Asymptote and Tastemaker checks. Ryo was still running. The fixture rule needs its own remote checks. |
| Next | Check keyed reader attribution separately from the whole-fill probes. Continue the architecture migration with the workspace and suppression totals visible. |

### Worker attribution for every provider reader · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Spec, scaffold and probe](https://github.com/idiomatic-sh/idiomatic/commit/9b188483e), [nine providers](https://github.com/idiomatic-sh/idiomatic/commit/47e8fc79b), [stricter checks](https://github.com/idiomatic-sh/idiomatic/commit/7bc594ffa), [one Python fixture](https://github.com/idiomatic-sh/idiomatic/commit/2b37bae96) and [generic Go fixture](https://github.com/idiomatic-sh/idiomatic/commit/5d045f342) build on [#892](https://github.com/idiomatic-sh/idiomatic/pull/892). |
| Static coverage | Hosted TM 0.1.6 validated 390 versions. In isolation the member rule flagged all 143 earlier relation tests. The migrated directories had zero findings and zero undecided. TM checks recorder acquisition and use of the measured result. The compiled check establishes which recorder received the named fill. |
| Runtime rejection | At [2b37bae96](https://github.com/idiomatic-sh/idiomatic/commit/2b37bae96), swapping the worker and storage recorders in every member test caused 143 failures, all with zero matching worker calls and one on storage. The existing row comparison still checks independent expected values. This covers whole fills. Keyed operations and global heap attribution still need separate proof. |
| Scaffold | Compared six fresh examples with a named capture on hosted 0.1.6 and [#854](https://github.com/idiomatic-sh/idiomatic/pull/854). The workflow needed three extra commands on the release. The candidate generated all 48 files in one command. The completed trees had identical nonblank lines across 280 files. Both preserved 20 edited factories on rerender. Filled and compiled a generated reader, factory, shared check and local test in a disposable crate. Binding storage as the worker failed both inputs. Restoring the worker passed. |
| Local | Strict Clippy, 1,455 library tests across 16 packages, 45 provider suites, 72 integration checks, workspace check and all 1,795 replay audits across 24 crates passed during the migration. Rechecked affected providers after follow-ups. The six Asymptote checks passed after correcting formatter output. Formatting, doctests, the gate checker, memory allocation and port and collection contracts held all 12 baselines. |
| Workspace | The scan at [b36c8c131](https://github.com/idiomatic-sh/idiomatic/commit/b36c8c131) went from 13,513 to 13,450 findings. It removed 61 test naming findings and two Python template mismatches, with zero additions by path and rule. Suppressions stayed at 50. Zero undecided. |
| Review | Claude Opus reviewed the measurement probe, five provider groups and follow-ups. Added rejection cases for unused recorder handles and cached answers. Removed the Go module cycle and made Go storage generic. The Python probe and quiet callers use the same factory. |
| Next | Resolve the test-only collection contract findings by proving the parent module is test-only. Keep production references and ungated modules detectable. |
| Remote | [#890 failed](https://github.com/idiomatic-sh/idiomatic/actions/runs/49247796253/job/151510190768) with 3,439 public contract findings, 14 factory findings, 4,526 signature references outside their contracts and eight timing comparisons across engine, Python and TypeScript. Default and all-feature boundary checks reported the same totals. [#891](https://github.com/idiomatic-sh/idiomatic/actions/runs/49250251329) and [#892](https://github.com/idiomatic-sh/idiomatic/actions/runs/49252646171) were still running. The reader change needs its own remote run. |

### Provider relation contracts and scaffold verification · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Member cases](https://github.com/idiomatic-sh/idiomatic/commit/bb3fa0d8a), [worker and storage separation](https://github.com/idiomatic-sh/idiomatic/commit/bf89df29d) and [fixture cleanup](https://github.com/idiomatic-sh/idiomatic/commit/59c7d820c) follow [#891](https://github.com/idiomatic-sh/idiomatic/pull/891). |
| Scope | Added 104 missing sibling tests. Upgraded 19 Go count checks and 20 Rust checks. All 143 readers across nine providers compare decoded cells against pinned rows. Multiplicity is checked. The comparison follows each provider’s normalization and does not establish emission order. |
| Rejection | At `bf89df29d`, changed one expected file cell in each of 143 fixtures in a disposable checkout. Every corresponding test failed at the equality assertion with the altered value. Restored the fixtures and routed Rust worker events to storage. All 20 Rust checks failed on the named measurement point. No mutations shipped. |
| Local | Strict Clippy, 1,390 unit tests, 45 provider suites, 72 integration checks and workspace check passed. Repeated Clippy and all 45 suites for nine providers after fixture cleanup. Selected Asymptote checks held 12 performance baselines. Corrected two Go imports and passed the format rerun. The separate saved replay audit passed 1,795 cases across 24 crates. |
| TM | [Workspace scan](https://github.com/idiomatic-sh/idiomatic/commit/59c7d820c) before import formatting went from 13,741 to 13,513 findings with 50 suppressions and 0 undecided. 306 cleared and 78 appeared. New findings by rule include 42 `test-names-nothing-beside`, 26 `no-runtime-fixtures`, 5 `no-panicking-closure`, 3 `no-cell-copies`, 2 `language-fixtures-reading#template`. |
| Scaffolding | Hosted TM 0.1.6 with an explicit replay selection wrote 21 workflow files. [TM #854](https://github.com/idiomatic-sh/idiomatic/pull/854) wrote all 48 in one command, with [green CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49208031519). All 280 candidate files across the six selections survived a second render including changes to 20 factories. The candidate remains unreleased. |
| Remote | [#887](https://github.com/idiomatic-sh/idiomatic/actions/runs/49238971943/job/151480710428) failed with 3,437 public contract findings, 14 factory findings, 4,523 out-of-contract signature references and eight timing regressions across two Django query paths. The later PRs have independent checks. |
| Review and next | Claude Opus reviewed the five provider groups and the follow-up. Moved the Python and TypeScript connections to fixture construction, bound distinct storage instruments and added an exact Rust function boundary. Finish reader identity and attribution outside Rust, reconcile fixture ownership with the language spec and validate the separate fixture-writing configuration. Keep the timing failures open. |

### Private factories for the remaining relations · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Template fix](https://github.com/idiomatic-sh/idiomatic/commit/e6af1c1b8) and [worker changes](https://github.com/idiomatic-sh/idiomatic/commit/19e040f52) on top of [#890](https://github.com/idiomatic-sh/idiomatic/pull/890). The parent CI run is still in progress. |
| Local TM | 88 new factories complete 143/143 collection members. The full scan went from 14,196 to 13,741 findings. 502 cleared and 47 appeared, including 39 about Rust test identity or shared cases. Suppressions remain at 50. No undecided results. |
| Scaffold | TM 0.1.6 verified 390 asset versions from scratch. The six initial crate commands produced 247 files. Three additional workflow commands brought the count to 274, then six capture selections added six replay drafts. All 280 hashes survived a second render including edits to 20 factories. |
| Local verification | Strict Clippy and 534 unit tests passed on the interface and three changed providers. All 15 provider suites, 27 compiler cases, workspace check and the 1,795-case replay audit passed. Asymptote 0.2.4 selected format, docs, gate, memory, port and collection checks held all 12 performance baselines. |
| Review and gaps | Claude Opus reviewed each provider patch. The 20 Rust fixtures check all sorted cells with multiplicity. They do not check order or prove recorder identity for every reader. Separate noncollection readers and fixture registration still need attention. Test the remaining 123 members with pinned answers, reconcile TM findings and verify failures on altered rows. |

### Align the generated reader and the streaming contract across nine providers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Spec first](https://github.com/idiomatic-sh/idiomatic/commit/2515fa56f), [worker-bound dispatch](https://github.com/idiomatic-sh/idiomatic/commit/df3fea29e), [keyed factory and replay counts](https://github.com/idiomatic-sh/idiomatic/commit/d9cc509a4), [factory ownership](https://github.com/idiomatic-sh/idiomatic/commit/48f78472a) and [explicit implementations](https://github.com/idiomatic-sh/idiomatic/commit/631d20303) follow [#888](https://github.com/idiomatic-sh/idiomatic/pull/888). No merges. |
| Generated | TM 0.1.6 validated 390 definitions. Repeated the [six renders](specs/README.md#what-one-command-generates) with 20 edited factories and all 280 hashes held. Without the three additional workflow commands, the workflow has 20 of 47 files. Each of the six draft manifests failed the independent output check. With Cargo workspace metadata supplied, the selected reader had no orphan-file finding. The CLI build script produced the missing registry when given a provider and a declared dependency. |
| Compiled proof | A disposable Cargo package used the generated reader, factory, local test, shared checker, capture and runner against the live language crate. A small parser fixture supplied one token link and an empty boundary case. Swapping the injected row builder changed the expected kind from 7 to 43. Changing one cell in either the local or shared oracle independently failed the corresponding check. This exercises the selected component. It does not compile the whole example provider. |
| Review | Claude Opus reviewed the shared interface, provider wiring and explicit implementations. Removed unnecessary recorder clones in test fixtures, measured three benchmark readers, centralized dispatch in blanket implementations and took key order from the sealed relation declaration. The catalog test checks every ordinal. A keyed factory retains its extended contract. The TypeScript portless reader had no remaining caller. The workspace compiles against the worker-bound contract. |
| Defects exposed | The dictionary now records four intern operations within the diagnostic batch. The regression checks the full 12-event nesting for both macro forms. The first audit rejected extra points under 12 operations across eight manifests. Added 16 child counts derived from existing successful parent dispatch counts. Those points measure the replay fixtures. They do not establish production coverage. |
| Remaining | Of 143 relation directories, 55 own factories and 19 have local tests. Add the 88 missing factories in Python, Rust and TypeScript and 124 missing local proofs across eight providers. Keep caller-selected collaborators out of file state. Whole-program profiling and the large workload matrix remain gated. |
| Guardrails | [Workspace 0.3.15](https://github.com/idiomatic-sh/idiomatic/commit/632d6db20) recognizes an explicit implementation or the common generator. Both must name the owner selected by the directory. The separate collection rule verifies the qualified trait. A fresh provider accepted an alias of the Ryo trait and rejected a local lookalike, a foreign import and a qualified foreign trait. The component placement also fixes the earlier conflict where the workspace banned the factory required by a member spec. |
| Local | 1,265 unit tests in 15 packages, 45 provider suites, 72 integration and allocation cases, 27 compiler cases, strict Clippy on 15 packages and the workspace build passed. Six Asymptote checks passed with 12 metrics held. All 1,795 saved replays across 24 crates passed and rejected a changed answer. No full workload, timing parity or whole-program profiling claim. |
| TM | The spec-first scan on unchanged Ryo code matched #888 at **14,448 findings and 50 suppressions**. The clean [final scan revision](https://github.com/idiomatic-sh/idiomatic/commit/632d6db20) has **14,196 findings and 50 suppressions**. Grouping by path and rule and normalizing the component placement alias, 313 cleared and 61 appeared. These include 58 new construction findings, two dispatch trait naming findings and one re-export. Both collection membership and executable implementation findings fell by 54. The 19 existing local proofs still have contract and unit-test findings. |
| Remote | [#887](https://github.com/idiomatic-sh/idiomatic/actions/runs/49238971943/job/151480710428) and [#888](https://github.com/idiomatic-sh/idiomatic/actions/runs/49241058579/job/151487540954) still had their Ryo jobs running at this checkpoint. [#889](https://github.com/idiomatic-sh/idiomatic/actions/runs/49241140565) passed for the separate TM cache fix. Check the new PR’s run after publication. |

### Choose token spelling policy at registration and check every scaffold · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Registration and typed readers](https://github.com/idiomatic-sh/idiomatic/commit/0e3b64ac8), [provider scaffolds](https://github.com/idiomatic-sh/idiomatic/commit/e682e0126), [ten README examples](https://github.com/idiomatic-sh/idiomatic/commit/27b1938ca) and [collector binding](https://github.com/idiomatic-sh/idiomatic/commit/7b0a18aa4) follow [#887](https://github.com/idiomatic-sh/idiomatic/pull/887). Every `link!` caller supplies a registrar. Readers borrow its selected symbol table and the walk recorder. |
| Review | Opus caught the fixed table choice and missing registration test in the first version. A replacement now sees all six token lookups across two visits and the test checks every symbol ID. Production linking uses the same registrar to prepare and publish a walk. Fixed an SDK fixture that used a different registrar. The low-level API still permits two instances of the same type. The crate factory still picks the collector implementation. |
| Generated | TM 0.1.6 validated 390 definitions. The six fresh examples produced 274 files after three extra workflow child commands. Selecting a capture per crate gave 280 files. Editing all 20 factories and repeating the parent commands preserved all 280 hashes. The [scaffold table](specs/README.md#what-one-command-generates) distinguishes drafts from checked behavior. |
| Gaps | [The feedback log](TASTEMAKER.md) records a mismatch between the generated relation and the live `FillItem` trait. Resolve the mismatch with the Go and Python contract migration. A cold scan is necessary after a concurrent source edit. Two warm checks retained an obsolete finding for a deleted service. |
| Remote | [#882](https://github.com/idiomatic-sh/idiomatic/actions/runs/49229375950/job/151449562085), [#883](https://github.com/idiomatic-sh/idiomatic/actions/runs/49231623477/job/151456820263) and [#884](https://github.com/idiomatic-sh/idiomatic/actions/runs/49232926232/job/151461207884) failed with 3,435 public contract violations, 14 factory violations and 4,523 external references each. Timing flags were eight for query session reporting, seven for Python fills and parsing, and eight for query row requests and loading respectively. Reproduce before attributing them. |
| Later CI | [#885](https://github.com/idiomatic-sh/idiomatic/actions/runs/49233243631/job/151462021976) had the same three public API counts. [#887](https://github.com/idiomatic-sh/idiomatic/actions/runs/49238971943/job/151480710428) started its Ryo checks. |
| Local | 1,112 unit tests across 14 packages, 45 provider suites, 72 integration and allocation cases and 27 compile cases passed. Strict Clippy found one borrowed test input passed by value. Fixed it and reran the package tests, strict Clippy and workspace build successfully. The same six Asymptote checks as #887 passed with 12 metrics held. |
| TM | Two clean scans gave byte-identical JSON. **14,448 findings, 50 suppressions**. Against #887, 13 appeared and six cleared. Distinct concrete selection sites went from 2,750 to 2,753. The discarded stale report had 14,459 and 47. Resolve collector ownership, interface placement, the shared test, CLI and SDK registration and factory shape before treating this path as complete. |
| Replays | All 1,795 saved cases across 24 crates passed, including rejection of a changed answer per case. This does not establish workload parity or whole-program allocation coverage. |

### Bind catalog reads to the selected worker across all nine providers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Worker dispatch](https://github.com/idiomatic-sh/idiomatic/commit/7eb5743c2), [recorder assertions](https://github.com/idiomatic-sh/idiomatic/commit/a9b7d9ff1) and [file binding](https://github.com/idiomatic-sh/idiomatic/commit/654a1f33c) follow [#886](https://github.com/idiomatic-sh/idiomatic/pull/886). The factory borrows the chosen worker and model. It has no second recorder input. See [the shared contract](specs/language.md#migration-from-static-relation-calls). |
| Behavior | Go selects 19 readers on the worker. Python binds 15 projections and five grammar readers. Rust uses the worker for 21 relation readers. The shared test separates the dictionary recorder and verifies two whole reads and one keyed read on the worker. Python tests compare the 15 projections for whole, existence and undeclared key requests and exercise the version-dependent catalog. |
| Review | Claude Opus identified a Go string literal path that bypassed token selection. The substitution test failed before the fix and passed after it. Opus also flagged an unnecessary blanket implementation. The file visit now uses the borrowing factory directly. The worker and registration can still be built with different recorder instances. The returned source is opaque, but the public factory placement still fails TM. |
| Verified locally | 1,112 unit tests in 14 packages, 45 provider suites, 71 integration and allocation cases, 27 language compile cases, strict Clippy in those packages and the all-target, all-feature workspace build passed. Asymptote ran formatting, documentation, gate tests, allocations and port and collection contracts. Zero new results and 12 held metrics. |
| Replays | All **1,795** saved entries across **24** crates passed through the production replay harness and rejected a changed answer. This audit covers registered cases. Reconciliation with every discovered role and comparison against native tools remain open. |
| Scaffold | Released TM 0.1.6 wrote 106 language files and 45 CLI files from fresh examples. Selecting a language replay added one manifest. A rerender preserved all 107 hashes. The author still supplies real inputs and independently checked outputs. |
| TM | Against #886, 14,595 → **14,441 findings**, with **50 suppressions** unchanged. Rule, path and message counts including duplicates show 488 removed and 334 added. Distinct concrete construction sites fell from 2,856 to 2,750. Provider receiver findings went from 25 to five. The [macro identity issue](TASTEMAKER.md) and six new module cycles cleared before publication. Nineteen earlier cycles remain. |
| Outstanding | 19 Go and 15 Python readers implement local contracts. Both collection membership and executable role checks flag the same 34 items. Go also has 19 new factory placement findings and 19 shared item test omissions. Migrate them to the shared instance contract. Resolve static fill paths, worker and registration recorder identity, Rust hydration and notes, and spelling selection at registration. |
| Remote | [#880](https://github.com/idiomatic-sh/idiomatic/actions/runs/49227318903/job/151442836267) failed with 3,435 public contract findings, 14 factory findings, 4,523 external signature references and four timing flags. [#881](https://github.com/idiomatic-sh/idiomatic/actions/runs/49228159947/job/151445585975) still failed the public boundary checks. The runs for #882 through #886 were in progress at the last check. No remote pass, full workload comparison or whole-program profile is claimed. |

### Select the Go import reader and verify all four provider changes · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Go worker binding](https://github.com/idiomatic-sh/idiomatic/commit/1a5c7e5f1) and [reader substitution](https://github.com/idiomatic-sh/idiomatic/commit/ed19690ca) follow [TypeScript #883](https://github.com/idiomatic-sh/idiomatic/pull/883), [Python #884](https://github.com/idiomatic-sh/idiomatic/pull/884) and [Rust #885](https://github.com/idiomatic-sh/idiomatic/pull/885). The worker selects the token reader for import notes. Assignment and definition readers still select concrete services. |
| Local | All 1,090 unit tests across 14 packages, 45 provider suites and 71 integration and allocation cases passed. Strict Clippy passed across the 14 packages after replacing two emptiness checks with comparisons of the full decoded note. The all-target, all-feature workspace check passed. Six Asymptote tools covering formatting, docs, e2e checks, memory and two contract suites reported zero new findings and 12 held performance measures. |
| Review | Opus called out the limits of a call counter. The test now swaps in a reader that returns no token and checks both a quoted import and a raw dot import through the real worker and codec. A malformed import has no string child. In a disposable checkout a fallback to the concrete reader compiled and failed the substitution test. Removing the fallback restored the pass. Quiet instruments leave the missing-token span unverified. |
| Replays | The audit of all 24 crates passed **1,795 saved entries**, including 99 TypeScript, 192 Python, 83 Rust and 66 Go. Each entry had to reject an altered answer. This check does not establish native-tool parity. |
| TM | Against #882, TM 0.1.6 went from **14,372 to 14,595 findings** and from 50 to 50 suppressions. Comparing rule, path and message with multiplicity gives 383 removals and 606 additions. |
| Interpretation | The component and role construction rules flagged **3,097 → 2,856** distinct sites by path, line, column and concrete name. Sites reported by both rose from **62 to 516**. This explains part of the raw change. Other findings include contract and interface gaps. Keep both rules active. Track construction sites separately from reported findings while the same-name limitation in [Tastemaker feedback](TASTEMAKER.md) remains. |
| Remote | [#879 Ryo](https://github.com/idiomatic-sh/idiomatic/actions/runs/49226074616/job/151438803382) failed with 3,435 public contract findings, 14 factory findings, 4,523 references outside contracts and two timing flags. [#885 Ryo](https://github.com/idiomatic-sh/idiomatic/actions/runs/49233243631/job/151462021976) started. Recheck the stack before marking it green. |
| Next | Remove direct reader selections at the remaining sites. Coordinate worker scratch, openers and the shared static fill boundary before exposing the spelling reader. The seven full workloads, whole-program attribution and quiet baselines remain open. |

### Bind Rust relation readers at worker construction · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Worker binding](https://github.com/idiomatic-sh/idiomatic/commit/4d02f92dd) and [scope lifetimes](https://github.com/idiomatic-sh/idiomatic/commit/d2ee99e06) above [#884](https://github.com/idiomatic-sh/idiomatic/pull/884). The worker retains readers for 21 relations across ten writer families. RustFile no longer carries the shape reader. |
| Local | Default and all-feature tests passed, including 102 units, allocations, point checks and docs. Strict Clippy and formatting passed. The final replay audit checked **83 saved entries** with zero errors. Bypassing the selected reader failed the substitution proof. The point checks cover nesting for all 21 relations. Four direct readers have decoded fixture assertions. |
| Review | Two Opus reviews led to borrow-scoped measurement, shared syntax readers and a malformed-shape case. Remaining work includes the shared static fill bridge, which still lends ports through WalkFile, and individual writer ownership proofs. |
| Follow-up | [Python's contract name](https://github.com/idiomatic-sh/idiomatic/commit/e20751490) distinguishes its reader from unrelated Node values. The combined scan measures cross-crate role matches separately. The experimental spelling reader stays off the stack. Hiding its collector removed a module cycle but broke three users of the named reader. Change the engine opener and worker scratch contracts together. |
| Remote | [#878 Ryo CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49224878173/job/151434909640) reported 3,435 public contract findings, 14 factory findings, 4,523 signature references outside contracts and four timing flags. These local provider tests do not establish workspace or workload parity. |

### Bind Python node access to the parser and walk services · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Node binding](https://github.com/idiomatic-sh/idiomatic/commit/0ba67ce11) and [worker selection and substitution proof](https://github.com/idiomatic-sh/idiomatic/commit/f041a290e) on [#883](https://github.com/idiomatic-sh/idiomatic/pull/883). Python selects one node reader for Ruff syntax and the walk’s keyed, annotation, terminal, shape, key, type, layout, indentation and import passes. |
| Local | Formatting and strict Clippy passed. The all-feature suite passed 105 unit cases plus allocation, conformance, routes and docs. The Python audit passed **192 saved entries** with wrong-answer controls. The same annotation file yields both expected eager rows with the ordinary and observing indexes. Mapping the annotation field to the absent return field instead changes detection and yields zero rows. The selected recorder sees one enter and one leave. |
| Review | Opus identified the difference between service substitution and swapping the whole worker. The parser and domain now receive the same selected value through worker construction. The shared static fill contract still fixes the concrete node type on the provider file. The service-level substitution proves the annotation path. Opening a different complete graph from the CLI or SDK is still pending. |
| TM | An intermediate scan removed 84 direct component findings and exposed 143 role selections when the narrow index contract made existing node uses visible. Keep the checks. Resolve those selections in the remaining readers. The combined scan will check final code and the cross-crate effects. TypeScript after review measured **1,193 findings** compared with 1,223 before #883. |
| Remote | [#883](https://github.com/idiomatic-sh/idiomatic/actions/runs/49231623477/job/151456820263) started Ryo CI. The combined workspace and large workload checks remain open. |

### Inject the TypeScript import reader · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Import reader](https://github.com/idiomatic-sh/idiomatic/commit/91a6bcaa9) and [test diagnostics](https://github.com/idiomatic-sh/idiomatic/commit/8d625d182) above [#882](https://github.com/idiomatic-sh/idiomatic/pull/882). The worker creates a private note extractor using the selected syntax reader and its recorder. The static string relation still selects its own syntax reader pending a change to the shared fill contract. |
| Local | Provider formatting, all-target Clippy with warnings denied, tests and allocation checks passed. The saved TypeScript audit passed **1,079 checks** including wrong answers. Bypassing the selected reader in the worker closure failed the swap test with zero decodes instead of one. The restored path emitted the expected module and span. |
| Review | Opus raised possible escaped-identifier drift. The old text operation read the original spelling. The test covers literal and escaped require calls, unrelated calls and the second argument. The constant moved to the syntax owner to avoid a dependency cycle. |
| TM | The intermediate provider scan went from 1,223 to 1,198 findings. The combined scan must verify the final review edits. The public provider factory still chooses the production reader. |
| Remote | [#876](https://github.com/idiomatic-sh/idiomatic/actions/runs/49222977700/job/151428777119) and [#877](https://github.com/idiomatic-sh/idiomatic/actions/runs/49223906158/job/151431721694) both reported 3,435 public contract violations, 14 factory violations and 4,523 signature references outside the contracts. The latter also flagged 22 timings. These are outstanding CI failures. |

### Bind and replay the complete numbered visit · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Visitor, production replay and tests](https://github.com/idiomatic-sh/idiomatic/commit/b1eee9e18) above [#881](https://github.com/idiomatic-sh/idiomatic/pull/881). The [language example](specs/language.md#what-a-provider-implements-today) shows the constructor, the remaining reader wiring and the standalone replay command. |
| Scope | The private service borrows the provider, field names, buffers, consumer and registered instruments. Its operation receives the parsed tree, request and file model. The visitor owns spelling policy. The outer point covers the complete visitor while `language.consume` retains the nested handoff measurement. Durations overlap. |
| Regression controls | Made the injected sink record nothing, then made the service deliver the same file twice. The focused test reported zero and two deliveries respectively against an expected one. It passed before and after the mutations. The spelling test verifies actual resolved text for a token and a leaf plus omitted text for both parent nodes through the same production factory. |
| Measurement controls | All four `language.numbered_visit` captures passed 48 checks, including independent path notes, numbered element comparisons and wrong-answer challenges. An isolated copy rejected a wrong point, two calls instead of one, and 19 elements instead of 18. All 48 passed again after restoring the capture. The documented command also verified all four cases with default features. |
| Prior changes | The full post-template scan for #881 matched #880 at 14,376 findings and 50 suppressions. The 39 fixture calls still using `Connection::file_source` were prototyped against a bound factory. The prototype would expose an internal constructor. It stays off the stack until the crate's public contract can supply the bound capability. |
| Local | All 1,090 unit tests across 14 packages, 45 provider suites, 27 compile-time UI cases and 71 integration and allocation tests passed. Clippy passed for the 14 packages and all targets compiled workspace-wide. Asymptote passed formatting, docs, end-to-end gate, memory allocation, port and collection checks. All 12 allocation measurements held. Opus reviewed the implementation, controls, measurement scope and capture changes. |
| Replays | The first engine audit rejected an unexpected visitor point in two operations across four captures. The [engine manifests](https://github.com/idiomatic-sh/idiomatic/commit/f9783f1a4) now expect one callback for every independently recorded successful walk and the same number of elements. The affected 357 entries passed on rerun. A separate all-feature audit then checked **1,795 saved entries across 24 packages with zero errors**. This covers the saved corpus only. Large workload parity and full-program attribution remain open. |
| Remote | [#881](https://github.com/idiomatic-sh/idiomatic/actions/runs/49228159947/job/151445585975) passed the root, TM and Asymptote jobs. Ryo remained pending. [#874](https://github.com/idiomatic-sh/idiomatic/actions/runs/49219139020/job/151416586469) and [#875](https://github.com/idiomatic-sh/idiomatic/actions/runs/49221511694/job/151424092385) failed, reporting 3,435 and 3,450 public contract violations, 14 factory violations each, 4,523 and 4,526 references outside contracts and 54 and 4 timing flags respectively. Check repeatability separately. |
| Next | Move file-scoped construction behind a factory selected by the composition root. Bind the token-word collaborator through its port. The largest remaining repeated selections are file views across eight providers (330), Python node access (221) and TypeScript syntax reading (171). Preserve the distinction between configured dependencies and per-file input while migrating each family. |
| Workspace | The final TM 0.1.6 scan counted **14,372 findings and 50 suppressions**. Six findings disappeared and two appeared by rule and path. The token-word construction finding moved with the code. The reader now also names the visitor factory outside the edge. The new service passes the shared command check. No suppression was added. |

### Require a real effect from service commands · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Shared rule and test skill](https://github.com/idiomatic-sh/idiomatic/commit/b971b42c7), [test scaffold](https://github.com/idiomatic-sh/idiomatic/commit/d0bd57784) and [lock inventory](https://github.com/idiomatic-sh/idiomatic/commit/573bddb51) above [#880](https://github.com/idiomatic-sh/idiomatic/pull/880). |
| Defect | A visitor returns `()`. Equality with `()` could pass even when no delivery occurred. The canonical checker now injects a recording sink, confirms the observer differs from the answer, invokes the command, then compares the same reading with the independent answer. Extra assertions can cover idempotence. Methods returning data still require direct comparison and `Result` still requires both outcomes. |
| Local | All 44 rule scenarios passed. TM accepted the extracted visitor checker in a disposable scenario and rejected a disconnected sink, a missing precondition, the wrong receiver and a self-derived answer. The six example scaffolds produced 274 files with edited factories preserved. The [placement table](specs/placements.md) now accounts for all 55 locked versions. All local links in the spec docs resolved. |
| Review | Opus identified the unchanged-value loophole, loose observer matching and stale version links. The updated rule ties a direct sink construction and the second checker input to the same borrowed probe at each call. The test skill and template prescribe that shape. Arbitrary wrappers and builder chains are outside this convention. Runtime tests must still prove the sink records the intended event. |
| Prior checks | Six Asymptote checks passed on #880, including all 12 allocation measurements. [Remote Ryo](https://github.com/idiomatic-sh/idiomatic/actions/runs/49227318903/job/151442836267) remained pending at 06:33 UTC. |
| Workspace | All 390 resolved TM definitions validated, including 359 cached proofs. The rule scan before the final scaffold comment update found **14,376 findings and 50 suppressions**, unchanged by rule, path and message from #880. The visitor implementation and whole-workspace linting of the refreshed templates are tracked separately. |

### Bind every provider parser behind its adapter factory · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Parser factories](https://github.com/idiomatic-sh/idiomatic/commit/1203f0276) and [final Go bindings and lint fixes](https://github.com/idiomatic-sh/idiomatic/commit/c48587cd3) above [#879](https://github.com/idiomatic-sh/idiomatic/pull/879). All nine providers now bind the parser under `outbound/syntax/adapters/{library}/factory.rs`. The caller gets the syntax contract. Go also accepts discovery and ordering through their traits. |
| Local | 396 provider unit tests and 45 suites across allocation, conformance, numbered files, points and routes passed. All 640 saved language audit entries passed. Clippy with warnings denied passed across 14 packages after correcting four diagnostics. All-target workspace compilation passed. Opus reviewed the parser patch, lint changes and Go contract updates. |
| Workspace | The first pass left ambiguous module imports and a concrete Go collaborator. The final TM 0.1.6 scan removed 215 findings and added none by rule, path and message. The new total is **14,376 findings and 50 suppressions**. The provider-specific syntax contracts still need the shared parser and writer interfaces described in the scaffold. |
| Remote | [#879](https://github.com/idiomatic-sh/idiomatic/actions/runs/49226074616/job/151438803382) passed its root, TM and Asymptote checks. Ryo was pending at 06:28 UTC. [#872](https://github.com/idiomatic-sh/idiomatic/actions/runs/49214915105/job/151403095438) and [#873](https://github.com/idiomatic-sh/idiomatic/actions/runs/49217162274/job/151410256301) failed with architecture and boundary findings plus 9 and 20 timing flags respectively. Reproduce timing flags on quiet workers. Worker construction and benchmark binding still need migration across all providers. |

### Distinguish Rust trait bounds from concrete role choices · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Role rule 0.3.2 and workspace 0.3.14](https://github.com/idiomatic-sh/idiomatic/commit/24b84ea78) above [#878](https://github.com/idiomatic-sh/idiomatic/pull/878). |
| Defect | A kernel operator and a language sink trait both use the name Rust spells as `Rows`. A trait bound was counted as a choice of that operator across 125 files. |
| Local | The minimized 151-file scan retained 48 of 291 original matches. The full workspace changed from 14,834 to **14,591 findings and 50 suppressions**. All 243 removals were the same mistaken concrete selection. No finding was added. This corrects the inventory without migrating production code. |
| Safeguards | Tested trait aliases and qualified bounds, plus rejection of concrete arguments, associated type bindings and defaults. The composed workspace still rejects a dependency in an operation parameter. The two TM definitions validated, a fresh factory scaffold compiled, and Opus found no material issue. |
| Remote | [#878](https://github.com/idiomatic-sh/idiomatic/actions/runs/49224878173/job/151434909640) was pending at 06:18 UTC. Provider factories, visitor tests and replay attribution remain separate changes. |

### Propagate worker scan errors · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Query failure handling and regression](https://github.com/idiomatic-sh/idiomatic/commit/8cf9fc7c97b7541813d83b788f72ccf72bd4c397) above [#877](https://github.com/idiomatic-sh/idiomatic/pull/877). |
| Reproduced | The worker consumed scan counters and ignored the status. An injected scanner returned rows followed by a library error. The original workflow reported success. The first correction dropped the rows but reported zero files for two attempted scans. Both assertions failed before their respective fixes. |
| Protected | Reject the affected request before cross-file evaluation, decoding or cache publication. Report the first failing path in canonical file order. Count both failed files, leave the cache empty, scan again on retry and return the independent sibling's row. |
| Local | All 215 query, SDK and CLI unit tests passed, along with the query allocation and point suites, 14 behavioral scenarios, SDK allocation and 21 SDK contracts. Three-package Clippy with warnings denied and all-target workspace compilation passed with all features. Opus reviewed the final patch and reported no material issue. |
| Replays | Reran 357 engine, query, SDK and CLI audit entries with zero errors. The full 1,791-entry run below belongs to #877. The seven large workloads and whole-program profiling remain open. |
| Tools | Asymptote passed formatting, docs, gate, allocation, port and collection checks. All 12 allocation measurements held. |
| Workspace | A clean-cache TM 0.1.6 scan found **14,834 findings and 50 suppressions**. No counts changed by rule and path against #877. The workspace gate remains red. |
| Remote | At 06:08 UTC, [#876](https://github.com/idiomatic-sh/idiomatic/actions/runs/49222977700/job/151428777119) and [#877](https://github.com/idiomatic-sh/idiomatic/actions/runs/49223906158/job/151431721694) were still running. Track this change's CI separately. The next migration step is the reader's private visitor factory and shared behavior contract. |

### Recheck the six scaffolds · 2026-12-14

On the installed TM 0.1.6, a clean render of the [six example selections](specs/README.md#what-one-command-generates) produced 30 domain, 28 domain adapter, 45 CLI, 18 SDK and 106 language files. The workflow produced 20 files, then 47 after the three child commands. Edited all 20 factories and verified the hashes of all 274 files on a second render. Adding one new case per example produced six more manifests. All 280 hashes matched on the following render. These checks establish generated structure and edit preservation. Authors still supply real inputs, independent answers and runnable behavior. [#854](https://github.com/idiomatic-sh/idiomatic/pull/854) remains open for the single-command workflow fix.

### Reject invalid walk delivery · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Reader and engine fixes](https://github.com/idiomatic-sh/idiomatic/commit/d08bde7a8) above [#876](https://github.com/idiomatic-sh/idiomatic/pull/876). The [provider contract](specs/language.md#what-a-provider-implements-today) requires exactly one visit for a successful walk. |
| Reproduced | An injected provider delivered twice. With debug assertions enabled, the reader panicked. With assertions disabled, the same test returned success because the consumer saw the first model only. An injected reader that delivered one model and then returned a library error left that file's appended results in the engine's findings vector. Both regressions failed before the fixes. |
| Protected | Check the provider's visit count in addition to the consumer's delivery count. Zero and duplicate visits after a successful return produce `WalkError::Unsupported`. An explicit error takes precedence. The engine preserves prior results and accumulated counters, removes the rejected file's findings and can reuse the same worker. The tests check instrumentation, scratch reset, delivery count and reuse. |
| Local | 1,088 unit tests across 14 packages, 45 provider suites, 71 integration and allocation tests, 27 UI examples, all-target workspace compilation and 14-package Clippy passed. Asymptote passed port and collection contracts, formatting, docs, gate and allocation checks. All 12 allocation measurements held. The duplicate regression passed with debug assertions enabled and disabled, including after TM required the contract rejection name. |
| Replays | Exercised all **1,791** local audit entries across 24 packages with the all-feature development binaries. The 640 language, 357 engine, query and edge, and 794 remaining entries returned zero audit errors. These are saved cases. Large-repository parity, release timing and whole-program attribution require separate evidence. |
| Workspace | The [test name correction](https://github.com/idiomatic-sh/idiomatic/commit/a4596bfa6) cleared the new case vocabulary finding. The final TM 0.1.6 scan counted **14,834 findings, 50 suppressions** with no additions or removals by rule and path against #876. |
| Review and follow-up | Opus reviewed the two regressions and the combined error handling. The query workflow still consumes scan counters while ignoring the returned error. An isolated scan returning rows and a library error produced a successful report. Reject that request before cross-file evaluation, decoding or cache publication. [#876](https://github.com/idiomatic-sh/idiomatic/actions/runs/49222977700/job/151428777119) was pending at 06:01 UTC. |

### One provider visit port · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Reader and fixtures](https://github.com/idiomatic-sh/idiomatic/commit/4d30d9be4) above [#875](https://github.com/idiomatic-sh/idiomatic/pull/875). The [walk example](specs/language.md#what-a-provider-implements-today) shows the shared port. |
| Surface | The reader's scoped visitor and 27 test visitors across nine providers implement `ParsedVisitServicePort` directly. Removed `FileVisit`, `FileFacts`, the redundant visitor service, public module shortcut and visitor factory. The reader borrows its registered kit. File ID and syntax observers can inspect the model without a fact source. A focused test checks that debug output omits source and model contents. |
| Local | At 4d30d9be4 all 1,086 unit tests, 45 provider suites, 71 contract and allocation tests, 27 UI examples and 997 replay audits passed. [Private visitor naming](https://github.com/idiomatic-sh/idiomatic/commit/a566955d4) then distinguished the provider source from the engine file source and named the private visitor for its service role. Rechecked the language library, UI, contracts and allocation tests, workspace compilation with all targets and features, Clippy with warnings denied across 14 packages, and the Asymptote formatting, documentation, gate and allocation checks. All 12 allocation measurements held. |
| Workspace | TM 0.1.6 at a566955d4 reported **14,834 findings, 50 suppressions** across 24 crates. Compared with #875, 15 findings cleared and four appeared for the private numbered visitor. Supply its shared behavioral check and move construction and kit ownership behind the assigned factory. No rule or suppression changed. |
| Review | Opus found no material issue in the shared path. Checked both fixture questions. Python's key checker already imports the connection trait and service below the implementation. JSON constructs the walk from a clone of the visitor's shared atomic counter. The ordinal regression passed. |
| Remaining | The 39 direct `Connection::file_source` callers are test or benchmark code. Move the recorder to construction for those fixtures. The outer reader still takes a tree, symbols and consumer. Investigate duplicate callbacks and rollback after a late provider error. The registration result still erases the worker behind a boxed reader. |
| Remote | [#872](https://github.com/idiomatic-sh/idiomatic/actions/runs/49214915105/job/151403095438) failed both boundary checks under both feature sets and reported nine timing regressions, including the Django catalog shape seen on #870. Investigate that recurrence without relaxing the gate. At 05:49 UTC #873–875 were pending. The new change needs its own remote verdict. |

### Borrow the parsed model across nine providers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Reader and provider migration](https://github.com/idiomatic-sh/idiomatic/commit/bd1b1bf55) and [shared model type](https://github.com/idiomatic-sh/idiomatic/commit/d0008141e) above [#874](https://github.com/idiomatic-sh/idiomatic/pull/874). The [provider example](specs/language.md#what-a-provider-implements-today) separates production code from proposed syntax ports. |
| Ownership | Nine providers now lend a completed tree, request and typed file model. The shared reader binds the lazy source through the visit factory. A unit test supplies distinct reader and storage recorders. Exactly one refused function read reached the reader and none reached storage. This covers the outer handoff. Review dependencies inside provider models separately. |
| Generated | TM 0.1.6 validated 390 versions with 387 proofs cached. Fresh examples emitted 106 provider files and 45 CLI files. A new capture generated file 107. TM rejected the empty answers, all 15 capture slots and the missing allocation fixture. The walk, syntax adapter and fake compiled together using the real parsed file type, a borrowed slice, an empty model and stand-ins for unfinished shared ports. Passing the model by value failed with E0308. Adding instruments to the file failed with E0560. Both restored versions compiled. The filled benchmark exercised JSON corpus and generated inputs at 2,500 and 10,000. This does not prove a full generated crate builds. |
| Local | All 1,086 unit tests in 14 packages, 45 provider suites, 71 contract and allocation tests and 27 UI examples passed. The 640 language and 357 engine, workflow and edge replay audits reported zero errors. Workspace checking passed with all features and targets. Clippy passed with warnings denied for all 14 packages. Asymptote formatting, documentation, gate and allocation checks passed with 12 measurements held. |
| Review | Opus flagged the missing recorder in an isolated template diff. The reader supplies it before parsing. Combined review of the template, reader, JSON and regression found no material defect. The adapter template and visitor now use the same type for owned and borrowed data. |
| Workspace | Full scan at d0008141e across 24 crates found **14,845 findings, 50 suppressions**. Compared with #874, nine provider construction findings and one role construction finding cleared. Twelve appeared in the shared crate. Two concern interface shape, four concern service implementation, tests and instrumentation, and six cover factory placement, access and construction. No rule or suppression changed. |
| Remaining | Bind the outer reader’s tree, symbols and consumer. Separate the provider visit and engine consumer interfaces. Finish the shared syntax, fill and registry contracts and check the generated crate against those real ports. The [TM ledger](TASTEMAKER.md) records why three negative scenarios needed line updates. |
| Hosted | [#870](https://github.com/idiomatic-sh/idiomatic/actions/runs/49211792937/job/151393058985) and [#871](https://github.com/idiomatic-sh/idiomatic/actions/runs/49213393016/job/151398221939) failed the consumer and signature checks under both feature sets. The former also flagged operation and point wall and thread CPU time on the Django catalog shape replay. The latter did not reproduce those alerts. At 05:39 UTC #872–874 were pending. This change needs its own remote result. |

### Request-only walk across nine providers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Production and test changes](https://github.com/idiomatic-sh/idiomatic/commit/a90fcfd15) and [scaffolds](https://github.com/idiomatic-sh/idiomatic/commit/769b79016) above [#873](https://github.com/idiomatic-sh/idiomatic/pull/873). See [the operation and construction](specs/language.md#what-a-provider-implements-today). |
| Enforcement | All nine providers implement `WalkUseCase::walk(&mut self, request)`. A provider’s metadata and associated operation type live on `WalkProviderServicePort`. The shared constructor borrows the reader’s provider and scratch and the current tree writer and visitor. Rust rejects a method taking an extra writer with E0050 and missing capability declarations with E0046. The file handoff requires a concrete fact source and drops one dynamic default and its suppression. |
| Local | All 1,086 unit tests in 14 packages, 45 provider suites, 71 contract and allocation tests and 27 UI examples passed. Workspace checking passed with all targets and features. All-target Clippy passed for the 14 packages with warnings denied. Asymptote reported no new findings for formatting, doctests or gate checks. All 12 allocation limits held. All 997 audited replays accepted their expected results and rejected altered answers. |
| Scaffolds and review | Release TM 0.1.6 validated 390 versions, including 386 cached proofs. A fresh language produced 106 files. The rendered operation compiled in isolation with a stand-in parser and fill contracts. The filled benchmark ran on the actual JSON provider with five pinned files and both generated sizes. Opus called out silent workload loss. Removing an expected relation or omitting the intentional empty input declaration now fails. The typed reader resets scratch and dictionaries. Its writer resets tree columns. This workload requests no token words and leaves the symbol arena untouched. |
| Workspace | Full scan of 24 crates at 769b79016 found **14,843 findings, 50 suppressions**. Rule and path counts fell by 158 and rose by 30. Of the decreases, 117 reflect changed benchmark template matching. Twenty operation parameter findings and nine each for role and contract implementation cleared. A separate Rust token-writing callback remains flagged. All 18 worker builder findings remain. |
| Gaps | Twenty-seven new findings identify concrete types in the nine providers’ associated type, implementation and fact source construction. Three concern the shared factory’s visibility, placement and caller. Resolve the construction rules without suppressions. The outer typed reader still takes a tree, symbols and consumer. The syntax adapters and shared selector contracts still need migration. The filled benchmark proof does not establish that every generated module compiles. |
| Remote | At 05:22 UTC #870–873 were each running the Ryo PR group in Asymptote. The new revision needs its own hosted verdict. No performance comparison has been made. |

### Per-reader language workers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Worker migration](https://github.com/idiomatic-sh/idiomatic/commit/b5bce5c14) above [#872](https://github.com/idiomatic-sh/idiomatic/pull/872). All nine provider registrations accept a worker factory. The [SDK](specs/sdk.md) registration callback now returns a factory. Callers must migrate. |
| Lifetime | Link once for registration metadata. Open a separate parser per reader. Reject configuration or vocabulary drift before parsing, on every attempted visit. The tests interleave readers, retry after failure and exercise both suffix and explicit routing. The full [request-only interface](specs/language.md) remains a target. Today the visit still passes the writer, scratch and visitor. |
| Defect and proof | Rust point tests and CSS, Go and HTML replays caught missing vocabulary measurements. The focused regression saw one provider call where it expected two. Explicit vocabulary reads now run the measured operation. The frozen snapshot checks new workers. All 997 captures accepted their expected answer and rejected the changed answer, including 640 language cases, 180 engine, 165 query, eight CLI and four SDK cases. |
| Local checks | 1,086 unit tests in 14 packages, 45 provider suites and 71 shared contract and allocation tests passed. All-target Clippy passed for the 14 packages with warnings denied. Workspace all-target checking and 26 UI cases passed during integration. Asymptote passed formatting, doctests and the end-to-end gate check. Seven allocation limits tightened relative to the stored lock and five held. All 12 held on repeat. This comparison cannot isolate the cost of worker registration or vocabulary checks. |
| Spec and review | TM 0.1.6 validated 390 versions, reusing 387 proofs. The generated benchmark registration ran against the JSON provider in isolation. The full scaffold still needs the target visitor API. Opus flagged inconsistent routing and a hidden mismatch error. Both have regression tests. The reader retains an initialization failure, so recovery requires a new reader. |
| Workspace | 14,971 findings and 51 suppressions across 24 crates. Compared with the previous recorded scan, four cycle findings and one forbidden suppression disappeared. Eight findings surfaced across service operations (2), data ownership (2), contract tests, role naming, replay and the exposed dynamic callback. The callback itself still needs replacement. Both worker rules still report all nine providers. |
| Remote and next | At 05:07 UTC the Linux Ryo checks for #870–872 were pending. Verify the new PR separately. Move writer, scratch and visit ownership behind the worker boundary, close the new contract and replay findings and rerun the full inventory. Performance work remains gated. |

### One provider factory and typed settings · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Provider changes](https://github.com/idiomatic-sh/idiomatic/commit/36ec2bf66) above [#871](https://github.com/idiomatic-sh/idiomatic/pull/871). Nine public `factory::new` functions replace 20 linking functions. Five point types are now private. Python also exposes its typed settings. This changes the caller API. See the [language example](specs/language.md). |
| Local checks | The interface, nine providers, CLI and SDK passed 702 unit tests and all-target Clippy with warnings denied. All 45 allocation, conformance, numbered, point and route suites ran across the nine providers. The registry substitution test exercised every provider. Six checks of the end-to-end gate script passed. Asymptote reported zero new findings for formatting, doctests and the end-to-end gate. |
| Replay | The audit ran 640 captures across the shared interface and nine providers. Each accepted its expected output and rejected the deliberately altered answer. No timing or memory improvement is claimed. |
| Scaffolds | Hosted TM 0.1.6 validated 390 versions with cached proofs. The six first renders wrote 247 files. The [three extra workflow commands](specs/workflow.md) brought that to 274. Adding six capture manifests and editing 20 factories left all 280 file hashes unchanged on rerender. [#854](https://github.com/idiomatic-sh/idiomatic/pull/854) remains unreleased. |
| Settings | The generated CLI forwarded an edge-selected value only to the configured provider. Moving the settings file moved the fifth argument. Rust rejected a bare number. Opus identified a function posing as a module and conversion into an unrelated type. Both now fail TM scenarios. The final conversion and generator review found no further material bug. |
| Workspace | The complete scan at 36ec2bf66 reported 14,968 findings and 52 suppressions, down from 15,134 findings with the same suppressions. All nine fixture registration gaps and 25 provider root API findings cleared. Each provider now exposes two outstanding worker checks. The scan found four cycle reports in Python and TypeScript fixtures. [The follow-up](https://github.com/idiomatic-sh/idiomatic/commit/88a161f47) moved the checks into their collection contracts. All 175 affected unit and point tests, formatting and Clippy passed. The total predates that fix. |
| Remaining | Migrate worker creation and benchmark registration together. The production provider still selects its native parser. The new factory makes registration and file classification replaceable. The full worker lifetime, reader and scratch changes remain open. Check hosted CI separately before treating any part as verified remotely. |

### Verify scheduled jobs and file walks independently · 2026-12-14

| Evidence | Result |
|---|---|
| Reproduction | On parent [#870](https://github.com/idiomatic-sh/idiomatic/pull/870), pinning the runner to one CPU reproduced a cold scan with one job and two walks. During a separate edit a job opened scratch and took no files. A worker slot can drain multiple shards or find the queue empty. |
| Test change | Check scratch opens against jobs on each thread, shard inputs against walks, scheduled jobs against the host cap and drained files against routing. Preserve each parser, fill, cache, byte count and exact answer check. A deterministic regression exercises the two-file and zero-file workers and rejects five missing observations. |
| Local verification | Seven runner tests passed in the initial run and five repeats each with normal affinity and one CPU. The PR's Asymptote check-e2e-gate tool reported zero new findings. Opus reviewed the change. The SDK uses the same host parallelism limit asserted by the test. |
| Next | Verify remote CI separately. Keep migrating the language provider factories above this fix. No production timing or workload threshold changed. |

### Bind registration once · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Registration implementation](https://github.com/idiomatic-sh/idiomatic/commit/f8128b3c6) stacked above [#869](https://github.com/idiomatic-sh/idiomatic/pull/869). The link macro, CLI, SDK, engine fixture and registration replay use the shared factory. The direct public conversion is gone. External callers of that conversion must migrate. |
| Local execution | 631 unit tests across the shared interface and nine providers, 29 point tests, 19 interface contracts and allocation tests, 24 engine contracts and 70 CLI and SDK unit tests passed. All nine numbered suites and Python conformance passed. All-target Clippy with warnings denied passed for the 13 packages. Asymptote formatting and doctests reported zero new findings. |
| Replay | Both selected registration and vocabulary replays passed 17 checks in total. The shared interface audit verified all 93 captures, including a rejected wrong answer for each. The registration test confirms no connection point fires until the bound operation runs. |
| Scaffolds | The [six examples](specs/README.md) generated 274 files on the candidate, or 280 with six new captures. A second render preserved every hash after edits to all 20 factories. The new provider fixture rule rejected a different factory and a discarded return value. Hosted TM validated 390 versions using cached proofs. |
| Review | Opus flagged lifetime capture, the SDK registrar alias and the generic Debug bounds for verification. The crate uses Rust 2024. The SDK reexports the ordinary registrar. Named registrar bindings keep borrows alive through registration. Clippy compiled the affected targets. |
| Workspace scan | Hosted TM reported 15,134 findings and 52 suppressions during integration, zero undecided checks. Against the prior scan, 21 rule and path occurrences appeared and 13 disappeared. Nine are the new fixture rule identifying one gap in every provider. The shared registration still owes a contract checker, private construction, a single owner for connection fields and correct trait placement. The full count predates the final registrar lifetime edits. |
| Remaining | The proposed worker factory and benchmark binding still need to reach production. Migrate the nine provider roots to a single factory and bring the callers with them. The CLI and SDK scaffold workload dispatchers require completion. Hosted TM 0.1.6 still omits nested workflow children in one command. [#854](https://github.com/idiomatic-sh/idiomatic/pull/854) is open. |

### File policies and symbol visibility · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [#868](https://github.com/idiomatic-sh/idiomatic/pull/868) keeps five history helpers private. [#869](https://github.com/idiomatic-sh/idiomatic/pull/869) injects native recognition across all nine providers and binds manifest classifiers during worker assembly. Python fixtures use the same assembly as production. |
| Structural checks | The [migration baseline](specs/inventory.md) had 15,251 findings and 52 suppressions. The [combined scan](https://github.com/idiomatic-sh/idiomatic/commit/fa5d22dc2) found 15,126 and 52, with zero undecided checks. A subsequent focused scan confirmed the Rust case runner fix. The nine recognition modules went from 112 findings to zero. The new calls still trigger root placement checks. |
| Local execution | Symbols passed 54 unit tests, ten integration tests, three doctests and six replays. The nine providers and shared interface passed 630 unit tests, 29 instrumentation tests, all-target Clippy with warnings denied and 30 selected replays with 270 assertions. Format and workspace doctests passed. |
| Review | Opus identified a TypeScript path accepted by the injected recognizer and rejected by the embedded reader. The regression reproduced `Unsupported` for a selected `.vue` path without blocks. The selected path now yields facts. Go and JSON have real visit assertions too. |
| Open failure | The Rust allocation test reported 16 retained bytes on `crlf.rs`. The failure reproduced on the unchanged parent. The full package passed on retry. Isolate the allocation before calling this stable. Keep the budget unchanged. |
| Remote | [The updated TM run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49208031519) passed for #854. It remains unreleased. Ryo checks for #868 and #869 are separate and pending. |
| Next | Extract the ordinary registrar now local to the link macro. Move provider assembly out of `lib.rs` and into the single `factory::new` path, preserving direct linking and typed registration. Resolve the shared classifier boundary. Keep the global migration, replay audit and whole-program measurement ahead of performance work. |

### Six fresh crate designs · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Inherited domain checks](https://github.com/idiomatic-sh/idiomatic/pull/861), [CLI targets](https://github.com/idiomatic-sh/idiomatic/pull/862), [inline output](https://github.com/idiomatic-sh/idiomatic/pull/863), [kernel discovery](https://github.com/idiomatic-sh/idiomatic/pull/864), [provider replays](https://github.com/idiomatic-sh/idiomatic/pull/865) and [active contracts](https://github.com/idiomatic-sh/idiomatic/pull/866). All remain open. |
| Scaffold | The [six examples](specs/README.md#what-one-command-generates) produced matching trees on hosted 0.1.6 and the [candidate](https://github.com/idiomatic-sh/idiomatic/pull/854) after three additional workflow commands on 0.1.6. Every example also produced a capture draft when supplied a case name. The [candidate follow-up](https://github.com/idiomatic-sh/idiomatic/pull/854) also rendered the six examples without a pre-existing kernel. The core and values suites passed 144 tests. The fix remains unreleased. |
| Discovery | The 58-line product manifest assigns one kernel group. Both the surface inventory and historical contract checks now follow nested specs. The same 24 crates, eight collections and 78 receipts were discovered. A new sibling inherited the checks. Scoped Python tests, Ruff and Asymptote boundary tests passed. |
| Local | Hosted TM validated 390 definitions. The [migration inventory](specs/inventory.md) records 15,251 findings and 52 suppressions before production edits. Extending the service checks added 106 findings. Checking module declarations added 102. No earlier finding disappeared. |
| Review | Opus review led to scenarios for a boxed receiver, inherited selectors, test guards, a discarded registry vector and a harmless conditional documentation attribute. All 143 provider items passed the structural contract checks. A declaration alone cannot establish replay correctness. |
| Remote | At 03:49 UTC #861–866 were still running. The corrected [#847 title passed](https://github.com/idiomatic-sh/idiomatic/actions/runs/49200944611/job/151358251306). [#848 failed](https://github.com/idiomatic-sh/idiomatic/actions/runs/49201261675/job/151359237856) on the unmigrated production boundaries and TM checks. Both feature configurations reported 3,461 consumer violations, 24 factory violations and 4,511 signature references outside the contract. These overlap with the TM inventory. |
| Next | Migrate through the new rules. Retain the public API, replay and test gates during migration. Complete the execution and negative checks before profiling. |

### What one scaffold covers · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Public error drafts](https://github.com/idiomatic-sh/idiomatic/pull/856), [domain proofs](https://github.com/idiomatic-sh/idiomatic/pull/857), [Cargo manifests](https://github.com/idiomatic-sh/idiomatic/pull/858) and [CLI contracts](https://github.com/idiomatic-sh/idiomatic/pull/859) are stacked. The [workflow](specs/workflow.md) adds replay modules and benchmark declarations. No production changes. |
| Hosted TM 0.1.6 | All 388 definitions validate. Each domain concept now selects the service, contract suite, allocation suite and benchmark replay. The optional case name selects its fixture manifest. Removing a contract and a replay generated the two expected findings. Restoring them cleared both. Cargo metadata recognized the five new manifests without fetching dependencies. |
| Candidate engine | [TM #854](https://github.com/idiomatic-sh/idiomatic/pull/854) passed remote CI. It remains unreleased. With these specs the four Atlas selections generate 47 files in one invocation. The hosted tool generates 20, then needs three more commands. Comparing the 47 files showed only blank-line differences in two modules. Adding a case path generated its manifest as well. |
| Review | Opus identified an unreachable nested adapter replay and positional CLI flags. The split-port probe exercised the module graph with two adapters. The isolated generated parser accepted four valid invocations and rejected two conflicting flag pairs. The renderer example's 31 template mismatches cleared. Its contract tests still require a finished CLI to run. |
| Open | Author the behavior, dependencies, real inputs, independent answers, selector dispatch and measurement points. Resolve the remaining inline CLI gaps and [target naming](TASTEMAKER.md). Existing edited module indices remain author-owned. Verify the published engine and rerun the full inventory before migrating. |
| Remote | As of 03:31 UTC #852, #853 and #855–859 were still running. Local full scans through the CLI and initial workflow replay drafts had 15,043 findings and 52 suppressions across 24 production crates, unchanged from #851. The final split-adapter change has targeted validation only. |

### Selected children and their module declarations · 2026-12-14

| Evidence | Result |
|---|---|
| Published | [Domain roots](https://github.com/idiomatic-sh/idiomatic/pull/852), [CLI and SDK](https://github.com/idiomatic-sh/idiomatic/pull/853) and [workflow](https://github.com/idiomatic-sh/idiomatic/pull/855) are stacked. The [engine repair](https://github.com/idiomatic-sh/idiomatic/pull/854) targets main separately. No release or production migration in this batch. |
| Released tool | Hosted TM 0.1.6 validated 388 definitions, all with cached proofs. It writes 13 of 40 files for the four selections in the [workflow proposal](specs/workflow.md). |
| Candidate only | The same invocation wrote all 40 files. A deeper selection produced 104 workflow files and eight factories. The five non-language examples gained zero files from separate child spec commands and retained edits. Only the CLI registry generated by Cargo was absent from the declared source modules. The selected provider retained 106 files. |
| Tests and review | 216 TM library tests, five scaffold replays and 11 command tests passed. Asymptote reported zero new architecture, format or PR Clippy findings on TM. Opus review exposed scope leakage and missing module checks. Deleting three subconcept declarations produced three findings. Restoring them cleared all three. Remote jobs for #852–855 were in progress at 03:23 UTC. |
| Open | The five non-language examples still need an initial Cargo manifest. Generate contract, allocation and replay drafts with selected components. Reconcile CLI declarations and error slots. Run the examples again on a hosted release before treating the engine repair as available. The last production inventory was 15,043 findings and 52 suppressions. |

### Selected relation scaffold · 2026-12-14

| Evidence | Result |
|---|---|
| Local | Hosted TM 0.1.6 validated 385 definitions. The [language command](specs/language.md) generated 106 files twice. The selected relation has a linked module, factory, implementation, local test, unit oracle and central registration. The [six-spec comparison](specs/README.md#what-one-command-generates) records the workflow exception. |
| Controls | Removing any of the four relation source roles failed. A wrong registration in a second provider failed only there. An engine-only fixture required an oracle without adding a provider implementation. The rendered reader, factory, runner and test compiled against stand-ins. Changing the expected answer or breaking the selected implementation failed the same Rust test. |
| Existing providers | The [inventory](specs/inventory.md) records **15,043 findings and 52 suppressions** on unchanged production sources. There are 143 missing factories now reported by the relation-specific role. They were already counted under the general constructor. The net increase is 90 missing local oracle modules. A missing module does not establish whether expected rows exist elsewhere. |
| Review and CI | Opus caught inconsistent expected row shapes. Both suites now consume the same nested reading. Checks for #847–850 were still running at 03:08 UTC. |
| Remaining | A new provider still owes its dependencies, author-supplied domain logic, README example, real inputs, independent references and seven replay selections. Prove the production integration. Resolve the [workflow selection gap](TASTEMAKER.md#tm-tool-bugs) before relying on one command for every family. |


### Shared checker formatting · 2026-12-14

A newline before a checker’s first parameter caused a false finding. The rule now identifies that parameter by its order among parameters. All 23 scenarios passed, including the negative control with the expected port in second position. Opus reviewed the rule. Hosted TM validated 385 definitions. Asymptote repository checks passed. The workspace finding set was identical to [#849](https://github.com/idiomatic-sh/idiomatic/pull/849), with 14,953 findings and 52 suppressions. Remote checks on #847–849 were still in progress at 02:59 UTC.


### Provider generation · 2026-12-14

| Evidence | Result |
|---|---|
| Local | TM 0.1.6 validated 385 definitions. The 101-file provider rendered twice. In the same Cargo workspace the fresh scaffold went from 306 findings to 228. The remaining findings cover 199 explicit blanks, 12 dependency declarations, six replay selections, two collection checks, eight fixture diagnostics and one README example. See the [feedback log](TASTEMAKER.md). |
| Existing providers | The benchmark contract added 34 declaration findings per provider, 306 across nine. The [inventory](specs/inventory.md) records **14,953 findings and 52 suppressions**. No production code changed. |
| Review | Opus reviewed the benchmark and templates. The fixture module is test-only. Reconcile the scope of its helper import with the relation checker. Shared interfaces remain proposed. |
| Remaining | Generate the selected relation with its proof and factory in the provider command. Resolve the multiline checker bug. A trial kernel wildcard produced a forbidden manifest exclusion and was left out. |

### Typed parser and dependency checks · 2026-12-14

The [inventory](specs/inventory.md) lists every crate, rule and template. Production code remains at the previous checkpoint.

| Evidence | Result |
|---|---|
| Local | TM 0.1.6 validated 385 definitions. [#847](https://github.com/idiomatic-sh/idiomatic/pull/847) added 401 findings for collaborators stored in operation data. The [parser proposal](specs/language.md#runtime-requests-and-failures) adds three findings per provider for the syntax adapter, shared checker and fake. The combined result is **14,647 findings and 52 suppressions** across 24 crates. Asymptote repository checks passed. |
| Isolated Rust | The rendered walk factory and selected methods ran seven requests each with owned and borrowed models. The reader cases passed. The lifetime and missing reset controls failed as intended. Opus identified generic shadowing and asked about retained syntax state. The syntax contract retains no per-file state. Reader scratch is reset by the engine visitor. |
| Remote | #846 and #847 were running at 02:49 UTC. The first #847 run rejected the PR title. The corrected title passed the local Asymptote pull-request check. |
| Still open | The 101-file provider scaffold has no misplaced files. A fresh render under a Cargo workspace still exposes benchmark, wiring, shared test, vocabulary and fixture gaps. Correct those before migrating production providers. Test the actual implementation through the edge and the production replay runner. |

### Engine and provider ownership · 2026-12-14

The [language design](specs/language.md#one-layout-for-different-languages) compares JSON, TOML, Python and Rust. The engine visitor owns demand and its request buffers. The provider implements language-specific reads. The [walk scaffold](specs/language.md#runtime-requests-and-failures) borrows the tree and forwards only the request and tree.

| Evidence | Result |
|---|---|
| Local | Hosted TM 0.1.6 validated 385 definitions. A fresh provider scaffold rendered 101 files twice. Asymptote repository checks passed. The scan against the unchanged 24 crates added one template finding for each of the nine walk implementations. The new baseline is **14,219 findings and 52 suppressions**. |
| Isolated Rust check | A compiled scaffold excerpt and stand-ins made four visits, three lazy reads and four resets per owner. An error in the reader and a separate error in the visitor both allowed reuse. Omitting either reset failed the next visit. Rust rejected an extra dependency field. Opus caught the missing state ownership, borrowed file view and independent failure paths. |
| Published | The corrected root jobs for #844 and #845 passed. Checks for #843–845 were still running at 02:21 UTC. |
| Remaining | Implement the shared interface, migrate all nine providers and prove the real engine requests the same lazy rows, findings and spans through production replays. The template checks the declared structure. Rust and behavioral tests must verify the actual handoff. |

### Closed provider layout · 2026-12-14

The [nine-provider review](specs/language.md#provider-inventory) on #843 and the follow-up test and port assets cover 206 domain concepts, 196 items, 26 outbound ports, 34 adapter implementations and both inbound contracts. The inventory found 209 fixture manifests. All 604 distinct referenced files matched their declared hashes. Thirty of the 196 relation fixture directories had no manifest. Hash integrity and replay correctness are separate checks.

| Check | Result |
|---|---|
| Unexpected files | The final run rejected 1,762 of 1,762 Rust and text files across 24 crates. TM rejected 1,753 by placement and nine through the relation fixture ownership rule. The probe covered every existing provider source, test support and provider benchmark directory, and sampled the other 15 crates. It checks placement only. |
| Real cases | Both Python and TypeScript have a placeholder unit expectation for `syntax_tree`. Their integration checks do not discharge the missing unit oracle. Migrate both and reconcile the 30 manifest gaps. |
| Fresh provider | TM 0.1.6 scaffolded 101 files twice without an unexpected-file finding. Required data, implementation blanks, test wiring and template mismatches still fail checks. Opus identified the missing growth route and self-enabling split vocabulary. Both now have independent owners. |
| Outstanding | Fix the nine legacy walk signatures, keep dependencies off per-file payloads, then verify the composed worker in production. The placement proof does not check what a visitor receives. |

The [final inventory](specs/inventory.md) lists 14,210 findings and 52 suppressions. The same production files had 13,002 findings before [#843](https://github.com/idiomatic-sh/idiomatic/pull/843), [#844](https://github.com/idiomatic-sh/idiomatic/pull/844) and [#845](https://github.com/idiomatic-sh/idiomatic/pull/845). The stricter assets account for 1,263 additions and 55 removals. Of the 14,210 findings, 309 are for unexpected files.

TM validated all 385 definitions. All six isolated scaffolds produced zero unexpected files and zero duplicate placements. One scenario reproduced conflicting ownership of the CLI license and now passes. The CLI license template owns that file. The four other Rust crate designs using the common package spec retain their package license placement. The repository checks, Ryo formatting and Clippy passed locally through Asymptote. Opus reviewed the changes. At 02:10 UTC the checks on #836–844 were running. The initial root jobs on #844 and #845 failed on the same TOML formatting error. The fix passed locally on both branches. Remote confirmation remains pending.

### Provider boundaries and static dispatch · 2026-12-14

| Batch | Local evidence | Remaining work |
|---|---|---|
| [Engine](https://github.com/idiomatic-sh/idiomatic/pull/836), [harnesses](https://github.com/idiomatic-sh/idiomatic/pull/837), [CLI](https://github.com/idiomatic-sh/idiomatic/pull/838), [SDK](https://github.com/idiomatic-sh/idiomatic/pull/839), [symbol IDs](https://github.com/idiomatic-sh/idiomatic/pull/840), [classifier](https://github.com/idiomatic-sh/idiomatic/pull/841) | Focused Rust tests and strict Clippy passed. SDK replay checks and the wrong-answer audit passed. At `6953d6fc2` TM reported 12,981 findings and 56 suppressions, down from 13,027 and 81. There were 70 added and 116 removed fingerprints. | Resolve new boundary findings and remaining language dispatch. Engine and operator length work in separate worktrees remains outside this count. |
| [Checked domain values](https://github.com/idiomatic-sh/idiomatic/pull/842) | 485 library tests, strict Clippy and both validation rule versions passed. Four validation ignores removed. A clean checkout at `9d9c142dc` had 13,002 findings and 52 suppressions. | Correct 13 module cycle, 5 forwarding export and 3 public surface findings. Handle vocabulary construction separately. |
| [Nine provider layouts](specs/language.md#provider-inventory) | 576 unexpected files in isolated copies of 24 crates yielded 105 silent acceptances. All 105 were in providers. The first closure pass raised diagnostics on all 576, including 515 direct placement failures. | Require a placement failure for the remaining 61. Check fixtures, support modules and directory declarations. Repeat on the complete stack before migration. |
| Remote evidence | Each head from #836 through #842 had a GitHub check in progress at 01:52 UTC. Opus reviewed each patch. | No remote success claimed. Refactoring is paused during the asset audit. Keep profiling and the three performance candidates on hold. |

### Fresh scaffolds on the hosted tool

The [tool pin](https://github.com/idiomatic-sh/idiomatic/pull/825) reproduces all 12,826 Ryo findings with zero fingerprint additions or removals and 98 suppressions. [The release naming change](https://github.com/idiomatic-sh/idiomatic/pull/824) merged separately after seven checks passed.

A fresh agent used the documented domain pattern to implement a quota decision in a disposable workspace. Three tests passed at 90 seconds. At 2m54s four tests, Clippy and an external caller passed. A wrong argument type failed to compile, changing the boundary comparison broke three tests and disconnecting the recorder broke its test. The agent still had to remove unrelated roles, create the manifest and complete wiring by hand. The benchmark scaffold returned success without writing files. The completed TM scan caught six issues despite passing tests. Two flagged the missing replay and independent selector. The others flagged the README heading, a measurement point outside the vocabulary mapping, a literal string and a duplicate type name. The follow-up below adds the missing checks.

In a separate workspace all six Ryo crate designs rendered together. The [language design](specs/language.md#fill-dispatch) now supplies its missing reader and runs the shared check inside the case runner. A repeat preview preserved 87 generated paths. Two isolated syntax tests and three reader tests passed with stand-ins for the proposed shared contracts. Removing the reader factory, the shared calls and the case runner in separate trials produced the expected findings. A domain with no nested concepts skipped the empty module. Adding a child in a preview produced the module and its child declaration. The CLI build script generated a registry for a disposable provider. Remaining slots and production behavior still need verification. See the [feedback log](TASTEMAKER.md) for the individual reproductions.

The [composed scaffolds](https://github.com/idiomatic-sh/idiomatic/pull/826) raise the inventory to **12,925 findings with 98 suppressions**. All 99 additions are in language providers. Ninety refer to relation modules missing from local fixture registries (Python 52, TypeScript 36 and Rust 2). The typed fixtures can still run through separate conformance suites. Six walk modules and three reader lists are missing declarations. No findings disappeared. Production source is unchanged.

### Domain and adapter proof

The [domain scaffold](specs/domain.md#executable-evidence) creates ten files per initial subject. The benchmark and fixture templates supply the entry point and manifest. The author supplies inputs, independent answers, dispatch and an allocation bound. Native scenarios cover omitted suites, disconnected modules, packages with identical subjects and Cargo targets mapped to the wrong files.

The disposable quota package calls its factory with a recorder and checks a hand-selected boundary answer. All four unit tests, one contract, one allocation check and Clippy for all targets passed. Hosted TM 0.1.6 reported zero findings and zero suppressions for the trial package. The CI selectors verified one operation and its wrong-answer audit. The recorded component ran once. A wrong contract result, an extra allocation and an unrelated recorder each failed separately. In a second package both allocation cases passed eleven runs with four test threads. An extra allocation failed just its own case. These scaffold trials do not add production captures or establish a speedup.

The [inventory](specs/inventory.md#hosted-016-checkpoint) increased by 113 findings to 13,038 across 24 crates. No production code changed. Remote checks remain separate from this local evidence.

### Provider replay dispatch

The [provider scaffold](specs/language.md#replay-dispatch) supplies the Cargo selector, conformance branch, support dispatch and named registration slots. Eight of nine existing providers pass the required result propagation pattern. Python asserts the result internally and returns success from its selected branch. Its conformance and support files each need one change. This is a structural difference. No lost Python failure was observed. Removing the metadata and selection branch yielded three manifest diagnostics and one route finding. A compiled trial paired generated conformance and the generated replay arm with the existing CSS support and captures. Ordinary conformance and discovery passed, 20 selectors were listed, and `project.primary_role` recorded one call. Its audit rejected an incorrect path classification. A second build filled only the generated registration slots with the CSS path query and fixture. All nine measurement checks and ten audit checks passed. Both documented CI commands also passed on CSS. These trials exercised one provider at runtime. The full [hosted inventory](specs/inventory.md#hosted-016-checkpoint) has 13,040 findings and 98 suppressions across 24 crates.

### Generated allocation executable

Filling the provider allocation scaffold exposed a denied `expect` in its harness-free `main`. The generated entry now asserts the support result just as eight production providers do. A disposable package used the Ryo Clippy configuration and the denied lint. Clippy rejected the original and accepted the correction with warnings denied. The filled executable observed a real allocation with DHAT and rejected an injected support error. The test used an isolated workload. No production allocation baseline changed.

### Edge scaffolds

The [CLI](specs/cli.md) and [SDK](specs/sdk.md) now generate private implementations with service names. The CLI interface owns the parser arguments. The crate factory selects the command and prepares any required clients before passing them into composition. The output path accepts serializable data and no dynamic writer. This affects generated Rust and native fixtures only.

A filled CLI rendered in a disposable Ryo workspace compiled with warnings denied. Supplying two implementations at the public factory produced the expected two exit codes. The same command used a crate-visible connection and the generated private service. Both documentation examples compiled and ran. The output checks verified exact JSON and line termination and distinguished a closed pipe from a permission failure. Native negative controls covered implementation names, missing command arguments, collaborator parameters and refusal cases.

### Constructor evidence

The [service scaffold](specs/domain.md#scaffold-a-service) exposes a required dependency bound. The Ryo check follows the input through a generic bound, a borrow, an associated type or a field of a typed bundle. Six generated domain and domain adapter services compiled and passed their tests using the real instrumentation contract. A separate standard-library example used a local trait. Substituting an unrelated bound failed the constructor checks. Test-only constructors are excluded. A same-named bundle or an imported alias in another module cannot qualify a constructor. Both rules caught sibling aliases and unrelated traits imported as `Instruments` after the fix. The first workspace pass found a real unbound generic on the plan kind checker. Its operation implementation has the bound, while the constructor itself accepts any type.

### Remote migration evidence

The [Ryo job on the hosted pin](https://github.com/idiomatic-sh/idiomatic/actions/runs/49181820507/job/151296368735) failed. Its log reports TM findings, 3,458 public contract violations, 24 factory violations and 4,462 signature references outside the contracts. Default and all-feature checks report the same public API counts. The counts overlap and should be tracked separately. A successful definition validation does not clear these gates. Keep the PRs open and recheck the integrated changes without suppressions.

### Replay method evidence

The [Atlas proof](specs/workflow.md#measuring-a-private-component) exercised the private application service and adapter through the public use case. Three component selections each passed eight checks and nine audit checks. Measuring the wrong component failed four checks even with the correct answer. The experiment did not register a separate workflow selector.

The method rule previously counted any identifier in a benchmark, including a module name. It now looks for actual method calls or static calls. It follows calls through service and use case implementations in the same crate when a single contract owns the method name. Several implementations of one contract remain eligible. Names shared by different contracts require direct evidence. Native scenarios and the real Atlas example cover the change. Compiled dispatch and wrong-answer controls still provide the runtime verdict.

### Migration baseline on hosted TM 0.1.6

The [24-crate inventory](specs/inventory.md#crate-inventory) records **13,085 findings and 98 suppressions**. Checking instrument bounds added one and checking visible calls added 44 since the provider selector change. No prior finding disappeared. Each [rule delta](specs/inventory.md#changes-by-rule-and-template) is relative to the tool pin with identical production sources. The generated allocation executable, CLI and SDK examples, domain services, workflow callers and provider selection were exercised in disposable workspaces. These results establish that the corrected designs can be implemented. Existing product failures remain open.

### Python provider verdict

The Python conformance binary now returns the selected replay result through the generated support interface. The old path panicked on an unknown case. The same request now exits unsuccessfully with the reason. The selector list is unchanged. All 192 selected operations and 192 capture audits with wrong-answer controls passed locally, along with Asymptote formatting, Python tests and all-feature test Clippy with warnings denied. Opus reviewed the route change. The full local scan removed three findings and added none, leaving **13,082 findings and 98 suppressions**. Remote verification is separate.

### Outstanding exceptions and portability

The 98 suppressions include 62 dynamic dispatch sites and four static interface sites. All 66 directives already fail the separate forbidden-suppression check. Another 39 dynamic dispatch findings appear directly. Remove the underlying uses, including the TOML receiver, and their directives. The remaining suppressions cover 16 file lengths, seven concrete dependencies, five validation placements and one each for error coverage, a collaborator parameter, a lint allowance and a stored type.

Audit shared definitions separately from product placements. The active Rust cache policy names `ryo_kept` and the table copy check queries `ryo_table` directly. Product constraints belong with their owner. The sibling projects still use older CLI and nu-hex versions.

### TOML event dispatch

The adapter consumes parser events through a closure. Its writer, independent test reader and allocation reference no longer declare trait objects. The upstream library still dispatches through its own trait objects. The 17 ignores are gone. The parser guard also restricts long dotted keys. New regression cases check 82 separators, a quoted final part, malformed input followed by another key and recovery after 81 nested inline tables.

The 18 library tests, all-feature Clippy, Asymptote provider and format checks, 24 selected operations and 24 capture audits with wrong-answer controls passed locally. Opus flagged the malformed suffix and fixture mismatch. Both have regression coverage. CI runs separately.

### Crate README contract

[All 24 examples](https://github.com/idiomatic-sh/idiomatic/pull/835) show the current public API. Each crate has a package title, one paragraph explaining the crate's purpose and one visible Rust example under `## Usage example`. Refresh the call when the crate migrates to its factory. Provider conformance notes and their mandatory check moved together to `tests/standard.md`. The [SDK](specs/sdk.md#current-sdk-recorder-and-provider-registration) and [provider](specs/language.md#migrating-existing-language-providers) migration notes remain available.

The shared rule rejects missing, extra, hidden, ignored and unfilled examples. Cargo metadata determines the title. Authors still have to choose a representative call and explain why it matters. Two fresh crates passed after their prompts were filled. Leaving the scaffold prompt in place failed rustdoc. All 24 examples passed. The pinned nightly also found an old privacy test importing `BoundOperation` from a path that no longer existed. The test now uses the real private path and requires E0603. Both Asymptote documentation checks passed. Opus reviewed the examples and enforcement.

The [TOML change](https://github.com/idiomatic-sh/idiomatic/pull/834) reduced the full local inventory from 13,082 to **13,027 findings and 81 suppressions**. One existing adapter naming finding moved fingerprints. The remaining 84 production dynamic dispatch sites comprise 54 in CLI, 20 in the language interface, eight in SDK and two in the engine. Of these, 45 have ignores that also fail the ban on suppressing enforced rules. The upstream TOML dependency still uses dynamic dispatch inside its parser.

### Hosted Tastemaker 0.1.6

The [release](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-tastemaker-v0.1.6) completed. The Linux ARM64 archive matched both the GitHub digest and the published checksums. The installed CLI and all nine tool pins agree. The installer reads the root pin. The [collision reproduction](TASTEMAKER.md#tm-tool-bugs) now rejects both competing writers before creating any files.

Fresh validation passed in the root (314 definitions), Ryo (374), Asymptote and Tastemaker (341 each) and the five examples (80 combined). These counts include shared definitions across workspaces.

GitHub confirmed cancellation of the latest check runs on [#815](https://github.com/idiomatic-sh/idiomatic/pull/815) through [#823](https://github.com/idiomatic-sh/idiomatic/pull/823) to prioritize publication. Those heads still need remote verification. The release naming change ran independently.

### Gates for the migration and profiling

| Area | Evidence on the current stack | Remaining work |
|---|---|---|
| Published | [#821](https://github.com/idiomatic-sh/idiomatic/pull/821) verifies concrete collection subjects. The preceding PRs cover scaffolds, outbound tests, worker recordings, regression checks and replay evidence. | Track each head in remote CI. Keep the stack open. |
| Shared behavior | 20 native service scenarios and 25 inbound scenarios. Six service tests and three external callers passed on Rust 1.98 with warnings denied. Four tests passed in the isolated local and externally owned inbound examples. TM validated all 374 Ryo definitions, 314 root definitions and 341 definitions in each sibling. | Prove migrated implementations with real tests and substitutions. The service rule becomes applicable as each service adopts its ServicePort. Existing sources have no such service impls. |
| Inventory | TM 0.1.4 found 12,826 findings and 98 suppressions on the integrated rules including the final direct-constructor negative control on [#822](https://github.com/idiomatic-sh/idiomatic/pull/822). Five existing service-test findings changed owner. Three missing inbound proofs, three unit template findings and one missing contract module account for the net seven. | Hosted TM 0.1.6 reproduced the original counts. The updated definitions added 259 findings with zero removals. See the [current breakdown](specs/inventory.md#changes-by-rule-and-template). A definition passing validation does not establish compliance of any crate. |
| Local and global profiles | [Acceptance checks](specs/README.md#local-and-whole-program-evidence) distinguish local replay clocks, worker measurements and process-level totals. | Verify the same recorder reaches each production boundary. Reconcile coverage, memory, nested clocks, unassigned work and observer overhead. Require equivalent answers with profiling off. |

Start production migration after the asset checks and inventory are verified. Preserve individual replays throughout migration. Clear the production TM and public-boundary gates before profiling the full matrix. Require working local and global measurements before Agy's #194, #195 and #196.

### Compiled implementation identity and signature inventory

The [provider scaffold](https://github.com/idiomatic-sh/idiomatic/pull/820) is published. A collection test could previously substitute another type in the same module. The verifier now discovers implementations from the pinned private rustdoc JSON and requires the passing test to name that concrete production type. The six-crate run verified 78 subjects including macro-generated items. The report identifies the type and its module. It cannot distinguish a deliberate test-only replacement with the same fully qualified name.

Repairing broken and private links in documentation allowed the [compiled signature inventory](specs/inventory.md) to complete. All non-documentation lines in the 26 Rust files remained byte-identical. Both feature configurations failed with 24 missing factories and 4,462 references outside the declared contracts. These are migration findings. No lint was suppressed. Opus reviewed the artifact handling and 72 focused Python tests passed.

### Provider test scaffolding

The full TM 0.1.4 scan through [#819](https://github.com/idiomatic-sh/idiomatic/pull/819) reproduced all 12,819 findings across 24 crates with 98 suppressions. There were zero fingerprint additions or removals against the [#815 inventory](specs/inventory.md). PRs #815 through #819 are open with checks running. The two previously failing Tastemaker scaffold tests passed on the new #815 head.

In a fresh language scaffold the adapter and fake both missed the shared test. The revised [templates](specs/language.md#shared-syntax-behavior) emitted both calls. Removing them brought back both port findings. Four isolated Rust tests passed with the example slots filled against test stand-ins. The unfilled provider still has 320 findings, including required input slots. The proof concerns the shared syntax checker only. Opus reviewed the changes.

### Complete regression measurements

[Worker attribution](https://github.com/idiomatic-sh/idiomatic/pull/818) is published. The timing check now fails when an inner point disappears even if its enclosing operation can still be compared. Moving a capture preserves that obligation. A changed positive call count is allowed, though that point is only timed against an equivalent workload.

The allocation tool requires six distinct DHAT observations with one unsigned value for each of the two counters. Missing or duplicate counters fail before the tool emits BMF. All 55 focused tests and repository checks passed. The six engine suites reported zero regressions and zero unseeded metrics locally. Eight tighter values on ARM are local observations only. The baseline and 5% threshold remain unchanged pending comparable runner evidence. There is no performance claim in this batch.

| Requirement before production migration | Verified locally | Outstanding |
|---|---|---|
| Shared behavior | All discovered outbound adapter and fake tests run the same checker. | Verify concrete collection subjects and general service and inbound coverage. |
| Runtime attribution | Whole-query recordings on JSON and measured component replay reports. | Prove coverage of the remaining roles, useful lazy fills, heap and exclusive time. |
| Regression protection | Negative checks for lost timing points and incomplete allocation records. | Confirm remote jobs and extend the evidence beyond the six engine allocation cases. |

### Worker attribution in the standalone runner

[Outbound contracts](https://github.com/idiomatic-sh/idiomatic/pull/817) are published. The title check passed on the second [#816 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49177984969). Product jobs remain separate.

The existing Asymptote tool now runs all six runner tests on every configured invocation. A cold scratch build hid a stale path in a cached binary. The test now uses the live working directory. Opus identified a second risk when main compared itself to its own tip, so the configured command passes `--all`. The simulated push check and 67 Python tests passed.

Two real JSON files produced the same exact findings and spans with instruments off and on. The test checked per-thread scheduler, parser, source, tree, symbol, fill and cache observations on the supplied recorder. Five repeat runs passed. The warm run skipped walking. An edit reread both files locally. The syntax fill recorded a dispatch with no lazy rows. This still leaves useful lazy work, other providers, allocation ownership and exclusive CPU time to verify.

### Shared outbound behavior

[Replay verification](https://github.com/idiomatic-sh/idiomatic/pull/816) is published and remote CI restarted after the PR title failed Commitizen. This batch extends discovery from 51 production adapters to all 29 port fakes. TM checks the owning test. CI requires a passing Rust test, the port's own shared checker and the exact implementation type.

The new compiled check first failed for the Rust syntax fake. The fake now uses independent scripts for the unchanged shared test. All 80 implementations passed across 11 crates. All 102 Rust adapter library tests passed. The PR Clippy tool reported zero new findings. Opus requested a distinct rule version. Version 0.2.0 replaces the unreferenced 0.1.0. Collection subjects and domain-service coverage still need independent verification.

### Measured replay verification

| Evidence | Result |
|---|---|
| Published base | [#815](https://github.com/idiomatic-sh/idiomatic/pull/815) carries the role checks and two scaffold fixes. Branch CI must confirm the fixes. |
| Local execution | Asymptote 0.2.4 ran all 920 component and 61 workflow selectors across 24 crates. The independent wrong-answer audit passed all 1,791 operation and manifest pairs. Both gates returned zero new findings. |
| Regression checks | 114 Python tests passed, including malformed clocks, missing comparisons, duplicate observations, copied manifests and both baseline verifier formats. The reader checks the [runner format](../../runners/replay/src/suite.rs) against the selected revision's manifests. |
| Still open | Confirm remote CI. A successful challenge shows at least one comparison rejected the edited value. It cannot establish the provenance of an expected answer or the completeness of every service's tests. |

### Migration order after enforcement

The six designs have passed local definition checks and the migration baseline is recorded. First align Python’s provider test harness with the generated selector path. Then migrate the shared production contracts in dependency order. The following work can reuse existing behavior. Counts overlap across groups and include findings with a shared cause.

1. Start with symbols, then table, tree and relations. The nine-file symbols change and store changes through `db33e7880` apply cleanly. Recheck callers and compile before accepting any donor.
2. Keep #808's operator and reader behavior. Only 140 of 269 pending operator edits have identical preimages. Use the old changes to map contract names. Plan and RyoQL can progress separately from the language interface.
3. After the shared contracts, start with JSON. Repeat the verified structure across providers. All 290 missing language factory paths have existing parent directories. Preserve the existing ownership of inputs and both use cases.
4. Rewire full composition only after the contracts stabilize. CLI and SDK query composition account for 584 findings. Reapply the 11 outbound contract renames against the current sources. Keep edits to older snapshots out of the stack.

### Scaffold verification on [#815](https://github.com/idiomatic-sh/idiomatic/pull/815)

The [first remote run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49176395918) failed two Tastemaker scaffold tests. One used a deleted collection version. One confused constructor visibility with a local contract. The collection replay now resolves the current graph. Both placement rules recognize explicit direct and grouped imports of the sibling interface. An external contract owns its own request, report and error even when an implementation has a private constructor.

The original two failures and three other scaffold tests passed locally after the fixes. Opus identified the grouped import case. The new native scenarios and the workflow example cover it. All four workspaces validated locally. Remote verification remains separate.

### Ownership of tests and profiling

| Area | Evidence | Remaining work |
|---|---|---|
| Published | [Skills](https://github.com/idiomatic-sh/idiomatic/commit/dce5836c55ba41d3a8ef979336a56544f6c9751f) and [updated assets](https://github.com/idiomatic-sh/idiomatic/tree/a8c4d8324601ac2c76f77aa2593a653b7c84d9c7/projects/ryo/tastemaker/specs) on the development checkpoint | Keep stack PRs unmerged and track their CI results separately. |
| Local checks | TM 0.1.4 validated 373 versions in Ryo, 313 at the root and 340 in each sibling. Asymptote 0.2.4 passed repository checks and boundary unit tests. | Repeat with hosted TM 0.1.6. The signature audit now completes. See the compiled inventory above. |
| [Same-source scan](specs/inventory.md) | The #808 crate tree produced 12,749 findings before and 12,819 after. The unit rule flagged 39 placements. Both consumer configurations found 3,458 contract violations each. | All findings remain open. Recheck before migration. No production Rust code changed. |
| [Scaffold](specs/README.md) | New roles inherit unit coverage, independent replays and expected comparisons. Deleting a command test failed both placement and ownership checks. An unfilled replay reported all 15 slots. The [registry](specs/cli.md#ryo-provider-registration) passed a two-provider substitution proof. | Reconcile discovery with executed tests, replay comparisons, production points and resource measurements. Extend shared behavioral tests to every interface and allocation checks beyond the six engine suites. |
| Releases | [Ryo 0.2.1](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-ryo-v0.2.1) installed after digest checks. [TM 0.1.6](https://github.com/idiomatic-sh/idiomatic/pull/814) merged after CI and Opus review. | Verify the [release](https://github.com/idiomatic-sh/idiomatic/actions/runs/49175588073) and install the hosted binary. |

The first 67 additions were 39 missing service tests, nine missing provider calls and 19 CLI or SDK test, module and generator findings. The review also exposed checks for the generated registry, the linked walk and the baseline and replacement cases. Restricting discovery to manifests and library roots cleared 5,545 inconclusive results from reading malformed parser fixtures. A native scenario guards this case.

The [replay harness](../../../ci/scripts/checks/component_replays.py) read 356 manifests across all 24 crates. Its inventory found 920 component selectors and 61 workflow selectors, covering 1,791 operation and capture pairs. All 772 distinct source paths exist. These are declarations. Execution and wrong-answer coverage must be reported separately.

Opus found that the unit and replay lists could drift, trivial tests could count as evidence and the generator could discard errors. One shared role selection now drives both checks. Native scenarios reject constant-only assertions, missing or identical composition cases, ignored generation failures and empty registry tests. Opus rechecked the two subsequent fixes for disabled tests and fixed-size registry assertions. These structural checks follow names and syntax. Shadowing can mislead them and they cannot establish runtime behavior or prove the origin of a reference answer.

The [enforcement review](ENFORCEMENT.md) explains the gains, recurring checks and limits of each change.

**Clear all workspace Tastemaker findings before resuming profiling.** Record the integrated revision and a successful full `tm --root projects/ryo --json check` with zero findings. Keep tests and replays active. After the gate passes, verify whole-program profiling, output equivalence and observer overhead before performance trials.

At each integrated batch the coordinator records the revision for each result, verifies current GitHub runs against PR head commits and updates open decisions. The operator, provider and engine workers own their local tests and negative controls. The coordinator owns all other families, cross-branch integration and independent review. Count only integrated changes here.

### CI runner and local reproduction

The stack takes the Asymptote 0.2.4 pin from #783 at code revision `7199727af`. The root manifest supplies the version to the installer. Product locks and regression budgets are unchanged.

- Local verification passed 72 CI tests and the focused Ryo formatting check. The CLI selected both tools in the repeated `--tool` example. A manifest test now checks the skill's tool and group selections. Claude Opus reviewed the code.
- The remote audit on December 13 at 13:19 UTC found 33 passing and 40 failing heads through #807. That count excludes this runner update. Its new remote run must be checked independently.
- The working branch has separate, unpublished language changes. It still needs the expanded dependency checks, a violation inventory, and a clean workspace run. Profiling remains paused.

### Screen state and proof contracts

The code at `160e172d5` follows #806. Screen callers use contracts for plans, results, clause evaluation, word demand and worker cleanup. A three-token fixture checks the selected nodes and the unfiltered fallback outside the timed pass. A unit test protects mask alignment when a root has no certificate. Another exercises the worker's end-of-file, reset and ephemeral word cleanup sequence.

- Local Tastemaker dropped from 4,530 to 4,510 findings. The 20 removals are all engine operations moved behind traits. There were no additions.
- Formatting, strict workspace Clippy, 2,497 library tests, 26 language compile cases, 17 language and 24 engine contracts passed. All 1,791 captures and wrong-answer controls and 45 individual engine operations passed. Claude Opus reviewed the code and passed it. These checks establish behavior and coverage. No speedup is claimed.
- At 12:18 UTC on December 13 the preceding 72 GitHub heads had 33 passes, 37 failures and two runs in progress. This branch still needs its own remote check. Profiling remains on hold.

### Check standalone and CLI provider metadata

The test at `a83f95f07` builds on #805. The CLI generator uses the discovered adapters for both paths. With recording disabled the test compares provider order, names, builds, parser configuration identities, grammar kind counts, projections, project use and manifest names. The registry supplies the recorder. The shared list cannot detect a provider missed during discovery. Matching metadata cannot establish identical behavior.

- Tastemaker's `idiomatic.ryo/provider-composition` checks that each entry path binds the shared walk and project builders and forwards both to `link!`. The integration experiment that bypassed those checks by forwarding directly to registration was discarded. The rule and the production entry points are unchanged here.
- On this branch, formatting and strict CLI Clippy passed, as did all six CLI language tests. In a disposable checkout, swapping the first two standalone results made the new test fail on the provider order assertion. Opus passed the final code review.
- A direct `Off` choice in generated code triggered ten new Tastemaker findings on the first attempt. The final scan found 4,530 workspace findings, the same as #805, with no additions.
- The December 13 check at 11:54 UTC showed 33 passing, 37 failing and one pending across 71 linked heads. The [#804 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49102428990) reported timing failures for operator graph preparation and scalar comparisons. The [#805 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49105492154) was pending. CI for this change starts on publication.

### Exact analysis and screening at the composition roots

The screening change at `b737f89ef` builds on #804. CLI and SDK roots select the exact analyzer. Recorded and disabled executions share the same contents and witness passes. Callers that used the direct methods on `Screens` now invoke the selected services. A test withholds a valid certificate and checks that the same binding and file change from `ExactCandidate` to `Run`. The fixture check runs with its own analyzer and cache before measurement.

- Tastemaker found 4,530 workspace findings here, down from 4,583 on #804. The engine cleared 52 operations outside traits and one concrete service implementation finding. No new findings appeared. The workspace gate remains closed.
- Locally, formatting, strict all-target workspace Clippy, 2,494 library tests, 26 compile cases, 17 language contracts, 24 engine contracts, 1,791 replay captures with wrong-answer controls and 45 individually selected engine operations passed. Claude Opus passed the cumulative code review after the policy and recorder tests were strengthened.
- Remote checks are separate. At 11:41 UTC on December 13 the previous 70 linked heads had 33 passes, 36 failures and one pending check on #804. The [#803 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49099447602) reported Django query timing regressions including cache reads and corpus entry observation. CI for this change is pending publication. Keep the thresholds unchanged and investigate separately.

### Query validation at the CLI and SDK roots

The change at `c42255fc5` builds on #803. The run and validate roots choose condition attribution, observation input admission and linked validation. They give the validator the same catalog selections as the checker. Both test and replay roots follow the same contract. The checker still reports an invalid parameter type at the declaration span.

- Existing checker replays retain their measurements. Three independently selectable operations exercise `Conditions::located`, `ObservationInputs::validate_local_input` and `Validation::validate` directly on four corpora. They check source identity and span, the typed duplicate-column refusal and message, and admission with an empty parameter list. Linked validation rejects nonzero archived counts until the fixture can verify names and types. These archived cases do not establish full workload parity.
- Local verification passed formatting, strict workspace Clippy, 2,491 library tests, 26 compile cases, 17 language contracts, two RyoQL scenarios, the RyoQL contract, two validation point tests and 1,791 replay captures with wrong-answer controls. The RyoQL runner verified 161 captures, 19 separately selected workflow operations and 22 component operations. A concurrent run failed the 400-rule planning growth check. It passed in isolation and on the final workspace run with unchanged thresholds.
- Claude Opus passed the cumulative code review. The workspace Tastemaker scan moved from 4,602 findings on #803 to 4,583 here. The SDK cleared three and RyoQL cleared sixteen. No new finding appeared. The full gate remains red.
- Remote checks are separate. The December 13 scan at 11:10 UTC found 33 passing, 34 failing and two running across the previous 69 linked heads. The [#800 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49095381202) failed the Ryo architecture check. This revision awaits its own remote run. Continue the workspace migration before profiling.

### Typed worker composition

The CLI and SDK choose the worker instruments, table and tree factories and project population builder. The worker carries the selected types through the language reader, scan and handover. This requires changing the contracts and their callers together. The concrete project population return type remains a constraint on substituting implementations.

| Check | Evidence on this branch |
|---|---|
| Workspace architecture | At `a1b5d11cc`, the full scan had 5,587 findings with no additions against `09ba51231`. That clears 22 from the earlier 5,609. The zero-finding gate is closed. |
| Worker recovery | Opus identified lost symbol storage on unwind. A new test failed before the change and passed after it. The guard restores the tree and clears reusable symbols, retaining the oversized-file discard policy. The engine-only check reported the same 658 findings before and after. The oversized unwind case lacks a separate test. |
| Benchmark scope | Opus caught a change that excluded worker scans from the timed pass. Both replay and Divan now time population, fresh scans, handover receipt and evaluation in production order. Divan retains its coordinator across iterations as on the PR parent. Each evaluation creates its own store and receives fresh handovers. Moving scans back to setup failed 392 checks on the four restored fixtures. |
| Local verification | On `d15d8afa6`, strict all-target Clippy, formatting and 2,469 library tests passed. All 1,769 replays passed with wrong-answer controls and all 1,549 baseline comparisons against #786 remained available. Five instrumentation contract tests passed. The end-to-end runner compiled. EditorConfig and Taplo passed. |
| Remote evidence | The original #787 and #788 heads failed root CI because the shared replay tool imported Ryo symbols in a test. Keep the recorder isolation test in the shared tool and exercise the real dictionary in the symbols contract. The fixed root scan had zero findings, all six symbols contracts passed and the existing TypeScript audit verified 1,079 checks including the production fill and its nested symbol calls. Require fresh CI on both heads. |

### Local record names in the collaborator rule

The language migration introduced collaborator traits named `Fields`. Three existing operator parameters also use that name for a local data record. The new rule checks the enclosing Rust module before attributing a collaborator. It removed exactly those three findings on the migration snapshot. The initial full scan on the worker parent remained at 5,587.

Opus identified that a conditional derive does not remove the record. Three controls reproduced the false positive before the fix and now pass. The rule also checks shadowing in traits and implementations, qualified references and conditional declarations. It stays conservative for aliases, imports, block-local functions and enums. All 43 rule scenarios and 50 shared spec scenarios pass locally. Root validation covered 287 versions and Ryo validation covered 344. Keep the full migration scan and PR checks separate.

### Common language roots

Both direct linking and registration must use the same walk and project builders. The language spec discovers each provider directory. Ten initial root violations in CSS, JSON, Markdown, Python and TOML are resolved. All nine providers pass the focused check.

| Evidence | Result |
|---|---|
| Published base | #788 at `f941ad0ca` |
| Local full check at `d51a24d42` | 5,587 remaining, no additions relative to the base. Repository root clean. |
| Local verification | 345 rule and spec versions, 171 adapter tests, 277 checked replays and wrong-answer controls. Formatting and strict Clippy passed. Three generated contract cases exercised the real interface with partial provider scaffolding. |
| Review | Claude Opus reviewed the implementation before the parent test correction. The generated contract inherits its instrument type through Fillers. A complete generated provider build remains unverified. |
| Remote | Verify each head separately. Earlier runs on superseded parent commits do not establish success. |

### Python syntax projection

The Python walk root selects the projection once. Module syntax and embedded annotations use that projection. A replacement test checks both routes. The project builder continues to supply the separate project use case.

| Evidence | Result |
|---|---|
| Published base | [#789](https://github.com/idiomatic-sh/idiomatic/pull/789) at `1b19e85be` |
| Local full check at `96f3f1bc0` | 5,587 to 5,441, including Python 1,260 to 1,114. Removed 140 out-of-root component selections and six other dependency findings. No additions. |
| Local verification | 105 unit tests, seven integration tests, one doctest, strict all-target Clippy, formatting and 192 replay checks with wrong-answer controls passed. |
| Review | Claude Opus passed this implementation. The measurement label retains its historical name for replay compatibility. Clones of the configured instrument must share their recording sink. |
| Remote | Verify this head separately from #789 and from the integration branch. |

### Rust project and walk composition

The Rust provider at `0afb5a03d` selects Cargo discovery, target, path and note services at the provider root. A combined request shares the package index and manifest numbering. Listing-only and mixed requests have independent tests, including a substitute listing with different IDs.

| Evidence | Result |
|---|---|
| Full local Tastemaker against #790 | 5,441 to 5,211 workspace findings and 571 to 341 in Rust. The comparison removed 230 with zero additions. |
| Removed by rule | 173 component construction, 20 collaborator parameters, 20 operation dependency parameters, 9 role construction and 8 kit constructors. |
| Local verification | Formatting, strict all-target Rust Clippy, 101 unit tests, eight measurement tests, conformance, numbered and route tests, six compiled contracts and 83 component replays passed. |
| Opus review | Revision requested. Fixed duplicate listing, numbering scope and mixed-request tests. Remaining work includes shared borrowed file, shape, table and expansion services, the split between library and alias naming, and more project port substitution tests. |
| Remote | #787 through #790 failed architecture checks. #788 through #790 also failed timing. This issue needs its own remote result. |

### Python schedule and frame traversal

At `b06bff66c`, Python selects the schedule, frame traversal and reaching-definition builders in its composition root. The walkers and builders share the file-owned flow data. Tests exercise a substitute schedule, a broken schedule and six ordered recorder events on both successful and incomplete paths.

| Evidence | Result |
|---|---|
| Full local TM against #791 | 5,211 to 5,087 overall with 124 removals and zero additions. The first scan found three new collaborator findings for `Index`. Using the actual shared `FlowModel` removed them. |
| Rust checks for the Python adapter | Formatting, strict all-target Clippy, 105 unit tests, seven integration tests and the doctest passed. |
| Opus | Revision requested. The early-exit recorder check and ordering documentation are in place. The generated fill API still constrains the model builder. Independent index lookup and additional phase and lexical substitutions remain open. |
| Remote | Run the PR workflow against #791 and record its result separately. |

### Python lexical and resolution passes

The provider composes lexical, declaration, definition and resolution builders. Tests replace import interning, scope selection and name resolution independently. The lookup used during nonlocal routing remains a separate implementation.

| Evidence | Result |
|---|---|
| Full TM against #792 | 5,087 to 5,003, with 84 removed and zero added. The tested `dcd46014f` and stacked `902e783f7` differ only in the parent’s plan update. |
| Local verification | Formatting, strict Python Clippy, 105 unit tests, integration tests, doctest and all 2,640 replay checks passed. |
| Opus review | Revision requested. The production caller constructs each alias origin from the same node. Invalid inputs from an alternate caller still rely on a debug assertion. Direct substitution of the lexical visitor and separate nonlocal routing need further checks. Retain the definition rule interface to satisfy the shared service shape rule. |
| Remote | Track this PR against #792 in addition to the local checks. |

## Evidence and next actions

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | #753 closed the last four declarations. #759 verified 1,766 captures locally. Production propagation and heap attribution remain open. | Prove that the root receives worker observations. Retain the same answers with profiling off. |
| Shared behavior tests | #240 covers 143 provider relation items. The compiled gates verified 51 adapters across 37 outbound ports and 78 collection members. The latter include 34 operators, 14 scalar functions, three Rust link readers, four CLI renderers and 23 manifest readers. | Keep the denominators separate. Complete the remaining family audit below and exercise omitted tests and wrong answers independently. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. #354 tests Python note framing, truncation and trailing data on the real adapter. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Dependency inversion (DIP) and injection (DI) | All 344 Ryo TM definition versions validated locally. #777 added `constructor-uses-inputs` and #778 added `role-construction-at-root`, raising Ryo from 342 to 344 and root from 285 to 287. The [updated scan](SERVICE-MIGRATION.md) reported 5,625 findings in 680 files on the frozen source, retaining all 5,158 prior findings. | Fix each crate against its recorded findings. Verify propagation with a distinctive recorder before claiming whole-program measurements. |
| Validation language resolution | Ryo source `b81b03e7c` removes one missing service and five exposed helpers. Full TM moved from 5,623 on #778 to 5,617 with no additions. Two earlier renderer fixes explain the difference from the frozen scan. CLI and SDK tests check declaration measurements on all four validation and refusal paths. The three affected suites, strict Clippy, 17 selected replays and 295 validation audit checks passed locally. | At `5fe38df9a` a local mutation replacing `self.language.declarations(request.named)` with `request.named` failed `validator_accepts_interchangeable_declaration_sources`. Restoring it passed. Verify the PR head remotely. [#778 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49054435280) was pending at the local check. |
| Stack continuity | [Stack 781](https://github.com/idiomatic-sh/idiomatic/stack/781) was consolidated through #779 at `85299cf7a`. All 609 original branch heads matched the saved inventory. The 48 retained PRs form one chain and 561 superseded PRs were closed without merging. The three drafts remain separate. | Keep each new issue and its review fixes together. Use remote checkpoints between PRs. |
| Query dependencies | The CLI chooses the cell reader and report writer. The SDK chooses the BLAKE3 cache factory, which constructs the pack key service. All eight CLI replays passed locally, including separate streamed and buffered row checks. Opus identified missing streamed coverage. The projection and population changes are tracked separately. | Verify remote CI separately. Keep moving service construction to the roots. The streamed row clock covers encoding and flushing. The buffered row clock covers encoding, with delivery measured by the command. |
| Query edge | [#782](https://github.com/idiomatic-sh/idiomatic/pull/782) follows #779. Opus passed `d427551e7`. The isolated local run passed strict workspace Clippy, 816 library tests and 483 replays across six packages. The [first CI run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49060444163) failed root formatting. Opus passed the CLI fixture correction at `7498bfb47` and its eight replays passed again. | Check the new head remotely. Track the original CI failures separately. |
| Byte-exact fixtures | The three Taplo corrections preserve the parsed TOML. 23 language fixtures now use the existing byte-exact capture convention. No contents, SHA-256 values or editor settings changed. Compared the complete output contract maps against #782. All 1,768 match. Local EditorConfig, Taplo and Rust formatting passed. | Keep physical capture names separate from language-visible input paths. Check remote CI against #782. |
| Worker checkpoint | [8b331ae28](https://github.com/idiomatic-sh/idiomatic/commit/8b331ae28) passed strict workspace Clippy and 1,768 local replay cases with wrong-answer controls. The worker checkpoint has the scratch-shrink case and predates the separate CLI streamed case. The missing-tree regression reproduced loss of the worker symbol buffer. The fix retains the buffer on that path. | Prove reuse on a second claimed scan after a reader abort. Resolve TM findings on the population factory and independently test scope of collaborator accessors before publishing. No whole-program heap attribution claim yet. |
| Collaborator parameters | The updated rule checks worker access through aliases, fields, reexports, callbacks and qualified associated types. On #784 sources the local scan at `1be0b98b3` matched both `0a0c2cb93` and `e5d7862d7` with 5,609 findings, including 255 collaborator parameters. The expanded scope made composition and factory accessors visible without changing any current finding. Worker checkpoint counts below refer to different sources. All 344 Ryo and 287 repository definitions validated. | Resolve existing findings in consumers. Keep local, integrated and remote verdicts separate. |
| Worker follow-up | At `8b331ae28` all 2,468 library tests passed across 26 packages. The full scan reported 5,595 findings, with 15 resolved and eight added against `476b94254`. Six additions concern the population interface and two flag the new test retaining the worker tree. | Recheck the revised factory and the test that now discards the tree. [#784](https://github.com/idiomatic-sh/idiomatic/pull/784) is running [remote CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49061129317). |
| Literal capture identity | Locally reproduced all 11 lost comparisons from #784. Explicit literal paths recovered 1,549 of 1,549 matches against `7498bfb47`. All 23 renamed files were byte-identical. The CI suite passed 585 tests and seven subtests. | Confirm the remote timing and replay checks. The previous CI result remains a failure. |
| Remote CI on parent branches | [#784](https://github.com/idiomatic-sh/idiomatic/actions/runs/49061129317) passed root, Asymptote and Tastemaker. Ryo failed with 11 lost timing comparisons after fixture renames. The [#782 head dispatch](https://github.com/idiomatic-sh/idiomatic/actions/runs/49061567693) failed root formatting and Ryo checks, including timing. | Restore comparison identity, verify byte equality and keep thresholds unchanged. |
| Historical CI | At 03:01 UTC on December 13 the 48 retained PRs had 30 passes, 12 running, three queued reruns and three failures. #234 reported 633 new TM violations. #278 and #319 reported formatting failures. All three also failed root CI tests. | Diagnose the affected revisions independently. A pass on the latest branch does not clear earlier failures. |
| Remote CI and review | [#373](https://github.com/idiomatic-sh/idiomatic/pull/373) brings the stack through main #181. Asymptote 0.2.3 runs the combined PR group with GitHub annotations and JUnit. Root CI tests, workflow audit and root TM passed locally. A deliberate lint and JUnit failure produced both errors. | Verify each PR head remotely, record the failure and its fixing PR, and close Claude review findings. Check that allocation, timing, replay and compiled contracts remain selected. |
| Benchmark correctness | Use the matrix below for local verification. The four saved replay corpora cover a different workload. | Reduce each mismatch to a regression at the owning layer. Require matching inputs, finding identities and spans. Keep corpus selection and native comparisons in benchmark tooling. |
| Performance | On hold for measurement verification. Historical timings used different workloads and machine loads. | Compare turnaround and application performance separately. Require exact native answers before claiming parity. |

## Local benchmark and replay matrix

Run `python3 tools/perf/e2e-gate/e2e-gate.py --full --build` from the root for each proposed win. Record the revision, worker counts, answers, wall time, CPU and peak RSS. Run the fast and incremental gates separately. The #373 run completed under load. All seven targets returned the same answers at one and ten workers. Four reference comparisons failed. Worker agreement cannot establish correctness. A quiet baseline and fresh fast and incremental checks are still due.

| Workload | Local full runs | Fast case | Evidence and outstanding checks |
|---|---|---|---|
| Python · Ruff 418 | Django, Dagster | FastAPI | Django missed 178 and added 100 ERA001 findings. Dagster missed 183 ERA001 findings and added 98 ERA001, one F821 and one RUF100. Its warm peak was 105.4 MB against 100. FastAPI previously matched 3,726. The two-extra allowance on Dagster cannot establish parity. |
| TypeScript · Oxlint 96 | VS Code, TypeScript | Vite | VS Code missed 55 and added 97. Start with unused variables and unused expressions. TypeScript missed one and added three. Compare exact spans. |
| Rust · Clippy 70 | Ruff, Polars | ripgrep | Ruff returned 227 rows and Polars 19. Both still lack a comparable native oracle. Polars cold ten-worker time was 2.235 s against 1.95 s. |
| Tastemaker on Ryo · 366 | Saved nine-language Ryo workspace | Same workspace | Matched 121 of 121. Warm ten-worker time was 0.278 s with 90.4 MB peak RSS. Targets remain below 0.25 s and 50 MB. Include the one-file edit. |

The [shared replay catalog](../runners/replay/corpora.toml) contains Django, Dagster, VS Code and Ruff. Grouping the tracked `projects/ryo/crates/**/<corpus>/case.toml` files by parent fixture directory gives 13 families with all four. The two Python captures originate from 413-rule runs. Regenerate and verify the affected captures for 418 before claiming the same coverage. Preserve the provenance of historical data. Provider fixtures and the local full gate have separate inventories.

## Replay ownership

| Area | #373 gaps | #588 gaps | #612 gaps | #622 gaps | #640 gaps | #661 gaps | #675 gaps | #683 gaps | #693 gaps | #715 gaps | #737 gaps | #748 gaps | #753 gaps | Next verification |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Operators | 7 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | Keep cache hit and rebuild paths distinguishable. |
| Language providers | 188 | 121 | 114 | 110 | 100 | 81 | 66 | 61 | 44 | 21 | 6 | 1 | 0 | Recheck provider clocks on real workers. |
| Engine and query | 15 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | Retain early decision checks where later guards mask errors. |
| Other kernel crates, language interface, workflows, SDK and CLI | 158 | 31 | 17 | 16 | 15 | 14 | 14 | 14 | 14 | 14 | 8 | 3 | 0 | Check propagation through tree and symbol storage. |
| Total | 368 | 152 | 131 | 126 | 115 | 95 | 80 | 75 | 58 | 35 | 14 | 4 | 0 | Source inventory at the published revision. |

## Current priorities

### 1. Apply shared Tastemaker rules

**Dependency inversion first.** Every component exposes its behavior through a contract. Consumers depend on that contract. With dependency injection, the CLI or SDK composition root configures and supplies the implementation. A bound factory may create worker-local state. Swapping a backend should change only the assembly code. Apply this to new dependencies without registering their names. Instrumentation is one required capability.

Before refactoring, test an unfamiliar dependency through the full path. Check trait and implementation signatures, constructor use, concrete fields and defaults, and selection outside the root. Keep request data and private calculations valid. Record static findings separately from compiled substitution and live wiring evidence.

[Frozen findings by rule and crate](SERVICE-MIGRATION.md) compare the same source with the #761 checks and the expanded Ryo specs at `1800c2e89`. The #778 scan at `fd4f56a79` added 467 findings on those same sources. Use the updated inventory to drive migration. Each finding can be reproduced before making a source change.

Use the [workspace placements](../../../projects/ryo/tastemaker.toml) and [interface ownership skill](../../../.agents/skills/interface-ownership/SKILL.md). The six crate families import one shared spec. This catches services under domain concepts, adapters, application services and nested readers, including paths with a provider-specific parent. There is no per-service registry.

| Placement | Enforced behavior | Evidence |
|---|---|---|
| Ryo `injected-components` in all six crate specs | Require a concrete service with production trait behavior and an instrumented constructor. Reject exposed free functions, inherent operations and hardwired collaborators. | The four original controls and #777’s `constructor-uses-inputs` each caught a defect in all 461 isolated service fixtures. |
| Ryo `workspace` | Match use cases, adapters and executable collection items to their role. Reject public operation bypasses. Preserve data-only declarations. | The negative control caught exactly 299 broken implementations. All 109 declarations stayed clear. |
| Shared `idiomatic-rust` | Check dependency parameters and configured concrete defaults. Include provider code and nested adapter directories. | Positive and negative scenarios include ordinary data defaults, injected factories, aliases and trait signatures. |
| CLI, SDK and language registration | CLI and SDK choose the kit. Registration receives it. Workflow use cases consume the assembled ports. Nested factories must preserve the selection. | Static checks cover construction sites and signatures. Compiled contracts and a live recorder test must still prove runtime behavior. |

### 2. Clear the workspace

The #761 baseline covers 24 crates. Run `tm --root projects/ryo check` for all placements after each batch. Fix the 64 ignored port parameters, nine default fallbacks and all new findings. Keep existing checks enabled. Require local and remote verification and Opus review for each stacked PR.

| Ryo spec | Crates | Service files | Other executable placements |
|---|---:|---:|---|
| `domain-crate` | 8 | 148 | 54 items |
| `domain-adapter-crate` | 3 | 86 | None |
| `workflow-crate` | 2 | 22 | 17 adapters and 3 use cases |
| `language-crate` | 9 | 205 | 169 items, 34 adapters and 18 use cases |
| `cli-crate` | 1 | 0 | 4 renderer adapters and 2 commands |
| `sdk-crate` | 1 | 0 | 4 entries |

The 766 placements include 461 services, 223 executable items, 55 adapters, 21 use cases, two commands and four SDK entries. The 413 domain files are a subset of the 461. The remaining 48 are application, inbound and outbound services. Track 82 relation declarations and 27 refinements separately. The executable items comprise 143 provider relations, 34 operators, 23 manifest readers, 14 functions, six vocabularies and three Rust link readers.

### 3. Verify production wiring and measurements

- [x] #761 passes the selected kit to the worker pool, discard cache and persistent cache. Breaking any one of the three bindings failed a local runner regression.
- [ ] Integrate the local tree and dictionary factories into every worker and composition root. Verify registrations, typed and erased readers, cross-file operations and generated items. Require a live recorder test that fails on disconnect. A matching type alone cannot prove recorder identity.
- [ ] Verify the full replay audit on the assembled revision. Keep the saved 413-rule inputs distinct from full 418-rule verification. Check reference provenance independently of one rejected mutation.
- [ ] Reconcile nested and concurrent self time, inclusive time, allocation ownership, cross-thread frees, retained memory and peak RSS. Report unassigned work and observer overhead. Compare answers with profiling off for cold, warm and one-file runs.

### 4. Measure Agy’s three changes

After measurement verification and review, establish quiet one- and ten-worker baselines. Update #194, #195 and #196 in order on top of the stack. Isolate the hypotheses below. Compare against the immediately preceding revision and rerun the full matrix. Track time to verified feedback separately from application performance. Resume the broader behavior suites after the trial. Keep the existing CI gates active throughout.

## Latest verification

| Published changes | Local evidence | Remaining limit |
|---|---|---|
| #562 checks borrowed instruments in three crate specs. #563–568 and #570–577 cover parsing, attribution, rule admission, typing and language registration. | At `657cac046`, the three affected packages passed strict all-target Clippy. The runner verified 66 individually selected component operations and 28 workflows. #564 adds owner tests distinguishing an omitted filter from an incomplete or malformed `where` clause. | Borrowing still relies on the composition root choosing the correct instruments. The check recognizes the bound on the same implementation. |
| #579–588 add seven Python, six RyoQL and two Go replay placements. | At `9d7e49887`, formatting, strict all-target Clippy and 269 tests passed across those three packages. The runner verified 191 individually selected component operations and 19 workflows. | Counts overlap earlier runs. Repeat the workspace run before treating local coverage as verified end to end. |
| #590–595 cover written programs, typed arguments, source identities and JSON and TOML resets. | The candidate at `77519c62a` passed 153 tests, 50 component selectors and 19 workflows. The final TOML revision passed 21 tests and 18 selectors. Omitting any one of five clears failed both the owner test and the replay. Both JSON buffer omissions also failed. | A reset with populated data covers retained state. Empty input alone cannot expose it. |
| #596–604 cover RyoQL tokens and argument order, Rust module trees and notes, parser diagnostics, cold shape indexing and UTF-8 prefixes. #602 moved three test helpers. | The 11-package candidate at `d177ef500` passed 778 tests, strict Clippy, 422 selectors and 23 workflows. After review the affected RyoQL suite passed 118 tests, 18 selectors and 19 workflows. | These package runs overlap. Keep test-only moves separate from new production coverage. |
| #605–609 cover partial reports, Python namespaces, manifest readers and package ancestry. | At `95660e3c4` the two packages passed 266 tests, strict Clippy, 153 selectors and six workflows. Changing a partial report from file to project scope failed the owner test and the replay with the dispatch count unchanged. | Correct attribution alone cannot prove the answer. |
| #610–614 check operator and scalar contracts against the production members and the PR base. | At `0e34357da`, 655 library tests, 14 integration tests and 48 compiled contracts passed. At `c8539589b`, all 48 contracts and 484 repository CI tests with seven subtests passed locally. | The base check detects removed or narrowed assignments for surviving paths. See #650 for subsequent protection on Git-detected moves. |
| #616–617 cover loop-carried Python mutations and attribute rendering. #619–621 add TypeScript binding indexing, language registration and three Go writer batches. | At `69045c96f` the Python, TypeScript and language packages passed strict Clippy, 406 tests, 234 component selectors and four workflows. At `e62507bbc` the Go package passed 49 tests and 46 selectors. The published Rust sources match those candidates. All 15 Go controls failed as expected, including changed answers with updated digests. | The full scan at #622 confirmed five fewer replay gaps from these changes. Repeat the workspace replay run after integration. |
| #618 fixes nine false positives from a provider trait and a data struct in different packages sharing the name `Bindings`. | The original rule flagged two local data imports in a new two-package fixture. The revised rule accepts both while retaining the six required failures. At `f71c86b5a` the full scan showed no new finding fingerprints relative to #612. | The scope proof covers explicit crate paths and sibling modules. Unresolved paths still receive the conservative check. |
| #622 checks all three Rust project link readers. | Formatting, strict Clippy, 110 Rust package tests and 51 compiled collection checks passed locally. The shared expectations cover shifted file identities, targets, packages and missing child modules. Three wrong implementations passed the Rust test and failed the typed receipt gate. | Continue the family audit. Outbound adapter checks have a separate denominator. |
| #624 and #639 change the Rust `Fillers` contract for named relations and project notes. All nine providers declare their capabilities. | Missing choices fail compilation. Two unsupported requests return two refusals without writes. The notes regression preserves preceding output and verifies one source append. | External walks must adopt both signatures. The broader walk and project behavior audit stays open. |
| #625 and #640 extend typed collection checks to adapters. All four CLI renderers exercise direct and factory routes. | The revised checker passed 492 CI tests and seven subtests. It verified 55 compiled collection members. Wrong owners, lost tests and swapped formats fail. | The spec chooses function or method form. Audit other families separately. |
| #635 names the private TypeScript reader `CallArgumentReader`. | The previous name matched unrelated Ruff AST data and triggered two Python findings. The final scan has neither. | The rule can still confuse unrelated external types with matching names. Preserve checks for unresolved paths. |
| #627, #636 and #637 prevent invented key representatives, partial class tables and continued staging after refusal. | Capacity failure first produced an unstored position. Whole and keyed Python reads now report incomplete answers, emit no cells and recover after reset. Six mutations to staging, preflight and clocks failed. | `Keys::intern_key` now returns `InternedKey`. Migrate external callers. Keep testing refusal at both owner and caller. |
| #628 fixes Unicode glob classes. #630 preserves invalid TOML token spelling and marks the value unreadable. | Single-character Unicode classes failed before the fix. Bound cases cover segmented text. TOML tests distinguish an invalid escape from a valid empty string and an integer. | These are focused checks. The native comparison gaps remain open. |
| #626, #629, #631–635 and #638 isolate language writer and classification work. | The local candidate `d736a98ac` passed strict all-target Clippy, 2,655 tests reported by the Rust test harness, 773 component selections and 60 workflows. | The private TypeScript reader was renamed after this run. TypeScript and CLI tests ran separately on the revised code. |
| #643–647 add Go and TypeScript writers and make the worker kit available to method-style fillers. | At `077a1b730`, four packages passed 461 tests, strict Clippy, 209 component selections and four workflows. The scan closed seven gaps. | The worker chooses the kit. Unsupported providers still need an explicit capability decision. |
| #648 requires a project entry source. #649 corrects decimal exactness. | All nine providers declare support or absence. Across four corpora, 16 changed expectations failed. The decimal unit regression failed on `1..2` and passed after the fix. All 220 language library tests passed. | External implementations of `ProjectUseCase` must provide `entry_source`. The caller still uses `project_entries`. Preserve normalized zeros. |
| #650–651 protect contracted moves and manifest readers. | The gate passed 78 compiled checks. A wrong Rust reader, ignored test, missing check, duplicate report, changed scope and wrong exactness each failed. | Git cannot always identify a rewrite as a move. Audit deletions separately. |
| #652–658 isolate Rust batches and line starts. #660–661 check project links and isolate manifest and link decisions. | The Rust suite passed 73 selectors and 678 checks. The integrated run at `3c70b2450` also passed all 73. The provider trials rejected 100 mutations across 20 new selectors. A previously empty link fixture now requires the exact source dependency. | Keep file identities and notes aligned. The Rust provider still has ten missing placements. |
| #659 keeps ordinary and keyed provider timers comparable when a nested point appears. | Before the fix, a wrong interval and an inner-only clock passed. The revised checker passed 497 CI tests and seven subtests. The recorder passed all 42 library tests. Against #642 the static comparison retained 1,403 workloads and all 4,356 timing scopes in 24 packages. | Matching scopes establish comparability. No new speed measurement is claimed. |
| #663 isolates each baseline verifier. Two checkouts loaded in one process previously reused the first checkout’s helpers. | The regression failed before the fix. All 32 timing tests, 498 CI tests and seven subtests passed. A consecutive audit loaded the correct verifier for each revision. | The fix applies to local comparison runs. Historical timing failures still need investigation. |
| #664–665 separate Go build constraints and TypeScript directives, resolutions and expression shapes. #666, #668 and #669 cover Markdown anchors, section boundaries and inline runs. | The provider checks exercised 56 Go, 87 TypeScript and 22 Markdown selections. Wrong clock and output controls failed. Tastemaker caught a bare tuple before publication. #666 uses a typed span. | Keep the remaining provider owners separate from these checks. |
| #667, #670 and #672–675 add Python argument, import, identifier, numeric, key table, expression and project link checks. | Python passed 162 selections and 2,020 checks. The series rejected 45 mutations. Link demand also has a unit check for the actual number of link executions. | Python has 28 more placements to cover. |
| #675 at `aa86c2d3f` has 16 new operations on 15 additional placements. | All 1,441 prior workloads and 4,464 common scopes from #661 still match. The #642 comparison retained 1,403 workloads. | These numbers establish comparability only. |
| #677–683 add Go coordinates, assignments, TypeScript patterns, numeric and diagnostic projections, and both manifest decisions. | The integrated Go and TypeScript package trees match the locally tested copies. Go passed 545 checks and TypeScript passed 846. Wrong answers and wrong clocks failed. The #661 comparison retained all 1,441 prior workloads. | Nine new operations cover five more placements. The last complete workspace execution at that checkpoint was #675. |
| #685–690 cover TOML traversal and reset, CSS row emission and TypeScript line indexing. | The populated reset test caught retention of all 13 slots. The CSS scopes include row emission. The TypeScript test checked 13 exact coordinates. | #687 moved one existing test-only CSS helper into fixtures. No production exclusion was added. |
| #691–692 isolate Python parser configuration and interpolation. | Opus caught an insensitive parser fixture. The revised replay verifies a Python 3.7 diagnostic at 1:1–1:5. Selecting 3.13 kept the clock and count valid but failed the answer. | Keep the same-source test that requires 3.13 to accept the type alias. |
| #693 lends the worker to all nine grammar providers. | A second dispatch broke 114 existing selections. A focused unit test reproduced it. Recording an ordinary span fixed the test and all 114 selections. All nine providers rejected wrong orders with fresh digests, wrong owners, clocks and counts. All 1,441 prior #661 workloads still match. | Implementors of `Fillers::vocabulary` now accept the worker. The linked walk API is unchanged. |
| #694 normalizes 16 empty counter tables across the four store fixtures. | The repository Taplo check failed before and passed after. The parsed manifests are identical and only the empty table spellings changed. | Verify GitHub results separately from the local fix. |
| #696–701 isolate Rust manifest selection and Go syntax decisions. | The Go constructor comparison now rejects a declaration changed into a literal. A child-only comparison had accepted it. | The literal stream includes iteration, decoding and the row sink. Its duration cannot isolate unquoting. |
| #702–711 replay TypeScript fields, operators and invocation roles plus Python syntax, binding and format rows. | Swapping field names, reversing callee and argument or changing a valid formatting code failed the expected answers. The combined run at #715 retained the earlier operations. | A streamed scan includes its consumer. Compare equivalent sinks and inputs. |
| #712–715 cover Rust lazy indexing, platform demand and Python manifest relationships. | The Rust owner test checks one index build across two lookups. A struct and an inherent implementation require zero. The manifest change passed 223 language unit tests, UI cases, 17 contract tests and the compiled gates for 78 collection members and 51 outbound adapters. | The manifest reader API changed. A provider must carry the worker through any future typed and registered routes. |
| #717–724 cover Python package membership, formatting and builtin versions, Rust manifest decisions and shared target normalization. | Tastemaker caught two import cycles during development. Borrowing workspace entries and using a typed label sink removed both. | Check module dependencies on the combined branch after each batch. |
| #725–729 add optional leaf measurement, Python fields and frame transitions, worker-bound file selection and Rust note assignment. | The file check distinguishes Cargo.toml from NotCargo.toml. The Rust owner checks one index build and the exact number of assignments. Replacing deletion with assignment fails Python replay. | All nine file providers take the worker. External callers must migrate to the new constructor. |
| #730–737 cover Rust declaration and token decisions, TypeScript flow and Python parser paths. | On `d5a635ed7`, workspace Clippy with warnings denied, formatting, the language, Python and TypeScript tests and the full local replay sweep passed. The workspace scan dropped from 109 findings to 87 with no new fingerprints. | Local checks leave remote timing, allocation and native parity open. |
| #739–746 select linked vocabulary and manifest work, Python lexical and parser decisions, grammar registration, retained tables and visibility spelling. | The #746 architecture scan found 79 findings, down from 87 at #737. A separate development candidate at `584078083` passed 908 component selections and 60 workflows. | That candidate introduced architecture findings in three later Python changes. It was held for correction. |
| #747–748 exercise equivalent integer and float keys and a branch join. | The join now combines a return and fallthrough so neither branch alone produces the expected result. Returning just the left branch failed the row check. | Verify each new selector and its negative control together at the batch head. |
| #750–753 finish binary64, Python node classification, keyed dispatch and parse memory. | At #753 all 911 component selectors passed individually. The 1,547 component captures and 219 workflow captures exercise 971 operations. | A selector can run successfully even if the live application drops the kit. |
| #754–757 route mixed harnesses into the audit, separate parser refusal from checker rows and challenge the decoded reference. | All 1,766 captures passed twice locally. Every prior component workload retained comparable timing scopes. | A changed artifact digest or failed decoder cannot count as a rejected answer. |
| #758–759 reject unstable references and unchanged controls and enable the audit in the local and PR groups. | At `915f478dd` all 1,766 challenges passed across 24 packages. Strict workspace Clippy, formatting, replay and RyoQL tests, 355 Python checks and seven subtests passed locally. | Remote verdicts pending. The challenge checks at least one wrong value per capture. |
| #760 records the replay checkpoint. #761 preserves the root recorder at the scheduler and caches. | At `95f05bd6a`, five runner tests and 16 SDK unit tests passed. Strict Clippy passed for both packages. All 73 existing TM fingerprints were unchanged. | Further propagation through the engine and providers remains local work. |
| #762–#763 document service ownership and the first 24-crate inventory. #764–#768 add the concrete default, service, constructor, parameter and construction-site checks. | The expanded checks at `1800c2e89` use the unchanged #761 Rust tree. Discovery controls matched the expected paths. | [Pre-migration findings](SERVICE-MIGRATION.md) are local scan results. No refactor or speedup is credited. |
| #769 matches executable owners to their role. #770 activates the checks. #771 and #773 align workflows and languages with injected services. #774 places the verifier audit and its test in the root replay runner spec. | The #773 scan and the earlier candidate returned byte-identical findings. The root check went from two unplaced files to zero findings and zero suppressions. All 285 root and 342 Ryo definitions validated. | Opus passed the exact published revisions. Root validation and Ryo lint status are separate. The [inventory](SERVICE-MIGRATION.md) is the starting point for a crate-by-crate migration. |
| #775 records the first inventory. #776 fixes two renderer findings. #777 adds constructor input checks. #778 covers dependency inversion, injection and the composition root. | On unchanged #761 sources `fd4f56a79` added 255 collaborator parameter and 212 concrete role findings. The same checks reported 5,623 on the stack, with only the two #776 renderer findings removed. All 2,305 service and 299 executable-role mutations failed as expected. The 109 passive declarations stayed clear. Root validation passed 287 definitions with zero root findings. | #778 is one issue with multiple commits. The initial skill commit entered remote CI. Recheck the updated head and its Opus review. The workspace remains red. No refactoring or performance claims follow from syntax checks. |
| [Asymptote #578](https://github.com/idiomatic-sh/idiomatic/pull/578) targets main separately. | The original GitHub annotation contained only Cargo progress. The new regression checks both streams, escaping and the combined limit. | Ryo still runs Asymptote 0.2.3. #549 provides the timing summary on stderr there. |

## Store, plan and provider checkpoints

- [x] #419–427 check store creation, packing, materialization, postings, deduplication, translation, shape, answer access, file routing, encoding and matching. Opus caught an ambiguous pack expectation. Substituting the home file for the requested constant failed the row oracle on all four saved corpora even though operation counts still matched. The restored case passed.
- [x] #428–436 check plan stages including semijoin marking, reachability, query packs, lowering, expansion, partitioning, kind checks, scope and split cuts. A query with bound observations returns before the pack and reachability stages. The ordinary path must exercise them.
- [x] After #437 and #438, both affected packages passed strict all-target Clippy, 172 library tests, five contract tests and five isolated allocation tests. The store ran 18 component selectors and one workflow. The planner ran 13 component selectors and six workflows. The configured root CI test command passed 487 tests and seven subtests. TM validated 333 spec versions. These are local results.
- [x] #440–464 added nine declared placements and addressed provider defaults and unused inputs. The integrated revision `c8b7879ff` passed strict all-target Clippy and 703 library tests across 11 packages, 51 compiled adapter checks, 578 independent component selections and 61 workflow selections locally. The added plan checks cover projection keys, node demand and recursive origin.
- [x] #465 moved shared store builders into test support. The suite now fits the 800-line guideline. The changed package passed strict all-target Clippy, 63 library tests, four contract tests, five allocation tests, 18 component selectors and one workflow locally. These checks retain both store growth workloads and the column pool workload in the benchmark target. The workspace replay run above precedes this refactor.
- [x] #467 and #469–485 added 20 declarations and 21 selectors. Tree indexing, publication and property lookup passed their own revision checks. The first symbol insertion includes cold suffix storage setup. Dictionary hits have a separate selector. The partition owner now supplies the classifier without passing instruments down a helper call. The planner checks include the identity of both shared projections and predicates.
- [x] The integrated #485 revision `516f4a5fb` passed 565 library tests and strict all-target Clippy across eight packages, 11 contract tests, the compiled adapter gate, 599 component selections and 61 workflow selections locally. The independent inventory and TM agree on the 258 missing paths.
- [x] #486–489 cover dictionary translation, reusable grouping buffers, row key length and compact dictionary IDs. The local table and store checks passed 93 library tests, 29 contracts, 23 allocation tests, 21 component selectors and four workflows.
- [x] #491–494 cover all four validation placements. The check and judge adapters use the closed CheckPoint and JudgePoint types. The local run passed 23 library tests, an allocation test, a points test, behavior scenarios, two compiled adapter checks, four component selectors and three workflows. Reversing first-declaration precedence failed the merge comparison on every saved corpus. Restoring it passed all 32 checks for that operation.
- [x] #495–510 exercise native relation keys, logical merging and projection widening, lazy JSON, Markdown and TOML work, and Python package merging. The planner keeps injected fields private behind constructors on BaseInputs, LogicalMerge and ScanWidening. The remaining changes address test doubles, typed fill instruments, missing values, invalid ranges and diagnostic locations. Opus requested more precise Rust binding and attribute tests. The revised Rust package passed 101 library tests and strict Clippy.
- [x] At `c660be482` the local batch passed strict all-target Clippy and 967 library tests across 15 packages, 32 table, store and relation contracts, 24 allocation tests in those crates, validation tests, 51 compiled adapter checks, 613 component selections and 60 workflows. The full TM scan and independent source inventory agreed on every missing path.
- [x] #512–515 check table budget and offset representability, including a dense span before taking reusable buffers. They also verify all six vocabulary blocks, catalog lookup and ordered column descriptions.
- [x] #516–529 cover select normalization, multiplicity, axis use, filter translation, pack output, parameter substitution, typed calls, repeated arguments, relation inputs, predicates, join keys, text operations and constant tables. Opus questioned the Ruff call counts. Independently judging the two rules builds 60 and 42 operators. The combined pack shares 37 calls, so the expected totals are 102 and 65. Both paths passed. #525 keeps shared test support independent of benchmark modules.
- [x] #530 and #536 exercise Rust expression shape and Python parsing, tree writes and recovery. #531 proves that both edges reject production imports of the replay runner under a renamed dependency while permitting development use.
- [x] #532–535 select all four SDK entries. Altering the round report, validation result, cache replacement order or file path and recomputing the respective digest failed the named comparison. The original answers passed. The cache clock covers construction. Snapshot checks happen afterward.
- [x] The local integration at `b2ae36452` before the #525 helper correction passed strict all-target Clippy and 562 library tests across seven packages, 51 compiled adapter checks, 643 component selectors and 60 workflows. Only planner test support and imports changed afterward. At the revised tip `924797ded`, the planner passed strict Clippy, 119 library tests, one contract, 41 component selectors and five workflows. The full TM scan agreed with the independent inventory on all 215 missing paths.
- [x] #538–548 reuse the language port in SDK validation and cover typed project rows, six planner operations, Python semantics and annotation batches, and Rust named mentions. At `2841a7e8a` the six packages passed strict all-target Clippy, 719 library tests, 48 contract tests, eight allocation tests, 269 component selectors and 11 workflows. The frozen Python route suite was outside this run. See #557.
- [x] #549 keeps confirmed timing regressions in Asymptote’s GitHub error summary. In a controlled slowdown followed by a noisy Cargo build, both versions exited 2. Only the revised summary identified the component, clock and both sample windows. Seven failing assertions passed after the change. The local CI test command passed 487 tests and seven subtests.
- [x] #550–553 complete all 47 planner placements. The planner passed 121 library tests, its contract, 51 component selectors and five workflows. #554–556 cover four renderers and two commands and preserve panic details. Opus identified a bypass of the pager decision. The styled answer and stream regression failed before the fix and passed afterward. All 63 CLI tests passed. Each selector rejected an altered answer even with a matching digest.
- [x] #546 accidentally added a replay file to the frozen route corpus. #557 adds a focused inventory test that caught the extra path and restores the 83 expected samples. Its rename still violated the TM relation fixture template. #560 separates the diagnostic capture from the catalog relation directories. Preserve all frozen records and verify both the full provider suite and TM before publishing further fixture changes.
- [x] #558 and #559 cover two Python layout operations and seven lazy model stages. All 35 negative controls on the model passes failed as intended. At `333e49706`, strict all-target Clippy for Python, the complete provider suite, 51 compiled adapter checks and the workspace replay run passed. The #560 provider retest included all 120 Python selections, the inventory test and frozen routes. The scan of the move before rustfmt cleared the missing input finding.
- [x] #753 completes the four remaining declarations. #759 exercises the integrated negative controls. Track shared behavior and raw TM findings separately.

## Integration

- [x] #641 isolates catalog allocation checks from process-wide test runner noise. The original intermittently counted an extra block in three of 10,000 runs. The new executable passed 10,000 runs under contention and 6,000 with a scheduling probe. A separate ordinary Rust test runs the same workloads, checks their count and verifies stable slices. One transient byte in either production path failed both Cargo and nextest. The five nextest cases across both test targets passed on `a1d528a23`.

- [x] Track the [linked PR index](https://github.com/idiomatic-sh/idiomatic/pull/374). Each new change gets its own ready PR after Claude Opus review. Do not merge. Keep the three Agy drafts separate until the enforcement checkpoint.
- [x] The integrated candidate `ebbce05c6` passed a workspace all-target check, strict all-target Clippy for 13 affected packages and 1,424 library tests on a pinned CPU. After review, #414 measures the full Oxc flow pass including parsing and CFG construction separately from graph projection. The revised provider passed 61 library tests and strict Clippy.
- [x] Wrong-answer trials failed on forced dispatch rebuilds, lost early refusals, a missing lowering error and forced predicate survival. #416 checks the exact shared-contract receipt with reporting enabled and disabled.
- [ ] At 2026-12-13 01:26 UTC the [stack index](https://github.com/idiomatic-sh/idiomatic/pull/374) through #773 had 603 ready heads. GitHub reported 33 passed, 270 failed, 277 queued, one pending, 19 running and three cancelled. The next head, #774, was separately verified as queued. No Ryo PR was merged.
- [ ] The #748 audit found overlapping failure reports in retained logs including 137 `ci-tests`, 124 `cargo-fmt`, 83 `component-timings`, 47 `test-affected`, 39 `taplo`, 1 `yamllint`. Recheck each remote result.
- [ ] Additional failed heads since the #737 snapshot include #405, #409, #411, #415, #432, #438, #443, #451, #452, #456, #465, #473. Compare timing failures against each parent and track formatting failures independently.
- [ ] Nine earlier heads failed since the #715 snapshot. #416 failed timing and affected tests. #428, #434, #441 and #476 failed timing and Taplo. #431, #435, #445 and #457 failed Taplo.
- [ ] Seven earlier heads failed since the #693 snapshot. #408 and #417 failed timing, #437 and #448 failed Taplo, and #421, #425 and #475 failed both. Check the historical timing changes against their individual parents. Local formatting success cannot change the verdict on an earlier head.
- [ ] The root workflow test at #234 still expected only `test-main` after replay and timing checks joined the group. The local reproduction failed that assertion with 446 tests passing. The same test passed locally at #343. Earlier remote failures remain recorded. Check each failed job for additional causes, including formatting.
- [ ] #343 failed while nextest tried to list CSS conformance tests. The replay parser rejected `--format terse`. Reproduced from the stack. With #417 nextest discovered and ran all nine providers locally. All nine passed, as did the 49 replay library tests. Confirm the remote job.
- [x] Pin the replay and timing commands in the repository workflow tests. At #373 the combined PR plan selects all three component checks and the allocation check. The root CI tests passed locally using JUnit.
- [x] Audited timing exits on #365, #370–372, #389 and #393 against their exact parents. All prior workloads matched. Five also failed nextest discovery, covered locally by #417. At #642 all nine providers passed discovery and 26 selected timing comparisons passed locally on AArch64.
- [ ] Seven earlier heads failed since the #661 snapshot. #386 and #391 failed timing and CSS test discovery. #401 and #410 failed timing. #402 and #412 failed CSS and Rust discovery respectively. The four discovery logs show `--list --format terse` exiting 1 before #417. #423 failed Taplo. Verify fixes on the affected revisions.
- [ ] Five more historical heads failed since the #675 snapshot. #394 failed timing and affected tests. #420, #444 and #454 failed timing and Taplo. #433 failed Taplo. Reproduce any apparent regression against its own parent.
- [ ] Six more earlier heads failed after the #683 snapshot. #406 failed timing and #413 failed affected tests. #426, #427, #430 and #450 failed both timing and Taplo. The local fix in #694 covers the four store paths named in the retained Taplo diagnostics.
- [ ] Investigate the other 47 timing exits on #345–352, #354–355, #357–364, #366–369, #373, #375, #378–379, #382–385, #387–388, #390, #392, #395–400, #403–404, #418–419, #422, #429 and #449. Reconcile each head with its own base.
- [ ] #380 and #407 also report architecture errors including missing component captures. The tool exit counts above omit these annotations. Reconcile the historical findings against current coverage.
- [ ] Recover or reproduce the exact timing failures. The old GitHub logs omitted the measured scope and retained no workflow artifact with that detail. The local subset cannot certify those jobs.
- [ ] Verify each remote verdict and link failures to fixes. A successful local run does not close this task.
- [ ] Reconcile the explicit trait and implementation census with the shared behavior suites. Count uncovered implementations separately from uncovered replay placements.

## Shared behavior tests

Track each family separately. At commit `3c80879f4` the source census found 415 explicit production traits in 24 crates. Of those, 399 declare methods. These numbers count declarations, not missing tests. Include macro-generated implementations in the discovery audit.

- [x] Provider relation collection items have a typed shared test requirement in the provider spec.
- [x] At #355 the first inventory contained 17 workflow and 31 language outbound adapters. #369 raised the language count to 34 and the total to 51. The first scan found nine calls conditional on case selection plus a missing Python notes test. #353 and #354 address these. #355 requires a direct call in a test of the owning port. The initial 48 corresponding tests passed locally as part of 548 library tests. Altering the pinned Python import offset failed the adapter test. Restoring it passed.
- [x] #367 and #368 verify the checker and concrete adapter in the passing test. Guarding away the checker, ignoring the test or substituting the memory cache for discard each failed the gate. #369 brought three Python grammar adapters into the same layout. #370 requires the port, interface and adapter files in the workflow and language specs.
- [ ] Audit method and failure coverage in each port suite. Confirm reference independence by introducing wrong answers.
- [ ] Verify [planning growth](../../../projects/ryo/crates/kernel/operators/src/prepare/service_test/growth/test.rs) under CI load. #415 compares four 100-rule preparations against one 400-rule preparation and retains the strict per-plan 8× bound on wall time. CPU must pass independently. A boundary regression rejects equality. Both versions passed 25 pinned and 25 unpinned local trials each. Those runs did not reproduce the earlier load failures.
- [x] #640 covers all four CLI render adapters through their shared behavior contract, including factory routing, exact output, progress and failed writes.
- [ ] Check the nine walk and nine project implementations against shared language behavior. Verify ordinary and keyed paths separately.
- [x] #610–614 require a passing typed checker for 34 operators and 14 functions. A GroupMax substitution with adjusted answers passed Rust and failed the compiled gate. Ignored and renamed tests failed. After Opus flagged two weak boundary tests, equality-only and reversed comparisons each failed both affected contracts. Removing the scalar assignment failed with all 14 surviving paths.
- [x] #622 covers all three Rust link readers with shared behavior and typed receipts.
- [x] #651 discovers all 23 manifest readers with one provider wildcard. Six Go, eight Python, three Rust and six TypeScript readers passed their typed contracts. #650 follows Git-detected moves of covered items and adapters.
- [ ] Audit other collection families, deleted assignments and rewrites that Git cannot recognize as renames.
- [ ] Check native, CLI and SDK implementations of `Syntax`, `Check`, `Lower` and `Screen` for exact forwarding, errors, order and single dispatch. Exercise paired file and cross-file implementations of `PlanInputs`, `Resources` and `RenderRows`. A source audit across the engine, plan, RyoQL and operators found 24 repeated families and 102 candidate implementations. Resolve generic and macro identities before using these as a denominator.
- [ ] Check table capabilities and store implementations, services and nested concepts, workflow use cases, SDK entries and CLI commands.
- [ ] Check instrumentation, replay and benchmark harnesses. Exercise missing, duplicate, misrouted and incorrect results.
- [ ] For each family, compare the production members discovered by the spec with the members that ran the suite. Record uncovered members and close the gap without a manual enrollment list.

## Performance experiments

For the short trial, start with two separate #194 hypotheses. Check whether avoiding single-use indexes helps a measured lookup path and whether reusing a select plan reduces repeated planning. Profile first and replace a hypothesis if it misses the hotspot. For each trial time a focused replay and a comparable full run separately. Record build time, time to reproduce, time to verify, unchanged answers and the workload measurements below. Compare the instrumented baseline against the same workload before instrumentation where inputs and outputs are equivalent. Report any overhead. Keep provisional results separate from the seven-workload comparison and resume the shared contract rollout after the trial.

1. Record time from hypothesis to verified result on the first experiments. Measure a quiet release baseline at one and ten workers. Record cold wall time, CPU, peak RSS, warm runs and a one-file edit. Compare equivalent work against native tools.
2. Resume #194 for syntax materialization, single-use indexes, select planning and worker memory. Measure each hypothesis separately.
3. Resume #195 for sound screening, then #196 for unnecessary reads and provider fixes. Verify refusal, fallback, incremental and cross-file behavior.
4. Reprofile before wider prefix fusion, tree probes, pipelining, split screening and worker storage sharing. Track the two B2 language changes separately.
5. For each change, reproduce the hotspot, check answers, compare matched local samples and rerun the full workload. Keep a result only with measured benefit and intact correctness. Verify warm ten-worker runs below 0.25 seconds and 50 MB, cold peak below 200 MB, and the native comparisons.

Tooling extras and the ORM SDK and Go comparison remain parked.

### Walk metadata on top of #793

| Evidence | Result |
|---|---|
| Published parent | #793 at `e5178dfe4` had 5,003 full workspace findings. |
| Local verification | `415aeb72f` reads coverage, vocabulary and token spelling from the selected walk. The same scan found 4,977, removing 13 collaborator parameters and 13 operation dependencies with zero additions. |
| Regression checks | All 628 library tests across ten crates, 17 contracts, 26 compiler cases and five Python measurement tests passed. Formatting and strict all-target Clippy passed for the 13 affected packages. Opus passed the revised implementation. |
| Remaining evidence | The Python test verifies recorder nesting. The other eight roots were inspected for worker sharing. Remote checks are pending publication. Generated relation fills and file metadata remain separate work. Profiling stays paused. |

### TypeScript project readers on top of #794

| Evidence | Result |
|---|---|
| Published parent | [#794](https://github.com/idiomatic-sh/idiomatic/pull/794) is on stack 781 at `e23e3741e`. I corrected its title after Commitizen rejected it. [The replacement run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49077247670) was in progress at 06:37 UTC. |
| Local verification | `9f0e622b9` binds project readers, path and catalog policies at provider construction. TypeScript fell from 512 to 460 findings and the full workspace from 4,977 to 4,925. All 52 removals concerned dependency selection or parameter passing. No additions. |
| Checks | Formatting, strict Clippy on TypeScript and CLI, the full TypeScript suite including 63 library tests, four CLI language tests, six collection contracts and 99 replay checks passed. Opus passed the revised candidate. Substitution tests cover the four manifest adapter families and project lookup. CLI tests check that kind enumeration runs within the registered worker's vocabulary measurement. |
| Outstanding | Remote CI for this candidate starts on publication. The separate integration branch contains additional unstacked work. Keep profiling paused until the full architecture scan passes. |

### HTML fragment source locations · 2026-12-13

| Evidence | Result |
|---|---|
| Parent | [#795](https://github.com/idiomatic-sh/idiomatic/pull/795) at `e891b6f91`. |
| Correctness | A CLI source-location query for `<p>sample</p>` failed on an implied element. Native location projection now excludes the exact missing-span sentinel, including count-only queries. Invalid real offsets still fail. |
| Verified locally | `798f58b49` passed 659 operator and 52 CLI unit tests, 48 contracts, 106 component and seven workflow replays, formatting, strict Clippy and Opus review. The production change left the workspace scan at 4,925 findings, including 586 in operators. The tests include a located embedded row. |
| Outstanding | Remote CI starts on publication. Architecture work continues separately. |

### RyoQL document grammar · 2026-12-13

| Evidence | Result |
|---|---|
| Published parent | [#796](https://github.com/idiomatic-sh/idiomatic/pull/796) at `1bfaf1c9c`. |
| Change | CLI and SDK run and validate roots select the document reader and grammar stages. The four root tests observe the selected recorders through eight named points. A dedicated fragment replay compares the output column names, order and types to the captured reference. |
| Verified locally | At `4063ba6df`, the full scan fell from 4,925 to 4,868. RyoQL fell from 159 to 102 with 52 trait-operation findings and five concrete-implementation findings removed, zero new findings. Strict all-target Clippy and formatting passed in the seven affected packages, with 542 library tests, 15 behavior scenarios, contract, allocation and point checks, and 109 replay checks across four packages. Opus passed. |
| Outstanding | Remote CI starts on publication. Timing and architecture failures remain open on earlier PRs. The integration branch includes additional work beyond this PR. |

### Retained scan readers · 2026-12-13

| Evidence | Result |
|---|---|
| Parent | [#797](https://github.com/idiomatic-sh/idiomatic/pull/797) at `916ebac73`. |
| Ownership | The CLI and SDK choose reader factories. The engine retains a reader for each active language on the worker and owns delivery. The opener no longer takes the scan service. Downstream implementations must replace the old worker callback with a typed reader. |
| Local verification | Full TM at `61166d3b6` removed five findings from #797 with no additions, leaving 4,863. The production change passed 2,480 workspace library tests, 62 contracts, 14 workflow scenarios, query and SDK point tests, seven command-line tests, and all three CLI install and packaging checks. The final revision passed formatting, strict workspace Clippy, 52 CLI library tests and Claude Opus review. |
| Lifecycle | A one-worker CLI query returns exactly the two included Rust files and records one open, one dictionary setup and two walks. The engine contract separately verifies the same counts before and after scanning. The existing fresh-reader-per-file replay keeps its captured operation counts and is now explicitly named. All 440 engine, SDK, language and query replay captures passed with wrong-answer controls. |
| Outstanding | Remote checks start on publication. Record remote results separately from the worker integration branch. Architecture cleanup remains a prerequisite to profiling. |

### Selected operator and scalar bindings · 2026-12-13

| Evidence | Result |
|---|---|
| Parent | [#798](https://github.com/idiomatic-sh/idiomatic/pull/798) at `8c7081dbf`. |
| Ownership | The CLI and SDK select the operator catalog and scalar items. Kernel construction borrows the catalog and inherits the comparison binder's selection. The stop policy receives a clone of the same selection. These are closed vocabularies. A replacement can select or delegate registered operations. |
| Contracts | Substitution tests check graph shapes, accepted and rejected recipes, stop decisions, row results, glob alternatives and measurement identity. A regex and a glob using the same symbol retain separate cached results. |
| Local scan | At `8b39a7436`, the full workspace scan cleared 67 service contract findings and two construction findings against the parent. No findings were added. This branch still has 4,794 findings. The broader integration has a separate count. |
| Local verification | Formatting, workspace Clippy with warnings denied, 2,483 workspace library tests, seven operator allocation tests, 17 operator contracts and 23 operator doctests passed. The audit verified 1,773 replay captures and wrong-answer controls. All three CLI smoke tests passed on the same production code at `b8b0d2a87`. |
| Review | Claude Opus reviewed the cumulative change and follow-ups. The final review passed after the binder test proved that glob lists use the selected callback. |
| Outstanding | Check the PR head on GitHub before claiming remote success. Full architecture cleanup still precedes profiling and timing comparisons. |

### Plan expansion and decoding · 2026-12-13

| Evidence | Result |
|---|---|
| Parent | [#799](https://github.com/idiomatic-sh/idiomatic/pull/799) at `8d1c557ba`. |
| Ownership | The CLI and SDK choose the argument reader, row and capture parser, text builder and operator expansion. SDK headings reuse the selected checker and lowering graph. The run and validate roots each own their concrete choices. |
| Contracts | Substitution tests exercise successful and refused decoding with the selected readers. Four decoding replays verify outputs and point counts. Most arguments are fixed, so these cases test contracts and cannot establish workload speed. |
| Local scan | At `88eb4c96c`, Tastemaker cleared 26 service operations, four concrete service findings and 17 construction findings. Zero additions. The published line has 4,747 remaining findings. |
| Local verification | Formatting, strict workspace Clippy, 2,485 workspace library tests, plan tests, operator doctests, engine, SDK and plan contracts, workflow scenarios, point tests and CLI tests passed. The audit verified 1,777 captures and their wrong-answer controls. |
| Review | Claude Opus passed the cumulative code diff after the SDK wiring and fixture fixes. |
| Remote failure | [Run on c31e2b32f](https://github.com/idiomatic-sh/idiomatic/actions/runs/49090570283/job/151005974670) reported 214 timing gate failures and the existing architecture backlog. Local reproduction identified 204 lost plan comparisons. The visible log also shows four CPU and wall time regressions in the TypeScript npm manifest reader. The truncated output leaves six reports unidentified. |
| Fixture correction | At `70e4973cb`, each decoding replay has its own two inputs and expected rows. All four original lowering directories are byte-identical to #799. The gate's capture matching recovered 204 of 204 operation and corpus pairs across 621 timing scopes, up from zero on the first revision. These counts establish comparability only. No timing limit changed. |
| Local recheck | Strict plan Clippy, 124 unit tests, one contract test, 228 captures with wrong-answer controls and Opus review passed. The corrected head needs a fresh remote run. The TypeScript alerts remain open. |

### Provider source readers · 2026-12-13

| Evidence | Result |
|---|---|
| Parent | [#800](https://github.com/idiomatic-sh/idiomatic/pull/800) at `f3c4aa205`. Its [manual Ryo run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49095381202) is separate from the original failed PR timing check. |
| Dependency direction | CSS, Go, HTML, JSON, Markdown, TOML and TypeScript roots choose the primary source reader once. TypeScript also selects the existing unmeasured reader for later flow work. Each provider uses its existing walk and project builders for linking and registration. |
| Tests | Direct substitutions distinguish measured and plain readers. Linked walks check prefix counts and declined paths. The shared reader covers empty, multibyte and invalid input, counts input bytes and borrows the existing valid prefix. |
| Architecture | At `64bf4dcbd`, Tastemaker removed eight construction findings relative to #800 and introduced none. The full scan still has 4,739 findings. |
| Local verification | Formatting, strict all-target workspace Clippy, 2,485 library tests, 26 compile cases, 17 language contracts, the numbered, points and routes checks for all seven providers and 1,777 replay captures with wrong-answer controls passed. Claude Opus passed the cumulative provider diff. |
| Outstanding | Remote CI on this head, the architecture backlog, the previous TypeScript npm timing alerts and six unidentified failure reports from #800 remain open. The integration checkpoint has a separate migration count. No performance claim is made. |

### Query cache formats and frame replay · 2026-12-13

| Scope | Evidence on this branch |
|---|---|
| Composition | The load factory binds the key, frame, payload, wire and nested codecs. The key service receives the selected numbering and the canonical catalog. A different frame, payload or numbering has a different address. The restore policy still relies on a compatible build and format identity. |
| Correctness | A regression test first reproduced identical addresses for different supplies under a catalog with colliding ordinals. The fixed key includes canonical supply identity for nonstandard numbering. The existing v1 key and frame match the historical capture byte for byte. Every admission tag is checked against all 256 byte values. A corrupt frame records a failed read and triggers recompilation. |
| Replay | A cold write and warm read each have an independent operation and checked outputs. The frame timer covers the whole conversion, with snapshot extraction measured separately from payload encoding. |
| Architecture | At `a99fc92cf`, the full Tastemaker scan removed 108 findings relative to #801 and added none. The total fell from 4,739 to 4,631. The architecture gate remains red. |
| Verification | Formatting, strict all-target workspace Clippy, 2,489 library tests, 26 compile cases, 17 language contracts, query tests and 1,779 replay captures with wrong-answer controls passed. Claude Opus passed the revised code and the final outcome assertions. |
| Timing | An earlier concurrent run failed the unchanged planner growth test at 12.58× wall and 6.62× thread CPU against the strict 8× limit. Three isolated reruns passed at 4.01–4.25× wall. The full rerun passed. Scheduling interference is plausible and remains unconfirmed. |
| Outstanding | GitHub results on this head, the remaining architecture findings, the TypeScript timing alerts and the unidentified timing reports on #800 remain separate from these local results. No end-to-end performance claim. |

### Prepared program persistence · 2026-12-13

| Scope | Evidence on this branch |
|---|---|
| Selection | The SDK composition root chooses the prepared graph, prefix and tree pattern readers as well as their instruments. The load adapter uses the supplied program contract for the cache writer and reader. Both public contracts accept replacements. Individual plan internals remain crate-private. |
| Verification | The hit test supplies two alternative implementations that count calls independently of the recorder. It checks one program and plan extraction on a cold miss and one restore of each on a hit. Separate recorders check steps, prefixes and patterns. A malformed reference must record failure in both the inner decoder and its owner. |
| Measurement change | Restoring a plan now enters nested measurements. Operator replays run the restore with the selected kit. Program replay verification uses a separate unmeasured reader. No historical timing record was overwritten. Check comparability before interpreting a timing change. |
| Architecture | At `bf8d7824d`, Tastemaker cleared 29 findings relative to #802 and added none. The remaining 4,602 findings still block profiling. |
| Local evidence | Formatting, strict workspace Clippy, 2,489 library tests, 26 compile cases, 17 contracts, query tests and 1,779 replay captures with wrong-answer controls passed. The first replay audit rejected four undeclared cache-hit measurements. The fixture now requires one successful restore each for programs, the prepared plan, nodes and prefix. Claude Opus passed the cumulative diff and fixture update. |
| Outstanding | Remote checks on this PR and the remaining architecture work are tracked separately from the local results. |
