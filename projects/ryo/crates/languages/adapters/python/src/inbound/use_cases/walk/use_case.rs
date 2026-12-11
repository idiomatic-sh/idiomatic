//! The `walk` use case implementing `ryo_language::walk::interface::WalkUseCase`.

use crate::domain::extras::types::Extra;
use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::language::service::reads;
use crate::domain::lexical_facts::constants::{BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::Built;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::model_view::types::{
    Analysed, PythonFile, PythonScratch, PythonWalk, PythonWalkFile,
};
use crate::domain::node::types::{SyntaxFile, WalkBuffers, Walked, WalkedTree};
use crate::domain::nodes::types::Node;
use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_NAMES, LOCAL, UNRESOLVED,
};
use crate::domain::standard_library::types::TargetVersion;
use crate::domain::string_annotations::interface::StringAnnotations as _;
use crate::domain::string_annotations::service::StringAnnotationsService;

use crate::domain::string_annotations::types::{FormImports, FormSource};
use crate::domain::tokens::types::Token;
use crate::outbound::brace_format::interface::BraceFormatSyntaxPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionSyntaxPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{
    PythonSourceKind, ReportedSyntax, SyntaxRetention, SyntaxSource, WalkOptions,
};
use crate::settings::parser_settings::value::PythonParserSettings;
use crate::types::PythonPoint;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Connection as _, ConnectionService, Count, CountName, Expansions, FieldRequest, FileFacts,
    FileRelation, FileTree, FileTreeWriter, FileVisit, FixedNames, IdentifierTest, Instruments,
    LanguageNaming, MeasurementCount, NameText, NoteRequest, OptionalCapability,
    ParseConfigurationIdentity, PointName, Position, ProjectUse, Recognition, Relation,
    RelationNeeds, SkippedDirectory, SourcePath, SourceWords, TreeRead as _, UnknownName,
    WalkError, WalkRequest, WordForm, count_from_le_bytes, finished,
};
use std::collections::HashSet;
use strum::EnumCount as _;

use crate::domain::language::constants::STUB_EXTENSION;

/// Whether `text` is a valid Python identifier (`XID_Start` or `_`, then `XID_Continue`).
pub(crate) fn is_identifier(text: NameText<'_>) -> ryo_language::Flag {
    let mut chars = <&str>::from(text).chars();
    let valid = chars
        .next()
        .is_some_and(|ch| ch == '_' || unicode_ident::is_xid_start(ch))
        && chars.all(unicode_ident::is_xid_continue);
    if valid {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    }
}

/// Unit identifier classifier exposed through `WalkUseCase::source_words`.
struct PythonIdentifierTest;

impl IdentifierTest for PythonIdentifierTest {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if is_identifier(*text) == ryo_language::Flag::Raised {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}

/// Select stubs by a non-empty stem with the exact lowercase `.pyi` suffix.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn source_kind(path: SourcePath<'_>) -> PythonSourceKind {
    let name = <&str>::from(path)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    if name
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && extension == STUB_EXTENSION)
    {
        PythonSourceKind::Stub
    } else {
        PythonSourceKind::Python
    }
}

/// The ports the walk calls, which the edge injects.
pub(crate) struct WalkPorts<S, N, I, B, F, L> {
    /// The settings the files are read under.
    pub(crate) settings: PythonParserSettings,
    /// The parser adapter.
    pub(crate) syntax: S,
    /// The per-file notes codec, composed once at link time.
    pub(crate) notes: N,
    /// The measuring kit.
    pub(crate) instruments: I,
    /// The brace-format parser adapter.
    pub(crate) brace_format: B,
    /// The percent-format parser adapter.
    pub(crate) format_syntax: F,
    /// The string-annotation literal expression parser adapter.
    pub(crate) literal_expression: L,
}

