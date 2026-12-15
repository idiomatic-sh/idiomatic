//! Independent ordinary/reserved semantics over an ordered list of slots.
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
#[derive(Default)]
pub(crate) struct LocalWords(Vec<(Vec<u8>, bool)>);
impl LocalWords {
    pub(crate) fn find(&self, text: TextBytes<'_>) -> TextLookup {
        let bytes: &[u8] = text.into();
        self.0
            .iter()
            .position(|(word, ordinary)| *ordinary && word == bytes)
            .map_or(TextLookup::Missing, |slot| {
                TextLookup::Found(TextId::from(u32::try_from(slot).expect("bounded input")))
            })
    }
    pub(crate) fn append(&mut self, text: TextBytes<'_>, ordinary: bool) -> TextId {
        if ordinary && let TextLookup::Found(id) = self.find(text) {
            return id;
        }
        let id = TextId::from(u32::try_from(self.0.len()).expect("bounded input"));
        self.0.push((<&[u8]>::from(text).to_vec(), ordinary));
        id
    }
}
