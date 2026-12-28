//! Replay workload exercising `LexicalScopeServicePort` across scope nesting, shadowing, and O(1) queries.

use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId,
    LexicalSymbolLookup, NamespaceId, RefSpec, SemanticAnchorQuery,
};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{ByteSpan, NameText, Offset, SyntaxProperty};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Replay `LexicalScopeServicePort` build + O(1) query + semantic edge resolution.
pub(crate) struct LexicalScopeReplay;

/// Prepared input for one `LexicalScopeReplay` iteration.
pub(crate) struct LexicalScopePrepared<S> {
    /// Lexical scope service bound to the replay's measuring kit.
    service: S,
    /// Identifier name loaded from the fixture input.
    name: Box<str>,
}

/// Expected count of scopes observed by the replay oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LexicalScopeAnswer(usize);

/// Construct a byte span from raw start and end offsets.
fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

impl<S: LexicalScopeServicePort + 'static> ReplayCase<RecordingKit, S> for LexicalScopeReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.lexical_scope");
    type Prepared = LexicalScopePrepared<S>;
    type Expected = LexicalScopeAnswer;
    type Output<'a> = Result<LexicalScopeAnswer, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected_calls =
            capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        if expected_calls != 1_u64 {
            return Err(ReplayError::new(format!(
                "operation expected {expected_calls} calls, capture decoded 1"
            )));
        }
        let name = str::from_utf8(capture.file("input.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        let expected = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: LexicalScopePrepared {
                service: kit,
                name: Box::from(name),
            },
            expected: LexicalScopeAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let ns = NamespaceId(0);
        let name = NameText::from(state.name.as_ref());
        let DeclOutcome::Primary(outer) = state.service.declare(DeclSpec {
            namespace: ns,
            name,
            kind: NameText::from("variable"),
            decl_span: span(4, 9),
            node_span: span(0, 14),
            placement: DeclPlacement::CurrentScope,
        }) else {
            return Err(ReplayError::new("expected outer primary declaration"));
        };
        let child = state.service.push_scope(span(15, 80));
        if state.service.current_scope() != child {
            return Err(ReplayError::new("active scope mismatch"));
        }
        state.service.record_node_scope(span(30, 35));
        let DeclOutcome::Primary(inner) = state.service.declare(DeclSpec {
            namespace: ns,
            name,
            kind: NameText::from("parameter"),
            decl_span: span(20, 25),
            node_span: span(20, 25),
            placement: DeclPlacement::CurrentScope,
        }) else {
            return Err(ReplayError::new("expected inner primary declaration"));
        };
        let resolved = state.service.record_ref(RefSpec {
            namespace: ns,
            name,
            span: span(40, 45),
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        });
        let root = state.service.pop_scope();
        state.service.set_scope(root);
        let depth = state
            .service
            .query(span(40, 45), SyntaxProperty::BindingDepth);
        let anchor = state.service.semantic_anchor(SemanticAnchorQuery {
            span: span(40, 45),
            edge: SemanticEdge::Shadowed,
        });
        let outer_view = state.service.symbol(outer);
        let inner_view = state.service.symbol(inner);
        let syms = state.service.symbol_count();
        let scopes = state.service.scope_count();
        if depth != SyntaxValue::Number(1_i64.into())
            || anchor != AnchorSpan::Found(span(0, 14))
            || !matches!(outer_view, LexicalSymbolLookup::Found(_))
            || !matches!(inner_view, LexicalSymbolLookup::Found(_))
            || !matches!(
                resolved,
                ryo_language::walk::concepts::lexical_scope::schema::SymbolResolution::Symbol(_)
            )
            || syms.0 != 2
            || root != LexicalScopeId(0)
        {
            return Err(ReplayError::new("lexical scope oracle mismatch"));
        }
        Ok(LexicalScopeAnswer(scopes.0))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "scope-count",
            actual
                .map_err(|err| ReplayError::new(err.to_string()))
                .and_then(|got| {
                    if &got == expected {
                        Ok(())
                    } else {
                        Err(ReplayError::new(format!(
                            "expected {} scopes, got {}",
                            expected.0, got.0
                        )))
                    }
                }),
        );
    }
}

impl Counterexample<LexicalScopeReplay> for LexicalScopeAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.0 = self.0.wrapping_add(1);
        Ok(())
    }
}
