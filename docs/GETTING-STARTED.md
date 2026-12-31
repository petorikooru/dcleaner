# Getting started

## Toolchain

The ESP32-S3 needs the Espressif Xtensa toolchain. Stable Rust alone cannot
build the firmware.

```sh
cargo install espup --locked
espup install
cargo install espflash --locked
```

On Linux and macOS, source the script that espup generates (normally
`$HOME/export-esp.sh`). See the [Espressif Rust book](https://docs.espressif.com/projects/rust/book/).

## Configuration

Copy `.env.example` to `.env` and fill it in. `build.rs` loads it, and
environment variables override it. Credentials are compiled into the firmware,
so treat binaries as secrets.

| Key | Purpose |
| --- | --- |
| `WIFI_SSID`, `WIFI_PASSWORD` | First-boot network |
| `WIFI_SETUP_PASSWORD` | Setup hotspot password, 8 to 63 characters. Setup is disabled without it. |
| `MQTT_BROKER`, `MQTT_USER`, `MQTT_PASSWORD` | Broker (TLS, port 8883) |
| `MQTT_CA_CERT` | Path to the broker's root CA in DER format |
| `MQTT_TOPIC` | Topic base, default `roomba/<MQTT_USER>` |
| `OTA_PUBLIC_KEY` | Ed25519 public key, 64 hex characters. See [OTA](OTA.md). |

To convert a PEM root certificate:

```sh
mkdir -p certs
openssl x509 -in root.pem -outform DER -out certs/mqtt-root.der
```

## Build and flash

Upload `arduino/MotorBridge/MotorBridge.ino` to the Uno first and read
[Hardware](HARDWARE.md) before connecting anything.

```sh
cargo build --release
cargo run --release      # flash and monitor, 115200 baud
```

If flashing fails, hold BOOT, press and release RESET, release BOOT and retry.

`cargo run` does not install the OTA partition layout. For a board that will
receive OTA updates, do the first flash as described in [OTA](OTA.md).

## Checks

```sh
cargo fmt --check
cargo clippy
cargo +stable test --lib --target x86_64-unknown-linux-gnu
```

Adjust the host triple for your machine (`rustc +stable -vV`). The tests cover
the hardware-independent code in `src/domain/`, `src/fsm/` and
`src/application/`.
