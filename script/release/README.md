# Soundscape

`soundscape` writes endless ambient music to files: a mix, one audio file per element, and the notes as MIDI.

```sh
soundscape scenes
soundscape render --scene pulse --seed 7 --length 10:00 --out pulse
```

The first command lists the scenes. The second writes ten minutes of Pulse to `pulse/mix.wav`, about 170 MB. `soundscape render --help` describes every option.

The program is a single file that needs no installation, so you can put it in any folder of your `PATH`. On Windows it is `soundscape.exe`.

The page that plays the same music in a browser saves replay files, which `soundscape render --replay FILE` turns into audio. A page and a program with different versions of the engine can make different music from the same file. The program says so when that is the case.

Source, questions and reports: <https://github.com/macourteau/soundscape>

## License

`MIT OR Apache-2.0`, in `LICENSE-MIT` and `LICENSE-APACHE`. The licenses of the libraries in the program are in `licenses.txt`, and those of the Rust standard library in `licenses-rust.html`.
