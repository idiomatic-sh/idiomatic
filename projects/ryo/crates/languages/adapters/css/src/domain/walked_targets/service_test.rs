//! Unit tests for `WalkedTargetsService`.
use super::interface::WalkedTargetsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{Decodings, Syntax, TextBuffer, TextRanges};
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::fixtures::contract;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Reference;
use ryo_language::ReferenceRow;
use ryo_language::StaticImportRow;
use ryo_language::StringLiteral;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as Terms;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::UnknownReason;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;
use ryo_language::author::concepts::targets::types::ResolvedTarget;
use ryo_language::author::concepts::targets::types::TargetReach;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_replay::PointProbe;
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

impl Instruments for Probe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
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
            if start == PointName::from(name) {
                let _previous = count.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

impl Targets for Probe {
    fn reach_of(&self, written: WrittenTarget<'_>) -> TargetReach {
        let _previous = self.0.classified.fetch_add(1, Ordering::Relaxed);
        ryo_language::author::concepts::targets::factory::new(self.clone()).reach_of(written)
    }
    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: WrittenTarget<'_>,
    ) -> ResolvedTarget {
        ryo_language::author::concepts::targets::factory::new(self.clone())
            .resolve_target(located, written)
    }
}

/// Every traversal records each row and one terminal pull.
fn check_counts(probe: &Probe, expected: usize) {
    assert_eq!(
        [probe.imports(), probe.strings(), probe.references()],
        [expected * 2, expected * 3, expected * 3]
    );
}

/// Parse the worker fixture with independent recorder and link observations.
fn parser(
    storage: Probe,
    parser_probe: Probe,
) -> impl SyntaxOutboundPort<Probe, Scratch: AsRef<Decodings>> {
    let view = crate::fixtures::contracts::view(
        storage.clone(),
        ryo_provider_fixtures::dictionaries(storage.clone()),
    );
    let tokens = crate::domain::tokens::factory::new(storage.clone());
    let terms = ryo_provider_fixtures::terms(storage.clone());
    let targets = super::factory::new(
        storage.clone(),
        crate::domain::nodes::factory::new(storage.clone()),
        tokens.clone(),
        view.clone(),
        parser_probe,
        move |reason| Terms::unknown_symbol(&terms, reason),
    );
    crate::outbound::syntax::adapters::cssparser::factory::new(
        storage.clone(),
        wiring::source(storage),
        view,
        targets,
        tokens,
    )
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
        &mut TextRanges::default(),
    );
    assert_eq!(probe.classifications(), 1);
    assert_eq!(out.0, "src/logo.png?v=1");

    let storage = Probe::default();
    let parser_probe = Probe::default();
    let adapter = parser(storage.clone(), parser_probe.clone());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(storage.clone()));
    let mut scratch = adapter.scratch();
    let source = br#"@import "a.css"; @namespace url(http://example.com);
        a { background: url(bg.png), url("overlay.png"); }"#;
    let sink = TreeRead::writer(&mut tree, Count::from(64_usize));
    contract::read(
        &adapter,
        &mut *sink,
        &contract::request(source, SourcePath::from("site.css")),
        &mut scratch,
    );
    assert_eq!(parser_probe.classifications(), 4);
    let syntax = Syntax {
        table: TreeRead::finished(sink).as_ref(),
        text: ByteSlice::from(source.as_slice()),
        file: FileId::from(0_u32),
        decodings: scratch.as_ref(),
    };
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(storage),
        &FrozenDictionary::default(),
    );
    check_counts(probe, 0);
    assert_ne!(probe.imports(), 2);
    let imports = service
        .static_import_rows(syntax, &mut words)
        .collect::<Vec<_>>();
    assert_eq!(probe.imports(), 2);
    assert_ne!(probe.strings(), 3);
    let strings = service
        .string_literal_rows(syntax, &mut words)
        .collect::<Vec<_>>();
    assert_eq!(probe.strings(), 3);
    assert_ne!(probe.references(), 3);
    let refs = service
        .reference_rows(syntax, &mut words)
        .collect::<Vec<_>>();
    assert_eq!(probe.references(), 3);

    check_spellings(&words, &imports, &strings, &refs);
    // Read the same file again with a warm dictionary. The fixture numbers nodes from 700.
    let expected_imports = expected_imports();
    let expected_strings = expected_strings();
    let expected_refs = expected_refs();
    assert_eq!(
        service
            .static_import_rows(syntax, &mut words)
            .collect::<Vec<_>>(),
        expected_imports
    );
    assert_eq!(
        service
            .string_literal_rows(syntax, &mut words)
            .collect::<Vec<_>>(),
        expected_strings
    );
    assert_eq!(
        service
            .reference_rows(syntax, &mut words)
            .collect::<Vec<_>>(),
        expected_refs
    );
    check_counts(probe, 2);
    let mut partial = service.reference_rows(syntax, &mut words);
    assert_eq!(probe.references(), 6);
    assert_eq!(partial.next(), expected_refs.first().copied());
    assert_eq!(probe.references(), 7);
    drop(partial);
    assert_eq!(probe.references(), 7);
}

