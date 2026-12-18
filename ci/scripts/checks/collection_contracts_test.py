"""Failures that static checker discovery alone cannot catch."""

import json
import subprocess

import pytest
import tomllib

from ci.scripts.checks.collection_contracts import (
    Contract,
    base_scope,
    current_scope,
    placements,
    production_documents,
    production_subjects,
    verify,
)
from ci.scripts.checks.crate_roles import placement_specs

BASE = "catalog::collections::operators"
TEST = f"{BASE}::group_min::item_test::shared"
SUBJECT = f"demo::{BASE}::group_min::item::GroupMin"
CHECKER = "demo::cases::exercise"
SUBJECTS = {SUBJECT.rpartition("::")[0]: "GroupMin"}
EXPECTED = {TEST: Contract("cases::exercise", f"{BASE}::group_min::item", "function")}
PASSED = f"test {TEST} ... ok"
SPEC = {
    "spec": "idiomatic.arch/collection-contracts",
    "include": ["crates/demo/src/catalog/collections/operators"],
    "params": {
        "shape": "function",
        "checker": "crate::cases::exercise",
        "entry": "shared",
    },
}


def receipt(test=TEST, checker=CHECKER, subject=SUBJECT):
    return f"CONTRACT\t{test}\t{checker}<{subject}>\t{subject}\n"


def test_new_item_requires_its_own_receipt_without_declaring_a_test(tmp_path):
    directory = tmp_path / "crates/demo"
    root = tmp_path / SPEC["include"][0]
    member = root / "group_min"
    member.mkdir(parents=True)
    (member / "item.rs").touch()
    assert placements(tmp_path, [directory], [SPEC]) == {directory: EXPECTED}
    verify("demo", EXPECTED, PASSED, receipt(), SUBJECTS)
    (root / "group_max").mkdir()
    (root / "group_max/item.rs").touch()
    expected = placements(tmp_path, [directory], [SPEC])[directory]
    with pytest.raises(ValueError, match="group_max"):
        verify("demo", expected, PASSED, receipt(), SUBJECTS)


def test_unknown_empty_unowned_and_repeated_collections_fail(tmp_path):
    directory = tmp_path / "crates/demo"
    root = tmp_path / SPEC["include"][0]
    with pytest.raises(ValueError, match="unknown"):
        placements(tmp_path, [directory], [SPEC])
    root.mkdir(parents=True)
    with pytest.raises(ValueError, match="empty"):
        placements(tmp_path, [directory], [SPEC])
    with pytest.raises(ValueError, match="outside"):
        placements(tmp_path, [], [SPEC])
    (root / "group_min").mkdir()
    (root / "group_min/item.rs").touch()
    with pytest.raises(ValueError, match="duplicate"):
        placements(tmp_path, [directory], [SPEC, SPEC])


@pytest.mark.parametrize("shape", ["function", "method"])
def test_borrowed_member_matches_its_exact_checker_instantiation(shape):
    borrowed = f"{SUBJECT}<'_>"
    contract = Contract("cases::exercise", f"{BASE}::group_min::item", shape)

    def evidence(checked, reported):
        checker = (
            f"{CHECKER}<{checked}>"
            if shape == "function"
            else f"demo::cases<{checked}>::exercise"
        )
        return f"CONTRACT\t{TEST}\t{checker}\t{reported}\n"

    verify("demo", {TEST: contract}, PASSED, evidence(borrowed, borrowed), SUBJECTS)
    for actual, claimed in [(borrowed, SUBJECT), (SUBJECT, borrowed)]:
        with pytest.raises(ValueError, match="unexpected demo::cases"):
            verify(
                "demo", {TEST: contract}, PASSED, evidence(actual, claimed), SUBJECTS
            )


@pytest.mark.parametrize(
    "suffix", ["<'static>", "<'a>", "<'_, Other>", "<'_>>", "<'_", "<'_::Type>"]
)
def test_malformed_or_unexpected_lifetime_is_not_a_member(suffix):
    invalid = f"{SUBJECT}{suffix}"
    with pytest.raises(ValueError, match="unexpected generic subject"):
        verify("demo", EXPECTED, PASSED, receipt(subject=invalid), SUBJECTS)


