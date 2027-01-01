def arm0():
    c = child("comma")
    close = child("inline-table-close")
    return select.ast("inline-table").has(c, close.last()).has(between(c, close).matches(r"^(?:[ \t\r\n]|#[^\n]*)*$")).emit(c)

QUERY = query(arm0())
