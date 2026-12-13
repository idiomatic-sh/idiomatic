# /// script
# requires-python = ">=3.11"
# dependencies = ["tree-sitter==0.27.0", "tree-sitter-rust==0.24.2"]
# ///
"""Check types in compiled Rust contracts against their producing libraries."""

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

import tomllib

import consumer
import surface


def documents(root, all_features):
    """Get fresh or Cargo-validated artifacts from a single feature graph."""
    nightly = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["metadata"][
        "api"
    ]["nightly"]
    cargo = ["cargo", "+" + nightly]
    metadata = json.loads(
        subprocess.check_output(
            [*cargo, "metadata", "--locked", "--no-deps", "--format-version=1"],
            cwd=root,
        )
    )
    members = consumer.libraries(root, metadata["packages"])
    mode = "all" if all_features else "default"
    # Parallel checks must never read another feature set's same-named JSON.
    target = Path(metadata["target_directory"]) / "boundary-signatures" / mode
    command = [
        *cargo,
        "doc",
        "--locked",
        "--lib",
        "--no-deps",
        "--document-private-items",
        "--target-dir",
        str(target),
        "-Zunstable-options",
        "--output-format=json",
        "--message-format=json-render-diagnostics",
    ]
    if all_features:
        command.append("--all-features")
    for package in members:
        command.extend(["--package", package])
    env = os.environ.copy()
    if "CARGO_ENCODED_RUSTDOCFLAGS" in env:
        key = "CARGO_ENCODED_RUSTDOCFLAGS"
        sep = "\x1f"
    else:
        key = "RUSTDOCFLAGS"
        sep = " "
    env[key] = sep.join(
        filter(None, [env.get(key), "-Zunstable-options", "--document-hidden-items"])
    )
    output = subprocess.check_output(command, cwd=root, env=env, text=True)
    results = {}
    for line in output.splitlines():
        row = json.loads(line)
        if row["reason"] != "compiler-artifact" or row["package_id"] not in members:
            continue
        for artifact in map(Path, row["filenames"]):
            if artifact.suffix == ".json" and "lib" in row["target"]["kind"]:
                name = row["target"]["name"]
                if name in results or artifact.stem != name:
                    raise ValueError(f"Ambiguous rustdoc artifact for {name}")
                results[name] = (members[row["package_id"]], artifact)
    if {member for member, _ in results.values()} != set(members.values()):
        raise ValueError(
            "Cargo did not produce documentation for every classified library"
        )
    return results


def children(kind):
    """Rustdoc distinguishes braced, tuple and unit record shapes."""
    if isinstance(kind, str):
        return ()
    if "tuple" in kind:
        return kind["tuple"]
    return (kind["plain"] if "plain" in kind else kind["struct"])["fields"]


def references(value):
    """Only path records have both a path and an ID. Follow all nested arguments."""
    if isinstance(value, dict):
        if "id" in value and "path" in value:
            yield str(value["id"])
        for child in value.values():
            yield from references(child)
    elif isinstance(value, list):
        for child in value:
            yield from references(child)


def admitted(role, path, kind):
    """Classify the declaration as the source inventory does."""
    restricted = kind in {"type_alias", "union"}
    if kind in {"struct", "enum", "union", "type_alias"}:
        kind = "type"
    kind = {"module": "mod", "function": "fn"}.get(kind, kind)
    return surface.admits(role, path, kind, restricted)


