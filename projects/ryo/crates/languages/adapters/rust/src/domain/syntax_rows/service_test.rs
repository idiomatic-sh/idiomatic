//! Verify actual row spellings, flags and spans against independent source text.
use super::interface::SyntaxRowsServicePort;
use super::service::comment;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::syntax::fixtures::script::table_of;
use ryo_language::{Rows as _, Tree};

type Input = &'static str;
type Value = &'static str;
type Failure = ();

/// A comment with one delimiter pair and a zero-byte body is valid.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("empty_block"),
        word: Word::Succeeds,
        input: || "/**/",
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("line_preserves_spaces"),
        word: Word::Succeeds,
        input: || "//  body ",
        expect: Expect::Value("  body "),
    },
];

/// Resolve the written symbols through the dictionary each operation populated.
fn check(service: &impl SyntaxRowsServicePort) {
    use crate::domain::file_view::types::FileParts;
    use crate::domain::model::types::ReadIndexes;
    use crate::fixtures::contract::{Collect, QuietKit};
    use crate::outbound::syntax::fixtures::script::with_error;
    use ryo_language::{
        ByteSlice, Dictionaries as _, DictionaryFactory, FileId, FrozenDictionary, Lookup as _,
        Relation, TextId,
    };

    for (raw, body, doc) in [
        ("////", "//", false),
        ("/*** plain */", "** plain ", false),
        ("/**/", "", false),
        ("/*!inner*/", "inner", true),
        ("//!module", "module", true),
        ("///outer", "outer", true),
        ("/**open", "open", true),
        ("/*open", "open", false),
    ] {
        // A nested source file must not duplicate the diagnostic on the outer root.
        let piece = with_error(
            crate::scripted_tree!(SourceFile { Comment(raw), SourceFile {} }),
            "invalid item",
        );
        let (elements, mut symbols, text) = table_of(&piece);
        let mut file = FileParts {
            tree: Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            },
            symbols: &mut symbols,
            model: &mut ReadIndexes::default(),
        };
        let mut words = DictionaryFactory::new(QuietKit).layer(&FrozenDictionary::default());
        let mut rows = Collect::default();
        assert_eq!(
            service
                .comment_rows((&mut file).into(), &mut words)
                .inspect(|row| rows.write(*row))
                .count(),
            1
        );
        assert_eq!(
            service
                .syntax_error_rows(file, &mut words)
                .inspect(|row| rows.write(*row))
                .count(),
            1
        );
        let spelling = |id: u64| {
            <&[u8]>::from(words.text(TextId::from(u32::try_from(id).expect("symbol id"))))
        };
        let [comment]: [Vec<u64>; 1] = rows
            .by_relation
            .remove(&Relation::Comment)
            .expect("comment rows")
            .try_into()
            .expect("one comment");
        let [id, value, file_id, span, flag]: [u64; 5] =
            comment.as_slice().try_into().expect("comment row");
        assert_eq!(spelling(value), body.as_bytes(), "{raw}");
        let end = u64::try_from(raw.len()).expect("comment size");
        assert_eq!(
            (id, file_id, span, flag),
            (1, 0, end, u64::from(doc)),
            "{raw}"
        );
        let [diagnostic]: [Vec<u64>; 1] = rows
            .by_relation
            .remove(&Relation::SyntaxError)
            .expect("diagnostic rows")
            .try_into()
            .expect("one diagnostic");
        let [node, message, phase, impact, code, source, location]: [u64; 7] =
            diagnostic.as_slice().try_into().expect("diagnostic row");
        assert_eq!(
            (node, source, location),
            (1 << 31_u32, 0, (end << 32_u32) | end)
        );
        assert_eq!(spelling(message), b"invalid item");
        assert_eq!(spelling(phase), b"parse");
        assert_eq!(spelling(impact), b"incomplete");
        assert_eq!(spelling(code), b"unspecified");
    }
}

#[test]
fn succeeds() {
    use crate::fixtures::contract::QuietKit;
    check(&super::factory::new(
        QuietKit,
        crate::factory::file_view(QuietKit, ryo_language::ElementReadsService),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
    ));
    run(CASES, Word::Succeeds, |input| {
        Ok(<&str>::from(
            comment(ryo_language::NameText::from(input)).text,
        ))
    });
}
