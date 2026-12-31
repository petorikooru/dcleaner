# Hardware

> [!IMPORTANT]
> `hardware/pcb/` predates the Uno bridge: it shows motor driver nets
> (`IN1` to `IN4`) and different divider resistors from the firmware. Check
> wiring against this page and the source before powering the board.

## Parts

- YD ESP32-S3 (16 MB flash) and Arduino Uno R3
- DRV8833 motor driver and two 5 V geared motors
- 12 V centrifugal blower, switched by an AO3400 N-MOSFET
- HC-SR04 sonar (default) or VL53L1X time-of-flight sensor
- MPU6050 IMU; BMP280 barometer (optional)
- Two wheel-drop switches (optional)
- 4S Li-ion pack with BMS, 12 V and 5 V buck converters, 12 V PD decoy

## Wiring

```mermaid
flowchart LR
    subgraph esp["ESP32-S3"]
        i2c0["GPIO14, 13"]
        i2c1["GPIO21, 38"]
        adc["GPIO4"]
        gate["GPIO5"]
    end
    i2c0 --- sens["IMU, ToF, barometer"]
    i2c1 --- shift["Level translator"] --- uno["Uno A4, A5"]
    adc --- div["Divider"] --- pack["4S pack"]
    gate --- fet["AO3400"] --- fan["Fan"]
    uno --- drv["DRV8833"] --- motors["Wheels"]
    uno --- sonar["HC-SR04"]
```

## ESP32-S3 pins

| GPIO | Function |
| --- | --- |
| 14, 13 | Sensor I2C SDA, SCL |
| 21, 38 | Uno link I2C SDA, SCL |
| 4 | Battery divider (ADC1) |
| 5 | Blower MOSFET gate, active high |
| 6, 7 | Left, right wheel switch (only if enabled) |
| 48 | Status LED (WS2812) |

To change them, edit `board_pins!` in `src/config/hardware.rs`.

## Uno bridge

| Uno pin | Connection |
| --- | --- |
| A4, A5 | SDA, SCL from the ESP through a level translator |
| D9, D10 | DRV8833 AIN1, AIN2 |
| D5, D6 | DRV8833 BIN1, BIN2 |
| D8 | Driven high; use it for the DRV8833 sleep/standby input |
| D4 | HC-SR04 TRIG |
| D3 | HC-SR04 ECHO |

- Use a bidirectional open-drain level translator with separate 3.3 V and 5 V
  pull-ups. Never put 5 V on an ESP pin, including the sonar echo.
- Connect all grounds. Fit pull-downs on the driver inputs and the blower gate,
  an independent motor power cutoff and a suitably rated motor supply.
- There is no motor fault or speed feedback. PWM is `analogWrite`, about 490 Hz.
- The wheels need at least 50% duty to turn.

### Link protocol

I2C at 100 kHz, address `0x2A`. Each write is six bytes: type (`0xD3` fixed duty,
`0xD4` steering), sequence, left duty, right duty (signed percent), lifetime in
ms, CRC-8 (polynomial `0x07`, initial value 0). The Uno echoes accepted frames.
In sonar mode the reply is ten bytes: the echo, range in mm (little endian), age
in ms (255 is invalid) and a CRC-8 over the first nine bytes.

`0xD4` duties are limited to 60% and may change by 2 points per frame. Neither
type can reverse a wheel without a stop. Motor authority lasts at most 75 ms and
the Uno watchdog is 250 ms. A link failure raises a fault, which clears after
five good replies; the stopped command is not resumed. If it never clears,
isolate motor power and check the wiring.

## Sensors

The sensor set is chosen on the setup page; defaults are in
`src/config/sensors.rs` (sonar and IMU on, barometer off). The sensor I2C bus
runs at 100 kHz with 3.3 V pull-ups. Addresses: VL53L1X `0x29`, MPU6050 `0x68`
or `0x69`, BMP280 `0x76` or `0x77`.

The IMU calibrates at startup, so keep the robot still and level for about two
seconds. Yaw is relative, integrated from the gyro, and drifts.

## Battery divider

The firmware assumes **100 kΩ** from pack positive to GPIO4 and **20 kΩ** from
GPIO4 to ground, giving 2.8 V at 16.8 V, with 11 dB ADC attenuation.

> [!CAUTION]
> The schematic shows 120 kΩ and 20 kΩ, and older documentation said 47 kΩ and
> 3.9 kΩ. Measure what is fitted and set `BATTERY_R_TOP_OHM` and
> `BATTERY_R_BOTTOM_OHM` to match. Wrong values give wrong voltages, which
> breaks the 13.2 V low-battery guard.

Check the divider output with a multimeter before connecting GPIO4, then trim
`BATTERY_GAIN` and `BATTERY_OFFSET_V`. This measures pack voltage only; a BMS is
still required for cell protection.

## Wheel-drop switches

Fit one per drive wheel, closing to ground when the wheel is supported, then set
`WHEEL_SWITCHES_ENABLED = true` in `src/config/lift.rs`. An open or unplugged
wire blocks motion; a short to ground hides a drop. The CAD also provides a rear
lift switch mount, see [mechanical notes](MECHANICAL.md), which the current
two-input firmware does not specifically support.
