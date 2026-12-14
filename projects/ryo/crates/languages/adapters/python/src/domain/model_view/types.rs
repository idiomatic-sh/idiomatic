//! The types of the model's `view` part: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::model::types::BindingSchedule;
use crate::domain::model_definitions::types::DefinitionModel;
use crate::domain::model_flow::types::{FlowModel, ScheduleOrder};
use crate::domain::model_lexical::types::LexicalModel;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_names::types::{FactWords, NameTable};
use crate::domain::model_resolution::types::ResolutionModel;
use crate::domain::standard_library::types::TargetVersion;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::{FileId, FileTree};
use std::cell::RefCell;

/// Which part of the model a filler reads: the flow part needs the lexical part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModelPart {
    /// No part: the filler reads the table and the file's number alone, and the model is left as it is.
    Nothing,
    /// Scopes, names, declarations and definitions.
    Lexical,
    /// The lexical part, and the one definition the static rule gives every name that is read.
    Resolution,
    /// The lexical part, and the schedule interpreted: events, reads, uses and shadows.
    Flow,
    /// The flow part, and its reads listed by the name each reads: what a fill of the reads of one name looks its name up in.
    ReadsByName,
    /// The flow part, and its shadows listed by the binding of each: what a fill of the shadows of one binding looks it up in.
    ShadowsByBinding,
    /// The flow part, and its reads listed by the name expression of each: what a fill of the lookup path of one read looks
    /// the read up in.
    ReadsByNode,
}

/// What a filler reads once the model is built.
#[derive(Debug)]
pub(crate) struct ModelRead<'v, I> {
    /// The model.
    pub model: &'v SemanticModel,
    /// The file's node table.
    pub table: &'v FileTree<I>,
    /// The parser's nodes, as the model read them.
    pub tree: TypedTree<'v, 'v>,
    /// The file's number in the run.
    pub file: FileId,
    /// Whether the syntax was read in full: a file whose syntax is not whole gives no complete answer from its model.
    pub syntax: ryo_language::SyntaxCompleteness,
}
impl<I> Copy for ModelRead<'_, I> {}
impl<I> Clone for ModelRead<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// The text of a dotted or qualified name being written.
#[derive(Clone, Debug, Default)]
pub(crate) struct QualifiedPath(pub String);

/// The model of one file: per-worker buffers, cleared and refilled per file, never reallocated.
#[derive(Clone, Debug, Default)]
pub(crate) struct SemanticModel {
    /// The language target the file is read for: the walk sets it from its settings when it makes the view.
    pub target: TargetVersion,
    /// The names of the file.
    pub names: NameTable,
    /// What each node is to the name rules, and the scope it is evaluated in.
    pub lexical: LexicalModel,
    /// The definitions, and the static resolution of the names that are read.
    pub definitions: DefinitionModel,
    /// The one definition each name that is read resolves to.
    pub resolution: ResolutionModel,
    /// The names in evaluation order.
    pub schedule: BindingSchedule,
    /// The schedule interpreted.
    pub flow: FlowModel,
    /// The words the fillers have written for the file in hand, kept from one filler to the next.
    pub words: RefCell<FactWords>,
    /// The buffers of the fill that runs the schedule in order.
    pub schedule_order: RefCell<ScheduleOrder>,
    /// Reusable qualified-path text buffer for `reference` and `qualified-name` fills.
    pub qualified_path: RefCell<QualifiedPath>,
}

/// Whether a part of the model is built for the file in hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PartState {
    /// Not yet.
    #[default]
    Pending,
    /// It is.
    Ready,
}

/// Which parts of the model this file has built so far; a view made for a file starts with none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Built {
    /// The lexical part.
    pub lexical: PartState,
    /// The static resolution.
    pub resolution: PartState,
    /// The flow part.
    pub flow: PartState,
    /// The reads listed by name.
    pub reads_by_name: PartState,
    /// The shadows listed by binding.
    pub shadows_by_binding: PartState,
    /// The reads listed by name expression.
    pub reads_by_node: PartState,
}

use crate::domain::annotation_evaluation::types::AnnotationScratch;
use crate::domain::expression_types::types::Resolution;
use crate::domain::layout_facts::types::IndentationRegion;
use crate::domain::layout_facts::types::{FileLines, LinkIndex};
use crate::domain::model::types::KeyTable;
use crate::domain::model::types::TextBuffer;
use crate::domain::model::types::{KeyClass, KeyWord};
use crate::domain::spec_facts::types::OwnedField;
use crate::domain::token_links::types::Opener;
use ryo_language::{Position, ShapeWord};

/// The Python language as the engine walks it, over the ports `P` its walk calls. The fillers borrow their file services from the linked walk.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProviderWalk<P> {
    /// The ports the walk calls.
    pub(crate) ports: P,
}

