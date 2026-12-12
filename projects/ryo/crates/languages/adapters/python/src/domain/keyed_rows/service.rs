//! The `keyed_rows` service: free functions named by verb that write, of six relations the semantic model answers, the rows
//! that hold one key and no other row, with no IO and no ports. Each reads the part of the model its relation's whole filler
//! reads, or less, and looks the key up there: none walks the file's nodes, its reads or its shadows. A row is built by the
//! function that builds it for the whole relation, so the rows of every key together are the whole relation's rows.

use super::interface::KeyedRows;
use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::binding_facts::service::BindingFactsService;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::model_flow::interface::ModelFlow as _;
use crate::domain::model_flow::service::ModelFlowService;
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
fn key_text(words: &Dictionary, key: CellWord) -> Option<NameText<'_>> {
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
fn own_place(read: ModelRead<'_>, key: CellWord) -> Option<Position> {
    NodeService
        .keyed_place(read.file, read.tree, key)
        .filter(|at| *at < LexicalFactsService.own_count(read))
}

/// The `keyed_rows` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct KeyedRowsService;

impl KeyedRows for KeyedRowsService {
    fn scope_rows_of<V>(&self, file: &mut V, key: CellWord, rows: &mut impl Rows<ScopeRow>)
    where
        V: SemanticsAccess,
    {
        let read = ModelViewService.read(file, ModelPart::Lexical);
        if let Some(row) =
            own_place(read, key).and_then(|at| LexicalFactsService.scope_row(read, at))
        {
            rows.write(row);
        }
    }

    fn reference_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        key: CellWord,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        V: SemanticsAccess,
    {
        let read = ModelViewService.read(file, ModelPart::Lexical);
        let Some(at) = own_place(read, key) else {
            return;
        };
        let mut known = read.model.words.borrow_mut();
        let mut path = QualifiedPath(std::mem::take(&mut known.path.0));
        if let Some(row) = LexicalFactsService.reference_row(read, words, &mut path, at) {
            rows.write(row);
        }
        known.path = DottedText(path.0);
    }

    fn resolves_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        key: CellWord,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        V: SemanticsAccess,
    {
        let read = ModelViewService.read(file, ModelPart::Lexical);
        let Some(at) = own_place(read, key) else {
            return;
        };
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
        if let Some(row) = LexicalFactsService.resolves_row(read, words, &mut known, at, resolved) {
            rows.write(row);
        }
    }

    fn binding_read_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        key: CellWord,
        rows: &mut impl Rows<BindingReadRow>,
    ) where
        V: SemanticsAccess,
    {
        let Some(read) = BindingFactsService.flow_read(file, ModelPart::ReadsByName, rows) else {
            return;
        };
        let Some(name) =
            key_text(words, key).and_then(|text| ModelNamesService.find(&read.model.names, text))
        else {
            return;
        };
        let mut known = read.model.words.borrow_mut();
        for at in ModelFlowService.listed(&read.model.flow.reads_by_name, name) {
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

    fn binding_shadow_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        key: CellWord,
        rows: &mut impl Rows<BindingShadowRow>,
    ) where
        V: SemanticsAccess,
    {
        let Some(read) = BindingFactsService.flow_read(file, ModelPart::ShadowsByBinding, rows)
        else {
            return;
        };
        let Some(binding) = NodeService.keyed_place(read.file, read.tree, key) else {
            return;
        };
        let mut known = read.model.words.borrow_mut();
        for at in ModelFlowService.listed(&read.model.flow.shadows_by_binding, binding) {
            if let Some(each) = read.model.flow.shadows.get(usize::from(at)) {
                rows.write(BindingFactsService.shadow_row(read, words, &mut known, each));
            }
        }
    }

    fn lookup_scope_rows_of<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        key: CellWord,
        rows: &mut impl Rows<LookupScopeRow>,
    ) where
        V: SemanticsAccess,
    {
        let Some(read) = BindingFactsService.flow_read(file, ModelPart::ReadsByNode, rows) else {
            return;
        };
        let Some(reference) = NodeService.keyed_place(read.file, read.tree, key) else {
            return;
        };
        let mut known = read.model.words.borrow_mut();
        for at in ModelFlowService.listed(&read.model.flow.reads_by_node, reference) {
            if let Some(each) = read.model.flow.reads.get(usize::from(at)) {
                BindingFactsService.path_rows(read, words, &mut known, each, rows);
            }
        }
    }
}
