DIRECTIVE = r"^\s*credo:(?:(?P<file>disable-for-this-file)|(?P<next>disable-for-next-line)|(?P<prev>disable-for-previous-line)|disable-for-lines:(?P<lines>[+-]?\d+))(?:\s+(?P<list>[A-Za-z0-9_.]+))?\s*$"
ENTRY = r"(?P<name>[A-Za-z0-9_.]+)"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
