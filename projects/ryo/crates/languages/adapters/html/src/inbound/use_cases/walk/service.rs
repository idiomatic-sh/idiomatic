//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how
//! HTML fills it from a walked file, or why it is absent; and the vocabulary HTML states for the
//! whole run.

use crate::domain::file_view::types::HtmlFile;

use super::use_case::{HtmlWalk, WalkPorts};
use crate::domain::relations::collections::relations::{
    comment::item::CommentItem, defines::item::DefinesItem, prose::item::ProseItem,
    reference::item::ReferenceItem, scope::item::ScopeItem,
    source_location::item::SourceLocationItem, string_literal::item::StringLiteralItem,
    syntax_error::item::SyntaxErrorItem,
};
use crate::domain::syntax::interface::{Syntax, WalkNames};
use crate::domain::syntax::types::Field;
use strum::{EnumCount as _, IntoEnumIterator as _};

use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, Fill,
    FillCompleteness, Fillers, FixedNames, KindBits, NameText, NoSyntaxRenderer, Relation,
    RelationsItem, Rows, SyntaxCompleteness, TextCarriage, TreeText as _, WalkVocabulary,
};

use ryo_language::require_fill_rows;

/// Builds the provider vocabulary in grammar order.
#[derive(Debug)]
pub(crate) struct HtmlVocabularyService<I, G> {
    /// Measures assembly of all provider names.
    instruments: I,
    /// Classifies elements and provides the names of grammar kinds.
    syntax: G,
}

impl<I: ryo_language::Instruments, G: Syntax> HtmlVocabularyService<I, G> {
    /// Bind the grammar reader and provider kit.
    pub(crate) const fn new(instruments: I, syntax: G) -> Self {
        Self {
            instruments,
            syntax,
        }
    }
}

impl<I: ryo_language::Instruments, G: Syntax> WalkNames for HtmlVocabularyService<I, G> {
    type Grammar = G;
    fn grammar(&self) -> &G {
        &self.syntax
    }
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::vocabulary)).into(),
            || {
                // Declaration order is independent of the codes assigned by the selected grammar.
                let mut names = [None; Field::COUNT];
                for field in Field::iter() {
                    let index = usize::from(u16::from(self.syntax.field_bits(field)));
                    if let Some(slot) = names.get_mut(index) {
                        *slot = Some(self.syntax.field_name(field));
                    }
                }
                let fields = FieldNames(names.into_iter().flatten().collect());
                assert_eq!(
                    fields.0.len(),
                    Field::COUNT,
                    "field codes must be dense and unique"
                );
                WalkVocabulary {
                    kinds: self.syntax.names(),
                    fields,
                    fixed: FixedNames(Vec::<NameText<'static>>::new()),
                }
            },
        )
    }
}

/// Use the same catalog for the worker bounds and the relation methods.
macro_rules! relations {
    ($expand:ident) => {
        $expand! {
            FillRows, filled {
                comment: Comment => CommentItem<I>;
                defines: Defines => DefinesItem<I>;
                prose: Prose => ProseItem<I>;
                reference: Reference => ReferenceItem<I>;
                scope: Scope => ScopeItem<I>;
                source_location: SourceLocation => SourceLocationItem<I>;
                string_literal: StringLiteral => StringLiteralItem<I>;
                syntax_error: SyntaxError => SyntaxErrorItem<I>;
            }
        }
    };
}
relations!(require_fill_rows);

/// Generates whole-relation `Fillers` methods delegating through `FillDispatch::filled`.
macro_rules! written {
    (FillRows, filled { $( $module:ident: $relation:ident => $item:path; )* }) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let instruments = &self.instruments;
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = self.fills.filled::<$item>(file, words, demand, rows);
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

impl<S, L, O, K: WalkNames, I: ryo_language::Instruments, D> Fillers
    for HtmlWalk<WalkPorts<S, L, O, K>, I, D>
where
    D: ProviderRelations<I> + Send + Sync + 'static,
    WalkPorts<S, L, O, K>: Send + Sync + 'static,
{
    type Instruments = I;
    type File<'f>
        = HtmlFile<'f, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }

    relations!(written);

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

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        self.ports
            .vocabulary
            .grammar()
            .completeness(file.tree.syntax_error_count())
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
        ryo_language::NamedFills::Unsupported
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.ports.vocabulary.grammar().spells(kind)
    }
    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}