@pytest.mark.parametrize(
    "evidence",
    [
        "",
        "CONTRACT\tmissing-fields",
        receipt() + receipt(),
        receipt(test=TEST.replace("group_min", "group_max")),
        receipt(test=TEST.replace("shared", "private")),
        receipt(checker=CHECKER.replace("exercise", "noop")),
        receipt(checker=CHECKER.replace("demo", "other")),
        receipt(
            subject=SUBJECT.replace("group_min", "group_max").replace(
                "GroupMin", "GroupMax"
            )
        ),
        receipt(subject=SUBJECT.replace("GroupMin", "Decoy")),
        receipt(subject=SUBJECT.replace("demo", "other")),
        receipt(subject=SUBJECT.replace("::item::", "::item_test::")),
        receipt(subject=f"demo::Wrapper<{SUBJECT}>"),
        receipt().replace("GroupMin>", "GroupMax>"),
    ],
)
def test_missing_swapped_duplicate_and_untyped_evidence_fails(evidence):
    with pytest.raises(ValueError):
        verify("demo", EXPECTED, PASSED, evidence, SUBJECTS)


@pytest.mark.parametrize("status", ["ignored", "FAILED", "filtered out"])
def test_the_owner_must_pass(status):
    with pytest.raises(ValueError, match="passing"):
        verify("demo", EXPECTED, PASSED.replace("ok", status), receipt(), SUBJECTS)


def test_surviving_collection_cannot_lose_its_spec(tmp_path):
    directory = tmp_path / "crates/demo"
    first = SPEC["include"][0]
    second = first.replace("operators", "functions")
    both = dict(SPEC, include=[first, second])
    for path in (first, second):
        root = tmp_path / path / "group_min"
        root.mkdir(parents=True)
        (root / "item.rs").touch()
    with pytest.raises(ValueError, match="functions"):
        placements(tmp_path, [directory], [SPEC], [both])
    wildcard = dict(SPEC, include=[first.replace("operators", "*")])
    assert len(placements(tmp_path, [directory], [wildcard], [both])[directory]) == 2
    with pytest.raises(ValueError, match="functions"):
        placements(tmp_path, [directory], [SPEC], [wildcard])
    (tmp_path / second / "group_min/item.rs").unlink()
    assert placements(tmp_path, [directory], [SPEC], [both]) == {directory: EXPECTED}


def test_adapter_receipts_follow_production_paths_and_surviving_base_scope(tmp_path):
    directory = tmp_path / "crates/demo"
    spec = dict(
        SPEC,
        include=["crates/demo/src/output/render/adapters"],
        params=dict(
            SPEC["params"], shape="method", checker="crate::cases::Subject::check"
        ),
    )
    root = tmp_path / spec["include"][0]
    member = root / "text"
    member.mkdir(parents=True)
    (member / "adapter.rs").touch()
    module = "output::render::adapters::text"
    test = f"{module}::adapter_test::shared"
    subject = f"demo::{module}::adapter::TextRender<instrumentation::Recorder>"
    passed = f"test {test} ... ok"
    expected = placements(tmp_path, [directory], [spec])[directory]
    assert expected == {
        test: Contract("cases::Subject::check", f"{module}::adapter", "method")
    }
    evidence = f"CONTRACT\t{test}\tdemo::cases::Subject<{subject}>::check\t{subject}\n"
    subjects = {f"demo::{module}::adapter": "TextRender"}
    verify("demo", expected, passed, evidence, subjects)
    for wrong in (
        receipt(test=test, checker="demo::cases::Subject::check", subject=subject),
        evidence.replace("TextRender", "Decoy"),
        evidence.replace("::Subject<", "::Other<"),
        evidence.replace("::check", "::unchecked"),
        evidence.replace("::text::adapter::", "::other::adapter::"),
        evidence.replace("::adapter::", "::adapter_test::"),
        evidence.replace("::Recorder>", "::Recorder>::Other"),
        evidence.replace("::Recorder>", "::Off>", 1),
        evidence.replace("::adapter_test::", "::item_test::"),
    ):
        with pytest.raises(ValueError):
            verify("demo", expected, passed, wrong, subjects)
    with pytest.raises(ValueError, match="text/adapter.rs"):
        placements(tmp_path, [directory], [], [spec])
    (root / "extra").mkdir()
    (root / "extra/adapter.rs").touch()
    with pytest.raises(ValueError, match="extra"):
        verify(
            "demo",
            placements(tmp_path, [directory], [spec])[directory],
            passed,
            evidence,
            subjects,
        )


