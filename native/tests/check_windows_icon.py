"""Validate the icon and DP-aware manifest in a Windows PE without executing it."""
from pathlib import Path
import hashlib
import struct
import sys

pe, ico = map(lambda name: Path(name).read_bytes(), sys.argv[1:3])
assert pe[:2] == b"MZ", "missing MZ header"
u16 = lambda off: struct.unpack_from("<H", pe, off)[0]
u32 = lambda off: struct.unpack_from("<I", pe, off)[0]
header = u32(0x3C)
assert pe[header:header + 4] == b"PE\0\0", "missing PE header"
assert u16(header + 4) == 0x8664, "not an x64 PE"
optional = header + 24
assert u16(optional) == 0x20B, "not PE32+"
resource_rva, resource_size = struct.unpack_from("<II", pe, optional + 112 + 2 * 8)
sections = optional + u16(header + 20)
def file_offset(rva):
    for i in range(u16(header + 6)):
        record = sections + i * 40
        virtual_size, start, raw_size, raw = struct.unpack_from("<IIII", pe, record + 8)
        if start <= rva < start + max(virtual_size, raw_size):
            assert (rva - start) < raw_size, f"resource RVA {rva:x} outside raw bytes"
            return raw + rva - start
    raise AssertionError(f"no section for RVA {rva:x}")
assert resource_size, "no PE resources"
root = file_offset(resource_rva)
def resource_dir(rel):
    h = root + rel
    names, ids = struct.unpack_from("<HH", pe, h + 12)
    for i in range(names + ids):
        name, node = struct.unpack_from("<II", pe, h + 16 + i * 8)
        if name & 0x80000000 == 0:
            yield (name, node)
def descend(rel, key):
    node = dict(resource_dir(rel))[key]
    assert node & 0x80000000, f"resource {key} not a directory"
    return node & 0x7fffffff
def resource(type_id, icon_id):
    level = descend(descend(0, type_id), icon_id)
    data = next(iter(resource_dir(level)))[1]
    assert data & 0x80000000 == 0, "language leaf not resource data"
    rva, length = struct.unpack_from("<II", pe, root + data)
    pos = file_offset(rva)
    return pe[pos:pos + length]

group = resource(14, 1)
reserved, kind, count = struct.unpack_from("<HHH", group)
assert (reserved, kind, count) == struct.unpack_from("<HHH", ico)
assert len(group) == 6 + count * 14
sizes = []
for i in range(count):
    gp, ip = 6 + i * 14, 6 + i * 16
    assert group[gp:gp + 4] == ico[ip:ip + 4], "icon dimensions differ"
    assert group[gp + 6:gp + 12] == ico[ip + 6:ip + 12], "icon depth/size differs"
    assert struct.unpack_from("<H", group, gp + 4)[0] in (0, 1), "unexpected planes"
    width, height = group[gp] or 256, group[gp + 1] or 256
    bit_depth = struct.unpack_from("<H", group, gp + 6)[0]
    byte_count, start = struct.unpack_from("<II", ico, ip + 8)
    rid = struct.unpack_from("<H", group, gp + 12)[0]
    assert resource(3, rid) == ico[start:start + byte_count], f"icon image {width}x{height} differs"
    sizes.append((width, height))
    print(f"  {width}x{height} ({bit_depth}-bit), RT_ICON {rid}, original bytes")
assert sizes == [(n,n) for n in (16,24,32,48,64,256)], sizes
mf = resource(24, 1)
if len(sys.argv) > 3:
    original = Path(sys.argv[3]).read_bytes()
    assert mf.strip(b"\x00\r\n") == original.strip(b"\x00\r\n"), "GPUI manifest changed"
assert all(x in mf for x in [b"PerMonitorV2", b"asInvoker", b"Microsoft.Windows.Common-Controls"])
print("PASS: x64 PE Windows app icon RT_GROUP_ICON #1; GPUI DPI and privilege manifest at RT_MANIFEST #1.")
print("PE sha256:", hashlib.sha256(pe).hexdigest())
