//! fills_duplicate_key_clause: the compiler rejects this.

use ryo_language::{
    AbsenceCause, Column, Coverage, FileCompleteness, FillCompleteness, Fillers, KindBits,
    Relation, SyntaxCompleteness, TextCarriage, TokenLink, TokenLinkColumn, WalkVocabulary,
};

struct DuplicateKeyWalk;

impl Fillers for DuplicateKeyWalk {
    type Instruments = instrumentation::Off;
    fn instruments(&self) -> &Self::Instruments { &instrumentation::Off }
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

struct DuplicateKeyItem<I> { instruments: I }

ryo_language::fills! {
    DuplicateKeyItem<I> => TokenLink, file<'f>(<DuplicateKeyWalk as ryo_language::Fillers>::File<'f>) |_file, _words, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::Source)) |_file, _words, _key, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::Source)) |_file, _words, _key, _rows| {}
}

fn main() {}
