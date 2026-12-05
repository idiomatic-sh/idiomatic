# Measure build decisions

The coordinator assigned the measure builder the crate and the narrow listing-checker repair.
The Tastemaker steward owned workspace membership, release metadata, placements and I3.
This record covers domain/measure on its upper branch.

## Public API proof

The coordinator authorized the change to `../../checks/listing-diff.py` in commit
`1129b98b01`. The rendered public API loses the identity of a forwarded item. Comparing
that text alone rejected the required service alias in `api.txt` line 52 and could accept
a different target with the same spelling. The checker now traverses reachable public
rustdoc JSON IDs and keeps aliases associated with their targets. It accepts the rustdoc
JSON beside the display or from Cargo's actual target directory. Missing JSON fails the
built check. The production `api.txt` remains the input to the comparison.

The generic listing check skips automatically derived impls. The crate's executable
listing test therefore checks the listed derives on each exported type using rustdoc
JSON. Review found an extra `Hash` on `OutcomeName`; the builder removed it and kept
`PointName` hashable as specified. Reintroducing `Hash` on `OutcomeName` in an isolated
copy fails the test and identifies both derive sets.

The coordinator approved the package-local `tests/listing/check_paths.py` helper for
the executable listing test. The Rust test invokes it on a newly built rustdoc index.
The benchmark's private `benches/report.rs` helper parses paired medians. Cargo runs its
regression cases as the `bench_report` test target. The production measure library has
no normal dependency.

## Tastemaker adjudication

The steward withdrew the three manually populated file, forwarding and marker parameters.
The Ryo lock again uses `idiomatic.arch/idiomatic-rust@0.1.19`,
`no-reexports@0.6.0` and `hollow-artifacts@0.1.0`. None of the three PR-only
rule/spec proposals is installed. The prior hollow-artifacts rule accepts the real
`Unmeasured` unit marker specified by `api.txt` line 34.

`idiomatic.arch/crate@0.14.3` derives README Usage from a crate's published API
listing test or existing SDK entries. It checks for a runnable example and requires
the owning Rust test when a package has a subordinate listing probe. Its scenarios
cover missing Usage, a missing test owner, an unrelated Rust function, and an internal
crate with no listing. The shared crate spec contains no package-name predicate.
The scoped benchmark template requires the report function and its regression test.

## Open I3 findings

The crate path below is `crates/ryo/crates/domain/idiomatic-sh-ryo-measure`.
The coordinator retained these findings for architecture review.

| Location in the crate | Work order and caller | Finding |
| --- | --- | --- |
| `src/instruments/service.rs:10`, `src/instruments/types.rs:3–6` | `moves.tsv` lines 6–7 require the service alias and four forwards from private value modules. Public callers in `fit.rs` import the exported values. | Five no-reexports findings. The four value implementation modules are private and the two names for the service must designate the same item. |
| `src/instruments/point_name/value.rs:28`, `src/instruments/outcome_name/value.rs:28` | `api.txt` lines 23 and 33 require a const constructor over a static byte array. Constant callers occur in `fit.rs` lines 174–176. | Two no-bare-integers findings on the required signatures. |
| `src/cases.rs:7,14,18,36,52` | The unit tests behind `#[cfg(test)] mod cases` use the four helper types and their runner. The contract keeps tests private. | The original cases template requires five public declarations. Using that visibility produces five inherited `unreachable_pub` diagnostics. |
| `src/instruments/constants.rs:4` | Both literal constructors validate UTF-8 in const evaluation. | The empty fallback storage triggers no-string-literals. A plain match with `panic!` passes Tastemaker but fails `clippy::panic` under warnings-as-errors. Const `Result::unwrap` and `expect` fail to compile on rustc 1.100.0. |

In the isolated measure crate with the inherited workspace lints, changing only the
five helper declarations to `pub` and running
`cargo clippy --locked --offline --tests -- -D warnings` fails at all five listed
lines with `unreachable pub item`. The compiler recommends `pub(crate)`.

The focused command from `crates/ryo` is
`tm check --format json crates/domain/idiomatic-sh-ryo-measure`.
It reports the 13 findings above and no suppressions.

The checklist evidence generator runs in a separate proof workspace. It supplies no
reviewed contract rows to the actual product policy queries. Copying those data into
manual parameters would leave edits to the checking inputs unchecked. I3 remains open.
