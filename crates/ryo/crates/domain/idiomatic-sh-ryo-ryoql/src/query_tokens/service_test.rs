//! Quoted, unquoted and partial column references preserve token boundaries.
use super::service::{column_reference, word};
use winnow::{Parser as _, stream::LocatingSlice};

#[test]
fn qualified_names_keep_their_alias_and_borrowed_lexical_boundary() {
    let mut input = LocatingSlice::new(r#"left."column x";"#);
    let column = column_reference
        .parse_next(&mut input)
        .expect("qualified column");
    assert_eq!(column.column.as_ref(), "column x");
    assert_eq!(input.as_ref(), &";");
    let mut invalid = LocatingSlice::new("token.?");
    let col = column_reference
        .parse_next(&mut invalid)
        .expect("valid unqualified prefix");
    assert_eq!(col.column.as_ref(), "token");
    assert_eq!(invalid.as_ref(), &".?");
}

#[test]
fn words_stop_before_multibyte_or_punctuation_and_preserve_case() {
    for (input, expected) in [("A-9_é", "A-9_"), ("root.", "root"), ("_n:", "_n")] {
        let mut cursor = LocatingSlice::new(input);
        assert_eq!(word.parse_next(&mut cursor).expect("word").0, expected);
        assert_eq!(
            cursor.as_ref(),
            &input.get(expected.len()..).expect("ASCII boundary")
        );
    }
}
