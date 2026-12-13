//! The fillers of the `walk` use case: every catalog relation Python fills, coverage metadata,
//! named-relation dispatch (`indent-region`), scalar rendering, notes serialization, and vocabulary.

use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::keyed_rows::interface::ReadNames;
use crate::domain::labels::interface::{Labels as _, OrderedFieldNames as _};
use crate::domain::labels::service::LabelsService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::BuildModel;
use crate::domain::model_view::types::{ModelInput, PythonWalk};
use crate::domain::node::interface::IndexAst as _;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::relations::types::{PythonFile, PythonWalkFile};
use crate::domain::rendering::interface::Rendering as _;

use crate::domain::standard_library::interface::StandardLibrary as _;
use crate::domain::standard_library::types::{ModulePath, StandardLibraryMembership};
use crate::domain::syntax::service::{kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::readers::brace_format::composition::BraceFormatReader;
use crate::inbound::use_cases::walk::readers::format::composition::FormatReader;
use crate::inbound::use_cases::walk::readers::format_specification::composition::FormatSpecificationReader;
use crate::inbound::use_cases::walk::readers::literal_expression::composition::LiteralExpressionReader;
use crate::inbound::use_cases::walk::readers::raw_format::composition::{
    RawFieldReader, RawFormatReader,
};
use crate::inbound::use_cases::walk::use_case::{WalkNotes, WalkPorts, fixed_names};
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FileCompleteness, Fill, FillCompleteness,
    FillExtent, Fillers, Instruments, KindBits, Relation, RelationsItem, RenderOutcome,
    RenderRequest, Rows, SyntaxCompleteness, TextCarriage, WalkError, WalkVocabulary,
};

impl<'v, I: Instruments, M: BuildModel<Instruments = I>> From<&'v mut PythonFile<'_, I, M>>
    for ModelInput<'v, I>
{
    fn from(file: &'v mut PythonFile<'_, I, M>) -> Self {
        Self {
            model: file.model,
            built: &mut file.built,
            table: file.syntax.table,
            tree: file.syntax.tree,
            file: file.syntax.file,
            syntax: file.syntax.completeness.syntax,
        }
    }
}

impl<N, I: Instruments, M, J> PythonWalkFile<'_, N, I, M, J> {
    /// Materialize the typed index once and retain each fill's analysis state.
    fn with_python_file<R>(&mut self, run: impl FnOnce(&mut PythonFile<'_, I, M>) -> R) -> R {
        let index = self.typed.get_or_init(|| self.indexer.index_ast(self.ast));
        let own = self
            .ast
            .segments
            .first()
            .map_or(index.nodes.len(), |segment| {
                usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
            });
        let mut view = PythonFile {
            builder: self.builder,
            nodes: self.nodes,
            children: self.children,
            unresolved: self.unresolved,
            lexical: self.lexical,
            shape_rows: self.shape_rows,
            type_rows: self.type_rows,
            name_facts: self.name_facts,
            standard: self.standard,
            identifiers: self.identifiers,
            numbers: self.numbers,
            literals: self.literals,
            evaluations: self.evaluations,
            terminals: self.terminals,
            shapes: self.shapes,
            keys: self.keys,
            types: self.types,
            syntax: SyntaxFile {
                table: self.table,
                nodes: index.nodes.get(..own).unwrap_or_default(),
                tree: TypedTree {
                    segments: &self.ast.segments,
                    parents: &self.ast.parents,
                    ends: &self.ast.ends,
                    nodes: &index.nodes,
                    annotations: self.ast.annotations,
                    declarations: self.ast.declarations,
                },
                text: self.ast.text,
                file: self.file_id,
                completeness: self.ast.completeness,
            },
            target: self.target,
            model: self.model,
            built: self.built,
            analysed: self.analysed,
            buffers: self.buffers,
        };
        let result = run(&mut view);
        self.built = view.built;
        self.analysed = view.analysed;
        result
    }
}

