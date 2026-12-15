//! Literal binding across original scalar domains.
use super::service::{CompareService, holds};
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::{CompareServicePort as _, Function, OperatorFault, PredicateOutcome};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
#[test]
fn text_maker_refused_as_a_test() {
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
    for (input, expected) in [
        ("ac/next", PredicateOutcome::Holds),
        ("é.txt", PredicateOutcome::Holds),
        ("none", PredicateOutcome::Fails),
    ] {
        assert_eq!(holds(&globs, input.as_bytes().into()), expected);
    }
}
#[test]
fn comparison_laws() {
    use PredicateOutcome::{Fails, Holds};
    let service = CompareService::new(crate::FunctionItems::all(), Off);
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
        assert_eq!(holds(&bound, left.as_bytes().into()), expected);
    }
}

#[test]
fn affixes_distinguish_invalid_utf8_bytes_and_match_only_at_the_requested_end() {
    let service = CompareService::new(crate::FunctionItems::all(), Off);
    for (function, matching, different_byte, wrong_end) in [
        (Function::StartsWith, b"\xffx!", b"\xfex!", b"!\xffx"),
        (Function::EndsWith, b"!\xffx", b"!\xfex", b"\xffx!"),
    ] {
        let bound = service
            .bind(function, b"\xffx".as_slice().into())
            .expect("raw byte pattern");
        assert_eq!(
            holds(&bound, matching.as_slice().into()),
            PredicateOutcome::Holds
        );
        assert_eq!(
            holds(&bound, different_byte.as_slice().into()),
            PredicateOutcome::Fails
        );
        assert_eq!(
            holds(&bound, wrong_end.as_slice().into()),
            PredicateOutcome::Fails
        );
    }
}

#[test]
fn successor_does_not_wrap_from_maximum_to_a_valid_minimum_operand() {
    let service = CompareService::new(crate::FunctionItems::all(), Off);
    let minimum = i128::MIN.to_string();
    let bound = service
        .bind(Function::IntegerSuccessor, minimum.as_bytes().into())
        .expect("representable right operand");
    assert_eq!(
        holds(&bound, i128::MAX.to_string().as_bytes().into()),
        PredicateOutcome::Fails
    );
}

