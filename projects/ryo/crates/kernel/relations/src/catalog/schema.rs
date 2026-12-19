//! Declare catalog-wide relation and column identities from the closed membership list.

use crate::cells::types::{FileId, Flag, Integer, NodeId};
use crate::terms::types::{
    DeclarationKind, DependencyKind, DependencyOrigin, MappingKind, Optionality, ParameterKind,
    Symbol, ValueKind,
};
use ryo_table::table::types::ByteSpan;

/// Hands the catalog to `$callback`, which is a macro that takes the three groups, each relation as its variant, module, row and column.
/// `@declared` hands the same list with each relation's capability word after its column, to `$callback`, followed by `$forward` and a
/// `;` when one is given.
#[macro_export]
macro_rules! each_relation {
    (@declared $callback:path $( , $forward:path )?) => {
        $callback! {
            $( $forward ; )?
            syntax {
                Function function FunctionRow FunctionColumn baseline;
                Annotates annotates AnnotatesRow AnnotatesColumn baseline;
                Assigns assigns AssignsRow AssignsColumn baseline;
                Comment comment CommentRow CommentColumn baseline;
                Directive directive DirectiveRow DirectiveColumn baseline;
                Decorates decorates DecoratesRow DecoratesColumn baseline;
                Defines defines DefinesRow DefinesColumn baseline;
                Visibility visibility VisibilityRow VisibilityColumn baseline;
                Inherits inherits InheritsRow InheritsColumn baseline;
                Parameter parameter ParameterRow ParameterColumn baseline;
                Reference reference ReferenceRow ReferenceColumn baseline;
                Scope scope ScopeRow ScopeColumn baseline;
                StaticCall static_call StaticCallRow StaticCallColumn baseline;
                CallArgument call_argument CallArgumentRow CallArgumentColumn baseline;
                Resolves resolves ResolvesRow ResolvesColumn baseline;
                BindingEvent binding_event BindingEventRow BindingEventColumn optional;
                BindingRead binding_read BindingReadRow BindingReadColumn optional;
                BindingUse binding_use BindingUseRow BindingUseColumn optional;
                BindingResolution binding_resolution BindingResolutionRow BindingResolutionColumn optional;
                LookupScope lookup_scope LookupScopeRow LookupScopeColumn optional;
                BindingShadow binding_shadow BindingShadowRow BindingShadowColumn optional;
                ImplicitSymbol implicit_symbol ImplicitSymbolRow ImplicitSymbolColumn optional;
                QualifiedName qualified_name QualifiedNameRow QualifiedNameColumn optional;
                Identifier identifier IdentifierRow IdentifierColumn optional;
                ExpressionShape expression_shape ExpressionShapeRow ExpressionShapeColumn optional;
                LiteralProperties literal_properties LiteralPropertiesRow LiteralPropertiesColumn optional;
                FunctionTerminal function_terminal FunctionTerminalRow FunctionTerminalColumn optional;
                ExpressionType expression_type ExpressionTypeRow ExpressionTypeColumn optional;
                InterpolatedStringLiteral interpolated_string_literal InterpolatedStringLiteralRow InterpolatedStringLiteralColumn optional;
                LanguageTarget language_target LanguageTargetRow LanguageTargetColumn optional;
                CompilerFeature compiler_feature CompilerFeatureRow CompilerFeatureColumn optional;
                AnnotationEvaluation annotation_evaluation AnnotationEvaluationRow AnnotationEvaluationColumn optional;
                ConstantKey constant_key ConstantKeyRow ConstantKeyColumn optional;
                FormatParse format_parse FormatParseRow FormatParseColumn optional;
                FormatField format_field FormatFieldRow FormatFieldColumn optional;
                BraceFormatParse brace_format_parse BraceFormatParseRow BraceFormatParseColumn optional;
                BraceFormatField brace_format_field BraceFormatFieldRow BraceFormatFieldColumn optional;
                RawFormatSegment raw_format_segment RawFormatSegmentRow RawFormatSegmentColumn optional;
                RawFormatField raw_format_field RawFormatFieldRow RawFormatFieldColumn optional;
                LiteralExpressionParse literal_expression_parse LiteralExpressionParseRow LiteralExpressionParseColumn optional;
                StaticImport static_import StaticImportRow StaticImportColumn baseline;
                StandardLibraryImport standard_library_import StandardLibraryImportRow StandardLibraryImportColumn optional;
                StringLiteral string_literal StringLiteralRow StringLiteralColumn baseline;
                BytesLiteral bytes_literal BytesLiteralRow BytesLiteralColumn optional;
                FormatSpecification format_specification FormatSpecificationRow FormatSpecificationColumn optional;
                SyntaxChild syntax_child SyntaxChildRow SyntaxChildColumn baseline;
                SyntaxError syntax_error SyntaxErrorRow SyntaxErrorColumn baseline;
                SyntaxTree syntax_tree SyntaxTreeRow SyntaxTreeColumn baseline;
                SemanticSyntax semantic_syntax SemanticSyntaxRow SemanticSyntaxColumn baseline;
                SemanticChild semantic_child SemanticChildRow SemanticChildColumn baseline;
                EmbeddedExpression embedded_expression EmbeddedExpressionRow EmbeddedExpressionColumn optional;
                SourceLocation source_location SourceLocationRow SourceLocationColumn baseline;
                Mapping mapping MappingRow MappingColumn baseline;
                Entry entry EntryRow EntryColumn baseline;
                SequenceElement sequence_element SequenceElementRow SequenceElementColumn baseline;
                Prose prose ProseRow ProseColumn baseline;
                NumericLiteral numeric_literal NumericLiteralRow NumericLiteralColumn optional;
                TokenLink token_link TokenLinkRow TokenLinkColumn optional;
                PatternParse pattern_parse PatternParseRow PatternParseColumn optional;
                PatternSyntax pattern_syntax PatternSyntaxRow PatternSyntaxColumn optional;
                PatternChild pattern_child PatternChildRow PatternChildColumn optional;
                FlowEdge flow_edge FlowEdgeRow FlowEdgeColumn optional;
                FlowBlock flow_block FlowBlockRow FlowBlockColumn optional;
                FlowMember flow_member FlowMemberRow FlowMemberColumn optional;
                FlowStep flow_step FlowStepRow FlowStepColumn optional;
                AttributePath attribute_path AttributePathRow AttributePathColumn optional;
                DocumentLink document_link DocumentLinkRow DocumentLinkColumn optional;
                ImplBlock impl_block ImplBlockRow ImplBlockColumn optional;
                TypeBound type_bound TypeBoundRow TypeBoundColumn optional;
            }
            manifest {
                PackageDependency package_dependency PackageDependencyRow PackageDependencyColumn baseline;
                WorkspaceMember workspace_member WorkspaceMemberRow WorkspaceMemberColumn baseline;
                SourceDependency source_dependency SourceDependencyRow SourceDependencyColumn baseline;
                AnalyzedSource analyzed_source AnalyzedSourceRow AnalyzedSourceColumn baseline;
                FilePackage file_package FilePackageRow FilePackageColumn baseline;
                ModuleIdentity module_identity ModuleIdentityRow ModuleIdentityColumn optional;
                ProjectNamespaceMembership project_namespace_membership ProjectNamespaceMembershipRow ProjectNamespaceMembershipColumn optional;
                ManifestDiagnostic manifest_diagnostic ManifestDiagnosticRow ManifestDiagnosticColumn baseline;
            }
            engine {
                FilesystemFile filesystem_file FilesystemFileRow FilesystemFileColumn baseline;
                FilesystemLineCount filesystem_line_count FilesystemLineCountRow FilesystemLineCountColumn baseline;
                FilesystemExecutable filesystem_executable FilesystemExecutableRow FilesystemExecutableColumn baseline;
                FilesystemReadFailure filesystem_read_failure FilesystemReadFailureRow FilesystemReadFailureColumn baseline;
                FilesystemLine filesystem_line FilesystemLineRow FilesystemLineColumn optional;
            }
        }
    };
    ($callback:path) => {
        $crate::each_relation! { @declared $crate::relation_names, $callback }
    };
}

