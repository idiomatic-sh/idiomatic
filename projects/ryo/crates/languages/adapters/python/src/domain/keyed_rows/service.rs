//! The `keyed_rows` service: writes, of six relations the semantic model answers, the rows
//! that hold one key and no other row. Each reads the part of the model its relation's whole filler
//! reads, or less, and looks the key up there: none walks the file's nodes, its reads or its shadows. A row is built by the
//! function that builds it for the whole relation, so the rows of every key together are the whole relation's rows.

use super::interface::KeyedRowsServicePort;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_flow::interface::FlowIndex as _;
use crate::domain::model_names::interface::FindName;
use crate::domain::model_view::interface::ModelView;
use crate::domain::node::interface::NodeServicePort;
use std::sync::Arc;

use crate::domain::model_view::types::QualifiedPath;

use crate::domain::model_names::types::DottedText;

use crate::domain::model_view::interface::SemanticsAccess;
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

/// Worker-bound keyed rows.
pub(super) struct KeyedRowsService<I, G, P, B, T, F, M> {
    /// Translate parser positions to file positions.
    nodes: G,
    /// Project lexical rows and source positions.
    facts: Arc<P>,
    /// Project binding reads and shadows.
    bindings: Arc<B>,
    /// Traverse the namespaces visible to each read.
    lookup: Arc<T>,
    /// Look up file names and their vocabulary.
    names: F,
    /// Request the model parts needed for this operation.
    view: M,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    I: ryo_language::Instruments,
    G: NodeServicePort,
    P: LexicalFactsServicePort,
    B: BindingFactsServicePort,
    T: LookupPathServicePort,
    F: FindName,
    M: ModelView,
> KeyedRowsService<I, G, P, B, T, F, M>
{
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(
        nodes: G,
        facts: Arc<P>,
        bindings: Arc<B>,
        lookup: Arc<T>,
        names: F,
        view: M,
        instruments: I,
    ) -> Self {
        Self {
            nodes,
            facts,
            bindings,
            lookup,
            names,
            view,
            instruments,
        }
    }

    /// The node of the file's own tree a key cell names, by its place; none for a cell that names no node of it. The relations
    /// that state the file's own names have no row on a node of an embedded expression.
    fn own_place(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        key: CellWord,
    ) -> Option<Position> {
        self.nodes
            .keyed_place(read.file, read.tree, key)
            .filter(|at| *at < self.facts.own_count(read))
    }
}

impl<
    I: ryo_language::Instruments,
    G: NodeServicePort,
    P: LexicalFactsServicePort,
    B: BindingFactsServicePort,
    T: LookupPathServicePort,
    F: FindName,
    M: ModelView,
> KeyedRowsServicePort for KeyedRowsService<I, G, P, B, T, F, M>
{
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
        let read = self.view.read(file, ModelPart::Lexical);
        if let Some(row) = self
            .own_place(read, key)
            .and_then(|at| self.facts.scope_row(read, at))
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
        let read = self.view.read(file, ModelPart::Lexical);
        if let Some(at) = self.own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            let mut path = QualifiedPath(std::mem::take(&mut known.path.0));
            if let Some(row) = self.facts.reference_row(read, words, &mut path, at) {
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
        let read = self.view.read(file, ModelPart::Lexical);
        if let Some(at) = self.own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            if let Some(row) = self.facts.resolves_row(
                read,
                words,
                &mut known,
                at,
                crate::domain::lexical_facts::types::ResolutionSource::Single,
            ) {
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
        if let Some(read) = self.bindings.flow_read(file, ModelPart::ReadsByName, rows)
            && let Some(name) =
                key_text(words, key).and_then(|text| self.names.find(&read.model.names, text))
        {
            let mut known = read.model.words.borrow_mut();
            for at in read.model.flow.reads_of(name) {
                let Some(each) = read.model.flow.reads.get(usize::from(at)) else {
                    continue;
                };
                let row = self.bindings.read_row(read, words, &mut known, each);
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
        if let Some(read) = self
            .bindings
            .flow_read(file, ModelPart::ShadowsByBinding, rows)
            && let Some(binding) = self.nodes.keyed_place(read.file, read.tree, key)
        {
            let mut known = read.model.words.borrow_mut();
            for at in read.model.flow.shadows_of(binding) {
                if let Some(each) = read.model.flow.shadows.get(usize::from(at)) {
                    rows.write(self.bindings.shadow_row(read, words, &mut known, each));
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
        if let Some(read) = self.bindings.flow_read(file, ModelPart::ReadsByNode, rows)
            && let Some(reference) = self.nodes.keyed_place(read.file, read.tree, key)
        {
            let mut known = read.model.words.borrow_mut();
            for at in read.model.flow.references_of(reference) {
                if let Some(each) = read.model.flow.reads.get(usize::from(at)) {
                    self.lookup.path_rows(read, words, &mut known, each, rows);
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
}
