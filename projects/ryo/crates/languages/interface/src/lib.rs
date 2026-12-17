#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use author::concepts::builders::interface::Builders;
pub use author::concepts::builders::service::BuildersService;
pub use author::concepts::decoded::constants::{FLOAT_TEXT_BYTES, WRITTEN_DIGITS_BYTES};
pub use author::concepts::decoded::interface::DecodedServicePort as Decoded;
pub use author::concepts::decoded::types::{DecodedText, FloatBits, FloatBuffer};
pub use author::concepts::diagnostics::interface::DiagnosticRows;
pub use author::concepts::diagnostics::service::DiagnosticRowsService;
pub use author::concepts::diagnostics::types::SyntaxCompleteness;
pub use author::concepts::element_reads::interface::ElementReads;
pub use author::concepts::element_reads::service::ElementReadsService;
pub use author::concepts::element_reads::types::{
    Children, Elements, FirstToken, TableBuilder, Tree,
};
pub use author::concepts::expansion_marks::interface::ExpansionMarks;
pub use author::concepts::expansion_marks::service::ExpansionMarksService;
pub use author::concepts::files::interface::FilesServicePort;
pub use author::concepts::flow::interface::FlowServicePort as Flow;
pub use author::concepts::flow::types::{
    BlockNumber, EdgeOrdinal, FlowBlockFact, FlowEdgeFact, FlowEdgeKind, FlowMemberFact,
    FlowStepFact, FlowStepKind, StepOrdinal,
};
pub use author::concepts::key_classes::interface::KeyClassesServicePort as KeyBatches;
pub use author::concepts::keys::interface::KeysServicePort as Keys;
pub use author::concepts::keys::types::{
    InternedKey, KeyBatch, KeyStep, KeyWordPush, RetainedKeyIndex, ShapeWord, StructuralKeySlot,
};
pub use author::concepts::names::interface::Names;
pub use author::concepts::names::service::NamesService;
pub use author::concepts::names::types::NameStart;
pub use author::concepts::notes::interface::NotesServicePort as Notes;
pub use author::concepts::notes::types::Noted;
pub use author::concepts::project_context::interface::ProjectContextServicePort;
pub use author::concepts::shape_classes::interface::ShapeClassesServicePort;
pub use author::concepts::shapes::interface::ShapesServicePort;
pub use author::concepts::shapes::types::{
    PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent, ShapeIndex, ShapeKey, ShapeStep,
};
pub use author::concepts::symbol_table::interface::SymbolTable;
pub use author::concepts::symbol_table::service::SymbolTableService;
pub use author::concepts::symbol_table::types::{PlaceLookup, SymbolText, Symbols};
pub use author::concepts::targets::interface::TargetsServicePort as Targets;
pub use author::concepts::targets::types::{ResolvedTarget, TargetReach, WrittenTarget};
pub use author::concepts::trees::interface::Trees;
pub use author::concepts::trees::service::{LosslessTreesService, SourceTextService};
pub use author::concepts::trees::types::{Lossless, ReadableText};
pub use author::errors::FixedNamesError;
pub use author::types::{
    ByteSlice, Bytes, CheckedNames, DependencyFingerprint, EntryObservation, FilePath, FixedNames,
    FixedWord, GivenProjectInventory, ManifestName, NameNote, ObservedEntries, ObservedEntryState,
    PrimaryFileRole, ProjectDependencies, ProjectDependency, ProjectDependencyState,
    ProjectEntries, ProjectInventoryCompleteness, ProjectSearchScope, Repository, RootPath,
    SourcePath, ToolMessage, Why,
};

