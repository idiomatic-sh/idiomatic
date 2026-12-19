//! Unit cases for `BindingsService`.
use super::interface::BindingsServicePort;
use super::types::{BindingCertainty, BindingState, BindingWordCache, Definition};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::{BoundName, WordBuffer};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use ryo_language::DeclarationKind;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TreesServicePort as FileTrees;

type Input = BindingCertainty;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_candidate_is_unique"),
        word: Word::Succeeds,
        input: || BindingCertainty::Unique,
        expect: Expect::Value("unique"),
    },
    Case {
        name: CaseName("multiple_candidates_are_alternative"),
        word: Word::Succeeds,
        input: || BindingCertainty::Alternative,
        expect: Expect::Value("alternative"),
    },
];

fn subject(service: &impl BindingsServicePort, certainty: BindingCertainty) -> &'static str {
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
    let mut cache = BindingWordCache::default();
    let sym = service.cached_certainty(&mut sink, &mut cache, certainty);
    let word = syntax.text_of(&sink, sym).map(<&str>::from);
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
    let fact = semantics.references.first().expect("linked type reference");
    let first = fact.declaration.expect("resolved declaration start");
    assert_eq!(service.candidates_at(&index, first), &[class]);
    assert_eq!(
        service.declaration(&input, &index, 6_u32.into()),
        Some(1_u32.into())
    );
    let mut cache = BindingWordCache::default();
    assert_eq!(
        service.cached_context(&mut sink, &mut cache, fact.flags),
        0_u32.into()
    );
    let state_kind = service.classify_reference(&sink, &index, fact, 0_u32.into());
    assert_eq!(state_kind, BindingState::UniqueDeclaration);
    assert_eq!(
        service.cached_state(&mut sink, &mut cache, state_kind),
        1_u32.into()
    );
    assert_eq!(service.phase(&input, 6_u32.into()), 0_u32.into());
    assert_eq!(service.phase_from_scope(&input, 0_u32.into()), 0_u32.into());
    assert_eq!(
        service.cached_certainty(&mut sink, &mut cache, BindingCertainty::Unique),
        2_u32.into()
    );
}
