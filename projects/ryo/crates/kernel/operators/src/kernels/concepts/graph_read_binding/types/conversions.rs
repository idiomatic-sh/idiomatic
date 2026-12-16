//! Preserve the supplied key order for alternate graph readers.
use super::GraphKeys;
use crate::kernels::concepts::columns::schema::BoundCursors;
impl<C> AsRef<[C]> for GraphKeys<C> {
    fn as_ref(&self) -> &[C] {
        self.0.as_ref()
    }
}
impl<C> From<Vec<C>> for GraphKeys<C> {
    fn from(keys: Vec<C>) -> Self {
        Self(BoundCursors::Wide(keys))
    }
}
