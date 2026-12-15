//! Literal binding across original scalar domains.
use self::comparators::fixtures::PureComparison;
use super::collections::functions::interface::{
    FunctionInput, FunctionKind, FunctionResult, FunctionsItem, PredicateInput, PredicateMode,
};
use super::concepts::scalar_words::interface::ScalarWordsServicePort;
use super::schema::ScalarCell;
use super::service;
use super::service::{DYNAMIC_PATTERN_CACHE_CAP, MembershipHit, symbol_set_contains, verdict};
use super::types::{AnswerBank, BoundComparison, MadeText, PredicateOutcome};
use crate::compare::concepts::binding::interface::BindingServicePort as _;
use crate::compare::concepts::binding::schema::{SelectBindStep, SelectBinder};
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::{
    ExpressionColumn, ExpressionPair, FunctionCall, LiteralText, LiteralWord, PlanConstant,
    PlanExpression, PlanNumber, Scalar, SourceAlias, SymbolSet, WholeNumber,
};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::service as prepare;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::{
    FunctionItems, OperatorItems, compare::collections::functions::interface::ScalarFamily,
    compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort,
    compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
    compare::types::Function, operator_catalog::errors::OperatorFault,
};
use PredicateOutcome::{Fails, Holds};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use num_bigint::BigInt;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn text_maker_refused_as_a_test() {
    let compare = crate::compare::factory::new(FunctionItems::all(), Off);
    for function in [
        Function::Camel,
        Function::Concat,
        Function::Kebab,
        Function::Lower,
        Function::Pascal,
        Function::Snake,
    ] {
        assert!(matches!(
            compare.bind(function, b"a".as_slice().into()),
            Err(OperatorFault::WrongTest)
        ));
    }
    assert!(matches!(
        compare.bind(Function::Matches, b"[".as_slice().into()),
        Err(OperatorFault::InvalidPattern(_))
    ));
    let globs = compare
        .bind_globs(&["a{b,c}*".to_owned().into(), "**/?.txt".to_owned().into()])
        .expect("compile glob alternatives");
    for (input, expected) in [("ac/next", Holds), ("é.txt", Holds), ("none", Fails)] {
        assert_eq!(service::holds(&globs, input.as_bytes().into()), expected);
    }
}
#[test]
fn comparison_laws() {
    let service = crate::compare::factory::new(FunctionItems::all(), Off);
    for (function, left, right, expected) in [
        (Function::Matches, "planet", "an", Holds),
        (Function::EndsWith, "abc", "b", Fails),
        (Function::StartsWith, "λx", "λ", Holds),
        (Function::IntegerSuccessor, "9_999", "10000", Holds),
        (Function::IntegerSuccessor, "1.0", "2", Fails),
        (Function::FloatTextGreaterOrEqual, "inf", "-1", Fails),
        (Function::FloatTextGreaterOrEqual, " 2 ", "1", Holds),
        (Function::NumericGreaterOrEqual, "1_000", "200", Holds),
        (Function::NaturalLess, "x 9", "x10", Holds),
        (Function::NaturalLess, "x09", "x2", Holds),
    ] {
        let bound = service
            .bind(function, right.as_bytes().into())
            .expect("bound comparison");
        assert_eq!(service::holds(&bound, left.as_bytes().into()), expected);
    }
}

#[test]
fn affixes_distinguish_invalid_utf8_bytes_and_match_only_at_the_requested_end() {
    let service = crate::compare::factory::new(FunctionItems::all(), Off);
    for (function, matching, different_byte, wrong_end) in [
        (Function::StartsWith, b"\xffx!", b"\xfex!", b"!\xffx"),
        (Function::EndsWith, b"!\xffx", b"!\xfex", b"\xffx!"),
    ] {
        let bound = service
            .bind(function, b"\xffx".as_slice().into())
            .expect("raw byte pattern");
        assert_eq!(service::holds(&bound, matching.as_slice().into()), Holds);
        assert_eq!(
            service::holds(&bound, different_byte.as_slice().into()),
            Fails
        );
        assert_eq!(service::holds(&bound, wrong_end.as_slice().into()), Fails);
    }
}

