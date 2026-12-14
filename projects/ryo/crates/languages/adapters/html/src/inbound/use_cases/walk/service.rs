//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how
//! HTML fills it from a walked file, or why it is absent; and the vocabulary HTML states for the
//! whole run.

use crate::domain::file_view::types::{HtmlFile, HtmlWalk};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_name, fields, kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, Fill,
    FillCompleteness, FillDispatch as _, Fillers, FixedNames, KindBits, NameText, NoSyntaxRenderer,
    Relation, RelationsItem, Rows, SyntaxCompleteness, TextCarriage, TreeText as _, WalkVocabulary,
};

/// Each supported relation has a typed worker field and one dispatch method.
macro_rules! readers {
    ($( $module:ident: $relation:ident; )*) => {
        /// Readers chosen by the caller when creating the worker.
        pub(crate) struct Readers<$($relation),*> {
            $(
                #[doc = concat!("The bound `", stringify!($module), "` reader.")]
                pub(crate) $module: $relation,
            )*
        }

        /// The worker borrows its readers for each file.
        pub(crate) trait RelationReaders<I>: Send + Sync + 'static
        where
            I: ryo_language::Instruments,
        {
            $(
                #[doc = concat!("Reader for `", stringify!($module), "`.")]
                type $relation: for<'f> ryo_language::FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = HtmlFile<'f, I>,
                > + Send + Sync + 'static;
                #[doc = concat!("Borrow the `", stringify!($module), "` reader.")]
                fn $module(&self) -> &Self::$relation;
            )*
        }

        impl<I, $($relation),*> RelationReaders<I> for Readers<$($relation),*>
        where
            I: ryo_language::Instruments,
            $(
                $relation: for<'f> ryo_language::FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'f> = HtmlFile<'f, I>,
                > + Send + Sync + 'static,
            )*
        {
            $(
                type $relation = $relation;
                fn $module(&self) -> &Self::$relation {
                    &self.$module
                }
            )*
        }

        macro_rules! written {
            () => {
                $(
                    fn $module(
                        &self,
                        file: &mut Self::File<'_>,
                        words: &mut Dictionary<I>,
                        demand: &Demand,
                        rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
                    ) -> Fill {
                        let instruments = &self.views.instruments;
                        let start = instruments.enter(ryo_language::PointName::from(concat!(
                            module_path!(), stringify!(::), stringify!($module)
                        )));
                        let answer = self.readers.$module().filled(file, words, demand, rows);
                        instruments.leave(start, &[]);
                        answer
                    }
                )*
            };
        }
    };
}

readers! {
    comment: Comment;
    defines: Defines;
    prose: Prose;
    reference: Reference;
    scope: Scope;
    source_location: SourceLocation;
    string_literal: StringLiteral;
    syntax_error: SyntaxError;
}

/// Generates absent `Fillers` methods returning the relation's static `AbsenceCause`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary<I>,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

