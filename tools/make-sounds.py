"""Fabrique les sons de la vidéo (assets/clip.wav, rec-start.wav, rec-stop.wav) : de petites notes
synthétisées, sans aucun enregistrement extérieur. Même famille que beep.wav (deux notes douces,
do puis fa, sons purs qui s'éteignent à moitié en 80 ms) : même format (44,1 kHz, 16 bits, stéréo),
même niveau, même registre, mais d'autres notes pour les reconnaître.

    python tools/make-sounds.py
"""
import math
import struct
import wave
from pathlib import Path

RATE = 44100
PEAK = 10700  # comme beep.wav
LEAD = 0.045  # silence du début, comme beep.wav (le temps que la carte son se réveille)


def render(notes, path):
    """`notes` : (fréquence, durée) jouées l'une après l'autre, comme les deux notes du bip."""
    out = [0.0] * int(LEAD * RATE)
    for k, (freq, length) in enumerate(notes):
        last = k == len(notes) - 1
        n = int(length * RATE)
        for i in range(n):
            t = i / RATE
            attack = min(1.0, t / 0.003)
            # extinction douce : la moitié en 80 ms, comme le bip ; la dernière note se termine en fondu
            env = attack * 0.5 ** (t / 0.08)
            tail = (length - t) / (0.03 if last else 0.004)
            env *= min(1.0, tail)
            w = 2 * math.pi * freq * t
            out.append(env * (math.sin(w) + 0.03 * math.sin(2 * w)))
    peak = max(abs(x) for x in out) or 1.0
    frames = b"".join(struct.pack("<hh", v, v) for v in (int(x / peak * PEAK) for x in out))
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(frames)


ASSETS = Path(__file__).resolve().parent.parent / "assets"
# clip gardé : trois notes qui montent (do, mi, sol), un petit « ta-da » discret
render([(523.25, 0.07), (659.26, 0.07), (783.99, 0.13)], ASSETS / "clip.wav")
# début d'enregistrement : deux notes qui montent d'une quinte, plus graves que le bip (la, mi)
render([(440.0, 0.09), (659.26, 0.12)], ASSETS / "rec-start.wav")
# fin d'enregistrement : les mêmes, qui descendent
render([(659.26, 0.09), (440.0, 0.12)], ASSETS / "rec-stop.wav")
print("ok")
