//! Measured parser column operations.
use super::interface::TreeTextServicePort;
use crate::tree_read::types::PropertyKey;
use crate::tree_read::types::{FileColumns, FileTreePoint};
use crate::tree_read::types::{PropertyId, PropertyText};
use instrumentation::Instruments;
use ryo_table::table::types::NameText;
use ryo_table::table::types::Position;
/// A worker-local measured column operation.
#[derive(Clone)]
pub(super) struct TreeTextService<I> {
    /// Selected measurement kit.
    instruments: I,
}
impl<I: Instruments> TreeTextService<I> {
    /// Retain the caller's worker measurements.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> TreeTextServicePort for TreeTextService<I> {
    fn property_of<'a>(
        &self,
        columns: &'a FileColumns,
        at: Position,
        property: PropertyId,
    ) -> PropertyText<'a> {
        if columns.properties.is_empty() {
            return PropertyText::Unrecorded;
        }
        let search = || {
            let Ok(index) = columns.properties.binary_search_by_key(
                &PropertyKey {
                    element: at,
                    property,
                },
                |entry| entry.key,
            ) else {
                return PropertyText::Unrecorded;
            };
            columns
                .properties
                .get(index)
                .and_then(|entry| columns.texts.get(entry.text.clone()))
                .map_or(PropertyText::Unrecorded, |text| {
                    PropertyText::Recorded(NameText::from(text))
                })
        };
        self.instruments
            .measure(FileTreePoint::Property.into(), search)
    }
}

use crate::tree_read::types::{Diagnostic, DiagnosticRows, EmbeddedSpan, EmbeddedSpans};
impl<'a> From<&'a FileColumns> for DiagnosticRows<'a> {
    fn from(columns: &'a FileColumns) -> Self {
        Self {
            records: columns.diagnostics.iter(),
            texts: NameText::from(columns.texts.as_str()),
        }
    }
}
impl<'a> Iterator for DiagnosticRows<'a> {
    type Item = Diagnostic<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        let entry = self.records.next()?;
        Some(Diagnostic {
            start: entry.key.span.start,
            end: entry.key.span.end,
            metadata: entry.key.metadata,
            message: NameText::from(
                <&str>::from(self.texts)
                    .get(entry.text.clone())
                    .unwrap_or_default(),
            ),
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.records.size_hint()
    }
}
impl ExactSizeIterator for DiagnosticRows<'_> {}
impl<'a> From<&'a FileColumns> for EmbeddedSpans<'a> {
    fn from(columns: &'a FileColumns) -> Self {
        Self(columns.segments.iter())
    }
}
impl Iterator for EmbeddedSpans<'_> {
    type Item = EmbeddedSpan;
    fn next(&mut self) -> Option<Self::Item> {
        let segment = self.0.next()?;
        Some(EmbeddedSpan {
            host: segment.host,
            root: segment.root,
            end: segment.end,
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}
impl ExactSizeIterator for EmbeddedSpans<'_> {}