#[test]
fn successor_does_not_wrap_from_maximum_to_a_valid_minimum_operand() {
    let service = crate::compare::factory::new(FunctionItems::all(), Off);
    let minimum = i128::MIN.to_string();
    let bound = service
        .bind(Function::IntegerSuccessor, minimum.as_bytes().into())
        .expect("representable right operand");
    assert_eq!(
        service::holds(&bound, i128::MAX.to_string().as_bytes().into()),
        Fails
    );
}

/// Unbounded addition supplies an independent oracle at the signed carry boundary.
#[test]
fn integer_successor_case_table() {
    let service = crate::compare::factory::new(FunctionItems::all(), Off);
    for left in [i128::MIN, 0, i128::MAX - 1, i128::MAX] {
        let one = BigInt::from(1_u8);
        let successor = (BigInt::from(left) + one).to_string();
        let bound = service
            .bind(Function::IntegerSuccessor, successor.as_bytes().into())
            .expect("bound right integer");
        let result = service::holds(&bound, left.to_string().as_bytes().into());
        assert_eq!(result, if left == i128::MAX { Fails } else { Holds });
    }
}
/// The prepared regex is read twice from a single binding, as the original caller did.
#[test]
fn domain_patterns_service_test_succeeds() {
    let compare = crate::compare::factory::new(FunctionItems::all(), Off);
    let pattern = compare
        .bind(
            Function::Matches,
            b"(?i)^ *noqa: *E722(?:[, ]|$)".as_slice().into(),
        )
        .expect("valid regular expression");
    for (label, text, expected) in [
        (
            "case_insensitive_directive_word_boundary",
            " NOQA: E722, F401",
            Holds,
        ),
        ("code_prefix_is_not_a_code", "noqa: E7220", Fails),
    ] {
        assert_eq!(service::holds(&pattern, text.as_bytes().into()), expected);
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/patterns/service_test.rs",
            label,
            &expected,
            &service::holds(&pattern, text.as_bytes().into()),
        );
    }
}
#[test]
fn domain_patterns_service_test_refuses() {
    let compare = crate::compare::factory::new(FunctionItems::all(), Off);
    let actual = matches!(
        compare.bind(Function::Matches, b"[".as_slice().into()),
        Err(OperatorFault::InvalidPattern(_))
    );
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/patterns/service_test.rs",
        "invalid_pattern_is_a_failure",
        &true,
        &actual,
    );
}

#[derive(Clone)]
struct CountingCompare<C> {
    inner: C,
    bind_calls: Arc<AtomicUsize>,
    glob_calls: Arc<AtomicUsize>,
}

impl<C: ScalarBindingsServicePort<Selection = FunctionItems>> ScalarBindingsServicePort
    for CountingCompare<C>
{
    fn selected_functions(&self) -> &Self::Selection {
        ScalarBindingsServicePort::selected_functions(&self.inner)
    }
}
impl<C> ScalarFamily for CountingCompare<C> {
    type Selection = FunctionItems;
}
impl<C: CompareServicePort> CompareServicePort for CountingCompare<C> {
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        let _prev = self.bind_calls.fetch_add(1, Ordering::Relaxed);
        self.inner.bind(function, right)
    }

    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let _prev = self.glob_calls.fetch_add(1, Ordering::Relaxed);
        self.inner.bind_globs(patterns)
    }
}

