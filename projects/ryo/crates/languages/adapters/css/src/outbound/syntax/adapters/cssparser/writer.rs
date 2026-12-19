//! Pure `cssparser` buffer-reset, open-frame closing, and declaration-role classification helpers.
use super::constants::{
    EMPTY, SOFT_CAP_PARSE_DIAGNOSTICS, SOFT_CAP_PARSE_EVENTS, SOFT_CAP_PARSE_ITEMS,
    SOFT_CAP_PARSE_TEXT_BYTES,
};
use super::types::{
    CssparserScratch, DeclPart, HeldOp, OpIndex, OpenClosing, OpenFrame, ParseEvent,
};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TextBuffer, TextIndex, TextRange};
use crate::domain::syntax::constants::{BANG, IMPORTANT};
use crate::domain::syntax::types::{
    ColonPresence, Field, Importance, Kind, NamePresence, Word, WordPosition, WordTotal,
};
use crate::domain::tokens::types::Token as Lexeme;
use ryo_language::Count;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;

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

/// Returns the UTF-8 text of `from..to` in `text`, or empty when out of range / non-UTF-8.
fn spelled_slice(text: ByteSlice<'_>, from: Offset, to: Offset) -> NameText<'_> {
    NameText::from(SymbolText::from((text, from, to)))
}

/// Builds a `Word` view for `part` using `source` and `held_text`.
#[must_use = "discarding the returned value drops computed data"]
fn word_of<'a>(source: ByteSlice<'a>, held_text: &'a TextBuffer, part: DeclPart) -> Word<'a> {
    let spelled = if part.from == Offset::from(0_u32) && part.to == Offset::from(0_u32) {
        NameText::from(EMPTY)
    } else {
        spelled_slice(source, part.from, part.to)
    };
    let decoded = part
        .decoded
        .and_then(|range| held_text.0.get(range.start.0..range.end.0))
        .map(NameText::from);
    Word {
        kind: part.kind,
        spelled,
        decoded,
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

/// Clears replay-phase declaration and URL staging buffers before replaying structural events.
pub(super) fn clear_replay_buffers(buffers: &mut CssparserScratch) {
    buffers.held_ops.clear();
    buffers.decl_parts.clear();
    buffers.decl_roles.clear();
    buffers.path_parts.clear();
    for buf in [
        &mut buffers.held_text.0,
        &mut buffers.url_text.0,
        &mut buffers.resolved_text.0,
        &mut buffers.joined_text.0,
    ] {
        buf.clear();
    }
}

/// Clears and shrinks all `cssparser`-private reusable buffers back to ordinary capacities after a file.
pub(super) fn reset_buffers(buffers: &mut CssparserScratch) {
    let items_cap = Count::from(SOFT_CAP_PARSE_ITEMS);
    clear_and_shrink(&mut buffers.open, items_cap);
    clear_and_shrink(&mut buffers.path_parts, items_cap);
    clear_and_shrink(&mut buffers.held_ops, items_cap);
    clear_and_shrink(&mut buffers.decl_parts, items_cap);
    clear_and_shrink(&mut buffers.decl_roles, items_cap);
    clear_and_shrink(
        &mut buffers.parse_events,
        Count::from(SOFT_CAP_PARSE_EVENTS),
    );
    clear_and_shrink(
        &mut buffers.parse_diagnostics,
        Count::from(SOFT_CAP_PARSE_DIAGNOSTICS),
    );
    for buf in [
        &mut buffers.error_text.0,
        &mut buffers.url_text.0,
        &mut buffers.resolved_text.0,
        &mut buffers.joined_text.0,
        &mut buffers.held_text.0,
    ] {
        buf.clear();
        if buf.capacity() > SOFT_CAP_PARSE_TEXT_BYTES {
            buf.shrink_to(SOFT_CAP_PARSE_TEXT_BYTES);
        }
    }
}

/// Closes open frames down to `mark`, recording `Leave` events and updating `content_end`.
pub(super) fn close_to(
    open: &mut Vec<OpenFrame>,
    parse_events: &mut Vec<ParseEvent>,
    content_end: &mut TextIndex,
    mark: Count,
    at: TextIndex,
) {
    let target_len = usize::from(mark);
    while open.len() > target_len {
        let end = match open.last().map(|each| each.closing) {
            Some(OpenClosing::AtPlace) => at,
            Some(OpenClosing::AtContent) | None => *content_end,
        };
        parse_events.push(ParseEvent::Leave(end));
        let _: Option<OpenFrame> = open.pop();
        *content_end = end;
    }
}

/// Appends a buffered token operation and optional decoded spelling into declaration staging storage.
pub(super) fn buffer_token(
    held_ops: &mut Vec<HeldOp>,
    held_text: &mut TextBuffer,
    kind: Kind,
    from: Offset,
    to: Offset,
    decoded: Option<NameText<'_>>,
) {
    let range = decoded.map(|text| {
        let start_idx = TextIndex(held_text.0.len());
        held_text.0.push_str(<&str>::from(text));
        TextRange {
            start: start_idx,
            end: TextIndex(held_text.0.len()),
        }
    });
    held_ops.push(HeldOp::Token(kind, from, to, range));
}

/// Collects the top-level non-trivia parts of a buffered declaration and assigns their field roles.
pub(super) fn assign_roles(
    source: ByteSlice<'_>,
    held_ops: &[HeldOp],
    held_text: &TextBuffer,
    decl_parts: &mut Vec<DeclPart>,
    decl_roles: &mut Vec<Field>,
) {
    let mut depth = 0_usize;
    decl_parts.clear();
    for (place_idx, op) in held_ops.iter().enumerate() {
        match *op {
            HeldOp::Enter(kind, _) => {
                if depth == 0 {
                    decl_parts.push(DeclPart {
                        place: OpIndex(place_idx),
                        kind,
                        from: Offset::from(0_u32),
                        to: Offset::from(0_u32),
                        decoded: None,
                    });
                }
                depth += 1;
            }
            HeldOp::Leave(_) => depth = depth.saturating_sub(1),
            HeldOp::Token(kind, from, to, decoded) => {
                if depth == 0
                    && !matches!(
                        kind,
                        Kind::Token(Lexeme::Whitespace) | Kind::Extra(Extra::Comment)
                    )
                {
                    decl_parts.push(DeclPart {
                        place: OpIndex(place_idx),
                        kind,
                        from,
                        to,
                        decoded,
                    });
                }
            }
        }
    }
    let word_count = WordTotal(decl_parts.len());
    let name = if decl_parts
        .first()
        .is_some_and(|part| part.kind == Kind::Token(Lexeme::Ident))
    {
        NamePresence::Present
    } else {
        NamePresence::Absent
    };
    let colon = if decl_parts
        .get(1)
        .is_some_and(|part| part.kind == Kind::Token(Lexeme::Colon))
    {
        ColonPresence::Present
    } else {
        ColonPresence::Absent
    };
    let importance = if let [.., bang, word] = decl_parts.as_slice() {
        is_important_pair(
            word_of(source, held_text, *bang),
            word_of(source, held_text, *word),
        )
    } else {
        Importance::Regular
    };
    decl_roles.clear();
    decl_roles.resize(held_ops.len(), Field::None);
    for (word_idx, part) in decl_parts.iter().enumerate() {
        if let Some(slot) = decl_roles.get_mut(part.place.0) {
            *slot =
                declaration_word_field(WordPosition(word_idx), word_count, name, colon, importance);
        }
    }
}
