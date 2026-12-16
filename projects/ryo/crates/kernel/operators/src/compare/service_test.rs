//! Literal binding across original scalar domains.
use self::comparators::fixtures::PureComparison;
use super::collections::functions::interface::{FunctionInput, FunctionResult, PredicateInput};
use super::concepts::expression_binding::interface::ExpressionBindingServicePort;
use super::concepts::glob_compiler::interface::GlobCompilerServicePort;
use super::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use super::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::evaluation_binding::interface::{
    EvaluationBindingServicePort, EvaluatorConstructorServicePort,
};
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::kernels::types::SelectionPolicies;

use super::constants::{DYNAMIC_PATTERN_CACHE_CAP, SOFT_CAP_DYNAMIC_LOCAL};
use super::schema::MembershipHit;
use super::schema::ScalarCell;
use super::types::{BoundPredicate, MadeText};
use crate::compare::concepts::binding::interface::BindingServicePort as _;
use crate::compare::concepts::binding::schema::{SelectBindStep, SelectBinder};
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::{AnswerBank, BoundComparison, PredicateOutcome};
use crate::compare::types::{
    ExpressionColumn, ExpressionPair, FunctionCall, LiteralText, LiteralWord, PlanConstant,
    PlanExpression, PlanNumber, Scalar, SourceAlias, SymbolSet, WholeNumber,
};
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::run::types::FileBuffers;
use crate::scalar_match::interface::ScalarMatchServicePort as _;
use crate::test_tables::Store;
use crate::test_worker::Context;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort,
    compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
    compare::types::Function, compare::types::FunctionItems,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorItems,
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
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Read the actual compiled program kind independently of the authored function.
impl From<&BoundComparison> for Function {
    fn from(comparison: &BoundComparison) -> Self {
        match comparison.as_ref() {
            BoundPredicate::Prefix(_) => Self::StartsWith,
            BoundPredicate::Suffix(_) => Self::EndsWith,
            BoundPredicate::Regex(_) => Self::Matches,
            BoundPredicate::Globs(_) => Self::GlobAny,
            BoundPredicate::Natural(_) => Self::NaturalLess,
            BoundPredicate::Numeric(_) => Self::NumericGreaterOrEqual,
            BoundPredicate::Finite(_) => Self::FloatTextGreaterOrEqual,
            BoundPredicate::Successor(_) => Self::IntegerSuccessor,
        }
    }
}

/// A completed operation count on the worker thread.
#[derive(Debug)]
pub(crate) struct Calls(pub(crate) &'static str, pub(crate) u64);

impl PartialEq<Calls> for Recorder {
    fn eq(&self, other: &Calls) -> bool {
        let snapshot = self.snapshot().expect("all operation scopes closed");
        snapshot
            .threads
            .get(&std::thread::current().id())
            .and_then(|thread| thread.points.get(other.0))
            .map_or(0, |point| point.calls)
            == other.1
    }
}

/// Replace a single predicate, leaving all other scalar calls unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Remap(pub(crate) Function, pub(crate) Function);

impl ScalarSelectionServicePort for Remap {
    fn select(&self, function: Function) -> Function {
        if function == self.0 { self.1 } else { function }
    }
}

/// Change only the implementation chosen for list predicates.
#[derive(Clone, Debug, PartialEq, Eq)]
struct GlobChoice<'a>(&'a Cell<Function>);

impl ScalarSelectionServicePort for GlobChoice<'_> {
    fn select(&self, function: Function) -> Function {
        if function == Function::GlobAny {
            self.0.get()
        } else {
            FunctionItems.select(function)
        }
    }
}

#[test]
fn comparison_checks_the_selected_predicate_and_writer_contracts() {
    let choice = Cell::new(Function::GlobAny);
    let kit = Recorder::default();
    check(
        &super::factory::new(
            crate::builder::evaluation(GlobChoice(&choice), &kit),
            kit.clone(),
        ),
        &choice,
    );
}

