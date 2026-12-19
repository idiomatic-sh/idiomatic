//! The shape of `asymptote.toml`: each wire shape is a `<Name>Schema`, read by serde, and its checked conversion into
//! the core's type is an `impl TryFrom`.

use std::collections::{BTreeMap, BTreeSet};

use super::constants::{BMF, HEADER, JUNIT, SARIF, TIMEOUT};
use asymptote_values::domain::manifest::service::{hook, known_hooks, member_validity};
use asymptote_values::domain::manifest::types::{
    Argument, Argv, Direction, Fix, Group, Hook, HookWord, Isolation, JobLimit, Jobs, LockName,
    Manifest, Member, MemberValidity, Output, Pathspec, Percent, Pin, Seconds, Target, Tool,
    Version,
};
use asymptote_values::domain::operations::types::MeasureName;
use asymptote_values::domain::violations::types::ToolId;

/// The file as written and read: scalars and arrays precede tables so TOML serialization stays valid.
#[derive(Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ManifestSchema {
    /// The asymptote version the repository needs, at the workspace root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    asymptote: Option<String>,
    /// Maximum number of tools to run concurrently; omitted runs serially.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jobs: Option<u32>,
    /// The globs of its members, when it is a workspace root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    members: Vec<String>,
    /// The hooks it maps to groups, when it is the workspace root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hooks: Option<BTreeMap<String, Vec<String>>>,
    /// Its tools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tools: Vec<ToolSchema>,
}

/// One tool as written and read: scalars and arrays precede the `tolerance-percent` table.
#[derive(Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ToolSchema {
    /// The name the tool's findings and runs are kept under.
    id: String,
    /// The glob used by changed-path checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    /// The command line that runs the tool.
    run: Vec<String>,
    /// The command line that fixes what the tool finds, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fix: Option<Vec<String>>,
    /// The memberships of the tool. Each label must be nonempty.
    #[serde(default)]
    groups: Vec<String>,
    /// What the tool writes for asymptote to read: `sarif`, `bmf`, `junit`, or nothing beyond its exit code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    /// How long the tool may run before it is stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout_seconds: Option<u64>,
    /// Measures of a `bmf` tool whose higher values are better.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    higher_is_better: Option<Vec<String>>,
    /// Resource lock name: tools sharing a lock never run concurrently.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lock: Option<String>,
    /// Whether this tool must run alone with no other tools executing concurrently.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exclusive: Option<bool>,
    /// How many whole percent from its best each named measure of a `bmf` tool may move before the run fails.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tolerance_percent: Option<BTreeMap<String, u32>>,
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
    /// Top-level `jobs` is zero, so no tool could ever run.
    #[error("`jobs` is a positive number of concurrent tools, not 0")]
    ZeroJobs,
    /// A tool's `lock` name is empty or whitespace.
    #[error("tool `{0}`: `lock` must be a nonempty resource name")]
    EmptyLock(String),
    /// A tool declares both `exclusive = true` and `lock`.
    #[error("tool `{0}`: `exclusive = true` runs alone and cannot also declare `lock`")]
    ExclusiveWithLock(String),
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
    let (tolerance, direction) = read_bmf(
        &tool.id,
        output,
        tool.tolerance_percent,
        tool.higher_is_better,
    )?;
    let isolation = match (tool.lock, tool.exclusive.unwrap_or(false)) {
        (Some(name), _) if name.trim().is_empty() => return Err(Error::EmptyLock(tool.id)),
        (Some(_), true) => return Err(Error::ExclusiveWithLock(tool.id)),
        (None, true) => Isolation::Exclusive,
        (Some(name), false) => Isolation::Locked(LockName(name.into())),
        (None, false) => Isolation::Shared,
    };
    if tool.groups.is_empty() || tool.groups.iter().any(String::is_empty) {
        return Err(Error::NoGroup(tool.id));
    }
    let target = match tool.target {
        Some(glob)
            if glob.trim().is_empty()
                || glob.starts_with(['/', ':'])
                || std::path::Path::new(&glob).is_absolute() =>
        {
            return Err(Error::InvalidTarget(tool.id));
        }
        Some(glob) => Target::Glob(Pathspec(glob.into())),
        None => Target::Always,
    };
    let groups = tool
        .groups
        .into_iter()
        .map(|word| Group(word.into()))
        .collect();
    let fix = tool
        .fix
        .filter(|cmd| !cmd.is_empty())
        .map_or(Fix::Absent, |cmd| Fix::Command(argv(cmd)));
    Ok(Tool {
        target,
        id: ToolId(tool.id.into()),
        run: argv(tool.run),
        fix,
        output,
        groups,
        timeout: Seconds(tool.timeout_seconds.unwrap_or(TIMEOUT)),
        tolerance,
        direction,
        isolation,
    })
}

/// Parsed BMF tolerance and direction maps.
type BmfOptions = (
    BTreeMap<MeasureName, Percent>,
    BTreeMap<MeasureName, Direction>,
);

