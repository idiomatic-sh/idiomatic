//! Checks for `uses_project`, ordered `render`, and ordered `named` relation fills.
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::Receive;
use crate::settings::Settings;
use ryo_language::connection::concepts::facts::interface::{
    FileFactsServicePort, NamedFillServicePort as _,
};

use crate::domain::indent_region::constants::INDENT_REGION;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameRef;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::RenderContext;
use ryo_language::RenderOutcome;
use ryo_language::RenderReason;
use ryo_language::RenderRequest;
use ryo_language::TextBytes;
use ryo_language::UnknownReason;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FactAnswer, FileRows, FillExtent, NamedRequest};
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;

/// Verifies `uses_project()` reports `ProjectUse::Reads` both directly and via `linked()`.
fn check_uses_project() -> String {
    let walk = contracts::walk();
    if walk.uses_project() != ProjectUse::Reads {
        return format!("direct uses_project was {:?}", walk.uses_project());
    }
    let connection = match contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => return format!("linked failed: {error}"),
    };
    if connection.as_ref().walk.uses_project() != ProjectUse::Reads {
        return format!(
            "linked uses_project was {:?}",
            connection.as_ref().walk.uses_project()
        );
    }
    String::new()
}

/// Checks unsupported-render reason 24 against `semantics/unsupported.py`.
fn check_unsupported_render_reason(
    reader: &mut impl NumberedReader,

    symbols: &mut Symbols,
    faults: &mut Vec<String>,
) -> Result<(), WalkError> {
    let unsupported_bytes =
        include_bytes!("../../../../../tests/fixtures/semantics/unsupported.py");
    let unsupported_request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("semantics/unsupported.py"),
            file: FileId::from(1_u32),
            source: ByteSlice::from(unsupported_bytes.as_slice()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    crate::fixtures::contract::visit(
        reader,
        unsupported_request,
        symbols,
        &mut Unsupported { faults },
    )?;
    Ok(())
}

/// Verifies ordered `render` requests and unsupported reason 24.
fn check_render_in_request_order() -> Result<String, WalkError> {
    let connection = match contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}")),
    };
    let source = b"def f(a):\n    return (a + 1).real\n";
    let mut reader = connection.as_ref().walk.open();

    let mut symbols = Symbols::default();
    let visit_request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("render_order.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_slice()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut faults = Vec::new();
    crate::fixtures::contract::visit(
        &mut reader,
        visit_request,
        &mut symbols,
        &mut RenderOrder {
            faults: &mut faults,
        },
    )?;
    check_unsupported_render_reason(&mut reader, &mut symbols, &mut faults)?;
    Ok(faults.join("\n"))
}

/// Verifies named-fill schema mismatch (wrong columns) and short `out` slice return one result per
/// requested relation without truncating.
fn check_named_schema_mismatch<F>(
    facts: &mut F,
    named_words: &mut Dictionary,
    path: &str,
    faults: &mut Vec<String>,
) where
    F: FileFactsServicePort,
{
    let wrong_cols = FileRelation {
        name: INDENT_REGION.name,
        columns: &[],
    };
    let mismatch_refs = [&wrong_cols, &INDENT_REGION];
    let mut unknown_sink = ColumnSink::default();
    let mut short_out: [&mut ColumnSink; 1] = [&mut unknown_sink];
    let mismatch_req = NamedRequest {
        relations: &mismatch_refs,
        words: named_words,
    };
    let short = F::Named::from((&mut *facts, &mut short_out[..])).named(mismatch_req);
    if !matches!(
        short.0.as_slice(),
        [Err(WalkError::Library), Err(WalkError::Library)]
    ) || unknown_sink.puts != 0
    {
        faults.push(format!(
            "short output reached the provider or lost a refusal for {path}: {short:?}"
        ));
    }
    let mut valid_sink = ColumnSink::default();
    let mut outputs = [&mut unknown_sink, &mut valid_sink];
    let mismatch_results = F::Named::from((facts, &mut outputs[..])).named(NamedRequest {
        relations: &mismatch_refs,
        words: named_words,
    });
    if mismatch_results.0.len() != 2_usize
        || !matches!(mismatch_results.0[0], Err(WalkError::Unsupported))
        || !matches!(mismatch_results.0[1], Ok(FileRows::Complete))
        || unknown_sink.puts != 0
        || valid_sink.puts == 0
    {
        faults.push(format!(
            "named schema mismatch gave unexpected results for {path}: {mismatch_results:?}"
        ));
    }
}