fn check<'a>(
    service: &(
         impl CompareServicePort
         + ScalarDispatchServicePort
         + GlobCompilerServicePort
         + ExpressionBindingServicePort
         + EvaluationBindingServicePort
         + MatchBindingServicePort
         + ScalarBindingsServicePort<Selection = GlobChoice<'a>>
         + ObservationServicePort<Kit = Recorder>
     ),
    choice: &Cell<Function>,
) {
    assert_eq!(
        service.selected_functions(),
        &GlobChoice(&Cell::new(Function::GlobAny))
    );
    let inputs = [b"alpha".as_slice().into(), b"a*".as_slice().into()];
    let bound = service
        .bind(Function::GlobAny, inputs[1])
        .expect("the same glob is valid as a predicate");
    assert_eq!(service.holds(&bound, inputs[0]), Holds);
    assert_eq!(service.holds(&bound, b"beta".as_slice().into()), Fails);
    assert_eq!(
        service
            .bind(Function::StartsWith, inputs[0])
            .map(|value| Function::from(&value)),
        Ok(Function::StartsWith)
    );
    assert_eq!(
        service
            .bind(Function::Concat, inputs[1])
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );
    let patterns = ["a*".to_owned().into(), "b*".to_owned().into()];
    assert_eq!(
        service
            .bind_globs(&patterns)
            .map(|value| Function::from(&value)),
        Ok(Function::GlobAny)
    );
    let list = service.bind_globs(&patterns).expect("two alternatives");
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.compare.bind.glob_any", 3)
    );
    assert_eq!(service.holds(&list, b"beta".as_slice().into()), Holds);
    assert_eq!(service.holds(&list, b"delta".as_slice().into()), Fails);
    check_dispatch(service, inputs, &patterns, &list);
    let dictionaries = ryo_symbols::factory::new(Off);
    let dictionary = dictionaries.layer(&FrozenDictionary::default());
    let mut words = Context {
        dictionaries,
        dictionary,
        rendered: BTreeMap::new(),
        bytes: vec![],
    };
    let matcher = service.matcher();
    let prefix = service
        .bind(Function::StartsWith, b"django/".as_slice().into())
        .unwrap();
    let file_id = 1_u64.into();
    assert_eq!(
        matcher(&mut words).matched(CellKind::File, file_id, &prefix),
        Holds
    );
    assert_eq!(
        service.matcher()(&mut words).matched(CellKind::Number, file_id, &prefix),
        Fails
    );
    let number = Scalar::Value(CellKind::Number, 42.into());
    assert_eq!(
        service.evaluation()(&mut words).evaluate_file(&number, file_id),
        Ok(ScalarCell(CellKind::Number, 42.into()))
    );
    let invalid = Scalar::Call(Function::StartsWith, vec![]);
    assert_eq!(
        service.evaluation()(&mut words).evaluate_file(&invalid, file_id),
        Err(OperatorFault::WrongBinding)
    );

    choice.set(Function::StartsWith);
    assert_eq!(
        service.selected_functions(),
        &GlobChoice(&Cell::new(Function::StartsWith))
    );
    assert_eq!(
        service.selected_functions().select(Function::GlobAny),
        Function::StartsWith
    );
    assert_eq!(
        service.scalar_function(Function::GlobAny),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service
            .bind_globs(&patterns)
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.compare.bind.glob_any", 3)
    );
    // A new selection cannot change an already compiled program.
    assert_eq!(service.holds(&list, b"beta".as_slice().into()), Holds);
}

fn check_dispatch(
    service: &(impl ScalarDispatchServicePort + GlobCompilerServicePort + ExpressionBindingServicePort),
    inputs: [TextBytes<'_>; 2],
    patterns: &[LiteralText],
    list: &BoundComparison,
) {
    assert_eq!(
        service.write(Function::GlobAny, &inputs),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service.write(Function::Concat, &inputs),
        Ok(MadeText(b"alphaa*".to_vec()))
    );
    let compiler = service.glob_compiler();
    let prepared = compiler.compile_globs([GlobText("a*")]);
    assert_eq!(PredicateOutcome::from((&prepared, inputs[0])), Holds);
    assert_eq!(
        PredicateOutcome::from((&prepared, b"beta".as_slice().into())),
        Fails
    );
    assert_eq!(
        service.scalar_function(Function::GlobAny),
        Ok(Function::GlobAny)
    );
    assert_eq!(
        service.scalar_function(Function::Concat),
        Ok(Function::Concat)
    );
    let alternatives = PredicateInput::Alternatives(patterns);
    assert_eq!(
        service
            .prepare_predicate(Function::GlobAny, alternatives)
            .map(|value| Function::from(&value)),
        Ok(Function::GlobAny)
    );
    assert_eq!(
        service
            .prepare_predicate(Function::StartsWith, PredicateInput::Alternatives(patterns))
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service
            .bind_literal(Function::EndsWith, inputs[0])
            .map(|value| Function::from(&value)),
        Ok(Function::EndsWith)
    );
    assert_eq!(
        service
            .bind_literal(Function::Concat, inputs[0])
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );
    assert_eq!(
        service
            .bind_expression(Function::Matches, inputs[0])
            .map(|value| Function::from(&value)),
        Ok(Function::Matches)
    );
    assert_eq!(
        service
            .bind_expression(Function::Concat, inputs[0])
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongTest)
    );
    assert_eq!(
        service.evaluate_bound(list, b"beta".as_slice().into()),
        Holds
    );
    assert_eq!(
        service.evaluate_bound(list, b"delta".as_slice().into()),
        Fails
    );
}

