load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    q = select.ast("quoted-ident")
    return q.has(q.string_decoded.matches(r"^[A-Z_][A-Z0-9_]*$"), q.string_decoded.is_(not_(["SELECT", "FROM", "WHERE", "GROUP", "ORDER", "BY", "HAVING", "LIMIT", "OFFSET", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "CROSS", "ON", "USING", "AS", "AND", "OR", "NOT", "IN", "IS", "NULL", "TRUE", "FALSE", "CASE", "WHEN", "THEN", "ELSE", "END", "UNION", "ALL", "DISTINCT", "WITH", "TABLE", "VIEW", "CREATE", "DROP", "ALTER", "INSERT", "INTO", "UPDATE", "SET", "DELETE", "VALUES", "USER", "DEFAULT", "PRIMARY", "KEY"])))

QUERY = query(
    arm0(),
    suppress = suppress(["RF06"]),
)
