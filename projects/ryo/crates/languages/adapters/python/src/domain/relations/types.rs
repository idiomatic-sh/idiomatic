//! Concrete file views of the Python relation catalog.

use crate::domain::binding_facts::types::BindingWriter;
use crate::domain::lexical_facts::types::LexicalWriter;
use crate::domain::model_view::types::{Analysed, Built, FillBuffers, SemanticModel};
use crate::domain::model_view::types::{PythonSemantics, SemanticProvider};
use crate::domain::node::types::{SyntaxFile, TypedIndex, WalkedAst};
use crate::domain::standard_library::types::TargetVersion;
use ryo_language::{FileId, FileTree};

/// One walked file as the fillers read it: its syntax in place, the language version it is read under, and its semantic model,
/// built by the first fill that needs it.
#[derive(Debug)]
pub(crate) struct PythonFile<'f, I> {
    /// File-wide binding rows.
    pub(crate) bindings: &'f BindingWriter<I>,
    /// File-wide lexical rows.
    pub(crate) lexical: &'f LexicalWriter<I>,
    /// Keyed semantic rows bound to the walk.
    pub(crate) keyed: &'f crate::domain::keyed_rows::service::KeyedRowsService<I>,

    /// Lazy semantic builder lent by the linked walk.
    pub(crate) builder: &'f <PythonSemantics as SemanticProvider>::Builder<I>,
    /// Named regions lent by the linked walk.
    pub(crate) indentation: &'f crate::domain::indent_region::service::IndentRegionService<I>,
    /// File-level evaluations writer.
    pub(crate) evaluations:
        &'f crate::domain::annotation_evaluation::service::AnnotationEvaluationService<I>,
    /// File-level terminals writer.
    pub(crate) terminals: &'f crate::domain::terminal_facts::service::TerminalFactsService<I>,
    /// Whole-file expression shapes.
    pub(crate) shapes: &'f crate::domain::shape_facts::service::ShapeFactsService<I>,
    /// Whole-file expression keys.
    pub(crate) keys: &'f crate::domain::key_facts::service::KeyFactsService<I>,
    /// Renderer for individual syntax requests.
    pub(crate) renderer: &'f crate::domain::rendering::service::RenderingService<I>,
    /// Whole-file expression types.
    pub(crate) types: &'f crate::domain::type_facts::service::TypeFactsService<I>,
    /// Token layout lent by the linked walk.
    pub(crate) layout: &'f crate::domain::layout_facts::service::LayoutFactsService<I>,
    /// The file tree, the typed node of each syntax node and the text.
    pub(crate) syntax: SyntaxFile<'f, I>,
    /// The language version the file is read under.
    pub(crate) target: TargetVersion,
    /// The semantic model, lent from the worker's buffers.
    pub(crate) model: &'f mut SemanticModel,
    /// The parts of the model this file has built.
    pub(crate) built: Built,
    /// The analyses of the whole file this file has run for its fills by key.
    pub(crate) analysed: Analysed,
    /// The buffers the fillers write through, lent from the worker's.
    pub(crate) buffers: &'f mut FillBuffers,
}

/// One walked file paired with the walk's borrowed ports (composed once at link time).
#[derive(Debug)]
pub(crate) struct PythonWalkFile<'f, N, B, F, L, I> {
    /// File-wide binding rows.
    pub(crate) bindings: &'f BindingWriter<I>,
    /// File-wide lexical rows.
    pub(crate) lexical: &'f LexicalWriter<I>,
    /// Keyed semantic rows bound to the walk.
    pub(crate) keyed: &'f crate::domain::keyed_rows::service::KeyedRowsService<I>,

    /// Lazy semantic builder lent by the linked walk.
    pub(crate) builder: &'f <PythonSemantics as SemanticProvider>::Builder<I>,
    /// Named regions lent by the linked walk.
    pub(crate) indentation: &'f crate::domain::indent_region::service::IndentRegionService<I>,
    /// File-level evaluations writer.
    pub(crate) evaluations:
        &'f crate::domain::annotation_evaluation::service::AnnotationEvaluationService<I>,
    /// File-level terminals writer.
    pub(crate) terminals: &'f crate::domain::terminal_facts::service::TerminalFactsService<I>,
    /// Whole-file expression shapes.
    pub(crate) shapes: &'f crate::domain::shape_facts::service::ShapeFactsService<I>,
    /// Whole-file expression keys.
    pub(crate) keys: &'f crate::domain::key_facts::service::KeyFactsService<I>,
    /// Renderer for individual syntax requests.
    pub(crate) renderer: &'f crate::domain::rendering::service::RenderingService<I>,
    /// Whole-file expression types.
    pub(crate) types: &'f crate::domain::type_facts::service::TypeFactsService<I>,
    /// Token layout lent by the linked walk.
    pub(crate) layout: &'f crate::domain::layout_facts::service::LayoutFactsService<I>,
    /// Finalized engine node table.
    pub(crate) table: &'f FileTree<I>,
    /// Stripped syntax AST lent for the duration of the visit.
    pub(crate) ast: &'f WalkedAst<'f>,
    /// File identifier for the run.
    pub(crate) file_id: FileId,
    /// Language version the file is read under.
    pub(crate) target: TargetVersion,
    /// Semantic model buffers lent from the worker.
    pub(crate) model: &'f mut SemanticModel,
    /// Parts of the semantic model built for this file.
    pub(crate) built: Built,
    /// Whole-file analyses built for this file.
    pub(crate) analysed: Analysed,
    /// Reusable filler buffers lent from the worker.
    pub(crate) buffers: &'f mut FillBuffers,
    /// Pre-order typed node index materialized lazily on the first filler that reads typed AST.
    pub(crate) typed: std::cell::OnceCell<TypedIndex<'f>>,
    /// Borrowed per-file notes codec from the walk's ports.
    pub(crate) notes: &'f N,
    /// Borrowed brace-format parser adapter.
    pub(crate) brace_format: &'f B,
    /// Borrowed percent-format parser adapter.
    pub(crate) format_syntax: &'f F,
    /// Borrowed string-annotation parser adapter.
    pub(crate) literal_expression: &'f L,
}
