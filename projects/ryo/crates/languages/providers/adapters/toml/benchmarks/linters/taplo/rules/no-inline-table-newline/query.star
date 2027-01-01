def arm0():
    nl = child("newline")
    return select.ast("inline-table").has(nl).emit(nl)

QUERY = query(arm0())
