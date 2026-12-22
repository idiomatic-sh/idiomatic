//! Write Ruff nodes in preorder, then project requested tokens from the same live parse.
use super::super::constants::{ELSE_WITHOUT_EXCEPT, ELSE_WITHOUT_EXCEPT_CODE};
use super::super::schemas;
use super::super::types::{
    ByteIndex, Depth, FieldSlotIndex, FutureAnnotations, OpenWalked, ParserRefusal, Said, Strings,
    WalkInput, WalkState,
};
use super::future;
use super::lexical;
use super::{RuffPasses, RuffReader};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::{InterpolationServicePort as _, NodeServicePort};
use crate::domain::node::types::ChildFields;
use crate::domain::node::types::{AnnotationSeed, Placed, StringSite};
use crate::domain::node::types::{TypedNodes, WalkBuffers};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_DISABLED,
    MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::token::Token;
use ruff_python_ast::visitor::source_order;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{
    AnyNodeRef, Expr, HasNodeIndex as _, InterpolatedStringElement, Mod, NodeIndex,
};
use ruff_python_parser::Parsed;
use ruff_text_size::{Ranged as _, TextSize};
use ryo_language::DiagnosticMetadata;
use ryo_language::DiagnosticPhase;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TreeImpact;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::types::FieldRequest;
use ryo_language::{ByteSpan, ChildOrdinal, TokenDemand, TokenProjection, TokenText};

/// Where an offset the library gives is in the text being walked, which starts at `origin` among the library's offsets.
fn placed(origin: Offset, at: TextSize) -> Offset {
    Offset::from(at.to_u32().saturating_sub(u32::from(origin)))
}

impl<Tree: TreeRead, I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, H>
    RuffReader<'_, RuffPasses<I, N, G>, Tree, H, WalkState<'_, '_>>
{
    /// Merge Ruff's ordered tokens with the semantic node index from this visit. A boundary
    /// either opens the next child or closes its parent. Gaps stop at both kinds of boundary.
    pub(super) fn project_tokens(&mut self, first: Position, root: Position, tokens: &[Token]) {
        let state = &mut self.state;
        let nodes = &self.config.nodes;
        let typed = &state.nodes;
        let base = usize::from(nodes.index_of(first));
        let mut parent = first;
        let mut next = u32::from(first) + 1;
        let mut ordinal = 0_u32;
        let mut written = Offset::from(0);
        let mut remaining = tokens.iter().peekable();
        let projections = std::iter::from_fn(|| {
            loop {
                let index = usize::from(nodes.index_of(parent));
                let node = *typed.get(index - base)?;
                let end = if parent == first {
                    state.length
                } else {
                    placed(state.origin, node.end())
                };
                let opening = next < u32::from(*state.buffers.ends.get(index)?);
                let boundary = if opening {
                    let child =
                        typed.get(usize::from(nodes.index_of(Position::from(next))) - base)?;
                    placed(state.origin, child.start())
                } else {
                    end
                };
                let start = remaining.peek().map_or(state.length, |lookahead| {
                    placed(state.origin, lookahead.start())
                });
                let gap_end = start.min(boundary);
                let (kind, field, to) = if written < gap_end {
                    (Kind::Extra(Extra::Whitespace), Field::None, gap_end)
                } else if let Some(token) = remaining.next_if(|token| {
                    // A zero-width token on the closing edge belongs outside this node.
                    if opening {
                        placed(state.origin, token.end()) <= boundary
                            && (!token.range().is_empty() || start != end)
                    } else {
                        parent == first || (start < end && placed(state.origin, token.end()) <= end)
                    }
                }) {
                    let kind = schemas::token_kind(token.kind());
                    let field = match (state.emit_fields, kind) {
                        (FieldRequest::Wanted, Kind::Token(named)) => {
                            nodes.token_field(node, token.kind(), named)
                        }
                        (FieldRequest::Unwanted, _)
                        | (FieldRequest::Wanted, Kind::Node(_) | Kind::Extra(_)) => Field::None,
                    };
                    (kind, field, placed(state.origin, token.end()).max(written))
                } else {
                    if opening {
                        state.buffers.ordinals.push(ChildOrdinal::from(ordinal + 1));
                        parent = Position::from(next);
                        next += 1;
                        ordinal = 0;
                    } else {
                        ordinal = u32::from(state.buffers.ordinals.pop()?);
                        parent = *state.buffers.parents.get(index)?;
                    }
                    continue;
                };
                let span = ByteSpan {
                    start: written,
                    end: to,
                };
                written = to;
                let projection = TokenProjection {
                    parent: Position::from(
                        u32::from(root) + (u32::from(parent) - u32::from(first)),
                    ),
                    ordinal: ChildOrdinal::from(ordinal),
                    kind: syntax_types::kind_bits(kind),
                    field: nodes.field_code(field),
                    span,
                    text: TokenText::AsWritten,
                };
                ordinal += 1;
                return Some(projection);
            }
        });
        let _mixed = self.builder.materialize_tokens(projections);
    }
}

