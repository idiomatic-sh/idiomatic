"""Supply resolved Rust references, exported declarations and type signatures missing from build 139's Rust relations."""
from collections import defaultdict
from checklist_inputs import test_features
from checklist_bindings import has_library, test_bindings
from source_checkout import REPO
from pathlib import Path
from urllib.parse import unquote, urlparse
import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib


def nested_ids(value):
    if isinstance(value, dict):
        if "id" in value and isinstance(value["id"], int):
            yield value["id"]
        for child in value.values():
            yield from nested_ids(child)
    elif isinstance(value, list):
        for child in value:
            yield from nested_ids(child)


def read_index(path, root):
    """Index definition and reference ranges by rust-analyzer result identity."""
    docs, ranges, definitions, references = {}, {}, {}, defaultdict(list)
    for line in path.open():
        row = json.loads(line)
        kind = row["label"]
        if kind == "document":
            file = Path(unquote(urlparse(row["uri"]).path))
            if file.is_relative_to(root):
                docs[row["id"]] = file.relative_to(root)
        elif kind == "range":
            ranges[row["id"]] = row["start"], row["end"]
        elif kind == "item" and row.get("document") in docs:
            target = docs[row["document"]]
            if row.get("property") == "definitions":
                definitions[row["outV"]] = (target, *ranges[row["inVs"][0]])
            elif row.get("property") == "references":
                references[row["outV"]].extend((target, ranges[i][0]) for i in row["inVs"])
    if not definitions:
        raise ValueError("rust-analyzer returned no workspace definitions")
    return definitions, references


def declarations(doc, directory):
    index = {int(i): x for i, x in doc["index"].items()}
    exports, owners, signatures = {}, defaultdict(set), defaultdict(set)

    def visit(i, parent=None):
        x = index.get(i)
        if not x or x["crate_id"] or not x["span"]:
            return
        kind, body = next(iter(x["inner"].items()))
        if parent is not None and parent != doc["root"]:
            owners[i].add(parent)
        if i in exports:
            return
        exports[i] = x
        signed = {k: v for k, v in body.items() if k not in {"impls", "implementations", "items"}} if isinstance(body, dict) else body
        signatures[i].update(nested_ids(signed))
        if kind == "use":
            visit(body.get("id"))
        if kind in {"module", "trait"}:
            for child in body["items"]:
                visit(child, i)
        if kind == "enum":
            for child in body["variants"]:
                visit(child, i)
        if kind in {"struct", "enum", "union", "type_alias"}:
            for impl_id in body.get("impls", []):
                impl = index[impl_id]["inner"]["impl"]
                if not impl["trait"]:
                    for child in impl["items"]:
                        if index[child]["visibility"] == "public":
                            visit(child, i)
        if kind in {"struct", "variant", "union"}:
            shape = body.get("kind", {})
            fields = body.get("fields", [])
            if isinstance(shape, dict):
                fields = shape.get("tuple", shape.get("plain", shape.get("struct", {})))
                if isinstance(fields, dict):
                    fields = fields.get("fields", [])
            for field in filter(lambda f: f in index, fields):
                signatures[i].update(nested_ids(index[field]["inner"]))
                if index[field]["visibility"] == "public" or kind == "variant":
                    visit(field, i)
    visit(doc["root"])
    by_id = {}
    for i, x in exports.items():
        span = x["span"]
        if not x["name"] or i == doc["root"]:
            continue
        file = Path(span["filename"])
        if not file.is_relative_to(directory):
            file = directory / file
        line, col = span["begin"]
        by_id[i] = f"{file}:{line}:{col}:{x['name']}"
    edges = {(by_id[i], by_id[t]) for i in by_id for t in signatures[i] | owners[i] if t in by_id and t != i}
    return index, by_id, edges


def declaration_id(item):
    span = item["span"]
    kind, body = next(iter(item["inner"].items()))
    name = body["name"] if kind == "use" else item["name"]
    return str(span["filename"]), tuple(span["begin"]), kind, name