@pytest.mark.parametrize("role", ["adapter", "item"])
@pytest.mark.parametrize("shape", ["function", "method"])
def test_checker_shape_is_independent_of_member_role(tmp_path, role, shape):
    directory = tmp_path / "crates/demo"
    member = tmp_path / SPEC["include"][0] / "one"
    member.mkdir(parents=True)
    (member / f"{role}.rs").touch()
    checker = "crate::cases::Subject::check"
    spec = dict(SPEC, params=dict(SPEC["params"], shape=shape, checker=checker))
    expected = placements(tmp_path, [directory], [spec])[directory]
    test = f"{BASE}::one::{role}_test::shared"
    passed = f"test {test} ... ok"
    for suffix in ("", "<instrumentation::Recorder>"):
        subject = f"demo::{BASE}::one::{role}::One{suffix}"
        for actual, path in (
            ("function", f"demo::cases::Subject::check<{subject}>"),
            ("method", f"demo::cases::Subject<{subject}>::check"),
        ):
            evidence = f"CONTRACT\t{test}\t{path}\t{subject}\n"
            if actual == shape:
                verify(
                    "demo",
                    expected,
                    passed,
                    evidence,
                    {f"demo::{BASE}::one::{role}": "One"},
                )
            else:
                with pytest.raises(ValueError, match="unexpected"):
                    verify(
                        "demo",
                        expected,
                        passed,
                        evidence,
                        {f"demo::{BASE}::one::{role}": "One"},
                    )


@pytest.mark.parametrize("shape", [None, "unknown", "method"])
def test_invalid_shape_or_method_missing_its_owner_fails(tmp_path, shape):
    params = dict(SPEC["params"], checker="crate::check")
    if shape is None:
        del params["shape"]
    else:
        params["shape"] = shape
    with pytest.raises(ValueError, match="invalid collection contract"):
        placements(tmp_path, [], [dict(SPEC, params=params)])


@pytest.mark.parametrize("role", ["item", "adapter"])
def test_moving_a_production_member_requires_a_covering_scope(tmp_path, role):
    def git(*args):
        subprocess.run(["git", *args], cwd=tmp_path, check=True, capture_output=True)

    git("init")
    directory = tmp_path / "crates/demo"
    pattern = "crates/*/src/domain/manifests/collections/manifests"
    (tmp_path / "tastemaker.toml").write_text(
        f'[[specs]]\nspec = "{SPEC["spec"]}"\ninclude = ["{pattern}"]\n'
    )
    original = directory / "src/domain/manifests/collections/manifests"
    for member in ("one", "two"):
        (original / member).mkdir(parents=True)
        (original / member / f"{role}.rs").write_text(f"pub struct {member.title()};")
    git("add", ".")
    git(
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-m",
        "base",
    )
    moved = directory / "src/moved"
    moved.mkdir()
    git("mv", str(original / "one"), str(moved / "one"))
    old, renames = base_scope(tmp_path, "HEAD")
    current = dict(SPEC, include=[pattern])
    with pytest.raises(ValueError, match="uncovered moved contract"):
        placements(tmp_path, [directory], [current], old, renames)
    covered = dict(SPEC, include=[pattern, "crates/demo/src/moved"])
    assert (
        len(placements(tmp_path, [directory], [covered], old, renames)[directory]) == 2
    )


NESTED = {
    "spec": "idiomatic.ryo/demo-crate",
    "include": ["crates/{crate}"],
}
BINDING = """
[[specs]]
spec = "idiomatic.arch/collection-contracts@0.3.2"
include = ["src/*/collections/{collection}"]
params = { shape = "function", checker = "crate::cases::check_{stem}", entry = "{stem}_contract" }
"""


def write_nested_role(root, content=BINDING):
    (root / "tastemaker.toml").write_text(
        '[[specs]]\nspec = "idiomatic.ryo/demo-crate"\ninclude = ["crates/{crate}"]\n'
    )
    (root / "tastemaker.lock").write_text(
        '[packages."idiomatic.ryo".specs]\ndemo-crate = "1.2.3"\n'
    )
    definition = root / "tastemaker/specs/demo-crate/1.2.3/spec.toml"
    definition.parent.mkdir(parents=True)
    definition.write_text(content)
    return definition


