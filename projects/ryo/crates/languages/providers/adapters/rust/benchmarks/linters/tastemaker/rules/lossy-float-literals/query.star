def arm0():
    f = select.ast("float-number", matches = r"^(?:0*_)*(?:[1-9](?:_?[0-9]){15,}(?:\.[0-9_]*)?(?:[eE]\+?[0-9_]+)?|[1-9](?:_?[0-9])*(?:\.[0-9_]*)?[eE]\+?0*(?:1[5-9]|[2-9][0-9]|[0-9]{3,}))$")
    return f.has(f.text.matches(not_(r"f(?:32|64)$")))

QUERY = query(arm0())
