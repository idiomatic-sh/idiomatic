#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

// Provider vocabulary is limited to contracts and data. Implementation selection stays at the edge.
pub use instrumentation::{CountName, Instruments, MeasurementCount, OutcomeName, PointName};
pub use ryo_operators::operator_catalog::errors::{RenderContext, RenderReason};
pub use ryo_operators::prepare::types::{ColumnSet, Demand};
pub use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
pub use ryo_operators::run::types::TextCarriage;
pub use ryo_relations::catalog::interface::CatalogServicePort;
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
pub use ryo_relations::catalog::types::{
    CatalogMembership, Column, Expansions, NameRef, OptionalCapability, Relation,
};
pub use ryo_relations::cells::interface::{CellsServicePort, RelationsItem};
pub use ryo_relations::cells::types::{FileId, Flag, Integer, NodeId, Value};
pub use ryo_relations::description::interface::DescriptionServicePort;
pub use ryo_relations::description::types::{
    GrammarClosure, LanguageName, SuppressionKind, SyntaxProperty,
};
pub use ryo_relations::row_writer::types::{Missing, ReportText};
pub use ryo_relations::rows::interface::RowsServicePort;
pub use ryo_relations::terms::interface::TermsServicePort;
pub use ryo_relations::terms::types::{
    AbsenceCause, DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, Optionality,
    ParameterKind, ReasonName, Symbol, UnknownName, UnknownReason, ValueKind,
};
pub use ryo_symbols::intern::interface::InternServicePort;
pub use ryo_symbols::intern::types::Dictionary;
pub use ryo_symbols::lookup::interface::LookupServicePort;
pub use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};
pub use ryo_table::table::schema::ColumnNumber;
pub use ryo_table::table::types::{
    ByteSpan, CellColumn, CellKind, CellWord, Count, NameText, Offset, Position,
};
pub use ryo_table::table_fill::interface::TableFillServicePort;
pub use ryo_tree::tree_events::interface::TreeEventsServicePort;
pub use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
pub use ryo_tree::tree_read::interface::TreeReadServicePort;
pub use ryo_tree::tree_read::types::{
    ChildOrdinal, Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, DiagnosticRows,
    Element, ElementForm, EmbeddedMapping, EmbeddedRoot, EmbeddedSpans, EmbeddedText, ExpansionId,
    FieldCode, FileColumns, FileSummary, Flags, KindBits, PropertyId, PropertyText,
    SyntaxAcceptance, TokenDemand, TokenProjection, TokenState, TokenText, TreeImpact,
};
pub use ryo_tree::tree_reports::interface::TreeReportsServicePort;
pub use ryo_tree::trees::interface::TreesServicePort;

pub mod author;
pub mod connection;
pub mod factory;
pub mod project;
pub mod walk;

#[cfg(test)]
extern crate self as ryo_language;
