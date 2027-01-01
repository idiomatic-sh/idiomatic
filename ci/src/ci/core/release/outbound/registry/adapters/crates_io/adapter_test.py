"""What the crates.io adapter of `registry` promises beside the port's contract."""

from __future__ import annotations

import io
import json
import subprocess
import urllib.error
import urllib.request
from contextlib import contextmanager, nullcontext
from pathlib import Path

import pytest
from ci.core.release.domain.publish.service import publishable_to_registry
from ci.core.release.outbound.registry.adapters.crates_io import adapter as crates_io_adapter
from ci.core.release.outbound.registry.adapters.crates_io import factory as registry_factory
from ci.core.release.outbound.registry.adapters.crates_io.adapter import (
    CratesIoClient,
    _resolve_workspace_members,
    owned_publishable_crates,
)
from ci.core.release.outbound.registry.fixtures import contract
from ci.core.release.outbound.registry.types import PublishedCrate
from ci.kernel.products.domain.types import RELEASE_PRODUCTS, manifest_directory

ROOT = Path(__file__).resolve().parents[9]


@contextmanager
def json_response(payload: object):
    yield io.BytesIO(json.dumps(payload).encode("utf-8"))


@contextmanager
def raw_response(data: bytes):
    yield io.BytesIO(data)


@pytest.fixture(autouse=True)
def no_real_sleep(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(crates_io_adapter.time, "sleep", lambda _: None)


def crate_payload(name: str, versions: list[tuple[str, bool]] = (), *, crate_id: str | None = None) -> dict:
    ident = name if crate_id is None else crate_id
    return {
        "crate": {"id": ident, "name": ident},
        "versions": [{"crate": ident, "num": num, "yanked": yanked} for num, yanked in versions],
    }


def test_contract_with_mocked_crates_io(monkeypatch: pytest.MonkeyPatch) -> None:
    def lookup(request, timeout):
        if request.full_url == "https://crates.io/api/v1/crates/idiomatic-sh-ryo-sdk":
            return json_response(crate_payload("idiomatic-sh-ryo-sdk", [("0.1.1", False)]))
        raise urllib.error.HTTPError(request.full_url, 404, "Not Found", {}, None)

    monkeypatch.setattr(urllib.request, "urlopen", lookup)
    contract.check(registry_factory.new(ROOT))


def test_reports_all_colliding_crates_and_ignores_404s(monkeypatch: pytest.MonkeyPatch) -> None:
    colliding = {
        "https://crates.io/api/v1/crates/idiomatic-sh-ryo-sdk": crate_payload(
            "idiomatic-sh-ryo-sdk", [("0.5.0", False), ("1.0.0+one", False)]
        ),
        "https://crates.io/api/v1/crates/idiomatic-sh-ryo-plan": crate_payload(
            "idiomatic-sh-ryo-plan", [("0.5.0", True), ("1.0.0+one", True)]
        ),
    }

    def lookup(request, timeout):
        if request.full_url in colliding:
            return json_response(colliding[request.full_url])
        raise urllib.error.HTTPError(request.full_url, 404, "Not Found", {}, None)

    monkeypatch.setattr(urllib.request, "urlopen", lookup)
    port = registry_factory.new(ROOT)
    assert port.published_crates("ryo", "HEAD", "0.5.0") == (
        PublishedCrate("idiomatic-sh-ryo-plan", "0.5.0"),
        PublishedCrate("idiomatic-sh-ryo-sdk", "0.5.0"),
    )
    # SemVer build-metadata collisions (`1.0.0+two` vs existing `1.0.0+one`, both published and yanked) block tagging!
    assert port.published_crates("ryo", "HEAD", "1.0.0+two") == (
        PublishedCrate("idiomatic-sh-ryo-plan", "1.0.0+two"),
        PublishedCrate("idiomatic-sh-ryo-sdk", "1.0.0+two"),
    )


def test_version_and_crate_lookups_reject_canonicalized_mismatch_and_distinguish_yanked_and_build_meta(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    responses = {
        "https://crates.io/api/v1/crates/foo-bar": crate_payload("foo_bar", [("1.0.0", False)]),
        "https://crates.io/api/v1/crates/yanked-pkg": crate_payload("yanked-pkg", [("1.0.0", True)]),
        "https://crates.io/api/v1/crates/build-pub": crate_payload("build-pub", [("1.0.0+one", False)]),
        "https://crates.io/api/v1/crates/build-yank": crate_payload("build-yank", [("1.0.0+one", True)]),
        "https://crates.io/api/v1/crates/exact-name": crate_payload("exact-name", []),
    }

    def lookup(request, timeout):
        if request.full_url in responses:
            return json_response(responses[request.full_url])
        raise urllib.error.HTTPError(request.full_url, 404, "Not Found", {}, None)

    monkeypatch.setattr(urllib.request, "urlopen", lookup)
    port = registry_factory.new(ROOT)
    assert port.package_registered("exact-name") is True
    assert port.package_registered("foo-bar") is False
    assert port.version_published("foo-bar", "1.0.0") is False
    assert port.version_available("foo-bar", "1.0.0") is False
    # Yanked versions occupy the version slot (blocking publish/tag) but are NOT available as dependencies.
    assert port.version_published("yanked-pkg", "1.0.0") is True
    assert port.version_available("yanked-pkg", "1.0.0") is False
    # SemVer build-metadata collisions occupy the slot, while only exact non-yanked versions are resumable/available.
    assert port.version_published("build-pub", "1.0.0+one") is True
    assert port.version_available("build-pub", "1.0.0+one") is True
    assert port.version_published("build-pub", "1.0.0+two") is True
    assert port.version_available("build-pub", "1.0.0+two") is False
    assert port.version_published("build-pub", "1.0.0") is True
    assert port.version_available("build-pub", "1.0.0") is False
    assert port.version_published("build-yank", "1.0.0+two") is True
    assert port.version_available("build-yank", "1.0.0+two") is False


def test_malformed_empty_or_null_200_responses_fail_closed(monkeypatch: pytest.MonkeyPatch) -> None:
    port = registry_factory.new(ROOT)
    monkeypatch.setattr(urllib.request, "urlopen", lambda req, timeout: nullcontext(None))
    with pytest.raises(RuntimeError, match="no response stream"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(urllib.request, "urlopen", lambda req, timeout: raw_response(b""))
    with pytest.raises(ValueError, match="empty response body"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(urllib.request, "urlopen", lambda req, timeout: json_response(["not-a-dict"]))
    with pytest.raises(TypeError, match="non-object JSON"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(urllib.request, "urlopen", lambda req, timeout: json_response({}))
    with pytest.raises(TypeError, match="without 'crate' object"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(
        urllib.request,
        "urlopen",
        lambda req, timeout: json_response({"crate": {"id": "a", "name": "a"}}),
    )
    with pytest.raises(TypeError, match="without 'versions' list"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(
        urllib.request,
        "urlopen",
        lambda req, timeout: json_response(
            {"crate": {"id": "a", "name": "a"}, "versions": [{"num": "1.0.0", "yanked": False}]}
        ),
    )
    with pytest.raises(TypeError, match="missing string 'crate' or 'num'"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(
        urllib.request,
        "urlopen",
        lambda req, timeout: json_response(
            {"crate": {"id": "a", "name": "a"}, "versions": [{"crate": "b", "num": "1.0.0", "yanked": False}]}
        ),
    )
    with pytest.raises(RuntimeError, match="mismatched version crate 'b'"):
        port.version_published("a", "1.0.0")

    monkeypatch.setattr(
        urllib.request,
        "urlopen",
        lambda req, timeout: json_response(
            {"crate": {"id": "a", "name": "a"}, "versions": [{"crate": "a", "num": "1.0.0", "yanked": "nope"}]}
        ),
    )
    with pytest.raises(TypeError, match="non-boolean 'yanked'"):
        port.version_available("a", "1.0.0")


def test_non_404_http_error_propagates_loudly(monkeypatch: pytest.MonkeyPatch) -> None:
    def lookup(request, timeout):
        raise urllib.error.HTTPError(request.full_url, 503, "Service Unavailable", {}, None)

    monkeypatch.setattr(urllib.request, "urlopen", lookup)
    with pytest.raises(urllib.error.HTTPError):
        registry_factory.new(ROOT).published_crates("instrumentation", "HEAD", "0.1.1")


def test_git_failure_propagates_loudly_instead_of_returning_empty() -> None:
    with pytest.raises(subprocess.CalledProcessError):
        registry_factory.new(ROOT).published_crates("ryo", "0000000000000000000000000000000000000000", "0.5.0")


def test_missing_or_incomplete_workspace_members_fails_loudly() -> None:
    with pytest.raises(RuntimeError, match="workspace_members"):
        _resolve_workspace_members({"packages": []})
    with pytest.raises(RuntimeError, match="workspace_members"):
        _resolve_workspace_members({"workspace_members": [], "packages": []})
    with pytest.raises(RuntimeError, match="unresolved"):
        _resolve_workspace_members({"workspace_members": ["pkg#1.0.0"], "packages": []})


def test_implicit_path_member_included_and_inherited_publish_false_excluded(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Cargo automatically includes in-workspace path dependencies (not listed in `members`) and resolves
    `[workspace.package] publish = false` inherited via `publish.workspace = true`."""
    monkeypatch.setenv("RUSTC_WRAPPER", "")
    repo = tmp_path / "repo"
    ws = repo / "projects" / "ryo"
    (ws / "cli" / "src").mkdir(parents=True)
    (ws / "core" / "src").mkdir(parents=True)
    (ws / "private" / "src").mkdir(parents=True)
    (ws / "altreg" / "src").mkdir(parents=True)
    (repo / "tools" / "shared" / "src").mkdir(parents=True)

    (ws / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["cli", "private", "altreg", "../../tools/shared"]\nresolver = "3"\n\n'
        '[workspace.package]\nversion = "0.5.0"\nedition = "2024"\npublish = false\n',
        encoding="utf-8",
    )
    (ws / "altreg" / "Cargo.toml").write_text(
        '[package]\nname = "demo-altreg"\nversion.workspace = true\nedition.workspace = true\npublish = ["private"]\n',
        encoding="utf-8",
    )
    (ws / "altreg" / "src" / "lib.rs").write_text("pub fn alt() {}\n", encoding="utf-8")
    (repo / "tools" / "shared" / "Cargo.toml").write_text(
        '[package]\nname = "demo-shared"\nversion = "0.2.0"\nedition = "2024"\nworkspace = "../../projects/ryo"\n',
        encoding="utf-8",
    )
    (repo / "tools" / "shared" / "src" / "lib.rs").write_text("pub fn shared() {}\n", encoding="utf-8")
    (ws / "cli" / "Cargo.toml").write_text(
        '[package]\nname = "demo-cli"\nversion.workspace = true\nedition.workspace = true\n\n'
        '[dependencies]\ndemo-core = { path = "../core", version = "0.5.0" }\n',
        encoding="utf-8",
    )
    (ws / "cli" / "src" / "lib.rs").write_text("pub fn run() {}\n", encoding="utf-8")
    (ws / "core" / "Cargo.toml").write_text(
        '[package]\nname = "demo-core"\nversion.workspace = true\nedition.workspace = true\n',
        encoding="utf-8",
    )
    (ws / "core" / "src" / "lib.rs").write_text("pub fn core() {}\n", encoding="utf-8")
    (ws / "private" / "Cargo.toml").write_text(
        '[package]\nname = "demo-private"\nversion.workspace = true\nedition.workspace = true\n'
        "publish.workspace = true\n",
        encoding="utf-8",
    )
    (ws / "private" / "src" / "lib.rs").write_text("pub fn priv_fn() {}\n", encoding="utf-8")

    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=ws, check=True, capture_output=True)
    subprocess.run(["git", "init"], cwd=repo, check=True, capture_output=True)
    subprocess.run(["git", "config", "user.name", "Test"], cwd=repo, check=True)
    subprocess.run(["git", "config", "user.email", "test@example.invalid"], cwd=repo, check=True)
    subprocess.run(["git", "add", "."], cwd=repo, check=True)
    subprocess.run(["git", "commit", "-m", "init"], cwd=repo, check=True, capture_output=True)

    discovered = owned_publishable_crates(repo, "ryo", "HEAD", "0.5.0")
    assert discovered == (
        PublishedCrate("demo-cli", "0.5.0"),
        PublishedCrate("demo-core", "0.5.0"),
        PublishedCrate("demo-shared", "0.2.0"),
    )


def test_crates_io_client_paces_requests_and_retries_429_fail_closed(monkeypatch: pytest.MonkeyPatch) -> None:
    clock = [10.0]
    sleeps: list[float] = []

    def fake_monotonic() -> float:
        return clock[0]

    def fake_sleep(seconds: float) -> None:
        sleeps.append(seconds)
        clock[0] += seconds

    responses: list[object] = [
        urllib.error.HTTPError("https://crates.io/api/v1/crates/a", 404, "Not Found", {}, None),
        urllib.error.HTTPError(
            "https://crates.io/api/v1/crates/b", 429, "Too Many Requests", {"Retry-After": "3"}, None
        ),
        json_response(crate_payload("b", [("1.0.0", False)])),
        urllib.error.HTTPError(
            "https://crates.io/api/v1/crates/d", 429, "Too Many Requests", {"Retry-After": "nan"}, None
        ),
        json_response(crate_payload("d", [])),
    ]

    def fake_urlopen(request, timeout):
        result = responses.pop(0)
        if isinstance(result, Exception):
            raise result
        return result

    monkeypatch.setattr(urllib.request, "urlopen", fake_urlopen)
    client = CratesIoClient(min_interval=1.0, max_retries=2, monotonic=fake_monotonic, sleep=fake_sleep)
    assert client.version_exists("a", "1.0.0") is False
    clock[0] += 0.25  # Only 0.25s elapsed before second call -> must sleep 0.75s to maintain >= 1.0s pacing.
    assert client.version_exists("b", "1.0.0") is True
    clock[0] += 1.5
    # Non-finite `Retry-After: nan` falls back safely to exponential backoff (2.0s) instead of propagating NaN.
    assert client.crate_exists("d") is True
    assert sleeps == [pytest.approx(0.75), pytest.approx(3.0), pytest.approx(2.0)]

    # Exhausting 429 retries must fail closed by raising HTTPError.
    def always_429(request, timeout):
        raise urllib.error.HTTPError(request.full_url, 429, "Too Many Requests", {"Retry-After": "1"}, None)

    monkeypatch.setattr(urllib.request, "urlopen", always_429)
    exhausting = CratesIoClient(min_interval=1.0, max_retries=2, monotonic=fake_monotonic, sleep=fake_sleep)
    with pytest.raises(urllib.error.HTTPError) as raised:
        exhausting.crate_exists("c")
    assert raised.value.code == 429


@pytest.mark.parametrize("product", RELEASE_PRODUCTS)
def test_owned_publishable_crates_matches_real_cargo_metadata(product: str, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("RUSTC_WRAPPER", "")
    manifest = ROOT / manifest_directory(product) / "Cargo.toml"
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked", "--manifest-path", str(manifest)],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
    )
    members = set(metadata["workspace_members"])
    expected = sorted(
        each["name"]
        for each in metadata["packages"]
        if each["id"] in members and publishable_to_registry(each.get("publish"), "crates-io")
    )
    discovered = [crate.name for crate in owned_publishable_crates(ROOT, product, "HEAD", "0.0.0")]
    assert discovered == expected
