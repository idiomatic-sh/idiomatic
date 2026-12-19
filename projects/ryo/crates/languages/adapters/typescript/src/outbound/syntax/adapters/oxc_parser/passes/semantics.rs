//! Lazy `oxc_semantic` binding facts and semantic early-error collection mapped onto finalized
//! `FileColumns` positions.
use super::super::schemas;
use super::super::types::{DraftRedeclaration, DraftReference, FlowDraft, IdentPlace, OxcBuffers};
use super::arena;
use super::projection;
use super::{SemanticState, SyntaxOxcPassReader, VisitorSession};
use crate::domain::bindings::constants::{READ_WRITE, TYPE, VALUE, WRITE};
use crate::domain::file_view::types::{
    DiagnosticMessage, RedeclarationFact, ReferenceFact, ScriptInput, SemanticDiagnostic,
    SemanticFacts,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_semantic::{SemanticBuilder, SemanticBuilderReturn};
use oxc_span::Span;
use ryo_language::ByteSpan;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;

/// Maps an Oxc `IdentifierReference` or `BindingIdentifier` start offset onto its exact `FileColumns`
/// position, disambiguating shorthand properties/specifiers (`{ x }`, `import { x }`, `export { x }`).
fn resolve_ident_position(
    tree: &FileColumns,
    sorted_idents: &[IdentPlace],
    start: Offset,
) -> Option<Position> {
    let lo = sorted_idents.partition_point(|entry| entry.start < start);
    let rest = sorted_idents.get(lo..)?;
    let first = rest.first()?;
    if first.start != start {
        return None;
    }
    if rest.get(1_usize).is_none_or(|next| next.start != start) {
        return Some(first.at);
    }
    let count = rest.iter().take_while(|entry| entry.start == start).count();
    let first_pos = first.at;
    let parent_kind =
        syntax_types::kind_of(Element::from((tree, Element::from((tree, first_pos)).parent)).kind);
    if parent_kind == Kind::Node(Node::ExportSpecifier) {
        Some(first_pos)
    } else {
        rest.get(count - 1_usize).map(|entry| entry.at)
    }
}

impl<'a> Visit<'a> for SemanticState<'_, '_, '_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if let AstKind::IdentifierReference(identifier_ref) = kind
            && let Some(id) = identifier_ref.reference_id.get()
            && let Some(at) = resolve_ident_position(
                self.tree,
                self.sorted_idents,
                Offset::from(identifier_ref.span.start),
            )
        {
            let reference = self.scoping.get_reference(id);
            let flags = NameText::from(match (reference.is_read(), reference.is_write()) {
                (true, true) => READ_WRITE,
                (false, true) => WRITE,
                (true, false) => VALUE,
                (false, false) => TYPE,
            });
            self.out.references.push(ReferenceFact {
                at,
                declaration: projection::declaration_start(self.scoping, id),
                flags,
            });
        }
        if let AstKind::BindingIdentifier(binding) = kind
            && let Some(symbol) = binding.symbol_id.get()
            && self.scoping.symbol_span(symbol) != binding.span
            && let Some(at) = resolve_ident_position(
                self.tree,
                self.sorted_idents,
                Offset::from(binding.span.start),
            )
        {
            self.out.redeclarations.push(RedeclarationFact {
                at,
                first: Offset::from(self.scoping.symbol_span(symbol).start),
            });
        }
    }
}

/// Drafts `SemanticFacts` diagnostics immediately and records `IdentifierReference` and
/// `BindingIdentifier` entries by parser `NodeId` in a single flat pass over `semantic.nodes()`,
/// avoiding recursive AST traversal and `sorted_idents` binary searches.
pub(in super::super) fn draft_semantics_from_nodes(
    readable: NameText<'_>,
    semantic: &SemanticBuilderReturn<'_>,
    draft: &mut FlowDraft,
    out: &mut SemanticFacts,
) {
    out.references.clear();
    out.redeclarations.clear();
    out.diagnostics.clear();
    let readable_bytes = u32::try_from(<&str>::from(readable).len()).unwrap_or(u32::MAX);
    for diagnostic in &semantic.diagnostics {
        let span = diagnostic
            .labels
            .as_slice()
            .first()
            .map_or(Span::new(0_u32, readable_bytes), |label| {
                Span::new(label.offset(), label.offset().saturating_add(label.len()))
            });
        out.diagnostics.push(SemanticDiagnostic {
            span: ByteSpan {
                start: Offset::from(span.start),
                end: Offset::from(span.end),
            },
            message: DiagnosticMessage(diagnostic.to_string()),
        });
    }
    let scoping = semantic.semantic.scoping();
    for node in semantic.semantic.nodes() {
        if let AstKind::IdentifierReference(identifier_ref) = node.kind() {
            if let Some(id) = identifier_ref.reference_id.get() {
                let reference = scoping.get_reference(id);
                let flags = NameText::from(match (reference.is_read(), reference.is_write()) {
                    (true, true) => READ_WRITE,
                    (false, true) => WRITE,
                    (true, false) => VALUE,
                    (false, false) => TYPE,
                });
                draft.references.push(DraftReference {
                    node: node.id(),
                    declaration: projection::declaration_start(scoping, id),
                    flags,
                });
            }
        } else if let AstKind::BindingIdentifier(binding) = node.kind() {
            if let Some(symbol) = binding.symbol_id.get()
                && scoping.symbol_span(symbol) != binding.span
            {
                draft.redeclarations.push(DraftRedeclaration {
                    node: node.id(),
                    first: Offset::from(scoping.symbol_span(symbol).start),
                });
            }
        } else {
            // Other AST kinds carry neither reference nor redeclaration facts.
        }
    }
}

