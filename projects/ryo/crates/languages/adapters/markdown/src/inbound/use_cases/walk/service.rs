//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how
//! Markdown fills it from a walked file (its `fills!` item), or why it is absent; and the
//! vocabulary Markdown states for the whole run (its kinds and fields).

use super::use_case::WalkPorts;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{MarkdownFile, MarkdownWalk};
use crate::domain::nodes::types::Node;
use crate::domain::relations::collections::relations::{
    comment::item::CommentItem, defines::item::DefinesItem, prose::item::ProseItem,
    reference::item::ReferenceItem, scope::item::ScopeItem,
    source_location::item::SourceLocationItem, string_literal::item::StringLiteralItem,
    syntax_error::item::SyntaxErrorItem,
};
use crate::domain::syntax::interface::{Syntax, WalkNames};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, Fill,
    FillCompleteness, Fillers, FixedNames, KindBits, NoSyntaxRenderer, Relation, RelationsItem,
    Rows, SyntaxCompleteness, TextCarriage, TreeText as _, WalkVocabulary,
};
use strum::{EnumCount as _, IntoEnumIterator as _};

use ryo_language::require_fill_rows;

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

/// Assemble the provider's names once per vocabulary request.
#[derive(Debug)]
pub(crate) struct MarkdownVocabularyService<I, G> {
    /// Measures the complete assembly, including the ordered kinds.
    instruments: I,
    /// Same grammar as the syntax writer.
    grammar: G,
}

impl<I: ryo_language::Instruments, G: Syntax> MarkdownVocabularyService<I, G> {
    /// Bind both the grammar and its caller's instruments.
    pub(crate) const fn new(instruments: I, grammar: G) -> Self {
        Self {
            instruments,
            grammar,
        }
    }
}

impl<I: ryo_language::Instruments, G: Syntax> WalkNames for MarkdownVocabularyService<I, G> {
    fn vocabulary(&self) -> WalkVocabulary {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::vocabulary)).into(),
            || {
                // The enum defines membership. The selected writer defines numeric order.
                let mut slots = [None; Field::COUNT];
                for field in Field::iter() {
                    let index = usize::from(u16::from(self.grammar.field_bits(field)));
                    if let Some(slot) = slots.get_mut(index) {
                        *slot = Some(self.grammar.field_name(field));
                    }
                }
                let fields = FieldNames(slots.into_iter().flatten().collect());
                assert_eq!(
                    fields.0.len(),
                    Field::COUNT,
                    "field codes must be dense and unique"
                );
                WalkVocabulary {
                    kinds: self.grammar.names(),
                    fields,
                    fixed: FixedNames(Vec::new()),
                }
            },
        )
    }
}

impl<S, L, V, K, I, D> Fillers for MarkdownWalk<WalkPorts<S, L, V, K>, I, D>
where
    D: ProviderRelations<I> + Send + Sync + 'static,
    S: Send + Sync + 'static,
    L: Send + Sync + 'static,
    V: Send + Sync + 'static,
    K: WalkNames + Send + Sync + 'static,
    I: ryo_language::Instruments,
{
    type Instruments = I;
    type File<'f>
        = MarkdownFile<'f, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }

    relations!(written);

    absent! {
        analyzed_source: AnalyzedSource => NotYetRead;
        annotates: Annotates => NoSuchConstruct;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
        assigns: Assigns => NoSuchConstruct;
        attribute_path: AttributePath => NoSuchConstruct;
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
        manifest_diagnostic: ManifestDiagnostic => NotYetRead;
        mapping: Mapping => NoSuchConstruct;
        module_identity: ModuleIdentity => NotYetRead;
        numeric_literal: NumericLiteral => NotYetRead;
        package_dependency: PackageDependency => NotYetRead;
        parameter: Parameter => NoSuchConstruct;
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
        project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
        qualified_name: QualifiedName => NoSuchConstruct;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
        resolves: Resolves => NoSuchConstruct;
        sequence_element: SequenceElement => NoSuchConstruct;
        source_dependency: SourceDependency => NotYetRead;
        standard_library_import: StandardLibraryImport => NotYetRead;
        static_call: StaticCall => NoSuchConstruct;
        static_import: StaticImport => NoSuchConstruct;
        token_link: TokenLink => NotYetRead;
        type_bound: TypeBound => NotYetRead;
        visibility: Visibility => NoSuchConstruct;
        workspace_member: WorkspaceMember => NotYetRead;
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let whole = if usize::from(file.syntax.table.syntax_error_count()) == 0 {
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
            | Relation::AttributePath
            | Relation::CallArgument
            | Relation::Decorates
            | Relation::Directive
            | Relation::Entry
            | Relation::Function
            | Relation::Inherits
            | Relation::Mapping
            | Relation::Parameter
            | Relation::QualifiedName
            | Relation::Resolves
            | Relation::SequenceElement
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::Visibility => Coverage::Absent(AbsenceCause::NoSuchConstruct),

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
        if matches!(
            kind_of(kind),
            Kind::Token(_)
                | Kind::Extra(
                    Extra::Markup
                        | Extra::TaskChecked
                        | Extra::TaskUnchecked
                        | Extra::InlineMath
                        | Extra::Math
                )
                | Kind::Node(
                    Node::Text
                        | Node::Html
                        | Node::InlineCode
                        | Node::Definition
                        | Node::Break
                        | Node::ThematicBreak
                        | Node::FootnoteReference
                )
        ) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}
