//! Read TypeScript with Oxc: syntax-only `FileColumns` projection during `walk()`, plus independent
//! lazy `oxc_semantic` binding, CFG, and regex-pattern passes invoked only on demand.
use super::arena::service as arena;
use super::arena::service::SyntaxArena as _;
use super::constants::{
    IMPORT_META, IMPORT_OPTIONS_KEY, NEW_TARGET, NO_INDEX, NOT_UTF8, TYPESCRIPT_SOURCE_WORD_COLUMNS,
};
use super::flow::service as flow;
use super::flow::service::OxcGraphCollection as _;
use super::patterns::service::PatternCollection as _;
use super::projection::service as projection;
use super::projection::service::{LeafProjection as _, expression_body, jsx_names};
use super::schemas;
use super::semantics::service as semantics;
use super::semantics::service::SemanticAnalysis as _;
use super::types::{
    ArenaCapacity, CollectDecoded, NodeIndex, OxcDecoded, OxcPasses, OxcWalkScratch, PropIndex,
    PropValue, ScratchHandles, SemanticNodeIndex, TrackNodes, VisitorStack,
};
use super::writer::service::{NumberedWriter, TreeProjection as _};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::{LazyFactsServicePort, ScriptParserServicePort};
use crate::domain::file_view::types::{
    FlowFacts, FlowInput, FlowScope, ParserScratch, PatternFacts, ScriptInput, SemanticFacts,
    SiblingHandle, TokenSpellings,
};
use crate::domain::nodes::types::Node;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::domain::syntax::constants::{LOWERED_FLAG, RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG};
use crate::domain::syntax::types::{Dialect, Kind, ScriptPath};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, FormalParameter, FormalParameterRest, ImportMeta, JSXAttribute,
    JSXClosingElement, JSXMemberExpression, JSXNamespacedName, JSXOpeningElement, NewTarget,
    Program, TSGlobalDeclaration, VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan as _, SourceType, Span};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort};
use ryo_language::{
    ByteSlice, Count, Decoded, FileColumns, IdentifierTest, Instruments, NameText, Offset,
    PointName, SourceWords, SyntaxAcceptance, TreeRead, Trees, WalkError, WalkRequest, WordForm,
};

/// The Oxc syntax adapter.
#[derive(Debug)]
pub(super) struct SyntaxOxcParserAdapter<I, T, F, R, D> {
    /// File-level passes sharing the adapter instrument kit.
    passes: OxcPasses<I, R, D>,
    /// Reads the valid UTF-8 prefix for the initial parse.
    source: T,
    /// Reads the same bytes when a lazy control-flow pass requests them.
    flow_source: F,
}

/// Unit ECMAScript identifier classifier exposed through `LazyFactsServicePort::source_words`.
struct TypeScriptIdentifierTest;

