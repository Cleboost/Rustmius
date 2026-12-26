//! App-wide keyboard shortcuts, taken before the terminal sees the keys.

use egui::{Event, InputState, Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shortcut {
    /// Go to the hosts with the cursor in the search bar.
    FindHost,
    CloseTab,
    /// Open the search box of the terminal.
    FindText,
    /// Show another session beside this one, or stop doing so.
    Split,
    /// Position in the title bar, starting at 0.
    SelectTab(usize),
}

const DIGITS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// Cmd+letter on macOS. Elsewhere Ctrl+Shift+letter, since the shell needs Ctrl+letter.
fn letter_modifiers() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::COMMAND | Modifiers::SHIFT
    }
}

fn shortcut_for(key: Key, modifiers: Modifiers) -> Option<Shortcut> {
    if modifiers.alt {
        return None;
    }
    if modifiers.matches_logically(letter_modifiers()) {
        match key {
            Key::T | Key::K => return Some(Shortcut::FindHost),
            Key::W => return Some(Shortcut::CloseTab),
            Key::F => return Some(Shortcut::FindText),
            Key::D => return Some(Shortcut::Split),
            _ => {}
        }
    }
    if modifiers.command_only() {
        let position = DIGITS.iter().position(|d| *d == key)?;
        return Some(Shortcut::SelectTab(position));
    }
    None
}

/// Removes shortcut keys from the input and returns the first one pressed.
/// Repeats from a held key are dropped, so holding Cmd+W closes a single tab.
pub(super) fn take_shortcut(input: &mut InputState) -> Option<Shortcut> {
    let mut found = None;
    input.events.retain(|event| {
        let Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = event
        else {
            return true;
        };
        let Some(shortcut) = shortcut_for(*key, *modifiers) else {
            return true;
        };
        if !repeat {
            found.get_or_insert(shortcut);
        }
        false
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers, repeat: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        }
    }

    fn command() -> Modifiers {
        Modifiers {
            command: true,
            ctrl: cfg!(not(target_os = "macos")),
            mac_cmd: cfg!(target_os = "macos"),
            ..Default::default()
        }
    }

    #[test]
    fn takes_shortcuts_and_leaves_the_shell_keys() {
        let letter = Modifiers {
            shift: cfg!(not(target_os = "macos")),
            ..command()
        };
        let ctrl = Modifiers {
            ctrl: true,
            command: cfg!(not(target_os = "macos")),
            ..Default::default()
        };
        let mut input = InputState::default();
        for (key, modifiers, expected) in [
            (Key::K, letter, Some(Shortcut::FindHost)),
            (Key::T, letter, Some(Shortcut::FindHost)),
            (Key::W, letter, Some(Shortcut::CloseTab)),
            (Key::F, letter, Some(Shortcut::FindText)),
            (Key::D, letter, Some(Shortcut::Split)),
            (Key::Num3, command(), Some(Shortcut::SelectTab(2))),
            (Key::W, ctrl, None),
            (Key::D, ctrl, None),
            (Key::K, Modifiers::NONE, None),
        ] {
            input.events = vec![press(key, modifiers, false)];
            assert_eq!(take_shortcut(&mut input), expected, "{key:?}");
            assert_eq!(input.events.is_empty(), expected.is_some(), "{key:?}");
        }
        input.events = vec![press(Key::W, letter, true)];
        assert_eq!(take_shortcut(&mut input), None);
        assert!(input.events.is_empty());
    }
}
