//! Resolve captured Django token and property text through the released public readers.
use crate::builder;
use crate::builder::Trace;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_tree::tree_read::types::{PropertyText, TokenText};
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;

/// Read the original tokens and their property text.
pub(crate) struct TextReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for TextReplay {
    const OPERATION: OperationId = OperationId::new("tree.tree_text.read");
    type Prepared = (F::File, u32, Vec<(u32, u16)>);
    type Expected = (Vec<Option<String>>, Vec<String>);
    type Output<'a> = (Vec<TokenText<'a>>, Vec<PropertyText<'a>>);
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        let tree = builder::restored(&trace, &kit);
        let n = u32::try_from(trace.elements.len())
            .map_err(|expected| ReplayError::new(expected.to_string()))?;
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)?
            != u64::from(n)
                + u64::try_from(trace.properties.len())
                    .map_err(|error| ReplayError::new(error.to_string()))?
        {
            return Err(ReplayError::new("wrong tree text inventory"));
        }
        let (properties, names) = trace
            .properties
            .into_iter()
            .map(|(i, property, text)| ((i, property), text))
            .unzip();
        Ok(Preparation {
            prepared: (tree, n, properties),
            expected: (
                trace
                    .elements
                    .into_iter()
                    .map(|expected| expected.8)
                    .collect(),
                names,
            ),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        (
            (0..state.1).map(|i| state.0.decoded_of(i.into())).collect(),
            state
                .2
                .iter()
                .map(|&(i, property)| state.0.property_of(i.into(), property.into()))
                .collect(),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        builder::check(
            checks,
            "original-and-decoded-token-text",
            actual
                .0
                .iter()
                .map(|reply| match reply {
                    TokenText::Decoded(value) => Some(<&str>::from(*value)),
                    TokenText::AsWritten => None,
                })
                .eq(expected.0.iter().map(Option::as_deref)),
        );
        builder::check(
            checks,
            "property-text",
            actual
                .1
                .iter()
                .map(|reply| match reply {
                    PropertyText::Recorded(value) => Some(<&str>::from(*value)),
                    PropertyText::Unrecorded => None,
                })
                .eq(expected.1.iter().map(|text| Some(text.as_str()))),
        );
    }
}

/// Resolve a known parser property from a populated file.
pub(crate) struct PropertyReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for PropertyReplay {
    const OPERATION: OperationId = OperationId::new("tree.text.property");
    type Prepared = (F::File, u32, u16);
    type Expected = String;
    type Output<'a> = PropertyText<'a>;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one property search"));
        }
        let trace = Trace::load(capture)?;
        let tree = builder::restored(&trace, &kit);
        let (at, id, text) = trace
            .properties
            .into_iter()
            .find(|(_, _, text)| !text.is_empty())
            .ok_or_else(|| ReplayError::new("missing recorded property"))?;
        Ok(Preparation {
            prepared: (tree, at, id),
            expected: text,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.property_of(state.1.into(), state.2.into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        builder::check(
            checks,
            "recorded-property",
            actual == PropertyText::Recorded(expected.as_str().into()),
        );
    }
}
