"""Puts numbers on how far two sounds with the same notes are apart."""

import numpy as np

import describe as d
from describe import CELL, CENTRES, EAR, EDGES, FRAMES, HEARING, RATE, STEP, STROKE_BEFORE, STROKE_EDGES, TREMORS

LOUD = 10 ** (HEARING / 10)
# The A-weighting of the third octaves, as power.
_f2 = CENTRES**2
_a = 12194**2 * _f2**2 / ((_f2 + 20.6**2) * np.sqrt((_f2 + 107.7**2) * (_f2 + 737.9**2)) * (_f2 + 12194**2))
WEIGHT = (_a * 10 ** (2 / 20)) ** 2
WINDOW = int(5 / STEP)
# Not heard: what is this far below the mix, or in one band this far below the whole stem.
COVERED = 1e-4

THIRDS = [f"{hertz:.0f} Hz" for hertz in CENTRES]
EAR_HERTZ = np.sqrt(EAR[1:] * EAR[:-1])
# Tremor is averaged over four neighboring bands of the ear.
EAR_GROUPS = [f"{EAR[i]:.0f} to {EAR[min(i + 4, len(EAR) - 1)]:.0f} Hz" for i in range(0, len(EAR) - 1, 4)]
RATES = [f"{a:g} to {b:g} a second" for a, b in zip(TREMORS, TREMORS[1:])]
OCTAVES = [f"{a:.0f} to {b:.0f} Hz" for a, b in zip(STROKE_EDGES, STROKE_EDGES[1:])]
# Third octaves that are taken together where a sound rings out: five make 1.7 octaves.
TAIL = 5
TAILS = [f"{EDGES[i]:.0f} to {EDGES[i + TAIL]:.0f} Hz" for i in range(0, len(CENTRES), TAIL)]
# Milliseconds after the start of a note, and seconds.
EARLY = np.array([-15, 0, 5, 10, 20, 40, 80, 150, 260])
LATER = np.array([0.2, 0.4, 0.7, 1.1, 1.8, 2.9])

# What is averaged over all renders, with the least amount that matters, its unit and the names of
# its parts. Every value says how much more the second sound has.
KINDS = {
    "level": (0.5, "dB", [""]),
    "color": (1.0, "dB", THIRDS),
    "balance": (1.0, "dB to the left", THIRDS),
    "width": (0.05, "of the power in the sides", THIRDS),
    "tremor": (0.02, "of the level", [f"{r}, {g}" for g in EAR_GROUPS for r in RATES]),
    "attack": (1.5, "dB", [f"{w}, {a} to {b} ms" for w in ("everything", "highs") for a, b in zip(EARLY, EARLY[1:])]),
    "ring": (1.5, "dB", [f"{o}, {a} to {b} s" for a, b in zip(LATER, LATER[1:]) for o in OCTAVES]),
    "late": (2.0, "ms later", [""]),
    "pitch": (2.0, "cents higher", [""]),
    "floor": (3.0, "dB", THIRDS),
    "tail": (2.0, "dB", [f"{t} after the end, {o}" for t in ("1 s", "2 s", "4.5 s") for o in TAILS]),
}

# What is looked at in every passage, with the least amount that matters and its unit.
PASSAGES = {
    "level 5 s": (0.7, "dB"),
    "color 5 s": (1.5, "dB, mean over the bands"),
    "width 5 s": (0.08, "of the power in the sides"),
    "tremor 2.5 s": (0.06, "of the level"),
    "click": (4.0, "times what is around it"),
}


def db(x):
    return 10 * np.log10(np.maximum(x, 1e-20))


def share(three):
    """The share of the power in what the sides have opposite to each other."""
    return 0.5 - three[2] / np.maximum(three[0] + three[1], 1e-20)


def loud(power):
    return (power * WEIGHT).sum(-1)


def is_heard(power, mix):
    """Whether a sound is within 40 dB of the mix. Both are powers in third octaves."""
    return loud(power) > max(COVERED * loud(mix), 1e-9)


