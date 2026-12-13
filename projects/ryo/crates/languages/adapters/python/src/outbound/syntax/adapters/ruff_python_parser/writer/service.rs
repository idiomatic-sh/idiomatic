//! The walker of the engine's node table: one source-order walk of the library's tree that writes every node as it opens, with the
//! field it fills under its parent, and the tokens between the nodes, and keeps the typed node of each id.
use super::super::constants::{
    BRACES, FUTURE, FUTURE_FEATURE_NOT_DEFINED, FUTURE_FEATURES, NOT_A_CHANCE, NOT_DEFINED,
    UNKNOWN_FEATURE,
};
use super::super::constants::{ELSE_WITHOUT_EXCEPT, ELSE_WITHOUT_EXCEPT_CODE};
use super::super::schemas::{concrete_node_kind, token_kind};
use super::super::types::{
    Depth, FieldSlotIndex, FutureAnnotations, OpenWalked, ParsedString, ParserRefusal, Said,
    Strings, TokenIndex, Walker,
};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::node_projection::interface::{NodeIdentity, NodeTraversal};
use crate::domain::node_projection::types::{
    AnnotationSeed, Placed, StringSite, WalkBuffers, WalkedTree,
};
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_DISABLED,
    MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::visitor::source_order::{
    SourceOrderVisitor, TraversalSignal, walk_annotation,
};
use ruff_python_ast::{AnyNodeRef, Expr, HasNodeIndex as _, InterpolatedStringElement, NodeIndex};
use ruff_python_ast::{NodeKind as RuffNode, StmtImportFrom};
use ruff_python_ast::{StmtTry, token::TokenKind};
use ruff_text_size::{Ranged, TextRange, TextSize};
use ryo_language::{
    DiagnosticMetadata, DiagnosticPhase, EmbeddedText, FieldCode, FieldRequest, FileTreeWriter,
    Flag, NameText, Offset, Position, TreeImpact, TreeWrite as _,
};

/// The text of the module property that records declaration binding.
fn declarations_text(
    declarations: crate::domain::model::types::AnnotatedDeclarations,
) -> NameText<'static> {
    NameText::from(match declarations {
        crate::domain::model::types::AnnotatedDeclarations::Declared => {
            crate::domain::syntax::constants::MODULE_DECLARATIONS_DECLARED
        }
        crate::domain::model::types::AnnotatedDeclarations::Unbound => {
            crate::domain::syntax::constants::MODULE_DECLARATIONS_UNBOUND
        }
    })
}

/// The text of the module property that records annotation timing.
fn annotation_timing(deferred: Flag) -> NameText<'static> {
    NameText::from(if deferred == Flag::Raised {
        crate::domain::syntax::constants::MODULE_ANNOTATIONS_DEFERRED
    } else {
        crate::domain::syntax::constants::MODULE_ANNOTATIONS_IMMEDIATE
    })
}

/// Where `CPython`'s parser refuses a feature of `from __future__ import ...` it does not know, and what it says: each alias whose
/// name is none of `__future__`'s features. The library reads any name there without an error.
fn unknown_futures(statement: &StmtImportFrom) -> impl Iterator<Item = ParserRefusal> + '_ {
    let future = statement.level == 0
        && statement
            .module
            .as_ref()
            .is_some_and(|module| module.as_str() == FUTURE);
    statement
        .names
        .iter()
        .filter(move |alias| future && !FUTURE_FEATURES.contains(&alias.name.as_str()))
        .map(|alias| {
            let said = if alias.name.as_str() == BRACES {
                NOT_A_CHANCE.to_owned()
            } else {
                format!("{UNKNOWN_FEATURE}{}{NOT_DEFINED}", alias.name.as_str())
            };
            ParserRefusal {
                at: alias.name.range(),
                said: Said(said),
                metadata: DiagnosticMetadata {
                    phase: DiagnosticPhase::Validation,
                    impact: TreeImpact::Preserved,
                    code: FUTURE_FEATURE_NOT_DEFINED,
                },
            }
        })
}

/// The kind of string a node of the library opens, for the interpolations inside it: an f-string or a format spec, a t-string, or
/// none. The standard's format spec is a `JoinedStr` in a t-string too: what it interpolates is a `FormattedValue`.
#[must_use = "returns a value that should be used by the caller"]
const fn opens(kind: RuffNode) -> Option<Strings> {
    if matches!(kind, RuffNode::ExprTString) {
        Some(Strings::Template)
    } else if matches!(
        kind,
        RuffNode::ExprFString | RuffNode::InterpolatedStringFormatSpec
    ) {
        Some(Strings::Formatted)
    } else {
        None
    }
}

