//! The generic row oracle must compare decoded values even when the shape and counts agree.
use crate::{
    ComponentKit, OperationId, OracleChecks, ReplayCase as _, ReplayError,
    rows::{CapturedRows, RowProvider, RowSelection},
};

struct Columns;
impl RowProvider for Columns {
    type Selection = ();
    type Port = ();
    type Cell = u8;

    fn open(_kit: ComponentKit) -> Result<(), ReplayError> {
        Ok(())
    }
    fn expected((): (), _file: Option<&str>) -> Result<Vec<Vec<u8>>, ReplayError> {
        Ok(vec![vec![1, 2]])
    }
    fn read((): &(), (): (), _shown: &str, bytes: &[u8]) -> Result<Vec<Vec<u8>>, ReplayError> {
        Ok(vec![bytes.to_vec()])
    }
}

struct ReadColumns;
impl RowSelection for ReadColumns {
    type Provider = Columns;
    const OPERATION: OperationId = OperationId::new("columns");
    const SELECTION: () = ();
    const INPUT: &'static str = "input";
    const SHOWN: &'static str = "columns/input";
    const EXPECTED_SOURCE: &'static [u8] = b"";
}

#[test]
fn changing_one_cell_fails_even_when_all_rows_and_widths_match() {
    let expected = Columns::expected((), None).expect("authored rows");
    let mut state = ((), vec![1, 3]);
    let actual = CapturedRows::<ReadColumns>::run(&mut state);
    let mut checks = OracleChecks::default();
    CapturedRows::<ReadColumns>::verify(&expected, actual, &mut checks);
    assert!(
        checks.finish().is_err(),
        "the changed second cell must fail"
    );
}
