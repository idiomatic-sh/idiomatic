//! Unit tests for `WalkedTargetsService`.

use super::interface::WalkedTargetsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{ParserScratch, Syntax, TextBuffer};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::contract::{read, request};
use ryo_language::{
    ByteSlice, Count, FileId, Flag, Missing, NameText, ReportText, Rows, SourcePath, TargetReach,
    TextId, WrittenTarget,
};

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Paths relative to src/styles/main.css.
type Input = (&'static str, &'static str);
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("relative_path_with_query"),
        word: Word::Succeeds,
        input: || ("../logo.png?v=1", "src/logo.png?v=1"),
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("external_path"),
        word: Word::Succeeds,
        input: || {
            (
                "https://example.com/style.css",
                "https://example.com/style.css",
            )
        },
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("fragment"),
        word: Word::Succeeds,
        input: || ("#badge", "src/styles/main.css#badge"),
        expect: Expect::Value(true),
    },
];

/// Collect complete rows, rejecting partial answers.
struct Captured<R>(Vec<R>);

impl<R> Rows<R> for Captured<R> {
    fn write(&mut self, row: R) {
        self.0.push(row);
    }
    fn partial(&mut self, report: ReportText<'_>, _missing: Missing) {
        panic!("unexpected partial result: {report:?}")
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, _missing: Missing) {
        panic!("unexpected partial result for {file:?}: {report:?}")
    }
}

/// Independent counters expose both classifier calls and completed batch measurements.
#[derive(Default)]
struct Calls {
    classified: AtomicUsize,
    imports: AtomicUsize,
    strings: AtomicUsize,
    references: AtomicUsize,
}

#[derive(Clone, Default)]
struct Probe(Arc<Calls>);

impl Probe {
    fn classifications(&self) -> usize {
        self.0.classified.load(Ordering::Relaxed)
    }
    fn imports(&self) -> usize {
        self.0.imports.load(Ordering::Relaxed)
    }
    fn strings(&self) -> usize {
        self.0.strings.load(Ordering::Relaxed)
    }
    fn references(&self) -> usize {
        self.0.references.load(Ordering::Relaxed)
    }
}

impl ryo_language::Instruments for Probe {
    type Start = ryo_language::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {
        for (name, count) in [
            (
                "ryo_css::domain::walked_targets::service::TargetWriter.static_import_rows",
                &self.0.imports,
            ),
            (
                "ryo_css::domain::walked_targets::service::TargetWriter.string_literal_rows",
                &self.0.strings,
            ),
            (
                "ryo_css::domain::walked_targets::service::TargetWriter.reference_rows",
                &self.0.references,
            ),
        ] {
            if start == ryo_language::PointName::from(name) {
                let _previous = count.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: ryo_language::OutcomeName) {}
}

impl ryo_language::Targets for Probe {
    fn reach_of(&self, written: WrittenTarget<'_>) -> TargetReach {
        let _previous = self.0.classified.fetch_add(1, Ordering::Relaxed);
        ryo_language::TargetsService.reach_of(written)
    }
    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: WrittenTarget<'_>,
    ) -> ryo_language::ResolvedTarget {
        ryo_language::TargetsService.resolve_target(located, written)
    }
}

/// Check classification and real typed rows independently of the parser's own instruments.
fn check(service: &impl WalkedTargetsServicePort<Probe>, probe: &Probe) {
    let mut out = TextBuffer::default();
    assert_eq!(probe.classifications(), 0);
    // The service contract brackets each command with the same expected observer value.
    assert_ne!(probe.classifications(), 1);
    service.resolve_target_into(
        SourcePath::from("src/styles/main.css"),
        NameText::from("../logo.png?v=1"),
        &mut out,
        &mut TextBuffer::default(),
        &mut Vec::new(),
    );
    assert_eq!(probe.classifications(), 1);
    assert_eq!(out.0, "src/logo.png?v=1");

    let storage = Probe::default();
    let view = crate::fixtures::contracts::view(
        storage.clone(),
        ryo_language::testing::dictionaries::factory::new(storage.clone()),
    );
    let parser_probe = Probe::default();
    let targets = super::factory::new(
        storage.clone(),
        view.clone(),
        parser_probe.clone(),
        |reason| ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason),
    );
    let adapter = crate::outbound::syntax::adapters::cssparser::factory::new(
        storage.clone(),
        ryo_language::SourceTextService::owned(storage.clone()),
        view,
        targets,
    );
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        storage.clone(),
    ));
    let mut scratch = ParserScratch::default();
    let source = br#"@import "a.css"; @namespace url(http://example.com);
        a { background: url(bg.png), url("overlay.png"); }"#;
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    read(
        &adapter,
        &mut *sink,
        &request(source, SourcePath::from("site.css")),
        &mut scratch,
    );
    assert_eq!(parser_probe.classifications(), 4);
    let syntax = Syntax {
        table: ryo_language::TreeRead::finished(sink).as_ref(),
        text: ByteSlice::from(source.as_slice()),
        file: FileId::from(0_u32),
        decodings: &scratch.decodings,
    };
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(storage),
        &ryo_language::FrozenDictionary::default(),
    );
    let mut imports = Captured(Vec::new());
    let mut strings = Captured(Vec::new());
    let mut refs = Captured(Vec::new());
    assert_eq!(
        (probe.imports(), probe.strings(), probe.references()),
        (0, 0, 0)
    );
    assert_ne!(probe.imports(), 1);
    service.static_import_rows(syntax, &mut words, &mut imports);
    assert_eq!(probe.imports(), 1);
    assert_ne!(probe.strings(), 1);
    service.string_literal_rows(syntax, &mut words, &mut strings);
    assert_eq!(probe.strings(), 1);
    assert_ne!(probe.references(), 1);
    service.reference_rows(syntax, &mut words, &mut refs);
    assert_eq!(probe.references(), 1);

    let lookup = &words;
    let name = |symbol: ryo_language::Symbol| {
        <&[u8]>::from(ryo_language::TextBytes::from(
            &lookup[TextId::from(u32::from(symbol))],
        ))
    };
    let [import] = imports.0.as_slice() else {
        panic!("expected one import")
    };
    assert_eq!(import.binding, ryo_language::Symbol::from(907_u32));
    assert_eq!(import.occurrence, ryo_language::NodeId::from(701_u64));
    assert_eq!(import.owner, ryo_language::NodeId::from(700_u64));
    assert_eq!(name(import.target), b"a.css");
    let [specifier, overlay] = strings.0.as_slice() else {
        panic!("expected two string literals")
    };
    assert_eq!(specifier.import, Flag::Raised);
    assert_eq!(specifier.owner, import.occurrence);
    assert_eq!(name(specifier.value), b"a.css");
    assert_eq!(overlay.import, Flag::Lowered);
    assert_eq!(name(overlay.value), b"overlay.png");
    let names: Vec<_> = refs.0.iter().map(|row| name(row.target)).collect();
    assert_eq!(names, [b"bg.png".as_slice(), b"overlay.png".as_slice()]);
}

