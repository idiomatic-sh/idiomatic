//! The shape of `asymptote.toml`: each wire shape is a `<Name>Schema`, read by serde, and its checked conversion into
//! the core's type is an `impl TryFrom`.

use std::collections::{BTreeMap, BTreeSet};

use super::constants::{BMF, HEADER, JUNIT, SARIF, TIMEOUT};
use asymptote_values::domain::manifest::service::{hook, known_hooks};
use asymptote_values::domain::manifest::types::{
    Argument, Argv, Direction, Fix, Group, Hook, HookWord, Manifest, Member, Output, Pathspec,
    Percent, Pin, Seconds, Target, Tool, Version,
};
use asymptote_values::domain::operations::types::MeasureName;
use asymptote_values::domain::violations::types::ToolId;

/// The file as written.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ManifestSchema {
    /// The asymptote version the repository needs, at the workspace root.
    #[serde(default)]
    asymptote: Option<String>,
    /// Its tools.
    #[serde(default)]
    tools: Vec<ToolSchema>,
    /// The globs of its members, when it is a workspace root.
    #[serde(default)]
    members: Vec<String>,
    /// The hooks it maps to groups, when it is the workspace root.
    #[serde(default)]
    hooks: Option<BTreeMap<String, Vec<String>>>,
}

/// One tool as written.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolSchema {
    /// The name the tool's findings and runs are kept under.
    id: String,
    /// The glob used by changed-path checks.
    target: Option<String>,
    /// The command line that runs the tool.
    run: Vec<String>,
    /// The command line that fixes what the tool finds, when it has one.
    #[serde(default)]
    fix: Option<Vec<String>>,
    /// The memberships of the tool. Each label must be nonempty.
    #[serde(default)]
    groups: Vec<String>,
    /// What the tool writes for asymptote to read: `sarif`, `bmf`, `junit`, or nothing beyond its exit code.
    #[serde(default)]
    output: Option<String>,
    /// How long the tool may run before it is stopped.
    #[serde(default, rename = "timeout-seconds")]
    timeout_seconds: Option<u64>,
    /// How many whole percent from its best each named measure of a `bmf` tool may move before the run fails.
    #[serde(default, rename = "tolerance-percent")]
    tolerance_percent: Option<BTreeMap<String, u32>>,
    /// Measures of a `bmf` tool whose higher values are better.
    #[serde(default, rename = "higher-is-better")]
    higher_is_better: Option<Vec<String>>,
}

/// Why the file was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum ManifestSchemaError {
    /// It names no tool and no member.
    #[error("it names no tool")]
    NoTools,
    /// A member glob is not one asymptote can expand.
    #[error("member `{0}` is not a relative glob of directories: no `..`, no `**`, no leading `/`")]
    Member(String),
    /// Two tools share an id.
    #[error("two tools are named `{0}`")]
    Duplicate(String),
    /// A tool's id is empty.
    #[error("a tool has an empty id")]
    EmptyId,
    /// A tool's command is empty.
    #[error("tool `{0}` runs an empty command")]
    EmptyRun(String),
    /// A target is a single nonempty manifest-relative Git glob.
    #[error("tool `{0}`: `target` must be a nonempty relative Git glob")]
    InvalidTarget(String),
    /// A tool's output is not one asymptote reads.
    #[error("tool `{0}`: `output` is `sarif`, `bmf`, `junit` or absent, not `{1}`")]
    Output(String, String),
    /// A `[hooks]` entry names a hook git does not run.
    #[error("hook `{}` is not a git hook: use one of {}", .0, known_hooks().0)]
    Hook(String),
    /// A `[hooks]` entry lists no group, so its hook would run nothing and pass.
    #[error(
        "hook `{0}` lists no group: list a group, or remove the hook from `[hooks]` to install none"
    )]
    HookEmpty(String),
    /// A tool's `timeout-seconds` is zero, so it would be killed before it ran.
    #[error("tool `{0}`: `timeout-seconds` is a positive number of seconds, not 0")]
    NoTimeout(String),
    /// A tolerance table that names no measure, or one with an empty name.
    #[error(
        "tool `{0}`: `tolerance-percent` names each measure and its percent, as `{{ peak-megabytes = 5 }}`"
    )]
    ToleranceEmpty(String),
    /// A BMF-only option on a tool whose output is not Bencher Metric Format.
    #[error("tool `{0}`: `{1}` applies to a tool whose `output` is `bmf`")]
    BmfOnly(String, &'static str),
    /// A `higher-is-better` list that names no measure, or one with an empty name.
    #[error(
        "tool `{0}`: `higher-is-better` names one or more nonempty measures, as `[\"line-percent\"]`"
    )]
    HigherIsBetterEmpty(String),
    /// A `higher-is-better` list that names the same measure twice.
    #[error("tool `{0}`: `higher-is-better` names measure `{1}` more than once")]
    HigherIsBetterDuplicate(String, String),
    /// A tool names no group, or an empty one.
    #[error("tool `{0}`: `groups` requires one or more nonempty labels, such as [\"lint\"]")]
    NoGroup(String),
}

