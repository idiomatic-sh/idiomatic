//! Walk native source into the engine's node table: parse it, run the walker over its tree, report what the library and the
//! language said of the file, and lend the walked tree while the parse lives.
use super::super::annotation::service::AnnotationCheck;
use super::super::constants::UNREADABLE;
use super::super::constants::{
    INVALID_UTF8, NOT_UTF8, PARSER_ERROR, RETAINED_WALK_NODE_CAP, UNSUPPORTED_SYNTAX,
};
use super::super::declaration::service::DeclarationCheck;
use super::super::embedded::service::EmbeddedWriter;
use super::super::future::service::FutureImportsCheck;
use super::super::lexical::service::LexicalRecovery;
use super::super::options::service::ModuleOptions;
use super::super::types::{ByteIndex, EmbeddedDone, FutureAnnotations, FutureDirectives, Readable};
use super::super::writer::service::{ModuleProperties, ModuleWriter, WrittenModule};
use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::node_projection::interface::NodeTraversal;
use crate::domain::node_projection::types::{
    StringSite, WalkBuffers, Walked, WalkedAst, WalkedTree, Wholeness,
};
use crate::outbound::syntax::types::{PythonSourceKind, SyntaxSource};
use ruff_python_ast::{Mod, ModExpression};
use ruff_python_parser::parse_unchecked;
use ruff_text_size::TextRange;
use ryo_language::{
    ByteSlice, Count, DiagnosticMetadata, DiagnosticPhase, FieldRequest, FileTreeWriter, NameText,
    Offset, Position, SyntaxAcceptance, SyntaxCompleteness, TreeImpact, TreeWrite as _,
};
use std::borrow::Cow;

