//! Keep source spellings borrowed and append only composed text.
use super::interface::SpellingServicePort;
use super::types::{Names, RustNameStart, RustSpelling};
use crate::domain::syntax::types::Repaired;
use ryo_language::ByteSpan;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::{Instruments, NameText, Offset, PointName};

#[derive(Clone)]
/// Resolve and assemble names for requested relations.
pub(super) struct SpellingService<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I: Instruments> SpellingService<I> {
    /// Measure composite spellings on this worker.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> SpellingServicePort for SpellingService<I> {
    fn begin_name(&self, names: &Names) -> RustNameStart {
        RustNameStart(names.text.0.len())
    }
    fn end_name(&self, names: &Names, from: RustNameStart) -> RustSpelling {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SpellingService.end_name)
            )),
            || RustSpelling::Derived {
                start: from,
                end: RustNameStart(names.text.0.len()),
            },
        )
    }
    fn push_name(&self, names: &mut Names, source: ByteSlice<'_>, name: RustSpelling) {
        match name {
            RustSpelling::Source(span) => self.push_span(names, source, span.start, span.end),
            RustSpelling::Derived { start, end } => names.text.0.extend_from_within(start.0..end.0),
            RustSpelling::Missing => {}
        }
    }
    fn push_span(&self, names: &mut Names, source: ByteSlice<'_>, start: Offset, end: Offset) {
        let source = ValidatedSource::from(source);
        let written = Repaired::from((&source, ByteSpan { start, end }));
        self.push_text(names, NameText::from(written.0.as_ref()));
    }
    fn push_text(&self, names: &mut Names, text: NameText<'_>) {
        names.text.0.push_str(<&str>::from(text));
    }
    fn derived(&self, names: &mut Names, text: NameText<'_>) -> RustSpelling {
        let start = self.begin_name(names);
        self.push_text(names, text);
        self.end_name(names, start)
    }
    fn text_of<'a>(
        &self,
        names: &'a Names,
        source: ByteSlice<'a>,
        name: RustSpelling,
    ) -> SymbolText<'a> {
        match name {
            RustSpelling::Source(span) => SymbolText::from((&ValidatedSource::from(source), span)),
            RustSpelling::Derived { start, end } => names
                .text
                .0
                .get(start.0..end.0)
                .map_or(SymbolText::NoBytes, |text| {
                    SymbolText::Text(NameText::from(text))
                }),
            RustSpelling::Missing => SymbolText::NoBytes,
        }
    }
}