#[test]
fn prepare_pattern_cache_deduplicates_regex_and_globs_across_nodes() {
    let bind_calls = Arc::new(AtomicUsize::new(0));
    let glob_calls = Arc::new(AtomicUsize::new(0));
    let counting = CountingCompare {
        inner: crate::compare::factory::new(FunctionItems::all(), Off),
        bind_calls: Arc::clone(&bind_calls),
        glob_calls: Arc::clone(&glob_calls),
    };
    let prepare = crate::prepare::factory::new(
        crate::kernels::service::KernelsService::new(
            &crate::operator_catalog::factory::new(OperatorItems::all(), Off),
            counting,
            ryo_symbols::factory::new(Off),
            Off,
            crate::kernels::concepts::select::factory::new(Off),
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut logical = prepare::logical_program();
    let rel = PlanInput::Relation(0.into());
    let inputs = [rel];
    prepare::input(&mut logical, rel, shape);
    let regex_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::Matches,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        column: "text".to_owned().into(),
                        alias: SourceAlias::Unwritten,
                    }),
                    PlanExpression::Literal(PlanConstant::Text("^foo_[0-9]+$".to_owned().into())),
                ],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let glob_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::GlobAny,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        column: "text".to_owned().into(),
                        alias: SourceAlias::Unwritten,
                    }),
                    PlanExpression::List(vec![
                        PlanExpression::Literal(PlanConstant::Text(
                            "src/**/*.rs".to_owned().into(),
                        )),
                        PlanExpression::Literal(PlanConstant::Text("lib/*.rs".to_owned().into())),
                    ]),
                ],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    for _ in 0_usize..4_usize {
        let _regex_id = prepare::node(
            &mut logical,
            LogicalNode {
                call: &regex_call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
        let _glob_id = prepare::node(
            &mut logical,
            LogicalNode {
                call: &glob_call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
    }
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let prepared = prepare
        .prepare(&logical, &[], &mut symbols)
        .expect("prepare with duplicate patterns succeeds");
    assert_eq!(
        bind_calls.load(Ordering::Relaxed),
        1,
        "duplicate regex across 4 nodes must compile exactly once"
    );
    assert_eq!(
        glob_calls.load(Ordering::Relaxed),
        1,
        "duplicate glob list across 4 nodes must compile exactly once"
    );
    assert!(
        prepared.as_ref().compile_cache.is_none(),
        "per-prepare compile cache must be dropped after prepare()"
    );
}

#[test]
fn symbol_set_and_hoisted_constant_predicate_binding() {
    // Verify PlanExpression::In binds to Scalar::MemberSet and numeric_gte(col, 42) hoists to Scalar::Test.
    let shape = Shape::from(vec![ShapeColumn {
        name: "v".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let args = SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::And(ExpressionPair {
                left: Box::new(PlanExpression::In(ExpressionPair {
                    left: Box::new(PlanExpression::Column(ExpressionColumn {
                        column: "v".to_owned().into(),
                        alias: SourceAlias::Unwritten,
                    })),
                    right: Box::new(PlanExpression::List(vec![
                        PlanExpression::Literal(PlanConstant::Text("a".to_owned().into())),
                        PlanExpression::Literal(PlanConstant::Text("b".to_owned().into())),
                    ])),
                })),
                right: Box::new(PlanExpression::Call(FunctionCall {
                    function: Function::NumericGreaterOrEqual,
                    arguments: vec![
                        PlanExpression::Column(ExpressionColumn {
                            column: "v".to_owned().into(),
                            alias: SourceAlias::Unwritten,
                        }),
                        PlanExpression::Number(PlanNumber::Whole(WholeNumber::from(42))),
                    ],
                })),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let compare = crate::compare::factory::new(FunctionItems::all(), Off);
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kit = Recorder::default();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let resolver = crate::compare::concepts::binding::factory::new(&kit, &kernels);
    let mut binder = SelectBinder::from(&args);
    let mut compiled = None;
    let bound = loop {
        match resolver
            .bind_select_step(&mut binder, compiled.take(), &[&shape], &mut symbols)
            .expect("bind")
        {
            SelectBindStep::Done(done) => break done,
            SelectBindStep::NeedGlobs(patterns) => {
                compiled = Some(compare.bind_globs(&patterns));
            }
            SelectBindStep::NeedLiteral(func, pattern) => {
                compiled = Some(compare.bind(func, pattern.as_ref().as_bytes().into()));
            }
        }
    };
    let snapshot = kit.snapshot().expect("binding completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::compare::concepts::binding::service::bind_select_step"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["NeedLiteral"], 1);
    assert_eq!(point.outcomes["Done"], 1);
    let Scalar::And(left, right) = bound.condition else {
        panic!("expected And")
    };
    assert!(matches!(
        *left,
        Scalar::MemberSet(_, CellKind::Symbol, _, _)
    ));
    assert!(matches!(*right, Scalar::Test(..)));
}

struct DynamicTestWords<Words> {
    /// Injected word operations.
    dictionaries: Words,
    dict: Dictionary,
    path: Vec<u8>,
}

impl<Words: InternServicePort> ScalarWordsServicePort for DynamicTestWords<Words> {
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(&mut self.dict, text)
    }
    fn symbols(&self) -> &Dictionary {
        &self.dict
    }
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        self.path.as_slice().into()
    }
}

#[test]
fn dynamic_glob_cache_reuses_base_and_resets_local_and_file_verdicts() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let compare = PureComparison(crate::compare::factory::new(FunctionItems::all(), Off));
    let mut base_builder = fixture_words.layer(&FrozenDictionary::default());
    let base_glob = fixture_words.intern(&mut base_builder, b"crates/**/*.rs".as_slice().into());
    let frozen = fixture_words.freeze(base_builder);

    let mut words = DynamicTestWords {
        dictionaries: ryo_symbols::factory::new(Off),
        dict: fixture_words.layer(&frozen),
        path: b"crates/kernel/lib.rs".to_vec(),
    };
    let mut bank = AnswerBank::default();
    let base_glob_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(base_glob)).into());
    let file_zero = ScalarCell(CellKind::File, CellWord::from(0_u64));

    for _ in 0_usize..5_usize {
        let hit = compare
            .evaluate_dynamic_pattern(
                Function::GlobAny,
                file_zero,
                base_glob_cell,
                &mut bank,
                &mut words,
            )
            .expect("glob matches");
        assert_eq!(verdict(hit), Holds);
    }
    assert_eq!(bank.dynamic_compilations.0, 1_usize);

    let local_pat_a = words
        .dictionaries
        .intern(&mut words.dict, b"*.rs".as_slice().into());
    let local_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(local_pat_a)).into());
    let rs_sym = words
        .dictionaries
        .intern(&mut words.dict, b"main.rs".as_slice().into());
    let rs_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(rs_sym)).into());
    for _ in 0_usize..2_usize {
        let ok = compare
            .evaluate_dynamic_pattern(
                Function::GlobAny,
                rs_cell,
                local_cell,
                &mut bank,
                &mut words,
            )
            .expect("local glob a");
        assert_eq!(verdict(ok), Holds);
    }
    assert_eq!(bank.dynamic_compilations.0, 2_usize);

    words.dictionaries.clear(&mut words.dict);
    service::clear_local(&mut bank);
    words.path = b"docs/readme.md".to_vec();
    let local_pat_b = words
        .dictionaries
        .intern(&mut words.dict, b"*.py".as_slice().into());
    assert_eq!(local_pat_a, local_pat_b);
    let rs_sym_2 = words
        .dictionaries
        .intern(&mut words.dict, b"main.rs".as_slice().into());
    let rs_cell_2 = ScalarCell(CellKind::Symbol, u64::from(u32::from(rs_sym_2)).into());
    let local_cell_b = ScalarCell(CellKind::Symbol, u64::from(u32::from(local_pat_b)).into());

    let miss_file = compare
        .evaluate_dynamic_pattern(
            Function::GlobAny,
            file_zero,
            base_glob_cell,
            &mut bank,
            &mut words,
        )
        .expect("base glob refreshed file");
    assert_eq!(verdict(miss_file), Fails);
    assert_eq!(bank.dynamic_compilations.0, 2_usize);

    let miss_local = compare
        .evaluate_dynamic_pattern(
            Function::GlobAny,
            rs_cell_2,
            local_cell_b,
            &mut bank,
            &mut words,
        )
        .expect("local glob b");
    assert_eq!(verdict(miss_local), Fails);
    assert_eq!(bank.dynamic_compilations.0, 3_usize);
}

