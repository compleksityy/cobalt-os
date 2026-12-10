#!/usr/bin/env python3
"""Capture one KWin output over the ScreenShot2 D-Bus interface.

KWin has no wlr-screencopy, so grim cannot capture it. KWin's screenshot
plugin exports the frame as premultiplied BGRA through a file descriptor.
This helper is a development tool; the image has no use in the session.

Usage:
  scripts/kwin-screenshot.py out/shot.png [--output Virtual-0] [--logical]
"""

import argparse
import os
import struct
import sys
import tempfile
import zlib

import dbus


def png_bytes(width, height, rgba):
    """Encode RGBA rows as a PNG without a third-party library."""
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride:(y + 1) * stride])

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 6))
        + chunk(b"IEND", b"")
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("path")
    parser.add_argument("--output", help="KWin output name; default is the active output")
    parser.add_argument(
        "--logical",
        action="store_true",
        help="capture at the logical size instead of the native pixel size",
    )
    args = parser.parse_args()

    bus = dbus.SessionBus()
    if args.output:
        name = args.output
    else:
        kwin = bus.get_object("org.kde.KWin", "/KWin")
        name = str(kwin.activeOutputName(dbus_interface="org.kde.KWin"))

    shot = bus.get_object("org.kde.KWin", "/org/kde/KWin/ScreenShot2")
    interface = dbus.Interface(shot, "org.kde.KWin.ScreenShot2")
    options = dbus.Dictionary(
        {
            "include-cursor": dbus.Boolean(False),
            "native-resolution": dbus.Boolean(not args.logical),
        },
        signature="sv",
    )

    fd, temp = tempfile.mkstemp(prefix="cobalt-kwin-shot.")
    try:
        try:
            results = interface.CaptureScreen(name, options, dbus.types.UnixFd(fd))
        except dbus.exceptions.DBusException as error:
            if error.get_dbus_name() == "org.kde.KWin.ScreenShot2.Error.Cancelled":
                # KWin's screenshot effect needs EGL. The QPainter fallback
                # cancels every request; callers can skip only this exact case.
                print(f"KWin cancelled the capture (no EGL backend): {error}", file=sys.stderr)
                sys.exit(2)
            raise
        os.lseek(fd, 0, os.SEEK_SET)
        chunks = []
        while True:
            chunk = os.read(fd, 1 << 20)
            if not chunk:
                break
            chunks.append(chunk)
        data = b"".join(chunks)
    finally:
        os.close(fd)
        os.unlink(temp)

    width = int(results["width"])
    height = int(results["height"])
    stride = int(results["stride"])
    pixel_format = int(results["format"])
    if len(data) < stride * height:
        sys.exit(f"short capture: {len(data)} bytes, expected {stride * height}")
    # Qt's 32-bit image formats are B,G,R,A on little-endian machines.
    # 4 = RGB32 (opaque), 5 = ARGB32 (straight), 6 = ARGB32 premultiplied.
    # Some KWin builds also report 0 or 1 for 32-bit data.
    if pixel_format not in (0, 1, 4, 5, 6):
        sys.exit(f"unexpected pixel format {pixel_format}")

    rgba = bytearray(width * height * 4)
    for y in range(height):
        src = y * stride
        dst = y * width * 4
        for x in range(width):
            b, g, r, a = data[src:src + 4]
            src += 4
            if pixel_format in (1, 4):
                a = 255
            elif pixel_format == 6 and 0 < a < 255:
                b = min(255, (b * 255 + a // 2) // a)
                g = min(255, (g * 255 + a // 2) // a)
                r = min(255, (r * 255 + a // 2) // a)
            rgba[dst:dst + 4] = bytes((r, g, b, a))
            dst += 4

    with open(args.path, "wb") as file:
        file.write(png_bytes(width, height, rgba))
    print(f"{name}: {width}x{height} format {pixel_format} stride {stride} -> {args.path}")


if __name__ == "__main__":
    main()
