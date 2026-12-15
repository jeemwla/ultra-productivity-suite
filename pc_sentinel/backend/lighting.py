"""Bounded stdlib OpenRGB SDK protocol-v0 client; socket target is fixed to loopback."""
import hashlib
import threading
import socket
import struct

HOST, PORT = "127.0.0.1", 6742
TIMEOUT = 1.0
MAX_PACKET = 4 * 1024 * 1024
MAGIC = b"ORGB"
REQUEST_COUNT, REQUEST_DATA = 0, 1
RESIZE_ZONE, UPDATE_ZONE_LEDS, UPDATE_MODE = 1000, 1051, 1101


class LightingError(Exception):
    pass


def _recv_exact(sock, size):
    if not 0 <= size <= MAX_PACKET:
        raise LightingError("Invalid SDK packet size")
    chunks = bytearray()
    while len(chunks) < size:
        part = sock.recv(size - len(chunks))
        if not part:
            raise LightingError("OpenRGB closed the connection")
        chunks.extend(part)
    return bytes(chunks)


class Reader:
    def __init__(self, data): self.data, self.pos = data, 0
    def take(self, fmt):
        n = struct.calcsize(fmt)
        if self.pos + n > len(self.data): raise LightingError("Truncated OpenRGB device data")
        result = struct.unpack_from(fmt, self.data, self.pos); self.pos += n
        return result
    def string(self):
        (n,) = self.take("<H")
        if n > 4096: raise LightingError("Invalid OpenRGB string")
        (raw,) = self.take(f"<{n}s")
        return raw.rstrip(b"\0").decode("utf-8", "replace")
    def listed(self, parse):
        (count,) = self.take("<H")
        if count > 4096: raise LightingError("Invalid OpenRGB list size")
        return [parse() for _ in range(count)]


def parse_device(index, data):
    r = Reader(data)
    (packet_size, dev_type) = r.take("<Ii")
    if packet_size != len(data): raise LightingError("Invalid device packet length")
    name = r.string()
    # Protocol v0 metadata has no vendor field.
    description, version, serial, location = (r.string() for _ in range(4))
    (mode_count, active_mode) = r.take("<Hi")
    if mode_count > 4096: raise LightingError("Invalid mode count")
    modes = {}
    mode = ''
    for i in range(mode_count):
        start = r.pos
        label = r.string()
        r.take('<9I')
        colors, = r.take('<H')
        r.take(f'<{colors*4}s')
        if i == active_mode:
            mode = label
        if label.lower() == 'direct':
            modes['direct'] = struct.pack('<II', 8 + r.pos - start, i) + data[start:r.pos]
    zones = []
    def parse_zone():
        zname = r.string()
        ztype, minimum, maximum, current = r.take("<iIII")
        if current > 65535 or current > maximum or minimum > maximum:
            raise LightingError("Invalid zone size")
        (matrix,) = r.take("<H")
        if matrix:
            height, width = r.take("<II")
            if height * width > 100000: raise LightingError("Invalid matrix size")
            r.take("<" + "I" * (height * width))
        zones.append({"id": len(zones), "name": zname, "count": current, "min": minimum, "max": maximum})
    r.listed(parse_zone)
    # Remaining lists (LED descriptions and current RGB values).
    def led(): r.string(); r.take("<I")
    r.listed(led)
    colors = r.listed(lambda: r.take("<3s1x")[0])
    offset = 0
    for zone in zones:
        pixels = colors[offset:offset + zone["count"]]
        offset += zone["count"]
        if pixels and len(pixels) == zone["count"] and len(set(pixels)) == 1:
            zone["color"] = "#" + pixels[0].hex()
    identity = hashlib.sha256(repr((dev_type, name, serial, location, [z['name'] for z in zones])).encode()).hexdigest()[:24]
    return {'id': f'{index}:{identity}', 'name': name, 'type': dev_type, 'mode': mode, 'zones': zones}, modes


class Client:
    def __init__(self):
        self.sock = socket.create_connection((HOST, PORT), timeout=TIMEOUT)
        self.sock.settimeout(TIMEOUT)
    def close(self): self.sock.close()

    def _send(self, packet_id, data=b"", device=0):
        if len(data) > MAX_PACKET: raise LightingError("SDK packet too large")
        self.sock.sendall(MAGIC + struct.pack("<III", device, packet_id, len(data)) + data)

    def _response(self, packet_id):
        magic, dev, response_id, size = struct.unpack("<4sIII", _recv_exact(self.sock, 16))
        if magic != MAGIC or response_id != packet_id or size > MAX_PACKET:
            raise LightingError("Invalid OpenRGB response")
        return _recv_exact(self.sock, size)

    def request(self, packet_id, data=b"", device=0):
        self._send(packet_id, data, device)
        return self._response(packet_id)

    def devices(self):
        raw = self.request(REQUEST_COUNT)
        if len(raw) != 4: raise LightingError("Invalid device count")
        (count,) = struct.unpack("<I", raw)
        if count > 256: raise LightingError("Too many OpenRGB devices")
        return [self.device(i)[0] for i in range(count)]

    def device(self, i):
        return parse_device(i, self.request(REQUEST_DATA, struct.pack("<I", 0), device=i))


def list_devices():
    client = Client()
    try: return client.devices()
    finally: client.close()



_lock = threading.Lock()


def apply(device_id, zone_id, color, count=None):
    if count is not None and (zone_id < 0 or not 1 <= count <= 65535):
        raise LightingError('Choose one zone and a positive LED count')
    prefix = device_id.partition(':')[0]
    if not prefix.isascii() or not prefix.isdigit() or len(prefix) > 3 or int(prefix) >= 256:
        raise LightingError('Refresh the device list')
    index = int(prefix)
    pixel = bytes.fromhex(color[1:]) + b'\0'
    if not _lock.acquire(False):
        raise LightingError('Another lighting command is in progress')
    try:
        client = Client()
        try:
            device, modes = client.device(index)
            if device['id'] != device_id:
                raise LightingError('Device changed. Refresh the device list')
            zones = device['zones']
            if not -1 <= zone_id < len(zones) or not zones:
                raise LightingError('Refresh the zone list')
            targets = zones if zone_id == -1 else [zones[zone_id]]
            if count is not None and not targets[0]['min'] <= count <= targets[0]['max']:
                raise LightingError('Count outside zone limits')
            if not any(z['count'] for z in targets) and not count:
                raise LightingError('Configure the LED count first')
            if 'direct' not in modes:
                raise LightingError('This controller does not support Direct mode')
            if device['mode'].lower() != 'direct':
                client._send(UPDATE_MODE, modes['direct'], index)
            if count is not None and count != targets[0]['count']:
                client._send(RESIZE_ZONE, struct.pack('<ii', zone_id, count), index)
                updated, _ = client.device(index)
                if updated['id'] != device_id or updated['zones'][zone_id]['count'] != count:
                    raise LightingError('Resize not confirmed. Refresh before continuing')
            for z in targets:
                n = count or z['count']
                if n:
                    payload = struct.pack('<IiH', 10 + 4*n, z['id'], n) + pixel*n
                    client._send(UPDATE_ZONE_LEDS, payload, index)
        finally:
            client.close()
    finally:
        _lock.release()
