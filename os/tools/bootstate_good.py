#!/usr/bin/env python3
"""Writes a BOOTSTATE (os/libs/boot_slot, format 2, two 128 byte copies) in which slot A is already confirmed good.

The A/B stub rewrites BOOTSTATE on every boot that is not confirmed yet (it lowers the tries counter) and writes nothing when the active slot
is good. A directory that QEMU serves as `fat:rw:` is damaged by a guest write (other files of the directory change), so the scripts that boot
such a directory start from this state and the stub never writes. A real FAT image has no such problem and keeps the default state.

usage: bootstate_good.py PATH
"""
import struct
import sys
import zlib

rec = bytearray(128)
struct.pack_into(
    "<QIIQQIIIIIIIIIIQQQ", rec, 0,
    0x545342514F444953,  # magic
    2,                   # format version
    0,                   # flags
    3,                   # seq
    3,                   # min_seq
    0,                   # active slot: A
    0,                   # slot A tries left
    0,                   # slot A failed
    1,                   # slot A good
    3,                   # slot B tries left
    0,                   # slot B failed
    0,                   # slot B good
    0,                   # last booted: A
    0,                   # fallback count
    0,                   # reserved
    1, 1, 1,             # slot A version, slot B version, version floor
)
struct.pack_into("<I", rec, 124, zlib.crc32(bytes(rec[:124])) & 0xFFFFFFFF)
with open(sys.argv[1], "wb") as f:
    f.write(bytes(rec) * 2)