impl IdentifierTest for TypeScriptIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if oxc_syntax::identifier::is_identifier_name(<&str>::from(*text)) {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

impl<'a> Visit<'a> for VisitorStack<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if self.collect_decoded == CollectDecoded::Yes {
            collect_decoded_for_node(self, kind);
        }
        let first_prop = if self.collect_decoded == CollectDecoded::Yes {
            projection::node_properties(self.arena, kind)
        } else {
            PropIndex(NO_INDEX)
        };
        let sem_node_id = if self.track_nodes == TrackNodes::Yes {
            SemanticNodeIndex(u32::try_from(kind.node_id().index()).unwrap_or(NO_INDEX))
        } else {
            SemanticNodeIndex(NO_INDEX)
        };
        let index = arena::alloc_node(
            self.arena,
            self.track_nodes,
            schemas::node_kind(kind).map_or(Kind::Extra(Extra::Error), Kind::Node),
            kind.span(),
            first_prop,
            sem_node_id,
        );
        self.open.push(SiblingHandle(index.0));
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_jsx_attribute(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_jsx_opening_element(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_closing_element(&mut self, it: &JSXClosingElement<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_jsx_closing_element(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_member_expression(&mut self, it: &JSXMemberExpression<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_jsx_member_expression(projection, it),
            jsx_names,
        );
    }
    fn visit_jsx_namespaced_name(&mut self, it: &JSXNamespacedName<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_jsx_namespaced_name(projection, it),
            jsx_names,
        );
    }
    fn visit_import_meta(&mut self, it: &ImportMeta) {
        let words = projection::meta_words(self, it.span, IMPORT_META.map(NameText::from));
        projection::normalized(
            self,
            |projection| walk::walk_import_meta(projection, it),
            |arena, _track_nodes, piece| {
                for word in words {
                    arena::append_child(arena, piece, arena::node_handle(word));
                }
            },
        );
    }
    fn visit_new_target(&mut self, it: &NewTarget) {
        let words = projection::meta_words(self, it.span, NEW_TARGET.map(NameText::from));
        projection::normalized(
            self,
            |projection| walk::walk_new_target(projection, it),
            |arena, _track_nodes, piece| {
                for word in words {
                    arena::append_child(arena, piece, arena::node_handle(word));
                }
            },
        );
    }
    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_ts_global_declaration(projection, it),
            |arena, track_nodes, piece| {
                let global = arena::alloc_node(
                    arena,
                    track_nodes,
                    Kind::Node(Node::Identifier),
                    it.global_span,
                    PropIndex(NO_INDEX),
                    SemanticNodeIndex(NO_INDEX),
                );
                arena::append_child(arena, piece, arena::node_handle(global));
            },
        );
    }
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_variable_declarator(projection, it),
            |arena, _track_nodes, piece| projection::annotate(arena, piece),
        );
    }
    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_formal_parameter(projection, it),
            |arena, track_nodes, piece| projection::parameter(arena, track_nodes, piece, it),
        );
    }
    fn visit_formal_parameter_rest(&mut self, it: &FormalParameterRest<'a>) {
        projection::normalized(
            self,
            |projection| walk::walk_formal_parameter_rest(projection, it),
            |arena, _track_nodes, piece| {
                projection::annotate(arena, piece);
                if let Some(node) = arena::node_at_mut(arena, piece) {
                    node.kind = Kind::Extra(Extra::Error);
                }
            },
        );
    }
    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        if it.expression {
            projection::normalized(
                self,
                |projection| walk::walk_arrow_function_expression(projection, it),
                expression_body,
            );
        } else {
            walk::walk_arrow_function_expression(self, it);
        }
    }
    fn leave_node(&mut self, _node: AstKind<'a>) {
        if self
            .deferred
            .as_ref()
            .is_some_and(|depth| self.open.len() == depth.0 + 1_usize)
        {
            return;
        }
        if let Some(piece) = self.open.pop() {
            projection::attach(self, NodeIndex(piece.0));
        }
    }
}

/// Records parser-decoded spellings for identifiers, private identifiers, templates, and strings.
fn collect_decoded_for_node(stack: &mut VisitorStack<'_>, kind: AstKind<'_>) {
    if let Some(value) = kind.identifier_name() {
        let import_options = value == IMPORT_OPTIONS_KEY
            && stack
                .open
                .iter()
                .rev()
                .take(3)
                .filter_map(|&idx| {
                    arena::node_at(stack.arena, NodeIndex(idx.0)).map(|node| node.kind)
                })
                .eq([
                    Kind::Node(Node::Property),
                    Kind::Node(Node::ObjectExpression),
                    Kind::Node(Node::TSImportType),
                ]);
        let range = arena::push_decoded(stack.arena, NameText::from(value.as_str()));
        stack.decoded.push(OxcDecoded {
            span: kind.span(),
            range,
            token_kind: if import_options {
                Token::Keyword
            } else {
                Token::Identifier
            },
        });
    }
    if let Some(value) = kind.as_private_identifier() {
        let range = arena::push_decoded(stack.arena, NameText::from(value.name.as_str()));
        stack.decoded.push(OxcDecoded {
            span: value.span,
            range,
            token_kind: Token::PrivateIdentifier,
        });
    }
    if let AstKind::TemplateLiteral(template) = kind
        && template.expressions.is_empty()
        && !stack.open.last().is_some_and(|&idx| {
            arena::node_at(stack.arena, NodeIndex(idx.0))
                .is_some_and(|node| node.kind == Kind::Node(Node::TaggedTemplateExpression))
        })
        && let [quasi] = template.quasis.as_slice()
        && let Some(cooked) = &quasi.value.cooked
    {
        let range = arena::push_decoded(stack.arena, NameText::from(cooked.as_str()));
        stack.decoded.push(OxcDecoded {
            span: template.span,
            range,
            token_kind: Token::Template,
        });
    }
    if let AstKind::StringLiteral(literal) = kind {
        let range = arena::push_decoded(stack.arena, NameText::from(literal.value.as_str()));
        stack.decoded.push(OxcDecoded {
            span: literal.span,
            range,
            token_kind: Token::String,
        });
    }
}

