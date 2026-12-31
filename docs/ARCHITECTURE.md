# Architecture

## Overview

```mermaid
flowchart LR
    app["MQTT client"] <-->|TLS| broker["Broker"]
    broker <--> mqtt
    subgraph esp["ESP32-S3"]
        mqtt["MQTT task"] --> control["Lease control"]
        nav["Navigation"] --> control
        portal["Setup portal"] --> control
        sensors["Sensor tasks"] --> nav
        sensors --> control
        lift["Lift monitor"] --> control
        control --> motor["Motor link task"]
        control --> blower["Blower task"]
        mqtt <--> ota["OTA task"]
        ota --> flash[("Flash")]
    end
    motor <-->|I2C| uno["Arduino Uno"]
    uno --> wheels["DRV8833 and wheels"]
    sonar["HC-SR04"] --> uno
    blower --> fan["Fan"]
```

## Source layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | Firmware entry point: initialization and task spawning |
| `src/lib.rs` | Host-testable library root |
| `src/config/` | Pins, limits and timing |
| `src/fsm/` | Pure state machines |
| `src/domain/` | Coverage planner, steering, sensor maths, data formats |
| `src/application/` | Command admission and replay protection |
| `src/actuators/` | Lease control, motor link, blower, LED |
| `src/sensors/` | Range, IMU, barometer, battery |
| `src/lift/` | Lift and tilt interlock |
| `src/navigation/` | Cleaning task |
| `src/network/` | Wi-Fi, MQTT, TLS, setup portal |
| `src/ota/` | Update task and flash writer |
| `src/system/` | Health supervisor |

## Rules

- Each peripheral has one owning task. Pins are assigned once, in
  `src/config/hardware.rs`.
- Network code never drives an output. It asks `actuators/control.rs` for a
  lease, which the motor and blower tasks read.
- A lease always expires. Losing a link or a task therefore stops motion.
- The OTA task is the only flash writer after boot.

## Adding a component

Put it under `src/sensors/`, `src/actuators/` or `src/network/`, give it a task
only if it needs independent scheduling, allocate its pins in
`src/config/hardware.rs`, and report health to the supervisor. Keep pure logic
in `src/fsm/` or `src/domain/` so it can be tested on the host.
