//! Concrete file views of the Python relation catalog.

use crate::domain::model_view::types::{Analysed, Built, FillBuffers, SemanticModel};
use crate::domain::node::types::{SyntaxFile, TypedIndex, WalkedAst};
use crate::domain::standard_library::types::TargetVersion;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::{FileId, FileTree};

/// One walked file as the fillers read it: its syntax in place, the language version it is read under, and its semantic model,
/// built by the first fill that needs it.
#[derive(Debug)]
pub(crate) struct PythonFile<
    'f,
    I: ryo_language::Instruments,
    M = <PythonSemantics as SemanticProvider<I>>::Builder,
> {
    /// Lazy semantic builder lent by the linked walk.
    pub(crate) builder: &'f M,
    /// Syntax row projections.
    pub(crate) nodes: &'f <PythonSemantics as SemanticProvider<I>>::Nodes,
    /// Expression child selection.
    pub(crate) children: &'f <PythonSemantics as SemanticProvider<I>>::Children,
    /// Fixed relation labels.
    pub(crate) names: &'f <PythonSemantics as SemanticProvider<I>>::Names,
    /// Unknown syntax values.
    pub(crate) unresolved: &'f <PythonSemantics as SemanticProvider<I>>::Unresolved,
    /// Lexical tree navigation.
    pub(crate) lexical: &'f <PythonSemantics as SemanticProvider<I>>::Lexical,
    /// Project expression shapes.
    pub(crate) shape_rows: &'f <PythonSemantics as SemanticProvider<I>>::ExpressionShapes,
    /// Project expression types.
    pub(crate) type_rows: &'f <PythonSemantics as SemanticProvider<I>>::ExpressionTypes,
    /// Project name facts.
    pub(crate) name_facts: &'f <PythonSemantics as SemanticProvider<I>>::NameFacts,
    /// Project standard library.
    pub(crate) standard: &'f <PythonSemantics as SemanticProvider<I>>::StandardLibrary,
    /// Identifier writer.
    pub(crate) identifiers: &'f <PythonSemantics as SemanticProvider<I>>::Identifiers,
    /// Numeric literal writer.
    pub(crate) numbers: &'f <PythonSemantics as SemanticProvider<I>>::Numbers,
    /// Bound literals reader.
    pub(crate) literals: &'f <PythonSemantics as SemanticProvider<I>>::LiteralFacts,
    /// Embedded annotation projection.
    pub(crate) embedded: &'f <PythonSemantics as SemanticProvider<I>>::Embedded,
    /// File-level evaluations writer.
    pub(crate) evaluations: &'f <PythonSemantics as SemanticProvider<I>>::AnnotationEvaluation,
    /// File-level terminals writer.
    pub(crate) terminals: &'f <PythonSemantics as SemanticProvider<I>>::TerminalFacts,
    /// Whole-file expression shapes.
    pub(crate) shapes: &'f <PythonSemantics as SemanticProvider<I>>::ShapeFacts,
    /// Whole-file expression keys.
    pub(crate) keys: &'f <PythonSemantics as SemanticProvider<I>>::KeyFacts,
    /// Whole-file expression types.
    pub(crate) types: &'f <PythonSemantics as SemanticProvider<I>>::TypeFacts,
    /// Token layout lent by the linked walk.
    pub(crate) layout: &'f <PythonSemantics as SemanticProvider<I>>::Layout,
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
pub(crate) struct PythonWalkFile<'f, N, I: ryo_language::Instruments, M> {
    /// Lazy semantic builder lent by the linked walk.
    pub(crate) builder: &'f M,
    /// Lazy indexer selected by the walk.
    pub(crate) indexer: &'f <PythonSemantics as SemanticProvider<I>>::Indexer,
    /// Named regions lent by the linked walk.
    pub(crate) indentation: &'f <PythonSemantics as SemanticProvider<I>>::Indentation,
    /// Syntax row projections.
    pub(crate) nodes: &'f <PythonSemantics as SemanticProvider<I>>::Nodes,
    /// Expression child selection.
    pub(crate) children: &'f <PythonSemantics as SemanticProvider<I>>::Children,
    /// Fixed relation labels.
    pub(crate) names: &'f <PythonSemantics as SemanticProvider<I>>::Names,
    /// Unknown syntax values.
    pub(crate) unresolved: &'f <PythonSemantics as SemanticProvider<I>>::Unresolved,
    /// Lexical tree navigation.
    pub(crate) lexical: &'f <PythonSemantics as SemanticProvider<I>>::Lexical,
    /// Project expression shapes.
    pub(crate) shape_rows: &'f <PythonSemantics as SemanticProvider<I>>::ExpressionShapes,
    /// Project expression types.
    pub(crate) type_rows: &'f <PythonSemantics as SemanticProvider<I>>::ExpressionTypes,
    /// Project name facts.
    pub(crate) name_facts: &'f <PythonSemantics as SemanticProvider<I>>::NameFacts,
    /// Project standard library.
    pub(crate) standard: &'f <PythonSemantics as SemanticProvider<I>>::StandardLibrary,
    /// Identifier writer.
    pub(crate) identifiers: &'f <PythonSemantics as SemanticProvider<I>>::Identifiers,
    /// Numeric literal writer.
    pub(crate) numbers: &'f <PythonSemantics as SemanticProvider<I>>::Numbers,
    /// Bound literals reader.
    pub(crate) literals: &'f <PythonSemantics as SemanticProvider<I>>::LiteralFacts,
    /// Embedded annotation projection.
    pub(crate) embedded: &'f <PythonSemantics as SemanticProvider<I>>::Embedded,
    /// File-level evaluations writer.
    pub(crate) evaluations: &'f <PythonSemantics as SemanticProvider<I>>::AnnotationEvaluation,
    /// File-level terminals writer.
    pub(crate) terminals: &'f <PythonSemantics as SemanticProvider<I>>::TerminalFacts,
    /// Whole-file expression shapes.
    pub(crate) shapes: &'f <PythonSemantics as SemanticProvider<I>>::ShapeFacts,
    /// Whole-file expression keys.
    pub(crate) keys: &'f <PythonSemantics as SemanticProvider<I>>::KeyFacts,
    /// Whole-file expression types.
    pub(crate) types: &'f <PythonSemantics as SemanticProvider<I>>::TypeFacts,
    /// Token layout lent by the linked walk.
    pub(crate) layout: &'f <PythonSemantics as SemanticProvider<I>>::Layout,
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
}
