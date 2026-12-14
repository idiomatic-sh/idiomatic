# Tastemaker feedback

Keep one entry per problem across projects. [Ryo's plan](PLAN.md) tracks the migration itself.

When a run exposes a problem, search here first. Update the matching entry in the same PR with the version, smallest example, impact and check that would prove success. Link the fix and record what actually ran. Skip uneventful runs.

## Bugs to fix immediately

Reproduce a broken guarantee and add a regression where the fault lives. Fix TM defects in TM and faulty project assets in their owning project. For a CLI fix, rerun the example on the published binary before marking it verified. For an asset fix, check a fresh scaffold and show that breaking it again fails.

| Problem | Reproduction and impact | Fix and verification |
|---|---|---|
| Generated benchmark and registration drift | After the worker lifetime change, a generated benchmark could still unpack a ready walk or time unvalidated workers. A successful TM render alone misses this type mismatch. | [Language template and nine mirrors](https://github.com/idiomatic-sh/idiomatic/commit/b5bce5c14) now bind the registered walk and check each worker before timing. On TM 0.1.6 an isolated registration extracted from a fresh render compiled and ran against the JSON provider. Recheck the complete generated benchmark once the request-only visitor lands. |
| Provider settings allowed but impossible to place | On TM 0.1.6 the Ryo public API rule allowed a settings module, while the closed language spec rejected the module and all four nested Python files. | [Language assets](specs/language.md) now place a single typed settings file when the domain needs configuration. The fixed and configured examples passed together. A same-named function, inline module, test-only record, hidden tuple and unrelated conversion fail. Repeat with a second provider name when changing discovery. |
| Explicit child selections skipped | TM 0.1.6 writes 20 of 47 files for the four selections in [Atlas](specs/workflow.md). It accepts the names and writes the module declarations but skips the selected child specs. | [TM #854](https://github.com/idiomatic-sh/idiomatic/pull/854) produced the full 47 locally. The deeper examples preserved edits and omitted unrequested siblings. On the candidate a second render preserved 280 files byte for byte, including 20 edited factories. Repeat the child selection and edit checks on the hosted release before closing. |
| Selected Rust modules unreachable | A root crate name could shadow its concept name. Parent declarations could also be absent for selected renderers, SDK concepts and workflow subconcepts. | [Domain](https://github.com/idiomatic-sh/idiomatic/pull/852), [edges](https://github.com/idiomatic-sh/idiomatic/pull/853) and [workflow](https://github.com/idiomatic-sh/idiomatic/pull/855) connect those modules. Removing three workflow declarations produced three findings. |
| Two templates write one path | On TM 0.1.4, compose two active templates for the same new file. Reversing declarations could change the generated interface silently. | [TM fix merged](https://github.com/idiomatic-sh/idiomatic/pull/809). Verified on [hosted 0.1.6](https://github.com/idiomatic-sh/idiomatic/releases/tag/idiomatic-sh-tastemaker-v0.1.6). On 0.1.4 the example wrote both an unrelated file and the disputed file. Normal and dry runs now identify both writers, return exit code 2 and write zero files. |
| Missing shared tests in a generated provider | On [the old Ryo templates](https://github.com/idiomatic-sh/idiomatic/pull/819), scaffold a language as below. TM 0.1.4 correctly reported missing shared checks for the syntax adapter and fake. | [Ryo template fix](https://github.com/idiomatic-sh/idiomatic/pull/820) verified locally. Both findings disappeared. Deleting the calls restored exactly two findings. Four filled-example tests passed. |
| Generated adapter test violates its runner contract | On the same provider, the generated `passes_contract` function calls the shared checker outside the required case runner. TM 0.1.4 reports `idiomatic.arch/test-shape`. | Ryo template fixed locally on TM 0.1.6. The adapter and fake now run local cases and call the shared checker in `succeeds`. Removing the checker calls restored both port findings. Deleting the adapter case call restored the runner finding. |
| Walk registered a missing fills factory | A fresh language referenced a reader that had no files. | A fresh walk now emits the module list, reader module, interface, factory, service and test. Removing the factory trips both the contract count and the service rule. The project use case omits this reader. |
| CLI timings and empty concept lists | The CLI timing test lacked three required helpers. A domain or adapter with no children received a comment-only `concepts.rs`. | Corrected both scaffolds locally. On TM 0.1.6 the timing template matches and both domains omit the empty namespace. |
| Domain benchmark scaffold wrote nothing | On TM 0.1.6 the domain proof placements all had zero minimums and no subject scaffold. A generated crate had no tests or replay dispatch. | [Domain templates](specs/domain.md#executable-evidence) now emit the named subject, both suites and the replay module. Removing the target or claiming its file under a different Cargo target trips TM. A filled example passed both replay checks. |
| Allocation cases shared one process | Two ordinary Rust tests can start the process-wide profiler concurrently. | Each generated allocation case now runs in an isolated process. Eleven concurrent runs passed. Adding a heap allocation to one case failed only that case. |
| Provider conformance ignored replay selection | The provider template lacked the Cargo selector and a route to the replay suite. | [Provider dispatch](specs/language.md#replay-dispatch) now generates both. Deleting the selector or dispatch failed TM. The rule also rejects a discarded result and an unconditional fallback success. A filled CSS trial passed conformance and rejected a wrong classification. |
| Standalone allocation target failed Clippy | Fill the allocator slot, bind the provider support module and run Clippy on the generated harness-free test. The workspace denies `expect_used` in this entry point. | Generate the same explicit result assertion as the existing providers. With Ryo’s Clippy policy, the old target failed and the new one passed. The isolated DHAT example ran and an injected error failed the executable. |
| CLI and SDK templates failed their own implementation checks | Generated commands and entries implemented service ports with names missing the service suffix. CLI parser arguments were forwarded from the implementation, and the dispatcher passed callbacks through operation parameters. | Generate private command and entry services. The interface owns the parser arguments. The public factory matches the selected resource and prepares its clients. A two-operation substitution trial compiled with warnings denied and returned both expected results. |
| Generated output required a dynamic writer | The CLI scaffold passed a writer and an encoder service through ordinary operations. | The renderer receives a displayable, serializable answer. The isolated output checks covered JSON bytes, the final newline and distinct I/O failures. |
| Constructor checks depended on generic spelling | A generated service with a caller-selected instrument bound still failed when the parameter was named `D`. An unbound `I` could pass. | The scaffold asks for the actual trait and Ryo checks the supplied input’s bound. Native scenarios cover aliases, module-local parts, absent bounds and production versus test constructors. |
| A module name counted as a tested method | The Atlas benchmark passed when a module happened to share a method's name. Renaming the module changed the verdict without changing calls. | Require visible invocations. Follow the public entry to private service methods in the same crate. Both module spellings now pass for the same real call path. Bindings and bare references fail the native controls. |
| Provider templates disagreed with their examples | On [#848](https://github.com/idiomatic-sh/idiomatic/pull/848), TM 0.1.6 validated all 385 definitions. A fresh language still lacked benchmark declarations, shared tests, registration and port imports. | Correct the templates in Ryo. Repeating the same 101-file render under a Cargo workspace cleared those findings. See improvement 1 for the missing TM workflow. |
| A formatted checker failed the shared test rule | Put a newline before the first parameter of a Rust contract checker. The rule assumed a fixed syntax child position. | The local rule uses the first parameter regardless of whitespace. Native scenarios cover both layouts and reject a wrong first port even when a later port matches. |
| Provider selection omitted its relation item | On [#849](https://github.com/idiomatic-sh/idiomatic/pull/849), selecting a relation created an oracle without a module, reader, factory or local proof. | The provider command now generates 106 files. Removing any of the four roles fails. Adding only an engine-owned fixture does not demand a second reader. |
| A first child cannot find an empty group | On 0.1.6 and the initial #854 candidate, assign the kernel group, leave it empty and request one domain crate by path. TM cannot find its entry until a file exists under the parent. | [The follow-up](https://github.com/idiomatic-sh/idiomatic/commit/fb28101d595188136d8d196635a169e6a56444b6) wrote only the expected 30 files, preserved edits and refused unrelated and excluded paths. Repeat on the hosted release. |
| Inline CLI draft fails its own layout | Generate one command without a separate renderer. The inline layout produced 60 template mismatches. | [#863](https://github.com/idiomatic-sh/idiomatic/pull/863) reduced the inline and renderer cases to zero template mismatches. Deleting three declarations produced three findings. |
| A direct keyed implementation can skip a replay | Implement the keyed reader directly and register only the ordinary replay. | [#865](https://github.com/idiomatic-sh/idiomatic/pull/865) requires the inherited and keyed selectors for direct implementations. Both selectors cleared the finding. |
| Disabled contracts counted as tests | Ignore the only positive test, or discard the registry vector in a helper. | [#866](https://github.com/idiomatic-sh/idiomatic/pull/866) rejects both mutations. All 143 current provider items passed these structural checks. Compiled and runtime checks remain separate. |
| Generated recognition factory fails Clippy | Render a language and complete its instrument bound. Clippy reported missing documentation and an inline bound. | [#869](https://github.com/idiomatic-sh/idiomatic/pull/869) emits documentation and a `where` clause. Both native specs validated. Regenerating the six examples changed only the recognition factory. |

## Improvements after Ryo

These are workflow improvements. Keep the current checks in place while they wait.

| Priority | Evidence and cost | Acceptance check |
|---|---|---|
| 1. Check generated trees during validation | The provider definitions passed validation. A separate fresh scaffold exposed the two missing calls above. On TM 0.1.6 the same check exposed 14 missing benchmark declarations in one generated provider. | A native validation scenario renders the composed tree and checks its findings. It fails on either missing call, names its source template and distinguishes explicitly expected blanks. Normal checks still reject unfinished slots. |
| 2. Explain changes between scans | Comparing [the baseline](https://github.com/idiomatic-sh/idiomatic/pull/819) with [the shared checks](https://github.com/idiomatic-sh/idiomatic/pull/822) required a separate script and inspection of paths. A changed rule can look like a fix. | Group by spec instance and path. Show 12 additions and 5 removals, identify five possible changes of rule ownership for review and preserve the net increase from 12,819 to 12,826. Keep suppressions separate. |
| 3. Export the obligations for each discovered instance | [Collection verification](https://github.com/idiomatic-sh/idiomatic/pull/821) had to connect 78 items to the concrete types their tests exercised. A test could otherwise exercise a substitute. | An external verifier can join the discovered spec, role, source path and expected subject to compiled or replay evidence. Adding a sibling extends the list automatically. The verifier rejects a missing or substituted subject. TM stays language independent. |
| 4. Simplify isolated scaffold checks | Without the lockfile copies below, TM 0.1.4 stopped before checking the provider because it could not see the versions used by sibling workspaces. | Validate a scaffold against a local package without copying unrelated lockfiles. A check in the source repository should still report unused versions. |
| 5. Minimize optional roles on the first render | A fresh agent ran `tm scaffold idiomatic.ryo/domain-crate --at crates/kernel/quota --set concept=quota` on TM 0.1.6. The agent removed eight unrelated roles and a dry run offered them again. | The empty child list is fixed locally. Seven unrelated files remain. A minimal domain service should get just its required modules and proofs on both runs. Adding a child activates its own structure and obligations. |
| 6. Test unexpected files across discovered instances | On TM 0.1.6, a scenario can name one unwanted file and expect `#closed`. Checking every crate design and nested role required a disposable checkout and 1,762 extra files across 24 crates. | Let a spec scenario add a matching and a nonmatching extension at each discovered directory in an isolated copy of the composed tree. Compare each mutation with the baseline, report any accepted path and its owning placement, and leave the checkout untouched. Prove a stray module fails, an intentionally open fixture accepts data and an overly broad source glob fails the scenario. |
| 7. Explain inherited exclusions during scaffold selection | On TM 0.1.6, selecting immediate kernel children and excluding the table grouping directory also excludes its explicitly included interface. A second assignment plus an alias restores discovery, but Ryo’s architecture rule rejects the carve-out. | [A closed kernel group](https://github.com/idiomatic-sh/idiomatic/pull/864) restored discovery without a list. Show which selector and ancestor exclude eliminated the requested path. Provide a way to select immediate matching directories and a nested sibling role without manual per-crate lists. Keep the prohibition on unchecked directories. |
| 8. Report incomplete fixture context once | In a scratch Cargo workspace missing inherited package metadata, one refused manifest produced 89 orphan-file findings. Supplying that metadata removed all 89. | Group dependent diagnostics under the missing prerequisite. Retain the failed verdict and let the user expand every affected path. |
| 9. Expose sibling parameters to generated targets | In a fresh CLI, the Rust crate template can detect the command tests but cannot see the sibling CLI spec's binary and library names. Cargo initially uses the directory name. [The CLI target spec](https://github.com/idiomatic-sh/idiomatic/pull/862) now supplies both names once. Cargo metadata confirmed the Ryo and Track targets. | Provide scoped access to parameters from another placement at the same directory. Avoid duplicating target names in the workspace manifest. Verify with a product, library and directory whose names differ. |
| 10. Keep nested captures associated | In a workflow with several ports, the outbound index sees port and adapter names separately. It cannot determine all parent-child pairs. | Preserve the parent path for each captured value. An explicitly selected pair renders now. Other ambiguous pairs leave a checked author slot. |
| 11. Explain incomplete source facts in scoped checks | A 0.1.6 check of the Python recognition directory and its parent module took several minutes. Many rules returned `#unknown` with “physical source facts are incomplete”. The workspace scan could decide them. | Identify the missing context once and show the smallest scope that can decide those rules. Keep unknown results visible until that scope passes. |

### Reproduce the provider case

From the repository root, run once at `eddbb2bd3` and again at `a84d73fb0` with TM 0.1.4. Each run creates an isolated workspace.

```sh
(
set -e
repo=$(git rev-parse --show-toplevel)
work=$(mktemp -d)
git init -q "$work"
cd "$work"
# TM discovers sibling locks by walking the repository.
mkdir -p siblings/root
cp "$repo/tastemaker.lock" siblings/root/
for product in asymptote ryo tastemaker
do
  mkdir -p "siblings/$product"
  cp "$repo/projects/$product/tastemaker.lock" "siblings/$product/"
done
cat > tastemaker.toml <<TOML
workspace = { name = "proof", dependencies = [
  { package = "idiomatic.arch", path = "$repo/tastemaker" },
  { package = "idiomatic.ryo", path = "$repo/projects/ryo/tastemaker" },
] }
specs = [{ spec = "idiomatic.ryo/language-crate", include = ["providers/{lang}"] }]
TOML
tm update
tm scaffold language-crate --at providers/grove --set library=willow --set relation=paths
tm check
)
```

Both checks exit 1. The `idiomatic.arch/port-contract-test` findings drop from two to zero. The total goes from 319 to 320. Eight new required blanks and one test shape finding replace two port findings, one adapter finding and five template findings. The [filled example](specs/language.md#shared-syntax-behavior) covers the Rust checks.
