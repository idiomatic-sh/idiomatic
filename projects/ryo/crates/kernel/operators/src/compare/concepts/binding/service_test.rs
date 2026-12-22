//! Verify scalar expression binding resolves columns, literals, and patterns.
use self::literals::fixtures::CompilerRequest;
use super::interface::BindingServicePort;
use super::types::FoldedPredicate;
use crate::compare::collections::functions::interface::FunctionKind;
use crate::compare::concepts::binding::schema::{
    BoundColumns, LiteralPatterns, SelectBindStep, SelectBinder,
};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::concepts::scalar_literals::interface::ScalarLiteralsServicePort as _;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort as _;
use crate::compare::concepts::scalar_vm::service_test::CellWorker;
use crate::compare::schema::ScalarCell;
use crate::compare::types::BuiltScalar;
use crate::compare::types::{AnswerScope, BoundComparison, BoundPredicate, PlanNumber};
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, Function, FunctionCall, Membership,
    MembershipList, PlanConstant, PlanExpression, PredicateOutcome, RowComparison, Scalar,
    SourceAlias,
};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort as _;
use crate::operator_catalog::errors::InvalidPatternFault;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::Calls;
use crate::test_worker::Context;
use crate::{
    operands::types::CountMark, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectedColumns, operator_catalog::types::SelectArguments,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::collections::BTreeMap;
use std::sync::Arc;

mod literals;

#[test]
fn binds_columns_literals_and_patterns() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("name").into(),
        kind: CellKind::Symbol,
    }]);
    let shapes = [&shape];
    let aliases = [SourceAlias::Unwritten];
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let mut admission = None;
    let expr = PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: String::from("name").into(),
            }),
            PlanExpression::Literal(PlanConstant::Text(String::from("^a+$").into())),
        ],
    });
    let bound = PureBinder::new(
        crate::kernel_fixture::symbols(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
    )
    .bind_pure(&expr, &shapes, aliases.iter(), &mut symbols, &mut admission)
    .expect("valid pattern binds");
    assert!(matches!(bound, Scalar::Test(..)));
    assert!(admission.is_none());

    let bad = PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: String::from("name").into(),
            }),
            PlanExpression::Literal(PlanConstant::Text(String::from("[unclosed").into())),
        ],
    });
    let deferred = PureBinder::new(
        crate::kernel_fixture::symbols(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
    )
    .bind_pure(&bad, &shapes, aliases.iter(), &mut symbols, &mut admission)
    .expect("invalid regex is deferred to reached rows");
    assert!(matches!(deferred, Scalar::RejectedPattern(..)));
    assert!(matches!(
        admission.as_deref(),
        Some(OperatorFault::InvalidPattern(_))
    ));
}

#[test]
fn folds_28_leaf_or_into_one_member_set_and_candidate() {
    let functions = crate::scalar_selection::factory::new(Off);
    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("id").into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: String::from("kind").into(),
            kind: CellKind::Symbol,
        },
    ]);
    let shapes = [&shape];
    let aliases = [SourceAlias::Unwritten];
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let mut admission = None;

    let leaf = |idx: usize| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: String::from("kind").into(),
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                format!("kind_{idx}").into(),
            ))),
        })
    };
    let mut expr = leaf(0);
    for idx in 1..28 {
        expr = PlanExpression::Or(ExpressionPair {
            left: Box::new(expr),
            right: Box::new(leaf(idx)),
        });
    }

    let bound = PureBinder::new(
        crate::kernel_fixture::symbols(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
    )
    .bind_pure(&expr, &shapes, aliases.iter(), &mut symbols, &mut admission)
    .expect("28-leaf Or binds");
    assert!(admission.is_none());
    let Scalar::MemberSet(left, CellKind::Symbol, set, Membership::Inside) = &bound else {
        panic!("expected folded Scalar::MemberSet, got {bound:?}");
    };
    assert!(matches!(
        left.as_ref(),
        Scalar::Column(src, col, CellKind::Symbol)
            if usize::from(*src) == 0 && u32::from(*col) == 1
    ));
    assert_eq!(set.words.len(), 28);
    let cand = crate::operator_catalog::concepts::select_execution::factory::new(Off)
        .plan_candidates((&bound, &functions).into(), 1.into(), &symbols);
    let Candidates::Member { column, keys } = cand else {
        panic!("expected Candidates::Member, got {cand:?}");
    };
    assert_eq!(u32::from(column), 1);
    assert_eq!(keys.len(), 28);
}

