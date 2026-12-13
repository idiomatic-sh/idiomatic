//! Unit tests for the public `ryo_python` crate root entrypoints and point vocabulary.

use crate::settings::parser_settings::value::PythonParserSettings;
use crate::settings::types::PythonTargetVersion;
use crate::types::PythonPoint;
use ryo_language::Connected as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Instruments, LanguageBuild, LanguageName, LanguageRegistration, MeasurementCount, NumberedWalk,
    OutcomeName, PointName, ProjectUse, WalkEngine as _,
};

/// Quiet `Instruments` implementation for root entry tests.
#[derive(Clone, Copy, Debug, Default)]
struct QuietInstruments;

impl Instruments for QuietInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Capturing `LanguageRegistration` used to verify `register` and `register_with_settings`.
#[derive(Default)]
struct CapturingRegistrar {
    /// Registered language names in call order.
    names: Vec<LanguageName>,
    /// Project usage flag observed from each registered walk.
    project_uses: Vec<ProjectUse>,
}

impl<I: Instruments> LanguageRegistration<I> for CapturingRegistrar {
    type Registered = LanguageName;

    fn register<W, P, D>(
        &mut self,
        name: LanguageName,
        _build: LanguageBuild,
        walk: NumberedWalk<W, I, D>,
        _project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static,
    {
        self.names.push(name.clone());
        self.project_uses.push(walk.uses_project());
        name
    }
}

#[test]
fn linked_and_linked_with_settings_succeed() {
    let default_connection =
        crate::linked(QuietInstruments).expect("default linked() must succeed");
    assert_eq!(default_connection.name().as_ref(), "python");

    let settings = PythonParserSettings::new(PythonTargetVersion::Py312);
    let custom_connection = crate::linked_with_settings(settings, QuietInstruments)
        .expect("linked_with_settings(Py312) must succeed");
    assert_eq!(custom_connection.name().as_ref(), "python");
}

#[test]
fn register_and_register_with_settings_deliver_python_reads_project() {
    let mut registrar = CapturingRegistrar::default();
    let default_name = crate::register(
        QuietInstruments,
        ryo_language::DictionaryFactory::new(QuietInstruments),
        &mut registrar,
    )
    .expect("register() must succeed");
    assert_eq!(default_name.as_ref(), "python");

    let settings = PythonParserSettings::new(PythonTargetVersion::Py310);
    let custom_name = crate::register_with_settings(
        settings,
        QuietInstruments,
        ryo_language::DictionaryFactory::new(QuietInstruments),
        &mut registrar,
    )
    .expect("register_with_settings(Py310) must succeed");
    assert_eq!(custom_name.as_ref(), "python");

    assert_eq!(registrar.names.len(), 2_usize);
    assert_eq!(
        registrar.project_uses,
        vec![ProjectUse::Reads, ProjectUse::Reads]
    );
}

#[test]
fn python_point_maps_every_variant_to_point_name() {
    let names = [
        PointName::from(PythonPoint::WalkSyntax),
        PointName::from(PythonPoint::WalkFinished),
        PointName::from(PythonPoint::WalkModel),
        PointName::from(PythonPoint::ProjectManifest),
        PointName::from(PythonPoint::ProjectContext),
    ];
    for (idx, first) in names.iter().enumerate() {
        for second in names.iter().skip(idx + 1_usize) {
            assert_ne!(
                first, second,
                "each PythonPoint must map to a distinct PointName"
            );
        }
    }
}

#[test]
fn fixtures_bundle_covers_every_kind_and_reads_fixture_bytes() {
    let bundle = crate::fixtures::expected();
    assert!(
        !bundle.kinds.is_empty(),
        "Python fixture bundle must list every syntax kind"
    );
    for entry in &bundle.kinds {
        assert!(!entry.kind.0.is_empty());
        assert!(u16::from(entry.bits) < u16::MAX);
        assert!(matches!(
            entry.sample,
            crate::fixtures::contract::Sample::Node(_)
                | crate::fixtures::contract::Sample::Token(_)
                | crate::fixtures::contract::Sample::Unread(_)
        ));
    }
    assert!(
        bundle.relations.len() + bundle.manifests.len() + bundle.unfilled.len() > 0_usize
            || size_of::<crate::fixtures::contract::Expected>() == 0_usize
            || size_of::<crate::fixtures::contract::ManifestExpected>() == 0_usize
            || size_of::<crate::fixtures::contract::Unfilled>() == 0_usize
    );
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/semantics/unsupported.py");
    let raw = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    assert_ne!(raw.len(), 0_usize);
    let text = String::from_utf8_lossy(&raw);
    let slice = crate::fixtures::contract::bytes_of(text.as_ref());
    assert_eq!(<&[u8]>::from(slice).len(), raw.len());
    assert_ne!(crate::cases::Word::Fails, crate::cases::Word::Rejects);
    let read = crate::fixtures::reading::reading::<
        crate::domain::relations::collections::relations::function::item::FunctionItem<
            QuietInstruments,
        >,
    >("def sample():\n    return 1\n");
    assert_eq!(read.rows, 1_usize);
    assert!(read.columns > 0_usize);
    crate::domain::relations::collections::relations::fixtures::contract::check::<
        crate::domain::relations::collections::relations::function::item::FunctionItem<
            QuietInstruments,
        >,
    >();
    let walked = crate::outbound::syntax::fixtures::library::walk()("x = 1\n");
    assert_ne!(walked.len(), 0_usize);
    let diffs = crate::outbound::syntax::fixtures::library::oracle()("x = 1\n");
    assert_eq!(diffs.len(), 0_usize);
}

/// Distinguish ordinary span boundaries from opt-in leaf calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// The recorder opened a span.
    Enter,
    /// The recorder closed a span.
    Leave,
    /// The observer opted into a fine-grained operation.
    LeafEnter,
    /// The opted-in operation completed.
    LeafLeave,
}