def test_grouped_crates_discover_siblings_and_retain_historical_contracts(tmp_path):
    def git(*args):
        subprocess.run(["git", *args], cwd=tmp_path, check=True, capture_output=True)

    git("init")
    write_nested_role(tmp_path)
    (tmp_path / "tastemaker.toml").write_text(
        'variables.omit = ["crates/retired"]\n'
        '[[specs]]\nspec = "idiomatic.ryo/group"\ninclude = ["crates/{family}"]\n'
        'exclude = [{variable = "omit"}]\n'
    )
    (tmp_path / "tastemaker.lock").write_text(
        '[packages."idiomatic.ryo".specs]\ngroup = "0.1.0"\ndemo-crate = "9.9.9"\n'
    )
    group = tmp_path / "tastemaker/specs/group/0.1.0/spec.toml"
    group.parent.mkdir(parents=True)
    group.write_text("""
variables.members = "{name}"
specs = [
    { spec = "idiomatic.ryo/demo-crate@1.2.3", include = [{ variable = "members" }], exclude = ["storage"] },
    { spec = "idiomatic.ryo/demo-crate@1.2.3", alias = "api", include = ["storage/interface"] },
    { spec = "idiomatic.ryo/demo-crate@1.2.3", alias = "drivers", include = ["storage/adapters/{driver}"] },
]
""")
    specs = placement_specs((tmp_path / "tastemaker.toml").read_text(), manifest=True)
    # Excluded directories have no valid interface and cannot be mistaken for packages.
    for path in ("crates/retired/foo", "crates/core/storage"):
        (tmp_path / path / "src/map/collections/keys/one").mkdir(parents=True)

    crates = []

    def add(name):
        crate = tmp_path / "crates/core" / name
        collection = crate / "src/map/collections/keys"
        (collection / "one").mkdir(parents=True)
        (collection / "one/item.rs").touch()
        (collection / "interface.rs").write_text("trait KeysItem { const NAME: Key; }")
        crates.append(crate)

    add("first")
    add("storage/interface")
    add("storage/adapters/memory")
    git("add", ".")
    git(
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-m",
        "base",
    )
    add("second")
    add("storage/adapters/disk")
    previous, renamed = base_scope(tmp_path, "HEAD")
    assert len(previous) == 3
    actual = placements(tmp_path, crates, specs, previous, renamed)
    assert actual == {
        crate: {
            "map::collections::keys::one::item_test::key_contract": Contract(
                "cases::check_key", "map::collections::keys::one::item", "function"
            )
        }
        for crate in crates
    }
    group.write_text(group.read_text().replace('"{name}"', '"second"'))
    assert base_scope(tmp_path, "HEAD") == (previous, renamed)
    with pytest.raises(ValueError, match="removed collection contracts.*first"):
        placements(tmp_path, crates, specs, previous, renamed)


def test_group_cycle_fails_closed(tmp_path):
    path = tmp_path / "tastemaker/specs/loop/0.1.0/spec.toml"
    path.parent.mkdir(parents=True)
    definition = 'specs = [{ spec = "idiomatic.ryo/loop@0.1.0", include = ["."] }]'
    path.write_text(definition)
    with pytest.raises(ValueError, match="cyclic crate group"):
        placements(tmp_path, [], tomllib.loads(definition)["specs"])


def test_named_collections_follow_production_declarations(tmp_path):
    write_nested_role(tmp_path)
    crate = tmp_path / "crates/another"
    collection = crate / "src/measure/collections/indices"
    (collection / "value").mkdir(parents=True)
    (collection / "value/item.rs").touch()
    interface = collection / "interface.rs"
    interface.write_text(
        "trait IndicesItem { const NAME: crate::names::RowIndexName; }"
    )
    expected = placements(tmp_path, [crate], [NESTED])[crate]
    module = "measure::collections::indices::value"
    assert expected == {
        f"{module}::item_test::row_index_contract": Contract(
            "cases::check_row_index", f"{module}::item", "function"
        )
    }
    interface.write_text("trait IndicesItem { const KEY: Key; }")
    with pytest.raises(ValueError, match="missing or ambiguous"):
        placements(tmp_path, [crate], [NESTED])
    interface.write_text("trait IndicesItem { const NAME: Option<Key>; }")
    with pytest.raises(ValueError, match="unsupported collection identity"):
        placements(tmp_path, [crate], [NESTED])


