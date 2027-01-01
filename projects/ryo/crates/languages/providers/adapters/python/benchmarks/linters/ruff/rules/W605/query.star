load("python/ruff/noqa-directives.star", "suppress")

STR_OUT = ["function-def", "class-def", "joined-str", "template-str"]
RAW_NOT = not_(r"^(?i)[a-z]*r")
ESCAPES = r"\x5c[\x5c'\x22abfnrtv0-7xNuU\r\n]|(\x5c[^\x5c'\x22abfnrtv0-7xNuU\r\n])"
ODD_BS = r"^(?:\x5c\x5c)*\x5c$"

def arm0():
    s = select.ast("string", matches = r"^(?i)b", capture = r"\x5c[\x5c'\x22abfnrtv0-7x\r\n]|(\x5c[^\x5c'\x22abfnrtv0-7x\r\n])")
    return s.has(s.text.matches(RAW_NOT))

def arm1():
    s = contains("fstring-middle", outside = STR_OUT, capture = ESCAPES)
    return select.ast("f-string-part").has(child("fstring-start", matches = RAW_NOT), s).emit(s)

def arm2():
    s = select.ast("fstring-middle", matches = ODD_BS)
    br = contains(["lbrace", "rbrace"], outside = STR_OUT, start = s.end)
    return s.has(
        nearest("f-string-part", outside = STR_OUT).has(child("fstring-start", matches = RAW_NOT), br.first()),
    ).span(s, br)

def arm3():
    s = contains("fstring-middle", outside = ["function-def", "class-def"], matches = ODD_BS)
    br = child("rbrace")
    return select.ast("f-string-part").has(
        child("fstring-start", matches = RAW_NOT),
        s.has(ancestor("formatted-value", outside = ["function-def", "class-def"]).has(br.last())),
    ).has(br.start.is_(s.end)).emit(s).span(s, br)

def arm4():
    s = contains("tstring-middle", outside = STR_OUT, capture = ESCAPES)
    return select.ast("t-string-part").has(child("tstring-start", matches = RAW_NOT), s).emit(s)

def arm5():
    s = select.ast("tstring-middle", matches = ODD_BS)
    br = contains(["lbrace", "rbrace"], outside = STR_OUT, start = s.end)
    return s.has(
        nearest("t-string-part", outside = STR_OUT).has(child("tstring-start", matches = RAW_NOT), br.first()),
    ).span(s, br)

def arm6():
    s = contains("tstring-middle", outside = ["function-def", "class-def"], matches = ODD_BS)
    br = child("rbrace")
    return select.ast("t-string-part").has(
        child("tstring-start", matches = RAW_NOT),
        s.has(ancestor("interpolation", outside = ["function-def", "class-def"]).has(br.last())),
    ).has(br.start.is_(s.end)).emit(s).span(s, br)

QUERY = query(
    [
        select.ast("string", matches = not_(r"^(?i)[a-z]*[rb]"), capture = ESCAPES),
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
    suppress = suppress(["W605"]),
)
