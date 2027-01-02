//! Independent component replay for `lexical_scope`.

use super::direct_match;
use crate::composition;
use instrumentation::Off;
use ryo_language::walk::concepts::lexical_scope::interface::{
    LexicalScopeServicePort as _, ScopeSessionServicePort,
};
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalSymbolLookup,
    NamespaceId, RefSpec, ScopeId, SemanticAnchorQuery,
};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{Flag, SyntaxProperty};
use ryo_operators::lexical_scope;
use ryo_operators::lexical_scope::interface::LexicalScopeServicePort;
use ryo_relations::table::types::{ByteSpan, NameText, Offset};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

/// Replay `LexicalScopeServicePort::open_session` and profiled `query`.
pub(crate) struct LexicalScopeReplay;

/// Prepared inputs for `LexicalScopeReplay`.
pub(crate) struct LexicalScopePrepared {
    /// Pre-populated scope session bound to the recording kit.
    table: Box<dyn ScopeSessionServicePort>,
}

impl ReplayCase<RecordingKit> for LexicalScopeReplay {
    const OPERATION: OperationId = OperationId::new("operators.lexical_scope");
    type Prepared = LexicalScopePrepared;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (name, expected) = direct_match::load_text_and_count(capture)?;
        let svc = lexical_scope::factory::new(kit);
        let mut table = LexicalScopeServicePort::open_session(&svc, span(0, 100));
        let DeclOutcome::Primary(_) = table.declare(DeclSpec {
            namespace: NamespaceId(0),
            name: NameText::from(name.as_str()),
            kind: NameText::from("variable"),
            decl_span: span(4, 9),
            node_span: span(0, 14),
            placement: DeclPlacement::CurrentScope,
        }) else {
            return Err(ReplayError::new("expected primary lexical declaration"));
        };
        let _ = table.push_scope(span(15, 80));
        let _ = table.record_ref(RefSpec {
            namespace: NamespaceId(0),
            name: NameText::from(name.as_str()),
            span: span(20, 25),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        });
        Ok(Preparation {
            prepared: LexicalScopePrepared {
                table: Box::new(table),
            },
            expected,
        })
    }

    fn run(prepared: &mut Self::Prepared) -> Self::Output<'_> {
        let value = prepared
            .table
            .query(span(20, 25), SyntaxProperty::BindingReads);
        if value != SyntaxValue::Number(1_i64.into()) {
            return Err(ReplayError::new("unexpected lexical scope query value"));
        }
        Ok(prepared.table.scope_count().0)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "scope-count", *expected, actual);
    }
}

/// Exercise every `ScopeSessionServicePort` method across the replay benchmark surface.
pub(crate) fn verify_surface() -> Result<(), ReplayError> {
    let svc = lexical_scope::factory::new(Off);
    let check = composition::prepare_lexical_scope_query(&svc);
    if check() != Flag::Raised {
        return Err(ReplayError::new("lexical scope helper check failed"));
    }
    let _opened = svc.open(span(0, 10));
    let mut table = LexicalScopeServicePort::open_session(&svc, span(0, 100));
    let DeclOutcome::Primary(sym_id) = ScopeSessionServicePort::declare(
        &mut table,
        DeclSpec {
            namespace: NamespaceId(0),
            name: NameText::from("x"),
            kind: NameText::from("variable"),
            decl_span: span(4, 5),
            node_span: span(0, 9),
            placement: DeclPlacement::CurrentScope,
        },
    ) else {
        return Err(ReplayError::new("expected primary symbol"));
    };
    let pushed = ScopeSessionServicePort::push_scope(&mut table, span(10, 90));
    if ScopeSessionServicePort::current_scope(&table) != pushed {
        return Err(ReplayError::new("unexpected active scope"));
    }
    ScopeSessionServicePort::record_node_scope(&mut table, span(12, 16));
    let _ = ScopeSessionServicePort::record_ref(
        &mut table,
        RefSpec {
            namespace: NamespaceId(0),
            name: NameText::from("x"),
            span: span(20, 21),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        },
    );
    let anchor = ScopeSessionServicePort::semantic_anchor(
        &table,
        SemanticAnchorQuery {
            span: span(20, 21),
            edge: SemanticEdge::Declaration,
        },
    );
    if anchor != AnchorSpan::Found(span(0, 9)) {
        return Err(ReplayError::new("unexpected declaration anchor"));
    }
    let lookup = ScopeSessionServicePort::symbol(&table, sym_id);
    if !matches!(lookup, LexicalSymbolLookup::Found(_)) {
        return Err(ReplayError::new("expected symbol lookup"));
    }
    if ScopeSessionServicePort::symbol_count(&table).0 != 1 {
        return Err(ReplayError::new("unexpected symbol count"));
    }
    let root = ScopeSessionServicePort::pop_scope(&mut table);
    ScopeSessionServicePort::set_scope(&mut table, ScopeId(root.0));
    drop(ScopeSessionServicePort::query(
        &table,
        span(20, 21),
        SyntaxProperty::BindingReads,
    ));
    if ScopeSessionServicePort::scope_count(&table).0 != 2 {
        return Err(ReplayError::new("unexpected scope count"));
    }
    Ok(())
}
