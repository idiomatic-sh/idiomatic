//! key_clause_on_an_undeclared_column: the compiler rejects this.

use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Column, Coverage, FileCompleteness, FillCompleteness, Fillers,
    KindBits, Relation, SyntaxCompleteness, TextCarriage, TokenLink, TokenLinkColumn,
    WalkVocabulary,
};

struct BadKeyWalk;

impl Fillers for BadKeyWalk {
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(_: Relation) -> Coverage {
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

    fn notes(_: &mut Self::File<'_>, _: &ryo_language::FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

    fn spells(_: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

struct BadKeyItem;

ryo_language::fills! {
    BadKeyItem => TokenLink, walk(BadKeyWalk) |_file, _words, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::LinkKind)) |_file, _words, _key, _rows| {}
}

fn main() {}
