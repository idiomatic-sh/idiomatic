//! Lazy `oxc_semantic` binding facts and semantic early-error collection mapped onto finalized
//! `FileColumns` positions.
use super::super::schemas;
use super::super::types::{DraftRedeclaration, DraftReference, FlowDraft, IdentPlace, OxcBuffers};
use super::SyntaxOxcPassReader;
use super::arena;
use super::projection;
use crate::domain::bindings::constants::{READ_WRITE, TYPE, VALUE, WRITE};
use crate::domain::file_view::types::{
    DiagnosticMessage, RedeclarationFact, ReferenceFact, ScriptInput, SemanticDiagnostic,
    SemanticFacts,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_semantic::{Scoping, SemanticBuilder, SemanticBuilderReturn};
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
    let count = rest.partition_point(|entry| entry.start == start);
    if count == 0_usize {
        return None;
    }
    if count == 1_usize {
        return rest.first().map(|entry| entry.at);
    }
    let first_pos = rest.first()?.at;
    let parent_kind =
        syntax_types::kind_of(Element::from((tree, Element::from((tree, first_pos)).parent)).kind);
    if parent_kind == Kind::Node(Node::ExportSpecifier) {
        Some(first_pos)
    } else {
        rest.get(count - 1_usize).map(|entry| entry.at)
    }
}

/// AST visitor collecting lazy `ReferenceFact` and `RedeclarationFact` entries from `Scoping`.
struct SemanticCollector<'s, 't, 'out> {
    /// Finalized file tree for shorthand disambiguation.
    tree: &'t FileColumns,
    /// All `Node::Identifier` and `Node::JSXIdentifier` positions sorted stably by `span.start`.
    sorted_idents: &'t [IdentPlace],
    /// Computed `oxc_semantic::Scoping`.
    scoping: &'s Scoping,
    /// Output semantic facts container.
    out: &'out mut SemanticFacts,
}

impl<'a> Visit<'a> for SemanticCollector<'_, '_, '_> {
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

/// Extracts `SemanticFacts` from an already-computed `SemanticBuilderReturn`, reusing `sorted_idents`.
pub(in super::super) fn populate_semantics_from_return(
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
    for &at in id_positions.iter().chain(jsx_positions.iter()) {
        sorted_idents.push(IdentPlace {
            start: Element::from((tree, at)).span.start,
            at,
        });
    }
    // Stable sort preserves exact preorder ties for shorthand properties and specifiers.
    sorted_idents.sort_by_key(|entry| entry.start);
    let scoping = semantic.semantic.scoping();
    let mut collector = SemanticCollector {
        tree,
        sorted_idents,
        scoping,
        out,
    };
    collector.visit_program(program);
    out.references.sort_unstable_by_key(|entry| entry.at);
    out.redeclarations.sort_unstable_by_key(|entry| entry.at);
}

/// Lazily computes `oxc_semantic` binding facts and semantic early errors without CFG construction.
pub(in super::super) fn collect_semantics(
    readable: NameText<'_>,
    script: ScriptInput<'_>,
    tree: &FileColumns,
    allocator: &Allocator,
    sorted_idents: &mut Vec<IdentPlace>,
    out: &mut SemanticFacts,
) {
    let source_str = <&str>::from(readable);
    let source_type = schemas::source_type_of(script.dialect);
    let parsed = Parser::new(allocator, source_str, source_type)
        .with_options(schemas::parse_options())
        .parse();
    let semantic = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_build_nodes(false)
        .with_cfg(false)
        .build(&parsed.program);
    populate_semantics_from_return(
        readable,
        &parsed.program,
        &semantic,
        tree,
        sorted_idents,
        out,
    );
}

/// The Oxc adapter's semantics pass over one file.
pub(in super::super) trait SemanticAnalysisServicePort {
    /// Perform the on-demand standalone semantic pass, including buffers recycling.
    fn semantic_facts(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        buffers: &mut OxcBuffers,
        out: &mut SemanticFacts,
    );
}

impl<I: Instruments, T: Trees> SemanticAnalysisServicePort for SyntaxOxcPassReader<'_, I, T> {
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
        collect_semantics(
            self.source.readable_text(script.text).0,
            script,
            tree,
            &allocator,
            &mut buffers.sorted_idents,
            out,
        );
        arena::return_allocator(buffers, allocator);
        arena::clear_and_shrink_sorted_idents(buffers);
        self.instruments.leave(mark, &[]);
    }
}
