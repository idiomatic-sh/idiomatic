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

/// Bind a provider fixture to its selected instruments.
/// Shared by conformance and independently timed row replays.
#[macro_export]
macro_rules! provider_fixture {
    ($link:path) => {
        /// Fixture composition with the caller's selected instrument kit.
        pub(crate) struct FixtureLanguage;
        impl FixtureLanguage {
            /// Link the ordinary production configuration.
            pub(crate) fn linked<I: ryo_language::Instruments>(kit:I) -> Result<ryo_language::connection::types::LanguageConnection<impl ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort,impl ryo_language::project::concepts::linked::interface::LinkedServicePort>,ryo_language::author::errors::FixedNamesError> {
                Self::with(kit, $link)
            }
            /// Bind an explicitly configured language to the selected kit.
            pub(crate) fn with<I: ryo_language::Instruments, W,P,E>(
                kit:I,
                link:impl FnOnce(I)->Result<ryo_language::connection::types::LanguageConnection<W,P>,E>,
            )->Result<ryo_language::connection::types::LanguageConnection<W,P>,E>{
                link(kit)
            }
        }
    };
}

/// Exercise both recognition outcomes through the provider's public walk. Each has a
/// separate dispatch and an independently verified path and answer.
#[macro_export]
macro_rules! recognition_cases {
    ($suite:expr, $paths:expr, $provider:ty, $point:literal $(,)?) => {{
        $crate::recognition_cases!(@case $suite, $paths, $provider, $point, "language.recognizes", "accepted.txt", "reads.txt");
        $crate::recognition_cases!(@case $suite, $paths, $provider, $point, "language.declines", "declined.txt", "declines.txt");
    }};
    (@case $suite:expr, $paths:expr, $provider:ty, $point:literal, $op:literal, $input:literal, $expected:literal) => {{
        struct NativePath;
        impl<W:ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort+'static,P:ryo_language::project::concepts::linked::interface::LinkedServicePort+'static> $crate::rows::PathQuery<ryo_language::connection::types::LanguageConnection<W,P>> for NativePath {
            type Provider = $provider;
            const OPERATION: $crate::OperationId = $crate::OperationId::new($op);
            const POINT: &'static str = $point;
            const INPUT: &'static str = $input;
            const REFERENCE: &'static str = $expected;
            fn classify(port: &ryo_language::connection::types::LanguageConnection<W,P>, path: &str) -> &'static str {
                match port.as_ref().walk.recognizes(ryo_language::author::types::SourcePath::from(path)) {
                    ryo_language::connection::types::Recognition::Reads => "reads",
                    ryo_language::connection::types::Recognition::Declines => "declines",
                }
            }
        }
        $suite.run_with::<$crate::rows::CapturedPath<NativePath,_>,_>(&$paths,$crate::rows::bind(<$provider>::open))?;
    }};
}

