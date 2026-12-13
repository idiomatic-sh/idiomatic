//! The fillers of the `walk` use case: every catalog relation Python fills, coverage metadata,
//! named-relation dispatch (`indent-region`), scalar rendering, notes serialization, and vocabulary.

use super::use_case::PythonWalkScratch;
use crate::domain::fact_notes::interface::FactNotes;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::lexical_facts::constants::{BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use crate::domain::model_view::types::{PythonScratch, QualifiedPath};
use crate::domain::node::types::WalkBuffers;
use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_NAMES, LOCAL, UNRESOLVED,
};
use crate::domain::string_annotations::types::FormImports;
use ryo_language::{ByteSlice, Bytes, FileTree, FixedNames, NameText};
use std::collections::HashSet;

use crate::domain::labels::interface::OrderedFieldNames;

use crate::domain::model_lexical::types::TypedTree;

use crate::domain::model::interface::Model;
use crate::domain::model_view::types::{ModelInput, PythonWalk};
use crate::domain::node::interface::IndexAst as _;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::relations::types::{PythonFile, PythonWalkFile};

use super::readers::{
    BraceRows, FormatBatch, LiteralRows, PercentRows, RawRows, SpecificationRows,
};
use crate::domain::standard_library::interface::StandardLibrary as _;
use crate::domain::standard_library::types::{ModulePath, StandardLibraryMembership};
use crate::domain::syntax::service::{kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::use_case::{WalkNotes, WalkPorts};

use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;

use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FileCompleteness, Fill, FillCompleteness,
    FillExtent, Fillers, Instruments, KindBits, Relation, RelationsItem, RenderOutcome,
    RenderRequest, Rows, SyntaxCompleteness, TextCarriage, WalkError, WalkVocabulary,
};

