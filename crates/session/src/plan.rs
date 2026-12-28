use soundscape_engine::{
    Composition, Engine,
    audio::{BLOCK, SAMPLE_RATE},
    event::TimedEvent,
    time::SampleTime,
};

use crate::message::{LoggedChange, Update};

/// How far ahead the page sees notes.
const AHEAD: u64 = 15 * SAMPLE_RATE as u64;

/// The events to come, as the page knows them.
///
/// It only deals with what lies after the recorded timeline: during a replay, the recorded events
/// already show what comes next.
#[derive(Debug)]
pub(crate) struct Plan {
    /// The music as far as it is planned. None after something changed, until
    /// [`renew`](Self::renew).
    preview: Option<Composition>,
    events: Vec<TimedEvent>,
    /// The page knows everything before this moment.
    until: SampleTime,
}

impl Plan {
    /// A plan for a page that knows nothing after this moment.
    pub(crate) const fn from(until: SampleTime) -> Self {
        Self {
            preview: None,
            events: Vec::new(),
            until,
        }
    }

    /// Notes that the events to come may be different ones.
    pub(crate) fn invalidate(&mut self) {
        self.preview = None;
    }

    pub(crate) const fn is_valid(&self) -> bool {
        self.preview.is_some()
    }

    /// Plans again from the engine's next block. Returns what is news to the page.
    pub(crate) fn renew(
        &mut self,
        engine: &Engine,
        log: &[LoggedChange],
        recorded: SampleTime,
    ) -> Option<Update> {
        let now = engine.time();
        let end = now + AHEAD;
        let mut preview = engine.composition().clone();
        let mut events = Vec::new();
        write(&mut preview, log, now, end, &mut events);
        self.preview = Some(preview);

        let known = |timed: &&TimedEvent| {
            timed.time >= recorded && timed.time < self.until && timed.time < end
        };
        let changed = !events
            .iter()
            .filter(known)
            .eq(self.events.iter().filter(known));
        if changed {
            self.events.clear();
            self.until = recorded;
        }
        self.add(events, end, changed)
    }

    /// Plans as far ahead again after the engine has played a block.
    pub(crate) fn extend(&mut self, now: SampleTime, log: &[LoggedChange]) -> Option<Update> {
        let preview = self.preview.as_mut()?;
        let end = now + AHEAD;
        let mut events = Vec::new();
        write(preview, log, now + (AHEAD - BLOCK as u64), end, &mut events);
        self.events.retain(|timed| timed.time >= now);
        self.add(events, end, false)
    }

    /// Takes in the events before `end` that the page does not know yet. Even if there are none,
    /// that is news when the plan has changed.
    fn add(
        &mut self,
        mut events: Vec<TimedEvent>,
        end: SampleTime,
        changed: bool,
    ) -> Option<Update> {
        let from = self.until;
        self.until = from.max(end);
        events.retain(|timed| timed.time >= from);
        self.events.extend_from_slice(&events);
        (changed || !events.is_empty()).then_some(Update::Planned { from, events })
    }
}

/// Writes the music from one moment to another, with the changes logged for that time.
pub(crate) fn write(
    music: &mut Composition,
    log: &[LoggedChange],
    from: SampleTime,
    to: SampleTime,
    events: &mut Vec<TimedEvent>,
) {
    let first = log.partition_point(|logged| logged.time < from);
    for logged in log[first..].iter().take_while(|logged| logged.time < to) {
        music.advance(logged.time, events);
        music
            .apply(logged.change)
            .expect("only valid changes are logged");
    }
    music.advance(to, events);
}
