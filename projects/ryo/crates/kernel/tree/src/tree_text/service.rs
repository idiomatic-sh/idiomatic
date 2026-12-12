//! Borrow parser reports and optional text from the file's shared storage.
use super::interface::TreeText;
use crate::tree_read::types::{
    Diagnostic, EmbeddedSpan, FileTree, PropertyId, PropertyKey, PropertyText, SyntaxAcceptance,
    TokenText,
};
use ryo_table::{Count, NameText, Position};

impl<I: instrumentation::Instruments> TreeText for FileTree<I> {
    fn decoded_of(&self, at: Position) -> TokenText<'_> {
        let columns = &self.columns;
        let records = &columns.decoded.ready;
        let Ok(index) = records.binary_search_by_key(&at, |entry| entry.key) else {
            return TokenText::AsWritten;
        };
        records
            .get(index)
            .and_then(|entry| columns.texts.get(entry.text.clone()))
            .map_or(TokenText::AsWritten, |text| {
                TokenText::Decoded(NameText::from(text))
            })
    }
    fn property_of(&self, at: Position, property: PropertyId) -> PropertyText<'_> {
        let columns = &self.columns;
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
        match &self.instruments {
            Some(kit) => kit.measure(
                crate::tree_read::types::FileTreePoint::Property.into(),
                search,
            ),
            None => search(),
        }
    }
    fn diagnostics(&self) -> impl Iterator<Item = Diagnostic<'_>> + '_ {
        let columns = &self.columns;
        columns.diagnostics.iter().map(|entry| Diagnostic {
            start: entry.key.span.start,
            end: entry.key.span.end,
            metadata: entry.key.metadata,
            message: NameText::from(columns.texts.get(entry.text.clone()).unwrap_or_default()),
        })
    }
    fn embedded_segments(&self) -> impl Iterator<Item = EmbeddedSpan> + '_ {
        self.columns.segments.iter().map(|segment| EmbeddedSpan {
            host: segment.host,
            root: segment.root,
            end: segment.end,
        })
    }
    fn acceptance_of(&self) -> SyntaxAcceptance {
        self.columns.acceptance
    }
    fn syntax_error_count(&self) -> Count {
        Count::from(self.columns.diagnostics.len())
    }
}
