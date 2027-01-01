load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = parent("element")
    return select.ast("start-tag", matches = r"^<[^\s>]+(?:\s+[a-z0-9_:-]+(?:=(?:\x22[^\x22]*\x22|'[^']*'|[^\s\x22'=<>]+))?)*\s+[a-zA-Z0-9_:-]*[A-Z]").has(e).has(e.qualified_name.starts_with("html:"))

QUERY = query(
    arm0(),
    suppress = suppress(["attr-case"]),
)