impl<'v, I: Instruments> From<&'v mut PythonFile<'_, I>> for ModelInput<'v, I> {
    fn from(file: &'v mut PythonFile<'_, I>) -> Self {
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

impl<N, I: Instruments, J> PythonWalkFile<'_, N, I, J> {
    /// Materialize the typed index once and retain each fill's analysis state.
    fn with_python_file<R>(&mut self, run: impl FnOnce(&mut PythonFile<'_, I>) -> R) -> R {
        let index = self.typed.get_or_init(|| self.indexer.index_ast(self.ast));
        let own = self
            .ast
            .segments
            .first()
            .map_or(index.nodes.len(), |segment| {
                usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
            });
        let mut view = PythonFile {
            nodes: self.nodes,
            children: self.children,
            unresolved: self.unresolved,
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

/// Where a name comes from, as the fillers write it: the same in every file.
const PROVENANCE: &[&str] = &[BUILTIN, LOCAL, UNRESOLVED, AMBIGUOUS];

/// The texts Python's fillers write that are the same in every file: the fixed names of the run.
fn fixed_names() -> FixedNames {
    let concepts: [&[&'static str]; 18] = [
        crate::domain::token_links::constants::FIXED_NAMES,
        crate::domain::relations::collections::relations::expression_type::constants::FIXED_NAMES,
        crate::domain::expression_types::constants::FIXED_NAMES,
        crate::domain::literal_facts::constants::FIXED_NAMES,
        crate::domain::semantic_syntax::constants::FIXED_NAMES,
        crate::domain::relations::collections::relations::compiler_feature::constants::FIXED_NAMES,
        crate::domain::annotation_evaluation::constants::FIXED_NAMES,
        crate::domain::spec_facts::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::format_specification::constants::FIXED_NAMES,
        crate::domain::format_syntax::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::literal_expression::constants::FIXED_NAMES,
        crate::domain::literal_expression_parsing::constants::FIXED_NAMES,
        &crate::domain::format_syntax::constants::FLAG_SPELLINGS,
        crate::domain::name_facts::constants::FIXED_NAMES,
        crate::domain::terminal_flow::constants::FIXED_NAMES,
        crate::inbound::use_cases::walk::readers::brace_format::constants::FIXED_NAMES,
        crate::domain::binding_facts::constants::FIXED_NAMES,
        PROVENANCE,
    ];
    let implicit = crate::domain::lexical_facts::constants::FIXED_NAMES;
    let catalogs = BUILTIN_ATTRIBUTES
        .iter()
        .chain(MODULE_GLOBALS)
        .map(|entry| entry.name);
    let mut stated = HashSet::new();
    FixedNames(
        concepts
            .into_iter()
            .chain([implicit])
            .flatten()
            .map(|&text| NameText::from(text))
            .chain(BUILTIN_NAMES.iter().copied())
            .chain(catalogs)
            .filter(|name| {
                let text = <&str>::from(*name);
                !text.is_empty() && stated.insert(text)
            })
            .collect(),
    )
}

impl Default for PythonWalkScratch {
    /// A worker's buffers, born with the fixed names the language states for the run: its fillers write each by its handle,
    /// the same word in every file, so no word is forgotten when a file begins.
    fn default() -> Self {
        let mut file = PythonScratch::default();
        file.model.words.get_mut().fixed.declared = fixed_names().0;
        Self {
            file,
            forms: FormImports::default(),
            path: QualifiedPath::default(),
            walk: WalkBuffers::default(),
        }
    }
}

/// Write project notes from one lent walk.
pub(crate) trait WriteNotes<I: Instruments> {
    /// Extract imports from the original bytes and serialize the resulting note.
    fn write_source(
        &self,
        syntax: &SyntaxFile<'_, I>,
        tree: &FileTree<I>,
        bytes: ByteSlice<'_>,
        out: &mut Bytes,
    );
}

impl<I: Instruments, N: NotesPort, K: FactNotes> WriteNotes<I> for WalkNotes<N, K> {
    fn write_source(
        &self,
        syntax: &SyntaxFile<'_, I>,
        tree: &FileTree<I>,
        bytes: ByteSlice<'_>,
        out: &mut Bytes,
    ) {
        let note = self.facts.noted_walk(syntax, tree, bytes);
        self.codec.write(&note, out);
    }
}

impl From<FormatBatch> for Fill {
    fn from(batch: FormatBatch) -> Self {
        Self::Written(match batch {
            FormatBatch::Whole => FillExtent::Whole,
            FormatBatch::Segment(_) => FillExtent::Asked,
        })
    }
}

/// Select a single carrier only when its relation supports that key.
/// Decoded and specification readers always publish complete batches, including for column requests.
fn format_batch(relation: Relation, demand: &Demand) -> FormatBatch {
    if relation == Relation::RawFormatSegment
        && let Demand::Key { column, key } = demand
        && let Ok(ordinal) = usize::try_from(u32::from(*column))
        && ryo_language::RawFormatSegment::columns().get(ordinal)
            == Some(&ryo_language::RawFormatSegmentColumn::Id)
    {
        FormatBatch::Segment(*key)
    } else {
        FormatBatch::Whole
    }
}

/// Catalog declarations used by both linked and registered Python walks.
pub(crate) trait WalkMetadata {
    /// Names in provider code order.
    fn vocabulary(&self) -> WalkVocabulary;
    /// Relations answered by this walk.
    fn coverage(&self, relation: Relation) -> Coverage;
    /// Whether an element carries its original spelling.
    fn spells(&self, kind: KindBits) -> TextCarriage;
}

/// Bind vocabulary generation to the field projection and kit selected at registration.
pub(crate) struct WalkMetadataService<I, V> {
    /// Field names in code order.
    fields: V,
    /// Recorder for the syntax vocabulary.
    instruments: I,
}

impl<I: Instruments, V: OrderedFieldNames> WalkMetadataService<I, V> {
    /// Bind both vocabularies for the lifetime of the provider.
    pub(crate) const fn new(fields: V, instruments: I) -> Self {
        Self {
            fields,
            instruments,
        }
    }
}

impl<I: Instruments, V: OrderedFieldNames> WalkMetadata for WalkMetadataService<I, V> {
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: kind_names(&self.instruments),
            fields: self.fields.names(),
            fixed: fixed_names(),
        }
    }
    /// Static coverage answer for every catalog relation.
    /// Shared coverage declaration for `PythonWalk`.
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

    /// Shared token spelling carriage rule.
    fn spells(&self, kind: KindBits) -> TextCarriage {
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
}

impl<S, N, I, B, F, L, D, A, P, R, V, M, Q, J>
    ryo_language::SyntaxRenderer<PythonWalk<WalkPorts<S, N, I, B, F, L, D, A, P, R, V, M, Q, J>>>
    for PythonWalk<WalkPorts<S, N, I, B, F, L, D, A, P, R, V, M, Q, J>>
where
    Q: SpecificationRows + Send + Sync + 'static,
    J: crate::domain::indent_region::interface::IndentRegion + Send + Sync + 'static,
    R: crate::domain::rendering::interface::Rendering<Instruments = I> + Send + Sync + 'static,
    V: WalkMetadata + Send + Sync + 'static,
    M: Model + Send + Sync + 'static,
    P: RawRows + Send + Sync + 'static,
    D: ProviderRelations<I> + Send + Sync + 'static,
    A: crate::domain::string_annotations::interface::StringAnnotations + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    N: WriteNotes<I> + Send + Sync + 'static,
    I: Instruments,
    B: BraceRows + Send + Sync + 'static,
    F: PercentRows + Send + Sync + 'static,
    L: LiteralRows + Send + Sync + 'static,
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        &self,
        file: &mut PythonWalkFile<'_, N, I, J>,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        let renderer = &self.ports.renderer;
        Ok(file.with_python_file(|target| renderer.render_file(&target.syntax, &request, words)))
    }
}

impl<S, N, I, B, F, L, D, A, P, R, V, M, Q, J> Fillers
    for PythonWalk<WalkPorts<S, N, I, B, F, L, D, A, P, R, V, M, Q, J>>
where
    Q: SpecificationRows + Send + Sync + 'static,
    J: crate::domain::indent_region::interface::IndentRegion + Send + Sync + 'static,
    R: crate::domain::rendering::interface::Rendering<Instruments = I> + Send + Sync + 'static,
    V: WalkMetadata + Send + Sync + 'static,
    M: Model + Send + Sync + 'static,
    P: RawRows + Send + Sync + 'static,
    D: ProviderRelations<I> + Send + Sync + 'static,
    A: crate::domain::string_annotations::interface::StringAnnotations + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    N: WriteNotes<I> + Send + Sync + 'static,
    I: Instruments,
    B: BraceRows + Send + Sync + 'static,
    F: PercentRows + Send + Sync + 'static,
    L: LiteralRows + Send + Sync + 'static,
{
    type Instruments = I;
    type File<'f>
        = PythonWalkFile<'f, N, I, J>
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
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::BraceFormatParse, demand);
        file.with_python_file(|target| {
            self.ports
                .formats
                .brace_format
                .fill_parse(target, words, rows);
        });
        Fill::from(batch)
    }

    fn brace_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::BraceFormatField, demand);
        file.with_python_file(|target| {
            self.ports
                .formats
                .brace_format
                .fill_field(target, words, rows);
        });
        Fill::from(batch)
    }

    fn format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::FormatParse, demand);
        file.with_python_file(|target| {
            self.ports.formats.percent.fill_parse(target, words, rows);
        });
        Fill::from(batch)
    }

    fn format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatField as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::FormatField, demand);
        file.with_python_file(|target| {
            self.ports.formats.percent.fill_field(target, words, rows);
        });
        Fill::from(batch)
    }

    fn format_specification(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatSpecification as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::FormatSpecification, demand);
        file.with_python_file(|target| {
            self.ports
                .formats
                .format_spec
                .fill_spec(target, words, rows);
        });
        Fill::from(batch)
    }

    fn literal_expression_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::LiteralExpressionParse as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::LiteralExpressionParse, demand);
        file.with_python_file(|target| {
            self.ports
                .formats
                .literal_expression
                .fill_parse(target, words, rows);
        });
        Fill::from(batch)
    }

    fn raw_format_segment(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatSegment as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::RawFormatSegment, demand);
        file.with_python_file(|target| {
            self.ports
                .formats
                .raw_format
                .fill_segment(target, words, batch, rows);
        });
        Fill::from(batch)
    }

    fn raw_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let batch = format_batch(Relation::RawFormatField, demand);
        file.with_python_file(|target| {
            self.ports
                .formats
                .raw_format
                .fill_field(target, words, rows);
        });
        Fill::from(batch)
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let Wholeness { syntax, lexical } = file.ast.completeness;
        FileCompleteness { syntax, lexical }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.metadata.coverage(relation)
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
                notes.write_source(&target.syntax, tree, bytes, out);
            });
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.ports.metadata.spells(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.metadata.vocabulary()
    }
}