def test_output_contract_follows_owning_module(tmp_path):
    write_nested_role(
        tmp_path,
        """
[[specs]]
spec = "idiomatic.arch/collection-contracts"
include = ["src/output/{output}/adapters"]
params = { shape = "method", checker = "crate::output::{output}::contract::{Output}ContractCase::check", entry = "{output}_contract" }
""",
    )
    crate = tmp_path / "crates/client"
    member = crate / "src/output/query_log/adapters/text"
    member.mkdir(parents=True)
    (member / "adapter.rs").touch()
    module = "output::query_log::adapters::text"
    assert placements(tmp_path, [crate], [NESTED])[crate] == {
        f"{module}::adapter_test::query_log_contract": Contract(
            "output::query_log::contract::QueryLogContractCase::check",
            f"{module}::adapter",
            "method",
        )
    }


@pytest.mark.parametrize(
    ("replacement", "message"),
    [
        ("", "removed collection contracts"),
        (
            "variables.none = []"
            + BINDING.replace(
                '"src/*/collections/{collection}"', '{variable = "none"}'
            ),
            "removed collection contracts",
        ),
        (BINDING.replace("cases::", "wrong::"), "changed collection contract"),
        (BINDING.replace("function", "method"), "changed collection contract"),
        (BINDING.replace("_contract", "_other"), "changed collection contract"),
    ],
)
def test_nested_base_policy_survives_edits(tmp_path, replacement, message):
    def git(*args):
        subprocess.run(["git", *args], cwd=tmp_path, check=True, capture_output=True)

    git("init")
    root = tmp_path / "project"
    root.mkdir()
    definition = write_nested_role(root)
    directory = root / "crates/demo"
    collection = directory / "src/measure/collections/indices"
    (collection / "value").mkdir(parents=True)
    (collection / "value/item.rs").write_text("struct Value;")
    (collection / "interface.rs").write_text("trait IndicesItem { const NAME: Index; }")
    git("add", ".")
    git(
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-m",
        "base",
    )
    definition.write_text(replacement)
    previous, renamed = base_scope(root, "HEAD")
    with pytest.raises(ValueError, match=message):
        placements(root, [directory], [NESTED], previous, renamed)


@pytest.mark.parametrize(
    "source, message",
    [
        ('variables = "bad"', "variables table"),
        ('specs = "bad"', "list of specs"),
        ('specs = ["bad"]', "spec table"),
        ("specs = [{}]", "spec reference"),
        ("specs = [{spec = 42}]", "spec reference"),
        ('specs = [{spec = " "}]', "spec reference"),
    ],
)
def test_malformed_spec_tables_fail_closed(tmp_path, source, message):
    write_nested_role(tmp_path, source)
    with pytest.raises(TypeError, match=message):
        placements(tmp_path, [], [NESTED])


@pytest.mark.parametrize(
    "definition, selectors, error",
    [
        ("", '[{ variable = "declarations" }]', ValueError),
        ("variables.declarations = [1]", '[{ variable = "declarations" }]', TypeError),
        ("", '{ variable = "declarations" }', TypeError),
        ("", '[{ variable = "declarations", part = "more" }]', TypeError),
    ],
)
def test_invalid_selector_variables_fail_closed(tmp_path, definition, selectors, error):
    write_nested_role(
        tmp_path,
        definition + BINDING.replace("params =", f"exclude = {selectors}\nparams ="),
    )
    with pytest.raises(error, match="declarations"):
        placements(tmp_path, [], [NESTED])


