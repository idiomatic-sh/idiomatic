//! The `lexical_facts` service: free functions named by verb that write the rows of six relations from the model, with no IO and
//! no ports. Each writes every row of its relation; the per-file view is whatever implements `SemanticsAccess`.
//!
//! `resolves` and `qualified-name` keep their present meaning: one static answer per name that is read (the last definition
//! before it in source order, else the first in a function-like scope; `name_facts::service` states the rule). Whether they
//! become the reaching set with the selection in the rule pack is an open decision of the product's owner.

use super::interface::LexicalFacts;
use super::types::ImplicitBuiltins;
use super::types::{NameProvenance, ProvenanceWords};
use crate::domain::model_definitions::types::{DefinitionWord, NameDefinition};
use crate::domain::model_lexical::interface::ModelLexical as _;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::{BatchNames as _, ModelNames as _};
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_resolution::interface::ModelResolution as _;
use crate::domain::model_resolution::service::ModelResolutionService;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::name_facts::constants as refinements;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::qualification::interface::{Qualification as _, WriteQualification as _};
use crate::domain::qualification::service::QualificationService;
use crate::domain::qualification::types::Builtin;
use crate::domain::unresolved_names::interface::{UnresolvedNames as _, UnresolvedOrigins as _};
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_resolution::types::OriginProof;
use crate::domain::syntax::constants::DOT;

use crate::domain::model_lexical::types::{
    ImportOrigin, ImportRename, NameUse, NodeClass, ScopeForm,
};

use crate::domain::model_names::types::{FactWords, NameCode, NameTable};
use crate::domain::model_view::interface::SemanticsAccess;
use crate::domain::model_view::types::{ModelPart, ModelRead, SemanticModel};

use crate::domain::qualification::constants::{
    AMBIGUOUS, BUILTIN, BUILTIN_MODULE, LOCAL, NOT_APPLICABLE, UNRESOLVED,
};

use super::constants::{self as implicit, BUILTIN_ATTRIBUTES, MODULE_GLOBALS};
use ryo_language::{
    ByteSpan, Cells as _, CellsService, DefinesRow, Dictionary, ImplicitSymbolRow, NameText,
    NodeId, Position, QualifiedNameRow, ReferenceRow, ResolvesRow, Rows, ScopeRow, TreeRead as _,
};

