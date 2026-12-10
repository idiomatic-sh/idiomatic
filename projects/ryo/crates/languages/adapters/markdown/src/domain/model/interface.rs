//! Contract for querying settled document sections.

use super::types::{Section, Sections};
use ryo_language::Position;

/// Operations over settled heading-opened sections.
pub(crate) trait Model {
    /// Returns the section opened by `heading`, if any.
    fn opened_by(&self, sections: &Sections, heading: Position) -> Option<Section>;
}