/// The worker's direct relation readers, also used for already indexed files.
pub(crate) struct PythonWalk<I: ryo_language::Instruments> {
    /// Recorder for direct relation calls.
    pub(crate) instruments: I,
    /// The same syntax reader used by the relation items and format grammars.
    pub(crate) nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    /// String token projection shared with the source-based grammars.
    pub(crate) literals: <PythonSemantics as SemanticProvider<I>>::Literals,
    /// Reader for annotates.
    pub(crate) annotates: <PythonSemantics as SemanticProvider<I>>::Annotates,
    /// Reader for assigns.
    pub(crate) assigns: <PythonSemantics as SemanticProvider<I>>::Assigns,
    /// Reader for static call.
    pub(crate) static_call: <PythonSemantics as SemanticProvider<I>>::StaticCall,
    /// Reader for bytes literal.
    pub(crate) bytes_literal: <PythonSemantics as SemanticProvider<I>>::BytesLiteral,
    /// Reader for call argument.
    pub(crate) call_argument: <PythonSemantics as SemanticProvider<I>>::CallArgument,
    /// Reader for comment.
    pub(crate) comment: <PythonSemantics as SemanticProvider<I>>::Comment,
    /// Reader for decorates.
    pub(crate) decorates: <PythonSemantics as SemanticProvider<I>>::Decorates,
    /// Reader for identifier.
    pub(crate) identifier: <PythonSemantics as SemanticProvider<I>>::Identifier,
    /// Reader for interpolated string literal.
    pub(crate) interpolated_string_literal:
        <PythonSemantics as SemanticProvider<I>>::InterpolatedStringLiteral,
    /// Reader for literal properties.
    pub(crate) literal_properties: <PythonSemantics as SemanticProvider<I>>::LiteralProperties,
    /// Reader for numeric literal.
    pub(crate) numeric_literal: <PythonSemantics as SemanticProvider<I>>::NumericLiteral,
    /// Reader for parameter.
    pub(crate) parameter: <PythonSemantics as SemanticProvider<I>>::Parameter,
    /// Reader for standard library import.
    pub(crate) standard_library_import:
        <PythonSemantics as SemanticProvider<I>>::StandardLibraryImport,
    /// Reader for static import.
    pub(crate) static_import: <PythonSemantics as SemanticProvider<I>>::StaticImport,
    /// Reader for string literal.
    pub(crate) string_literal: <PythonSemantics as SemanticProvider<I>>::StringLiteral,
}

/// Which analyses of the whole file have been run for the file in hand: each is run once, by the first fill by key that reads
/// it, and every later fill by key of the file reads what it left in the worker's buffers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Analysed {
    /// The structure of every expression (`FillBuffers::shapes`).
    pub(crate) shapes: PartState,
    /// The value of every constant (`FillBuffers::keys`).
    pub(crate) keys: PartState,
    /// The basic type of every node (`FillBuffers::types`).
    pub(crate) types: PartState,
    /// What every token is linked to (`FillBuffers::links`).
    pub(crate) links: PartState,
}

/// The buffers a worker keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct PythonScratch {
    /// The semantic model's buffers.
    pub(crate) model: SemanticModel,
    /// The fillers' buffers.
    pub(crate) buffers: FillBuffers,
}

/// The buffers the fillers of a file write through: kept by the worker from file to file, so a fill allocates none of its own.
#[derive(Clone, Debug, Default)]
pub(crate) struct FillBuffers {
    /// A text a filler builds for one row.
    pub(crate) text: TextBuffer,
    /// The open brackets of a scan of the tokens.
    pub(crate) brackets: Vec<Opener>,
    /// What each token of the file is linked to.
    pub(crate) links: LinkIndex,
    /// The indentation regions of the file.
    pub(crate) regions: Vec<IndentationRegion>,
    /// Where the lines of the file start.
    pub(crate) lines: FileLines,
    /// The basic type of each node of the file.
    pub(crate) types: Vec<Resolution>,
    /// The constants of the file by their value.
    pub(crate) keys: KeyTable<KeyClass, KeyWord>,
    /// The expressions of the file by their structure.
    pub(crate) shapes: KeyTable<Position, ShapeWord>,
    /// The interpolations of the file with the f-string that holds each.
    pub(crate) owned: Vec<OwnedField>,
    /// Scratch buffers for annotation evaluation traversal.
    pub(crate) annotations: AnnotationScratch,
    /// Scratch position list reused across expression/token collection in fillers.
    pub(crate) positions: Vec<Position>,
    /// Scratch open-region stack reused by indentation-region calculation.
    pub(crate) open_regions: Vec<IndentationRegion>,
    /// Scratch percent-format parse results reused by raw-format fillers.
    pub(crate) format_parses: Vec<Option<crate::domain::format_syntax::types::FormatParseResult>>,
}

/// Materializes the file's requested stages once with the provider's bound passes.
#[derive(Clone, Debug)]
pub(crate) struct ModelBuilder<I, L, C, D, R, S, F, N, A> {
    /// Lexical operations.
    pub(crate) lexical: L,
    /// Declarations operations.
    pub(crate) declarations: C,
    /// Definitions operations.
    pub(crate) definitions: D,
    /// Resolution operations.
    pub(crate) resolution: R,
    /// Schedule operations.
    pub(crate) schedule: S,
    /// Flow operations.
    pub(crate) flow: F,
    /// Names operations.
    pub(crate) names: N,
    /// Routing operations.
    pub(crate) routing: A,

    /// Provider kit.
    pub(crate) instruments: I,
}
