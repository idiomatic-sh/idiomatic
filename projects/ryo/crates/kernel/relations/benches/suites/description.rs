//! Replay captured capability and field-multiplicity queries on `DescriptionServicePort`.
use ryo_relations::description::{
    interface::DescriptionServicePort,
    types::{
        FieldCode, FieldMultiplicity, MultiValuedFields, PropertySupport, SyntaxProperty,
        SyntaxPropertyMask,
    },
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// One independently selected description service replay.
pub(crate) struct DescriptionReplay;

impl ReplayCase<RecordingKit> for DescriptionReplay {
    const OPERATION: OperationId = OperationId::new("relations.description");
    type Prepared = (SyntaxPropertyMask, MultiValuedFields, RecordingKit);
    type Expected = bool;
    type Output<'a> = (PropertySupport, FieldMultiplicity);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input = str::from_utf8(capture.file("capabilities.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        let mask = SyntaxPropertyMask::EMPTY | SyntaxProperty::StaticName;
        let fields = MultiValuedFields::EMPTY | FieldCode::from(3_u16);
        Ok(Preparation {
            prepared: (mask, fields, kit),
            expected: input == "StaticName",
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let service = ryo_relations::factory::new(state.2.clone());
        let support =
            DescriptionServicePort::property_support(&service, state.0, SyntaxProperty::StaticName);
        let mult =
            DescriptionServicePort::field_multiplicity(&service, state.1, FieldCode::from(3_u16));
        (support, mult)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let matched =
            *expected && actual == (PropertySupport::Supported, FieldMultiplicity::Multiple);
        checks.check(
            "capabilities",
            if matched {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected capability verdict"))
            },
        );
    }
}
