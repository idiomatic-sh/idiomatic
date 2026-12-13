# Ryo enforcement and performance plan

The stack stays open. Open one ready PR per issue and check it against its parent. Keep its implementation, tests, documentation, evidence and review fixes together as commits on that PR. Use a new PR for a separate issue. Do not merge. The coordinating agent owns this checklist, integration, review findings and remote results. Update the evidence whenever a workstream changes. Keep local results, remote verdicts and remaining scope separate.

## Enforcement checkpoint

### Ownership of tests and profiling

| Area | Evidence | Remaining work |
|---|---|---|
| Published | [Skills](https://github.com/idiomatic-sh/idiomatic/commit/dce5836c55ba41d3a8ef979336a56544f6c9751f) and [updated assets](https://github.com/idiomatic-sh/idiomatic/tree/a8c4d8324601ac2c76f77aa2593a653b7c84d9c7/projects/ryo/tastemaker/specs) on the development checkpoint | Keep stack PRs unmerged and track their CI results separately. |
| Local checks | TM 0.1.4 validated 373 versions in Ryo, 313 at the root and 340 in each sibling. Asymptote 0.2.4 passed repository checks and boundary unit tests. | Repeat with hosted TM 0.1.6. Fix the 62 operators rustdoc errors before counting signature violations. |
| [Same-source scan](specs/inventory.md) | The #808 crate tree produced 12,749 findings before and 12,819 after. The unit rule flagged 39 placements. Both consumer configurations found 3,458 contract violations each. | All findings remain open. Recheck before migration. No production Rust code changed. |
| [Scaffold](specs/README.md) | New roles inherit unit coverage, independent replays and expected comparisons. Deleting a command test failed both placement and ownership checks. An unfilled replay reported all 15 slots. The [registry](specs/cli.md#ryo-provider-registration) passed a two-provider substitution proof. | Reconcile discovery with executed tests, replay comparisons, production points and resource measurements. Extend shared behavioral tests to every interface and allocation checks beyond the six engine suites. |
| Releases | [Ryo 0.2.1](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-ryo-v0.2.1) installed after digest checks. [TM 0.1.6](https://github.com/idiomatic-sh/idiomatic/pull/814) merged after CI and Opus review. | Verify the [release](https://github.com/idiomatic-sh/idiomatic/actions/runs/49175588073) and install the hosted binary. |

The first 67 additions were 39 missing service tests, nine missing provider calls and 19 CLI or SDK test, module and generator findings. The review also exposed checks for the generated registry, the linked walk and the baseline and replacement cases. Restricting discovery to manifests and library roots cleared 5,545 inconclusive results from reading malformed parser fixtures. A native scenario guards this case.

The [replay harness](../../../ci/scripts/checks/component_replays.py) read 356 manifests across all 24 crates. Its inventory found 920 component selectors and 61 workflow selectors, covering 1,791 operation and capture pairs. All 772 distinct source paths exist. These are declarations. Execution and wrong-answer coverage must be reported separately.

Opus found that the unit and replay lists could drift, trivial tests could count as evidence and the generator could discard errors. One shared role selection now drives both checks. Native scenarios reject constant-only assertions, missing or identical composition cases, ignored generation failures and empty registry tests. Opus rechecked the two subsequent fixes for disabled tests and fixed-size registry assertions. These structural checks follow names and syntax. Shadowing can mislead them and they cannot establish runtime behavior or prove the origin of a reference answer.

### Earlier component factory review

| Area | Verified locally | Published evidence and next gate |
|---|---|---|
| [Design review](specs/README.md) | Six crate proposals, collection items and an [audit of 50 resolved spec versions](specs/placements.md). Atlas, Ledger and storage ran in isolation. The language trial used stand-ins. CLI and SDK examples ran as single files. | The published checkpoint includes the rules and scaffolds. Verify the generated designs again with the next hosted TM release. |
| [External DI proof](specs/composition.md) | The same three compiled libraries passed six result and trace checks with three caller-selected graphs. Four faulty bindings or results failed. Five private imports failed with E0603. | Isolated Rust evidence. Apply the rule at the intended caller boundary and verify each real implementation. |
| Factory cost | Atlas produced identical optimized assembly. Median paired library compilation cost increased by 0.96 ms across 40 pairs. | No Ryo-wide timing claim. The one- and ten-worker baselines remain open. |
| Static dispatch | The 7,310 baseline omitted 59 suppressed `no-dyn-trait` diagnostics. 17 match the upstream TOML event trait, 17 are in language interfaces, 15 in CLI, eight in SDK and two in the engine. | The scan reports 63 attempts to suppress static dispatch checks, including all 59, plus 39 direct dynamic dispatch findings. Resolve these during migration and validate the replacement parser integration. |

The [enforcement review](ENFORCEMENT.md) explains the gains, recurring checks and limits of each change.

**Active work is the TM release and boundary design. Ryo migration, profiling and optimization are paused.**

### Spec work queue

The following evidence is from the earlier development checkpoint. Use the current inventory above for the #808 source tree.

The six crate designs are the delivery list. Check shared components as part of their parent design. A shared fix applies to every instance. Benchmarks, packaging and replay tools retain their existing gates and do not expand this migration. Follow the [authoring and acceptance criteria](../../../.agents/skills/enforce-with-tools/SKILL.md#writing-tastemaker-specs-templates-and-rules).

**Published assets** — [ce8bc2a8f](https://github.com/idiomatic-sh/idiomatic/commit/ce8bc2a8f5f149b0689ab6f587195ef73cb6565b) on `checkpoint/ryo-workers` updates all six crate roles and their shared rules, templates and CI checks. The [68-line manifest](../../../projects/ryo/tastemaker.toml) binds the workspace and six crate designs. It registers the eight kernel domain roots explicitly. A wildcard placed adapter obligations on seven domains without adapters and a directory exclusion hid the table interface. The corrected map keeps every domain independent. The workspace inherits the shared Rust policy. Product-specific distribution and compile-fail minima remain mandatory.

**Local verification** — Hosted TM 0.1.4 passed 370 definition versions in Ryo, 310 at the repository root and 337 in each sibling product. Both Asymptote repository groups and the boundary tests passed. On the same production tree the [full scan](specs/inventory.md) found 10,400 diagnostics across 2,092 paths and 94 suppressions. The comparison with 10,377 findings has 77 additions and 54 removals. Of the additions, 54 replace earlier factory diagnostics. Nine provider interfaces and seven domain adapter interfaces account for the other 23 findings. No Ryo production code changed.

**Compiled API** — Default and all-feature runs agreed on 4,376 public imports, 3,556 forbidden paths and 32 missing publications. The SDK requires the correct entry trait through the named resource. The CLI factory must return a typed command runner. Each signature scan reported 4,666 references outside contract and 24 missing factories. These are failing production gates.

**Fresh examples** — Atlas and the two ledger crates passed TM in isolation. The adapter implements the domain’s trait without duplicating it. Two CLI bindings passed and a parse refusal opened no connections. The SDK handled success, refusal and an injected failure. Separate Rust callers passed with warnings denied. The compiled API probe accepted seven CLI and eight SDK paths with no missing or forbidden imports. These examples use simplified collaborators. The earlier deletion experiment rejected eight missing workflow factories and twelve missing domain files.

**Provider proof** — The shared contracts now bind private constructor functions through a caller-selected type. Each worker obtains its configured parts in one call. The baseline and four independent replacements passed exact trace checks. The test used generated factories for the parser, recognition, syntax, walk and project. The shared contracts, fill dispatcher and operation bodies were stand-ins. The walk API passed the dependency-parameter rule. The separate registration fixture went from three dependency findings to zero after moving all dependencies into the shared constructor. Rust reproduced all five traces with warnings denied. The production registration macro still requires migration.

**Discovery and negative checks** — The six affected crates retain the same 78 compiled collection obligations. The comparison checked the obligation sets without rerunning the receipts. The 48 Python tests exercise the collection gate and a new Asymptote `operator-baseline` check. TM discovers the seven standalone operator identities from captured and implemented operations. The Git comparison catches simultaneous deletion of both. Alternate graphs still need measured traces and independently checked results. A fixture declaration or a benchmark selector alone cannot establish execution.

**Review** — Opus identified dependency coverage gaps, an opt-out through an absent collection identity, inconsistent path exclusions, private re-exports and self-suppression. New scenarios exercise these boundaries. The edge opens fallible resources and passes them into internal constructors. The public factory can return a typed `Result`. The benchmark rule checks selection syntax. Runtime evidence belongs to the replay harness.

**Remote and next steps** — The asset checkpoint has no PR verdict. The [Ryo maintenance check](https://github.com/idiomatic-sh/idiomatic/actions/runs/49152699334) passed. Verify [Ryo publication](https://github.com/idiomatic-sh/idiomatic/actions/runs/49163352878) and fresh resolution for [Tastemaker #813](https://github.com/idiomatic-sh/idiomatic/pull/813). Install only the hosted binaries, verify the scaffold collision case, recheck ownership and print the new inventory before modifying production. The earlier local migration work remains separate.

**Status key** — Active means someone is working on the spec. Queued means the fresh proof is outstanding. For a check-only spec, verify discovery and rejection on two differently named instances. For a scaffold, require dependency-free first output, specific errors for required blanks, passing filled examples, and safe repeated generation. When verified, link the proposal with the command, tree, interfaces and evidence. Record remote CI separately.

#### Ryo crate integration

| Spec | Status | Evidence and next check |
|---|---|---|
| [`domain-crate`](specs/domain.md) | Active | The typed ledger example passed TM, three tests and an external caller. Direct service access failed. Collection discovery now covers every nested instance. Verify production integration. |
| [`domain-adapter-crate`](specs/domain-adapter.md) | Active | The typed ledger example passed TM, five tests and an external caller. Direct service access failed. Verify production integration. |
| [`workflow-crate`](specs/workflow.md) | Active | The Atlas example passed TM, seven Rust tests and a public caller doctest. Five private imports failed. Verify production integration. |
| [`language-crate`](specs/language.md) | Active | 185 slots reached in TM and Rust. Both generated worker routes passed in isolation and rejected swapped visitors and stale scratch. Full provider integration remains open. |
| [`cli-crate`](specs/cli.md) | Active | 113 slots flagged. An isolated Asymptote copy passed TM and 74 tests after updating contract names and test gates. Verify production roots. |
| [`sdk-crate`](specs/sdk.md) | Active | 32 blanks rejected. A filled isolated operation passed TM and five Rust tests. Exercise the production root. |

### Collection discovery

The shared domain specs now discover the four kernel collections by directory. The workspace no longer registers operators, functions, vocabularies or relations individually for structural checks. The Ryo domain spec still requires independent expected encoder output for each relation. Native scenarios reject an unowned helper, an unchecked new row and an empty item contract. Product-specific shared behavior checkers are still selected separately.

The follow-up closes the collection data-file gap identified by Opus. Reusable contracts now leave the operation name open. A new `reduce` contract passed with a configured discount. Repeating generation preserved all four files. Scaffolding in a copy of Ryo’s relations and operators trees also preserved both existing interfaces. The final targeted Opus review reported no additional blockers. Under hosted TM 0.1.4 the full 24-crate scan retained all 6,535 findings with the same fingerprints and 97 suppressions. All 301 root, 361 Ryo and 327 definitions for each of Asymptote and Tastemaker validated. Asymptote repository checks reported no new findings. Generated examples ran in isolated copies. This checkpoint has no remote CI verdict.

### Standalone spec ownership

- **Checkpoint** — [37d4ade75](https://github.com/idiomatic-sh/idiomatic/commit/37d4ade75) puts module and re-export checks inside `domain` and `domain-adapter`. The SDK and language specs own both public routes and type checks. A product selects the spec once. The outer Ryo specs no longer repeat those obligations. The [architecture skill](../../../.agents/skills/architecture/SKILL.md) records the rule for future changes.
- **Local proof** — 300 repository and 360 Ryo definitions passed under hosted TM 0.1.4. Direct-use scenarios reject published implementation modules, aliases and internal failure values. The SDK scaffold keeps its entry module crate-visible. Asymptote repository checks passed and Opus approved both patches. Two full scans, first with the domain changes and then with all four roles, matched the original 6,534 finding fingerprints and multiplicities exactly. There were 97 separate suppressions.
- **Follow-up** — The [SDK](specs/sdk.md) now exposes construction through the resource selector. Its external consumer and the [workflow](specs/workflow.md) consumer passed. The [CLI](specs/cli.md) now selects its layout from the source tree. Verify indirect type exposure, product integration and template ownership on the hosted replacement. No remote CI verdict on this checkpoint.

### Provider worker construction

- **Asset checkpoint** — Both [provider entry points](https://github.com/idiomatic-sh/idiomatic/blob/8b40cc2cc/projects/ryo/tastemaker/specs/language/0.5.25/templates/language-lib/template.toml) receive the dependency factory selected by the caller. Each worker obtains a writer and visitor from its retained factory, allocates its own scratch and uses the selected instruments. Project recognition and manifest discovery use one policy. Benchmark wiring selects the worker dependencies before measurement.
- **Local evidence** — All 360 Ryo and 300 repository definitions passed from empty caches, and Asymptote’s repository checks passed. Two generated providers using stand-in contracts passed four success and error tests. Eight broken variants failed compilation as intended. The new [worker rule](https://github.com/idiomatic-sh/idiomatic/blob/8b40cc2cc/projects/ryo/tastemaker/specs/language/0.5.25/rules/worker-construction/rule.toml) rejected per-call dependencies, replacement factories, missing delegation and duplicate or mutable bindings. Opus found no remaining blocking issue on follow-up.
- **Remaining** — The paired scratch workspace dropped from 337 to 333 findings, clearing two dependency and two manifest policy findings. It still has an incomplete Cargo workspace, fixture, replay and collection coverage. The stand-ins cannot prove compatibility with the actual language interface. The full Ryo scan with unchanged production code found **6,534 findings in 1,208 files**, 97 suppressed separately. Added 19 worker wiring findings and nine each for the provider root and benchmark templates. All 6,497 prior fingerprints remain. No remote verdict yet.

### Provider collection contracts

- **Updated assets** — [Language crate](https://github.com/idiomatic-sh/idiomatic/blob/8b40cc2cc/projects/ryo/tastemaker/specs/language-crate/0.4.7/spec.toml), [language](https://github.com/idiomatic-sh/idiomatic/blob/8b40cc2cc/projects/ryo/tastemaker/specs/language/0.5.25/spec.toml) and [workspace](https://github.com/idiomatic-sh/idiomatic/blob/8b40cc2cc/projects/ryo/tastemaker/specs/workspace/0.3.8/spec.toml) agree that links and manifests use `ManifestItem`, and relations use `FillItem`. A local marker can no longer substitute for the relation contract. The [membership rule](../../../tastemaker/rules/collection-members/0.3.0/rule.toml) checks the item owner, implemented trait or declared generator, and module chain. New items inherit the checks through their directory.
- **Local** — With unchanged production files from `7da11b590`, TM 0.1.4 reported **6,497 findings on 1,208 files** and 97 suppressions. The increase from 6,457 is exactly 20 membership findings and 20 executable-role findings on the same 20 Rust relation items. No prior fingerprint disappeared. Resolve both at each item during migration. Empty-cache validation passed 360 Ryo and 300 repository definitions. Focused Asymptote repository checks passed. A reversed expected result for the wrong trait failed at the item path.
- **Review** — Opus identified an overbroad local trait alternative, ambiguous mappings, shadowing, test-only declarations and nested imports. Added negative scenarios for these and for swapping generators across two providers. Arbitrary feature logic, expanded macros, external glob imports and path overrides still need compiled checks. Remote verification of the checkpoint is outstanding.

### Every producing crate owns its public contract

- **Policy** — Check domains and domain adapters independently of workflow and SDK entry points. Domains publish the immediate concept’s contracts, caller data and errors. Adapters expose construction returning those contracts and keep concrete services and storage private. When an adapter owns a separate public concept, only that concept’s caller contract is eligible. A consumer must be unable to reach an implementation through another name, an error payload or an inferred return value.
- **Before the factory update** — Both feature modes compiled all 24 libraries after [repairing the documentation links](https://github.com/idiomatic-sh/idiomatic/commit/fad7afd48). The [consumer check](boundaries/README.md#external-consumer-check) rejects 3,524 of 4,376 externally importable names, seven more than the previous SDK policy. It also reports eight missing publications. The [signature check](boundaries/README.md#compiled-signatures) rejects 4,666 source-to-target pairs involving 1,172 workspace targets. Both modes produced identical lists. These results overlap. TM 0.1.4 retained 6,535 findings and 97 suppressions.
- **Recurring checks** — Five Asymptote tools run in PR and full plans. The checker suite passed 30 tests plus 32 subtests. The four production checks fail on the violations above. The pinned nightly is now selected for Ryo PRs. Opus identified private traits, directory modules and glob handling as risks. Regression cases also exercise a two-library feature change with hidden output.
- **Remote evidence** — The checkpoint has no CI verdict. The separate [maintenance gate](https://github.com/idiomatic-sh/idiomatic/actions/runs/49152699334) is still running. [Tastemaker #813](https://github.com/idiomatic-sh/idiomatic/pull/813) passed seven remote checks. Its fresh public dependency resolution awaits the Ryo SDK patch.
- **Next** — Verify the hosted TM replacement, repeat the frozen inventory, then migrate the six designs. Keep positive external callers for the intended operations. The checker measures visibility and signature references. It cannot prove behavior or the identity of the injected dependencies.

### Which executable counts

Use the same pinned GitHub release locally and in CI. Use the repository installer with `--no-build` and a clean install directory when verifying a new release. Confirm the executable on PATH matches the extracted binary. Keep local builds isolated for development tests. A version string alone cannot prove where the executable came from.

- **Published baseline** — [Tastemaker 0.1.4](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-tastemaker-v0.1.4) remains pinned. Its Linux ARM64 GNU archive passed both GitHub's asset digest and the release's `SHA256SUMS`. The extracted executable and the session default were identical (SHA-256 `2e0f043c8baf2471a4ee708b45c6703af6dbebb3da2baa4b500e2e1da0fa05b9`). The failed 0.1.5 release produced no downloadable binary. On the same frozen Rust snapshot and boundary assets, the downloaded 0.1.4 executable passed 357 fresh definition proofs and reproduced the entire #813 inventory byte for byte, including 6,302 findings and 97 suppressions.
- **Release acceptance** — Run the competing-template case from [#809](https://github.com/idiomatic-sh/idiomatic/pull/809) through the CLI. In an empty checkout the parent and nested entries both own `src/b/nested/content.txt`, with `src/b/first.txt` planned first. The released 0.1.4 CLI exited successfully and wrote both files. The local #813 wheel exited 2, identified both entries and wrote neither file. Require that rejection and a full Ryo architecture scan on the distributed replacement before changing the pin.

### Construction and scaffold checkpoint

- **Release binaries** — The Ryo checkpoint runs the GitHub Linux ARM64 builds of [Asymptote 0.2.4](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-asymptote-v0.2.4) and [Tastemaker 0.1.4](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-tastemaker-v0.1.4). Checked both paths byte for byte against verified downloads. The previous shell resolved Asymptote 0.2.3. The separate #813 checkout pins 0.2.3 and #812 pins both tools to 0.1.3. Verified those archives separately.
- **Scope** — The six crate families inherit the same injection checks. Concrete associated selections no longer depend on a constructor name list. The workspace checks the placement of privileged paths while keeping declarations there visible to cross-file discovery. A factory can bind its named outbound adapter. Arbitrary helpers, connections and main remain consumers. Provider factories derive their functions from adapter directories. Register only the spec instance. No Ryo manifest entries or production Rust changed.
- **Local evidence** — All 359 Ryo and 300 repository definition versions passed with empty caches. Asymptote's repository Tastemaker check reported zero new findings. Two disposable provider scaffolds generated 79 files each. Three incorrect construction sites failed. Two additional adapter directories generated two bindings. A second scaffold kept the file. With supplied test ports and adapter bodies, the compiled bindings forwarded distinct instruments. Removing one adapter's contract proof flagged that adapter. The provider template still needs the worker binding and broader fixture work before a whole new provider can pass.
- **Review** — Opus identified an overbroad factory exemption, possible shadowing by unrelated same-named methods and missing tests. Added negative cases for unplaced files, helper functions, cross-crate ambiguity, and a missing binding. Kept the existing port-layout requirement for a factory. A trial nesting a generic port spec displaced 13 specialized template findings and was discarded. The current syntax check treats unresolved concrete associated calls conservatively. Inspect default-trait calls, indirect wrappers and generated code during migration.
- **Hosted checks** — [#813](https://github.com/idiomatic-sh/idiomatic/pull/813) passed [PR CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49142114635). It has no uploaded executable. [#812](https://github.com/idiomatic-sh/idiomatic/pull/812) passed fresh dependency resolution. [Its CI run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49141573612) passed the benchmark job. GitHub cancelled the macOS API job for capacity. Attempt 2 obtained a runner but fresh resolution of the archived SDK failed on its yanked dependency. [62447ffa5](https://github.com/idiomatic-sh/idiomatic/commit/62447ffa5) uses the release lockfile for the baseline. All 202 applicable compatibility checks passed locally. The [replacement run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49152699334) must pass before release.

### What the architecture scan counts

These scans use the published TM 0.1.4 executable. Both count columns keep the Rust source at [78cb72a76](https://github.com/idiomatic-sh/idiomatic/commit/78cb72a76) and change only the assets. Each finding belongs to one row. Several findings can describe the same underlying problem.

| Rule family | Boundary rules | Stricter construction rules |
|---|---:|---:|
| Dependencies in operation parameters and records, ignored ports, constructor instruments | 1,922 | 1,922 |
| Service operations, trait implementations and adapter bindings | 1,759 | 1,759 |
| Role and implementation names | 957 | 957 |
| Public declarations, contract types and re-exports | 906 | 906 |
| Template and closed layout checks | 586 | 586 |
| Construction at authorized roots | 152 | 311 |
| Other checks including imports and cycles | 20 | 20 |
| **Total findings** | **6,302** | **6,461** |
| Files with findings | 1,178 | 1,188 |
| Suppressed separately | 97 | 97 |

**Development checkpoint.** A separate clean checkout of [e0cefca8c](https://github.com/idiomatic-sh/idiomatic/commit/e0cefca8c) with the same published binary reported **6,457 findings in 1,188 files**, with 97 suppressed separately. Comparing rule, path and fingerprint, only four `interface-shape` findings disappeared, two each in `project_context/interface.rs` and `symbol_table/interface.rs` under [author concepts](../../../projects/ryo/crates/languages/interface/src/author/concepts). The service and adapter row is 1,755 there. No uncommitted worker edits entered this count.

The construction checks added 101 concrete component selections, 56 role implementation selections and two unplaced roots across 154 source locations. No prior finding disappeared. All nine manifest and four embedded adapter template findings remain. The separate Asymptote run compared against its own lock and reported 6,451 new and 319 resolved on an intermediate draft. Use a clean TM scan for the inventory.

**Scaffold regression.** The previous provider template generated `WalkFactory::bind` with a writer and visitor in the operation argument. Both freshly generated providers triggered `no-operation-dependency-params`. The worker construction checkpoint above fixes that template. Generated fixture coverage and the compiled API gates remain open.

### Public contract checkpoint

- **Published** — [78cb72a76](https://github.com/idiomatic-sh/idiomatic/commit/78cb72a76) is the unchanged Rust snapshot for both scans. Its earlier migration reduced 5,699 findings to 5,398. The two outstanding component replay placement findings cleared. This does not establish runtime correctness. Follow-up replay checks at `1eb1a5059` remain separate from this comparison.
- **TM release** — [0.1.5 release CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49123757094) caught the yanked Serde 1.0.229 pin and Windows path mismatch. [#811](https://github.com/idiomatic-sh/idiomatic/pull/811) passed [PR CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49137376693) and merged. The release workflow still needs to prove Windows on the corrected revision.
- **Maintenance PR** — [#812](https://github.com/idiomatic-sh/idiomatic/pull/812) isolates Ryo 0.2.1 from the performance stack, starting from the 0.2.0 tag. The Serde 1.0.230 patch passed local Asymptote release-resolution and the Ryo check reported zero findings. [First CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49141119636) exposed a stale lock in the sibling Tastemaker workspace. Reproduced seven failures, synchronized the lock, pin and matching workspace template, then passed all 357 CI tests locally. Opus reviewed both changes. [Corrected CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49141573612) passed the previously failing root job. The macOS API job requires a retry after a runner capacity cancellation. Release only the maintenance tag after CI passes.
- **Tastemaker PR** — [#813](https://github.com/idiomatic-sh/idiomatic/pull/813) uses the compatible SDK and provider versions. On the local source build, all 279 nextest tests passed. Asymptote format, Clippy, repository tests and the architecture gate passed. A separate clean lock built against all 21 Ryo package archives. Installed a local wheel in `session-tm-015-813` with all nine providers at 0.2.1. [Initial CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49141324663) passed on `33a59d7f0`. Opus requested a comment clarifying publication status and passed the correction. [Updated CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49142114635) passed on `15f140c3c`. This is separate from fresh resolution against crates.io. Keep shared pins at 0.1.4 until the release succeeds. Publish the Ryo maintenance patch first, verify fresh Tastemaker resolution against the registry and use a new release tag.
- **Construction authority experiment** — In a disposable workspace the patched TM accepted one template-selected composition file and caught eight invalid concrete references, including four in files with misleading names. This only tests selection and direct references. That experiment still allowed filename exemptions. The later construction checkpoint adds placement checks and preserves discovery of implementations declared in wiring modules. Path exclusions remain for library roots and test support.
- **[Draft checkpoint](https://github.com/idiomatic-sh/idiomatic/commit/e66888862)** — The [boundary inventory](boundaries/README.md) covers all 44 spec names and 24 library crates. On the same source, TM went from **5,398 to 6,302 findings** across 1,178 paths. The new surface rule added 676, type ownership added 225 and changed templates added six. The three superseded findings required a public service or rejected the new composition file. Suppressions stayed at 97. The projection closes current routes to 1,858 of 2,594 explicit declarations and 1,927 of 2,079 forwarding bindings. Actual reduction requires compiler verification after relocation.
- **Verified locally** — Fresh validation passed all 357 Ryo and 299 repository definition versions. Repository root check passed. Six CLI scaffold replay tests, six generated behavior tests against supplied application and outbound contracts, and four source inventory tests passed. Claude Opus passed the follow-up review of the boundary changes. A fresh definition run with the #813 wheel passed all 357 Ryo versions. The full JSON reports from the initial 0.1.5 build and the #813 build on the frozen snapshot were byte-identical, including all 6,302 findings and 97 suppressions (SHA-256 `c232d7e13aba61e65775bce1a83a9ce6d59ec0f5d31fb1c1858d07a1b3fa479e`). These results are distinct from the failing product check. No new Ryo implementation edits are part of this draft.
- **Next** — Complete release recovery, audit the remaining path exclusions and prove generated compositions. Restore the compiled SDK gate disabled by missing package metadata in [#121](https://github.com/idiomatic-sh/idiomatic/pull/121). Its direct audit identified 172 references to review. Repair documentation errors affecting four of 24 library builds and compare compiled surfaces. Recount against the unchanged snapshot after any policy change. Publish a ready PR with Opus and remote CI evidence before treating the assets as complete.

### Gaps the source counts cannot show

- All six crate families inherit [shared injection checks](https://github.com/idiomatic-sh/idiomatic/blob/8b40cc2cc/projects/ryo/tastemaker/specs/injected-components/0.2.0/spec.toml). The service instrument rule selects `service.rs`, while the service implementation check also examines service structs elsewhere. Test a service outside the expected placement and require it to move or meet the same obligations. Check that new collections acquire their proofs without registering each member.
- Ryo declares an SDK in [its spec placements](../../../projects/ryo/tastemaker.toml) but sets only the nightly in [API metadata](../../../projects/ryo/Cargo.toml). The [job selector](../../../ci/groups/use_case.py) omits the API job from release and nightly. The [direct checker](../../../ci/scripts/checks/sdk_api.py) returns success without a package. Require SDK discovery independent of that setting and fail on missing metadata. Keep products without SDKs working. Review public errors, aliases, bounds and re-exports before accepting the listing.
- Contract tests, independent replay answers and live instrumentation are separate evidence. A zero count for a placement check cannot demonstrate runtime execution.

### Acceptance test for a swappable component

Build the production graph twice with one different binding at the CLI or SDK root. Use the same tiny local corpus for both full runs and the same edit for both incremental runs. Exercise the real production entry. A sentinel must show the intended implementation ran at the nested call and no fallback ran. Compare exact findings, spans and errors against independent expected answers. Change only the observer binding and verify the results stay identical. Record wall time, CPU, allocations and peak memory with instrument overhead reported separately. A local run should need no caller edits or per-component harness fork. The giant repository matrix remains the final performance gate.

### Remaining enforcement gaps

1. Discover roles from actual spec placements and implemented traits. Require every production behavior to have a role. Close paths through aliases, generic wrappers, callbacks, configuration in requests and undeclared module files.
2. Limit construction authority to selected edge roots and bound factories. The placement check rejected the two unassigned roots in this scan. Probe files named like fixtures, test support or library roots for unintended exemptions. Verify that both rules cover newly named constructors and struct literals across every role. Test remaining paths through indirect calls, trait defaults and generated code.
3. Prove collaborators reach real operations. Check root-selected fakes and instrument identities through nested calls. Verify worker state reuse and isolation between workers. Constructor argument reads alone do not guarantee propagation.
4. Check compiled public signatures, dependency direction and negative external consumers. Include hidden items, errors, aliases, bounds, macros, feature variants and trait implementations. A missing package or skipped check must fail for a product with an SDK.
5. Exercise omissions and wrong wiring through shared contract and replay checks. Require matching evidence for the tested revision locally and in CI. A declaration or a passing ruleset validation alone cannot establish coverage.

### Migration and performance order

1. Fix DI and dependency inversion findings across every crate. Preserve existing test, replay and CI checks. The coordinator must record the integrated commit and a successful full `tm --root projects/ryo --json check` with **zero findings** here before resuming profiler work. A clean delta, passing rule definitions and a clean individual crate are intermediate checks only.
2. After that gate passes, finish whole-program profiling and replay verification. Confirm root-selected instruments reach nested components. Verify timing, heap attribution, observer overhead and output equivalence.
3. Only then run the performance trials below. Keep existing behavior gates active and resume the broader interface test rollout after those trials.

### Scaffolds and startup instructions

At [f946cd766](https://github.com/idiomatic-sh/idiomatic/commit/f946cd766), `AGENTS.md` directs agents to the [architecture skill](https://github.com/idiomatic-sh/idiomatic/blob/f946cd766/.agents/skills/architecture/SKILL.md) before code changes. `CLAUDE.md` imports that guide. The root manifest places both files. Tastemaker emits startup instructions and contributor skill frontmatter. The interface and enforcement skills require scaffolding and fixing recurring patterns at the source. The shared declarations tell agents what to do. Verification still depends on the actual checks.

#### How many templates does Ryo use?

At [26476a716](https://github.com/idiomatic-sh/idiomatic/commit/26476a716), the 15 top-level specs resolve to 44 names and 46 versions. Both `concept` and `rust-crate` have two versions in use. Of these 46 versions, 33 place files directly and 13 compose specs or enforce rules.

- The 730 file placements reference **274 distinct template definitions**. The original 271 counted bundled files at an earlier revision. One evidence template accounts for 238 placements.
- The resolved set contains 279 template files. Five have no direct spec reference in Ryo, including both versions of the two Rust BDD templates and the adapter document module.
- An isolated `tm scaffold` sample of each referenced definition yielded 155 parseable Rust code samples, 67 comment-only files and 34 other files. Fourteen definitions have empty content and four emitted no sample file. Parsing one example leaves other branches, compilation and behavior unverified.

#### Ownership and composition

Use one scaffold entry point per spec. A spec owns the files that evolve together, including any file templates and their proofs. Other specs can apply shared rules. Every generated path should have one owner. A repeated shape can remain local when a change to one consumer should leave the other alone.

The original Ryo scaffold had two owners for three recognition files. Reordering the specs changed the generated operation. The [Ryo asset fix](https://github.com/idiomatic-sh/idiomatic/commit/ae982bcfe) assigns one owner and shares the concept checks. In a scratch workspace both declaration orders generated 79 byte-identical files and a repeat kept all 79.

The [standalone TM guard](https://github.com/idiomatic-sh/idiomatic/pull/809) refused the original layout and named both templates before creating a destination. The same check caught `concept=lib` colliding with the crate root and `item=interface` colliding with the collection contract. It leaves authored files intact. The [reviewed revision](https://github.com/idiomatic-sh/idiomatic/commit/a5d9cfc56) passed local Asymptote format, Clippy, TM and three test selections. Claude Opus passed the guard on valid compositions. All five GitHub checks passed and the patch merged to main at `7cc29963a`.

At [46e563b6d](https://github.com/idiomatic-sh/idiomatic/commit/46e563b6d), the guidance covers optional child generation and constructor-bound capabilities. All three skill validations passed. Across 76 ordinary scaffold samples, 51 wrote files with stable reruns and 25 wrote none. Some nested scopes needed a seed file. The separate SDK entry and workflow use case commands produced five and seven additional files. The new domain replay covers module declarations. Compilation and product checks remain open.

#### Verification and open work

- All 354 Ryo and 296 repository definition versions validated without cached proofs at `2d4384427` with the 0.1.5 candidate in a scratch workspace. Root `tm check` and the three edited skill validators passed. The code migration has not started in this batch.
- Isolated provider scaffolding produced 79 files. Its product check still reported 81 findings, including 68 module reachability findings, five missing replays and eight other findings. The check covered an incomplete scratch workspace. It did not establish that these files compile. The previous five direct dependency and role failures in the walk scaffold cleared.
- The provider templates target the next worker, visit and fill session interfaces. Production still needs to implement them. The syntax service, test runners, recognition policy and benchmark must be compiled together after the interface migration.
- Opus requested revisions on the scaffold review at `84e608fba`. Follow-ups changed the shared command and entry examples, application ports, workflow coordination, factory selection, foreign test imports and contract reuse. The public factory already existed. The next review confirmed the thin edge and flagged ambiguities in optional injection and older pins. The guidance addresses both. Opus passed the versioned domain changes after reviewing the missing-sibling and name collision controls. The release wheel includes no spec packages. Older pinned shared templates keep their original contents.
- The asset commits are checkpoints on `checkpoint/ryo-workers`. They have not been published as a ready PR. Complete generated-code verification and the rule audit before refactoring. Do not update the baseline to hide failures.

#### TM 0.1.5 rollout and Ryo rule review

| Stage | Evidence |
|---|---|
| Tagged | [#809](https://github.com/idiomatic-sh/idiomatic/pull/809) fixed the CLI. [#810](https://github.com/idiomatic-sh/idiomatic/pull/810) passed Opus, [dispatch](https://github.com/idiomatic-sh/idiomatic/actions/runs/49121950946), [PR](https://github.com/idiomatic-sh/idiomatic/actions/runs/49121957301) and [push](https://github.com/idiomatic-sh/idiomatic/actions/runs/49122812971). Tag `idiomatic-sh-tastemaker-v0.1.5` points to `6d4d4d5b2`. |
| Registry publication blocked | [Fresh resolution](https://github.com/idiomatic-sh/idiomatic/actions/runs/49123757094/job/151110816445) rejected the yanked `serde = "=1.0.229"`. A clean Cargo project depending only on `idiomatic-sh-ryo-go = "=0.2.0"` reproduced it. Both TM and the old Ryo SDK pin that version. The existing tag stays unchanged. |
| Local installation | Built the tagged source with `maturin build --locked --profile dist` and installed the wheel with uv in an isolated environment. The nine updated pins are local to the verification checkout until a public install works. The existing checkout keeps its usable 0.1.4 pins. |
| Verified locally | Installed TM 0.1.5 passed 355 Ryo and 296 repository definitions without cached proofs. Root check had zero errors and suppressions. Asymptote 0.2.4 passed format, Clippy, TM, core, CLI and main tests. Dry-run and write both refused the original collision. Reversing the fixed entries produced 79 byte-identical files. All 79 were preserved on rerun. |
| Versioned assets | [26476a716](https://github.com/idiomatic-sh/idiomatic/commit/26476a716) links flat domain modules when the sibling and directory both exist. Builder captures stay separate. The CLI replay covers both domain specs, absent siblings, partial roles and reserved names. The full authored Ryo report stayed byte-identical. |
| Compatibility trial | In a disposable checkout of Ryo 0.2.0, moving its legacy crates and TM to Serde 1.0.230 resolved both dependency graphs without lockfiles. TM passed `cargo check --all-features` against the compatibility crates. Publishing the compatibility crates requires separate approval. |

- **Ryo checkpoint.** [2d4384427](https://github.com/idiomatic-sh/idiomatic/commit/2d4384427) had 5,697 findings. The operation check dropped by 47 while the data and construction checks rose by 15 and four. At [f09e9e97b](https://github.com/idiomatic-sh/idiomatic/commit/f09e9e97b) the scan reported **5,699 findings in 1,223 files across 24 crates**. The two additional findings were consuming methods accepting collaborators in SDK session binding and operator replacement. No Ryo Rust sources changed.
- **Review.** Opus passed the five fixes covering macro arm order, custom factories, test-only proofs, service reader and writer ownership, and consuming builders. [67e23c55a](https://github.com/idiomatic-sh/idiomatic/commit/67e23c55a) extended the nested test predicate to both dependency checks. A syntax check cannot prove arbitrary macro expansion, inferred types, every feature combination or runtime delivery of dependencies.
- **Next.** Resolve the registry dependency before changing shared tool pins. Keep the local and published evidence separate. The inventory below was printed before any production refactor. Clear every product finding before profiling. Keep the Ryo stack unmerged.

#### Integrated pre-refactor inventory

The installed 0.1.5 wheel against the [versioned assets](https://github.com/idiomatic-sh/idiomatic/commit/26476a716) with local tool pins gave **5,699 findings in 1,223 files across 24 crates**, plus 97 existing suppressions. The complete JSON report matched the previous authored scan byte for byte. The 54 rule IDs below overlap. Ryo Rust sources are identical to `ff7a71069`.

<details>
<summary>All current rule counts</summary>

| Rule | Findings |
|---|---:|
| `idiomatic.arch/no-operation-dependency-params` | 1,457 |
| `idiomatic.arch/service-operations-on-traits` | 1,184 |
| `idiomatic.arch/behavior-role-name` | 780 |
| `idiomatic.arch/concrete-service-implementation` | 476 |
| `idiomatic.arch/no-dependencies-in-data` | 399 |
| `idiomatic.ryo/contract/contract#template` | 315 |
| `idiomatic.arch/kind-suffix` | 198 |
| `idiomatic.arch/executable-implements-role` | 113 |
| `idiomatic.ryo/benchmark/language-bench-provider#template` | 99 |
| `idiomatic.arch/component-construction-at-root` | 89 |
| `idiomatic.arch/role-construction-at-root` | 63 |
| `idiomatic.ryo/language/language-lib#template` | 45 |
| `idiomatic.arch/no-ignored-port-params` | 42 |
| `idiomatic.ryo/language/language-outbound-syntax-fixtures-fake#template` | 36 |
| `idiomatic.ryo/language/adapter-name` | 34 |
| `idiomatic.ryo/language/factory-name` | 34 |
| `idiomatic.ryo/language/schemas-members` | 25 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter#template` | 24 |
| `idiomatic.arch/behavior-implementation-name` | 23 |
| `idiomatic.ryo/service-constructor-kit` | 23 |
| `idiomatic.ryo/language/language-project-adapter#template` | 19 |
| `idiomatic.arch/port/factory-name` | 19 |
| `idiomatic.ryo/contract/contract-implements` | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-adapters-library-adapter-test#template` | 18 |
| `idiomatic.ryo/language/language-outbound-syntax-interface#template` | 18 |
| `idiomatic.arch/adapter/adapter#template` | 17 |
| `idiomatic.arch/adapter/adapter-binding` | 17 |
| `idiomatic.arch/adapter/adapter-name` | 17 |
| `idiomatic.arch/port/fake#template` | 11 |
| `idiomatic.arch/interface#template` | 11 |
| `idiomatic.ryo/language/recognition-owner` | 9 |
| `idiomatic.ryo/language/language-fixtures-contracts#template` | 9 |
| `idiomatic.ryo/contract(walk-contract)#closed` | 9 |
| `idiomatic.arch/no-unwrap-or-default` | 8 |
| `idiomatic.ryo/language/language-embedded-adapter#template` | 6 |
| `idiomatic.arch/sdk/entry-module#template` | 4 |
| `idiomatic.arch/idiomatic-rust/module-cycles` | 4 |
| `idiomatic.arch/no-reexports` | 4 |
| `idiomatic.ryo/file-recognition/language-recognition-constants#template` | 3 |
| `idiomatic.arch/cli/outcome-remedy#template` | 2 |
| `idiomatic.arch/no-collaborator-params` | 2 |
| `idiomatic.arch/component-replay` | 2 |
| `idiomatic.arch/adapter/schemas-members` | 2 |
| `idiomatic.arch/sdk/resource#template` | 1 |
| `idiomatic.arch/sdk/reexport-boundary` | 1 |
| `idiomatic.ryo/contract(project-contract)#closed` | 1 |
| `idiomatic.ryo/domain-benchmarks#closed` | 1 |
| `idiomatic.arch/idiomatic-rust/no-string-literals` | 1 |
| `idiomatic.arch/domain-adapter#closed` | 1 |
| `idiomatic.arch/domain-adapter/role-filenames` | 1 |
| `idiomatic.arch/import-directions` | 1 |
| `idiomatic.arch/validation-at-edges` | 1 |
| `idiomatic.arch/nu-hex/use-case-module#template` | 1 |
| `idiomatic.arch/test-imports` | 1 |

</details>

#### Prior Ryo code checks

At `ae982bcfe` the full Ryo check reported **6,191 findings in 1,223 files across 24 crates** under 53 rule IDs. Relative to the 5,296 at `f946cd766`, the deltas were +676 dependencies in data, +192 dependencies passed to operations, +24 role names and +3 recognition template findings. Ryo Rust sources were unchanged since `ff7a71069`.

The 6,191 include false positives. [09b5c34fd](https://github.com/idiomatic-sh/idiomatic/commit/09b5c34fd) distinguishes passive item data and private opaque instrumentation from executable collaborators, and tests nested generic callbacks and ports. The full check at `1abed01a8` found 5,725 reports, a net reduction of 466 in that rule alone. [a29e4c03f](https://github.com/idiomatic-sh/idiomatic/commit/a29e4c03f) adds root-selection checks for conversions and wrapped constructors. [7b510bfff](https://github.com/idiomatic-sh/idiomatic/commit/7b510bfff) adds data checks for generic and associated type bindings. The next integrated scan is recorded above.

### Dependency audit before the next migration

The [checkpoint at 1dd4b7c5a](https://github.com/idiomatic-sh/idiomatic/commit/1dd4b7c5a) has **5,075 findings in 1,159 files across 24 crates**. The same Rust sources under the [older rules](https://github.com/idiomatic-sh/idiomatic/commit/ff7a71069) had 1,603. The net increase of 3,472 reflects changed enforcement. Findings can overlap and a single contract can affect many callers.

| Check | Reports | Files |
|---|---:|---:|
| Operations outside trait dispatch | 1,184 | 200 |
| Dependency passed to an operation | 1,312 | 433 |
| Trait name and architectural role | 756 | 493 |
| Missing service or service port implementation | 476 | 463 |
| Provider contract template | 315 | 18 |
| Dependency carried in data | 174 | 61 |

- The 476 service findings include 131 modules without a qualifying service and 345 services without a qualifying implementation. Of the exposed operations, 887 are free functions and 297 are inherent methods.
- Local `tm validate` passed all 352 Ryo and 291 repository definition versions. The full product check failed. Asymptote 0.2.4 reported 5,062 new and 318 resolved against its lock. No baseline change was accepted.
- The six selected checks caught seven of 14 invalid structural probes at `1a4ab178f` and all 14 at `1dd4b7c5a`. Two valid controls passed on both revisions. The added coverage includes foreign callbacks, nested readers, mutable opaque sinks, aliases, receiverless operations and trait predicates. These probes check syntax.
- Claude Opus requested further revisions to the wiring exemptions, neutral trait bounds, data visibility, role aliases and conflicting owner patterns. Align generated contracts, workers, syntax adapters, composition and tests before production migration. Reproduce review findings against the complete policy.
- The audit checkpoint is on `checkpoint/ryo-workers`. [#808](https://github.com/idiomatic-sh/idiomatic/pull/808) is the separate runner update stacked on #807. On December 13 at 13:42 UTC five checks passed and the Ryo job was pending.

### Previous verified integration


The workspace scan at [`9420b9963`](https://github.com/idiomatic-sh/idiomatic/commit/9420b9963) has **1,627 findings across 13 crates**. Against `ff539c450`, 34 findings cleared and no new findings appeared. The baseline had 5,158 findings. The zero-finding gate remains closed.

| Rule | Net removed this batch | Net removed since baseline | Remaining |
|---|---:|---:|---:|
| service-operations-on-traits | 22 | 752 | 1,221 |
| component-construction-at-root | 4 | 1,736 | 99 |
| concrete-service-implementation | 5 | 90 | 164 |
| no-collaborator-params | 0 | 225 | 0 |
| service-constructor-kit | 3 | 151 | 23 |
| no-operation-dependency-params | 0 | 191 | 0 |
| role-construction-at-root | 0 | 127 | 59 |
| no-ignored-port-params | 0 | 10 | 53 |
| provider-fill-receivers | 0 | 25 | 0 |
| no-unwrap-or-default | 0 | 1 | 8 |
| contract-operation-receiver | 0 | 18 | 0 |

### Python providers and operator selection at `9420b9963`

| Changed crate | Before | After | Removed |
|---|---:|---:|---:|
| kernel/operators | 419 | 402 | 17 |
| languages/adapters/python | 17 | 0 | 17 |

- All nine language adapters have zero findings. The shared language interface has 217. Next, tackle provider construction around the numbered walk and project links, then verify both routes again. The workspace gate still blocks profiling.
- Python binds one walk for a file and one project reader for project facts. Standalone linking and registration each build the pair once. The same recorder suite exercises both paths, including malformed manifests. In a disposable checkout at `a281687b4`, replacing the registered recorder broke the walk nesting assertion. Giving only its project a fresh recorder produced zero manifest entries instead of one. Both tests passed after restoring the original recorder.
- A substitute manifest reader supplies custom names and a dependency receipt. Whole and keyed constant requests share the decision to reuse a pass, including after refused storage. Node projections use the injected cell codec and labels. Both grammar and adapter timing stay opt-in on each decoded string.
- General select planning and scanning now use the configured implementation. Substitution tests check the selected rows, failures, paired phases and reach. Specialized band, ordering and native bucket eligibility remain separate. The injection contract is crate-private, so the roots can choose an exported service and alternate test implementations live inside the operators crate.
- The first migration scans found new module cycles, disconnected contracts and ambiguous uses of `Node`. The projection contract now has a distinct name. The identifier recording point retains its historical identity. The intermediate scan at `a281687b4` still had one new inline-literal finding. No lint was disabled.
- Local verification passed formatting, strict workspace Clippy, 2,547 library tests, 30 compile cases, 17 language contracts, 24 engine contracts and 1,799 replay captures with wrong-answer controls. The 1,791 output contracts on #807 remain covered. The component checks passed 45 engine operations, 106 operator operations, 35 language operations, seven operator workflows and four language workflows. The Python package passed 107 unit tests, seven integration tests and one doctest.
- [#807](https://github.com/idiomatic-sh/idiomatic/pull/807) is the published stack tip. Screen planning and result interfaces cleared 20 findings against #806, down to 4,510 on that branch. The integration checkpoint includes additional changes awaiting focused PRs. Claude Opus reviewed the screen, selection and Python changes.
- At 2026-12-13 12:36 UTC the 73 linked GitHub heads had 33 passing, 38 failing and 2 pending. [#805](https://github.com/idiomatic-sh/idiomatic/actions/runs/49105492154) failed the timing gate on Django query rows and SDK validation dispatch. This identifies the measured paths. Attribution remains open. Keep thresholds intact and resolve failures before claiming performance gains.

### Provider wiring and exact screen decisions at `ff539c450`

| Changed crate | Before | After | Removed |
|---|---:|---:|---:|
| engine | 405 | 380 | 25 |
| languages/adapters/python | 83 | 17 | 66 |
| languages/adapters/rust | 36 | 0 | 36 |
| languages/adapters/typescript | 8 | 0 | 8 |

- The language contract has two distinct responsibilities. `WalkUseCase` handles a file. `ProjectUseCase` handles project facts. Both standalone linking and registry registration must call the shared `build_walk` and `build_project` builders and pass the chosen pair to `link!`. Tastemaker checks these bindings. A direct delegation experiment failed that check and stayed out of integration. The CLI test uses the same generated list to compare provider order, selected walk metadata and project manifest names with recording off. Equal metadata alone cannot prove identical behavior.
- The owner invokes the selected walk's cleanup on return, failure and unwinding. Each implementation declares its policy. Manifest dispatch binds readers once and passes derived facts separately. Python exercises alternate node traversal in host and embedded syntax. Rust and TypeScript exercise their provider-selected project readers. Rust preserves historical point IDs while adding nested observations for token decoding, package naming, dependency parsing and syntax traversal. Timing effects remain unverified.
- Exact analysis can withhold a proven certificate. A test changes the same file and binding from an exact candidate to normal evaluation. Recorded and disabled execution share the same two passes. An untimed replay check verifies the two root certificates and projected nodes on a three-token fixture. A regression test protects mask alignment when an earlier root has no certificate.
- Published separately, [#805](https://github.com/idiomatic-sh/idiomatic/pull/805) cleared 53 engine findings against #804. [#806](https://github.com/idiomatic-sh/idiomatic/pull/806) checks provider entry points. Both received Opus review. A disposable checkout swapping the first two standalone results failed with Go in the CSS slot. The integration branch contains additional changes pending focused PRs. The 19 scenarios in the provider composition rule passed validation in a clean checkout without cached proofs.
- Integrated checks passed formatting, strict all-target Clippy, 2,542 workspace library tests, 30 compile cases, 17 language contracts and 1,799 replay captures with wrong-answer controls. The previous stack's 1,791 expected-output contracts remain covered. Separate checks passed 24 engine contracts, 45 selected engine operations, 35 language operations and four language workflows. This is local evidence.
- The first clean snapshot `761281436` removed 135 findings and introduced 14. At `3bb58455f` the original 14 were gone but the scan exposed 14 other findings, including type aliases, project reader accessors outside interfaces and a case-table violation. At `62f1ca111` only a new TypeScript test namespace error remained. The case table now uses the required `Input` alias. The final scan compares exact findings with the last verified baseline. No lint exemptions or thresholds changed to clear them.
- Opus reviewed the integration batches and requested follow-up. The new Rust fixtures compare both routes on both file inventories. Python checks a valid key column on a decoded relation and TypeScript requires the registrar to return the provider identity. The TypeScript combiner now reports actual paths and member counts. Opus passed that fix. The wider adapter changes still need focused PR review of crate-level access to provider ports and measurement names before publication. The named link resolver measurement is pinned by the entry-point test, and the numbered reader owns cleanup through `WalkCleanup::drop`.
- Remote checks at 2026-12-13 12:13 UTC across 72 linked heads show 33 successful, 37 failed and 2 pending. The [#803 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49099447602) flagged Django query timings. The [#804 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49102428990) flagged operator graph preparation, scalar comparisons and TypeScript visibility and expression-shape timings. Keep those gates active. The two pending checks belong to [#805](https://github.com/idiomatic-sh/idiomatic/actions/runs/49105492154) and [#806](https://github.com/idiomatic-sh/idiomatic/actions/runs/49107180895).
- Next clear the 17 remaining Python findings, starting with five in node handling and four in percent-format syntax. The largest remaining groups are operators (419), engine (380), plan (233) and the language interface (217). Verify the remote timing failures before making any performance claim.

### Language grammar selection and checker replay at `65f51e531`

| Changed crate | Before | After | Removed |
|---|---:|---:|---:|
| languages/adapters/css | 23 | 0 | 23 |
| languages/adapters/html | 11 | 0 | 11 |
| languages/adapters/json | 6 | 0 | 6 |
| languages/adapters/markdown | 6 | 0 | 6 |
| languages/adapters/toml | 31 | 0 | 31 |
| languages/adapters/typescript | 75 | 8 | 67 |

- Each language has one file walk and one project implementation. The two public entry paths for Python pass the selected instruments to both builders. Each path runs separately. File grammar policies belong to the walk.
- The CSS, HTML, JSON, Markdown and TOML walks use the selected grammar to publish field names and write tree codes. The provider roots choose source readers. The syntax composition modules build parser-specific passes. The new vocabulary measurements include the inner kind read. Shared field tables retain the selected code order. Missing, repeated and out-of-range codes fail an internal grammar invariant after measurement closes. Independent cases pin spelling and order. Substitution tests inspect the actual tree. A provisional HTML `Output` trait made unrelated Go and Rust arguments look like injected services. Keeping the mutable tree sink local to the parse removed that ambiguity.
- A TOML substitution test caught a disagreement between the tree writer and the relation readers. The writer assigned the value role to an integer excluded by the selected classifier. Both now use the same classifier. The regression checks the role, sequence rows and key-value integer and radix defaults.
- The TypeScript parser uses the selected projection, flow and writer passes. Tree and flow positions follow the same sibling order. The arena measurement ends before root properties are published.
- [Checker DI and replay PR #804](https://github.com/idiomatic-sh/idiomatic/pull/804) is based on #803. Its separate branch moved from 4,602 to 4,583 findings against #803, with 19 removed and none added.
- Claude Opus passed the checker review and the six provider reviews. The remaining recommendations include checking HTML property IDs for collisions with the reserved URL target and probing kind-name delegation separately from field codes.
- The published checker branch passed 1,791 replay captures, 2,491 library tests and strict Clippy. A concurrent 400-rule planning growth check failed and then passed in isolation and the final workspace run with unchanged thresholds.
- The integration branch also retains the published module column and keyword assertions. The four primary queries selected for linked validation have empty parameter lists. The linked validation replay refuses nonempty counts until fixtures archive the names and types. These saved inputs do not prove current 418-rule parity.
- Integrated checks passed formatting, strict workspace Clippy, 2,533 library tests, 30 compile cases, 17 language contracts and 1,799 replay captures with wrong-answer controls. The RyoQL package also passed BDD and contract checks, 161 captures, 19 workflow and 22 component selections. No expected output was removed relative to the published checker branch.
- Remote checks at 2026-12-13 11:26 UTC across 70 linked heads show 33 successful, 35 failed and two running (#803 and #804). These results apply to the published heads. The [#800 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49095381202) failed the Ryo architecture check.
- The [#802 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49098075738) also failed architecture checks and flagged ten component timing comparisons. Thread CPU and wall time regressed on the three Django query decode and glob points and the Rust static import note write operation and writer point. Reproduce on quiet workers after the architecture gate clears. Keep the current thresholds. The [#804 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49102428990) is tracked separately from this integration checkpoint. No PR was merged.
- Next address the eight pre-existing TypeScript findings in model, package, catalog, link and syntax readers. The largest remaining groups are kernel operators, engine, plan and the language interface. Continue the architecture cleanup before profiling.

### Go syntax and walk ownership at `5319b9842`

- The first attempt moved the last Go finding to the walk and introduced two RyoQL violations. Tastemaker rejected the forwarding export and a mismatched environment name. The final scan clears Go and adds no findings relative to `9da4dd56b`.
- The provider keeps `GoWalk` as the single owner of `WalkUseCase` and `Fillers`. The contract template rejected renaming this type. The root supplies a vocabulary service with both the grammar reader and the same field role selection as relation fills. The injected `SyntaxService` owns kind names, text carriage and completeness. The parser adapter remains a separate collaborator. New unit cases check which kinds retain text and both completeness flags on a clean tree and one with a diagnostic.
- The new `fields.names` replay checks 75 ordered field names. It measures vocabulary assembly, including the grammar read. The existing `syntax.kind_names` replay isolates that read. The unfiltered points test checks the nesting, and a separate test compares the field codes with the relation readers and checks that no fixed names are added. The outer measurement is new. Do not compare it to the inner clock.
- The RyoQL reader and its environment are now `DocumentSyntaxService` and `DocumentSyntaxEnv`. These public names changed to reserve `SyntaxService` for language providers. All in-tree callers migrated. External Rust consumers must update their imports.
- Integrated validation passed strict workspace Clippy, formatting, 2,520 library tests, 30 compile cases, 17 language contracts, Go points and routes, the RyoQL contract and 1,786 replay captures with wrong-answer checks. Claude Opus reviewed the cumulative code and fixture change and passed it. The checkpoint is separate from published PR heads.
- Remote checks at 2026-12-13 10:52 UTC across 69 linked PR heads show 33 successful, 33 failed and 3 still running. No PR was merged. Architecture cleanup continues before profiling.

### Language assembly and cache restoration at 9da4dd56b

| Scope | Before | Remaining | Removed |
|---|---:|---:|---:|
| kernel/operators | 444 | 419 | 25 |
| kernel/programs | 73 | 69 | 4 |
| languages/adapters/go | 188 | 1 | 187 |
| languages/adapters/python | 234 | 83 | 151 |
| languages/adapters/rust | 81 | 36 | 45 |

- Python and Go both assemble the file walk and the project use case. The manifest reader selection is bound through the item type. Python selects one model builder for whole-file and keyed lexical reads. Tests check name-table reuse and that the three projection measurements run under `language.project.resolve` with the selected instruments. Rust selects one traversal source for the walk. A sparse traversal test reproduced a missing visibility edge after six omitted slots and now checks the exact positions. The previous fixed grammar point stays distinct from the new vocabulary reader.
- The SDK constructs the prepared program graph for both cache directions. The query adapter owns the v1 envelope and numbering policy. Tests separate the recorders of the parent, steps, prefix and tree patterns, check failed restores and verify hit-only calls. The public plan contract can be replaced. Its internal node and pattern contracts still use crate-private types.
- [PR #802](https://github.com/idiomatic-sh/idiomatic/pull/802) publishes the cache codec graph on #801. A test demonstrated a key collision for different relation supplies when a custom catalog aliased two ordinals. The fix preserves the saved v1 address and bytes. The parent-relative scan removed 108 findings with zero additions, leaving 4,631. The published cache code and its read outcome assertions passed Claude Opus review. Publication and integration totals are separate.
- [PR #803](https://github.com/idiomatic-sh/idiomatic/pull/803) publishes the SDK-selected program graph on #802. Both conversion seams have test doubles that check one write and one restore across a cache miss and hit. The programs replay restores with an unmeasured verifier. The operators replay now includes the selected restore instrumentation. The first replay audit rejected four undeclared cache-hit measurements. The persisted fixture now requires one successful restore each for programs, the prepared plan, nodes and prefix. Claude Opus passed the cumulative code diff and the fixture update. The branch scan cleared 29 findings with none added, leaving 4,602. Recheck timing comparability before drawing performance conclusions.
- Integrated local checks passed formatting, strict workspace Clippy, 2,519 library tests across 26 packages, the language suite (241 unit, 30 compile cases, 17 contracts) and 1,785 replay captures with wrong-answer controls.
- Remote checks at 2026-12-13 10:40 UTC across 69 linked PR heads show 33 successful, 33 failed and 3 still running. A checkpoint push carries no independent PR verdict.
- [CI on #801](https://github.com/idiomatic-sh/idiomatic/actions/runs/49095520889) reported architecture violations and a confirmed timing regression in `sdk.validate.dispatch`. Across ten pairs, median wall time rose from 111.0 to 166.4 µs and thread CPU from 111.8 to 167.2 µs. The operation and its point report the same event. Isolate the cause after architecture cleanup and keep the gate unchanged.
- Continue removing remaining architecture violations and verifying replay attribution. The full-program profile, Agy’s three trials and workload comparisons remain gated. Shared behavioral test enforcement is tracked separately.

### Provider file readers and replay comparability at 977a7891e

| Scope | Before | Remaining | Removed |
|---|---:|---:|---:|
| languages/adapters/css | 88 | 23 | 65 |
| languages/adapters/go | 189 | 188 | 1 |
| languages/adapters/html | 88 | 11 | 77 |
| languages/adapters/json | 54 | 6 | 48 |
| languages/adapters/markdown | 74 | 6 | 68 |
| languages/adapters/python | 235 | 234 | 1 |
| languages/adapters/toml | 117 | 31 | 86 |

- Walk and project are separate contracts. The same provider builders serve linking and registration. File operations, parsers and relation readers receive their implementations when the walk is built. Project readers receive their own dependencies. CSS, HTML, JSON, Markdown and TOML use the selected view to open files and read relations. Go receives a source reader alongside its existing grammar and ordering services.
- CSS node and URL readers declare the syntax operations they need. The file view implements them. This removes the cycle between grammar definitions and file reading. JSON and TOML bind their output writers before traversing syntax. Python checks a try statement against the token buffer already stored on its walker.
- Tests exercise substituted readers and paired measurements. Coverage includes JSON object and array floats, HTML base resolution, CSS URL forms, Markdown token recording and TOML project receipts. The numbered, point and route checks passed for all seven source-reader providers. In Python, both `linked_with_settings` and `register_with_settings` call `build_walk` and `build_project`. This batch moved one syntax check onto the walker. Python still has 234 findings. Stable point identities preserve comparability with previous captures.
- The [original #800 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49090570283/job/151005974670) reported 214 timing failures. Appending six decoding rows to four existing lowering answers invalidated 204 comparisons. Isolating the decoding inputs and answers restored 204 of 204 comparisons across 621 scopes against #799. Four TypeScript npm timing reports remain open and the truncated log leaves six reports unidentified. The [new #800 run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49095381202) was manually dispatched at `f3c4aa205` after the push showed no automatic check. A manual product run does not establish PR timing parity.
- [PR #801](https://github.com/idiomatic-sh/idiomatic/pull/801) publishes the shared source-reader change on #800. Its parent-relative scan cleared eight findings with zero additions, leaving 4,739. The separate published branch passed 2,485 library tests, 26 compile cases, 17 contract tests and 1,777 replay captures with wrong-answer controls. Claude Opus reviewed the provider diff and the #800 correction.
- Local verification passed formatting, strict workspace Clippy, 2,515 library tests across 26 packages, the language suite (241 unit, 30 compile cases, 17 contracts) and 1,784 replay captures with wrong-answer controls. Library totals include the language unit tests.
- [Remote checks](https://github.com/idiomatic-sh/idiomatic/actions/runs/49095520889) at 2026-12-13 09:58 UTC on 67 linked PR heads show 33 successful, 32 failed and 2 still running. A pushed integration branch is separate from a reviewed PR and its CI verdict.
- Next, address the remaining service operations and concrete service ownership violations. Of the 1,490 service operations in 254 files, 378 are in operators and 296 in the engine. Python and Go account for 227 of the 359 construction findings. Keep full-program profiling, Agy’s three experiments and performance comparisons on hold until the full architecture scan is clean. Shared behavioral contract enforcement remains tracked separately.

### Screen analysis, worker lifetimes, ordered operations and storage at 077c62365

| Scope | Before | Remaining | Removed |
|---|---:|---:|---:|
| engine | 453 | 405 | 48 |
| kernel/operators | 517 | 444 | 73 |
| kernel/table/adapters/store | 189 | 21 | 168 |

- Screening uses the selected exact analysis through the same public contract as the production implementation. Tests check metadata dispatch and the distinction between indexed and unindexed facts.
- CLI and SDK composition select a worker factory for scan and cross-file use. The factory opens a table store on the owning thread. Worker data retains its store for the request. A focused test checks that publishing an empty table returns its allocation to the store and that replacing an owned result releases its handle.
- A separate Divan workload checks two requests with fixed expected symbols, rank and answer location before measuring repeated requests. This checks method coverage and reuse. It adds no saved repository capture.
- An intermediate scan found a cycle between catalog items and their kernel owner. Moving the concrete implementations to the kernel removed the reverse dependency. A width mismatch in ordered keys now has a focused test.
- [PR #800](https://github.com/idiomatic-sh/idiomatic/pull/800) is a separate published step on #799. Its full local scan cleared 47 findings with zero additions, leaving 4,747. Its 2,485 library tests and 1,777 captures with wrong-answer controls passed. Claude Opus passed its cumulative code review at `88eb4c96c`.
- Local verification passed formatting, strict workspace Clippy, 2,510 library tests across 26 packages, the language suite (241 unit, 30 compile cases, 17 contracts) and 1,784 replay captures with wrong-answer controls. Library totals include the language unit tests.
- Remote checks at 2026-12-13 09:27 UTC on 66 linked PR heads show 33 successful, 32 failed and 1 still running. A pushed integration branch is separate from a reviewed PR and its CI verdict.

**Language contracts.** All nine adapters implement one `WalkUseCase` and one `ProjectUseCase`. The file walk owns file visits and lazy fills. The project reader handles project information and manifests. Python's direct link and registration paths use the same two builders and pass through the selected instruments. The Ryo contract, language and language-crate spec descriptions now agree with the existing rules. All three scoped Tastemaker validations passed. A comparison of 126 TOML definitions found no changes to behavior after excluding documentation and version pins.

**What failed during integration.** A live scan read an incomplete edit and returned unknown results. It was excluded from the totals. The next scan caught cycles, mixed interfaces and missing method coverage. Review also caught a blanket factory implementation. Later checks exposed the overly broad public store aliases. The final table compares the verified tree directly with the previous baseline. The first new publication test expected a zero-row allocation to disappear. It now checks that the pool reuses the allocation and that a replacement drops a previous owned result.

**Worker boundaries.** A store retains the pool budget guard privately until it drops. Both edge test targets compile against the actual store selected through `ScanEnv`. They fail if worker-local stores, tables, readers, writers, fillers, shapes, validated fills, distinct keys or borrowed pieces become sendable. Packed output and sealed answers must remain transferable. A recording test checks exactly one `operators.worker.open` event on the creating thread.

**Review and rollout.** Opus caught the blanket worker factory, an incomplete public screen contract and thread checks that could fail for the wrong reason. The integration changes address those findings. The worker builders in CLI and SDK remain separate and require continued parity checks. The worker checkpoint is ahead of the PR stack and still needs issue-level publication, cumulative review and remote CI. Timings and memory targets remain unverified. Continue workspace cleanup before profiling.

**Store follow-up.** Opus passed the pool revisions at `077c62365`. External pool implementations can use standard conversions to supply, mutate and reclaim columns. Store tests exercise a counting pool and prove that a key iterator clone keeps the scratch allocation alive until the last handle drops, after which the worker can reclaim it. The new scratch workload uses 64 and 256 entries. The pool clears the length on both checkout and return. No historical comparison is claimed for these new subjects.

**Remote failures and next action.** [#799 Linux Ryo job](https://github.com/idiomatic-sh/idiomatic/actions/runs/49088063352/job/150998143278) failed. The log includes architecture and ignore diagnostics, plus 12 distinct timing alerts over four operations. The screen prepare point on Django and Python's disabled compiler feature fill, invalid pip manifest and comment walk crossed the paired threshold in both five-pair windows. Some measurements cover the same invocation at the operation and point levels. Preserve the pairs, investigate the first failing stack head and reproduce before assigning cause. [#800](https://github.com/idiomatic-sh/idiomatic/actions/runs/49090570283) has its own run. Do not change thresholds or promote a local result to a CI pass.

**Remaining architecture work.** The workspace has 1,496 exposed service operations across 255 files. The largest groups are operators (444 findings across rules), engine (405), Python (235), plan (233) and the language interface (217). Store has 18 exposed operations and three missing concrete service implementations left. Those findings predate this batch. Keep profiling, baseline runs and Agy’s three performance changes on hold until the whole architecture check passes.

### Operator selection, Python projections, expansion and query codecs at ae997b32f

| Scope | Before | Remaining | Removed |
|---|---:|---:|---:|
| kernel/operators | 581 | 517 | 64 |
| kernel/plan | 263 | 233 | 30 |
| languages/adapters/python | 301 | 235 | 66 |
| workflows/query | 204 | 96 | 108 |

- All nine language adapters implement the same two contracts. Python's direct link and registrar each assemble one file walk and one project reader. Tests replace the name provider, check both formatting syntaxes and check that syntax reads leave lazy model construction untouched.
- The catalog and comparison binder provide the operator and scalar selections used by the kernel. Tests exercise mismatched operator identity, selected glob-list dispatch and a shared pattern spelling under two meanings.
- The plan root selects argument, parser, text and call builders. The decoding replay compares independent expectations across four corpora. Query frame reads and writes each have a separate replay.
- The first combined scan introduced 90 findings. Later checks caught dependency cycles, missing role coverage and unexercised methods. The table above counts the final scan only.
- Local verification passed formatting, strict workspace Clippy, 2,502 library tests across 26 packages, the language suite (241 unit, 30 compile cases, 17 contracts) and 1,784 replay captures with wrong-answer controls. Library totals include the language unit tests.
- Remote checks at 2026-12-13 08:48 UTC on 65 linked PR heads show 33 successful, 31 failed and #799 running. A pushed integration branch is separate from a reviewed PR and its CI verdict.

**Published separately.** [#799](https://github.com/idiomatic-sh/idiomatic/pull/799) follows #798 on stack #781. It cleared 69 findings against its parent and added none, leaving 4,794 on that branch. Its local checks passed 2,483 workspace library tests, seven operator allocation tests, 17 operator contracts, 23 doctests, three CLI smoke tests and 1,773 replays with wrong-answer controls. Opus passed the final operator follow-up. The [remote run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49088063352) is a separate gate.

**Integration fixes.** Opus identified an ignored name provider in Python, a layer dependency in the query codec and missing substitution tests in expansion. The provider now receives the selected name policy at the tested projections. The plan and query suites exercise alternate implementations. A relation number that cannot fit the pack format previously saturated to the maximum value. Encoding now fails before publication and tests require no cache file. The decoder also rejects a second ordinal for an existing relation. Nested encoding points now report a failed outcome on invalid input. The standard v1 fixture is unchanged.

**Remaining work.** The largest group is 1,711 exposed service operations across 273 files, including 1,184 free functions and 527 inherent methods. Start with the operator worker lifecycle and the engine screen evaluator. The Python projections covered here are a subset of the provider. Numeric literals and other semantic bindings remain to be checked. Publish and verify the plan, query and Python work as separate issues. Continue addressing the service contracts in operators and engine and root wiring in the providers. Resolve failed remote checks and finish a clean full workspace scan before profiling. The three Agy lifts and interface-wide behavior test rollout remain queued.

**Replay expectations.** The cold and warm query cases check the fixed v1 address in `tests/fixtures/load/persisted/key.txt` and the exact contents of `frame.capture`. A loader-scoped version label constrains the byte width. Frame and payload share that representation. Python tests pin the annotation node kinds, spans and IDs and check missing segments on both complete and incomplete input.

**Review limits.** Opus passed the plan review and the final Python and query follow-ups. The Python runner reports the five formatting inputs under separate case names. The query replay pins the standard v1 digest. Alternate versions currently have key-separation checks without an independent fixed digest.

**CI failures.** [#798](https://github.com/idiomatic-sh/idiomatic/actions/runs/49083703990) failed in the Linux Ryo job with architecture diagnostics, including service selections outside the composition root. The job log included resolved findings and in-source ignores as well as open findings. Use the independent full scan for counts. Earlier timing failures in #796 and #797 are still open.

### Language worker and project composition at 738e9bafc

| Scope | Before | Remaining | Removed |
|---|---:|---:|---:|
| languages/adapters/python | 662 | 301 | 361 |
| languages/adapters/typescript | 270 | 75 | 195 |
| languages/adapters/rust | 239 | 81 | 158 |
| languages/interface | 236 | 217 | 19 |
| languages/adapters/css | 89 | 88 | 1 |
| languages/adapters/go | 190 | 189 | 1 |
| languages/adapters/html | 89 | 88 | 1 |
| languages/adapters/json | 55 | 54 | 1 |
| languages/adapters/markdown | 75 | 74 | 1 |
| languages/adapters/toml | 118 | 117 | 1 |

| Work | Evidence |
|---|---|
| Two entry points | All nine language registrations wire file walks and project classification. Python uses the same two builders for direct linking and registration. CLI tests cover source paths, manifests and lookalikes on the selected recorder. A malformed byte triggers a nonempty diagnostic batch and exactly one root recording in each of the eight shared writers. Rust uses its own syntax tree. |
| Dependency selection | Tests substitute policies for token lookup, flow words, key refusal, name completion, note assignment and diagnostic IDs. The test codec emits IDs 700 and 701. Tests also check the default encoding, metadata and order. The shared `DiagnosticRows` interface replaces the duplicate `Connection::syntax_error_rows` method, including fixtures and the connection benchmark. External callers must use the new writer. |
| Provider checks | Python verifies nine linked measurements with an independent recorder for file trees. TypeScript selects numeric projection through its syntax reader and uses the selected cell encoding for both diagnostic streams. Tests check worker events and that writer events stay off the separate tree recorder. Rust adds six reader attribution checks. |
| Scan corrections | A broad Python Node bound matched unrelated syntax data in other crates. The narrower NodeLookup contract removed the collision. The next scan flagged a raw stream argument, file length and a missing constructor reason. The first writer change split the interface into unrelated contracts. The walk root now selects the raw grammar for both segment and field readers. The grammar specifies its associated writer and the constructor binds the worker and lending stream. No rules or limits changed. |
| Replay correction | Moving the connection benchmark onto the measured writer made the audit reject an unexpected diagnostic batch for Django, Dagster, VS Code and Ruff. Independent decoding of each SHA-checked input showed exactly one Diagnose event in the final file, at file index 7, 9, 11 and 5 respectively. Each manifest now requires one nested call with one row during the connection replay. The saved inputs and expected output files are unchanged. All 93 shared language captures passed again. |
| Local verification | Formatting and strict workspace Clippy passed. All 2,496 workspace library tests passed, including 241 language library tests. Also passed 30 compile cases, 17 language contracts and 1,778 replay captures with wrong-answer controls. The replay gate test suites also passed 76 tests and seven subtests. These runs check selected behavior and recording. Full workload parity and heap attribution remain open. |
| Review | Opus requested changes on the integration branch. Addressed untested shared policies, TypeScript numeric selection, diagnostic routing, Rust dispatch, and direct calls in Python readers. Open work includes static Python token and source projections, concrete PythonSemantics bindings, Rust numeric writer selection, TypeScript carrier selection, HTML and TOML test builders and more substitution tests. Opus passed the follow-up at `738e9bafc` and recommended adding a substitute Python raw grammar and configuring the test tree separately through the registry. The integration branch has no overall sign-off. |
| Published | [#798](https://github.com/idiomatic-sh/idiomatic/pull/798) retains the selected reader and leaves scan dispatch in the engine. Its comparison against #797 removed five findings with zero additions, from 4,868 to 4,863. The fresh-reader benchmark retains its twelve opens. Opus passed the PR. Local checks included 2,480 library tests, 62 contracts, 14 workflow scenarios, seven CLI cases, three smoke checks and 440 replay controls. |
| CI at 2026-12-13 08:07 UTC | Verified the heads and latest check runs for all 64 members of stack #781. 33 passed, 30 failed and 1 in progress. [#796](https://github.com/idiomatic-sh/idiomatic/actions/runs/49078711570) failed two Django query entry timing comparisons. [#797](https://github.com/idiomatic-sh/idiomatic/actions/runs/49080417246) failed four SDK report writer timing comparisons. [#798](https://github.com/idiomatic-sh/idiomatic/actions/runs/49083703990) status was `in_progress`. No threshold changes. |
| Next | Work through the outstanding provider and shared service findings, then verify every crate and resolve CI failures before profiling. Publish cohesive issues separately from this integration checkpoint and review each PR with Opus. |

### Injected relation readers

| Work | Evidence |
|---|---|
| Shared contract | Whole and keyed fills borrow readers selected by the root. A compile test rejects a missing reader, alongside checks for a missing keyed implementation and the wrong file view. All 235 interface unit tests, 30 compile cases and 17 contracts passed. The key replay obtains the declared columns through the selected reader. |
| TypeScript | The linked walk now checks the exact module specifier and byte range, with recorder events for extraction and three name writers. Replacing the syntax reader changes parameter counts, import notes and the import flag on a require call. Direct extraction agrees with decoded notes for ordinary TypeScript. The embedded fixture still checks Vue offsets. 64 library tests and 99 replay cases passed. |
| Python | The root selects readers for twelve relation items. Whole and keyed lookup scopes use the same path traversal. Two dictionary layouts exercise the keyed reader. Standalone tests verify annotation qualification and builtin word selection. The model builder still chooses its own interning policy. |
| Migration | The first combined scan at `0df7afbca` found 4,092 issues. A service trait called Node caused 45 accidental matches to syntax data. A narrower NodeIdentity contract removed the collision. At `fb27abe6d`, 4,025 remained, including seven new dependency cycle findings and two new collaborator parameters in Python. The next scan at `3c9f94ecf` reached 4,010 with no additions relative to `e30977526`. The replay audit still rejected the change. |
| Replay regression | Moving builtin emission into lexical facts kept the old measurement name, but the harness rejected `rows.builtin_versions` because it entered the wrong source file. Restoring the measured writer to qualification and injecting its name policy fixed the owner check. Python passed all 2,640 replay checks including 192 wrong-answer controls with unchanged captures. |
| Python model | The provider chooses the model builder once and supplies it to the walk and to the lexical, binding and keyed readers. Each reader takes passive file data. Flow and keyed readers can request their own model passes without going through lexical policy. Five other items still use the builder on the file. They share the same flags for completed passes, so their builders must stay consistent. Rust checks the instrument type, but it cannot establish identity of those instances. |
| Regression checks | Two sources exercise individual reference IDs before any whole-file resolution. Each occurrence enters the keyed writer once and returns at most one row. Combined keyed columns must match the later whole-file result. Lexical work must stay cached, and the full resolution pass must wait for the whole-file request. |
| Review | Opus requested changes to the lazy callback, builtin attribution tests, flow reader dependencies, fixture counter and keyed assertions. It passed the revised cumulative Python change at `59f7836a5`. Tastemaker then rejected the copied columns in the comparison helper. At `c3102259b` it compares the original buffers in place. Opus questioned empty keys in the isolated diff, then passed the change with the caller included because the fixtures require at least one resolved reference. A direct substitution test on the worker's model reader and finishing migration of the five file-based readers remain follow-ups. |
| Local verification | At `c3102259b`, formatting and strict workspace Clippy passed. The workspace passed 2,485 library tests, including 105 in Python. All 30 compile cases, 17 language contracts, Python conformance, five Python point tests and the audit of 1,778 captures with wrong-answer controls passed. A stale Cargo build script used a deleted worktree path on an earlier attempt. Rebuilding the CLI build script in the current checkout cleared it. |
| Published | [#797](https://github.com/idiomatic-sh/idiomatic/pull/797) wires the document grammar at the CLI and SDK run and validate roots. The published comparison removed 57 RyoQL findings from #796, taking the published tree from 4,925 to 4,868. No additions. Opus approved. Local checks included 542 unit tests and 109 replay checks. |

### Worker-bound relation dispatch

| Scope | Evidence |
|---|---|
| Wiring | Both Python entry points call the same walk and project builders. The Python fixtures now use those builders too. Eight adapters derive reader bounds from their relation lists. Rust retains its own typed file view and shares the selected reader with its writers. The provider composition roots select the internal dispatcher and catalog. The CLI and SDK supply the instruments. |
| Regression tests | A replacement walk changes the returned rows, including supported keys and unsupported-key fallback. The caller and item use separate test recorders to catch misattribution. Rust verifies traversal and cell conversion with a substitute reader. Two compile-failure cases reject a missing keyed implementation and a mismatched borrowed view. Python checks populated flow rows before forcing an incomplete analysis. |
| Published | [#794](https://github.com/idiomatic-sh/idiomatic/pull/794) removed 26 against #793, reaching 4,977. [#795](https://github.com/idiomatic-sh/idiomatic/pull/795) removed 52 against #794, reaching 4,925. Neither scan added findings. Both had passing Opus reviews. The initial #794 title failed Commitizen. The corrected title triggered a fresh run. |
| Correctness | [#796](https://github.com/idiomatic-sh/idiomatic/pull/796) fixes a failure discovered by running the same source-location query for all nine languages. HTML creates implied nodes without source bytes. The native projection now omits the exact missing-span sentinel even for count-only queries. Invalid real offsets still fail. The CLI regression checks the affected file. The operator test independently checks counts and invalid offsets. 659 operator and 52 CLI tests, 48 contracts, 113 replay checks and Opus passed. The production change left the full scan at 4,925. |
| Integrated tests | Strict workspace Clippy, 2,484 library tests, 29 compile cases and 17 language contracts passed on the worker snapshot at `d363e0682`. The Rust fixture now uses atomic counters and propagates a missing sample. The test exercises traversal in each of the five injected writers, source spans and diagnostics. Opus passed `d363e0682` after the extra substitution checks. At `c6dc33861`, all 101 Rust tests, strict Rust Clippy and workspace formatting passed after the fixture updates. |
| Replay verification | The isolated worker snapshot passed all 1,778 replay captures and wrong-answer controls. One earlier concurrent audit encountered an incomplete Python edit. The isolated audit and the subsequent Python suite were run independently. |
| Earlier CI snapshot | At 07:33 UTC on December 13, I checked all 63 PR heads on stack 781 through #797. 33 passed, 28 failed and two were running (#796 and #797). [#794](https://github.com/idiomatic-sh/idiomatic/actions/runs/49077247670/job/150964146546) and [#795](https://github.com/idiomatic-sh/idiomatic/actions/runs/49077628515/job/150965255869) reported architecture errors including concrete services selected outside composition. The Ryo timing gate reported 26 regressions on [#791](https://github.com/idiomatic-sh/idiomatic/actions/runs/49074726999/job/150956059215), 124 on [#792](https://github.com/idiomatic-sh/idiomatic/actions/runs/49075555307/job/150958710823) and 48 on [#793](https://github.com/idiomatic-sh/idiomatic/actions/runs/49075872455/job/150959725006). Architecture violations also remain. Multiple measurements can concern a single operation. Leave these failures open until resolved. |
| Next | Keep clearing the architecture findings and checking replay behavior. Profiling and optimization remain paused. |

### Previous integration at aa688c975


| Work | Evidence and remaining checks |
|---|---|
| Shared walk | All nine providers lend their parse. The numbered reader receives the registered file source. The same provider now answers completeness, fill completeness, named relations and notes. The standalone scan at `1dfb848f0` removed 14 with no additions. |
| Contracts and generators | Contract 0.8.5, language 0.5.16 and language-crate 0.3.5 generate the same handoff. The reader tests compare two different walk configurations, direct and registered metadata, and recorder counts. Both missing-method compile failures still fire. The connection replay now renders through the bound visitor. |
| Rust | [#791](https://github.com/idiomatic-sh/idiomatic/pull/791) removed 230 against #790 with no additions, including 26 beyond earlier integration work. Combined Cargo requests share one ownership index and one manifest numbering pass. The local Rust branch passed 101 unit tests, eight point tests, six contracts and 83 replays. |
| Python | Composition selects the schedule, frames, reaching definitions, lexical and resolution passes. An incomplete schedule test checks frame closure. The first integrated scan identified three new parameter findings for an associated `Index`. The implementation now uses the shared `FlowModel` data type for both creation and lookup. |
| RyoQL | The parser receives the document reader at composition. Replacement tests cover statement and token readers. A separate module replay checks the fragment path, and the original syntax point still surrounds alternate readers. Moving validation benchmark bindings removed four import cycles caught only by a full scan. |

**Local checks.** At [`931fd51fd`](https://github.com/idiomatic-sh/idiomatic/commit/931fd51fd), formatting, strict all-target workspace Clippy, 2,481 library tests, 17 language contracts and the compile-fail suite passed. The replay audit verified 1,778 captures with wrong-answer controls. All 347 Tastemaker definitions validated. The subsequent [Python changes](https://github.com/idiomatic-sh/idiomatic/compare/931fd51fd...aa688c975) passed strict Python Clippy, 105 library tests and 2,640 conformance checks including 192 rejected wrong answers. The full suite count belongs to the earlier revision.

**Published checks.** At 06:17 UTC on December 13, stack #781 held 59 PRs through [#793](https://github.com/idiomatic-sh/idiomatic/pull/793). Runs on the published commits show 33 successful, 23 failed and three in progress for [#791](https://github.com/idiomatic-sh/idiomatic/actions/runs/49074726999), [#792](https://github.com/idiomatic-sh/idiomatic/actions/runs/49075555307) and [#793](https://github.com/idiomatic-sh/idiomatic/actions/runs/49075872455). This includes manual checks for [#782](https://github.com/idiomatic-sh/idiomatic/actions/runs/49061567693), [#787](https://github.com/idiomatic-sh/idiomatic/actions/runs/49069370718) and [#788](https://github.com/idiomatic-sh/idiomatic/actions/runs/49069373063). All three failed. #787 through #790 failed architecture. Timing also failed on #788 for scheduler ownership, [#789](https://github.com/idiomatic-sh/idiomatic/actions/runs/49069359016) for the Python PEP 621 reader and [#790](https://github.com/idiomatic-sh/idiomatic/actions/runs/49070287076) for 166 comparisons including Python literal properties and query pack keys. Leave all gates in place.

**PR comparisons.** On the published lineage, local full scans went from 5,441 at #790 to 5,211 at [#791](https://github.com/idiomatic-sh/idiomatic/pull/791), 5,087 at [#792](https://github.com/idiomatic-sh/idiomatic/pull/792) and 5,003 at [#793](https://github.com/idiomatic-sh/idiomatic/pull/793). Each comparison had zero additions. The integration branch includes additional work on shared readers, operators, the SDK and RyoQL. Its 4,541 count predates the final substitution and contract changes in #793. Compare against the parent of each series separately.

**Review follow-ups.** All three PRs received Opus review with revisions requested. Track alternate alias input validation, independent lexical visitor selection and nonlocal routing on #793. Opus identified the reader's initial concrete binding, duplicated benchmark setup and missing route checks. The generic reader now accepts `FileSources`, the screen benchmark owns its actual corpus, and the public borrowed binding remains available for direct use. The parity test covers metadata and named status. Row output, rendering and keyed fallback need their own substitution tests in the generated fill work. Shared borrowed shape, table, file and expansion services remain to migrate. The Python builder still has a type equality constraint from the portless fill macro.

**Follow-up.** The worker-bound dispatch batch above addresses the six shared macro sites, 19 provider macro sites and four static contract operations. The HTML defect has a separate fix in #796. The remaining architecture migration still precedes profiling.

### Operator review and integration

[The shared operator bindings](https://github.com/idiomatic-sh/idiomatic/commit/5c363d208) make the kernel responsible for both shape selection and execution. The CLI and SDK supply clones of one scalar selection to binding, execution and the stop policy. Rust enforces the selection type. Each root must still preserve the selected configuration across clones. A stateful replacement test observes calls through shared state. The constructor benchmark `prepare_new` now gets its catalog from the kernel. Its old and new timings cover different construction work. Do not claim a performance gain from that comparison.

Opus questioned whether dynamic patterns should be cached by their selected name. Replacing the requested name with the selected name broke the chained remapping test, so retain the original key. A separate test exposed an actual inconsistency. The list binder rejected substitution of a scalar pattern for `GlobAny`, while execution accepted it. [The fix](https://github.com/idiomatic-sh/idiomatic/commit/b4919c78e) validates the calling convention at shared selection. The stop policy falls through so execution can report the binding error. The CLI and SDK use the existing default scalar mapping.

At `b4919c78e`, formatting, strict workspace Clippy, 2,476 library tests and all 1,774 saved replays with wrong-answer controls passed. The full TM check still reports 4,846 findings in 22 crates with zero additions or removals from `4f53d6337`. The [following test-only change](https://github.com/idiomatic-sh/idiomatic/commit/9dac334a1) makes the shape-routing comparison explicit and proves the stop policy consulted the selection. Its operator run passed strict Clippy, 659 unit tests, seven allocation tests, 16 contracts, 23 doctests and 152 replay checks with negative controls.

### Language and worker integration history

| Revision or PR | Verified locally | Still open |
|---|---|---|
| [#789](https://github.com/idiomatic-sh/idiomatic/pull/789) | Common provider root checks passed for all nine adapters. The full branch still has 5,587 findings. | Track the PR run separately from local integration. |
| [#790](https://github.com/idiomatic-sh/idiomatic/pull/790) | Python module and embedded annotation projection selection reduced the full scan from 5,587 to 5,441 with no additions. Opus passed. 105 unit tests, seven integration tests, one doctest and 192 replay checks passed. | The rest of the language work is on the checkpoint branch. |
| Rust issue branch at `0ed5a5bc6` | 5,441 to 5,237, no additions. | Opus requested review of the remaining target batch kit, direct path calls, substitution tests and obsolete comments. No PR yet. |
| `a79fce8a5` | Coverage, spelling and vocabulary take the selected walk instance. 4,953 to 4,924, no additions. 234 SDK unit tests, 17 contracts and the compile-time suite passed. | File-dependent metadata and generated fills still need work. |
| `0563976e9` | The TypeScript root selects package, link and catalog behavior. 4,924 to 4,915 with no additions. Opus passed the TypeScript change. The walk regression also verifies capability filtering, fixed names and spelling during a visit. | The adapter numbers below predate the receiver rules. |
| Language checks through `cc05bf3b2` | 1,770 saved replays and wrong-answer controls passed on the language batch. The CLI registry test verifies one nested kind enumeration per linked walk on the supplied recorder. A separate TypeScript test checks nested field enumeration at both entry points. | The verification of the language batch excludes subsequent operator and reader changes. |
| `046458dc0` | Typed reader opening cleared five findings. Four TypeScript test imports and a missing direct replay for the obsolete scan callback added five, leaving 4,915. | The trace is now local to the root tests. The engine now calls its existing lender directly. Check the follow-up full scan and prove one typed reader is reused across files. |
| `f0db5f9a7` | Strict workspace Clippy passed during integration. Isolated checks for the operator update passed 1,424 library tests across nine packages. | Opus found that preparation and execution could select different operators. Share that selection, test scalar substitutions on kernel and stop paths, and verify compile-fail coverage. |
| RyoQL at `3262388a9` | Integrated the checker bindings with the operator constructors. The isolated change passed 118 unit tests and 3,792 replay checks. | Verify the combined branch after resolving composition changes. |

### Receiver baseline before migration

At [`cbb067df0`](https://github.com/idiomatic-sh/idiomatic/commit/cbb067df0), the pre-migration full check found **4,953 findings across 23 crates**. All 4,910 earlier findings remain. Two new rules add exactly 43. The shared trait check covers handwritten operations. The provider check covers declarations that expand into operations. All 347 Ryo definitions validated and the repository root passed. Opus reviewed the rules. Aliases, indirect bounds and arbitrary macro expansions still require compiler and behavioral checks.

| Crate | contract-operation-receiver | provider-fill-receivers |
|---|---:|---:|
| Language interface | 10 | 6 |
| Operators | 4 | 0 |
| TypeScript | 3 | 2 |
| Rust | 1 | 2 |
| Python | 0 | 3 |
| CSS, Go, HTML, JSON, Markdown and TOML, each | 0 | 2 |
| Total | 18 | 25 |

**Prior batch.** At [`6477f7e22`](https://github.com/idiomatic-sh/idiomatic/commit/6477f7e22), the full Ryo check returned **4,910 findings across 23 crates**. Relative to `09ba51231`, 677 cleared and zero appeared when comparing rule, path and message with multiplicity. The gate remains closed. The preceding full check on `afd145948` found 4,917. At `6477f7e22`, 2,470 library tests, 1,770 replay captures with wrong-answer controls, formatting and strict all-target Clippy passed.

| Rule | Open |
|---|---:|
| service-operations-on-traits | 1,973 |
| component-construction-at-root | 1,835 |
| concrete-service-implementation | 254 |
| no-collaborator-params | 225 |
| no-operation-dependency-params | 191 |
| role-construction-at-root | 186 |
| service-constructor-kit | 174 |
| no-ignored-port-params | 63 |
| no-unwrap-or-default | 9 |

| Work | Local evidence | Remaining work |
|---|---|---|
| Common language roots | All nine directories receive `provider-composition` through `language-crate`. The initial check found ten violations across CSS, JSON, Markdown, Python and TOML. All nine now pass. Direct linking and registration each build and forward both WalkUseCase and ProjectUseCase. | A passing structural check cannot prove the selected implementations behave correctly. Verify injected replacements on both routes. |
| Generator and rule follow-up | On `c51237861`, all 345 definitions validate and all nine roots still pass the focused check. Scenarios cover shadowing, lookalike macros and discarded results. Three rendered contract cases ran against the real language interface using a partial demo provider. | The demo still supplies file, filler and syntax domain code. The full scan on `6477f7e22` includes these template and rule changes. |
| Python | 1,260 to 1,114. One selected projection handles modules and embedded annotations. A substitute projection observes both calls. | Continue with nested services. |
| Rust | 571 to 367. The project root selects Cargo discovery and resolution. The walk owns syntax and note services. The three new diagnostics at `e66b9f9a2` cleared. | Continue with the shared fill boundary and nested vocabulary services. |
| Go | 448 to 194. The root supplies syntax projections, module readers and field classification. | Continue with remaining nested services. |
| TypeScript | 516 to 443. The provider selects measured readers at construction for both eager and lazy source reads. The real adapter trace and distinct-reader factory test rejected a missing lazy recorder and swapped readers respectively. All 1,079 scoped audit checks passed with unchanged captures. | Typed connection and fill operations still need shared changes. |
| Shared fill boundary | Static fill items and the connection still accept per-call dependencies. | Prove shared TM checks first, record counts, then migrate through the shared contracts. Avoid separate language dispatch wrappers. |
| Collaborator identity | Same-module record resolution removed three false positives on `Fields`. Import, conditional declaration and shadowing controls preserve the trait checks. | Three conditional-derive controls failed before the follow-up fix and passed afterward. Block-local functions and imported names remain conservative. |
| Worker wiring | [#787](https://github.com/idiomatic-sh/idiomatic/pull/787) includes the panic recovery regression and restores scans inside the timed pass. Opus reviewed both changes. At `d15d8afa6`, 2,469 library tests, 1,769 replays and all 1,549 parent comparisons passed. The integration branch adds Go’s `fields.walk` replay. | Track remote CI. Add a separate oversized-file unwind control. The current test covers reuse of a small-file arena. |

### Published checks

At 05:10 UTC on December 13, stack 781 held 56 PRs through #790. The PR-event snapshot showed 33 successful checks, 18 failures, two in progress and three missing (#782, #787, #788). At 05:16 UTC the root jobs on #789 and #790 and the two manual runs for #787 and #788 passed. Their Ryo jobs were still in progress. #785 and #786 both failed architecture checks. #785 also reported timing regressions, including the Rust and TypeScript manifest cases. Keep those failures open until verified against the parent.

At 05:00 UTC, [#789](https://github.com/idiomatic-sh/idiomatic/pull/789) extended stack 781 to 55. It covers the common language entry points. The five affected adapters passed 171 tests and 277 replay checks locally. The PR alone leaves 5,587 workspace findings. The lower integration counts include unpublished migrations. #787 and #788 were updated after a test dependency and a fixture path violated workspace boundaries. Manual checks 49069370718 and 49069373063 supplement missing PR runs. Verify the exact head and event before counting a pass.

For #466, #511, #561 and #615, shared fixture manifests changed the inputs of existing operations when siblings added data. Isolate sibling changes and recheck missing comparisons, including the six suspected CLI losses around #782. Keep the comparison gate intact.

At 04:40 UTC on December 13, the 54 PRs in stack 781 had 33 successful runs, 16 failures, four running and one missing pull-request run (#782) at the latest snapshot. [#785](https://github.com/idiomatic-sh/idiomatic/actions/runs/49065266917), [#786](https://github.com/idiomatic-sh/idiomatic/actions/runs/49066297996), [#787](https://github.com/idiomatic-sh/idiomatic/actions/runs/49067306373) and [#788](https://github.com/idiomatic-sh/idiomatic/actions/runs/49067753233) were running. [#784](https://github.com/idiomatic-sh/idiomatic/actions/runs/49061129317) lost 11 timing comparisons. Opus reviewed the explicit literal file mapping in [#786](https://github.com/idiomatic-sh/idiomatic/pull/786). Locally it restored all 1,549 comparisons, passed 585 CI tests and seven subtests and verified 383 affected-package captures with wrong-answer controls. The integration follow-up at `8bd04a0a7` also passed all 585 CI tests and seven subtests, preserving all 1,549 comparisons. The full scan at `d0489bb70` again found 4,910 diagnostics and no new ones relative to `09ba51231`. The rerun passed 62 TypeScript library tests, formatting and all 1,770 replay checks. The #788 follow-up adds trait and implementation shadowing controls and distinguishes a feature named cfg from a predicate. All 43 rule scenarios and 50 shared spec scenarios passed. EditorConfig and Taplo passed on the language delta. Track remote results independently.

### Earlier full scan

The previous local scan corresponding to [`09ba51231`](https://github.com/idiomatic-sh/idiomatic/commit/09ba51231) found **5,587 findings in 23 crates**. The gate is closed. Record each new total against the same scope. Never reduce coverage to reach zero.

| Tastemaker rule | Findings |
|---|---:|
| `component-construction-at-root` | 2,423 |
| `service-operations-on-traits` | 1,973 |
| `no-collaborator-params` | 255 |
| `concrete-service-implementation` | 254 |
| `no-operation-dependency-params` | 215 |
| `role-construction-at-root` | 207 |
| `service-constructor-kit` | 188 |
| `no-ignored-port-params` | 63 |
| `no-unwrap-or-default` | 9 |

At each integrated batch the coordinator records the revision for each result, verifies current GitHub runs against PR head commits and updates open decisions. The operator, provider and engine workers own their local tests and negative controls. The coordinator owns all other families, cross-branch integration and independent review. Count only integrated changes here.

## Evidence and next actions

| Workstream | Evidence | Next action and exit condition |
|---|---|---|
| Replay and profiling | At `38b034832`, all 1,769 replays and wrong-answer checks passed locally alongside 2,468 library tests and strict Clippy. The separate timing and heap prototypes are parked on remote checkpoint branches. | Maintain replay checks during migration. Resume profiling only after the full TM gate above passes. |
| Shared behavior tests | #240 covers 143 provider relation items. The compiled gates verified 51 adapters across 37 outbound ports and 78 collection members. The latter include 34 operators, 14 scalar functions, three Rust link readers, four CLI renderers and 23 manifest readers. | Keep the denominators separate. Complete the remaining family audit below and exercise omitted tests and wrong answers independently. |
| Unit regressions | #226 covers a dropped recorder, #298 checks reachable plan steps and #340 checks query projection. #354 tests Python note framing, truncation and trailing data on the real adapter. | Reconcile each defect with a failing test at its owner and prove the fix. Track missing tests independently from missing replays. |
| Expected outputs | #332 and #333 require pinned expected artifacts and complete named comparisons. #338 checks for lost comparisons against the PR base. | Audit the substance of each reference. Challenge values, errors and ordering with counts unchanged. A matching name alone proves no value comparison. |
| Dependency inversion (DIP) and injection (DI) | All 344 Ryo TM definition versions validated locally. #777 added `constructor-uses-inputs` and #778 added `role-construction-at-root`, raising Ryo from 342 to 344 and root from 285 to 287. The [updated scan](SERVICE-MIGRATION.md) reported 5,625 findings in 680 files on the frozen source, retaining all 5,158 prior findings. | Fix each crate against its recorded findings. Verify propagation with a distinctive recorder before claiming whole-program measurements. |
| Validation language resolution | Ryo source `b81b03e7c` removes one missing service and five exposed helpers. Full TM moved from 5,623 on #778 to 5,617 with no additions. Two earlier renderer fixes explain the difference from the frozen scan. CLI and SDK tests check declaration measurements on all four validation and refusal paths. The three affected suites, strict Clippy, 17 selected replays and 295 validation audit checks passed locally. | At `5fe38df9a` a local mutation replacing `self.language.declarations(request.named)` with `request.named` failed `validator_accepts_interchangeable_declaration_sources`. Restoring it passed. Verify the PR head remotely. [#778 CI](https://github.com/idiomatic-sh/idiomatic/actions/runs/49054435280) was pending at the local check. |
| Stack continuity | [Stack 781](https://github.com/idiomatic-sh/idiomatic/stack/781) has 50 linked PRs through #784. The original 609 heads matched the saved inventory. 561 superseded PRs were closed without merging. The three optimization drafts remain separate. | Keep one issue per PR and use remote checkpoints for work in progress. |
| Query edge | [#782](https://github.com/idiomatic-sh/idiomatic/pull/782) follows #779. Opus passed `d427551e7`. The isolated local run passed strict workspace Clippy, 816 library tests and 483 replays across six packages. The [first CI run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49060444163) failed root formatting. Opus passed the CLI fixture correction at `7498bfb47` and its eight replays passed again. | The SDK selects the BLAKE3 cache factory. The CLI chooses the cell reader and writer. Streamed output includes flushing in the clock. Buffered delivery runs afterward. |
| Byte-exact fixtures | The three Taplo corrections preserve the parsed TOML. 23 language fixtures now use the existing byte-exact capture convention. No contents, SHA-256 values or editor settings changed. Compared the complete output contract maps against #782. All 1,768 match. Local EditorConfig, Taplo and Rust formatting passed. | Keep physical capture names separate from language-visible input paths. Check remote CI against #782. |
| CI follow-up | [#784](https://github.com/idiomatic-sh/idiomatic/pull/784) passed remote root, Tastemaker and Asymptote checks. GitHub still referenced the initial #782 commit in its PR run after the CLI fixture correction. [Manual Ryo run](https://github.com/idiomatic-sh/idiomatic/actions/runs/49061567693) targets exactly `7498bfb47`. | Verify the Ryo job and gate separately. The manual workflow does not exercise the full PR comparison. Keep #783, the Asymptote release pin, off the Ryo stack. |
| Earlier worker evidence | At `8b331ae28` all 2,468 library tests and 1,768 replay checks passed. A focused test reproduced a lost symbol buffer on a missing tree. Worker recovery now also exercises a retry through the same language worker. | See the combined results below for the current replay inventory. |
| Integrated worker checkpoint | [0b675d3fc](https://github.com/idiomatic-sh/idiomatic/commit/0b675d3fc) passed EditorConfig, Rust formatting, strict all-target Clippy, 2,468 library tests and five standalone runner tests. All 1,769 replays passed with wrong-answer controls. The output inventory preserves all 1,768 contracts from #784 and adds the retained scratch case. A worker recovers after an abort and retries the same claimed file. | These are local checks. The retained scratch input uses fixed heap readings. Whole-program heap and CPU attribution remain open. |
| Integrated TM scan | The latest full scan resolved 15 findings relative to `476b94254` with no additions. All 344 project and 287 repository definition versions validated. | Clear the remaining findings. Report the full count and the delta separately. |
| Population wiring | The CLI and SDK roots select the builder through the typed population factory. A production factory test verifies substitution of the recording builder. The new factory and test import findings cleared. | Keep the substitution test in the library suite. |
| Collaborator parameters | The full scan checks exposed collaborators across fields, aliases, imports, reexports, readers and trait implementations. It reports 255 findings under this rule. | Resolve the reported dependencies and check new forms of exposure with negative controls. |
| Historical CI | Earlier failures include #234, #278, #319, #356, #418, #466, #511, #561 and #615. On #466, #511, #561 and #615 the base comparison rejected changed replay input sets. Matching operation names alone would hide this. | Keep exact input checks. The current branch retains the previous contracts. Diagnose earlier revisions separately. |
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
