//! How to switch the printer on, shown while it is awaited, in two steps: the cable goes in and the
//! light blinks red (charging), then a finger holds the button until the light blinks green.
//! Everything here is a pure function of time; `ui` only draws it.

/// How long the button is held, in seconds: what the real printer asks for.
pub const HOLD: f64 = 3.0;
/// The plug going in, and coming out again before it all starts over.
const PLUG: f64 = 0.6;
/// Step 1, the plug's way in included.
const STEP_ONE: f64 = 3.0;
/// The steady green light alone, before the finger comes: the state that confuses people.
const STEADY: f64 = 0.6;
/// The finger coming down, and going away again.
const MOVE: f64 = 0.4;
/// The light left blinking after the hold, the finger's way out included.
const REST: f64 = 1.9;
const CYCLE: f64 = STEP_ONE + STEADY + MOVE + HOLD + REST + PLUG;
/// One blink, on and off.
const BLINK: f64 = 0.5;

/// The moments the two waiting scenes are caught at: the red light lit, and the button half way
/// through its press.
pub const CABLE_IN: f64 = PLUG + 1.1;
pub const HALF_WAY: f64 = STEP_ONE + STEADY + MOVE + 1.5;

/// What the printer's light shows right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Off,
    /// Charging.
    Red,
    Green,
}

/// One instant of the demonstration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coach {
    /// Which of the two steps this is: 1 or 2.
    pub step: u8,
    /// 0 with the plug out of the port, 1 with it in.
    pub plug: f32,
    /// 0 with the finger out of sight, 1 with it on the button.
    pub finger: f32,
    /// How much of the hold is done, 0 to 1, while the button is down.
    pub hold: Option<f32>,
    /// The seconds counted so far: 1, 2, 3.
    pub count: u8,
    pub light: Light,
}

impl Coach {
    /// The still picture for a window without effects: the finger on the button, and how long.
    pub const STILL: Coach = Coach { step: 2, plug: 1.0, finger: 1.0, hold: Some(1.0), count: HOLD as u8, light: Light::Green };

    /// The demonstration `t` seconds after it began; it repeats for as long as the printer is awaited.
    pub fn at(t: f64) -> Coach {
        let mut t = t.max(0.0) % CYCLE;
        let one = Coach { step: 1, plug: 1.0, finger: 0.0, hold: None, count: 0, light: Light::Off };
        if t < PLUG {
            return Coach { plug: ease(t / PLUG), ..one };
        }
        if t < STEP_ONE {
            return Coach { light: blink(t - PLUG, Light::Red), ..one };
        }
        t -= STEP_ONE;
        let two = Coach { step: 2, light: Light::Green, ..one };
        if t < STEADY {
            return two;
        }
        t -= STEADY;
        if t < MOVE {
            return Coach { finger: ease(t / MOVE), ..two };
        }
        t -= MOVE;
        if t < HOLD {
            return Coach { finger: 1.0, hold: Some((t / HOLD) as f32), count: t as u8 + 1, ..two };
        }
        t -= HOLD;
        if t < REST {
            // Switched on: the light blinks from the very moment the hold is complete.
            return Coach { finger: ease(1.0 - t / MOVE), count: HOLD as u8, light: blink(t + BLINK / 2.0, Light::Green), ..two };
        }
        t -= REST;
        Coach { plug: ease(1.0 - t / PLUG), light: Light::Off, ..two }
    }
}

/// `light` on for the first half of every blink, off for the second.
fn blink(t: f64, light: Light) -> Light {
    if t % BLINK < BLINK / 2.0 { light } else { Light::Off }
}

/// A soft start and a soft stop.
fn ease(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0);
    (x * x * (3.0 - 2.0 * x)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One whole turn, in steps of a hundredth of a second.
    fn turn() -> impl Iterator<Item = (f64, Coach)> {
        (0..(CYCLE * 100.0).round() as u32).map(|i| i as f64 / 100.0 + 0.005).map(|t| (t, Coach::at(t)))
    }

    #[test]
    fn the_button_is_held_for_three_seconds() {
        assert_eq!(turn().filter(|(_, c)| c.hold.is_some()).count(), 300, "three seconds in hundredths");
        assert!(turn().all(|(_, c)| c.hold.is_none() || (c.finger == 1.0 && c.plug == 1.0)), "the ring only fills with the finger on the button");
        for second in 1..=3u8 {
            assert_eq!(turn().filter(|(_, c)| c.hold.is_some() && c.count == second).count(), 100, "second {second}");
        }
    }

    #[test]
    fn the_cable_comes_first_and_the_light_blinks_red() {
        let lights: Vec<Light> = turn().filter(|(t, _)| *t < STEP_ONE).map(|(_, c)| c.light).collect();
        assert!(lights.contains(&Light::Red) && lights.contains(&Light::Off) && !lights.contains(&Light::Green));
        assert!(turn().filter(|(_, c)| c.light != Light::Off).all(|(_, c)| c.plug == 1.0), "no light without the cable");
        assert!(turn().filter(|(_, c)| c.step == 1).all(|(_, c)| c.finger == 0.0), "no finger yet");
        assert_eq!(Coach::at(0.0).plug, 0.0);
    }

    #[test]
    fn the_light_is_steady_green_until_the_hold_is_done_and_blinks_after_it() {
        let end = STEP_ONE + STEADY + MOVE + HOLD;
        assert!(turn().filter(|(t, _)| *t > STEP_ONE && *t < end).all(|(_, c)| c.light == Light::Green), "steady up to the end of the hold");
        let after: Vec<Light> = turn().filter(|(t, _)| *t > end && *t < end + REST).map(|(_, c)| c.light).collect();
        assert!(after.contains(&Light::Green) && after.contains(&Light::Off) && !after.contains(&Light::Red), "then it blinks green");
        assert_eq!(after[0], Light::Off, "and the change is seen at once");
    }

    #[test]
    fn it_starts_over_and_the_scenes_catch_the_right_moments() {
        assert_eq!(Coach::at(CYCLE - 0.01).finger, 0.0);
        assert!(Coach::at(CYCLE - 0.01).plug < 0.1, "the plug is out before it goes in again");
        assert_eq!(Coach::at(-3.0), Coach::at(0.0));
        let cable = Coach::at(CABLE_IN);
        assert_eq!((cable.step, cable.plug, cable.light), (1, 1.0, Light::Red));
        let mid = Coach::at(HALF_WAY);
        assert!(mid.hold.is_some_and(|h| h > 0.4 && h < 0.6) && mid.count == 2, "{mid:?}");
    }
}