/// The places of the nodes of the file's own tree, in id order.
fn own_positions<K>(read: ModelRead<'_, K>) -> impl Iterator<Item = Position> + use<K>
where
    K: ryo_language::Instruments,
{
    (0..u32::from(LexicalFactsService.own_count(read))).map(Position::from)
}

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

/// The row of one definition.
fn defines_row(
    read: ModelRead<'_, impl ryo_language::Instruments>,
    words: &mut Dictionary<impl ryo_language::Instruments>,
    known: &mut FactWords,
    definition: &NameDefinition,
) -> DefinesRow {
    DefinesRow {
        id: LexicalFactsService.node(read, definition.at),
        kind: definition.kind,
        refinement: ModelNamesService.fixed_word(
            words,
            &mut known.fixed,
            refinement(definition.word),
        ),
        name: ModelNamesService.name_word(
            &read.model.names,
            words,
            &mut known.names,
            definition.name,
        ),
        owner: LexicalFactsService.node(read, definition.owner),
        file: read.file,
        span: definition.named,
    }
}

/// The name expression the name or attribute expression `at` starts from: itself, or the innermost object of a chain of
/// attributes; none when the chain starts from another kind of expression.
fn base_of(model: &SemanticModel, at: Position) -> Option<Position> {
    let mut base = at;
    loop {
        let class = ModelLexicalService.entry(&model.lexical.class, base);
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
fn append_attributes(model: &SemanticModel, at: Position, path: &mut QualifiedPath) {
    if ModelLexicalService.entry(&model.lexical.class, at) != NodeClass::Attribute {
        return;
    }
    append_attributes(model, Position::from(u32::from(at).saturating_add(1)), path);
    path.0.push_str(DOT);
    if let Some(text) = ModelNamesService.text_of(
        &model.names,
        ModelLexicalService.name_of(&model.lexical, at),
    ) {
        path.0.push_str(<&str>::from(text));
    }
}

/// Writes into `path` the name an import brings, as its statement writes it.
fn import_path(names: &NameTable, origin: &ImportOrigin, path: &mut QualifiedPath) {
    if let Some(level) = origin.level {
        for _ in 0..level.0 {
            path.0.push_str(DOT);
        }
        if let Some(module) = ModelNamesService.text_of(names, origin.module) {
            path.0.push_str(<&str>::from(module));
            path.0.push_str(DOT);
        }
    }
    let written = if origin.level.is_some() || origin.rename == ImportRename::Renamed {
        origin.name
    } else {
        origin.head
    };
    if let Some(text) = ModelNamesService.text_of(names, written) {
        path.0.push_str(<&str>::from(text));
    }
}

/// The `lexical_facts` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LexicalFactsService;

impl LexicalFacts for LexicalFactsService {
    type Writer<I: ryo_language::Instruments> = super::types::LexicalWriter<I>;
    fn writer<I>(&self, instruments: I) -> Self::Writer<I>
    where
        I: ryo_language::Instruments,
    {
        super::types::LexicalWriter { instruments }
    }

    fn span_at(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        read.table
            .span_of(NodeService.table_id(read.tree.segments, at))
    }

    fn node(&self, read: ModelRead<'_, impl ryo_language::Instruments>, at: Position) -> NodeId {
        CellsService.node_id(read.file, NodeService.table_id(read.tree.segments, at))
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
        let _: ScopeForm =
            ModelLexicalService.scope_form(ModelLexicalService.entry(&lexical.class, at))?;
        let parent = if at == MODULE {
            MODULE
        } else {
            ModelLexicalService.scope_at(lexical, at)
        };
        Some(ScopeRow {
            parent: LexicalFactsService.node(read, parent),
            child: LexicalFactsService.node(read, at),
            file: read.file,
            span: LexicalFactsService.span_at(read, at),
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
        let class = ModelLexicalService.entry(&lexical.class, at);
        let usage = ModelLexicalService.entry(&lexical.usage, at);
        let used = (class == NodeClass::Name && usage != NameUse::Store)
            || (class == NodeClass::Attribute && usage == NameUse::Load);
        if !used {
            return None;
        }
        // A name the parser recovered without writing it (`x = $`) spans no byte: it names nothing.
        let span = LexicalFactsService.span_at(read, at);
        if class == NodeClass::Name && span.start == span.end {
            return None;
        }
        let parent = ModelLexicalService.parent_of(read.tree, at);
        let object_of_read = ModelLexicalService.entry(&lexical.class, parent)
            == NodeClass::Attribute
            && u32::from(parent).saturating_add(1) == u32::from(at)
            && ModelLexicalService.entry(&lexical.usage, parent) == NameUse::Load;
        if object_of_read {
            return None;
        }
        let base = base_of(read.model, at)?;
        path.0.clear();
        if let Some(text) = ModelNamesService.text_of(
            &read.model.names,
            ModelLexicalService.name_of(lexical, base),
        ) {
            path.0.push_str(<&str>::from(text));
        }
        append_attributes(read.model, at, path);
        Some(ReferenceRow {
            occurrence: LexicalFactsService.node(read, at),
            owner: LexicalFactsService.node(read, ModelLexicalService.scope_at(lexical, at)),
            target: ModelNamesService.word(words, NameText::from(path.0.as_ref())),
            file: read.file,
            span: LexicalFactsService.span_at(read, at),
        })
    }

    fn resolves_row(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        at: Position,
        resolved: impl FnOnce(NameCode) -> Option<Position>,
    ) -> Option<ResolvesRow> {
        let lexical = &read.model.lexical;
        if ModelLexicalService.entry(&lexical.class, at) != NodeClass::Name
            || ModelLexicalService.entry(&lexical.usage, at) != NameUse::Load
        {
            return None;
        }
        let definition = resolved(ModelLexicalService.name_of(lexical, at))?;
        Some(ResolvesRow {
            occurrence: LexicalFactsService.node(read, at),
            owner: LexicalFactsService.node(read, ModelLexicalService.scope_at(lexical, at)),
            name: ModelNamesService.name_word(
                &read.model.names,
                words,
                &mut known.names,
                ModelLexicalService.name_of(lexical, at),
            ),
            definition: LexicalFactsService.node(read, definition),
            file: read.file,
            span: LexicalFactsService.span_at(read, at),
        })
    }

    fn qualify(
        &self,
        model: &SemanticModel,
        at: Position,
        path: &mut QualifiedPath,
    ) -> NameProvenance {
        let Some(base) = base_of(model, at) else {
            return NameProvenance::Unresolved;
        };
        let name = ModelLexicalService.name_of(&model.lexical, base);
        let binding = ModelResolutionService.resolved_at(&model.resolution, base);
        if ModelResolutionService.proof_of(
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
            import_path(&model.names, origin, path);
            NameProvenance::Import
        } else if let Some(since) = ModelNamesService.builtin_of(&model.names, name) {
            path.0.push_str(BUILTIN_MODULE);
            path.0.push_str(DOT);
            if let Some(text) = ModelNamesService.text_of(&model.names, name) {
                path.0.push_str(<&str>::from(text));
            }
            NameProvenance::Builtin(since)
        } else {
            return NameProvenance::Unresolved;
        };
        append_attributes(model, at, path);
        provenance
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteLexicalFacts
    for super::types::LexicalWriter<I>
{
    fn scope_rows<V>(&self, file: &mut V, rows: &mut impl Rows<ScopeRow>)
    where
        V: SemanticsAccess,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.scope_rows)
            )));
        let read = file.semantics(ModelPart::Lexical);
        for at in own_positions(read) {
            if let Some(row) = LexicalFactsService.scope_row(read, at) {
                rows.write(row);
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn defines_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<DefinesRow>,
    ) where
        V: SemanticsAccess,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.defines_rows)
            )));
        let read = file.semantics(ModelPart::Lexical);
        let mut known = read.model.words.borrow_mut();
        for definition in &read.model.definitions.all {
            rows.write(defines_row(read, words, &mut known, definition));
        }
        self.instruments.leave(mark, &[]);
    }
    fn reference_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        V: SemanticsAccess,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.reference_rows)
            )));
        let read = file.semantics(ModelPart::Lexical);
        let mut path = read.model.qualified_path.borrow_mut();
        for at in own_positions(read) {
            if let Some(row) = LexicalFactsService.reference_row(read, words, &mut path, at) {
                rows.write(row);
            }
        }
        self.instruments.leave(mark, &[]);
    }
    fn resolves_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        V: SemanticsAccess,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.resolves_rows)
            )));
        let read = file.semantics(ModelPart::Resolution);
        let mut known = read.model.words.borrow_mut();
        for at in own_positions(read) {
            let resolved = |_name| ModelResolutionService.resolved_at(&read.model.resolution, at);
            if let Some(row) =
                LexicalFactsService.resolves_row(read, words, &mut known, at, resolved)
            {
                rows.write(row);
            }
        }
        self.instruments.leave(mark, &[]);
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
            ModelLexicalService.entry(&lexical.class, at),
            NodeClass::Name | NodeClass::Attribute
        ) || ModelLexicalService.entry(&lexical.usage, at) != NameUse::Load
        {
            return None;
        }
        let provenance = LexicalFactsService.qualify(read.model, at, path);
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
            id: LexicalFactsService.node(read, at),
            path: if has_path {
                ModelNamesService.word(words, NameText::from(path.0.as_ref()))
            } else {
                UnresolvedNamesService
                    .origins(&self.instruments)
                    .unknown_path()
            },
            provenance: label,
            since_major: since.major,
            since_minor: since.minor,
            file: read.file,
            span: LexicalFactsService.span_at(read, at),
        })
    }

    fn qualified_name_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<QualifiedNameRow>,
    ) where
        V: SemanticsAccess,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.qualified_name_rows)
            )));
        let read = file.semantics(ModelPart::Resolution);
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
                    ModelNamesService.batch(&self.instruments).fixed_words(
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
    fn implicit_symbol_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<ImplicitSymbolRow>,
    ) where
        V: SemanticsAccess,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LexicalWriter.implicit_symbol_rows)
            )));
        let read = file.semantics(ModelPart::Nothing);
        let scope = LexicalFactsService.node(read, MODULE);
        let held = &mut read.model.words.borrow_mut().fixed;
        let builtin = ModelNamesService.fixed_word(words, held, NameText::from(implicit::BUILTIN));
        QualificationService
            .writer(&self.instruments)
            .builtin_rows(&mut ImplicitBuiltins {
                scope,
                file: read.file,
                kind: builtin,
                words,
                held,
                rows,
            });
        let module_global =
            ModelNamesService.fixed_word(words, held, NameText::from(implicit::MODULE_GLOBAL));
        for (catalog, kind) in [
            (BUILTIN_ATTRIBUTES, builtin),
            (MODULE_GLOBALS, module_global),
        ] {
            for entry in catalog {
                rows.write(ImplicitSymbolRow {
                    name: ModelNamesService.fixed_word(words, held, entry.name),
                    kind,
                    scope,
                    since_major: entry.major,
                    since_minor: entry.minor,
                    file: read.file,
                });
            }
        }
        rows.write(ImplicitSymbolRow {
            name: ModelNamesService.fixed_word(words, held, NameText::from(implicit::WINDOWSERROR)),
            kind: ModelNamesService.fixed_word(
                words,
                held,
                NameText::from(implicit::PLATFORM_BUILTIN),
            ),
            scope,
            since_major: ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
            since_minor: ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
            file: read.file,
        });
        self.instruments.leave(mark, &[]);
    }
}

impl<R, I: ryo_language::Instruments> crate::domain::qualification::interface::BuiltinRows
    for ImplicitBuiltins<'_, R, I>
where
    R: Rows<ImplicitSymbolRow>,
{
    fn write(&mut self, builtin: Builtin) {
        self.rows.write(ImplicitSymbolRow {
            name: ModelNamesService.fixed_word(self.words, self.held, builtin.name),
            kind: self.kind,
            scope: self.scope,
            since_major: builtin.since.major,
            since_minor: builtin.since.minor,
            file: self.file,
        });
    }
}
