//! How buses are connected.
//!
//! Every bus has one destination, where its whole output goes, and any number of sends, which add a
//! copy at some level to another bus. The connections must not form a loop, because a bus can only
//! be processed after everything that feeds it. Feedback belongs inside an effect, as in the echo.

use std::ops::{Index, IndexMut};

use serde::{Deserialize, Serialize};

use super::glue::GlueSettings;
use crate::{effects::SlotSettings, element::Element};

/// A place where sound is added up, processed and passed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusId {
    /// What the tracks of one element play.
    Element(Element),
    /// The shared reverb.
    Reverb,
    /// The shared echo, with repeats on the beat.
    Echo,
    /// The shared echo whose repeats alternate between left and right.
    PingPongEcho,
    /// The shared echo that repeats single phrases bars later.
    LongEcho,
}

impl BusId {
    const COUNT: usize = Element::ALL.len() + 4;

    /// Every bus.
    pub fn all() -> impl Iterator<Item = Self> {
        let elements = Element::ALL.into_iter().map(Self::Element);
        elements.chain([Self::Reverb, Self::Echo, Self::PingPongEcho, Self::LongEcho])
    }

    /// The place of the bus in [`all`](Self::all).
    const fn index(self) -> usize {
        match self {
            Self::Element(element) => element as usize,
            Self::Reverb => Element::ALL.len(),
            Self::Echo => Element::ALL.len() + 1,
            Self::PingPongEcho => Element::ALL.len() + 2,
            Self::LongEcho => Element::ALL.len() + 3,
        }
    }
}

/// One value for each bus, indexed by [`BusId`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct PerBus<T>([T; BusId::COUNT]);

impl<T: Copy> PerBus<T> {
    /// The same value for every bus.
    pub(super) const fn all(value: T) -> Self {
        Self([value; BusId::COUNT])
    }
}

impl<T> PerBus<T> {
    /// Computes the value of every bus.
    pub(super) fn from_fn(mut value: impl FnMut(BusId) -> T) -> Self {
        let mut ids = BusId::all();
        Self([(); BusId::COUNT].map(|()| value(ids.next().expect("there are as many buses"))))
    }
}

impl<T> Index<BusId> for PerBus<T> {
    type Output = T;

    fn index(&self, id: BusId) -> &T {
        &self.0[id.index()]
    }
}

impl<T> IndexMut<BusId> for PerBus<T> {
    fn index_mut(&mut self, id: BusId) -> &mut T {
        &mut self.0[id.index()]
    }
}

/// Where the output of a bus goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Destination {
    Bus(BusId),
    Master,
}

/// The connections and effects of one bus.
#[derive(Debug, Clone, Copy)]
pub(super) struct Route {
    pub(super) effects: &'static [SlotSettings],
    pub(super) destination: Destination,
    /// Buses that get a copy, and at what level. Copies are taken after the effects and the level
    /// of this bus.
    pub(super) sends: &'static [(BusId, f32)],
}

impl Route {
    fn feeds(&self, id: BusId) -> bool {
        self.destination == Destination::Bus(id) || self.sends.iter().any(|&(to, _)| to == id)
    }

    fn listens_to(&self, id: BusId) -> bool {
        self.effects
            .iter()
            .any(|slot| slot.listens_to.contains(&id))
    }
}

/// The connections and effects of the whole mixer.
#[derive(Clone, Copy)]
pub(super) struct Routing {
    pub(super) bus: fn(BusId) -> Route,
    pub(super) glue: Option<GlueSettings>,
    pub(super) master: &'static [SlotSettings],
}

impl Routing {
    /// Every bus, each after all those that feed it and those that its effects listen to.
    pub(super) fn order(&self) -> Result<Vec<BusId>, RoutingLoop> {
        let mut waiting: Vec<_> = BusId::all().collect();
        let mut order = Vec::with_capacity(waiting.len());
        while !waiting.is_empty() {
            let has_to_wait = |&id: &BusId| {
                let mut others = waiting.iter();
                others.any(|&from| (self.bus)(from).feeds(id) || (self.bus)(id).listens_to(from))
            };
            let Some(next) = waiting.iter().position(|id| !has_to_wait(id)) else {
                return Err(RoutingLoop(waiting));
            };
            order.push(waiting.remove(next));
        }
        Ok(order)
    }
}

