//! Binding facts use the same Oxc ids as the control-flow graph.
use super::super::types::NodeProjection;
use super::SyntaxOxcPassReader;
use crate::domain::bindings::constants::{READ_WRITE, TYPE, VALUE, WRITE};
use crate::domain::file_view::types::{
    DiagnosticMessage, RedeclarationFact, ReferenceFact, SemanticDiagnostic, SemanticFacts,
};
use oxc_ast::AstKind;
use oxc_semantic::SemanticBuilderReturn;
use oxc_span::Span;
use ryo_language::{ByteSpan, Instruments, Offset, PointName};

/// Read semantic facts from the current program.
pub(in super::super) trait SemanticFactsServicePort {
    /// Resolve references, redeclarations and early errors for the current program.
    fn semantic_facts(
        &self,
        semantic: &SemanticBuilderReturn<'_>,
        positions: &[NodeProjection],
        out: &mut SemanticFacts,
    );
}

impl<I: Instruments, T, L> SemanticFactsServicePort for SyntaxOxcPassReader<'_, I, T, L> {
    fn semantic_facts(
        &self,
        semantic: &SemanticBuilderReturn<'_>,
        positions: &[NodeProjection],
        out: &mut SemanticFacts,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcPassReader.semantic_facts)
        )));
        let readable = u32::try_from(semantic.semantic.source_text().len()).unwrap_or(u32::MAX);
        for diagnostic in &semantic.diagnostics {
            let span = diagnostic
                .labels
                .as_slice()
                .first()
                .map_or(Span::new(0, readable), |label| {
                    Span::new(label.offset(), label.offset().saturating_add(label.len()))
                });
            out.diagnostics.push(SemanticDiagnostic {
                span: ByteSpan {
                    start: span.start.into(),
                    end: span.end.into(),
                },
                message: DiagnosticMessage(diagnostic.to_string()),
            });
        }
        let scoping = semantic.semantic.scoping();
        for (node, position) in semantic.semantic.nodes().iter().zip(positions) {
            let NodeProjection::Written(at) = *position else {
                continue;
            };
            if let AstKind::IdentifierReference(ident) = node.kind()
                && let Some(id) = ident.reference_id.get()
            {
                let reference = scoping.get_reference(id);
                let flags = match (reference.is_read(), reference.is_write()) {
                    (true, true) => READ_WRITE,
                    (false, true) => WRITE,
                    (true, false) => VALUE,
                    (false, false) => TYPE,
                };
                out.references.push(ReferenceFact {
                    at,
                    declaration: reference
                        .symbol_id()
                        .map(|symbol| Offset::from(scoping.symbol_span(symbol).start)),
                    flags: flags.into(),
                });
            }
            if let AstKind::BindingIdentifier(binding) = node.kind()
                && let Some(symbol) = binding.symbol_id.get()
                && scoping.symbol_span(symbol) != binding.span
            {
                out.redeclarations.push(RedeclarationFact {
                    at,
                    first: scoping.symbol_span(symbol).start.into(),
                });
            }
        }
        out.references.sort_unstable_by_key(|entry| entry.at);
        out.redeclarations.sort_unstable_by_key(|entry| entry.at);
        self.instruments.leave(mark, &[]);
    }
}
