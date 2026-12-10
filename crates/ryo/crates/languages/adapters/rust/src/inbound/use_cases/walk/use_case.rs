//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are Rust, drives the syntax port into the element table and tape, replays the tape into the
//! `FileTreeWriter`, and lends the walked file to the caller's `FileVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::fields::interface::Fields as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::types::{RustFile, RustWalk};
use crate::domain::language::constants::{COUNT_ELEMENTS, EMPTY_TEXT, SKIPS};
use crate::domain::language::service::reads;
use crate::domain::mention::constants::MENTION;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::ReadIndexes;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{SyntaxSource, Tape, TapeStep, TapeTexts, TextRange};
use crate::types::RustPoint;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Builders as _, BuildersService, Connection as _, ConnectionService, Count, CountName, Elements,
    EmbeddedMapping, EmbeddedText, ExpansionId, ExpansionMarks as _, ExpansionMarksService,
    Expansions, FieldCode, FileFacts, FileRelation, FileTreeWriter, FileVisit, Instruments,
    KindBits, LanguageNaming, MeasurementCount, NameText, Offset, OptionalCapability,
    ParseConfigurationIdentity, PointName, Position, ProjectUse, PropertyId, Recognition, Relation,
    RelationNeeds, ReportText, SkippedDirectory, SourcePath, SourceWords, Symbols, TableBuilder,
    Tree, TreeWrite as _, UnknownName, WalkError, WalkRequest,
};
use std::fmt::Write as _;
use strum::EnumCount as _;

/// The buffers a worker's walk keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct RustScratch {
    /// The elements of the file in hand.
    pub(crate) elements: Elements,
    /// The names of the file in hand.
    pub(crate) symbols: Symbols,
    /// What the fillers work out of the file.
    pub(crate) model: ReadIndexes,
    /// The parser's steps for the file, kept until the roles of its elements are known.
    pub(crate) tape: Tape,
    /// Reusable scratch buffer for decoded string literals.
    pub(crate) scratch_text: TapeTexts,
}

/// Walked file lent to `Fillers`, pairing the domain `RustFile` view with the injected notes codec.
#[derive(Debug)]
pub(crate) struct WalkFile<'f, N> {
    /// Domain view over the walked file tree and reusable indexes.
    pub(crate) view: RustFile<'f>,
    /// Borrowed per-file notes codec composed once at link time.
    pub(crate) notes: &'f N,
}

/// Writes each step into the file's elements and onto the tape.
struct Tee<'a, 'b> {
    /// The steps and their texts.
    tape: &'a mut Tape,
    /// Reusable scratch buffer for decoded string literals.
    scratch_text: &'a mut TapeTexts,
    /// The file's elements.
    elements: &'a mut TableBuilder<'b>,
}

impl Tee<'_, '_> {
    /// Appends `text` into the tape's text buffer and returns its byte range.
    fn kept(&mut self, text: NameText<'_>) -> TextRange {
        let from = Count::from(self.tape.texts.0.len());
        self.tape.texts.0.push_str(<&str>::from(text));
        TextRange {
            from,
            to: Count::from(self.tape.texts.0.len()),
        }
    }
}

impl Output for Tee<'_, '_> {
    fn string_values(&self) -> ryo_language::Flag {
        ryo_language::Flag::Raised
    }

    fn numeric_values(&self) -> ryo_language::Flag {
        ryo_language::Flag::Raised
    }

    fn enter(&mut self, kind: KindBits, start: Offset) {
        self.tape.steps.push(TapeStep::Enter(kind, start));
        BuildersService.enter_node(self.elements, kind, start);
    }