/// Verifies ordered `named` relation fills keep declared and unknown results and words separate.
fn check_ordered_named_results() -> Result<String, WalkError> {
    let connection = match contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}")),
    };
    let mut reader = connection.as_ref().walk.open();

    let mut symbols = Symbols::default();
    let unknown_decl = FileRelation {
        name: NameRef::literal("no-such-named-relation"),
        columns: &[],
    };
    let both = [INDENT_REGION, unknown_decl];
    let files: &[(&str, &[u8])] = &[
        ("first.py", b"def a():\n    x = 1\n    return x\n"),
        (
            "second.py",
            b"class B:\n    def m(self):\n        return 2\n",
        ),
    ];
    let mut faults = Vec::new();
    for (idx, (path, bytes)) in files.iter().enumerate() {
        let walk_req = WalkRequest {
            path: SourcePath::from(*path),
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            source: ByteSlice::from(*bytes),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let request = VisitRequest {
            request: walk_req,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        crate::fixtures::contract::visit(
            &mut reader,
            request,
            &mut symbols,
            &mut NamedOrder {
                faults: &mut faults,
                path,
                both: &both,
            },
        )?;
    }
    Ok(faults.join("\n"))
}

/// Checks a delivery while its tree, dictionary and facts are live.
struct Unsupported<'a> {
    faults: &'a mut Vec<String>,
}
impl Receive for Unsupported<'_> {
    fn receive<F>(&mut self, file: NumberedFile<'_>, facts: &mut F, _symbols: &mut Symbols)
    where
        F: FileFactsServicePort,
    {
        let faults = &mut *self.faults;
        let count =
            u32::try_from(usize::from(FileSummary::from(file.tree).nodes)).unwrap_or(u32::MAX);
        let Some(target_pos) = (0..count).map(Position::from).find(|&pos| {
            let span = Element::from((file.tree, pos)).span;
            span.start == Offset::from(9_u32) && span.end == Offset::from(21_u32)
        }) else {
            faults.push("missing target node for the render request".to_owned());
            return;
        };
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        match facts.render(
            RenderRequest {
                node: target_pos,
                context: &RenderContext::from("attribute-receiver".to_owned()),
            },
            &mut words,
        ) {
            Ok(outcome) => {
                let expected = RenderOutcome::Unsupported(RenderReason::from(u8::from(
                    UnknownReason::from(24_u8),
                )));
                if format!("{outcome:?}") != format!("{expected:?}") {
                    faults.push(format!("expected {expected:?}, got {outcome:?}"));
                }
            }
            Err(error) => faults.push(format!("unsupported render errored: {error:?}")),
        }
    }
}

/// Checks a delivery while its tree, dictionary and facts are live.
struct RenderOrder<'a> {
    faults: &'a mut Vec<String>,
}
impl Receive for RenderOrder<'_> {
    fn receive<F>(&mut self, file: NumberedFile<'_>, facts: &mut F, _symbols: &mut Symbols)
    where
        F: FileFactsServicePort,
    {
        let faults = &mut *self.faults;
        let count =
            u32::try_from(usize::from(FileSummary::from(file.tree).nodes)).unwrap_or(u32::MAX);
        let Some(paren_pos) = (0..count)
            .map(Position::from)
            .find(|&pos| Element::from((file.tree, pos)).span.start == Offset::from(21_u32))
        else {
            faults.push("missing paren node for the render request".to_owned());
            return;
        };
        let requests = [
            RenderRequest {
                node: paren_pos,
                context: &RenderContext::from("attribute-receiver".to_owned()),
            },
            RenderRequest {
                node: Position::from(0_u32),
                context: &RenderContext::from("attribute-receiver".to_owned()),
            },
            RenderRequest {
                node: paren_pos,
                context: &RenderContext::from("attribute-receiver".to_owned()),
            },
        ];
        let mut render_words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut outcomes = Vec::with_capacity(requests.len());
        for req in requests {
            match facts.render(req, &mut render_words) {
                Ok(outcome) => outcomes.push(outcome),
                Err(error) => {
                    faults.push(format!("render failed: {error:?}"));
                    return;
                }
            }
        }
        if outcomes.len() != 3_usize {
            faults.push(format!("expected 3 outcomes, got {}", outcomes.len()));
            return;
        }
        if format!("{:?}", outcomes[0]) != format!("{:?}", outcomes[2]) {
            faults.push(format!(
                "duplicate render mismatch: {:?} vs {:?}",
                outcomes[0], outcomes[2]
            ));
        }
        if !matches!(
            outcomes[1],
            RenderOutcome::NotApplicable | RenderOutcome::Unsupported(_)
        ) {
            faults.push(format!(
                "module root rendered unexpectedly: {:?}",
                outcomes[1]
            ));
        }
        if let RenderOutcome::Rendered(text_id) = outcomes[0]
            && <&[u8]>::from(TextBytes::from(&render_words[text_id])).is_empty()
        {
            faults.push("rendered text was empty".to_owned());
        }
        let rendered_any = (0..count).map(Position::from).any(|pos| {
            let req = RenderRequest {
                node: pos,
                context: &RenderContext::from("attribute-receiver".to_owned()),
            };
            matches!(
                facts.render(req, &mut render_words),
                Ok(RenderOutcome::Rendered(text_id))
                    if !<&[u8]>::from(TextBytes::from(&render_words[text_id])).is_empty()
            )
        });
        if !rendered_any {
            faults.push("python failed to produce any Rendered outcome".to_owned());
        }
    }
}