/// Unbounded addition supplies an independent oracle at the signed carry boundary.
#[test]
fn integer_successor_case_table() {
    let service = CompareService::new(crate::FunctionItems::all(), Off);
    for left in [i128::MIN, 0, i128::MAX - 1, i128::MAX] {
        let one = num_bigint::BigInt::from(1_u8);
        let successor = (num_bigint::BigInt::from(left) + one).to_string();
        let bound = service
            .bind(Function::IntegerSuccessor, successor.as_bytes().into())
            .expect("bound right integer");
        let result = holds(&bound, left.to_string().as_bytes().into());
        assert_eq!(
            result,
            if left == i128::MAX {
                PredicateOutcome::Fails
            } else {
                PredicateOutcome::Holds
            }
        );
    }
}
/// The prepared regex is read twice from a single binding, as the original caller did.
#[test]
fn domain_patterns_service_test_succeeds() {
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
            PredicateOutcome::Holds,
        ),
        (
            "code_prefix_is_not_a_code",
            "noqa: E7220",
            PredicateOutcome::Fails,
        ),
    ] {
        assert_eq!(holds(&pattern, text.as_bytes().into()), expected);
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/patterns/service_test.rs",
            label,
            &expected,
            &holds(&pattern, text.as_bytes().into()),
        );
    }
}
#[test]
fn domain_patterns_service_test_refuses() {
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
struct CountingCompare {
    inner: CompareService<Off>,
    bind_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    glob_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::ScalarBindingsServicePort for CountingCompare {
    fn selected_functions(&self) -> &Self::Selection {
        crate::ScalarBindingsServicePort::selected_functions(&self.inner)
    }
}
impl crate::ScalarFamily for CountingCompare {
    type Selection = crate::FunctionItems;
}
impl crate::compare::interface::CompareServicePort for CountingCompare {
    fn bind(
        &self,
        function: Function,
        right: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> Result<super::types::BoundComparison, OperatorFault> {
        let _prev = self
            .bind_calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.bind(function, right)
    }

    fn bind_globs(
        &self,
        patterns: &[crate::compare::types::LiteralText],
    ) -> Result<super::types::BoundComparison, OperatorFault> {
        let _prev = self
            .glob_calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.bind_globs(patterns)
    }
}

#[test]
fn prepare_pattern_cache_deduplicates_regex_and_globs_across_nodes() {
    use crate::compare::types::{
        ExpressionColumn, FunctionCall, PlanConstant, PlanExpression, SourceAlias,
    };
    use crate::kernels::service::KernelsService;
    use crate::operands::types::{
        CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns,
    };
    use crate::operator_catalog::types::OperatorCall;
    use crate::operator_catalog::types::SelectArguments;
    use crate::prepare::interface::Prepare as _;
    use crate::prepare::service::{input, logical_program, node};
    use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
    use ryo_symbols::lookup::types::FrozenDictionary;
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let bind_calls = Arc::new(AtomicUsize::new(0));
    let glob_calls = Arc::new(AtomicUsize::new(0));
    let counting = CountingCompare {
        inner: CompareService::new(crate::FunctionItems::all(), Off),
        bind_calls: Arc::clone(&bind_calls),
        glob_calls: Arc::clone(&glob_calls),
    };
    let prepare = crate::prepare::service::PrepareService::new(
        KernelsService::new(
            &crate::OperatorCatalogService::new(crate::OperatorItems::all(), Off),
            counting,
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut logical = logical_program();
    let rel = PlanInput::Relation(0.into());
    let inputs = [rel];
    input(&mut logical, rel, shape);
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
        let _regex_id = node(
            &mut logical,
            LogicalNode {
                call: &regex_call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
        let _glob_id = node(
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
    use crate::compare::concepts::binding::interface::BindingServicePort as _;
    use crate::compare::concepts::binding::schema::SelectBinder;
    use crate::compare::types::{
        ExpressionColumn, ExpressionPair, FunctionCall, PlanConstant, PlanExpression, PlanNumber,
        Scalar, SourceAlias, WholeNumber,
    };
    use crate::operands::types::{
        CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns,
    };
    use crate::operator_catalog::types::SelectArguments;
    use ryo_symbols::lookup::types::FrozenDictionary;
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };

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
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kit = instrumentation::recording::Recorder::default();
    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let resolver = crate::compare::concepts::binding::factory::new(&kit, &kernels);
    let mut binder = SelectBinder::from(&args);
    let mut compiled = None;
    let bound = loop {
        match resolver
            .bind_select_step(&mut binder, compiled.take(), &[&shape], &mut symbols)
            .expect("bind")
        {
            crate::compare::concepts::binding::schema::SelectBindStep::Done(done) => break done,
            crate::compare::concepts::binding::schema::SelectBindStep::NeedGlobs(patterns) => {
                compiled = Some(compare.bind_globs(&patterns));
            }
            crate::compare::concepts::binding::schema::SelectBindStep::NeedLiteral(
                func,
                pattern,
            ) => {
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
    dict: ryo_symbols::intern::types::Dictionary,
    path: Vec<u8>,
}

impl<Words: ryo_symbols::intern::interface::InternServicePort>
    super::concepts::scalar_words::interface::ScalarWordsServicePort for DynamicTestWords<Words>
{
    fn intern_word(
        &mut self,
        text: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> ryo_symbols::lookup::types::TextId {
        self.dictionaries.intern(&mut self.dict, text)
    }
    fn symbols(&mut self) -> &mut ryo_symbols::intern::types::Dictionary {
        &mut self.dict
    }
    fn path(
        &self,
        _file: ryo_table::table::types::CellWord,
    ) -> ryo_symbols::lookup::types::TextBytes<'_> {
        self.path.as_slice().into()
    }
}

#[test]
fn dynamic_glob_cache_reuses_base_and_resets_local_and_file_verdicts() {
    use super::schema::ScalarCell;
    use super::service::{clear_local, verdict};
    use super::types::{AnswerBank, PredicateOutcome};

    use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};
    use ryo_table::table::types::{CellKind, CellWord};

    let fixture_words = ryo_symbols::factory::new(Off);
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
        assert_eq!(verdict(hit), PredicateOutcome::Holds);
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
        assert_eq!(verdict(ok), PredicateOutcome::Holds);
    }
    assert_eq!(bank.dynamic_compilations.0, 2_usize);

    words.dictionaries.clear(&mut words.dict);
    clear_local(&mut bank);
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
    assert_eq!(verdict(miss_file), PredicateOutcome::Fails);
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
    assert_eq!(verdict(miss_local), PredicateOutcome::Fails);
    assert_eq!(bank.dynamic_compilations.0, 3_usize);
}

#[test]
fn dynamic_regex_cache_reuses_valid_and_does_not_cache_invalid() {
    use super::schema::ScalarCell;
    use super::service::verdict;
    use super::types::{AnswerBank, PredicateOutcome};

    use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};
    use ryo_table::table::types::CellKind;

    let fixture_words = ryo_symbols::factory::new(Off);
    let compare = CompareService::new(crate::FunctionItems::all(), Off);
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
        assert_eq!(verdict(matched_re), PredicateOutcome::Holds);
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

mod comparators;
mod matching;
mod numbers;

#[test]
fn binding_reports_the_compiler_call_to_the_root_recorder() {
    let kit = instrumentation::recording::Recorder::default();
    let service = CompareService::new(crate::FunctionItems::all(), kit.clone());
    let compiled = service
        .bind(Function::Matches, b"^go$".as_slice().into())
        .expect("valid regex");
    assert_eq!(
        holds(&compiled, b"go".as_slice().into()),
        PredicateOutcome::Holds
    );
    assert_eq!(
        holds(&compiled, b"gone".as_slice().into()),
        PredicateOutcome::Fails
    );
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
struct DynamicSelection(crate::FunctionItems);

impl crate::ScalarSelectionServicePort for DynamicSelection {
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
    use super::schema::ScalarCell;
    use super::service::verdict;
    use super::types::AnswerBank;
    use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};
    use ryo_table::table::types::CellKind;

    let compare = CompareService::new(DynamicSelection(crate::FunctionItems::all()), Off);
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
        for (function, expected) in [
            (Function::StartsWith, PredicateOutcome::Holds),
            (Function::GlobAny, PredicateOutcome::Fails),
        ] {
            let cell = compare
                .evaluate_dynamic_pattern(function, subject, pattern, &mut bank, &mut words)
                .expect("both expressions bind");
            assert_eq!(verdict(cell), expected);
        }
    }
    assert_eq!(bank.dynamic_local.len(), 2);
}

/// Observe list selection independently of the installed recorder.
struct ProbeGlobList<'a>(&'a std::cell::Cell<usize>);
impl crate::ScalarSelectionServicePort for ProbeGlobList<'_> {
    fn select(&self, function: Function) -> Function {
        assert_eq!(function, Function::GlobAny);
        self.0.set(self.0.get() + 1);
        function
    }
}

#[test]
fn glob_list_enters_the_selected_member_once_and_scalar_binders_reject_lists() {
    use super::collections::functions::interface::{FunctionInput, PredicateInput};
    let calls = std::cell::Cell::new(0);
    let kit = instrumentation::recording::Recorder::default();
    let compare = CompareService::new(ProbeGlobList(&calls), kit.clone());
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
    for (text, expected) in [
        ("lib.rs", PredicateOutcome::Holds),
        ("lib.py", PredicateOutcome::Holds),
        ("lib.c", PredicateOutcome::Fails),
    ] {
        assert_eq!(holds(&bound, text.as_bytes().into()), expected);
    }

    let functions = super::service::ScalarFunctions::new(crate::FunctionItems::all(), Off);
    assert!(matches!(
        functions.apply(
            Function::StartsWith,
            FunctionInput::Bind(PredicateInput::Alternatives(&patterns))
        ),
        Err(OperatorFault::WrongBinding)
    ));
}

#[test]
fn evaluation_uses_the_borrowed_worker_dictionary_and_file_path() {
    use ryo_symbols::lookup::types::FrozenDictionary;
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let symbol = dictionaries.intern(&mut dictionary, b"src/".as_slice().into());
    let mut words = DynamicTestWords {
        dictionaries,
        dict: dictionary,
        path: b"src/lib.rs".to_vec(),
    };
    let compiled = CompareService::new(crate::FunctionItems::all(), Off)
        .bind(Function::StartsWith, b"src/".as_slice().into())
        .expect("valid prefix");
    check(&mut words, &compiled, symbol);
}

fn check(
    service: &mut impl super::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort,
    predicate: &super::types::BoundComparison,
    symbol: ryo_symbols::lookup::types::TextId,
) {
    use super::schema::{DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, ScalarCell};
    use super::types::{
        AnswerBank, AnswerScope, Comparator, DynamicPatternKey, Membership, Scalar,
    };
    use ryo_table::table::types::CellKind;
    use std::cmp::Ordering;
    let file = ScalarCell(CellKind::File, 1_u64.into());
    let pattern = ScalarCell(CellKind::Symbol, u64::from(u32::from(symbol)).into());
    let low = ScalarCell(CellKind::Number, 1_u64.into());
    let high = ScalarCell(CellKind::Number, 7_u64.into());
    let yes = ScalarCell(CellKind::Flag, 1_u64.into());
    let no = ScalarCell(CellKind::Flag, 0_u64.into());
    assert_eq!(service.spelling(file).0.as_ref(), b"src/lib.rs");
    assert_eq!(service.spelling(pattern).0.as_ref(), b"src/");
    assert_eq!(service.matched(file, predicate), PredicateOutcome::Holds);
    assert_eq!(service.matched(low, predicate), PredicateOutcome::Fails);
    assert_eq!(
        service.test_scalar(predicate, file, AnswerScope::Shared, None),
        yes
    );
    assert_eq!(
        service.test_scalar(predicate, low, AnswerScope::Shared, None),
        no
    );
    assert_eq!(service.compare(low, high), Some(Ordering::Less));
    assert_eq!(service.compare(high, low), Some(Ordering::Greater));
    let one = Scalar::Value(low.0, low.1);
    let seven = Scalar::Value(high.0, high.1);
    assert_eq!(
        service.compare_cells(Comparator::Less, &one, &seven, low, high),
        yes
    );
    assert_eq!(
        service.compare_cells(Comparator::Less, &seven, &one, high, low),
        no
    );
    let set = [1_u64]
        .into_iter()
        .map(crate::compare::types::LiteralWord)
        .collect::<crate::compare::types::SymbolSet>();
    assert_eq!(
        service.evaluate_member_set(low, CellKind::Number, &set, Membership::Inside),
        yes
    );
    assert_eq!(
        service.evaluate_member_set(high, CellKind::Number, &set, Membership::Inside),
        no
    );
    let mut bank = AnswerBank::default();
    let key = DynamicPatternKey {
        function: Function::GlobAny,
        symbol,
    };
    let scope = DynamicPatternScope::Local;
    assert_eq!(
        service.lookup_dynamic_pattern_slot(Function::GlobAny, low, &mut bank),
        None
    );
    assert_eq!(
        service.lookup_dynamic_pattern_slot(Function::GlobAny, pattern, &mut bank),
        Some(DynamicPatternSlot {
            key,
            scope,
            state: DynamicPatternState::Missing
        })
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut bank, key, scope, file),
        None
    );
    let compiled = CompareService::new(crate::FunctionItems::all(), Off)
        .bind(Function::GlobAny, b"src/".as_slice().into())
        .expect("valid literal glob");
    super::service::store_dynamic_pattern(&mut bank, key, scope, compiled);
    assert_eq!(
        service.lookup_dynamic_pattern_slot(Function::GlobAny, pattern, &mut bank),
        Some(DynamicPatternSlot {
            key,
            scope,
            state: DynamicPatternState::Cached
        })
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut bank, key, scope, file),
        Some(no)
    );
    assert_eq!(
        service.eval_cached_dynamic_pattern(&mut bank, key, scope, pattern),
        Some(yes)
    );
}

#[test]
fn sparse_membership_deduplicates_literals_and_excludes_missing_cells() {
    use super::service::{MembershipHit, symbol_set_contains};
    let set = [64, 1000, 0, 63, 64, u64::MAX]
        .into_iter()
        .map(crate::compare::types::LiteralWord)
        .collect::<crate::compare::types::SymbolSet>();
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
