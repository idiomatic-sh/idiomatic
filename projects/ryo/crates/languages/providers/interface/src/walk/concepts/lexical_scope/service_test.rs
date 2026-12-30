//! Contract tests for the shared language-neutral lexical scope service.

use super::factory;
use super::interface::LexicalScopeServicePort;
use super::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeCount,
    LexicalScopeId, LexicalSymbolCount, LexicalSymbolId, LexicalSymbolLookup, NamespaceId, RefSpec,
    SemanticAnchorQuery, SymbolResolution,
};
use crate::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState, SyntaxValue};
use crate::walk::concepts::syntax_tree::schema::SemanticEdge;
use crate::{Flag, SyntaxProperty};
use instrumentation::Off;
use ryo_relations::table::types::{ByteSpan, NameText, Offset};

fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

#[test]
fn lexical_scoping_shadowing_and_semantic_anchors() {
    let mut service = factory::new(Off, span(0, 100));
    check(&mut service);
}

/// Shared contract checker exercising scope nesting, shadowing, builtins, and O(1) semantic edges.
fn check(service: &mut impl LexicalScopeServicePort) {
    let val_ns = NamespaceId(0);
    let fn_ns = NamespaceId(1);

    let DeclOutcome::Primary(outer_id) = service.declare(DeclSpec {
        namespace: val_ns,
        name: NameText::from("count"),
        kind: NameText::from("variable"),
        decl_span: span(4, 9),
        node_span: span(0, 14),
        placement: DeclPlacement::CurrentScope,
    }) else {
        panic!("expected primary declaration");
    };

    assert_eq!(service.push_scope(span(15, 80)), LexicalScopeId(1));
    assert_eq!(service.current_scope(), LexicalScopeId(1));
    service.record_node_scope(span(30, 35));

    let DeclOutcome::Primary(inner_id) = service.declare(DeclSpec {
        namespace: val_ns,
        name: NameText::from("count"),
        kind: NameText::from("parameter"),
        decl_span: span(20, 25),
        node_span: span(20, 25),
        placement: DeclPlacement::CurrentScope,
    }) else {
        panic!("expected inner primary declaration");
    };

    assert_eq!(
        service.record_ref(RefSpec {
            namespace: val_ns,
            name: NameText::from("count"),
            span: span(40, 45),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        }),
        SymbolResolution::Symbol(inner_id)
    );
    assert_eq!(
        service.record_ref(RefSpec {
            namespace: fn_ns,
            name: NameText::from("len"),
            span: span(50, 53),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::Builtin,
        }),
        SymbolResolution::Builtin
    );
    assert_eq!(
        service.record_ref(RefSpec {
            namespace: val_ns,
            name: NameText::from("missing"),
            span: span(60, 67),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        }),
        SymbolResolution::Unbound
    );

    let DeclOutcome::Primary(shared_id) = service.declare(DeclSpec {
        namespace: val_ns,
        name: NameText::from("shared"),
        kind: NameText::from("variable"),
        decl_span: span(70, 76),
        node_span: span(70, 79),
        placement: DeclPlacement::RootOrEnclosing,
    }) else {
        panic!("expected root declaration");
    };

    assert_eq!(service.pop_scope(), LexicalScopeId(0));
    service.set_scope(LexicalScopeId(0));
    assert_eq!(service.scope_count(), LexicalScopeCount(2));
    assert_eq!(service.symbol_count(), LexicalSymbolCount(3));
    assert_table_facts(service, outer_id, inner_id, shared_id);
}

fn assert_table_facts(
    service: &impl LexicalScopeServicePort,
    outer_id: LexicalSymbolId,
    inner_id: LexicalSymbolId,
    shared_id: LexicalSymbolId,
) {
    let LexicalSymbolLookup::Found(shared_view) = service.symbol(shared_id) else {
        panic!("expected shared symbol");
    };
    let LexicalSymbolLookup::Found(inner_view) = service.symbol(inner_id) else {
        panic!("expected inner symbol");
    };
    let LexicalSymbolLookup::Found(outer_view) = service.symbol(outer_id) else {
        panic!("expected outer symbol");
    };
    assert_eq!(shared_view.scope, LexicalScopeId(0));
    assert_eq!(inner_view.shadows_outer, Flag::Raised);
    assert_eq!(outer_view.shadows_outer, Flag::Lowered);
    assert_eq!(inner_view.reads.0, 1);
    assert_eq!(
        service.semantic_anchor(SemanticAnchorQuery {
            span: span(40, 45),
            edge: SemanticEdge::Declaration,
        }),
        AnchorSpan::Found(span(20, 25))
    );
    assert_eq!(
        service.semantic_anchor(SemanticAnchorQuery {
            span: span(40, 45),
            edge: SemanticEdge::Shadowed,
        }),
        AnchorSpan::Found(span(0, 14))
    );
    assert_eq!(
        service.query(span(50, 53), SyntaxProperty::BindingState),
        SyntaxValue::BindingState(BindingState::Builtin)
    );
    assert_eq!(
        service.query(span(60, 67), SyntaxProperty::BindingState),
        SyntaxValue::BindingState(BindingState::Unbound)
    );
    assert_eq!(
        service.query(span(40, 45), SyntaxProperty::BindingDepth),
        SyntaxValue::Number(1_i64.into())
    );
}
