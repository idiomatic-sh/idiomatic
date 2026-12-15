//! Verify one public render request using the linked Python walk.
use ryo_language::{
    ByteSlice, FieldRequest, FileId, LanguageNaming, NoteRequest, Offset, Position, RenderContext,
    RenderOutcome, RenderRequest, SourcePath, Symbols, TreeRead as _, VisitRequest, WalkRequest,
    WordRequest,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// An attribute receiver with nested attribute and subscript operands.
pub(super) struct Receiver;

impl ReplayCase<RecordingKit> for Receiver {
    const OPERATION: OperationId = OperationId::new("render.receiver");
    type Prepared = (
        crate::support::contract::FixtureLanguage<ryo_replay::ComponentKit>,
        Vec<u8>,
    );
    type Expected = String;
    type Output<'a> = Result<String, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let language = crate::support::contract::FixtureLanguage::linked(
            kit.at_point("ryo_python::domain::rendering::service::RenderingService.render"),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: (language, capture.file("input.txt")?.to_vec()),
            expected: String::from_utf8(capture.file("expected.txt.capture")?.to_vec())
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }

    fn run((language, input): &mut Self::Prepared) -> Self::Output<'_> {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("render/input.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(input.as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let context = RenderContext::from("attribute-receiver".to_owned());
        let mut result = Err(ReplayError::new("missing tuple expression"));
        language
            .walk()
            .open()
            .visit(
                request,
                &mut language.tree(),
                &mut Symbols::default(),
                &mut |file, _| {
                    // The tuple occupies bytes 9..29, excluding the assignment and newline.
                    let count = usize::from(file.tree.node_count());
                    let Some(node) = (0..count)
                        .filter_map(|n| u32::try_from(n).ok())
                        .map(Position::from)
                        .find(|&position| {
                            let span = file.tree.span_of(position);
                            span.start == Offset::from(9_u32) && span.end == Offset::from(29_u32)
                        })
                    else {
                        return;
                    };
                    result = match file.facts.render(
                        RenderRequest {
                            node,
                            context: &context,
                        },
                        file.fact_words,
                    ) {
                        Ok(RenderOutcome::Rendered(id)) => String::from_utf8(
                            <&[u8]>::from(ryo_language::TextBytes::from(&file.fact_words[id]))
                                .to_vec(),
                        )
                        .map_err(|error| ReplayError::new(error.to_string())),
                        other => Err(ReplayError::new(format!("tuple render returned {other:?}"))),
                    };
                },
            )
            .map_err(|error| ReplayError::new(format!("render walk failed: {error:?}")))?;
        result
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "rendered-text",
            actual.and_then(|text| {
                if &text == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, got {text:?}"
                    )))
                }
            }),
        );
    }
}
