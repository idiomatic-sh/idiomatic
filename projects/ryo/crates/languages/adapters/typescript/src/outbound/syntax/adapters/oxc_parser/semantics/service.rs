//! Lazy `oxc_semantic` binding facts and semantic early-error collection mapped onto finalized
//! `FileTree` positions.

use super::super::arena::scratch::ArenaScratch as _;
use super::super::schemas::{parse_options, source_type_of};
use super::super::types::{
    DraftRedeclaration, DraftReference, FlowDraft, IdentPlace, OxcWalkScratch,
};
use crate::domain::bindings::constants::{READ_WRITE, TYPE, VALUE, WRITE};
use crate::domain::file_view::types::{
    DiagnosticMessage, RedeclarationFact, ReferenceFact, SemanticDiagnostic, SemanticFacts,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_of};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::outbound::syntax::types::SyntaxSource;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_semantic::{ReferenceId, Scoping, SemanticBuilderReturn};
use oxc_span::Span;
use ryo_language::{ByteSlice, ByteSpan, FileTree, NameText, Offset, Position, TreeRead as _};

/// Maps an Oxc `IdentifierReference` or `BindingIdentifier` start offset onto its exact `FileTree`
/// position, disambiguating shorthand properties/specifiers (`{ x }`, `import { x }`, `export { x }`).
fn resolve_ident_position(
    tree: &FileTree<impl ryo_language::Instruments>,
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
    let parent_kind = kind_of(tree.kind_of(tree.parent_of(first_pos)));
    if parent_kind == Kind::Node(Node::ExportSpecifier) {
        Some(first_pos)
    } else {
        rest.get(count - 1_usize).map(|entry| entry.at)
    }
}

/// AST visitor collecting lazy `ReferenceFact` and `RedeclarationFact` entries from `Scoping`.
struct SemanticCollector<'s, 't, 'out, I> {
    /// Finalized file tree for shorthand disambiguation.
    tree: &'t FileTree<I>,
    /// All `Node::Identifier` and `Node::JSXIdentifier` positions sorted stably by `span.start`.
    sorted_idents: &'t [IdentPlace],
    /// Computed `oxc_semantic::Scoping`.
    scoping: &'s Scoping,
    /// Output semantic facts container.
    out: &'out mut SemanticFacts,
}

impl<'a, I: ryo_language::Instruments> Visit<'a> for SemanticCollector<'_, '_, '_, I> {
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
                declaration: declaration_start(self.scoping, id),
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

/// Where the name the reference `id` resolves to is first declared.
fn declaration_start(scoping: &Scoping, id: ReferenceId) -> Option<Offset> {
    scoping
        .get_reference(id)
        .symbol_id()
        .map(|symbol| Offset::from(scoping.symbol_span(symbol).start))
}

/// The Oxc adapter's semantics pass over one file.
pub(crate) trait SemanticAnalysis {
    /// Perform the on-demand standalone semantic pass, including scratch recycling.
    fn semantic_facts(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree<impl ryo_language::Instruments>,
        scratch: &mut OxcWalkScratch,
        out: &mut SemanticFacts,
    );
}

impl<I: ryo_language::Instruments, T: ryo_language::Trees> SemanticAnalysis
    for SemanticsService<I, T>
{
    fn semantic_facts(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree<impl ryo_language::Instruments>,
        scratch: &mut OxcWalkScratch,
        out: &mut SemanticFacts,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OxcPasses.semantic_facts)
            )));
        let allocator = scratch.take_allocator();
        self.collect_semantics(
            self.trees.readable_text(ByteSlice::from(text.0)).0,
            dialect,
            tree,
            &allocator,
            &mut scratch.sorted_idents,
            out,
        );
        scratch.return_allocator(allocator);
        scratch.clear_and_shrink_sorted_idents();
        self.instruments.leave(mark, &[]);
    }
}

