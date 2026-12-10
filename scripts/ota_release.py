#!/usr/bin/env python3
"""Build, export, archive and deploy a signed ESP32-S3 application image."""

import argparse
import hashlib
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path
from urllib.parse import urlsplit

from dotenv import dotenv_values
from ota_deploy import image_version, version_tuple

ROOT = Path(__file__).resolve().parents[1]
SECRETS = ("OTA_MQTT_PASSWORD", "OTA_KEY_PASSPHRASE")



def read_config(root):
    """Load only configuration data; never execute dotenv as a shell script."""
    values = {}
    for path in (root / ".env", root / ".env.ota"):
        if path.exists():
            parsed = dotenv_values(path, interpolate=False)
            if path.name == ".env.ota" or any(parsed.get(key) for key in SECRETS):
                if os.name == "posix" and stat.S_IMODE(path.stat().st_mode) & 0o077:
                    raise ValueError(f"Restrict permissions first: chmod 600 {path.name}")
            values.update({k: v for k, v in parsed.items() if v is not None})
    values.update(os.environ)
    return values


def broker_host(value):
    """Normalize firmware's MQTT_BROKER to a hostname for Paho MQTT."""
    uri = urlsplit(value if "://" in value else "mqtts://" + value)
    if (uri.scheme != "mqtts" or not uri.hostname or uri.username or uri.password
            or uri.port not in (None, 8883) or uri.path not in ("", "/")
            or uri.query or uri.fragment):
        raise ValueError("MQTT broker must be a TLS hostname on port 8883")
    return uri.hostname


def resolve_settings(config):
    broker = broker_host(config.get("OTA_MQTT_BROKER") or config.get("MQTT_BROKER", ""))
    topic = config.get("OTA_MQTT_TOPIC") or config.get("MQTT_TOPIC")
    if not topic:
        robot = config.get("MQTT_USER")
        if not robot:
            raise ValueError("Set MQTT_USER or MQTT_TOPIC in .env")
        topic = "roomba/" + robot
    if (any(not part for part in topic.split("/")) or
            re.search(r"[+#\x00-\x20]", topic) or len(topic.encode()) > 148):
        raise ValueError("Invalid MQTT base topic")
    key = ROOT / config.get("OTA_PRIVATE_KEY", "ota-private.pem")
    ca = ROOT / config["OTA_CA_CERT"] if config.get("OTA_CA_CERT") else None
    if not key.is_file():
        raise ValueError("OTA private key file not found; set OTA_PRIVATE_KEY")
    if os.name == "posix" and stat.S_IMODE(key.stat().st_mode) & 0o077:
        raise ValueError("Restrict OTA private key permissions with chmod 600")
    if ca and not ca.is_file():
        raise ValueError("OTA_CA_CERT must point to a PEM CA file")
    if not config.get("OTA_MQTT_PASSWORD"):
        raise ValueError("Set OTA_MQTT_PASSWORD in .env.ota or environment")
    return broker, topic, config.get("OTA_MQTT_USER") or "ota-deployer", key, ca


def bump_patch(path):
    """Increment only the package's numeric patch version, preserving formatting."""
    original = path.read_text()
    current = tomllib.loads(original)["package"]["version"]
    major, minor, patch = version_tuple(current)
    updated = f"{major}.{minor}.{patch + 1}"
    version_tuple(updated)
    section = re.search(r"(?m)^\[package\][ \t]*\n(?P<body>.*?)(?=^\[|\Z)", original, re.S | re.M)
    if section is None:
        raise ValueError("Cargo.toml has no package section")
    body, count = re.subn(
        r'(?m)^(version[ \t]*=[ \t]*")' + re.escape(current) + r'(".*)$',
        lambda m: m[1] + updated + m[2], section["body"],
    )
    if count != 1:
        raise ValueError("Could not identify a unique package version")
    path.write_text(original[:section.start("body")] + body + original[section.end("body"):])
    return updated


