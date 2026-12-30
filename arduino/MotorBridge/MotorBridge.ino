// Arduino Uno R3 (ATmega328P). Wire callbacks run in interrupt context.
#include <Wire.h>
#include <avr/wdt.h>
#include <util/atomic.h>

constexpr uint8_t ADDRESS = 0x2A, A1_PIN = 9, A2_PIN = 10, B1_PIN = 3, B2_PIN = 11;
volatile uint8_t ack[6], deadlineMs;
volatile uint32_t updated;
volatile bool armed;
volatile uint8_t nextSeq;

uint8_t crc(const uint8_t *p) {
  uint8_t c = 0;
  for (uint8_t i = 0; i < 5; ++i) {
    c ^= p[i];
    for (uint8_t j = 0; j < 8; ++j) c = (c & 128) ? (c << 1) ^ 7 : c << 1;
  }
  return c;
}

void halt() {
  digitalWrite(A1_PIN, LOW); digitalWrite(A2_PIN, LOW);
  digitalWrite(B1_PIN, LOW); digitalWrite(B2_PIN, LOW);
  deadlineMs = 0;
  armed = false;
  ack[0] = 0;
}

void wheel(uint8_t forward, uint8_t reverse, int speed) {
  const int duty = abs(speed) * 255 / 100;
  digitalWrite(speed < 0 ? forward : reverse, LOW);
  analogWrite(speed < 0 ? reverse : forward, duty);
}

bool expired() {
  return deadlineMs && uint32_t(millis() - updated) >= deadlineMs;
}

void receiveFrame(int count) {
  uint8_t f[6];
  if (count != 6) {
    halt();
    while (Wire.available()) Wire.read();
    return;
  }
  for (uint8_t i = 0; i < 6; ++i) f[i] = Wire.read();
  if (expired()) halt();
  const int left = int8_t(f[2]), right = int8_t(f[3]);
  if (f[0] != 0xD3 || crc(f) != f[5] || abs(left) > 100 || abs(right) > 100) {
    halt(); return;
  }
  if (!left && !right && !f[4]) {
    halt();
    armed = true;
  } else {
    if (!armed || f[1] != nextSeq || !f[4] || f[4] > 75 || (!left && !right)
        || (deadlineMs && (ack[2] != f[2] || ack[3] != f[3]))) {
      halt(); return;
    }
    if (!deadlineMs) {
      wheel(A1_PIN, A2_PIN, left);
      wheel(B1_PIN, B2_PIN, right);
    }
    updated = millis();
    deadlineMs = f[4];
  }
  nextSeq = f[1] + 1;
  for (uint8_t i = 0; i < 6; ++i) ack[i] = f[i];
}

void sendAck() {
  if (expired()) halt();
  for (uint8_t i = 0; i < 6; ++i) Wire.write(ack[i]);
}

void setup() {
  wdt_disable();
  pinMode(A1_PIN, OUTPUT); pinMode(A2_PIN, OUTPUT);
  pinMode(B1_PIN, OUTPUT); pinMode(B2_PIN, OUTPUT);
  halt();
  Wire.onReceive(receiveFrame);
  Wire.onRequest(sendAck);
  Wire.begin(ADDRESS);
  wdt_enable(WDTO_250MS);
}

void loop() {
  ATOMIC_BLOCK(ATOMIC_RESTORESTATE) {
    if (expired()) halt();
  }
  wdt_reset();
}
