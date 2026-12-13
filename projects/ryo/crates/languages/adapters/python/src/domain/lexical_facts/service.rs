//! Lexical relation rows for the linked Python worker.
//!
//! `resolves` and `qualified-name` keep their present meaning: one static answer per name that is read (the last definition
//! before it in source order, else the first in a function-like scope; `name_facts::service` states the rule). Whether they
//! become the reaching set with the selection in the rule pack is an open decision of the product's owner.
//! Replay captures identify these operations by their original `LexicalWriter.*` point names.

use super::interface::{LexicalFacts, QualifyName};
use super::types::LexicalPorts;
use super::types::{NameProvenance, ProvenanceWords};
use crate::domain::model_definitions::types::{DefinitionWord, NameDefinition};
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::{BatchNames, ModelNames};
use crate::domain::model_resolution::interface::ModelResolution;
use crate::domain::model_view::interface::ModelView;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::name_facts::constants as refinements;
use crate::domain::node::interface::NodeIdentity;
use crate::domain::qualification::interface::Qualification;
use crate::domain::unresolved_names::interface::UnresolvedOrigins;

use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_resolution::types::OriginProof;
use crate::domain::syntax::constants::DOT;

use crate::domain::model_lexical::types::{
    ImportOrigin, ImportRename, NameUse, NodeClass, ScopeForm,
};

use crate::domain::model_names::types::{FactWords, NameCode, NameTable};
use crate::domain::model_view::types::{ModelInput, ModelPart, ModelRead, SemanticModel};

use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_MODULE, LOCAL, NOT_APPLICABLE, UNRESOLVED,
};