#[test]
fn rejected_calls_preserve_the_output_buffer_for_the_next_writer() {
    let service = super::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let inputs = [b"alpha".as_slice().into(), b"a*".as_slice().into()];
    let mut output = MadeText(b"stale".to_vec());
    assert!(matches!(
        service.apply(Function::Concat, FunctionInput::Write(&inputs, &mut output)),
        Ok(FunctionResult::Written)
    ));
    assert_eq!(output.0, b"alphaa*");
    assert!(matches!(
        service.apply(
            Function::GlobAny,
            FunctionInput::Write(&inputs, &mut output)
        ),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(output.0, b"alphaa*");
    assert!(matches!(
        service.apply(Function::Lower, FunctionInput::Write(&inputs, &mut output)),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(output.0, b"alphaa*");
    let valid = [b"NEW".as_slice().into()];
    assert!(matches!(
        service.apply(Function::Lower, FunctionInput::Write(&valid, &mut output)),
        Ok(FunctionResult::Written)
    ));
    assert_eq!(output.0, b"new");
}

#[test]
fn a_single_pattern_selection_cannot_bind_a_glob_list() {
    let choice = Cell::new(Function::StartsWith);
    let kit = Recorder::default();
    let service = super::factory::new(
        crate::builder::evaluation(GlobChoice(&choice), &kit),
        kit.clone(),
    );
    let patterns = ["a*".to_owned().into(), "b*".to_owned().into()];
    assert_eq!(
        service.scalar_function(Function::GlobAny),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(
        service
            .bind_globs(&patterns)
            .map(|value| Function::from(&value)),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(kit, Calls("operators.compare.bind.glob_any", 0));
}

#[test]
fn text_maker_refused_as_a_test() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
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
        assert_eq!(compare.holds(&globs, input.as_bytes().into()), expected);
    }
}
#[test]
fn comparison_laws() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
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
        assert_eq!(service.holds(&bound, left.as_bytes().into()), expected);
    }
}

#[test]
fn affixes_distinguish_invalid_utf8_bytes_and_match_only_at_the_requested_end() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for (function, matching, different_byte, wrong_end) in [
        (Function::StartsWith, b"\xffx!", b"\xfex!", b"!\xffx"),
        (Function::EndsWith, b"!\xffx", b"!\xfex", b"\xffx!"),
    ] {
        let bound = service
            .bind(function, b"\xffx".as_slice().into())
            .expect("raw byte pattern");
        assert_eq!(service.holds(&bound, matching.as_slice().into()), Holds);
        assert_eq!(
            service.holds(&bound, different_byte.as_slice().into()),
            Fails
        );
        assert_eq!(service.holds(&bound, wrong_end.as_slice().into()), Fails);
    }
}

#[test]
fn successor_does_not_wrap_from_maximum_to_a_valid_minimum_operand() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let minimum = i128::MIN.to_string();
    let bound = service
        .bind(Function::IntegerSuccessor, minimum.as_bytes().into())
        .expect("representable right operand");
    assert_eq!(
        service.holds(&bound, i128::MAX.to_string().as_bytes().into()),
        Fails
    );
}