/// One tool as written, read as the tool it states, or the reason it states none.
fn read_tool(tool: ToolSchema) -> Result<Tool, ManifestSchemaError> {
    use ManifestSchemaError as Error;
    let argv = |args: Vec<String>| Argv(args.into_iter().map(Into::into).map(Argument).collect());
    if tool.run.is_empty() {
        return Err(Error::EmptyRun(tool.id));
    }
    let output = match tool.output.as_deref() {
        None => Output::ExitStatus,
        Some(SARIF) => Output::Sarif,
        Some(BMF) => Output::Bmf,
        Some(JUNIT) => Output::Junit,
        Some(other) => return Err(Error::Output(tool.id, other.to_owned())),
    };
    if tool.timeout_seconds == Some(0) {
        return Err(Error::NoTimeout(tool.id));
    }
    let tolerance = if let Some(table) = tool.tolerance_percent {
        if output != Output::Bmf {
            return Err(Error::BmfOnly(tool.id, "tolerance-percent"));
        }
        if table.is_empty() || table.keys().any(|name| name.trim().is_empty()) {
            return Err(Error::ToleranceEmpty(tool.id));
        }
        table
            .into_iter()
            .map(|(measure, percent)| (MeasureName(measure.into()), Percent(percent)))
            .collect()
    } else {
        BTreeMap::new()
    };
    let direction = read_higher_is_better(&tool.id, output, tool.higher_is_better)?;
    if tool.groups.is_empty() || tool.groups.iter().any(String::is_empty) {
        return Err(Error::NoGroup(tool.id));
    }
    if tool.target.as_ref().is_some_and(|glob| {
        glob.trim().is_empty()
            || glob.starts_with(['/', ':'])
            || std::path::Path::new(glob).is_absolute()
    }) {
        return Err(Error::InvalidTarget(tool.id));
    }
    Ok(Tool {
        target: tool
            .target
            .map_or(Target::Always, |glob| Target::Glob(Pathspec(glob.into()))),
        id: ToolId(tool.id.into()),
        run: argv(tool.run),
        fix: tool
            .fix
            .filter(|fix| !fix.is_empty())
            .map_or(Fix::Absent, |fix| Fix::Command(argv(fix))),
        output,
        groups: tool
            .groups
            .into_iter()
            .map(|word| Group(word.into()))
            .collect(),
        timeout: Seconds(tool.timeout_seconds.unwrap_or(TIMEOUT)),
        tolerance,
        direction,
    })
}

/// Validates `higher-is-better` for `tool` and converts it into per-measure directions.
fn read_higher_is_better(
    id: &str,
    output: Output,
    higher_is_better: Option<Vec<String>>,
) -> Result<BTreeMap<MeasureName, Direction>, ManifestSchemaError> {
    use ManifestSchemaError as Error;
    let Some(measures) = higher_is_better else {
        return Ok(BTreeMap::new());
    };
    if output != Output::Bmf {
        return Err(Error::BmfOnly(id.to_owned(), "higher-is-better"));
    }
    if measures.is_empty() || measures.iter().any(|name| name.trim().is_empty()) {
        return Err(Error::HigherIsBetterEmpty(id.to_owned()));
    }
    let mut direction = BTreeMap::new();
    for measure in measures {
        let key = MeasureName(measure.as_str().into());
        if direction.insert(key, Direction::HigherIsBetter).is_some() {
            return Err(Error::HigherIsBetterDuplicate(id.to_owned(), measure));
        }
    }
    Ok(direction)
}

impl TryFrom<ManifestSchema> for Manifest {
    type Error = ManifestSchemaError;

