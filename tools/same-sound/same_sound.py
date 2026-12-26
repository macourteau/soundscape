"""Says whether two builds sound the same, without needing the same samples.

    same_sound.py BEFORE AFTER [--jobs N]

BEFORE and AFTER are folders that `render.py` made with the two builds, or two single renders with
`--mix --stems --midi`. The answer is "same" if the notes are, and if each stem and the mix are, in
every render, one of these:

exact: the samples in the files are the same.
follows: in every third octave of every 85 ms, what is left of the difference is 30 dB below the
    sound. The ear cannot hear it behind the sound itself, and no level is off by more than 0.3 dB.
silent: there is nothing to hear in either build. That proves nothing.

Otherwise it is "different", which does not mean worse: somebody has to listen. The rest of the output
says where to listen and for what: level, color, balance, width, tremor, attacks, ringing, delay, pitch,
noise floor and tails (`differences.KINDS`), averaged with their signs over all renders and over those
with the same instrument, and passage by passage (`differences.PASSAGES`).

A stem that is "redrawn" starts its tones at other places in the cycle or draws other noise. That alone
can sound the same, but makes single bands and moments several decibels louder or quieter by chance.
The tool cannot tell this from a real change.
"""

import argparse
import json
import os
import sys
import time
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

# Every stem has a process, which would otherwise start as many threads as there are cores.
for name in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "VECLIB_MAXIMUM_THREADS"):
    os.environ.setdefault(name, "1")

import numpy as np

import describe as d
import differences
import render

RELATIONS = ["exact", "follows", "changed", "redrawn", "silent"]
# Kinds of differences that are printed.
SHOWN = 30


def renders(folder):
    """The renders in a folder: itself, or the folders in it."""
    folder = Path(folder)
    if (folder / "mix.wav").exists():
        return {"": folder}
    return {path.name: path for path in sorted(folder.iterdir()) if (path / "mix.wav").exists()}


def read_midi(folder):
    path = folder / "notes.mid"
    return d.read_notes(path) if path.exists() else ({}, {})


def label(folder, stem, instruments):
    """The only instrument of a stem in a render, or none."""
    names = instruments.get(stem, set())
    if len(names) == 1:
        return next(iter(names))
    forced = folder / "instruments.json"
    # A MIDI file does not name the instruments of noise.
    if not names and forced.exists():
        name = json.loads(forced.read_text()).get(stem)
        return name and words(name)
    return None


def compare_stem(job):
    """Returns the render, the stem, its instrument and what [`differences.compare`] says."""
    name, before, after, stem = job
    notes, instruments = read_midi(before)
    paths = [folder / f"{stem}.wav" for folder in (before, after)]
    there = [path.exists() for path in paths]
    if not any(there):
        return name, stem, None, ("silent", -200.0, {}, [])
    if all(there) and paths[0].read_bytes() == paths[1].read_bytes():
        # Silent stems are the same too, but prove nothing.
        kind = "exact" if d.read(paths[0]).any() else "silent"
        return name, stem, label(before, stem, instruments), (kind, -200.0, {}, [])
    sounds = [d.read(path) if path.exists() else None for path in paths]
    a, b = [np.zeros_like(next(s for s in sounds if s is not None)) if s is None else s for s in sounds]
    mix = d.read(before / "mix.wav")
    ends = [end for played in notes.values() for _, end, *_ in played]
    result = differences.compare(a, b, notes.get(stem, []), mix, max(ends, default=None), stem != "percussion")
    return name, stem, label(before, stem, instruments), result


def compare_folders(before, after, jobs=None):
    """What [`compare_stem`] says of all stems of all renders, and the renders with other notes."""
    before, after = renders(before), renders(after)
    if not before or before.keys() != after.keys():
        sys.exit(f"The folders need the same renders. They have {len(before)} and {len(after)}")
    other_notes = [name for name in before if not same_notes(before[name], after[name])]
    pairs = [(name, before[name], after[name], stem) for stem in d.STEMS for name in before]
    with ProcessPoolExecutor(jobs) as pool:
        return list(pool.map(compare_stem, pairs, chunksize=2)), other_notes


def same_notes(before, after):
    paths = [folder / "notes.mid" for folder in (before, after)]
    return paths[0].exists() and paths[1].exists() and paths[0].read_bytes() == paths[1].read_bytes()


def instruments():
    """The stem and the name of every instrument."""
    for stem, names in render.INSTRUMENTS.items():
        for name in names.split():
            yield stem, words(name)


def words(name):
    """An instrument as a MIDI file names it."""
    return "".join(f" {letter.lower()}" if letter.isupper() else letter for letter in name)


