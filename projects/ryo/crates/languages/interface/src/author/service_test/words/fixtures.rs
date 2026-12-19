//! Private codecs serializing relation `Value`, `CellKind`, and `NamePlace` into `NoteWord` slices.

use crate::author::concepts::symbol_table::types::NoteWord;
use ryo_relations::{
    cells::types::{
        FileId, Flag, Integer, Name, NamePlace, NodeId, Origin, PlaceNumber, TextHash, Value,
        WorkerNumber,
    },
    terms::types::Symbol,
};
use ryo_table::table::types::{ByteSpan, CellKind, Half, Offset};

/// Maps a `CellKind` to its stable numeric tag word.
fn kind_word(kind: CellKind) -> NoteWord {
    NoteWord::from(match kind {
        CellKind::Node => 0_u64,
        CellKind::Symbol => 1_u64,
        CellKind::File => 2_u64,
        CellKind::Span => 3_u64,
        CellKind::Number => 4_u64,
        CellKind::Flag => 5_u64,
    })
}

/// Decodes a numeric tag word back into its `CellKind`.
fn kind_from_word(word: NoteWord) -> Option<CellKind> {
    [
        CellKind::Node,
        CellKind::Symbol,
        CellKind::File,
        CellKind::Span,
        CellKind::Number,
        CellKind::Flag,
    ]
    .into_iter()
    .find(|kind| kind_word(*kind) == word)
}

/// Appends one `CellKind` tag word to `out`.
pub(super) fn encode_kind(kind: CellKind, out: &mut Vec<NoteWord>) {
    out.push(kind_word(kind));
}

/// Reads the next `CellKind` tag word from `words`.
pub(super) fn decode_kind(words: &mut impl Iterator<Item = NoteWord>) -> Option<CellKind> {
    kind_from_word(words.next()?)
}

/// Encodes one tagged `Value` into `out` (two or three `NoteWord`s).
pub(super) fn encode_value(value: Value, out: &mut Vec<NoteWord>) {
    match value {
        Value::Node(node) => out.extend([NoteWord::from(0_u64), NoteWord::from(u64::from(node))]),
        Value::Symbol(symbol) => out.extend([
            NoteWord::from(1_u64),
            NoteWord::from(u64::from(u32::from(symbol))),
        ]),
        Value::Name(name) => out.extend([
            NoteWord::from(2_u64),
            NoteWord::from(u64::from(name.hash)),
            NoteWord::from(u64::from(u32::from(name.place))),
        ]),
        Value::File(file) => out.extend([
            NoteWord::from(3_u64),
            NoteWord::from(u64::from(u32::from(file))),
        ]),
        Value::Span(span) => out.extend([
            NoteWord::from(4_u64),
            NoteWord::from(
                (u64::from(u32::from(span.start)) << 32_u32) | u64::from(u32::from(span.end)),
            ),
        ]),
        Value::Number(number) => out.extend([
            NoteWord::from(5_u64),
            NoteWord::from(i64::from(number).cast_unsigned()),
        ]),
        Value::Flag(flag) => out.extend([
            NoteWord::from(6_u64),
            NoteWord::from(u64::from(flag == Flag::Raised)),
        ]),
    }
}

/// Extracts the low 32 bits of a `NoteWord`.
fn low(word: NoteWord) -> Half {
    Half::from(u32::try_from(u64::from(word) & 0xffff_ffff_u64).unwrap_or(u32::MAX))
}

/// Extracts the high 32 bits of a `NoteWord`.
fn high(word: NoteWord) -> Half {
    Half::from(u32::try_from(u64::from(word) >> 32_u32).unwrap_or(u32::MAX))
}

/// Decodes one tagged `Value` from `words`.
pub(super) fn decode_value(words: &mut impl Iterator<Item = NoteWord>) -> Option<Value> {
    let mut next = || words.next();
    Some(match u64::from(next()?) {
        0_u64 => Value::Node(NodeId::from(u64::from(next()?))),
        1_u64 => Value::Symbol(Symbol::from(u32::from(low(next()?)))),
        2_u64 => {
            let hash = TextHash::from(u64::from(next()?));
            let place = PlaceNumber::from(u32::from(low(next()?)));
            Value::Name(Name { hash, place })
        }
        3_u64 => Value::File(FileId::from(u32::from(low(next()?)))),
        4_u64 => {
            let span = next()?;
            Value::Span(ByteSpan {
                start: Offset::from(u32::from(high(span))),
                end: Offset::from(u32::from(low(span))),
            })
        }
        5_u64 => Value::Number(Integer::from(u64::from(next()?).cast_signed())),
        6_u64 => Value::Flag(if u64::from(next()?) == 0_u64 {
            Flag::Lowered
        } else {
            Flag::Raised
        }),
        _ => return None,
    })
}

/// Encodes a slice of `NamePlace` entries prefixed by their count into `out`.
pub(super) fn encode_places(places: &[NamePlace], out: &mut Vec<NoteWord>) {
    out.push(NoteWord::from(u64::try_from(places.len()).unwrap_or(0_u64)));
    for place in places {
        let origin = match place.origin {
            Origin::Source => 0_u64,
            Origin::Derived(worker) => u64::from(u32::from(worker)) + 1_u64,
        };
        out.extend([
            NoteWord::from((u64::from(u32::from(place.file)) << 32_u32) | origin),
            NoteWord::from(
                (u64::from(u32::from(place.start)) << 32_u32) | u64::from(u32::from(place.end)),
            ),
        ]);
    }
}

/// Decodes `NamePlace` entries written by `encode_places` onto `into`.
pub(super) fn decode_places(
    words: &mut impl Iterator<Item = NoteWord>,
    into: &mut Vec<NamePlace>,
) -> Option<()> {
    let count = u64::from(words.next()?);
    for _ in 0_u64..count {
        let place = words.next()?;
        let span = words.next()?;
        let origin = match u32::from(low(place)) {
            0_u32 => Origin::Source,
            worker => Origin::Derived(WorkerNumber::from(worker - 1_u32)),
        };
        into.push(NamePlace {
            origin,
            file: FileId::from(u32::from(high(place))),
            start: Offset::from(u32::from(high(span))),
            end: Offset::from(u32::from(low(span))),
        });
    }
    Some(())
}