pub use connection::concepts::declared::types as declared;
pub use connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
pub use connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
pub use connection::concepts::file_visit::types::ParsedFile;
pub use connection::concepts::language_connection::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
pub use connection::concepts::language_connection::types::LanguageConnection;
pub use connection::concepts::language_port::errors::LanguageError;
pub use connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
pub use connection::concepts::language_port::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
pub use connection::concepts::languages::types::Languages;
pub use connection::concepts::manifest::types::{
    ManifestFile, ManifestInput, ManifestItem, ManifestReader, ManifestSink, ManifestText,
    PerFileSupport, ProjectRequest, Refused, Resolved, Support,
};
pub use connection::concepts::project_engine::interface::ProjectEngineServicePort as ProjectEngine;
pub use connection::concepts::project_rows::types::ProjectFileRows;
pub use connection::concepts::source_words::interface::{
    IdentifierClassifier, SourceWordsServicePort as IdentifierTest,
};
pub use connection::concepts::source_words::types::SourceWords;
pub use connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
};
pub use connection::concepts::typed_reader::types::NumberedFile;
pub use connection::concepts::vocabulary::types::{
    DeclaredColumn, FieldNames, LanguageBuild, LinkedName, LinkedNames, ParseConfigurationIdentity,
    SegmentSeparator, SkippedDirectory, Spelling, UnknownReasons, WalkKinds, WalkVocabulary,
    WordForm,
};
pub use connection::constants::UNRENDERED_LANGUAGE_REASON;
pub use connection::errors::{ProjectError, WalkError};
pub use connection::interface::{
    Connection, FactSource, FileNotes, FillDispatch, FillItem, Fillers, KeyedFillDispatch,
    KeyedFillItem, NamedFills, NamedWriter, NoSyntaxRenderer, ParsedNoteWriter, SourceNoteWriter,
    SyntaxRenderer, SyntaxWriter,
};
pub use connection::service::ConnectionService;
pub use connection::types::{
    Coverage, FactAnswer, FieldRequest, FileColumn, FileCompleteness, FileRelation, FileRows, Fill,
    FillCompleteness, FillExtent, FillerSentence, LanguageNaming, NamedRequest, NoteRequest,
    PartialRows, ProjectUse, Recognition, RenderSupport, VisitRequest, WalkRequest, WordRequest,
};

pub use project::concepts::inputs::interface::ProjectInputsServicePort;
pub use project::concepts::linked::interface::ManifestRoute;
pub use project::concepts::linked::types::{
    LinkedProject, ManifestDispatcher, ManifestPlan, RegisteredManifest,
};
pub use project::interface::{NoPerFileProject, PerFileHandle, PerFileProject, ProjectEntrySource};
pub use project::service::{absent, reads_manifests};

pub use walk::concepts::numbered::{
    schema::NumberedWalk,
    types::{OrdinaryRegistration, TypedWalkReader},
};
pub use walk::concepts::parse_memory::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES;
pub use walk::concepts::parse_memory::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
pub use walk::concepts::parse_memory::interface::ParseMemory;
pub use walk::concepts::parse_memory::service::{
    ParseMemoryService, check_naming_routing, check_parse_memory_multiplier,
    check_project_wanted_gate, check_render_capability,
};
pub use walk::concepts::parse_memory::types::{
    BrokenManifestProbe, HeapBytes, ParseMemoryMultiplier, ParseMemoryReport, ParseMemorySample,
    ScratchShrinkReport, ScratchShrinkSample,
};
pub use walk::concepts::{
    bound_walk::{interface::BoundWalkServicePort, types::WalkParts},
    numbered::interface::{LanguageRegistration, RegistrationServicePort},
    walk_dependencies::{
        interface::WalkDependenciesServicePort,
        types::{BaseRoles, ExpansionRoles, FlowRoles, TargetRoles, TextRoles, WalkSelection},
    },
};
pub use walk::constants::UNAVAILABLE_CAPABILITY;
pub use walk::interface::{WalkFactoryServicePort, WalkScratch};

