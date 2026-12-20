//! Whether a file is read as TypeScript or as JavaScript, from the syntax flag its `Program` holds: Oxc's source type, which
//! oxlint's JavaScript-only rules test (`is_typescript`).
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::language::constants::TYPESCRIPT_SYNTAX;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::TYPESCRIPT_SYNTAX_FLAG;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::SyntaxFlag;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::CompilerFeature;
use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::RelationsItem;

/// Reads the `compiler-feature` row of one TypeScript or JavaScript file: `typescript.syntax`, raised for TypeScript.
pub(super) struct CompilerFeatureItem<I, V, S> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
}

impl<I, V, S> CompilerFeatureItem<I, V, S> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V, syntax: S) -> Self {
        Self {
            instruments,
            views,
            syntax,
        }
    }
}

// The engine fills `compiler-feature` from the walked file: every row of the file, once.
ryo_language::fills! {
    CompilerFeatureItem<I, V: FileViewServicePort<Instruments = I>, S: SyntaxReadingServicePort<Instruments = I>> => CompilerFeature,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        /// One row of the relation.
        type Row = <CompilerFeature as RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = owner.syntax.word_sink(words, &mut word_buf);
        for at in owner.views.of_kinds(file, &[Kind::Node(Node::Program)]) {
            // The adapter writes the flag on every `Program` it reads.
            let crate::domain::syntax_reading::types::ElementProperty::Recorded(flag) =
                owner.syntax.property_of(file, at, TYPESCRIPT_SYNTAX_FLAG)
            else {
                continue;
            };
            rows.write(Row {
                file: file.file,
                feature: owner.syntax.derived(&mut words, NameText::from(TYPESCRIPT_SYNTAX)),
                enabled: Flag::from(SyntaxFlag(flag)),
            });
        }
    }
}
