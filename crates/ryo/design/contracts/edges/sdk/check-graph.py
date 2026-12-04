"""Require the actual SDK construction and delegation edges in the generated graph."""
import re
import sys
from pathlib import Path

graph = Path(sys.argv[1]).read_text()
nodes = {path: node for node, path in re.findall(r'^\s*(n\d+) \[label=.*?tooltip="([^"]+)"', graph, re.M)}
edges = set(re.findall(r'^\s*(n\d+) -> (n\d+) \[label="(\w+)', graph, re.M))
linter = "ryo::linter::Linter::"
report = "ryo::linter::report::"
factory = "ryo_lint::outbound::session_report::factory::"
required = [(linter + "new", linter + "instrumented", "calls"),
            (linter + "instrumented", "ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl::new", "builds")]
for name in ("off", "check_session_line", "node_counters_event", "check_session_line_with", "node_counters_event_with"):
    required.append((report + name, factory + name.removesuffix("_with"), "builds"))
for kind in ("Syntax", "Check"):
    required.append(("ryo::Sdk" + kind, f"ryo_ryoql::{kind.lower()}::service::{kind}Env", "implements"))
for source, target, relation in required:
    if (nodes[source], nodes[target], relation) not in edges:
        sys.exit(f"missing {relation} from {source} to {target}")
