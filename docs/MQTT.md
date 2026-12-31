# MQTT interface

MQTT v5 over TLS on port 8883. The certificate chain and host name are verified;
**expiry dates are not**, because the robot has no trusted clock.

## Topics

Relative to the base (`MQTT_TOPIC`, default `roomba/<MQTT_USER>`):

| Suffix | Direction | QoS | Retained |
| --- | --- | --- | --- |
| `cmd` | to robot | 1 | no (retained commands are ignored) |
| `event` | from robot | 1 | no |
| `status` | from robot | 1 | yes, every 5 s (1 s while moving) |
| `telemetry` | from robot | 0 | no, every 2 s |
| `availability` | from robot | 1 | yes, also the Last Will |
| `ota/chunk` | to robot | 1 | no |
| `ota/ack` | from robot | 1 | no |

## Commands

One JSON object of at most 512 bytes, with a `command_id` of 1 to 48 letters,
digits, `_` or `-`. Use a new ID each time. Replies arrive on `event`; an
accepted reply means admitted, not physically done.

| Command | Effect |
| --- | --- |
| `STOP` | Stop all outputs and cancel any session |
| `READY_CHECK` | Report why cleaning can or cannot start |
| `CLEAN_PREPARE`, `CLEAN_TEST` | Start cleaning |
| `CLEAN_PAUSE` | Pause cleaning |
| `CLEAN_RESUME_PREPARE`, `CLEAN_RESUME` | Resume |
| `MANUAL_PREPARE`, `MANUAL_START`, `MANUAL_RENEW` | Hold-to-drive |
| `ACTUATOR_PREPARE`, `ACTUATOR_TEST` | Bench pulse |
| `REBOOT_PREPARE`, `REBOOT` | Reboot when idle |
| `OTA_PREPARE`, `OTA_UPDATE` | See [OTA](OTA.md) |

`START`, `PAUSE` and `RESUME` are rejected until a trusted clock exists.

### Challenges

Motion and reboot commands take two steps: send the prepare command, read the
`nonce` from the reply, then send it with the action. A nonce works once and
expires after 10 s (2 s for manual drive).

```mermaid
sequenceDiagram
    participant A as App
    participant B as Broker
    participant R as Robot
    A->>B: prepare command on cmd
    B->>R: deliver
    R-->>A: challenge with nonce on event
    A->>R: action command with nonce
    alt nonce valid and robot ready
        R-->>A: accepted
    else expired, reused or not ready
        R-->>A: rejected
    end
```

```json
{"command":"CLEAN_PREPARE","command_id":"c1"}
{"command":"CLEAN_TEST","command_id":"c2","nonce":"<nonce>"}
```

```json
{"command":"ACTUATOR_TEST","command_id":"b2","nonce":"<nonce>","left":55,"right":55,"blower":false,"duration_ms":500}
```

Bench pulses last at most 5 s with 500 ms between runs.

```json
{"command":"MANUAL_START","command_id":"m2","nonce":"<nonce>","direction":"FORWARD","duty":55}
```

`direction` is `FORWARD`, `BACKWARD`, `LEFT` or `RIGHT`. The lease lasts 750 ms.
Each accepted reply carries a new nonce for the next `MANUAL_RENEW`, which must
repeat the same direction and duty. To change either, send `STOP` and prepare
again. Stop on release, rejection, a missing reply or disconnect.

## Status and telemetry

`status` carries the state, reason, firmware version, `boot_id`, uptime,
actuator commands, navigation and lift state, `ota_ready` and `capabilities`.
Readiness flags are snapshots. Commanded duties are not measured motion.

`telemetry` carries range, heading, acceleration, gyro, temperature, pressure,
battery voltage and per-sensor health. Missing or stale values are `null`.
There is no position odometry.

## Broker access

Give each robot its own account:

```text
user machine_01
topic read roomba/machine_01/cmd
topic read roomba/machine_01/ota/chunk
topic write roomba/machine_01/ota/ack
topic write roomba/machine_01/status
topic write roomba/machine_01/event
topic write roomba/machine_01/telemetry
topic write roomba/machine_01/availability
```

Allow packets of at least 8192 bytes and disable anonymous access.
