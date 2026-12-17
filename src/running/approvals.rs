//! What has been agreed to.

use std::fs;
use std::path::{Path, PathBuf};

use braki::workflow::{Piece, find_program};
use sha2::{Digest, Sha256};

use super::make_folder;
use super::words::shown_text;

/// Remembers what somebody said "always" to, as fingerprints: any change makes a different one.
pub struct Approvals {
    pub place: PathBuf,
    /// Where the run was started, even if it works in a copy.
    pub original: PathBuf,
}

impl Approvals {
    pub fn key(&self, kind: &str, parts: &[&[u8]]) -> String {
        let mut hash = Sha256::new();
        let folder = self.original.to_string_lossy();
        for part in [kind.as_bytes(), folder.as_bytes()].iter().chain(parts) {
            // With the lengths, moving something from one part to the next makes a difference.
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
        hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn has(&self, key: &str) -> bool {
        self.place.join(key).is_file()
    }

    pub fn add(&self, key: &str, what: &str) -> Result<(), String> {
        make_folder(&self.place)?;
        fs::write(self.place.join(key), what).map_err(|e| format!("can't remember this: {e}"))
    }

    /// Covers the command as it is in the diagram, and the files that it names: a script that has changed is a
    /// different one.
    pub fn command_key(&self, written: &[Vec<Piece>], folder: &Path) -> String {
        let mut parts: Vec<Vec<u8>> = vec![format!("{written:?}").into_bytes()];
        for argument in written {
            let named = shown_text(argument);
            let file =
                find_program(&named, folder).filter(|_| named.contains(['/', '\\'])).unwrap_or(folder.join(&named));
            if file.is_file() {
                parts.push(fs::read(&file).unwrap_or_else(|_| b"can't be read".to_vec()));
            }
        }
        self.key("command", &parts.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }
}