    fn leave(&mut self, end: Offset) {
        self.tape.steps.push(TapeStep::Leave(end));
        BuildersService.leave_node(self.elements, end);
    }

    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        let text = decoded.map(|value| self.kept(value));
        self.tape
            .steps
            .push(TapeStep::Token(kind, start, end, text));
        match decoded {
            Some(value) => BuildersService.decoded_token(self.elements, kind, start, end, value),
            None => BuildersService.token(self.elements, kind, start, end),
        }
    }

    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut TapeTexts) -> ryo_language::Flag,
    ) {
        self.scratch_text.0.clear();
        let ok = write(self.scratch_text);
        let text = (ok == ryo_language::Flag::Raised).then(|| {
            let from = Count::from(self.tape.texts.0.len());
            self.tape.texts.0.push_str(&self.scratch_text.0);
            TextRange {
                from,
                to: Count::from(self.tape.texts.0.len()),
            }
        });
        self.tape
            .steps
            .push(TapeStep::Token(kind, start, end, text));
        if ok == ryo_language::Flag::Raised {
            BuildersService.decoded_token(
                self.elements,
                kind,
                start,
                end,
                NameText::from(self.scratch_text.0.as_str()),
            );
        } else {
            BuildersService.token(self.elements, kind, start, end);
        }
    }

    fn property(&mut self, key: PropertyId, value: NameText<'_>) {
        let text = self.kept(value);
        self.tape.steps.push(TapeStep::Property(key, text));
        BuildersService.node_property(self.elements, key, value);
    }

    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result {
        let from = self.tape.texts.0.len();
        self.tape.texts.0.write_fmt(value)?;
        let to = self.tape.texts.0.len();
        self.tape.steps.push(TapeStep::Property(
            key,
            TextRange {
                from: Count::from(from),
                to: Count::from(to),
            },
        ));
        let rendered = self.tape.texts.0.get(from..to).unwrap_or_default();
        BuildersService.node_property(self.elements, key, NameText::from(rendered));
        Ok(())
    }

    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset) {
        let text = self.kept(NameText::from(<&str>::from(message)));
        self.tape.steps.push(TapeStep::Diagnostic(text, start, end));
        BuildersService.diagnose(self.elements, message, start, end);
    }

    fn adopt(&mut self, host: Position) {
        self.tape.steps.push(TapeStep::Adopt(host));
        ExpansionMarksService.adopt(self.elements, host);
    }

    fn origin(&mut self, at: Position, host: Position, expansion: ExpansionId) {
        ExpansionMarksService.mark_expansion(self.elements, at, host, expansion);
    }

    fn release(&mut self) {
        self.tape.steps.push(TapeStep::Release);
        ExpansionMarksService.release(self.elements);
    }
}

/// Writes the tape into the file tree writer, placing each element in the field `field` gives it.
/// Returns the number of elements written.
fn replay(
    tape: &Tape,
    builder: &mut FileTreeWriter<'_>,
    field: impl Fn(Position) -> FieldCode,
) -> Count {
    let text = |range: TextRange| {
        let from = usize::from(range.from);
        let to = usize::from(range.to);
        NameText::from(tape.texts.0.get(from..to).unwrap_or_default())
    };
    let mut host: Option<Position> = None;
    let mut depth = 0_usize;
    let mut place = 0_u32;
    let mut open = |writer: &mut FileTreeWriter<'_>,
                    current_depth: Count,
                    current_host: Option<Position>,
                    kind: KindBits,
                    start: Offset| {
        if usize::from(current_depth) == 0
            && let Some(host_pos) = current_host
        {
            let _embedded = writer.embed(
                host_pos,
                EmbeddedText {
                    text: NameText::from(EMPTY_TEXT),
                    mapping: EmbeddedMapping::Exact(Offset::from(0_u32)),
                },
            );
        }
        writer.enter_node(kind, field(Position::from(place)), start);
        place = place.saturating_add(1);
    };
    for step in &tape.steps {
        match *step {
            TapeStep::Enter(kind, start) => {
                open(builder, Count::from(depth), host, kind, start);
                depth += 1;
            }
            TapeStep::Leave(end) => {
                depth = depth.saturating_sub(1);
                builder.leave_node(end);
            }
            TapeStep::Token(kind, start, end, decoded) => {
                open(builder, Count::from(depth), host, kind, start);
                if let Some(decoded_range) = decoded {
                    builder.node_property(PropertyId::from(0_u16), text(decoded_range));
                }
                builder.leave_node(end);
            }
            TapeStep::Property(key, value) => builder.node_property(key, text(value)),
            TapeStep::Diagnostic(message, start, end) => {
                builder.diagnose(start, end, text(message));
            }
            TapeStep::Adopt(call) => host = Some(call),
            TapeStep::Release => host = None,
        }
    }
    Count::from(usize::try_from(place).unwrap_or(usize::MAX))
}