use super::constants::{self as implicit, BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use ryo_language::{
    ByteSpan, Cells, DefinesRow, Dictionary, ImplicitSymbolRow, NameText, NodeId, Position,
    QualifiedNameRow, ReferenceRow, ResolvesRow, Rows, ScopeRow, TreeRead as _,
};

/// The positions of the file's nodes, in id order.
fn positions<K>(read: ModelRead<'_, K>) -> impl Iterator<Item = Position> + use<K>
where
    K: ryo_language::Instruments,
{
    (0..u32::try_from(read.model.lexical.class.len()).unwrap_or(u32::MAX)).map(Position::from)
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

/// `LexicalFacts` operations selected for the linked worker.
#[derive(Clone, Debug)]
pub(crate) struct LexicalFactsService<L, N, R, T, C, B, Q, U, M, I> {
    /// Lexical model operations.
    lexical: L,
    /// Name dictionary operations.
    names: N,
    /// Static resolution of names.
    resolution: R,
    /// Syntax positions.
    nodes: T,
    /// Node encoding.
    cells: C,
    /// Model reader, provenance labels and builtin catalog.
    ports: LexicalPorts<B, Q, U, M>,
    /// Measuring kit supplied by the provider.
    instruments: I,
}

impl<L, N, R, T, C, B, Q, U, M: ModelView, I> ModelView
    for LexicalFactsService<L, N, R, T, C, B, Q, U, M, I>
{
    fn read<'v, K: ryo_language::Instruments>(
        &self,
        input: ModelInput<'v, K>,
        part: ModelPart,
    ) -> ModelRead<'v, K> {
        self.ports.view.read(input, part)
    }
}

impl<
    L: ModelLexical,
    N: ModelNames,
    R: ModelResolution,
    T: NodeIdentity,
    C: Cells,
    B: BatchNames,
    Q: Qualification<Names = N>,
    U: UnresolvedOrigins,
    M: ModelView,
    I: ryo_language::Instruments,
> LexicalFactsService<L, N, R, T, C, B, Q, U, M, I>
{
    /// Bind the worker's readers and recording kit at link time.
    #[must_use = "returns the worker selected for this provider"]
    pub(crate) const fn new(
        lexical: L,
        names: N,
        resolution: R,
        nodes: T,
        cells: C,
        ports: LexicalPorts<B, Q, U, M>,
        instruments: I,
    ) -> Self {
        Self {
            lexical,
            names,
            resolution,
            nodes,
            cells,
            ports,
            instruments,
        }
    }

    /// Look up a definition only for a read of a name, using its direct or cached resolution.
    fn resolved_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        at: Position,
        resolved: impl FnOnce(NameCode) -> Option<Position>,
    ) -> Option<ResolvesRow> {
        let lexical = &read.model.lexical;
        if self.lexical.entry(&lexical.class, at) != NodeClass::Name
            || self.lexical.entry(&lexical.usage, at) != NameUse::Load
        {
            return None;
        }
        let definition = resolved(self.lexical.name_of(lexical, at))?;
        Some(ResolvesRow {
            occurrence: self.node(read, at),
            owner: self.node(read, self.lexical.scope_at(lexical, at)),
            name: self.names.name_word(
                &read.model.names,
                words,
                &mut known.names,
                self.lexical.name_of(lexical, at),
            ),
            definition: self.node(read, definition),
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    /// The row of the name or attribute expression `at`, when it is read: where it comes from, and its qualified name when it has
    /// one.
    fn qualified_name_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        labels: ProvenanceWords,
        path: &mut QualifiedPath,
        at: Position,
    ) -> Option<QualifiedNameRow> {
        let lexical = &read.model.lexical;
        if !matches!(
            self.lexical.entry(&lexical.class, at),
            NodeClass::Name | NodeClass::Attribute
        ) || self.lexical.entry(&lexical.usage, at) != NameUse::Load
        {
            return None;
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
        Some(QualifiedNameRow {
            id: self.node(read, at),
            path: if has_path {
                self.names.word(words, NameText::from(path.0.as_ref()))
            } else {
                self.ports.origins.unknown_path()
            },
            provenance: label,
            since_major: since.major,
            since_minor: since.minor,
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    /// The row of one definition.
    fn defines_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        definition: &NameDefinition,
    ) -> DefinesRow {
        DefinesRow {
            id: self.node(read, definition.at),
            kind: definition.kind,
            refinement: self
                .names
                .fixed_word(words, &mut known.fixed, refinement(definition.word)),
            name: self
                .names
                .name_word(&read.model.names, words, &mut known.names, definition.name),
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
            let class = self.lexical.entry(&model.lexical.class, base);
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
        if self.lexical.entry(&model.lexical.class, at) != NodeClass::Attribute {
            return;
        }
        self.append_attributes(model, Position::from(u32::from(at).saturating_add(1)), path);
        path.0.push_str(DOT);
        if let Some(text) = self
            .names
            .text_of(&model.names, self.lexical.name_of(&model.lexical, at))
        {
            path.0.push_str(<&str>::from(text));
        }
    }

    /// Writes into `path` the name an import brings, as its statement writes it.
    fn import_path(&self, names: &NameTable, origin: &ImportOrigin, path: &mut QualifiedPath) {
        if let Some(level) = origin.level {
            for _ in 0..level.0 {
                path.0.push_str(DOT);
            }
            if let Some(module) = self.names.text_of(names, origin.module) {
                path.0.push_str(<&str>::from(module));
                path.0.push_str(DOT);
            }
        }
        let written = if origin.level.is_some() || origin.rename == ImportRename::Renamed {
            origin.name
        } else {
            origin.head
        };
        if let Some(text) = self.names.text_of(names, written) {
            path.0.push_str(<&str>::from(text));
        }
    }
}
impl<
    L: ModelLexical,
    N: ModelNames,
    R: ModelResolution,
    T: NodeIdentity,
    C: Cells,
    B: BatchNames,
    Q: Qualification<Names = N>,
    U: UnresolvedOrigins,
    M: ModelView,
    I: ryo_language::Instruments,
> LexicalFacts for LexicalFactsService<L, N, R, T, C, B, Q, U, M, I>
{
    fn span_at(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        read.table
            .span_of(self.nodes.table_id(read.tree.segments, at))
    }

    fn node(&self, read: ModelRead<'_, impl ryo_language::Instruments>, at: Position) -> NodeId {
        self.cells
            .node_id(read.file, self.nodes.table_id(read.tree.segments, at))
    }

    fn own_count(&self, read: ModelRead<'_, impl ryo_language::Instruments>) -> Position {
        let all = u32::try_from(read.model.lexical.class.len()).unwrap_or(u32::MAX);
        Position::from(
            read.tree
                .segments
                .first()
                .map_or(all, |segment| u32::from(segment.first).min(all)),
        )
    }

    fn scope_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ScopeRow> {
        let lexical = &read.model.lexical;
        let _: ScopeForm = self
            .lexical
            .scope_form(self.lexical.entry(&lexical.class, at))?;
        let parent = if at == MODULE {
            MODULE
        } else {
            self.lexical.scope_at(lexical, at)
        };
        Some(ScopeRow {
            parent: self.node(read, parent),
            child: self.node(read, at),
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    fn reference_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        path: &mut QualifiedPath,
        at: Position,
    ) -> Option<ReferenceRow> {
        let lexical = &read.model.lexical;
        let class = self.lexical.entry(&lexical.class, at);
        let usage = self.lexical.entry(&lexical.usage, at);
        let used = (class == NodeClass::Name && usage != NameUse::Store)
            || (class == NodeClass::Attribute && usage == NameUse::Load);
        if !used {
            return None;
        }
        // A name the parser recovered without writing it (`x = $`) spans no byte: it names nothing.
        let span = self.span_at(read, at);
        if class == NodeClass::Name && span.start == span.end {
            return None;
        }
        let parent = self.lexical.parent_of(read.tree, at);
        let object_of_read = self.lexical.entry(&lexical.class, parent) == NodeClass::Attribute
            && u32::from(parent).saturating_add(1) == u32::from(at)
            && self.lexical.entry(&lexical.usage, parent) == NameUse::Load;
        if object_of_read {
            return None;
        }
        let base = self.base_of(read.model, at)?;
        path.0.clear();
        if let Some(text) = self
            .names
            .text_of(&read.model.names, self.lexical.name_of(lexical, base))
        {
            path.0.push_str(<&str>::from(text));
        }
        self.append_attributes(read.model, at, path);
        Some(ReferenceRow {
            occurrence: self.node(read, at),
            owner: self.node(read, self.lexical.scope_at(lexical, at)),
            target: self.names.word(words, NameText::from(path.0.as_ref())),
            file: read.file,
            span: self.span_at(read, at),
        })
    }

    fn resolves_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        at: Position,
    ) -> Option<ResolvesRow> {
        self.resolved_row(read, words, known, at, |name| {
            self.resolution.resolve(
                &read.model.definitions,
                &read.model.lexical,
                read.tree,
                at,
                name,
            )
        })
    }
}

impl<
    L: ModelLexical,
    N: ModelNames,
    R: ModelResolution,
    T: NodeIdentity,
    C: Cells,
    B: BatchNames,
    Q: Qualification<Names = N>,
    U: UnresolvedOrigins,
    M: ModelView,
    I: ryo_language::Instruments,
> QualifyName for LexicalFactsService<L, N, R, T, C, B, Q, U, M, I>
{
    fn qualify(
        &self,
        model: &SemanticModel,
        at: Position,
        path: &mut QualifiedPath,
    ) -> NameProvenance {
        let Some(base) = self.base_of(model, at) else {
            return NameProvenance::Unresolved;
        };
        let name = self.lexical.name_of(&model.lexical, base);
        let binding = self.resolution.resolved_at(&model.resolution, base);
        if self.resolution.proof_of(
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
        let provenance = if let Some(found) = binding {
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
        } else if let Some(since) = self.names.builtin_of(&model.names, name) {
            path.0.push_str(BUILTIN_MODULE);
            path.0.push_str(DOT);
            if let Some(text) = self.names.text_of(&model.names, name) {
                path.0.push_str(<&str>::from(text));
            }
            NameProvenance::Builtin(since)
        } else {
            return NameProvenance::Unresolved;
        };
        self.append_attributes(model, at, path);
        provenance
    }
}

impl<
    L: ModelLexical,
    N: ModelNames,
    R: ModelResolution,
    T: NodeIdentity,
    C: Cells,
    B: BatchNames,
    Q: Qualification<Names = N>,
    U: UnresolvedOrigins,
    M: ModelView,
    I: ryo_language::Instruments,
> super::interface::WriteLexicalFacts for LexicalFactsService<L, N, R, T, C, B, Q, U, M, I>
{
    fn scope_rows<K>(&self, input: ModelInput<'_, K>, rows: &mut impl Rows<ScopeRow>)
    where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.scope_rows)
            )));
        let read = self.read(input, ModelPart::Lexical);
        for at in (0..u32::from(self.own_count(read))).map(Position::from) {
            if let Some(row) = self.scope_row(read, at) {
                rows.write(row);
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn defines_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DefinesRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.defines_rows)
            )));
        let read = self.read(input, ModelPart::Lexical);
        let mut known = read.model.words.borrow_mut();
        for definition in &read.model.definitions.all {
            rows.write(self.defines_row(read, words, &mut known, definition));
        }
        self.instruments.leave(mark, &[]);
    }
    fn reference_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.reference_rows)
            )));
        let read = self.read(input, ModelPart::Lexical);
        let mut path = read.model.qualified_path.borrow_mut();
        for at in (0..u32::from(self.own_count(read))).map(Position::from) {
            if let Some(row) = self.reference_row(read, words, &mut path, at) {
                rows.write(row);
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn resolves_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.resolves_rows)
            )));
        let read = self.read(input, ModelPart::Resolution);
        let mut known = read.model.words.borrow_mut();
        for at in (0..u32::from(self.own_count(read))).map(Position::from) {
            let resolution = &self.resolution;
            let resolved = |_name| resolution.resolved_at(&read.model.resolution, at);
            if let Some(row) = self.resolved_row(read, words, &mut known, at, resolved) {
                rows.write(row);
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn qualified_name_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<QualifiedNameRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.qualified_name_rows)
            )));
        let read = self.read(input, ModelPart::Resolution);
        if read.syntax == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(
                ryo_language::ReportText::from(crate::domain::qualification::constants::INCOMPLETE),
                ryo_language::Missing::Any,
            );
        } else {
            let mut path = read.model.qualified_path.borrow_mut();
            let labels = {
                let held = &mut read.model.words.borrow_mut().fixed;
                let [import, builtin, local, unresolved, ambiguous] =
                    self.ports.labels.fixed_words(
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
                if let Some(row) = self.qualified_name_row(read, words, labels, &mut path, at) {
                    rows.write(row);
                }
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn implicit_symbol_rows<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ImplicitSymbolRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.implicit_symbol_rows)
            )));
        let read = self.read(input, ModelPart::Nothing);
        let scope = self.node(read, MODULE);
        let held = &mut read.model.words.borrow_mut().fixed;
        let builtin = self
            .names
            .fixed_word(words, held, NameText::from(implicit::BUILTIN));
        self.ports
            .builtins
            .builtin_rows(words, held, |name, since| {
                rows.write(ImplicitSymbolRow {
                    name,
                    kind: builtin,
                    scope,
                    since_major: since.major,
                    since_minor: since.minor,
                    file: read.file,
                });
            });
        let module_global =
            self.names
                .fixed_word(words, held, NameText::from(implicit::MODULE_GLOBAL));
        for (catalog, kind) in [
            (BUILTIN_ATTRIBUTES, builtin),
            (MODULE_GLOBALS, module_global),
        ] {
            for entry in catalog {
                rows.write(ImplicitSymbolRow {
                    name: self.names.fixed_word(words, held, entry.name),
                    kind,
                    scope,
                    since_major: entry.major,
                    since_minor: entry.minor,
                    file: read.file,
                });
            }
        }
        rows.write(ImplicitSymbolRow {
            name: self
                .names
                .fixed_word(words, held, NameText::from(implicit::WINDOWSERROR)),
            kind: self
                .names
                .fixed_word(words, held, NameText::from(implicit::PLATFORM_BUILTIN)),
            scope,
            since_major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            since_minor: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
            file: read.file,
        });
        self.instruments.leave(mark, &[]);
    }
}
