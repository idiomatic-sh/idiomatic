//! The `keyed_rows` service: writes, of six relations the semantic model answers, the rows
//! that hold one key and no other row. Each reads the part of the model its relation's whole filler
//! reads, or less, and looks the key up there: none walks the file's nodes, its reads or its shadows. A row is built by the
//! function that builds it for the whole relation, so the rows of every key together are the whole relation's rows.
use super::interface::KeyedProjectionServicePort;
use super::interface::KeyedRowsServicePort;
use super::types::KeyedRowsInputs;

use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lexical_facts::types::{
    ReferenceRowMatch, ResolutionSource, ResolvesRowMatch, ScopeRowMatch,
};
use crate::domain::lookup_path::interface::{
    LookupPathServicePort, ScopeProjectionServicePort as _,
};
use crate::domain::model_flow::interface::FlowIndexServicePort as _;
use crate::domain::model_names::interface::FindNameServicePort;
use crate::domain::model_names::types::DottedText;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::model_view::types::{ModelPart, ModelRead, QualifiedPath};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::NodePosition;
use ryo_language::BindingReadRow;
use ryo_language::BindingShadowRow;
use ryo_language::CellWord;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::LookupScopeRow;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::ReferenceRow;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort as Rows;
use ryo_language::ScopeRow;
use ryo_language::TextId;
use std::sync::Arc;

/// Borrows the UTF-8 text stored at `key` in `words`, when it names a readable word.
fn key_text(words: &Dictionary, key: CellWord) -> Option<NameText<'_>> {
    let Ok(id) = u32::try_from(u64::from(key)) else {
        return None;
    };
    let bytes = &words[TextId::from(id)];
    match std::str::from_utf8(bytes) {
        Ok(spelling) => Some(NameText::from(spelling)),
        Err(_invalid_utf8) => None,
    }
}

/// Worker-bound keyed rows.
pub(super) struct KeyedRowsService<I, Source, File = (), Out = ()> {
    /// Selected worker policies or the worker borrowed for a single read.
    indexes: Source,
    /// File selected by the current request.
    file: File,
    /// Output of the projected relation.
    rows: Out,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    I: Instruments,
    G: NodeServicePort,
    P: LexicalFactsServicePort,
    B: BindingFactsServicePort,
    T: LookupPathServicePort,
    F: FindNameServicePort,
    M: ModelViewServicePort,
> KeyedRowsService<I, KeyedRowsInputs<G, P, B, T, F, M>>
{
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(
        nodes: G,
        facts: Arc<P>,
        bindings: Arc<B>,
        lookup: Arc<T>,
        names: F,
        view: Arc<M>,
        instruments: I,
    ) -> Self {
        Self {
            instruments,
            indexes: KeyedRowsInputs {
                nodes,
                facts,
                bindings,
                lookup,
                names,
                view,
            },
            file: (),
            rows: (),
        }
    }
}

impl<
    I: Instruments,
    G: NodeServicePort,
    P: LexicalFactsServicePort,
    B: BindingFactsServicePort,
    T: LookupPathServicePort,
    F: FindNameServicePort,
    M: ModelViewServicePort,
> KeyedRowsServicePort for KeyedRowsService<I, KeyedRowsInputs<G, P, B, T, F, M>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, 'f, Out>
        = KeyedRowsService<&'a I, &'a Self, &'a mut PythonFile<'f>, &'a mut Out>
    where
        Self: 'a,
        'f: 'a,
        Out: 'a;

    /// The node of the file's own tree a key cell names, by its place; none for a cell that names no node of it. The relations
    /// that state the file's own names have no row on a node of an embedded expression.
    fn own_place(&self, read: ModelRead<'_>, key: CellWord) -> NodePosition {
        NodePosition::from(
            Option::from(self.indexes.nodes.keyed_place(read.file, read.tree, key))
                .filter(|at| *at < self.indexes.facts.own_count(read)),
        )
    }
}

impl<
    Out,
    I: Instruments,
    G: NodeServicePort,
    P: LexicalFactsServicePort,
    B: BindingFactsServicePort,
    T: LookupPathServicePort,
    F: FindNameServicePort,
    M: ModelViewServicePort,
