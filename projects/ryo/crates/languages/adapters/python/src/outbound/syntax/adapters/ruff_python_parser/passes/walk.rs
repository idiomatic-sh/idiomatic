//! Walk native source into the engine's node table: parse it, run the walker over its tree, report what the library and the
//! language said of the file, and lend the walked tree while the parse lives.
use super::super::constants::{
    INVALID_UTF8, NOT_UTF8, PARSER_ERROR, RETAINED_WALK_NODE_CAP, UNSUPPORTED_SYNTAX,
};
use super::super::types::{
    ByteIndex, DecodedSource, Depth, EmbeddedDone, FutureAnnotations, FutureDirectives,
    ParserRefusal, Readable, TokenIndex, Walker,
};
use super::super::types::{ModuleWalkSetup, WalkInput};
use super::RuffPasses;
use super::RuffReader;
use super::annotation::AnnotationCheckServicePort as _;
use super::declaration::DeclarationCheckServicePort as _;
use super::embedded;
use super::embedded::EmbeddedWriterServicePort as _;
use super::future::FutureImportsCheckServicePort as _;
use super::lexical;
use super::lexical::LexicalRecoveryServicePort as _;
use super::options as options_service;
use super::options::ModuleOptionsServicePort as _;
use super::scopes::ModuleScopeServicePort as _;
use super::writer::ModuleWriterServicePort as _;
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::TextBuffer;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::Built;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{StringSite, WalkBuffers, WalkedAst, WalkedTree, Wholeness};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::domain::string_annotations::types::FormSource;
use crate::types::PythonPoint;
use ruff_python_ast::{Mod, ModExpression};
use ruff_python_parser::Parsed;
use ruff_text_size::TextRange;
use ryo_language::Count;
use ryo_language::DiagnosticMetadata;
use ryo_language::DiagnosticPhase;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeImpact;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::types::FieldRequest;
use ryo_language::{CountName, MeasurementCount};
use std::borrow::Cow;

/// The impact of a refusal of the parser's: the tokens are whole when the lexer read every one.
const fn parse_impact(lexical: SyntaxCompleteness) -> TreeImpact {
    match lexical {
        SyntaxCompleteness::Complete => TreeImpact::LexicallyComplete,
        SyntaxCompleteness::Incomplete => TreeImpact::Incomplete,
    }
}

/// Flattens reverse-ordered embedded rounds into segment write order without extra allocation in
/// the common 0-round and 1-round cases.
fn flatten_embedded_rounds(mut rounds: Vec<Vec<ModExpression>>) -> Vec<ModExpression> {
    if rounds.len() <= 1 {
        return rounds.pop().unwrap_or_default();
    }
    let total = rounds.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    for round in rounds.into_iter().rev() {
        out.extend(round);
    }
    out
}

/// Result of walking the top-level module into the bound table before dropping `Parsed<Mod>`'s tokens.
struct ModuleWalkDone {
    /// Parent position per module syntax node.
    parents: Vec<Position>,
    /// Subtree end position per module syntax node.
    ends: Vec<Position>,
    /// String literal sites discovered in the module.
    strings: Vec<StringSite>,
    /// Imported alias positions discovered in the module.
    imports: Vec<Position>,
    /// Embedded segment buffer carried through from `WalkBuffers`.
    segments: Vec<EmbeddedSite>,
    /// Open node end offsets carried through from `WalkBuffers`.
    open_ends: Vec<Offset>,
    /// Host position scratch buffer carried through from `WalkBuffers`.
    hosts: Vec<Position>,
    /// Whether the module postpones annotation evaluation.
    annotations: BindingAnnotationTiming,
    /// Whether declarations without values bind names.
    declarations: AnnotatedDeclarations,
    /// Syntax and lexical completeness of the module.
    completeness: Wholeness,
}

/// Clears `buf` and retains its allocation only if capacity stays within `RETAINED_WALK_NODE_CAP`.
pub(in super::super) fn return_bounded<T>(mut buf: Vec<T>) -> Vec<T> {
    if buf.capacity() > RETAINED_WALK_NODE_CAP {
        Vec::new()
    } else {
        buf.clear();
        buf
    }
}

/// Scratch vectors carried from one round of nested string annotations to the next.
struct StringBuffers<'p> {
    /// Unclosed nodes while the segment is written.
    open_ends: Vec<Offset>,
    /// Positions selected by the language for this round.
    hosts: Vec<Position>,
    /// Borrowed source texts used by nested segments.
    texts: Vec<NameText<'p>>,
}

impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    /// Walks `input.text` into the bound syntax table, reports diagnostics in order, drops the module's
    /// token stream before string-annotation embedding and tree publication, and returns the
    /// walked AST.
    pub(super) fn walked(&mut self, input: &WalkInput<'_>) -> WalkedAst {
        let buffers = std::mem::take(&mut self.scratch.walk);
        let Readable(source) = lexical::readable(input.text);
        let decoded = DecodedSource(source);
        let parsed = self.parse_module(&decoded, input.source_kind);
        let module_done = self.walk_module(input, buffers, &decoded, &parsed);
        // Drop the module's token stream and parser diagnostics immediately, before string-annotation
        // embedding writes into the bound table and before the reader publishes the completed tree.
        let module = parsed.into_syntax();
        let text = NameText::from(decoded.0.as_ref());
        let EmbeddedDone {
            embedded_rounds,
            node_count,
            parents,
            ends,
            segments,
            annotations,
            declarations,
            completeness,
            buffers: walk_buffers,
        } = if module_done.strings.is_empty() {
            let node_count = Count::from(module_done.parents.len());
            EmbeddedDone {
                embedded_rounds: Vec::new(),
                node_count,
                parents: module_done.parents,
                ends: module_done.ends,
                segments: module_done.segments,
                annotations: module_done.annotations,
                declarations: module_done.declarations,
                completeness: module_done.completeness,
                buffers: WalkBuffers {
                    parents: Vec::new(),
                    ends: Vec::new(),
                    strings: return_bounded(module_done.strings),
                    imports: return_bounded(module_done.imports),
                    segments: Vec::new(),
                    open_ends: return_bounded(module_done.open_ends),
                    hosts: return_bounded(module_done.hosts),
                },
            }
        } else {
            let mut nodes = Vec::with_capacity(module_done.parents.len());
            self.config.nodes.collect_mod_nodes(&module, &mut nodes);
            let tree = WalkedTree {
                nodes,
                parents: module_done.parents,
                ends: module_done.ends,
                annotations: module_done.annotations,
                declarations: module_done.declarations,
                strings: module_done.strings,
                imports: module_done.imports,
                segments: module_done.segments,
                text,
                completeness: module_done.completeness,
            };
            self.embedded(
                tree,
                StringBuffers {
                    open_ends: module_done.open_ends,
                    hosts: module_done.hosts,
                    texts: Vec::new(),
                },
                input.emit_fields,
            )
        };
        let embedded_exprs = flatten_embedded_rounds(embedded_rounds);
        let ast = WalkedAst {
            module: Some(module),
            embedded: embedded_exprs,
            node_count,
            parents,
            ends,
            segments,
            annotations,
            declarations,
            recovered: match decoded.0 {
                Cow::Borrowed(_) => None,
                Cow::Owned(recovered) => Some(TextBuffer(recovered)),
            },
            completeness,
        };
        self.scratch.walk = walk_buffers;
        ast
    }
    /// The places of the strings the walk met since it last asked that the language reads as type expressions.
    fn type_hosts(&mut self, tree: &WalkedTree<'_>, hosts: &mut Vec<Position>) {
        let scratch = &mut *self.scratch;
        let built = &mut *self.built;
        *built = Built::default();
        hosts.clear();
        if tree.strings.is_empty() {
            return;
        }
        let strings_examined = u64::try_from(tree.strings.len()).unwrap_or(u64::MAX);
        let model_mark = self
            .config
            .instruments
            .enter(PointName::from(PythonPoint::WalkModel));
        let typed = TypedTree {
            segments: &tree.segments,
            parents: &tree.parents,
            ends: &tree.ends,
            nodes: &tree.nodes,
            annotations: tree.annotations,
            declarations: tree.declarations,
        };
        self.annotations
            .form_imports(typed, &tree.imports, &mut scratch.forms);
        self.annotations.type_strings(
            &mut FormSource {
                tree: typed,
                imports: &scratch.forms,
                model: &mut scratch.model,
                built,
                path: &mut scratch.path,
            },
            &tree.strings,
            hosts,
        );
        self.config.instruments.leave(
            model_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_STRINGS),
                value: strings_examined.into(),
            }],
        );
    }
    /// One thing said of the file, recorded in the table.
    fn report(&mut self, metadata: DiagnosticMetadata, said: NameText<'_>, at: TextRange) {
        self.builder.diagnose_with_metadata(
            Offset::from(at.start().to_u32()),
            Offset::from(at.end().to_u32()),
            said,
            metadata,
        );
    }

    /// Reports each interval of bytes that is not UTF-8, where the parser received replacement text; answers how many there are.
    fn report_invalid_utf8(&mut self, source: ByteSlice<'_>) -> Count {
        let mut at = 0_usize;
        let mut found = 0_usize;
        for chunk in <&[u8]>::from(source).utf8_chunks() {
            at += chunk.valid().len();
            let bad = chunk.invalid().len();
            if bad > 0 {
                found = found.saturating_add(1_usize);
                self.builder.diagnose_with_metadata(
                    lexical::offset(ByteIndex(at)),
                    lexical::offset(ByteIndex(at + bad)),
                    NameText::from(NOT_UTF8),
                    DiagnosticMetadata {
                        phase: DiagnosticPhase::Parse,
                        impact: TreeImpact::Incomplete,
                        code: INVALID_UTF8,
                    },
                );
            }
            at += bad;
        }
        Count::from(found)
    }

    /// Builds a `Walker` for the top-level module of `parsed`, reusing the capacities in `buffers`.
    pub(super) fn module_walker<'b, 't>(
        &'b mut self,

        parsed: &'t Parsed<Mod>,
        input: &WalkInput<'_>,
        future_annotations: FutureAnnotations,
        mut buffers: WalkBuffers,
    ) -> ModuleWalkSetup<'b, 't, T, N, G> {
        buffers.parents.clear();
        buffers.ends.clear();
        buffers.strings.clear();
        buffers.imports.clear();
        buffers.segments.clear();
        buffers.open_ends.clear();
        buffers.hosts.clear();
        let fields_capacity = if input.emit_fields == FieldRequest::Wanted {
            64_usize
        } else {
            0_usize
        };
        let walker = Walker {
            node_fields: &self.config.node_fields,
            nodes: &self.config.nodes,
            builder: &mut *self.builder,
            tokens: parsed.tokens(),
            next: TokenIndex(0),
            written: Offset::from(0),
            ends: buffers.open_ends,
            strings: Vec::new(),
            parsed_tokens: parsed.tokens(),
            refused: Vec::new(),
            future_annotations,
            annotations_deferred: super::future::annotations_deferred(
                future_annotations,
                input.source_kind,
            ),
            declarations: super::future::annotated_declarations(input.source_kind),
            length: lexical::offset(ByteIndex(<&[u8]>::from(input.text).len())),
            parents: buffers.parents,
            subtree_ends: buffers.ends,
            open: Vec::with_capacity(32),
            fields: Vec::with_capacity(fields_capacity),
            origin: Offset::from(0),
            host: None,
            annotating: Depth(0),
            literals: buffers.strings,
            imports: buffers.imports,
            emit_fields: input.emit_fields,
        };
        ModuleWalkSetup {
            walker,
            segments: buffers.segments,
            hosts: buffers.hosts,
        }
    }

    /// Emits parser, unsupported-syntax, semantic, and walker-refusal diagnostics into the bound table.
    fn emit_diagnostics(
        &mut self,
        source_kind: PythonSourceKind,

        parsed: &Parsed<Mod>,
        future: FutureDirectives,
        refused: &[ParserRefusal],
        lexical: SyntaxCompleteness,
    ) {
        for error in parsed.errors() {
            let message = error.error.to_string();
            self.report(
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: parse_impact(lexical),
                    code: PARSER_ERROR,
                },
                NameText::from(message.as_str()),
                error.location,
            );
        }
        for error in parsed.unsupported_syntax_errors() {
            let message = error.to_string();
            self.report(
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Validation,
                    impact: TreeImpact::Preserved,
                    code: UNSUPPORTED_SYNTAX,
                },
                NameText::from(message.as_str()),
                error.range,
            );
        }
        let mut semantic = Vec::new();
        if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            let target =
                options_service::options(source_kind, self.config.settings.target_version())
                    .target_version();
            let scope = self.module_scope(module);
            semantic = self.declarations(module, scope);
            semantic.extend(self.annotations(module, target, future.annotations));
        }
        semantic.extend(future.errors);
        for error in semantic {
            self.report(
                DiagnosticMetadata {
                    phase: error.phase,
                    impact: error.impact,
                    code: error.code,
                },
                NameText::from(error.message.0.as_str()),
                error.range,
            );
        }
        for refusal in refused {
            let metadata = if refusal.metadata.impact == TreeImpact::Incomplete
                && refusal.metadata.phase == DiagnosticPhase::Parse
            {
                DiagnosticMetadata {
                    phase: refusal.metadata.phase,
                    impact: parse_impact(lexical),
                    code: refusal.metadata.code,
                }
            } else {
                refusal.metadata
            };
            self.report(
                metadata,
                NameText::from(refusal.said.0.as_str()),
                refusal.at,
            );
        }
    }

    /// Selects the host strings for this round and keeps the enclosing AST alive
    /// while nested annotations borrow from it.
    fn embedded<'p>(
        &mut self,

        mut tree: WalkedTree<'p>,
        buffers: StringBuffers<'p>,
        emit_fields: FieldRequest,
    ) -> EmbeddedDone {
        let StringBuffers {
            mut open_ends,
            mut hosts,
            mut texts,
        } = buffers;
        hosts.clear();
        self.type_hosts(&tree, &mut hosts);
        tree.strings.clear();
        if hosts.is_empty() {
            return embedded::finish_embedded(tree, open_ends, hosts, Vec::new());
        }
        let round_exprs =
            self.write_round(&mut tree, &mut open_ends, &hosts, &mut texts, emit_fields);
        if round_exprs.is_empty() || tree.strings.is_empty() {
            let embedded_rounds = if round_exprs.is_empty() {
                Vec::new()
            } else {
                vec![round_exprs]
            };
            return embedded::finish_embedded(tree, open_ends, hosts, embedded_rounds);
        }
        let mut tree: WalkedTree<'_> = tree;
        tree.nodes
            .reserve_exact(tree.parents.len().saturating_sub(tree.nodes.len()));
        self.config
            .nodes
            .collect_expr_nodes(&round_exprs, &mut tree.nodes);
        let mut done = self.embedded(
            tree,
            StringBuffers {
                open_ends,
                hosts,
                texts,
            },
            emit_fields,
        );
        done.embedded_rounds.push(round_exprs);
        done
    }

    /// Computes syntax and lexical completeness after walking `parsed`.
    fn wholeness_of(
        &self,
        parsed: &Parsed<Mod>,
        text: ByteSlice<'_>,
        utf8: Flag,
        refused: &[ParserRefusal],
        unreadable: Count,
    ) -> Wholeness {
        let has_impacting_refusal = refused
            .iter()
            .any(|refusal| refusal.metadata.impact != TreeImpact::Preserved);
        let lexical = if !parsed.errors().is_empty() || has_impacting_refusal {
            if utf8 == Flag::Raised && self.complete(parsed, text).0 {
                SyntaxCompleteness::Complete
            } else {
                SyntaxCompleteness::Incomplete
            }
        } else if usize::from(unreadable) > 0 {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        };
        let syntax =
            if parsed.errors().is_empty() && !has_impacting_refusal && usize::from(unreadable) == 0
            {
                SyntaxCompleteness::Complete
            } else {
                SyntaxCompleteness::Incomplete
            };
        Wholeness { syntax, lexical }
    }

    /// Walks an already-parsed module into the bound table and emits diagnostics, returning the collected
    /// metadata without retaining any borrow on `parsed`.
    fn walk_module(
        &mut self,
        input: &WalkInput<'_>,

        buffers: WalkBuffers,
        source: &DecodedSource<'_>,
        parsed: &Parsed<Mod>,
    ) -> ModuleWalkDone {
        let source = &source.0;
        let WalkInput {
            text, source_kind, ..
        } = *input;
        let utf8 = matches!(source, Cow::Borrowed(_));
        self.builder
            .set_syntax_acceptance(if utf8 && parsed.errors().is_empty() {
                SyntaxAcceptance::Accepted
            } else {
                SyntaxAcceptance::Rejected
            });
        let future = if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            self.directives(module)
        } else {
            FutureDirectives {
                annotations: FutureAnnotations(false),
                errors: Vec::new(),
            }
        };
        let future_annotations = future.annotations;
        let ModuleWalkSetup {
            walker,
            segments,
            hosts,
        } = self.write_module(parsed, input, future_annotations, buffers);
        let Walker {
            ends: open_ends,
            parents,
            subtree_ends,
            refused,
            literals,
            imports,
            ..
        } = walker;
        let unreadable = if source.len() == <&[u8]>::from(text).len() && !utf8 {
            self.report_invalid_utf8(text)
        } else {
            Count::from(0_usize)
        };
        let utf8_flag = if utf8 { Flag::Raised } else { Flag::Lowered };
        let completeness = self.wholeness_of(parsed, text, utf8_flag, &refused, unreadable);
        self.emit_diagnostics(source_kind, parsed, future, &refused, completeness.lexical);
        let annotations = if super::future::annotations_deferred(future_annotations, source_kind)
            == Flag::Raised
        {
            BindingAnnotationTiming::Deferred
        } else {
            BindingAnnotationTiming::Immediate
        };
        ModuleWalkDone {
            parents,
            ends: subtree_ends,
            strings: literals,
            imports,
            segments,
            open_ends,
            hosts,
            annotations,
            declarations: super::future::annotated_declarations(source_kind),
            completeness,
        }
    }
}

/// Parse the entire module before processing its embedded expressions.
trait ModuleWalkServicePort {
    /// Parse under the selected target version.
    fn parse_module(&self, source: &DecodedSource<'_>, kind: PythonSourceKind) -> Parsed<Mod>;
}
impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> ModuleWalkServicePort for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    /// Parses the complete module under the configured target version.
    fn parse_module(&self, source: &DecodedSource<'_>, kind: PythonSourceKind) -> Parsed<Mod> {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.parse_module)
        )));
        let result = ruff_python_parser::parse_unchecked(&source.0, self.module_options(kind));
        self.config.instruments.leave(mark, &[]);
        result
    }
}
