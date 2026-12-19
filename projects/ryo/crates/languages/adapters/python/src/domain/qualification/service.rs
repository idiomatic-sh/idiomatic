//! Emit the versioned names of the builtin catalog.
use super::interface::QualificationServicePort;
use super::types::Builtin;
use ryo_language::Instruments;
use ryo_language::PointName;

/// The worker's measured projection of the qualification vocabulary.
pub(super) struct QualificationService<I> {
    /// Sorted builtin names and their introduction versions.
    builtins: &'static [Builtin],
    /// Recorder selected at worker construction.
    instruments: I,
}

impl<I: Instruments> QualificationService<I> {
    /// Bind the selected recorder for this worker.
    pub(super) const fn new(builtins: &'static [Builtin], instruments: I) -> Self {
        Self {
            builtins,
            instruments,
        }
    }
}

impl<I: Instruments> QualificationServicePort for QualificationService<I> {
    fn builtin_rows(&self, rows: &mut impl Extend<Builtin>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuiltinWriter.builtin_rows)
        )));
        rows.extend(self.builtins.iter().copied());
        self.instruments.leave(mark, &[]);
    }
}
