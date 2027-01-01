load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("compound-statement").has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))")), child("double-l-paren")),
    suppress = suppress(["SC3006"]),
)