class Contract:
    """One library at a time. Retain only paths when comparing libraries."""

    def __init__(self, name, role, document):
        if document["format_version"] != 61 or not document["includes_private"]:
            raise ValueError(
                f"{name}: expected pinned rustdoc format 61 with private items, "
                f"got {document['format_version']} with includes_private={document['includes_private']}. "
                "Check workspace.metadata.api.nightly and the rustdoc schema."
            )
        self.name = name
        self.role = role
        self.index = document["index"]
        self.paths = document["paths"]
        self.root = str(document["root"])
        if self.index[self.root]["name"] != name:
            raise ValueError(f"Unexpected rustdoc crate for {name}")
        self.admitted = set()
        self.edges = set()
        self.visited = set()
        self.pending_impls = {}
        self.factory_errors = set()
        self.has_constructor = False

    def path(self, item):
        return tuple(self.paths[str(item)]["path"])

    def record(self, owner, signature, *, receiver=None):
        for ref in references(signature):
            target = self.path(ref)
            if target != owner and target != receiver:
                self.edges.add((owner, target))

    def fields(self, owner, ids, variant=False):
        for number, ident in enumerate(ids):
            field = self.index[str(ident)]
            if variant or field["visibility"] == "public":
                self.record(owner + (field["name"] or str(number),), field["inner"])

    def associated(self, owner, ids, *, public_only):
        for ident in ids:
            member = self.index[str(ident)]
            if not public_only or member["visibility"] == "public":
                self.record(owner + (member["name"],), member["inner"], receiver=owner)

    def implementations(self, ident, owner, ids, *, from_trait):
        for impl_id in ids:
            item = self.index[str(impl_id)]
            impl = item["inner"]["impl"]
            if (
                item["crate_id"]
                or impl["is_synthetic"]
                or impl["blanket_impl"] is not None
            ):
                continue
            subject = impl["for"]
            while "borrowed_ref" in subject:
                subject = subject["borrowed_ref"]["type"]
            path = subject.get("resolved_path")
            if from_trait:
                # A local nominal type is either private or checked on its own.
                if path and self.paths[str(path["id"])]["crate_id"] == 0:
                    continue
            elif not path or str(path["id"]) != ident:
                continue
            trait = impl["trait"]
            if trait is None:
                if not any(
                    self.index[str(key)]["visibility"] == "public"
                    for key in impl["items"]
                ):
                    continue
            else:
                key = str(trait["id"])
                if (
                    key in self.index
                    and self.index[key]["crate_id"] == 0
                    and not any(
                        (key, allowed) in self.visited for allowed in (True, False)
                    )
                ):
                    # Even a pub trait is private behind a private module.
                    continue
            self.record(owner, [impl["generics"], subject, trait])
            self.associated(owner, impl["items"], public_only=trait is None)

    def factory_result(self, result):
        """Check opaque results and resolve the provider registration contract."""
        if not result:
            return False
        path = result.get("resolved_path")
        if path and self.path(path["id"]) in {
            ("core", "result", "Result"),
            ("std", "result", "Result"),
        }:
            args = path["args"]["angle_bracketed"]["args"]
            result = args[0]["type"]
            associated = result.get("qualified_path")
            if self.role == "language" and associated and associated.get("trait"):
                trait = self.path(associated["trait"]["id"])
                error = args[1]["type"].get("resolved_path")
                if error:
                    failure = self.path(error["id"])
                    return (
                        associated["name"] == "Registered"
                        and "generic" in associated["self_type"]
                        and trait[0] == failure[0] == "ryo_language"
                        and trait[-1] == "LanguageRegistration"
                        and failure[-1] == "FixedNamesError"
                    )
        return "impl_trait" in result

    def visit(self, ident, parent=(), permitted=True):
        ident = str(ident)
        if (ident, permitted) in self.visited:
            return
        self.visited.add((ident, permitted))
        item = self.index[ident]
        kind, data = next(iter(item["inner"].items()))
        if parent == (self.name, "factory"):
            if kind == "function" and item["name"] == "new":
                self.has_constructor = True
                if not self.factory_result(data["sig"]["output"]):
                    self.factory_errors.add("factory::new must return a contract")
            else:
                self.factory_errors.add(
                    f"unexpected factory export {item['name'] or kind}"
                )
        if kind == "use":
            if data["id"] is None:
                raise ValueError(
                    f"Unresolved public use {data['source']} in {'::'.join(parent)}"
                )
            target = str(data["id"])
            source = self.path(target)
            name = "*" if data["is_glob"] else data["name"]
            if source[1:2] == ("factory",) or (
                parent == (self.name,) and name == "factory"
            ):
                self.factory_errors.add(
                    f"forbidden factory alias {'::'.join(parent + (name,))}"
                )
            if self.paths[target]["crate_id"] == 0:
                alias = parent[1:] + (name,)
                self.visit(
                    target,
                    parent,
                    permitted and surface.admits_export(self.role, alias, source[1:]),
                )
            else:
                self.edges.add((parent + (name,), source))
            return
        if kind == "module":
            owner = self.path(ident)
            permitted = permitted and (
                ident == self.root or admitted(self.role, owner[1:], kind)
            )
            for key in data["items"]:
                if self.index[str(key)]["visibility"] == "public":
                    self.visit(key, owner, permitted)
            return
        if kind in {"macro", "proc_macro", "extern_crate"}:
            return
        owner = self.path(ident)
        if permitted and admitted(self.role, owner[1:], kind):
            self.admitted.add(owner)
        self.record(owner, data)
        if kind == "struct":
            self.fields(owner, children(data["kind"]))
        elif kind == "union":
            self.fields(owner, data["fields"])
        elif kind == "enum":
            for key in data["variants"]:
                variant = self.index[str(key)]["inner"]["variant"]
                self.fields(self.path(key), children(variant["kind"]), variant=True)
        elif kind == "trait":
            self.associated(owner, data["items"], public_only=False)
        if kind in {"struct", "enum", "union"}:
            self.pending_impls[ident] = (owner, data["impls"], False)
        elif kind == "trait":
            self.pending_impls[ident] = (owner, data["implementations"], True)

    def read(self):
        self.visit(self.root)
        if not self.has_constructor:
            self.factory_errors.add("missing public factory::new")
        # Discover every reachable trait before checking impls, in any item order.
        for ident, (owner, ids, from_trait) in self.pending_impls.items():
            self.implementations(ident, owner, ids, from_trait=from_trait)
        return self.admitted, self.edges


def violations(documents):
    """Resolve IDs in their own rustdoc document before joining producer paths."""
    allowed = set()
    edges = set()
    factories = []
    for name, ((crate, role), file) in sorted(documents.items()):
        contract = Contract(name, role, json.loads(file.read_bytes()))
        public, signatures = contract.read()
        factories.extend(
            (crate, message) for message in sorted(contract.factory_errors)
        )
        print(
            f"{crate}\t{len(public)} admitted items\t{len(signatures)} signature references",
            file=sys.stderr,
        )
        allowed.update(public)
        edges.update(signatures)
    return factories, sorted(
        (source, target)
        for source, target in edges
        if target[0] in documents and target not in allowed
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--all-features", action="store_true")
    args = parser.parse_args()
    docs = documents(args.root.resolve(), args.all_features)
    factories, findings = violations(docs)
    for crate, message in factories:
        print(f"{crate}\t{message}")
    for owner, target in findings:
        print("::".join(owner), "->", "::".join(target))
    print(
        f"Checked {len(docs)} libraries, found {len(factories)} factory violations and {len(findings)} signature references outside their contracts.",
        file=sys.stderr,
    )
    return int(bool(factories or findings))


if __name__ == "__main__":
    sys.exit(main())
