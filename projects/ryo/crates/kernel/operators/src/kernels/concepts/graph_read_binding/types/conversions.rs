//! Preserve the supplied key order for alternate graph readers.
use super::GraphKeys;
use crate::kernels::concepts::columns::schema::BoundCursors;
impl<C> From<Vec<C>> for GraphKeys<C> {
    fn from(keys: Vec<C>) -> Self {
        Self(BoundCursors::Wide(keys))
    }
}
