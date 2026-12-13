#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod author;
mod composition;
pub mod connection;
pub mod project;
pub mod walk;

pub use author::concepts::builders::interface::Builders;
pub use author::concepts::builders::service::BuildersService;
pub use author::concepts::decoded::constants::{FLOAT_TEXT_BYTES, WRITTEN_DIGITS_BYTES};
pub use author::concepts::decoded::interface::Decoded;
pub use author::concepts::decoded::service::DecodedService;
pub use author::concepts::decoded::types::{DecodedText, FloatBits, FloatBuffer};
pub use author::concepts::diagnostics::interface::DiagnosticRows;
pub use author::concepts::diagnostics::service::DiagnosticRowsService;
pub use author::concepts::diagnostics::types::SyntaxCompleteness;
pub use author::concepts::element_reads::interface::{ElementReads, FirstTokens};
pub use author::concepts::element_reads::service::ElementReadsService;
pub use author::concepts::element_reads::types::{
    Children, Elements, FirstToken, TableBuilder, Tree,
};
pub use author::concepts::expansion_marks::interface::ExpansionMarks;
pub use author::concepts::expansion_marks::service::ExpansionMarksService;
pub use author::concepts::files::interface::Files;
pub use author::concepts::files::service::FilesService;
pub use author::concepts::flow::interface::Flow;
pub use author::concepts::flow::service::FlowService;
pub use author::concepts::flow::types::{
    BlockNumber, EdgeOrdinal, FlowBlockFact, FlowEdgeFact, FlowEdgeKind, FlowMemberFact,
    FlowStepFact, FlowStepKind, StepOrdinal,
};
pub use author::concepts::keys::interface::{KeyBatches, Keys};
pub use author::concepts::keys::service::{KeyBatchService, KeysService};
pub use author::concepts::keys::types::{
    InternedKey, KeyBatch, KeyStep, KeyWordPush, RetainedKeyIndex, ShapeWord, StructuralKeySlot,
};
pub use author::concepts::names::interface::{NameCompletion, Names};
pub use author::concepts::names::service::NamesService;
pub use author::concepts::names::types::NameStart;
pub use author::concepts::notes::interface::Notes;
pub use author::concepts::notes::service::NotesService;
pub use author::concepts::notes::types::Noted;
pub use author::concepts::project_context::interface::ProjectContext;
pub use author::concepts::project_context::service::ProjectContextService;
pub use author::concepts::shapes::interface::Shapes;
pub use author::concepts::shapes::service::{ShapePreparationService, ShapesService};
pub use author::concepts::shapes::types::{
    PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent, ShapeIndex, ShapeKey, ShapeStep,
};
pub use author::concepts::symbol_table::interface::SymbolTable;
pub use author::concepts::symbol_table::service::SymbolTableService;
pub use author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
pub use author::concepts::targets::interface::Targets;
pub use author::concepts::targets::service::TargetsService;
pub use author::concepts::targets::types::{ResolvedTarget, TargetReach, WrittenTarget};
pub use author::concepts::trees::interface::Trees;
pub use author::concepts::trees::service::{SourceTextService, TreesService};
pub use author::concepts::trees::types::{Lossless, ReadableText};
pub use author::errors::FixedNamesError;
pub use author::types::{
    ByteSlice, Bytes, CheckedNames, DependencyFingerprint, EntryObservation, FilePath, FixedNames,
    FixedWord, GivenProjectInventory, ManifestName, NameNote, ObservedEntries, ObservedEntryState,
    PrimaryFileRole, ProjectDependency, ProjectDependencyState, ProjectEntries,
    ProjectInventoryCompleteness, ProjectSearchScope, Repository, RootPath, SourcePath,
    ToolMessage, Why,
};

