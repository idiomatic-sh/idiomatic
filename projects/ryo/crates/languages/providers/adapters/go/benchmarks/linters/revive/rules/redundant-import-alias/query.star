load("go/revive/revive-directives.star", "suppress")

def arm0(branch):
    alias = field("name", "package-identifier")
    p = field("path", ["interpreted-string-literal", "raw-string-literal"])
    base = select.ast("import-spec").has(alias, p)
    if branch == 0:
        return base.has(p.string_decoded.is_(alias.static_name))
    else:
        return base.has(p.string_decoded.ends_with(concat("/", alias.static_name)))

QUERY = query(
    [arm0(branch) for branch in range(2)],
    suppress = suppress(["redundant-import-alias"]),
)