def rate_of(folder):
    """Samples per second of a render, which its files name in their header."""
    with (folder / "mix.wav").open("rb") as file:
        return int.from_bytes(file.read(28)[24:], "little")


def silent_stems(results, rates):
    """The stems that nobody hears in any render at a rate, as (rate, stems). `rates` has that of
    every render."""
    heard = {(rates[name], stem) for name, stem, _, (relation, *_) in results if relation != "silent"}
    for rate in sorted(set(rates.values())):
        stems = [stem for stem in d.STEMS if (rate, stem) not in heard]
        if stems:
            yield rate, stems


def is_same(results, other_notes):
    return not other_notes and all(relation in ("exact", "follows", "silent") for *_, (relation, *_) in results)


def largest_differences(results):
    """For every stem and kind of difference that matters, the largest one and how often there is one:
    (times the least amount that matters, how often, kind, where, what), the largest first."""
    found = defaultdict(list)
    groups = defaultdict(list)
    for name, stem, instrument, (_, _, signed, passages) in results:
        for kind, amount, at, what in passages:
            least, _ = differences.PASSAGES[kind]
            if amount > least:
                found[stem, kind].append((amount / least, f"{name} {stem}".strip(), f"at {at:.1f} s: {what}"))
        if signed:
            for group in {None, instrument}:
                groups[stem, group].append(signed)
    for (stem, instrument), members in groups.items():
        where = f"{stem}{f' ({instrument})' if instrument else ''}"
        for kind, (least, unit, parts) in differences.KINDS.items():
            rows = np.array([signed[kind] for signed in members if kind in signed])
            count = np.isfinite(rows).sum(0)
            if not np.any(count):
                continue
            mean = np.where(count > 0, np.nansum(rows, 0) / np.maximum(count, 1), 0)
            worst = int(np.abs(mean).argmax())
            if abs(mean[worst]) > least:
                what = f"{mean[worst]:+.3g} {unit}  {parts[worst]}".strip()
                found[stem, kind].append((abs(mean[worst]) / least, f"{where}, mean of {count[worst]}", what))
    largest = [(*max(places)[:1], len(places), kind, *max(places)[1:]) for (_, kind), places in found.items()]
    return sorted(largest, reverse=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--jobs", type=int, help="stems compared at a time")
    options = parser.parse_args()
    start = time.time()
    results, other_notes = compare_folders(options.before, options.after, options.jobs)

    print(f"Notes: {'different in ' + ', '.join(other_notes) if other_notes else 'the same'}")
    print("\nStems, by number of renders. A distance is that of the largest difference from the sound.")
    print(f"  {'':15s}{''.join(f'{relation:>9s}' for relation in RELATIONS)}   distance  louder by")
    heard = defaultdict(set)
    for stem in d.STEMS:
        theirs = [(instrument, result) for _, other, instrument, result in results if other == stem]
        relations = [relation for _, (relation, *_) in theirs]
        heard[stem] = {instrument for instrument, (relation, *_) in theirs if relation != "silent"}
        distance = max(distance for _, (_, distance, *_) in theirs)
        counts = "".join(f"{relations.count(relation):9d}" for relation in RELATIONS)
        # Only what does not follow is measured.
        levels = [signed["level"][0] for _, (_, _, signed, _) in theirs if signed]
        louder = f"{np.mean(levels):+.2f} dB" if levels else ""
        print(f"  {stem:15s}{counts}   {f'{distance:.0f} dB' if distance > -200 else '':>8s}  {louder:>9s}".rstrip())
    unheard = [f"{name} ({stem})" for stem, name in instruments() if name not in heard[stem]]
    if unheard:
        print(f"\nNever heard alone in its stem: {', '.join(unheard)}")
    rates = {name: rate_of(folder) for name, folder in renders(options.before).items()}
    for rate, stems in silent_stems(results, rates):
        print(f"\nNothing is proved at {rate} Hz about: {', '.join(stems)}")
    found = largest_differences(results)
    if found:
        print("\nThe largest differences (times what matters, in how many places, kind, where):")
    for excess, count, kind, where, what in found[:SHOWN]:
        print(f"  {excess:5.1f} {count:5d}x  {kind:12s} {where}: {what}")
    if len(found) > SHOWN:
        print(f"  and {len(found) - SHOWN} more kinds")
    same = is_same(results, other_notes)
    print(f"\nVerdict: {'same' if same else 'different'}  ({time.time() - start:.0f} s)")
    sys.exit(not same)


if __name__ == "__main__":
    main()