impl<
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Trees + Send + Sync + 'static,
> SyntaxOutboundPort<I> for SyntaxOxcParserAdapter<I, T, F, R, D>
{
    type Scratch = ParserScratch<OxcWalkScratch>;
    type Reader<'a, Tree: TreeRead> = SyntaxOxcParserReader<'a, Tree, I, T, F, R, D>;
}

/// A single visit to a file using the worker's parser storage.
pub(super) struct SyntaxOxcParserReader<'a, Tree, I, T, F, R, D> {
    /// Parser and instruments selected by the worker.
    parser: &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
    /// The walk resolves the grammar for the current file before reading.
    dialect: Option<Dialect>,
    /// Numbered syntax output.
    builder: &'a mut Tree,
    /// Storage retained across visits.
    scratch: &'a mut ParserScratch<OxcWalkScratch>,
}

impl<'a, Tree, I, T, F, R, D>
    From<(
        &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
        &'a mut Tree,
        &'a mut ParserScratch<OxcWalkScratch>,
    )> for SyntaxOxcParserReader<'a, Tree, I, T, F, R, D>
{
    fn from(
        (parser, builder, scratch): (
            &'a SyntaxOxcParserAdapter<I, T, F, R, D>,
            &'a mut Tree,
            &'a mut ParserScratch<OxcWalkScratch>,
        ),
    ) -> Self {
        Self {
            parser,
            dialect: None,
            builder,
            scratch,
        }
    }
}

impl<
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Trees + Send + Sync + 'static,
> ScriptParserServicePort<I> for SyntaxOxcParserAdapter<I, T, F, R, D>
{
    fn with_dialect<Tree>(
        reader: Self::Reader<'_, Tree>,
        dialect: Dialect,
    ) -> Self::Reader<'_, Tree>
    where
        Tree: TreeRead,
    {
        SyntaxOxcParserReader {
            dialect: Some(dialect),
            ..reader
        }
    }
}

impl<
    Tree: TreeRead,
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Trees + Send + Sync + 'static,
> SyntaxReadServicePort for SyntaxOxcParserReader<'_, Tree, I, T, F, R, D>
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let dialect = self
            .dialect
            .or_else(|| ScriptPath(request.path).into())
            .ok_or(WalkError::Unsupported)?;
        let mark = self
            .parser
            .passes
            .instruments
            .enter(PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxOxcParserAdapter.read)
            )));
        let mut out = NumberedWriter::new(self.builder, &mut self.scratch.walk);
        self.parser.project(
            ScriptInput {
                text: request.source,
                dialect,
            },
            &mut out,
            &mut self.scratch.projection,
        );
        self.parser.passes.instruments.leave(mark, &[]);
        Ok(())
    }
}

impl<
    I: Instruments,
    D: Decoded + Send + Sync + 'static,
    R: NumberedFieldsServicePort<Instruments = I>,
    T: Trees + Send + Sync + 'static,
    F: Trees + Send + Sync + 'static,