def compare(a, b, notes, mix, end, trembles=True):
    """Compares two sounds at 48 kHz, as [2, samples]. `mix` is the first mix, and `end` the time of
    the last release. Tremor and pitch say nothing about drums, which have `trembles` off.

    Returns how they are related ("silent", "exact", "follows", "changed" or "redrawn"), the largest
    distance in decibels at which the second one follows the first, {kind: signed differences} and a
    list of passages (kind, amount, start in seconds, what)."""
    count = min(a.shape[1], b.shape[1])
    # A piece that rings out ends when nothing is left, which can be earlier or later.
    longest = max(a.shape[1], b.shape[1])
    if not a.any() and not b.any():
        return "silent", -200.0, {}, []
    if a.shape == b.shape and np.array_equal(a, b):
        return "exact", -200.0, {}, []
    if count < longest:
        a, b = [np.pad(x, [(0, 0), (0, longest - x.shape[1])]) for x in (a, b)]
    # The mix is that of the first build. It can be the shorter one although both stems are as long: a stem
    # that only the second build has is compared with silence of its length.
    mix = np.pad(mix, [(0, 0), (0, max(longest - mix.shape[1], 0))])[:, :longest]
    fa, fb = d.spectra(a), d.spectra(b)
    sa, sb, sm = d.slow_powers(fa), d.slow_powers(fb), d.slow_powers(d.spectra(mix))
    pa, pb, pm = [x[0] + x[1] for x in (sa, sb, sm)]
    means = [x.mean(0) for x in (pa, pb, pm)]
    if not is_heard(means[0], means[2]) and not is_heard(means[1], means[2]):
        return "silent", -200.0, {}, []

    # In every frame of 85 ms and every third octave: what is left of the difference.
    left = (np.abs(fa - fb) ** 2).sum(0) @ d.SLOW_SHARES
    unheard = LOUD + 0.1 * COVERED * (pa.sum(1, keepdims=True) + pm)
    distance = float(db(np.percentile(left / (pa + 30 * unheard), 99.99)))
    if distance < -30:
        return "follows", distance, {}, []
    cross = np.abs((fa * fb.conj()).sum((0, 1)) @ d.SLOW_SHARES)
    alike = cross / np.sqrt(np.maximum(pa.sum(0) * pb.sum(0), 1e-20))
    heard = pa.sum(0) > (30 * unheard).sum(0)
    # Where the same waves changed a little, they are alike in every band. Noise that is drawn again
    # is alike in no band, a tone that starts elsewhere hardly in any.
    relation = "changed" if heard.any() and alike[heard].min() > 0.98 else "redrawn"
    del fa, fb

    a, b = [d.describe(x, notes, slow, end) for x, slow in zip((a, b), (sa, sb))]
    return relation, distance, signed(a, b, means[2], trembles), passages(a, b, sm, trembles)


def signed(a, b, mix, trembles):
    """The differences that are averaged. Not a number stands for what is not heard."""
    out = {}
    wa, wb = a["levels"].mean(1), b["levels"].mean(1)
    pa, pb = wa[0] + wa[1], wb[0] + wb[1]
    low = LOUD + COVERED * (np.maximum(pa.sum(), pb.sum()) + mix)
    heard = np.minimum(pa, pb) > 30 * low
    out["level"] = np.array([db(loud(pb)) - db(loud(pa))])
    out["color"] = np.where(np.maximum(pa, pb) > low, db(pb + low) - db(pa + low), np.nan)
    side_a, side_b = [db(w[0]) - db(w[1]) for w in (wa, wb)]
    out["balance"] = np.where(heard, side_b - side_a, np.nan)
    out["width"] = np.where(heard, share(wb) - share(wa), np.nan)
    if trembles:
        out["tremor"] = tremor(a, b)
    sa, sb = a["strokes"], b["strokes"]
    if sa and sa["fine"] is not None:
        out["attack"], out["late"] = attack(sa["fine"], sb["fine"])
    if sa and sa["bands"] is not None:
        out["ring"] = ring(sa["bands"], sb["bands"])
    if trembles and a["pitch"] is not None and is_tonal(a["pitch"]) and is_tonal(b["pitch"]):
        out["pitch"] = np.array([shift(a["pitch"], b["pitch"])])
    low = LOUD + COVERED * mix
    apart = db(b["floor"] + low) - db(a["floor"] + low)
    out["floor"] = np.where(np.maximum(a["floor"], b["floor"]) > low, apart, np.nan)
    if a["tail"] is not None and b["tail"] is not None:
        ta, tb = [t["tail"].reshape(4, -1, TAIL).sum(2) for t in (a, b)]
        low = LOUD.reshape(-1, TAIL).sum(1) + COVERED * ta[0].sum()
        # Next to what was there before the end, so that it says how fast the sound fades.
        fades = [db(t[1:] + low) - db(t[0] + low) for t in (ta, tb)]
        out["tail"] = np.where(ta[0] > 100 * low, fades[1] - fades[0], np.nan).ravel()
    return out


def tremor_heard(a, b):
    """The bands of the ear that are within 20 dB of the loudest one, for every window."""
    count = min(len(a["tremor"]), len(b["tremor"]))
    level = np.minimum(a["tremor_level"][:count], b["tremor_level"][:count])
    return level, (level > 0.1 * level.max(1, keepdims=True)) & (level > 0.05 * level.max(initial=1e-5))


def tremor(a, b):
    level, heard = tremor_heard(a, b)
    values = []
    for start in range(0, len(EAR) - 1, 4):
        bands = slice(start, start + 4)
        weight = (heard * level**2)[:, bands, None]
        if (heard[:, bands].any(1)).sum() < 6:
            values += [np.nan] * len(RATES)
            continue
        sizes = [np.sqrt((t["tremor"][: len(level), bands] * weight).sum((0, 1)) / weight.sum()) for t in (a, b)]
        values += list(sizes[1] - sizes[0])
    return np.array(values)