def test_exclusions_are_relative_to_each_placement(tmp_path):
    write_nested_role(
        tmp_path,
        "variables.none = []\n"
        'variables.declarations = ["src/catalog/collections/schema", "src/run/collections/labels"]'
        + BINDING.replace(
            "params =",
            'exclude = [{ variable = "none" }, { variable = "declarations" }, "src/run/collections/terms"]\nparams =',
        ),
    )
    spec = dict(
        NESTED,
        include=["crates/{name}", "crates/{name}/interface"],
        exclude=["crates/table"],
    )
    # Neither excluded folder has an interface. Only the nested crate owes a contract.
    (tmp_path / "crates/table/src/catalog/collections/index/one").mkdir(parents=True)
    crate = tmp_path / "crates/table/interface"
    (crate / "src/catalog/collections/schema/one").mkdir(parents=True)
    (crate / "src/run/collections/labels/one").mkdir(parents=True)
    (crate / "src/run/collections/terms/one").mkdir(parents=True)
    collection = crate / "src/run/collections/schema"
    (collection / "one").mkdir(parents=True)
    (collection / "one/item.rs").touch()
    (collection / "interface.rs").write_text(
        "trait SchemaItem { const NAME: HTTPName; }"
    )
    assert placements(tmp_path, [crate], [spec]) == {}
    nested = dict(NESTED, include=["crates/{name}/interface"])
    scope = current_scope(tmp_path, [spec, nested])
    assert [entry["include"] for entry in scope] == [
        [collection.relative_to(tmp_path).as_posix()]
    ]
    expected = placements(tmp_path, [crate], [spec, nested])[crate]
    assert list(expected) == ["run::collections::schema::one::item_test::http_contract"]


@pytest.mark.parametrize(
    ("interface", "message"),
    [
        (None, "missing collection interface"),
        ("trait ThingsItem { fn apply(&self); }", "missing or ambiguous"),
        (
            "trait ThingsItem { const NAME: Option<Key>; }",
            "unsupported collection identity",
        ),
        (
            "use crate::names::RowIndexName as Idx; trait ThingsItem { const NAME: Idx; }",
            "unsupported collection identity",
        ),
        (
            "trait ThingsItem { fn run() { const NAME: Key = KEY; } }",
            "missing or ambiguous",
        ),
        ("trait ThingsItem { /* const NAME: Key; */ }", "missing or ambiguous"),
    ],
)
def test_malformed_collection_cannot_opt_out(tmp_path, interface, message):
    write_nested_role(tmp_path)
    crate = tmp_path / "crates/demo"
    collection = crate / "src/demo/collections/things"
    (collection / "one").mkdir(parents=True)
    (collection / "one/item.rs").touch()
    if interface is not None:
        (collection / "interface.rs").write_text(interface)
    with pytest.raises(ValueError, match=message):
        placements(tmp_path, [crate], [NESTED])


def test_method_before_name_and_acronym(tmp_path):
    write_nested_role(tmp_path)
    crate = tmp_path / "crates/demo"
    collection = crate / "src/demo/collections/things"
    (collection / "one").mkdir(parents=True)
    (collection / "one/item.rs").touch()
    (collection / "interface.rs").write_text("""
        pub trait ThingsItem {
            fn run(&self) { if ready() { do_work(); } }
            const NAME: crate::names::HTTPStatusName;
        }
    """)
    expected = placements(tmp_path, [crate], [NESTED])[crate]
    assert list(expected) == [
        "demo::collections::things::one::item_test::http_status_contract"
    ]


def test_unpinned_crate_spec_has_a_diagnostic(tmp_path):
    write_nested_role(tmp_path)
    (tmp_path / "tastemaker.lock").write_text('[packages."idiomatic.ryo".specs]\n')
    with pytest.raises(ValueError, match="unpinned crate spec demo-crate"):
        placements(tmp_path, [], [NESTED])


@pytest.mark.parametrize(
    ("module", "trait"),
    [
        ("records::collections::logs::append::item", "LogsItem"),
        ("output::audit_log::adapters::file::adapter", "AuditLog"),
    ],
)
def test_compiled_role_selects_one_production_type(module, trait):
    expected = {"shared": Contract("check", module, "function")}
    path = ["example", *module.split("::")]

    def implementation(receiver, trait_id):
        return {
            "inner": {
                "impl": {
                    "trait": {"id": trait_id},
                    "for": {"resolved_path": {"id": receiver}},
                    "is_synthetic": False,
                    "blanket_impl": None,
                    "is_negative": False,
                }
            }
        }

    document = {
        "format_version": 61,
        "includes_private": True,
        "root": 0,
        "paths": {
            "1": {"crate_id": 0, "path": [*path, "Implementation"]},
            "2": {"crate_id": 0, "path": [*path, "Helper"]},
            "3": {"crate_id": 0, "path": [*path[:-3], "interface", trait]},
            "4": {"crate_id": 1, "path": ["core", "fmt", "Debug"]},
        },
        "index": {
            "0": {"name": "example", "inner": {"module": {}}},
            "5": implementation(2, 4),
        },
    }
    with pytest.raises(ValueError, match="expected one production"):
        production_subjects(document, "example", expected)
    document["index"]["6"] = implementation(1, 3)
    assert production_subjects(document, "example", expected) == {
        f"example::{module}": "Implementation"
    }
    document["index"]["7"] = implementation(2, 3)
    with pytest.raises(ValueError, match="expected one production"):
        production_subjects(document, "example", expected)


