//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how
//! Rust fills it from a walked file, or why it is absent; the language's named `mention` relation;
//! and the vocabulary Rust states for the whole run.

use super::readers::source_location::composition::SourceLocationItem;
use super::use_case::{Hydrate as _, Hydration, WalkFile, WalkPorts};
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::domain::file_view::types::{FileParts, RustWalk};
use crate::domain::mention::constants::MENTION;
use crate::domain::relations::collections::relations::{
    annotates::item::AnnotatesItem, assigns::item::AssignsItem,
    attribute_path::item::AttributePathItem, call_argument::item::CallArgumentItem,
    comment::item::CommentItem, decorates::item::DecoratesItem, defines::item::DefinesItem,
    expression_shape::item::ExpressionShapeItem, function::item::FunctionItem,
    inherits::item::InheritsItem, numeric_literal::item::NumericLiteralItem,
    parameter::item::ParameterItem, reference::item::ReferenceItem, resolves::item::ResolvesItem,
    scope::item::ScopeItem, static_call::item::StaticCallItem,
    static_import::item::StaticImportItem, string_literal::item::StringLiteralItem,
    syntax_error::item::SyntaxErrorItem, visibility::item::VisibilityItem,
};

use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FileCompleteness, Fill, FillCompleteness,
    FillExtent, Fillers, FixedNames, KindBits, NameText, NoSyntaxRenderer, Relation, RelationsItem,
    Rows, SyntaxCompleteness, TextCarriage, TreeText as _, WalkError, WalkVocabulary,
};

/// Enumerate the associated item of each supported catalog relation once.
macro_rules! rust_relations {
    ($expand:ident) => {
        $expand! {
            annotates: Annotates => AnnotatesItem;
            assigns: Assigns => AssignsItem;
            attribute_path: AttributePath => AttributePathItem;
            call_argument: CallArgument => CallArgumentItem;
            comment: Comment => CommentItem;
            decorates: Decorates => DecoratesItem;
            defines: Defines => DefinesItem;
            expression_shape: ExpressionShape => ExpressionShapeItem;
            function: Function => FunctionItem;
            inherits: Inherits => InheritsItem;
            numeric_literal: NumericLiteral => NumericLiteralItem;
            parameter: Parameter => ParameterItem;
            reference: Reference => ReferenceItem;
            resolves: Resolves => ResolvesItem;
            scope: Scope => ScopeItem;
            source_location: SourceLocation => SourceLocationItem;
            static_call: StaticCall => StaticCallItem;
            static_import: StaticImport => StaticImportItem;
            string_literal: StringLiteral => StringLiteralItem;
            syntax_error: SyntaxError => SyntaxErrorItem;
            visibility: Visibility => VisibilityItem;
        }
    };
}

/// Require the selected worker to implement all registered relation readers.
macro_rules! require_readers {
    ($( $module:ident: $relation:ident => $item:path; )*) => {
        /// Contract used by the Rust walk for relation dispatch.
        pub(super) trait RustRelations: crate::domain::file_view::interface::FileView
            $(+ crate::domain::file_view::interface::RustFillRows<$item>)* {}
        impl<T> RustRelations for T
        where T:crate::domain::file_view::interface::FileView
            $(+ crate::domain::file_view::interface::RustFillRows<$item>)* {}
    }
}
rust_relations!(require_readers);

/// Dispatch through the selected worker for every supported catalog relation.
macro_rules! written {
    ($( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let instruments = &self.ports.instruments;
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                file.ensure_elements();
                self.ports.files.fill_relation::<$item>(&mut file.view, words, rows);
                let answer = Fill::Written(match demand {
                    Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
                    Demand::Key { .. } => FillExtent::Whole,
                });
                instruments.leave(start, &[]);
                answer
            }
        )*
    };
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

impl<S, N, I, F, H, M, B, X, R, V, L, A> Fillers
    for RustWalk<WalkPorts<S, N, I, F, H, M, B, X, R, V, L, A>>
