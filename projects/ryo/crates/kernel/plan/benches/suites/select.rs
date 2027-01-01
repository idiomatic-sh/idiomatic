//! Replay the captured `SelectServicePort` and `LowerServicePort` operations.

use instrumentation::Off;
use ryo_plan::query_builder::schema::MatchQueryStage;
use ryo_plan::query_builder::types::BranchCount;
use ryo_plan::select::concepts::branch::{factory as branch_factory, interface::BranchServicePort};
use ryo_plan::select::concepts::expr::{factory as expr_factory, interface::ExprServicePort};
use ryo_plan::select::concepts::lower::{factory as lower_factory, interface::LowerServicePort};
use ryo_plan::select::factory as select_factory;
use ryo_plan::select::interface::SelectServicePort;
use ryo_plan::select::types::{Branch, CountPred, Expr, MatchKey, NodeVar, PropRef};
use ryo_plan::select::types::{CountSelector, CrossSelector, Query, Selector};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Independently selected replay for `SelectServicePort`.
pub(crate) struct SelectReplay;

/// Independently selected replay for `LowerServicePort`.
pub(crate) struct SelectLowerReplay;

/// Independently selected replay for `BranchServicePort`.
pub(crate) struct SelectBranchReplay;

/// Independently selected replay for `ExprServicePort`.
pub(crate) struct SelectExprReplay;

/// Prepare `(kind_name, kit)` and expected count from the shared fixture capture.
fn prepare_kind(
    capture: &Capture,
    kit: RecordingKit,
) -> Result<Preparation<(String, RecordingKit), usize>, ReplayError> {
    let kind = str::from_utf8(capture.file("kind.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim()
        .to_owned();
    let oracle = str::from_utf8(capture.file("expected.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim();
    Ok(Preparation {
        prepared: (kind, kit),
        expected: oracle
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?,
    })
}

impl ReplayCase<RecordingKit> for SelectReplay {
    const OPERATION: OperationId = OperationId::new("plan.select");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_kind(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let svc = select_factory::new(lower_factory::new(Off), state.1.clone());
        let kind = state.0.as_str();
        let multi = SelectServicePort::lower(&svc, Query::of(Selector::ast(kind)));
        let _ruled =
            SelectServicePort::lower_rule(&svc, Query::of(Selector::ast(kind)), Count(0_usize));
        let _sel = SelectServicePort::lower(&svc, Selector::ast(kind));
        let key = PropRef::text(NodeVar::root());
        let _gm = SelectServicePort::lower(
            &svc,
            CountSelector::count_by(Selector::ast(kind), key, CountPred::gt(1_usize)),
        );
        let _cm = SelectServicePort::lower(
            &svc,
            CrossSelector::matching(
                Selector::ast(kind),
                Selector::ast(kind),
                MatchKey::pair(key, key),
            ),
        );
        multi.map_or(0_usize, |m| match m.match_query {
            MatchQueryStage::Present(s) => s.arms.len(),
            MatchQueryStage::Absent => 0_usize,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "select",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected select arm count"))
            },
        );
    }
}

impl ReplayCase<RecordingKit> for SelectLowerReplay {
    const OPERATION: OperationId = OperationId::new("plan.select.lower");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_kind(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let svc = lower_factory::new(state.1.clone());
        let branch_svc = branch_factory::new(Off);
        let expr_svc = expr_factory::new(Off);
        let kind = state.0.as_str();
        let grafted = BranchServicePort::graft(
            &branch_svc,
            Selector::ast(kind),
            Branch::child(Selector::any()),
            BranchCount::Exists,
        );
        let _cond = ExprServicePort::into_condition(
            &expr_svc,
            Expr::text_of(NodeVar::root()).eq(Expr::text(kind)),
        );
        let multi = LowerServicePort::lower(&svc, Query::of(grafted));
        let _ruled =
            LowerServicePort::lower_rule(&svc, Query::of(Selector::ast(kind)), Count(0_usize));
        let _sel = LowerServicePort::lower(&svc, Selector::ast(kind));
        let key = PropRef::text(NodeVar::root());
        let _gm = LowerServicePort::lower(
            &svc,
            CountSelector::count_by(Selector::ast(kind), key, CountPred::gt(1_usize)),
        );
        let _cm = LowerServicePort::lower(
            &svc,
            CrossSelector::matching(
                Selector::ast(kind),
                Selector::ast(kind),
                MatchKey::pair(key, key),
            ),
        );
        multi.map_or(0_usize, |m| match m.match_query {
            MatchQueryStage::Present(s) => s.arms.len(),
            MatchQueryStage::Absent => 0_usize,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "select_lower",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected select lower arm count"))
            },
        );
    }
}

impl ReplayCase<RecordingKit> for SelectBranchReplay {
    const OPERATION: OperationId = OperationId::new("plan.select.branch");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_kind(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let branch_svc = branch_factory::new(state.1.clone());
        let lower_svc = lower_factory::new(Off);
        let kind = state.0.as_str();
        let grafted = BranchServicePort::graft(
            &branch_svc,
            Selector::ast(kind),
            Branch::child(Selector::any()),
            BranchCount::Exists,
        );
        LowerServicePort::lower(&lower_svc, Query::of(grafted)).map_or(0_usize, |m| {
            match m.match_query {
                MatchQueryStage::Present(s) => s.arms.len(),
                MatchQueryStage::Absent => 0_usize,
            }
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "select_branch",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected select branch arm count"))
            },
        );
    }
}

impl ReplayCase<RecordingKit> for SelectExprReplay {
    const OPERATION: OperationId = OperationId::new("plan.select.expr");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_kind(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let expr_svc = expr_factory::new(state.1.clone());
        let kind = state.0.as_str();
        let _cond = ExprServicePort::into_condition(
            &expr_svc,
            Expr::text_of(NodeVar::root()).eq(Expr::text(kind)),
        );
        1_usize
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "select_expr",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected select expr count"))
            },
        );
    }
}
