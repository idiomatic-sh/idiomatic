//! Tests for `UnboundedBudget` and budget outcome instrumentation.

use super::interface::RuleBudget as _;
use super::service::UnboundedBudget;
use crate::cross_file::constants::{OUTCOME_EXCEEDS, OUTCOME_FITS, OUTCOME_READ_ERROR};
use crate::cross_file::types::{BudgetCheck, CrossFileOutcome, CrossFilePoint};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::RuleOrdinal;
use std::sync::{Arc, Mutex};

type BudgetEvent = (&'static str, PointName, Option<OutcomeName>);

#[derive(Clone, Default)]
struct RecordingKit {
    events: Arc<Mutex<Vec<BudgetEvent>>>,
}

impl Instruments for RecordingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push(("enter", point, None));
    }

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push(("leave", CrossFilePoint::BudgetCheck.into(), None));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push(("outcome", point, Some(outcome)));
    }
}

#[test]
fn unbounded_budget_fits_every_rule_and_records_fits_outcome() {
    let kit = RecordingKit::default();
    let budget = UnboundedBudget::new(kit.clone());
    assert_eq!(
        budget.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Fits)
    );
    assert_eq!(
        budget.check(RuleOrdinal::from(7_u32)),
        Ok(BudgetCheck::Fits)
    );

    let events = kit
        .events
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(events.len(), 6_usize);
    assert_eq!(
        events[0],
        ("enter", CrossFilePoint::BudgetCheck.into(), None)
    );
    assert_eq!(
        events[1],
        (
            "outcome",
            CrossFilePoint::BudgetCheck.into(),
            Some(OUTCOME_FITS)
        )
    );
    assert_eq!(
        events[2],
        ("leave", CrossFilePoint::BudgetCheck.into(), None)
    );
    assert_eq!(OutcomeName::from(CrossFileOutcome::Fits), OUTCOME_FITS);
    assert_eq!(
        OutcomeName::from(CrossFileOutcome::Exceeds),
        OUTCOME_EXCEEDS
    );
    assert_eq!(
        OutcomeName::from(CrossFileOutcome::ReadError),
        OUTCOME_READ_ERROR
    );
    assert_ne!(OUTCOME_FITS, OUTCOME_EXCEEDS);
    assert_ne!(OUTCOME_EXCEEDS, OUTCOME_READ_ERROR);
}

#[test]
fn unbounded_budget_works_with_instruments_off() {
    let budget = UnboundedBudget::new(Off);
    assert_eq!(
        budget.check(RuleOrdinal::from(42_u32)),
        Ok(BudgetCheck::Fits)
    );
}
