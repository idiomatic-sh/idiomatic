//! Unit cases for `BindingsService`.
use super::interface::BindingsServicePort;
use super::types::Definition;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::{BoundName, WordBuffer};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use ryo_language::DeclarationKind;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreesServicePort as FileTrees;

type Input = usize;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_candidate_is_unique"),
        word: Word::Succeeds,
        input: || 1_usize,
        expect: Expect::Value("unique"),
    },
    Case {
        name: CaseName("multiple_candidates_are_alternative"),
        word: Word::Succeeds,
        input: || 2_usize,
        expect: Expect::Value("alternative"),
    },
];

fn subject(service: &impl BindingsServicePort, count: usize) -> &'static str {
    let candidates: Vec<BoundName> = (0..count)
        .map(|idx| BoundName {
            start: Offset::from(u32::try_from(idx).unwrap_or(0_u32)),
            at: Position::from(0_u32),
            redeclares: None,
        })
        .collect();
    let mut dict = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    let sym = service.certainty(&mut sink, &candidates);
    let word = Option::<NameText<'_>>::from(syntax.text_of(&sink, sym)).map(<&str>::from);
    if word == Some("unique") {
        "unique"
    } else {
        "alternative"
    }
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let scopes =
        crate::domain::scopes::factory::new(QuietKit, views.clone(), syntax.clone(), names.clone());
    check(&super::factory::new(
        QuietKit,
        syntax.clone(),
        names.clone(),
        scopes.clone(),
    ));
    let service = super::factory::new(QuietKit, syntax, names, scopes);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Index both declarations and resolve the type reference without rebuilding.
fn check(service: &impl BindingsServicePort) {
    let (mut sample, semantics) = fixture::linked_type();
    let mut input = sample.file();
    input.semantics = Some(&semantics);
    let mut words = fixture::dictionary(QuietKit, &["type", "unique-declaration", "unique"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);
    let class = BoundName {
        start: 6_u32.into(),
        at: 1_u32.into(),
        redeclares: None,
    };
    let alias = BoundName {
        start: 16_u32.into(),
        at: 3_u32.into(),
        redeclares: None,
    };
    assert_eq!(
        service
            .definitions(&input, 1_u32.into())
            .collect::<Vec<_>>(),
        [Definition {
            id: 1_u32.into(),
            binding: 2_u32.into(),
            owner: 0_u32.into(),
            kind: DeclarationKind::Class
        }]
    );
    {
        let mut index = input.model.bindings.borrow_mut();
        service.indexed(&input, &mut index);
        assert_eq!(index.names, [class, alias]);
    }
    let mut index = input.model.bindings.borrow_mut();
    service.indexed(&input, &mut index);
    assert_eq!(service.candidates(&input, &index, 6_u32.into()), &[class]);
    assert_eq!(
        service.declaration(&input, &index, 6_u32.into()),
        super::types::ResolvedDeclaration::Present(1_u32.into())
    );
    assert_eq!(
        service.context(&input, &mut sink, 6_u32.into()),
        super::types::ReferenceContext::Present(0_u32.into())
    );
    assert_eq!(
        service.state(&input, &mut sink, &index, 6_u32.into()),
        1_u32.into()
    );
    assert_eq!(service.phase(&input, 6_u32.into()), 0_u32.into());
    assert_eq!(service.certainty(&mut sink, &[class]), 2_u32.into());
}
