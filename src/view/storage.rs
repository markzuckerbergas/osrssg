//! Where the saved game lies: in the browser's local storage, or natively in a file in the folder
//! the game was started from.

#[cfg(target_arch = "wasm32")]
mod place {
    const KEY: &str = "osrssg.save";

    /// None also when the browser forbids storage, as some do in private windows.
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read() -> Option<String> {
        storage()?.get_item(KEY).ok()?
    }

    pub fn write(text: &str) -> bool {
        storage().is_some_and(|s| s.set_item(KEY, text).is_ok())
    }

    pub fn set_aside(text: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item("osrssg.save.unreadable", text);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod place {
    const FILE: &str = "save.json";

    pub fn read() -> Option<String> {
        std::fs::read_to_string(FILE).ok()
    }

    /// Writes a second file first, so that a crash half-way leaves the old one whole.
    pub fn write(text: &str) -> bool {
        let new = format!("{FILE}.new");
        std::fs::write(&new, text)
            .and_then(|()| std::fs::rename(&new, FILE))
            .is_ok()
    }

    pub fn set_aside(text: &str) {
        let _ = std::fs::write(format!("{FILE}.unreadable"), text);
    }
}

pub use place::{read, set_aside, write};
