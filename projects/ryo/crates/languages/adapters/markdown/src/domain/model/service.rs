//! The `model` service: looks up settled document sections by heading position.

use super::interface::Model;
use super::types::{Section, Sections};
use ryo_language::Position;

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn opened_by(&self, sections: &Sections, heading: Position) -> Option<Section> {
        match sections
            .0
            .binary_search_by_key(&heading, |section| section.heading)
        {
            Ok(place) => sections.0.get(place).copied(),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;
