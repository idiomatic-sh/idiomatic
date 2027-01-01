def arm0():
    s = select.ast("string", matches = r"(?:^r?#*\x22\{[^}]*PREFIX\}\{(?:|number|index|n|i)\}\x22#*$|\{(?:position|ordinal)\}|-\{(?:number|index|n|i)\}\x22#*$)")
    return s.has(s.text.matches(not_(r" ")))

QUERY = query(arm0())
