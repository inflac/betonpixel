import re
import secrets

def generate_random(length=64) -> str:
    """
    @brief Generate a secure random token.

    @param length The length of the token. Defaults to 64.

    @return str: Secure random token.
    """

    return secrets.token_urlsafe(length)

def sanitize_string(content:str, extend_allowd_chars=False):
    """
    Remove all characters that are not whitelisted.

    Args:
        content (str): The string to sanitize.

    Returns:
        str: sanitized string.
    """
    pattern = r'a-zA-Z0-9_\-.' # RE pattern with whitelisted chars
    if extend_allowd_chars: pattern = r"a-zA-Z0-9_\-.\s"
    # Replace chars that aren't whitelisted
    sanitized_content = re.sub(f'[^{pattern}]', "", content)
    return sanitized_content


def is_valid_ip(ip_string: str) -> bool:
    """
    Check if a given string is a valid IPv4 or IPv6 address.

    :param ip_string: The string to check.
    :return: True if the string is a valid IP, False otherwise.
    """
    # IPv4 regex
    ipv4_regex = r'\b(?:(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\b'

    # IPv6 regex
    ipv6_regex = r'\b(?:[0-9a-fA-F]{1,4}:){7}[0-9a-fA-F]{1,4}\b|::(?:[0-9a-fA-F]{1,4}:?)*[0-9a-fA-F]{1,4}?\b'

    # Combined regex for IPv4 and IPv6
    ip_regex = f'(?:{ipv4_regex})|(?:{ipv6_regex})'

    return bool(re.fullmatch(ip_regex, ip_string))