/// Where an offset the library gives is in the text being walked, which starts at `origin` among the library's offsets.
fn placed(origin: Offset, at: TextSize) -> Offset {
    Offset::from(at.to_u32().saturating_sub(u32::from(origin)))
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal,
> Walker<'_, '_, '_, I, N, T>
{
    /// Where `CPython`'s parser refuses a `try` the library reads without an error: an `else` with no `except` before it (`CPython`: "expected
    /// 'except' or 'finally' block", at the `else`). The library refuses a `try` with neither `except` nor `finally`, and nothing else
    /// of this.
    #[must_use = "returns a value that should be used by the caller"]
    fn else_without_except(&self, statement: &StmtTry) -> Option<TextRange> {
        if !statement.handlers.is_empty() {
            return None;
        }
        let from = statement.body.last().map_or(statement.start(), Ranged::end);
        let to = statement.orelse.first()?.start();
        self.parsed_tokens
            .in_range(TextRange::new(from, to))
            .iter()
            .find(|token| token.kind() == TokenKind::Else)
            .map(Ranged::range)
    }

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
                kind_bits(Kind::Extra(Extra::Whitespace)),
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
        let kind = token_kind(token.kind());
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
        self.builder
            .token(kind_bits(kind), self.nodes.field_code(field), start, end);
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

impl<
    't,
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal,
> Walker<'_, '_, 't, I, N, T>
{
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
            annotation_timing(self.annotations_deferred),
        );
        self.builder.node_property(
            crate::domain::syntax::constants::MODULE_ANNOTATED_DECLARATIONS,
            declarations_text(self.declarations),
        );
    }
}

