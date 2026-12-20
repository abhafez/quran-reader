//! Global hotkeys through KDE's shortcut service, so they work whatever window has focus.
//! They appear in System Settings > Shortcuts under "Quran Reader", where they can be changed.

use anyhow::{Context, Result};
use gtk4::{gio, glib, glib::prelude::*};

const SERVICE: &str = "org.kde.kglobalaccel";
const COMPONENT: &str = "quran-reader";
const FRIENDLY: &str = "Quran Reader";

// Qt key codes: modifiers are or-ed with the key.
const META_ALT: i32 = 0x1000_0000 | 0x0800_0000;
const META_CTRL: i32 = 0x1000_0000 | 0x0400_0000;
const SPACE: i32 = 0x20;
const N: i32 = 0x4E;
const B: i32 = 0x42;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Toggle,
    NextAya,
    PreviousAya,
}

/// KWin already uses Meta+Alt with the arrow keys, and Alt+Space often switches the keyboard
/// layout, which swallows any shortcut that contains it.
const ACTIONS: [(Action, &str, &str, i32); 3] = [
    (Action::Toggle, "pause-resume", "Pause or resume the recitation", META_CTRL | SPACE),
    (Action::NextAya, "next-aya", "Next aya", META_ALT | N),
    (Action::PreviousAya, "previous-aya", "Previous aya", META_ALT | B),
];

pub struct Hotkeys {
    bus: gio::DBusConnection,
    _pressed: gio::SignalSubscription,
    /// Shortcuts that got no key, because something else uses it.
    pub missing: Vec<&'static str>,
}

fn call(bus: &gio::DBusConnection, method: &str, args: glib::Variant) -> Result<glib::Variant> {
    bus.call_sync(
        Some(SERVICE),
        "/kglobalaccel",
        "org.kde.KGlobalAccel",
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
    )
    .with_context(|| format!("KDE shortcut service: {method}"))
}

fn action_id(id: &str, name: &str) -> Vec<String> {
    [COMPONENT, id, FRIENDLY, name].map(str::to_owned).to_vec()
}

impl Hotkeys {
    pub fn register(on_press: impl Fn(Action) + 'static) -> Result<Self> {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
        let mut missing = Vec::new();
        // The first version put pause on Meta+Alt+Space under this name.
        call(&bus, "unregister", (COMPONENT, "toggle").to_variant())?;
        for (_, id, name, key) in ACTIONS {
            let action = action_id(id, name);
            let keys = vec![(vec![key, 0, 0, 0],)];
            call(&bus, "doRegister", (action.clone(),).to_variant())?;
            // 8 declares the default keys; 2 activates them, keeping any change the user made.
            call(&bus, "setShortcutKeys", (action.clone(), keys.clone(), 8u32).to_variant())?;
            let set = call(&bus, "setShortcutKeys", (action, keys, 2u32).to_variant())?;
            let active = set.child_value(0);
            let has_key =
                active.iter().any(|k| k.child_value(0).iter().any(|c| c.get::<i32>().is_some_and(|c| c != 0)));
            if !has_key {
                missing.push(name);
            }
        }
        let path = call(&bus, "getComponent", (COMPONENT,).to_variant())?;
        let path = path.child_value(0).str().context("no component path")?.to_owned();
        let pressed = bus.subscribe_to_signal(
            Some(SERVICE),
            Some("org.kde.kglobalaccel.Component"),
            Some("globalShortcutPressed"),
            Some(&path),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let id = signal.parameters.child_value(1);
                if let Some((action, ..)) = ACTIONS.iter().find(|a| id.str() == Some(a.1)) {
                    on_press(*action);
                }
            },
        );
        Ok(Self { bus, _pressed: pressed, missing })
    }
}

impl Drop for Hotkeys {
    /// Free the keys for other apps while this one is closed.
    fn drop(&mut self) {
        for (_, id, name, _) in ACTIONS {
            let _ = call(&self.bus, "setInactive", (action_id(id, name),).to_variant());
        }
    }
}
