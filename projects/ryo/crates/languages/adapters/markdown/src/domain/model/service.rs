//! The `model` service: looks up settled document sections by heading position.

use super::interface::Model;
use super::types::{Scoped, Sections};
use ryo_language::{Instruments, PointName, Position};

/// Scope reader bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct ModelService<'i, I> {
    /// The provider's instrumentation kit.
    instruments: &'i I,
}

impl<'i, I> ModelService<'i, I> {
    /// Borrow the kit for one document.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Model for ModelService<'_, I> {
    fn visit_scopes(
        &self,
        sections: &Sections,
        roots: &[Position],
        headings: &[Position],
        mut visit: impl FnMut(Position, Scoped),
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModelService.visit_scopes)
        )));
        for &root in roots {
            visit(root, Scoped::Document);
        }
        for &heading in headings {
            let scope = match sections
                .0
                .binary_search_by_key(&heading, |section| section.heading)
            {
                Ok(place) => sections
                    .0
                    .get(place)
                    .copied()
                    .map_or(Scoped::Nothing, Scoped::Section),
                Err(_) => Scoped::Nothing,
            };
            visit(heading, scope);
        }
        self.instruments.leave(start, &[]);
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;
