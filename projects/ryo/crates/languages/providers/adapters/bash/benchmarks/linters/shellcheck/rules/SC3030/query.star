load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("array").has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))"))),
    suppress = suppress(["SC3030"]),
)
