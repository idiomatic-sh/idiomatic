//! Private helpers finishing an element table: interning decoded node values and naming kinds/fields.
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service as element_reads;
use crate::author::concepts::element_reads::service::ElementReadsService;
use crate::author::concepts::element_reads::types::{
    CompletionEngine, ElementCompletion, Elements, KindSum,
};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::service_test as symbol_table;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use instrumentation::Off;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::{FieldCode, Flags, KindBits};
use std::sync::{Arc, Mutex, PoisonError};

/// Mixing constant combining a kind's code and spelling hash into the vocabulary checksum.
const MIX: u64 = 0x9E37_79B9_7F4A_7C15;

/// Opens an `ElementCompletion` over `elements` and `symbols`, first interning any decoded node values.
pub(super) fn completion<'a>(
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
pub(in crate::author) fn intern_decoded(
    elements: &mut Elements,
    symbols: &mut Symbols,
    source: ByteSlice<'_>,
) {
    intern_decoded_from(elements, symbols, source, Count::from(0_usize));
}

/// Interns primary decoded node values starting from index `from`, preserving prior symbols.
fn intern_decoded_from(
    elements: &mut Elements,
    symbols: &mut Symbols,
    source: ByteSlice<'_>,
    from: Count,
) {
    let count = elements.inner().engine.decoded.len();
    let token_bit = u16::from(Flags::TOKEN);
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
        let interned = crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        )
        .intern_derived(symbols, source, NameText::from(value));
        element_reads::set_number(&mut elements.inner_mut().text, decoded.element, interned);
    }
}

/// Records the vocabulary name of `kind` on `completion` and updates the vocabulary checksum.
pub(super) fn name_kind(
    completion: &mut ElementCompletion<'_>,
    kind: KindBits,
    name: NameText<'_>,
) {
    let at = usize::from(u16::from(kind));
    let engine = completion.engine_mut();
    let symbol = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .vocabulary_symbol(engine.symbols, engine.source, kind, name);
    let named =
        symbol_table::hash_of_symbol(engine.symbols.as_ref(), symbol).map_or(0_u64, u64::from);
    let table = &mut engine.elements.inner_mut().engine;
    if table.names.len() <= at {
        table
            .names
            .resize(at.saturating_add(1_usize), Symbol::NO_SYMBOL);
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

/// Records the vocabulary name of `field` on `completion`.
pub(super) fn name_field(
    completion: &mut ElementCompletion<'_>,
    field: FieldCode,
    name: NameText<'_>,
) {
    let at = usize::from(u16::from(field));
    let engine = completion.engine_mut();
    let symbol = crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .intern_derived(engine.symbols, engine.source, name);
    let table = &mut engine.elements.inner_mut().engine;
    if table.field_names.len() <= at {
        table
            .field_names
            .resize(at.saturating_add(1_usize), Symbol::NO_SYMBOL);
    }
    if let Some(slot) = table.field_names.get_mut(at) {
        *slot = symbol;
    }
}

/// Record author operations offered to a selecting observer, rejecting ordinary nested spans.
#[derive(Clone, Debug, Default)]
pub(crate) struct LeafLog(pub(crate) Arc<Mutex<Vec<PointName>>>);

impl Instruments for LeafLog {
    type Start = ();
    fn enter(&self, _point: PointName) {
        panic!("unexpected unconditional author clock")
    }
    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {
        panic!("unexpected unconditional author completion")
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(point);
        operation()
    }
}