/// Checks a delivery while its tree, dictionary and facts are live.
struct NamedOrder<'a> {
    faults: &'a mut Vec<String>,
    path: &'a str,
    both: &'a [FileRelation; 2],
}
impl Receive for NamedOrder<'_> {
    fn receive<F>(&mut self, file: NumberedFile<'_>, facts: &mut F, _symbols: &mut Symbols)
    where
        F: FileFactsServicePort,
    {
        let path = self.path;
        let both = self.both;
        let faults = &mut *self.faults;
        let mut cat_sink = ColumnSink::default();
        let demand = crate::fixtures::contract::whole_demand(Relation::Function);
        let answer = contracts::fill(
            facts,
            Relation::Function,
            &demand,
            file.fact_words,
            &mut cat_sink,
        );
        if !matches!(answer, FactAnswer::Answered(FillExtent::Asked)) {
            faults.push(format!("Function request for {path} returned {answer:?}"));
        }
        if cat_sink.columns.first().map_or(0_usize, Vec::len) < 1_usize {
            faults.push(format!("missing Function rows for {path}"));
        }
        let mut named_words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut indent_sink = ColumnSink::default();
        let mut unknown_sink = ColumnSink::default();
        let mut sinks: [&mut ColumnSink; 2] = [&mut indent_sink, &mut unknown_sink];
        let named_refs = [&both[0], &both[1]];
        let named_req = NamedRequest {
            relations: &named_refs,
            words: &mut named_words,
        };
        let results = F::Named::from((&mut *facts, &mut sinks[..])).named(named_req);
        if results.0.len() != 2_usize {
            faults.push(format!("expected 2 named results for {path}"));
            return;
        }
        if let Err(err) = &results.0[0] {
            faults.push(format!("indent-region failed for {path}: {err:?}"));
        }
        if !matches!(results.0[1], Err(WalkError::Unsupported)) {
            faults.push(format!(
                "unknown named relation did not return Unsupported: {:?}",
                results.0[1]
            ));
        }
        if indent_sink.columns.first().map_or(0_usize, Vec::len) < 1_usize {
            faults.push(format!("indent-region emitted no rows for {path}"));
        }
        check_named_schema_mismatch(facts, &mut named_words, path, faults);
    }
}

#[derive(Clone, Copy, Debug)]
enum Given {
    /// `uses_project` returns `ProjectUse::Reads`.
    UsesProject,
    /// Ordered `render` requests and unsupported reason 24.
    RenderOrder,
    /// Ordered `named` relation fills with separate words and error isolation.
    OrderedNamed,
}
type Input = Given;
type Value = String;
type Failure = WalkError;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("python_walk_answers_uses_project"),
        word: Word::Succeeds,
        input: || Given::UsesProject,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("render_in_request_order"),
        word: Word::Succeeds,
        input: || Given::RenderOrder,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("ordered_named_results_keep_partial_and_words_separate"),
        word: Word::Succeeds,
        input: || Given::OrderedNamed,
        expect: Expect::Value(String::new()),
    },
];
fn subject(asked: Input) -> Result<Value, Failure> {
    match asked {
        Given::UsesProject => Ok(check_uses_project()),
        Given::RenderOrder => check_render_in_request_order(),
        Given::OrderedNamed => check_ordered_named_results(),
    }
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
