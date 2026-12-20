//! Classify direct declaration children on the completed mixed structure.
use super::constants::{SOFT_CAP_PARSE_ITEMS, SOFT_CAP_PARSE_TEXT_BYTES};
use super::types::CssparserScratch;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::Decodings;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{BANG, IMPORTANT};
use crate::domain::syntax::types::{
    self, ColonPresence, Field, Importance, Kind, NamePresence, Word, WordPosition, WordTotal,
};
use crate::domain::tokens::types::Token as Lexeme;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Count, Element, FieldCode, FileColumns, FileSummary, NameText, Position};

/// Reports whether `(bang, word)` forms CSS `!important`.
#[must_use = "discarding the returned value drops computed data"]
fn is_important_pair(bang: Word<'_>, word: Word<'_>) -> Importance {
    let bang_text: &str = bang.spelled.into();
    let word_text: &str = word.decoded.unwrap_or(word.spelled).into();
    if bang.kind == Kind::Token(Lexeme::Delim)
        && bang_text == BANG
        && word.kind == Kind::Token(Lexeme::Ident)
        && word_text.eq_ignore_ascii_case(IMPORTANT)
    {
        Importance::Important
    } else {
        Importance::Regular
    }
}

/// Returns the field role of the `place`-th non-trivia word of a declaration.
#[must_use = "discarding the returned value drops computed data"]
const fn declaration_word_field(
    place: WordPosition,
    word_count: WordTotal,
    name: NamePresence,
    colon: ColonPresence,
    importance: Importance,
) -> Field {
    let value_end = match importance {
        Importance::Important => word_count.0.saturating_sub(2),
        Importance::Regular => word_count.0,
    };
    if place.0 == 0 && matches!(name, NamePresence::Present) {
        Field::Name
    } else if matches!(importance, Importance::Important) && place.0 + 1 == word_count.0 {
        Field::Important
    } else if place.0 >= 2 && place.0 < value_end && matches!(colon, ColonPresence::Present) {
        Field::Value
    } else {
        Field::None
    }
}

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

/// Clears and shrinks all `cssparser`-private reusable buffers back to ordinary capacities after a file.
pub(super) fn reset_buffers(buffers: &mut CssparserScratch) {
    let items_cap = Count::from(SOFT_CAP_PARSE_ITEMS);
    clear_and_shrink(&mut buffers.open, items_cap);
    clear_and_shrink(&mut buffers.path_parts, items_cap);
    clear_and_shrink(&mut buffers.lexemes, items_cap);
    for buf in [
        &mut buffers.error_text.0,
        &mut buffers.url_text.0,
        &mut buffers.resolved_text.0,
        &mut buffers.joined_text.0,
    ] {
        buf.clear();
        if buf.capacity() > SOFT_CAP_PARSE_TEXT_BYTES {
            buf.shrink_to(SOFT_CAP_PARSE_TEXT_BYTES);
        }
    }
}

/// The last two significant children determine whether the declaration ends in !important.
pub(super) fn classify(
    tree: &FileColumns,
    source: ByteSlice<'_>,
    decodings: &Decodings,
    fields: &mut [FieldCode],
) {
    let element = |id| Element::from((tree, id));
    for (index, &kind) in FileSummary::from(tree).kinds.iter().enumerate() {
        if kind != types::kind_bits(Kind::Node(Node::Declaration)) {
            continue;
        }
        let parent = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
        let words = element(parent).children.iter().copied().filter(|&id| {
            !matches!(
                types::kind_of(element(id).kind),
                Kind::Token(Lexeme::Whitespace) | Kind::Extra(Extra::Comment)
            )
        });
        let mut first = words.clone();
        let name = if first
            .next()
            .is_some_and(|id| types::kind_of(element(id).kind) == Kind::Token(Lexeme::Ident))
        {
            NamePresence::Present
        } else {
            NamePresence::Absent
        };
        let colon = if first
            .next()
            .is_some_and(|id| types::kind_of(element(id).kind) == Kind::Token(Lexeme::Colon))
        {
            ColonPresence::Present
        } else {
            ColonPresence::Absent
        };
        let word = |id| {
            let span = element(id).span;
            let decoded = decodings
                .places
                .get(&span)
                .and_then(|range| decodings.text.0.get(range.start.0..range.end.0))
                .map(NameText::from);
            Word {
                kind: types::kind_of(element(id).kind),
                spelled: NameText::from(SymbolText::from((source, span.start, span.end))),
                decoded,
            }
        };
        let mut last = words.clone().rev();
        let importance = match (last.next(), last.next()) {
            (Some(tail), Some(bang)) => is_important_pair(word(bang), word(tail)),
            (None, _) | (Some(_), None) => Importance::Regular,
        };
        let count = WordTotal(words.clone().count());
        for (place, id) in words.enumerate() {
            if let Some(field) =
                fields.get_mut(usize::try_from(u32::from(id)).unwrap_or(usize::MAX))
            {
                *field = FieldCode::from(declaration_word_field(
                    WordPosition(place),
                    count,
                    name,
                    colon,
                    importance,
                ));
            }
        }
    }
}
