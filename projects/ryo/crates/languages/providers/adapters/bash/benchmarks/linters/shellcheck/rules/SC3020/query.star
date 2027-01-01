load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    r = select.ast("file-redirect")
    return r.has(ancestor("program").has(child("comment", matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))"))).has(r.static_name.is_(["&>", "&>>"]))

QUERY = query(
    arm0(),
    suppress = suppress(["SC3020"]),
)
