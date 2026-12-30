//! Unit tests for vocabulary grammar closure schemas.

use super::schema::{BuiltGrammarClosure, ClosureRowSpec, LeafClosureSpec};
use super::types::KindRange;
use crate::{GrammarClosure, KindBits};

#[test]
fn walk_vocabulary_builds_grammar_closure_rows() {
    let lexical = KindRange {
        start: KindBits(10),
        end: KindBits(13),
    };
    let row = BuiltGrammarClosure::from(ClosureRowSpec {
        root: KindBits(1),
        children: &[KindBits(2), KindBits(3)],
        descendants: &[KindBits(2), KindBits(3), KindBits(4)],
        lexical,
    })
    .0;
    assert_eq!(
        row,
        GrammarClosure {
            root: 1,
            children: vec![2, 3, 10, 11, 12],
            descendants: vec![2, 3, 4, 10, 11, 12],
        }
    );
    let leaf = BuiltGrammarClosure::from(LeafClosureSpec {
        root: KindBits(5),
        lexical,
    })
    .0;
    assert_eq!(
        leaf,
        GrammarClosure {
            root: 5,
            children: vec![10, 11, 12],
            descendants: vec![10, 11, 12],
        }
    );
}
