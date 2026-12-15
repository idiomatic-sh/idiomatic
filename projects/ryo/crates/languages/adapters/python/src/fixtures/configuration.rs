//! Source-declared targets of the pinned Python parser suite, confined to fixture setup.
use super::contract::{ConfiguredFixture, SelectedFixture};
use crate::settings::{PythonTargetVersion, Settings};
use ryo_language::{
    CellsService, DiagnosticRowsService, FileTrees, Instruments, OrdinaryRegistration,
    ProjectDependencies, ProjectInputsServicePort as _, SymbolTableService, TextRoles,
    WalkSelection,
};
use serde::{Deserialize, Deserializer};

/// Only target selection is part of this fixture contract; other upstream options stay unchanged.
#[derive(Deserialize)]
struct Options {
    /// A present declaration must be a string, and duplicate declarations are refused by serde.
    #[serde(default, rename = "target-version", deserialize_with = "target")]
    target: Option<String>,
}

/// Distinguish an absent target from an explicitly invalid null/non-string value.
fn target<'de, D>(input: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    String::deserialize(input).map(Some)
}

/// Validate the leading fixture metadata before creating a parser or calling either reference.
fn declared_target(text: &str) -> Result<Option<String>, String> {
    let mut declared = None;
    for line in text.lines() {
        let line = line.trim();
        if !line.is_empty() && !line.starts_with('#') {
            break;
        }
        if !line.starts_with("# parse_options") {
            continue;
        }
        if declared.is_some() {
            return Err("duplicate parse_options declaration".to_owned());
        }
        let json = line
            .strip_prefix("# parse_options:")
            .ok_or_else(|| "malformed parse_options declaration".to_owned())?;
        if !json.trim_start().starts_with('{') {
            return Err("parse_options must be a JSON object".to_owned());
        }
        let options: Options = serde_json::from_str(json)
            .map_err(|error| format!("malformed parse_options JSON: {error}"))?;
        declared = Some(options.target);
    }
    Ok(declared.flatten())
}

/// Construct the language for a validated target.
fn configured<I>(target: PythonTargetVersion, instruments: I) -> Result<ConfiguredFixture, String>
where
    I: Instruments,
{
    let settings = Settings::new(target);
    let dictionaries = ryo_language::testing::dictionaries::factory::new(instruments.clone());
    let trees = ryo_language::testing::trees::factory::new(instruments.clone());
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let project = instruments.clone();
    let dependencies = ryo_language::factory::new(WalkSelection {
        instruments: instruments.clone(),
        project: move || ProjectDependencies {
            files: ryo_language::factory::new(project.clone()).files(),
            context: ryo_language::factory::new(project.clone()).context(),
        },
        worker: move |observer| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: (),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: settings,
        },
    })
    .registration();
    let language = crate::factory::new(
        instruments,
        dependencies,
        dictionaries,
        &mut OrdinaryRegistration(SymbolTableService, trees),
    )
    .map_err(|error| format!("failed to link configured Python target: {error}"))?;
    Ok(ConfiguredFixture { language })
}

/// Choose an explicit immutable fixture target; an absent declaration retains the caller's default.
///
/// # Errors
///
/// Returns the malformed declaration, unsupported target, or link error.
pub(crate) fn select<I>(text: &str, instruments: I) -> Result<SelectedFixture, String>
where
    I: Instruments,
{
    let Some(target) = declared_target(text)? else {
        return Ok(SelectedFixture::Inherit);
    };
    let version = match target.as_str() {
        "3.7" => PythonTargetVersion::Py37,
        "3.8" => PythonTargetVersion::Py38,
        "3.9" => PythonTargetVersion::Py39,
        "3.10" => PythonTargetVersion::Py310,
        "3.11" => PythonTargetVersion::Py311,
        "3.12" => PythonTargetVersion::Py312,
        "3.13" => PythonTargetVersion::Py313,
        "3.14" => PythonTargetVersion::Py314,
        "3.15" => PythonTargetVersion::Py315,
        _ => return Err(format!("unsupported fixture target-version {target:?}")),
    };
    Ok(SelectedFixture::Configured(configured(
        version,
        instruments,
    )?))
}

#[cfg(test)]
#[path = "configuration_test.rs"]
mod tests;
