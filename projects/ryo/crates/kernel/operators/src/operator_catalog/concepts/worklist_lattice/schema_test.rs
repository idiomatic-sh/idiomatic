//! Verify finite worklist lattice validation and least-upper-bound queries.
use super::schema::Lattice;
#[test]
fn validates_chain_lattice_and_rejects_cycles() {
    crate::operator_catalog::collections::operators::worklist::item_test::check_lattice(
        &mut Lattice::default(),
    );
}
