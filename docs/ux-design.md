# UX design

Status: settled. The feature set is in [feature-set.md](feature-set.md).

## Direction

Time runs left to right, with one row per sound and shapes coloured by the chord. The timeline is the main thing on the page. The plain-language description of the sound is a quiet supporting line. It is not a control.

Each sound's name sits level with its row. "More controls" narrows the timeline and opens space on the right, where each sound's controls appear on the same line as its row.

The next 15 seconds show planned notes for bells, leads, bass and percussion only. Elements that sound continuously have none.

"Save a stretch" offers one choice besides the format: "As heard" (default) or "As a finished piece".

After "Download", a recording stays on offer with the question "Did the file arrive?" until it is discarded, because the browser does not say whether a download was cancelled or blocked. Another recording cannot begin before that.

The sheet "Your scenes" has two buttons below "Save": "Copy as a link" and "Import from clipboard". The line below them says what happened, including when the browser refuses access to the clipboard or the clipboard holds no scene. A scene from a link behaves like one of the listener's own, and messages call it "the shared scene". A link has 50 characters after its `#`, or 56 if it allows an instrument beyond the first 32. An older copy of the page can read only the shorter ones, and finds no scene in a longer one. An address without a usable scene opens the page as usual and says nothing.

If the browser stops the sound by itself, for example because the audio device failed, the page asks once for it to go on. A short interruption passes without a word. If the sound is not back after a second, the page is paused as if the listener had pressed pause, and the place for messages about the sound says "The audio device stopped the sound. Press play to continue." The message stays until the listener presses play or another message replaces it. Playback goes on from the moment that was heard last, and so does a recording.

If the engine fails, a panel over the lower controls, where the seek question also appears, offers "Reload", "Save a report" and "Start a new piece". An unsaved recording is offered first. The report is a replay file with the moment and the reason of the failure.

The last line of the page says "powered by Tonemill" in small type and leads to Tonemill's repository, in a tab of its own so that the music goes on. On a wide page it lies in the free room below the controls, and on a narrow one beside the button for the day or night page.

Considered and dropped: the woven cloth, lines linking rows to controls, and an idle mode that hides the controls.

## Rules

- **Nothing shifts.** No element moves because another one changed its text, value or visibility. Every area, value and message has reserved space.
- **The timeline keeps its height.** Its rows stay where they are in every state; only its width changes.
- **Controls stay on the page.** They do not fade or hide when the page is left alone.
- **Changes are animated.** Anything that appears, leaves or moves does so with a short transition. With reduced motion, it fades.
- **Sliders have a fixed size.** A slider's track never depends on its value or on nearby text. While a slider is held, only the pointer moves it.
- **The seek question may take over.** It is a call to action, so it is large and obvious. The timeline stays visible with the target marked.

## Checks

The browser tests in `web/e2e` check these rules in every layout. `steady.spec.ts` fails if a control or label moves because something else changed. The page can be opened in each of its states without the engine, through `web/scripted`.