def archive(image, directory):
    """Archive exact binaries by version and hash, without overwriting old builds."""
    data = image.read_bytes()
    version = image_version(data)
    digest = hashlib.sha256(data).hexdigest()
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    if os.name == "posix" and stat.S_IMODE(directory.stat().st_mode) & 0o077:
        raise ValueError("Restrict firmware archive permissions with chmod 700 .ota-artifacts")
    output = directory / f"dcleaning-{version}-{digest}.bin"
    if output.exists():
        if output.read_bytes() != data:
            raise ValueError("Existing archived binary does not match its hash")
    else:
        with output.open("xb") as handle:
            handle.write(data)
    return output, version


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bump-patch", action="store_true", help="Increment Cargo package patch version before building")
    parser.add_argument("--build-only", action="store_true", help="Build and archive without contacting the robot")
    args = parser.parse_args()
    os.umask(0o077)
    config = read_config(ROOT)
    settings = None if args.build_only else resolve_settings(config)
    for executable in ("cargo", "espflash"):
        if shutil.which(executable) is None:
            raise ValueError(f"{executable} not found in PATH")

    # Do not pass deployment secrets to Cargo or espflash.
    build_env = {k: v for k, v in os.environ.items() if not k.startswith("OTA_")}
    if "OTA_PUBLIC_KEY" in os.environ:
        build_env["OTA_PUBLIC_KEY"] = os.environ["OTA_PUBLIC_KEY"]
    if args.bump_patch:
        print(f"Cargo version: {bump_patch(ROOT / 'Cargo.toml')}", flush=True)
    print("Building release firmware...", flush=True)
    with tempfile.TemporaryDirectory(prefix="dcleaning-ota-") as temporary:
        temp = Path(temporary)
        # Cargo JSON artifact messages locate the actual ELF even if the target
        # directory is customized. Never upload a stale pre-existing ELF.
        import json
        artifact = None
        process = subprocess.Popen(
            ["cargo", "build", "--release", "--target", "xtensa-esp32s3-none-elf",
             "--bin", "dcleaning", "--message-format=json-render-diagnostics"],
            cwd=ROOT, env=build_env, stdout=subprocess.PIPE, text=True,
        )
        assert process.stdout is not None
        for line in process.stdout:
            try:
                message = json.loads(line)
            except ValueError:
                continue
            if (message.get("reason") == "compiler-artifact"
                    and message.get("target", {}).get("name") == "dcleaning"
                    and "bin" in message["target"].get("kind", [])
                    and message.get("executable")):
                artifact = Path(message["executable"])
        if process.wait() != 0 or artifact is None or not artifact.is_file():
            raise RuntimeError("Cargo build failed or produced no dcleaning ELF")
        image = temp / "firmware.bin"
        subprocess.run(
            ["espflash", "save-image", "--chip", "esp32s3", "--flash-size",
             "16mb", str(artifact), str(image)], cwd=ROOT, env=build_env, check=True,
        )
        saved, version = archive(image, ROOT / ".ota-artifacts")
        # Replace firmware.bin only after validating the exported image.
        fd, name = tempfile.mkstemp(prefix=".firmware-", dir=ROOT)
        try:
            with os.fdopen(fd, "wb") as handle:
                handle.write(image.read_bytes())
            os.replace(name, ROOT / "firmware.bin")
        finally:
            Path(name).unlink(missing_ok=True)
    print(f"Archived {saved.relative_to(ROOT)}", flush=True)
    if args.build_only:
        return
    broker, topic, user, key, ca = settings
    command = [sys.executable, str(ROOT / "scripts/ota_deploy.py"), str(saved),
               "--broker", broker, "--topic", topic, "--user", user, "--key", str(key),
               "--non-interactive"]
    if ca:
        command.extend(["--ca", str(ca)])
    deploy_env = os.environ.copy()
    for secret in SECRETS:
        if secret in config:
            deploy_env[secret] = config[secret]
    subprocess.run(command, cwd=ROOT, env=deploy_env, check=True)
    print(f"Release {version} deployed successfully.", flush=True)


if __name__ == "__main__":
    try:
        run()
    except (ValueError, OSError, RuntimeError, subprocess.CalledProcessError) as error:
        print(f"OTA release failed: {error}", file=sys.stderr)
        sys.exit(1)
