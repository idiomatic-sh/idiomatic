# Trial: domain/operators from its work order (bead ryo-fmx3.1.13.23.4.169)
BRANCH: claude/trial-operators
HEAD: c38e7765a439820fffcc26da29dc4910e7f93d80
SNAPSHOT: /workspaces/idiomatic-target/ryo-trial-operators-out/contracts taken=2026-11-29T17:56:45Z
SNAPSHOT-TREE sha256 1c4705bf6911ccb6e0dcb4a279ffabed8573a9c74a21b8b62b16af775cb4317c
INPUT brief.md sha256 500baba0b7b754689b5e7a4e3fa8c5787a7424577eca66cf334bafaba6af4306
INPUT moves.tsv sha256 db82c1d29b4edb807b2a7b6a9f652cdc6519651a72e9cd400b0091f845d0af80
INPUT tests.tsv sha256 b1a9785cc2f8103c3cfdd0ee6cbafdf29349299fed270e6b8a7c8d50de35b771
INPUT api.txt sha256 f0b6ed983e1bb635d72ca254d459908ed0a78112189d744e6352170178a03657
INPUT sheet.md sha256 4e1a73ae715a7343bcc5684f2b56ffb7d893d92061a51305871f3400f5f69cf8
STUBS: /workspaces/idiomatic-target/ryo-trial-operators-stubs crates=31
CLOCK start=2026-11-29T17:56:45Z end=2026-11-29T18:22:43Z minutes=26
PHASE A start=2026-11-29T17:59:00Z end=2026-11-29T18:06:20Z
PHASE compare start=2026-11-29T18:06:20Z end=2026-11-29T18:23:00Z
PHASE operator_catalog not-reached
PHASE prepare not-reached
PHASE kernels not-reached
PHASE stops not-reached
PHASE run not-reached
CHECK exit=0
LISTING lines=34 baseline=7
API listed=394 not-compiled=0
MOVES total=876 applied=331 not-applied=8 not-reached=537
TODO 47
TESTS total=246 pass=18 fail=1 stub-gap=3 not-reached=223 dropped=1
CHOICES 24
RESULT compile: PASS
RESULT listing: FAIL
RESULT tests: FAIL
RESULT moves: FAIL

