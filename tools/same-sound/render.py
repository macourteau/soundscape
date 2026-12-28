"""Renders the pieces that `same_sound.py` compares, with the engine of one checkout.

    render.py CHECKOUT FOLDER [--quick] [--jobs N]

There are 58 pieces of a minute at 48 kHz, and 19 of them again at 44.1 and at 96 kHz:

scenes: each of the six scenes with three seeds.
tour: all elements at one level in 13 pieces with three seeds, each with other instruments, so that
    nearly all 59 instruments are heard.
change-of-scene: a listener goes from one scene to another 20 seconds into the piece.

What has the third seed is a finished piece, which starts from silence and rings out. The pieces start
at different minutes, because the noise depends on the time and not on the seed: renders of the same
minute would not be independent.

With --quick there are only the scenes, at 48 kHz.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SCENES = ["everyday", "still", "pulse", "glass", "deep", "cover"]
SEEDS = [1, 2, 3]
LENGTH = "1:00"
USUAL_RATE = 48_000
OTHER_RATES = [44_100, 96_000]
INSTRUMENTS = {
    "noise": "brown farWind",
    "tuned-noise": "airy glassy aeolian nightAir frost",
    "drone": "slowOrgan softReed breathingOrgan breathingReed rubbedBowl hollowPipe blownBottle hummingString",
    "pads": "warmAnalogue bowedMetal softStrings breathFlutes hollowWood driftingPulse distantHorns",
    "bass": "round rubber sub velvet reedy slowAnalogue upright softUpright palmed warmSub lowTines hollow",
    "bells": "smallGlass bronze softVibes singingBowl rubbedGlass rosewood",
    "leads": "softPluck glidingSine glidingString longPluck sinePluck feltPiano softTines thumbPiano hollowHarp"
    " hollowGlide electricPiano feltUpright grandPiano",
    "percussion": "feltDrums handDrums paperDrums woodDrums skinDrums softMachine",
}
STOPS = max(len(names.split()) for names in INSTRUMENTS.values())


def scenes():
    """The name of each piece, its arguments, the changes to the controls, and the instruments if they are fixed."""
    for index, seed in enumerate(SEEDS):
        for place, scene in enumerate(SCENES):
            minute = 4 + 6 * index + place
            yield f"{scene}-{seed}", arguments(scene, seed, minute, index), [], None


def tour():
    """The same for the pieces with fixed instruments."""
    for stop in range(STOPS):
        for index, seed in enumerate(SEEDS):
            # Another seed shifts the instruments against each other.
            chosen = {}
            for place, (element, names) in enumerate(INSTRUMENTS.items()):
                names = names.split()
                chosen[element] = names[(stop + index * place) % len(names)]
            # Bells and leads take turns, and there are fewer bells.
            if index < 2:
                chosen["bells"] = None
            minute = 1 + (stop + 4 * index) % STOPS
            scene = ["everyday", "pulse", "glass"][index]
            options = arguments(scene, 100 * seed + stop, minute, index)
            yield f"tour-{stop}-{seed}", options, list(fix(minute, chosen)), chosen


def arguments(scene, seed, minute, index):
    manner = "finished-piece" if index == 2 else "heard"
    return ["--scene", scene, "--seed", str(seed), "--start", f"{minute}:00", "--as", manner]


def all_pieces(quick=False):
    """What [`render`] takes, for every piece at every rate."""
    pieces = [*scenes()] if quick else [*scenes(), *tour()]
    yield from ((USUAL_RATE, *piece) for piece in pieces)
    if quick:
        return
    for rate in OTHER_RATES:
        # Every scene once, every stop of the tour once, and all seeds.
        for number, (name, *rest) in enumerate(pieces):
            if (number + number // 3) % 3 == 0:
                yield (rate, f"{name}-{rate}", *rest)
    options = arguments("everyday", 4, 22, 0)
    yield USUAL_RATE, "change-of-scene", options, [{"at": "22:20", "scene": "pulse"}], None


def fix(minute, chosen):
    """The controls that fix the instruments, and with them the levels."""
    yield {"at": "0", "set": {"eventfulness": 800}}
    yield {"at": "0", "set": {"pulse": 700}}
    for element, instrument in chosen.items():
        element = "tunedNoise" if element == "tuned-noise" else element
        level = 600 if instrument else 0
        # The percussion rests for minutes, but not at first.
        at = f"{minute - 1}:55" if element == "percussion" else "0"
        if element == "percussion":
            yield {"at": "0", "set": {"level": {"element": element, "range": {"low": 0, "high": 0}}}}
        if instrument:
            yield {"at": "0", "set": {"instruments": {"element": element, "allowed": [instrument]}}}
        yield {"at": at, "set": {"level": {"element": element, "range": {"low": level, "high": level}}}}


def build(checkout):
    """Builds what is in the checkout now, and returns the program."""
    # The program would end up in another target folder, or come from another checkout.
    environment = {name: value for name, value in os.environ.items() if name != "CARGO_TARGET_DIR"}
    command = ["cargo", "build", "--release", "--locked", "--package", "soundscape-cli"]
    if subprocess.run(command, cwd=checkout, env=environment).returncode:
        sys.exit(f"{checkout} cannot be built")
    return Path(checkout) / "target/release/soundscape"


def render(program, folder, piece):
    rate, name, options, changes, instruments = piece
    out = Path(folder) / name
    out.mkdir(parents=True)
    if instruments:
        (out / "instruments.json").write_text(json.dumps(instruments))
    if changes:
        (out / "changes.json").write_text(json.dumps(changes))
        options = [*options, "--changes", str(out / "changes.json")]
    command = [program, "render", *options, "--length", LENGTH, "--rate", str(rate)]
    done = subprocess.run([*command, "--mix", "--stems", "--midi", "--out", out], capture_output=True, text=True)
    if done.returncode:
        raise RuntimeError(f"{name}: {done.stderr}")
    # They hold nothing to compare, and take as much space as the others.
    for path in out.glob("*.wav"):
        if path.stem != "mix" and is_silent(path):
            path.unlink()
    return name


def is_silent(path):
    with path.open("rb") as file:
        file.seek(128)
        while part := file.read(1 << 20):
            if part.count(0) != len(part):
                return False
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("checkout", type=Path)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--quick", action="store_true", help="only the scenes, at 48 kHz")
    parser.add_argument("--jobs", type=int, default=os.cpu_count(), help="renders at a time")
    options = parser.parse_args()
    program = build(options.checkout)
    # Pieces of an earlier run with other options would be compared too.
    shutil.rmtree(options.folder, ignore_errors=True)
    # A higher rate takes longer.
    pieces = sorted(all_pieces(options.quick), key=lambda piece: -piece[0])
    with ThreadPoolExecutor(options.jobs) as pool:
        for name in pool.map(lambda piece: render(program, options.folder, piece), pieces):
            print(name, flush=True)


if __name__ == "__main__":
    main()
