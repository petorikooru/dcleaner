# Operation

## Safety

This robot is not safety rated. It has one forward range sensor and no cliff,
side or rear sensing. Test with the wheels off the floor first, then in a flat,
enclosed, supervised area with a physical power cutoff. MQTT `STOP` needs a live
connection and is not an emergency stop.

Current build settings:

| Setting | Value | File in `src/config/` |
| --- | --- | --- |
| `BENCH_ENABLED` | true | `actuators.rs` |
| Manual `ENABLED`, reverse, turns | true | `drive.rs` |
| Cleaning `ENABLED`, blower | true | `navigation.rs` |
| `TEST_DISABLE_IMU_LIFT_INTERLOCK` | **true** | `lift.rs` |
| `WHEEL_SWITCHES_ENABLED` | false | `lift.rs` |

With the last two as shown, nothing detects that the robot has been picked up.

## Status LED

| Color | Meaning |
| --- | --- |
| White | Booting |
| Amber | Waiting for network or sensors |
| Cyan | Wi-Fi setup hotspot |
| Blue | Running normally |
| Purple | OTA update in progress |
| Red | Network, sensor, actuator or update fault |

## Wi-Fi setup

1. Let the robot run for at least 6 seconds.
2. Press RESET three times, leaving 1 to 2 seconds between presses.
3. When the LED turns cyan, join `dcleaner-XXXX` with `WIFI_SETUP_PASSWORD`.
4. Open `http://192.168.4.1/` if the portal does not appear.
5. Pick a 2.4 GHz WPA2 network, or type a hidden one, and save.

```mermaid
flowchart TD
    boot["Boot"] --> gesture{"Three quick resets or no saved network?"}
    gesture -->|no| station["Join saved network"]
    gesture -->|yes| setup["Setup hotspot, LED cyan"]
    setup -->|save| trial{"Connects and gets an address?"}
    trial -->|yes| station
    trial -->|no| setup
```

The new network replaces the old one only after it connects and gets an address.
Otherwise the hotspot returns. Credentials are stored unencrypted in flash.

The portal also selects the sensor set, runs bounded motor and blower tests, and
links to read-only diagnostics at `/diagnostics`. Its bench tests ignore the
lift interlock and `BENCH_ENABLED`, so lift the wheels first.

## Manual drive

Hold-to-drive over MQTT (see [MQTT](MQTT.md)). It needs a range of at least
120 mm (the hard stop; `MIN_RANGE_MM = 50` in `drive.rs` has no effect below it), valid heading (if the IMU is enabled), at least 13.2 V and no fault. The
blower stays off. Duty requests below 50% are raised to 50%; the maximum is 60%.

With the IMU on, straight driving holds the starting heading and turns regulate
the turn rate. There are no wheel encoders, so ground speed is not controlled.

To tune, check that a clockwise turn reduces yaw (`RIGHT_YAW_SIGN = -1.0`) and
that both wheels run the right way, then adjust the `HEADING` and `RATE` gains in
`src/domain/steering.rs`.

## Cleaning

A supervised serpentine sweep: drive until an obstacle, turn 90°, shift one lane,
turn 90° again and sweep back, alternating right and left. This is not full
coverage planning; the idea follows the
[boustrophedon decomposition](https://publications.ri.cmu.edu/coverage-path-planning-the-boustrophedon-decomposition)
paper.

| Setting | Value |
| --- | --- |
| Forward, turn duty | 55%, 52% (must stay within 50 to 60%) |
| Wall threshold, hard stop | 350 mm, 120 mm |
| Lane shift | 300 ms (time, not distance) |
| Session, sweep, turn limits | 60 s, 15 s, 4 s |

```mermaid
stateDiagram-v2
    [*] --> Settle
    Settle --> Sweep
    Sweep --> Settle: obstacle
    Settle --> TurnOut
    TurnOut --> Settle: heading reached
    Settle --> Shift
    Shift --> Settle: time elapsed
    Settle --> TurnIn
    TurnIn --> Settle: heading reached
    Sweep --> Finished: limit
    Shift --> Finished: blocked
    Sweep --> Fault: sensor or interlock
    TurnOut --> Fault: timeout or overshoot
    TurnIn --> Fault: timeout or overshoot
```

A session ends on lost broker traffic, low battery, missing range or heading,
heading drift over 25°, or an actuator fault. A lift trip or `CLEAN_PAUSE` pauses
it instead; resuming starts a new sweep from the current heading within the
original 60 seconds.

## Lift protection

```mermaid
stateDiagram-v2
    [*] --> Blocked
    Blocked --> Settling: level and contacts closed
    Settling --> Blocked: unsafe reading
    Settling --> Allowed: still for 1 s
    Allowed --> Blocked: lift, tilt or stale data
```

When enforced, tilt over 20°, acceleration outside 0.75 to 1.25 g, fast roll or
pitch, missing IMU data or an open wheel switch blocks motion until one second of
level, still readings. An IMU alone cannot detect a gentle, level lift.
Automatic resume requires wheel switches and `AUTO_RESUME_WITH_SWITCHES`.