impl<
    't,
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal,
> SourceOrderVisitor<'t> for Walker<'_, '_, 't, I, N, T>
{
    fn visit_interpolated_string_element(
        &mut self,
        interpolated_string_element: &'t InterpolatedStringElement,
    ) {
        self.nodes.visit_element(self, interpolated_string_element);
    }

    fn visit_annotation(&mut self, expr: &'t Expr) {
        self.annotating.0 += 1;
        walk_annotation(self, expr);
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
            kind_bits(concrete_node_kind(node, strings)),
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
        if let Some(opened) = opens(node.kind()) {
            self.strings.push(opened);
        }
        if let AnyNodeRef::StmtTry(statement) = node
            && let Some(refusal_at) = self.else_without_except(statement)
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
            self.refused.extend(unknown_futures(statement));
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
        if opens(node.kind()).is_some() {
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

/// Module root properties and source extents computed by the walk.
pub(in super::super) struct ModuleProperties {
    /// Valid annotations directive.
    pub(in super::super) future: FutureAnnotations,
    /// Annotation evaluation mode, accounting for stubs.
    pub(in super::super) deferred: Flag,
    /// Binding policy for declarations without values.
    pub(in super::super) declarations: crate::domain::model::types::AnnotatedDeclarations,
    /// Source length in bytes.
    pub(in super::super) length: Offset,
    /// Requested grammar fields.
    pub(in super::super) emit_fields: FieldRequest,
}

/// Data collected by the module walk before embedded expressions are expanded.
pub(in super::super) struct WrittenModule {
    /// Syntax positions and reusable storage.
    pub(in super::super) buffers: WalkBuffers,
    /// Parser refusals in source order.
    pub(in super::super) refused: Vec<ParserRefusal>,
}

/// Emits a parsed module into the native file tree.
pub(in super::super) trait ModuleWriter<I> {
    /// Writes the module into its file tree in source order.
    fn write_module(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        parsed: &ruff_python_parser::Parsed<ruff_python_ast::Mod>,
        properties: ModuleProperties,
        buffers: WalkBuffers,
    ) -> WrittenModule;
}

/// Configured writer pass of the native Python parser.
pub(in super::super) struct ModuleWriterService<I, N, T> {
    /// Traversal and field projection shared with embedded expressions.
    nodes: std::sync::Arc<T>,
    /// Selected field projection.
    node_fields: N,
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, T> ModuleWriterService<I, N, T> {
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(
        nodes: std::sync::Arc<T>,
        node_fields: N,
        instruments: I,
    ) -> Self {
        Self {
            nodes,
            node_fields,
            instruments,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal,
> ModuleWriter<I> for ModuleWriterService<I, N, T>
{
    fn write_module(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        parsed: &ruff_python_parser::Parsed<ruff_python_ast::Mod>,
        properties: ModuleProperties,
        mut buffers: WalkBuffers,
    ) -> WrittenModule {
        buffers.parents.clear();
        buffers.ends.clear();
        buffers.strings.clear();
        buffers.imports.clear();
        buffers.segments.clear();
        buffers.open_ends.clear();
        buffers.hosts.clear();
        let fields_capacity = if properties.emit_fields == FieldRequest::Wanted {
            64_usize
        } else {
            0_usize
        };
        let mut walker = Walker {
            node_fields: &self.node_fields,
            nodes: self.nodes.as_ref(),
            builder,
            tokens: parsed.tokens(),
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: buffers.open_ends,
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: properties.future,
            annotations_deferred: properties.deferred,
            declarations: properties.declarations,
            length: properties.length,
            parents: buffers.parents,
            subtree_ends: buffers.ends,
            open: Vec::with_capacity(32),
            fields: Vec::with_capacity(fields_capacity),
            origin: Offset::from(0),
            host: None,
            annotating: Depth(0),
            literals: buffers.strings,
            imports: buffers.imports,
            emit_fields: properties.emit_fields,
        };

        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.write_module)
            )));
        walker.visit_mod(parsed.syntax());
        self.instruments.leave(mark, &[]);
        WrittenModule {
            buffers: WalkBuffers {
                parents: walker.parents,
                ends: walker.subtree_ends,
                strings: walker.literals,
                imports: walker.imports,
                segments: buffers.segments,
                open_ends: walker.ends,
                hosts: buffers.hosts,
            },
            refused: walker.refused,
        }
    }
}

/// Emit one parsed annotation with the host module's field and node projection.
pub(in super::super) trait SegmentWriter<I> {
    /// Append one segment with the same projection as the host module.
    fn write_segment<'p>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        texts: &mut Vec<NameText<'p>>,
        string: &ParsedString<'p>,
        emit_fields: FieldRequest,
    );
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_fields::interface::NodeFields,
    T: NodeTraversal + NodeIdentity,
> SegmentWriter<I> for ModuleWriterService<I, N, T>
{
    fn write_segment<'p>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        tree: &mut WalkedTree<'p>,
        open_ends: &mut Vec<Offset>,
        texts: &mut Vec<NameText<'p>>,
        string: &ParsedString<'p>,
        emit_fields: FieldRequest,
    ) {
        let parsed = &string.parsed;
        let start_raw = u32::from(string.start);
        let end_raw = u32::from(string.end);
        let (from, to) = (
            usize::try_from(start_raw).unwrap_or(usize::MAX),
            usize::try_from(end_raw).unwrap_or(usize::MAX),
        );
        let written = NameText::from(<&str>::from(string.text).get(from..to).unwrap_or_default());
        let root = builder.embed(
            self.nodes.table_id(&tree.segments, string.host),
            EmbeddedText {
                text: written,
                mapping: string.mapping,
            },
        );
        let first = Position::from(u32::try_from(tree.parents.len()).unwrap_or(u32::MAX));
        // The parentheses and the trivia around the expression are outside it: only the tokens of its range are its own.
        let tokens = parsed.tokens().in_range(TextRange::new(
            TextSize::new(start_raw),
            TextSize::new(end_raw),
        ));
        open_ends.clear();
        let mut walker = Walker {
            node_fields: &self.node_fields,
            nodes: self.nodes.as_ref(),
            builder,
            tokens,
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: std::mem::take(open_ends),
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations: FutureAnnotations(false),
            annotations_deferred: Flag::Lowered,
            declarations: crate::domain::model::types::AnnotatedDeclarations::Unbound,
            length: Offset::from(end_raw.saturating_sub(start_raw)),
            parents: std::mem::take(&mut tree.parents),
            subtree_ends: std::mem::take(&mut tree.ends),
            open: Vec::with_capacity(16),
            fields: Vec::with_capacity(if emit_fields == FieldRequest::Wanted {
                32_usize
            } else {
                0_usize
            }),
            origin: string.start,
            host: Some(string.host),
            // Every string of a type expression stands where the language writes a type.
            annotating: Depth(1),
            literals: std::mem::take(&mut tree.strings),
            imports: std::mem::take(&mut tree.imports),
            emit_fields,
        };
        walker.visit_expr(parsed.expr());
        *open_ends = walker.ends;
        tree.parents = walker.parents;
        tree.ends = walker.subtree_ends;
        tree.strings = walker.literals;
        tree.imports = walker.imports;
        tree.segments.push(EmbeddedSite {
            host: string.host,
            first,
            root: root.0,
            mapping: string.mapping,
        });
        texts.push(string.text);
    }
}