#[test]
fn folds_and_of_not_equal_into_outside_present_preserving_null_semantics() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("kind").into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: String::from("text").into(),
            kind: CellKind::Symbol,
        },
    ]);
    let shapes = [&shape];
    let aliases = [SourceAlias::Unwritten];
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let mut admission = None;

    let ne_text = |name: &str| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::NotEqual,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: String::from("text").into(),
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                name.to_owned().into(),
            ))),
        })
    };
    let eq_kind = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: String::from("kind").into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            "fn".to_owned().into(),
        ))),
    });
    let expr = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::And(ExpressionPair {
            left: Box::new(ne_text("a")),
            right: Box::new(eq_kind),
        })),
        right: Box::new(PlanExpression::And(ExpressionPair {
            left: Box::new(ne_text("b")),
            right: Box::new(ne_text("c")),
        })),
    });

    let bound = PureBinder::new(
        crate::kernel_fixture::symbols(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
    )
    .bind_pure(&expr, &shapes, aliases.iter(), &mut symbols, &mut admission)
    .expect("And of NotEqual binds");
    let Scalar::And(left, right) = &bound else {
        panic!("expected And(MemberSet, eq_kind), got {bound:?}");
    };
    let Scalar::MemberSet(_, CellKind::Symbol, set, Membership::OutsidePresent) = left.as_ref()
    else {
        panic!("expected OutsidePresent MemberSet on left, got {left:?}");
    };
    assert_eq!(set.words.len(), 3);
    assert!(matches!(
        right.as_ref(),
        Scalar::Compare(Comparator::Equal, ..)
    ));

    // Verify u64::MAX (absent) fails OutsidePresent (matching `col != lit`) while holding Outside (`not in`).
    let mut res = Context {
        dictionaries: crate::kernel_fixture::symbols(Off),
        dictionary: symbols,
        rendered: BTreeMap::new(),
        bytes: Vec::new(),
    };
    let worker = crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off);
    let cells = CellWorker::from(&worker);
    let mut res = cells.loan(&mut res);
    let null_cell = ScalarCell(CellKind::Symbol, u64::MAX.into());
    assert_eq!(
        PredicateOutcome::from(res.evaluate_member_set(
            null_cell,
            CellKind::Symbol,
            set,
            Membership::OutsidePresent,
        )),
        PredicateOutcome::Fails
    );
    assert_eq!(
        PredicateOutcome::from(res.evaluate_member_set(
            null_cell,
            CellKind::Symbol,
            set,
            Membership::Outside,
        )),
        PredicateOutcome::Holds
    );
}

impl From<&SelectBindStep> for CompilerRequest {
    fn from(step: &SelectBindStep) -> Self {
        match step {
            SelectBindStep::Done(bound) => Self::Completed {
                value: if let Scalar::Value(kind, word) = bound.condition {
                    Some(ScalarCell(kind, word))
                } else {
                    None
                },
                width: match &bound.columns {
                    BoundColumns::All => None,
                    BoundColumns::Items(items) => Some(items.len()),
                },
                admission: bound.admission.as_deref().cloned(),
            },
            SelectBindStep::NeedGlobs(patterns) => Self::Globs(patterns.clone()),
            SelectBindStep::NeedLiteral(function, literal) => {
                Self::Literal(*function, literal.clone())
            }
        }
    }
}

#[test]
fn bind_select_step_preserves_the_first_fault_and_rejects_a_spurious_resume() {
    let kit = Recorder::default();
    let words = Recorder::default();
    check(
        &super::factory::new(kit.clone(), crate::kernel_fixture::symbols(words.clone())),
        &words,
    );
    let snapshot = kit.snapshot().expect("binding faults close their own call");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::compare::concepts::binding::service::bind_select_step"];
    assert_eq!(point.calls, 6);
    assert_eq!(point.outcomes["Done"], 1);
    assert_eq!(point.outcomes["NeedGlobs"], 2);
    assert_eq!(point.outcomes["Failed"], 3);
}