## Choices
CHOICE 1: domain/operators/api.txt:181 | `OperatorName` says "35 here: one per `OperatorCall` variant (34, `Base` added) plus `Join`" but lists one variant (`Join`, :182); the other 34 are not listed lines | picked: added the 34 `OperatorCall` names as variants (listing-diff then prints 34 `+ variant` lines)
FIX 1: domain/operators/api.txt:182: add after the line "pub enum ryo_operators::operator_catalog::types::OperatorName::{Antijoin, AsOf, Axis, Base, Capture, Closure, Cycles, Difference, Extend, FitsRendered, Follow, GroupCount, GroupDigest, GroupMax, GroupMin, GroupOrdinal, Intersection, Order, OrderedDfs, OrderedMatch, Prefixes, Project, Rank, RenderSyntax, Replace, Rows, Select, SourceMatches, SpanBetween, SpanBounds, SubtreeClass, Union, Words, Worklist}  [changed: one per OperatorCall variant]"
CHOICE 2: domain/operators/api.txt:83 | no type line carries a `[derives: ..]` tag (0 in the file), so which of Clone, Copy, Debug, PartialEq, Eq, Hash, Ord each id, enum and argument struct derives is open (tests need Debug + PartialEq; `Swapped::with` compares an `OperatorName`) | picked: fieldless enums and integer newtypes derive Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord; `Box<str>` newtypes derive Clone, Debug, PartialEq, Eq, Hash; types holding a ryo_table type derive nothing (see CHOICE 9)
FIX 2: domain/operators/api.txt:83: append to the line "  [derives: Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord]", and the same tag on every integer newtype and fieldless enum line; "  [derives: Clone, Debug, PartialEq, Eq, Hash]" on every `Box<str>` newtype and on `OperatorCall`, the 30 `*Arguments` and the expression types
CHOICE 3: domain/operators/moves.tsv:6 | the run/types.rs row says "KernelRun crate-private (sheet 5b, 5c, 5t)"; api.txt:380 and brief item 2 make `KernelRun` public in kernels/kernel_run/value.rs | picked: api.txt (public, in kernels/kernel_run/value.rs); run/types.rs holds `OperatorsPoint` instead
FIX 3: domain/operators/moves.tsv:6: replace "KernelRun crate-private (sheet 5b, 5c, 5t)" with "OperatorsPoint (api.txt:386); KernelRun is public in kernels/kernel_run/value.rs (api.txt:380)"
CHOICE 4: domain/operators/sheet.md:398 | section 5c's `OperatorsItem` shape ("fixed so two builders build the same thing") is stale against the listing: it keeps `describe()` (:401, dropped 29 Nov), `prepare(arguments, symbols)` (:406) where `KernelPrepare::prepare` takes the input shapes and `&C: Compare`, and `kernel<S, I: PlanInputs, R>(.., &mut KernelRun<'_, S, I, R>)` (:408) where `Kernels::kernel` has `KernelRun<'_, D, S, P, R>` with `D: Run<S>` and `P: PlanInputs<S>` | picked: no `describe`; `prepare<C: Compare>(arguments, inputs: &[&Shape], compare: &C, symbols)`; `kernel<D: Run<S>, S: Tables, P: PlanInputs<S>, R: Resources>(prepared, run: &mut KernelRun<'_, D, S, P, R>)`
FIX 4: domain/operators/sheet.md:401: delete the line; and replace line 406 with "    fn prepare<C: Compare>(arguments: &Self::Arguments, inputs: &[&Shape], compare: &C, symbols: &mut impl Intern) -> Result<Self::Prepared, OperatorFault>;" and line 408 with "    fn kernel<D: Run<S>, S: Tables, P: PlanInputs<S>, R: Resources>(prepared: &Self::Prepared, run: &mut KernelRun<'_, D, S, P, R>) -> Result<(), OperatorFault>;"
CHOICE 5: domain/operators/sheet.md:626 | sheet 5t gives every item directory `{item.rs, item_test.rs, constants.rs}` (select as the example); moves.tsv names a constants.rs only for base and capture | picked: moves.tsv (constants.rs in base and capture only)
FIX 5: domain/operators/sheet.md:626: replace "select/{item.rs, item_test.rs, constants.rs}" with "select/{item.rs, item_test.rs}   (constants.rs only where moves.tsv names one: base, capture)"
CHOICE 6: domain/operators/moves.tsv:23 | main's Cargo.toml row says "main deps minus language, matching, derived, relations, values", which keeps main's optional `dhat` (fixtures) and says nothing of main's dev-dependencies (cucumber, tokio, libtest-mimic, cargo_metadata); moves.tsv:3 and brief item 3 list the dependencies exactly, without dhat or cucumber | picked: moves.tsv:3 and brief item 3 (no dhat; dev: the stubs, divan)
FIX 6: domain/operators/moves.tsv:23: replace "main deps minus language, matching, derived, relations, values (sheet 9)" with "superseded by the row at moves.tsv:3 (deps exactly as brief item 3; main's dhat and its cucumber/tokio/libtest-mimic/cargo_metadata dev-dependencies go)"
CHOICE 7: domain/operators/moves.tsv:469 | main's lib.rs row says "replaced by the four concepts"; moves.tsv:4 and brief item 2 have six (+ kernels, stops) | picked: six
FIX 7: domain/operators/moves.tsv:469: replace "main's mod lines replaced by the four concepts" with "main's mod lines replaced by the six concepts (prepare, run, operator_catalog, compare, kernels, stops)"
CHOICE 8: domain/table/api.txt:118 | `ColumnName` (and `Shape`, :106, "a clone is a reference count") carry no `[derives: ..]`, so no operators type holding one can derive Clone, Debug or PartialEq (`OperatorCall`, every `*Arguments`, `SelectItem`, `ExpressionColumn`), and `SharedRows`' "cloning shares the rows" cannot be written as a derive | picked: those operators types derive nothing; recorded, and the tests that need them are STUB-GAP
FIX 8: domain/table/api.txt:118: append to the line "  [derives: Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord]"; and to domain/table/api.txt:106 append "  [derives: Clone, Debug, PartialEq, Eq]"
CHOICE 9: domain/operators/moves.tsv:697 | two sources land in the same function items with different meanings: main's comparison families (moves.tsv:61-81, numeric_values :118-121, whose tests tests.tsv:9-15 carry "comparison semantics byte for byte") and build 139's `call` arms (:697, :699: `numeric_gte` reads underscores and rounds through f64, `natural_lt` its own units, a number side read as its text); they disagree (main: "1_000" is no number, 9007199254740992 < "9007199254740993", a number is never natural-ordered against a text) | picked: main's semantics for every function and comparator; build 139 gives the dispatch (one item per function, no text match per row) and the evaluation's shape
FIX 9: domain/operators/moves.tsv:697: replace "call(run, name: &str): the per-row text dispatch of 14 functions becomes one FunctionsItem each" with "call(run, name: &str): the per-row text dispatch of 14 functions becomes one FunctionsItem each; each item's meaning is main's family (moves.tsv:61-81, 118-121), not this range's arms (they round numbers through f64 and read a number side as text)"
CHOICE 10: domain/operators/sheet.md:421 | `FunctionsItem { NAME, kinds, bind (in plan), apply }`: "kinds" is not defined, and `bind` is `Compare::bind`'s (api.txt:292), so whether an item binds is open | picked: `NAME: Function`, `KIND: FunctionKind { MakesText, Tests }`, `apply(arguments: &[&[u8]], made: &mut Vec<u8>) -> FunctionAnswer { Made, Test(PredicateOutcome) }`; binding lives in `CompareService` (compare/service.rs `bind_test`)
FIX 10: domain/operators/sheet.md:421: replace "`FunctionsItem { NAME, kinds, bind (in plan), apply }`" with "`FunctionsItem { const NAME: Function; const KIND: FunctionKind (MakesText | Tests); fn apply(&[&[u8]], &mut Vec<u8>) -> FunctionAnswer }` (binding a test's written right side is `Compare::bind`)"
CHOICE 11: domain/operators/api.txt:292 | `Compare::bind(Function, TextBytes)` takes all 14 functions, but six make text (`pascal`, `camel`, `snake`, `kebab`, `lower`, `concat`) and have nothing to bind | picked: binding a text maker answers `OperatorFault::WrongTest`
FIX 11: domain/operators/api.txt:292: append to the line "  [a text maker (pascal, camel, snake, kebab, lower, concat) is refused WrongTest; only the eight tests bind]"
CHOICE 12: domain/operators/moves.tsv:599 | "E -> Expression (compiled at prepare)" names no type: the compiled expression, the value it evaluates to (build 139's `V`: a kind and a word), the empty cell (`NULL`), and how a cell's kind is known (the store's `CellKind` from the node's `Shape`) are all open; api.txt lists only the plan-side `PlanExpression` | picked: crate-private `compare::types::{Expression, Value, ValueKind}` as build 139's `E`, `V`, `Ty`, `NULL = u64::MAX`, and a crate-private `RowValues` trait (cell, text, intern) the kernels implement
FIX 12: domain/operators/moves.tsv:599: replace "E -> Expression (compiled at prepare)" with "E -> crate-private compare::types::Expression (build 139's E), evaluated to compare::types::Value { kind: ValueKind, word: u64 } (build 139's V; NULL = u64::MAX), cells read through a crate-private RowValues the kernel implements; compiled at prepare"
CHOICE 13: domain/operators/moves.tsv:821 | matching's text-glob service moves here (:820-823), but its `compile` builds through `globset::GlobBuilder`, and brief item 3 says "Not globset" | picked: the interpreter (matching's `matches`, `matches_plain`) with build 139's `glob_pattern::translate` byte regex as the prepared form (moves.tsv:864); globset's fast path is not carried
FIX 13: domain/operators/moves.tsv:821: replace "text-glob interpreter moves here, private to glob_any (sheet 5e)" with "text-glob interpreter moves here, private to glob_any (sheet 5e); its `compile` (globset) does not: the prepared form is build 139's glob_pattern translation (moves.tsv:864)"
CHOICE 14: domain/operators/moves.tsv:71 | the LEAK 29 Nov rewrite of the glob cases changes the pattern `**/*.rs` to `**/*.src` (L15, L190) but not the text it is matched against (L189 "src/a/b.rs"), so `a_double_star_crosses_directories` stops holding | picked: wrote the rewrite as given; the row FAILs (TEST L12)
FIX 14: domain/operators/moves.tsv:71: replace "L190 «&*ANY_RUST» -> «&*ANY_SOURCE»]" with "L189 «\"src/a/b.rs\"» -> «\"src/a/b.src\"»; L190 «&*ANY_RUST» -> «&*ANY_SOURCE»]"
CHOICE 15: domain/operators/tests.tsv:9 | the seven family test files are "carried ... comparison semantics byte for byte; Datum -> TextBytes", but 27 of their rows have a side that is not text (Unlocated, a flag, a list) or ask a test of another family (`WrongTest`), which `Compare::bind(Function, TextBytes)` cannot state | picked: text rows restated against the item; number- and flag-side rows through the evaluation (compare/service_test/comparators); the 9 "a test of another family is refused" rows and the 6 Unlocated/list rows dropped
FIX 15: domain/operators/tests.tsv:9: replace "comparison semantics byte for byte; Datum -> TextBytes" with "comparison semantics byte for byte for text sides (Datum -> TextBytes); number and flag sides through compare/service_test (the evaluation); the 'a test of another family is refused' and Unlocated/list rows are dropped (no such call)"
CHOICE 16: domain/operators/api.txt:271 | main's `PatternsError::InvalidRegex { reason }` carries the compiler's reason; the listed `OperatorFault::InvalidPattern { pattern }` carries the pattern, so the reason a user sees is lost | picked: `InvalidPattern { pattern }`, the reason dropped
FIX 16: domain/operators/api.txt:271: append to the line "  [the compiler's reason (main's InvalidRegex.reason) is not carried: decide whether a RegexReason field is needed]"
CHOICE 17: domain/operators/sheet.md:425 | parameters "are resolved by `plan` before the call", yet tests.tsv:16 and :24 carry main's rows that refuse an unbound parameter or one bound to sets of text (`Unbound`, `WrongBinding`) inside operators | picked: those rows dropped; the operands' literal row carried (compare/service_test/comparators)
FIX 17: domain/operators/tests.tsv:24: replace "carried" with "restated" and append to its last column "; the Unbound and WrongBinding rows go to plan (parameters are resolved before the call, sheet 5d)"
CHOICE 18: domain/operators/moves.tsv:83 | main's comparing service decides a comparison of a name once per distinct name (`holds_one_bound`, `memo_place`, the verdict cache by text hash, :86's `DecisionWorkspace`, `NameCount`); the destination is compare/service.rs, but sheet 5b puts bound tests' answer caches in `FileBuffers` keyed by the plan's test number and moves.tsv:739 by `TextId`, with no shape for either | picked: not moved in compare (NOT-APPLIED); names_test's "decided once" rows dropped
FIX 18: domain/operators/moves.tsv:83: replace "meaning moved into the concept" with "evaluate_comparison's family dispatch moves to compare/service.rs; holds_one_bound, memo_place and the verdict cache become the answer pages of run/file_buffers (keyed by TextId, moves.tsv:739), with their type named there"
CHOICE 19: domain/operators/tests.tsv:216 | three rows placed in compare/service_test.rs (and bound_comparison/value_test.rs) prove run behaviour: kind masks over a file's projected rows (:216), a bad bound that fails only when its row runs (:217), literal matchers across rule and file workspaces (:218) | picked: deferred to the run phase (NOT-REACHED there)
FIX 19: domain/operators/tests.tsv:216: replace "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/service_test.rs" with "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/run/service_test.rs" (and the same for tests.tsv:217 and :218)
CHOICE 20: domain/operators/tests.tsv:14 | main's numeric family file holds six `integer_successor` rows; the row sends the whole file to numeric_gte/item_test.rs while tests.tsv:167 adds an integer_successor case table | picked: the six rows in integer_successor/item_test.rs (serving :167 too)
FIX 20: domain/operators/tests.tsv:14: replace "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/collections/functions/numeric_gte/item_test.rs" with "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/collections/functions/numeric_gte/item_test.rs,crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/collections/functions/integer_successor/item_test.rs"
CHOICE 21: domain/operators/tests.tsv:15 | main's ordering file holds natural-order rows and ordinary-order rows (less, greater: a Comparator, not a function); the row sends all to natural_lt/item_test.rs | picked: natural rows in natural_lt/item_test.rs, ordinary rows in compare/service_test/comparators
FIX 21: domain/operators/tests.tsv:15: append to its last column "; the ordinary-order rows (less, greater, a number against a text) go to compare/service_test.rs (Comparator)"
CHOICE 22: domain/operators/tests.tsv:3 | `cases::*` goes to run/fixtures.rs, but moves.tsv:34 keeps the case runner at src/cases.rs (cfg test) | picked: src/cases.rs, `#[cfg(test)] pub mod cases` (pub so its unused variants raise no dead-code error)
FIX 22: domain/operators/tests.tsv:3: replace "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/run/fixtures.rs" with "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/cases.rs"
CHOICE 23: domain/operators/moves.tsv:864 | build 139's glob_pattern goes to glob_any/item.rs, while the interpreter and every compiled pattern go to compare/bound_comparison/value.rs (:820-823, :135-140) | picked: bound_comparison/value.rs (the bound glob holds the translated regex)
FIX 23: domain/operators/moves.tsv:864: replace "-> src/compare/collections/functions/glob_any/item.rs" in the destination column with "crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src/compare/bound_comparison/value.rs"
CHOICE 24: domain/operators/brief.md:3 | the RECONCILE rule puts test groups at `<x>_test/<group>/test.rs`, but tests.tsv names every compare service row's destination as src/compare/service_test.rs with no group | picked: compare/service_test/{comparators, matching, numbers}/test.rs (group names the trial's)
FIX 24: domain/operators/tests.tsv:10: replace "src/compare/service_test.rs" with "src/compare/service_test/comparators/test.rs" (and :13, :16, :17, :24 the same; :23 "src/compare/service_test/numbers/test.rs"; :159, :160, :161 "src/compare/service_test/matching/test.rs")

