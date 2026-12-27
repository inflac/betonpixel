from utils import load_definitions, positive_int

DEFAULT_PATTERN = "rows"

DEFAULT_SECTION_SIZE = 64

SECTION_MODES = {
    "off": "Off (whole image)",
    "sequence": "One after another",
    "split": "Split between clients",
}


def valid_section_mode(mode):
    """Return the given mode if it exists, None otherwise."""
    return mode if mode in SECTION_MODES else None


# "key" is the formula the clients sort the pixels by.
# "section_mode" and "section_size" are used if nothing is set on the dashboard.
PATTERNS = load_definitions("patterns", ("key",),
                            {"section_mode": valid_section_mode, "section_size": positive_int})


def valid_pattern(pattern_id) -> str:
    """Return the given id if the pattern exists, the default pattern otherwise."""
    return pattern_id if pattern_id in PATTERNS else DEFAULT_PATTERN