/// Unbounded addition supplies an independent oracle at the signed carry boundary.
#[test]
fn integer_successor_case_table() {
    let service =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    for left in [i128::MIN, 0, i128::MAX - 1, i128::MAX] {
        let one = BigInt::from(1_u8);
        let successor = (BigInt::from(left) + one).to_string();
        let bound = service
            .bind(Function::IntegerSuccessor, successor.as_bytes().into())
            .expect("bound right integer");
        let result = service.holds(&bound, left.to_string().as_bytes().into());
        assert_eq!(result, if left == i128::MAX { Fails } else { Holds });
    }
}
/// The prepared regex is read twice from a single binding, as the original caller did.
#[test]
fn domain_patterns_service_test_succeeds() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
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
        assert_eq!(compare.holds(&pattern, text.as_bytes().into()), expected);
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/patterns/service_test.rs",
            label,
            &expected,
            &compare.holds(&pattern, text.as_bytes().into()),
        );
    }
}
#[test]
fn domain_patterns_service_test_refuses() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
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
    type Selection = FunctionItems;
    fn selected_functions(&self) -> &Self::Selection {
        ScalarBindingsServicePort::selected_functions(&self.inner)
    }
}
impl<C: EvaluationBindingServicePort> EvaluationBindingServicePort for CountingCompare<C> {
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        self.inner.evaluation()
    }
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
    fn holds(&self, comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome {
        self.inner.holds(comparison, text)
    }
}

