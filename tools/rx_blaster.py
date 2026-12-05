#!/usr/bin/env python3
"""Receive acceptance test sender for VICEBOOT network cards (ADR 0025 addenda 7, 8).

Run it on another PC in the same wired network as the VICEBOOT machine (no
address needed on the VICEBOOT side: the frames are broadcasts). VICEBOOT
counts them (kernel/src/net/rxtest.rs) and writes the result to its kernel
log, saved to /logs/kernel.log on the stick:

    rxtest: steady: 10000 sent, ok ..., corrupt ..., duplicate ..., missing ...
    rxtest: burst: 1000 sent, ...
    rxtest: during the test: empty ..., descriptor unavailable ..., FIFO overflow ..., guard page clean
    rxtest: PASS   (or FAIL: reasons)

Usage (Windows, Python 3.8+, standard library only):

    py tools\\rx_blaster.py --bind 192.168.2.50

--bind is this PC's address on the wired network (ipconfig shows it); it makes
Windows send the broadcasts out of that network card. Defaults: 500 frames/s
for 20 s (10,000 frames, sizes 18/300/1000/1472 bytes in turn), then a burst
of 1000 frames as fast as possible, then the end marker.

--loop sends steadily (phase 4, default 500 frames/s) until Ctrl-C: start it
BEFORE booting the VICEBOOT machine; VICEBOOT then runs its receive variant
matrix (ADR 0025 addendum 8) and logs a status line every 5 s.

--qemu HOST:PORT sends the same payloads as raw Ethernet frames to a QEMU
`-netdev dgram` / `socket,udp=` backend instead (the automated test).

Payload: b"VBRX", sequence (u32 BE), frames in the phase (u32 BE), phase (u8:
1 steady, 2 burst, 3 end, 4 loop), 0, payload size (u16 BE), then bytes
(seq * 31 + i) & 0xFF for every offset i from 16 on.
"""

import argparse
import socket
import struct
import sys
import time

PORT = 47099
HEADER = 16
SIZES = (18, 300, 1000, 1472)


def payload(seq, total, phase, size):
    head = b"VBRX" + struct.pack(">IIBBH", seq, total, phase, 0, size)
    base = (seq * 31) & 0xFF
    body = bytes(((base + HEADER + k) & 0xFF) for k in range(size - HEADER))
    return head + body


def checksum(data):
    if len(data) % 2:
        data += b"\0"
    s = sum(struct.unpack("!%dH" % (len(data) // 2), data))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return (~s) & 0xFFFF


def ethernet_frame(data):
    """Broadcast Ethernet + IPv4 + UDP around `data` (for --qemu)."""
    src_ip = bytes([10, 0, 9, 1])
    dst_ip = bytes([255, 255, 255, 255])
    udp_len = 8 + len(data)
    udp = struct.pack("!HHHH", PORT, PORT, udp_len, 0) + data
    ip = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + udp_len, 0, 0, 64, 17, 0, src_ip, dst_ip)
    ip = ip[:10] + struct.pack("!H", checksum(ip)) + ip[12:]
    eth = b"\xff" * 6 + bytes([0x02, 0x56, 0x42, 0x52, 0x58, 0x01]) + b"\x08\x00"
    return eth + ip + udp


class Sender:
    def __init__(self, args):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        if args.qemu:
            host, port = args.qemu.rsplit(":", 1)
            self.dest = (host, int(port))
            self.raw = True
        else:
            self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
            self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 4 << 20)
            if args.bind:
                self.sock.bind((args.bind, 0))
            self.dest = (args.target, PORT)
            self.raw = False
        self.errors = 0

    def send(self, data):
        try:
            self.sock.sendto(ethernet_frame(data) if self.raw else data, self.dest)
        except OSError:
            self.errors += 1


def run_loop(s, rate):
    """--loop: phase 4 frames at `rate`/s until Ctrl-C, sequence numbers counting up."""
    print("loop: %d frames/s to %s:%d until Ctrl-C (start this before booting the VICEBOOT machine)" % (rate, s.dest[0], s.dest[1]))
    t0 = time.perf_counter()
    seq = 0
    try:
        while True:
            due = t0 + seq / rate
            while True:
                ahead = due - time.perf_counter()
                if ahead <= 0:
                    break
                if ahead > 0.002:
                    time.sleep(ahead - 0.001)
            s.send(payload(seq, 0, 4, SIZES[seq % len(SIZES)]))
            seq += 1
            if seq % (rate * 10) == 0:
                print("loop: %d frames sent, send errors %d" % (seq, s.errors), flush=True)
    except KeyboardInterrupt:
        pass
    print("loop: stopped after %d frames (%.0f s), send errors %d" % (seq, time.perf_counter() - t0, s.errors))
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bind", help="this PC's address on the wired network")
    ap.add_argument("--target", default="255.255.255.255", help="broadcast address (default 255.255.255.255)")
    ap.add_argument("--rate", type=int, default=500, help="steady frames per second (default 500)")
    ap.add_argument("--seconds", type=float, default=20.0, help="steady phase length (default 20)")
    ap.add_argument("--burst", type=int, default=1000, help="burst frames (default 1000)")
    ap.add_argument("--qemu", metavar="HOST:PORT", help="send raw Ethernet frames to a QEMU socket backend")
    ap.add_argument("--loop", action="store_true", help="send steadily (phase 4) until Ctrl-C; start it before booting VICEBOOT")
    args = ap.parse_args()

    s = Sender(args)
    if args.loop:
        return run_loop(s, args.rate)
    total = int(args.rate * args.seconds)
    print("steady: %d frames at %d/s to %s:%d" % (total, args.rate, s.dest[0], s.dest[1]))
    t0 = time.perf_counter()
    for seq in range(total):
        due = t0 + seq / args.rate
        while True:
            ahead = due - time.perf_counter()
            if ahead <= 0:
                break
            if ahead > 0.002:
                time.sleep(ahead - 0.001)
        s.send(payload(seq, total, 1, SIZES[seq % len(SIZES)]))
    took = time.perf_counter() - t0
    print("steady: done in %.2f s (%.0f/s), send errors %d" % (took, total / took, s.errors))

    time.sleep(1.0)
    frames = [payload(seq, args.burst, 2, SIZES[seq % len(SIZES)]) for seq in range(args.burst)]
    t1 = time.perf_counter()
    for f in frames:
        s.send(f)
    took = time.perf_counter() - t1
    print("burst: %d frames in %.1f ms, send errors %d" % (args.burst, took * 1000, s.errors))

    time.sleep(1.0)
    for _ in range(3):
        s.send(payload(0, 1, 3, HEADER))
        time.sleep(0.1)
    print("end marker sent; the result is in VICEBOOT's kernel log (/logs/kernel.log): look for 'rxtest:'")
    return 0


if __name__ == "__main__":
    sys.exit(main())