#[test]
fn dynamic_regex_cache_reuses_valid_and_does_not_cache_invalid() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let compare = PureComparison(crate::compare::factory::new(FunctionItems::all(), Off));
    let mut base_builder = fixture_words.layer(&FrozenDictionary::default());
    let base_regex = fixture_words.intern(&mut base_builder, b"^foo_[0-9]+$".as_slice().into());
    let frozen = fixture_words.freeze(base_builder);

    let mut words = DynamicTestWords {
        dictionaries: ryo_symbols::factory::new(Off),
        dict: fixture_words.layer(&frozen),
        path: Vec::new(),
    };
    let mut bank = AnswerBank::default();
    let base_regex_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(base_regex)).into());
    let foo_sym = words
        .dictionaries
        .intern(&mut words.dict, b"foo_123".as_slice().into());
    let foo_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(foo_sym)).into());
    for _ in 0_usize..3_usize {
        let matched_re = compare
            .evaluate_dynamic_pattern(
                Function::Matches,
                foo_cell,
                base_regex_cell,
                &mut bank,
                &mut words,
            )
            .expect("dynamic regex");
        assert_eq!(verdict(matched_re), Holds);
    }
    assert_eq!(bank.dynamic_compilations.0, 1_usize);

    let bad_re = words
        .dictionaries
        .intern(&mut words.dict, b"[unclosed".as_slice().into());
    let bad_re_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(bad_re)).into());
    for _ in 0_usize..2_usize {
        let err = compare.evaluate_dynamic_pattern(
            Function::Matches,
            foo_cell,
            bad_re_cell,
            &mut bank,
            &mut words,
        );
        assert!(matches!(err, Err(OperatorFault::InvalidPattern(_))));
    }
    assert_eq!(bank.dynamic_compilations.0, 1_usize);
}