pub use instrumentation::{CountName, Instruments, MeasurementCount, OutcomeName, PointName};
pub use ryo_operators::operator_catalog::errors::{RenderContext, RenderReason};
pub use ryo_operators::prepare::types::{ColumnSet, Demand};
pub use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
pub use ryo_operators::run::types::TextCarriage;
pub use ryo_relations::catalog::schema::{
    AnalyzedSource, AnalyzedSourceColumn, AnalyzedSourceRow, Annotates, AnnotatesColumn,
    AnnotatesRow, AnnotationEvaluation, AnnotationEvaluationColumn, AnnotationEvaluationRow,
    Assigns, AssignsColumn, AssignsRow, AttributePath, AttributePathColumn, AttributePathRow,
    BindingEvent, BindingEventColumn, BindingEventRow, BindingRead, BindingReadColumn,
    BindingReadRow, BindingResolution, BindingResolutionColumn, BindingResolutionRow,
    BindingShadow, BindingShadowColumn, BindingShadowRow, BindingUse, BindingUseColumn,
    BindingUseRow, BraceFormatField, BraceFormatFieldColumn, BraceFormatFieldRow, BraceFormatParse,
    BraceFormatParseColumn, BraceFormatParseRow, BytesLiteral, BytesLiteralColumn, BytesLiteralRow,
    CallArgument, CallArgumentColumn, CallArgumentRow, Comment, CommentColumn, CommentRow,
    CompilerFeature, CompilerFeatureColumn, CompilerFeatureRow, ConstantKey, ConstantKeyColumn,
    ConstantKeyRow, Decorates, DecoratesColumn, DecoratesRow, Defines, DefinesColumn, DefinesRow,
    Directive, DirectiveColumn, DirectiveRow, DocumentLink, DocumentLinkColumn, DocumentLinkRow,
    EmbeddedExpression, EmbeddedExpressionColumn, EmbeddedExpressionRow, Entry, EntryColumn,
    EntryRow, ExpressionShape, ExpressionShapeColumn, ExpressionShapeRow, ExpressionType,
    ExpressionTypeColumn, ExpressionTypeRow, FilePackage, FilePackageColumn, FilePackageRow,
    FilesystemExecutable, FilesystemExecutableColumn, FilesystemExecutableRow, FilesystemFile,
    FilesystemFileColumn, FilesystemFileRow, FilesystemLine, FilesystemLineColumn,
    FilesystemLineCount, FilesystemLineCountColumn, FilesystemLineCountRow, FilesystemLineRow,
    FilesystemReadFailure, FilesystemReadFailureColumn, FilesystemReadFailureRow, FlowBlock,
    FlowBlockColumn, FlowBlockRow, FlowEdge, FlowEdgeColumn, FlowEdgeRow, FlowMember,
    FlowMemberColumn, FlowMemberRow, FlowStep, FlowStepColumn, FlowStepRow, FormatField,
    FormatFieldColumn, FormatFieldRow, FormatParse, FormatParseColumn, FormatParseRow,
    FormatSpecification, FormatSpecificationColumn, FormatSpecificationRow, Function,
    FunctionColumn, FunctionRow, FunctionTerminal, FunctionTerminalColumn, FunctionTerminalRow,
    Identifier, IdentifierColumn, IdentifierRow, ImplBlock, ImplBlockColumn, ImplBlockRow,
    ImplicitSymbol, ImplicitSymbolColumn, ImplicitSymbolRow, Inherits, InheritsColumn, InheritsRow,
    InterpolatedStringLiteral, InterpolatedStringLiteralColumn, InterpolatedStringLiteralRow,
    LanguageTarget, LanguageTargetColumn, LanguageTargetRow, LiteralExpressionParse,
    LiteralExpressionParseColumn, LiteralExpressionParseRow, LiteralProperties,
    LiteralPropertiesColumn, LiteralPropertiesRow, LookupScope, LookupScopeColumn, LookupScopeRow,
    ManifestDiagnostic, ManifestDiagnosticColumn, ManifestDiagnosticRow, Mapping, MappingColumn,
    MappingRow, ModuleIdentity, ModuleIdentityColumn, ModuleIdentityRow, NumericLiteral,
    NumericLiteralColumn, NumericLiteralRow, PackageDependency, PackageDependencyColumn,
    PackageDependencyRow, Parameter, ParameterColumn, ParameterRow, PatternChild,
    PatternChildColumn, PatternChildRow, PatternParse, PatternParseColumn, PatternParseRow,
    PatternSyntax, PatternSyntaxColumn, PatternSyntaxRow, ProjectNamespaceMembership,
    ProjectNamespaceMembershipColumn, ProjectNamespaceMembershipRow, Prose, ProseColumn, ProseRow,
    QualifiedName, QualifiedNameColumn, QualifiedNameRow, RawFormatField, RawFormatFieldColumn,
    RawFormatFieldRow, RawFormatSegment, RawFormatSegmentColumn, RawFormatSegmentRow, Reference,
    ReferenceColumn, ReferenceRow, Resolves, ResolvesColumn, ResolvesRow, Scope, ScopeColumn,
    ScopeRow, SemanticChild, SemanticChildColumn, SemanticChildRow, SemanticSyntax,
    SemanticSyntaxColumn, SemanticSyntaxRow, SequenceElement, SequenceElementColumn,
    SequenceElementRow, SourceDependency, SourceDependencyColumn, SourceDependencyRow,
    SourceLocation, SourceLocationColumn, SourceLocationRow, StandardLibraryImport,
    StandardLibraryImportColumn, StandardLibraryImportRow, StaticCall, StaticCallColumn,
    StaticCallRow, StaticImport, StaticImportColumn, StaticImportRow, StringLiteral,
    StringLiteralColumn, StringLiteralRow, SyntaxChild, SyntaxChildColumn, SyntaxChildRow,
    SyntaxError, SyntaxErrorColumn, SyntaxErrorRow, SyntaxTree, SyntaxTreeColumn, SyntaxTreeRow,
    TokenLink, TokenLinkColumn, TokenLinkRow, TypeBound, TypeBoundColumn, TypeBoundRow, Visibility,
    VisibilityColumn, VisibilityRow, WorkspaceMember, WorkspaceMemberColumn, WorkspaceMemberRow,
};
pub use ryo_relations::{
    catalog::interface::CatalogServicePort as Catalog,
    catalog::types::{
        CatalogMembership, Column, Expansions, NameRef, OptionalCapability, Relation,
    },
    cells::interface::CellsServicePort as Cells,
    cells::interface::RelationsItem,
    cells::types::{FileId, Flag, Integer, NodeId, Value},
    description::types::LanguageName,
    each_relation,
    row_writer::types::{Missing, ReportText, RowKind},
    rows::interface::{RowWriter, RowsServicePort as Rows},
    terms::interface::{Term, TermsServicePort as Terms},
    terms::types::{
        AbsenceCause, DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, Optionality,
        ParameterKind, ReasonName, Symbol, UnknownName, UnknownReason, ValueKind,
    },
};

