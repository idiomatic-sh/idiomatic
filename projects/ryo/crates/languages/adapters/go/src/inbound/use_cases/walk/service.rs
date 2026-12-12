//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how Go
//! fills it from a walked file (its `fills!` item), or why it is absent; and the names Go states for
//! the whole run: its kinds and its fields. Go's fillers write no fixed name.

use super::use_case::WalkPorts;
use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::types::{GoFile, GoWalk, GoWalkFile};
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
use crate::domain::roles::interface::Roles as _;
use crate::domain::roles::service::RolesService;
use crate::domain::syntax::service::{kind_name, kind_of, kinds};
use crate::domain::syntax::types::Kind;
use crate::outbound::notes::interface::NotesPort;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Connection as _, ConnectionService, Coverage, Demand,
    Dictionary, FieldNames, FileCompleteness, FileRows, FileTree, Fill, FillCompleteness, Fillers,
    FixedNames, KindBits, NameText, NamedRequest, NoSyntaxRenderer, Relation, RelationsItem, Rows,
    SyntaxCompleteness, TableFill, TextCarriage, TreeText as _, WalkError, WalkKinds,
    WalkVocabulary,
};

/// Generates whole-relation `Fillers` methods delegating through `ConnectionService.filled`.
macro_rules! written {
    ($file:ident => $extract:expr; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                instruments: &impl ryo_language::Instruments,
                $file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let target: &mut GoFile<'_> = $extract;
                let answer = ConnectionService.filled::<$item>(instruments, target, words, demand, rows);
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
                _instruments: &impl ryo_language::Instruments,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary,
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

/// Computes `FileCompleteness` for one Go file from its finished syntax tree.
fn file_completeness(file: &GoFile<'_>) -> FileCompleteness {
    let said = if usize::from(file.tree.table.syntax_error_count()) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: said,
        lexical: said,
    }
}

/// Computes `FillCompleteness` for one Go file: complete iff syntax is complete.
fn file_fills_are_complete(file: &GoFile<'_>) -> FillCompleteness {
    if file_completeness(file).syntax == SyntaxCompleteness::Complete {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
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

/// Reports whether tokens of `kind` carry their source text as a spelled word.
fn go_spells(kind: KindBits) -> TextCarriage {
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

/// Returns Go's static vocabulary: kinds, fields, and empty fixed names.
fn go_vocabulary() -> WalkVocabulary {
    WalkVocabulary {
        kinds: WalkKinds(kinds().map(kind_name).collect()),
        fields: FieldNames(
            RolesService
                .fields()
                .map(|field| RolesService.field_name(field))
                .collect(),
        ),
        fixed: FixedNames(Vec::<NameText<'static>>::new()),
    }
}

impl Fillers for GoWalk<()> {
    type File<'f>
        = GoFile<'f>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    written! {
        file => file;
        source_location: SourceLocation => SourceLocationItem;
        defines: Defines => DefinesItem;
        reference: Reference => ReferenceItem;
        resolves: Resolves => ResolvesItem;
        parameter: Parameter => ParameterItem;
        inherits: Inherits => InheritsItem;
        annotates: Annotates => AnnotatesItem;
        assigns: Assigns => AssignsItem;
        static_call: StaticCall => StaticCallItem;
        call_argument: CallArgument => CallArgumentItem;
        entry: Entry => EntryItem;
        function: Function => FunctionItem;
        mapping: Mapping => MappingItem;
        scope: Scope => ScopeItem;
        comment: Comment => CommentItem;
        directive: Directive => DirectiveItem;
        static_import: StaticImport => StaticImportItem;
        string_literal: StringLiteral => StringLiteralItem;
        syntax_error: SyntaxError => SyntaxErrorItem;
    }

    each_absent!(absent);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        file_completeness(file)
    }

    fn coverage(relation: Relation) -> Coverage {
        go_coverage(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        file_fills_are_complete(file)
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - Fillers::named upstream trait signature takes &mut [&mut dyn TableFill]
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

    fn spells(kind: KindBits) -> TextCarriage {
        go_spells(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        go_vocabulary()
    }
}

impl<S, N, I> Fillers for GoWalk<WalkPorts<S, N, I>>
where
    S: Send + Sync + 'static,
    N: NotesPort + 'static,
    I: ryo_language::Instruments,
{
    type File<'f>
        = GoWalkFile<'f, N>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    written! {
        file => &mut file.file;
        source_location: SourceLocation => SourceLocationItem;
        defines: Defines => DefinesItem;
        reference: Reference => ReferenceItem;
        resolves: Resolves => ResolvesItem;
        parameter: Parameter => ParameterItem;
        inherits: Inherits => InheritsItem;
        annotates: Annotates => AnnotatesItem;
        assigns: Assigns => AssignsItem;
        static_call: StaticCall => StaticCallItem;
        call_argument: CallArgument => CallArgumentItem;
        entry: Entry => EntryItem;
        function: Function => FunctionItem;
        mapping: Mapping => MappingItem;
        scope: Scope => ScopeItem;
        comment: Comment => CommentItem;
        directive: Directive => DirectiveItem;
        static_import: StaticImport => StaticImportItem;
        string_literal: StringLiteral => StringLiteralItem;
        syntax_error: SyntaxError => SyntaxErrorItem;
    }

    each_absent!(absent);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        file_completeness(&file.file)
    }

    fn coverage(relation: Relation) -> Coverage {
        go_coverage(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        file_fills_are_complete(&file.file)
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - Fillers::named upstream trait signature takes &mut [&mut dyn TableFill]
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    /// The packages a source imports; a module's `go.mod` imports none, and leaves no note.
    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, _bytes: ByteSlice<'_>, out: &mut Bytes) {
        if file.file.file_kind != GoFileKind::Module {
            file.notes
                .write(&FactNotesService.noted(&file.file.tree), out);
        }
    }

    /// Go renders no expression: it has none.
    /// An element that is a leaf holds its text as its word.
    fn spells(kind: KindBits) -> TextCarriage {
        go_spells(kind)
    }

    /// Go's names for the run: every kind at its code and every field at its code, as the walk writes them into the tree.
    fn vocabulary() -> WalkVocabulary {
        go_vocabulary()
    }
}
