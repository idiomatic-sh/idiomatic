//! The `keyed_rows` service: writes, of six relations the semantic model answers, the rows
//! that hold one key and no other row. Each reads the part of the model its relation's whole filler
//! reads, or less, and looks the key up there: none walks the file's nodes, its reads or its shadows. A row is built by the
//! function that builds it for the whole relation, so the rows of every key together are the whole relation's rows.

use super::interface::KeyedRows;
use crate::domain::binding_facts::interface::BindingFacts;
use crate::domain::lexical_facts::interface::LexicalFacts;
use crate::domain::model_flow::interface::FlowIndex as _;
use crate::domain::model_names::interface::FindName;
use crate::domain::model_resolution::interface::ResolveName;
use crate::domain::node::interface::NodeIdentity;

use crate::domain::model_view::types::QualifiedPath;

use crate::domain::model_names::types::DottedText;

use crate::domain::model_view::interface::{ModelView, SemanticsAccess};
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

/// `KeyedRows` operations selected for the linked worker.
#[derive(Clone, Debug)]
pub(crate) struct KeyedRowsService<F, B, N, R, T, A, I> {
    /// Shared lexical policy.
    lexical: F,
    /// Shared binding and path policy.
    bindings: B,
    /// Interned name lookup.
    names: N,
    /// Individual reference resolution.
    resolution: R,
    /// Syntax keys.
    nodes: T,
    /// Lazy model view.
    view: A,
    /// Measuring kit supplied by the provider.
    instruments: I,
}

impl<
    F: LexicalFacts,
    B: BindingFacts,
    N: FindName,
    R: ResolveName,
    T: NodeIdentity,
    A: ModelView,
    I: ryo_language::Instruments,
> KeyedRowsService<F, B, N, R, T, A, I>
{
    /// Bind the worker's readers and recording kit at link time.
    #[must_use = "returns the worker selected for this provider"]
    pub(crate) const fn new(
        lexical: F,
        bindings: B,
        names: N,
        resolution: R,
        nodes: T,
        view: A,
        instruments: I,
    ) -> Self {
        Self {
            lexical,
            bindings,
            names,
            resolution,
            nodes,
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
        let at = self.nodes.keyed_place(read.file, read.tree, key)?;
        (at < self.lexical.own_count(read)).then_some(at)
    }
}
impl<
    F: LexicalFacts,
    B: BindingFacts,
    N: FindName,
    R: ResolveName,
    T: NodeIdentity,
    A: ModelView,
    I: ryo_language::Instruments,
> KeyedRows for KeyedRowsService<F, B, N, R, T, A, I>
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
        if let Some(at) = self.own_place(read, key)
            && let Some(row) = self.lexical.scope_row(read, at)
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
            if let Some(row) = self.lexical.reference_row(read, words, &mut path, at) {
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
            let resolution = &self.resolution;
            let resolved = |name| {
                resolution.resolve(
                    &read.model.definitions,
                    &read.model.lexical,
                    read.tree,
                    at,
                    name,
                )
            };
            if let Some(row) = self
                .lexical
                .resolves_row(read, words, &mut known, at, resolved)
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
        if let Some(read) = self
            .bindings
            .flow_read(file.semantics(ModelPart::ReadsByName), rows)
            && let Some(text) = key_text(words, key)
            && let Some(name) = self.names.find(&read.model.names, text)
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
            .flow_read(file.semantics(ModelPart::ShadowsByBinding), rows)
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
        if let Some(read) = self
            .bindings
            .flow_read(file.semantics(ModelPart::ReadsByNode), rows)
            && let Some(reference) = self.nodes.keyed_place(read.file, read.tree, key)
        {
            self.bindings
                .lookup_scope_rows_at(read, words, reference, rows);
        }
        self.instruments.leave(start, &[]);
    }
}

/// Forward whole-file requests to the same policies that compute indexed rows.
macro_rules! whole_rows {
    ($writer:ident; $( $method:ident => $row:ident; )*) => {
        $(
            fn $method<'v, K>(
                &self,
                read: impl FnOnce(ModelPart) -> ModelRead<'v, K>,
                words: &mut Dictionary<impl ryo_language::Instruments>,
                rows: &mut impl Rows<ryo_language::$row>,
            ) where K: ryo_language::Instruments {
                self.$writer.$method(read, words, rows);
            }
        )*
    };
}

impl<F: LexicalFacts, B, N, R, T, A, I> crate::domain::lexical_facts::interface::WriteLexicalFacts
    for KeyedRowsService<F, B, N, R, T, A, I>
{
    fn scope_rows<'v, K>(
        &self,
        read: impl FnOnce(ModelPart) -> ModelRead<'v, K>,
        rows: &mut impl Rows<ScopeRow>,
    ) where
        K: ryo_language::Instruments,
    {
        self.lexical.scope_rows(read, rows);
    }
    whole_rows! {
        lexical;
        defines_rows => DefinesRow;
        reference_rows => ReferenceRow;
        resolves_rows => ResolvesRow;
        qualified_name_rows => QualifiedNameRow;
        implicit_symbol_rows => ImplicitSymbolRow;
    }
}

impl<F, B: BindingFacts, N, R, T, A, I> crate::domain::binding_facts::interface::WriteBindingFacts
    for KeyedRowsService<F, B, N, R, T, A, I>
{
    whole_rows! {
        bindings;
        binding_event_rows => BindingEventRow;
        binding_read_rows => BindingReadRow;
        binding_use_rows => BindingUseRow;
        binding_shadow_rows => BindingShadowRow;
        lookup_scope_rows => LookupScopeRow;
        binding_resolution_rows => BindingResolutionRow;
    }
}