@pytest.mark.parametrize("kind", ["lib", "rlib"])
def test_collection_artifacts_are_unique_and_match_the_compiled_library(
    tmp_path, monkeypatch, kind
):
    (tmp_path / "Cargo.toml").write_text(
        '[workspace.metadata.api]\nnightly="nightly-2026-08-01"\n'
    )
    selected = [({"id": "pkg", "name": "test-lib"}, tmp_path, {})]
    artifact = tmp_path / "test_lib.json"
    row = json.dumps(
        {
            "reason": "compiler-artifact",
            "package_id": "pkg",
            "target": {"name": "test-lib", "kind": [kind]},
            "filenames": [str(artifact)],
        }
    )

    def build(command, **options):
        assert "--lib" in command and "--document-private-items" in command
        assert "--document-hidden-items" in " ".join(options["env"].values())
        return output

    monkeypatch.setattr(subprocess, "check_output", build)
    output = row
    assert production_documents(tmp_path, selected) == {"pkg": artifact}
    output = ""
    with pytest.raises(ValueError, match="missing production"):
        production_documents(tmp_path, selected)
    output = row + "\n" + row
    with pytest.raises(ValueError, match="ambiguous"):
        production_documents(tmp_path, selected)


@pytest.mark.parametrize(
    "version,private,name",
    [(60, True, "example"), (61, False, "example"), (61, True, "other")],
)
def test_wrong_rustdoc_input_fails_closed(version, private, name):
    doc = {
        "format_version": version,
        "includes_private": private,
        "root": 0,
        "index": {"0": {"name": name}},
    }
    with pytest.raises(ValueError, match="rustdoc"):
        production_subjects(doc, "example", {})


def test_multi_package_crate_roles_resolve_from_lock_paths(tmp_path):
    arch_spec = tmp_path / "shared/specs/domain-crate/1.0.0/spec.toml"
    arch_spec.parent.mkdir(parents=True)
    arch_spec.write_text(BINDING)
    kernel_spec = tmp_path / "crates/kernel/tastemaker/specs/kernel/0.2.0/spec.toml"
    kernel_spec.parent.mkdir(parents=True)
    kernel_spec.write_text(
        'specs = [{ spec = "idiomatic.arch/domain-crate@1.0.0", include = ["{package}"] }]\n'
    )
    (tmp_path / "tastemaker.toml").write_text(
        '[[specs]]\nspec = "idiomatic.ryo.kernel/kernel"\ninclude = ["crates/kernel"]\n'
        '[[specs]]\nspec = "idiomatic.arch/nu-hex"\ninclude = ["crates/workflows/{workflow}"]\n'
    )
    nuhex_spec = tmp_path / "shared/specs/nu-hex/0.7.25/spec.toml"
    nuhex_spec.parent.mkdir(parents=True)
    nuhex_spec.write_text('specs = []\n')
    (tmp_path / "tastemaker.lock").write_text(
        '[packages."idiomatic.arch"]\npath = "shared"\n'
        '[packages."idiomatic.arch".specs]\ndomain-crate = "1.0.0"\nnu-hex = "0.7.25"\n'
        '[packages."idiomatic.ryo.kernel"]\npath = "crates/kernel/tastemaker"\n'
        '[packages."idiomatic.ryo.kernel".specs]\nkernel = "0.2.0"\n'
    )
    crate = tmp_path / "crates/kernel/ops"
    collection = crate / "src/eval/collections/ops"
    (collection / "add").mkdir(parents=True)
    (collection / "add/item.rs").touch()
    (collection / "interface.rs").write_text("trait OpsItem { const NAME: OpName; }")
    specs = placement_specs((tmp_path / "tastemaker.toml").read_text(), manifest=True)
    assert placements(tmp_path, [crate], specs) == {
        crate: {
            "eval::collections::ops::add::item_test::op_contract": Contract(
                "cases::check_op", "eval::collections::ops::add::item", "function"
            )
        }
    }

