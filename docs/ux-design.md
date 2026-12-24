# UX design

Status: settled, as shown by the combined prototype. The feature set is in [feature-set.md](feature-set.md); prototypes are in [mocks](mocks/).

## Direction

The current prototype is [combined](mocks/combined/), based on the Score prototype: time runs left to right, with one row per sound and shapes coloured by the chord. The timeline is the main thing on the page. The plain-language description of the sound is a quiet supporting line. It is not a control.

Each sound's name sits level with its row. "More controls" narrows the timeline and opens space on the right, where each sound's controls appear on the same line as its row.

The next 15 seconds show planned notes for bells, leads, bass and percussion only. Elements that sound continuously have none.

"Save a stretch" offers one choice besides the format: "As heard" (default) or "As a finished piece". The prototype does not show it.

After "Download", a recording stays on offer with the question "Did the file arrive?" until it is discarded, because the browser does not say whether a download was cancelled or blocked. Another recording cannot begin before that.

If the engine fails, a panel over the lower controls, where the seek question also appears, offers "Reload", "Save a report" and "Start a new piece". An unsaved recording is offered first. The report is a replay file with the moment and the reason of the failure.

Considered and dropped: the woven cloth, lines linking rows to controls, and an idle mode that hides the controls.

## Rules

- **Nothing shifts.** No element moves because another one changed its text, value or visibility. Every area, value and message has reserved space.
- **The timeline keeps its height.** Its rows stay where they are in every state; only its width changes.
- **Controls stay on the page.** They do not fade or hide when the page is left alone.
- **Changes are animated.** Anything that appears, leaves or moves does so with a short transition. With reduced motion, it fades.
- **Sliders have a fixed size.** A slider's track never depends on its value or on nearby text. While a slider is held, only the pointer moves it.
- **The seek question may take over.** It is a call to action, so it is large and obvious. The timeline stays visible with the target marked.

## Checks

The scripts in [mocks/checks](mocks/checks/) run headless with Playwright, for example `uv run --with playwright --with pillow python docs/mocks/checks/shift.py docs/mocks/combined`. `check.py` screenshots every state and looks for page errors, `drive.py` exercises the main interactions, and `shift.py` fails if a control or label moves because something else changed.
