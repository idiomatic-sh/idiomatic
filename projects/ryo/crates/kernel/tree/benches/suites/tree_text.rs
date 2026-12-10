//! Resolve captured Django token and property text through the released public readers.
use crate::builder::{Trace, check, restored};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_tree::{FileTree, PropertyText, TokenText, TreeText as _};

/// Read the original tokens and their property text.
pub(crate) struct TextReplay;
impl<I: Instruments> ReplayCase<I> for TextReplay {
    const OPERATION: OperationId = OperationId::new("tree.tree_text.read");
    type Prepared = (FileTree<I>, u32, Vec<(u32, u16)>);
    type Expected = (Vec<Option<String>>, Vec<String>);
    type Output<'a> = (Vec<TokenText<'a>>, Vec<PropertyText<'a>>);
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        let tree = restored(&trace, kit);
        let n = u32::try_from(trace.elements.len())
            .map_err(|expected| ReplayError::new(expected.to_string()))?;
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)?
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
        check(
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
        check(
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