/// Validates `tolerance-percent` and `higher-is-better` for `tool`.
fn read_bmf(
    id: &str,
    output: Output,
    table: Option<BTreeMap<String, u32>>,
    higher: Option<Vec<String>>,
) -> Result<BmfOptions, ManifestSchemaError> {
    use ManifestSchemaError as Error;
    let tolerance = match table {
        None => BTreeMap::new(),
        Some(_) if output != Output::Bmf => {
            return Err(Error::BmfOnly(id.to_owned(), "tolerance-percent"));
        }
        Some(map) if map.is_empty() || map.keys().any(|key| key.trim().is_empty()) => {
            return Err(Error::ToleranceEmpty(id.to_owned()));
        }
        Some(map) => map
            .into_iter()
            .map(|(key, pct)| (MeasureName(key.into()), Percent(pct)))
            .collect(),
    };
    let mut direction = BTreeMap::new();
    if let Some(measures) = higher {
        if output != Output::Bmf {
            return Err(Error::BmfOnly(id.to_owned(), "higher-is-better"));
        }
        if measures.is_empty() || measures.iter().any(|key| key.trim().is_empty()) {
            return Err(Error::HigherIsBetterEmpty(id.to_owned()));
        }
        for measure in measures {
            let key = MeasureName(measure.as_str().into());
            if direction.insert(key, Direction::HigherIsBetter).is_some() {
                return Err(Error::HigherIsBetterDuplicate(id.to_owned(), measure));
            }
        }
    }
    Ok((tolerance, direction))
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
                let groups = words.into_iter().map(|word| Group(word.into())).collect();
                Ok(Hook {
                    name: named,
                    groups,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let members = schema
            .members
            .into_iter()
            .map(|member| {
                let candidate = Member(member.as_str().into());
                (member_validity(&candidate) == MemberValidity::Valid)
                    .then_some(candidate)
                    .ok_or(Error::Member(member))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut seen = BTreeSet::new();
        let tools = schema
            .tools
            .into_iter()
            .map(|tool| {
                if tool.id.is_empty() {
                    Err(Error::EmptyId)
                } else if !seen.insert(tool.id.clone()) {
                    Err(Error::Duplicate(tool.id))
                } else {
                    read_tool(tool)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let jobs = match schema.jobs {
            None => JobLimit::Serial,
            Some(0) => return Err(Error::ZeroJobs),
            Some(count) => JobLimit::Bounded(Jobs(count)),
        };
        let asymptote = schema
            .asymptote
            .map_or(Pin::Unpinned, |ver| Pin::Pinned(Version(ver.into())));
        Ok(Self {
            asymptote,
            jobs,
            tools,
            members,
            hooks,
        })
    }
}

/// Converts a [`Tool`] into its serialized [`ToolSchema`].
fn tool_schema(tool: &Tool) -> ToolSchema {
    let words = |argv: &Argv| argv.0.iter().map(|word| word.0.to_string()).collect();
    let (lock, exclusive) = match &tool.isolation {
        Isolation::Shared => (None, None),
        Isolation::Locked(name) => (Some(name.0.to_string()), None),
        Isolation::Exclusive => (None, Some(true)),
    };
    let limits: BTreeMap<_, _> = tool
        .tolerance
        .iter()
        .map(|(key, pct)| (key.0.to_string(), pct.0))
        .collect();
    let high: Vec<_> = tool
        .direction
        .iter()
        .filter(|&(_, dir)| *dir == Direction::HigherIsBetter)
        .map(|(name, _)| name.0.to_string())
        .collect();
    ToolSchema {
        target: match &tool.target {
            Target::Always => None,
            Target::Glob(glob) => Some(glob.0.to_string()),
        },
        id: tool.id.0.to_string(),
        groups: tool.groups.iter().map(|grp| grp.0.to_string()).collect(),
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
        timeout_seconds: Some(tool.timeout.0),
        higher_is_better: (!high.is_empty()).then_some(high),
        lock,
        exclusive,
        tolerance_percent: (!limits.is_empty()).then_some(limits),
    }
}

/// The text of `manifest`, its header first.
pub(super) fn written(manifest: &Manifest) -> Result<String, String> {
    let hooks: BTreeMap<_, _> = manifest
        .hooks
        .iter()
        .map(|entry| {
            let groups = entry.groups.iter().map(|grp| grp.0.to_string()).collect();
            (entry.name.0.to_string(), groups)
        })
        .collect();
    let member_str = |mem: &Member| mem.0.to_string();
    let body = toml::to_string(&ManifestSchema {
        asymptote: match &manifest.asymptote {
            Pin::Pinned(ver) => Some(ver.0.to_string()),
            Pin::Unpinned => None,
        },
        jobs: match manifest.jobs {
            JobLimit::Serial => None,
            JobLimit::Bounded(count) => Some(count.0),
        },
        members: manifest.members.iter().map(member_str).collect(),
        hooks: (!hooks.is_empty()).then_some(hooks),
        tools: manifest.tools.iter().map(tool_schema).collect(),
    })
    .map_err(|err| err.to_string())?;
    Ok(format!("{HEADER}{body}"))
}

/// The manifest `text` holds, or why it is not TOML of the manifest's shape.
pub(super) fn manifest(text: &str) -> Result<Manifest, String> {
    let schema: ManifestSchema = toml::from_str(text).map_err(|err| err.message().to_owned())?;
    Manifest::try_from(schema).map_err(|err| err.to_string())
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