/// The buffers a worker's walk keeps from file to file: the file view's, and what it decides the type expressions through.
#[derive(Debug)]
pub(crate) struct PythonWalkScratch {
    /// The model's and the fillers' buffers.
    pub(crate) file: PythonScratch,
    /// The imports of the file in hand that can name a typing form.
    pub(crate) forms: FormImports,
    /// The qualified name in hand while the walk asks what a name is.
    pub(crate) path: QualifiedPath,
    /// Reusable syntax-walk buffers handed to the syntax adapter and returned from file to file.
    pub(crate) walk: WalkBuffers,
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

impl<S, N, I, B, F, L> WalkUseCase for PythonWalk<WalkPorts<S, N, I, B, F, L>>
where
    S: SyntaxPort + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatSyntaxPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionSyntaxPort,
{
    type Scratch = PythonWalkScratch;

    const KIND_COUNT: Count =
        count_from_le_bytes((Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[OptionalCapability::ModuleIdentity]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.ports.settings.identity()
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match relation {
            Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::CallArgument
            | Relation::ConstantKey
            | Relation::EmbeddedExpression
            | Relation::ExpressionShape
            | Relation::ExpressionType
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::Identifier
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::NumericLiteral
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SourceLocation
            | Relation::StringLiteral => Expansions::Included,
            Relation::AnalyzedSource
            | Relation::Annotates
            | Relation::AnnotationEvaluation
            | Relation::Assigns
            | Relation::AttributePath
            | Relation::BindingEvent
            | Relation::BindingRead
            | Relation::BindingResolution
            | Relation::BindingShadow
            | Relation::BindingUse
            | Relation::BytesLiteral
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::Decorates
            | Relation::Defines
            | Relation::Directive
            | Relation::DocumentLink
            | Relation::Entry
            | Relation::FilePackage
            | Relation::FilesystemExecutable
            | Relation::FilesystemFile
            | Relation::FilesystemLine
            | Relation::FilesystemLineCount
            | Relation::FilesystemReadFailure
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::Function
            | Relation::FunctionTerminal
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::Inherits
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LookupScope
            | Relation::ManifestDiagnostic
            | Relation::Mapping
            | Relation::ModuleIdentity
            | Relation::PackageDependency
            | Relation::Parameter
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::ProjectNamespaceMembership
            | Relation::Prose
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SequenceElement
            | Relation::SourceDependency
            | Relation::StandardLibraryImport
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::TokenLink
            | Relation::TypeBound
            | Relation::Visibility
            | Relation::WorkspaceMember => Expansions::Excluded,
        }
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[INDENT_REGION]
    }

    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        match naming {
            LanguageNaming::Named => Recognition::Reads,
            LanguageNaming::Detected => reads(path),
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        crate::domain::language::constants::SKIPS
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: &PythonIdentifierTest,
            columns: &[],
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        crate::domain::language::constants::UNKNOWN_REASONS
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Reads
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut PythonWalkScratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        if request.naming == LanguageNaming::Detected && reads(request.path) != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        let mut elements_written = 0_u64;
        let syntax_mark = self
            .ports
            .instruments
            .enter(PointName::from(PythonPoint::WalkSyntax));
        let reported = if needs.0.contains(&Relation::SyntaxError) {
            ReportedSyntax::Every
        } else {
            ReportedSyntax::Refusals
        };
        scratch.file.model.target = TargetVersion::from(self.ports.settings.target_version());
        let buffers = std::mem::take(&mut scratch.walk);
        let emit_fields = if request.fields == FieldRequest::Wanted || !needs.0.is_empty() {
            FieldRequest::Wanted
        } else {
            FieldRequest::Unwanted
        };
        let retention = if needs.0.is_empty()
            && request.notes == NoteRequest::Unwanted
            && request.fields == FieldRequest::Unwanted
        {
            SyntaxRetention::DropAstBeforeFinish
        } else {
            SyntaxRetention::KeepAst
        };
        let mut built = Built::default();
        let mut consume = |walked: Walked<'_, '_, '_>, hosts: &mut Vec<Position>| match walked {
            Walked::Strings(walked_tree) => {
                self.type_hosts(scratch, &mut built, walked_tree, hosts);
            }
            Walked::Whole(written, walked_tree) => {
                let finish_mark = self
                    .ports
                    .instruments
                    .enter(PointName::from(PythonPoint::WalkFinished));
                let finalized = finished(written);
                self.ports.instruments.leave(finish_mark, &[]);
                elements_written =
                    u64::try_from(usize::from(finalized.element_count())).unwrap_or(u64::MAX);
                let mut walk_file = PythonWalkFile {
                    file: file_view(
                        finalized,
                        walked_tree,
                        request.file,
                        &mut scratch.file,
                        built,
                    ),
                    notes: &self.ports.notes,
                    brace_format: &self.ports.brace_format,
                    format_syntax: &self.ports.format_syntax,
                    literal_expression: &self.ports.literal_expression,
                };
                let mut source = ConnectionService
                    .file_source::<Self, I>(&mut walk_file, &self.ports.instruments);
                visit.visit(FileFacts {
                    tree: finalized,
                    source: request.source,
                    file: request.file,
                    path: request.path,
                    facts: &mut source,
                });
            }
        };
        let source = SyntaxSource(<&[u8]>::from(request.source));
        let kind = source_kind(request.path);
        scratch.walk = self.ports.syntax.read(
            source,
            WalkOptions {
                source_kind: kind,
                reported,
                emit_fields,
                retention,
            },
            tree,
            buffers,
            &mut consume,
        );
        self.ports.instruments.leave(
            syntax_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_ELEMENTS),
                value: elements_written.into(),
            }],
        );
        Ok(())
    }
}

