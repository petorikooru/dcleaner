#!/usr/bin/env python3
"""Deploy a signed app-only ESP32-S3 image through MQTT v5 over TLS."""
import argparse
import getpass
import hashlib
import json
import os
import queue
import re
import ssl
import struct
import time
import uuid
from pathlib import Path

LEGACY_CHUNK = 2048
FAST_CHUNK = 4096
FAST_WINDOW = 8
MAX_IMAGE = 0x600000


def manifest_bytes(base, command_id, nonce, timestamp, version, size, digest):
    return f"dcleaning-ota-v1\n{base}\n{command_id}\n{nonce}\n{timestamp}\n{version}\n{size}\n{digest}".encode()


def version_tuple(version):
    if not isinstance(version, str) or not re.fullmatch(
        r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", version
    ):
        raise ValueError("Cargo version must be numeric major.minor.patch")
    components = tuple(map(int, version.split(".")))
    if any(component > 0xffffffff for component in components):
        raise ValueError("Version component exceeds firmware u32 limit")
    return components


def image_version(image):
    if len(image) < 256 or image[0] != 0xE9 or image[12:14] != b"\x09\x00":
        raise ValueError("expected unmerged ESP32-S3 application binary")
    if image[32:36] != b"\x32\x54\xcd\xab" or image[80:112].split(b"\0")[0] != b"dcleaning":
        raise ValueError("expected dcleaning app descriptor")
    version = image[48:80].split(b"\0")[0].decode("ascii")
    version_tuple(version)
    if len(image) > MAX_IMAGE:
        raise ValueError("image exceeds the 6 MiB app slot")
    return version


def transport(challenge):
    chunk = challenge.get("chunk_bytes")
    window = challenge.get("window")
    if chunk is None and window is None:
        return LEGACY_CHUNK, 1, {}
    if (chunk, window) != (FAST_CHUNK, FAST_WINDOW):
        raise ValueError("Unsupported OTA transport advertised by device")
    return chunk, window, {"chunk_bytes": chunk, "window": window}


