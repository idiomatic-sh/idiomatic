//! The `model` service: looks up settled document sections by heading position.
use super::interface::ModelServicePort;
use super::types::{HeadingScope, Scoped, Sections};
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// Model operations for the current worker.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I> {
    /// Worker instrumentation.
    instruments: I,
}

impl<I: Instruments> ModelService<I> {
    /// Retain the selected inputs across files.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ModelServicePort for ModelService<I> {
    fn visit_scopes<'a>(
        &'a self,
        sections: &'a Sections,
        roots: &'a [Position],
        headings: &'a [Position],
    ) -> impl Iterator<Item = HeadingScope> + 'a {
        let documents = roots.iter().copied().map(|root| HeadingScope {
            id: root,
            scope: Scoped::Document,
        });
        let sections = headings.iter().copied().map(move |heading| {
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
            HeadingScope { id: heading, scope }
        });
        self.instruments.measure_pulls(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModelService.visit_scopes)
            )),
            documents.chain(sections),
        )
    }
}