/// Each catalog item and the operation required from the worker selected by the root.
macro_rules! python_relations {
    ($expand:ident) => {
        $expand! {
            FillRows, filled {
                annotates: Annotates => crate::domain::relations::collections::relations::annotates::item::AnnotatesItem<I>;
                assigns: Assigns => crate::domain::relations::collections::relations::assigns::item::AssignsItem<I>;
                static_call: StaticCall => crate::domain::relations::collections::relations::static_call::item::StaticCallItem<I>;
                binding_event: BindingEvent => crate::domain::relations::collections::relations::binding_event::item::BindingEventItem<I>;
                binding_resolution: BindingResolution => crate::domain::relations::collections::relations::binding_resolution::item::BindingResolutionItem<I>;
                binding_use: BindingUse => crate::domain::relations::collections::relations::binding_use::item::BindingUseItem<I>;
                bytes_literal: BytesLiteral => crate::domain::relations::collections::relations::bytes_literal::item::BytesLiteralItem<I>;
                call_argument: CallArgument => crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem<I>;
                comment: Comment => crate::domain::relations::collections::relations::comment::item::CommentItem<I>;
                annotation_evaluation: AnnotationEvaluation => crate::domain::relations::collections::relations::annotation_evaluation::item::AnnotationEvaluationItem<I>;
                compiler_feature: CompilerFeature => crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem<I>;
                decorates: Decorates => crate::domain::relations::collections::relations::decorates::item::DecoratesItem<I>;
                defines: Defines => crate::domain::relations::collections::relations::defines::item::DefinesItem<I>;
                embedded_expression: EmbeddedExpression => crate::domain::relations::collections::relations::embedded_expression::item::EmbeddedExpressionItem<I>;
                function_terminal: FunctionTerminal => crate::domain::relations::collections::relations::function_terminal::item::FunctionTerminalItem<I>;
                identifier: Identifier => crate::domain::relations::collections::relations::identifier::item::IdentifierItem<I>;
                implicit_symbol: ImplicitSymbol => crate::domain::relations::collections::relations::implicit_symbol::item::ImplicitSymbolItem<I>;
                interpolated_string_literal: InterpolatedStringLiteral => crate::domain::relations::collections::relations::interpolated_string_literal::item::InterpolatedStringLiteralItem<I>;
                language_target: LanguageTarget => crate::domain::relations::collections::relations::language_target::item::LanguageTargetItem<I>;
                literal_properties: LiteralProperties => crate::domain::relations::collections::relations::literal_properties::item::LiteralPropertiesItem<I>;
                numeric_literal: NumericLiteral => crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem<I>;
                parameter: Parameter => crate::domain::relations::collections::relations::parameter::item::ParameterItem<I>;
                qualified_name: QualifiedName => crate::domain::relations::collections::relations::qualified_name::item::QualifiedNameItem<I>;
                source_location: SourceLocation => crate::inbound::use_cases::walk::readers::source_location::composition::SourceLocationItem<I>;
                standard_library_import: StandardLibraryImport => crate::domain::relations::collections::relations::standard_library_import::item::StandardLibraryImportItem<I>;
                static_import: StaticImport => crate::domain::relations::collections::relations::static_import::item::StaticImportItem<I>;
                string_literal: StringLiteral => crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem<I>;
                syntax_error: SyntaxError => crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem<I>;
            }

            KeyedFillItem, filled_keyed {
                binding_read: BindingRead => crate::domain::relations::collections::relations::binding_read::item::BindingReadItem<I>;
                binding_shadow: BindingShadow => crate::domain::relations::collections::relations::binding_shadow::item::BindingShadowItem<I>;
                constant_key: ConstantKey => crate::domain::relations::collections::relations::constant_key::item::ConstantKeyItem<I>;
                expression_shape: ExpressionShape => crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem<I>;
                expression_type: ExpressionType => crate::domain::relations::collections::relations::expression_type::item::ExpressionTypeItem<I>;
                function: Function => crate::domain::relations::collections::relations::function::item::FunctionItem<I>;
                inherits: Inherits => crate::domain::relations::collections::relations::inherits::item::InheritsItem<I>;
                lookup_scope: LookupScope => crate::domain::relations::collections::relations::lookup_scope::item::LookupScopeItem<I>;
                reference: Reference => crate::domain::relations::collections::relations::reference::item::ReferenceItem<I>;
                resolves: Resolves => crate::domain::relations::collections::relations::resolves::item::ResolvesItem<I>;
                scope: Scope => crate::domain::relations::collections::relations::scope::item::ScopeItem<I>;
                token_link: TokenLink => crate::inbound::use_cases::walk::readers::token_link::composition::TokenLinkItem<I>;
            }
        }
    };
}

