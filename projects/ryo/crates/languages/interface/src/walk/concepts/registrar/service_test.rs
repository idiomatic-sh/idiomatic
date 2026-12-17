//! The table policy is cloned independently of the tree.
use super::interface::RegistrarServicePort;
use crate::author::concepts::token_words;
use crate::author::types_test::{author_fixture, fixture_trees};
use instrumentation::Off;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
fn check(registrar: &impl RegistrarServicePort) {
    let _tokens = registrar.symbol_table();
    let tree = registrar.trees().empty();
    assert_eq!(tree.kind_codes().len(), 0);
}
#[test]
fn selected_tree_starts_with_no_kinds() {
    check(&super::factory::new(
        token_words::factory::new(author_fixture::table(), Off),
        fixture_trees::new(Off),
        Off,
    ));
}
