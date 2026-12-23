//! Binding facts use the same Oxc ids as the control-flow graph.
use super::super::schemas;
use super::super::types::NodeMapping;
use super::super::types::NodeProjection;
use super::SyntaxOxcPassReader;
use crate::domain::bindings::constants::{READ_WRITE, TYPE, VALUE, WRITE};
use crate::domain::file_view::types::{
    DiagnosticMessage, RedeclarationFact, ReferenceFact, SemanticDiagnostic, SemanticFacts,
};
use crate::domain::packages::constants::EMPTY;
use oxc_ast::AstKind;
use oxc_semantic::SemanticBuilderReturn;
use oxc_semantic::{AstNodes, Semantic};
use oxc_span::GetSpan as _;
use oxc_span::Span;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowSite};
use ryo_language::{ByteSpan, Instruments, Offset, PointName};
use ryo_language::{Count, Flag};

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
/// Keep the syntax closure of the requested graph entries. Selectors can
/// descend from any instruction or inspect the parent of a block member.
/// Preserve source order and rewrite cloned cleanup blocks with the same map.
pub(super) fn project_sites(
    semantic: &Semantic<'_>,
    output: &mut FileFlow,
    mut pending: Vec<Count>,
    origins: &[Count],
) -> Result<(), WalkError> {
    let nodes = semantic.nodes();
    let native = output
        .blocks
        .len()
        .checked_sub(origins.len())
        .ok_or(WalkError::Library)?;
    let mut occupied = vec![Flag::Lowered; native];
    for node in nodes.iter() {
        let block = nodes.cfg_id(node.id()).index();
        *occupied.get_mut(block).ok_or(WalkError::Library)? = Flag::Raised;
    }
    let mut reached = vec![Flag::Lowered; output.blocks.len()];
    let mut subtree = vec![Flag::Lowered; nodes.len()];
    while let Some(index) = pending.pop() {
        if std::mem::replace(
            reached.get_mut(index.0).ok_or(WalkError::Library)?,
            Flag::Raised,
        ) == Flag::Raised
        {
            continue;
        }
        let block = output.blocks.get(index.0).ok_or(WalkError::Library)?;
        pending.extend(block.edges.iter().map(|edge| edge.1));
        // Copies of a cleanup retain the native block as the operand origin.
        if let Some(copy) = index.0.checked_sub(native) {
            let origin = origins.get(copy).ok_or(WalkError::Library)?;
            if *occupied.get(origin.0).ok_or(WalkError::Library)? == Flag::Raised {
                pending.push(*origin);
            }
        }
        for id in &block.instructions {
            *subtree.get_mut(id.0).ok_or(WalkError::Library)? = Flag::Raised;
        }
    }
    let keep = retained_sites(nodes, &reached, &mut subtree)?;
    // Native ids are in preorder. Only retained ids need an output position,
    // and every retained parent precedes its children.
    let positions: Vec<_> = keep
        .iter()
        .enumerate()
        .filter_map(|(id, kept)| (*kept == Flag::Raised).then_some(id))
        .collect();
    output.sites.reserve_exact(positions.len());
    let position = |id| {
        positions
            .binary_search(&id)
            .map(Count)
            .map_err(|_error| WalkError::Library)
    };
    for (node, retained) in nodes.iter().zip(&keep) {
        if *retained == Flag::Lowered {
            continue;
        }
        let block = nodes.cfg_id(node.id()).index();
        let members = &mut output
            .blocks
            .get_mut(block)
            .ok_or(WalkError::Library)?
            .members;
        let index = Count(members.len());
        members.push(output.sites.len().into());
        output.sites.push(FlowSite {
            operator: if let AstKind::LogicalExpression(expr) = node.kind() {
                expr.operator.as_str()
            } else if let AstKind::BinaryExpression(expr) = node.kind() {
                expr.operator.as_str()
            } else {
                EMPTY
            },
            span: ByteSpan {
                start: node.span().start.into(),
                end: node.span().end.into(),
            },
            kind: match schemas::node_kind(node.kind()) {
                NodeMapping::Emit(it) => it.into(),
                NodeMapping::Transparent => EMPTY,
            },
            parent: position(nodes.parent_id(node.id()).index())?,
            block: block.into(),
            ordinal: index,
        });
    }
    let (originals, copies) = output.blocks.split_at_mut(native);
    for (block, origin) in copies.iter_mut().zip(origins) {
        let source = originals.get(origin.0).ok_or(WalkError::Library)?;
        block.members.clone_from(&source.members);
    }
    for (block, live) in output.blocks.iter_mut().zip(reached) {
        if live == Flag::Lowered {
            block.instructions.clear();
        }
        for id in &mut block.instructions {
            *id = position(id.0)?;
        }
    }
    Ok(())
}

/// Preserve each instruction subtree and all ancestors needed by selectors.
fn retained_sites(
    nodes: &AstNodes<'_>,
    reached: &[Flag],
    subtree: &mut [Flag],
) -> Result<Vec<Flag>, WalkError> {
    let mut keep = vec![Flag::Lowered; nodes.len()];
    for node in nodes.iter() {
        let id = node.id().index();
        let parent = nodes.parent_id(node.id()).index();
        if *subtree.get(parent).ok_or(WalkError::Library)? == Flag::Raised {
            *subtree.get_mut(id).ok_or(WalkError::Library)? = Flag::Raised;
        }
        let block = nodes.cfg_id(node.id()).index();
        if *reached.get(block).ok_or(WalkError::Library)? == Flag::Raised
            || *subtree.get(id).ok_or(WalkError::Library)? == Flag::Raised
        {
            *keep.get_mut(id).ok_or(WalkError::Library)? = Flag::Raised;
        }
        if *keep.get(id).ok_or(WalkError::Library)? == Flag::Raised {
            let mut ancestor = nodes.parent_id(node.id());
            while std::mem::replace(
                keep.get_mut(ancestor.index()).ok_or(WalkError::Library)?,
                Flag::Raised,
            ) == Flag::Lowered
            {
                ancestor = nodes.parent_id(ancestor);
            }
        }
    }
    Ok(keep)
}
