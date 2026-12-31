# How the firmware coordinates work

## Execution and ownership

The binary starts under esp-rtos. Hardware initialization starts the RTOS
timer and uses an Embassy Spawner for long-lived tasks. Each future owns
its peripheral or a controlled handle. Spawning does not give each future
a dedicated thread. Keep each poll bounded so that network or sensor work
cannot monopolize the executor. The pure library FSMs consume events and
produce decisions without owning GPIO or waiting for hardware.

| Primitive | Location | Why it is used |
| --- | --- | --- |
| Async mutex | src/sensors/bus.rs | I²C0 devices await exclusive access for one transaction. Timeout wraps both acquisition and transfer. The guard drops before sensor conversion delays. |
| Blocking mutex and RefCell | src/actuators/control.rs, src/lift/mod.rs, src/sensors/mod.rs | CriticalSectionRawMutex protects short updates of the current lease, lift report and timestamped samples. Copy state out before awaiting. RefCell checks borrowing and does not itself synchronize tasks. |
| Signal | src/system/supervisor.rs | LED, Wi-Fi and MQTT health are latest-value notifications. A newer unread update can replace an older one. |
| Channel | src/ota/mod.rs | REQUEST and RESPONSE each hold two entries. A full queue applies backpressure. The OTA task owns flash after boot, serializing setup saves and firmware operations. |
| Completion signal | src/network/provision/mod.rs | The single setup handler resets SAVE_RESULT, enqueues WifiSave and waits for a result. Concurrent callers would need correlated replies. |
| Atomic values | src/config/sensors.rs, src/network/provision/mod.rs | A boot-selected bit mask and setup-active flag are shared without borrowing a peripheral. Atomics alone cannot protect a compound lease transition. |
| StaticCell | src/sensors/mod.rs | Initializes the shared I²C0 bus once with static lifetime. Its inner mutex provides exclusion. |
| Ticker, Timer, with_timeout | src/lift/mod.rs, src/actuators/motor_driver.rs, src/sensors/bus.rs | A ticker targets recurring instants. A timer adds delay after work. A timeout bounds cooperative waiting and requires cancellation-safe operations. |

## How tasks share data

```mermaid
flowchart LR
    bus["I2C0 sensor tasks"] -->|async mutex| i2c[("I2C bus")]
    bus -->|blocking mutex| samples[("Latest samples")]
    samples --> nav["Navigation"]
    samples --> lift["Lift monitor"]
    samples --> motor["Motor link"]
    lift -->|blocking mutex| report[("Lift report")]
    report --> lease
    nav -->|blocking mutex| lease[("Current lease")]
    mqtt["MQTT"] -->|blocking mutex| lease
    lease --> motor
    lease --> blower["Blower"]
    mqtt -->|channel REQUEST| ota["OTA"]
    ota -->|channel RESPONSE| mqtt
    health["LED, Wi-Fi, MQTT"] -->|signals| sup["Supervisor"]
    sup -->|signal| led["LED task"]
```

## Semaphores and queues

A counting semaphore grants up to N simultaneous permits, for example for
a pool of identical buffers. These paths do not use an explicit counting
semaphore. I²C0 needs one owner with mutable access to the bus object, so
a mutex fits. The OTA channel transports ordered payloads and limits queue
depth. A Signal carries one latest value and cannot count repeated events.
Do not use it to count wheel pulses or preserve every command.

## From command to output

1. MQTT validates the command and challenge. The control layer checks
   current interlocks and publishes a bounded lease under its short lock.
2. Motor and blower tasks read the lease independently. The motor task
   owns I²C1 exclusively. It sends a sequence and deadline, verifies the
   echo and publishes a range only in HC mode.
3. On the Uno, Wire callbacks run in interrupt context. INT1 timestamps
   echo edges. The main loop uses AVR atomic blocks around shared multi-byte
   values. Volatile alone cannot prevent a torn 32-bit read on an 8-bit CPU.
4. A stop or expired lease removes authority. An invalid link reply raises
   a fault until good STOP echoes return. Sensor timeouts invalidate data instead of inventing a clear path.
   Verify the physical cutoff separately. See [timing](TIMING.md).
