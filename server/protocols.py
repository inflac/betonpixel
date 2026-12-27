import ipaddress

from utils import load_definitions, positive_int

DEFAULT_PROTOCOL = "tcp"

# "transport" is how the clients send (tcp, udp, http, ping), "template" is what they send per pixel.
# "rate" is the maximum of pixels per second and client, "width" and "height" are the canvas size.
PROTOCOLS = load_definitions("protocols", ("transport", "template"),
                             {"rate": positive_int, "width": positive_int, "height": positive_int})


def valid_protocol(protocol_id) -> str:
    """Return the given id if the protocol exists, the default protocol otherwise."""
    return protocol_id if protocol_id in PROTOCOLS else DEFAULT_PROTOCOL


def protocol_problem(protocol_id: str, server: str):
    """Return why the protocol can't work with the server, None if there is no known problem."""
    protocol = PROTOCOLS[valid_protocol(protocol_id)]
    if protocol["transport"] != "ping":
        return None

    address = protocol["template"].replace("{server}", server or "")
    for placeholder in ("{x}", "{y}", "{xhex}", "{yhex}", "{port}"):
        address = address.replace(placeholder, "1")
    for placeholder, value in (("{r}", "00"), ("{g}", "00"), ("{b}", "00"), ("{color}", "000000")):
        address = address.replace(placeholder, value)
    try:
        ipaddress.IPv6Address(address)
    except ValueError:
        return (f"'{protocol['name']}' needs an IPv6 prefix as server, e.g. 2001:db8:1:2. "
                "For a normal pixelflut server like breakwater select TCP.")
    return None
