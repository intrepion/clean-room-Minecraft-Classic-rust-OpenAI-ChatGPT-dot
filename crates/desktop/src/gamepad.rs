//! Maps platform-normalized controller snapshots into fixed-step game input.

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) sticks: [f32; 4],
    pub(crate) buttons: [bool; 6],
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Input {
    pub(crate) walk: [i32; 2],
    pub(crate) look: [i32; 2],
    pub(crate) jump: bool,
    pub(crate) edit: i32,
    pub(crate) material: i32,
    pub(crate) toggle_pause: bool,
}

#[derive(Default)]
pub(crate) struct Gate {
    armed: bool,
    previous: [bool; 6],
}

const DEAD_ZONE: f32 = 0.24;

fn axis(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

impl Gate {
    pub(crate) fn sample(&mut self, snapshot: Option<Snapshot>) -> Input {
        let Some(Snapshot { sticks, buttons }) = snapshot else {
            *self = Self::default();
            return Input::default();
        };
        let sticks = sticks.map(axis);
        if !self.armed {
            self.armed = sticks.iter().all(|value| value.abs() <= DEAD_ZONE)
                && !buttons.into_iter().any(|held| held);
            return Input::default();
        }

        let edge = std::array::from_fn::<_, 6, _>(|i| buttons[i] && !self.previous[i]);
        self.previous = buttons;
        let walk = |value: f32| {
            if value.abs() > DEAD_ZONE {
                value.signum() as i32
            } else {
                0
            }
        };
        let look = |value: f32| {
            let normalized = (value.abs() - DEAD_ZONE).max(0.0) / (1.0 - DEAD_ZONE);
            (value.signum() * normalized * 18.0).round() as i32
        };
        Input {
            walk: [walk(sticks[0]), walk(sticks[1])],
            look: [look(sticks[2]), -look(sticks[3])],
            jump: edge[0],
            edit: i32::from(edge[2]) - i32::from(edge[1]),
            material: i32::from(edge[4]) - i32::from(edge[3]),
            toggle_pause: edge[5],
        }
    }
}

#[cfg(feature = "gamepad")]
pub(crate) struct Controller {
    source: gilrs::Gilrs,
    selected: Option<gilrs::GamepadId>,
    gate: Gate,
}

#[cfg(feature = "gamepad")]
impl Controller {
    pub(crate) fn new() -> Result<Self, Box<gilrs::Error>> {
        Ok(Self {
            source: gilrs::Gilrs::new()?,
            selected: None,
            gate: Gate::default(),
        })
    }

    pub(crate) fn interrupt(&mut self) {
        self.gate.sample(None);
    }

    pub(crate) fn poll(&mut self) -> Input {
        use gilrs::{Axis, Button, EventType};
        for _ in 0..128 {
            match self.source.next_event() {
                Some(event) => {
                    if self.selected == Some(event.id)
                        && matches!(event.event, EventType::Disconnected)
                    {
                        self.selected = None;
                        self.interrupt();
                    }
                }
                None => {
                    let Some((id, pad)) = self
                        .source
                        .gamepads()
                        .find(|(id, _)| Some(*id) == self.selected)
                        .or_else(|| self.source.gamepads().next())
                    else {
                        self.selected = None;
                        return self.gate.sample(None);
                    };
                    if self.selected != Some(id) {
                        self.gate.sample(None);
                        self.selected = Some(id);
                    }
                    return self.gate.sample(Some(Snapshot {
                        sticks: [
                            Axis::LeftStickX,
                            Axis::LeftStickY,
                            Axis::RightStickX,
                            Axis::RightStickY,
                        ]
                        .map(|axis| pad.value(axis)),
                        buttons: [
                            Button::South,
                            Button::LeftTrigger2,
                            Button::RightTrigger2,
                            Button::LeftTrigger,
                            Button::RightTrigger,
                            Button::Start,
                        ]
                        .map(|button| pad.is_pressed(button)),
                    }));
                }
            }
        }
        // Let the next tick drain more instead of acting on a partial snapshot.
        self.gate.sample(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interruption_requires_neutral_before_stale_input_can_act() {
        let mut gate = Gate::default();
        let neutral = Snapshot::default();
        let held = Snapshot {
            sticks: [0.9, 0.0, 0.0, 0.0],
            buttons: [true, true, false, false, false, false],
        };
        assert_eq!(gate.sample(Some(held)), Input::default());
        assert_eq!(gate.sample(Some(neutral)), Input::default());
        let first = gate.sample(Some(held));
        assert_eq!(first.walk, [1, 0]);
        assert!(first.jump);
        assert_eq!(first.edit, -1);
        let repeated = gate.sample(Some(held));
        assert_eq!(repeated.walk, [1, 0]);
        assert!(!repeated.jump);
        assert_eq!(repeated.edit, 0);
        gate.sample(None);
        assert_eq!(gate.sample(Some(held)), Input::default());
        assert_eq!(gate.sample(Some(held)), Input::default());
        gate.sample(Some(neutral));
        assert_eq!(gate.sample(Some(held)), first);
    }

    #[test]
    fn start_is_a_fresh_edge_after_neutral() {
        let mut gate = Gate::default();
        let neutral = Snapshot::default();
        let start = Snapshot {
            buttons: [false, false, false, false, false, true],
            ..neutral
        };
        assert!(!gate.sample(Some(start)).toggle_pause);
        gate.sample(Some(neutral));
        assert!(gate.sample(Some(start)).toggle_pause);
        assert!(!gate.sample(Some(start)).toggle_pause);
        gate.sample(None);
        assert!(!gate.sample(Some(start)).toggle_pause);
        gate.sample(Some(neutral));
        assert!(gate.sample(Some(start)).toggle_pause);
    }

    #[test]
    fn dead_zone_and_look_scaling_do_not_change_walk_speed() {
        let mut gate = Gate::default();
        gate.sample(Some(Snapshot::default()));
        let sample = |sticks| Snapshot {
            sticks,
            ..Default::default()
        };
        assert_eq!(
            gate.sample(Some(sample([DEAD_ZONE, -0.1, 0.0, 0.0]))),
            Input::default()
        );
        let medium = gate.sample(Some(sample([0.5, -0.5, 0.5, 0.5])));
        let full = gate.sample(Some(sample([1.0, -1.0, 1.0, 1.0])));
        assert_eq!(medium.walk, full.walk);
        assert_eq!(full.walk, [1, -1]);
        assert!((1..18).contains(&medium.look[0]));
        assert_eq!(full.look, [18, -18]);
    }

    #[test]
    fn opposing_actions_cancel_and_nonfinite_axes_are_neutral() {
        let mut gate = Gate::default();
        gate.sample(Some(Snapshot::default()));
        assert_eq!(
            gate.sample(Some(Snapshot {
                sticks: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0],
                buttons: [false, true, true, true, true, false],
            })),
            Input::default()
        );
        gate.sample(Some(Snapshot::default()));
        let input = gate.sample(Some(Snapshot {
            sticks: [0.0; 4],
            buttons: [false, false, true, false, true, false],
        }));
        assert_eq!([input.edit, input.material], [1, 1]);
    }
}
