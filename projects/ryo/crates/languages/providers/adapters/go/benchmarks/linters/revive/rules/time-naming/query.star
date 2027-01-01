load("go/revive/revive-directives.star", "suppress")

TIME_UNITS = [
    "time.Nanosecond",
    "time.Microsecond",
    "time.Millisecond",
    "time.Second",
    "time.Minute",
    "time.Hour",
    "time.Duration",
]
TIME_UNIT_FIELDS = [
    "Nanosecond",
    "Microsecond",
    "Millisecond",
    "Second",
    "Minute",
    "Hour",
    "Duration",
]

def arm0():
    id = field("name", "identifier")
    return select.ast(["var-spec", "const-spec"]).has(id.has(id.static_name.matches(r"(?:Secs|Seconds|Sec|Msecs|Msec|Millis|Ms|Minutes|Mins|Min|Hours)$")), field("type", "qualified-type", qualified_name = "time.Duration").has(field("name", "type-identifier", text = "Duration")))

def arm1():
    id = field("name", "identifier")
    return select.ast(["var-spec", "const-spec"]).has(id.has(id.static_name.matches(r"(?:Secs|Seconds|Sec|Msecs|Msec|Millis|Ms|Minutes|Mins|Min|Hours)$")), field("value", "expression-list").has(contains("selector-expression", qualified_name = TIME_UNITS).has(field("field", "field-identifier", text = TIME_UNIT_FIELDS))))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["time-naming"]),
)
