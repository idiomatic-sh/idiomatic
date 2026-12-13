//! The shape of a requirements file, which the language does not control, and its conversion into the port's own types: one
//! requirement of PEP 508 on each line, comments after `#`, lines continued with a trailing `\`, `-r` and `--requirement` including
//! another file, `-e` and `--editable` a path or a URL, `-c` constraints and every other option named by pip not a requirement.
//!
//! A path in a file is taken from the directory of that file, and what a file includes is read as part of it, its requirements of the
//! kind of the file that holds them.

use super::constants::{
    AFTER_NAME, ARCHIVES, DEVELOPMENT, EGG, LONG_EDITABLE, LONG_REQUIREMENT, PREFIX, SCHEME,
    SCHEMES, SHORT_EDITABLE, SHORT_REQUIREMENT, SUFFIX, TRAILING_OPTIONS,
};
use crate::domain::packages::types::{
    Checkout, Declared, Interpreter, Location, ManifestDiagnostic, ManifestPath, Naming, Phase,
    Reason, Reference, Requirement, Validation, Written,
};
use crate::domain::patterns::types::{Directory, PatternPart};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::types::ManifestRead;
use ryo_language::{
    ByteSlice, DependencyFingerprint, DependencyKind, DependencyOrigin, FilePath, ManifestFile,
    NameText, Optionality, ProjectDependency, ProjectDependencyState, ToolMessage,
};

/// 128-bit FNV-1a offset basis for consulted include fingerprints.
const FNV1A_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
/// 128-bit FNV-1a prime for consulted include fingerprints.
const FNV1A_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// Computes a deterministic 128-bit FNV-1a fingerprint over included manifest bytes.
fn fingerprint_bytes(bytes: ByteSlice<'_>) -> DependencyFingerprint {
    let mut hash = FNV1A_OFFSET_BASIS;
    for byte in <&[u8]>::from(bytes) {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    DependencyFingerprint::from(hash)
}

/// What opens a comment, after the whitespace that sets it off.
const COMMENT: char = '#';

/// What ends a line that goes on in the next.
const CONTINUED: char = '\\';

/// What opens an option.
const OPTION: char = '-';

/// One logical non-empty line extracted from a requirements file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LogicalLineSchema(String);

/// The kind of requirement a file holds, from its name: `requirements-dev.txt` and `requirements/dev.txt` are for development.
fn kind_of(path: &ManifestPath) -> DependencyKind {
    let name = path.0.rsplit('/').next().unwrap_or_default();
    let stem = name
        .strip_prefix(PREFIX)
        .unwrap_or(name)
        .strip_suffix(SUFFIX)
        .unwrap_or(name);
    if DEVELOPMENT.contains(&stem) {
        DependencyKind::Dev
    } else {
        DependencyKind::Normal
    }
}

/// Strips an inline `# ...` comment (preceded by start-of-line or whitespace) and pushes the trimmed
/// line into `lines` when non-empty.
fn flush_logical(whole: NameText<'_>, lines: &mut Vec<LogicalLineSchema>) {
    let whole = <&str>::from(whole);
    let cut = whole
        .char_indices()
        .find(|(place, each)| {
            *each == COMMENT
                && whole.get(..*place).is_some_and(|before| {
                    before.chars().next_back().is_none_or(char::is_whitespace)
                })
        })
        .map_or(whole.len(), |(place, _)| place);
    let kept = whole.get(..cut).unwrap_or(whole).trim();
    if !kept.is_empty() {
        lines.push(LogicalLineSchema(kept.to_owned()));
    }
}

/// The lines of the text, each with its continuation joined and its comment cut, those left empty not among them.
fn logical(text: NameText<'_>) -> Vec<LogicalLineSchema> {
    let mut lines = Vec::new();
    let mut carried = String::new();
    for line in <&str>::from(text).lines() {
        if carried.is_empty() && line.trim_start().starts_with(COMMENT) {
            continue;
        }
        let joined = line.strip_suffix(CONTINUED);
        carried.push_str(joined.unwrap_or(line));
        if joined.is_some() {
            continue;
        }
        let whole = std::mem::take(&mut carried);
        flush_logical(NameText::from(whole.as_str()), &mut lines);
    }
    if !carried.is_empty() {
        flush_logical(NameText::from(carried.as_str()), &mut lines);
    }
    lines
}

/// The value of an option written `-r value`, `-rvalue`, `--requirement value` or `--requirement=value`.
fn option_value<'a>(
    line: NameText<'a>,
    short: NameText<'_>,
    long: NameText<'_>,
) -> Option<NameText<'a>> {
    let raw = <&str>::from(line);
    if let Some(rest) = raw.strip_prefix(<&str>::from(long)) {
        return match rest.chars().next() {
            Some('=') => rest
                .strip_prefix('=')
                .map(|value| NameText::from(value.trim())),
            Some(each) if each.is_whitespace() => Some(NameText::from(rest.trim())),
            Some(_) | None => None,
        };
    }
    raw.strip_prefix(<&str>::from(short))
        .map(|value| NameText::from(value.trim()))
}