pub(crate) mod comparators;
mod matching;
mod numbers;

#[test]
fn binding_reports_the_compiler_call_to_the_root_recorder() {
    let kit = Recorder::default();
    let service = crate::compare::factory::new(FunctionItems::all(), kit.clone());
    let compiled = service
        .bind(Function::Matches, b"^go$".as_slice().into())
        .expect("valid regex");
    assert_eq!(service::holds(&compiled, b"go".as_slice().into()), Holds);
    assert_eq!(service::holds(&compiled, b"gone".as_slice().into()), Fails);
    let snapshot = kit.snapshot().expect("all binding scopes close");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points
            .get("ryo_operators::compare::collections::functions::matches::item::bind")
            .map(|point| point.calls),
        Some(1)
    );
}

/// Keep the same pattern spelling but give it two different matching semantics.
#[derive(Clone)]
struct DynamicSelection(FunctionItems);

impl ScalarSelectionServicePort for DynamicSelection {
    fn select(&self, function: Function) -> Function {
        self.0.select(if function == Function::StartsWith {
            Function::Matches
        } else {
            function
        })
    }
}

#[test]
fn remapped_regex_and_glob_do_not_share_dynamic_pattern_answers() {
    let compare = PureComparison(crate::compare::factory::new(
        DynamicSelection(FunctionItems::all()),
        Off,
    ));
    let mut words = DynamicTestWords {
        dictionaries: ryo_symbols::factory::new(Off),
        dict: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        path: Vec::new(),
    };
    let mut intern = |text: &[u8]| {
        let symbol = words.dictionaries.intern(&mut words.dict, text.into());
        ScalarCell(CellKind::Symbol, u64::from(u32::from(symbol)).into())
    };
    let subject = intern(b"abc");
    let pattern = intern(b"^a.");
    let mut bank = AnswerBank::default();
    for _ in 0_u8..2 {
        for (function, expected) in [(Function::StartsWith, Holds), (Function::GlobAny, Fails)] {
            let cell = compare
                .evaluate_dynamic_pattern(function, subject, pattern, &mut bank, &mut words)
                .expect("both expressions bind");
            assert_eq!(verdict(cell), expected);
        }
    }
    assert_eq!(bank.dynamic_local.len(), 2);
}

