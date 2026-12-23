//! Zero is a live handle and a valid lexeme offset.
use super::schema::{NodeLookup, SyntaxToken, TokenLookup, TreeWork};
use crate::walk::concepts::{
    syntax_stream::schema::FileAnalysis, syntax_visit::schema::SiblingSignificance,
};
use crate::{ByteSpan, KindBits, Offset};

#[test]
fn zero_is_distinct_from_absence() {
    assert_ne!(NodeLookup::Found(0_usize), NodeLookup::Missing);
    let token = SyntaxToken {
        kind: KindBits(0),
        span: ByteSpan {
            start: Offset(0),
            end: Offset(1),
        },
        significance: SiblingSignificance::Significant,
    };
    assert_ne!(TokenLookup::Found(token), TokenLookup::Missing);
}

#[test]
fn a_fresh_parse_has_no_lazy_work() {
    assert_eq!(
        TreeWork::default(),
        TreeWork {
            analysis: FileAnalysis::Syntax,
            tokens_scanned: 0,
            facts_queried: 0
        }
    );
}
