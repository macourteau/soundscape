"""Tests of the same-sound tool. Run them in this folder with `python3 -m unittest`."""

import contextlib
import io
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import numpy as np
from scipy.io import wavfile

import describe as d
import differences
import render
import same_sound

SECONDS = 12
NONE = np.zeros((2, SECONDS * d.RATE), np.float32)


def noise(seed):
    return np.random.default_rng(seed).normal(0, 0.05, NONE.shape).astype(np.float32)


def gain(decibels):
    return np.float32(10 ** (decibels / 20))


def midi(pitch):
    """A file with one note of Bells, which starts after a second and lasts for one."""
    name = b"\x00\xff\x03\x05Bells"
    # 960 ticks per beat of half a second.
    note = b"\x8f\x00\x90" + bytes([pitch, 100]) + b"\x8f\x00\x80" + bytes([pitch, 0])
    track = name + note + b"\x00\xff\x2f\x00"
    header = b"MThd" + struct.pack(">IHHH", 6, 1, 1, 960)
    return header + b"MTrk" + struct.pack(">I", len(track)) + track


def compare(a, b, mix=None):
    return differences.compare(a, b, [], a if mix is None else mix, None)


class Compare(unittest.TestCase):
    """What the tool says of two sounds."""

    def relation(self, a, b, mix=None):
        return compare(a, b, mix)[0]

    def test_follows_as_long_as_nothing_is_off_by_more_than_30_db_below_it(self):
        sound = noise(1)
        self.assertEqual(self.relation(sound, sound.copy()), "exact")
        # Noise has quiet moments, in which the other one stands out.
        self.assertEqual(self.relation(sound, sound + gain(-60) * noise(2)), "follows")
        self.assertEqual(self.relation(sound, sound + gain(-20) * noise(2)), "changed")
        self.assertEqual(self.relation(sound, sound * gain(0.25)), "follows")
        self.assertEqual(self.relation(sound, sound * gain(0.3)), "changed")

    def test_a_short_fault_in_one_band_counts(self):
        sound = noise(1)
        there = slice(5 * d.RATE, 5 * d.RATE + d.RATE // 2)
        time = np.arange(d.RATE // 2) / d.RATE
        faulty = sound.copy()
        faulty[:, there] += np.float32(0.01 * np.sin(2 * np.pi * 3000 * time) * np.hanning(len(time)))
        self.assertEqual(self.relation(sound, faulty), "changed")

    def test_other_noise_is_redrawn_and_measured(self):
        relation, _, signed, _ = compare(noise(1), noise(2) * gain(3))
        self.assertEqual(relation, "redrawn")
        self.assertAlmostEqual(signed["level"][0], 3, delta=0.1)

    def test_what_nobody_hears_is_silent(self):
        self.assertEqual(self.relation(NONE, NONE), "silent")
        quiet = gain(-60) * noise(1)
        self.assertEqual(self.relation(quiet, gain(-60) * noise(2), mix=noise(3)), "silent")
        self.assertEqual(self.relation(NONE, noise(1)), "redrawn")

    def test_a_piece_that_ends_earlier_is_different(self):
        self.assertEqual(self.relation(noise(1), noise(1)[:, : 10 * d.RATE]), "redrawn")

    def test_a_stem_can_be_longer_than_the_first_mix(self):
        mix = noise(3)[:, : 10 * d.RATE]
        self.assertEqual(self.relation(NONE, noise(1), mix=mix), "redrawn")
        self.assertEqual(self.relation(noise(1), NONE, mix=mix), "redrawn")


class Folders(unittest.TestCase):
    """What the program says of two folders."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def write(self, build, stems, pitch=60, piece="deep-1", rate=d.RATE):
        folder = self.folder / build / piece
        folder.mkdir(parents=True)
        for stem, sound in stems.items():
            wavfile.write(folder / f"{stem}.wav", rate, sound.T)
        (folder / "notes.mid").write_bytes(midi(pitch))

    def answer(self):
        """Whether the program passes, and what it prints."""
        printed = io.StringIO()
        arguments = ["same_sound.py", str(self.folder / "before"), str(self.folder / "after"), "--jobs", "2"]
        with mock.patch("sys.argv", arguments), contextlib.redirect_stdout(printed):
            with self.assertRaises(SystemExit) as end:
                same_sound.main()
        return not end.exception.code, printed.getvalue()

    def test_same_if_every_stem_is(self):
        self.write("before", {"mix": noise(1), "bells": noise(2)})
        self.write("after", {"mix": noise(1) * gain(0.1), "bells": noise(2)})
        passes, text = self.answer()
        self.assertTrue(passes, text)
        self.assertIn("Verdict: same", text)

    def test_a_stem_that_is_silent_at_one_rate_is_named(self):
        self.write("before", {"mix": noise(1), "bells": noise(2)})
        self.write("before", {"mix": noise(1)}, piece="deep-1-44100", rate=44_100)
        (self.folder / "after").symlink_to(self.folder / "before")
        passes, text = self.answer()
        self.assertTrue(passes, text)
        [others] = [line for line in text.splitlines() if "at 44100 Hz" in line]
        self.assertIn(" bells,", others)
        [usual] = [line for line in text.splitlines() if "at 48000 Hz" in line]
        self.assertNotIn(" bells,", usual)

    def test_a_level_is_told_where_it_matters_too_little_to_be_listed(self):
        self.write("before", {"mix": noise(1), "bells": noise(2)})
        self.write("after", {"mix": noise(1), "bells": noise(2) * gain(0.4)})
        passes, text = self.answer()
        self.assertFalse(passes)
        self.assertRegex(text, r"\n  bells .* \+0\.40 dB\n")

    def test_one_louder_stem_is_named_with_its_level(self):
        self.write("before", {"mix": noise(1), "bells": noise(2)})
        self.write("after", {"mix": noise(1), "bells": noise(2) * gain(0.8)})
        passes, text = self.answer()
        self.assertFalse(passes)
        self.assertIn("Verdict: different", text)
        self.assertRegex(text, r"level +bells, mean of 1: \+0\.8 dB\n")

    def test_a_stem_that_only_one_build_has_is_different(self):
        self.write("before", {"mix": noise(1), "bells": noise(2)})
        self.write("after", {"mix": noise(1)})
        self.assertFalse(self.answer()[0])

    def test_other_notes_are_different(self):
        self.write("before", {"mix": noise(1)})
        self.write("after", {"mix": noise(1)}, pitch=61)
        passes, text = self.answer()
        self.assertFalse(passes)
        self.assertIn("Notes: different in deep-1", text)

    def test_notes_are_read_with_their_times(self):
        self.write("before", {"mix": noise(1)})
        notes, _ = d.read_notes(self.folder / "before/deep-1/notes.mid")
        self.assertEqual(notes, {"bells": [(1.0, 2.0, 60, 100)]})

    def test_other_renders_are_refused(self):
        self.write("before", {"mix": noise(1)})
        self.write("after", {"mix": noise(1)}, piece="deep-2")
        with self.assertRaises(SystemExit) as end:
            same_sound.compare_folders(self.folder / "before", self.folder / "after")
        self.assertIn("same renders", str(end.exception.code))


class Pieces(unittest.TestCase):
    """What is rendered."""

    def test_a_third_is_rendered_at_other_rates_too(self):
        pieces = list(render.all_pieces())
        names = [name for _, name, *_ in pieces]
        self.assertEqual(len(set(names)), len(names))
        self.assertEqual([rate for rate, *_ in pieces].count(48_000), 58)
        for rate in (44_100, 96_000):
            there = [name for other, name, *_ in pieces if other == rate]
            self.assertEqual(len(there), 19)
            stops = sorted(name.rsplit("-", 2)[0] for name in there)
            tour = [f"tour-{stop}" for stop in range(render.STOPS)]
            self.assertEqual(stops, sorted([*render.SCENES, *tour]))
        self.assertEqual(len(list(render.all_pieces(quick=True))), 18)

    def test_every_element_plays_at_every_rate(self):
        pieces = list(render.all_pieces())
        for rate in (48_000, 44_100, 96_000):
            chosen = [fixed for other, *_, fixed in pieces if other == rate and fixed]
            for element in render.INSTRUMENTS:
                self.assertTrue(any(one[element] for one in chosen), f"{element} at {rate}")

    def test_every_instrument_plays_at_the_usual_rate(self):
        chosen = [fixed for rate, *_, fixed in render.all_pieces() if rate == 48_000 and fixed]
        for element, names in render.INSTRUMENTS.items():
            self.assertEqual({one[element] for one in chosen} - {None}, set(names.split()))


if __name__ == "__main__":
    unittest.main()
