//! The walker of the engine's node table: one source-order walk of the library's tree that writes every node as it opens, with the
//! field it fills under its parent, and the tokens between the nodes, and keeps the typed node of each id.
use super::super::constants::{ELSE_WITHOUT_EXCEPT, ELSE_WITHOUT_EXCEPT_CODE};
use super::super::schemas;
use super::super::types::{
    ByteIndex, Depth, FieldSlotIndex, FutureAnnotations, ModuleWalkOutput, OpenWalked,
    ParserRefusal, Said, Strings, TokenIndex, WalkInput, WalkState,
};
use super::future;
use super::lexical;
use super::{RuffPasses, RuffReader};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::{InterpolationServicePort as _, NodeServicePort};
use crate::domain::node::types::ChildFields;
use crate::domain::node::types::WalkBuffers;
use crate::domain::node::types::{AnnotationSeed, Placed, StringSite};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_DISABLED,
    MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::visitor::source_order;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{
    AnyNodeRef, Expr, HasNodeIndex as _, InterpolatedStringElement, Mod, NodeIndex,
};
use ruff_python_parser::Parsed;
use ruff_text_size::{Ranged as _, TextSize};
use ryo_language::DiagnosticMetadata;
use ryo_language::DiagnosticPhase;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TreeImpact;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::types::FieldRequest;

/// Where an offset the library gives is in the text being walked, which starts at `origin` among the library's offsets.
fn placed(origin: Offset, at: TextSize) -> Offset {
    Offset::from(at.to_u32().saturating_sub(u32::from(origin)))
}

impl<Tree: TreeRead, I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, H>
    RuffReader<'_, RuffPasses<I, N, G>, Tree, H, WalkState<'_>>
{
    /// Where the next token not written starts; the end of the text when every token is written.
    fn next_start(&self) -> Offset {
        self.state
            .tokens
            .get(self.state.next.0)
            .map_or(self.state.length, |token| {
                placed(self.state.origin, token.start())
            })
    }

    /// Writes the white space between the last token written and `to`, as far as the next token, as one `whitespace` token: the
    /// tokens read back the whole file.
    fn fill(&mut self, to: Offset) {
        let to = to.min(self.next_start());
        if to > self.state.written {
            self.builder.token(
                syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
                FieldCode::from(0),
                self.state.written,
                to,
            );
            self.state.written = to;
        }
    }

    /// Writes the next token, after the white space before it, with the field it fills under the open node. Its text stays in the
    /// file: the table holds its span, and what the library decoded of a string is read from the typed node.
    fn write_next(&mut self) {
        let Some(token) = self.state.tokens.get(self.state.next.0) else {
            return;
        };
        let token_start = token.start();
        let token_end = token.end();
        let token_kind = token.kind();
        self.state.next.0 += 1;
        self.fill(placed(self.state.origin, token_start));
        let start = placed(self.state.origin, token_start).max(self.state.written);
        let end = placed(self.state.origin, token_end).max(start);
        let kind = schemas::token_kind(token_kind);
        let field = if self.state.emit_fields == FieldRequest::Wanted {
            match (self.state.open.last(), kind) {
                (Some(open), Kind::Token(named)) => {
                    self.config.nodes.token_field(open.node, token_kind, named)
                }
                (Some(_) | None, Kind::Node(_) | Kind::Token(_) | Kind::Extra(_)) => Field::None,
            }
        } else {
            Field::None
        };
        let field_code = self.config.nodes.field_code(field);
        self.builder
            .token(syntax_types::kind_bits(kind), field_code, start, end);
        self.state.written = end;
    }

    /// Writes every token that ends at or before `at`: what comes before a node that starts there. A token of no length where the
    /// innermost open node ends is outside that node, so it waits until the node is closed.
    fn write_before(&mut self, at: Offset) {
        let edge = self.state.ends.last().copied();
        let origin = self.state.origin;
        while self
            .state
            .tokens
            .get(self.state.next.0)
            .is_some_and(|token| {
                placed(origin, token.end()) <= at
                    && !(token.range().is_empty() && Some(placed(origin, token.start())) == edge)
            })
        {
            self.write_next();
        }
    }

    /// Writes every token that starts before `at` and ends at or before it: what is inside a node that ends there.
    fn write_within(&mut self, at: Offset) {
        let origin = self.state.origin;
        while self
            .state
            .tokens
            .get(self.state.next.0)
            .is_some_and(|token| {
                placed(origin, token.start()) < at && placed(origin, token.end()) <= at
            })
        {
            self.write_next();
        }
    }
}

