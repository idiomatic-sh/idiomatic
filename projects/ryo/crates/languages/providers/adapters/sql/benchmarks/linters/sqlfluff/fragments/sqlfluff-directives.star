DIRECTIVE = r"^\s*(?:(?P<disable>noqa:\s*disable=)|(?P<enable>noqa:\s*enable=)|(?P<same>noqa)(?::\s*)?)(?P<list>[A-Za-z0-9_.,-]+(?:\s*,\s*[A-Za-z0-9_.,-]+)*)?\s*$"
ENTRY = r"(?:^|,)\s*(?P<name>[A-Za-z0-9_.-]+)\s*"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