where
    B: ryo_language::Builders + Send + Sync + 'static,
    X: Hydration + Send + Sync + 'static,
    R: crate::inbound::use_cases::walk::use_case::WalkNames + Send + Sync + 'static,
    V: RustRelations + Send + Sync + 'static,
    L: crate::domain::language::interface::LanguageServicePort + Send + Sync + 'static,
    A: crate::domain::fields::interface::ClassifyFields + Send + Sync + 'static,
    F: crate::domain::fact_extraction::interface::FactExtraction + Send + Sync + 'static,
    H: crate::domain::rust_shapes::interface::RustShapes + Send + Sync + 'static,
    M: crate::domain::mention::interface::Mention + Send + Sync + 'static,
    S: Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    I: ryo_language::Instruments,
{
    type Instruments = I;
    type File<'f>
        = WalkFile<'f, WalkPorts<S, N, I, F, H, M, B, X, R, V, L, A>, I, H>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }

    rust_relations!(written);

    absent! {
        analyzed_source: AnalyzedSource => NotYetRead;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
        binding_event: BindingEvent => NotYetRead;
        binding_read: BindingRead => NotYetRead;
        binding_resolution: BindingResolution => NotYetRead;
        binding_shadow: BindingShadow => NotYetRead;
        binding_use: BindingUse => NotYetRead;
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        bytes_literal: BytesLiteral => NotYetRead;
        compiler_feature: CompilerFeature => NotYetRead;
        constant_key: ConstantKey => NotYetRead;
        directive: Directive => NoSuchConstruct;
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
        flow_block: FlowBlock => NotYetRead;
        flow_edge: FlowEdge => NotYetRead;
        flow_member: FlowMember => NotYetRead;
        flow_step: FlowStep => NotYetRead;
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
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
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

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let whole = if usize::from(file.tree.syntax_error_count()) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: whole,
            lexical: whole,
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

            Relation::Annotates
            | Relation::Assigns
            | Relation::AttributePath
            | Relation::CallArgument
            | Relation::Comment
            | Relation::Decorates
            | Relation::Defines
            | Relation::ExpressionShape
            | Relation::Function
            | Relation::Inherits
            | Relation::NumericLiteral
            | Relation::Parameter
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::Visibility => Coverage::Answers,

            Relation::Directive => Coverage::Absent(AbsenceCause::NoSuchConstruct),
            Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
                Coverage::Absent(AbsenceCause::NotAKeyedDocument)
            }
            Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

            Relation::AnnotationEvaluation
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

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        if self.completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|file, request, out| {
            let mut sinks = out.iter_mut();
            request
                .relations
                .iter()
                .map(|relation| {
                    let Some(sink) = sinks.next() else {
                        return Err(WalkError::Unsupported);
                    };
                    if relation.name == MENTION.name && relation.columns == MENTION.columns {
                        file.ensure_elements();
                        Ok(file
                            .ports
                            .mentions
                            .fill(&mut file.view, request.words, *sink))
                    } else {
                        Err(WalkError::Unsupported)
                    }
                })
                .collect()
        })
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
            file.ensure_elements();
            let notes = &file.ports.notes;
            let FileParts { tree, .. } = file.ports.files.split(&mut file.view);
            notes.codec.write(&notes.facts.note_of(&tree), out);
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        match self.ports.files.syntax().kind_of(kind) {
            Kind::Token(token) => {
                if token == Token::Error {
                    TextCarriage::Omitted
                } else {
                    TextCarriage::Carries
                }
            }
            Kind::Node(_) | Kind::Extra(_) => TextCarriage::Omitted,
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}

/// Assemble names from the selected file grammar and field classifier.
#[derive(Debug)]
pub(crate) struct RustVocabularyService<V, L, I> {
    /// Recorder for the assembled vocabulary.
    instruments: I,
    /// The same measured traversal used by the relation readers.
    syntax: V,
    /// The labels used for field classification.
    labels: L,
}
impl<
    I: ryo_language::Instruments,
    V: crate::domain::rust_syntax::interface::RustSyntax,
    L: crate::domain::labels::interface::Vocabulary,
> RustVocabularyService<V, L, I>
{
    /// Bind both vocabularies together.
    pub(crate) const fn new(instruments: I, syntax: V, labels: L) -> Self {
        Self {
            instruments,
            syntax,
            labels,
        }
    }
}
impl<
    I: ryo_language::Instruments,
    V: crate::domain::rust_syntax::interface::RustSyntax,
    L: crate::domain::labels::interface::Vocabulary,
> crate::inbound::use_cases::walk::use_case::WalkNames for RustVocabularyService<V, L, I>
{
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::vocabulary)).into(),
            || WalkVocabulary {
                kinds: self.syntax.kind_names(),
                fields: self.labels.names(),
                fixed: FixedNames(Vec::<NameText<'static>>::new()),
            },
        )
    }
}
