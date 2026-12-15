//! Verify the manifest's provenance and read its digest-pinned artifacts.
use super::schemas;
use crate::artifacts::{
    Artifacts, Calls, CaptureManifestDigest, ExpectedOutputs, PointCounts, RecordedName,
    RecordedOperation, RecordedPoint, VerifiedArtifactBytes,
};
use crate::error::{ReplayError, ReplayProblem};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path},
    sync::OnceLock,
};

/// Cached owned corpus names decoded once from `corpora.toml`.
static RAW_CORPORA: OnceLock<Result<Box<[RecordedName]>, ReplayProblem>> = OnceLock::new();

/// Cached `CorpusName` slices pointing into `RAW_CORPORA`.
static STANDARD_CORPORA_CACHE: OnceLock<Box<[crate::operation::CorpusName]>> = OnceLock::new();

/// Return the ordered standard corpora loaded from `corpora.toml`.
pub(crate) fn standard_corpora() -> Result<&'static [crate::operation::CorpusName], ReplayError> {
    let names = RAW_CORPORA
        .get_or_init(schemas::parse_embedded_corpora)
        .as_ref()
        .map_err(|problem| ReplayError::new(problem.description()))?;
    let slice = STANDARD_CORPORA_CACHE.get_or_init(|| {
        names
            .iter()
            .map(|name| crate::operation::CorpusName::new(name.0.as_ref()))
            .collect()
    });
    Ok(slice.as_ref())
}

/// Return each corpus whose manifest file is missing on disk.
pub(crate) fn missing_manifests(
    manifests: &[crate::artifacts::CorpusManifest],
) -> Vec<crate::operation::CorpusName> {
    manifests
        .iter()
        .filter_map(|entry| (!entry.manifest.is_file()).then_some(entry.corpus))
        .collect()
}

/// Decode the manifest, check its declarations and verify every artifact digest.
pub(crate) fn read(path: &Path) -> Result<Artifacts, ReplayError> {
    let fail =
        |error: &dyn std::fmt::Display| ReplayError::new(format!("{}: {error}", path.display()));
    let text = fs::read_to_string(path).map_err(|error| fail(&error))?;
    let manifest: schemas::Manifest = toml::from_str(&text).map_err(|error| fail(&error))?;
    if matches!(manifest.format, schemas::CaptureFormat::Unsupported) {
        return Err(fail(&ReplayProblem::UnsupportedFormat));
    }
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    if manifest.corpus_revision.trim().is_empty() || manifest.engine_revision.trim().is_empty() {
        return Err(fail(&ReplayProblem::MissingRevision));
    }
    let mut input_files = Vec::new();
    let mut answers = false;
    let mut files = BTreeMap::new();
    let parent = path
        .parent()
        .ok_or_else(|| fail(&ReplayProblem::MissingDirectory))?;
    for artifact in manifest.files {
        let relative = &artifact.path;
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(fail(&ReplayProblem::NonRelativeArtifact));
        }
        let bytes = fs::read(parent.join(relative)).map_err(|error| fail(&error))?;
        if format!("{:x}", Sha256::digest(&bytes)) != artifact.sha256 {
            return Err(fail(&format!(
                "digest mismatch for {}",
                artifact.path.display()
            )));
        }
        if artifact.roles.contains(&schemas::Role::Input) {
            input_files.push(artifact.path.clone());
        }
        answers |= artifact.roles.contains(&schemas::Role::Expected);
        if files
            .insert(artifact.path, VerifiedArtifactBytes(bytes))
            .is_some()
        {
            return Err(fail(&ReplayProblem::DuplicateArtifact));
        }
    }
    if input_files.is_empty() || !answers {
        return Err(fail(&ReplayProblem::MissingRoles));
    }
    let mut components = BTreeMap::new();
    for (operation, source) in manifest.components {
        if !source.starts_with("src")
            || source
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            || manifest
                .operations
                .get(&operation)
                .is_none_or(|&calls| calls == 0)
        {
            return Err(fail(&format!(
                "invalid component {operation} at {}",
                source.display()
            )));
        }
        let owner = parent
            .ancestors()
            .find(|dir| dir.join("Cargo.toml").is_file())
            .ok_or_else(|| fail(&"component capture has no owning crate"))?;
        let file = owner
            .join(&source)
            .canonicalize()
            .map_err(|error| fail(&error))?;
        let _previous = components.insert(RecordedOperation(operation), file);
    }
    let entry_clocks = decode_clocks(manifest.entry_clocks, &manifest.points, &components)
        .map_err(|error| fail(&error))?;
    let expected_outputs = decode_outputs(manifest.expected_outputs, &manifest.operations)
        .map_err(|error| fail(&error))?;
    Ok(Artifacts {
        expected_outputs,
        batch_clocks: decode_batches(
            &manifest.batch_clocks,
            &manifest.operations,
            &manifest.points,
            &components,
        )
        .map_err(|error| fail(&error))?,
        components,
        entry_clocks,
        files,
        inputs: input_files,
        digest: CaptureManifestDigest(digest),
        points: manifest.points.into_iter().map(decode_point).collect(),
        operations: manifest
            .operations
            .into_iter()
            .map(|(operation, count)| (RecordedOperation(operation), Calls(count)))
            .collect(),
    })
}