## Moves
MOVE L6 NOT-REACHED
MOVE L7 NOT-REACHED
MOVE L8 NOT-REACHED
MOVE L11 NOT-REACHED
MOVE L12 NOT-REACHED
MOVE L13 NOT-REACHED
MOVE L14 NOT-REACHED
MOVE L15 NOT-REACHED
MOVE L16 NOT-REACHED
MOVE L17 NOT-REACHED
MOVE L18 NOT-REACHED
MOVE L19 NOT-REACHED
MOVE L20 NOT-REACHED
MOVE L26 NOT-REACHED
MOVE L27 NOT-REACHED
MOVE L28 NOT-REACHED
MOVE L37 NOT-REACHED
MOVE L38 NOT-REACHED
MOVE L39 NOT-REACHED
MOVE L41 NOT-REACHED
MOVE L42 NOT-REACHED
MOVE L43 NOT-REACHED
MOVE L45 NOT-REACHED
MOVE L46 NOT-REACHED
MOVE L47 NOT-REACHED
MOVE L49 NOT-REACHED
MOVE L50 NOT-REACHED
MOVE L51 NOT-REACHED
MOVE L52 NOT-REACHED
MOVE L54 NOT-REACHED
MOVE L55 NOT-REACHED
MOVE L56 NOT-REACHED
MOVE L83 NOT-APPLIED: CHOICE 18: main's per-name memo and verdict cache have no shape at the destination; the family dispatch moved (compare/service.rs compares, call)
MOVE L86 NOT-APPLIED: CHOICE 18: NumberedComparison, RowShape, DecisionWorkspace, NameCount, ComparisonCount, ComparisonNumber serve the memo; not moved
MOVE L88 NOT-REACHED
MOVE L89 NOT-REACHED
MOVE L91 NOT-REACHED
MOVE L92 NOT-REACHED
MOVE L93 NOT-REACHED
MOVE L98 NOT-REACHED
MOVE L99 NOT-REACHED
MOVE L100 NOT-REACHED
MOVE L102 NOT-REACHED
MOVE L103 NOT-REACHED
MOVE L104 NOT-REACHED
MOVE L124 NOT-APPLIED: CHOICE 17: operands' resolve is parameter binding (parameters are plan's); a column or literal operand is the evaluation's Expression::Column/Literal (CHOICE 12)
MOVE L127 NOT-REACHED
MOVE L128 NOT-REACHED
MOVE L129 NOT-REACHED
MOVE L131 NOT-REACHED
MOVE L132 NOT-REACHED
MOVE L133 NOT-REACHED
MOVE L146 NOT-REACHED
MOVE L147 NOT-REACHED
MOVE L149 NOT-REACHED
MOVE L150 NOT-REACHED
MOVE L152 NOT-REACHED
MOVE L153 NOT-REACHED
MOVE L155 NOT-REACHED
MOVE L156 NOT-REACHED
MOVE L158 NOT-REACHED
MOVE L159 NOT-REACHED
MOVE L161 NOT-REACHED
MOVE L162 NOT-REACHED
MOVE L164 NOT-REACHED
MOVE L165 NOT-REACHED
MOVE L166 NOT-REACHED
MOVE L168 NOT-REACHED
MOVE L169 NOT-REACHED
MOVE L171 NOT-REACHED
MOVE L172 NOT-REACHED
MOVE L174 NOT-REACHED
MOVE L175 NOT-REACHED
MOVE L177 NOT-REACHED
MOVE L178 NOT-REACHED
MOVE L180 NOT-REACHED
MOVE L181 NOT-REACHED
MOVE L183 NOT-REACHED
MOVE L184 NOT-REACHED
MOVE L186 NOT-REACHED
MOVE L187 NOT-REACHED
MOVE L189 NOT-REACHED
MOVE L190 NOT-REACHED
MOVE L192 NOT-REACHED
MOVE L193 NOT-REACHED
MOVE L195 NOT-REACHED
MOVE L196 NOT-REACHED
MOVE L198 NOT-REACHED
MOVE L199 NOT-REACHED
MOVE L201 NOT-REACHED
MOVE L202 NOT-REACHED
MOVE L207 NOT-REACHED
MOVE L208 NOT-REACHED
MOVE L209 NOT-REACHED
MOVE L210 NOT-REACHED
MOVE L211 NOT-REACHED
MOVE L212 NOT-REACHED
MOVE L213 NOT-REACHED
MOVE L214 NOT-REACHED
MOVE L215 NOT-REACHED
MOVE L216 NOT-REACHED
MOVE L217 NOT-REACHED
MOVE L218 NOT-REACHED
MOVE L219 NOT-REACHED
MOVE L220 NOT-REACHED
MOVE L221 NOT-REACHED
MOVE L222 NOT-REACHED
MOVE L223 NOT-REACHED
MOVE L224 NOT-REACHED
MOVE L225 NOT-REACHED
MOVE L227 NOT-REACHED
MOVE L229 NOT-REACHED
MOVE L234 NOT-REACHED
MOVE L236 NOT-REACHED
MOVE L240 NOT-REACHED
MOVE L242 NOT-REACHED
MOVE L246 NOT-REACHED
MOVE L247 NOT-REACHED
MOVE L248 NOT-REACHED
MOVE L249 NOT-REACHED
MOVE L250 NOT-REACHED
MOVE L251 NOT-REACHED
MOVE L252 NOT-REACHED
MOVE L253 NOT-REACHED
MOVE L255 NOT-REACHED
MOVE L256 NOT-REACHED
MOVE L264 NOT-REACHED
MOVE L265 NOT-REACHED
MOVE L267 NOT-REACHED
MOVE L268 NOT-REACHED
MOVE L270 NOT-REACHED
MOVE L271 NOT-REACHED
MOVE L273 NOT-REACHED
MOVE L274 NOT-REACHED
MOVE L276 NOT-REACHED
MOVE L277 NOT-REACHED
MOVE L279 NOT-REACHED
MOVE L280 NOT-REACHED
MOVE L285 NOT-REACHED
MOVE L286 NOT-REACHED
MOVE L288 NOT-REACHED
MOVE L289 NOT-REACHED
MOVE L291 NOT-REACHED
MOVE L292 NOT-REACHED
MOVE L294 NOT-REACHED
MOVE L295 NOT-REACHED
MOVE L297 NOT-REACHED
MOVE L298 NOT-REACHED
MOVE L300 NOT-REACHED
MOVE L301 NOT-REACHED
MOVE L306 NOT-REACHED
MOVE L307 NOT-REACHED
MOVE L309 NOT-REACHED
MOVE L310 NOT-REACHED
MOVE L312 NOT-REACHED
MOVE L313 NOT-REACHED
MOVE L315 NOT-REACHED
MOVE L316 NOT-REACHED
MOVE L317 NOT-REACHED
MOVE L319 NOT-REACHED
MOVE L320 NOT-REACHED
MOVE L321 NOT-REACHED
MOVE L323 NOT-REACHED
MOVE L324 NOT-REACHED
MOVE L325 NOT-REACHED
MOVE L327 NOT-REACHED
MOVE L328 NOT-REACHED
MOVE L329 NOT-REACHED
MOVE L331 NOT-REACHED
MOVE L332 NOT-REACHED
MOVE L333 NOT-REACHED
MOVE L335 NOT-REACHED
MOVE L336 NOT-REACHED
MOVE L337 NOT-REACHED
MOVE L339 NOT-REACHED
MOVE L340 NOT-REACHED
MOVE L341 NOT-REACHED
MOVE L343 NOT-REACHED
MOVE L344 NOT-REACHED
MOVE L345 NOT-REACHED
MOVE L346 NOT-REACHED
MOVE L347 NOT-REACHED
MOVE L349 NOT-REACHED
MOVE L350 NOT-REACHED
MOVE L351 NOT-REACHED
MOVE L353 NOT-REACHED
MOVE L354 NOT-REACHED
MOVE L355 NOT-REACHED
MOVE L357 NOT-REACHED
MOVE L358 NOT-REACHED
MOVE L359 NOT-REACHED
MOVE L361 NOT-REACHED
MOVE L362 NOT-REACHED
MOVE L363 NOT-REACHED
MOVE L364 NOT-REACHED
MOVE L365 NOT-REACHED
MOVE L366 NOT-REACHED
MOVE L367 NOT-REACHED
MOVE L376 NOT-REACHED
MOVE L377 NOT-REACHED
MOVE L378 NOT-REACHED
MOVE L379 NOT-REACHED
MOVE L381 NOT-REACHED
MOVE L382 NOT-REACHED
MOVE L383 NOT-REACHED
MOVE L385 NOT-REACHED
MOVE L386 NOT-REACHED
MOVE L387 NOT-REACHED
MOVE L390 NOT-REACHED
MOVE L391 NOT-REACHED
MOVE L392 NOT-REACHED
MOVE L393 NOT-REACHED
MOVE L394 NOT-REACHED
MOVE L395 NOT-REACHED
MOVE L396 NOT-REACHED
MOVE L397 NOT-REACHED
MOVE L398 NOT-REACHED
MOVE L399 NOT-REACHED
MOVE L400 NOT-REACHED
MOVE L401 NOT-REACHED
MOVE L402 NOT-REACHED
MOVE L403 NOT-REACHED
MOVE L404 NOT-REACHED
MOVE L405 NOT-REACHED
MOVE L406 NOT-REACHED
MOVE L407 NOT-REACHED
MOVE L408 NOT-REACHED
MOVE L409 NOT-REACHED
MOVE L410 NOT-REACHED
MOVE L411 NOT-REACHED
MOVE L412 NOT-REACHED
MOVE L413 NOT-REACHED
MOVE L414 NOT-REACHED
MOVE L415 NOT-REACHED
MOVE L416 NOT-REACHED
MOVE L417 NOT-REACHED
MOVE L418 NOT-REACHED
MOVE L419 NOT-REACHED
MOVE L420 NOT-REACHED
MOVE L421 NOT-REACHED
MOVE L422 NOT-REACHED
MOVE L423 NOT-REACHED
MOVE L424 NOT-REACHED
MOVE L425 NOT-REACHED
MOVE L426 NOT-REACHED
MOVE L427 NOT-REACHED
MOVE L428 NOT-REACHED
MOVE L429 NOT-REACHED
MOVE L430 NOT-REACHED
MOVE L431 NOT-REACHED
MOVE L432 NOT-REACHED
MOVE L433 NOT-REACHED
MOVE L434 NOT-REACHED
MOVE L435 NOT-REACHED
MOVE L436 NOT-REACHED
MOVE L437 NOT-REACHED
MOVE L438 NOT-REACHED
MOVE L439 NOT-REACHED
MOVE L440 NOT-REACHED
MOVE L441 NOT-REACHED
MOVE L442 NOT-REACHED
MOVE L443 NOT-REACHED
MOVE L444 NOT-REACHED
MOVE L445 NOT-REACHED
MOVE L446 NOT-REACHED
MOVE L447 NOT-REACHED
MOVE L448 NOT-REACHED
MOVE L449 NOT-REACHED
MOVE L450 NOT-REACHED
MOVE L451 NOT-REACHED
MOVE L452 NOT-REACHED
MOVE L453 NOT-REACHED
MOVE L454 NOT-REACHED
MOVE L455 NOT-REACHED
MOVE L456 NOT-REACHED
MOVE L457 NOT-REACHED
MOVE L458 NOT-REACHED
MOVE L459 NOT-REACHED
MOVE L460 NOT-REACHED
MOVE L461 NOT-REACHED
MOVE L462 NOT-REACHED
MOVE L463 NOT-REACHED
MOVE L464 NOT-REACHED
MOVE L465 NOT-REACHED
MOVE L466 NOT-REACHED
MOVE L467 NOT-REACHED
MOVE L468 NOT-REACHED
MOVE L482 NOT-REACHED
MOVE L483 NOT-REACHED
MOVE L490 NOT-REACHED
MOVE L491 NOT-REACHED
MOVE L492 NOT-REACHED
MOVE L493 NOT-REACHED
MOVE L494 NOT-REACHED
MOVE L495 NOT-REACHED
MOVE L496 NOT-REACHED
MOVE L497 NOT-REACHED
MOVE L498 NOT-REACHED
MOVE L502 NOT-REACHED
MOVE L503 NOT-REACHED
MOVE L504 NOT-REACHED
MOVE L505 NOT-REACHED
MOVE L507 NOT-REACHED
MOVE L508 NOT-REACHED
MOVE L509 NOT-REACHED
MOVE L510 NOT-REACHED
MOVE L511 NOT-REACHED
MOVE L512 NOT-REACHED
MOVE L513 NOT-REACHED
MOVE L515 NOT-REACHED
MOVE L516 NOT-REACHED
MOVE L517 NOT-REACHED
MOVE L519 NOT-REACHED
MOVE L520 NOT-REACHED
MOVE L521 NOT-REACHED
MOVE L523 NOT-REACHED
MOVE L524 NOT-REACHED
MOVE L526 NOT-REACHED
MOVE L527 NOT-REACHED
MOVE L528 NOT-REACHED
MOVE L530 NOT-REACHED
MOVE L532 NOT-REACHED
MOVE L533 NOT-REACHED
MOVE L534 NOT-REACHED
MOVE L536 NOT-REACHED
MOVE L537 NOT-REACHED
MOVE L538 NOT-REACHED
MOVE L540 NOT-REACHED
MOVE L541 NOT-REACHED
MOVE L542 NOT-REACHED
MOVE L544 NOT-REACHED
MOVE L545 NOT-REACHED
MOVE L546 NOT-REACHED
MOVE L548 NOT-REACHED
MOVE L549 NOT-REACHED
MOVE L550 NOT-REACHED
MOVE L554 NOT-REACHED
MOVE L555 NOT-REACHED
MOVE L557 NOT-REACHED
MOVE L563 NOT-REACHED
MOVE L564 NOT-REACHED
MOVE L568 NOT-REACHED
MOVE L569 NOT-REACHED
MOVE L570 NOT-REACHED
MOVE L572 NOT-REACHED
MOVE L574 NOT-REACHED
MOVE L575 NOT-REACHED
MOVE L576 NOT-REACHED
MOVE L578 NOT-REACHED
MOVE L580 NOT-REACHED
MOVE L581 NOT-REACHED
MOVE L582 NOT-REACHED
MOVE L584 NOT-REACHED
MOVE L593 NOT-REACHED
MOVE L594 NOT-REACHED
MOVE L595 NOT-REACHED
MOVE L596 NOT-REACHED
MOVE L598 NOT-REACHED
MOVE L602 NOT-REACHED
MOVE L604 NOT-REACHED
MOVE L605 NOT-REACHED
MOVE L606 NOT-REACHED
MOVE L607 NOT-REACHED
MOVE L608 NOT-REACHED
MOVE L609 NOT-REACHED
MOVE L610 NOT-REACHED
MOVE L611 NOT-REACHED
MOVE L612 NOT-REACHED
MOVE L613 NOT-REACHED
MOVE L614 NOT-REACHED
MOVE L615 NOT-REACHED
MOVE L616 NOT-REACHED
MOVE L617 NOT-REACHED
MOVE L618 NOT-REACHED
MOVE L619 NOT-REACHED
MOVE L620 NOT-REACHED
MOVE L621 NOT-REACHED
MOVE L622 NOT-REACHED
MOVE L623 NOT-REACHED
MOVE L624 NOT-REACHED
MOVE L625 NOT-REACHED
MOVE L626 NOT-REACHED
MOVE L627 NOT-REACHED
MOVE L628 NOT-REACHED
MOVE L629 NOT-REACHED
MOVE L630 NOT-REACHED
MOVE L631 NOT-REACHED
MOVE L632 NOT-REACHED
MOVE L633 NOT-REACHED
MOVE L634 NOT-REACHED
MOVE L635 NOT-REACHED
MOVE L636 NOT-REACHED
MOVE L637 NOT-REACHED
MOVE L638 NOT-REACHED
MOVE L639 NOT-REACHED
MOVE L640 NOT-REACHED
MOVE L641 NOT-REACHED
MOVE L642 NOT-REACHED
MOVE L643 NOT-REACHED
MOVE L644 NOT-REACHED
MOVE L645 NOT-REACHED
MOVE L646 NOT-REACHED
MOVE L647 NOT-REACHED
MOVE L648 NOT-REACHED
MOVE L649 NOT-REACHED
MOVE L650 NOT-REACHED
MOVE L651 NOT-REACHED
MOVE L652 NOT-REACHED
MOVE L653 NOT-REACHED
MOVE L654 NOT-REACHED
MOVE L655 NOT-REACHED
MOVE L656 NOT-REACHED
MOVE L657 NOT-REACHED
MOVE L658 NOT-REACHED
MOVE L659 NOT-REACHED
MOVE L660 NOT-REACHED
MOVE L661 NOT-REACHED
MOVE L662 NOT-REACHED
MOVE L663 NOT-REACHED
MOVE L664 NOT-REACHED
MOVE L665 NOT-REACHED
MOVE L666 NOT-REACHED
MOVE L667 NOT-REACHED
MOVE L668 NOT-REACHED
MOVE L669 NOT-REACHED
MOVE L670 NOT-REACHED
MOVE L671 NOT-REACHED
MOVE L672 NOT-REACHED
MOVE L673 NOT-REACHED
MOVE L674 NOT-REACHED
MOVE L675 NOT-REACHED
MOVE L676 NOT-REACHED
MOVE L677 NOT-REACHED
MOVE L678 NOT-REACHED
MOVE L680 NOT-REACHED
MOVE L681 NOT-REACHED
MOVE L683 NOT-REACHED
MOVE L684 NOT-REACHED
MOVE L685 NOT-REACHED
MOVE L686 NOT-REACHED
MOVE L687 NOT-REACHED
MOVE L688 NOT-REACHED
MOVE L689 NOT-REACHED
MOVE L690 NOT-REACHED
MOVE L691 NOT-REACHED
MOVE L693 NOT-REACHED
MOVE L694 NOT-REACHED
MOVE L695 NOT-APPLIED: partly: flag, compare, member_eq and text_of moved (compare/service.rs same, order, RowValues::text); flatten, refs_of, static_ty, get and subset serve the select kernel's source plan and keyed probe and are not moved in compare
MOVE L699 NOT-APPLIED: CHOICE 9: natural_lt is main's natural_compare (ordering family), not build 139's natural_lt/natural_lt_of
MOVE L700 NOT-REACHED
MOVE L701 NOT-REACHED
MOVE L702 NOT-REACHED
MOVE L703 NOT-REACHED
MOVE L704 NOT-REACHED
MOVE L705 NOT-REACHED
MOVE L706 NOT-REACHED
MOVE L707 NOT-REACHED
MOVE L708 NOT-REACHED
MOVE L709 NOT-REACHED
MOVE L710 NOT-REACHED
MOVE L711 NOT-REACHED
MOVE L713 NOT-REACHED
MOVE L714 NOT-REACHED
MOVE L716 NOT-REACHED
MOVE L717 NOT-REACHED
MOVE L718 NOT-REACHED
MOVE L719 NOT-REACHED
MOVE L720 NOT-REACHED
MOVE L721 NOT-REACHED
MOVE L722 NOT-REACHED
MOVE L723 NOT-REACHED
MOVE L724 NOT-REACHED
MOVE L729 NOT-REACHED
MOVE L730 NOT-REACHED
MOVE L731 NOT-REACHED
MOVE L732 NOT-REACHED
MOVE L733 NOT-REACHED
MOVE L735 NOT-REACHED
MOVE L736 NOT-REACHED
MOVE L737 NOT-REACHED
MOVE L738 NOT-REACHED
MOVE L739 NOT-APPLIED: not moved in compare: symbol_predicate's answer pages belong to run/file_buffers (keyed by TextId, CHOICE 18) and StepSummary::tests to prepare; its bound literal is BoundComparison
MOVE L740 NOT-REACHED
MOVE L741 NOT-REACHED
MOVE L742 NOT-REACHED
MOVE L743 NOT-REACHED
MOVE L744 NOT-REACHED
MOVE L745 NOT-REACHED
MOVE L746 NOT-REACHED
MOVE L747 NOT-REACHED
MOVE L748 NOT-REACHED
MOVE L749 NOT-REACHED
MOVE L750 NOT-REACHED
MOVE L751 NOT-REACHED
MOVE L752 NOT-REACHED
MOVE L753 NOT-REACHED
MOVE L754 NOT-REACHED
MOVE L755 NOT-REACHED
MOVE L756 NOT-REACHED
MOVE L757 NOT-REACHED
MOVE L758 NOT-REACHED
MOVE L765 NOT-REACHED
MOVE L766 NOT-REACHED
MOVE L767 NOT-REACHED
MOVE L768 NOT-REACHED
MOVE L774 NOT-APPLIED: MadeText(String) not moved: a made text is the caller's Vec<u8> buffer (bytes; FunctionsItem::apply, CHOICE 10)
MOVE L775 NOT-REACHED
MOVE L776 NOT-REACHED
MOVE L777 NOT-REACHED
MOVE L778 NOT-REACHED
MOVE L779 NOT-REACHED
MOVE L780 NOT-REACHED
MOVE L781 NOT-REACHED
MOVE L788 NOT-REACHED
MOVE L789 NOT-REACHED
MOVE L791 NOT-REACHED
MOVE L794 NOT-REACHED
MOVE L796 NOT-REACHED
MOVE L797 NOT-REACHED
MOVE L799 NOT-REACHED
MOVE L802 NOT-REACHED
MOVE L803 NOT-REACHED
MOVE L806 NOT-REACHED
MOVE L807 NOT-REACHED
MOVE L810 NOT-REACHED
MOVE L811 NOT-REACHED
MOVE L812 NOT-REACHED
MOVE L814 NOT-REACHED
MOVE L862 NOT-REACHED
MOVE L863 NOT-REACHED
MOVE L864 NOT-APPLIED: CHOICE 23: translate() placed in compare/bound_comparison/value.rs beside the interpreter, not glob_any/item.rs
MOVE L865 NOT-REACHED
MOVE L866 NOT-REACHED
MOVE L867 NOT-REACHED
MOVE L868 NOT-REACHED
MOVE L869 NOT-REACHED
MOVE L870 NOT-REACHED
MOVE L871 NOT-REACHED
MOVE L872 NOT-REACHED
MOVE L873 NOT-REACHED
MOVE L874 NOT-REACHED
MOVE L875 NOT-REACHED
MOVE L876 NOT-REACHED
MOVE L877 NOT-REACHED
MOVE L878 NOT-REACHED

