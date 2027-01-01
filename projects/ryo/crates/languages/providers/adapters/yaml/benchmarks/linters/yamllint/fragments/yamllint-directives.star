DIRECTIVE = r"^\s*yamllint\s+(?:(?P<next>disable-line)|(?P<disable_flat>disable)|(?P<enable>enable))(?:\s+(?P<list>rule:\S+(?:\s+rule:\S+)*))?\s*$"
ENTRY = r"(?:^|\s+)rule:(?P<name>\S+)"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
