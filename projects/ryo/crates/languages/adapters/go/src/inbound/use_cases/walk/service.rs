//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how Go
//! fills it from a walked file (its `fills!` item), or why it is absent; and the names Go states for
//! the whole run: its kinds and its fields. Go's fillers write no fixed name.

use super::use_case::{GoWalk, WalkNotes, WalkPorts};
use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotes;
use crate::domain::file_view::types::{GoFile, GoWalkFile};
use crate::domain::language::types::GoFileKind;
use crate::domain::relations::collections::relations::{
    annotates::item::AnnotatesItem, assigns::item::AssignsItem,
    call_argument::item::CallArgumentItem, comment::item::CommentItem, defines::item::DefinesItem,
    directive::item::DirectiveItem, entry::item::EntryItem, function::item::FunctionItem,
    inherits::item::InheritsItem, mapping::item::MappingItem, parameter::item::ParameterItem,
    reference::item::ReferenceItem, resolves::item::ResolvesItem, scope::item::ScopeItem,
    source_location::item::SourceLocationItem, static_call::item::StaticCallItem,
    static_import::item::StaticImportItem, string_literal::item::StringLiteralItem,
    syntax_error::item::SyntaxErrorItem,
};
use crate::domain::relations::interface::{ReadRoles as _, Relations};
use crate::domain::roles::interface::Roles as _;
use crate::domain::syntax::interface::Syntax;
use crate::domain::syntax::{
    interface::ReadSyntax,
    service::{kind_names, kind_of},
    types::Kind,
};
use crate::outbound::notes::interface::NotesPort;
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, Fill,
    FillCompleteness, Fillers, FixedNames, KindBits, NameText, NoSyntaxRenderer, Relation,
    RelationsItem, Rows, SyntaxCompleteness, TextCarriage, WalkVocabulary,
};

use ryo_language::require_fill_rows;

/// Grammar vocabulary for the linked provider.
#[derive(Debug)]
pub(crate) struct GoVocabularyService<I> {
    /// Instruments used to build the vocabulary.
    instruments: I,
}

impl<I: ryo_language::Instruments> GoVocabularyService<I> {
    /// Bind the vocabulary to the provider's kit.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for GoVocabularyService<I> {
    fn completeness<'f>(&self, tree: impl ReadSyntax<'f>) -> FileCompleteness {
        let coverage = if usize::from(tree.errors()) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: coverage,
            lexical: coverage,
        }
    }
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        if matches!(
            kind_of(kind),
            Kind::Token(_)
                | Kind::Extra(
                    Extra::Whitespace
                        | Extra::Error
                        | Extra::ModWord
                        | Extra::ModLParen
                        | Extra::ModRParen
                        | Extra::ModComment
                )
        ) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
}

/// Use the same catalog for the worker bounds and the relation methods.
macro_rules! relations {
    ($expand:ident) => {
        $expand! {
            FillRows, filled {
                source_location: SourceLocation => SourceLocationItem<I>;
                defines: Defines => DefinesItem<I>;
                reference: Reference => ReferenceItem<I>;
                resolves: Resolves => ResolvesItem<I>;
                parameter: Parameter => ParameterItem<I>;
                inherits: Inherits => InheritsItem<I>;
                annotates: Annotates => AnnotatesItem<I>;
                assigns: Assigns => AssignsItem<I>;
                static_call: StaticCall => StaticCallItem<I>;
                call_argument: CallArgument => CallArgumentItem<I>;
                entry: Entry => EntryItem<I>;
                function: Function => FunctionItem<I>;
                mapping: Mapping => MappingItem<I>;
                scope: Scope => ScopeItem<I>;
                comment: Comment => CommentItem<I>;
                directive: Directive => DirectiveItem<I>;
                static_import: StaticImport => StaticImportItem<I>;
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
                let target: &mut GoFile<'_,I> = &mut file.file;
                let answer = self.ports.fills.filled::<$item>(target, words, demand, rows);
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

/// Relations Go does not fill in `Fillers` (manifest and filesystem relations are answered elsewhere).
macro_rules! each_absent {
    ($callback:ident) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            annotation_evaluation: AnnotationEvaluation => NotYetRead;
            attribute_path: AttributePath => NotYetRead;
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
            decorates: Decorates => NoSuchConstruct;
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
            module_identity: ModuleIdentity => NotYetRead;
            numeric_literal: NumericLiteral => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            pattern_child: PatternChild => NotYetRead;
            pattern_parse: PatternParse => NotYetRead;
            pattern_syntax: PatternSyntax => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            qualified_name: QualifiedName => NotYetRead;
            raw_format_field: RawFormatField => NotYetRead;
            raw_format_segment: RawFormatSegment => NotYetRead;
            sequence_element: SequenceElement => NoSuchConstruct;
            source_dependency: SourceDependency => NotYetRead;
            standard_library_import: StandardLibraryImport => NotYetRead;
            token_link: TokenLink => NotYetRead;
            type_bound: TypeBound => NotYetRead;
            visibility: Visibility => NoSuchConstruct;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Answers static coverage for every catalog relation in Go.
const fn go_coverage(relation: Relation) -> Coverage {
    match relation {
        // Manifest and filesystem relations are answered by ProjectUseCase or the engine.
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

        // 23 syntax relations answered by the Go walk (19 fillers + 4 native tree relations).
        Relation::Annotates
        | Relation::Assigns
        | Relation::CallArgument
        | Relation::Comment
        | Relation::Defines
        | Relation::Directive
        | Relation::Entry
        | Relation::Function
        | Relation::Inherits
        | Relation::Mapping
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
        | Relation::SyntaxTree => Coverage::Answers,

        // Construct / document absences.
        Relation::Decorates | Relation::SequenceElement | Relation::Visibility => {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
        Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

        // Relations not yet read by Go.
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

impl<S, N, I, F, L, M, V, A, D, K> Fillers for GoWalk<I, WalkPorts<S, N, F, L, M, V, A, D, K>>
where
    K: Syntax + Send + Sync + 'static,
    D::Readers: Relations,
    D: ProviderRelations<I> + Send + Sync + 'static,
    S: Send + Sync + 'static,
    F: Send + Sync + 'static,
    L: Send + Sync + 'static,
    M: Send + Sync + 'static,
    V: Send + Sync + 'static,
    A: FactNotes + Send + Sync + 'static,
    N: NotesPort + 'static,
    I: ryo_language::Instruments,
{
    type Instruments = I;
    type File<'f>
        = GoWalkFile<'f, WalkNotes<N, A>, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }

    relations!(written);

    each_absent!(absent);

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        self.ports.vocabulary.completeness(file.file.tree)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        go_coverage(relation)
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

    /// The packages a source imports; a module's `go.mod` imports none, and leaves no note.
    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
            if file.file.file_kind != GoFileKind::Module {
                let note = file.notes.facts.noted(&file.file.tree);
                file.notes.codec.write(&note, out);
            }
        })
    }

    /// Go renders no expression: it has none.
    /// An element that is a leaf holds its text as its word.
    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.ports.vocabulary.spells(kind)
    }

    /// Go's names for the run: every kind at its code and every field at its code, as the walk writes them into the tree.
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: self.ports.vocabulary.names(),
            fields: FieldNames(
                self.ports
                    .fills
                    .readers()
                    .roles()
                    .fields()
                    .map(|field| self.ports.fills.readers().roles().field_name(field))
                    .collect(),
            ),
            fixed: FixedNames(Vec::<NameText<'static>>::new()),
        }
    }
}
