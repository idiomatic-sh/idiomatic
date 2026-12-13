//! key_clause_on_an_undeclared_column: the compiler rejects this.

use ryo_language::{
    AbsenceCause, Column, Coverage, FileCompleteness, FillCompleteness, Fillers, KindBits,
    Relation, SyntaxCompleteness, TextCarriage, TokenLink, TokenLinkColumn, WalkVocabulary,
};

struct BadKeyWalk;

impl Fillers for BadKeyWalk {
    type Instruments = instrumentation::Off;
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer { &ryo_language::NoSyntaxRenderer }

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

struct BadKeyItem;

ryo_language::fills! {
    BadKeyItem => TokenLink, walk(BadKeyWalk) |_file, _words, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::LinkKind)) |_file, _words, _key, _rows| {}
}

fn main() {}
