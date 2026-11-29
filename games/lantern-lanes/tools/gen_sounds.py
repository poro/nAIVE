#!/usr/bin/env python3
"""Synthesizes the lane notes (a pentatonic chord, one per lane), a miss
thud and a soft river drone as 16-bit mono WAVs. Run from the game folder."""
import math, struct, wave
RATE = 22050
def write(path, samples):
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", max(-32767, min(32767, int(s * 32767)))) for s in samples))
def bell(freq, dur=0.9, decay=4.5, vol=0.4):
    return [vol * math.exp(-decay * i / RATE) * min(1, i / RATE * 300) *
            (math.sin(2 * math.pi * freq * i / RATE) + 0.3 * math.sin(2 * math.pi * freq * 2.01 * i / RATE))
            for i in range(int(dur * RATE))]
for lane, f in enumerate([392.0, 440.0, 523.25, 587.33], 1):   # G4 A4 C5 D5
    write(f"assets/audio/lane_{lane}.wav", bell(f))
write("assets/audio/miss.wav", bell(110, dur=0.3, decay=12, vol=0.5))
write("assets/audio/river.wav", [0.04 * math.sin(2 * math.pi * 98 * i / RATE) * (0.6 + 0.4 * math.sin(2 * math.pi * 0.125 * i / RATE)) +
                                 0.025 * math.sin(2 * math.pi * 147 * i / RATE) for i in range(8 * RATE)])
print("wrote 6 sounds")
