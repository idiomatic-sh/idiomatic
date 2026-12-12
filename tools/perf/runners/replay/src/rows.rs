//! Replay one typed row producer against independently authored, digest-checked fixture rows.
use crate::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::{fmt::Debug, marker::PhantomData};

/// Typed ports and row decoding owned by one fixture family.
pub trait RowProvider {
    /// Typed selection sent to the production component.
    type Selection: Copy;
    /// Production port composed from the supplied recorder.
    type Port: 'static;
    /// Comparable cell in the authored reference rows.
    type Cell: Debug + PartialEq;
    /// Compose the provider for an isolated call.
    ///
    /// # Errors
    /// Returns a wiring failure.
    fn open(kit: ComponentKit) -> Result<Self::Port, ReplayError>;
    /// Return the authored expectations for this selection.
    ///
    /// # Errors
    /// Returns a missing independently authored reference.
    fn expected(
        selection: Self::Selection,
        file: Option<&str>,
    ) -> Result<Vec<Vec<Self::Cell>>, ReplayError>;
    /// Run the selected production component on the supplied fixture and decode its actual rows.
    ///
    /// # Errors
    /// Returns a production or decoding failure.
    fn read(
        port: &Self::Port,
        selection: Self::Selection,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Self::Cell>>, ReplayError>;
}

/// One selectable operation and its independently recorded artifacts.
pub trait RowSelection {
    /// Family supplying this operation.
    type Provider: RowProvider;
    /// Public replay selector.
    const OPERATION: OperationId;
    /// Typed production operation to invoke.
    const SELECTION: <Self::Provider as RowProvider>::Selection;
    /// File name in the capture directory.
    const INPUT: &'static str;
    /// Fixture-visible path used in result cells.
    const SHOWN: &'static str;
    /// Select rows belonging to this file from a multi-file reference artifact.
    const GROUPED: bool = false;
    /// Rust source compiled into the fixture's independent row oracle.
    const EXPECTED_SOURCE: &'static [u8];
}

/// Replay implementation for a single declared row capture.
#[derive(Debug)]
pub struct CapturedRows<S>(PhantomData<S>);

impl<S: RowSelection> ReplayCase<RecordingKit> for CapturedRows<S> {
    const OPERATION: OperationId = S::OPERATION;
    type Prepared = (<S::Provider as RowProvider>::Port, Vec<u8>);
    type Expected = Vec<Vec<<S::Provider as RowProvider>::Cell>>;
    type Output<'a>
        = Result<Vec<Vec<<S::Provider as RowProvider>::Cell>>, ReplayError>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.file("expected.rs")? != S::EXPECTED_SOURCE {
            return Err(ReplayError::new(
                "compiled row oracle differs from captured expected.rs",
            ));
        }
        Ok(Preparation {
            prepared: (
                S::Provider::open(kit.component())?,
                capture.file(S::INPUT)?.to_vec(),
            ),
            expected: S::Provider::expected(S::SELECTION, S::GROUPED.then_some(S::SHOWN))?,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        S::Provider::read(&state.0, S::SELECTION, S::SHOWN, &state.1)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "decoded-rows",
            actual.and_then(|rows| {
                if rows == *expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, got {rows:?}"
                    )))
                }
            }),
        );
    }
}

/// Register a family of independently selectable row fixtures. The provider owns its typed
/// selection, decoding and authored rows. Each selection's compiled oracle and runtime input
/// must match the digest-checked capture.
#[macro_export]
macro_rules! row_cases {
    (@relation $selection:ident, $case:ident) => { $selection::$case };
    (@relation $selection:ident, $case:ident, $variant:ident) => { $selection::$variant };
    (@grouped) => { false };
    (@grouped $variant:ident) => { true };
    (@shown $folder:literal, $file:literal, $shown:literal) => { $shown };
    (@shown $folder:literal, $file:literal) => { concat!($folder, "/", $file) };
    ($suite:expr, $root:expr, $provider:ty, $selection:ident; $( $case:ident $(as $variant:ident)? => ($op:literal, $folder:literal, $file:literal $(, $shown:literal)?) ),+ $(,)?) => { {
        $(
            struct $case;
            impl $crate::rows::RowSelection for $case {
                type Provider = $provider;
                const OPERATION: $crate::OperationId = $crate::OperationId::new($op);
                const SELECTION: <$provider as $crate::rows::RowProvider>::Selection = $crate::row_cases!(@relation $selection, $case $(, $variant)?);
                const GROUPED: bool = $crate::row_cases!(@grouped $($variant)?);
                const INPUT: &'static str = $file;
                const SHOWN: &'static str = $crate::row_cases!(@shown $folder, $file $(, $shown)?);
                const EXPECTED_SOURCE: &'static [u8] = include_bytes!(concat!("../fixtures/relations/", $folder, "/expected.rs"));
            }
            $suite.run::<$crate::rows::CapturedRows<$case>>($root.join($folder).join("case.toml"))?;
        )+
    } };
}