> LazyFactsServicePort for SyntaxOxcParserAdapter<I, T, F, R, D>
{
    type Projection = OxcWalkScratch;

    fn read_semantics(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        scratch: &mut Self::Projection,
        out: &mut SemanticFacts,
    ) {
        self.passes.semantic_facts(script, tree, scratch, out);
    }

    fn read_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileColumns,
        scratch: &mut Self::Projection,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let mark = self.passes.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcParserAdapter.read_flow)
        )));
        self.collect_flow(input, tree, scratch, out, semantics_out);
        self.passes.instruments.leave(mark, &[]);
    }

    fn read_patterns(
        &self,
        text: ByteSlice<'_>,
        tree: &FileColumns,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        self.passes
            .pattern_facts(text, tree, decoded, semantics, out);
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: |texts, out| TypeScriptIdentifierTest.classify(texts, out),
            columns: TYPESCRIPT_SOURCE_WORD_COLUMNS,
        }
    }
}

/// Reports syntax acceptance and all parser and non-UTF-8 diagnostics onto `out`.
fn report_parser_diagnostics(
    parsed: &ParserReturn<'_>,
    readable: Offset,
    length: Offset,
    out: &mut NumberedWriter<'_, '_, impl TreeRead>,
) {
    let readable_bytes = u32::from(readable);
    out.accept(if parsed.diagnostics.is_empty() && readable == length {
        SyntaxAcceptance::Accepted
    } else {
        SyntaxAcceptance::Rejected
    });
    for diagnostic in &parsed.diagnostics {
        let span = diagnostic
            .labels
            .as_slice()
            .first()
            .map_or(Span::new(0_u32, readable_bytes), |label| {
                Span::new(label.offset(), label.offset().saturating_add(label.len()))
            });
        let message = diagnostic.to_string();
        out.diagnose(
            NameText::from(message.as_str()),
            Offset::from(span.start),
            Offset::from(span.end),
        );
    }
    if readable < length {
        out.diagnose(NameText::from(NOT_UTF8), readable, length);
    }
}

/// Projects `program` into `scratch.arena` with `TrackNodes::Yes` to record semantic `NodeId`s.
fn project_flow_root(
    program: &Program<'_>,
    node_count: Count,
    scratch: &mut OxcWalkScratch,
) -> NodeIndex {
    scratch.flow_open.clear();
    scratch.flow_sibling.clear();
    let mut handles = ScratchHandles {
        open: &mut scratch.flow_open,
        sibling: &mut scratch.flow_sibling,
    };
    let mut projection = arena::visitor_stack(
        TrackNodes::Yes,
        CollectDecoded::No,
        ArenaCapacity {
            nodes: Count::from(usize::from(node_count).saturating_add(16_usize)),
            tokens: Count::from(0_usize),
            source_bytes: Count::from(0_usize),
        },
        &mut scratch.arena,
        &mut scratch.decoded,
        &mut handles,
    );
    projection.visit_program(program);
    projection.root.unwrap_or(NodeIndex(0_u32))
}