impl<P, I, R> Fillers for HtmlWalk<P, I, R>
where
    I: ryo_language::Instruments,
    R: RelationReaders<I>,
    P: Send + Sync + 'static,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.views.instruments
    }
    type File<'f>
        = HtmlFile<'f, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    written!();

    absent! {
        analyzed_source: AnalyzedSource => NoManifests;
        annotates: Annotates => NoSuchConstruct;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
        assigns: Assigns => NoSuchConstruct;
        attribute_path: AttributePath => NotYetRead;
        binding_event: BindingEvent => NotYetRead;
        binding_read: BindingRead => NotYetRead;
        binding_resolution: BindingResolution => NotYetRead;
        binding_shadow: BindingShadow => NotYetRead;
        binding_use: BindingUse => NotYetRead;
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        bytes_literal: BytesLiteral => NotYetRead;
        call_argument: CallArgument => NoSuchConstruct;
        compiler_feature: CompilerFeature => NotYetRead;
        constant_key: ConstantKey => NotYetRead;
        decorates: Decorates => NoSuchConstruct;
        directive: Directive => NoSuchConstruct;
        document_link: DocumentLink => NotYetRead;
        embedded_expression: EmbeddedExpression => NotYetRead;
        entry: Entry => NoSuchConstruct;
        expression_shape: ExpressionShape => NotYetRead;
        expression_type: ExpressionType => NotYetRead;
        file_package: FilePackage => NoManifests;
        filesystem_executable: FilesystemExecutable => NotYetRead;
        filesystem_file: FilesystemFile => NotYetRead;
        filesystem_line: FilesystemLine => NotYetRead;
        filesystem_line_count: FilesystemLineCount => NotYetRead;
        filesystem_read_failure: FilesystemReadFailure => NotYetRead;
        flow_block: FlowBlock => NotYetRead;
        flow_edge: FlowEdge => NotYetRead;
        flow_member: FlowMember => NotYetRead;
        flow_step: FlowStep => NotYetRead;
        format_field: FormatField => NotYetRead;
        format_parse: FormatParse => NotYetRead;
        format_specification: FormatSpecification => NotYetRead;
        function: Function => NoSuchConstruct;
        function_terminal: FunctionTerminal => NotYetRead;
        identifier: Identifier => NotYetRead;
        impl_block: ImplBlock => NotYetRead;
        implicit_symbol: ImplicitSymbol => NotYetRead;
        inherits: Inherits => NoSuchConstruct;
        interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
        language_target: LanguageTarget => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        literal_properties: LiteralProperties => NotYetRead;
        lookup_scope: LookupScope => NotYetRead;
        manifest_diagnostic: ManifestDiagnostic => NoManifests;
        mapping: Mapping => NoSuchConstruct;
        module_identity: ModuleIdentity => NoManifests;
        numeric_literal: NumericLiteral => NotYetRead;
        package_dependency: PackageDependency => NoManifests;
        parameter: Parameter => NoSuchConstruct;
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
        project_namespace_membership: ProjectNamespaceMembership => NoManifests;
        qualified_name: QualifiedName => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
        resolves: Resolves => NoSuchConstruct;
        sequence_element: SequenceElement => NoSuchConstruct;
        source_dependency: SourceDependency => NoManifests;
        standard_library_import: StandardLibraryImport => NotYetRead;
        static_call: StaticCall => NoSuchConstruct;
        static_import: StaticImport => NoSuchConstruct;
        token_link: TokenLink => NotYetRead;
        type_bound: TypeBound => NotYetRead;
        visibility: Visibility => NoSuchConstruct;
        workspace_member: WorkspaceMember => NoManifests;
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        // Every diagnostic of the parser says its syntax was recovered, and a recovered tree leaves its token stream in part too.
        let wholeness = if usize::from(file.tree.syntax_error_count()) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: wholeness,
            lexical: wholeness,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        match relation {
            Relation::AnalyzedSource
            | Relation::FilePackage
            | Relation::FilesystemExecutable
            | Relation::FilesystemFile
            | Relation::FilesystemLine
            | Relation::FilesystemLineCount
            | Relation::FilesystemReadFailure
            | Relation::ManifestDiagnostic
            | Relation::ModuleIdentity
            | Relation::PackageDependency
            | Relation::ProjectNamespaceMembership
            | Relation::SourceDependency
            | Relation::WorkspaceMember => Coverage::Elsewhere,

            Relation::Comment
            | Relation::Defines
            | Relation::Prose
            | Relation::Reference
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree => Coverage::Answers,

            Relation::Annotates
            | Relation::Assigns
            | Relation::CallArgument
            | Relation::Decorates
            | Relation::Directive
            | Relation::Entry
            | Relation::Function
            | Relation::Inherits
            | Relation::Mapping
            | Relation::Parameter
            | Relation::Resolves
            | Relation::SequenceElement
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::Visibility => Coverage::Absent(AbsenceCause::NoSuchConstruct),

            Relation::AnnotationEvaluation
            | Relation::AttributePath
            | Relation::BindingEvent
            | Relation::BindingRead
            | Relation::BindingResolution
            | Relation::BindingShadow
            | Relation::BindingUse
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::BytesLiteral
            | Relation::CompilerFeature
            | Relation::ConstantKey
            | Relation::DocumentLink
            | Relation::EmbeddedExpression
            | Relation::ExpressionShape
            | Relation::ExpressionType
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::LookupScope
            | Relation::NumericLiteral
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::StandardLibraryImport
            | Relation::TokenLink
            | Relation::TypeBound => Coverage::Absent(AbsenceCause::NotYetRead),
        }
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        if Self::completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        // The tokens and extras of the file, and the properties the tree holds as leaves of their own: each has its text for a word.
        match kind_of(kind) {
            Kind::Token(_)
            | Kind::Extra(_)
            | Kind::Node(
                Node::Name
                | Node::Namespace
                | Node::Prefix
                | Node::Value
                | Node::PublicId
                | Node::SystemId
                | Node::DocumentMode,
            ) => TextCarriage::Carries,
            Kind::Node(
                Node::SourceFile
                | Node::Document
                | Node::DocumentType
                | Node::Element
                | Node::Attribute
                | Node::Text
                | Node::Comment
                | Node::DocumentFragment,
            ) => TextCarriage::Omitted,
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: kind_names(&self.views.instruments),
            fields: FieldNames(fields().map(field_name).collect()),
            fixed: FixedNames(Vec::<NameText<'static>>::new()),
        }
    }
}
