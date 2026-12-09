#!/usr/bin/env python3
"""PE invariants every VIper mod DLL must hold (used by publish-mod.sh and store-cosign.sh).

  pe-check.py [--strict] <dll>...

x64 (0x8664), PE32+, AddressOfEntryPoint == 0, no imports, no TLS directory, VIPER_LINK
exported. --strict also refuses a section that is both writable and executable and a DLL over
8 MB (the marketplace's CI rules). Exits non-zero on the first DLL that fails.
"""
import struct, sys


def check(dll_path, strict):
    data = open(dll_path, "rb").read()

    if len(data) < 0x40 or data[:2] != b"MZ":
        sys.exit(f"PE check failed ({dll_path}): missing MZ header")

    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if pe_off + 24 > len(data) or data[pe_off:pe_off + 4] != b"PE\x00\x00":
        sys.exit(f"PE check failed ({dll_path}): missing PE\\0\\0 signature")

    machine, num_sections, _, _, _, opt_hdr_size, _ = struct.unpack_from("<HHIIIHH", data, pe_off + 4)
    if machine != 0x8664:
        sys.exit(f"PE check failed ({dll_path}): expected x64 machine 0x8664, got 0x{machine:04x}")

    opt_off = pe_off + 24
    if opt_off + 112 > len(data):
        sys.exit(f"PE check failed ({dll_path}): truncated optional header")

    magic = struct.unpack_from("<H", data, opt_off)[0]
    if magic != 0x20B:
        sys.exit(f"PE check failed ({dll_path}): expected PE32+ magic 0x20b, got 0x{magic:x}")

    ep = struct.unpack_from("<I", data, opt_off + 16)[0]
    if ep != 0:
        sys.exit(f"PE check failed ({dll_path}): expected AddressOfEntryPoint == 0, got 0x{ep:x}")

    num_rva_sizes = struct.unpack_from("<I", data, opt_off + 108)[0]
    dd_off = opt_off + 112

    def data_dir(idx):
        if idx >= num_rva_sizes:
            return (0, 0)
        off = dd_off + idx * 8
        if off + 8 > len(data):
            return (0, 0)
        return struct.unpack_from("<II", data, off)

    exp_rva, exp_size = data_dir(0)
    imp_rva, imp_size = data_dir(1)
    tls_rva, tls_size = data_dir(9)

    if imp_rva != 0 or imp_size != 0:
        sys.exit(f"PE check failed ({dll_path}): expected imports=0, got rva=0x{imp_rva:x} size={imp_size}")

    if tls_rva != 0 or tls_size != 0:
        sys.exit(f"PE check failed ({dll_path}): expected tls=False (0,0), got rva=0x{tls_rva:x} size={tls_size}")

    sec_off = opt_off + opt_hdr_size
    sections = []
    for i in range(num_sections):
        s = sec_off + i * 40
        if s + 40 > len(data):
            break
        vsize, vaddr, raw_size, raw_ptr = struct.unpack_from("<IIII", data, s + 8)
        sections.append((vaddr, max(vsize, raw_size), raw_ptr, raw_size))
        characteristics = struct.unpack_from("<I", data, s + 36)[0]
        if strict and characteristics & 0x20000000 and characteristics & 0x80000000:
            name = data[s:s + 8].rstrip(b"\x00").decode("latin1")
            sys.exit(f"PE check failed ({dll_path}): section {name!r} is writable and executable")

    def rva_to_off(rva):
        for vaddr, span, raw_ptr, raw_size in sections:
            if vaddr <= rva < vaddr + span:
                off = raw_ptr + (rva - vaddr)
                if off < len(data):
                    return off
        return None

    exports = set()
    if exp_rva and exp_size:
        eo = rva_to_off(exp_rva)
        if eo is None or eo + 40 > len(data):
            sys.exit(f"PE check failed ({dll_path}): unreadable export directory at RVA 0x{exp_rva:x}")
        num_names = struct.unpack_from("<I", data, eo + 24)[0]
        names_rva = struct.unpack_from("<I", data, eo + 32)[0]
        names_off = rva_to_off(names_rva)
        if names_off is None:
            sys.exit(f"PE check failed ({dll_path}): unreadable export names table")
        for i in range(num_names):
            nrva = struct.unpack_from("<I", data, names_off + i * 4)[0]
            noff = rva_to_off(nrva)
            if noff is None:
                continue
            end = data.find(b"\x00", noff)
            if end != -1:
                exports.add(data[noff:end].decode("ascii", errors="replace"))

    if "VIPER_LINK" not in exports:
        sys.exit(f"PE check failed ({dll_path}): required export 'VIPER_LINK' not found (exports={sorted(exports)})")

    if strict and len(data) > 8 * 1024 * 1024:
        sys.exit(f"PE check failed ({dll_path}): {len(data)} bytes, over the 8 MB cap")

    print(f"  PE OK: machine=0x{machine:04x}, ep=0, imports=0, tls=False, VIPER_LINK exported ({len(exports)} exports)")


if __name__ == "__main__":
    args = sys.argv[1:]
    strict = "--strict" in args
    paths = [a for a in args if a != "--strict"]
    if not paths:
        sys.exit("usage: pe-check.py [--strict] <dll>...")
    for p in paths:
        check(p, strict)
