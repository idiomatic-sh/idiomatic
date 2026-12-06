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

The coordinator approved the package-local `tests/suites/instruments/check_paths.py` helper for
the executable listing test. The Rust test invokes it on a newly built rustdoc index.
The coordinator also approved two package-local files beyond the inventory in
`moves.tsv`. The private `src/instruments/constants.rs` shares fallback storage for
the two const constructors. The shared `ryo_replay_core::report` helper parses paired medians. Its regression cases run with the replay-core package tests. The production measure library has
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

The original crate spec required the runner when specified core, SDK, engine or
command entrypoints were present. It now also requires it when a service test
explicitly imports `crate::cases`. An isolated five-package check removed every
`src/cases.rs` and compared both revisions. The previous interface-plus-test
condition reported missing runners in all five packages. The corrected condition
reported only the legacy domain entrypoint and the measure service test importing
the runner. Minimal service tests for plan/lower, programs/bind and load, and
symbols/intern and lookup produced no cases requirement. No downstream file changed.

The reviewed snapshot contained 1,496 files. This ledger brings the contract tree to
1,497 and the existing exact-count archive placement checks that total.

## I3 findings at the original measure review

The crate path below is `crates/ryo/crates/domain/idiomatic-sh-ryo-measure`.
The coordinator retained these findings at commit `00721d23d8`. The locations below describe that revision.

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
At that revision it reported the 13 findings above and no suppressions. The report parser and its tests now live in the shared replay package.

The checklist evidence generator runs in a separate proof workspace. It supplies no
reviewed contract rows to the actual product policy queries. Copying those data into
manual parameters would leave edits to the checking inputs unchecked. I3 remains open.

## Domain role layout

The four measurement types and their conversions now live in `src/instruments/types.rs`. Their sibling `types_test.rs` checks both conversion directions for each type. The service role checks UTF-8 in the two const literal constructors. Public callers keep the crate-root and `instruments::types` spellings exercised by the listing and compile probes.


## Production Off replay

The Django fixture retains a table-owned point observed while replaying build 139's
captured index inputs. The measure package replays those arguments against the actual
Off adapter. An untimed RecordingKit independently verifies the point's name, one call
and both 1,043-row totals before the timed call. The return type guarantees the zero-sized `Unmeasured` token. The timed Off case
observes duration only. Preparation validates forwarding against the captured event.
I8's `--sample-count 3` runs this check for each sample, prints three REPLAY records,
then prints the paired growth measurements. I11 compares the bare and Off instruction
probes to check the default adapter's overhead. Changing only the manifest's expected output rows to 1,042
causes the bench to fail before it prints a timing. After both packages join the stack,
the table package independently verifies the capture link against its binary inputs.


The production name `ryo_measure::InstrumentsOff` re-exports the sole nominal type
`instruments::service::InstrumentsService` from the crate root. Before the correction an
extra nested alias appeared in its defining crate and one work-order fit assertion.
The shipped Rust packages used `service::off()` or the crate-root type. The listing
test checks the complete public paths and the fit assigns the result of the const
factory to both the root name and the nominal service type.