/// Collaborators injected into the Rust walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, N, I> {
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Per-file project notes codec, composed once at link time.
    pub(crate) notes: N,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

impl<S, N, I> WalkUseCase for RustWalk<WalkPorts<S, N, I>>
where
    S: SyntaxPort + 'static,
    N: NotesPort + 'static,
    I: Instruments,
{
    type Scratch = RustScratch;

    const KIND_COUNT: Count = ryo_language::count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes(),
    );

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from(NO_CONFIGURATION)
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match relation {
            Relation::NumericLiteral
            | Relation::Reference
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
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::BytesLiteral
            | Relation::CallArgument
            | Relation::Comment
            | Relation::CompilerFeature
            | Relation::ConstantKey
            | Relation::Decorates
            | Relation::Defines
            | Relation::Directive
            | Relation::DocumentLink
            | Relation::EmbeddedExpression
            | Relation::Entry
            | Relation::ExpressionShape
            | Relation::ExpressionType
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
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::Function
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::Inherits
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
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
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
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
        const DECLARATIONS: [FileRelation; 1] = [MENTION];
        &DECLARATIONS
    }

    /// Declines a path named explicitly: only the extension says a file is Rust.
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        match naming {
            LanguageNaming::Named => Recognition::Declines,
            LanguageNaming::Detected => reads(path),
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        SKIPS
    }

    fn source_words(&self) -> SourceWords {
        self.ports.syntax.source_words()
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut RustScratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        if self.recognizes(request.path, request.naming) != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        let bytes: &[u8] = request.source.into();
        scratch.tape.steps.clear();
        scratch.tape.texts.0.clear();
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkSyntax));
            let mut elements = BuildersService.table_builder(
                &mut scratch.elements,
                &mut scratch.symbols,
                request.source,
            );
            let mut dual_sink = Tee {
                tape: &mut scratch.tape,
                scratch_text: &mut scratch.scratch_text,
                elements: &mut elements,
            };
            let syntax_result = self.ports.syntax.read(SyntaxSource(bytes), &mut dual_sink);
            self.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        let view = Tree {
            elements: &scratch.elements,
            source: request.source,
            file: request.file,
        };
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkTree));
            let count = replay(&scratch.tape, tree, |at| {
                FieldsService.field_bits(FieldsService.field_of(&view, at))
            });
            let count_u64 = u64::try_from(usize::from(count)).unwrap_or(u64::MAX);
            self.ports.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: count_u64.into(),
                }],
            );
        }
        let finished_tree = {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(RustPoint::WalkFinished));
            let built = ryo_language::finished(tree);
            self.ports.instruments.leave(start, &[]);
            built
        };
        ModelService.clear(&mut scratch.model);
        let mut file = WalkFile {
            view: RustFile {
                elements: &mut scratch.elements,
                source: request.source,
                file: request.file,
                symbols: &mut scratch.symbols,
                model: &mut scratch.model,
            },
            notes: &self.ports.notes,
        };
        let mut source =
            ConnectionService.file_source::<Self, I>(&mut file, &self.ports.instruments);
        visit.visit(FileFacts {
            tree: finished_tree,
            source: request.source,
            file: request.file,
            path: request.path,
            facts: &mut source,
        });
        Ok(())
    }
}
