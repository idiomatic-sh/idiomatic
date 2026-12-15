"""Resolve Ryo crate placements from the product manifest and its pinned groups."""

from pathlib import Path

import tomllib


def directory_patterns(selectors, variables):
    """Splice spec-local selector variables into path lists before placement."""
    if not isinstance(selectors, list):
        raise TypeError(f"expected a list of directory selectors, got {selectors!r}")
    for selector in selectors:
        if isinstance(selector, str):
            yield selector
            continue
        if not isinstance(selector, dict) or set(selector) != {"variable"}:
            raise TypeError(f"expected a directory selector, got {selector!r}")
        name = selector["variable"]
        if not isinstance(name, str) or name not in variables:
            raise ValueError(f"undefined selector variable {name!r}")
        value = variables[name]
        for pattern in value if isinstance(value, list) else [value]:
            if not isinstance(pattern, str):
                raise TypeError(
                    f"expected a directory selector in {name!r}, got {pattern!r}"
                )
            yield pattern


def child_specs(reference, read):
    """Follow the reference's own version before consulting the product lock."""
    name, _, version = reference.removeprefix("idiomatic.ryo/").partition("@")
    if not version:
        lock = tomllib.loads(read(Path("tastemaker.lock")))
        pins = lock.get("packages", {}).get("idiomatic.ryo", {}).get("specs", {})
        version = pins.get(name)
    if not version:
        raise ValueError(f"unpinned crate spec {name}")
    if not isinstance(version, str):
        raise TypeError(f"ambiguous crate spec version for {name}")
    path = Path("tastemaker/specs") / name / version / "spec.toml"
    return placement_specs(read(path))


def placement_specs(source, *, manifest=False):
    """Read the selectors and their definitions together at the requested revision."""
    definition = tomllib.loads(source)
    variables = definition.get("variables", {})
    if not isinstance(variables, dict):
        raise TypeError("expected a variables table")
    entries = definition["specs"] if manifest else definition.get("specs", [])
    if not isinstance(entries, list):
        raise TypeError("expected a list of specs")
    for entry in entries:
        if not isinstance(entry, dict):
            raise TypeError("expected a spec table")
        reference = entry.get("spec")
        if not isinstance(reference, str) or not reference.strip():
            raise TypeError("expected a nonempty spec reference")
        # Only Ryo crate groups and collection contracts participate in discovery.
        if not reference.startswith("idiomatic.ryo/"):
            continue
        for key in ("include", "exclude"):
            if key in entry:
                entry[key] = list(directory_patterns(entry[key], variables))
    return entries


def crate_roles(specs, read):
    """Yield each crate selector with its includes and exclusions rooted at the product."""

    def walk(entries, parent, inherited, ancestors):
        for entry in entries:
            reference = entry["spec"]
            name = reference.partition("@")[0]
            if (
                not name.startswith("idiomatic.ryo/")
                or name == "idiomatic.ryo/collection-contracts"
            ):
                continue
            if reference in ancestors:
                raise ValueError(f"cyclic crate group {reference}")
            exclusions = inherited.copy()
            for pattern in entry.get("exclude", ()):
                if not isinstance(pattern, str):
                    raise TypeError(f"expected a path exclusion on {reference}")
                exclusions.append((parent / pattern).as_posix())
            for pattern in entry["include"]:
                path = parent / pattern
                if name.endswith("-crate"):
                    yield dict(entry, include=[path.as_posix()], exclude=exclusions)
                else:
                    yield from walk(
                        child_specs(reference, read),
                        path,
                        exclusions,
                        ancestors | {reference},
                    )

    yield from walk(specs, Path(), [], set())