/// Observe list selection independently of the installed recorder.
#[derive(Clone)]
struct ProbeGlobList<'a>(&'a Cell<usize>);
impl ScalarSelectionServicePort for ProbeGlobList<'_> {
    fn select(&self, function: Function) -> Function {
        assert_eq!(function, Function::GlobAny);
        self.0.set(self.0.get() + 1);
        function
    }
}

#[test]
fn glob_list_enters_the_selected_member_once_and_scalar_binders_reject_lists() {
    let calls = Cell::new(0);
    let kit = Recorder::default();
    let compare = crate::compare::factory::new(ProbeGlobList(&calls), kit.clone());
    let patterns = ["*.rs".to_owned().into(), "*.py".to_owned().into()];
    let bound = compare.bind_globs(&patterns).expect("two alternatives");
    assert_eq!(calls.get(), 1);
    let snapshot = kit.snapshot().expect("balanced list binding");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.compare.bind.glob_any"].calls, 1);
    assert_eq!(
        points["ryo_operators::compare::collections::functions::glob_any::item::bind"].calls,
        1
    );
    for (text, expected) in [("lib.rs", Holds), ("lib.py", Holds), ("lib.c", Fails)] {
        assert_eq!(service::holds(&bound, text.as_bytes().into()), expected);
    }

    let functions = crate::compare::factory::new(FunctionItems::all(), Off);
    assert!(matches!(
        functions.apply(
            Function::StartsWith,
            FunctionInput::Bind(PredicateInput::Alternatives(&patterns))
        ),
        Err(OperatorFault::WrongBinding)
    ));
}

#[test]
fn sparse_membership_deduplicates_literals_and_excludes_missing_cells() {
    let set = [64, 1000, 0, 63, 64, u64::MAX]
        .into_iter()
        .map(LiteralWord)
        .collect::<SymbolSet>();
    for (values, expected) in [
        (&[0, 63, 64, 1000][..], MembershipHit::Present),
        (&[1, u64::MAX][..], MembershipHit::Absent),
    ] {
        for &value in values {
            assert_eq!(symbol_set_contains(&set, value.into()), expected);
        }
    }

    assert_eq!(set.words.len(), 4);
    assert_eq!(set.blocks.len(), 3);
}

#[test]
fn a_full_local_pattern_cache_retains_the_new_key_without_rebinding() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut words = DynamicTestWords {
        dict: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries,
        path: b"target/file".to_vec(),
    };
    let compare = PureComparison(crate::compare::factory::new(FunctionItems::all(), Off));
    let mut bank = AnswerBank::default();
    let file = ScalarCell(CellKind::File, 0_u64.into());
    for i in 0..DYNAMIC_PATTERN_CACHE_CAP {
        let prefix = format!("other/{i}");
        let id = words
            .dictionaries
            .intern(&mut words.dict, prefix.as_bytes().into());
        let cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(id)).into());
        let found = compare
            .evaluate_dynamic_pattern(Function::StartsWith, file, cell, &mut bank, &mut words)
            .expect("prefix");
        assert_eq!(verdict(found), Fails);
    }
    assert_eq!(bank.dynamic_local.len(), DYNAMIC_PATTERN_CACHE_CAP);
    let id = words
        .dictionaries
        .intern(&mut words.dict, b"target/".as_slice().into());
    let cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(id)).into());
    for _ in 0_usize..2 {
        let found = compare
            .evaluate_dynamic_pattern(Function::StartsWith, file, cell, &mut bank, &mut words)
            .expect("prefix after eviction");
        assert_eq!(verdict(found), Holds);
        assert_eq!(bank.dynamic_local.len(), 1);
        assert_eq!(bank.dynamic_compilations.0, DYNAMIC_PATTERN_CACHE_CAP + 1);
    }
}

