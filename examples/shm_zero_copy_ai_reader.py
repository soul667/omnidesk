#!/usr/bin/env python3
"""Zero-Copy Shared-Memory Seqlock AI Frame Reader for OmniDesk (`OMNISHM1`).

Reads live 2560x1440 BGRA monitor frames directly from `/dev/shm/omnidesk_mon_<id>.shm`
via mmap in microseconds (zero socket copy, zero PNG/JPEG overhead).
"""
import mmap
import os
import struct
import sys
import tempfile
import time


def shm_path(mon_id: int = 0) -> str:
    if sys.platform.startswith("linux") and os.path.isdir("/dev/shm"):
        return f"/dev/shm/omnidesk_mon_{mon_id}.shm"
    return os.path.join(tempfile.gettempdir(), f"omnidesk_mon_{mon_id}.shm")


def read_header_seqlock(mon_id: int = 0) -> dict:
    path = shm_path(mon_id)
    with open(path, "rb") as f:
        mm = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
        try:
            t0 = time.perf_counter_ns()
            for _ in range(100):
                s1 = struct.unpack_from("<Q", mm, 8)[0]
                if s1 & 1:
                    continue
                magic, _, mid, w, h, stride, fmt, cx, cy, plen, ts_us = struct.unpack_from(
                    "<8sQIIIIIiiIQ", mm, 0
                )
                sample_pixel_bgra = tuple(mm[64:68])
                s2 = struct.unpack_from("<Q", mm, 8)[0]
                if s1 == s2 and magic == b"OMNISHM1":
                    dt_us = (time.perf_counter_ns() - t0) / 1000.0
                    return {
                        "path": path,
                        "seqlock": s2,
                        "monitor_id": mid,
                        "resolution": f"{w}x{h}",
                        "stride": stride,
                        "cursor": (cx, cy),
                        "payload_bytes": plen,
                        "capture_ts_us": ts_us,
                        "sample_bgra": sample_pixel_bgra,
                        "mmap_read_us": round(dt_us, 2),
                    }
            raise RuntimeError("Seqlock busy or invalid header")
        finally:
            mm.close()


if __name__ == "__main__":
    mid = int(sys.argv[1]) if len(sys.argv) > 1 else 0
    print(read_header_seqlock(mid))