use ryo_language::require_fill_rows;
python_relations!(require_fill_rows);

/// Write full or keyed rows through the worker registered for each relation.
macro_rules! dispatch {
    ($( $reader:ident, $operation:ident { $( $module:ident: $relation:ident => $item:path; )* } )*) => {
        $($(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let instruments = &self.ports.instruments;
                let fills = &self.ports.fills;
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = file.with_python_file( |target| {
                    fills.$operation::<$item>(target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*)*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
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

/// Shared completeness body.
pub(super) fn completeness_of(completeness: Wholeness) -> FileCompleteness {
    FileCompleteness {
        syntax: completeness.syntax,
        lexical: completeness.lexical,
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
fn vocabulary_of(
    kinds: ryo_language::WalkKinds,
    fields: ryo_language::FieldNames,
) -> WalkVocabulary {
    WalkVocabulary {
        kinds,
        fields,
        fixed: fixed_names(),
    }
}

impl<S, N, I, B, F, L, M, D, A, P, C, E, Q, J>
    ryo_language::SyntaxRenderer<PythonWalk<WalkPorts<S, N, I, B, F, L, M, D, A, P, C, E, Q, J>>>
    for PythonWalk<WalkPorts<S, N, I, B, F, L, M, D, A, P, C, E, Q, J>>
where
    Q: crate::domain::standard_format_spec::interface::StandardFormatSpec + Send + Sync + 'static,
    J: crate::domain::indent_region::interface::IndentRegion + Send + Sync + 'static,
    C: crate::domain::format_syntax::interface::WriteFormats + Send + Sync + 'static,
    E: crate::domain::literal_expression_parsing::interface::WriteLiteralExpressionParsing
        + Send
        + Sync
        + 'static,
    P: crate::domain::raw_format::interface::RawFormat + Send + Sync + 'static,
    D::Readers: ReadNames,
    D: ProviderRelations<I> + Send + Sync + 'static,
    A: crate::domain::string_annotations::interface::StringAnnotations + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
    M: BuildModel<Instruments = I> + Send + Sync + 'static,
    // Rendering consumes the associated file of this Fillers implementation.
    PythonSemantics: SemanticProvider<I, Builder = M>,
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        &self,
        file: &mut PythonWalkFile<'_, WalkNotes<N, I>, I, M, J>,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        let renderer = &self.ports.renderer;
        Ok(file.with_python_file(|target| renderer.render_file(&target.syntax, &request, words)))
    }
}

impl<S, N, I, B, F, L, M, D, A, P, C, E, Q, J> Fillers
    for PythonWalk<WalkPorts<S, N, I, B, F, L, M, D, A, P, C, E, Q, J>>
where
    Q: crate::domain::standard_format_spec::interface::StandardFormatSpec + Send + Sync + 'static,
    J: crate::domain::indent_region::interface::IndentRegion + Send + Sync + 'static,
    C: crate::domain::format_syntax::interface::WriteFormats + Send + Sync + 'static,
    E: crate::domain::literal_expression_parsing::interface::WriteLiteralExpressionParsing
        + Send
        + Sync
        + 'static,
    P: crate::domain::raw_format::interface::RawFormat + Send + Sync + 'static,
    D::Readers: ReadNames,
    D: ProviderRelations<I> + Send + Sync + 'static,
    A: crate::domain::string_annotations::interface::StringAnnotations + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
    M: BuildModel<Instruments = I> + Send + Sync + 'static,
    PythonSemantics: SemanticProvider<I, Builder = M>,
{
    type Instruments = I;
    type File<'f>
        = PythonWalkFile<'f, WalkNotes<N, I>, I, M, J>
    where
        Self: 'f;

    type Renderer = Self;

    fn renderer(&self) -> &Self::Renderer {
        self
    }

    python_relations!(dispatch);
    each_absent!(absent);

    fn brace_format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let port = &self.ports.brace_format;
        file.with_python_file(|target| {
            BraceFormatReader {
                port,
                literals: target.literals,
                nodes: target.nodes,
                names: self.ports.fills.readers().names(),
            }
            .fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn brace_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = &self.ports.brace_format;
        file.with_python_file(|target| {
            BraceFormatReader {
                port,
                literals: target.literals,
                nodes: target.nodes,
                names: self.ports.fills.readers().names(),
            }
            .fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatReader::new(
            &self.ports.nodes,
            &self.ports.literals,
            &self.ports.format_syntax,
            &self.ports.percent,
        );
        file.with_python_file(|target| {
            reader.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatField as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatReader::new(
            &self.ports.nodes,
            &self.ports.literals,
            &self.ports.format_syntax,
            &self.ports.percent,
        );
        file.with_python_file(|target| {
            reader.fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_specification(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatSpecification as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatSpecificationReader {
            names: self.ports.fills.readers().names(),
            port: &self.ports.brace_format,
            writer: &self.ports.format_spec,
        };
        file.with_python_file(|target| {
            reader.fill_spec(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn literal_expression_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::LiteralExpressionParse as RelationsItem>::Row>,
    ) -> Fill {
        let reader = LiteralExpressionReader::new(
            &self.ports.nodes,
            &self.ports.literals,
            &self.ports.literal_expression,
            &self.ports.literal_writer,
            &self.ports.raw_format,
        );
        file.with_python_file(|target| {
            reader.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn raw_format_segment(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatSegment as RelationsItem>::Row>,
    ) -> Fill {
        let port = &self.ports.format_syntax;
        file.with_python_file(|target| {
            RawFormatReader {
                policy: &self.ports.raw_format,
                port,
                literals: target.literals,
                nodes: target.nodes,
                names: self.ports.fills.readers().names(),
            }
            .fill_segment(target, words, demand, rows)
        })
    }

    fn raw_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let reader = RawFieldReader {
            names: self.ports.fills.readers().names(),
            policy: &self.ports.raw_format,
            port: &self.ports.format_syntax,
        };
        file.with_python_file(|target| {
            reader.fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.ast.completeness)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        let complete = file.ast.completeness.syntax == SyntaxCompleteness::Complete
            && file.standard.contains(
                file.target,
                ModulePath(crate::domain::language::constants::STDLIB_PROBE_MODULE),
            ) != StandardLibraryMembership::UnverifiedRelease;
        if complete {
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
            if !request.relations.iter().any(|rel| **rel == INDENT_REGION) {
                return request
                    .relations
                    .iter()
                    .map(|_| Err(WalkError::Unsupported))
                    .collect();
            }
            let indentation = file.indentation;
            file.with_python_file(|target| {
                let mut results = Vec::with_capacity(request.relations.len());
                for (idx, relation) in request.relations.iter().enumerate() {
                    if **relation == INDENT_REGION {
                        if let Some(sink) = out.get_mut(idx) {
                            results.push(Ok(indentation.fill(
                                &target.syntax,
                                &mut target.buffers.regions,
                                &mut target.buffers.open_regions,
                                request.words,
                                *sink,
                            )));
                        } else {
                            results.push(Err(WalkError::Unsupported));
                        }
                    } else {
                        results.push(Err(WalkError::Unsupported));
                    }
                }
                results
            })
        })
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromSource(|file, tree, bytes, out| {
            let notes = file.notes;
            file.with_python_file(|target| {
                let note = notes.facts.noted_walk(&target.syntax, tree, bytes);
                notes.codec.write(&note, out);
            });
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(
            kind_names(&self.ports.instruments),
            LabelsService.vocabulary(&self.ports.instruments).names(),
        )
    }
}
