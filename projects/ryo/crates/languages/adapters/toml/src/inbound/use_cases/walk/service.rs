//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how TOML fills it from a walked file
//! (its `fills!` item), or that it is not in the language, with the cause; and the names TOML states for the whole run: its kinds
//! and its fields. TOML's fillers write no fixed name.

use super::use_case::{TomlWalk, WalkPorts};
use crate::domain::file_view::types::TomlFile;
use crate::domain::relations::collections::relations::{
    comment::item::CommentItem, entry::item::EntryItem, mapping::item::MappingItem,
    sequence_element::item::SequenceElementItem, source_location::item::SourceLocationItem,
    string_literal::item::StringLiteralItem, syntax_error::item::SyntaxErrorItem,
};
use crate::domain::syntax::interface::{Vocabulary, WalkNames};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, Fill,
    FillCompleteness, Fillers, FixedNames, KindBits, NameText, NoSyntaxRenderer, Relation,
    RelationsItem, Rows, SyntaxCompleteness, TextCarriage, TreeText as _, WalkVocabulary,
};
use strum::{EnumCount as _, IntoEnumIterator as _};

use ryo_language::require_fill_rows;

/// Assemble the ordered grammar names for the TOML walk.
#[derive(Debug)]
pub(crate) struct TomlVocabularyService<I, G> {
    /// Instrument the complete vocabulary request.
    instruments: I,
    /// Grammar selected for the walk.
    grammar: G,
}
impl<I: ryo_language::Instruments, G> TomlVocabularyService<I, G> {
    /// Bind the grammar and the measuring kit.
    pub(crate) const fn new(instruments: I, grammar: G) -> Self {
        Self {
            instruments,
            grammar,
        }
    }
}
impl<I: ryo_language::Instruments, G: Vocabulary> WalkNames for TomlVocabularyService<I, G> {
    fn spells(&self, kind: KindBits) -> TextCarriage {
        if matches!(kind_of(kind), Kind::Token(_) | Kind::Extra(_)) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
    fn vocabulary(&self) -> WalkVocabulary {
        // The fields.names replay measures the whole vocabulary. The existing kind_names
        // point remains nested inside it for the independent kind-name replay.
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
                entry: Entry => EntryItem<I>;
                mapping: Mapping => MappingItem<I>;
                sequence_element: SequenceElement => SequenceElementItem<I>;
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
                let answer = self.ports.fills.filled::<$item>(file, words, demand, rows);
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

impl<S, L, V, M, I, D, K> Fillers for TomlWalk<I, WalkPorts<S, L, V, M, D, K>>
where
    D: ProviderRelations<I> + Send + Sync + 'static,
    S: Send + Sync + 'static,
    L: Send + Sync + 'static,
    V: Send + Sync + 'static,
    M: Send + Sync + 'static,
    K: WalkNames + Send + Sync + 'static,
    I: ryo_language::Instruments,
{
    type Instruments = I;
    type File<'f>
        = TomlFile<'f, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }

    relations!(written);

    absent! {
        analyzed_source: AnalyzedSource => NotYetRead;
        annotates: Annotates => NotCode;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
        assigns: Assigns => NotCode;
        attribute_path: AttributePath => NotCode;
        binding_event: BindingEvent => NotYetRead;
        binding_read: BindingRead => NotYetRead;
        binding_resolution: BindingResolution => NotYetRead;
        binding_shadow: BindingShadow => NotYetRead;
        binding_use: BindingUse => NotYetRead;
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        bytes_literal: BytesLiteral => NotYetRead;
        call_argument: CallArgument => NotCode;
        compiler_feature: CompilerFeature => NotYetRead;
        constant_key: ConstantKey => NotYetRead;
        decorates: Decorates => NotCode;
        defines: Defines => NotCode;
        directive: Directive => NoSuchConstruct;
        document_link: DocumentLink => NotYetRead;
        embedded_expression: EmbeddedExpression => NotYetRead;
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
        function: Function => NotCode;
        function_terminal: FunctionTerminal => NotYetRead;
        identifier: Identifier => NotCode;
        impl_block: ImplBlock => NotYetRead;
        implicit_symbol: ImplicitSymbol => NotYetRead;
        inherits: Inherits => NotCode;
        interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
        language_target: LanguageTarget => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        literal_properties: LiteralProperties => NotYetRead;
        lookup_scope: LookupScope => NotYetRead;
        manifest_diagnostic: ManifestDiagnostic => NotYetRead;
        module_identity: ModuleIdentity => NotYetRead;
        numeric_literal: NumericLiteral => NotYetRead;
        package_dependency: PackageDependency => NotYetRead;
        parameter: Parameter => NotCode;
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
        project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
        prose: Prose => NotADocument;
        qualified_name: QualifiedName => NotCode;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
        reference: Reference => NotCode;
        resolves: Resolves => NotCode;
        scope: Scope => NotCode;
        source_dependency: SourceDependency => NotYetRead;
        standard_library_import: StandardLibraryImport => NotYetRead;
        static_call: StaticCall => NotCode;
        static_import: StaticImport => NotCode;
        token_link: TokenLink => NotYetRead;
        type_bound: TypeBound => NotYetRead;
        visibility: Visibility => NotCode;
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
            | Relation::Entry
            | Relation::Mapping
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SequenceElement
            | Relation::SourceLocation
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree => Coverage::Answers,

            Relation::Directive => Coverage::Absent(AbsenceCause::NoSuchConstruct),
            Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

            Relation::Annotates
            | Relation::Assigns
            | Relation::AttributePath
            | Relation::CallArgument
            | Relation::Decorates
            | Relation::Defines
            | Relation::Function
            | Relation::Identifier
            | Relation::Inherits
            | Relation::Parameter
            | Relation::QualifiedName
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::Visibility => Coverage::Absent(AbsenceCause::NotCode),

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
        self.ports.vocabulary.spells(kind)
    }
    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.vocabulary.vocabulary()
    }
}