/// The Oxc adapter's semantics pass over one file.
pub(in super::super) trait SemanticAnalysisServicePort {
    /// Extracts `SemanticFacts` from an already-computed `SemanticBuilderReturn`, reusing `sorted_idents`.
    fn populate_semantics(
        &self,
        readable: NameText<'_>,
        program: &Program<'_>,
        semantic: &SemanticBuilderReturn<'_>,
        tree: &FileColumns,
        sorted_idents: &mut Vec<IdentPlace>,
        out: &mut SemanticFacts,
    );

    /// Perform the on-demand standalone semantic pass, including buffers recycling.
    fn semantic_facts(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        buffers: &mut OxcBuffers,
        out: &mut SemanticFacts,
    );
}

impl<I: Instruments, T: Trees> SemanticAnalysisServicePort for SyntaxOxcPassReader<'_, I, T>
where
    Self: VisitorSession,
{
    fn populate_semantics(
        &self,
        readable: NameText<'_>,
        program: &Program<'_>,
        semantic: &SemanticBuilderReturn<'_>,
        tree: &FileColumns,
        sorted_idents: &mut Vec<IdentPlace>,
        out: &mut SemanticFacts,
    ) {
        out.references.clear();
        out.redeclarations.clear();
        out.diagnostics.clear();
        let readable_bytes = u32::try_from(<&str>::from(readable).len()).unwrap_or(u32::MAX);
        for diagnostic in &semantic.diagnostics {
            let span = diagnostic
                .labels
                .as_slice()
                .first()
                .map_or(Span::new(0_u32, readable_bytes), |label| {
                    Span::new(label.offset(), label.offset().saturating_add(label.len()))
                });
            out.diagnostics.push(SemanticDiagnostic {
                span: ByteSpan {
                    start: Offset::from(span.start),
                    end: Offset::from(span.end),
                },
                message: DiagnosticMessage(diagnostic.to_string()),
            });
        }
        sorted_idents.clear();
        let id_positions = &tree[syntax_types::kind_bits(Kind::Node(Node::Identifier))];
        let jsx_positions = &tree[syntax_types::kind_bits(Kind::Node(Node::JSXIdentifier))];
        let needed = id_positions.len().saturating_add(jsx_positions.len());
        if sorted_idents.capacity() < needed {
            sorted_idents.reserve(needed);
        }
        let mut prev_start = Offset::from(0_u32);
        let mut sorted = true;
        for &at in id_positions.iter().chain(jsx_positions.iter()) {
            let start = Element::from((tree, at)).span.start;
            if !sorted_idents.is_empty() && start < prev_start {
                sorted = false;
            }
            prev_start = start;
            sorted_idents.push(IdentPlace { start, at });
        }
        // Stable sort preserves exact preorder ties for shorthand properties and specifiers.
        if !sorted {
            sorted_idents.sort_by_key(|entry| entry.start);
        }
        let scoping = semantic.semantic.scoping();
        let nodes = semantic.semantic.nodes();
        if nodes.is_empty() {
            let mut visitor = <Self as VisitorSession>::Semantic::from((
                tree,
                sorted_idents.as_slice(),
                scoping,
                out,
            ));
            visitor.visit_program(program);
        } else {
            for node in nodes {
                if let AstKind::IdentifierReference(identifier_ref) = node.kind() {
                    if let Some(id) = identifier_ref.reference_id.get()
                        && let Some(at) = resolve_ident_position(
                            tree,
                            sorted_idents,
                            Offset::from(identifier_ref.span.start),
                        )
                    {
                        let reference = scoping.get_reference(id);
                        let flags =
                            NameText::from(match (reference.is_read(), reference.is_write()) {
                                (true, true) => READ_WRITE,
                                (false, true) => WRITE,
                                (true, false) => VALUE,
                                (false, false) => TYPE,
                            });
                        out.references.push(ReferenceFact {
                            at,
                            declaration: projection::declaration_start(scoping, id),
                            flags,
                        });
                    }
                } else if let AstKind::BindingIdentifier(binding) = node.kind()
                    && let Some(symbol) = binding.symbol_id.get()
                    && scoping.symbol_span(symbol) != binding.span
                    && let Some(at) = resolve_ident_position(
                        tree,
                        sorted_idents,
                        Offset::from(binding.span.start),
                    )
                {
                    out.redeclarations.push(RedeclarationFact {
                        at,
                        first: Offset::from(scoping.symbol_span(symbol).start),
                    });
                } else {
                    // Other AST kinds carry neither reference nor redeclaration facts.
                }
            }
        }
        out.references.sort_unstable_by_key(|entry| entry.at);
        out.redeclarations.sort_unstable_by_key(|entry| entry.at);
    }

    fn semantic_facts(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        buffers: &mut OxcBuffers,
        out: &mut SemanticFacts,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcPassReader.semantic_facts)
        )));
        let allocator = arena::take_allocator(buffers);
        let readable = self.source.readable_text(script.text).0;
        let source_str = <&str>::from(readable);
        let source_type = schemas::source_type_of(script.dialect);
        let parsed = Parser::new(&allocator, source_str, source_type)
            .with_options(schemas::parse_options())
            .parse();
        let semantic = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(false)
            .with_cfg(false)
            .build(&parsed.program);
        self.populate_semantics(
            readable,
            &parsed.program,
            &semantic,
            tree,
            &mut buffers.sorted_idents,
            out,
        );
        drop(semantic);
        drop(parsed);
        arena::return_allocator(buffers, allocator);
        arena::clear_and_shrink_sorted_idents(buffers);
        self.instruments.leave(mark, &[]);
    }
}
