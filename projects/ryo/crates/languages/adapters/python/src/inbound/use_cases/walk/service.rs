//! The fillers of the `walk` use case: every catalog relation Python fills, coverage metadata,
//! named-relation dispatch (`indent-region`), scalar rendering, notes serialization, and vocabulary.

use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::indent_region::interface::IndentRegion as _;
use crate::domain::indent_region::service::IndentRegionService;
use crate::domain::labels::interface::Labels as _;
use crate::domain::labels::service::LabelsService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::{PythonFile, PythonWalk, PythonWalkFile};
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::rendering::interface::Rendering as _;
use crate::domain::rendering::service::RenderingService;
use crate::domain::standard_library::interface::StandardLibrary as _;
use crate::domain::standard_library::service::StandardLibraryService;

use crate::domain::rendering::constants::UNRENDERED;

use crate::domain::rendering::types::{RenderRead, RenderRole};

use crate::domain::standard_library::types::{ModulePath, StandardLibraryMembership};
use crate::domain::syntax::service::{kind_name, kind_of, kinds};
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::readers::brace_format::composition::BraceFormatReader;
use crate::inbound::use_cases::walk::readers::format::composition::FormatReader;
use crate::inbound::use_cases::walk::readers::format_specification::composition::FormatSpecificationReader;
use crate::inbound::use_cases::walk::readers::literal_expression::composition::LiteralExpressionReader;
use crate::inbound::use_cases::walk::readers::raw_format::composition::RawFormatReader;
use crate::inbound::use_cases::walk::use_case::{WalkPorts, fixed_names};
use crate::outbound::brace_format::interface::BraceFormatSyntaxPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionSyntaxPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Connection as _, ConnectionService, Coverage, Demand,
    Dictionary, FieldNames, FileCompleteness, FileRows, FileTree, Fill, FillCompleteness,
    FillExtent, Fillers, Flag, Instruments, Intern as _, KindBits, NamedRequest, Relation,
    RelationsItem, RenderOutcome, RenderReason, RenderRequest, Rows, SyntaxCompleteness, TableFill,
    TextBytes, TextCarriage, WalkError, WalkKinds, WalkVocabulary,
};

/// Passes a `PythonFile` directly into `run` (for `PythonWalk<()>`).
fn with_direct<R>(file: &mut PythonFile<'_>, run: impl FnOnce(&mut PythonFile<'_>) -> R) -> R {
    run(file)
}

