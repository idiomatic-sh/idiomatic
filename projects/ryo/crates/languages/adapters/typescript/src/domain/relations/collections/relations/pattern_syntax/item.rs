//! TypeScript `pattern_syntax` rows: every element of the regular-expression patterns the file carries.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `pattern-syntax` rows of one TypeScript file from its syntax tree.
pub(crate) struct PatternSyntaxItem;

// The engine fills `pattern-syntax` from the walked file: every element of every pattern written under a carrier.
ryo_language::fills! {
    PatternSyntaxItem => ryo_language::PatternSyntax, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::PatternSyntax as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(file, KINDS) {
            rows.write(Row {
                id: FileViewService.node_cell(file, at),
                carrier: FileViewService.node_cell(file, PatternsService.carrier(file, at)),
                kind: SyntaxReadingService.kind_symbol(file, &mut words, at),
                text: PatternsService.text(file, &mut words, at),
                value: PatternsService.value(file, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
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
