"""Measures the files of one render: what an ear could tell, without the samples themselves.

`differences.py` compares the numbers of two of them.
"""

import struct
import warnings
from pathlib import Path

import numpy as np
from scipy.io import wavfile
from scipy.ndimage import maximum_filter1d
from scipy.signal import resample_poly
from scipy.signal.windows import hann

RATE = 48_000
ELEMENTS = ["noise", "tuned-noise", "drone", "pads", "bass", "bells", "leads", "percussion"]
BUSES = ["reverb", "echo", "ping-pong-echo", "long-echo"]
STEMS = [*ELEMENTS, *BUSES, "mix"]

# Third octaves from 25 Hz to 20 kHz.
CENTRES = 1000 * 2 ** (np.arange(-16, 14) / 3)
EDGES = np.append(CENTRES * 2 ** (-1 / 6), min(CENTRES[-1] * 2 ** (1 / 6), 22_000))
# Seconds over which levels are kept.
STEP = 0.5
# Frames of the quick levels: 187.5 a second, each 21 ms long.
QUICK, QUICK_HOP = 1024, 256
FRAMES = RATE / QUICK_HOP
# Edges in hertz of the bands in which tremor is looked for, about as wide as those of an ear.
EAR = [90.0]
while EAR[-1] < 9000:
    EAR.append(EAR[-1] + max(95.0, 1.3 * 24.7 * (4.37e-3 * EAR[-1] + 1)))
EAR = np.array(EAR)
# Rates of movement, in times a second.
TREMORS = np.array([0.7, 2, 4, 8, 16, 30])
# Seconds in which tremor is measured. It is more than one cycle of the slowest.
TREMOR_WINDOW = 2.5
# Octave-like bands after the start of a note.
STROKE_EDGES = np.array([20, 150, 300, 600, 1200, 2400, 5000, 12_000.0])
STROKE_BEFORE, STROKE_AFTER = 0.1, 3.0
CELL = 64  # 1.3 ms

# What the quietest sound has that anybody hears, per third octave, in decibels of full scale. The
# loudest scene has about -20 LUFS, which is taken to play at 75 dB. (Terhardt's formula.)
_k = CENTRES / 1000
HEARING = np.clip(3.64 * _k**-0.8 - 6.5 * np.exp(-0.6 * (_k - 3.3) ** 2) + 1e-3 * _k**4, 0, 90) - 95