/// Request the file note through the linked walk and check its recorded bytes.
/// Also validate the static import rows from the same input with the provider's
/// ordinary fixture decoder. Only the selected extraction or codec span is timed.
#[macro_export]
macro_rules! note_case {
    ($suite:expr, $root:expr, $provider:ty, $file:literal, $point:literal $(,)?) => {
        $crate::note_case!($suite, $root, $provider, $file, "notes.write", $point);
    };
    ($suite:expr, $root:expr, $provider:ty, $file:literal, $op:literal, $point:literal $(,)?) => {{
        use ryo_language as language;
        use $crate::rows::RowProvider as Fixture;
        struct NoteWrite;
        impl<
            W: ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort
                + 'static,
            P: ryo_language::project::concepts::linked::interface::LinkedServicePort + 'static,
        >
            $crate::ReplayCase<
                $crate::RecordingKit,
                $crate::rows::ProviderInput<
                    $provider,
                    ryo_language::connection::types::LanguageConnection<W, P>,
                >,
            > for NoteWrite
        {
            const OPERATION: $crate::OperationId = $crate::OperationId::new($op);
            type Prepared = (
                ryo_language::connection::types::LanguageConnection<W, P>,
                Vec<u8>,
            );
            type Expected = Vec<u8>;
            type Output<'a> = Result<Vec<u8>, $crate::ReplayError>;

            fn prepare(
                capture: &$crate::Capture,
                (kit, open): $crate::rows::ProviderInput<
                    $provider,
                    ryo_language::connection::types::LanguageConnection<W, P>,
                >,
            ) -> Result<$crate::Preparation<Self::Prepared, Self::Expected>, $crate::ReplayError>
            {
                let source = capture.file($file)?;
                let note = capture.file("note.bin")?;
                if note.is_empty()
                    || capture.file("expected.rs")?
                        != include_bytes!("../fixtures/relations/static_import/expected.rs")
                {
                    return Err($crate::ReplayError::new(
                        "missing note or stale import oracle",
                    ));
                }
                let port = open(
                    <$provider as ::core::default::Default>::default(),
                    kit.at_point($point),
                )?;
                let selection = language::Relation::StaticImport;
                let rows = <$provider as Fixture<
                    ryo_language::connection::types::LanguageConnection<W, P>,
                >>::read(
                    &port, selection, concat!("static_import/", $file), source
                )?;
                if rows.is_empty()
                    || rows != <$provider as $crate::rows::RowOracle>::expected(selection, None)?
                {
                    return Err($crate::ReplayError::new(
                        "note source disagrees with typed import rows",
                    ));
                }
                Ok($crate::Preparation {
                    prepared: (port, source.to_vec()),
                    expected: note.to_vec(),
                })
            }

            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                let request = language::connection::types::VisitRequest {
                    request: language::connection::types::WalkRequest {
                        path: language::author::types::SourcePath::from(concat!(
                            "static_import/",
                            $file
                        )),
                        file: language::FileId::from(0_u32),
                        source: language::author::types::ByteSlice::from(state.1.as_slice()),
                        fields: language::connection::types::FieldRequest::Wanted,
                        fills: language::connection::types::FillDemand::Unwanted,
                    },
                    naming: language::connection::types::LanguageNaming::Detected,
                    notes: language::connection::types::NoteRequest::Wanted,
                    words: language::connection::types::WordRequest::Wanted,
                };
                use language::connection::concepts::{
                    facts::interface::FileFactsServicePort,
                    typed_reader::{
                        interface::{
                            ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _,
                        },
                        types::NumberedFile,
                    },
                    walk_engine::interface::NumberedReaderServicePort,
                };
                struct Note(Vec<u8>);
                struct Receiver<'a>(&'a mut Note);
                impl NumberedConsumerServicePort for Note {
                    type Session<'a, F: FileFactsServicePort + 'a> = Receiver<'a>;
                }
                impl<'a, F: FileFactsServicePort> From<(&'a mut Note, &'a mut F)> for Receiver<'a> {
                    fn from((note, _): (&'a mut Note, &'a mut F)) -> Self {
                        Self(note)
                    }
                }
                impl ConsumeServicePort for Receiver<'_> {
                    fn consume(
                        self,
                        file: NumberedFile<'_>,
                        _: &mut language::author::concepts::symbol_table::types::Symbols,
                    ) {
                        self.0.0.extend_from_slice(file.notes.as_ref());
                    }
                }
                fn collect<R: NumberedReaderServicePort>(
                    mut reader: R,
                    request: language::connection::types::VisitRequest<'_>,
                ) -> Result<Vec<u8>, $crate::ReplayError> {
                    let mut note = Note(Vec::new());
                    R::Session::from((&mut reader, &mut note))
                        .visit(
                            request,
                            &mut language::author::concepts::symbol_table::types::Symbols::default(
                            ),
                        )
                        .map_err(|err| $crate::ReplayError::new(format!("walk failed: {err:?}")))?;
                    Ok(note.0)
                }
                collect(state.0.as_ref().walk.open(), request)
            }

            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut $crate::OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                checks.check(
                    "note-bytes",
                    actual.and_then(|bytes| {
                        if bytes == *expected {
                            Ok(())
                        } else {
                            Err($crate::ReplayError::new(
                                "encoded note differs from the recorded bytes",
                            ))
                        }
                    }),
                );
            }
        }
        $suite.run_with::<NoteWrite, _>(
            $root.join("static_import/case.toml"),
            $crate::rows::bind(<$provider>::open),
        )?;
    }};
}

