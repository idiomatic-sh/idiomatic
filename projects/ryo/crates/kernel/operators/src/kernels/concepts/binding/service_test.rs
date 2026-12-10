//! Verify operator identity mapping, non-select binding, and regex compilation diagnostics.
use super::service::{bind_item, compile, identity};
use crate::compare::types::LiteralText;
use crate::operator_catalog::collections::operators::rows::item::RowsArguments;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use ryo_symbols::{FrozenDictionary, intern::service::layer};

#[test]
fn maps_identity_binds_items_and_reports_invalid_patterns() {
    let call = OperatorCall::Rows(
        RowsArguments {
            columns: Vec::new(),
            rows: Vec::new(),
        }
        .into(),
    );
    assert_eq!(identity(&call), OperatorName::Rows);
    let mut symbols = layer(&FrozenDictionary::default());
    let bound = bind_item(&call, &[], &mut symbols).expect("empty rows bind");
    assert!(matches!(
        bound,
        crate::kernels::concepts::recipe::types::BoundOperation::Rows(_)
    ));
    let valid = LiteralText::from(String::from("^abc$"));
    let _regex = compile(&valid).expect("valid regex compiles");
    let invalid = LiteralText::from(String::from("[unclosed"));
    assert!(matches!(
        compile(&invalid),
        Err(OperatorFault::InvalidPattern { .. })
    ));
}
