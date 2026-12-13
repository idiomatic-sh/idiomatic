//! Whether a file is read as TypeScript or as JavaScript, from the syntax flag its `Program` holds: Oxc's source type, which
//! oxlint's JavaScript-only rules test (`is_typescript`).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::language::constants::TYPESCRIPT_SYNTAX;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::FeatureReaders;
use crate::domain::syntax::constants::TYPESCRIPT_SYNTAX_FLAG;
use crate::domain::syntax::interface::SyntaxFlags as _;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use ryo_language::NameText;

/// Reads the `compiler-feature` row of one TypeScript or JavaScript file: `typescript.syntax`, raised for TypeScript.
pub(crate) struct CompilerFeatureItem<I>(core::marker::PhantomData<I>);

// The engine fills `compiler-feature` from the walked file: every row of the file, once.
ryo_language::fills! {
    CompilerFeatureItem<I> => ryo_language::CompilerFeature, file('f, TypeScriptFile<'f, I>)
    readers(readers: FeatureReaders) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::CompilerFeature as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = readers.syntax().word_sink(words, &mut word_buf);
        for at in readers.views().of_kinds(file, &[Kind::Node(Node::Program)]) {
            // The adapter writes the flag on every `Program` it reads.
            let Some(flag) = readers.syntax().property_of(file, at, TYPESCRIPT_SYNTAX_FLAG) else {
                continue;
            };
            rows.write(Row {
                file: file.file,
                feature: readers.syntax().derived(&mut words, NameText::from(TYPESCRIPT_SYNTAX)),
                enabled: readers.flags().syntax_flag(flag),
            });
        }
    }
}