/// Materializes the lazy `TypedIndex` (once per file) and borrows a `PythonFile` view for `run`,
/// preserving `built` and `analysed` state transitions across filler calls.
fn with_python_file<N, B, F, L, R>(
    walk_file: &mut PythonWalkFile<'_, N, B, F, L>,
    run: impl FnOnce(&mut PythonFile<'_>) -> R,
) -> R {
    let index = walk_file
        .typed
        .get_or_init(|| NodeService.index_ast(walk_file.ast));
    let own = walk_file
        .ast
        .segments
        .first()
        .map_or(index.nodes.len(), |segment| {
            usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
        });
    let mut view = PythonFile {
        syntax: SyntaxFile {
            table: walk_file.table,
            nodes: index.nodes.get(..own).unwrap_or_default(),
            tree: TypedTree {
                segments: &walk_file.ast.segments,
                parents: &walk_file.ast.parents,
                ends: &walk_file.ast.ends,
                nodes: &index.nodes,
                annotations: walk_file.ast.annotations,
                declarations: walk_file.ast.declarations,
            },
            text: walk_file.ast.text,
            file: walk_file.file_id,
            completeness: walk_file.ast.completeness,
        },
        target: walk_file.target,
        model: walk_file.model,
        built: walk_file.built,
        analysed: walk_file.analysed,
        buffers: walk_file.buffers,
    };
    let result = run(&mut view);
    walk_file.built = view.built;
    walk_file.analysed = view.analysed;
    result
}

/// Generates whole-relation filler methods delegating through `ConnectionService.filled`.
macro_rules! written {
    ($with:path; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                instruments: &impl ryo_language::Instruments,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = $with(file, |target| {
                    ConnectionService.filled::<$item>(instruments, target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

/// Generates keyed-relation filler methods delegating through `ConnectionService.filled_keyed`.
macro_rules! keyed {
    ($with:path; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                instruments: &impl ryo_language::Instruments,
                file: &mut Self::File<'_>,
                words: &mut Dictionary,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = $with(file, |target| {
                    ConnectionService.filled_keyed::<$item>(instruments, target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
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

/// Relations Python does not fill in `Fillers` (manifest/filesystem are answered elsewhere).
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            attribute_path: AttributePath => NoSuchConstruct;
            directive: Directive => NoSuchConstruct;
            document_link: DocumentLink => NoSuchConstruct;
            entry: Entry => NotAKeyedDocument;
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
            impl_block: ImplBlock => NoSuchConstruct;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            pattern_child: PatternChild => NotYetRead;
            pattern_parse: PatternParse => NotYetRead;
            pattern_syntax: PatternSyntax => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            type_bound: TypeBound => NoSuchConstruct;
            visibility: Visibility => NoSuchConstruct;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Static coverage answer for every catalog relation.
/// Shared coverage declaration for `PythonWalk`.
pub(super) const fn coverage_of(relation: Relation) -> Coverage {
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

        Relation::AttributePath
        | Relation::Directive
        | Relation::DocumentLink
        | Relation::ImplBlock
        | Relation::TypeBound
        | Relation::Visibility => Coverage::Absent(AbsenceCause::NoSuchConstruct),

        Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
            Coverage::Absent(AbsenceCause::NotAKeyedDocument)
        }

        Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

        Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax => Coverage::Absent(AbsenceCause::NotYetRead),

        Relation::Annotates
        | Relation::AnnotationEvaluation
        | Relation::Assigns
        | Relation::BindingEvent
        | Relation::BindingRead
        | Relation::BindingResolution
        | Relation::BindingShadow
        | Relation::BindingUse
        | Relation::BraceFormatField
        | Relation::BraceFormatParse
        | Relation::BytesLiteral
        | Relation::CallArgument
        | Relation::Comment
        | Relation::CompilerFeature
        | Relation::ConstantKey
        | Relation::Decorates
        | Relation::Defines
        | Relation::EmbeddedExpression
        | Relation::ExpressionShape
        | Relation::ExpressionType
        | Relation::FormatField
        | Relation::FormatParse
        | Relation::FormatSpecification
        | Relation::Function
        | Relation::FunctionTerminal
        | Relation::Identifier
        | Relation::ImplicitSymbol
        | Relation::Inherits
        | Relation::InterpolatedStringLiteral
        | Relation::LanguageTarget
        | Relation::LiteralExpressionParse
        | Relation::LiteralProperties
        | Relation::LookupScope
        | Relation::NumericLiteral
        | Relation::Parameter
        | Relation::QualifiedName
        | Relation::RawFormatField
        | Relation::RawFormatSegment
        | Relation::Reference
        | Relation::Resolves
        | Relation::Scope
        | Relation::SemanticChild
        | Relation::SemanticSyntax
        | Relation::SourceLocation
        | Relation::StandardLibraryImport
        | Relation::StaticCall
        | Relation::StaticImport
        | Relation::StringLiteral
        | Relation::SyntaxChild
        | Relation::SyntaxError
        | Relation::SyntaxTree
        | Relation::TokenLink => Coverage::Answers,
    }
}

/// Coverage for portless `PythonWalk<()>`, where the 8 port-backed relations fill `NotYetRead`.
const fn coverage_without_ports(relation: Relation) -> Coverage {
    if matches!(
        relation,
        Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::LiteralExpressionParse
            | Relation::RawFormatField
            | Relation::RawFormatSegment
    ) {
        Coverage::Absent(AbsenceCause::NotYetRead)
    } else {
        coverage_of(relation)
    }
}

/// Shared scalar rendering body for `PythonFile`.
pub(super) fn render_file(
    file: &mut PythonFile<'_>,
    request: &RenderRequest<'_>,
    words: &mut Dictionary,
) -> RenderOutcome {
    let RenderRead::Role(role) = RenderRead::from(request.context) else {
        return RenderOutcome::Unsupported(RenderReason::from(UNRENDERED));
    };
    let place = usize::try_from(u32::from(request.node)).unwrap_or(usize::MAX);
    let Some(expr) = file
        .syntax
        .nodes
        .get(place)
        .and_then(|node| node.as_expr_ref())
    else {
        return RenderOutcome::Unsupported(RenderReason::from(UNRENDERED));
    };
    if role == RenderRole::AssignmentTarget && RenderingService.target(expr) == Flag::Lowered {
        return RenderOutcome::NotApplicable;
    }
    match RenderingService.render(expr, role, file.syntax.text) {
        Some(text) => RenderOutcome::Rendered(words.intern(TextBytes::from(text.0.as_bytes()))),
        None => RenderOutcome::Unsupported(RenderReason::from(UNRENDERED)),
    }
}

/// Shared completeness body.
pub(super) fn completeness_of(completeness: Wholeness) -> FileCompleteness {
    FileCompleteness {
        syntax: completeness.syntax,
        lexical: completeness.lexical,
    }
}

/// Shared fill-completeness body without eagerly building deferred semantic parts.
///
/// Strictly flow-independent: checks only syntax completeness and standard-library target verification.
/// Per-relation flow partiality (`FlowState::Incomplete`) is reported lazily via `rows.partial(...)`
/// when a flow-dependent relation is actually filled.
pub(super) fn fills_are_complete_of(
    completeness: Wholeness,
    target: crate::domain::standard_library::types::TargetVersion,
) -> FillCompleteness {
    let complete = completeness.syntax == SyntaxCompleteness::Complete
        && StandardLibraryService.contains(
            target,
            ModulePath(crate::domain::language::constants::STDLIB_PROBE_MODULE),
        ) != StandardLibraryMembership::UnverifiedRelease;
    if complete {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
pub(super) fn spells_of(kind: KindBits) -> TextCarriage {
    use crate::domain::extras::types::Extra;
    match kind_of(kind) {
        Kind::Token(_) | Kind::Extra(Extra::Whitespace) => TextCarriage::Carries,
        Kind::Node(_)
        | Kind::Extra(
            Extra::Identifier
            | Extra::Decorator
            | Extra::ElifElseClause
            | Extra::CallArguments
            | Extra::ParameterWithDefault
            | Extra::TypeParams
            | Extra::PatternArguments
            | Extra::PatternKeyword
            | Extra::StringPart
            | Extra::BytesPart
            | Extra::FStringPart
            | Extra::TStringPart
            | Extra::IpyEscapeCommand,
        ) => TextCarriage::Omitted,
    }
}

/// Shared vocabulary declaration.
pub(super) fn vocabulary_of() -> WalkVocabulary {
    WalkVocabulary {
        kinds: WalkKinds(kinds().map(kind_name).collect()),
        fields: FieldNames(
            LabelsService
                .fields()
                .map(|field| LabelsService.field_name(field))
                .collect(),
        ),
        fixed: fixed_names(),
    }
}

/// Expands all pure (non-port) filled, keyed, and absent methods for a `Fillers` implementation.
macro_rules! python_fillers_body {
    ($with:path) => {
        written! {
            $with;
            annotates: Annotates => crate::domain::relations::collections::relations::annotates::item::AnnotatesItem;
            assigns: Assigns => crate::domain::relations::collections::relations::assigns::item::AssignsItem;
            static_call: StaticCall => crate::domain::relations::collections::relations::static_call::item::StaticCallItem;
            binding_event: BindingEvent => crate::domain::relations::collections::relations::binding_event::item::BindingEventItem;
            binding_resolution: BindingResolution => crate::domain::relations::collections::relations::binding_resolution::item::BindingResolutionItem;
            binding_use: BindingUse => crate::domain::relations::collections::relations::binding_use::item::BindingUseItem;
            bytes_literal: BytesLiteral => crate::domain::relations::collections::relations::bytes_literal::item::BytesLiteralItem;
            call_argument: CallArgument => crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem;
            comment: Comment => crate::domain::relations::collections::relations::comment::item::CommentItem;
            annotation_evaluation: AnnotationEvaluation => crate::domain::relations::collections::relations::annotation_evaluation::item::AnnotationEvaluationItem;
            compiler_feature: CompilerFeature => crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem;
            decorates: Decorates => crate::domain::relations::collections::relations::decorates::item::DecoratesItem;
            defines: Defines => crate::domain::relations::collections::relations::defines::item::DefinesItem;
            embedded_expression: EmbeddedExpression => crate::domain::relations::collections::relations::embedded_expression::item::EmbeddedExpressionItem;
            function_terminal: FunctionTerminal => crate::domain::relations::collections::relations::function_terminal::item::FunctionTerminalItem;
            identifier: Identifier => crate::domain::relations::collections::relations::identifier::item::IdentifierItem;
            implicit_symbol: ImplicitSymbol => crate::domain::relations::collections::relations::implicit_symbol::item::ImplicitSymbolItem;
            interpolated_string_literal: InterpolatedStringLiteral => crate::domain::relations::collections::relations::interpolated_string_literal::item::InterpolatedStringLiteralItem;
            language_target: LanguageTarget => crate::domain::relations::collections::relations::language_target::item::LanguageTargetItem;
            literal_properties: LiteralProperties => crate::domain::relations::collections::relations::literal_properties::item::LiteralPropertiesItem;
            numeric_literal: NumericLiteral => crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem;
            parameter: Parameter => crate::domain::relations::collections::relations::parameter::item::ParameterItem;
            qualified_name: QualifiedName => crate::domain::relations::collections::relations::qualified_name::item::QualifiedNameItem;
            source_location: SourceLocation => crate::inbound::use_cases::walk::readers::source_location::composition::SourceLocationItem;
            standard_library_import: StandardLibraryImport => crate::domain::relations::collections::relations::standard_library_import::item::StandardLibraryImportItem;
            static_import: StaticImport => crate::domain::relations::collections::relations::static_import::item::StaticImportItem;
            string_literal: StringLiteral => crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem;
            syntax_error: SyntaxError => crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem;
        }

        keyed! {
            $with;
            binding_read: BindingRead => crate::domain::relations::collections::relations::binding_read::item::BindingReadItem;
            binding_shadow: BindingShadow => crate::domain::relations::collections::relations::binding_shadow::item::BindingShadowItem;
            constant_key: ConstantKey => crate::domain::relations::collections::relations::constant_key::item::ConstantKeyItem;
            expression_shape: ExpressionShape => crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem;
            expression_type: ExpressionType => crate::domain::relations::collections::relations::expression_type::item::ExpressionTypeItem;
            function: Function => crate::domain::relations::collections::relations::function::item::FunctionItem;
            inherits: Inherits => crate::domain::relations::collections::relations::inherits::item::InheritsItem;
            lookup_scope: LookupScope => crate::domain::relations::collections::relations::lookup_scope::item::LookupScopeItem;
            reference: Reference => crate::domain::relations::collections::relations::reference::item::ReferenceItem;
            resolves: Resolves => crate::domain::relations::collections::relations::resolves::item::ResolvesItem;
            scope: Scope => crate::domain::relations::collections::relations::scope::item::ScopeItem;
            token_link: TokenLink => crate::inbound::use_cases::walk::readers::token_link::composition::TokenLinkItem;
        }

        each_absent!(absent);
    };
}

impl ryo_language::SyntaxRenderer<PythonWalk<()>> for PythonWalk<()> {
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut PythonFile<'_>,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(render_file(file, &request, words))
    }
}

impl Fillers for PythonWalk<()> {
    type File<'f>
        = PythonFile<'f>
    where
        Self: 'f;

    type Renderer = Self;

    python_fillers_body!(with_direct);

    absent! {
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        format_field: FormatField => NotYetRead;
        format_parse: FormatParse => NotYetRead;
        format_specification: FormatSpecification => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.syntax.completeness)
    }

    fn coverage(relation: Relation) -> Coverage {
        coverage_without_ports(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.syntax.completeness, file.target)
    }

    fn named(
        file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - ryo_language::Fillers::named trait boundary
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        let mut results = Vec::with_capacity(request.relations.len());
        for (idx, relation) in request.relations.iter().enumerate() {
            if **relation == INDENT_REGION {
                if let Some(sink) = out.get_mut(idx) {
                    results.push(Ok(IndentRegionService.fill(file, request.words, *sink)));
                } else {
                    results.push(Err(WalkError::Unsupported));
                }
            } else {
                results.push(Err(WalkError::Unsupported));
            }
        }
        results
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

    fn spells(kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        vocabulary_of()
    }
}

impl<S, N, I, B, F, L> ryo_language::SyntaxRenderer<PythonWalk<WalkPorts<S, N, I, B, F, L>>>
    for PythonWalk<WalkPorts<S, N, I, B, F, L>>
where
    S: SyntaxPort + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatSyntaxPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionSyntaxPort,
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut PythonWalkFile<'_, N, B, F, L>,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(with_python_file(file, |target| {
            render_file(target, &request, words)
        }))
    }
}

impl<S, N, I, B, F, L> Fillers for PythonWalk<WalkPorts<S, N, I, B, F, L>>
where
    S: SyntaxPort + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatSyntaxPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionSyntaxPort,
{
    type File<'f>
        = PythonWalkFile<'f, N, B, F, L>
    where
        Self: 'f;

    type Renderer = Self;

    python_fillers_body!(with_python_file);

    fn brace_format_parse(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        with_python_file(file, |target| {
            BraceFormatReader { port }.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn brace_format_field(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        with_python_file(file, |target| {
            BraceFormatReader { port }.fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_parse(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        with_python_file(file, |target| {
            FormatReader { port }.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_field(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        with_python_file(file, |target| {
            FormatReader { port }.fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_specification(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatSpecification as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        with_python_file(file, |target| {
            FormatSpecificationReader { port }.fill_spec(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn literal_expression_parse(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::LiteralExpressionParse as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.literal_expression;
        with_python_file(file, |target| {
            LiteralExpressionReader { port }.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn raw_format_segment(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatSegment as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        with_python_file(file, |target| {
            RawFormatReader { port }.fill_segment(target, words, demand, rows)
        })
    }

    fn raw_format_field(
        _instruments: &impl Instruments,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        with_python_file(file, |target| {
            RawFormatReader { port }.fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.ast.completeness)
    }

    fn coverage(relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.ast.completeness, file.target)
    }

    fn named(
        file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - ryo_language::Fillers::named trait boundary
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        if !request.relations.iter().any(|rel| **rel == INDENT_REGION) {
            return request
                .relations
                .iter()
                .map(|_| Err(WalkError::Unsupported))
                .collect();
        }
        with_python_file(file, |target| {
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, relation) in request.relations.iter().enumerate() {
                if **relation == INDENT_REGION {
                    if let Some(sink) = out.get_mut(idx) {
                        results.push(Ok(IndentRegionService.fill(target, request.words, *sink)));
                    } else {
                        results.push(Err(WalkError::Unsupported));
                    }
                } else {
                    results.push(Err(WalkError::Unsupported));
                }
            }
            results
        })
    }

    fn notes(file: &mut Self::File<'_>, tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
        let notes = file.notes;
        with_python_file(file, |target| {
            let note = FactNotesService.noted_walk(&target.syntax, tree, bytes);
            notes.write(&note, out);
        });
    }

    fn spells(kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary() -> WalkVocabulary {
        vocabulary_of()
    }
}