pub use connection::concepts::declared::types as declared;
pub use connection::concepts::fact_source::interface::FactSource;
pub use connection::concepts::file_project::interface::FileProject;
pub use connection::concepts::file_visit::interface::{FileSources, FileVisit, ParsedVisit};
pub use connection::concepts::file_visit::types::{FileFacts, ParsedFile};
pub use connection::concepts::filler_writer::interface::{
    FillDispatch, FillItem, FillRows, KeyedFillItem,
};
pub use connection::concepts::language_connection::interface::{
    Connected, NumberedReader, WalkEngine,
};
pub use connection::concepts::language_connection::types::LanguageConnection;
pub use connection::concepts::language_port::errors::LanguageError;
pub use connection::concepts::language_port::interface::LanguagePort;
pub use connection::concepts::language_port::service::BoundLanguagePortService;
pub use connection::concepts::language_port::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
pub use connection::concepts::language_selection::interface::LanguageSelection;
pub use connection::concepts::languages::types::Languages;
pub use connection::concepts::manifest::interface::ProjectEngine;
pub use connection::concepts::manifest::service::ManifestDemandService;
pub use connection::concepts::manifest::types::{
    ManifestFile, ManifestInput, ManifestItem, ManifestReader, ManifestText, PerFileSupport,
    ProjectRequest, Refused, Resolved, Support,
};
pub use connection::concepts::project_rows::interface::ProjectRows;
pub use connection::concepts::project_rows::types::ProjectFileRows;
pub use connection::concepts::source_words::interface::IdentifierTest;
pub use connection::concepts::source_words::types::SourceWords;
pub use connection::concepts::typed_reader::interface::{NumberedConsumer, TypedReader};
pub use connection::concepts::typed_reader::types::NumberedFile;
pub use connection::concepts::vocabulary::types::{
    DeclaredColumn, FieldNames, FieldSlots, LanguageBuild, LinkedName, LinkedNames,
    ParseConfigurationIdentity, SegmentSeparator, SkippedDirectory, Spelling, UnknownReasons,
    WalkKinds, WalkVocabulary, WordForm,
};
pub use connection::constants::UNRENDERED_LANGUAGE_REASON;
pub use connection::errors::{ProjectError, WalkError};
pub use connection::interface::{
    Connection, FileNotes, Fillers, NamedFills, NamedWriter, NoSyntaxRenderer, ParsedNoteWriter,
    SourceNoteWriter, SyntaxRenderer,
};
pub use connection::service::ConnectionService;

pub use connection::types::{
    Coverage, FactAnswer, FieldRequest, FileColumn, FileCompleteness, FileRelation, FileRows, Fill,
    FillCompleteness, FillExtent, FillerSentence, LanguageNaming, NamedRequest, NoteRequest,
    PartialRows, ProjectUse, Recognition, RenderSupport, VisitRequest, WalkRequest, WordRequest,
};
pub use walk::service::FillService;

pub use project::concepts::linked::interface::{ManifestMeasurement, ManifestRoute};
pub use project::concepts::linked::service::LinkedProjectService;
pub use project::concepts::linked::types::{ManifestDispatcher, ManifestPlan, RegisteredManifest};
pub use project::concepts::per_file::interface::PerFileProject;
pub use project::interface::{
    NoPerFileProject, PerFileHandle, ProjectEntryCollector, ProjectEntrySource,
};
pub use project::service::ProjectEntryService;

pub use composition::{LanguagePortService, LinkedProject, NumberedWalk, WalkFiles, language_port};
pub use connection::concepts::typed_reader::interface::RegisteredWalk;
pub use walk::concepts::numbered::interface::LanguageRegistration;
pub use walk::concepts::numbered::types::TypedWalkReader;

pub use walk::concepts::parse_memory::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES;
pub use walk::concepts::parse_memory::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
pub use walk::concepts::parse_memory::interface::{ParseMemory, ParseMemoryMetrics};
pub use walk::concepts::parse_memory::service::ParseMemoryService;
pub use walk::concepts::parse_memory::types::{
    BrokenManifestProbe, HeapBytes, ParseMemoryMultiplier, ParseMemoryReport, ParseMemorySample,
    ScratchShrinkReport, ScratchShrinkSample,
};
pub use walk::constants::UNAVAILABLE_CAPABILITY;
pub use walk::interface::WalkScratch;

