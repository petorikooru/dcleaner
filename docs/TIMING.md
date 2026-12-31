# Task timing and measurement

These values are design settings in milliseconds unless marked otherwise.
They are not measured worst-case execution times. The ESP runs Embassy
futures on esp-rtos. A task runs until its future returns Pending or ends.
An immediately ready await may continue in the same poll. A timer makes
a task eligible to run, and scheduler delay, interrupts, bus contention
and other work can postpone execution. The Uno runs a separate loop and ISRs.

| Owner | Setting | Operational consequence |
| --- | --- | --- |
| Lift monitor | 10 ms ticker, 50 ms maximum age | A stale report blocks motion. A gap resets the lift FSM. Settling takes 1000 ms when enforced. |
| Navigation | 20 ms tick, 100 ms lease | Five nominal ticks per lease. Turn timeout 4 s, sweep timeout 15 s, session limit 60 s. |
| Manual drive | 2 s challenge, 750 ms command lease | Renew before expiry. The motor controller also checks live range and battery. |
| Motor I²C1 | 30 ms transfer timeout, 10 ms sleep after success, 100 ms after failure | The loop interval includes transaction time. It caps Uno authority at 75 ms and subtracts 9 ms from remaining ESP lease time before transmission. |
| Uno | 70 ms sonar trigger, 10 µs trigger high, 30 ms echo limit | INT1 captures edges. Age over 150 ms is rejected. Watchdog nominally 250 ms. |
| Blower | 10 ms sleep between polls | Output change waits for the task to run. Motor and blower use the same lease. |
| Bench | 500 ms cooldown, 5000 ms maximum pulse | Wait for idle and cooldown after stopping before the next pulse. |
| I²C0 | 100 ms per transaction including lock acquisition | A slow peripheral can delay peers. Recovery retry is 1000 ms. |
| MPU6050 | 20 ms delay, 100 samples for calibration | Allow roughly 2 s plus initialization and bus time. Snapshot expires after 100 ms. |
| VL53L1X | 100 ms budget, 150 ms configured period | Initialization timeout 3 s. Range timeout and snapshot age limit are 450 ms. |
| BMP280 and battery | 1000 ms each | Snapshot limit 3000 ms. Battery uses 16 samples per reading. |
| Supervisor | 200 ms indicator poll setting, 10 s sensor grace | Missing startup data eventually degrades health. Disabled optional sensors are excluded. |
| Setup | 20 s HTTP request timeout | Flash queue send and save acknowledgment each have a 5 s limit. |

## Motor link cycle

```mermaid
sequenceDiagram
    participant C as Lease control
    participant M as Motor task (ESP)
    participant U as Uno
    participant W as Wheels
    loop about every 12 ms
        M->>C: read current lease
        C-->>M: duties and time left
        M->>U: 6-byte frame, lifetime at most 75 ms
        U->>W: set PWM
        U-->>M: echo, plus range in sonar mode
        Note over M: check echo and CRC, then sleep 10 ms
    end
```

## When the link drops

```mermaid
sequenceDiagram
    participant M as Motor task (ESP)
    participant U as Uno
    M-xU: frame lost
    Note over M: 30 ms transfer timeout, raise fault, revoke lease
    Note over U: lifetime runs out (75 ms or less), wheels stop
    loop retry, 100 ms after each failure
        M->>U: STOP frame
    end
    U-->>M: good echo, 5 in a row
    Note over M: fault clears, a new command is needed to move
```

## Manual drive lease

```mermaid
sequenceDiagram
    participant A as App
    participant R as Robot
    A->>R: MANUAL_PREPARE
    R-->>A: nonce, valid 2 s
    A->>R: MANUAL_START
    R-->>A: accepted, new nonce
    Note over R: lease 750 ms
    A->>R: MANUAL_RENEW
    R-->>A: accepted, new nonce
    Note over R: lease restarts at 750 ms
    Note over A: button released or network lost
    Note over R: no renewal, lease expires, motors stop
```

## Sonar cycle

```mermaid
sequenceDiagram
    participant U as Uno
    participant S as HC-SR04
    loop every 70 ms
        U->>S: 10 us trigger pulse
        alt echo within 30 ms
            S-->>U: echo pulse, width gives range
        else no echo
            Note over U: range marked invalid
        end
    end
```

## Worked bus budget

At 100 kHz the six-byte write and ten-byte read plus two address bytes
require 18 × 9 clocks, about 1.62 ms before START/STOP, clock stretching,
driver and ISR latency. The six-byte read takes about 1.26 ms. With HC
selected, the earliest typical refresh interval is therefore around
11.62 ms plus software overhead. The 30 ms timeout is not a hard real-time
guarantee. An executor stall can delay timeout handling. The Uno independently
checks expiry in loop and on Wire activity. Physical coast time is separate.

## Verify on the actual boards

1. Isolate motor power. Probe SCL, TRIG, ECHO and motor PWM with a logic
   analyzer. Measure request-to-reply time and gaps between valid frames.
2. Log monotonic time at expected wake, actual poll, before and after
   each bus operation, and at output change. Buffer records outside ISRs.
   Calculate wake latency as actual minus expected, and jitter as the
   observed start interval minus its nominal value. Wall time across an
   await includes suspension. Measure CPU work between suspension points.
3. Collect at least 1000 cycles under Wi-Fi reconnect, concurrent sensor
   load and missing echo. Report median, p99, maximum and missed deadlines.
   Check that motor replies finish within 30 ms and have margin to the
   actual transmitted lease, which may be much shorter than 75 ms.
4. Disconnect I²C1 during a bounded test. Verify Uno PWM falls on expiry,
   ESP raises the fault, recovers after reconnect, and no stale range authorizes motion. Check
   missing echo with the link intact separately. Record results per build.

Source settings live in src/config/{actuators,drive,lift,navigation,sensors,
system}.rs. Review driver waits in src/actuators, src/sensors and the Uno
sketch whenever changing these values.
