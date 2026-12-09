//! Private helpers finishing an element table: interning decoded node values and naming kinds/fields.

use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::{
    ElementReadsService, expanded_positions, set_number,
};
use crate::author::concepts::element_reads::types::{
    CompletionEngine, ElementCompletion, Elements, KindSum, Tree,
};
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::{SymbolTableService, hash_of_symbol};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{ByteSlice, Bytes};
use ryo_relations::{FileId, NO_SYMBOL};
use ryo_table::{Count, NameText, Position};
use ryo_tree::{FieldCode, KindBits, NO_FIELD, TOKEN};

/// Mixing constant combining a kind's code and spelling hash into the vocabulary checksum.
const MIX: u64 = 0x9E37_79B9_7F4A_7C15;

/// Opens an `ElementCompletion` over `elements` and `symbols`, first interning any decoded node values.
pub(crate) fn completion<'a>(
    elements: &'a mut Elements,
    symbols: &'a mut Symbols,
    source: ByteSlice<'a>,
    file: FileId,
) -> ElementCompletion<'a> {
    intern_decoded(elements, symbols, source);
    ElementCompletion::from_engine(CompletionEngine {
        elements,
        symbols,
        source,
        file,
    })
}

/// Interns every primary decoded node value recorded on `elements` into `symbols`.
pub(crate) fn intern_decoded(
    elements: &mut Elements,
    symbols: &mut Symbols,
    source: ByteSlice<'_>,
) {
    intern_decoded_from(elements, symbols, source, Count::from(0_usize));
}

/// Interns primary decoded node values starting from index `from`, preserving prior symbols.
pub(crate) fn intern_decoded_from(
    elements: &mut Elements,
    symbols: &mut Symbols,
    source: ByteSlice<'_>,
    from: Count,
) {
    let count = elements.inner().engine.decoded.len();
    let token_bit = u16::from(TOKEN);
    for at in usize::from(from)..count {
        let Some(decoded) = elements.inner().engine.decoded.get(at).copied() else {
            break;
        };
        if u16::from(decoded.property) != 0_u16
            || u16::from(ElementReadsService.flags_at(elements, decoded.element)) & token_bit
                != 0_u16
        {
            continue;
        }
        let start = usize::try_from(u32::from(decoded.from)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(decoded.to)).unwrap_or(usize::MAX);
        let Some(bytes) =
            <&[u8]>::from(elements.inner().engine.decoded_text.as_slice()).get(start..end)
        else {
            continue;
        };
        let Ok(value) = std::str::from_utf8(bytes) else {
            continue;
        };
        let interned = SymbolTableService.intern_derived(symbols, source, NameText::from(value));
        set_number(&mut elements.inner_mut().text, decoded.element, interned);
    }
}

/// Records the vocabulary name of `kind` on `completion` and updates the vocabulary checksum.
pub(crate) fn name_kind(
    completion: &mut ElementCompletion<'_>,
    kind: KindBits,
    name: NameText<'_>,
) {
    let at = usize::from(u16::from(kind));
    let engine = completion.engine_mut();
    let symbol = SymbolTableService.vocabulary_symbol(engine.symbols, engine.source, kind, name);
    let named = hash_of_symbol(engine.symbols.engine(), symbol).map_or(0_u64, u64::from);
    let table = &mut engine.elements.inner_mut().engine;
    if table.names.len() <= at {
        table.names.resize(at.saturating_add(1_usize), NO_SYMBOL);
    }
    if let Some(slot) = table.names.get_mut(at) {
        *slot = symbol;
    }
    table.vocabulary = KindSum(
        table
            .vocabulary
            .0
            .wrapping_add((named ^ u64::from(u16::from(kind))).wrapping_mul(MIX)),
    );
}

/// Writes language-private file notes by lending a read-only `Tree` view to `write`.
pub(crate) fn write_notes(
    completion: &mut ElementCompletion<'_>,
    write: impl FnOnce(&Tree<'_>, &mut Bytes),
) {
    let engine = completion.engine_mut();
    let mut notes = std::mem::take(&mut engine.elements.inner_mut().engine.notes);
    let tree = Tree {
        elements: engine.elements,
        source: engine.source,
        file: engine.file,
    };
    write(&tree, &mut notes);
    engine.elements.inner_mut().engine.notes = notes;
}

/// Records the vocabulary name of `field` on `completion`.
pub(crate) fn name_field(
    completion: &mut ElementCompletion<'_>,
    field: FieldCode,
    name: NameText<'_>,
) {
    let at = usize::from(u16::from(field));
    let engine = completion.engine_mut();
    let symbol = SymbolTableService.intern_derived(engine.symbols, engine.source, name);
    let table = &mut engine.elements.inner_mut().engine;
    if table.field_names.len() <= at {
        table
            .field_names
            .resize(at.saturating_add(1_usize), NO_SYMBOL);
    }
    if let Some(slot) = table.field_names.get_mut(at) {
        *slot = symbol;
    }
}

/// Populates the `field` column for every native and expanded element using `assign`.
pub(crate) fn write_fields(
    completion: &mut ElementCompletion<'_>,
    assign: impl Fn(&Tree<'_>, Position) -> FieldCode,
) {
    let engine = completion.engine_mut();
    let mut roles = std::mem::take(&mut engine.elements.inner_mut().field);
    roles.values.clear();
    roles
        .values
        .resize(engine.elements.inner().kind.values.len(), NO_FIELD);
    let tree = Tree {
        elements: engine.elements,
        source: engine.source,
        file: engine.file,
    };
    for at in ElementReadsService
        .positions(engine.elements)
        .chain(expanded_positions(engine.elements))
    {
        set_number(&mut roles, at, assign(&tree, at));
    }
    engine.elements.inner_mut().field = roles;
}
