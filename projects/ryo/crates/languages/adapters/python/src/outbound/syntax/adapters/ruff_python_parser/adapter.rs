//! Parse native source, report frontend diagnostics, and schedule embedded expression writing.

use crate::domain::node::types::WalkBuffers;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{SyntaxSource, WalkOptions};
use crate::settings::parser_settings::value::PythonParserSettings;
use ryo_language::{FileTreeWriter, Position};

/// The `ruff_python_parser` syntax adapter.
#[derive(Debug, Default)]
pub(crate) struct SyntaxRuffPythonParserAdapter<I> {
    /// All native passes share one configured measuring kit.
    pub(super) passes: super::types::RuffPasses<I>,
}

impl<I: ryo_language::Instruments> SyntaxRuffPythonParserAdapter<I> {
    /// Binds the native passes to the provider's settings and measuring kit.
    pub(crate) const fn new(settings: PythonParserSettings, instruments: I) -> Self {
        Self {
            passes: super::types::RuffPasses {
                instruments,
                settings,
                #[cfg(test)]
                file_parses: std::sync::atomic::AtomicUsize::new(0),
            },
        }
    }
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
            .passes
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxRuffPythonParserAdapter.read)
            )));
        let input = super::walk::service::WalkInput {
            settings: self.passes.settings,
            text,
            source_kind: options.source_kind,
            emit_fields: options.emit_fields,
        };
        let walked = self.passes.walked(&input, builder, buffers, on_walked);
        self.passes.instruments.leave(mark, &[]);
        walked
    }
}