/// Buses feed or listen to each other in a circle.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("the routing has a loop among these buses, or ahead of them: {0:?}")]
pub(super) struct RoutingLoop(Vec<BusId>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::EffectSettings;

    const DRONE: BusId = BusId::Element(Element::Drone);
    const PADS: BusId = BusId::Element(Element::Pads);

    const fn route(destination: Destination, sends: &'static [(BusId, f32)]) -> Route {
        Route {
            effects: &[],
            destination,
            sends,
        }
    }

    const fn routing(bus: fn(BusId) -> Route) -> Routing {
        Routing {
            bus,
            glue: None,
            master: &[],
        }
    }

    #[test]
    fn a_bus_comes_after_everything_that_feeds_it() {
        let routing = routing(|id| match id {
            DRONE => route(Destination::Bus(PADS), &[(BusId::Reverb, 1.0)]),
            BusId::Reverb => route(Destination::Bus(BusId::Echo), &[]),
            BusId::Echo => route(Destination::Master, &[(DRONE, 1.0)]),
            _ => route(Destination::Master, &[]),
        });
        assert!(
            routing.order().is_err(),
            "drone, reverb and echo feed each other"
        );

        let routing = Routing {
            bus: |id| match id {
                PADS => route(Destination::Bus(BusId::Echo), &[(DRONE, 0.5)]),
                BusId::Echo => route(Destination::Bus(BusId::Reverb), &[(DRONE, 0.5)]),
                _ => route(Destination::Master, &[]),
            },
            ..routing
        };
        let order = routing.order().expect("no loop");
        assert_eq!(order.len(), BusId::COUNT);
        let place = |id| order.iter().position(|&other| other == id);
        assert!(place(PADS) < place(BusId::Echo));
        assert!(place(BusId::Echo) < place(BusId::Reverb));
        assert!(place(BusId::Echo) < place(DRONE));
    }

    #[test]
    fn a_bus_must_not_feed_itself() {
        let by_send = routing(|id| match id {
            BusId::Echo => route(Destination::Master, &[(BusId::Echo, 0.1)]),
            _ => route(Destination::Master, &[]),
        });
        let by_destination = routing(|id| match id {
            BusId::Echo => route(Destination::Bus(BusId::Echo), &[]),
            _ => route(Destination::Master, &[]),
        });
        for routing in [by_send, by_destination] {
            assert_eq!(routing.order(), Err(RoutingLoop(vec![BusId::Echo])));
        }
    }

    /// A route for a bus with an effect that listens to others.
    const fn listening(effects: &'static [SlotSettings]) -> Route {
        Route {
            effects,
            ..route(Destination::Master, &[])
        }
    }

    const TO_DRONE: &[SlotSettings] =
        &[SlotSettings::only(EffectSettings::MonoBass).listening_to(&[DRONE])];
    const TO_PADS: &[SlotSettings] =
        &[SlotSettings::only(EffectSettings::MonoBass).listening_to(&[BusId::Echo, PADS])];

    #[test]
    fn a_bus_comes_after_those_that_it_listens_to() {
        let routing = routing(|id| match id {
            BusId::Element(Element::Noise) => listening(TO_PADS),
            PADS => listening(TO_DRONE),
            _ => route(Destination::Master, &[]),
        });
        let order = routing.order().expect("no loop");
        let place = |id| order.iter().position(|&other| other == id);
        let noise = place(BusId::Element(Element::Noise));
        assert!(place(DRONE) < place(PADS) && place(PADS) < noise);
        assert!(place(BusId::Echo) < noise);
    }

    #[test]
    fn listening_in_a_circle_is_refused() {
        let itself = routing(|id| match id {
            DRONE => listening(TO_DRONE),
            _ => route(Destination::Master, &[]),
        });
        assert_eq!(itself.order(), Err(RoutingLoop(vec![DRONE])));
        let each_other = routing(|id| match id {
            DRONE => listening(TO_PADS),
            PADS => listening(TO_DRONE),
            _ => route(Destination::Master, &[]),
        });
        assert_eq!(each_other.order(), Err(RoutingLoop(vec![DRONE, PADS])));
        // The drone would hear what it plays itself.
        let what_it_feeds = routing(|id| match id {
            DRONE => Route {
                sends: &[(PADS, 0.1)],
                ..listening(TO_PADS)
            },
            _ => route(Destination::Master, &[]),
        });
        assert_eq!(what_it_feeds.order(), Err(RoutingLoop(vec![DRONE, PADS])));
    }

    #[test]
    fn index_and_order_agree() {
        let ids = PerBus::from_fn(|id| id);
        assert!(BusId::all().all(|id| ids[id] == id));
    }
}