impl<I: Instruments, R: NumberedFieldsServicePort<Instruments = I>, T: Trees, F: Trees, D: Decoded>
    SyntaxOxcParserAdapter<I, T, F, R, D>
{
    /// Bind all Oxc passes to the kit supplied by the composition root.
    pub(super) const fn new(
        instruments: I,
        decoder: D,
        roles: R,
        source: T,
        flow_source: F,
    ) -> Self {
        Self {
            passes: OxcPasses {
                decoder,
                roles,
                instruments,
            },
            source,
            flow_source,
        }
    }

    /// Reads TypeScript text into reused `scratch`, drops parser memory before emitting tree events,
    /// and shrinks oversized scratch allocations back to soft caps before returning.
    fn project(
        &self,
        script: ScriptInput<'_>,
        out: &mut NumberedWriter<'_, '_, impl TreeRead>,
        scratch: &mut OxcWalkScratch,
    ) {
        let source = self.source.readable_text(script.text).0;
        let source_str = <&str>::from(source);
        let source_type = schemas::source_type_of(script.dialect);
        let readable = Offset::from(u32::try_from(source_str.len()).unwrap_or(u32::MAX));
        let length =
            Offset::from(u32::try_from(<&[u8]>::from(script.text).len()).unwrap_or(u32::MAX));
        let root = {
            let allocator = arena::take_allocator(scratch);
            let parsed = Parser::new(&allocator, source_str, source_type)
                .with_options(schemas::parse_options())
                .with_config(TokensParserConfig)
                .parse();
            report_parser_diagnostics(&parsed, readable, length, out);
            let root = self.project_program(&parsed, source, source_type, length, out, scratch);
            drop(parsed);
            arena::return_allocator(scratch, allocator);
            root
        };
        arena::clear_and_shrink_leaf_scratch(scratch);
        self.passes.write_tree(out, &scratch.arena, root, source);
        arena::clear_and_shrink_arena_scratch(scratch);
    }

    /// Projects an already-parsed Oxc `ParserReturn` into reused `scratch.arena` and attaches leaves.
    fn project_program(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        source_type: SourceType,
        length: Offset,
        out: &mut NumberedWriter<'_, '_, impl TreeRead>,
        scratch: &mut OxcWalkScratch,
    ) -> NodeIndex {
        let root = self
            .passes
            .build_arena(parsed, source, scratch, &mut out.scratch_handles());
        let root_prop_head = arena::node_at(&scratch.arena, root)
            .map_or(PropIndex(NO_INDEX), |node| node.first_prop);
        let flag_prop = arena::push_prop(
            &mut scratch.arena,
            root_prop_head,
            TYPESCRIPT_SYNTAX_FLAG,
            PropValue::Static(NameText::from(if source_type.is_typescript() {
                RAISED_FLAG
            } else {
                LOWERED_FLAG
            })),
        );
        if let Some(root_node) = arena::node_at_mut(&mut scratch.arena, root) {
            root_node.span = Span::new(0_u32, u32::from(length));
            root_node.first_prop = flag_prop;
        }
        self.passes
            .attach_leaves(parsed, source, length, root, scratch, out);
        root
    }

    /// Lazily computes `oxc_semantic` CFG facts at `input.scope` (`GraphOnly` skips the second `FlatArena`).
    fn collect_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileColumns,
        scratch: &mut OxcWalkScratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let readable = self.flow_source.readable_text(input.script.text).0;
        let allocator = arena::take_allocator(scratch);
        let parsed = Parser::new(
            &allocator,
            <&str>::from(readable),
            schemas::source_type_of(input.script.dialect),
        )
        .with_options(schemas::parse_options())
        .parse();
        let semantic = SemanticBuilder::new()
            .with_check_syntax_error(semantics_out.is_some())
            .with_build_nodes(true)
            .with_cfg(true)
            .build(&parsed.program);
        match input.scope {
            FlowScope::GraphOnly => {
                self.passes.project_graph(&semantic.semantic, out);
                let populated_semantics = if let Some(sem_out) = semantics_out {
                    semantics::populate_semantics_from_return(
                        readable,
                        &parsed.program,
                        &semantic,
                        tree,
                        &mut scratch.sorted_idents,
                        sem_out,
                    );
                    true
                } else {
                    false
                };
                drop(semantic);
                drop(parsed);
                arena::return_allocator(scratch, allocator);
                if populated_semantics {
                    arena::clear_and_shrink_sorted_idents(scratch);
                }
                return;
            }
            FlowScope::Full => self.passes.project_graph(&semantic.semantic, out),
            FlowScope::NodesOnly => {}
        }
        out.steps.clear();
        out.members.clear();
        scratch.flow_draft.cfg_steps.clear();
        scratch.flow_draft.node_blocks.clear();
        scratch.flow_draft.references.clear();
        scratch.flow_draft.redeclarations.clear();
        let mut semantics_target = semantics_out;
        if let Some(sem_out) = semantics_target.as_deref_mut() {
            semantics::draft_semantics_from_nodes(
                readable,
                &semantic,
                &mut scratch.flow_draft,
                sem_out,
            );
        }
        flow::draft_flow_nodes(&semantic.semantic, &mut scratch.flow_draft);
        let node_count = Count::from(semantic.semantic.nodes().len());
        drop(semantic);
        let root = project_flow_root(&parsed.program, node_count, scratch);
        drop(parsed);
        arena::return_allocator(scratch, allocator);
        flow::finalize_flow_positions(
            input,
            tree,
            root,
            node_count,
            scratch,
            out,
            semantics_target,
        );
    }
}
