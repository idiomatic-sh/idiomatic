//! Compare both sides of the boundary against the compiled predicate.
use super::schema::ComparisonResult;
use crate::anchor_match::schema::GuardValue;
use crate::pack_compile::{self, interface::PackCompileServicePort as _, service_test};
use instrumentation::Off;

#[test]
fn compares_the_materialized_numbers() {
    let plan = service_test::lower("match n: token word where n.column = 2; emit n;");
    let pack = pack_compile::factory::new(
        pack_compile::concepts::flow_compile::factory::new(&[], Off),
        Off,
    )
    .compile(&[], &[plan])
    .expect("valid column");
    let guard = &pack.flows[0].early[0];
    for (number, expected) in [
        (1, ComparisonResult::Unsatisfied),
        (2, ComparisonResult::Satisfied),
    ] {
        assert_eq!(
            ComparisonResult::try_from((guard, GuardValue::Number(number), GuardValue::Number(2))),
            Ok(expected)
        );
    }
}
