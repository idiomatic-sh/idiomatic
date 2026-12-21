import json
import subprocess
import sys
from pathlib import Path

from ...domain.types import Scope
from ...interface import PackagesOutboundPort
from ...types import PackagesResult


def resolve(name: str, packages: dict[str, dict]) -> str:
    """Prefer exact package names, then unambiguous short names such as css or cli."""
    if name in packages:
        return name
    matches = [
        package
        for package, info in packages.items()
        if package.endswith(f"-{name}") or Path(info["manifest_path"]).parent.name == name
    ]
    if len(matches) != 1:
        reason = "ambiguous" if matches else "unknown"
        raise SystemExit(f"CI_PACKAGES: {reason} workspace package {name!r}")
    return matches[0]


def select_packages(request: Scope) -> PackagesResult:
    """An empty subset means a valid subset with no requested targets."""
    scope = request.names.strip()
    target = request.target
    if not scope:
        return PackagesResult(all_packages=True)

    try:
        data = subprocess.check_output(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"])
    except subprocess.CalledProcessError as error:
        # Cargo already wrote the diagnostic to stderr.
        raise SystemExit(error.returncode) from error
    metadata = json.loads(data)
    members = set(metadata["workspace_members"])
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in members}
    selected = list(dict.fromkeys(resolve(name.strip(), packages) for name in scope.split(",")))
    if target:
        selected = [
            name for name in selected if any(matches_target(item, target) for item in packages[name]["targets"])
        ]
        if not selected:
            print(f"No {target} targets for CI_PACKAGES={scope}, skipping", file=sys.stderr)
    return PackagesResult(packages=tuple(selected))


def package_args(selection: PackagesResult) -> list[str]:
    """Render the package selection for Cargo and its subcommands."""
    if selection.all_packages:
        return ["--workspace"]
    if not selection.packages:
        raise ValueError("Cannot run without selected packages")
    return [arg for name in selection.packages for arg in ("-p", name)]


def matches_target(item: dict, target: str) -> bool:
    if target == "bdd":
        return "test" in item["kind"] and item["name"] == "bdd"
    return "bench" in item["kind"]


class CargoAdapter(PackagesOutboundPort):
    def select(self, scope: Scope) -> PackagesResult:
        return select_packages(scope)
