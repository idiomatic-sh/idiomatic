load("go/revive/revive-directives.star", "suppress")

def arm0():
    id = select.ast("package-identifier")
    return id.has(parent("import-spec")).has(id.static_name.matches(not_(r"^[a-z][a-z0-9]{0,}$")))

QUERY = query(
    arm0(),
    suppress = suppress(["import-alias-naming"]),
)
