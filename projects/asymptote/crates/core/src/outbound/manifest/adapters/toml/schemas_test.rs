//! What the manifest's schemas accept and refuse.

use super::manifest;
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use asymptote_values::domain::manifest::types::Direction;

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

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_written_tool_preserves_each_group_membership"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = 'unit'\nrun = ['cargo', 'test']\ngroups = ['local', 'test']",
        expect: Expect::Value(std::borrow::Cow::Borrowed("unit:ExitStatus:local,test:2")),
    },
    Case {
        name: CaseName("a_tool_with_an_empty_group_array_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = []\n",
        expect: Expect::Refusal(|actual| {
            matches(actual.contains("`groups` requires one or more nonempty labels"))
        }),
    },
    Case {
        name: CaseName("a_tool_with_an_empty_membership_label_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"lint\", \"\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(actual.contains("`groups` requires one or more nonempty labels"))
        }),
    },
    Case {
        name: CaseName("the_former_scalar_group_key_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroup = \"lint\"\n",
        expect: Expect::Refusal(|actual| matches(actual.starts_with("unknown field `group`"))),
    },
    Case {
        name: CaseName("a_sarif_tool_and_an_exit_status_tool_are_read"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"lint\"\nrun = [\"lint\"]\ngroups = [\"lint\"]\noutput = \"sarif\"\n\n[[tools]]\nid = \"fmt\"\nrun = [\"fmt\"]\ngroups = [\"lint\"]\nfix = [\"fmt\", \"--write\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("lint:Sarif:1 fmt:ExitStatus:1")),
    },
    Case {
        name: CaseName("a_perf_tool_reading_bencher_metric_format_is_read"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"bench\"\nrun = [\"bench\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("bench:Bmf:perf:1")),
    },
    Case {
        name: CaseName("a_perf_tool_with_a_tolerance_is_read"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"bench\"\nrun = [\"bench\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\ntolerance-percent = { peak-megabytes = 5, store-bytes = 1 }\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "bench:Bmf:perf:1:tolerance peak-megabytes=5,store-bytes=1",
        )),
    },
    Case {
        name: CaseName("a_perf_tool_with_higher_is_better_is_read"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"cov\"\nrun = [\"cov\"]\ngroups = [\"coverage\"]\noutput = \"bmf\"\ntolerance-percent = { line-percent = 2 }\nhigher-is-better = [\"line-percent\", \"branch-percent\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "cov:Bmf:coverage:1:tolerance line-percent=2:higher-is-better branch-percent,line-percent",
        )),
    },
    Case {
        name: CaseName("a_tolerance_on_a_tool_that_is_not_a_perf_tool_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"test\"]\ntolerance-percent = { peak-megabytes = 5, store-bytes = 1 }\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual == "tool `t`: `tolerance-percent` applies to a tool whose `output` is `bmf`",
            )
        }),
    },
    Case {
        name: CaseName("a_tolerance_that_names_no_measure_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\ntolerance-percent = {}\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual.starts_with(
                    "tool `b`: `tolerance-percent` names each measure and its percent",
                ),
            )
        }),
    },
    Case {
        name: CaseName("higher_is_better_on_an_exit_tool_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"test\"]\nhigher-is-better = [\"line-percent\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual == "tool `t`: `higher-is-better` applies to a tool whose `output` is `bmf`",
            )
        }),
    },
    Case {
        name: CaseName("higher_is_better_on_a_sarif_tool_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"l\"\nrun = [\"l\"]\ngroups = [\"lint\"]\noutput = \"sarif\"\nhigher-is-better = [\"line-percent\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual == "tool `l`: `higher-is-better` applies to a tool whose `output` is `bmf`",
            )
        }),
    },
    Case {
        name: CaseName("higher_is_better_on_a_junit_tool_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"u\"\nrun = [\"u\"]\ngroups = [\"test\"]\noutput = \"junit\"\nhigher-is-better = [\"line-percent\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual == "tool `u`: `higher-is-better` applies to a tool whose `output` is `bmf`",
            )
        }),
    },
    Case {
        name: CaseName("higher_is_better_naming_no_measure_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\nhigher-is-better = []\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual.starts_with(
                    "tool `b`: `higher-is-better` names one or more nonempty measures",
                ),
            )
        }),
    },
    Case {
        name: CaseName("higher_is_better_with_an_empty_measure_name_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\nhigher-is-better = [\"line-percent\", \"\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual.starts_with(
                    "tool `b`: `higher-is-better` names one or more nonempty measures",
                ),
            )
        }),
    },
    Case {
        name: CaseName("higher_is_better_with_duplicate_measure_names_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"b\"\nrun = [\"b\"]\ngroups = [\"perf\"]\noutput = \"bmf\"\nhigher-is-better = [\"line-percent\", \"line-percent\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual
                    == "tool `b`: `higher-is-better` names measure `line-percent` more than once",
            )
        }),
    },
    Case {
        name: CaseName("a_test_tool_reading_its_exit_status_is_read"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\ngroups = [\"test\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("t:ExitStatus:test:1")),
    },
    Case {
        name: CaseName("a_workspace_root_with_members_and_no_tool_is_read"),
        word: Word::Succeeds,
        input: || "members = [\"crates/*\", \"tools/one\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("members=crates/*,tools/one")),
    },
    Case {
        name: CaseName("a_tool_without_a_group_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual
                    == "tool `a`: `groups` requires one or more nonempty labels, such as [\"lint\"]",
            )
        }),
    },
    Case {
        name: CaseName("a_timeout_of_zero_seconds_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\ntimeout-seconds = 0\n",
        expect: Expect::Refusal(|actual| {
            matches(actual == "tool `a`: `timeout-seconds` is a positive number of seconds, not 0")
        }),
    },
    Case {
        name: CaseName("a_member_that_climbs_out_is_refused"),
        word: Word::Refuses,
        input: || "members = [\"../other\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(actual.starts_with("member `../other` is not a relative glob"))
        }),
    },
    Case {
        name: CaseName("any_group_label_and_a_hooks_table_are_read"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"r\"\nrun = [\"r\"]\ngroups = [\"release\"]\n\n[hooks]\npre-commit = [\"lint\", \"test\"]\npre-push = [\"perf\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "r:ExitStatus:release:1 hooks=pre-commit:[Group(\"lint\"), Group(\"test\")],pre-push:[Group(\"perf\")]",
        )),
    },
    Case {
        name: CaseName("reuse_is_no_key_a_tool_that_reads_a_git_range_is_stamped_with_its_commits"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"c\"\nrun = [\"c\"]\ngroups = [\"lint\"]\nreuse = false\n",
        expect: Expect::Refusal(|actual| matches(actual.starts_with("unknown field `reuse`"))),
    },
    Case {
        name: CaseName("a_hooks_table_alone_is_a_manifest"),
        word: Word::Succeeds,
        input: || "[hooks]\npre-commit = [\"lint\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "hooks=pre-commit:[Group(\"lint\")]",
        )),
    },
    Case {
        name: CaseName("a_hook_git_does_not_run_is_refused_with_the_hooks"),
        word: Word::Refuses,
        input: || "[hooks]\npre-lunch = [\"lint\"]\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual
                    .starts_with("hook `pre-lunch` is not a git hook: use one of applypatch-msg, "),
            )
        }),
    },
    Case {
        name: CaseName("a_hook_that_lists_no_group_is_refused"),
        word: Word::Refuses,
        input: || "[hooks]\npre-commit = []\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual
                    == "hook `pre-commit` lists no group: list a group, or remove the hook from `[hooks]` to install none",
            )
        }),
    },
    Case {
        name: CaseName("no_tool_is_refused"),
        word: Word::Refuses,
        input: || "tools = []\n",
        expect: Expect::Refusal(|actual| matches(actual == "it names no tool")),
    },
    Case {
        name: CaseName("two_tools_of_one_id_are_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n\n[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n",
        expect: Expect::Refusal(|actual| matches(actual == "two tools are named `a`")),
    },
    Case {
        name: CaseName("a_junit_tool_reads_as_junit_output"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"unit\"\nrun = [\"pytest\", \"--junitxml=-\"]\ngroups = [\"test\"]\noutput = \"junit\"\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("unit:Junit:test:2")),
    },
    Case {
        name: CaseName("an_output_asymptote_does_not_read_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\noutput = \"ruff\"\n",
        expect: Expect::Refusal(|actual| {
            matches(actual == "tool `a`: `output` is `sarif`, `bmf`, `junit` or absent, not `ruff`")
        }),
    },
    Case {
        name: CaseName("targets_cannot_override_the_manifest_anchor_with_git_magic"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = 't'\nrun = ['t']\ngroups = ['lint']\ntarget = ':(top)shared/**'\n",
        expect: Expect::Refusal(|actual| {
            matches(actual == "tool `t`: `target` must be a nonempty relative Git glob")
        }),
    },
    Case {
        name: CaseName("v1_keys_are_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"a\"\nrun = [\"a\"]\ngroups = [\"lint\"]\nparser = \"sarif\"\n",
        expect: Expect::Refusal(|actual| {
            matches(
                actual
                    == "unknown field `parser`, expected one of `id`, `target`, `run`, `fix`, `groups`, `output`, `timeout-seconds`, `tolerance-percent`, `higher-is-better`",
            )
        }),
    },
    Case {
        name: CaseName("an_empty_command_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"a\"\nrun = []\ngroups = [\"lint\"]\n",
        expect: Expect::Refusal(|actual| matches(actual == "tool `a` runs an empty command")),
    },
    Case {
        name: CaseName("braces_are_accepted_in_a_literal_command_argument"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\", \"{lang}\"]\ngroups = [\"check\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("t:ExitStatus:check:2")),
    },
    Case {
        name: CaseName("the_removed_inputs_key_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\", \"-p\", \"x-{lang}\"]\ngroups = [\"check\"]\ninputs = [\"languages\"]\n",
        expect: Expect::Refusal(|actual| matches(actual.contains("unknown field `inputs`"))),
    },
    Case {
        name: CaseName("braces_are_accepted_in_a_fix_argument"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"t\"\nrun = [\"t\"]\nfix = [\"t\", \"{dir}\"]\ngroups = [\"lint\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("t:ExitStatus:1")),
    },
    Case {
        name: CaseName("braces_around_no_name_are_text_in_run"),
        word: Word::Succeeds,
        input: || "[[tools]]\nid = \"g\"\nrun = [\"grep\", \"-E\", \"^={7}$\"]\ngroups = [\"lint\"]\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("g:ExitStatus:3")),
    },
    Case {
        name: CaseName("an_empty_id_is_refused"),
        word: Word::Refuses,
        input: || "[[tools]]\nid = \"\"\nrun = [\"a\"]\ngroups = [\"lint\"]\n",
        expect: Expect::Refusal(|actual| matches(actual == "a tool has an empty id")),
    },
];

fn told(text: Input) -> Result<String, Failure> {
    let original = manifest(text)?;
    let parsed = manifest(&super::written(&original)?)?;
    assert_eq!(parsed, original);
    let mut parts: Vec<String> = parsed
        .tools
        .iter()
        .map(|tool| {
            let names: Vec<&str> = tool.groups.iter().map(|group| group.0.as_ref()).collect();
            let group = match names.as_slice() {
                ["lint"] => String::new(),
                _ => format!(":{}", names.join(",")),
            };
            let tolerance = if tool.tolerance.is_empty() {
                String::new()
            } else {
                let items: Vec<String> = tool
                    .tolerance
                    .iter()
                    .map(|(measure, percent)| format!("{}={}", measure.0, percent.0))
                    .collect();
                format!(":tolerance {}", items.join(","))
            };
            let higher: Vec<&str> = tool
                .direction
                .iter()
                .filter_map(|(name, dir)| (*dir == Direction::HigherIsBetter).then_some(&*name.0))
                .collect();
            let higher_text = if higher.is_empty() {
                String::new()
            } else {
                format!(":higher-is-better {}", higher.join(","))
            };
            format!(
                "{}:{:?}{group}:{}{tolerance}{higher_text}",
                tool.id.0,
                tool.output,
                tool.run.0.len()
            )
        })
        .collect();
    if !parsed.hooks.is_empty() {
        let hooks: Vec<String> = parsed
            .hooks
            .iter()
            .map(|hook| format!("{}:{:?}", hook.name.0, hook.groups))
            .collect();
        parts.push(format!("hooks={}", hooks.join(",")));
    }
    if !parsed.members.is_empty() {
        let members: Vec<&str> = parsed.members.iter().map(|member| &*member.0).collect();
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
