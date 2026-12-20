//! Write six lexical relations from the semantic model. Each writes every row of its relation; the per-file view is whatever implements `SemanticsAccess`.
//!
//! `resolves` and `qualified-name` keep their present meaning: one static answer per name that is read (the last definition
//! before it in source order, else the first in a function-like scope; `name_facts::service` states the rule). Whether they
//! become the reaching set with the selection in the rule pack is an open decision of the product's owner.
use super::constants as implicit;
use super::constants::{BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use super::interface::LexicalProjectionServicePort;
use super::interface::{LexicalFactsServicePort, LexicalVocabulary};
use super::types::LexicalFactsInputs;
use ryo_language::TableOrdinal;
use std::sync::Arc;

use super::types::{
    ImplicitBuiltins, NameProvenance, ProvenanceWords, QualifiedNameRowMatch, ReferenceRowMatch,
    ResolutionSource, ResolvesRowMatch, ScopeRowMatch,
};
use crate::domain::model_definitions::types::{DefinitionWord, NameDefinition};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{
    ImportOrigin, ImportRename, NameUse, NodeClass, ScopeOpening,
};
use crate::domain::model_names::interface::{ModelNamesServicePort, NameBatchServicePort};
use crate::domain::model_names::types::{BuiltinVersion, FactWords, NameSpelling, NameTable};
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::model_resolution::types::{OriginProof, ResolvedBinding};
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::model_view::types::{ModelPart, ModelRead, QualifiedPath, SemanticModel};
use crate::domain::name_facts::constants as refinements;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_MODULE, LOCAL, NOT_APPLICABLE, UNRESOLVED,
};
use crate::domain::qualification::interface::QualificationServicePort;
use crate::domain::qualification::types::Builtin;
use crate::domain::syntax::constants::DOT;
use crate::domain::unresolved_names::interface::UnresolvedNamesServicePort;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::DefinesRow;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::ImplicitSymbolRow;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::QualifiedNameRow;
use ryo_language::ReferenceRow;
use ryo_language::ReportText;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort as Rows;
use ryo_language::ScopeRow;
use ryo_language::author::types::SyntaxCompleteness;

/// The positions of the file's nodes, in id order.
fn positions(read: ModelRead<'_>) -> impl Iterator<Item = Position> + use<> {
    (0..TableOrdinal::from_index(read.model.lexical.class.len()).0).map(Position::from)
}

/// The word that says what a definition is, more finely than its kind.
fn refinement(word: DefinitionWord) -> NameText<'static> {
    NameText::from(match word {
        DefinitionWord::Function => refinements::FUNCTION,
        DefinitionWord::AsyncFunction => refinements::ASYNC_FUNCTION,
        DefinitionWord::Method => refinements::METHOD,
        DefinitionWord::AsyncMethod => refinements::ASYNC_METHOD,
        DefinitionWord::Class => refinements::CLASS,
        DefinitionWord::Exception => refinements::EXCEPTION,
        DefinitionWord::Pattern => refinements::PATTERN,
        DefinitionWord::FromImport => refinements::FROM_IMPORT,
        DefinitionWord::Import => refinements::IMPORT,
        DefinitionWord::Variable => refinements::VARIABLE,
        DefinitionWord::TypeAlias => refinements::TYPE_ALIAS,
        DefinitionWord::PositionalOnly => refinements::POSITIONAL_ONLY,
        DefinitionWord::PositionalOrKeyword => refinements::POSITIONAL_OR_KEYWORD,
        DefinitionWord::KeywordOnly => refinements::KEYWORD_ONLY,
        DefinitionWord::VarPositional => refinements::VAR_POSITIONAL,
        DefinitionWord::VarKeyword => refinements::VAR_KEYWORD,
        DefinitionWord::TypeVar => refinements::TYPE_VAR,
        DefinitionWord::TypeVarTuple => refinements::TYPE_VAR_TUPLE,
        DefinitionWord::ParamSpec => refinements::PARAM_SPEC,
    })
}

