//! Place source byte offsets in a file.

use super::types::{Place, PlaceBytes};
use ryo_table::table::types::Offset;

/// Place source byte offsets in a file.
pub trait LocateServicePort: Clone + Send + Sync + 'static {
    /// The line and character column of an offset in the file's bytes, or `Missing` past the end.
    ///
    /// ```
    /// # use ryo_tree::{trees::interface::TreesServicePort as _, locate::interface::LocateServicePort as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let mut locator=ryo_tree::factory::new(instrumentation::Off,ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup()).locate();
    /// let answer=locator.place_of((&b"a\nb"[..]).into(),2.into());
    /// assert_eq!(answer,ryo_tree::locate::types::Place::At {line:2.into(),column:1.into()});
    /// ```
    fn place_of(&mut self, bytes: PlaceBytes<'_>, at: Offset) -> Place;
    /// Clears the line starts for the next file and keeps the allocation; the answers equal a fresh value's.
    ///
    /// ```
    /// # use ryo_tree::{trees::interface::TreesServicePort as _, locate::interface::LocateServicePort as _};
    /// # use ryo_table::table::interface::TableServicePort as _;
    /// # let mut locator=ryo_tree::factory::new(instrumentation::Off,ryo_table::factory::new(instrumentation::Off,ryo_table::row_lookup::types::IndexSpare::default()).row_lookup()).locate();
    /// let first=locator.place_of((&b"a\nb"[..]).into(),2.into());
    /// locator.next_file();
    /// let next=locator.place_of((&b"abc"[..]).into(),2.into());
    /// assert_ne!(first,next);
    /// ```
    fn next_file(&mut self);
}