/// Where a name comes from, as the fillers write it: the same in every file.
const PROVENANCE: &[&str] = &[BUILTIN, LOCAL, UNRESOLVED, AMBIGUOUS];

/// The texts Python's fillers write that are the same in every file: the fixed names of the run.
pub(crate) fn fixed_names() -> FixedNames {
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
        crate::inbound::use_cases::walk::readers::format::constants::FIXED_NAMES,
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

impl<S, N, I, B, F, L> PythonWalk<WalkPorts<S, N, I, B, F, L>>
where
    S: SyntaxPort,
    N: NotesPort,
    I: Instruments,
    B: BraceFormatSyntaxPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionSyntaxPort,
{
    /// The places of the strings the walk met since it last asked that the language reads as type expressions.
    fn type_hosts(
        &self,
        scratch: &mut PythonWalkScratch,
        built: &mut Built,
        tree: &WalkedTree<'_>,
        hosts: &mut Vec<Position>,
    ) {
        *built = Built::default();
        hosts.clear();
        if tree.strings.is_empty() {
            return;
        }
        let strings_examined = u64::try_from(tree.strings.len()).unwrap_or(u64::MAX);
        let model_mark = self
            .ports
            .instruments
            .enter(PointName::from(PythonPoint::WalkModel));
        let typed = TypedTree {
            segments: &tree.segments,
            parents: &tree.parents,
            ends: &tree.ends,
            nodes: &tree.nodes,
            annotations: tree.annotations,
            declarations: tree.declarations,
        };
        StringAnnotationsService.form_imports(typed, &tree.imports, &mut scratch.forms);
        StringAnnotationsService.type_strings(
            &mut FormSource {
                tree: typed,
                imports: &scratch.forms,
                model: &mut scratch.file.model,
                built,
                path: &mut scratch.path,
            },
            &tree.strings,
            hosts,
        );
        self.ports.instruments.leave(
            model_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_STRINGS),
                value: strings_examined.into(),
            }],
        );
    }
}

/// Builds the borrowed file view used by both catalog and column suppliers.
pub(crate) fn file_view<'a>(
    table: &'a FileTree,
    tree: &'a WalkedTree<'_>,
    file: ryo_language::FileId,
    scratch: &'a mut PythonScratch,
    built: Built,
) -> PythonFile<'a> {
    let own = tree.segments.first().map_or(tree.nodes.len(), |segment| {
        usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
    });
    let target = scratch.model.target;
    PythonFile {
        syntax: SyntaxFile {
            table,
            nodes: tree.nodes.get(..own).unwrap_or_default(),
            tree: TypedTree {
                segments: &tree.segments,
                parents: &tree.parents,
                ends: &tree.ends,
                nodes: &tree.nodes,
                annotations: tree.annotations,
                declarations: tree.declarations,
            },
            text: tree.text,
            file,
            completeness: tree.completeness,
        },
        target,
        model: &mut scratch.model,
        built,
        analysed: Analysed::default(),
        buffers: &mut scratch.buffers,
    }
}