/// Worker-bound lexical facts.
pub(super) struct LexicalFactsService<I, Source, File = (), Out = ()> {
    /// Selected worker policies or the worker borrowed for a single read.
    source: Source,
    /// File selected by the current request.
    file: File,
    /// Output of the projected relation.
    rows: Out,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    N: ModelNamesServicePort,
    G: NodeServicePort,
    C: Cells,
    R: ModelResolutionServicePort,
    W: NameBatchServicePort,
    U: UnresolvedNamesServicePort,
    Q: QualificationServicePort,
> LexicalFactsService<I, LexicalFactsInputs<M, L, N, G, C, R, W, U, Q>>
{
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) fn new(
        view: Arc<M>,
        lexical: L,
        names: N,
        nodes: G,
        resolution: R,
        vocabulary: LexicalVocabulary<W, U, Q, C>,
        instruments: I,
    ) -> Self {
        let LexicalVocabulary {
            batch,
            origins,
            builtins,
            cells,
        } = vocabulary;
        Self {
            instruments,
            source: LexicalFactsInputs {
                view,
                lexical,
                names,
                nodes,
                cells,
                resolution,
                batch,
                origins,
                builtins,
            },
            file: (),
            rows: (),
        }
    }

    /// The row of one definition.
    fn defines_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        definition: &NameDefinition,
    ) -> DefinesRow {
        DefinesRow {
            id: self.node(read, definition.at),
            kind: definition.kind,
            refinement: self.source.batch.fixed_word(
                words,
                &mut known.fixed,
                refinement(definition.word),
            ),
            name: self.source.batch.name_word(
                &read.model.names,
                words,
                &mut known.names,
                definition.name,
            ),
            owner: self.node(read, definition.owner),
            file: read.file,
            span: definition.named,
        }
    }

    /// The name expression the name or attribute expression `at` starts from: itself, or the innermost object of a chain of
    /// attributes; none when the chain starts from another kind of expression.
    fn base_of(&self, model: &SemanticModel, at: Position) -> Option<Position> {
        let mut base = at;
        loop {
            let class = self.source.lexical.entry(&model.lexical.class, base);
            if class == NodeClass::Name {
                return Some(base);
            }
            if class != NodeClass::Attribute {
                return None;
            }
            base = Position::from(u32::from(base).saturating_add(1));
        }
    }

    /// Appends to `path` the attributes read from the base of the chain up to `at`, each after a dot.
    fn append_attributes(&self, model: &SemanticModel, at: Position, path: &mut QualifiedPath) {
        if self.source.lexical.entry(&model.lexical.class, at) != NodeClass::Attribute {
            return;
        }
        self.append_attributes(model, Position::from(u32::from(at).saturating_add(1)), path);
        path.0.push_str(DOT);
        if let NameSpelling::Text(text) = self.source.names.text_of(
            &model.names,
            self.source.lexical.name_of(&model.lexical, at),
        ) {
            path.0.push_str(<&str>::from(text));
        }
    }

    /// Writes into `path` the name an import brings, as its statement writes it.
    fn import_path(&self, names: &NameTable, origin: &ImportOrigin, path: &mut QualifiedPath) {
        if let Some(level) = origin.level {
            for _ in 0..level.0 {
                path.0.push_str(DOT);
            }
            if let NameSpelling::Text(module) = self.source.names.text_of(names, origin.module) {
                path.0.push_str(<&str>::from(module));
                path.0.push_str(DOT);
            }
        }
        let written = if origin.level.is_some() || origin.rename == ImportRename::Renamed {
            origin.name
        } else {
            origin.head
        };
        if let NameSpelling::Text(text) = self.source.names.text_of(names, written) {
            path.0.push_str(<&str>::from(text));
        }
    }
}

impl<
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    N: ModelNamesServicePort,
    G: NodeServicePort,
    C: Cells,
    R: ModelResolutionServicePort,
    W: NameBatchServicePort,
    U: UnresolvedNamesServicePort,
    Q: QualificationServicePort,
