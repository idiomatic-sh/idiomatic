//! The `token_links` service's cases: the name each kind of link is stated by.

use super::interface::TokenLinks as _;
use super::types::LinkKind;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::layout_facts::interface::LayoutFacts as _;

/// Every kind, in order.
type Input = ();
/// The names, joined by `|`.
type Value = &'static str;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("each_kind_of_link_has_its_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("next-token|matching-delimiter|enclosing-delimiter"),
}];

fn subject((): Input) -> &'static str {
    let names: Vec<&str> = [LinkKind::Next, LinkKind::Matching, LinkKind::Enclosing]
        .into_iter()
        .map(|kind| {
            <&str>::from(
                crate::composition::layout_facts(
                    crate::domain::model_names::service::ModelNamesService,
                    crate::fixtures::contract::QuietKit,
                )
                .links()
                .link_kind(kind),
            )
        })
        .collect();
    Box::leak(names.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    projected_link();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// The first native token of f(x) spans only the function name.
fn projected_link() {
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{
        Cells as _, Dictionaries as _, Intern as _, Offset, Position, TreeRead as _,
    };
    let layout = crate::composition::layout_facts(
        crate::domain::model_names::service::ModelNamesService,
        QuietKit,
    );
    crate::fixtures::syntax_files::with_file("f(x)\n", &mut |file| {
        let first = u32::try_from(usize::from(file.table.node_count())).expect("small fixture");
        let source = Position::from(first);
        let target = Position::from(first + 1);
        let mut words = ryo_language::DictionaryFactory::new(QuietKit)
            .layer(&ryo_language::FrozenDictionary::default());
        let row = layout.links().link_row(
            file,
            &mut words,
            &mut crate::domain::model_names::types::FixedWords::default(),
            super::types::TokenLink {
                source,
                target,
                kind: LinkKind::Next,
            },
        );
        assert_eq!(
            row.source,
            ryo_language::CellsService.node_id(file.file, source)
        );
        assert_eq!(
            row.target,
            ryo_language::CellsService.node_id(file.file, target)
        );
        assert_eq!(row.file, file.file);
        assert_eq!(
            row.span,
            ryo_language::ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(1_u32)
            }
        );
        assert_eq!(
            u32::from(row.link_kind),
            u32::from(words.intern(ryo_language::TextBytes::from(b"next-token".as_slice())))
        );
    });
}
