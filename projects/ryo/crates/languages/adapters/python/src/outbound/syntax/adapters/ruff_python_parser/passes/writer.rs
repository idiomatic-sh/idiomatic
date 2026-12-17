//! The walker of the engine's node table: one source-order walk of the library's tree that writes every node as it opens, with the
//! field it fills under its parent, and the tokens between the nodes, and keeps the typed node of each id.
use super::super::constants::{ELSE_WITHOUT_EXCEPT, ELSE_WITHOUT_EXCEPT_CODE};
use super::super::schemas;
use super::super::types::FutureAnnotations;
use super::super::types::{FieldSlotIndex, OpenWalked, ParserRefusal, Said, Strings, Walker};
use super::super::types::{ModuleWalkSetup, WalkInput};
use super::RuffPasses;
use super::RuffReader;
use super::future;
use super::lexical;
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::{InterpolationServicePort as _, NodeServicePort};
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

impl<Tree: TreeRead, N: NodeFieldsServicePort, G: NodeServicePort> Walker<'_, '_, Tree, N, G> {
    /// Where the next token not written starts; the end of the text when every token is written.
    fn next_start(&self) -> Offset {
        self.tokens
            .get(self.next.0)
            .map_or(self.length, |token| placed(self.origin, token.start()))
    }

    /// Writes the white space between the last token written and `to`, as far as the next token, as one `whitespace` token: the
    /// tokens read back the whole file.
    fn fill(&mut self, to: Offset) {
        let to = to.min(self.next_start());
        if to > self.written {
            self.builder.token(
                syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
                FieldCode::from(0),
                self.written,
                to,
            );
            self.written = to;
        }
    }

    /// Writes the next token, after the white space before it, with the field it fills under the open node. Its text stays in the
    /// file: the table holds its span, and what the library decoded of a string is read from the typed node.
    fn write_next(&mut self) {
        let Some(token) = self.tokens.get(self.next.0) else {
            return;
        };
        self.next.0 += 1;
        self.fill(placed(self.origin, token.start()));
        let start = placed(self.origin, token.start()).max(self.written);
        let end = placed(self.origin, token.end()).max(start);
        let kind = schemas::token_kind(token.kind());
        let field = if self.emit_fields == FieldRequest::Wanted {
            match (self.open.last(), kind) {
                (Some(open), Kind::Token(named)) => {
                    self.nodes.token_field(open.node, token.kind(), named)
                }
                (Some(_) | None, Kind::Node(_) | Kind::Token(_) | Kind::Extra(_)) => Field::None,
            }
        } else {
            Field::None
        };
        self.builder.token(
            syntax_types::kind_bits(kind),
            self.nodes.field_code(field),
            start,
            end,
        );
        self.written = end;
    }

    /// Writes every token that ends at or before `at`: what comes before a node that starts there. A token of no length where the
    /// innermost open node ends is outside that node, so it waits until the node is closed.
    fn write_before(&mut self, at: Offset) {
        let edge = self.ends.last().copied();
        let origin = self.origin;
        while self.tokens.get(self.next.0).is_some_and(|token| {
            placed(origin, token.end()) <= at
                && !(token.range().is_empty() && Some(placed(origin, token.start())) == edge)
        }) {
            self.write_next();
        }
    }

    /// Writes every token that starts before `at` and ends at or before it: what is inside a node that ends there.
    fn write_within(&mut self, at: Offset) {
        let origin = self.origin;
        while self.tokens.get(self.next.0).is_some_and(|token| {
            placed(origin, token.start()) < at && placed(origin, token.end()) <= at
        }) {
            self.write_next();
        }
    }
}

impl<'t, Tree: TreeRead, N: NodeFieldsServicePort, G: NodeServicePort> Walker<'_, 't, Tree, N, G> {
    /// The field `node` fills under the innermost open node, as that node's typed fields say it; none under no node. Children open
    /// in the order their fields were read, so the next field is tried first.
    fn field_of(&mut self, node: AnyNodeRef<'t>) -> Field {
        let Some(open) = self.open.last_mut() else {
            // The root of an expression read in a string is the `value` of the string that holds it: the host's role for embedded content.
            return if self.host.is_some() {
                Field::Value
            } else {
                Field::None
            };
        };
        let own = self.fields.get(open.from.0..).unwrap_or_default();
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
            NameText::from(if self.future_annotations.0 {
                MODULE_FUTURE_ANNOTATIONS_ENABLED
            } else {
                MODULE_FUTURE_ANNOTATIONS_DISABLED
            }),
        );
        self.builder.node_property(
            crate::domain::syntax::constants::MODULE_ANNOTATION_TIMING,
            future::annotation_timing(self.annotations_deferred),
        );
        self.builder.node_property(
            crate::domain::syntax::constants::MODULE_ANNOTATED_DECLARATIONS,
            future::declarations_text(self.declarations),
        );
    }
}