def attack(a, b):
    """Levels after the start of a note, and milliseconds by which the second one is later."""
    cells = (EARLY * RATE / CELL / 1000).round().astype(int) + 40
    ma, mb = [np.array([[part[i:j].mean() for i, j in zip(cells, cells[1:])] for part in x]) for x in (a, b)]
    # Up to 25 dB below the highest point.
    top = np.maximum(ma.max(1), mb.max(1))[:, None] * 0.003 + 1e-11
    apart = (db(mb + top) - db(ma + top)).ravel()
    # A slow swell has no time at which it starts.
    level = db(np.convolve(a[0], np.ones(4) / 4, "same") + top[0])
    if level[38:60].max() - level[20:36].mean() < 10:
        return apart, np.array([np.nan])
    # Finer than a cell, and without what is before the note or whether it is louder.
    times = np.arange(10, 90)
    fine = [db(x[0] + top[0]) for x in (a, b)]
    slope = lambda x, s: np.diff(np.interp(times + s, np.arange(len(x)), x))
    shifts = np.arange(-15, 15.01, 0.25)
    errors = [np.sum((slope(fine[1], s) - slope(fine[0], 0)) ** 2) for s in shifts]
    return apart, np.array([shifts[int(np.argmin(errors))] * CELL / RATE * 1e3])


def ring(a, b):
    at = ((STROKE_BEFORE + LATER) * FRAMES).round().astype(int)
    ma, mb = [np.array([x[i:j].mean(0) for i, j in zip(at, at[1:])]) for x in (a, b)]
    low = 1e-3 * np.maximum(ma, mb).max() + 1e-10
    return np.where(np.maximum(ma, mb) > low, db(mb + low) - db(ma + low), np.nan).ravel()


def is_tonal(spectrum):
    """Whether narrow peaks stand out."""
    return np.percentile(spectrum, 99) > 300 * np.median(spectrum)


def shift(a, b):
    """Cents by which the tones of the second one are higher."""
    a, b = [np.sqrt(x / x.max()) for x in (a, b)]
    reach = 40
    match = [np.dot(a[reach:-reach], b[reach + s : len(b) - reach + s]) for s in range(-reach, reach + 1)]
    best = int(np.argmax(match))
    if best in (0, 2 * reach):
        return float(best - reach)
    x, y, z = match[best - 1 : best + 2]
    return best - reach + 0.5 * (x - z) / (x - 2 * y + z)


def passages(a, b, mix, trembles):
    """What is different within a few seconds."""
    found = []
    la, lb = a["levels"], b["levels"]
    per = int(round(STEP * RATE / d.SLOW_HOP))
    count = la.shape[1]
    lm = (mix[0] + mix[1])[: count * per].reshape(count, per, -1).mean(1)
    for start in range(0, count - WINDOW + 1, WINDOW // 2):
        three_a, three_b = [x[:, start : start + WINDOW].mean(1) for x in (la, lb)]
        pm = lm[start : start + WINDOW].mean(0)
        pa, pb = three_a[0] + three_a[1], three_b[0] + three_b[1]
        most = np.maximum(pa, pb)
        low = LOUD + COVERED * (most.sum() + pm)
        if not is_heard(most, pm) or not (most > low).any():
            continue
        at = start * STEP
        # A stem that is 30 dB below the mix hardly shows.
        faint = 1e-3 * loud(pm)
        change = db(loud(pb) + faint) - db(loud(pa) + faint)
        found.append(("level 5 s", abs(change), at, f"{change:+.1f} dB"))
        weight = (WEIGHT * most) ** 0.3 * (most > low)
        apart = db(pb + low) - db(pa + low)
        size = np.sqrt((weight * apart**2).sum() / weight.sum())
        worst = np.abs(apart * weight).argmax()
        found.append(("color 5 s", size, at, f"{apart[worst]:+.1f} dB at {THIRDS[worst]}"))
        weight = weight * (np.minimum(pa, pb) > 30 * low)
        if weight.any():
            wide = share(three_b) - share(three_a)
            mean = (weight * wide).sum() / weight.sum()
            found.append(("width 5 s", abs(mean), at, f"{mean:+.2f}"))
    level, heard = tremor_heard(a, b)
    for k in range(len(level) if trembles else 0):
        if heard[k].any():
            sizes = [np.sqrt(t["tremor"][k, :, 2:]) * heard[k][:, None] for t in (a, b)]
            apart = sizes[1] - sizes[0]
            band, rate = np.unravel_index(np.abs(apart).argmax(), apart.shape)
            what = f"{sizes[0][band, rate]:.2f} and {sizes[1][band, rate]:.2f}, {RATES[rate + 2]}, at {EAR_HERTZ[band]:.0f} Hz"
            found.append(("tremor 2.5 s", abs(apart[band, rate]), k * d.TREMOR_WINDOW / 2, what))
    for here, there, sign in ((b, a, "new"), (a, b, "gone")):
        for at, contrast, size in here["clicks"]:
            others = there["clicks"]
            others = others[np.abs(others[:, 0] - at) < 0.02]
            # The master doubles it to -64 dB below full scale, where it can hardly be heard alone.
            if size > 3e-4 and (not len(others) or others[:, 1].max() < contrast / 1.5):
                found.append(("click", contrast, at, f"{sign}, {20 * np.log10(size):.0f} dB"))
    # A click on both sides is one.
    return sorted({(kind, float(amount), float(at), what) for kind, amount, at, what in found})
