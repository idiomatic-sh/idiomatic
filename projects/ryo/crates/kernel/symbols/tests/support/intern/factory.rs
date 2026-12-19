// Decode a pinned reference dictionary and restore its state outside the measured calls.

use core::array::TryFromSliceError;
use instrumentation::{Instruments, Off};
use ryo_replay::{Capture, OperationId, ReplayError};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

use std::ops::Range;

/// Shared by the package's Cargo contract and benchmark targets.
pub(crate) const MANIFEST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/intern/django/case.toml"
);

/// One production input and the ID returned by the reference execution.
#[derive(Eq, PartialEq)]
pub(crate) struct Call {
    /// Input spelling at the reference boundary.
    pub spelling: Box<[u8]>,
    /// Observed return ID.
    pub expected: TextId,
}

/// Mutable dictionary, ordered calls and selected read-only interval.
pub(crate) struct CapturedWords {
    /// Number of original slots recorded before any calls.
    pub initial: u64,
    /// Starting layer and frozen base.
    pub words: Dictionary,
    /// Ordered dictionary mutations and hits.
    pub calls: Vec<Call>,
    /// Longest contiguous run of read-only hits.
    pub hits: Range<usize>,
}

/// Restore the base (shared) and initial writable slots from the reference binary.
pub(crate) fn restore(capture: &Capture) -> Result<CapturedWords, ReplayError> {
    let symbols = symbols(Off);
    let mut reader = capture.file("words.bin")?;
    if take(&mut reader, 4)? != b"RYS1" {
        return Err(ReplayError::new("unknown symbol capture version"));
    }
    let base_count = number(&mut reader)?;
    let own_count = number(&mut reader)?;
    let call_count = usize::try_from(number(&mut reader)?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let hit_start = usize::try_from(number(&mut reader)?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let hit_count = usize::try_from(number(&mut reader)?)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let windows = call_count.div_ceil(512);
    for (operation, observed) in [
        ("symbols.intern", call_count),
        ("symbols.lookup", hit_count),
        ("symbols.snapshot", windows * 2),
    ] {
        let declared = capture.operation_count(OperationId::new(operation))?;
        let observed = u64::try_from(observed).map_err(|err| ReplayError::new(err.to_string()))?;
        if declared != observed || observed == 0 {
            return Err(ReplayError::new(format!(
                "{operation} declares {declared} operations for {observed} captured calls"
            )));
        }
    }
    let hit_end = hit_start
        .checked_add(hit_count)
        .filter(|end| *end <= call_count)
        .ok_or_else(|| ReplayError::new("symbol lookup interval exceeds capture"))?;
    let mut base = symbols.layer(&FrozenDictionary::default());
    for id in 0..base_count {
        if symbols.intern(&mut base, spelling(&mut reader)?.into()) != TextId::from(id) {
            return Err(ReplayError::new("noncontiguous captured base"));
        }
    }
    let mut words = symbols.layer(&symbols.freeze(base));
    for id in 0..own_count {
        if symbols.intern(&mut words, spelling(&mut reader)?.into())
            != TextId::from(base_count + id)
        {
            return Err(ReplayError::new("noncontiguous captured layer"));
        }
    }
    let calls = core::iter::repeat_with(|| {
        let expected = TextId::from(number(&mut reader)?);
        let spelling = Box::from(spelling(&mut reader)?);
        Ok(Call { spelling, expected })
    })
    .take(call_count)
    .collect::<Result<Vec<_>, ReplayError>>()?;
    if !reader.is_empty() {
        return Err(ReplayError::new("extra bytes in symbol capture"));
    }
    Ok(CapturedWords {
        initial: u64::from(base_count) + u64::from(own_count),
        words,
        calls,
        hits: hit_start..hit_end,
    })
}

/// Read a length-delimited byte field without trusting the embedded sizes.
fn take<'a>(reader: &mut &'a [u8], count: usize) -> Result<&'a [u8], ReplayError> {
    reader
        .split_off(..count)
        .ok_or_else(|| ReplayError::new("truncated symbol capture"))
}

/// Read one little-endian u32.
fn number(reader: &mut &[u8]) -> Result<u32, ReplayError> {
    Ok(u32::from_le_bytes(take(reader, 4)?.try_into().map_err(
        |error: TryFromSliceError| ReplayError::new(error.to_string()),
    )?))
}

/// Read a length-prefixed spelling.
fn spelling<'a>(reader: &mut &'a [u8]) -> Result<&'a [u8], ReplayError> {
    let count =
        usize::try_from(number(reader)?).map_err(|error| ReplayError::new(error.to_string()))?;
    take(reader, count)
}

/// Share the selected history policy across publication and lookup in this fixture.
pub(crate) fn symbols<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(kit.clone());
    let lookup = ryo_symbols::lookup::factory::new(kit.clone(), history);
    ryo_symbols::factory::new(kit, lookup)
}
