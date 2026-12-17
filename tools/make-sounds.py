"""Fabrique les sons de la vidéo (assets/clip.wav, rec-start.wav, rec-stop.wav) : de petites notes
synthétisées, sans aucun enregistrement extérieur. Même format que beep.wav (44,1 kHz, 16 bits,
stéréo) et même niveau, mais plus aigus et mélodieux, pour les distinguer du bip des captures.

    python tools/make-sounds.py
"""
import math
import struct
import wave
from pathlib import Path

RATE = 44100
PEAK = 11000  # comme beep.wav


def note(freq, start, length, decay):
    """Une note : attaque douce, puis extinction ; un peu d'harmonique pour un son moins sec."""
    def f(t):
        t -= start
        if t < 0 or t > length:
            return 0.0
        attack = min(1.0, t / 0.004)
        release = min(1.0, (length - t) / 0.012)
        env = attack * release * math.exp(-t / decay)
        w = 2 * math.pi * freq * t
        return env * (math.sin(w) + 0.18 * math.sin(2 * w) + 0.05 * math.sin(3 * w))
    return f


def render(notes, total, path):
    n = int(total * RATE)
    raw = [sum(nt(i / RATE) for nt in notes) for i in range(n)]
    peak = max(abs(x) for x in raw) or 1.0
    frames = b"".join(struct.pack("<hh", v, v) for v in (int(x / peak * PEAK) for x in raw))
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(frames)


ASSETS = Path(__file__).resolve().parent.parent / "assets"
# clip gardé : petit arpège qui monte (do, mi, sol)
render([note(1046.5, 0.0, 0.16, 0.07), note(1318.5, 0.06, 0.16, 0.07), note(1568.0, 0.12, 0.22, 0.09)], 0.36, ASSETS / "clip.wav")
# début d'enregistrement : deux notes qui montent (la, mi)
render([note(880.0, 0.0, 0.14, 0.08), note(1318.5, 0.11, 0.2, 0.09)], 0.33, ASSETS / "rec-start.wav")
# fin d'enregistrement : les mêmes, qui descendent
render([note(1318.5, 0.0, 0.14, 0.08), note(880.0, 0.11, 0.2, 0.09)], 0.33, ASSETS / "rec-stop.wav")
print("ok")
