//! Typed relation operations and the readers selected by the composition root.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax::types::ScriptStretches;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::Recognition;
/// Declare each supported reader once for construction, dispatch and forwarding.
macro_rules! each_reader {
    ($emit:ident) => {
        $emit! {
            comment: Comment => Syntax;
            numeric_literal: NumericLiteral => Syntax;
            string_literal: StringLiteral => Syntax;
            parameter: Parameter => Syntax;
            call_argument: CallArgument => Syntax;
            function: Function => Syntax;
            compiler_feature: CompilerFeature => Syntax;
            decorates: Decorates => Syntax;
            static_import: StaticImport => Syntax;
            defines: Defines => Syntax;
            reference: Reference => Syntax;
            scope: Scope => Syntax;
            annotates: Annotates => Syntax;
            assigns: Assigns => Syntax;
            directive: Directive => Syntax;
            static_call: StaticCall => Syntax;
            visibility: Visibility => Syntax;
            inherits: Inherits => Syntax;
            expression_shape: ExpressionShape => Syntax;
            resolves: Resolves => Semantics;
            binding_read: BindingRead => Semantics;
            binding_use: BindingUse => Semantics;
            syntax_error: SyntaxError => Semantics;
            flow_block: FlowBlock => FlowGraph;
            flow_edge: FlowEdge => FlowGraph;
            flow_member: FlowMember => FlowNodes;
            flow_step: FlowStep => FlowNodes;
            pattern_syntax: PatternSyntax => Patterns;
            pattern_child: PatternChild => Patterns;
            pattern_parse: PatternParse => Patterns;
            source_location: SourceLocation => SourceLocation;
        }
    };
}

/// Relations TypeScript does not fill in `Fillers`.
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            annotation_evaluation: AnnotationEvaluation => NoSuchConstruct;
            attribute_path: AttributePath => NoSuchConstruct;
            binding_event: BindingEvent => NotYetRead;
            binding_resolution: BindingResolution => NotYetRead;
            binding_shadow: BindingShadow => NotYetRead;
            brace_format_field: BraceFormatField => NotYetRead;
            brace_format_parse: BraceFormatParse => NotYetRead;
            bytes_literal: BytesLiteral => NotYetRead;
            constant_key: ConstantKey => NotYetRead;
            document_link: DocumentLink => NotYetRead;
            embedded_expression: EmbeddedExpression => NotYetRead;
            entry: Entry => NotAKeyedDocument;
            expression_type: ExpressionType => NotYetRead;
            file_package: FilePackage => NotYetRead;
            filesystem_executable: FilesystemExecutable => NotYetRead;
            filesystem_file: FilesystemFile => NotYetRead;
            filesystem_line: FilesystemLine => NotYetRead;
            filesystem_line_count: FilesystemLineCount => NotYetRead;
            filesystem_read_failure: FilesystemReadFailure => NotYetRead;
            format_field: FormatField => NotYetRead;
            format_parse: FormatParse => NotYetRead;
            format_specification: FormatSpecification => NotYetRead;
            function_terminal: FunctionTerminal => NotYetRead;
            identifier: Identifier => NotYetRead;
            impl_block: ImplBlock => NotYetRead;
            implicit_symbol: ImplicitSymbol => NotYetRead;
            interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
            language_target: LanguageTarget => NotYetRead;
            literal_expression_parse: LiteralExpressionParse => NotYetRead;
            literal_properties: LiteralProperties => NotYetRead;
            lookup_scope: LookupScope => NotYetRead;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            qualified_name: QualifiedName => NotYetRead;
            raw_format_field: RawFormatField => NotYetRead;
            raw_format_segment: RawFormatSegment => NotYetRead;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            standard_library_import: StandardLibraryImport => NotYetRead;
            token_link: TokenLink => NotYetRead;
            type_bound: TypeBound => NotYetRead;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Expose each typed reader on the selected bundle.
macro_rules! declare_reader {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        $(
            /// The caller's implementation of this catalog relation.
            type $relation: for<'f> FillBindingServicePort<
                Instruments = I,
                Relation = ryo_language::$relation,
                File<'f> = TypeScriptFile<'f>,
            > + Send + Sync + 'static;
            /// Borrow the reader bound to this worker.
            fn $method(&self) -> &Self::$relation;
        )*
    };
}

/// Borrow the caller's typed readers without rebuilding them for a file.
pub(crate) trait RelationReadersServicePort<I>: Send + Sync + 'static
where
    I: Instruments,
{
    each_reader!(declare_reader);
}

/// Store the selected reader for each relation.
macro_rules! bundle {
    ($( $method:ident: $relation:ident => $with:path; )*) => {
        /// The readers selected at the provider edge.
        pub(crate) struct Readers<$($relation),*> {
            $(
                /// A reader bound to the worker's recorder.
                pub(crate) $method: $relation,
            )*
        }

        impl<I, $($relation),*> RelationReadersServicePort<I> for Readers<$($relation),*>
        where
            I: Instruments,
            $(
                $relation: for<'f> FillBindingServicePort<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = TypeScriptFile<'f>,
                > + Send + Sync + 'static,
            )*
        {
            $(
                type $relation = $relation;
                fn $method(&self) -> &Self::$relation {
                    &self.$method
                }
            )*
        }
    };
}

each_reader!(bundle);

/// Declare the operations supported by this provider.
macro_rules! declare_fill {
    ($( $method:ident: $relation:ident => $with:ident; )*) => {
        $(
            /// Fill the requested rows for one open file.
            fn $method(
                &self,
                file: &mut TypeScriptFile<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl RowsServicePort<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill;
        )*
    };
}

/// The worker delegates coverage and supported fills to this service.
pub(crate) trait FillsServicePort<I>: Send + Sync + 'static
where
    I: Instruments,
{
    /// Describe the provider's support for this relation.
    fn coverage(&self, relation: Relation) -> Coverage;

    each_reader!(declare_fill);
}

/// Static dispatch over the language's embedded-script host adapters (such as `.vue` and `.svelte`).
pub(crate) trait EmbeddedReadersServicePort: Send + Sync + 'static {
    /// Whether any embedded adapter claims `path`.
    fn claims(&self, path: SourcePath<'_>) -> Recognition;

    /// Replace the worker's ranges and report whether a host adapter claimed the file.
    fn stretches(
        &self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        out: &mut ScriptStretches,
    ) -> Recognition;
}

/// Symbol policies shared by the selected relation readers.
pub(crate) struct ReaderVocabulary<F, T> {
    /// Maps graph edge and step kinds to their spellings.
    pub flow_words: F,
    /// Maps well-known and unknown terms to their symbols.
    pub terms: T,
}