fn check(service: &impl BindingServicePort, words: &Recorder) {
    let seed = crate::kernel_fixture::symbols(Off);
    let mut base = seed.layer(&FrozenDictionary::default());
    let inherited = b"beta".as_slice().into();
    let known = seed.intern(&mut base, inherited);
    let mut symbols = service.literals().layer(&seed.freeze(base));
    let text = b"alpha".as_slice().into();
    assert_eq!(service.literals().intern(&mut symbols, text), 1.into());
    assert_eq!(service.literals().intern(&mut symbols, inherited), known);
    assert_eq!(words, &Calls("symbols.intern", 2));
    let literal =
        |value: &str| PlanExpression::Literal(PlanConstant::Text(value.to_owned().into()));
    let args = SelectArguments {
        sources: vec![],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::GlobAny,
                arguments: vec![
                    literal("alpha"),
                    PlanExpression::List(vec![literal("a*"), literal("*ha")]),
                ],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let mut binder = SelectBinder::from(&args);
    assert_eq!(
        service
            .bind_select_step(
                &mut binder,
                Some(Err(OperatorFault::NotRun)).into(),
                &[],
                &mut symbols
            )
            .map(|step| CompilerRequest::from(&step)),
        Err(OperatorFault::WrongBinding)
    );
    let mut active = SelectBinder::from(&args);
    assert_eq!(
        service
            .bind_select_step(&mut active, None.into(), &[], &mut symbols)
            .map(|step| CompilerRequest::from(&step)),
        Ok(CompilerRequest::Globs(vec![
            "a*".to_owned().into(),
            "*ha".to_owned().into()
        ]))
    );
    assert_eq!(
        service
            .bind_select_step(
                &mut active,
                Some(Err(OperatorFault::NotRun)).into(),
                &[],
                &mut symbols
            )
            .map(|step| CompilerRequest::from(&step)),
        Err(OperatorFault::NotRun)
    );
    assert!(active.admission.is_none());
    let mut deferred = SelectBinder::from(&args);
    deferred.admission = Some(Box::new(OperatorFault::SourceNotText));
    assert_eq!(
        service
            .bind_select_step(&mut deferred, None.into(), &[], &mut symbols)
            .map(|step| CompilerRequest::from(&step)),
        Ok(CompilerRequest::Globs(vec![
            "a*".to_owned().into(),
            "*ha".to_owned().into()
        ]))
    );
    assert_eq!(
        service
            .bind_select_step(
                &mut deferred,
                Some(Err(OperatorFault::NotRun)).into(),
                &[],
                &mut symbols
            )
            .map(|step| CompilerRequest::from(&step)),
        Err(OperatorFault::SourceNotText)
    );
    assert!(deferred.admission.is_none());

    let every = SelectArguments {
        condition: RowCondition::Every,
        ..args
    };
    let mut all = SelectBinder::from(&every);
    assert_eq!(
        service
            .bind_select_step(&mut all, None.into(), &[], &mut symbols)
            .map(|step| CompilerRequest::from(&step)),
        Ok(CompilerRequest::Completed {
            value: Some(ScalarCell(CellKind::Flag, 1_u64.into())),
            width: None,
            admission: None
        })
    );
}

/// Test binding with the supplied dictionary and scalar services.
pub(crate) struct PureBinder<C, Words> {
    dictionaries: Words,
    functions: C,
}
impl<C, Words> PureBinder<C, Words> {
    /// Keep both services together while binding the expression.
    pub(crate) fn new(dictionaries: Words, functions: C) -> Self {
        Self {
            dictionaries,
            functions,
        }
    }
}

impl<C: ScalarDispatchServicePort + GlobCompilerServicePort, Words: InternServicePort>
    PureBinder<C, Words>
{
    /// Bind a call expression using pure literal compilation (for unit tests).
    fn bind_pure_call<'a>(
        &self,
        expression: &FunctionCall,
        shapes: &[&Shape],
        aliases: &(impl Iterator<Item = &'a SourceAlias> + Clone),
        symbols: &mut Dictionary,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        let bound = if expression.function == Function::GlobAny
            && let [left, PlanExpression::List(items)] = &*expression.arguments
        {
            let LiteralPatterns(patterns) = LiteralPatterns::try_from(items.as_slice())?;
            let program = self
                .functions
                .glob_compiler()
                .compile_globs(patterns.iter().map(|pattern| GlobText(pattern.as_ref())));
            Ok(Scalar::Test(
                BoundComparison(BoundPredicate::Globs(program)),
                Box::new(self.bind_pure(left, shapes, aliases.clone(), symbols, admission)?),
                AnswerScope::Shared,
            ))
        } else if matches!(
            FunctionKind::from(expression.function),
            FunctionKind::Predicate
        ) && let [left, PlanExpression::Literal(PlanConstant::Text(right))] =
            &*expression.arguments
        {
            self.functions
                .bind_literal(expression.function, right.as_ref().as_bytes().into())
                .and_then(|test| {
                    Ok(Scalar::Test(
                        test,
                        Box::new(self.bind_pure(
                            left,
                            shapes,
                            aliases.clone(),
                            symbols,
                            admission,
                        )?),
                        AnswerScope::Shared,
                    ))
                })
        } else {
            let mut arguments = Vec::with_capacity(expression.arguments.len());
            for value in &expression.arguments {
                arguments.push(self.bind_pure(
                    value,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?);
            }
            Ok(Scalar::Call(expression.function, arguments))
        };
        match bound {
            Err(OperatorFault::InvalidPattern(detail))
                if expression.function == Function::Matches =>
            {
                let InvalidPatternFault { pattern, reason } = *detail;
                let _first = admission.get_or_insert_with(|| {
                    Box::new(OperatorFault::InvalidPattern(Box::new(
                        InvalidPatternFault {
                            pattern: pattern.clone(),
                            reason: reason.clone(),
                        },
                    )))
                });
                let mut arguments = Vec::with_capacity(expression.arguments.len());
                for value in &expression.arguments {
                    arguments.push(self.bind_pure(
                        value,
                        shapes,
                        aliases.clone(),
                        symbols,
                        admission,
                    )?);
                }
                Ok(Scalar::RejectedPattern(
                    pattern,
                    Arc::new(reason),
                    arguments,
                ))
            }
            other => other,
        }
    }
    /// Resolve column aliases and bind literal patterns using pure literal compilation (for unit tests).
    pub(crate) fn bind_pure<'a>(
        &self,
        expr: &PlanExpression,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut Dictionary,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        self.bind_pure_raw(expr, shapes, aliases, symbols, admission)
            .map(|expression| FoldedPredicate::from(expression).0)
    }
    /// Inner recursive helper for `bind_pure` before folding membership operands.
    fn bind_pure_raw<'a>(
        &self,
        expr: &PlanExpression,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut Dictionary,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        Ok(match expr {
            PlanExpression::Column(reference) => {
                return self.column(reference, shapes, aliases, symbols);
            }
            PlanExpression::Literal(PlanConstant::Text(text)) => {
                self.literal(symbols, text.as_ref().as_bytes().into())
            }
            PlanExpression::Number(PlanNumber::Whole(number))
            | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
                Scalar::Value(
                    CellKind::Number,
                    (i64::from(*number).cast_unsigned()).into(),
                )
            }
            PlanExpression::Compare(cmp) => Scalar::Compare(
                cmp.comparator,
                Box::new(self.bind_pure_raw(
                    &cmp.left,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?),
                Box::new(self.bind_pure_raw(&cmp.right, shapes, aliases, symbols, admission)?),
            ),
            PlanExpression::And(pair) => Scalar::And(
                Box::new(self.bind_pure_raw(
                    &pair.left,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?),
                Box::new(self.bind_pure_raw(&pair.right, shapes, aliases, symbols, admission)?),
            ),
            PlanExpression::Or(pair) => Scalar::Or(
                Box::new(self.bind_pure_raw(
                    &pair.left,
                    shapes,
                    aliases.clone(),
                    symbols,
                    admission,
                )?),
                Box::new(self.bind_pure_raw(&pair.right, shapes, aliases, symbols, admission)?),
            ),
            PlanExpression::Not(operand) => Scalar::Not(Box::new(
                self.bind_pure_raw(operand, shapes, aliases, symbols, admission)?,
            )),
            PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
                let PlanExpression::List(items) = pair.right.as_ref() else {
                    return Err(OperatorFault::WrongBinding);
                };
                let left =
                    self.bind_pure_raw(&pair.left, shapes, aliases.clone(), symbols, admission)?;
                let mut bound_items = Vec::with_capacity(items.len());
                for item in items {
                    bound_items.push(self.bind_pure_raw(
                        item,
                        shapes,
                        aliases.clone(),
                        symbols,
                        admission,
                    )?);
                }
                BuiltScalar::from(MembershipList {
                    subject: left,
                    items: bound_items,
                    membership: if matches!(expr, PlanExpression::NotIn(_)) {
                        Membership::Outside
                    } else {
                        Membership::Inside
                    },
                })
                .0
            }
            PlanExpression::Call(expression) => {
                return self.bind_pure_call(expression, shapes, &aliases, symbols, admission);
            }
            PlanExpression::List(_)
            | PlanExpression::Literal(_)
            | PlanExpression::Number(PlanNumber::Fraction(_)) => {
                return Err(OperatorFault::WrongBinding);
            }
        })
    }
}

impl<I, Words: InternServicePort> BindingWordsServicePort for PureBinder<I, Words> {
    type Words = Words;
    fn literals(&self) -> &Words {
        &self.dictionaries
    }
}