    fn try_from(schema: ManifestSchema) -> Result<Self, Self::Error> {
        use ManifestSchemaError as Error;
        if schema.tools.is_empty() && schema.members.is_empty() && schema.hooks.is_none() {
            return Err(Error::NoTools);
        }
        let hooks = schema
            .hooks
            .unwrap_or_default()
            .into_iter()
            .map(|(name, words)| {
                let named = hook(&HookWord(name.as_str().into()))
                    .ok_or_else(|| Error::Hook(name.clone()))?;
                if words.is_empty() {
                    return Err(Error::HookEmpty(name));
                }
                Ok(Hook {
                    name: named,
                    groups: words.into_iter().map(|word| Group(word.into())).collect(),
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let members = schema
            .members
            .into_iter()
            .map(|member| {
                let climbs = member.split('/').any(|part| part == ".." || part == "**");
                if member.is_empty() || member.starts_with('/') || climbs {
                    return Err(Error::Member(member));
                }
                Ok(Member(member.into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut seen = BTreeSet::new();
        let mut tools = Vec::with_capacity(schema.tools.len());
        for tool in schema.tools {
            if tool.id.is_empty() {
                return Err(Error::EmptyId);
            }
            if !seen.insert(tool.id.clone()) {
                return Err(Error::Duplicate(tool.id));
            }
            tools.push(read_tool(tool)?);
        }
        Ok(Self {
            asymptote: schema.asymptote.map_or(Pin::Unpinned, |version| {
                Pin::Pinned(Version(version.into()))
            }),
            tools,
            members,
            hooks,
        })
    }
}

/// A tool as it is written.
#[derive(Debug, serde::Serialize)]
pub(super) struct WrittenToolSchema {
    /// Its id.
    id: String,
    /// Its memberships.
    groups: Vec<String>,
    /// Its optional changed-path glob.
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    /// What runs it.
    run: Vec<String>,
    /// What fixes what it reports, when anything does.
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<Vec<String>>,
    /// What its run is read as, when it is more than an exit status.
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    /// How long it may run.
    #[serde(rename = "timeout-seconds")]
    timeout: u64,
    /// How far from its best a measure may move, when any tolerance is stated.
    #[serde(
        rename = "tolerance-percent",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    tolerance_percent: BTreeMap<String, u32>,
    /// Measures whose higher values are better, when any are named.
    #[serde(rename = "higher-is-better", skip_serializing_if = "Vec::is_empty")]
    higher_is_better: Vec<String>,
}

/// A manifest as it is written: what it pins, its members, its hooks, then its tools.
#[derive(Debug, serde::Serialize)]
pub(super) struct WrittenSchema {
    /// The asymptote it pins, when it pins one.
    #[serde(skip_serializing_if = "Option::is_none")]
    asymptote: Option<String>,
    /// Its members, when it is a workspace root.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    members: Vec<String>,
    /// The hooks it maps, when it maps any.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    hooks: BTreeMap<String, Vec<String>>,
    /// Its tools.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<WrittenToolSchema>,
}

impl From<&Manifest> for WrittenSchema {
    fn from(manifest: &Manifest) -> Self {
        let words = |argv: &Argv| argv.0.iter().map(|word| word.0.to_string()).collect();
        let group_names = |list: &[Group]| list.iter().map(|group| group.0.to_string()).collect();
        Self {
            asymptote: match &manifest.asymptote {
                Pin::Pinned(version) => Some(version.0.to_string()),
                Pin::Unpinned => None,
            },
            members: manifest
                .members
                .iter()
                .map(|member| member.0.to_string())
                .collect(),
            hooks: manifest
                .hooks
                .iter()
                .map(|hook| (hook.name.0.to_string(), group_names(&hook.groups)))
                .collect(),
            tools: manifest
                .tools
                .iter()
                .map(|tool| WrittenToolSchema {
                    target: match &tool.target {
                        Target::Always => None,
                        Target::Glob(glob) => Some(glob.0.to_string()),
                    },
                    id: tool.id.0.to_string(),
                    groups: group_names(&tool.groups),
                    run: words(&tool.run),
                    fix: match &tool.fix {
                        Fix::Command(argv) => Some(words(argv)),
                        Fix::Absent => None,
                    },
                    output: match tool.output {
                        Output::Sarif => Some(SARIF.to_owned()),
                        Output::Bmf => Some(BMF.to_owned()),
                        Output::Junit => Some(JUNIT.to_owned()),
                        Output::ExitStatus => None,
                    },
                    timeout: tool.timeout.0,
                    tolerance_percent: tool
                        .tolerance
                        .iter()
                        .map(|(measure, percent)| (measure.0.to_string(), percent.0))
                        .collect(),
                    higher_is_better: tool
                        .direction
                        .iter()
                        .filter(|&(_, dir)| *dir == Direction::HigherIsBetter)
                        .map(|(name, _)| name.0.to_string())
                        .collect(),
                })
                .collect(),
        }
    }
}

/// The text of `manifest`, its header first.
pub(super) fn written(manifest: &Manifest) -> Result<String, String> {
    let body = toml::to_string(&WrittenSchema::from(manifest)).map_err(|err| err.to_string())?;
    Ok(format!("{HEADER}{body}"))
}

/// The manifest `text` holds.
///
/// # Errors
///
/// The reason, when it is not TOML of the manifest's shape.
pub(super) fn manifest(text: &str) -> Result<Manifest, String> {
    let schema: ManifestSchema = toml::from_str(text).map_err(|err| err.message().to_owned())?;
    Manifest::try_from(schema).map_err(|err| err.to_string())
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
