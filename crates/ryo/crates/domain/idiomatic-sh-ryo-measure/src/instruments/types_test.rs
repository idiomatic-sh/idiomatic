//! Round trips through the public measurement types.

use super::types::{OutcomeName, PointName, RowsIn, RowsOut};

#[test]
fn point_name_round_trip() {
    let input = "example.é";
    let encoded = PointName::from(input);
    let decoded = <&str>::from(encoded);
    assert_eq!(decoded, input, "decode the original value");
    assert_eq!(
        PointName::from(decoded),
        encoded,
        "encode the same point name"
    );
}

#[test]
fn outcome_name_round_trip() {
    let input = "example.é";
    let encoded = OutcomeName::from(input);
    let decoded = <&str>::from(encoded);
    assert_eq!(decoded, input, "decode the original value");
    assert_eq!(
        OutcomeName::from(decoded),
        encoded,
        "encode the same outcome name"
    );
}

#[test]
fn rows_in_round_trip() {
    let input = u64::MAX;
    let encoded = RowsIn::from(input);
    let decoded = u64::from(encoded);
    assert_eq!(decoded, input, "decode the original value");
    assert_eq!(RowsIn::from(decoded), encoded, "encode the same rows in");
}

#[test]
fn rows_out_round_trip() {
    let input = u64::MAX;
    let encoded = RowsOut::from(input);
    let decoded = u64::from(encoded);
    assert_eq!(decoded, input, "decode the original value");
    assert_eq!(RowsOut::from(decoded), encoded, "encode the same rows out");
}