impl<'t, Tree: TreeRead, I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, H>
    RuffReader<'_, RuffPasses<I, N, G>, Tree, H, WalkState<'_, 't>>
{
    /// The field `node` fills under the innermost open node, as that node's typed fields say it; none under no node. Children open
    /// in the order their fields were read, so the next field is tried first.
    fn field_of(&mut self, node: AnyNodeRef<'t>) -> Field {
        let Some(open) = self.state.open.last_mut() else {
            // The root of an expression read in a string is the `value` of the string that holds it: the host's role for embedded content.
            return if self.state.host.is_some() {
                Field::Value
            } else {
                Field::None
            };
        };
        let own = self.state.fields.get(open.from.0..).unwrap_or_default();
        let next = open.next.0.saturating_sub(open.from.0);
        let same_node = |candidate: AnyNodeRef<'t>| {
            candidate.range() == node.range() && candidate.kind() == node.kind()
        };
        let found = match own.get(next) {
            Some(candidate) if same_node(candidate.child) => Some(next),
            Some(_) | None => own.iter().position(|each| same_node(each.child)),
        };
        let Some(place) = found else {
            return Field::None;
        };
        open.next = FieldSlotIndex(open.from.0 + place + 1);
        own.get(place).map_or(Field::None, |each| each.field)
    }

    /// Records module-level future-annotation and declaration properties on the open module node.
    fn write_module_properties(&mut self) {
        self.builder.node_property(
            MODULE_FUTURE_ANNOTATIONS,
            NameText::from(if self.state.future_annotations.0 {
                MODULE_FUTURE_ANNOTATIONS_ENABLED
            } else {
                MODULE_FUTURE_ANNOTATIONS_DISABLED
            }),
        );
        self.builder.node_property(
            crate::domain::syntax::constants::MODULE_ANNOTATION_TIMING,
            future::annotation_timing(self.state.annotations_deferred),
        );
        self.builder.node_property(
            crate::domain::syntax::constants::MODULE_ANNOTATED_DECLARATIONS,
            future::declarations_text(self.state.declarations),
        );
    }

    /// Records parser refusals for constructs Ruff accepts that `CPython` rejects.
    fn record_refusals(&mut self, node: AnyNodeRef<'t>) {
        if let AnyNodeRef::StmtTry(statement) = node
            && let Some(refusal_at) =
                future::else_without_except(statement, self.state.parsed_tokens)
        {
            self.state.refused.push(ParserRefusal {
                at: refusal_at,
                said: Said(ELSE_WITHOUT_EXCEPT.to_owned()),
                metadata: DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: ELSE_WITHOUT_EXCEPT_CODE,
                },
            });
        }
        if let AnyNodeRef::StmtImportFrom(statement) = node {
            self.state
                .refused
                .extend(future::unknown_futures(statement));
        }
    }
}

