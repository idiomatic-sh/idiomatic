"""The `registry` step done through crates.io's HTTP API over Cargo-resolved git snapshots."""

from __future__ import annotations

import io
import json
import math
import os
import subprocess
import tarfile
import tempfile
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from datetime import UTC, datetime
from email.utils import parsedate_to_datetime
from pathlib import Path

from ci.core.release.domain.publish.service import publishable_to_registry
from ci.core.release.outbound.registry.interface import RegistryOutboundPort as Registry
from ci.core.release.outbound.registry.types import PublishedCrate
from ci.kernel.products.domain.types import manifest_directory

USER_AGENT = "idiomatic-sh-release"
MIN_REQUEST_INTERVAL_SECONDS = 1.0
MAX_429_RETRIES = 4
DEFAULT_429_BACKOFF_SECONDS = 2.0


def _retry_after_seconds(headers: object, now: datetime, fallback: float, minimum: float) -> float:
    raw = headers.get("Retry-After") if headers is not None and hasattr(headers, "get") else None
    if isinstance(raw, str) and raw.strip():
        stripped = raw.strip()
        try:
            seconds = float(stripped)
        except ValueError:
            try:
                target = parsedate_to_datetime(stripped)
            except (TypeError, ValueError):
                return max(fallback, minimum)
            if target.tzinfo is None:
                target = target.replace(tzinfo=UTC)
            return max((target - now).total_seconds(), minimum)
        if math.isfinite(seconds):
            return max(seconds, minimum)
    return max(fallback, minimum)


class CratesIoClient:
    """Paced, fail-closed crates.io HTTP client honoring the >= 1 req/s policy and bounded 429 retry."""

    def __init__(
        self,
        *,
        min_interval: float = MIN_REQUEST_INTERVAL_SECONDS,
        max_retries: int = MAX_429_RETRIES,
        monotonic: Callable[[], float] | None = None,
        sleep: Callable[[float], None] | None = None,
    ) -> None:
        self._min_interval = min_interval
        self._max_retries = max_retries
        self._monotonic = monotonic
        self._sleep = sleep
        self._last_request_at: float | None = None

    def _now(self) -> float:
        return time.monotonic() if self._monotonic is None else self._monotonic()

    def _wait(self, seconds: float) -> None:
        if self._sleep is None:
            time.sleep(seconds)
        else:
            self._sleep(seconds)

    def _pace(self) -> None:
        now = self._now()
        if self._last_request_at is not None:
            remaining = self._min_interval - (now - self._last_request_at)
            if remaining > 0:
                self._wait(remaining)
                now = self._now()
        self._last_request_at = now

    def _get_json(self, url: str) -> dict | None:
        """Issue a paced GET returning parsed JSON object on 2xx, `None` on 404, or raising fail-closed."""
        request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        for attempt in range(self._max_retries + 1):
            self._pace()
            try:
                with urllib.request.urlopen(request, timeout=30) as response:
                    if response is None:
                        raise RuntimeError(f"crates.io lookup for {url} returned no response stream")
                    body = response.read()
                    if not body:
                        raise ValueError(f"crates.io lookup for {url} returned an empty response body")
                    payload = json.loads(body.decode("utf-8"))
                    if not isinstance(payload, dict):
                        raise TypeError(f"crates.io lookup for {url} returned non-object JSON payload")
                    return payload
            except urllib.error.HTTPError as error:
                if error.code == 404:
                    return None
                if error.code == 429 and attempt < self._max_retries:
                    backoff = DEFAULT_429_BACKOFF_SECONDS * (2**attempt)
                    delay = _retry_after_seconds(error.headers, datetime.now(UTC), backoff, self._min_interval)
                    self._wait(delay)
                    continue
                raise
        raise AssertionError("unreachable")

    def _crate_payload(self, name: str) -> dict | None:
        """Fetch `/api/v1/crates/{name}` verifying exact crate identity (rejecting `-`/`_` canonicalization)."""
        quoted = urllib.parse.quote(name, safe="")
        payload = self._get_json(f"https://crates.io/api/v1/crates/{quoted}")
        if payload is None:
            return None
        crate = payload.get("crate")
        if not isinstance(crate, dict):
            raise TypeError(f"crates.io lookup for {name!r} returned unexpected payload without 'crate' object")
        crate_id, crate_name = crate.get("id"), crate.get("name")
        if not isinstance(crate_id, str) or not isinstance(crate_name, str):
            raise TypeError(f"crates.io lookup for {name!r} missing string 'id' or 'name' fields")
        if crate_id != name or crate_name != name:
            return None
        return payload

    def _version_status(self, name: str, version: str) -> tuple[bool, bool]:
        """Return `(occupied, available)` distinguishing SemVer core collisions from exact non-yanked matches."""
        payload = self._crate_payload(name)
        if payload is None:
            return False, False
        versions = payload.get("versions")
        if not isinstance(versions, list):
            raise TypeError(f"crates.io lookup for {name}@{version} returned payload without 'versions' list")
        target_core = version.split("+", 1)[0]
        occupied, available = False, False
        for ver in versions:
            if not isinstance(ver, dict):
                raise TypeError(f"crates.io lookup for {name}@{version} returned non-object entry in 'versions'")
            ver_crate, ver_num, yanked = ver.get("crate"), ver.get("num"), ver.get("yanked")
            if not isinstance(ver_crate, str) or not isinstance(ver_num, str):
                raise TypeError(f"crates.io lookup for {name}@{version} missing string 'crate' or 'num' fields")
            if ver_crate != name:
                raise RuntimeError(
                    f"crates.io lookup for {name}@{version} returned mismatched version crate {ver_crate!r}"
                )
            if not isinstance(yanked, bool):
                raise TypeError(f"crates.io lookup for {name}@{version} returned non-boolean 'yanked' field")
            if ver_num.split("+", 1)[0] == target_core:
                occupied = True
                if ver_num == version and not yanked:
                    available = True
        return occupied, available

    def version_exists(self, name: str, version: str) -> bool:
        """Whether crates.io already occupies `version`'s SemVer core slot (including yanked or build-meta variants)."""
        occupied, _available = self._version_status(name, version)
        return occupied

    def version_available(self, name: str, version: str) -> bool:
        """Whether crates.io holds an exact non-yanked match for `(name, version)`."""
        _occupied, available = self._version_status(name, version)
        return available

    def crate_exists(self, name: str) -> bool:
        """Whether crates.io already holds an exact crate identity named `name` (rejecting `-`/`_` canonicalization)."""
        return self._crate_payload(name) is not None


