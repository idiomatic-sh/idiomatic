//! The first unbound column reports its authored name and the supplied input shape.
use super::fixtures::Projection;
use crate::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use instrumentation::Off;

#[test]
fn repeated_columns_are_preserved_until_the_first_missing_name() {
    check(&super::super::super::factory::new(Off));
}

fn check(service: &impl OperatorBindingsServicePort) {
    let shape = crate::test_dispatch::numeric_shape(2);
    let repeated = OperatorCall::Project(ProjectArguments {
        from: 3.into(),
        columns: vec!["1".to_owned().into(), "1".to_owned().into()],
    });
    let missing = OperatorCall::Project(ProjectArguments {
        from: 3.into(),
        columns: vec![
            "1".to_owned().into(),
            "3".to_owned().into(),
            "2".to_owned().into(),
        ],
    });
    assert_eq!(
        service
            .bind_item(&repeated, &[&shape])
            .map(|recipe| Projection::from(&recipe)),
        Ok(Projection(vec![1, 1]))
    );
    assert_eq!(
        service
            .bind_item(&missing, &[&shape])
            .map(|recipe| Projection::from(&recipe)),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "3".to_owned().into(),
            shape,
        })))
    );
}