#[test]
fn prepare_pattern_cache_deduplicates_regex_and_globs_across_nodes() {
    let bind_calls = Arc::new(AtomicUsize::new(0));
    let glob_calls = Arc::new(AtomicUsize::new(0));
    let counting = CountingCompare {
        inner: crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
        bind_calls: Arc::clone(&bind_calls),
        glob_calls: Arc::clone(&glob_calls),
    };
    let kernel_words = ryo_symbols::factory::new(Off);
    let prepare = crate::builder::planner(
        crate::kernels::factory::new::<Store, _, _, _, _, _, _, _, _, _, _>(
            &crate::operator_catalog::factory::new(OperatorItems, Off),
            counting,
            crate::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: crate::kernels::concepts::select::factory::new(Off),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
            crate::builder::execution(Off, kernel_words),
        ),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(ryo_symbols::factory::new(Off), Off),
        Off,
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let rel = PlanInput::Relation(0.into());
    let inputs = [rel];
    builder.input(&mut logical, rel, shape);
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
        let _regex_id = builder.node(
            &mut logical,
            LogicalNode {
                call: &regex_call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
        let _glob_id = builder.node(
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
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kit = Recorder::default();
    let resolver = crate::compare::concepts::binding::factory::new(
        kit.clone(),
        ryo_symbols::factory::new(Off),
    );
    let mut binder = SelectBinder::from(&args);
    let mut compiled = None;
    let bound = loop {
        match resolver
            .bind_select_step(&mut binder, compiled.take().into(), &[&shape], &mut symbols)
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
    let compare = PureComparison(crate::compare::factory::new(
        crate::builder::evaluation(FunctionItems, &Off),
        Off,
    ));
    let mut base_builder = fixture_words.layer(&FrozenDictionary::default());
    let base_glob = fixture_words.intern(&mut base_builder, b"crates/**/*.rs".as_slice().into());
    let frozen = fixture_words.freeze(base_builder);

    let mut words = DynamicTestWords {
        dictionaries: ryo_symbols::factory::new(Off),
        dict: fixture_words.layer(&frozen),
        path: b"crates/kernel/lib.rs".to_vec(),
    };
    let mut frame = FileBuffers::from(Store::<false>::default());
    let base_glob_cell = ScalarCell(CellKind::Symbol, u64::from(u32::from(base_glob)).into());
    let file_zero = ScalarCell(CellKind::File, CellWord::from(0_u64));

    for _ in 0_usize..5_usize {
        let hit = compare
            .evaluate_dynamic_pattern(
                Function::GlobAny,
                file_zero,
                base_glob_cell,
                &mut frame.scratch.answers,
                &mut words,
            )
            .expect("glob matches");
        assert_eq!(PredicateOutcome::from(hit), Holds);
    }
    assert_eq!(frame.scratch.answers.dynamic_compilations.0, 1_usize);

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
                &mut frame.scratch.answers,
                &mut words,
            )
            .expect("local glob a");
        assert_eq!(PredicateOutcome::from(ok), Holds);
    }
    assert_eq!(frame.scratch.answers.dynamic_compilations.0, 2_usize);

    assert_eq!(frame.scratch.answers.dynamic_local.len(), 1);
    words.dictionaries.clear(&mut words.dict);
    frame.ended();
    assert!(frame.scratch.answers.dynamic_local.is_empty());
    assert_eq!(frame.scratch.answers.dynamic_base.len(), 1);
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
            &mut frame.scratch.answers,
            &mut words,
        )
        .expect("base glob refreshed file");
    assert_eq!(PredicateOutcome::from(miss_file), Fails);
    assert_eq!(frame.scratch.answers.dynamic_compilations.0, 2_usize);

    let miss_local = compare
        .evaluate_dynamic_pattern(
            Function::GlobAny,
            rs_cell_2,
            local_cell_b,
            &mut frame.scratch.answers,
            &mut words,
        )
        .expect("local glob b");
    assert_eq!(PredicateOutcome::from(miss_local), Fails);
    assert_eq!(frame.scratch.answers.dynamic_compilations.0, 3_usize);
}

#[test]
fn dynamic_regex_cache_reuses_valid_and_does_not_cache_invalid() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let compare = PureComparison(crate::compare::factory::new(
        crate::builder::evaluation(FunctionItems, &Off),
        Off,
    ));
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
        assert_eq!(PredicateOutcome::from(matched_re), Holds);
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
pub(crate) mod registration;

#[test]
fn remapped_regex_and_glob_do_not_share_dynamic_pattern_answers() {
    let compare = PureComparison(crate::compare::factory::new(
        crate::builder::evaluation(Remap(Function::StartsWith, Function::Matches), &Off),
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
            assert_eq!(PredicateOutcome::from(cell), expected);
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
    let compare = crate::compare::factory::new(
        crate::builder::evaluation(ProbeGlobList(&calls), &kit),
        kit.clone(),
    );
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
        assert_eq!(compare.holds(&bound, text.as_bytes().into()), expected);
    }

    let functions =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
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
            assert_eq!(MembershipHit::from((&set, value.into())), expected);
        }
    }

    assert_eq!(set.words.len(), 4);
    assert_eq!(set.blocks.len(), 3);
}

#[test]
fn a_changed_dictionary_cannot_leave_an_oversized_empty_pattern_cache_after_file_end() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut words = DynamicTestWords {
        dict: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries,
        path: b"target/file".to_vec(),
    };
    let compare = PureComparison(crate::compare::factory::new(
        crate::builder::evaluation(FunctionItems, &Off),
        Off,
    ));
    let mut frame = FileBuffers::from(Store::<false>::default());
    let bank = &mut frame.scratch.answers;
    let file = ScalarCell(CellKind::File, 0_u64.into());
    for i in 0..256_usize {
        let id = words.intern_word(format!("other/{i}").as_bytes().into());
        let local = ScalarCell(CellKind::Symbol, u64::from(u32::from(id)).into());
        let found = compare
            .evaluate_dynamic_pattern(Function::StartsWith, file, local, bank, &mut words)
            .expect("local prefix");
        assert_eq!(PredicateOutcome::from(found), Fails);
    }
    let peak = bank.dynamic_local.capacity();
    assert_eq!(bank.dynamic_local.len(), 256);
    assert!(peak > SOFT_CAP_DYNAMIC_LOCAL);
    let mut base = words.dictionaries.layer(&FrozenDictionary::default());
    let id = words
        .dictionaries
        .intern(&mut base, b"target/".as_slice().into());
    words.dict = words.dictionaries.layer(&words.dictionaries.freeze(base));
    let shared = ScalarCell(CellKind::Symbol, u64::from(u32::from(id)).into());
    let found = compare
        .evaluate_dynamic_pattern(Function::StartsWith, file, shared, bank, &mut words)
        .expect("new base prefix");
    assert_eq!(PredicateOutcome::from(found), Holds);
    assert!(bank.dynamic_local.is_empty());
    frame.ended();
    let retained = frame.scratch.answers.dynamic_local.capacity();
    assert!(retained >= SOFT_CAP_DYNAMIC_LOCAL);
    assert!(
        retained < peak,
        "empty cache retained {retained} of {peak} slots"
    );
    assert_eq!(frame.scratch.answers.dynamic_base.len(), 1);
}

#[test]
fn a_full_local_pattern_cache_retains_the_new_key_without_rebinding() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let mut words = DynamicTestWords {
        dict: dictionaries.layer(&FrozenDictionary::default()),
        dictionaries,
        path: b"target/file".to_vec(),
    };
    let compare = PureComparison(crate::compare::factory::new(
        crate::builder::evaluation(FunctionItems, &Off),
        Off,
    ));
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
        assert_eq!(PredicateOutcome::from(found), Fails);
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
        assert_eq!(PredicateOutcome::from(found), Holds);
        assert_eq!(bank.dynamic_local.len(), 1);
        assert_eq!(bank.dynamic_compilations.0, DYNAMIC_PATTERN_CACHE_CAP + 1);
    }
}
