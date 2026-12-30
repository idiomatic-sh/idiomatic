//! Replay one typed row producer against independently authored, digest-checked fixture rows.
use crate::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fmt::{Debug, Display},
    fs,
    marker::PhantomData,
    path::{Path, PathBuf},
};

/// One independent reference per fixture family, shared by all tested ports.
pub trait RowOracle: Default {
    /// Typed selection sent to the production component.
    type Selection: Copy;
    /// Comparable cell in the authored reference rows.
    type Cell: Debug + PartialEq;
    /// Return the authored expectations for this selection.
    ///
    /// # Errors
    /// Returns a missing independently authored reference.
    fn expected(
        selection: Self::Selection,
        file: Option<&str>,
    ) -> Result<Vec<Vec<Self::Cell>>, ReplayError>;
}

/// Decode production rows into the same cells regardless of port implementation.
pub trait RowProvider<Port>: RowOracle {
    /// Run the selected production component on the supplied fixture and decode its actual rows.
    ///
    /// # Errors
    /// Returns a production or decoding failure.
    fn read(
        port: &Port,
        selection: Self::Selection,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Self::Cell>>, ReplayError>;
}

/// A provider constructor bound by the caller so its private engine types stay inferred.
pub type ProviderInput<Family, Port> = (
    RecordingKit,
    fn(Family, ComponentKit) -> Result<Port, ReplayError>,
);

/// Supply a fresh provider factory on each preparation, before entering the measurement.
/// The constructor must accept the oracle’s family token. Its implementation
/// selects the provider, which the replay checks against independent expected rows.
pub fn bind<Family, Port>(
    open: fn(Family, ComponentKit) -> Result<Port, ReplayError>,
) -> impl Fn(RecordingKit) -> ProviderInput<Family, Port> {
    move |kit| (kit, open)
}

/// One selectable operation and its independently recorded artifacts.
pub trait RowSelection<Port> {
    /// Family supplying this operation.
    type Provider: RowProvider<Port>;
    /// Public replay selector.
    const OPERATION: OperationId;
    /// Time this production point feeding the rows. For a declared batch clock,
    /// the harness verifies and sums the individual non-overlapping calls.
    const ENTRY_POINT: Option<&'static str> = None;
    /// Typed production operation to invoke.
    const SELECTION: <Self::Provider as RowOracle>::Selection;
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
pub struct CapturedRows<S, Port>(PhantomData<fn() -> (S, Port)>);

impl<Port: 'static, S: RowSelection<Port>>
    ReplayCase<RecordingKit, ProviderInput<S::Provider, Port>> for CapturedRows<S, Port>
where
    <S::Provider as RowOracle>::Cell: crate::Counterexample<Self>,
{
    const OPERATION: OperationId = S::OPERATION;
    type Prepared = (Port, Vec<u8>);
    type Expected = Vec<Vec<<S::Provider as RowOracle>::Cell>>;
    type Output<'a>
        = Result<Vec<Vec<<S::Provider as RowOracle>::Cell>>, ReplayError>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (kit, open): ProviderInput<S::Provider, Port>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.file("expected.rs")? != S::EXPECTED_SOURCE {
            return Err(ReplayError::new(
                "compiled row oracle differs from captured expected.rs",
            ));
        }
        let expected = S::Provider::expected(S::SELECTION, S::GROUPED.then_some(S::SHOWN))?;
        Ok(Preparation {
            prepared: (
                open(
                    S::Provider::default(),
                    match S::ENTRY_POINT {
                        Some(name)
                            if capture
                                .reference()
                                .batch_clocks
                                .contains_key(<&str>::from(S::OPERATION)) =>
                        {
                            kit.at_batch_point(name)
                        }
                        Some(name) => kit.at_point(name),
                        None => kit.lending(),
                    },
                )?,
                capture.file(S::INPUT)?.to_vec(),
            ),
            expected,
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
    ($suite:expr, $root:expr, $provider:ty, $selection:ident; $( $case:ident $(as $variant:ident)? $(at $point:literal)? => ($op:literal, $folder:literal, $file:literal $(, $shown:literal)?) ),+ $(,)?) => { {
        $(
            struct $case;
            impl<Port> $crate::rows::RowSelection<Port> for $case where $provider: $crate::rows::RowProvider<Port,Selection=$selection> {
                type Provider = $provider;
                const OPERATION: $crate::OperationId = $crate::OperationId::new($op);
                const SELECTION: $selection = $crate::row_cases!(@relation $selection, $case $(, $variant)?);
                const GROUPED: bool = $crate::row_cases!(@grouped $($variant)?);
                $(const ENTRY_POINT: Option<&'static str> = Some($point);)?
                const INPUT: &'static str = $file;
                const SHOWN: &'static str = $crate::row_cases!(@shown $folder, $file $(, $shown)?);
                const EXPECTED_SOURCE: &'static [u8] = include_bytes!(concat!("../fixtures/relations/", $folder, "/expected.rs"));
            }
            $suite.run_with::<$crate::rows::CapturedRows<$case,_>,_>($root.join($folder).join("case.toml"),$crate::rows::bind(<$provider>::open))?;
        )+
    } };
}

/// Check the provider's declared outcome, catalog width and all column lengths before decoding.
///
/// # Errors
/// Returns the observed mismatch when a partial outcome or malformed table would lose information.
pub fn validate_fill<A, T>(
    relation: impl Debug,
    answer: &A,
    expected: &A,
    columns: &[Vec<T>],
    width: usize,
) -> Result<(), ReplayError>
where
    A: Debug + PartialEq,
{
    if answer != expected {
        return Err(ReplayError::new(format!(
            "{relation:?}: expected {expected:?} for the requested columns, observed {answer:?}"
        )));
    }
    if columns.len() != width {
        return Err(ReplayError::new(format!(
            "{relation:?}: expected {width} columns, observed {}",
            columns.len()
        )));
    }
    let rows = columns.first().map_or(0, Vec::len);
    if columns.iter().any(|column| column.len() != rows) {
        return Err(ReplayError::new(format!(
            "{relation:?}: column lengths differ"
        )));
    }
    Ok(())
}

/// Paths and decoder-visible file names for all sources of a single authored reference.
fn inputs(directory: &Path, member: &str) -> Result<Vec<(PathBuf, String)>, ReplayError> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory.join(member))? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix("input.") else {
            continue;
        };
        let shown = if rest.contains('.') { rest } else { name };
        files.push((entry.path(), format!("{member}/{shown}")));
    }
    if files.is_empty() {
        return Err(ReplayError::new(format!("{member}: no input files")));
    }
    files.sort();
    Ok(files)
}

/// Check one complete typed fixture per placed member. Each input opens its own linked provider
/// and root recorder. A multi-file fixture compares the combined, independently authored rows.
///
/// # Errors
/// Reports an unregistered, absent or repeated implementation, missing input, wrong child, broken
/// instrumentation span or different decoded answer.
pub fn check_item_contracts<F, S, C, P, E>(
    cases: Vec<F>,
    manifest: &str,
    parts: impl Fn(F) -> (&'static str, S, Vec<Vec<C>>),
    open: impl Fn(ComponentKit) -> Result<P, E>,
    read: impl Fn(&P, S, &str, &[u8]) -> Result<Vec<Vec<C>>, ReplayError>,
    file_reference: impl Fn(S, Option<&str>) -> Result<Vec<Vec<C>>, ReplayError>,
) -> Result<(), ReplayError>
where
    S: Copy,
    C: Debug + Ord,
    E: Display,
{
    if cases.is_empty() {
        return Err(ReplayError::new("collection has no registered unit cases"));
    }
    let root = Path::new(manifest);
    let collection = Path::new("src/domain/relations/collections/relations");
    let mut remaining = BTreeSet::new();
    for entry in fs::read_dir(root.join(collection))? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && entry.path().join("item.rs").is_file() {
            let _inserted = remaining.insert(entry.file_name());
        }
    }
    for case in cases {
        let (member, selection, mut expected) = parts(case);
        if !remaining.remove(OsStr::new(member)) {
            return Err(ReplayError::new(format!(
                "{member}: duplicate case or missing production item"
            )));
        }
        let source = root.join(collection).join(member).join("item.rs");
        let mut actual = Vec::new();
        let files = inputs(&root.join("tests/fixtures/relations"), member)?;
        let grouped = files.len() > 1;
        for (path, shown) in files {
            let bytes = fs::read(path)?;
            let root_kit = RecordingKit::default();
            let port = open(root_kit.lending()).map_err(|err| ReplayError::new(err.to_string()))?;
            root_kit.begin_sample();
            let mut rows = read(&port, selection, &shown, &bytes)?;
            root_kit.observations().and_then(|observed| observed.verify_source(&source))
                .map_err(|err| ReplayError::new(format!("{member}: expected one production item entry on the root kit for {shown}: {err}")))?;
            if grouped {
                let mut reference = file_reference(selection, Some(&shown))?;
                rows.sort();
                reference.sort();
                if rows != reference {
                    return Err(ReplayError::new(format!(
                        "{shown}: decoded rows {rows:?}, expected {reference:?}"
                    )));
                }
            }
            actual.extend(rows);
        }
        actual.sort();
        expected.sort();
        if expected.is_empty() || actual != expected {
            return Err(ReplayError::new(format!(
                "{member}: decoded rows {actual:?}, expected {expected:?}"
            )));
        }
    }
    if remaining.is_empty() {
        Ok(())
    } else {
        Err(ReplayError::new(format!(
            "production items without a unit contract: {remaining:?}"
        )))
    }
}

/// A provider operation that classifies one repository-relative path.
pub trait PathQuery<Port> {
    /// The ordinary provider composition used for the query.
    type Provider: RowProvider<Port>;
    /// Selectable operation.
    const OPERATION: OperationId;
    /// Production entry measured independently of provider construction.
    const POINT: &'static str;
    /// File containing the path sent to the provider.
    const INPUT: &'static str = "input.txt";
    /// File containing the expected classification.
    const REFERENCE: &'static str;
    /// Read the actual verdict through the provider's production port.
    fn classify(port: &Port, path: &str) -> &'static str;
}

/// Verify one path classification using digest-checked input and reference files.
#[derive(Debug)]
pub struct CapturedPath<Q, Port>(PhantomData<fn() -> (Q, Port)>);

impl<Port: 'static, Q: PathQuery<Port>> ReplayCase<RecordingKit, ProviderInput<Q::Provider, Port>>
    for CapturedPath<Q, Port>
{
    const OPERATION: OperationId = Q::OPERATION;
    type Prepared = (Port, String);
    type Expected = String;
    type Output<'a>
        = &'static str
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, open): ProviderInput<Q::Provider, Port>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let line = |file: &str| {
            let bytes = capture.file(file)?;
            let text =
                std::str::from_utf8(bytes).map_err(|err| ReplayError::new(err.to_string()))?;
            let value = text.strip_suffix('\n').unwrap_or(text);
            if value.is_empty() || value.contains(['\n', '\r']) {
                return Err(ReplayError::new(format!(
                    "{file}: expected one nonempty line"
                )));
            }
            Ok(value.to_owned())
        };
        Ok(Preparation {
            prepared: (
                open(Q::Provider::default(), kit.at_point(Q::POINT))?,
                line(Q::INPUT)?,
            ),
            expected: line(Q::REFERENCE)?,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Q::classify(&state.0, &state.1)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "path-classification",
            if expected == actual {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}

/// Recover a provider file name after authenticating its on-disk fixture name and bytes.
/// Replay-only manifests carry a final `.fixture` so workspace discovery cannot treat
/// intentionally malformed inputs as package definitions. Ordinary conformance fixtures
/// keep their original names.
///
/// # Errors
/// Refuses an input missing from the capture or changed since capture validation.
pub fn manifest_input(
    replay: Option<(&Capture, &str)>,
    mut path: String,
    bytes: &[u8],
) -> Result<String, String> {
    if let Some((capture, folder)) = replay {
        let name = format!("{folder}/{path}");
        if capture.file(&name).map_err(|error| error.to_string())? != bytes {
            return Err(format!("manifest input changed during preparation: {name}"));
        }
        if let Some(logical) = path.strip_suffix(".fixture") {
            path.truncate(logical.len());
        }
    }
    Ok(path)
}