/// Events observed on the recorder selected when linking the provider.
#[derive(Clone, Default)]
struct RecordingKit(std::sync::Arc<std::sync::Mutex<Vec<(Event, PointName)>>>);

impl Instruments for RecordingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        self.0.lock().expect("points").push((Event::Enter, point));
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        self.0.lock().expect("points").push((Event::Leave, start));
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.0
            .lock()
            .expect("points")
            .push((Event::LeafEnter, point));
        let answer = operation();
        self.0
            .lock()
            .expect("points")
            .push((Event::LeafLeave, point));
        answer
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[test]
fn linked_fills_record_child_points_on_the_selected_recorder() {
    use crate::fixtures::contract::{SampleText, read_relation};
    use ryo_language::{Relation, SourcePath};

    let kit = RecordingKit::default();
    let language = crate::linked(kit.clone()).expect("linked provider");
    for (relation, expected) in [
        (
            Relation::Identifier,
            "ryo_python::domain::node::service::IdentifierWriter.identifier_rows",
        ),
        (
            Relation::StringLiteral,
            "ryo_python::domain::literal_facts::service::LiteralWriter.string_literal_rows",
        ),
        (
            Relation::NumericLiteral,
            "ryo_python::domain::numeric_literals::service::NumericLiteralWriter.numeric_literal_rows",
        ),
        (
            Relation::Annotates,
            "ryo_python::domain::node_categories::service::NodeCategoriesService.category",
        ),
        (
            Relation::SourceLocation,
            "ryo_python::inbound::use_cases::walk::readers::source_location::composition::SourceLocationItem.fill",
        ),
        (
            Relation::TokenLink,
            "ryo_python::domain::token_links::service::TokenScanner.scan",
        ),
        (
            Relation::ConstantKey,
            "ryo_python::domain::model::service::KeyTablePreparer.prepare_key_table",
        ),
        (
            Relation::ExpressionShape,
            "ryo_python::domain::model::service::KeyTablePreparer.prepare_key_table",
        ),
        (
            Relation::RawFormatField,
            "ryo_python::domain::raw_format::service::RawFieldWriter.field_rows",
        ),
        (
            Relation::FormatParse,
            "ryo_python::domain::format_syntax::service::PercentWriter.parse_rows",
        ),
        (
            Relation::FormatField,
            "ryo_python::domain::format_syntax::service::PercentWriter.field_rows",
        ),
        (
            Relation::LiteralExpressionParse,
            "ryo_python::domain::literal_expression_parsing::service::LiteralParseWriter.parse_rows",
        ),
        (
            Relation::EmbeddedExpression,
            "ryo_python::domain::semantic_syntax::service::EmbeddedExpressionWriter.embedded_rows",
        ),
        (Relation::SyntaxError, "language.diagnostics.rows"),
    ] {
        let source = if relation == Relation::SyntaxError {
            "x =\n"
        } else if relation == Relation::EmbeddedExpression {
            "x: 'Widget'\n"
        } else if matches!(relation, Relation::RawFormatField | Relation::FormatField) {
            "name = '%s' % value\n"
        } else {
            "x: int = 42\nname = 'abc'\nprint(x)\n"
        };
        kit.0.lock().expect("points").clear();
        let tree_kit = RecordingKit::default();
        let result = read_relation(
            &language,
            tree_kit.clone(),
            SourcePath::from("input.py"),
            SampleText(source),
            relation,
        )
        .expect("read relation");
        assert!(
            // Reject even an unfinished provider event on the tree recorder.
            !tree_kit
                .0
                .lock()
                .expect("tree points")
                .iter()
                .any(|(_, point)| *point == PointName::from(expected)),
            "provider recorded on tree for {relation:?}"
        );
        assert!(result.rows > 0, "empty {relation:?}");
        let points = kit.0.lock().expect("points");
        assert!(
            points.iter().any(
                |(event, point)| matches!(event, Event::Leave | Event::LeafLeave)
                    && *point == PointName::from(expected)
            ),
            "{relation:?} missing {expected} in {points:?}"
        );
    }
}

