#!/usr/bin/env python3
"""Estimate savings for a future copy/literal, sector-aligned delta protocol.

This is an offline estimator only. It does NOT produce deployable OTA patches.
"""
import argparse
import hashlib
from pathlib import Path

BLOCK = 4096


def estimate(base: bytes, target: bytes, block_size: int = BLOCK):
    if block_size <= 0 or not target:
        raise ValueError("Block size and target length must be positive")
    # Matching blocks can be read from any aligned location in the active slot,
    # including a final short block. Check byte equality as well as the hash.
    source = {}
    for offset in range(0, len(base), block_size):
        block = base[offset:offset + block_size]
        source.setdefault(hashlib.sha256(block).digest(), []).append(block)
    copy_bytes = 0
    copy_blocks = 0
    literal_blocks = 0
    for offset in range(0, len(target), block_size):
        block = target[offset:offset + block_size]
        matches = source.get(hashlib.sha256(block).digest(), [])
        if any(block == candidate for candidate in matches):
            copy_bytes += len(block)
            copy_blocks += 1
        else:
            literal_blocks += 1
    literal_bytes = len(target) - copy_bytes
    # Proposed record overhead: COPY opcode + u32 source offset + u32 length;
    # LITERAL opcode + u32 length. Manifest/MQTT framing excluded.
    wire_bytes = literal_bytes + 9 * copy_blocks + 5 * literal_blocks
    return copy_bytes, literal_bytes, wire_bytes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=Path, help="Exact currently installed firmware image")
    parser.add_argument("target", type=Path, help="New application image")
    args = parser.parse_args()
    base, target = args.base.read_bytes(), args.target.read_bytes()
    reused, literal, wire = estimate(base, target)
    print(f"Base SHA256:   {hashlib.sha256(base).hexdigest()}")
    print(f"Target SHA256: {hashlib.sha256(target).hexdigest()}")
    print(f"Full image: {len(target):,} B")
    print(f"Reusable aligned blocks: {reused:,} B; literal data: {literal:,} B")
    print(f"Estimated copy/literal delta: {wire:,} B (framing excluded)")
    print(f"Estimated saving: {100 * (1 - wire / len(target)):.1f}%")
    if wire >= len(target):
        print("Use a full image instead.")
    print("Estimator only; the current firmware cannot apply delta patches.")


if __name__ == "__main__":
    main()