impl<'t, Tree: TreeRead, I: Instruments, N: NodeFieldsServicePort, G: NodeServicePort, H>
    RuffReader<'_, RuffPasses<I, N, G>, Tree, H, WalkState<'t>>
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
    SourceOrderVisitor<'t> for RuffReader<'_, RuffPasses<I, N, G>, Tree, H, WalkState<'t>>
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
        self.write_before(start);
        self.fill(start);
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
        let id = ryo_language::Count::from(self.state.parents.len()).ordinal();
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
        self.state.parents.push(
            self.state
                .open
                .last()
                .map_or_else(|| self.state.host.unwrap_or(at), |open| open.at),
        );
        if matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            self.state.literals.push(StringSite {
                at,
                seed: if self.state.annotating.0 > 0 {
                    AnnotationSeed::Annotation
                } else {
                    AnnotationSeed::Candidate
                },
            });
        } else if matches!(node, AnyNodeRef::Alias(_)) {
            self.state.imports.push(at);
        } else {
            // No other node is kept apart for the reader of the tree.
        }
        self.state
            .subtree_ends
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
        self.state.ends.push(if root {
            self.state.length
        } else {
            placed(self.state.origin, node.end())
        });
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, node: AnyNodeRef<'t>) {
        // Where the node ends, as it was placed when it opened.
        let placed_end = self.state.ends.pop();
        if lexical::opens(node.kind()).is_some() {
            let _: Option<Strings> = self.state.strings.pop();
        }
        // The node stays open while its last tokens are written: they are its own.
        let end = if self.state.open.len() <= 1 {
            while self.state.next.0 < self.state.tokens.len() {
                self.write_next();
            }
            self.state.length
        } else {
            let end = placed_end.unwrap_or_else(|| placed(self.state.origin, node.end()));
            self.write_within(end);
            end
        };
        self.fill(end);
        if let Some(open) = self.state.open.pop() {
            self.state.fields.truncate(open.from.0);
            let after =
                Position::from(ryo_language::Count::from(self.state.parents.len()).ordinal());
            if let Some(subtree_end) = self
                .state
                .subtree_ends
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
    /// Write one module in source order and return its collected buffers.
    fn write_module(
        &mut self,
        parsed: &Parsed<Mod>,
        input: &WalkInput<'_>,
        future: FutureAnnotations,
        buffers: WalkBuffers,
    ) -> ModuleWalkOutput;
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
        mut buffers: WalkBuffers,
    ) -> ModuleWalkOutput {
        buffers.parents.clear();
        buffers.ends.clear();
        buffers.strings.clear();
        buffers.imports.clear();
        buffers.segments.clear();
        buffers.open_ends.clear();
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
        let mut walker = self.with_write_state(WalkState {
            tokens: parsed.tokens(),
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: buffers.open_ends,
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: future,
            annotations_deferred: future::annotations_deferred(future, input.source_kind),
            declarations: future::annotated_declarations(input.source_kind),
            length: lexical::offset(ByteIndex(<&[u8]>::from(input.text).len())),
            parents: buffers.parents,
            subtree_ends: buffers.ends,
            open: Vec::with_capacity(32),
            fields: ChildFields(Vec::with_capacity(fields_capacity)),
            origin: Offset::from(0),
            host: None,
            annotating: Depth(0),
            literals: buffers.strings,
            imports: buffers.imports,
            emit_fields: input.emit_fields,
        });
        walker.visit_mod(parsed.syntax());
        let output = ModuleWalkOutput {
            open_ends: walker.state.ends,
            parents: walker.state.parents,
            subtree_ends: walker.state.subtree_ends,
            refused: walker.state.refused,
            literals: walker.state.literals,
            imports: walker.state.imports,
            segments: buffers.segments,
            hosts: buffers.hosts,
        };
        kit.leave(mark, &[]);
        output
    }
}
