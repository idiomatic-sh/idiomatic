//! The fillers of the `walk` use case: for every relation of ryo's catalog the engine fills, how
//! Rust fills it from a walked file, or why it is absent; the language's named `mention` relation;
//! and the vocabulary Rust states for the whole run.

use super::readers::source_location::composition::{SourceLocationInput, fill_source_location};
use super::use_case::{WalkFile, WalkPorts, ensure_elements};
use crate::domain::fact_extraction::interface::FactExtraction as _;
use crate::domain::fact_extraction::service::FactExtractionService;
use crate::domain::fields::interface::Fields as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustWalk};
use crate::domain::mention::constants::MENTION;
use crate::domain::mention::interface::Mention as _;
use crate::domain::mention::service::MentionService;
use crate::domain::relations::collections::relations::{
    annotates::item::AnnotatesItem, assigns::item::AssignsItem,
    attribute_path::item::AttributePathItem, call_argument::item::CallArgumentItem,
    comment::item::CommentItem, decorates::item::DecoratesItem, defines::item::DefinesItem,
    function::item::FunctionItem, inherits::item::InheritsItem,
    numeric_literal::item::NumericLiteralItem, parameter::item::ParameterItem,
    reference::item::ReferenceItem, resolves::item::ResolvesItem, scope::item::ScopeItem,
    static_call::item::StaticCallItem, static_import::item::StaticImportItem,
    string_literal::item::StringLiteralItem, syntax_error::item::SyntaxErrorItem,
    visibility::item::VisibilityItem,
};
use crate::domain::rust_shapes::interface::RustShapes as _;
use crate::domain::rust_shapes::service::RustShapesService;
use crate::domain::rust_shapes::types::TreeShapeInput;
use crate::domain::syntax::service::{kind_name, kind_of, kinds};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Coverage, Demand, Dictionary, FieldNames, FileCompleteness,
    FileRows, FileTree, Fill, FillCompleteness, FillExtent, Fillers, FixedNames, KindBits,
    NameText, NamedRequest, NoSyntaxRenderer, Relation, RelationsItem, Rows, SyntaxCompleteness,
    TableFill, TextCarriage, TreeText as _, WalkError, WalkKinds, WalkVocabulary,
};

/// Generates whole-relation `Fillers` methods delegating to `RustFillItem::fill`.
macro_rules! written {
    ($( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                ensure_elements(file);
                FileViewService.fill_relation::<$item>(&mut file.view, words, rows);
                Fill::Written(match demand {
                    Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
                    Demand::Key { .. } => FillExtent::Whole,
                })
            }
        )*
    };
}

/// Generates absent `Fillers` methods returning the relation's static `AbsenceCause`.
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

impl<S, N, I> Fillers for RustWalk<WalkPorts<S, N, I>>
where
    S: Send + Sync + 'static,
    N: NotesPort + 'static,
    I: Send + Sync + 'static,
{
    type File<'f>
        = WalkFile<'f, N>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    written! {
        annotates: Annotates => AnnotatesItem;
        assigns: Assigns => AssignsItem;
        attribute_path: AttributePath => AttributePathItem;
        call_argument: CallArgument => CallArgumentItem;
        comment: Comment => CommentItem;
        decorates: Decorates => DecoratesItem;
        defines: Defines => DefinesItem;
        function: Function => FunctionItem;
        inherits: Inherits => InheritsItem;
        numeric_literal: NumericLiteral => NumericLiteralItem;
        parameter: Parameter => ParameterItem;
        reference: Reference => ReferenceItem;
        resolves: Resolves => ResolvesItem;
        scope: Scope => ScopeItem;
        static_call: StaticCall => StaticCallItem;
        static_import: StaticImport => StaticImportItem;
        string_literal: StringLiteral => StringLiteralItem;
        syntax_error: SyntaxError => SyntaxErrorItem;
        visibility: Visibility => VisibilityItem;
    }

    fn expression_shape(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::ExpressionShape as RelationsItem>::Row>,
    ) -> Fill {
        RustShapesService.fill_tree(
            TreeShapeInput {
                tree: file.tree,
                token_bits: file.token_bits,
                source: file.view.source,
                file: file.view.file,
            },
            &mut file.view.model.shapes,
            words,
            rows,
        );
        Fill::Written(match demand {
            Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
            Demand::Key { .. } => FillExtent::Whole,
        })
    }

    fn source_location(
        file: &mut Self::File<'_>,
        _words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::SourceLocation as RelationsItem>::Row>,
    ) -> Fill {
        fill_source_location(
            SourceLocationInput {
                tree: file.tree,
                source: file.view.source,
                file: file.view.file,
            },
            &mut file.view.model.line_starts,
            rows,
        );
        Fill::Written(match demand {
            Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
            Demand::Key { .. } => FillExtent::Whole,
        })
    }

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

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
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

    fn coverage(relation: Relation) -> Coverage {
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

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        if Self::completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named(
        file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - Fillers::named upstream trait signature takes &mut [&mut dyn TableFill]
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        let mut sinks = out.iter_mut();
        request
            .relations
            .iter()
            .map(|relation| {
                let Some(sink) = sinks.next() else {
                    return Err(WalkError::Unsupported);
                };
                if relation.name == MENTION.name && relation.columns == MENTION.columns {
                    ensure_elements(file);
                    Ok(MentionService.fill(&mut file.view, request.words, *sink))
                } else {
                    Err(WalkError::Unsupported)
                }
            })
            .collect()
    }

    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, _bytes: ByteSlice<'_>, out: &mut Bytes) {
        ensure_elements(file);
        let notes = file.notes;
        let FileParts { tree, .. } = FileViewService.split(&mut file.view);
        notes.write(&FactExtractionService.note_of(&tree), out);
    }

    fn spells(kind: KindBits) -> TextCarriage {
        match kind_of(kind) {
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

    fn vocabulary() -> WalkVocabulary {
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
}