pub use ryo_symbols::{
    intern::{interface::InternServicePort as Dictionaries, types::Dictionary},
    lookup::{
        interface::LookupServicePort as Lookup,
        types::{BodyMatch, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup},
    },
};
pub use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::{
        schema::ColumnNumber,
        types::{ByteSpan, CellKind, CellWord, Count, Half, NameText, Offset, Position, RowNumber},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    table_read::interface::TableReadServicePort as TableRead,
};
pub use ryo_tree::{
    locate::{
        interface::LocateServicePort as Locate,
        types::{Line, LineColumn, Place, PlaceBytes},
    },
    tree_events::interface::TreeEventsServicePort as TreeWrite,
    tree_lookup::interface::TreeLookupServicePort as TreeLookup,
    tree_read::{
        interface::TreeReadServicePort as TreeRead,
        types::{
            AttachedRoot, ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata,
            DiagnosticPhase, DiagnosticRows as FileDiagnostics, Element, ElementForm,
            ElementOrigin, EmbeddedMapping, EmbeddedRoot, EmbeddedSource, EmbeddedSpans,
            EmbeddedText, Expanded, ExpansionId, Extent, FieldCode, FileColumns, FileSummary,
            Flags, Implied, KindBits, KindSet, KindsPresent, Presence, PropertyId, PropertyText,
            SyntaxAcceptance, TokenText, TreeImpact,
        },
    },
    tree_reports::interface::TreeReportsServicePort as TreeText,
    trees::interface::TreesServicePort as FileTrees,
};

pub mod author;
pub mod connection;
pub mod factory;
pub mod project;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod walk;
