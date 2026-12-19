//! Contract test verifying every `ProgramsPoint`, paired exit, count, and typed outcome.
use crate::fixtures;
use crate::recorder::Event;
use crate::recorder::Recorder;
use instrumentation::MeasurementCount;
use instrumentation::PointName;
use instrumentation::count_literal;
use ryo_programs::load::types::ProgramsPoint;

/// Assert every `ProgramsPoint` enter/leave count, load measurement count, and typed outcome.
fn assert_contract_events(events: &[Event]) {
    for (point, expected_name, expected_calls) in [
        (ProgramsPoint::Load, "programs.load", 1_usize),
        (ProgramsPoint::LoadParse, "programs.load.parse", 1_usize),
        (ProgramsPoint::LoadLower, "programs.load.lower", 1_usize),
        (
            ProgramsPoint::LoadAssemble,
            "programs.load.assemble",
            1_usize,
        ),
        (ProgramsPoint::Bind, "programs.bind", 1_usize),
        (ProgramsPoint::BindRule, "programs.bind.rule", 2_usize),
    ] {
        let name: PointName = point.into();
        let raw: &str = name.into();
        assert_eq!(raw, expected_name, "stable point name must match spec");
        let enters = events
            .iter()
            .filter(|ev| *ev == &Event::Enter(name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| matches!(ev, Event::Leave(pt, _) if *pt == name))
            .count();
        assert_eq!(enters, expected_calls, "point enter count must match");
        assert_eq!(leaves, expected_calls, "point exit count must match");
    }

    assert!(
        events.contains(&Event::Leave(
            ProgramsPoint::Load.into(),
            vec![
                MeasurementCount {
                    name: count_literal(b"rows_in"),
                    value: 2_u64.into(),
                },
                MeasurementCount {
                    name: count_literal(b"rows_out"),
                    value: 1_u64.into(),
                },
            ],
        )),
        "Load point reports rows_in=2, rows_out=1"
    );
    let accepted = instrumentation::outcome_literal(b"accepted");
    let refused = instrumentation::outcome_literal(b"refused");
    let count_outcome = |point: ProgramsPoint, outcome| {
        let target: PointName = point.into();
        events
            .iter()
            .filter(|ev| *ev == &Event::Outcome(target, outcome))
            .count()
    };
    assert_eq!(
        count_outcome(ProgramsPoint::LoadAssemble, accepted),
        1,
        "LoadAssemble reports one accepted outcome"
    );
    assert_eq!(
        count_outcome(ProgramsPoint::LoadAssemble, refused),
        1,
        "LoadAssemble reports one refused outcome"
    );
    assert_eq!(
        count_outcome(ProgramsPoint::BindRule, accepted),
        1,
        "BindRule reports one accepted outcome"
    );
    assert_eq!(
        count_outcome(ProgramsPoint::BindRule, refused),
        1,
        "BindRule reports one refused outcome"
    );
}

#[test]
fn programs_enters_every_point() {
    let recorder = Recorder::default();
    fixtures::run_contract_session(&recorder);
    assert_contract_events(&recorder.snapshot());
}

#[test]
fn assembly_finishes_before_each_operation_uses_the_same_recorder() {
    let recorder = Recorder::default();
    fixtures::run_contract_session(&recorder);
    let events = recorder.snapshot();
    for (selection, operation) in [
        (
            "ryo_programs::selection::service::loader",
            ProgramsPoint::Load,
        ),
        (
            "ryo_programs::selection::service::binder",
            ProgramsPoint::Bind,
        ),
    ] {
        let start = Event::Enter(selection.into());
        let finish = Event::Leave(selection.into(), Vec::new());
        let request = Event::Enter(operation.into());
        assert_eq!(events.iter().filter(|event| **event == start).count(), 1);
        assert_eq!(events.iter().filter(|event| **event == finish).count(), 1);
        assert!(
            events
                .windows(3)
                .any(|window| window == [start.clone(), finish.clone(), request.clone()])
        );
    }
}