> LexicalFactsServicePort
    for LexicalFactsService<I, LexicalFactsInputs<M, L, N, G, C, R, W, U, Q>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, 'f, Out>
        = LexicalFactsService<&'a I, &'a Self, &'a mut PythonFile<'f>, &'a mut Out>
    where
        Self: 'a,
        'f: 'a,
        Out: 'a;

    fn span_at(&self, read: ModelRead<'_>, at: Position) -> ByteSpan {
        Element::from((
            read.table,
            self.source.nodes.table_id(read.tree.segments, at),
        ))
        .span
    }

    fn node(&self, read: ModelRead<'_>, at: Position) -> NodeId {
        self.source.cells.node_id(
            read.file,
            self.source.nodes.table_id(read.tree.segments, at),
        )
    }

    fn own_count(&self, read: ModelRead<'_>) -> Position {
        let all = TableOrdinal::from_index(read.model.lexical.class.len()).0;
        Position::from(
            read.tree
                .segments
                .first()
                .map_or(all, |segment| u32::from(segment.first).min(all)),
        )
    }

    fn scope_row(&self, read: ModelRead<'_>, at: Position) -> ScopeRowMatch {
        let lexical = &read.model.lexical;
        let ScopeOpening::Opens(_) = self
            .source
            .lexical
            .scope_form(self.source.lexical.entry(&lexical.class, at))
        else {
            return ScopeRowMatch::NotScope;
        };
        let parent = if at == MODULE {
            MODULE
        } else {
            self.source.lexical.scope_at(lexical, at)
        };
        ScopeRowMatch::Row(ScopeRow {
            parent: self.node(read, parent),
            child: self.node(read, at),
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    fn reference_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        path: &mut QualifiedPath,
        at: Position,
    ) -> ReferenceRowMatch {
        let lexical = &read.model.lexical;
        let class = self.source.lexical.entry(&lexical.class, at);
        let usage = self.source.lexical.entry(&lexical.usage, at);
        let used = (class == NodeClass::Name && usage != NameUse::Store)
            || (class == NodeClass::Attribute && usage == NameUse::Load);
        if !used {
            return ReferenceRowMatch::NotReference;
        }
        // A name the parser recovered without writing it (`x = $`) spans no byte: it names nothing.
        let span = self.span_at(read, at);
        if class == NodeClass::Name && span.start == span.end {
            return ReferenceRowMatch::NotReference;
        }
        let parent = self.source.lexical.parent_of(read.tree, at);
        let object_of_read = self.source.lexical.entry(&lexical.class, parent)
            == NodeClass::Attribute
            && u32::from(parent).saturating_add(1) == u32::from(at)
            && self.source.lexical.entry(&lexical.usage, parent) == NameUse::Load;
        if object_of_read {
            return ReferenceRowMatch::NotReference;
        }
        let Some(base) = self.base_of(read.model, at) else {
            return ReferenceRowMatch::NotReference;
        };
        path.0.clear();
        if let NameSpelling::Text(text) = self.source.names.text_of(
            &read.model.names,
            self.source.lexical.name_of(lexical, base),
        ) {
            path.0.push_str(<&str>::from(text));
        }
        self.append_attributes(read.model, at, path);
        ReferenceRowMatch::Row(ReferenceRow {
            occurrence: self.node(read, at),
            owner: self.node(read, self.source.lexical.scope_at(lexical, at)),
            target: self
                .source
                .batch
                .word(words, NameText::from(path.0.as_ref())),
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    fn resolves_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        at: Position,
        source: ResolutionSource,
    ) -> ResolvesRowMatch {
        let lexical = &read.model.lexical;
        if self.source.lexical.entry(&lexical.class, at) != NodeClass::Name
            || self.source.lexical.entry(&lexical.usage, at) != NameUse::Load
        {
            return ResolvesRowMatch::Unresolved;
        }
        let ResolvedBinding::Bound(definition) = (match source {
            ResolutionSource::Built => self
                .source
                .resolution
                .resolved_at(&read.model.resolution, at),
            ResolutionSource::Single => self.source.resolution.resolve(
                &read.model.definitions,
                lexical,
                read.tree,
                at,
                self.source.lexical.name_of(lexical, at),
            ),
        }) else {
            return ResolvesRowMatch::Unresolved;
        };
        ResolvesRowMatch::Row(ResolvesRow {
            occurrence: self.node(read, at),
            owner: self.node(read, self.source.lexical.scope_at(lexical, at)),
            name: self.source.batch.name_word(
                &read.model.names,
                words,
                &mut known.names,
                self.source.lexical.name_of(lexical, at),
            ),
            definition: self.node(read, definition),
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    fn qualify(
        &self,
        model: &SemanticModel,
        at: Position,
        path: &mut QualifiedPath,
    ) -> NameProvenance {
        let Some(base) = self.base_of(model, at) else {
            return NameProvenance::Unresolved;
        };
        let name = self.source.lexical.name_of(&model.lexical, base);
        let binding = self.source.resolution.resolved_at(&model.resolution, base);
        if self.source.resolution.proof_of(
            &model.definitions,
            &model.lexical,
            &model.names,
            base,
            name,
            binding,
        ) == OriginProof::Unproven
        {
            return NameProvenance::Ambiguous;
        }
        path.0.clear();
        let provenance = if let ResolvedBinding::Bound(found) = binding {
            let Ok(place) = model
                .lexical
                .imports
                .binary_search_by_key(&found, |origin| origin.at)
            else {
                return NameProvenance::Local;
            };
            let Some(origin) = model.lexical.imports.get(place) else {
                return NameProvenance::Local;
            };
            self.import_path(&model.names, origin, path);
            NameProvenance::Import
        } else if let BuiltinVersion::Introduced(since) =
            self.source.names.builtin_of(&model.names, name)
        {
            path.0.push_str(BUILTIN_MODULE);
            path.0.push_str(DOT);
            if let NameSpelling::Text(text) = self.source.names.text_of(&model.names, name) {
                path.0.push_str(<&str>::from(text));
            }
            NameProvenance::Builtin(since)
        } else {
            return NameProvenance::Unresolved;
        };
        self.append_attributes(model, at, path);
        provenance
    }

    /// The row of the name or attribute expression `at`, when it is read: where it comes from, and its qualified name when it has
    /// one.
    fn qualified_name_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        labels: ProvenanceWords,
        path: &mut QualifiedPath,
        at: Position,
    ) -> QualifiedNameRowMatch {
        let lexical = &read.model.lexical;
        if !matches!(
            self.source.lexical.entry(&lexical.class, at),
            NodeClass::Name | NodeClass::Attribute
        ) || self.source.lexical.entry(&lexical.usage, at) != NameUse::Load
        {
            return QualifiedNameRowMatch::NotReadable;
        }
        let provenance = self.qualify(read.model, at, path);
        let (label, since) = match provenance {
            NameProvenance::Import => (labels.import, NOT_APPLICABLE),
            NameProvenance::Builtin(since) => (labels.builtin, since),
            NameProvenance::Local => (labels.local, NOT_APPLICABLE),
            NameProvenance::Unresolved => (labels.unresolved, NOT_APPLICABLE),
            NameProvenance::Ambiguous => (labels.ambiguous, NOT_APPLICABLE),
        };
        let has_path = matches!(
            provenance,
            NameProvenance::Import | NameProvenance::Builtin(_)
        );
        QualifiedNameRowMatch::Row(QualifiedNameRow {
            id: self.node(read, at),
            path: if has_path {
                self.source
                    .batch
                    .word(words, NameText::from(path.0.as_ref()))
            } else {
                self.source.origins.unknown_path()
            },
            provenance: label,
            since_major: Integer::from(since.major.0),
            since_minor: Integer::from(since.minor.0),
            file: read.file,
            span: self.span_at(read, at),
        })
    }
}

impl<R, N: NameBatchServicePort> Extend<Builtin> for ImplicitBuiltins<'_, R, N>
where
    R: Rows<ImplicitSymbolRow>,
{
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = Builtin>,
    {
        for builtin in iter {
            self.rows.write(ImplicitSymbolRow {
                name: self.names.fixed_word(self.words, self.held, builtin.name),
                kind: self.kind,
                scope: self.scope,
                since_major: Integer::from(builtin.since.major.0),
                since_minor: Integer::from(builtin.since.minor.0),
                file: self.file,
            });
        }
    }
}

impl<
    Out,
    I: Instruments,
    M: ModelViewServicePort,
    L: ModelLexicalServicePort,
    N: ModelNamesServicePort,
    G: NodeServicePort,
    C: Cells,
    R: ModelResolutionServicePort,
    W: NameBatchServicePort,
    U: UnresolvedNamesServicePort,
    Q: QualificationServicePort,
> LexicalProjectionServicePort<Out>
    for LexicalFactsService<
        &I,
        &LexicalFactsService<I, LexicalFactsInputs<M, L, N, G, C, R, W, U, Q>>,
        &mut PythonFile<'_>,
        &mut Out,
    >
{
    fn scope_rows(self)
    where
        Out: Rows<ScopeRow>,
    {
        let Self {
            source: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalWriter.scope_rows)
        )));
        let read = service.source.view.read(file, ModelPart::Lexical);
        for at in (0..u32::from(service.own_count(read))).map(Position::from) {
            if let ScopeRowMatch::Row(row) = service.scope_row(read, at) {
                rows.write(row);
            }
        }
        instruments.leave(mark, &[]);
    }
    fn defines_rows(self, words: &mut Dictionary)
    where
        Out: Rows<DefinesRow>,
    {
        let Self {
            source: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalWriter.defines_rows)
        )));
        let read = service.source.view.read(file, ModelPart::Lexical);
        let mut known = read.model.words.borrow_mut();
        for definition in &read.model.definitions.all {
            rows.write(service.defines_row(read, words, &mut known, definition));
        }
        instruments.leave(mark, &[]);
    }
    fn reference_rows(self, words: &mut Dictionary)
    where
        Out: Rows<ReferenceRow>,
    {
        let Self {
            source: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalWriter.reference_rows)
        )));
        let read = service.source.view.read(file, ModelPart::Lexical);
        let mut path = read.model.qualified_path.borrow_mut();
        for at in (0..u32::from(service.own_count(read))).map(Position::from) {
            if let ReferenceRowMatch::Row(row) = service.reference_row(read, words, &mut path, at) {
                rows.write(row);
            }
        }
        instruments.leave(mark, &[]);
    }
    fn resolves_rows(self, words: &mut Dictionary)
    where
        Out: Rows<ResolvesRow>,
    {
        let Self {
            source: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalWriter.resolves_rows)
        )));
        let read = service.source.view.read(file, ModelPart::Resolution);
        let mut known = read.model.words.borrow_mut();
        for at in (0..u32::from(service.own_count(read))).map(Position::from) {
            if let ResolvesRowMatch::Row(row) =
                service.resolves_row(read, words, &mut known, at, ResolutionSource::Built)
            {
                rows.write(row);
            }
        }
        instruments.leave(mark, &[]);
    }
    fn qualified_name_rows(self, words: &mut Dictionary)
    where
        Out: Rows<QualifiedNameRow>,
    {
        let Self {
            source: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalWriter.qualified_name_rows)
        )));
        let read = service.source.view.read(file, ModelPart::Resolution);
        if read.syntax == SyntaxCompleteness::Incomplete {
            rows.partial(
                ReportText::from(crate::domain::qualification::constants::INCOMPLETE),
                Missing::Any,
            );
        } else {
            let mut path = read.model.qualified_path.borrow_mut();
            let labels = {
                let held = &mut read.model.words.borrow_mut().fixed;
                let [import, builtin, local, unresolved, ambiguous] =
                    service.source.batch.fixed_words(
                        words,
                        held,
                        [
                            NameText::from(refinements::IMPORT),
                            NameText::from(BUILTIN),
                            NameText::from(LOCAL),
                            NameText::from(UNRESOLVED),
                            NameText::from(AMBIGUOUS),
                        ],
                    );
                ProvenanceWords {
                    import,
                    builtin,
                    local,
                    unresolved,
                    ambiguous,
                }
            };
            for at in positions(read) {
                if let QualifiedNameRowMatch::Row(row) =
                    service.qualified_name_row(read, words, labels, &mut path, at)
                {
                    rows.write(row);
                }
            }
        }
        instruments.leave(mark, &[]);
    }
    fn implicit_symbol_rows(self, words: &mut Dictionary)
    where
        Out: Rows<ImplicitSymbolRow>,
    {
        let Self {
            source: service,
            file,
            rows,
            instruments,
        } = self;
        let mark = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalWriter.implicit_symbol_rows)
        )));
        let read = service.source.view.read(file, ModelPart::Nothing);
        let scope = service.node(read, MODULE);
        let held = &mut read.model.words.borrow_mut().fixed;
        let builtin =
            service
                .source
                .batch
                .fixed_word(words, held, NameText::from(implicit::BUILTIN));
        service.source.builtins.builtin_rows(&mut ImplicitBuiltins {
            names: &service.source.batch,
            scope,
            file: read.file,
            kind: builtin,
            words,
            held,
            rows,
        });
        let module_global =
            service
                .source
                .batch
                .fixed_word(words, held, NameText::from(implicit::MODULE_GLOBAL));
        for (catalog, kind) in [
            (BUILTIN_ATTRIBUTES, builtin),
            (MODULE_GLOBALS, module_global),
        ] {
            for entry in catalog {
                rows.write(ImplicitSymbolRow {
                    name: service.source.batch.fixed_word(words, held, entry.name),
                    kind,
                    scope,
                    since_major: Integer::from(entry.major.0),
                    since_minor: Integer::from(entry.minor.0),
                    file: read.file,
                });
            }
        }
        rows.write(ImplicitSymbolRow {
            name: service.source.batch.fixed_word(
                words,
                held,
                NameText::from(implicit::WINDOWSERROR),
            ),
            kind: service.source.batch.fixed_word(
                words,
                held,
                NameText::from(implicit::PLATFORM_BUILTIN),
            ),
            scope,
            since_major: Integer::from(3_i64),
            since_minor: Integer::from(0_i64),
            file: read.file,
        });
        instruments.leave(mark, &[]);
    }
}

impl<'a, I: Instruments, S: LexicalFactsServicePort<Recorder = I>, V, O>
    From<(&'a S, &'a mut V, &'a mut O)>
    for LexicalFactsService<&'a I, &'a S, &'a mut V, &'a mut O>
{
    fn from((source, file, rows): (&'a S, &'a mut V, &'a mut O)) -> Self {
        Self {
            instruments: source.instruments(),
            source,
            file,
            rows,
        }
    }
}