def collect(work, index_root, index_path, doc_dir, manifests, add, production=None):
    indexes = index_path if isinstance(index_path, list) else [index_path]
    candidates = defaultdict(list)
    renamed = defaultdict(list)
    lines = {}
    dirs = {p.parent.relative_to(work): d["package"]["name"] for p, d in manifests}
    def owner(file):
        return next((p for p in file.parents if p in dirs), None)

    for cargo, data in manifests:
        directory = cargo.parent.relative_to(work)
        if not has_library(cargo, data) or directory.name in {"benchmark-consumer", "idiomatic-sh-ryo-probe"}:
            continue
        lib = data.get("lib", {}).get("name", data["package"]["name"].replace("-", "_"))
        doc = json.loads((doc_dir / (lib + ".json")).read_text())
        gated = {int(i) for i, item in doc["index"].items() if production and lib in production and
                 item["crate_id"] == 0 and item["span"] and declaration_id(item) not in production[lib]}
        for item in doc["index"].values():
            span = item["span"]
            if item["crate_id"] or not span:
                continue
            name = Path(span["filename"])
            for base in (Path("."), directory, *directory.parents):
                if not name.is_absolute() and (work / base / name).is_file():
                    span["filename"] = (base / name).as_posix()
                    break
        index, items, edges = declarations(doc, directory)
        paths = {int(i): "::".join(x["path"]) for i, x in doc["paths"].items()}
        for source, target in sorted(edges):
            add(directory, {"signature": source, "type": target})
        for i, key in items.items():
            x = index[i]
            file = Path(key.rsplit(":", 3)[0])
            start, end = x["span"]["begin"], x["span"]["end"]
            add(directory, {"surface": key}, f"{file}:{start[0]}")
            kind, body = next(iter(x["inner"].items()))
            module_path = doc["paths"].get(str(i), {}).get("path", [])
            fixture = ("fixtures" in module_path or "fixtures" in file.parts or file.name == "fixtures.rs"
                       or (kind == "module" and x["name"] == "fixtures"))
            legacy_suite = lib == "ryo_language" and (file.name == "contract.rs" or module_path[1:2] == ["contract"])
            test_code = fixture or i in gated or legacy_suite
            if test_code:
                add(directory, {"fixture-function": key}, f"{file}:{start[0]}")
            candidates[file, x["name"]].append((start, end, key, test_code))
        for x in index.values():
            use = x["inner"].get("use")
            if not use or x["visibility"] != "public" or not x["span"]:
                continue
            target = use.get("id")
            if x["id"] in gated:
                span = x["span"]
                source = f"{span['filename']}:{span['begin'][0]}"
                add(directory, {"fixture-function": use["name"]}, source)
            if target in items and use["name"] != index[target]["name"] and not use["is_glob"]:
                span = x["span"]
                line, col = span["begin"]
                location = f"{span['filename']}:{line}"
                alias = f"{location}:{col}:{use['name']}"
                add(directory, {"surface": alias}, location)
                add(directory, {"signature": alias, "type": items[target]})
                renamed[items[target], use["name"]].append(alias)

    for path in indexes:
        defs, refs = read_index(path, index_root)
        for symbol, (file, start, end) in defs.items():
            if start["line"] != end["line"] or owner(file) is None:
                continue
            if file not in lines:
                lines[file] = (work / file).read_text().splitlines()
            line = start["line"]
            if line >= len(lines[file]):
                continue
            encoded = lines[file][line].encode("utf-16-le")
            prefix = encoded[:2*start["character"]].decode("utf-16-le")
            word = encoded[2*start["character"]:2*end["character"]].decode("utf-16-le")
            pos = [line + 1, len(prefix.encode()) + 1]
            matches = [row for row in candidates[file, word] if row[0] <= pos <= row[1]]
            if not matches:
                continue
            _, _, key, test_code = max(matches, key=lambda row: row[0])
            provider = owner(file)
            for client, location in refs[symbol]:
                receiver = owner(client)
                if not receiver or (receiver == provider and not client.as_posix().endswith("/fixtures/contract.rs")):
                    continue
                add(provider, {"consumer": key})
                if client not in lines:
                    lines[client] = (work / client).read_text().splitlines()
                line_text = lines[client][location["line"]]
                token = line_text.encode("utf-16-le")[2*location["character"]:].decode("utf-16-le")
                use = re.match(r"(?:r#)?(\w+)", token)
                if use:
                    for alias in renamed[key, use[1]]:
                        add(provider, {"consumer": alias})
                if receiver == provider:
                    continue
                source = f"{client}:{location['line']+1}"
                if "tests" in client.parts or client.name.endswith("_test.rs"):
                    if ("fixtures" in file.parts or file.name == "fixtures.rs") and file.name != "contract.rs":
                        add(receiver, {"double-owner": str(provider), "test-owner": str(receiver), "double": key}, source)
                if test_code:
                    add(receiver, {"contract-run": key}, source)


