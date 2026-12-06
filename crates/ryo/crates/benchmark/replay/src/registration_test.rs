//! Exercise the actual Ryo instrumentation and registration boundaries.
use crate::{
    Capture, OperationId, Preparation, RecordingKit, ReplayCase, ReplayError,
    registration::InstrumentedSuite as Suite,
};
use ryo_measure::{Instruments as _, PointName};
use std::path::Path;

struct Read;

impl ReplayCase<RecordingKit> for Read {
    const OPERATION: OperationId = OperationId::new("sample");
    type Prepared = ();
    type Expected = ();
    type Output<'a> = ();
    fn prepare(_: &Capture, _kit: RecordingKit) -> Result<Preparation<(), ()>, ReplayError> {
        Ok(Preparation {
            prepared: (),
            expected: (),
        })
    }
    fn run((): &mut ()) {}
    fn verify<'a>((): &(), (): ()) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        Ok(())
    }
}

#[test]
fn binds_the_real_instruments_contract() {
    let mut output = Vec::new();
    let mut suite =
        Suite::from_args(["--list"], &mut output).expect("parse the actual runner arguments");
    suite
        .run::<Read>(Path::new("unused"))
        .expect("register the typed case");
    suite.finish().expect("the registration matched");
    assert_eq!(output, b"sample\n");
    let kit = RecordingKit::default();
    let point = PointName::from("sample.point");
    let start = kit.enter(point);
    kit.leave(start, 1043.into(), 1043.into());
    kit.outcome(point, "complete".into());
    let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed-point");
    let capture =
        Capture::load(&Capture::manifest(&fixture_dir)).expect("read independent point data");
    kit.verify_points(&capture, Read::OPERATION)
        .expect("the facade preserved point identity and both row counts");
    let _arguments = Suite::from_env(std::io::sink());
}
