//! Verify scalar expression binding resolves columns, literals, and patterns.
use self::literals::fixtures::CompilerRequest;
use super::interface::BindingServicePort;
use crate::compare::concepts::binding::schema::{BoundColumns, SelectBindStep, SelectBinder};
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort as _;
use crate::compare::service_test::Calls;

use crate::compare::schema::ScalarCell;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, Function, FunctionCall, Membership, PlanConstant,
    PlanExpression, PredicateOutcome, RowComparison, Scalar, SourceAlias,
};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_worker::Context;
use crate::{
    compare::types::FunctionItems, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::types::SelectArguments,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::collections::BTreeMap;

mod literals;

#[test]
fn binds_columns_literals_and_patterns() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("name").into(),
        kind: CellKind::Symbol,
    }]);
    let shapes = [&shape];
    let aliases = [SourceAlias::Unwritten];
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
        ryo_symbols::factory::new(Off),
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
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
        ryo_symbols::factory::new(Off),
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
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
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
        ryo_symbols::factory::new(Off),
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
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
    let cand = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off)
        .plan_candidates(&bound, 1.into());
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
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
        ryo_symbols::factory::new(Off),
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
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
        dictionaries: ryo_symbols::factory::new(Off),
        dictionary: symbols,
        rendered: BTreeMap::new(),
        bytes: Vec::new(),
    };
    let worker = crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let mut res = crate::compare::concepts::scalar_evaluation::factory::new(
        &Off,
        &FunctionItems,
        &worker,
        &mut res,
    );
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
        &super::factory::new(kit.clone(), ryo_symbols::factory::new(words.clone())),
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
    let seed = ryo_symbols::factory::new(Off);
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
#[cfg(test)]
pub(crate) struct PureBinder<C, Words> {
    pub(super) dictionaries: Words,
    pub(super) functions: C,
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