pub use instrumentation::{CountName, Instruments, MeasurementCount, OutcomeName, PointName};
pub use ryo_operators::{
    ColumnSet, Demand, RenderContext, RenderOutcome, RenderReason, RenderRequest, TextCarriage,
};
pub use ryo_relations::catalog::service::name_ref_literal;
pub use ryo_relations::cells::service::{file_id_from_le_bytes, integer_from_le_bytes};
pub use ryo_relations::row_writer::types::ReportScope;
pub use ryo_relations::terms::service::{
    reason_name_literal, symbol_from_le_bytes, unknown_reason_from_le_bytes,
};
pub use ryo_relations::{
    AbsenceCause, Catalog, CatalogMembership, CatalogService, Cells, CellsService, Column,
    DeclarationKind, DependencyKind, DependencyOrigin, Expansions, FileId, Flag, Integer,
    LanguageName, Locatedness, MappingKind, Missing, NO_FILE, NO_SPAN, NO_SYMBOL, NameRef, NodeId,
    OptionalCapability, Optionality, ParameterKind, ReasonName, Relation, RelationsItem,
    ReportText, RowKind, RowWriter, Rows, Symbol, Term, Terms, TermsService, UnknownName,
    UnknownReason, Value, ValueKind, each_relation,
};
pub use ryo_relations::{
    analyzed_source::{AnalyzedSource, AnalyzedSourceColumn, AnalyzedSourceRow},
    annotates::{Annotates, AnnotatesColumn, AnnotatesRow},
    annotation_evaluation::{
        AnnotationEvaluation, AnnotationEvaluationColumn, AnnotationEvaluationRow,
    },
    assigns::{Assigns, AssignsColumn, AssignsRow},
    attribute_path::{AttributePath, AttributePathColumn, AttributePathRow},
    binding_event::{BindingEvent, BindingEventColumn, BindingEventRow},
    binding_read::{BindingRead, BindingReadColumn, BindingReadRow},
    binding_resolution::{BindingResolution, BindingResolutionColumn, BindingResolutionRow},
    binding_shadow::{BindingShadow, BindingShadowColumn, BindingShadowRow},
    binding_use::{BindingUse, BindingUseColumn, BindingUseRow},
    brace_format_field::{BraceFormatField, BraceFormatFieldColumn, BraceFormatFieldRow},
    brace_format_parse::{BraceFormatParse, BraceFormatParseColumn, BraceFormatParseRow},
    bytes_literal::{BytesLiteral, BytesLiteralColumn, BytesLiteralRow},
    call_argument::{CallArgument, CallArgumentColumn, CallArgumentRow},
    comment::{Comment, CommentColumn, CommentRow},
    compiler_feature::{CompilerFeature, CompilerFeatureColumn, CompilerFeatureRow},
    constant_key::{ConstantKey, ConstantKeyColumn, ConstantKeyRow},
    decorates::{Decorates, DecoratesColumn, DecoratesRow},
    defines::{Defines, DefinesColumn, DefinesRow},
    directive::{Directive, DirectiveColumn, DirectiveRow},
    document_link::{DocumentLink, DocumentLinkColumn, DocumentLinkRow},
    embedded_expression::{EmbeddedExpression, EmbeddedExpressionColumn, EmbeddedExpressionRow},
    entry::{Entry, EntryColumn, EntryRow},
    expression_shape::{ExpressionShape, ExpressionShapeColumn, ExpressionShapeRow},
    expression_type::{ExpressionType, ExpressionTypeColumn, ExpressionTypeRow},
    file_package::{FilePackage, FilePackageColumn, FilePackageRow},
    filesystem_executable::{
        FilesystemExecutable, FilesystemExecutableColumn, FilesystemExecutableRow,
    },
    filesystem_file::{FilesystemFile, FilesystemFileColumn, FilesystemFileRow},
    filesystem_line::{FilesystemLine, FilesystemLineColumn, FilesystemLineRow},
    filesystem_line_count::{
        FilesystemLineCount, FilesystemLineCountColumn, FilesystemLineCountRow,
    },
    filesystem_read_failure::{
        FilesystemReadFailure, FilesystemReadFailureColumn, FilesystemReadFailureRow,
    },
    flow_block::{FlowBlock, FlowBlockColumn, FlowBlockRow},
    flow_edge::{FlowEdge, FlowEdgeColumn, FlowEdgeRow},
    flow_member::{FlowMember, FlowMemberColumn, FlowMemberRow},
    flow_step::{FlowStep, FlowStepColumn, FlowStepRow},
    format_field::{FormatField, FormatFieldColumn, FormatFieldRow},
    format_parse::{FormatParse, FormatParseColumn, FormatParseRow},
    format_specification::{
        FormatSpecification, FormatSpecificationColumn, FormatSpecificationRow,
    },
    function::{Function, FunctionColumn, FunctionRow},
    function_terminal::{FunctionTerminal, FunctionTerminalColumn, FunctionTerminalRow},
    identifier::{Identifier, IdentifierColumn, IdentifierRow},
    impl_block::{ImplBlock, ImplBlockColumn, ImplBlockRow},
    implicit_symbol::{ImplicitSymbol, ImplicitSymbolColumn, ImplicitSymbolRow},
    inherits::{Inherits, InheritsColumn, InheritsRow},
    interpolated_string_literal::{
        InterpolatedStringLiteral, InterpolatedStringLiteralColumn, InterpolatedStringLiteralRow,
    },
    language_target::{LanguageTarget, LanguageTargetColumn, LanguageTargetRow},
    literal_expression_parse::{
        LiteralExpressionParse, LiteralExpressionParseColumn, LiteralExpressionParseRow,
    },
    literal_properties::{LiteralProperties, LiteralPropertiesColumn, LiteralPropertiesRow},
    lookup_scope::{LookupScope, LookupScopeColumn, LookupScopeRow},
    manifest_diagnostic::{ManifestDiagnostic, ManifestDiagnosticColumn, ManifestDiagnosticRow},
    mapping::{Mapping, MappingColumn, MappingRow},
    module_identity::{ModuleIdentity, ModuleIdentityColumn, ModuleIdentityRow},
    numeric_literal::{NumericLiteral, NumericLiteralColumn, NumericLiteralRow},
    package_dependency::{PackageDependency, PackageDependencyColumn, PackageDependencyRow},
    parameter::{Parameter, ParameterColumn, ParameterRow},
    pattern_child::{PatternChild, PatternChildColumn, PatternChildRow},
    pattern_parse::{PatternParse, PatternParseColumn, PatternParseRow},
    pattern_syntax::{PatternSyntax, PatternSyntaxColumn, PatternSyntaxRow},
    project_namespace_membership::{
        ProjectNamespaceMembership, ProjectNamespaceMembershipColumn, ProjectNamespaceMembershipRow,
    },
    prose::{Prose, ProseColumn, ProseRow},
    qualified_name::{QualifiedName, QualifiedNameColumn, QualifiedNameRow},
    raw_format_field::{RawFormatField, RawFormatFieldColumn, RawFormatFieldRow},
    raw_format_segment::{RawFormatSegment, RawFormatSegmentColumn, RawFormatSegmentRow},
    reference::{Reference, ReferenceColumn, ReferenceRow},
    resolves::{Resolves, ResolvesColumn, ResolvesRow},
    scope::{Scope, ScopeColumn, ScopeRow},
    semantic_child::{SemanticChild, SemanticChildColumn, SemanticChildRow},
    semantic_syntax::{SemanticSyntax, SemanticSyntaxColumn, SemanticSyntaxRow},
    sequence_element::{SequenceElement, SequenceElementColumn, SequenceElementRow},
    source_dependency::{SourceDependency, SourceDependencyColumn, SourceDependencyRow},
    source_location::{SourceLocation, SourceLocationColumn, SourceLocationRow},
    standard_library_import::{
        StandardLibraryImport, StandardLibraryImportColumn, StandardLibraryImportRow,
    },
    static_call::{StaticCall, StaticCallColumn, StaticCallRow},
    static_import::{StaticImport, StaticImportColumn, StaticImportRow},
    string_literal::{StringLiteral, StringLiteralColumn, StringLiteralRow},
    syntax_child::{SyntaxChild, SyntaxChildColumn, SyntaxChildRow},
    syntax_error::{SyntaxError, SyntaxErrorColumn, SyntaxErrorRow},
    syntax_tree::{SyntaxTree, SyntaxTreeColumn, SyntaxTreeRow},
    token_link::{TokenLink, TokenLinkColumn, TokenLinkRow},
    type_bound::{TypeBound, TypeBoundColumn, TypeBoundRow},
    visibility::{Visibility, VisibilityColumn, VisibilityRow},
    workspace_member::{WorkspaceMember, WorkspaceMemberColumn, WorkspaceMemberRow},
};
pub use ryo_symbols::intern::service::{base, clear, freeze, share};
pub use ryo_symbols::{
    BodyMatch, Dictionaries, Dictionary, DictionaryFactory, FrozenDictionary, Intern, Lookup,
    TextBytes, TextCount, TextId, TextLookup,
};
pub use ryo_table::table::service::{
    cell_word_from_le_bytes, count_from_le_bytes, name_literal, position_from_le_bytes,
};
pub use ryo_table::{
    ByteSpan, CellKind, CellWord, ColumnNumber, ColumnRead, Count, Half, NameText, Offset,
    Position, RowNumber, TableFill, TableRead,
};
pub use ryo_tree::locate::service::{line_column_from_le_bytes, line_from_le_bytes};
pub use ryo_tree::tree_read::service::{
    child_ordinal_from_le_bytes, diagnostic_code_literal, field_code_from_le_bytes,
    kind_bits_from_le_bytes, kind_codes, property_id_from_le_bytes,
};
pub use ryo_tree::tree_write::interface::TreePublication;
pub use ryo_tree::tree_write::service::{
    classify_written_fields, finished, structured_writer, writer,
};
pub use ryo_tree::{
    AttachedRoot, ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase,
    ElementForm, ElementOrigin, EmbeddedMapping, EmbeddedRoot, EmbeddedSource, EmbeddedText,
    Expanded, ExpansionId, Extent, FieldCode, FileTree, FileTreeFactory, FileTreeWriter, FileTrees,
    Flags, IMPLIED, Implied, KIND_LIMIT, KindBits, KindSet, KindsPresent, Line, LineColumn, Locate,
    LocateService, NO_FIELD, Place, PlaceBytes, Presence, PropertyId, PropertyText,
    SyntaxAcceptance, TOKEN, TokenText, TreeImpact, TreeRead, TreeText, TreeWrite,
};
