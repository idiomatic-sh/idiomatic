//! Cross-file measurement identifiers remain wire-compatible.
use super::schema::CrossFileCount;
use super::types::CrossFilePoint;
use instrumentation::{CountName, PointName};

#[test]
fn binding_profile_names() {
    assert_eq!(
        PointName::from(CrossFilePoint::EvaluateBinding),
        const { instrumentation::point_literal(b"cross_file.evaluate.binding") }
    );
    assert_eq!(
        CountName::from(CrossFileCount::RuleOrdinal),
        const { instrumentation::count_literal(b"rule_ordinal") }
    );
}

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
