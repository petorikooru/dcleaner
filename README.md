# D'Cleaner

> [!WARNING]
> Roomba, but scuffed.

Robot vacuum firmware: Rust and Embassy on an ESP32-S3, with an Arduino Uno
driving the wheels.

![Roomba D:](./assets/preview.png)

> [!CAUTION]
> Pickup protection is currently off (`TEST_DISABLE_IMU_LIFT_INTERLOCK = true`,
> no wheel switches) while manual drive, cleaning and bench tests are enabled.
> Keep a physical power cutoff within reach. See [operation](docs/OPERATION.md).

## Documentation

| Document | Contents |
| --- | --- |
| [Getting started](docs/GETTING-STARTED.md) | Toolchain, configuration, build, flash, tests |
| [Hardware](docs/HARDWARE.md) | Parts, pinout, Uno bridge, battery divider |
| [Operation](docs/OPERATION.md) | Status LED, Wi-Fi setup, driving, cleaning, safety |
| [MQTT](docs/MQTT.md) | Topics and commands |
| [OTA](docs/OTA.md) | Signed updates over MQTT |
| [Architecture](docs/ARCHITECTURE.md) | Source layout and task ownership |
| [RTOS](docs/RTOS.md), [timing](docs/TIMING.md) | Synchronization and timing budgets |
| [CAD](docs/CAD.md), [mechanical notes](docs/MECHANICAL.md) | Enclosure |

AI agents: read [AGENTS.md](AGENTS.md).