def _workspace_package_version(manifest_path: Path) -> str | None:
    doc = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    workspace_pkg = doc.get("workspace", {}).get("package")
    if isinstance(workspace_pkg, dict):
        raw = workspace_pkg.get("version")
        if isinstance(raw, str) and raw:
            return raw
    root_pkg = doc.get("package")
    if isinstance(root_pkg, dict):
        raw = root_pkg.get("version")
        if isinstance(raw, str) and raw:
            return raw
    return None


def _resolve_workspace_members(metadata: dict) -> list[dict]:
    """Return every package listed in `workspace_members`, failing loudly if metadata is missing or incomplete."""
    raw_members = metadata.get("workspace_members")
    if not isinstance(raw_members, list) or not raw_members:
        raise RuntimeError("cargo metadata omitted or returned empty 'workspace_members'")
    packages_by_id = {pkg["id"]: pkg for pkg in metadata.get("packages", ())}
    missing = [member_id for member_id in raw_members if member_id not in packages_by_id]
    if missing:
        raise RuntimeError(f"cargo metadata workspace_members unresolved in packages: {', '.join(missing)}")
    return [packages_by_id[member_id] for member_id in raw_members]


def _cargo_metadata_at_revision(root: Path, revision: str, directory: str) -> tuple[dict, str | None, Path]:
    """Materialize `revision` in a clean temp directory and resolve Cargo workspace membership authoritatively."""
    archive = subprocess.run(
        ["git", "archive", "--format=tar", revision],
        cwd=root,
        check=True,
        capture_output=True,
    )
    with tempfile.TemporaryDirectory(prefix="registry-rev-") as scratch:
        snapshot = Path(scratch).resolve()
        with tarfile.open(fileobj=io.BytesIO(archive.stdout), mode="r:") as bundle:
            bundle.extractall(path=snapshot, filter="data")
        manifest = (snapshot / directory / "Cargo.toml").resolve()
        if not manifest.is_relative_to(snapshot):
            raise RuntimeError(f"resolved manifest path {manifest} escapes snapshot directory")
        if not manifest.is_file():
            raise FileNotFoundError(f"manifest {directory}/Cargo.toml missing at git revision {revision}")
        workspace_version = _workspace_package_version(manifest)
        env = dict(os.environ, RUSTC_WRAPPER="", CARGO_BUILD_RUSTC_WRAPPER="")
        said = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked", "--manifest-path", str(manifest)],
            cwd=manifest.parent,
            env=env,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        metadata = json.loads(said)
        workspace_root = Path(metadata["workspace_root"]).resolve()
        if not workspace_root.is_relative_to(snapshot):
            raise RuntimeError(f"cargo workspace_root {workspace_root} escapes snapshot directory")
        return metadata, workspace_version, snapshot


def owned_publishable_crates(root: Path, product: str, revision: str, version: str) -> tuple[PublishedCrate, ...]:
    """Discover every owned crates.io-publishable crate of `product` at `revision` using Cargo's authoritative metadata."""
    directory = manifest_directory(product)
    metadata, workspace_version, snapshot = _cargo_metadata_at_revision(root, revision, directory)
    member_packages = _resolve_workspace_members(metadata)

    found: list[PublishedCrate] = []
    for package in member_packages:
        if package["source"] is not None:
            continue
        if not publishable_to_registry(package.get("publish"), "crates-io"):
            continue
        pkg_manifest = Path(package["manifest_path"]).resolve()
        if not pkg_manifest.is_relative_to(snapshot):
            raise RuntimeError(f"workspace member manifest {pkg_manifest} escapes snapshot directory")
        crate_version = (
            version
            if (workspace_version is not None and package["version"] == workspace_version)
            else package["version"]
        )
        found.append(PublishedCrate(package["name"], crate_version))

    return tuple(sorted(found, key=lambda crate: (crate.name, crate.version)))


class CratesIoAdapter(Registry):
    """Query crates.io for workspace collisions, published versions, dependency availability, and crate identities."""

    def __init__(self, root: Path, client: CratesIoClient | None = None) -> None:
        self.root = root
        self._client = CratesIoClient() if client is None else client

    def published_crates(self, product: str, revision: str, version: str) -> tuple[PublishedCrate, ...]:
        crates = owned_publishable_crates(self.root, product, revision, version)
        return tuple(crate for crate in crates if self._client.version_exists(crate.name, crate.version))

    def version_published(self, package: str, version: str) -> bool:
        return self._client.version_exists(package, version)

    def version_available(self, package: str, version: str) -> bool:
        return self._client.version_available(package, version)

    def package_registered(self, package: str) -> bool:
        return self._client.crate_exists(package)