/// Independent arguments and expected answers supplied by the member test.
pub(crate) enum ScalarCase<'a> {
    /// The predicate must accept and reject distinct subjects for one bound value.
    Predicate {
        /// Right-hand operand to bind once.
        right: &'a [u8],
        /// Matching subjects.
        accepted: &'a [&'a [u8]],
        /// Nonmatching subjects.
        rejected: &'a [&'a [u8]],
    },
    /// Exact bytes expected after writing over a reused buffer.
    Text {
        /// Actual operands in authored order.
        operands: &'a [&'a [u8]],
        /// Required output bytes.
        expected: &'a [u8],
    },
}

/// Check the public binder against the independent scalar vocabulary, including
/// text makers whose attempted use as predicates must still be observed.
fn check_scalar_registration(name: Function, case: &ScalarCase<'_>, module: &str) {
    let (member, mode) = match name {
        Function::Camel => ("camel", PredicateMode::Direct),
        Function::Concat => ("concat", PredicateMode::Direct),
        Function::EndsWith => ("ends_with", PredicateMode::Direct),
        Function::FloatTextGreaterOrEqual => ("float_text_gte", PredicateMode::TextOnly),
        Function::GlobAny => ("glob_any", PredicateMode::Patterns),
        Function::IntegerSuccessor => ("integer_successor", PredicateMode::Direct),
        Function::Kebab => ("kebab", PredicateMode::Direct),
        Function::Lower => ("lower", PredicateMode::Direct),
        Function::Matches => ("matches", PredicateMode::Pattern),
        Function::NaturalLess => ("natural_lt", PredicateMode::Direct),
        Function::NumericGreaterOrEqual => ("numeric_gte", PredicateMode::Direct),
        Function::Pascal => ("pascal", PredicateMode::Direct),
        Function::Snake => ("snake", PredicateMode::Direct),
        Function::StartsWith => ("starts_with", PredicateMode::Direct),
    };
    assert_eq!(
        module,
        format!("ryo_operators::compare::collections::functions::{member}::item")
    );
    assert_eq!(PredicateMode::from(name), mode);
    let kit = Recorder::default();
    let binder = crate::compare::factory::new(FunctionItems::all(), kit.clone());
    match case {
        ScalarCase::Predicate {
            right,
            accepted,
            rejected,
        } => {
            assert_eq!(FunctionKind::from(name), FunctionKind::Predicate);
            let bound = binder.bind(name, (*right).into()).expect("predicate binds");
            for &subject in *accepted {
                assert_eq!(service::holds(&bound, subject.into()), Holds);
            }
            for &subject in *rejected {
                assert_eq!(service::holds(&bound, subject.into()), Fails);
            }
        }
        ScalarCase::Text { .. } => {
            assert_eq!(FunctionKind::from(name), FunctionKind::MakeText);
            assert!(matches!(
                binder.bind(name, b"x".as_slice().into()),
                Err(OperatorFault::WrongTest)
            ));
        }
    }
    let snapshot = kit.snapshot().expect("balanced binding observation");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let point = format!("operators.compare.bind.{member}");
    assert_eq!(points[point.as_str()].calls, 1);
    if matches!(case, ScalarCase::Predicate { .. }) {
        let member_bind = format!("{module}::bind");
        assert_eq!(points[member_bind.as_str()].calls, 1);
        if name == Function::GlobAny {
            let alternatives = ["*.rs".to_owned().into(), "*.py".to_owned().into()];
            let list = binder
                .bind_globs(&alternatives)
                .expect("two glob alternatives");
            for (text, expected) in [("main.rs", Holds), ("main.py", Holds), ("main.c", Fails)] {
                assert_eq!(service::holds(&list, text.as_bytes().into()), expected);
            }
            let observed = kit.snapshot().expect("balanced list binding");
            let calls = &observed.threads[&std::thread::current().id()].points;
            assert_eq!(calls[point.as_str()].calls, 2);
            assert_eq!(calls[member_bind.as_str()].calls, 2);
        }
    }
}