/// Resolve one supplied note through the public project reader. Providers use their
/// normal conformance collectors to check the exact analyzed-source answer.
#[macro_export]
macro_rules! note_read_case {
    ($suite:expr, $root:expr, $provider:ty, $point:literal, $path:literal, $($rest:tt)*) => {
        $crate::note_read_case!(@select $suite, $root, $provider, "notes.read", $point, $path, $($rest)*);
    };
    (@select $suite:expr, $root:expr, $provider:ty, $op:literal, $point:literal, $path:literal,
     $input:literal, $collector:path, |$out:ident| $analyzed:expr $(, $manifest:literal)? $(,)?) => {{
        use ryo_language as language;
        struct NoteRead;
        impl<W:ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort+'static,P:ryo_language::project::concepts::linked::interface::LinkedServicePort+'static> $crate::ReplayCase<$crate::RecordingKit,$crate::rows::ProviderInput<$provider,ryo_language::connection::types::LanguageConnection<W,P>>> for NoteRead {
            const OPERATION: $crate::OperationId = $crate::OperationId::new($op);
            type Prepared = (ryo_language::connection::types::LanguageConnection<W,P>, Vec<u8>, Vec<language::connection::concepts::manifest::types::ManifestFile>, $crate::ComponentKit);
            type Expected = String;
            type Output<'a> = Result<String, $crate::ReplayError>;

            fn prepare(
                capture: &$crate::Capture,
                (kit,open): $crate::rows::ProviderInput<$provider,ryo_language::connection::types::LanguageConnection<W,P>>,
            ) -> Result<$crate::Preparation<Self::Prepared, Self::Expected>, $crate::ReplayError> {
                let text = |name: &str| String::from_utf8(capture.file(name)?.to_vec())
                    .map_err(|err| $crate::ReplayError::new(err.to_string()));
                let manifests = vec![$(language::connection::concepts::manifest::types::ManifestFile {
                    path: language::author::types::FilePath::from($manifest.to_owned()),
                    text: language::connection::concepts::manifest::types::ManifestText::from(text("manifest.txt")?),
                })?];
                let recorder = kit.at_point($point);
                Ok($crate::Preparation {
                    prepared: (
                        open(<$provider as ::core::default::Default>::default(),recorder.clone())?,
                        capture.file($input)?.to_vec(),
                        manifests,
                        recorder,
                    ),
                    expected: text("analyzed.txt")?,
                })
            }

            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                let request = language::connection::concepts::manifest::types::ProjectRequest {
                    root: &language::author::types::RootPath::from(String::from("fixture")),
                    repository: language::author::types::Repository::Given,
                    files: &[language::author::types::FilePath::from($path.to_owned())],
                    manifests: &state.2,
                    notes: &[language::author::types::ByteSlice::from(state.1.as_slice())],
                    wanted: &[language::Relation::AnalyzedSource],
                    observed_entries: &language::author::types::ObservedEntries::default(),
                    given_inventory: &language::author::types::GivenProjectInventory::default(),
                    search_scope: &language::author::types::ProjectSearchScope::default(),
                };
                let mut $out = $collector(state.3.clone());
                let mut rows = language::connection::concepts::project_rows::types::ProjectFileRows::default();
                let result = state.0.as_ref().project.project(&request, &mut language::author::concepts::symbol_table::types::Symbols::default(), &mut rows);
                // Preserve the error oracle too. A refused read must not hide any emitted rows.
                {
                    let _delivered = ryo_language::connection::concepts::project_rows::types::Delivery::from((&mut rows, &mut $out));
                }
                if rows != ryo_language::connection::concepts::project_rows::types::ProjectFileRows::default() {
                    return Err($crate::ReplayError::new("undelivered analyzed-source rows"));
                }
                match result {
                    Ok(resolved) if resolved.refused.is_empty() && $analyzed => Ok(format!("analyzed {}\n", $path)),
                    Err(language::connection::errors::ProjectError::Context { reason }) if $analyzed => Ok(format!("context {}\n", reason.as_ref())),
                    other => Err($crate::ReplayError::new(format!("unexpected analyzed-source result: {other:?}"))),
                }
            }

            fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut $crate::OracleChecks)
            where Self::Prepared: 'a {
                checks.check("project-answer", actual.and_then(|answer| {
                    if answer == *expected {
                        Ok(())
                    } else {
                        Err($crate::ReplayError::new(format!("expected {expected:?}, got {answer:?}")))
                    }
                }));
            }
        }
        $suite.run_with::<NoteRead,_>($root.join("static_import/case.toml"),$crate::rows::bind(<$provider>::open))?;
    }};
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

