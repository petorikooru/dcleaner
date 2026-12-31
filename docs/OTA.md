# OTA updates

Signed images travel over the existing MQTT connection into the inactive 6 MiB
slot. The robot checks the Ed25519 signature, version and a SHA-256 read-back
before switching. STOP or a 30 s timeout cancels a transfer.

## One-time setup

**Changing partitions can erase data. Back up first.**

1. Create a signing key. Never commit or embed the private key.

   ```sh
   umask 077
   openssl genpkey -algorithm ED25519 -aes-256-cbc -out ota-private.pem
   openssl pkey -in ota-private.pem -pubout -outform DER | tail -c 32 | xxd -p -c 32
   ```

2. Put the 64 hex characters in `.env` as `OTA_PUBLIC_KEY`.
3. Build an ESP-IDF bootloader for ESP32-S3 with
   `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE=y`, 16 MB flash and the partition
   table at `0x8000`. The espflash bootloader may not support rollback.
4. Flash over USB:

   ```sh
   cargo build --release
   espflash flash --flash-size 16mb --partition-table partitions.csv \
     --bootloader path/to/bootloader.bin --monitor \
     target/xtensa-esp32s3-none-elf/release/dcleaning
   ```

   On a board with old OTA data, erase `otadata` (`0xd000`, length `0x2000`)
   first.
5. Confirm that `status` reports `"ota_ready":true`.

The deployer account needs write access to `cmd` and `ota/chunk`, and read access
to `ota/ack` and `status`.

## Release

Set up once (Python 3.11 or newer):

```sh
python3 -m venv .ota-venv
.ota-venv/bin/pip install -r scripts/requirements-ota.txt
cp .env.ota.example .env.ota   # then edit it
chmod 600 .env.ota ota-private.pem
```

For each version:

```sh
.ota-venv/bin/python scripts/ota_release.py --bump-patch
```

This bumps the version, builds, exports an app-only image, archives it in
`.ota-artifacts/` and deploys it. `--build-only` skips deployment. To deploy an
image by hand, use `scripts/ota_deploy.py` (see `--help`).

Images contain credentials; do not publish them.

## Transfer

```mermaid
sequenceDiagram
    participant D as Deployer
    participant R as Robot
    participant F as Inactive slot
    D->>R: OTA_PREPARE
    R-->>D: OTA_CHALLENGE (nonce, chunk size, window)
    D->>R: OTA_UPDATE (signed manifest)
    R-->>D: OTA_STARTED
    loop until the whole image is sent
        D->>R: up to 8 chunks of 4 KiB
        R->>F: write each chunk
        R-->>D: acknowledge next offset
    end
    R->>F: read back and check SHA-256
    R-->>D: OTA_REBOOTING
    R->>R: reboot into the new slot
```

## Rollback

A new image that does not become healthy (LED, Wi-Fi and MQTT) within 90 seconds
is rejected. Recovering from an early crash or hang needs the rollback-enabled
bootloader. Secure boot and flash encryption are not used.

## Delta updates

Not supported. `scripts/ota_delta_estimate.py old.bin new.bin` only estimates how
much two images share.

```mermaid
flowchart TD
    boot["Boot new image"] --> ok{"LED, Wi-Fi and MQTT healthy within 90 s?"}
    ok -->|yes| keep["Confirm image"]
    ok -->|no| back["Reject and reboot into previous image"]
```
