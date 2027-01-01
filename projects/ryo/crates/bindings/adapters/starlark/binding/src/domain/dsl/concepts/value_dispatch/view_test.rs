//! Behavioral proof for `ValueDispatchView`.

use super::super::super::types::{DslAttrLookup, DslVarNeed};
use super::super::ir_call::types::{CallableTarget, RyoData, SelectMethod};
use super::super::ir_ids::types::StarAttr;
use super::view::ValueDispatchView;

#[test]
fn resolves_select_methods_and_var_needs() {
    let ast_callable = RyoData::from(CallableTarget::Select(SelectMethod::Ast));
    assert_eq!(
        ValueDispatchView(&RyoData::Select).resolve_attr(StarAttr("ast")),
        DslAttrLookup::Found(ast_callable.clone())
    );
    assert_eq!(ValueDispatchView(&ast_callable).var_need(), DslVarNeed::One);
    assert_eq!(
        ValueDispatchView(&RyoData::Select).resolve_attr(StarAttr("unknown")),
        DslAttrLookup::Missing
    );
}
