//! The types of the model's `view` part: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::annotation_evaluation::types::AnnotationScratch;
use crate::domain::expression_types::types::Resolution;
use crate::domain::format_syntax::types::FormatParseResult;
use crate::domain::layout_facts::types::{FileLines, IndentationRegion, LinkIndex};
use crate::domain::model::types::{BindingSchedule, KeyClass, KeyTable, KeyWord, TextBuffer};
use crate::domain::model_definitions::types::DefinitionModel;
use crate::domain::model_flow::types::{FlowModel, ScheduleOrder};
use crate::domain::model_lexical::types::{LexicalModel, TypedTree};
use crate::domain::model_names::types::{FactWords, NameTable};
use crate::domain::model_resolution::types::ResolutionModel;
use crate::domain::node::types::{SyntaxFile, TypedIndex, WalkBuffers, WalkedAst};
use crate::domain::spec_facts::types::OwnedField;
use crate::domain::standard_library::types::TargetVersion;
use crate::domain::token_links::types::Opener;
use core::cell::OnceCell;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::author::concepts::keys::types::ShapeWord;
use ryo_language::author::types::SyntaxCompleteness;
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
#[derive(Debug, Clone, Copy)]
pub(crate) struct ModelRead<'v> {
    /// The model.
    pub model: &'v SemanticModel,
    /// The file's node table.
    pub table: &'v FileColumns,
    /// The parser's nodes, as the model read them.
    pub tree: TypedTree<'v, 'v>,
    /// The file's number in the run.
    pub file: FileId,
    /// Whether the syntax was read in full: a file whose syntax is not whole gives no complete answer from its model.
    pub syntax: SyntaxCompleteness,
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

/// The imports of a file that can name a typing form: the places of the aliases that bring a name of a typing module, and of
/// those that bring a name of another module with generic classes. Kept by the worker from file to file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FormImports {
    /// The aliases of `typing` and `typing_extensions`.
    pub typing: Vec<Position>,
    /// The aliases of the other modules with generic classes.
    pub generic: Vec<Position>,
}

/// Reusable parser state shared by the module walk and embedded annotation rounds.
#[derive(Debug, Default)]
pub(crate) struct PythonScratch {
    /// The semantic model's buffers.
    pub(crate) model: SemanticModel,
    /// Imports naming typing forms during annotation expansion.
    pub(crate) forms: FormImports,
    /// Name assembled while resolving annotation hosts.
    pub(crate) path: QualifiedPath,
    /// Reusable syntax traversal buffers.
    pub(crate) walk: WalkBuffers,
}

/// Tree and Python model lent by the bound reader for one visit.
pub(crate) struct ParsedModule<'a> {
    /// Published engine tree.
    pub(crate) table: &'a FileColumns,
    /// Token-free module and embedded expressions.
    pub(crate) ast: &'a WalkedAst,
    /// Semantic buffers shared with string annotation resolution.
    pub(crate) model: &'a mut SemanticModel,
    /// Parts of the model already computed for this tree.
    pub(crate) built: Built,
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
    pub(crate) format_parses: Vec<Option<FormatParseResult>>,
}

/// One walked file as the fillers read it: its syntax in place, the language version it is read under, and its semantic model,
/// built by the first fill that needs it.
#[derive(Debug)]
pub(crate) struct PythonFile<'f> {
    /// The file tree, the typed node of each syntax node and the text.
    pub(crate) syntax: SyntaxFile<'f>,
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
pub(crate) struct PythonWalkFile<'f, N, B, F, L, G> {
    /// Finalized engine node table.
    pub(crate) table: &'f FileColumns,
    /// Stripped syntax AST lent for the duration of the visit.
    pub(crate) ast: &'f WalkedAst,
    /// Valid request text or the recovered parser text.
    pub(crate) text: NameText<'f>,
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
    /// Syntax operations selected for this worker.
    pub(crate) nodes: &'f G,
    /// Pre-order typed node index materialized lazily on the first filler that reads typed AST.
    pub(crate) typed: OnceCell<TypedIndex<'f>>,
    /// Borrowed per-file notes codec from the walk's ports.
    pub(crate) notes: &'f N,
    /// Borrowed brace-format parser adapter.
    pub(crate) brace_format: &'f B,
    /// Borrowed percent-format parser adapter.
    pub(crate) format_syntax: &'f F,
    /// Borrowed string-annotation parser adapter.
    pub(crate) literal_expression: &'f L,
}

/// The buffers a worker's walk keeps from file to file: the file view's, and what it decides the type expressions through.
#[derive(Debug)]
pub(crate) struct PythonWalkScratch {
    /// Syntax buffers and the model shared with annotation resolution.
    pub(crate) file: PythonScratch,
    /// Fill-only buffers never lent to the parser.
    pub(crate) buffers: FillBuffers,
}