fn subject(service: &impl WalkedTargetsServicePort<QuietKit>, input: Input) -> Value {
    let mut out = TextBuffer::default();
    service.resolve_target_into(
        SourcePath::from("src/styles/main.css"),
        NameText::from(input.0),
        &mut out,
        &mut TextBuffer::default(),
        &mut Vec::new(),
    );
    out.0 == input.1
}

/// Offset the encoded node so the default production codec cannot satisfy the expectation.
fn numbered(base: u64, file: FileId, at: ryo_language::Position) -> ryo_language::NodeId {
    assert_eq!(file, FileId::from(0_u32));
    ryo_language::NodeId::from(base + u64::from(u32::from(at)))
}

/// Return a distinctive symbol for the binding supplied by the worker.
fn binding(reason: ryo_language::UnknownReason) -> ryo_language::Symbol {
    assert_eq!(reason, super::constants::EVERY_RULE);
    ryo_language::Symbol::from(907_u32)
}

#[test]
fn succeeds() {
    measured_owned_string_rows();
    measured_url_rows();
    measured_reference_rows();
    let probe = Probe::default();
    let view = crate::domain::file_view::factory::new(
        probe.clone(),
        ryo_language::testing::dictionaries::factory::new(probe.clone()),
        700_u64,
        |base, file, at| numbered(*base, file, at),
    );
    check(
        &super::factory::new(Probe::clone(&probe), view, probe.clone(), binding),
        &probe,
    );
    let plain_view = crate::fixtures::contracts::view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    let standard = crate::fixtures::contracts::targets(QuietKit, plain_view.clone());
    let observed = super::factory::new(QuietKit, plain_view, probe.clone(), |reason| {
        ryo_language::Terms::unknown_symbol(&ryo_language::TermsService, reason)
    });
    run(CASES, Word::Succeeds, |input| Ok(subject(&standard, input)));
    run(CASES, Word::Succeeds, |input| Ok(subject(&observed, input)));
    assert_eq!(probe.classifications(), 1 + CASES.len());
}

/// Check the operation against its worker clock and expected row count.
fn measured_reference_rows() {
    let point = ryo_replay::PointProbe::new(
        "ryo_css::domain::walked_targets::service::TargetWriter.reference_rows",
    );
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_once(|| {
            reader.read_at::<ryo_language::Reference>("site.css", b"a{background:url(bg.png)}")
        })
        .expect("one reference batch");
    assert_eq!(summary.row_count, 1);
}

/// Check the operation against its worker clock and expected row count.
fn measured_url_rows() {
    let point = ryo_replay::PointProbe::new("ryo_css::domain::tokens::service::emit_url_rows");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_once(|| {
            reader.read_at::<ryo_language::Reference>(
                "site.css",
                br#"a{background:url(bg.png),url("overlay.png")}"#,
            )
        })
        .expect("one URL batch");
    assert_eq!(summary.row_count, 2);
}

/// Check the operation against its worker clock and expected row count.
fn measured_owned_string_rows() {
    let point =
        ryo_replay::PointProbe::new("ryo_css::domain::nodes::service::emit_owned_string_rows");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_once(|| {
            reader.read_at::<ryo_language::StringLiteral>("site.css", br#"a{content:"hi"}"#)
        })
        .expect("one string batch");
    assert_eq!(summary.row_count, 1);
}