def read(path):
    """Both sides as [2, samples] at 48 kHz, in shares of full scale."""
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        rate, data = wavfile.read(path)
    scale = {"int16": 2.0**15, "int32": 2.0**31}.get(data.dtype.name, 1.0)
    data = (data.T / scale).astype(np.float32)
    if rate != RATE:
        divisor = np.gcd(rate, RATE)
        data = resample_poly(data, RATE // divisor, rate // divisor, axis=1).astype(np.float32)
    return data


def read_notes(path):
    """The notes of a MIDI file as {track name: [(start, end, pitch, velocity)]}, in seconds, and the
    instruments that it names as {track name: set of names}."""
    data = Path(path).read_bytes()
    _, _, tracks, division = struct.unpack(">IHHH", data[4:14])
    at, tempi, found, instruments = 14, [], [], {}
    for _ in range(tracks):
        size = struct.unpack(">I", data[at + 4 : at + 8])[0]
        track, at = data[at + 8 : at + 8 + size], at + 8 + size
        i, tick, status, name, events = 0, 0, 0, "", []

        def number():
            nonlocal i
            value = 0
            while True:
                byte = track[i]
                i += 1
                value = value << 7 | byte & 127
                if byte < 128:
                    return value

        while i < len(track):
            tick += number()
            if track[i] & 128:
                status = track[i]
                i += 1
            if status == 0xFF:
                kind = track[i]
                i += 1
                length = number()
                body = track[i : i + length]
                i += length
                if kind == 3:
                    name = body.decode("utf8", "replace")
                elif kind == 6 and b": " in body:
                    element, instrument = body.decode("utf8", "replace").split(": ", 1)
                    instruments.setdefault(element.replace(" ", "-"), set()).add(instrument)
                elif kind == 0x51:
                    tempi.append((tick, int.from_bytes(body, "big")))
            elif status in (0xF0, 0xF7):
                i += number()
            else:
                count = 1 if status >> 4 in (0xC, 0xD) else 2
                body = track[i : i + count]
                i += count
                if status >> 4 == 9 and body[1]:
                    events.append((tick, True, body[0], body[1]))
                elif status >> 4 in (8, 9):
                    events.append((tick, False, body[0], 0))
        found.append((name, events))
    tempi = sorted(tempi) or [(0, 500_000)]
    ticks = np.array([t for t, _ in tempi], float)
    pace = np.array([p for _, p in tempi]) / 1e6 / division
    starts = np.concatenate([[0], np.cumsum(np.diff(ticks) * pace[:-1])])

    def seconds(tick):
        k = max(np.searchsorted(ticks, tick, "right") - 1, 0)
        return starts[k] + (tick - ticks[k]) * pace[k]

    notes = {}
    for name, events in found:
        if not events:
            continue
        open_, done = {}, []
        for tick, is_on, pitch, velocity in events:
            if is_on:
                open_.setdefault(pitch, []).append((seconds(tick), velocity))
            elif open_.get(pitch):
                start, velocity = open_[pitch].pop(0)
                done.append((start, seconds(tick), pitch, velocity))
        key = name.strip().lower().replace(" ", "-")
        notes[key] = sorted(notes.get(key, []) + done)
    return notes, instruments


def shares(size, edges):
    """How much of every bin belongs to every band."""
    bins = np.arange(size // 2 + 1) * RATE / size
    half = RATE / size / 2
    overlap = np.minimum(bins[:, None] + half, edges[1:]) - np.maximum(bins[:, None] - half, edges[:-1])
    return np.clip(overlap / (2 * half), 0, 1).astype(np.float32)


SLOW = 4096
SLOW_HOP = 1024
SLOW_SHARES = shares(SLOW, EDGES)
EAR_SHARES = shares(QUICK, EAR)
STROKE_SHARES = shares(QUICK, STROKE_EDGES)


def powers(sound, size, hop, bands):
    """Power of left, right and what they have in common, as [kinds, frames, bands] for each set of
    bands. Frame k is around sample k * hop. A sine of full scale has 0.5."""
    window = hann(size, sym=False).astype(np.float32)
    scale = 2 / (size * np.sum(window**2))
    padded = np.pad(sound, [(0, 0), (size // 2, size // 2)])
    frames = np.lib.stride_tricks.sliding_window_view(padded, size, axis=1)[:, ::hop]
    out = [[] for _ in bands]
    for at in range(0, frames.shape[1], 512):
        spectrum = np.fft.rfft(frames[:, at : at + 512] * window, axis=2)
        left, right = spectrum
        three = [np.abs(left) ** 2, np.abs(right) ** 2, (left * right.conj()).real]
        three = np.array(three, np.float32) * scale
        for kept, share in zip(out, bands):
            kept.append(three @ share)
    return [np.concatenate(kept, axis=1) for kept in out]


def tremor(quick):
    """Mean square of the movement of each band around its own mean, for every range of rates, as
    [windows, bands, rates], and the mean level of the bands."""
    levels = np.sqrt(quick[0] + quick[1])
    size = int(TREMOR_WINDOW * FRAMES)
    hop = size // 2
    if len(levels) < size:
        return np.zeros((0, levels.shape[1], len(TREMORS) - 1)), np.zeros((0, levels.shape[1]))
    starts = range(0, len(levels) - size + 1, hop)
    window = hann(size, sym=False)
    rates = np.fft.rfftfreq(size, 1 / FRAMES)
    # A level is a mean over 21 ms and follows quick movements only in part.
    turns = np.minimum(rates * QUICK / RATE, 0.9)
    followed = np.sinc(turns) / (1 - turns**2)
    parts, means = [], []
    time = np.linspace(-1, 1, size)[:, None]
    for start in starts:
        part = levels[start : start + size].astype(float)
        mean = part.mean(0)
        slope = (part * time).sum(0) / (time**2).sum()
        moved = (part - mean - slope * time) / np.maximum(mean, 1e-9)
        power = np.abs(np.fft.rfft(moved * window[:, None], axis=0)) ** 2
        power *= 2 / (size * np.sum(window**2)) / followed[:, None] ** 2
        parts.append([power[(rates >= a) & (rates < b)].sum(0) for a, b in zip(TREMORS, TREMORS[1:])])
        means.append(mean)
    return np.array(parts).transpose(0, 2, 1), np.array(means)


def strokes(notes, quick, cells, highs):
    """What follows the start of a note: the mean over all notes that start in the file, in bands and
    5 ms steps, and for the first moments in all cells of 1.3 ms, for everything and for the highs."""
    starts = sorted({round(start, 3) for start, *_ in notes if start > STROKE_BEFORE + 0.02})
    before, after = int(STROKE_BEFORE * FRAMES), int(STROKE_AFTER * FRAMES)
    both = quick[0] + quick[1]
    rows, fine = [], []
    for start in starts:
        at = int(round(start * FRAMES))
        if at + after < len(both):
            rows.append(both[at - before : at + after])
        cell = int(round(start * RATE / CELL))
        near = slice(cell - 40, cell + 200)
        if cell + 200 < len(cells):
            fine.append([cells[near], highs[near]])
    return {
        "starts": len(rows),
        "bands": np.mean(rows, 0) if rows else None,
        "fine": np.mean(fine, 0) if fine else None,
        "fine_count": len(fine),
    }


def clicks(sound):
    """Places where a sound bends within a sample as it does nowhere around: [seconds, contrast,
    size]. The method is that of `faults/click.rs`, for quieter clicks too."""
    near = 20
    found = []
    for side in sound:
        bends = np.abs(np.diff(side, 2))
        cells = bends[: len(bends) // CELL * CELL].reshape(-1, CELL).max(1)
        if len(cells) < 3 * near:
            continue
        around = maximum_filter1d(cells, near - 1)
        before = np.concatenate([np.zeros(near // 2 + 1), around])[: len(cells)]
        after = np.concatenate([around, np.zeros(near // 2 + 1)])[-len(cells) :]
        contrast = cells / np.maximum(np.maximum(before, after), 2e-6)
        contrast[:near] = contrast[-near:] = 0
        for cell in np.flatnonzero((contrast > 2.5) & (cells > 1e-5)):
            found.append((cell * CELL / RATE, contrast[cell], cells[cell]))
    return np.array(sorted(found)).reshape(-1, 3)


def pitch_spectrum(sound):
    """The mean spectrum between 90 and 3000 Hz in steps of one cent, for shifts of pitch."""
    size = 65_536
    window = hann(size, sym=False).astype(np.float32)
    middle = sound.sum(0)
    total = 0
    for start in range(0, max(len(middle) - size, 1), size // 2):
        part = middle[start : start + size]
        if len(part) == size:
            total = total + np.abs(np.fft.rfft(part * window)) ** 2
    if np.isscalar(total):
        return None
    cents = np.arange(0, 1200 * np.log2(3000 / 90))
    return np.interp(90 * 2 ** (cents / 1200), np.arange(size // 2 + 1) * RATE / size, total).astype(np.float32)


def describe(sound, notes, slow, end):
    """All features of a sound at 48 kHz, as [2, samples]. `slow` has its [`powers`] in third octaves,
    and `end` is when the last note is released."""
    ear, stroke = powers(sound, QUICK, QUICK_HOP, [EAR_SHARES, STROKE_SHARES])
    per = int(round(STEP * RATE / SLOW_HOP))
    whole = slow.shape[1] // per * per
    cut = sound[:, : sound.shape[1] // CELL * CELL]
    cells = (cut**2).reshape(2, -1, CELL).mean(2).sum(0)
    highs = np.diff(cut, axis=1, prepend=0) ** 2
    highs = highs.reshape(2, -1, CELL).mean(2).sum(0)
    moved, moved_level = tremor(ear)
    both = slow[0] + slow[1]
    # A piece that rings out goes on after its last note.
    tail = None
    if end is not None and sound.shape[1] / RATE > end + 6:
        spans = [(-2, 0), (0.5, 1.5), (1.5, 3), (3, 6)]
        frames = [[int((end + t) * RATE / SLOW_HOP) for t in span] for span in spans]
        tail = np.array([both[a:b].mean(0) for a, b in frames])
    return {
        "levels": slow[:, :whole].reshape(3, -1, per, slow.shape[2]).mean(2),
        # A tenth of all frames is quieter.
        "floor": np.percentile(both, 10, axis=0),
        "tremor": moved,
        "tremor_level": moved_level,
        "strokes": strokes(notes, stroke, cells, highs) if notes else None,
        "clicks": clicks(sound),
        "pitch": pitch_spectrum(sound),
        "tail": tail,
    }


def spectra(sound):
    """The frames behind the slow levels, as [sides, frames, bins]. A sine of full scale has a power
    of 0.5, both halves of its peak together."""
    window = hann(SLOW, sym=False).astype(np.float32)
    padded = np.pad(sound, [(0, 0), (SLOW // 2, SLOW // 2)])
    frames = np.lib.stride_tricks.sliding_window_view(padded, SLOW, axis=1)[:, ::SLOW_HOP]
    return np.fft.rfft(frames * window, axis=2) * np.float32(np.sqrt(2 / (SLOW * np.sum(window**2))))


def slow_powers(spectrum):
    """The same as [`powers`] from [`spectra`]."""
    left, right = spectrum
    three = np.array([np.abs(left) ** 2, np.abs(right) ** 2, (left * right.conj()).real], np.float32)
    return three @ SLOW_SHARES
