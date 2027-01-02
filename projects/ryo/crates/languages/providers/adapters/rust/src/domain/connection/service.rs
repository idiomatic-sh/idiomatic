//! Measured UTF-8 source validation service preserving malformed byte widths.

use super::interface::ConnectionServicePort;
use ryo_language::author::types::{
    ByteSlice, InvalidWidth, SourceRun, SourceRuns, ValidatedSource, ValidationState,
};
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_STR;
use ryo_language::{Instruments, PointName};
use std::borrow::Cow;

/// Measured service validating borrowed source inputs for the Rust provider.
#[derive(Clone, Debug)]
pub(super) struct ConnectionService<I: Instruments> {
    /// Measurement kit bound at service construction.
    instruments: I,
}

impl<I: Instruments> ConnectionService<I> {
    /// Bind the measurement kit once at construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Validate borrowed bytes into a reusable UTF-8 view preserving malformed byte widths.
fn validate_utf8_source(input: ByteSlice<'_>) -> ValidatedSource<'_> {
    if let ValidationState::Validated(source) = input.1 {
        return ValidatedSource {
            bytes: source.bytes,
            prefix: source.prefix,
            recovery: SourceRuns::Borrowed(source.recovery.as_ref()),
            widths: Cow::Borrowed(&source.widths),
        };
    }
    let bytes = input.0;
    let mut chunks = bytes.utf8_chunks();
    let Some(first) = chunks.next() else {
        return ValidatedSource {
            bytes,
            prefix: EMPTY_STR,
            recovery: SourceRuns::Owned(Vec::new()),
            widths: Cow::Owned(Vec::new()),
        };
    };
    let prefix = first.valid();
    let first_invalid = first.invalid().len();
    if first_invalid == 0_usize {
        return ValidatedSource {
            bytes,
            prefix,
            recovery: SourceRuns::Owned(Vec::new()),
            widths: Cow::Owned(Vec::new()),
        };
    }
    let mut recovery = Vec::with_capacity(4_usize);
    let mut widths = Vec::with_capacity(4_usize);
    if first_invalid > 1_usize {
        widths.push(InvalidWidth(if first_invalid == 2_usize { 2 } else { 3 }));
    }
    let mut start = prefix.len() + first_invalid;
    for (offset, chunk) in chunks.enumerate() {
        let index = offset + 1_usize;
        let text = chunk.valid();
        if !text.is_empty() {
            recovery.push(SourceRun { start, text });
        }
        let width = chunk.invalid().len();
        if width > 1_usize {
            widths.resize(index, InvalidWidth(1));
            widths.push(InvalidWidth(if width == 2_usize { 2 } else { 3 }));
        }
        start += text.len() + width;
    }
    ValidatedSource {
        bytes,
        prefix,
        recovery: SourceRuns::Owned(recovery),
        widths: Cow::Owned(widths),
    }
}

impl<I: Instruments> ConnectionServicePort for ConnectionService<I> {
    fn validate_source<'a>(&self, source: ByteSlice<'a>) -> ValidatedSource<'a> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ConnectionService.validate_source)
            )),
            || validate_utf8_source(source),
        )
    }
}
