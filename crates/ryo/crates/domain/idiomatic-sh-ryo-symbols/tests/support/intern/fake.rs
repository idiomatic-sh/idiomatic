//! Independent ordinary/reserved semantics over a simple slot list.

use ryo_symbols::{Intern, Lookup, TextBytes, TextCount, TextId, TextLookup};

/// Each slot retains its spelling and whether it is ordinarily interned.
#[derive(Default)]
pub(crate) struct LocalWords(Vec<(Vec<u8>, bool)>);

impl Lookup for LocalWords {
    fn count(&self) -> TextCount {
        TextCount::from(u64::try_from(self.0.len()).unwrap_or(u64::MAX))
    }

    fn find(&self, text: TextBytes<'_>) -> TextLookup {
        let bytes: &[u8] = text.into();
        self.0
            .iter()
            .position(|(word, ordinary)| *ordinary && word == bytes)
            .map_or(TextLookup::Missing, |slot| {
                TextLookup::Found(TextId::from(u32::try_from(slot).unwrap_or_default()))
            })
    }

    fn text(&self, id: TextId) -> TextBytes<'_> {
        self.0
            .get(usize::try_from(u32::from(id)).unwrap_or(usize::MAX))
            .map_or([].as_slice(), |(text, _)| text.as_slice())
            .into()
    }
}

impl Intern for LocalWords {
    fn intern(&mut self, text: TextBytes<'_>) -> TextId {
        if let TextLookup::Found(slot) = self.find(text) {
            return slot;
        }
        let slot = TextId::from(u32::try_from(self.0.len()).unwrap_or_default());
        self.0.push((<&[u8]>::from(text).to_vec(), true));
        slot
    }

    fn reserve(&mut self, text: TextBytes<'_>) -> TextId {
        let slot = TextId::from(u32::try_from(self.0.len()).unwrap_or_default());
        self.0.push((<&[u8]>::from(text).to_vec(), false));
        slot
    }

    fn intern_all<B, E>(
        &mut self,
        words: impl IntoIterator<Item = Result<B, E>>,
        mut emit: impl FnMut(TextId),
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        for word in words {
            emit(self.intern(word?.as_ref().into()));
        }
        Ok(())
    }
}