> KeyedProjectionServicePort<Out>
    for KeyedRowsService<
        &I,
        &KeyedRowsService<I, KeyedRowsInputs<G, P, B, T, F, M>>,
        &mut PythonFile<'_>,
        &mut Out,
    >
{
    fn scope_rows_of(self, key: CellWord)
    where
        Out: Rows<ScopeRow>,
    {
        let Self {
            indexes: service,
            file,
            rows,
            instruments,
        } = self;
        let start = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyedRowsService.scope_rows_of)
        )));
        let read = service.indexes.view.read(file, ModelPart::Lexical);
        if let NodePosition::Present(at) = service.own_place(read, key)
            && let ScopeRowMatch::Row(row) = service.indexes.facts.scope_row(read, at)
        {
            rows.write(row);
        }
        instruments.leave(start, &[]);
    }
    fn reference_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<ReferenceRow>,
    {
        let Self {
            indexes: service,
            file,
            rows,
            instruments,
        } = self;
        let start = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyedRowsService.reference_rows_of)
        )));
        let read = service.indexes.view.read(file, ModelPart::Lexical);
        if let NodePosition::Present(at) = service.own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            let mut path = QualifiedPath(std::mem::take(&mut known.path.0));
            if let ReferenceRowMatch::Row(row) = service
                .indexes
                .facts
                .reference_row(read, words, &mut path, at)
            {
                rows.write(row);
            }
            known.path = DottedText(path.0);
        }
        instruments.leave(start, &[]);
    }
    fn resolves_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<ResolvesRow>,
    {
        let Self {
            indexes: service,
            file,
            rows,
            instruments,
        } = self;
        let start = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyedRowsService.resolves_rows_of)
        )));
        let read = service.indexes.view.read(file, ModelPart::Lexical);
        if let NodePosition::Present(at) = service.own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            if let ResolvesRowMatch::Row(row) = service.indexes.facts.resolves_row(
                read,
                words,
                &mut known,
                at,
                ResolutionSource::Single,
            ) {
                rows.write(row);
            }
        }
        instruments.leave(start, &[]);
    }
    fn binding_read_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<BindingReadRow>,
    {
        let Self {
            indexes: service,
            file,
            rows,
            instruments,
        } = self;
        let start = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyedRowsService.binding_read_rows_of)
        )));
        if let Ok(read) = service
            .indexes
            .bindings
            .flow_read(service.indexes.view.read(file, ModelPart::ReadsByName))
            .map_err(|report| rows.partial(report, Missing::Any))
            && let Some(name) = key_text(words, key)
                .and_then(|text| Option::from(service.indexes.names.find(&read.model.names, text)))
        {
            let mut known = read.model.words.borrow_mut();
            for at in service
                .indexes
                .view
                .index()
                .reads_of(&read.model.flow, name)
            {
                let Some(each) = read.model.flow.reads.get(usize::from(at)) else {
                    continue;
                };
                let row = service
                    .indexes
                    .bindings
                    .read_row(read, words, &mut known, each);
                // A word that is no text of these words reads as the empty text: only a row that holds the key is the key's.
                if u64::from(u32::from(row.name)) == u64::from(key) {
                    rows.write(row);
                }
            }
        }
        instruments.leave(start, &[]);
    }
    fn binding_shadow_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<BindingShadowRow>,
    {
        let Self {
            indexes: service,
            file,
            rows,
            instruments,
        } = self;
        let start = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyedRowsService.binding_shadow_rows_of)
        )));
        if let Ok(read) = service
            .indexes
            .bindings
            .flow_read(service.indexes.view.read(file, ModelPart::ShadowsByBinding))
            .map_err(|report| rows.partial(report, Missing::Any))
            && let NodePosition::Present(binding) =
                service.indexes.nodes.keyed_place(read.file, read.tree, key)
        {
            let mut known = read.model.words.borrow_mut();
            for at in service
                .indexes
                .view
                .index()
                .shadows_of(&read.model.flow, binding)
            {
                if let Some(each) = read.model.flow.shadows.get(usize::from(at)) {
                    rows.write(
                        service
                            .indexes
                            .bindings
                            .shadow_row(read, words, &mut known, each),
                    );
                }
            }
        }
        instruments.leave(start, &[]);
    }
    fn lookup_scope_rows_of(self, words: &mut Dictionary, key: CellWord)
    where
        Out: Rows<LookupScopeRow>,
    {
        let Self {
            indexes: service,
            file,
            rows,
            instruments,
        } = self;
        let start = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(KeyedRowsService.lookup_scope_rows_of)
        )));
        if let Ok(read) = service
            .indexes
            .bindings
            .flow_read(service.indexes.view.read(file, ModelPart::ReadsByNode))
            .map_err(|report| rows.partial(report, Missing::Any))
            && let NodePosition::Present(reference) =
                service.indexes.nodes.keyed_place(read.file, read.tree, key)
        {
            let mut known = read.model.words.borrow_mut();
            for at in service
                .indexes
                .view
                .index()
                .references_of(&read.model.flow, reference)
            {
                if let Some(each) = read.model.flow.reads.get(usize::from(at)) {
                    T::Projection::from((service.indexes.lookup.as_ref(), &mut *rows))
                        .path_rows(read, words, &mut known, each);
                }
            }
        }
        instruments.leave(start, &[]);
    }
}

impl<'a, I: Instruments, S: KeyedRowsServicePort<Recorder = I>, V, O>
    From<(&'a S, &'a mut V, &'a mut O)> for KeyedRowsService<&'a I, &'a S, &'a mut V, &'a mut O>
{
    fn from((indexes, file, rows): (&'a S, &'a mut V, &'a mut O)) -> Self {
        Self {
            instruments: indexes.instruments(),
            indexes,
            file,
            rows,
        }
    }
}
