//! The numbered row of the language contract: the linked provider hands out a numbered visit, and
//! a Python file read through it is lent as a numbered tree.
use crate::support::observe::Observe as _;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};

/// Silent `Instruments` kit for integration tests that do not inspect telemetry.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Verifies a Python file is lent through a numbered visit.
pub(crate) fn run() {
    let language = super::contract::provider(QuietKit);
    assert!(
        language.is_ok(),
        "python language should link cleanly: {:?}",
        language.err()
    );
    let Ok(language) = language else {
        return;
    };
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let mut lent = 0_usize;
    let mut observed_elements = 0_usize;
    let mut observed_syntax = None;
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("a.py"),
            file: FileId::from(7_u32),
            source: ByteSlice::from(&b"x = 1\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let outcome = reader.visit(request, &mut symbols, &mut |file, _symbols| {
        lent = lent.saturating_add(1_usize);
        observed_elements = usize::from(FileSummary::from(file.tree).elements);
        observed_syntax = Some(file.completeness.syntax);
    });
    assert!(
        outcome.is_ok(),
        "a Python file is lent numbered: {outcome:?}"
    );
    assert_eq!(lent, 1_usize, "the visit lends the file once");
    assert!(
        observed_elements >= 5_usize,
        "numbered tree for `x = 1\\n` must contain module, statement, target, value, and tokens (got {observed_elements})"
    );
    assert_eq!(
        observed_syntax,
        Some(ryo_language::author::types::SyntaxCompleteness::Complete),
        "clean Python file should have Complete syntax completeness"
    );
}
