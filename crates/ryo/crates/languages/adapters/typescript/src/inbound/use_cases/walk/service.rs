//! The fillers of the `walk` use case: every catalog relation TypeScript fills, coverage metadata,
//! notes serialization, and vocabulary.

use super::readers::source_location::composition::SourceLocationItem;
use super::use_case::{EmbeddedReaders, WalkPorts};
use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::fields::interface::Fields as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::types::{TypeScriptFile, TypeScriptWalk, TypeScriptWalkFile};
use crate::domain::syntax::service::{kind_name, kind_of, kinds};
use crate::domain::syntax::types::Kind;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Connection as _, ConnectionService, Coverage, Demand,
    Dictionary, FieldNames, FileCompleteness, FileRows, FileTree, Fill, FillCompleteness, Fillers,
    FixedNames, Instruments, KindBits, NameText, NamedRequest, Relation, RelationsItem,
    RenderOutcome, RenderRequest, Rows, SyntaxCompleteness, TableFill, TextCarriage, TreeText as _,
    WalkError, WalkKinds, WalkVocabulary,
};

/// Generates whole-relation filler methods delegating through `ConnectionService.filled`.
macro_rules! written {
    ($file:ident => $extract:expr; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                $file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let target: &mut TypeScriptFile<'_> = $extract;
                ConnectionService.filled::<$item>(target, words, demand, rows)
            }
        )*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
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

/// Expands all filled and absent relation methods shared by `TypeScriptWalk<()>` and `TypeScriptWalk<WalkPorts<..>>`.
macro_rules! typescript_fillers_body {
    ($file:ident => $extract:expr) => {
        written! {
            $file => $extract;
            comment: Comment => crate::domain::relations::collections::relations::comment::item::CommentItem;
            numeric_literal: NumericLiteral => crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem;
            string_literal: StringLiteral => crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem;
            parameter: Parameter => crate::domain::relations::collections::relations::parameter::item::ParameterItem;
            call_argument: CallArgument => crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem;
            function: Function => crate::domain::relations::collections::relations::function::item::FunctionItem;
            compiler_feature: CompilerFeature => crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem;
            decorates: Decorates => crate::domain::relations::collections::relations::decorates::item::DecoratesItem;
            static_import: StaticImport => crate::domain::relations::collections::relations::static_import::item::StaticImportItem;
            defines: Defines => crate::domain::relations::collections::relations::defines::item::DefinesItem;
            reference: Reference => crate::domain::relations::collections::relations::reference::item::ReferenceItem;
            scope: Scope => crate::domain::relations::collections::relations::scope::item::ScopeItem;
            resolves: Resolves => crate::domain::relations::collections::relations::resolves::item::ResolvesItem;
            binding_read: BindingRead => crate::domain::relations::collections::relations::binding_read::item::BindingReadItem;
            binding_use: BindingUse => crate::domain::relations::collections::relations::binding_use::item::BindingUseItem;
            annotates: Annotates => crate::domain::relations::collections::relations::annotates::item::AnnotatesItem;
            assigns: Assigns => crate::domain::relations::collections::relations::assigns::item::AssignsItem;
            directive: Directive => crate::domain::relations::collections::relations::directive::item::DirectiveItem;
            static_call: StaticCall => crate::domain::relations::collections::relations::static_call::item::StaticCallItem;
            visibility: Visibility => crate::domain::relations::collections::relations::visibility::item::VisibilityItem;
            inherits: Inherits => crate::domain::relations::collections::relations::inherits::item::InheritsItem;
            syntax_error: SyntaxError => crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem;
            expression_shape: ExpressionShape => crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem;
            flow_block: FlowBlock => crate::domain::relations::collections::relations::flow_block::item::FlowBlockItem;
            flow_edge: FlowEdge => crate::domain::relations::collections::relations::flow_edge::item::FlowEdgeItem;
            flow_member: FlowMember => crate::domain::relations::collections::relations::flow_member::item::FlowMemberItem;
            flow_step: FlowStep => crate::domain::relations::collections::relations::flow_step::item::FlowStepItem;
            pattern_syntax: PatternSyntax => crate::domain::relations::collections::relations::pattern_syntax::item::PatternSyntaxItem;
            pattern_child: PatternChild => crate::domain::relations::collections::relations::pattern_child::item::PatternChildItem;
            pattern_parse: PatternParse => crate::domain::relations::collections::relations::pattern_parse::item::PatternParseItem;
            source_location: SourceLocation => SourceLocationItem;
        }

        each_absent!(absent);
    };
}

