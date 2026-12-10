//! Dev-only input driver (feature `shot`): TASKS_SCRIPT="click 80 96; text Oi; key Enter"
//! runs one step every `GAP` frames, so flows can be tested end-to-end without a human.
use eframe::egui::{Event, Key, Modifiers, PointerButton, RawInput, pos2};

// Let the window settle (Wayland configures size during the first frames).
const START: u32 = 30;
const GAP: u32 = 4;

fn steps() -> Vec<String> {
    std::env::var("TASKS_SCRIPT")
        .unwrap_or_default()
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn last_frame() -> u32 {
    START + steps().len() as u32 * GAP
}

pub fn inject(frame: u32, raw: &mut RawInput) {
    if steps().is_empty() {
        return;
    }
    // The real mouse may cross the test window: drop its events so only the script points.
    raw.events.retain(|e| {
        !matches!(e, Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. })
    });
    if frame < START {
        return;
    }
    let (i, phase) = (((frame - START) / GAP) as usize, (frame - START) % GAP);
    let steps = steps();
    let Some(step) = steps.get(i) else { return };
    let (cmd, arg) = step.split_once(' ').unwrap_or((step, ""));
    let key = |k: Key, pressed| Event::Key {
        key: k,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::default(),
    };
    match (cmd, phase) {
        ("click" | "rclick", 0 | 1) => {
            let mut it = arg.split_whitespace().map(|v| v.parse::<f32>().unwrap());
            let pos = pos2(it.next().unwrap(), it.next().unwrap());
            raw.events.push(Event::PointerMoved(pos));
            raw.events.push(Event::PointerButton {
                pos,
                button: if cmd == "rclick" { PointerButton::Secondary } else { PointerButton::Primary },
                pressed: phase == 0,
                modifiers: Modifiers::default(),
            });
        }
        // Drag: press, move in steps, release.
        ("down" | "up", 0) => {
            let mut it = arg.split_whitespace().map(|v| v.parse::<f32>().unwrap());
            let pos = pos2(it.next().unwrap(), it.next().unwrap());
            raw.events.push(Event::PointerMoved(pos));
            raw.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: cmd == "down",
                modifiers: Modifiers::default(),
            });
        }
        ("move", 0) => {
            let mut it = arg.split_whitespace().map(|v| v.parse::<f32>().unwrap());
            raw.events.push(Event::PointerMoved(pos2(it.next().unwrap(), it.next().unwrap())));
        }
        // Real time passes: frames in this mode can run faster than wall-clock animations.
        ("sleep", 0) => std::thread::sleep(std::time::Duration::from_millis(arg.parse().unwrap())),
        ("text", 0) => raw.events.push(Event::Text(arg.to_string())),
        ("key", 0 | 1) => {
            let k = Key::from_name(arg).unwrap_or_else(|| panic!("unknown key {arg}"));
            raw.events.push(key(k, phase == 0));
        }
        _ => {}
    }
}
