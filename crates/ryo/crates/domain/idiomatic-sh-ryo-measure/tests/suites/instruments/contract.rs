//! Compile every exported spelling and check the reachable rustdoc paths.

use ryo_measure as measure;
use ryo_measure::instruments::{service, types};
use std::fmt::Debug;
use std::hash::Hash;
use std::process::Command;

/// The factory can be used in a const context.
const OFF: measure::InstrumentsOff = service::off();
/// Construct the point using the service.
const POINT: types::PointName = service::point_literal(b"example.point");
/// Construct the outcome using the service.
const OUTCOME: measure::OutcomeName = service::outcome_literal(b"refused");

/// Requires the complete set of concurrency and ownership guarantees.
fn require_worker<T>(_: &T)
where
    T: Clone + Send + Sync + 'static,
{
}

/// Pass a generic adapter to a worker with only the interface bound.
fn witness<I>(kit: &I)
where
    I: measure::Instruments,
{
    require_worker(kit);
}

/// Requires the listed start associated type and calls all trait methods.
fn span<I, Start>(kit: &I)
where
    I: measure::Instruments<Start = Start>,
{
    witness(kit);
    let start = kit.enter(POINT);
    kit.outcome(POINT, OUTCOME);
    kit.leave(start, types::RowsIn::from(17), types::RowsOut::from(11));
}

/// Requires the value type's equality, copy and formatting bounds.
fn value<T>(_: T)
where
    T: Clone + Copy + Debug + PartialEq + Eq,
{
}
/// Requires a hashable point or outcome.
fn name<T>(_: T)
where
    T: Hash,
{
}
/// Requires the specific service derives.
fn service_value<T>(_: T)
where
    T: Clone + Copy + Debug + Default,
{
}

#[test]
fn listing_matches() {
    // Supplying N and checking the function item prevents an array-to-slice coercion
    // from hiding a changed const-generic constructor contract.
    let _: fn(&'static [u8; 3]) -> types::PointName = service::point_literal::<3>;
    let _: fn(&'static [u8; 3]) -> types::OutcomeName = service::outcome_literal::<3>;
    span::<_, measure::Unmeasured>(&OFF);
    service_value(OFF);
    let recording = crate::support::instruments::recorder::Recorder::default();
    span::<_, measure::PointName>(&recording);
    assert_eq!(
        recording.events(),
        [
            crate::support::instruments::recorder::Event::Enter(POINT),
            crate::support::instruments::recorder::Event::Outcome(POINT, OUTCOME),
            crate::support::instruments::recorder::Event::Leave(POINT, 17.into(), 11.into()),
        ]
    );
    let point: types::PointName = service::point_literal(b"example.point");
    let outcome: types::OutcomeName = service::outcome_literal(b"refused");
    assert_eq!(POINT, point, "point constructors agree");
    assert_eq!(OUTCOME, outcome, "outcome constructors agree");
    assert_eq!(
        measure::PointName::from(<&str>::from(point)),
        POINT,
        "point conversions"
    );
    assert_eq!(
        measure::OutcomeName::from(<&str>::from(outcome)),
        OUTCOME,
        "outcome conversions"
    );
    assert_eq!(u64::from(measure::RowsIn::from(17)), 17, "input count");
    assert_eq!(u64::from(measure::RowsOut::from(11)), 11, "output count");
    value(point);
    value(outcome);
    value(measure::RowsIn::from(1));
    value(measure::RowsOut::from(2));
    value(types::Unmeasured);
    name(point);
    let status = Command::new("python3")
        .arg("tests/suites/instruments/check_paths.py")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("start rustdoc path check");
    assert!(status.success(), "public path check failed: {status}");
}