def symbol_facts(work, manifests, add):
    """Index a separate all-fixtures analysis copy so manifest findings still describe the original workspace."""
    with tempfile.TemporaryDirectory(prefix="fix4-tools-index-") as tmp, \
         tempfile.TemporaryDirectory(prefix="fix4-tools-doc-target-") as target:
        tmp = Path(tmp)
        copy = tmp / "workspace"
        shutil.copytree(work, copy, ignore=shutil.ignore_patterns(".git", "target", ".tastemaker"))
        shutil.copyfile(REPO / "rust-toolchain.toml", copy / "rust-toolchain.toml")
        for cargo, data in manifests:
            features = data.get("features", {})
            defaults = features.get("default", [])
            extra = sorted(set(features) - {"default", *defaults})
            if not extra:
                continue
            path = copy / cargo.relative_to(work)
            manifest = path.read_text()
            section = re.search(r"(?ms)^\[features\][^\n]*\n(.*?)(?=^\[|\Z)", manifest)
            if not section:
                raise ValueError(f"{cargo}: cannot locate the Cargo feature table")
            contents = section[1]
            if "default" in features:
                contents = re.sub(r"(?m)^(default\s*=\s*\[)", lambda m: m[1] + ", ".join(map(json.dumps, extra)) + ", ",
                                  contents, count=1)
            else:
                contents = "default = " + json.dumps(extra) + "\n" + contents
            manifest = manifest[:section.start(1)] + contents + manifest[section.end(1):]
            if tomllib.loads(manifest)["features"]["default"] != [*extra, *defaults]:
                raise ValueError(f"{cargo}: could not select all features for the Rust index")
            path.write_text(manifest)
        env = {**os.environ, "CARGO_NET_OFFLINE": "true", "CARGO_TARGET_DIR": target, "RUSTC_BOOTSTRAP": "1"}
        roots = set()
        production = {}
        assets = Path(__file__).resolve().parents[1] / "tm-assets"
        designated = test_features(assets, [data for _, data in manifests])
        for cargo, data in manifests:
            member = copy / cargo.parent.relative_to(work)
            workspace = next((p for p in (member, *member.parents) if p.is_relative_to(copy) and
                              (p / "Cargo.toml").exists() and "workspace" in
                              tomllib.loads((p / "Cargo.toml").read_text())), member)
            roots.add(workspace)
            pkg = data["package"]["name"]
            if has_library(cargo, data) and pkg not in {"benchmark-consumer", "idiomatic-sh-ryo-probe"}:
                command = ["cargo", "rustdoc", "--quiet", "-p", pkg, "--lib", "--offline", "--target-dir", target]
                options = ["--", "-Z", "unstable-options", "--output-format", "json"]
                feature_names = data.get("features", {}).keys()
                kept = [f for f in feature_names if f != "default" and f"{pkg}/{f}" not in designated]
                if any(f"{pkg}/{f}" in designated for f in feature_names):
                    subprocess.run(command + ["--no-default-features"] + (["--features", ",".join(kept)] if kept else [])
                                   + options, cwd=member, env=env, check=True)
                    lib = data.get("lib", {}).get("name", pkg.replace("-", "_"))
                    doc = json.loads((Path(target) / "doc" / (lib + ".json")).read_text())
                    production[lib] = {declaration_id(x) for x in doc["index"].values() if x["span"] and not x["crate_id"]}
                subprocess.run(command + ["--all-features"] + options, cwd=member, env=env, check=True)
        test_bindings(work, copy, manifests, env, target, add)
        indexes = []
        for n, workspace in enumerate(sorted(roots)):
            index = tmp / f"refs-{n}.lsif"
            with index.open("w") as out, (tmp / "analyzer.log").open("w+") as log:
                status = subprocess.run(["rust-analyzer", "lsif", "--exclude-vendored-libraries", "."],
                                        cwd=workspace, stdout=out, stderr=log, env=env)
                if status.returncode:
                    log.seek(0)
                    raise RuntimeError(log.read())
            indexes.append(index)
        collect(work, copy, indexes, Path(target) / "doc", manifests, add, production)
