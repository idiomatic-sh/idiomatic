//! The `keyed_rows` service: writes, of six relations the semantic model answers, the rows
//! that hold one key and no other row. Each reads the part of the model its relation's whole filler
//! reads, or less, and looks the key up there: none walks the file's nodes, its reads or its shadows. A row is built by the
//! function that builds it for the whole relation, so the rows of every key together are the whole relation's rows.

use super::interface::KeyedRows;
use super::types::SyntaxReaders;
use crate::domain::binding_facts::interface::BindingFacts;
use crate::domain::layout_facts::interface::LayoutFacts;
use crate::domain::lexical_facts::interface::LexicalFacts;
use crate::domain::model_flow::interface::FlowIndex as _;
use crate::domain::model_names::interface::{FindName, ModelNames};
use crate::domain::node_projection::interface::NodeIdentity;
use crate::domain::semantic_syntax::interface::WriteSemanticSyntax;

use crate::domain::model_view::types::QualifiedPath;

use crate::domain::model_names::types::DottedText;

use crate::domain::model_view::types::{ModelInput, ModelPart, ModelRead};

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
pub(crate) struct KeyedRowsService<V, F, B, N, T, D, L, E, I> {
    /// Access the provider model independently of lexical policy.
    view: V,
    /// Shared lexical policy.
    lexical: F,
    /// Shared binding and path policy.
    bindings: B,
    /// Interned name lookup.
    names: N,
    /// Syntax keys.
    nodes: T,
    /// Independent syntax-only projections.
    syntax: SyntaxReaders<D, L, E>,
    /// Measuring kit supplied by the provider.
    instruments: I,
}

impl<
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    B: BindingFacts,
    N: ModelNames,
    T: NodeIdentity,
    D: ryo_language::DiagnosticRows,
    L: LayoutFacts,
    E: WriteSemanticSyntax,
    I: ryo_language::Instruments,
> KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    /// Bind the worker's readers and recording kit at link time.
    #[must_use = "returns the worker selected for this provider"]
    pub(crate) const fn new(
        view: V,
        lexical: F,
        bindings: B,
        names: N,
        nodes: T,
        syntax: SyntaxReaders<D, L, E>,
        instruments: I,
    ) -> Self {
        Self {
            view,
            lexical,
            bindings,
            names,
            nodes,
            syntax,
            instruments,
        }
    }
}

impl<
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    B: BindingFacts,
    N: FindName,
    T: NodeIdentity,
    D,
    L,
    E,
    I: ryo_language::Instruments,
> KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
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
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    B: BindingFacts,
    N: ModelNames,
    T: NodeIdentity,
    D: ryo_language::DiagnosticRows,
    L: LayoutFacts,
    E: WriteSemanticSyntax,
    I: ryo_language::Instruments,
> KeyedRows for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
}

impl<
    V: crate::domain::model_view::interface::ReadModel,
    F: LexicalFacts,
    B: BindingFacts,
    N: FindName,
    T: NodeIdentity,
    D,
    L,
    E,
    I: ryo_language::Instruments,
> super::interface::ReadKeys for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn scope_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        key: CellWord,
        rows: &mut impl Rows<ScopeRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.scope_rows_of)
            )));
        let read = self.view.read(input, ModelPart::Lexical);
        if let Some(at) = self.own_place(read, key)
            && let Some(row) = self.lexical.scope_row(read, at)
        {
            rows.write(row);
        }
        self.instruments.leave(start, &[]);
    }

    fn reference_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<ReferenceRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.reference_rows_of)
            )));
        let read = self.view.read(input, ModelPart::Lexical);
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

    fn resolves_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<ResolvesRow>,
    ) where
        K: ryo_language::Instruments,
    {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KeyedRowsService.resolves_rows_of)
            )));
        let read = self.view.read(input, ModelPart::Lexical);
        if let Some(at) = self.own_place(read, key) {
            let mut known = read.model.words.borrow_mut();
            if let Some(row) = self.lexical.resolves_row(read, words, &mut known, at) {
                rows.write(row);
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn binding_read_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<BindingReadRow>,
    ) where
        K: ryo_language::Instruments,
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
            .flow_read(self.view.read(input, ModelPart::ReadsByName), rows)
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

    fn binding_shadow_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<BindingShadowRow>,
    ) where
        K: ryo_language::Instruments,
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
            .flow_read(self.view.read(input, ModelPart::ShadowsByBinding), rows)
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

    fn lookup_scope_rows_of<K>(
        &self,
        input: ModelInput<'_, K>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        key: CellWord,
        rows: &mut impl Rows<LookupScopeRow>,
    ) where
        K: ryo_language::Instruments,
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
            .flow_read(self.view.read(input, ModelPart::ReadsByNode), rows)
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
            fn $method<K>(
                &self,
                input: ModelInput<'_, K>,
                words: &mut Dictionary<impl ryo_language::Instruments>,
                rows: &mut impl Rows<ryo_language::$row>,
            ) where K: ryo_language::Instruments {
                self.$writer.$method(input, words, rows);
            }
        )*
    };
}

impl<V: crate::domain::model_view::interface::ReadModel, F: LexicalFacts, B, N, T, D, L, E, I>
    crate::domain::lexical_facts::interface::WriteLexicalFacts
    for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn scope_rows<K>(&self, input: ModelInput<'_, K>, rows: &mut impl Rows<ScopeRow>)
    where
        K: ryo_language::Instruments,
    {
        self.lexical.scope_rows(input, rows);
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

impl<V, F, B: BindingFacts, N, T, D, L, E, I>
    crate::domain::binding_facts::interface::WriteBindingFacts
    for KeyedRowsService<V, F, B, N, T, D, L, E, I>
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

impl<V, F, B, N, T, D: ryo_language::DiagnosticRows, L, E, I> super::interface::ReadDiagnostics
    for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn diagnostics(&self) -> &impl ryo_language::DiagnosticRows {
        &self.syntax.diagnostics
    }
}

impl<V, F, B, N, T, D, L: LayoutFacts, E, I> super::interface::ReadLayout
    for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn layout(&self) -> &impl LayoutFacts {
        &self.syntax.layout
    }
}

impl<V, F, B, N, T, D, L, E: WriteSemanticSyntax, I> super::interface::ReadEmbedded
    for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn embedded(&self) -> &impl WriteSemanticSyntax {
        &self.syntax.embedded
    }
}

impl<V, F, B, N: ModelNames, T, D, L, E, I> super::interface::ReadNames
    for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn names(&self) -> &impl ModelNames {
        &self.names
    }
}

impl<V: crate::domain::model_view::interface::ReadModel, F, B, N, T, D, L, E, I>
    super::interface::PrepareLexical for KeyedRowsService<V, F, B, N, T, D, L, E, I>
{
    fn prepare_lexical<K>(&self, input: ModelInput<'_, K>)
    where
        K: ryo_language::Instruments,
    {
        let _lexical = self.view.read(input, ModelPart::Lexical);
    }
}
