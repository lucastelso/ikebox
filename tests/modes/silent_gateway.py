"""A gateway that goes silent after the XAuth reply, for tests/modes.

Usage: silent_gateway.py GATEWAY_IP

A gateway may never say that the username or password was refused, and just
stop answering. strongSwan always answers, so this relay sits in front of a
test gateway and imitates that: it passes the IKEv1 packets both ways (UDP
500 and 4500) until the client sends its first Transaction exchange, which
is the XAuth reply, and from then on drops what the gateway says to that
client. The exchange type is in the clear in the ISAKMP header (RFC 2408,
3.1).
"""

import selectors
import socket
import sys

PORTS = (500, 4500)
NON_ESP_MARKER = b"\0\0\0\0"  # before IKE packets on UDP 4500 (RFC 3948)
EXCHANGE_TYPE = 18  # offset in the ISAKMP header
TRANSACTION = 6  # exchange type of XAuth and mode config


def exchange_type(port: int, packet: bytes) -> int | None:
    """The ISAKMP exchange type, or None for ESP and keepalives."""
    if port == 4500:
        if not packet.startswith(NON_ESP_MARKER):
            return None
        packet = packet[len(NON_ESP_MARKER) :]
    return packet[EXCHANGE_TYPE] if len(packet) > EXCHANGE_TYPE else None


def main() -> None:
    gateway = sys.argv[1]
    selector = selectors.DefaultSelector()
    upstream = {}  # (client address, port) -> socket towards the gateway
    silenced = set()  # client IPs that already sent the XAuth reply
    for port in PORTS:
        listener = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        listener.bind(("0.0.0.0", port))
        selector.register(listener, selectors.EVENT_READ, ("client", port, None, listener))
    print("[silent-gateway] ready", flush=True)
    while True:
        for key, _ in selector.select():
            side, port, client, listener = key.data
            try:
                packet, sender = key.fileobj.recvfrom(65535)
            except ConnectionRefusedError:
                continue
            if side == "gateway":
                if client[0] not in silenced:
                    listener.sendto(packet, client)
                continue
            if (sender, port) not in upstream:
                sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                sock.connect((gateway, port))
                selector.register(sock, selectors.EVENT_READ, ("gateway", port, sender, listener))
                upstream[sender, port] = sock
            if exchange_type(port, packet) == TRANSACTION and sender[0] not in silenced:
                silenced.add(sender[0])
                print("[silent-gateway] XAuth reply seen: silent from now on", flush=True)
            upstream[sender, port].send(packet)


if __name__ == "__main__":
    main()