/// Hands the catalog to `$callback` without the capability words: the form `each_relation` gives.
#[macro_export]
#[doc(hidden)]
macro_rules! relation_names {
    (
        $callback:path ;
        $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident $capability:ident ; )* } )*
    ) => {
        $callback! {
            $( $group { $( $variant $module $row $column ; )* } )*
        }
    };
}

/// Declare the row and column vocabulary at the catalog boundary.
macro_rules! row_types {
    (item $item:ident, row { $( #[$row_doc:meta] )* $row:ident }, column { $( #[$column_doc:meta] )* $column:ident },
     expected $expected:tt, class $class:ident, scope $scope:ident, notes $notes:ident, form $($tail:tt)*) => {
        row_types!(@form [$(#[$row_doc])*] $row [$(#[$column_doc])*] $column; $($tail)*);
    };
    (@form $row_doc:tt $row:ident $column_doc:tt $column:ident; NodeTable $nodes:tt, columns $fields:tt) => {
        row_types!(@data $row_doc $row $column_doc $column $fields);
    };
    (@form $row_doc:tt $row:ident $column_doc:tt $column:ident; Filled $key:tt, size $size:ident, keys $keys:tt, columns $fields:tt) => {
        row_types!(@data $row_doc $row $column_doc $column $fields);
    };
    (@data [$($row_doc:tt)*] $row:ident [$($column_doc:tt)*] $column:ident
         {$( $(#[$doc:meta])* $field:ident $variant:ident : $ty:ty => $kind:ident $(($convert:path))? ; )*}) => {
        $($row_doc)*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $row { $( $(#[$doc])* pub $field: $ty, )* }
        $($column_doc)*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $column { $( $(#[$doc])* $variant, )* }
    };
}

/// Declare each member’s marker, row and column from its descriptor.
macro_rules! relation_members {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        $($(
            $crate::$module!(@marker);
            $crate::$module!(row_types);
        )*)*
    };
}

each_relation!(relation_members);

/// Define the relation and column identities from the admitted catalog.
macro_rules! catalog_types {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )*) => {
        /// The relations in their catalog declaration order.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum Relation { $( $( #[doc = stringify!($module)] $item, )* )* }
        /// Each relation and its typed column.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Column { $( $( #[doc = stringify!($module)] $item(crate::catalog::schema::$column), )* )* }
    };
}