/// Whether a module's annotations are postponed: under a valid future import, or in a stub, which is never run.
fn annotations_deferred(future: FutureAnnotations, kind: PythonSourceKind) -> ryo_language::Flag {
    if future.0 || kind == PythonSourceKind::Stub {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// What a declaration `x: T` without a value does to `x` in a source of this kind: a stub, which is never run, declares `x` by
/// the typing specification; a module that runs gives it no value.
const fn annotated_declarations(
    kind: PythonSourceKind,
) -> crate::domain::model::types::AnnotatedDeclarations {
    match kind {
        PythonSourceKind::Stub => crate::domain::model::types::AnnotatedDeclarations::Declared,
        PythonSourceKind::Python => crate::domain::model::types::AnnotatedDeclarations::Unbound,
    }
}

/// The text the library reads for `bytes`: the bytes themselves when they are UTF-8, or else each byte that is not part of a
/// character replaced by one the lexer cannot read, so every offset is the file's.
fn readable(bytes: SyntaxSource<'_>) -> Readable<'_> {
    if let Ok(text) = std::str::from_utf8(bytes.0) {
        return Readable(Cow::Borrowed(text));
    }
    let mut text = String::with_capacity(bytes.0.len());
    for chunk in bytes.0.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().map(|_| UNREADABLE));
    }
    Readable(Cow::Owned(text))
}

/// Finishes multi-round embedding by dropping `tree.nodes` and bounding temporary buffers so the
/// caller can drop the module's token stream before `FileTree` finalization.
fn finish_embedded(
    tree: WalkedTree<'_>,
    open_ends: Vec<Offset>,
    hosts: Vec<Position>,
    embedded_rounds: Vec<Vec<ModExpression>>,
) -> EmbeddedDone {
    let node_count = Count::from(tree.parents.len());
    let WalkedTree {
        nodes,
        parents,
        ends,
        annotations,
        declarations,
        strings,
        imports,
        segments,
        completeness,
        ..
    } = tree;
    drop(nodes);
    EmbeddedDone {
        embedded_rounds,
        node_count,
        parents,
        ends,
        segments,
        annotations,
        declarations,
        completeness,
        buffers: WalkBuffers {
            parents: Vec::new(),
            ends: Vec::new(),
            strings: return_bounded(strings),
            imports: return_bounded(imports),
            segments: Vec::new(),
            open_ends: return_bounded(open_ends),
            hosts: return_bounded(hosts),
        },
    }
}

/// One thing said of the file, recorded in the table.
fn report(
    builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    metadata: DiagnosticMetadata,
    said: NameText<'_>,
    at: TextRange,
) {
    builder.diagnose_with_metadata(
        Offset::from(at.start().to_u32()),
        Offset::from(at.end().to_u32()),
        said,
        metadata,
    );
}

/// Reports each interval of bytes that is not UTF-8, where the parser received replacement text; answers how many there are.
fn report_invalid_utf8(
    builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    source: ByteSlice<'_>,
) -> Count {
    let mut at = 0_usize;
    let mut found = 0_usize;
    for chunk in <&[u8]>::from(source).utf8_chunks() {
        at += chunk.valid().len();
        let bad = chunk.invalid().len();
        if bad > 0 {
            found = found.saturating_add(1_usize);
            builder.diagnose_with_metadata(
                Offset::from(ByteIndex(at)),
                Offset::from(ByteIndex(at + bad)),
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

/// The impact of a refusal of the parser's: the tokens are whole when the lexer read every one.
const fn parse_impact(lexical: SyntaxCompleteness) -> TreeImpact {
    match lexical {
        SyntaxCompleteness::Complete => TreeImpact::LexicallyComplete,
        SyntaxCompleteness::Incomplete => TreeImpact::Incomplete,
    }
}

/// Immutable per-file inputs passed into `visit_parsed`.
pub(crate) struct WalkInput<'a> {
    /// Raw source bytes.
    pub(crate) text: SyntaxSource<'a>,
    /// Python vs stub source kind.
    pub(crate) source_kind: PythonSourceKind,
    /// Whether the caller requested grammar field codes on emitted tree elements.
    pub(crate) emit_fields: FieldRequest,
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

/// Result of walking the top-level module into `builder` before dropping `Parsed<Mod>`'s tokens.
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
    segments: Vec<crate::domain::model_lexical::types::EmbeddedSite>,
    /// Open node end offsets carried through from `WalkBuffers`.
    open_ends: Vec<Offset>,
    /// Host position scratch buffer carried through from `WalkBuffers`.
    hosts: Vec<Position>,
    /// Whether the module postpones annotation evaluation.
    annotations: BindingAnnotationTiming,
    /// Whether declarations without values bind names.
    declarations: crate::domain::model::types::AnnotatedDeclarations,
    /// Syntax and lexical completeness of the module.
    completeness: Wholeness,
}

/// Clears `buf` and retains its allocation only if capacity stays within `RETAINED_WALK_NODE_CAP`.
fn return_bounded<T>(mut buf: Vec<T>) -> Vec<T> {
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

/// The target used to parse this very module also governs its semantic diagnostics.
struct ParsedModule {
    /// Parsed file and recovery diagnostics.
    parsed: ruff_python_parser::Parsed<Mod>,
    /// Native target selected by the options pass.
    target: ruff_python_ast::PythonVersion,
}

/// Walk and lend the parsed tree while its source remains live.
pub(crate) trait SyntaxWalk<I: ryo_language::Instruments> {
    /// Walks `input.text` into `builder`'s table, reports diagnostics in order, drops the module's
    /// token stream BEFORE string-annotation embedding and `FileTree` finalization, and lends the
    /// walked AST.
    fn walked<Read>(
        &self,
        input: &WalkInput<'_>,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: WalkBuffers,
        read: &mut Read,
    ) -> WalkBuffers
    where
        Read: FnMut(Walked<'_, '_, '_, I>, &mut Vec<Position>);
}

/// Passes bound by the parser composition root.
pub(in super::super) struct WalkParts<T, O, F, L, D, A, W, E> {
    /// Parser node traversal.
    pub(in super::super) nodes: std::sync::Arc<T>,
    /// Native parser configuration.
    pub(in super::super) options: O,
    /// Module directives.
    pub(in super::super) future: F,
    /// Lexical coverage after a parse error.
    pub(in super::super) lexical: L,
    /// Declaration diagnostics.
    pub(in super::super) declarations: D,
    /// Annotation diagnostics.
    pub(in super::super) annotations: A,
    /// Source-order tree emitter.
    pub(in super::super) writer: std::sync::Arc<W>,
    /// String annotation expansion.
    pub(in super::super) embedded: E,
}

/// Coordinates the native passes over a single parse.
pub(in super::super) struct WalkService<I, T, O, F, L, D, A, W, E> {
    /// Kit for measuring the whole-file parse.
    instruments: I,
    /// Parser passes shared across files.
    parts: WalkParts<T, O, F, L, D, A, W, E>,
}

impl<
    I: ryo_language::Instruments,
    T: NodeTraversal,
    O: ModuleOptions,
    F: FutureImportsCheck,
    L: LexicalRecovery,
    D: DeclarationCheck,
    A: AnnotationCheck,
    W: ModuleWriter<I>,
    E: EmbeddedWriter<I>,
> SyntaxWalk<I> for WalkService<I, T, O, F, L, D, A, W, E>
{
    fn walked<Read>(
        &self,
        input: &WalkInput<'_>,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: WalkBuffers,
        read: &mut Read,
    ) -> WalkBuffers
    where
        Read: FnMut(Walked<'_, '_, '_, I>, &mut Vec<Position>),
    {
        let Readable(source) = readable(input.text);
        let decoded = super::super::types::DecodedSource(source);
        let parsed = self.parse_module(&decoded, input.source_kind);
        let module_done = self.walk_module(input, builder, buffers, &decoded, &parsed);
        // Drop the module's token stream and parser diagnostics immediately, before string-annotation
        // embedding writes into `builder` and before `FileTree` finalization runs inside `Walked::Whole`.
        let module = parsed.parsed.into_syntax();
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
            buffers: mut walk_buffers,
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
            self.parts.nodes.collect_mod_nodes(&module, &mut nodes);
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
                builder,
                tree,
                StringBuffers {
                    open_ends: module_done.open_ends,
                    hosts: module_done.hosts,
                    texts: Vec::new(),
                },
                input.emit_fields,
                read,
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
            text,
            completeness,
        };
        let mut unused_hosts = Vec::new();
        read(Walked::Whole(builder, &ast), &mut unused_hosts);
        walk_buffers.parents = return_bounded(ast.parents);
        walk_buffers.ends = return_bounded(ast.ends);
        walk_buffers.segments = return_bounded(ast.segments);
        walk_buffers
    }
}

impl<
    I: ryo_language::Instruments,
    T: NodeTraversal,
    O: ModuleOptions,
    F: FutureImportsCheck,
    L: LexicalRecovery,
    D: DeclarationCheck,
    A: AnnotationCheck,
    W: ModuleWriter<I>,
    E: EmbeddedWriter<I>,
> WalkService<I, T, O, F, L, D, A, W, E>
{
    /// Bind the worker to the adapter's selected passes.
    pub(in super::super) const fn new(
        parts: WalkParts<T, O, F, L, D, A, W, E>,
        instruments: I,
    ) -> Self {
        Self { instruments, parts }
    }
    /// Emits parser, unsupported-syntax, semantic, and walker-refusal diagnostics into `builder`.
    fn emit_diagnostics(
        &self,
        target: ruff_python_ast::PythonVersion,
        builder: &mut FileTreeWriter<'_, I>,
        parsed: &ruff_python_parser::Parsed<Mod>,
        future: FutureDirectives,
        refused: &[super::super::types::ParserRefusal],
        lexical: SyntaxCompleteness,
    ) {
        for error in parsed.errors() {
            let message = error.error.to_string();
            report(
                builder,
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
            report(
                builder,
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
            semantic = self.parts.declarations.declarations(module);
            semantic.extend(
                self.parts
                    .annotations
                    .annotations(module, target, future.annotations),
            );
        }
        semantic.extend(future.errors);
        for error in semantic {
            report(
                builder,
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
            report(
                builder,
                metadata,
                NameText::from(refusal.said.0.as_str()),
                refusal.at,
            );
        }
    }

    /// Selects the host strings for this round and keeps the enclosing AST alive
    /// while nested annotations borrow from it.
    fn embedded<'p, Read>(
        &self,
        builder: &mut FileTreeWriter<'_, I>,
        mut tree: WalkedTree<'p>,
        buffers: StringBuffers<'p>,
        emit_fields: FieldRequest,
        read: &mut Read,
    ) -> EmbeddedDone
    where
        Read: FnMut(Walked<'_, '_, '_, I>, &mut Vec<Position>),
    {
        let StringBuffers {
            mut open_ends,
            mut hosts,
            mut texts,
        } = buffers;
        hosts.clear();
        read(Walked::Strings(&tree), &mut hosts);
        tree.strings.clear();
        if hosts.is_empty() {
            return finish_embedded(tree, open_ends, hosts, Vec::new());
        }
        let round_exprs = self.parts.embedded.write_round(
            builder,
            &mut tree,
            &mut open_ends,
            &hosts,
            &mut texts,
            emit_fields,
        );
        if round_exprs.is_empty() || tree.strings.is_empty() {
            let embedded_rounds = if round_exprs.is_empty() {
                Vec::new()
            } else {
                vec![round_exprs]
            };
            return finish_embedded(tree, open_ends, hosts, embedded_rounds);
        }
        let mut tree: WalkedTree<'_> = tree;
        tree.nodes
            .reserve_exact(tree.parents.len().saturating_sub(tree.nodes.len()));
        self.parts
            .nodes
            .collect_expr_nodes(&round_exprs, &mut tree.nodes);
        let mut done = self.embedded(
            builder,
            tree,
            StringBuffers {
                open_ends,
                hosts,
                texts,
            },
            emit_fields,
            read,
        );
        done.embedded_rounds.push(round_exprs);
        done
    }

    /// Parses the complete module under the configured target version.
    fn parse_module(
        &self,
        source: &super::super::types::DecodedSource<'_>,
        kind: PythonSourceKind,
    ) -> ParsedModule {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.parse_module)
            )));
        let options = self.parts.options.module_options(kind);
        let result = ParsedModule {
            target: options.target_version(),
            parsed: parse_unchecked(&source.0, options),
        };
        self.instruments.leave(mark, &[]);
        result
    }

    /// Computes syntax and lexical completeness after walking `parsed`.
    fn wholeness_of(
        &self,
        parsed: &ruff_python_parser::Parsed<Mod>,
        text: ByteSlice<'_>,
        utf8: ryo_language::Flag,
        refused: &[super::super::types::ParserRefusal],
        unreadable: Count,
    ) -> Wholeness {
        let has_impacting_refusal = refused
            .iter()
            .any(|refusal| refusal.metadata.impact != TreeImpact::Preserved);
        let lexical = if !parsed.errors().is_empty() || has_impacting_refusal {
            if utf8 == ryo_language::Flag::Raised && self.parts.lexical.complete(parsed, text).0 {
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

    /// Walks an already-parsed module into `builder` and emits diagnostics, returning the collected
    /// metadata without retaining any borrow on `parsed`.
    fn walk_module(
        &self,
        input: &WalkInput<'_>,
        builder: &mut FileTreeWriter<'_, I>,
        buffers: WalkBuffers,
        source: &super::super::types::DecodedSource<'_>,
        file: &ParsedModule,
    ) -> ModuleWalkDone {
        let parsed = &file.parsed;
        let source = &source.0;
        let WalkInput {
            text, source_kind, ..
        } = *input;
        let utf8 = matches!(source, Cow::Borrowed(_));
        builder.set_syntax_acceptance(if utf8 && parsed.errors().is_empty() {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        });
        let future = if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            self.parts.future.directives(module)
        } else {
            FutureDirectives {
                annotations: FutureAnnotations(false),
                errors: Vec::new(),
            }
        };
        let future_annotations = future.annotations;
        let deferred = annotations_deferred(future_annotations, source_kind);
        let declarations = annotated_declarations(source_kind);
        let properties = ModuleProperties {
            future: future_annotations,
            deferred,
            declarations,
            length: Offset::from(ByteIndex(text.0.len())),
            emit_fields: input.emit_fields,
        };
        let WrittenModule {
            buffers:
                WalkBuffers {
                    parents,
                    ends,
                    strings,
                    imports,
                    segments,
                    open_ends,
                    hosts,
                },
            refused,
        } = self
            .parts
            .writer
            .write_module(builder, parsed, properties, buffers);
        let unreadable = if source.len() == text.0.len() && !utf8 {
            report_invalid_utf8(builder, ByteSlice::from(text.0))
        } else {
            Count::from(0_usize)
        };
        let utf8_flag = if utf8 {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        };
        let completeness = self.wholeness_of(
            parsed,
            ByteSlice::from(text.0),
            utf8_flag,
            &refused,
            unreadable,
        );
        self.emit_diagnostics(
            file.target,
            builder,
            parsed,
            future,
            &refused,
            completeness.lexical,
        );
        let annotations = if deferred == ryo_language::Flag::Raised {
            BindingAnnotationTiming::Deferred
        } else {
            BindingAnnotationTiming::Immediate
        };
        ModuleWalkDone {
            parents,
            ends,
            strings,
            imports,
            segments,
            open_ends,
            hosts,
            annotations,
            declarations,
            completeness,
        }
    }
}