/// Static coverage answer for every catalog relation.
const fn coverage_of(relation: Relation) -> Coverage {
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
        | Relation::BindingRead
        | Relation::BindingUse
        | Relation::CallArgument
        | Relation::Comment
        | Relation::CompilerFeature
        | Relation::Decorates
        | Relation::Defines
        | Relation::Directive
        | Relation::ExpressionShape
        | Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
        | Relation::Function
        | Relation::Inherits
        | Relation::NumericLiteral
        | Relation::Parameter
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax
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

        Relation::AnnotationEvaluation | Relation::AttributePath => {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }

        Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
            Coverage::Absent(AbsenceCause::NotAKeyedDocument)
        }

        Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

        Relation::BindingEvent
        | Relation::BindingResolution
        | Relation::BindingShadow
        | Relation::BraceFormatField
        | Relation::BraceFormatParse
        | Relation::BytesLiteral
        | Relation::ConstantKey
        | Relation::DocumentLink
        | Relation::EmbeddedExpression
        | Relation::ExpressionType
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
        | Relation::QualifiedName
        | Relation::RawFormatField
        | Relation::RawFormatSegment
        | Relation::StandardLibraryImport
        | Relation::TokenLink
        | Relation::TypeBound => Coverage::Absent(AbsenceCause::NotYetRead),
    }
}

/// Shared completeness calculation for a walked `TypeScriptFile`.
fn completeness_of(file: &TypeScriptFile<'_>) -> FileCompleteness {
    let whole = if usize::from(file.table.syntax_error_count()) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: whole,
        lexical: whole,
    }
}

/// Shared fill-completeness calculation for a walked `TypeScriptFile`.
fn fills_are_complete_of(file: &TypeScriptFile<'_>) -> FillCompleteness {
    if usize::from(file.table.syntax_error_count()) == 0 {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
fn spells_of(kind: KindBits) -> TextCarriage {
    match kind_of(kind) {
        Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
        Kind::Node(_) | Kind::Pattern(_) => TextCarriage::Omitted,
    }
}

/// Shared vocabulary declaration for TypeScript.
fn vocabulary_of() -> WalkVocabulary {
    WalkVocabulary {
        kinds: WalkKinds(kinds().map(kind_name).collect()),
        fields: FieldNames(
            FieldsService
                .fields()
                .map(|field| FieldsService.field_name(field))
                .collect(),
        ),
        fixed: FixedNames(Vec::<NameText<'static>>::new()),
    }
}

impl Fillers for TypeScriptWalk<()> {
    type File<'f>
        = TypeScriptFile<'f>
    where
        Self: 'f;

    typescript_fillers_body!(file => file);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file)
    }

    fn coverage(relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(file: &mut Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file)
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - ryo_language::Fillers::named trait boundary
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

    fn render(
        _file: &mut Self::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        vocabulary_of()
    }
}

impl<S, E, N, I> Fillers for TypeScriptWalk<WalkPorts<S, E, N, I>>
where
    S: SyntaxPort + 'static,
    E: EmbeddedReaders,
    N: NotesPort + 'static,
    I: Instruments,
{
    type File<'f>
        = TypeScriptWalkFile<'f, N>
    where
        Self: 'f;

    typescript_fillers_body!(file => &mut file.view);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(&file.view)
    }

    fn coverage(relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(file: &mut Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(&file.view)
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - ryo_language::Fillers::named trait boundary
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, _bytes: ByteSlice<'_>, out: &mut Bytes) {
        let note = FactNotesService.noted(&file.view);
        file.notes.write(&note, out);
    }

    fn render(
        _file: &mut Self::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        vocabulary_of()
    }
}
