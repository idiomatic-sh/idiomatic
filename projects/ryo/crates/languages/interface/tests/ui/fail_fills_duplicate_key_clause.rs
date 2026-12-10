//! fills_duplicate_key_clause: the compiler rejects this.

use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Column, Coverage, Dictionary, FileCompleteness, FileRows,
    FillCompleteness, Fillers, KindBits, NamedRequest, Relation, RenderOutcome, RenderRequest,
    SyntaxCompleteness, TableFill, TextCarriage, TokenLink, TokenLinkColumn, WalkError,
    WalkVocabulary,
};

struct DuplicateKeyWalk;

impl Fillers for DuplicateKeyWalk {
    type File<'f> = ();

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

    fn fills_are_complete(_: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(_: &mut Self::File<'_>, _: &ryo_language::FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

    fn render(
        _: &mut Self::File<'_>,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(_: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

struct DuplicateKeyItem;

ryo_language::fills! {
    DuplicateKeyItem => TokenLink, walk(DuplicateKeyWalk) |_file, _words, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::Source)) |_file, _words, _key, _rows| {}
    key(Column::TokenLink(TokenLinkColumn::Source)) |_file, _words, _key, _rows| {}
}

fn main() {}
