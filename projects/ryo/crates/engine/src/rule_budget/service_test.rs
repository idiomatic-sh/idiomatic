//! Tests for the unbounded budget and budget outcome instrumentation.

use crate::cross_file::interface::RuleBudgetServicePort;
use crate::cross_file::types::{BudgetCheck, CrossFileOutcome, CrossFilePoint};
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::RuleOrdinal;
use std::sync::{Arc, Mutex};

type BudgetEvent = (&'static str, PointName, Option<OutcomeName>);

#[derive(Clone, Default)]
struct RecordingKit {
    events: Arc<Mutex<Vec<BudgetEvent>>>,
}

impl Instruments for RecordingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push(("enter", point, None));
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let mut guard = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.push(("leave", start, None));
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
    let budget = super::factory::new(kit.clone());
    check(&budget);

    let events = kit
        .events
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(events.len(), 6_usize);
    assert_eq!(&events[..3], &events[3..]);
    assert_eq!(
        events[0],
        ("enter", CrossFilePoint::BudgetCheck.into(), None)
    );
    assert_eq!(
        events[1],
        (
            "outcome",
            CrossFilePoint::BudgetCheck.into(),
            Some(OutcomeName::from(CrossFileOutcome::Fits))
        )
    );
    assert_eq!(
        events[2],
        ("leave", CrossFilePoint::BudgetCheck.into(), None)
    );
    assert_ne!(
        OutcomeName::from(CrossFileOutcome::Fits),
        OutcomeName::from(CrossFileOutcome::Exceeds)
    );
    assert_ne!(
        OutcomeName::from(CrossFileOutcome::Exceeds),
        OutcomeName::from(CrossFileOutcome::ReadError)
    );
}

#[test]
fn unbounded_budget_works_with_instruments_off() {
    let budget = crate::factory::new(Off).budget();
    assert_eq!(
        budget.check(RuleOrdinal::from(42_u32)),
        Ok(BudgetCheck::Fits)
    );
}

fn check(service: &impl RuleBudgetServicePort) {
    assert_eq!(
        service.check(RuleOrdinal::from(0_u32)),
        Ok(BudgetCheck::Fits)
    );
    assert_eq!(
        service.check(RuleOrdinal::from(7_u32)),
        Ok(BudgetCheck::Fits)
    );
}