/// Exercise the member directly and via the production scalar dispatch table.
pub(crate) fn check_function<T>(subject: &T, kit: &Recorder, name: Function, case: &ScalarCase<'_>)
where
    T: FunctionsItem,
{
    let functions = crate::compare::factory::new(FunctionItems::all(), kit.clone());
    let registered = functions.scalar_function(name).expect("valid registration");
    assert_eq!(registered, name);
    let (module, _) = std::any::type_name::<T>()
        .split('<')
        .next()
        .expect("member type")
        .rsplit_once("::")
        .expect("scalar owner");
    assert_eq!(T::NAME, name);
    check_scalar_registration(name, case, module);
    for direct in [true, false] {
        let apply = |input: FunctionInput<'_>| {
            if direct {
                subject.apply(input)
            } else {
                functions.apply(registered, input)
            }
        };
        let (method, calls) = match (case, FunctionKind::from(name)) {
            (
                ScalarCase::Predicate {
                    right,
                    accepted,
                    rejected,
                },
                FunctionKind::Predicate,
            ) => {
                let FunctionResult::Bound(comparison) =
                    apply(FunctionInput::Bind(PredicateInput::Single((*right).into())))
                        .expect("valid predicate")
                else {
                    panic!("expected comparison")
                };
                assert!(!accepted.is_empty() && !rejected.is_empty());
                for (inputs, expected) in [(accepted, Holds), (rejected, Fails)] {
                    for &input in *inputs {
                        assert_eq!(
                            service::holds(&comparison, input.into()),
                            expected,
                            "{name:?} on {input:?}"
                        );
                    }
                }
                if name == Function::Matches {
                    let error = apply(FunctionInput::Bind(PredicateInput::Single(
                        b"[".as_slice().into(),
                    )))
                    .expect_err("unterminated pattern");
                    assert!(matches!(
                        error,
                        OperatorFault::InvalidPattern(fault) if fault.pattern.as_ref() == "["
                    ));
                    ("bind", 2)
                } else {
                    ("bind", 1)
                }
            }
            (ScalarCase::Text { operands, expected }, FunctionKind::MakeText) => {
                let mut scratch = MadeText(b"previous value".to_vec());
                let input = operands.iter().copied().map(Into::into).collect::<Vec<_>>();
                assert!(matches!(
                    apply(FunctionInput::Write(&input, &mut scratch)),
                    Ok(FunctionResult::Written)
                ));
                assert_eq!(scratch.0, *expected);
                if name == Function::Concat {
                    assert!(matches!(
                        apply(FunctionInput::Write(&[], &mut scratch)),
                        Ok(FunctionResult::Written)
                    ));
                    assert_eq!(scratch.0, Vec::<u8>::new());
                } else {
                    assert!(matches!(
                        apply(FunctionInput::Write(&[], &mut scratch)),
                        Err(OperatorFault::WrongBinding)
                    ));
                }
                assert_eq!(
                    functions
                        .bind_literal(name, b"x".as_slice().into())
                        .expect_err("a writer is not a predicate"),
                    OperatorFault::WrongTest
                );
                ("write", 2)
            }
            _ => panic!("unexpected scalar capability for {name:?}"),
        };
        let snapshot = kit.snapshot().expect("balanced scalar calls");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let key = format!("{module}::{method}");
        assert_eq!(
            points[key.as_str()].calls,
            if direct { calls } else { 2 * calls }
        );
    }
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check_function::<T>), subject);
}