/// Register independent manifest items using the provider's ordinary project fixture loader.
/// Preparation checks every walked file against the capture before any project reader runs.
#[macro_export]
macro_rules! manifest_cases {
    (@id $name:literal) => { concat!("manifest.", $name) };
    (@id $name:literal, $operation:literal) => { $operation };
    ($suite:expr, $provider:ty, $fixture:ty, $load:path, $read:path;
        $($relation:ident, $name:literal, $folder:literal, $point:literal $(as $operation:literal)?;)+
    ) => {{
        use ryo_language as language;
        let root = ::std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/manifests");
        $({
            struct ManifestCase;
            impl<W:ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort+'static,P:ryo_language::project::concepts::linked::interface::LinkedServicePort+'static> $crate::ReplayCase<$crate::RecordingKit,$crate::rows::ProviderInput<$provider,ryo_language::connection::types::LanguageConnection<W,P>>> for ManifestCase {
                const OPERATION: $crate::OperationId = $crate::OperationId::new($crate::manifest_cases!(@id $name $(, $operation)?));
                type Prepared = (ryo_language::connection::types::LanguageConnection<W,P>, $fixture, $crate::ComponentKit);
                type Expected = String;
                type Output<'a> = Result<String, $crate::ReplayError>;

                fn prepare(
                    capture: &$crate::Capture,
                    (kit,open): $crate::rows::ProviderInput<$provider,ryo_language::connection::types::LanguageConnection<W,P>>,
                ) -> Result<$crate::Preparation<Self::Prepared, Self::Expected>, $crate::ReplayError> {
                    let recorder = kit.at_point($point);
                    let port = open(<$provider as ::core::default::Default>::default(),recorder.clone())?;
                    let fixture = $load(&port, capture, $folder).map_err($crate::ReplayError::new)?;
                    let expected = String::from_utf8(capture.file(concat!($name, ".txt"))?.to_vec())
                        .map_err(|error| $crate::ReplayError::new(error.to_string()))?;
                    Ok($crate::Preparation { prepared: (port, fixture, recorder), expected })
                }

                fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                    $read(&state.0, &state.1, $folder, language::Relation::$relation, state.2.clone())
                        .map_err($crate::ReplayError::new)
                }

                fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut $crate::OracleChecks)
                where Self::Prepared: 'a {
                    checks.check("project-answer", actual.and_then(|answer| {
                        if answer == *expected {
                            Ok(())
                        } else {
                            Err($crate::ReplayError::new(format!("expected {expected:?}, got {answer:?}")))
                        }
                    }));
                }
            }
            $suite.run_with::<ManifestCase,_>(root.join("case.toml"),$crate::rows::bind(<$provider>::open))?;
        })+
    }};
}

/// Register a project fixture already used by conformance with the same catalog row decoder.
#[macro_export]
macro_rules! decoded_manifest_rows {
    ($loaded:ty, $decode:path, $collect:path) => {
        /// Read just the selected relation, retaining all decoded columns and partial reports.
        pub(super) fn replay_manifest(
            linked: &ryo_language::connection::types::LanguageConnection<impl ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort,impl ryo_language::project::concepts::linked::interface::LinkedServicePort>,
            loaded: &$loaded,
            folder: &str,
            relation: Relation,
            recorder: $crate::ComponentKit,
        ) -> Result<String, String> {
            let paths: Vec<&str> = loaded.files.iter().map(AsRef::<str>::as_ref).collect();
            let files: Vec<FilePath> = paths
                .iter()
                .map(|path| FilePath::from((*path).to_owned()))
                .collect();
            let notes: Vec<ByteSlice<'_>> = loaded.notes.iter().map(ByteSlice::from).collect();
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/manifests")
                .join(folder);
            let request = ProjectRequest {
                root: &RootPath::from(root.to_string_lossy().into_owned()),
                repository: Repository::Disk,
                search_scope: &ProjectSearchScope::default(),
                given_inventory: &GivenProjectInventory::default(),
                observed_entries: &ObservedEntries::default(),
                manifests: &loaded.manifests,
                files: &files,
                notes: &notes,
                wanted: &[relation],
            };
            let mut symbols = Symbols::default();
            let mut out = $collect(recorder);
            let mut rows = ryo_language::connection::concepts::project_rows::types::ProjectFileRows::default();
            let _resolved = linked.as_ref().project
                .project(&request, &mut symbols, &mut rows)
                .map_err(|error| error.to_string())?;
            {
                    let _delivered = ryo_language::connection::concepts::project_rows::types::Delivery::from((&mut rows, &mut out));
                }
                if rows != ryo_language::connection::concepts::project_rows::types::ProjectFileRows::default() {
                    return Err(String::from("undelivered manifest rows"));
                }
            let answer = $decode(&out, &symbols, &paths, &loaded.file_bytes, "", relation);
            if answer.is_empty()
                || out.rows().len() != 1
                || out.partials().keys().any(|key| *key != relation)
            {
                return Err(format!(
                    "expected one nonempty manifest relation, got {out:?}"
                ));
            }
            Ok(format!(
                "{answer:?}\npartials {:?}\n",
                out.partials().get(&relation)
            ))
        }
    };
}

