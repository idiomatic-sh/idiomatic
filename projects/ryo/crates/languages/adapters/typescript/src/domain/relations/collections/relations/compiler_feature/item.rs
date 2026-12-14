//! Whether a file is read as TypeScript or as JavaScript, from the syntax flag its `Program` holds: Oxc's source type, which
//! oxlint's JavaScript-only rules test (`is_typescript`).

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::language::constants::TYPESCRIPT_SYNTAX;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::TYPESCRIPT_SYNTAX_FLAG;
use crate::domain::syntax::service::syntax_flag;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::NameText;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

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
impl<I, V, S> FillItem for CompilerFeatureItem<I, V, S>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::CompilerFeature;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method CompilerFeatureItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::CompilerFeature as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(file, &[Kind::Node(Node::Program)]) {
                // The adapter writes the flag on every `Program` it reads.
                let Some(flag) = self.syntax.property_of(file, at, TYPESCRIPT_SYNTAX_FLAG) else {
                    continue;
                };
                rows.write(Row {
                    file: file.file,
                    feature: self.syntax.derived(&mut words, NameText::from(TYPESCRIPT_SYNTAX)),
                    enabled: syntax_flag(flag),
                });
            }
        }
    }
}
