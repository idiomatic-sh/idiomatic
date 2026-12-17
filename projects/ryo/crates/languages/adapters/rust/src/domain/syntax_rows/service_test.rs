//! Verify actual row spellings, flags and spans against independent source text.
use super::interface::SyntaxRowsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::FileParts;
use crate::domain::model::types::ReadIndexes;
use crate::fixtures::contract::{Collect, QuietKit};
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as _;
use ryo_language::Relation;
use ryo_language::RowsServicePort as _;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::types::ByteSlice;
use std::borrow::Cow;

type Input = &'static str;
type Value = Cow<'static, [u8]>;
type Failure = ();

/// A comment with one delimiter pair and a zero-byte body is valid.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("empty_block"),
        word: Word::Succeeds,
        input: || "/**/",
        expect: Expect::Value(Value::Borrowed(b"")),
    },
    Case {
        name: CaseName("line_preserves_spaces"),
        word: Word::Succeeds,
        input: || "//  body ",
        expect: Expect::Value(Value::Borrowed(b"  body ")),
    },
];

/// Resolve the written symbols through the dictionary each operation populated.
fn check(service: &impl SyntaxRowsServicePort) {
    let empty = crate::scripted_tree!(SourceFile {});
    let (empty_elements, mut empty_symbols, empty_text) = script::table_of(&empty);
    let mut empty_file = FileParts {
        tree: Tree {
            elements: &empty_elements,
            source: ByteSlice::from(empty_text.as_bytes()),
            file: FileId::from(0_u32),
        },
        symbols: &mut empty_symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut empty_words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    assert_eq!(
        service
            .comment_rows((&mut empty_file).into(), &mut empty_words)
            .collect::<Vec<_>>(),
        []
    );
    assert_eq!(
        service
            .syntax_error_rows(empty_file, &mut empty_words)
            .collect::<Vec<_>>(),
        []
    );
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
        let piece = script::with_error(
            crate::scripted_tree!(SourceFile { Comment(raw), SourceFile {} }),
            "invalid item",
        );
        let (elements, mut symbols, text) = script::table_of(&piece);
        let mut file = FileParts {
            tree: Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            },
            symbols: &mut symbols,
            model: &mut ReadIndexes::default(),
        };
        let mut words =
            ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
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
        let spelling = |id: u64| &words[TextId::from(u32::try_from(id).expect("symbol id"))];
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

/// Read a comment through the same production port that fills the relation.
fn subject(raw: Input) -> Value {
    let piece = crate::scripted_tree!(SourceFile { Comment(raw) });
    let (elements, mut symbols, text) = script::table_of(&piece);
    let file = FileParts {
        tree: Tree {
            elements: &elements,
            source: ByteSlice::from(text.as_bytes()),
            file: FileId::from(0_u32),
        },
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words =
        ryo_provider_fixtures::dictionaries(QuietKit).layer(&FrozenDictionary::default());
    let mut rows = Collect::default();
    let service = super::factory::new(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    );
    for row in service.comment_rows(file, &mut words) {
        rows.write(row);
    }
    let [comment] = rows.by_relation[&Relation::Comment].as_slice() else {
        panic!("expected one comment")
    };
    let id = TextId::from(u32::try_from(comment[1]).expect("comment symbol"));
    Value::Owned(<&[u8]>::from(TextBytes::from(&words[id])).to_vec())
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
