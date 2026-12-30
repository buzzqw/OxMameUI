//! Gamepads and arcade sticks. What is pressed on them is handed to egui as
//! the key that does the same, so every screen that works with the keyboard
//! works with them.

use crate::models::{GamepadAction, GamepadSettings};
use eframe::egui::{self, Key};
use gilrs::{Axis, Button, EventType, Gilrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often the listener wakes up to notice that the window closed.
const IDLE_WAIT: Duration = Duration::from_millis(50);

const REPEAT_AFTER: Duration = Duration::from_millis(380);
const REPEAT_EVERY: Duration = Duration::from_millis(75);
/// How far a stick has to move, and how far back it has to come.
const PUSHED: f32 = 0.6;
const RELEASED: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    key: Key,
    shift: bool,
    repeat: bool,
}

#[derive(Default)]
pub struct Gamepad {
    presses: Option<mpsc::Receiver<Press>>,
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    settings: Arc<Mutex<GamepadSettings>>,
}

impl Drop for Gamepad {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Gamepad {
    /// Listen on a thread of its own, which sleeps until something is pressed
    /// and then wakes the window.
    pub fn start(ctx: &egui::Context, settings: &GamepadSettings) -> Self {
        let (sender, presses) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let thread_connected = Arc::clone(&connected);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let settings = Arc::new(Mutex::new(settings.clone()));
        let thread_settings = Arc::clone(&settings);
        let ctx = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("gamepad".to_string())
            .spawn(move || {
                listen(
                    &ctx,
                    &sender,
                    &thread_connected,
                    &thread_stop,
                    &thread_settings,
                )
            })
            .ok();
        let has_thread = thread.is_some();
        Self {
            presses: has_thread.then_some(presses),
            connected,
            stop,
            thread,
            settings,
        }
    }

