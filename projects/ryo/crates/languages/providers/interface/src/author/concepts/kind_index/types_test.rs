//! Unit tests verifying `KindProbe` closed const-matching probe variants.

use super::types::KindProbe;

#[test]
fn kind_probe_preserves_present_and_out_of_range_variants() {
    let present = KindProbe::Present(7_u16);
    let missing: KindProbe<u16> = KindProbe::OutOfRange;
    assert_eq!(present, KindProbe::Present(7_u16));
    assert_ne!(present, missing);
}