/// What the text before a requirement's end is: a name of a distribution, with what may follow it.
fn names_a_distribution(text: NameText<'_>) -> Option<()> {
    let raw = <&str>::from(text);
    let end = raw
        .bytes()
        .position(|byte| !(byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')))
        .unwrap_or(raw.len());
    let starts = raw
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric());
    let follows = raw
        .get(end..)
        .and_then(|after| after.chars().next())
        .is_none_or(|each| AFTER_NAME.contains(each));
    (end > 0 && starts && follows).then_some(())
}

/// What a line that writes no name of a distribution writes for its name: nothing, and the marker it carries, if any.
fn unnamed(text: NameText<'_>) -> Written {
    let value = <&str>::from(text)
        .split_once(';')
        .map_or_else(String::new, |(_, marker)| format!(" ; {}", marker.trim()));
    Written(value.into())
}

/// Wire shape accumulated while walking a requirements file and its `-r` includes.
#[derive(Default)]
struct PipRequirementsSchema {
    /// Files already visited to break cyclic includes.
    seen: Vec<ManifestPath>,
    /// Collected requirements in encounter order.
    all: Vec<Requirement>,
    /// Consulted include dependencies (present with fingerprint, or missing).
    consulted: Vec<ProjectDependency>,
    /// Unresolvable `-r` include diagnostics.
    diagnostics: Vec<ManifestDiagnostic>,
}

impl From<PipRequirementsSchema> for ManifestRead {
    fn from(mut schema: PipRequirementsSchema) -> Self {
        schema
            .consulted
            .sort_by(|left, right| left.path.cmp(&right.path));
        schema.consulted.dedup();
        if schema.all.is_empty()
            && let Some(first) = schema.diagnostics.first()
        {
            return Self {
                declaration: Some(Err(ManifestReadingError::Unreadable {
                    reason: ToolMessage::from(first.message.0.as_ref().to_owned()),
                })),
                validation: Some(Validation {
                    diagnostics: schema.diagnostics,
                    incomplete: None,
                }),
                consulted: schema.consulted,
            };
        }
        let validation = (!schema.diagnostics.is_empty()).then_some(Validation {
            diagnostics: schema.diagnostics,
            incomplete: None,
        });
        Self {
            declaration: Some(Ok(Declared {
                name: Naming::Unnamed,
                members: Vec::new(),
                excludes: Vec::new(),
                requirements: schema.all,
                sources: Vec::new(),
                overrides: Vec::new(),
            })),
            validation,
            consulted: schema.consulted,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
> super::adapter::ManifestReadingPipAdapter<I, P, D>
{
    /// The requirement a line of a file in `directory` is: what a path, a URL or a name says, and where it says the package comes from.
    /// A URL or a path that writes no name has an empty name.
    fn requirement(
        &self,
        text: NameText<'_>,
        directory: Directory<'_>,
        kind: DependencyKind,
    ) -> Requirement {
        let raw = <&str>::from(text);
        let trimmed = raw.split(TRAILING_OPTIONS).next().unwrap_or(raw).trim();
        let trimmed_text = NameText::from(trimmed);
        let (written, reference, origin, checkout) =
            if let Some((url, egg)) = trimmed.split_once(EGG) {
                let name = egg.split('&').next().unwrap_or(egg);
                (
                    Written(name.into()),
                    Reference::Named,
                    self.packages.url_origin(PatternPart(url)),
                    Checkout {
                        revision: self.dependencies.url_revision(PatternPart(url)),
                        ..Checkout::default()
                    },
                )
            } else if trimmed.contains('@') && names_a_distribution(trimmed_text).is_some() {
                let written = Written(trimmed.into());
                let origin = self.packages.origin_of(&written);
                let checkout = self.dependencies.checkout_of(&written);
                (written, Reference::Named, origin, checkout)
            } else if trimmed.contains(SCHEME)
                || SCHEMES.iter().any(|scheme| trimmed.starts_with(scheme))
            {
                (
                    unnamed(trimmed_text),
                    Reference::Unresolvable,
                    self.packages.url_origin(PatternPart(trimmed)),
                    Checkout {
                        revision: self.dependencies.url_revision(PatternPart(trimmed)),
                        ..Checkout::default()
                    },
                )
            } else if trimmed.starts_with('.') || trimmed.contains('/') {
                let path = trimmed
                    .split(['[', '#', ';'])
                    .next()
                    .unwrap_or(trimmed)
                    .trim();
                let reference = if ARCHIVES.iter().any(|ending| path.ends_with(ending))
                    || path.starts_with('/')
                    || path.starts_with('~')
                {
                    Reference::Unresolvable
                } else {
                    self.packages.locating(directory, PatternPart(path))
                };
                (
                    unnamed(trimmed_text),
                    reference,
                    DependencyOrigin::Path,
                    Checkout::default(),
                )
            } else if names_a_distribution(trimmed_text).is_some() {
                (
                    Written(trimmed.into()),
                    Reference::Named,
                    DependencyOrigin::Registry,
                    Checkout::default(),
                )
            } else {
                (
                    unnamed(trimmed_text),
                    Reference::Unresolvable,
                    DependencyOrigin::Registry,
                    Checkout::default(),
                )
            };
        let specifier = self.packages.specifier_of(&written);
        Requirement {
            exact: self.dependencies.pep440_exactness(&specifier),
            specifier,
            written,
            kind,
            optional: Optionality::Required,
            reference,
            origin,
            checkout,
            interpreter: Interpreter::default(),
        }
    }
    /// The requirements of the file at `path` with `text`, and of the files it includes, added to `state`.
    fn collect(
        &self,
        path: &ManifestPath,
        text: NameText<'_>,
        available: &[ManifestFile],
        state: &mut PipRequirementsSchema,
    ) {
        if state.seen.contains(path) {
            return;
        }
        state.seen.push(path.clone());
        let directory = self.packages.directory_of(path);
        let kind = kind_of(path);
        for line in logical(text) {
            let line_text = NameText::from(line.0.as_str());
            if let Some(included) = option_value(
                line_text,
                NameText::from(SHORT_REQUIREMENT),
                NameText::from(LONG_REQUIREMENT),
            ) {
                let included_str = <&str>::from(included);
                let external = included_str.contains(SCHEME)
                    || SCHEMES
                        .iter()
                        .any(|scheme| included_str.starts_with(scheme))
                    || included_str.starts_with('/')
                    || included_str.starts_with('~');
                let (located_path, found) = if external {
                    (None, None)
                } else {
                    match self.packages.locating(directory, PatternPart(included_str)) {
                        Reference::Located(location) => {
                            let found = available
                                .iter()
                                .find(|each| each.path.as_ref() == location.0.as_ref());
                            (Some(location.0.as_ref().to_owned()), found)
                        }
                        Reference::Named | Reference::Unresolvable => (None, None),
                    }
                };
                if let Some(file) = found {
                    state.consulted.push(ProjectDependency {
                        path: file.path.clone(),
                        state: ProjectDependencyState::Present(fingerprint_bytes(ByteSlice::from(
                            file.text.as_ref().as_bytes(),
                        ))),
                    });
                    self.collect(
                        &ManifestPath(file.path.as_ref().into()),
                        NameText::from(file.text.as_ref()),
                        available,
                        state,
                    );
                } else {
                    let recorded_path = located_path.unwrap_or_else(|| included_str.to_owned());
                    state.consulted.push(ProjectDependency {
                        path: FilePath::from(recorded_path),
                        state: ProjectDependencyState::Missing,
                    });
                    state.diagnostics.push(ManifestDiagnostic {
                    phase: Phase::Validation,
                    location: Location::FileOrigin,
                    message: Reason(
                        format!(
                            "{} includes {included_str}, which is not among the manifests of the repository",
                            path.0
                        )
                        .into(),
                    ),
                });
                }
            } else if let Some(target) = option_value(
                line_text,
                NameText::from(SHORT_EDITABLE),
                NameText::from(LONG_EDITABLE),
            ) {
                state.all.push(self.requirement(target, directory, kind));
            } else if !line.0.starts_with(OPTION) {
                state.all.push(self.requirement(line_text, directory, kind));
            } else {
                // Any other option (an index, a hash, a pip flag) says nothing of what the project requires.
            }
        }
    }
    /// Reads a requirements file into a `ManifestRead`, keeping valid requirements when a sibling `-r`
    /// include is unresolvable (surfacing a diagnostic), and recording every consulted include.
    pub(super) fn read_manifest(
        &self,
        manifest: &ManifestPath,
        text: NameText<'_>,
        available: &[ManifestFile],
    ) -> ManifestRead {
        let mut schema = PipRequirementsSchema::default();
        self.collect(manifest, text, available, &mut schema);
        ManifestRead::from(schema)
    }
    /// What the requirements file at `manifest`, with `text`, declares, the files it includes read from `available`.
    ///
    /// # Errors
    ///
    /// `Unreadable` when the file includes one that is not among `available` and declares no other requirements.
    #[cfg(test)]
    pub(super) fn declared(
        &self,
        manifest: &ManifestPath,
        text: NameText<'_>,
        available: &[ManifestFile],
    ) -> Result<Declared, ManifestReadingError> {
        match self.read_manifest(manifest, text, available).declaration {
            Some(result) => result,
            None => Ok(Declared {
                name: Naming::Unnamed,
                members: Vec::new(),
                excludes: Vec::new(),
                requirements: Vec::new(),
                sources: Vec::new(),
                overrides: Vec::new(),
            }),
        }
    }
}
#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