## API lines that did not compile

## Tests
TEST L3 NOT-REACHED - phase run not reached
TEST L4 NOT-REACHED - phase operator_catalog not reached
TEST L5 NOT-REACHED - phase operator_catalog not reached
TEST L6 NOT-REACHED - phase operator_catalog not reached
TEST L7 NOT-REACHED - phase operator_catalog not reached
TEST L8 NOT-REACHED - phase operator_catalog not reached
TEST L9 PASS compare::collections::functions::starts_with::item_test::succeeds,compare::collections::functions::ends_with::item_test::succeeds 6 of 10 rows restated over TextBytes; 4 dropped (2 Unlocated sides, 2 another-family refusals: CHOICE 15); the number-side row in compare::service_test::comparators
TEST L10 PASS compare::service_test::comparators::test::succeeds 5 of 6 rows through the evaluation; the another-family refusal dropped (CHOICE 15)
TEST L11 PASS compare::collections::functions::float_text_gte::item_test::succeeds 3 of 3 value rows; the another-family refusal dropped
TEST L12 FAIL compare::collections::functions::glob_any::item_test::succeeds a_double_star_crosses_directories: expected Holds, answered Fails: the LEAK rewrite changes the pattern, not the text (CHOICE 14); 14 of 16 rows stated, 2 dropped (an empty list, another-family refusal)
TEST L13 PASS compare::service_test::comparators::test::succeeds 2 of 3 rows; the another-family refusal dropped
TEST L14 PASS compare::collections::functions::numeric_gte::item_test::succeeds,compare::collections::functions::integer_successor::item_test::succeeds,compare::service_test::comparators::test::succeeds 12 rows over text, 3 whole-number and flag rows through the evaluation; 3 dropped (Unlocated, list, another-family); integer_successor rows placed by CHOICE 20
TEST L15 PASS compare::collections::functions::natural_lt::item_test::succeeds,compare::service_test::comparators::test::succeeds natural rows in natural_lt, ordinary rows as Comparator (CHOICE 21); the another-family refusal dropped
TEST L16 PASS compare::service_test::comparators::test::succeeds 1 of 5 rows (a pattern read from a row); unbound and wrong-binding parameter rows dropped (CHOICE 17); the unlocated-name and uncompilable-pattern-per-row rows not stated
TEST L17 PASS compare::service_test::comparators::test::succeeds a name equal to a text, without the hash; the decided-once rows dropped (CHOICE 18)
TEST L18 NOT-REACHED - phase operator_catalog not reached
TEST L19 NOT-REACHED - phase operator_catalog not reached
TEST L20 NOT-REACHED - phase operator_catalog not reached
TEST L21 NOT-REACHED - phase operator_catalog not reached
TEST L22 PASS compare::collections::functions::pascal::item_test::succeeds,compare::collections::functions::camel::item_test::succeeds,compare::collections::functions::snake::item_test::succeeds,compare::collections::functions::kebab::item_test::succeeds,compare::collections::functions::lower::item_test::succeeds,compare::collections::functions::concat::item_test::succeeds 11 of 11 rows, split by item
TEST L23 PASS compare::service_test::numbers::test::succeeds carried as it is (8 rows)
TEST L24 PASS compare::service_test::comparators::test::succeeds 1 of 3 rows (a written number); the 2 parameter refusals dropped (CHOICE 17)
TEST L25 NOT-REACHED - phase operator_catalog not reached
TEST L26 NOT-REACHED - phase operator_catalog not reached
TEST L27 PASS compare::bound_comparison::value_test::regex_succeeds,compare::bound_comparison::value_test::regex_refuses 3 of 3 rows, LEAK neutral marker applied
TEST L28 PASS compare::bound_comparison::value_test::prepared_concurrent_literal_users restated: one bound literal answers concurrent users alike; main's slot identity and laziness rows have no subject (bind once replaces PreparedMatchers)
TEST L29 NOT-REACHED - phase operator_catalog not reached
TEST L30 NOT-REACHED - phase operator_catalog not reached
TEST L31 NOT-REACHED - phase operator_catalog not reached
TEST L32 NOT-REACHED - phase operator_catalog not reached
TEST L33 NOT-REACHED - phase operator_catalog not reached
TEST L34 NOT-REACHED - phase operator_catalog not reached
TEST L35 NOT-REACHED - phase operator_catalog not reached
TEST L36 NOT-REACHED - phase operator_catalog not reached
TEST L37 NOT-REACHED - phase operator_catalog not reached
TEST L38 NOT-REACHED - phase operator_catalog not reached
TEST L39 NOT-REACHED - phase operator_catalog not reached
TEST L40 NOT-REACHED - phase operator_catalog not reached
TEST L41 NOT-REACHED - phase operator_catalog not reached
TEST L42 NOT-REACHED - phase operator_catalog not reached
TEST L43 NOT-REACHED - phase operator_catalog not reached
TEST L44 NOT-REACHED - phase operator_catalog not reached
TEST L45 NOT-REACHED - phase operator_catalog not reached
TEST L46 NOT-REACHED - phase operator_catalog not reached
TEST L47 NOT-REACHED - phase operator_catalog not reached
TEST L48 NOT-REACHED - phase operator_catalog not reached
TEST L49 NOT-REACHED - phase prepare not reached
TEST L50 NOT-REACHED - phase prepare not reached
TEST L51 NOT-REACHED - phase prepare not reached
TEST L52 NOT-REACHED - phase prepare not reached
TEST L53 NOT-REACHED - phase prepare not reached
TEST L54 NOT-REACHED - phase prepare not reached
TEST L55 NOT-REACHED - phase prepare not reached
TEST L56 NOT-REACHED - phase prepare not reached
TEST L57 NOT-REACHED - phase prepare not reached
TEST L58 NOT-REACHED - phase run not reached
TEST L59 NOT-REACHED - phase run not reached
TEST L60 NOT-REACHED - phase prepare not reached
TEST L61 NOT-REACHED - phase run not reached
TEST L62 NOT-REACHED - phase run not reached
TEST L63 NOT-REACHED - phase prepare not reached
TEST L64 NOT-REACHED - phase run not reached
TEST L65 NOT-REACHED - phase prepare not reached
TEST L66 NOT-REACHED - phase run not reached
TEST L67 NOT-REACHED - phase prepare not reached
TEST L68 NOT-REACHED - phase run not reached
TEST L69 NOT-REACHED - phase run not reached
TEST L70 NOT-REACHED - phase run not reached
TEST L71 NOT-REACHED - phase run not reached
TEST L72 NOT-REACHED - phase run not reached
TEST L73 NOT-REACHED - phase operator_catalog not reached
TEST L74 NOT-REACHED - phase operator_catalog not reached
TEST L75 NOT-REACHED - phase operator_catalog not reached
TEST L76 NOT-REACHED - phase operator_catalog not reached
TEST L77 NOT-REACHED - phase operator_catalog not reached
TEST L78 NOT-REACHED - phase operator_catalog not reached
TEST L79 NOT-REACHED - phase operator_catalog not reached
TEST L80 NOT-REACHED - phase operator_catalog not reached
TEST L81 NOT-REACHED - phase operator_catalog not reached
TEST L82 NOT-REACHED - phase operator_catalog not reached
TEST L83 NOT-REACHED - phase operator_catalog not reached
TEST L84 NOT-REACHED - phase operator_catalog not reached
TEST L85 NOT-REACHED - phase run not reached
TEST L86 NOT-REACHED - phase run not reached
TEST L87 NOT-REACHED - phase operator_catalog not reached
TEST L88 NOT-REACHED - phase operator_catalog not reached
TEST L89 NOT-REACHED - phase operator_catalog not reached
TEST L90 NOT-REACHED - phase prepare not reached
TEST L91 NOT-REACHED - phase prepare not reached
TEST L92 NOT-REACHED - phase run not reached
TEST L93 NOT-REACHED - phase run not reached
TEST L94 NOT-REACHED - phase run not reached
TEST L95 NOT-REACHED - phase run not reached
TEST L96 NOT-REACHED - phase run not reached
TEST L97 NOT-REACHED - phase run not reached
TEST L98 NOT-REACHED - phase run not reached
TEST L99 NOT-REACHED - phase run not reached
TEST L100 NOT-REACHED - phase run not reached
TEST L101 NOT-REACHED - phase run not reached
TEST L102 NOT-REACHED - phase run not reached
TEST L103 NOT-REACHED - phase run not reached
TEST L104 NOT-REACHED - phase run not reached
TEST L105 NOT-REACHED - phase run not reached
TEST L106 NOT-REACHED - phase run not reached
TEST L107 NOT-REACHED - phase run not reached
TEST L108 NOT-REACHED - phase run not reached
TEST L109 NOT-REACHED - phase run not reached
TEST L110 NOT-REACHED - phase run not reached
TEST L111 NOT-REACHED - phase run not reached
TEST L112 NOT-REACHED - phase run not reached
TEST L113 NOT-REACHED - phase run not reached
TEST L114 NOT-REACHED - phase run not reached
TEST L115 NOT-REACHED - phase run not reached
TEST L116 NOT-REACHED - phase run not reached
TEST L117 NOT-REACHED - phase run not reached
TEST L118 NOT-REACHED - phase run not reached
TEST L119 NOT-REACHED - phase run not reached
TEST L120 NOT-REACHED - phase operator_catalog not reached
TEST L121 NOT-REACHED - phase operator_catalog not reached
TEST L122 NOT-REACHED - phase operator_catalog not reached
TEST L123 NOT-REACHED - phase operator_catalog not reached
TEST L124 NOT-REACHED - phase operator_catalog not reached
TEST L125 NOT-REACHED - phase prepare not reached
TEST L126 NOT-REACHED - phase operator_catalog not reached
TEST L127 NOT-REACHED - phase prepare not reached
TEST L128 NOT-REACHED - phase operator_catalog not reached
TEST L129 NOT-REACHED - phase operator_catalog not reached
TEST L130 NOT-REACHED - phase prepare not reached
TEST L131 NOT-REACHED - phase operator_catalog not reached
TEST L132 NOT-REACHED - phase operator_catalog not reached
TEST L133 NOT-REACHED - phase operator_catalog not reached
TEST L134 NOT-REACHED - phase operator_catalog not reached
TEST L135 NOT-REACHED - phase operator_catalog not reached
TEST L136 NOT-REACHED - phase operator_catalog not reached
TEST L137 NOT-REACHED - phase prepare not reached
TEST L138 NOT-REACHED - phase operator_catalog not reached
TEST L139 NOT-REACHED - phase run not reached
TEST L140 NOT-REACHED - phase operator_catalog not reached
TEST L141 NOT-REACHED - phase prepare not reached
TEST L142 NOT-REACHED - phase operator_catalog not reached
TEST L143 NOT-REACHED - phase run not reached
TEST L144 NOT-REACHED - phase run not reached
TEST L145 NOT-REACHED - phase run not reached
TEST L146 NOT-REACHED - phase run not reached
TEST L147 NOT-REACHED - phase run not reached
TEST L148 NOT-REACHED - phase operator_catalog not reached
TEST L149 NOT-REACHED - phase operator_catalog not reached
TEST L150 NOT-REACHED - phase operator_catalog not reached
TEST L151 PASS compare::collections::functions::pascal::item_test::succeeds,compare::collections::functions::camel::item_test::succeeds,compare::collections::functions::snake::item_test::succeeds,compare::collections::functions::kebab::item_test::succeeds,compare::collections::functions::lower::item_test::succeeds,compare::collections::functions::concat::item_test::succeeds the same 11 case rows as main's (identical files at 2a207464c)
TEST L152 NOT-REACHED - phase operator_catalog not reached
TEST L153 NOT-REACHED - phase operator_catalog not reached
TEST L154 DROPPED - dropped: "crate? delete both." (owner 29 Nov, bead ryo-fmx3.1.13.23.4.131) [was carried: 3 case rows: descriptions]
TEST L155 NOT-REACHED - phase operator_catalog not reached
TEST L156 NOT-REACHED - phase operator_catalog not reached
TEST L157 PASS compare::bound_comparison::value_test::glob_succeeds 28 of 28 rows plus the nesting-limit check; interpreter and prepared form agree
TEST L158 PASS compare::bound_comparison::value_test::spans_succeed,compare::bound_comparison::value_test::spans_refuse 3 of 3 rows
TEST L159 STUB-GAP compare::service_test::matching::test::succeeds,compare::service_test::matching::test::refuses panicked:/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-measure/src/instruments/kit/value.rs
TEST L160 STUB-GAP compare::service_test::matching::test::succeeds,compare::service_test::matching::test::refuses panicked:/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-measure/src/instruments/kit/value.rs
TEST L161 STUB-GAP compare::service_test::matching::test::succeeds,compare::service_test::matching::test::refuses panicked:/workspaces/idiomatic-target/ryo-trial-operators-stubs/idiomatic-sh-ryo-measure/src/instruments/kit/value.rs
TEST L162 NOT-REACHED - phase prepare not reached
TEST L163 NOT-REACHED - phase operator_catalog not reached
TEST L164 NOT-REACHED - phase operator_catalog not reached
TEST L165 NOT-REACHED - phase operator_catalog not reached
TEST L166 PASS compare::collections::functions::matches::item_test::succeeds,compare::collections::functions::matches::item_test::refuses 4 rows (new)
TEST L167 PASS compare::collections::functions::integer_successor::item_test::succeeds main's 6 integer_successor rows (CHOICE 20)
TEST L168 NOT-REACHED - phase operator_catalog not reached
TEST L169 NOT-REACHED - phase operator_catalog not reached
TEST L170 NOT-REACHED - phase prepare not reached
TEST L171 NOT-REACHED - phase prepare not reached
TEST L172 NOT-REACHED - phase prepare not reached
TEST L173 NOT-REACHED - phase run not reached
TEST L174 NOT-REACHED - phase run not reached
TEST L175 NOT-REACHED - phase run not reached
TEST L176 NOT-REACHED - phase run not reached
TEST L177 NOT-REACHED - phase run not reached
TEST L178 NOT-REACHED - phase run not reached
TEST L179 NOT-REACHED - phase run not reached
TEST L180 NOT-REACHED - phase run not reached
TEST L181 NOT-REACHED - phase run not reached
TEST L182 NOT-REACHED - phase run not reached
TEST L183 NOT-REACHED - phase run not reached
TEST L184 NOT-REACHED - phase operator_catalog not reached
TEST L185 NOT-REACHED - phase operator_catalog not reached
TEST L186 NOT-REACHED - phase operator_catalog not reached
TEST L187 NOT-REACHED - phase operator_catalog not reached
TEST L188 NOT-REACHED - phase operator_catalog not reached
TEST L189 NOT-REACHED - phase operator_catalog not reached
TEST L190 NOT-REACHED - phase operator_catalog not reached
TEST L191 NOT-REACHED - phase operator_catalog not reached
TEST L192 NOT-REACHED - phase operator_catalog not reached
TEST L193 NOT-REACHED - phase operator_catalog not reached
TEST L194 NOT-REACHED - phase operator_catalog not reached
TEST L195 NOT-REACHED - phase operator_catalog not reached
TEST L196 NOT-REACHED - phase operator_catalog not reached
TEST L197 NOT-REACHED - phase operator_catalog not reached
TEST L198 NOT-REACHED - phase operator_catalog not reached
TEST L199 NOT-REACHED - phase operator_catalog not reached
TEST L200 NOT-REACHED - phase operator_catalog not reached
TEST L201 NOT-REACHED - phase operator_catalog not reached
TEST L202 NOT-REACHED - phase operator_catalog not reached
TEST L203 NOT-REACHED - phase operator_catalog not reached
TEST L204 NOT-REACHED - phase operator_catalog not reached
TEST L205 NOT-REACHED - phase operator_catalog not reached
TEST L206 NOT-REACHED - phase operator_catalog not reached
TEST L207 NOT-REACHED - phase operator_catalog not reached
TEST L208 NOT-REACHED - phase operator_catalog not reached
TEST L209 NOT-REACHED - phase operator_catalog not reached
TEST L210 NOT-REACHED - phase operator_catalog not reached
TEST L211 NOT-REACHED - phase operator_catalog not reached
TEST L212 NOT-REACHED - phase operator_catalog not reached
TEST L213 NOT-REACHED - phase operator_catalog not reached
TEST L214 NOT-REACHED - phase operator_catalog not reached
TEST L215 NOT-REACHED - phase operator_catalog not reached
TEST L216 NOT-REACHED - deferred to the run phase (CHOICE 19)
TEST L217 NOT-REACHED - deferred to the run phase (CHOICE 19)
TEST L218 NOT-REACHED - deferred to the run phase (CHOICE 19)
TEST L219 NOT-REACHED - phase operator_catalog not reached
TEST L220 NOT-REACHED - phase operator_catalog not reached
TEST L221 NOT-REACHED - phase run not reached
TEST L222 NOT-REACHED - phase run not reached
TEST L223 NOT-REACHED - phase run not reached
TEST L224 NOT-REACHED - phase run not reached
TEST L225 NOT-REACHED - phase run not reached
TEST L226 NOT-REACHED - phase run not reached
TEST L227 NOT-REACHED - phase run not reached
TEST L228 NOT-REACHED - phase prepare not reached
TEST L229 NOT-REACHED - phase prepare not reached
TEST L230 NOT-REACHED - phase prepare not reached
TEST L231 NOT-REACHED - phase prepare not reached
TEST L232 NOT-REACHED - phase run not reached
TEST L233 NOT-REACHED - phase run not reached
TEST L234 NOT-REACHED - phase prepare not reached
TEST L235 NOT-REACHED - phase prepare not reached
TEST L236 NOT-REACHED - phase run not reached
TEST L237 NOT-REACHED - phase run not reached
TEST L238 NOT-REACHED - phase run not reached
TEST L239 NOT-REACHED - phase operator_catalog not reached
TEST L240 NOT-REACHED - phase operator_catalog not reached
TEST L241 NOT-REACHED - phase operator_catalog not reached
TEST L242 NOT-REACHED - phase operator_catalog not reached
TEST L243 NOT-REACHED - phase operator_catalog not reached
TEST L244 NOT-REACHED - phase operator_catalog not reached
TEST L245 NOT-REACHED - phase run not reached
TEST L246 NOT-REACHED - phase run not reached
TEST L247 NOT-REACHED - phase kernels not reached
TEST L248 NOT-REACHED - phase stops not reached