impl<'t, Tree: TreeRead, N: NodeFieldsServicePort, G: NodeServicePort> SourceOrderVisitor<'t>
    for Walker<'_, 't, Tree, N, G>
{
    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        G::Traversal::from((self.nodes, self)).visit_element(interpolated_string_element);
    }

    fn visit_annotation(&mut self, expr: &'t Expr) {
        self.annotating.0 += 1;
        source_order::walk_annotation(self, expr);
        self.annotating.0 = self.annotating.0.saturating_sub(1);
    }

    fn enter_node(&mut self, node: AnyNodeRef<'t>) -> TraversalSignal {
        let root = self.open.is_empty();
        let start = if root {
            Offset::from(0)
        } else {
            placed(self.origin, node.start())
        };
        self.write_before(start);
        self.fill(start);
        let field = if self.emit_fields == FieldRequest::Wanted {
            self.field_of(node)
        } else {
            Field::None
        };
        let parent = self.open.last().map(|open| open.node);
        let strings = self.strings.last().copied().unwrap_or(Strings::Formatted);
        // The id the table gives the node as it opens: the walk keeps it in the library's own node index.
        let id = u32::try_from(self.parents.len()).unwrap_or(u32::MAX);
        node.node_index().set(NodeIndex::from(id));
        self.builder.enter_node(
            syntax_types::kind_bits(schemas::concrete_node_kind(node, strings)),
            self.nodes.field_code(field),
            start,
        );
        if matches!(node, AnyNodeRef::ModModule(_)) {
            self.write_module_properties();
        }
        let at = Position::from(id);
        // The root of a file is its own parent; the root of a string's expression has the string for its parent.
        self.parents.push(
            self.open
                .last()
                .map_or_else(|| self.host.unwrap_or(at), |open| open.at),
        );
        if matches!(node, AnyNodeRef::ExprStringLiteral(_)) {
            self.literals.push(StringSite {
                at,
                seed: if self.annotating.0 > 0 {
                    AnnotationSeed::Annotation
                } else {
                    AnnotationSeed::Candidate
                },
            });
        } else if matches!(node, AnyNodeRef::Alias(_)) {
            self.imports.push(at);
        } else {
            // No other node is kept apart for the reader of the tree.
        }
        self.subtree_ends.push(Position::from(id.saturating_add(1)));
        let from = FieldSlotIndex(self.fields.len());
        if self.emit_fields == FieldRequest::Wanted {
            self.node_fields.child_fields(
                Placed {
                    node,
                    field,
                    parent,
                },
                &mut self.fields,
            );
        }
        self.open.push(OpenWalked {
            node,
            at,
            from,
            next: from,
        });
        if let Some(opened) = lexical::opens(node.kind()) {
            self.strings.push(opened);
        }
        if let AnyNodeRef::StmtTry(statement) = node
            && let Some(refusal_at) = future::else_without_except(statement, self.parsed_tokens)
        {
            self.refused.push(ParserRefusal {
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
            self.refused.extend(future::unknown_futures(statement));
        }
        self.ends.push(if root {
            self.length
        } else {
            placed(self.origin, node.end())
        });
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, node: AnyNodeRef<'t>) {
        // Where the node ends, as it was placed when it opened.
        let placed_end = self.ends.pop();
        if lexical::opens(node.kind()).is_some() {
            let _: Option<Strings> = self.strings.pop();
        }
        // The node stays open while its last tokens are written: they are its own.
        let end = if self.open.len() <= 1 {
            while self.next.0 < self.tokens.len() {
                self.write_next();
            }
            self.length
        } else {
            let end = placed_end.unwrap_or_else(|| placed(self.origin, node.end()));
            self.write_within(end);
            end
        };
        self.fill(end);
        if let Some(open) = self.open.pop() {
            self.fields.truncate(open.from.0);
            let after = Position::from(u32::try_from(self.parents.len()).unwrap_or(u32::MAX));
            if let Some(subtree_end) = self
                .subtree_ends
                .get_mut(usize::from(self.nodes.index_of(open.at)))
            {
                *subtree_end = after;
            }
        }
        self.builder.leave_node(end);
    }
}

/// Emits a parsed module into the native file tree.
pub(super) trait ModuleWriterServicePort<T, N, G> {
    /// Write one module in source order and preserve its walker state.
    fn write_module<'b, 't>(
        &'b mut self,
        parsed: &'t Parsed<Mod>,
        input: &WalkInput<'_>,
        future: FutureAnnotations,
        buffers: WalkBuffers,
    ) -> ModuleWalkSetup<'b, 't, T, N, G>;
}
impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> ModuleWriterServicePort<T, N, G> for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn write_module<'b, 't>(
        &'b mut self,
        parsed: &'t Parsed<Mod>,
        input: &WalkInput<'_>,
        future: FutureAnnotations,
        buffers: WalkBuffers,
    ) -> ModuleWalkSetup<'b, 't, T, N, G> {
        let kit = &self.config.instruments;
        let mut setup = self.module_walker(parsed, input, future, buffers);
        let mark = kit.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.write_module)
        )));
        setup.walker.visit_mod(parsed.syntax());
        kit.leave(mark, &[]);
        setup
    }
}
