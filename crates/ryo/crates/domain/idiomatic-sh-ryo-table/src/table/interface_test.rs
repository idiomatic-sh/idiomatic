//! Exercise the library's traits with the same private implementer as the isolated allocation target.
#[path = "../../tests/fixtures.rs"]
mod fixtures;

#[test]
fn table_ports_compose_on_one_worker() {
    fixtures::support::reads::run(None);
}