/// Check every numbered kind, including the boundaries between grammar groups.
/// Link before sampling so vocabulary construction at registration cannot satisfy the clock.
#[macro_export]
macro_rules! vocabulary_case {
    ($suite:expr, $path:expr, $provider:ty, $language:literal, $point:literal $(,)?) => {{
        $crate::vocabulary_case!(@ordered $suite, $path, $provider, $language, $point,
            kinds, WalkKinds, "syntax.kind_names", "ordered-kinds");
    }};
    (fields; $suite:expr, $path:expr, $provider:ty, $language:literal, $point:literal $(,)?) => {{
        $crate::vocabulary_case!(@ordered $suite, $path, $provider, $language, $point,
            fields, FieldNames, "fields.names", "ordered-fields");
    }};
    (@ordered $suite:expr, $path:expr, $provider:ty, $language:literal, $point:literal,
        $column:ident, $output:ident, $operation:literal, $check:literal) => {{
        struct Vocabulary;
        impl<W:ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort+'static,P:ryo_language::project::concepts::linked::interface::LinkedServicePort+'static> $crate::ReplayCase<$crate::RecordingKit,$crate::rows::ProviderInput<$provider,ryo_language::connection::types::LanguageConnection<W,P>>> for Vocabulary {
            const OPERATION: $crate::OperationId = $crate::OperationId::new($operation);
            type Prepared = ryo_language::connection::types::LanguageConnection<W,P>;
            type Expected = String;
            type Output<'a> = ryo_language::connection::concepts::vocabulary::types::$output;

            fn prepare(
                capture: &$crate::Capture,
                (kit,open): $crate::rows::ProviderInput<$provider,ryo_language::connection::types::LanguageConnection<W,P>>,
            ) -> Result<$crate::Preparation<Self::Prepared, Self::Expected>, $crate::ReplayError>
            {
                if capture.file("language.txt")? != concat!($language, "\n").as_bytes() {
                    return Err($crate::ReplayError::new("wrong vocabulary provider"));
                }
                let expected = std::str::from_utf8(capture.file("expected.txt")?)
                    .map_err(|err| $crate::ReplayError::new(err.to_string()))?;
                if expected.is_empty() || expected.lines().any(str::is_empty) {
                    return Err($crate::ReplayError::new("empty vocabulary or name"));
                }
                Ok($crate::Preparation {
                    prepared: open(<$provider as ::core::default::Default>::default(),kit.at_point($point))?,
                    expected: expected.to_owned(),
                })
            }

            fn run(port: &mut Self::Prepared) -> Self::Output<'_> {
                port.as_ref().walk.vocabulary().$column
            }

            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut $crate::OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                let mut names = actual.0.into_iter().map(<&str>::from);
                let mut grammar = expected.lines();
                let mut index = 0;
                let verdict = loop {
                    match (grammar.next(), names.next()) {
                        (None, None) => break Ok(()),
                        (left, right) if left == right => index += 1,
                        (left, right) => {
                            break Err($crate::ReplayError::new(format!(
                                "{} at {index}: expected {left:?}, got {right:?}", $check
                            )));
                        }
                    }
                };
                checks.check($check, verdict);
            }
        }
        $suite.run_with::<Vocabulary,_>(&$path,$crate::rows::bind(<$provider>::open))?;
    }};
}
