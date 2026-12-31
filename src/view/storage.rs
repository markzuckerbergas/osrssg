//! What is kept between two visits: in the browser's local storage, or natively in files in the
//! folder the game was started from.

/// The saved game.
pub const SAVE: &str = "save";
/// Whether the sound is on.
pub const SOUND: &str = "sound";
/// Whether the music is on.
pub const MUSIC: &str = "music";

#[cfg(target_arch = "wasm32")]
mod place {
    /// None also when the browser forbids storage, as some do in private windows.
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read(name: &str) -> Option<String> {
        storage()?.get_item(&format!("osrssg.{name}")).ok()?
    }

    pub fn write(name: &str, text: &str) -> bool {
        storage().is_some_and(|s| s.set_item(&format!("osrssg.{name}"), text).is_ok())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod place {
    pub fn read(name: &str) -> Option<String> {
        std::fs::read_to_string(format!("{name}.json")).ok()
    }

    /// Writes a second file first, so that a crash half-way leaves the old one whole.
    pub fn write(name: &str, text: &str) -> bool {
        let new = format!("{name}.json.new");
        std::fs::write(&new, text)
            .and_then(|()| std::fs::rename(&new, format!("{name}.json")))
            .is_ok()
    }
}

pub use place::{read, write};
