load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("expansion").has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))")), child(["slash", "double-slash"])),
    suppress = suppress(["SC3060"]),
)
