//! TypeScript `pattern_child` rows: the edges of the regular-expression patterns the file carries, in pattern order.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::{Flag, Integer};

/// Reads the `pattern-child` rows of one TypeScript file from its syntax tree.
pub(crate) struct PatternChildItem;

// The engine fills `pattern-child` from the walked file: every element of a pattern under another of its own.
ryo_language::fills! {
    PatternChildItem => ryo_language::PatternChild, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::PatternChild as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(file, KINDS) {
            if PatternsService.nested(file, at) != Flag::Raised {
                continue;
            }
            rows.write(Row {
                parent: FileViewService.node_cell(file, SyntaxReadingService.parent(file, at)),
                child: FileViewService.node_cell(file, at),
                ordinal: Integer::from(i64::from(u32::from(
                    SyntaxReadingService.ordinal_of(file, at),
                ))),
                field: PatternsService.field(file, &mut words, at),
                file: file.file,
            });
        }
    }
}

/// The kinds of the elements of a pattern.
const KINDS: &[Kind] = &[
    Kind::Pattern(PatternNode::Pattern),
    Kind::Pattern(PatternNode::Disjunction),
    Kind::Pattern(PatternNode::Alternative),
    Kind::Pattern(PatternNode::BoundaryAssertion),
    Kind::Pattern(PatternNode::LookAroundAssertion),
    Kind::Pattern(PatternNode::Quantifier),
    Kind::Pattern(PatternNode::Character),
    Kind::Pattern(PatternNode::Dot),
    Kind::Pattern(PatternNode::CharacterClassEscape),
    Kind::Pattern(PatternNode::UnicodePropertyEscape),
    Kind::Pattern(PatternNode::CharacterClass),
    Kind::Pattern(PatternNode::CharacterClassRange),
    Kind::Pattern(PatternNode::ClassStringDisjunction),
    Kind::Pattern(PatternNode::ClassString),
    Kind::Pattern(PatternNode::CapturingGroup),
    Kind::Pattern(PatternNode::IgnoreGroup),
    Kind::Pattern(PatternNode::IndexedReference),
    Kind::Pattern(PatternNode::NamedReference),
];