/// Check the first traversal by spelling, independently of the symbol numbering.
fn check_spellings(
    lookup: &Dictionary,
    imports: &[StaticImportRow],
    strings: &[StringLiteralRow],
    refs: &[ReferenceRow],
) {
    let name =
        |symbol: Symbol| <&[u8]>::from(TextBytes::from(&lookup[TextId::from(u32::from(symbol))]));
    let [import] = imports else {
        panic!("expected one import")
    };
    assert_eq!(import.binding, Symbol::from(907_u32));
    assert_eq!(import.occurrence, NodeId::from(701_u64));
    assert_eq!(import.owner, NodeId::from(700_u64));
    assert_eq!(name(import.target), b"a.css");
    let [specifier, overlay] = strings else {
        panic!("expected two string literals")
    };
    assert_eq!(specifier.import, Flag::Raised);
    assert_eq!(specifier.owner, import.occurrence);
    assert_eq!(name(specifier.value), b"a.css");
    assert_eq!(overlay.import, Flag::Lowered);
    assert_eq!(name(overlay.value), b"overlay.png");
    let names: Vec<_> = refs.iter().map(|row| name(row.target)).collect();
    assert_eq!(names, [b"bg.png".as_slice(), b"overlay.png".as_slice()]);
}
/// File-relative half-open range of one CSS token or rule.
fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}
fn expected_imports() -> [StaticImportRow; 1] {
    let file = FileId::from(0_u32);
    [StaticImportRow {
        occurrence: NodeId::from(701_u64),
        owner: NodeId::from(700_u64),
        binding: Symbol::from(907_u32),
        target: Symbol::from(0_u32),
        file,
        span: span(0, 15),
    }]
}
fn expected_strings() -> [StringLiteralRow; 2] {
    let file = FileId::from(0_u32);
    [
        StringLiteralRow {
            occurrence: NodeId::from(708_u64),
            owner: NodeId::from(701_u64),
            value: Symbol::from(0_u32),
            file,
            span: span(8, 15),
            import: Flag::Raised,
        },
        StringLiteralRow {
            occurrence: NodeId::from(727_u64),
            owner: NodeId::from(704_u64),
            value: Symbol::from(1_u32),
            file,
            span: span(94, 107),
            import: Flag::Lowered,
        },
    ]
}
fn expected_refs() -> [ReferenceRow; 2] {
    let file = FileId::from(0_u32);
    [
        ReferenceRow {
            occurrence: NodeId::from(723_u64),
            owner: NodeId::from(704_u64),
            target: Symbol::from(2_u32),
            file,
            span: span(77, 88),
        },
        ReferenceRow {
            occurrence: NodeId::from(705_u64),
            owner: NodeId::from(704_u64),
            target: Symbol::from(1_u32),
            file,
            span: span(90, 108),
        },
    ]
}

fn subject(service: &impl WalkedTargetsServicePort<QuietKit>, input: Input) -> Value {
    let mut out = TextBuffer::default();
    service.resolve_target_into(
        SourcePath::from("src/styles/main.css"),
        NameText::from(input.0),
        &mut out,
        &mut TextBuffer::default(),
        &mut TextRanges::default(),
    );
    out.0 == input.1
}

/// Offset the encoded node so the default production codec cannot satisfy the expectation.
fn numbered(base: u64, file: FileId, at: Position) -> NodeId {
    assert_eq!(file, FileId::from(0_u32));
    NodeId::from(base + u64::from(u32::from(at)))
}

/// Return a distinctive symbol for the binding supplied by the worker.
fn binding(reason: UnknownReason) -> Symbol {
    assert_eq!(reason, super::constants::EVERY_RULE);
    Symbol::from(907_u32)
}

#[test]
fn succeeds() {
    measured_owned_string_rows();
    measured_url_rows();
    measured_reference_rows();
    let probe = Probe::default();
    let view = crate::domain::file_view::factory::new(
        probe.clone(),
        ryo_provider_fixtures::dictionaries(probe.clone()),
        700_u64,
        |base, file, at| numbered(*base, file, at),
    );
    check(
        &super::factory::new(
            Probe::clone(&probe),
            crate::domain::nodes::factory::new(probe.clone()),
            crate::domain::tokens::factory::new(probe.clone()),
            view,
            probe.clone(),
            binding,
        ),
        &probe,
    );
    let plain_view =
        crate::fixtures::contracts::view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit));
    let standard = crate::fixtures::contracts::targets(
        QuietKit,
        plain_view.clone(),
        crate::domain::tokens::factory::new(QuietKit),
    );
    let observed = super::factory::new(
        QuietKit,
        crate::domain::nodes::factory::new(QuietKit),
        crate::domain::tokens::factory::new(QuietKit),
        plain_view,
        probe.clone(),
        |reason| Terms::unknown_symbol(&ryo_provider_fixtures::terms(QuietKit), reason),
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&standard, input)));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&observed, input)));
    assert_eq!(probe.classifications(), 1 + CASES.len());
}

/// Check the operation against its worker clock and expected row count.
fn measured_reference_rows() {
    let point =
        PointProbe::new("ryo_css::domain::walked_targets::service::TargetWriter.reference_rows");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_calls(2, || {
            reader.read_at::<Reference>("site.css", b"a{background:url(bg.png)}")
        })
        .expect("one reference and exhaustion");
    assert_eq!(summary.row_count, 1);
}

/// Check the operation against its worker clock and expected row count.
fn measured_url_rows() {
    let point = PointProbe::new("ryo_css::domain::tokens::service::emit_url_rows");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_calls(3, || {
            reader.read_at::<Reference>(
                "site.css",
                br#"a{background:url(bg.png),url("overlay.png")}"#,
            )
        })
        .expect("two URL rows and exhaustion");
    assert_eq!(summary.row_count, 2);
}

/// Check the operation against its worker clock and expected row count.
fn measured_owned_string_rows() {
    let point = PointProbe::new("ryo_css::domain::nodes::service::emit_owned_string_rows");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_calls(2, || {
            reader.read_at::<StringLiteral>("site.css", br#"a{content:"hi"}"#)
        })
        .expect("one string and exhaustion");
    assert_eq!(summary.row_count, 1);
}
