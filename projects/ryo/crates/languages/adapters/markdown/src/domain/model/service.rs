//! The `model` service: looks up settled document sections by heading position.

use super::interface::ModelServicePort;
use super::types::{Scoped, Sections};
use ryo_language::{PointName, Position};

/// Model operations for the current worker.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I> {
    /// Worker instrumentation.
    instruments: I,
}

impl<I: ryo_language::Instruments> ModelService<I> {
    /// Retain the selected inputs across files.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ModelServicePort for ModelService<I> {
    fn visit_scopes<Output>(
        &self,
        sections: &Sections,
        roots: &[Position],
        headings: &[Position],
        output: &mut Output,
        mut visit: impl FnMut(&mut Output, Position, Scoped),
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModelService.visit_scopes)
        )));
        for &root in roots {
            visit(output, root, Scoped::Document);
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
            visit(output, heading, scope);
        }
        self.instruments.leave(start, &[]);
    }
}
