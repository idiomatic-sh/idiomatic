//! fillers_missing_a_relation: the compiler rejects this.

use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Coverage, Dictionary, FileCompleteness, FileRows,
    FillCompleteness, Fillers, KindBits, NamedRequest, RenderOutcome, RenderRequest,
    SyntaxCompleteness, TableFill, TextCarriage, WalkError, WalkVocabulary,
};

macro_rules! all_but_function_item {
    (function $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => {
        ryo_language::no_filler!($module $($rest)*);
    };
}

macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(all_but_function_item, $module); )* )*
    };
}

struct Missing;

impl Fillers for Missing {
    type File<'f> = ();

    ryo_language::each_relation!(all_but_function);

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(_: ryo_language::Relation) -> Coverage {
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
        request.relations.iter().map(|_| Err(WalkError::Unsupported)).collect()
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

fn main() {}
