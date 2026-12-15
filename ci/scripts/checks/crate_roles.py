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
    definition = tomllib.loads(read(path))
    variables = definition.get("variables", {})
    entries = definition.get("specs", [])
    for entry in entries:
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