def windows(size, chunk_bytes, window):
    """Yield bounded windows of sequential offsets, including a short final chunk."""
    if size <= 0 or chunk_bytes <= 0 or window <= 0:
        raise ValueError("Invalid transfer dimensions")
    span = chunk_bytes * window
    for start in range(0, size, span):
        end = min(size, start + span)
        yield range(start, end, chunk_bytes), end


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("--broker", required=True)
    parser.add_argument("--topic", required=True, help="base, e.g. roomba/machine_01")
    parser.add_argument("--user", default="ota-deployer")
    parser.add_argument("--ca", type=Path, help="PEM root CA; default system trust")
    parser.add_argument("--key", type=Path, required=True, help="Ed25519 private key PEM")
    parser.add_argument("--check-only", action="store_true",
                        help="Request OTA challenge and compare versions without starting update")
    parser.add_argument("--non-interactive", action="store_true",
                        help="Fail instead of prompting for missing credentials")
    args = parser.parse_args()
    if not re.fullmatch(r"[^+#\x00-\x20]+(?:/[^/+#\x00-\x20]+)*", args.topic) or any(
        not segment for segment in args.topic.split("/")
    ):
        parser.error("invalid base topic")
    if len(args.topic.encode()) > 148:
        parser.error("base topic too long")

    from cryptography.hazmat.primitives.serialization import load_pem_private_key, Encoding, PublicFormat
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
    import paho.mqtt.client as mqtt

    image = args.image.read_bytes()
    version = image_version(image)
    digest = hashlib.sha256(image).hexdigest()
    key_data = args.key.read_bytes()
    try:
        key = load_pem_private_key(key_data, password=None)
    except TypeError:
        passphrase = os.environ.get("OTA_KEY_PASSPHRASE")
        if not passphrase:
            if args.non_interactive:
                raise SystemExit("Set OTA_KEY_PASSPHRASE for the encrypted private key")
            passphrase = getpass.getpass("Key passphrase: ")
        key = load_pem_private_key(key_data, password=passphrase.encode())
    if not isinstance(key, Ed25519PrivateKey):
        raise ValueError("Ed25519 private key required")
    public_hex = key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw).hex()
    print(f"Candidate firmware: {version} ({len(image)} bytes)", flush=True)
    print(f"Signing public key: {public_hex}", flush=True)
    print(f"MQTT topic: {args.topic}", flush=True)
    if public_hex.encode() not in image:
        print("Warning: signing public key hex was not found in the candidate image. "
              "Check OTA_PUBLIC_KEY before booting this image.", flush=True)
    password = os.environ.get("OTA_MQTT_PASSWORD")
    if not password:
        if args.non_interactive:
            raise SystemExit("Set OTA_MQTT_PASSWORD")
        password = getpass.getpass("MQTT password: ")
    incoming = queue.Queue(maxsize=128)
    subscribed = queue.Queue(maxsize=1)
    command_id = "ota-" + uuid.uuid4().hex
    client = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, protocol=mqtt.MQTTv5)
    client.username_pw_set(args.user, password)
    client.max_inflight_messages_set(FAST_WINDOW)
    client.max_queued_messages_set(FAST_WINDOW * 2)
    context = ssl.create_default_context(cafile=str(args.ca) if args.ca else None)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    client.tls_set_context(context)

    def connected(c, _userdata, _flags, reason, _properties):
        if reason.is_failure:
            subscribed.put_nowait(False)
            return
        c.subscribe([(args.topic + "/ota/ack", 1), (args.topic + "/status", 1)])

    def on_subscribe(_c, _userdata, _mid, reasons, _properties):
        if subscribed.empty():
            subscribed.put_nowait(all(not reason.is_failure for reason in reasons))

    def message(_c, _userdata, m):
        try:
            data = json.loads(m.payload)
            if isinstance(data, dict):
                incoming.put_nowait((m.topic, data, m.retain))
        except (ValueError, queue.Full):
            pass

    client.on_connect = connected
    client.on_subscribe = on_subscribe
    client.on_message = message
    client.connect(args.broker, 8883, keepalive=30)
    client.loop_start()

    def publish(suffix, data):
        pub = client.publish(args.topic + suffix, data, qos=1, retain=False)
        if pub.rc != mqtt.MQTT_ERR_SUCCESS:
            raise RuntimeError(f"MQTT publish failed: {pub.rc}")
        return pub

    def await_broker(pub):
        pub.wait_for_publish(timeout=10)
        if not pub.is_published():
            raise TimeoutError("broker did not acknowledge publish")

    def send(suffix, data):
        await_broker(publish(suffix, data))

    def wait(events, timeout=25, offset=None):
        deadline = time.monotonic() + timeout
        while True:
            remain = deadline - time.monotonic()
            if remain <= 0:
                raise TimeoutError(f"device did not acknowledge {events}")
            try:
                topic, response, retained = incoming.get(timeout=remain)
            except queue.Empty as error:
                raise TimeoutError(f"device did not acknowledge {events}") from error
            if retained or topic != args.topic + "/ota/ack" or response.get("command_id") != command_id:
                continue
            if response.get("event") == "OTA_REJECTED":
                raise RuntimeError(response.get("reason"))
            if response.get("event") in events and (offset is None or response.get("next_offset") == offset):
                return response

    def command(**fields):
        send("/cmd", json.dumps({"command_id": command_id, **fields}, separators=(",", ":")))

    try:
        if not subscribed.get(timeout=15):
            raise RuntimeError("MQTT connection/subscription rejected")
        command(command="OTA_PREPARE")
        challenge = wait({"OTA_CHALLENGE"})
        running = challenge.get("version")
        print(f"Running firmware: {running}", flush=True)
        if version_tuple(version) <= version_tuple(running):
            raise SystemExit(f"OTA version rejected: candidate {version} must be newer than "
                             f"running {running}. Bump Cargo.toml and rebuild firmware.bin.")
        chunk_bytes, window, transport_fields = transport(challenge)
        print(f"OTA transport: {chunk_bytes} bytes/chunk, {window} chunks/window", flush=True)
        nonce = challenge["nonce"]
        if not re.fullmatch(r"[0-9a-f]{32}", nonce):
            raise ValueError("invalid nonce")
        timestamp = int(time.time())
        if timestamp < 1_700_000_000:
            raise SystemExit("Host clock is invalid. Synchronize UTC time before OTA.")
        manifest = manifest_bytes(args.topic, command_id, nonce, timestamp, version, len(image), digest)
        signature_bytes = key.sign(manifest)
        key.public_key().verify(signature_bytes, manifest)
        signature = signature_bytes.hex()
        if args.check_only:
            print("Preflight passed: newer version, valid challenge and local signature. "
                  "Device key matching is not yet verified.")
            return
        command(command="OTA_UPDATE", nonce=nonce, timestamp=timestamp, version=version,
                size=len(image), sha256=digest, signature=signature, **transport_fields)
        try:
            wait({"OTA_STARTED"})
        except RuntimeError as error:
            if str(error) == "SIGNATURE_OR_MANIFEST_INVALID":
                raise SystemExit(
                    "Device rejected the manifest despite the newer version and valid local signature. "
                    "Compare the printed signing public key with the key embedded in the running "
                    "firmware, and confirm no other deployment is issuing simultaneous challenges."
                ) from error
            raise
        started = time.monotonic()
        for offsets, end in windows(len(image), chunk_bytes, window):
            # Queue at most one window, then drain PUBACKs and wait for the
            # device's cumulative flash-write acknowledgement.
            publications = [
                publish("/ota/chunk", bytes.fromhex(nonce) + struct.pack(">I", offset)
                        + image[offset:min(offset + chunk_bytes, len(image))])
                for offset in offsets
            ]
            for publication in publications:
                await_broker(publication)
            last = end == len(image)
            wait({"OTA_REBOOTING"} if last else {"OTA_CHUNK_WRITTEN"},
                 timeout=45 if last else 25, offset=end)
            elapsed = max(time.monotonic() - started, 0.001)
            print(f"\r{end}/{len(image)} bytes ({end / elapsed / 1024:.1f} KiB/s)",
                  end="", flush=True)
        print("\nImage verified. Waiting for healthy boot...")
        deadline = time.monotonic() + 120
        while time.monotonic() < deadline:
            topic, status, retained = incoming.get(timeout=max(0.1, deadline - time.monotonic()))
            if (not retained and topic == args.topic + "/status"
                    and status.get("firmware_version") == version and status.get("ota_ready") is True):
                print(f"Confirmed firmware {version}")
                return
        raise TimeoutError("new firmware did not report healthy startup")
    finally:
        client.disconnect()
        client.loop_stop()


if __name__ == "__main__":
    main()
