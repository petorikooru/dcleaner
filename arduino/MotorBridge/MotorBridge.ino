// Arduino Uno R3 (ATmega328P). Wire callbacks run in interrupt context.
#include <stdint.h>
#include <Wire.h>
#include <avr/wdt.h>
#include <util/atomic.h>

constexpr uint8_t ADDRESS = 0x2A;
constexpr uint8_t A1_PIN = 9;
constexpr uint8_t A2_PIN = 10;
constexpr uint8_t B1_PIN = 5;
constexpr uint8_t B2_PIN = 6;
constexpr uint8_t STBY_PIN = 8;
constexpr uint8_t TRIG_PIN = 4;
constexpr uint8_t ECHO_PIN = 3;

enum class EchoState : uint8_t {
    Idle,
    WaitRise,
    WaitFall,
};

volatile uint8_t ACK[6];
volatile uint8_t DEADLINE_MS;
volatile uint32_t UPDATED_MS;
volatile bool ARMED;
volatile uint8_t NEXT_SEQ;

volatile EchoState ECHO_STATE = EchoState::Idle;
volatile uint32_t PING_US;
volatile uint32_t RISE_US;
volatile uint32_t SAMPLE_MS;
volatile uint16_t RANGE_MM;

uint8_t checksum(const uint8_t *data, uint8_t count) {
    uint8_t crc = 0;
    for (uint8_t i = 0; i < count; ++i) {
        crc ^= data[i];
        for (uint8_t bit = 0; bit < 8; ++bit) {
            crc = (crc & 128) ? (crc << 1) ^ 7 : crc << 1;
        }
    }
    return crc;
}

uint8_t frame_crc(const uint8_t *frame) {
    return checksum(frame, 5);
}

void on_echo_edge() {
    const uint32_t now = micros();
    if (ECHO_STATE == EchoState::WaitRise && digitalRead(ECHO_PIN)) {
        RISE_US = now;
        ECHO_STATE = EchoState::WaitFall;
    } else if (ECHO_STATE == EchoState::WaitFall && !digitalRead(ECHO_PIN)) {
        const uint32_t width = now - RISE_US;
        const bool is_valid = now - PING_US <= 30000UL && width >= 117 && width <= 23323;
        RANGE_MM = is_valid ? (width * 343UL + 1000UL) / 2000UL : 0;
        SAMPLE_MS = millis();
        ECHO_STATE = EchoState::Idle;
    }
}

void poll_sonar() {
    bool trigger = false;
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        const uint32_t now = micros();
        if (ECHO_STATE != EchoState::Idle && now - PING_US >= 30000UL) {
            RANGE_MM = 0;
            ECHO_STATE = EchoState::Idle;
        }
        if (now - PING_US >= 70000UL) {
            PING_US = now;
            if (digitalRead(ECHO_PIN)) {
                RANGE_MM = 0;
            } else {
                ECHO_STATE = EchoState::WaitRise;
                trigger = true;
            }
        }
    }
    if (trigger) {
        digitalWrite(TRIG_PIN, HIGH);
        delayMicroseconds(10);
        digitalWrite(TRIG_PIN, LOW);
    }
}

void halt() {
    digitalWrite(A1_PIN, LOW);
    digitalWrite(A2_PIN, LOW);
    digitalWrite(B1_PIN, LOW);
    digitalWrite(B2_PIN, LOW);

    digitalWrite(STBY_PIN, HIGH);

    DEADLINE_MS = 0;
    ARMED = false;
    ACK[0] = 0;
}

void drive_wheel(uint8_t forward_pin, uint8_t reverse_pin, int16_t speed) {
    const int16_t duty = abs(speed) * 255 / 100;
    digitalWrite(speed < 0 ? forward_pin : reverse_pin, LOW);
    analogWrite(speed < 0 ? reverse_pin : forward_pin, duty);
}

bool is_expired() {
    return DEADLINE_MS && uint32_t(millis() - UPDATED_MS) >= DEADLINE_MS;
}

void receive_frame(int count) {
    uint8_t frame[6];
    if (count != 6) {
        halt();
        while (Wire.available()) {
            Wire.read();
        }
        return;
    }

    for (uint8_t &byte_in : frame) {
        byte_in = Wire.read();
    }

    if (is_expired()) {
        halt();
    }

    const int16_t left = int8_t(frame[2]);
    const int16_t right = int8_t(frame[3]);
    const bool is_steering = frame[0] == 0xD4;
    if ((!is_steering && frame[0] != 0xD3)
        || frame_crc(frame) != frame[5]
        || abs(left) > 100
        || abs(right) > 100) {
        halt();
        return;
    }
    if (is_steering && (!left || !right || abs(left) > 60 || abs(right) > 60)) {
        halt();
        return;
    }

    if (!left && !right && !frame[4]) {
        halt();
        ARMED = true;
    } else {
        if (!ARMED
            || frame[1] != NEXT_SEQ
            || !frame[4]
            || frame[4] > 75
            || (!left && !right)
            || (DEADLINE_MS && ACK[0] != frame[0])) {
            halt();
            return;
        }
        // D3 pulses remain constant. D4 can track the ESP feedback controller
        // without allowing either bridge to reverse before an explicit STOP.
        const int16_t old_left = int8_t(ACK[2]);
        const int16_t old_right = int8_t(ACK[3]);
        const int16_t step = is_steering ? 2 : 0;
        if (DEADLINE_MS
            && (abs(left - old_left) > step
                || abs(right - old_right) > step
                || left * old_left < 0
                || right * old_right < 0)) {
            halt();
            return;
        }
        if (!DEADLINE_MS || left != old_left || right != old_right) {
            drive_wheel(A1_PIN, A2_PIN, left);
            drive_wheel(B1_PIN, B2_PIN, right);
        }
        UPDATED_MS = millis();
        DEADLINE_MS = frame[4];
    }

    NEXT_SEQ = frame[1] + 1;
    for (uint8_t i = 0; i < 6; ++i) {
        ACK[i] = frame[i];
    }
}

void send_ack() {
    if (is_expired()) {
        halt();
    }

    uint8_t reply[10];
    for (uint8_t i = 0; i < 6; ++i) {
        reply[i] = ACK[i];
    }

    reply[6] = uint8_t(RANGE_MM);
    reply[7] = uint8_t(RANGE_MM >> 8);

    const uint32_t age = millis() - SAMPLE_MS;
    reply[8] = RANGE_MM && age < 255 ? uint8_t(age) : 255;
    reply[9] = checksum(reply, 9);

    for (const uint8_t byte_out : reply) {
        Wire.write(byte_out);
    }
}

void setup() {
    wdt_disable();

    // DRV8833 Setup
    pinMode(A1_PIN, OUTPUT);
    pinMode(A2_PIN, OUTPUT);
    pinMode(B1_PIN, OUTPUT);
    pinMode(B2_PIN, OUTPUT);
    pinMode(STBY_PIN, OUTPUT);
    digitalWrite(STBY_PIN, HIGH);

    halt();

    // HC-SR04 Setup
    pinMode(TRIG_PIN, OUTPUT);
    digitalWrite(TRIG_PIN, LOW);
    pinMode(ECHO_PIN, INPUT_PULLUP);
    attachInterrupt(digitalPinToInterrupt(ECHO_PIN), on_echo_edge, CHANGE);

    // I2C Comms Setup
    Wire.onReceive(receive_frame);
    Wire.onRequest(send_ack);
    Wire.begin(ADDRESS);
    wdt_enable(WDTO_250MS);
}

void loop() {
    ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
        if (is_expired()) {
            halt();
        }
    }
    poll_sonar();
    wdt_reset();
}
