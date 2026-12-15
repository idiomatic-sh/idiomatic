//! Measured parser column operations.
use super::interface::TreeTextServicePort;
use crate::tree_read::types::PropertyKey;
use crate::tree_read::types::{FileColumns, FileTreePoint};
use crate::tree_read::types::{PropertyId, PropertyText};
use instrumentation::Instruments;
use ryo_table::table::types::NameText;
use ryo_table::table::types::Position;
/// A worker-local measured column operation.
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
