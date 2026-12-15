//! Verify scalar expression binding resolves columns, literals, and patterns.

use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort as _;
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, Scalar, SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

mod literals;

#[test]
fn binds_columns_literals_and_patterns() {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("name").into(),
        kind: CellKind::Symbol,
    }]);
    let shapes = [&shape];
    let aliases = [SourceAlias::Unwritten];
    let mut symbols =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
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
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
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
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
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
    use crate::compare::types::{Comparator, ExpressionPair, Membership, RowComparison};
    use crate::operator_catalog::collections::operators::select::types::Candidates;
    use crate::operator_catalog::concepts::select_execution::service::candidates;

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
    let mut symbols =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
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
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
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
    let cand = candidates(&bound, 1.into());
    let Candidates::Member { column, keys } = cand else {
        panic!("expected Candidates::Member, got {cand:?}");
    };
    assert_eq!(u32::from(column), 1);
    assert_eq!(keys.len(), 28);
}

#[test]
fn folds_and_of_not_equal_into_outside_present_preserving_null_semantics() {
    use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort as _;
    use crate::compare::schema::ScalarCell;
    use crate::compare::service::verdict;
    use crate::compare::types::{
        Comparator, ExpressionPair, Membership, PredicateOutcome, RowComparison,
    };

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
    let mut symbols =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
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
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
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
    let mut res = crate::test_worker::Context {
        dictionaries: ryo_symbols::factory::new(instrumentation::Off),
        dictionary: symbols,
        rendered: std::collections::BTreeMap::new(),
        bytes: Vec::new(),
    };
    let worker = CompareService::new(crate::FunctionItems::all(), instrumentation::Off);
    let mut res = worker.evaluation(&mut res);
    let null_cell = ScalarCell(CellKind::Symbol, u64::MAX.into());
    assert_eq!(
        verdict(res.evaluate_member_set(
            null_cell,
            CellKind::Symbol,
            set,
            Membership::OutsidePresent,
        )),
        PredicateOutcome::Fails
    );
    assert_eq!(
        verdict(res.evaluate_member_set(null_cell, CellKind::Symbol, set, Membership::Outside,)),
        PredicateOutcome::Holds
    );
}

#[test]
fn bind_select_step_preserves_the_first_fault_and_rejects_a_spurious_resume() {
    let kit = instrumentation::recording::Recorder::default();
    let kernels =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    check(&super::factory::new(&kit, &kernels));
    let snapshot = kit.snapshot().expect("binding faults close their own call");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::compare::concepts::binding::service::bind_select_step"];
    assert_eq!(point.calls, 6);
    assert_eq!(point.outcomes["Done"], 1);
    assert_eq!(point.outcomes["NeedGlobs"], 2);
    assert_eq!(point.outcomes["Failed"], 3);
}

fn check(service: &impl super::interface::BindingServicePort) {
    use super::schema::SelectBinder;
    use super::schema::{BoundColumns, BoundSelect, SelectBindStep};
    use crate::{CountMark, ProbeMark, RowCondition, SelectArguments, SelectedColumns};
    let mut symbols =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let literal = || PlanExpression::Literal(PlanConstant::Text("a*".to_owned().into()));
    let args = SelectArguments {
        sources: vec![],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::GlobAny,
                arguments: vec![literal(), PlanExpression::List(vec![literal()])],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    let mut binder = SelectBinder::from(&args);
    assert!(matches!(
        service.bind_select_step(
            &mut binder,
            Some(Err(OperatorFault::NotRun)),
            &[],
            &mut symbols
        ),
        Err(OperatorFault::WrongBinding)
    ));
    for first in [None, Some(OperatorFault::SourceNotText)] {
        let mut active = SelectBinder::from(&args);
        active.admission = first.clone().map(Box::new);
        let Ok(SelectBindStep::NeedGlobs(patterns)) =
            service.bind_select_step(&mut active, None, &[], &mut symbols)
        else {
            panic!("expected a request to compile the literal glob");
        };
        assert_eq!(patterns, vec!["a*".to_owned().into()]);
        assert_eq!(
            service
                .bind_select_step(
                    &mut active,
                    Some(Err(OperatorFault::NotRun)),
                    &[],
                    &mut symbols
                )
                .err(),
            Some(first.unwrap_or(OperatorFault::NotRun))
        );
        assert!(active.admission.is_none());
    }

    let every = SelectArguments {
        condition: RowCondition::Every,
        ..args
    };
    let mut all = SelectBinder::from(&every);
    let Ok(SelectBindStep::Done(BoundSelect {
        condition: Scalar::Value(kind, word),
        columns: BoundColumns::All,
        admission: None,
    })) = service.bind_select_step(&mut all, None, &[], &mut symbols)
    else {
        panic!("an unfiltered selection binds every row without a predicate");
    };
    assert_eq!((kind, word), (CellKind::Flag, 1_u64.into()));
}

use crate::compare::service::CompareService;
/// Test-owned pure binding with explicitly chosen scalar instruments.
#[cfg(test)]
pub(crate) struct PureBinder<I, Words> {
    pub(super) dictionaries: Words,
    pub(super) functions: CompareService<I, crate::FunctionItems>,
}
impl<I: instrumentation::Instruments, Words> PureBinder<I, Words> {
    /// Construct a pure test binder with its selected kit.
    pub(crate) fn new(dictionaries: Words, instruments: I) -> Self {
        Self {
            dictionaries,
            functions: CompareService::new(crate::FunctionItems::all(), instruments),
        }
    }
}
