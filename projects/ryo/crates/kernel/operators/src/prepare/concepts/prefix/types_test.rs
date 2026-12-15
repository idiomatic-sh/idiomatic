//! A witness retains both its register and the requested polarity.
use super::types::{CheckPolarity, ExistentialCheck, PrefixReg};
use crate::prepare::concepts::prefix_fields::service::always_node_check;

#[test]
fn witness_projection_preserves_the_register_and_each_polarity() {
    for polarity in [CheckPolarity::Exists, CheckPolarity::NotExists] {
        let check = ExistentialCheck {
            host: PrefixReg(1),
            polarity,
            host_cond: always_node_check(),
            steps: Box::new([]),
        };
        assert_eq!(
            <(PrefixReg, CheckPolarity)>::from(&check),
            (PrefixReg(1), polarity)
        );
    }
}
