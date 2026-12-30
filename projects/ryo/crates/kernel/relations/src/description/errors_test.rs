//! Unit proofs exercising every error variant in `description::errors`.

use super::errors::UnknownFlowOperator;

#[test]
fn formats_unknown_flow_operator() {
    let op_err = UnknownFlowOperator;
    assert_eq!(op_err.to_string(), "unknown flow operator spelling");
}