/// The semantics pass bound to the provider's selected instruments and collaborators.
#[derive(Clone, Debug)]
pub(crate) struct SemanticsService<I, T> {
    /// Records this pass on the linked kit.
    instruments: I,
    /// Reads the valid UTF-8 prefix.
    trees: std::sync::Arc<T>,
}

impl<I, T> SemanticsService<I, T>
where
    I: ryo_language::Instruments,
{
    /// Bind the pass once at the provider root.
    pub(crate) const fn new(instruments: I, trees: std::sync::Arc<T>) -> Self {
        Self { instruments, trees }
    }
}

/// Reuse binding information produced during a flow analysis.
pub(crate) trait FlowBindings {
    /// Drafts `SemanticFacts` diagnostics immediately and records `IdentifierReference` and
    /// `BindingIdentifier` entries by parser `NodeId` in a single flat pass over `semantic.nodes()`,
    /// avoiding recursive AST traversal and `sorted_idents` binary searches.
    fn draft_semantics_from_nodes(
        &self,
        readable: NameText<'_>,
        semantic: &SemanticBuilderReturn<'_>,
        draft: &mut FlowDraft,
        out: &mut SemanticFacts,
    );
    /// Extracts `SemanticFacts` from an already-computed `SemanticBuilderReturn`, reusing `sorted_idents`.
    fn populate_semantics_from_return(
        &self,
        readable: NameText<'_>,
        program: &Program<'_>,
        semantic: &SemanticBuilderReturn<'_>,
        tree: &FileTree<impl ryo_language::Instruments>,
        sorted_idents: &mut Vec<IdentPlace>,
        out: &mut SemanticFacts,
    );
    /// Lazily computes `oxc_semantic` binding facts and semantic early errors without CFG construction.
    fn collect_semantics(
        &self,
        readable: NameText<'_>,
        dialect: Dialect,
        tree: &FileTree<impl ryo_language::Instruments>,
        allocator: &Allocator,
        sorted_idents: &mut Vec<IdentPlace>,
        out: &mut SemanticFacts,
    );
}

impl<I: ryo_language::Instruments, T> FlowBindings for SemanticsService<I, T> {
    /// Drafts `SemanticFacts` diagnostics immediately and records `IdentifierReference` and
    /// `BindingIdentifier` entries by parser `NodeId` in a single flat pass over `semantic.nodes()`,
    /// avoiding recursive AST traversal and `sorted_idents` binary searches.
    fn draft_semantics_from_nodes(
        &self,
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
                        declaration: declaration_start(scoping, id),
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
    fn populate_semantics_from_return(
        &self,
        readable: NameText<'_>,
        program: &Program<'_>,
        semantic: &SemanticBuilderReturn<'_>,
        tree: &FileTree<impl ryo_language::Instruments>,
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
        let id_positions = tree.ids_of_kind(kind_bits(Kind::Node(Node::Identifier)));
        let jsx_positions = tree.ids_of_kind(kind_bits(Kind::Node(Node::JSXIdentifier)));
        let needed = id_positions.len().saturating_add(jsx_positions.len());
        if sorted_idents.capacity() < needed {
            sorted_idents.reserve(needed);
        }
        for &at in id_positions.iter().chain(jsx_positions.iter()) {
            sorted_idents.push(IdentPlace {
                start: tree.span_of(at).start,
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
    fn collect_semantics(
        &self,
        readable: NameText<'_>,
        dialect: Dialect,
        tree: &FileTree<impl ryo_language::Instruments>,
        allocator: &Allocator,
        sorted_idents: &mut Vec<IdentPlace>,
        out: &mut SemanticFacts,
    ) {
        let source_str = <&str>::from(readable);
        let source_type = source_type_of(dialect);
        let parsed = Parser::new(allocator, source_str, source_type)
            .with_options(parse_options())
            .parse();
        let semantic = oxc_semantic::SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(false)
            .with_cfg(false)
            .build(&parsed.program);
        self.populate_semantics_from_return(
            readable,
            &parsed.program,
            &semantic,
            tree,
            sorted_idents,
            out,
        );
    }
}