/// A batch must have exactly one point, once for each operation.
fn decode_batches(
    declarations: &BTreeMap<String, String>,
    operations: &BTreeMap<String, u64>,
    points: &[schemas::Expectation],
    components: &BTreeMap<RecordedOperation, std::path::PathBuf>,
) -> Result<BTreeMap<RecordedOperation, RecordedName>, ReplayError> {
    let mut result = BTreeMap::new();
    for (operation, name) in declarations {
        let count = operations.get(operation).copied().unwrap_or_default();
        let mut declared = points.iter().filter(|point| point.operation == *operation);
        if count < 2
            || !components.contains_key(operation.as_str())
            || !declared
                .next()
                .is_some_and(|point| point.point == *name && point.calls == count)
            || declared.next().is_some()
        {
            return Err(ReplayError::new(format!(
                "batch clock {name} requires exactly one matching production point with {count} calls for {operation}"
            )));
        }
        let _previous = result.insert(
            RecordedOperation(operation.clone()),
            RecordedName(name.clone().into()),
        );
    }
    Ok(result)
}

/// Resolve each opted-in clock against this capture's component and point inventories.
fn decode_clocks(
    declarations: BTreeMap<String, String>,
    points: &[schemas::Expectation],
    components: &BTreeMap<RecordedOperation, std::path::PathBuf>,
) -> Result<BTreeMap<RecordedOperation, RecordedName>, ReplayError> {
    let mut entry_clocks = BTreeMap::new();
    for (operation, name) in declarations {
        let declared = points
            .iter()
            .filter(|point| point.operation == operation && point.point == name);
        if !components.contains_key(operation.as_str())
            || !declared.map(|point| point.calls).eq([1])
        {
            return Err(ReplayError::new(format!(
                "entry clock {name} requires a registered component and a single captured call for {operation}"
            )));
        }
        let _previous =
            entry_clocks.insert(RecordedOperation(operation), RecordedName(name.into()));
    }
    Ok(entry_clocks)
}

/// Decode the caller's named counts or the two fields in historical Ryo captures.
fn decode_point(point: schemas::Expectation) -> RecordedPoint {
    let named = match point.totals {
        schemas::ReferenceCounts::Named { counts } => counts
            .into_iter()
            .map(|(key, value)| (RecordedName(key.into()), value.into()))
            .collect(),
        schemas::ReferenceCounts::Legacy {
            rows_in: inputs,
            rows_out: outputs,
        } => BTreeMap::from([
            (RecordedName(schemas::LEGACY_INPUT.into()), inputs.into()),
            (RecordedName(schemas::LEGACY_OUTPUT.into()), outputs.into()),
        ]),
    };
    RecordedPoint {
        operation: RecordedOperation(point.operation),
        name: RecordedName(point.point.into()),
        counts: PointCounts {
            calls: Calls(point.calls),
            named,
            outcomes: point
                .outcomes
                .into_iter()
                .map(|(name, amount)| (RecordedName(name.into()), Calls(amount)))
                .collect(),
        },
    }
}

/// Decode a verified shard of the original Ryo point capture.
pub(crate) fn index_input(
    bytes: &VerifiedArtifactBytes,
) -> Result<crate::artifacts::IndexArguments, ReplayError> {
    let input = str::from_utf8(&bytes.0).map_err(|error| ReplayError::new(error.to_string()))?;
    let span = toml::from_str::<schemas::SpanRecord<'_>>(input)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(crate::artifacts::IndexArguments {
        point: RecordedName(span.point.to_owned().into()),
        calls: Calls(span.calls),
        rows_in: span.rows_in.into(),
        rows_out: span.rows_out.into(),
    })
}

/// Bind each captured operation to its complete set of named output checks.
fn decode_outputs(
    declarations: BTreeMap<String, Vec<String>>,
    operations: &BTreeMap<String, u64>,
) -> Result<BTreeMap<RecordedOperation, ExpectedOutputs>, ReplayError> {
    if !declarations.keys().eq(operations.keys()) {
        return Err(ReplayError::new(
            "expected_outputs must cover exactly the declared operations",
        ));
    }
    declarations
        .into_iter()
        .map(|(operation, names)| {
            let mut outputs = std::collections::BTreeSet::new();
            if names.is_empty()
                || names.into_iter().any(|name| {
                    name.is_empty()
                        || name.trim() != name
                        || name.chars().any(char::is_control)
                        || !outputs.insert(name)
                })
            {
                return Err(ReplayError::new(format!(
                    "invalid or duplicate expected outputs for {operation}"
                )));
            }
            Ok((RecordedOperation(operation), ExpectedOutputs(outputs)))
        })
        .collect()
}