/// Every decoded input completes one grammar pass inside its adapter, including failures.
#[test]
fn linked_formats_finish_the_selected_grammar_before_the_adapter() {
    use crate::fixtures::contract::{SampleText, read_relation};
    use ryo_language::{Relation, SourcePath};

    let kit = RecordingKit::default();
    let language = crate::linked(kit.clone()).expect("linked provider");
    for (relation, sources, grammar, adapter) in [
        (
            Relation::BraceFormatParse,
            ["'{name}'\n", "'{name'\n"],
            "ryo_python::outbound::brace_format::adapters::ruff_literal_braceformat::service::BraceGrammar.parse",
            "ryo_python::outbound::brace_format::adapters::ruff_literal_braceformat::adapter::BraceFormatRuffLiteralBraceformatAdapter.parse",
        ),
        (
            Relation::FormatParse,
            ["'%(name)s'\n", "'é%'\n"],
            "ryo_python::outbound::format_syntax::adapters::ruff_literal_cformat::service::PercentGrammar.parse_percent_string",
            "ryo_python::outbound::format_syntax::adapters::ruff_literal_cformat::adapter::FormatSyntaxRuffLiteralCformatAdapter.parse",
        ),
    ] {
        let leaf = PointName::from(grammar);
        let outer = PointName::from(adapter);
        // Both operations stay opt-in. Ordinary observers should not time every decoded string.
        let expected = [
            (Event::LeafEnter, outer),
            (Event::LeafEnter, leaf),
            (Event::LeafLeave, leaf),
            (Event::LeafLeave, outer),
        ];
        let belongs = |(_, point): &(Event, PointName)| *point == leaf || *point == outer;
        for source in sources {
            kit.0.lock().expect("provider points").clear();
            let caller = RecordingKit::default();
            let result = read_relation(
                &language,
                caller.clone(),
                SourcePath::from("input.py"),
                SampleText(source),
                relation,
            )
            .expect("read format parse result");
            assert_eq!(result.rows, 1);
            let events = kit.0.lock().expect("provider points");
            assert_eq!(
                events.iter().filter(|event| belongs(event)).count(),
                expected.len()
            );
            assert!(
                events
                    .windows(expected.len())
                    .any(|window| window == expected),
                "expected one grammar leaf inside its adapter for {relation:?} on {source:?}, got {events:?}"
            );
            assert!(!caller.0.lock().expect("caller points").iter().any(belongs));
        }
    }
}
