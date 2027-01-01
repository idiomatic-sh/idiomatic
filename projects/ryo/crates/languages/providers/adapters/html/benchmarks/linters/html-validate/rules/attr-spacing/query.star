load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("start-tag", matches = r"^<[^\s>]+(?:\s+[a-zA-Z0-9_:-]+(?:=(?:\x22[^\x22]*\x22|'[^']*'|[^\s\x22'=<>]+))?)*\s+[a-zA-Z0-9_:-]+=(?:\x22[^\x22]*\x22|'[^']*')[a-zA-Z_:@]"),
    suppress = suppress(["attr-spacing"]),
)
