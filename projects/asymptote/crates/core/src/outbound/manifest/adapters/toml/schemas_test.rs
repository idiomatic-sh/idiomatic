//! What the manifest's schemas accept and refuse.

use super::manifest;
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use asymptote_values::domain::manifest::types::{Direction, Isolation, JobLimit};

/// The file's text.
type Input = &'static str;
/// The tools read, `id:output:argument count`, joined.
type Value = std::borrow::Cow<'static, str>;
type Failure = String;

fn matches(ok: bool) -> Selection {
    if ok {
        Selection::Matches
    } else {
        Selection::Differs
    }
}

const fn ok(
    name: &'static str,
    input: fn() -> Input,
    want: &'static str,
) -> Case<Input, Value, Failure> {
    Case {
        name: CaseName(name),
        word: Word::Succeeds,
        input,
        expect: Expect::Value(std::borrow::Cow::Borrowed(want)),
    }
}

const fn refuse(
    name: &'static str,
    input: fn() -> Input,
    check: fn(&Failure) -> Selection,
) -> Case<Input, Value, Failure> {
    Case {
        name: CaseName(name),
        word: Word::Refuses,
        input,
        expect: Expect::Refusal(check),
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    ok(
        "a_written_tool_preserves_each_group_membership",
        || "[[tools]]\nid = 'unit'\nrun = ['cargo', 'test']\ngroups = ['local', 'test']",
        "unit:ExitStatus:local,test:2",
    ),
    refuse(
        "a_tool_with_an_empty_group_array_is_refused",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = []\n",
        |msg| matches(msg.contains("`groups` requires one or more nonempty labels")),
    ),
    refuse(
        "a_tool_with_an_empty_membership_label_is_refused",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"lint\", \"\"]\n",
        |msg| matches(msg.contains("`groups` requires one or more nonempty labels")),
    ),
    refuse(
        "the_former_scalar_group_key_is_refused",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroup = \"lint\"\n",
        |msg| matches(msg.starts_with("unknown field `group`")),
    ),
    ok(
        "a_sarif_tool_and_an_exit_status_tool_are_read",
        || "[[tools]]\nid = \"lint\"\nrun = [\"lint\"]\ngroups = [\"lint\"]\noutput = \"sarif\"\n\n[[tools]]\nid = \"fmt\"\nrun = [\"fmt\"]\ngroups = [\"lint\"]\nfix = [\"fmt\", \"--write\"]\n",
        "lint:Sarif:1 fmt:ExitStatus:1",
    ),
    ok(
        "a_perf_tool_reading_bencher_metric_format_is_read",
        || "[[tools]]\nid = \"bench\"\nrun = [\"bench\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\n",
        "bench:Bmf:perf:1",
    ),
    ok(
        "a_perf_tool_with_a_tolerance_is_read",
        || "[[tools]]\nid = \"bench\"\nrun = [\"bench\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\ntolerance-percent = { peak-megabytes = 5, store-bytes = 1 }\n",
        "bench:Bmf:perf:1:tolerance peak-megabytes=5,store-bytes=1",
    ),
    ok(
        "a_perf_tool_with_higher_is_better_is_read",
        || "[[tools]]\nid = \"cov\"\nrun = [\"cov\"]\ngroups = [\"coverage\"]\noutput = \"bmf\"\ntolerance-percent = { line-percent = 2 }\nhigher-is-better = [\"line-percent\", \"branch-percent\"]\n",
        "cov:Bmf:coverage:1:tolerance line-percent=2:higher-is-better branch-percent,line-percent",
    ),
    refuse(
        "a_tolerance_on_a_tool_that_is_not_a_perf_tool_is_refused",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"test\"]\ntolerance-percent = { peak-megabytes = 5, store-bytes = 1 }\n",
        |msg| {
            matches(
                msg == "tool `t`: `tolerance-percent` applies to a tool whose `output` is `bmf`",
            )
        },
    ),
    refuse(
        "a_tolerance_that_names_no_measure_is_refused",
        || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\ntolerance-percent = {}\n",
        |msg| {
            matches(
                msg.starts_with("tool `b`: `tolerance-percent` names each measure and its percent"),
            )
        },
    ),
    refuse(
        "higher_is_better_on_an_exit_tool_is_refused",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"test\"]\nhigher-is-better = [\"line-percent\"]\n",
        |msg| {
            matches(msg == "tool `t`: `higher-is-better` applies to a tool whose `output` is `bmf`")
        },
    ),
    refuse(
        "higher_is_better_on_a_sarif_tool_is_refused",
        || "[[tools]]\nid = \"l\"\nrun = [\"l\"]\ngroups = [\"lint\"]\noutput = \"sarif\"\nhigher-is-better = [\"line-percent\"]\n",
        |msg| {
            matches(msg == "tool `l`: `higher-is-better` applies to a tool whose `output` is `bmf`")
        },
    ),
    refuse(
        "higher_is_better_on_a_junit_tool_is_refused",
        || "[[tools]]\nid = \"u\"\nrun = [\"u\"]\ngroups = [\"test\"]\noutput = \"junit\"\nhigher-is-better = [\"line-percent\"]\n",
        |msg| {
            matches(msg == "tool `u`: `higher-is-better` applies to a tool whose `output` is `bmf`")
        },
    ),
    refuse(
        "higher_is_better_naming_no_measure_is_refused",
        || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\nhigher-is-better = []\n",
        |msg| {
            matches(
                msg.starts_with("tool `b`: `higher-is-better` names one or more nonempty measures"),
            )
        },
    ),
    refuse(
        "higher_is_better_with_an_empty_measure_name_is_refused",
        || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\nhigher-is-better = [\"line-percent\", \"\"]\n",
        |msg| {
            matches(
                msg.starts_with("tool `b`: `higher-is-better` names one or more nonempty measures"),
            )
        },
    ),
    refuse(
        "higher_is_better_with_duplicate_measure_names_is_refused",
        || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\nhigher-is-better = [\"line-percent\", \"line-percent\"]\n",
        |msg| {
            matches(
                msg == "tool `b`: `higher-is-better` names measure `line-percent` more than once",
            )
        },
    ),
    ok(
        "a_test_tool_reading_its_exit_status_is_read",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"test\"]\n",
        "t:ExitStatus:test:1",
    ),
    ok(
        "a_workspace_root_with_members_and_no_tool_is_read",
        || "members = [\"crates/*\", \"tools/one\"]\n",
        "members=crates/*,tools/one",
    ),
    refuse(
        "a_tool_without_a_group_is_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\n",
        |msg| {
            matches(
                msg == "tool `a`: `groups` requires one or more nonempty labels, such as [\"lint\"]",
            )
        },
    ),
    refuse(
        "a_timeout_of_zero_seconds_is_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\ntimeout-seconds = 0\n",
        |msg| matches(msg == "tool `a`: `timeout-seconds` is a positive number of seconds, not 0"),
    ),
    refuse(
        "a_member_that_climbs_out_is_refused",
        || "members = [\"../other\"]\n",
        |msg| matches(msg.starts_with("member `../other` is not a relative glob")),
    ),
    ok(
        "any_group_label_and_a_hooks_table_are_read",
        || "[[tools]]\nid = \"r\"\nrun = [\"r\"]\ngroups = [\"release\"]\n\n[hooks]\npre-commit = [\"lint\", \"test\"]\npre-push = [\"perf\"]\n",
        "r:ExitStatus:release:1 hooks=pre-commit:[Group(\"lint\"), Group(\"test\")],pre-push:[Group(\"perf\")]",
    ),
    refuse(
        "reuse_is_no_key_a_tool_that_reads_a_git_range_is_stamped_with_its_commits",
        || "[[tools]]\nid = \"c\"\nrun = [\"c\"]\ngroups = [\"lint\"]\nreuse = false\n",
        |msg| matches(msg.starts_with("unknown field `reuse`")),
    ),
    ok(
        "a_hooks_table_alone_is_a_manifest",
        || "[hooks]\npre-commit = [\"lint\"]\n",
        "hooks=pre-commit:[Group(\"lint\")]",
    ),
    refuse(
        "a_hook_git_does_not_run_is_refused_with_the_hooks",
        || "[hooks]\npre-lunch = [\"lint\"]\n",
        |msg| {
            matches(
                msg.starts_with("hook `pre-lunch` is not a git hook: use one of applypatch-msg, "),
            )
        },
    ),
    refuse(
        "a_hook_that_lists_no_group_is_refused",
        || "[hooks]\npre-commit = []\n",
        |msg| {
            matches(
                msg == "hook `pre-commit` lists no group: list a group, or remove the hook from `[hooks]` to install none",
            )
        },
    ),
    refuse(
        "no_tool_is_refused",
        || "tools = []\n",
        |msg| matches(msg == "it names no tool"),
    ),
    refuse(
        "two_tools_of_one_id_are_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n\n[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n",
        |msg| matches(msg == "two tools are named `a`"),
    ),
    ok(
        "a_junit_tool_reads_as_junit_output",
        || "[[tools]]\nid = \"unit\"\nrun = [\"pytest\", \"--junitxml=-\"]\ngroups = [\"test\"]\noutput = \"junit\"\n",
        "unit:Junit:test:2",
    ),
    refuse(
        "an_output_asymptote_does_not_read_is_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\noutput = \"ruff\"\n",
        |msg| matches(msg == "tool `a`: `output` is `sarif`, `bmf`, `junit` or absent, not `ruff`"),
    ),
    refuse(
        "targets_cannot_override_the_manifest_anchor_with_git_magic",
        || "[[tools]]\nid = 't'\nrun = ['t']\ngroups = ['lint']\ntarget = ':(top)shared/**'\n",
        |msg| matches(msg == "tool `t`: `target` must be a nonempty relative Git glob"),
    ),
    refuse(
        "v1_keys_are_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\nparser = \"sarif\"\n",
        |msg| {
            matches(
                msg == "unknown field `parser`, expected one of `id`, `target`, `run`, `fix`, `groups`, `output`, `timeout-seconds`, `higher-is-better`, `lock`, `exclusive`, `tolerance-percent`",
            )
        },
    ),
    refuse(
        "an_empty_command_is_refused",
        || "[[tools]]\nid = \"a\"\nrun = []\ngroups = [\"lint\"]\n",
        |msg| matches(msg == "tool `a` runs an empty command"),
    ),
    ok(
        "braces_are_accepted_in_a_literal_command_argument",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\", \"{lang}\"]\ngroups = [\"check\"]\n",
        "t:ExitStatus:check:2",
    ),
    refuse(
        "the_removed_inputs_key_is_refused",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\", \"-p\", \"x-{lang}\"]\ngroups = [\"check\"]\ninputs = [\"languages\"]\n",
        |msg| matches(msg.contains("unknown field `inputs`")),
    ),
    ok(
        "braces_are_accepted_in_a_fix_argument",
        || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\nfix = [\"t\", \"{dir}\"]\ngroups = [\"lint\"]\n",
        "t:ExitStatus:1",
    ),
    ok(
        "braces_around_no_name_are_text_in_run",
        || "[[tools]]\nid = \"g\"\nrun = [\"grep\", \"-E\", \"^={7}$\"]\ngroups = [\"lint\"]\n",
        "g:ExitStatus:3",
    ),
    refuse(
        "an_empty_id_is_refused",
        || "[[tools]]\nid = \"\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n",
        |msg| matches(msg == "a tool has an empty id"),
    ),
    ok(
        "jobs_lock_and_exclusive_round_trip",
        || "jobs = 4\n\n[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\nlock = \"cargo\"\n\n[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\ntolerance-percent = { wall-ms = 5 }\nexclusive = true\n\n[[tools]]\nid = \"c\"\nrun = [\"c\"]\ngroups = [\"lint\"]\nexclusive = false\n",
        "a:ExitStatus:1:lock=cargo b:Bmf:perf:1:tolerance wall-ms=5:exclusive c:ExitStatus:1 jobs=4",
    ),
    refuse(
        "jobs_zero_is_refused",
        || "jobs = 0\n\n[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n",
        |msg| matches(msg == "`jobs` is a positive number of concurrent tools, not 0"),
    ),
    refuse(
        "empty_lock_is_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\nlock = \"   \"\n",
        |msg| matches(msg == "tool `a`: `lock` must be a nonempty resource name"),
    ),
    refuse(
        "exclusive_with_lock_is_refused",
        || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\nlock = \"cargo\"\nexclusive = true\n",
        |msg| {
            matches(msg == "tool `a`: `exclusive = true` runs alone and cannot also declare `lock`")
        },
    ),
];

fn told(text: Input) -> Result<String, Failure> {
    let original = manifest(text)?;
    let parsed = manifest(&super::written(&original)?)?;
    assert_eq!(parsed, original);
    let mut parts: Vec<String> = parsed
        .tools
        .iter()
        .map(|tool| {
            let names: Vec<&str> = tool.groups.iter().map(|grp| &*grp.0).collect();
            let grp = if names == ["lint"] {
                String::new()
            } else {
                format!(":{}", names.join(","))
            };
            let tol = if tool.tolerance.is_empty() {
                String::new()
            } else {
                let items: Vec<String> = tool
                    .tolerance
                    .iter()
                    .map(|(key, pct)| format!("{}={}", key.0, pct.0))
                    .collect();
                format!(":tolerance {}", items.join(","))
            };
            let high: Vec<&str> = tool
                .direction
                .iter()
                .filter(|&(_, dir)| *dir == Direction::HigherIsBetter)
                .map(|(name, _)| &*name.0)
                .collect();
            let high = if high.is_empty() {
                String::new()
            } else {
                format!(":higher-is-better {}", high.join(","))
            };
            let iso = match &tool.isolation {
                Isolation::Shared => String::new(),
                Isolation::Locked(name) => format!(":lock={}", name.0),
                Isolation::Exclusive => ":exclusive".to_owned(),
            };
            format!(
                "{}:{:?}{grp}:{}{tol}{high}{iso}",
                tool.id.0,
                tool.output,
                tool.run.0.len()
            )
        })
        .collect();
    if let JobLimit::Bounded(jobs) = parsed.jobs {
        parts.push(format!("jobs={}", jobs.0));
    }
    if !parsed.hooks.is_empty() {
        let hooks: Vec<String> = parsed
            .hooks
            .iter()
            .map(|entry| format!("{}:{:?}", entry.name.0, entry.groups))
            .collect();
        parts.push(format!("hooks={}", hooks.join(",")));
    }
    if !parsed.members.is_empty() {
        let members: Vec<&str> = parsed.members.iter().map(|mem| &*mem.0).collect();
        parts.push(format!("members={}", members.join(",")));
    }
    Ok(parts.join(" "))
}

fn subject(input: Input) -> Result<Value, Failure> {
    told(input).map(std::borrow::Cow::Owned)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
