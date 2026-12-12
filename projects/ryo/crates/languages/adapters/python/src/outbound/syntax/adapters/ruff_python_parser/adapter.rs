//! Parse native source, report frontend diagnostics, and schedule embedded expression writing.

use crate::domain::node::types::WalkBuffers;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{SyntaxSource, WalkOptions};
use crate::settings::parser_settings::value::PythonParserSettings;
use ryo_language::{FileTreeWriter, Position};

/// The `ruff_python_parser` syntax adapter.
#[derive(Debug, Default)]
pub(crate) struct SyntaxRuffPythonParserAdapter<I> {
    /// The instrument kit supplied by the language composition root.
    pub(crate) instruments: I,
    /// The settings the factory injects: the target version the parser reads under.
    pub(crate) settings: PythonParserSettings,
    /// Actual whole-file parses, observed per adapter only in tests.
    #[cfg(test)]
    pub(crate) file_parses: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl<I: ryo_language::Instruments> SyntaxPort for SyntaxRuffPythonParserAdapter<I> {
    fn read(
        &self,
        text: SyntaxSource<'_>,
        options: WalkOptions,
        builder: &mut FileTreeWriter<'_>,
        buffers: WalkBuffers,
        on_walked: &mut impl FnMut(crate::domain::node::types::Walked<'_, '_, '_>, &mut Vec<Position>),
    ) -> WalkBuffers {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxRuffPythonParserAdapter.read)
            )));
        #[cfg(test)]
        let _previous = self
            .file_parses
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let input = super::walk::service::WalkInput {
            settings: self.settings,
            text,
            source_kind: options.source_kind,
            emit_fields: options.emit_fields,
        };
        let walked = super::walk::service::walked(&input, builder, buffers, on_walked);
        self.instruments.leave(mark, &[]);
        walked
    }
}