    /// Take over changed gamepad bindings without restarting the listener.
    pub fn update_settings(&self, settings: &GamepadSettings) {
        let mut current = self.settings.lock().unwrap_or_else(PoisonError::into_inner);
        if *current != *settings {
            *current = settings.clone();
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// Add what was pressed to the input of this frame. Presses made while
    /// `accept` is false belong to the running game and are thrown away.
    ///
    /// The shoulder buttons change list where there are `lists`; elsewhere Tab
    /// would wander between buttons, so they page instead.
    pub fn feed(&self, input: &mut egui::RawInput, accept: bool, lists: bool) {
        let Some(presses) = &self.presses else {
            return;
        };
        for press in presses.try_iter() {
            if !accept {
                continue;
            }
            let mut press = press;
            if press.key == Key::Tab && !lists {
                press.key = if press.shift {
                    Key::PageUp
                } else {
                    Key::PageDown
                };
                press.shift = false;
            }
            let modifiers = if press.shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            for pressed in [true, false] {
                input.events.push(egui::Event::Key {
                    key: press.key,
                    physical_key: None,
                    pressed,
                    repeat: pressed && press.repeat,
                    modifiers,
                });
            }
        }
    }
}

impl GamepadAction {
    fn binding(self) -> Option<(Key, bool)> {
        Some(match self {
            Self::Enter => (Key::Enter, false),
            Self::Escape => (Key::Escape, false),
            Self::Favorite => (Key::Space, false),
            Self::Info => (Key::I, false),
            Self::ArcadeMode => (Key::F11, false),
            Self::PreviousList => (Key::Tab, true),
            Self::NextList => (Key::Tab, false),
            Self::PageUp => (Key::PageUp, false),
            Self::PageDown => (Key::PageDown, false),
            Self::Up => (Key::ArrowUp, false),
            Self::Down => (Key::ArrowDown, false),
            Self::Left => (Key::ArrowLeft, false),
            Self::Right => (Key::ArrowRight, false),
            Self::None => return None,
        })
    }
}

fn key_for(button: Button, settings: &GamepadSettings) -> Option<(Key, bool)> {
    let action = match button {
        Button::South => settings.south,
        Button::East => settings.east,
        Button::West => settings.west,
        Button::North => settings.north,
        Button::Start => settings.start,
        Button::Mode => settings.mode,
        Button::LeftTrigger => settings.left_bumper,
        Button::RightTrigger => settings.right_bumper,
        Button::LeftTrigger2 => settings.left_trigger,
        Button::RightTrigger2 => settings.right_trigger,
        Button::LeftThumb => settings.left_thumb,
        Button::RightThumb => settings.right_thumb,
        Button::DPadUp => settings.dpad_up,
        Button::DPadDown => settings.dpad_down,
        Button::DPadLeft => settings.dpad_left,
        Button::DPadRight => settings.dpad_right,
        _ => return None,
    };
    action.binding()
}

/// Keys worth repeating while they are held.
fn repeats(key: Key) -> bool {
    matches!(
        key,
        Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::PageUp
            | Key::PageDown
    )
}

/// A stick read as four buttons, with some slack so that it does not flicker.
#[derive(Default)]
struct Stick {
    x: Option<Key>,
    y: Option<Key>,
}

enum StickChange {
    Pressed(Key),
    Released(Key),
}

impl Stick {
    fn moved(&mut self, axis: Axis, value: f32) -> Option<StickChange> {
        let (held, negative, positive) = match axis {
            Axis::LeftStickX | Axis::DPadX => (&mut self.x, Key::ArrowLeft, Key::ArrowRight),
            Axis::LeftStickY | Axis::DPadY => (&mut self.y, Key::ArrowDown, Key::ArrowUp),
            _ => return None,
        };
        let pushed = if value >= PUSHED {
            Some(positive)
        } else if value <= -PUSHED {
            Some(negative)
        } else {
            None
        };
        match (*held, pushed) {
            (before, Some(key)) if before != Some(key) => {
                *held = Some(key);
                Some(StickChange::Pressed(key))
            }
            (Some(key), None) if value.abs() < RELEASED => {
                *held = None;
                Some(StickChange::Released(key))
            }
            _ => None,
        }
    }
}

fn listen(
    ctx: &egui::Context,
    sender: &mpsc::Sender<Press>,
    connected: &AtomicBool,
    stop: &AtomicBool,
    settings: &Mutex<GamepadSettings>,
) {
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(error) => {
            eprintln!("Gamepads are not available: {error}");
            return;
        }
    };
    connected.store(gilrs.gamepads().next().is_some(), Ordering::Relaxed);
    let mut stick = Stick::default();
    let mut held: Option<(Key, Instant)> = None;
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let wait = held
            .map(|(_, due)| due.saturating_duration_since(Instant::now()))
            .map(|wait| wait.max(Duration::from_millis(1)))
            .unwrap_or(IDLE_WAIT);
        let mut pressed = None;
        match gilrs
            .next_event_blocking(Some(wait))
            .map(|event| event.event)
        {
            Some(EventType::ButtonPressed(button, _)) => {
                let mapping = settings.lock().unwrap_or_else(PoisonError::into_inner);
                pressed = key_for(button, &mapping);
            }
            Some(EventType::ButtonReleased(button, _)) => {
                let mapping = settings.lock().unwrap_or_else(PoisonError::into_inner);
                if key_for(button, &mapping).map(|(key, _)| key) == held.map(|(key, _)| key) {
                    held = None;
                }
            }
            Some(EventType::AxisChanged(axis, value, _)) => match stick.moved(axis, value) {
                Some(StickChange::Pressed(key)) => pressed = Some((key, false)),
                Some(StickChange::Released(key)) => {
                    held = held.filter(|(held, _)| *held != key);
                }
                None => {}
            },
            Some(EventType::Connected | EventType::Disconnected) => {
                held = None;
                stick = Stick::default();
                connected.store(gilrs.gamepads().next().is_some(), Ordering::Relaxed);
                ctx.request_repaint();
            }
            _ => {}
        }
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let press = next_press(&mut held, pressed, Instant::now());
        if let Some(press) = press {
            if sender.send(press).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

/// Keep an already-held navigation key repeating when an unrelated button is
/// tapped, and start repeating only keys worth repeating.
fn next_press(
    held: &mut Option<(Key, Instant)>,
    pressed: Option<(Key, bool)>,
    now: Instant,
) -> Option<Press> {
    if let Some((key, shift)) = pressed {
        if repeats(key) {
            *held = Some((key, now + REPEAT_AFTER));
        }
        return Some(Press {
            key,
            shift,
            repeat: false,
        });
    }
    if let Some((key, due)) = *held
        && now >= due
    {
        *held = Some((key, now + REPEAT_EVERY));
        return Some(Press {
            key,
            shift: false,
            repeat: true,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick_change(stick: &mut Stick, axis: Axis, value: f32) -> Option<(Key, bool)> {
        match stick.moved(axis, value) {
            Some(StickChange::Pressed(key)) => Some((key, true)),
            Some(StickChange::Released(key)) => Some((key, false)),
            None => None,
        }
    }

    fn press(key: Key, shift: bool, repeat: bool) -> Press {
        Press { key, shift, repeat }
    }

    fn feed_fixture() -> (mpsc::Sender<Press>, Gamepad) {
        let (sender, receiver) = mpsc::channel();
        let gamepad = Gamepad {
            presses: Some(receiver),
            connected: Arc::new(AtomicBool::new(true)),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
            settings: Arc::new(Mutex::new(GamepadSettings::default())),
        };
        (sender, gamepad)
    }

    type KeyEvent = (Key, Option<Key>, bool, bool, egui::Modifiers);

    fn key_events(input: &egui::RawInput) -> Vec<KeyEvent> {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat,
                    modifiers,
                } => Some((*key, *physical_key, *pressed, *repeat, *modifiers)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn stick_hysteresis_emits_one_press_per_direction_and_releases_with_slack() {
        let mut stick = Stick::default();
        assert_eq!(stick_change(&mut stick, Axis::LeftStickY, 0.3), None);
        assert_eq!(
            stick_change(&mut stick, Axis::LeftStickY, 0.7),
            Some((Key::ArrowUp, true))
        );
        assert_eq!(stick_change(&mut stick, Axis::LeftStickY, 0.5), None);
        assert_eq!(stick_change(&mut stick, Axis::LeftStickY, 0.9), None);
        assert_eq!(
            stick_change(&mut stick, Axis::LeftStickY, 0.1),
            Some((Key::ArrowUp, false))
        );
        assert_eq!(
            stick_change(&mut stick, Axis::LeftStickX, -1.0),
            Some((Key::ArrowLeft, true))
        );
        assert_eq!(
            stick_change(&mut stick, Axis::LeftStickX, 1.0),
            Some((Key::ArrowRight, true))
        );
        assert_eq!(stick_change(&mut stick, Axis::RightStickX, 1.0), None);
        assert_eq!(stick_change(&mut stick, Axis::RightStickY, 1.0), None);
        assert_eq!(
            stick_change(&mut stick, Axis::DPadY, -1.0),
            Some((Key::ArrowDown, true))
        );
        assert_eq!(
            stick_change(&mut stick, Axis::DPadY, 0.0),
            Some((Key::ArrowDown, false))
        );
        assert_eq!(
            stick_change(&mut stick, Axis::LeftStickX, 0.0),
            Some((Key::ArrowRight, false))
        );
        assert_eq!(
            stick_change(&mut stick, Axis::DPadX, -0.8),
            Some((Key::ArrowLeft, true))
        );
    }

    #[test]
    fn presses_for_running_games_are_dropped_and_other_presses_become_key_events() {
        let (sender, gamepad) = feed_fixture();
        assert!(gamepad.is_connected());
        let mut input = egui::RawInput::default();

        sender
            .send(press(Key::Enter, false, false))
            .expect("send press while game running");
        gamepad.feed(&mut input, false, true);
        assert!(key_events(&input).is_empty());

        gamepad.feed(&mut input, true, true);
        assert!(key_events(&input).is_empty());

        sender
            .send(press(Key::Enter, false, false))
            .expect("send press for the library");
        gamepad.feed(&mut input, true, true);
        assert_eq!(
            key_events(&input),
            vec![
                (Key::Enter, None, true, false, egui::Modifiers::NONE),
                (Key::Enter, None, false, false, egui::Modifiers::NONE),
            ]
        );

        let absent = Gamepad::default();
        assert!(!absent.is_connected());
        let mut untouched = egui::RawInput::default();
        absent.feed(&mut untouched, true, true);
        assert!(untouched.events.is_empty());
    }

    #[test]
    fn tab_becomes_paging_without_shift_when_not_choosing_lists() {
        let (sender, gamepad) = feed_fixture();

        let mut paging = egui::RawInput::default();
        sender
            .send(press(Key::Tab, false, false))
            .expect("send unshifted tab");
        gamepad.feed(&mut paging, true, false);
        assert_eq!(
            key_events(&paging),
            vec![
                (Key::PageDown, None, true, false, egui::Modifiers::NONE),
                (Key::PageDown, None, false, false, egui::Modifiers::NONE),
            ]
        );

        let mut shifted_paging = egui::RawInput::default();
        sender
            .send(press(Key::Tab, true, true))
            .expect("send shifted repeating tab");
        gamepad.feed(&mut shifted_paging, true, false);
        assert_eq!(
            key_events(&shifted_paging),
            vec![
                (Key::PageUp, None, true, true, egui::Modifiers::NONE),
                (Key::PageUp, None, false, false, egui::Modifiers::NONE),
            ]
        );

        let mut lists = egui::RawInput::default();
        sender
            .send(press(Key::Tab, true, false))
            .expect("send shifted tab in list mode");
        gamepad.feed(&mut lists, true, true);
        assert_eq!(
            key_events(&lists),
            vec![
                (Key::Tab, None, true, false, egui::Modifiers::SHIFT),
                (Key::Tab, None, false, false, egui::Modifiers::SHIFT),
            ]
        );

        let mut shifted_enter = egui::RawInput::default();
        sender
            .send(press(Key::Enter, true, false))
            .expect("send shifted enter");
        gamepad.feed(&mut shifted_enter, true, false);
        assert_eq!(
            key_events(&shifted_enter),
            vec![
                (Key::Enter, None, true, false, egui::Modifiers::SHIFT),
                (Key::Enter, None, false, false, egui::Modifiers::SHIFT),
            ]
        );
    }

    #[test]
    fn gamepad_buttons_map_to_keyboard_keys_and_only_navigation_repeats() {
        let settings = GamepadSettings::default();
        for (button, expected) in [
            (Button::South, Some((Key::Enter, false))),
            (Button::East, Some((Key::Escape, false))),
            (Button::West, Some((Key::Space, false))),
            (Button::North, Some((Key::I, false))),
            (Button::Start, Some((Key::F11, false))),
            (Button::Mode, Some((Key::F11, false))),
            (Button::LeftTrigger, Some((Key::Tab, true))),
            (Button::RightTrigger, Some((Key::Tab, false))),
            (Button::LeftTrigger2, Some((Key::PageUp, false))),
            (Button::RightTrigger2, Some((Key::PageDown, false))),
            (Button::DPadUp, Some((Key::ArrowUp, false))),
            (Button::DPadDown, Some((Key::ArrowDown, false))),
            (Button::DPadLeft, Some((Key::ArrowLeft, false))),
            (Button::DPadRight, Some((Key::ArrowRight, false))),
            (Button::LeftThumb, None),
        ] {
            assert_eq!(key_for(button, &settings), expected, "{button:?}");
        }

        for key in [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::PageUp,
            Key::PageDown,
        ] {
            assert!(repeats(key), "{key:?}");
        }
        for key in [
            Key::Enter,
            Key::Escape,
            Key::Space,
            Key::Tab,
            Key::F11,
            Key::I,
        ] {
            assert!(!repeats(key), "{key:?}");
        }
    }

    #[test]
    fn gamepad_buttons_can_be_remapped_and_disabled() {
        let settings = GamepadSettings {
            south: GamepadAction::Favorite,
            east: GamepadAction::None,
            ..GamepadSettings::default()
        };
        assert_eq!(key_for(Button::South, &settings), Some((Key::Space, false)));
        assert_eq!(key_for(Button::East, &settings), None);
        assert_eq!(key_for(Button::West, &settings), Some((Key::Space, false)));
        // The listener picks up the new settings without a restart.
        let (_sender, gamepad) = feed_fixture();
        gamepad.update_settings(&settings);
        let current = gamepad.settings.lock().unwrap();
        assert_eq!(current.south, GamepadAction::Favorite);
    }

    #[test]
    fn tapping_a_button_does_not_stop_a_held_navigation_key_repeating() {
        let start = Instant::now();
        let mut held = Some((Key::ArrowDown, start));
        let entered = next_press(&mut held, Some((Key::Enter, false)), start);
        assert_eq!(
            entered.map(|press| (press.key, press.repeat)),
            Some((Key::Enter, false))
        );
        assert_eq!(held.map(|(key, _)| key), Some(Key::ArrowDown));

        let repeated = next_press(&mut held, None, start + REPEAT_AFTER);
        assert_eq!(
            repeated.map(|press| (press.key, press.repeat)),
            Some((Key::ArrowDown, true))
        );

        held = Some((Key::ArrowDown, start + REPEAT_AFTER));
        let left = next_press(
            &mut held,
            Some((Key::ArrowLeft, false)),
            start + REPEAT_AFTER,
        );
        assert_eq!(left.map(|press| press.key), Some(Key::ArrowLeft));
        assert_eq!(held.map(|(key, _)| key), Some(Key::ArrowLeft));
    }

    #[test]
    fn dropping_a_gamepad_signals_the_listener_to_stop() {
        let (_sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let gamepad = Gamepad {
            presses: Some(receiver),
            connected: Arc::new(AtomicBool::new(true)),
            stop: Arc::clone(&stop),
            thread: None,
            settings: Arc::new(Mutex::new(GamepadSettings::default())),
        };

        drop(gamepad);

        assert!(stop.load(Ordering::Relaxed));
    }
}
