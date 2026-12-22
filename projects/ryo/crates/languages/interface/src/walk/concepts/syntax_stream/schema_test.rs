//! Literal compatibility depends on both peers.
use super::schema::{Compatibility, ExpressionKey, LiteralKey};

#[test]
fn inferred_precision_rounds_independently_for_each_peer() {
    let key = |literal| ExpressionKey {
        shape: "value".into(),
        literals: Box::new([literal]),
    };
    let inferred = key(LiteralKey::Inferred(7, 3));
    for peer in [key(LiteralKey::Single(3)), key(LiteralKey::Double(7))] {
        assert_eq!(
            Compatibility::from((&inferred, &peer)),
            Compatibility::Compatible
        );
        assert_eq!(
            Compatibility::from((&peer, &inferred)),
            Compatibility::Compatible
        );
    }
    assert_eq!(
        Compatibility::from((&inferred, &key(LiteralKey::Double(3)))),
        Compatibility::Distinct
    );
}
