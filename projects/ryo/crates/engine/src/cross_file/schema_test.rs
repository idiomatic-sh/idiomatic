//! Cross-file measurement identifiers remain wire-compatible.
use super::schema::CrossFileCount;
use instrumentation::CountName;
#[test]
fn distinct_input_and_output_counts() {
    assert_eq!(
        CountName::from(CrossFileCount::RowsIn),
        const { instrumentation::count_literal(b"rows_in") }
    );
    assert_eq!(
        CountName::from(CrossFileCount::RowsOut),
        const { instrumentation::count_literal(b"rows_out") }
    );
}
