//! The `keyed_rows` service: writes, of six relations the semantic model answers, the rows
//! that hold one key and no other row. Each reads the part of the model its relation's whole filler
//! reads, or less, and looks the key up there: none walks the file's nodes, its reads or its shadows. A row is built by the
//! function that builds it for the whole relation, so the rows of every key together are the whole relation's rows.

use super::interface::KeyedRows;
use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::lookup_path::interface::LookupPath as _;
use crate::domain::lookup_path::service::LookupPathService;
use crate::domain::model_flow::types::KeyPlace;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_resolution::interface::ModelResolution as _;
use crate::domain::model_resolution::service::ModelResolutionService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::model_view::types::QualifiedPath;

use crate::domain::model_names::types::DottedText;

use crate::domain::model_view::interface::{ModelView as _, SemanticsAccess};
use crate::domain::model_view::service::ModelViewService;
use crate::domain::model_view::types::{ModelPart, ModelRead};

use ryo_language::{
    BindingReadRow, BindingShadowRow, CellWord, Dictionary, Lookup as _, LookupScopeRow, NameText,
    Position, ReferenceRow, ResolvesRow, Rows, ScopeRow, TextId,
};

/// Borrows the UTF-8 text stored at `key` in `words`, when it names a readable word.
fn key_text(
    words: &Dictionary<impl ryo_language::Instruments>,
    key: CellWord,
) -> Option<NameText<'_>> {
    let Ok(id) = u32::try_from(u64::from(key)) else {
        return None;
    };
    let bytes = words.text(TextId::from(id));
    match std::str::from_utf8(<&[u8]>::from(bytes)) {
        Ok(spelling) => Some(NameText::from(spelling)),
        Err(_invalid_utf8) => None,
    }
}

/// The node of the file's own tree a key cell names, by its place; none for a cell that names no node of it. The relations
/// that state the file's own names have no row on a node of an embedded expression.
fn own_place(
    read: ModelRead<'_, impl ryo_language::Instruments>,
    key: CellWord,
) -> Option<Position> {
    NodeService
        .keyed_place(read.file, read.tree, key)
        .filter(|at| *at < LexicalFactsService.own_count(read))
}

/// The `keyed_rows` concept's implementation.
#[derive(Clone, Debug)]
pub(crate) struct KeyedRowsService<I> {
    /// Worker kit selected by the provider.
    instruments: I,
}

impl<I> KeyedRowsService<I> {
    /// Bind all keyed operations once at composition.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> KeyedRows for KeyedRowsService<I> {
    fn scope_rows_of<V>(&self, file: &mut V, key: CellWord, rows: &mut impl Rows<ScopeRow>)
    where
        V: SemanticsAccess,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.scope_rows_of)
            )));
        let read = ModelViewService.read(file, ModelPart::Lexical);
        if let Some(row) =
            own_place(read, key).and_then(|at| LexicalFactsService.scope_row(read, at))
        {
            rows.write(row);
        }
        self.instruments.leave(start, &[]);
    }

    fn reference_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        V: SemanticsAccess,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.reference_rows_of)
            )));
        let read = ModelViewService.read(file, ModelPart::Lexical);
        if let Some(at) = own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            let mut path = QualifiedPath(std::mem::take(&mut known.path.0));
            if let Some(row) = LexicalFactsService.reference_row(read, words, &mut path, at) {
                rows.write(row);
            }
            known.path = DottedText(path.0);
        }
        self.instruments.leave(start, &[]);
    }

    fn resolves_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        V: SemanticsAccess,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.resolves_rows_of)
            )));
        let read = ModelViewService.read(file, ModelPart::Lexical);
        if let Some(at) = own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            let resolved = |name| {
                ModelResolutionService.resolve(
                    &read.model.definitions,
                    &read.model.lexical,
                    read.tree,
                    at,
                    name,
                )
            };
            if let Some(row) =
                LexicalFactsService.resolves_row(read, words, &mut known, at, resolved)
            {
                rows.write(row);
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn binding_read_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<BindingReadRow>,
    ) where
        V: SemanticsAccess,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.binding_read_rows_of)
            )));
        if let Some(read) = BindingFactsService.flow_read(file, ModelPart::ReadsByName, rows)
            && let Some(name) = key_text(words, key)
                .and_then(|text| ModelNamesService.find(&read.model.names, text))
        {
            let mut known = read.model.words.borrow_mut();
            for at in listed(&read.model.flow.reads_by_name, name) {
                let Some(each) = read.model.flow.reads.get(usize::from(at)) else {
                    continue;
                };
                let row = BindingFactsService.read_row(read, words, &mut known, each);
                // A word that is no text of these words reads as the empty text: only a row that holds the key is the key's.
                if u64::from(u32::from(row.name)) == u64::from(key) {
                    rows.write(row);
                }
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn binding_shadow_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<BindingShadowRow>,
    ) where
        V: SemanticsAccess,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.binding_shadow_rows_of)
            )));
        if let Some(read) = BindingFactsService.flow_read(file, ModelPart::ShadowsByBinding, rows)
            && let Some(binding) = NodeService.keyed_place(read.file, read.tree, key)
        {
            let mut known = read.model.words.borrow_mut();
            for at in listed(&read.model.flow.shadows_by_binding, binding) {
                if let Some(each) = read.model.flow.shadows.get(usize::from(at)) {
                    rows.write(BindingFactsService.shadow_row(read, words, &mut known, each));
                }
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn lookup_scope_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<LookupScopeRow>,
    ) where
        V: SemanticsAccess,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.lookup_scope_rows_of)
            )));
        if let Some(read) = BindingFactsService.flow_read(file, ModelPart::ReadsByNode, rows)
            && let Some(reference) = NodeService.keyed_place(read.file, read.tree, key)
        {
            let mut known = read.model.words.borrow_mut();
            for at in listed(&read.model.flow.reads_by_node, reference) {
                if let Some(each) = read.model.flow.reads.get(usize::from(at)) {
                    LookupPathService.path_rows(read, words, &mut known, each, rows);
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
}

/// Places of a particular key in one of the sorted flow indexes.
fn listed<K>(list: &[KeyPlace<K>], key: K) -> impl Iterator<Item = ryo_language::Count>
where
    K: Copy + Ord,
{
    let from = list.partition_point(|each| each.key < key);
    list.get(from..)
        .unwrap_or_default()
        .iter()
        .take_while(move |each| each.key == key)
        .map(|each| each.at)
}