impl<'t, Tree: TreeRead, I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, H>
    SourceOrderVisitor<'t> for RuffReader<'_, RuffPasses<I, N, G>, Tree, H, WalkState<'_, 't>>
{
    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        let nodes = &self.config.nodes;
        G::Traversal::from((nodes, self)).visit_element(interpolated_string_element);
    }

    fn visit_annotation(&mut self, expr: &'t Expr) {
        self.state.annotating.0 += 1;
        source_order::walk_annotation(self, expr);
        self.state.annotating.0 = self.state.annotating.0.saturating_sub(1);
    }

    fn enter_node(&mut self, node: AnyNodeRef<'t>) -> TraversalSignal {
        let root = self.state.open.is_empty();
        let start = if root {
            Offset::from(0)
        } else {
            placed(self.state.origin, node.start())
        };
        if self.state.demand == TokenDemand::WithTokens {
            self.state.nodes.push(node);
        }
        let field = if self.state.emit_fields == FieldRequest::Wanted {
            self.field_of(node)
        } else {
            Field::None
        };
        let parent = self.state.open.last().map(|open| open.node);
        let strings = self
            .state
            .strings
            .last()
            .copied()
            .unwrap_or(Strings::Formatted);
        // The id the table gives the node as it opens: the walk keeps it in the library's own node index.
        let id = u32::try_from(self.state.buffers.parents.len()).unwrap_or(u32::MAX);
        node.node_index().set(NodeIndex::from(id));
        let field_code = self.config.nodes.field_code(field);
        self.builder.enter_node(
            syntax_types::kind_bits(schemas::concrete_node_kind(node, strings)),
            field_code,
            start,
        );
        if matches!(node, AnyNodeRef::ModModule(_)) {
            self.write_module_properties();
        }
        let at = Position::from(id);
        // The root of a file is its own parent; the root of a string's expression has the string for its parent.
        self.state.buffers.parents.push(
            self.state
                .open
                .last()
                .map_or_else(|| self.state.host.unwrap_or(at), |open| open.at),
        );
        if matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            self.state.buffers.strings.push(StringSite {
                at,
                seed: if self.state.annotating.0 > 0 {
                    AnnotationSeed::Annotation
                } else {
                    AnnotationSeed::Candidate
                },
            });
        } else if matches!(node, AnyNodeRef::Alias(_)) {
            self.state.buffers.imports.push(at);
        } else {
            // No other node is kept apart for the reader of the tree.
        }
        self.state
            .buffers
            .ends
            .push(Position::from(id.saturating_add(1)));
        let from = FieldSlotIndex(self.state.fields.len());
        if self.state.emit_fields == FieldRequest::Wanted {
            self.config.node_fields.child_fields(
                Placed {
                    node,
                    field,
                    parent,
                },
                &mut self.state.fields,
            );
        }
        self.state.open.push(OpenWalked {
            node,
            at,
            from,
            next: from,
        });
        if let Some(opened) = lexical::opens(node.kind()) {
            self.state.strings.push(opened);
        }
        self.record_refusals(node);
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, node: AnyNodeRef<'t>) {
        if lexical::opens(node.kind()).is_some() {
            let _: Option<Strings> = self.state.strings.pop();
        }
        let end = if self.state.open.len() == 1 {
            self.state.length
        } else {
            placed(self.state.origin, node.end())
        };
        if let Some(open) = self.state.open.pop() {
            self.state.fields.truncate(open.from.0);
            let after =
                Position::from(u32::try_from(self.state.buffers.parents.len()).unwrap_or(u32::MAX));
            if let Some(subtree_end) = self
                .state
                .buffers
                .ends
                .get_mut(usize::from(self.config.nodes.index_of(open.at)))
            {
                *subtree_end = after;
            }
        }
        self.builder.leave_node(end);
    }
}

/// Emits a parsed module into the native file tree.
pub(super) trait ModuleWriterServicePort {
    /// Write one module and return additional parser refusals.
    fn write_module(
        &mut self,
        parsed: &Parsed<Mod>,
        input: &WalkInput<'_>,
        future: FutureAnnotations,
        buffers: &mut WalkBuffers,
    ) -> Vec<ParserRefusal>;
}

impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> ModuleWriterServicePort for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn write_module(
        &mut self,
        parsed: &Parsed<Mod>,
        input: &WalkInput<'_>,
        future: FutureAnnotations,
        buffers: &mut WalkBuffers,
    ) -> Vec<ParserRefusal> {
        buffers.parents.clear();
        buffers.ends.clear();
        buffers.strings.clear();
        buffers.imports.clear();
        buffers.segments.clear();
        buffers.ordinals.clear();
        buffers.hosts.0.clear();
        let fields_capacity = if input.emit_fields == FieldRequest::Wanted {
            64_usize
        } else {
            0_usize
        };
        let kit = &self.config.instruments;
        let mark = kit.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.write_module)
        )));
        let demand = self.builder.token_demand();
        self.builder.defer_tokens();
        let mut walker = self.with_write_state(WalkState {
            nodes: TypedNodes::default(),
            demand,
            buffers,
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: future,
            annotations_deferred: future::annotations_deferred(future, input.source_kind),
            declarations: future::annotated_declarations(input.source_kind),
            length: lexical::offset(ByteIndex(<&[u8]>::from(ByteSlice::from(&input.text)).len())),
            open: Vec::with_capacity(32),
            fields: ChildFields(Vec::with_capacity(fields_capacity)),
            origin: Offset::from(0),
            host: None,
            annotating: Depth(0),
            emit_fields: input.emit_fields,
        });
        walker.visit_mod(parsed.syntax());
        if demand == TokenDemand::WithTokens {
            walker.project_tokens(Position::from(0), Position::from(0), parsed.tokens());
        }
        kit.leave(mark, &[]);
        walker.state.refused
    }
}