## Harness
- The crate is its own `[workspace]` root (crates/ryo/Cargo.toml and its lock are not edited); Cargo.lock copied from build 139's (`$O/Cargo.lock.2a207464c`) and resolved offline.
- [dependencies] name the four stubs by absolute path; externals pinned to build 139's lock versions. [dev-dependencies]: the table and measure stubs WITHOUT `features = ["fixtures"]` (the stubs have no such feature, scope fact 3), the crate itself with `fixtures`, divan. The acceptance does not check [dev-dependencies].
- Phase A's surface started from `checks/stub-workspace.py`'s transcription of the snapshot's api.txt (its `src/` tree copied from `$ST/idiomatic-sh-ryo-operators`), then laid into sheet 5t's files (concept module files, `service_test.rs` and `value_test.rs` of every concept and value, the three collections with their 34 + 14 + 4 item directories, run/groups, run/fixtures). The work order does not cite the generator; a builder writing the 394 lines by hand would meet each normalisation its docstring lists (parameter names, implicit impl generics). The listing-lines-per-hour rate of phase A is therefore not a hand-writing rate.
- The stub control's 7 listing-diff lines (`+ impl Clone for <Service>`) are the generator writing api.txt:508-514's Clone impls by hand; api.txt tags them "derived" and listing-diff skips derive-generated impls, so the trial derives Clone and its listing has none of the 7. RESULT listing compares the two sets (scope 2.3), so a trial listing that matches api.txt better than the control reads FAIL.
- `#[allow(dead_code)]` with a `// trial:` reason on the three `collections` modules, `run::groups` and the six services' and `Swapped`'s fields while their bodies are `todo!()` (phase A); each goes when its phase moves the bodies.
- Not run against stubs (scope 2.9): `tm check` (brief item 6), the allocation test's numbers, `cargo bench`, `cargo tree`, the gate lines of brief item 7 (images, price-line, window-nine) and brief item 9's profile commands: they need real dependencies, the integrator or images.
- `#[cfg(any())]` on a stub-gap test is a throwaway harness deviation, not a test exemption; it must not carry into the real build.
- Tests compare faults by `cases::FaultName` (a variant's name), added to src/cases.rs: `OperatorFault` cannot derive `Debug`/`PartialEq` while the table stub's `ColumnNumber` derives neither (CHOICE 8). Throwaway; the real build derives on `OperatorFault`.
- `#[allow(dead_code)]` with a `// trial:` reason on the compare evaluation (`NULL`, `RowValues`, `eval`, `call`, `same`, `order`, `compares`, `truthy`, `Expression`, `Value`, `ValueKind`, `Numeric::Whole`), `regex_spans`, `SharedExpression::expression` and `OperatorWords`' unread fields: their readers are the kernels of later phases; the tests read them.
- compare/service_test/matching drives `CompareService` with `ryo_measure::Kit::all_off()`, whose stub body is `todo!()`: every row panics in the measure stub (STUB-GAP), so the bind path through the service is unproved here; the same `bind_test` is proved through the item tests.

## Clock and rate
