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
use crate::domain::dependencies::interface::Dependencies as _;
use crate::domain::dependencies::service::DependenciesService;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{
    Checkout, Declared, Interpreter, ManifestPath, Naming, Reference, Requirement, Written,
};
use crate::domain::patterns::types::{Directory, PatternPart};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::{
    DependencyKind, DependencyOrigin, ManifestFile, NameText, Optionality, ToolMessage,
};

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

/// The lines of the text, each with its continuation joined and its comment cut, those left empty not among them.
fn logical(text: NameText<'_>) -> Vec<LogicalLineSchema> {
    let mut lines = Vec::new();
    let mut carried = String::new();
    for line in <&str>::from(text).lines() {
        let joined = line.strip_suffix(CONTINUED);
        carried.push_str(joined.unwrap_or(line));
        if joined.is_some() {
            continue;
        }
        let whole = std::mem::take(&mut carried);
        let cut = whole
            .char_indices()
            .find(|(place, each)| {
                *each == COMMENT
                    && whole.get(..*place).is_some_and(|before| {
                        before.chars().next_back().is_none_or(char::is_whitespace)
                    })
            })
            .map_or(whole.len(), |(place, _)| place);
        let kept = whole.get(..cut).unwrap_or(&whole).trim();
        if !kept.is_empty() {
            lines.push(LogicalLineSchema(kept.to_owned()));
        }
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

/// The requirement a line of a file in `directory` is: what a path, a URL or a name says, and where it says the package comes from.
/// A URL or a path that writes no name has an empty name.
fn requirement(text: NameText<'_>, directory: Directory<'_>, kind: DependencyKind) -> Requirement {
    let raw = <&str>::from(text);
    let trimmed = raw.split(TRAILING_OPTIONS).next().unwrap_or(raw).trim();
    let trimmed_text = NameText::from(trimmed);
    let (written, reference, origin, checkout) = if let Some((url, egg)) = trimmed.split_once(EGG) {
        let name = egg.split('&').next().unwrap_or(egg);
        (
            Written(name.into()),
            Reference::Named,
            PackagesService.url_origin(PatternPart(url)),
            Checkout {
                revision: DependenciesService.url_revision(PatternPart(url)),
                ..Checkout::default()
            },
        )
    } else if trimmed.contains('@') && names_a_distribution(trimmed_text).is_some() {
        let written = Written(trimmed.into());
        let origin = PackagesService.origin_of(&written);
        let checkout = DependenciesService.checkout_of(&written);
        (written, Reference::Named, origin, checkout)
    } else if trimmed.contains(SCHEME) || SCHEMES.iter().any(|scheme| trimmed.starts_with(scheme)) {
        (
            unnamed(trimmed_text),
            Reference::Unresolvable,
            PackagesService.url_origin(PatternPart(trimmed)),
            Checkout {
                revision: DependenciesService.url_revision(PatternPart(trimmed)),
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
            PackagesService.locating(directory, PatternPart(path))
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
    let specifier = PackagesService.specifier_of(&written);
    Requirement {
        exact: DependenciesService.pep440_exactness(&specifier),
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

/// The requirements of the file at `path` with `text`, and of the files it includes, added to `all`; `seen` holds the files being read.
fn collect(
    path: &ManifestPath,
    text: NameText<'_>,
    available: &[ManifestFile],
    seen: &mut Vec<ManifestPath>,
    all: &mut Vec<Requirement>,
) -> Result<(), ManifestReadingError> {
    if seen.contains(path) {
        return Ok(());
    }
    seen.push(path.clone());
    let directory = PackagesService.directory_of(path);
    let kind = kind_of(path);
    for line in logical(text) {
        let line_text = NameText::from(line.0.as_str());
        if let Some(included) = option_value(
            line_text,
            NameText::from(SHORT_REQUIREMENT),
            NameText::from(LONG_REQUIREMENT),
        ) {
            let included_str = <&str>::from(included);
            let found = match PackagesService.locating(directory, PatternPart(included_str)) {
                Reference::Located(location) => available
                    .iter()
                    .find(|each| each.path.as_ref() == location.0.as_ref()),
                Reference::Named | Reference::Unresolvable => None,
            };
            let Some(file) = found else {
                return Err(ManifestReadingError::Unreadable {
                    reason: ToolMessage::from(format!(
                        "{} includes {included_str}, which is not among the manifests of the repository",
                        path.0
                    )),
                });
            };
            collect(
                &ManifestPath(file.path.as_ref().into()),
                NameText::from(file.text.as_ref()),
                available,
                seen,
                all,
            )?;
        } else if let Some(target) = option_value(
            line_text,
            NameText::from(SHORT_EDITABLE),
            NameText::from(LONG_EDITABLE),
        ) {
            all.push(requirement(target, directory, kind));
        } else if !line.0.starts_with(OPTION) {
            all.push(requirement(line_text, directory, kind));
        } else {
            // Any other option (an index, a hash, a pip flag) says nothing of what the project requires.
        }
    }
    Ok(())
}

/// A requirements file, with the manifests of the repository it may include.
#[derive(Debug)]
struct RequirementsSchema<'a> {
    /// The file's path from the repository root.
    path: ManifestPath,
    /// The file's text.
    text: NameText<'a>,
    /// The manifests of the repository, which a `-r` or `-c` line may include.
    available: &'a [ManifestFile],
}

impl TryFrom<RequirementsSchema<'_>> for Declared {
    type Error = ManifestReadingError;

    fn try_from(schema: RequirementsSchema<'_>) -> Result<Self, Self::Error> {
        let mut all = Vec::new();
        collect(
            &schema.path,
            schema.text,
            schema.available,
            &mut Vec::new(),
            &mut all,
        )?;
        Ok(Self {
            name: Naming::Unnamed,
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: all,
            sources: Vec::new(),
            overrides: Vec::new(),
        })
    }
}

/// What the requirements file at `manifest`, with `text`, declares, the files it includes read from `available`.
///
/// # Errors
///
/// `Unreadable` when the file includes one that is not among `available`.
pub(super) fn declared(
    manifest: &ManifestPath,
    text: NameText<'_>,
    available: &[ManifestFile],
) -> Result<Declared, ManifestReadingError> {
    Declared::try_from(RequirementsSchema {
        path: manifest.clone(),
        text,
        available,
    })
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
