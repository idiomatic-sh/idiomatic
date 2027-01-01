def arm0():
    s = select.ast(["string", "byte-string"], matches = r"(?:\\n\[[^\]]+\]\\n|(?:^b?r?#*\x22|\\n|, |\{ |\})[a-z][a-zA-Z0-9_-]* = (?:\\\x22|\[)?\{|\{\{ (?:[a-z][a-zA-Z0-9_-]* = |\{.*\} \}\})|(?:\{|,)\\\x22[a-z][a-zA-Z0-9_-]*\\\x22:)")
    return s.has(s.text.matches(not_(r"\n")), s.text.matches(not_(r"`")))

QUERY = query(
    [
        arm0(),
        select.ast(["string", "byte-string"], matches = r"\n(?:\[[^\]\n]+\]\n|[a-z][a-zA-Z0-9_-]* = (?:\{|\[\{))"),
    ],
)
