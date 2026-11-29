#!/usr/bin/env python3
"""Synthesizes the game's sounds as 16-bit mono WAVs: three chime pitches,
a gold-stone chime, a dull tap for an empty strike, a level-clear arpeggio
and a soft pond drone loop. Run from the game folder."""
import math, struct, wave
RATE = 22050
def write(path, samples):
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", max(-32767, min(32767, int(s * 32767)))) for s in samples))
    print("wrote", path, f"{len(samples) / RATE:.2f} s")
def chime(freq, dur=1.6, partials=((1, 1.0), (2.76, 0.35), (5.4, 0.12)), decay=3.0, vol=0.45):
    out = []
    for i in range(int(dur * RATE)):
        t = i / RATE
        env = math.exp(-decay * t) * min(1.0, t * 400)
        out.append(vol * env * sum(a * math.sin(2 * math.pi * freq * m * t) for m, a in partials))
    return out
write("assets/audio/chime_low.wav", chime(523.25))      # C5: pebbles
write("assets/audio/chime_mid.wav", chime(659.25))      # E5: stones
write("assets/audio/chime_high.wav", chime(783.99))     # G5: boulders
write("assets/audio/chime_gold.wav", chime(1046.5, dur=2.2, decay=2.0))
write("assets/audio/tap.wav", chime(180, dur=0.35, partials=((1, 1.0), (1.5, 0.4)), decay=14, vol=0.5))
arp = []
for k, f in enumerate([523.25, 659.25, 783.99, 1046.5]):
    note = chime(f, dur=1.4, decay=2.5, vol=0.35)
    start = int(k * 0.14 * RATE)
    if len(arp) < start + len(note): arp += [0.0] * (start + len(note) - len(arp))
    for i, s in enumerate(note): arp[start + i] += s
write("assets/audio/clear.wav", arp)
drone = []
for i in range(int(8 * RATE)):   # an 8 s loop: whole cycles of every partial
    t = i / RATE
    s = 0.05 * math.sin(2 * math.pi * 110 * t) + 0.03 * math.sin(2 * math.pi * 165 * t) + 0.02 * math.sin(2 * math.pi * 220.5 * t) * (0.5 + 0.5 * math.sin(2 * math.pi * 0.25 * t))
    drone.append(s)
write("assets/audio/pond.wav", drone)
