//! Add-ons that aren't part of Blip itself, so Blip stays light for everyone: a game is downloaded
//! only when someone gets it in the shop, from the GitHub release that matches this Blip, and
//! checked against its SHA-256 before it's kept. Nothing runs until it's played.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use blip_core::games::GAMES;
use sha2::{Digest, Sha256};

use crate::http;
use crate::windows::VERSION;

const REPO: &str = "safder2000/blip";

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Missing,
    Downloading,
    Ready,
    Failed(String),
}

pub struct Addons {
    dir: PathBuf,
    games: HashMap<&'static str, Arc<Mutex<State>>>,
}

/// A game's download in the release.
fn asset(game: &str) -> String {
    if cfg!(windows) {
        format!("blip-{game}-windows-x64.exe")
    } else {
        format!("blip-{game}-mac-arm64")
    }
}

/// And its program on this computer.
fn file_name(game: &str) -> String {
    format!("blip-{game}{}", std::env::consts::EXE_SUFFIX)
}

fn version_file(game: &str) -> String {
    format!("blip-{game}.version")
}

/// A local build to play instead of the download, when testing: BLIP_HOOPS=path, BLIP_PLASMA=path.
fn local(game: &str) -> Option<PathBuf> {
    std::env::var_os(format!("BLIP_{}", game.to_uppercase())).map(PathBuf::from)
}

impl Addons {
    pub fn new(data_dir: &std::path::Path) -> Addons {
        let dir = data_dir.join("addons");
        let state = |id: &str| {
            let ready = dir.join(file_name(id)).exists() && std::fs::read_to_string(dir.join(version_file(id))).map(|v| v.trim() == VERSION).unwrap_or(false);
            Arc::new(Mutex::new(if ready { State::Ready } else { State::Missing }))
        };
        let games = GAMES.iter().map(|g| (g.id, state(g.id))).collect();
        Addons { dir, games }
    }

    /// Where a game's program is.
    pub fn path(&self, game: &str) -> PathBuf {
        local(game).unwrap_or_else(|| self.dir.join(file_name(game)))
    }

    pub fn state(&self, game: &str) -> State {
        if local(game).is_some() {
            return State::Ready;
        }
        self.games.get(game).and_then(|s| s.lock().ok().map(|s| s.clone())).unwrap_or(State::Missing)
    }

    /// Download a game for this version of Blip, in the background.
    pub fn fetch(&self, game: &str) {
        let Some((&id, state)) = self.games.get_key_value(game) else { return };
        {
            let mut s = state.lock().unwrap();
            if *s == State::Downloading {
                return;
            }
            *s = State::Downloading;
        }
        let (dir, state) = (self.dir.clone(), state.clone());
        std::thread::spawn(move || {
            let r = download(&dir, id);
            crate::log(&format!("{id} add-on download: {r:?}"));
            *state.lock().unwrap() = match r {
                Ok(()) => State::Ready,
                Err(e) => State::Failed(e),
            };
        });
    }

    /// Remove a downloaded game (when it doesn't work).
    pub fn remove(&self, game: &str) {
        let _ = std::fs::remove_file(self.dir.join(file_name(game)));
        let _ = std::fs::remove_file(self.dir.join(version_file(game)));
        if let Some(s) = self.games.get(game) {
            *s.lock().unwrap() = State::Missing;
        }
    }
}

fn download(dir: &std::path::Path, game: &str) -> Result<(), String> {
    let base = format!("https://github.com/{REPO}/releases/download/v{VERSION}/{}", asset(game));
    let sum = http::get_bytes(&format!("{base}.sha256"), 4096).map_err(|e| format!("checksum: {e}"))?;
    let want = String::from_utf8_lossy(&sum).split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    if want.len() != 64 {
        return Err("bad checksum file".into());
    }
    let bin = http::get_bytes(&base, 64 << 20).map_err(|e| format!("download: {e}"))?;
    let got: String = Sha256::digest(&bin).iter().map(|b| format!("{b:02x}")).collect();
    if got != want {
        return Err("checksum didn't match".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{}.part", file_name(game)));
    std::fs::write(&tmp, &bin).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    let dest = dir.join(file_name(game));
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(version_file(game)), VERSION).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game that isn't in the release can be bought but never downloaded.
    #[test]
    fn every_game_is_sold_built_and_shipped() {
        let release = include_str!("../../../../.github/workflows/release.yml");
        let cargo = include_str!("../Cargo.toml");
        for g in &GAMES {
            assert_eq!(blip_core::coins::item(g.id).map(|i| i.kind), Some(blip_core::coins::Kind::Game), "{} isn't in the shop", g.id);
            assert!(cargo.contains(&format!("name = \"blip-{}\"", g.id)), "{} isn't built", g.id);
            assert!(release.contains(&format!("\"{}\"", g.id)), "{} isn't in the Windows release", g.id);
            assert!(release.lines().any(|l| l.trim_start().starts_with("for game in ") && l.contains(g.id)), "{} isn't in the Mac release", g.id);
            assert_ne!(blip_pet::pixfont::icon(g.icon), blip_pet::pixfont::icon("no such icon"), "{} has no icon", g.id);
        }
        let sold = blip_core::coins::ITEMS.iter().filter(|i| i.kind == blip_core::coins::Kind::Game).count();
        assert_eq!(sold, GAMES.len(), "every game in the shop is in GAMES");
    }

    #[test]
    fn each_game_has_its_own_file() {
        let a = Addons::new(std::path::Path::new("nowhere"));
        assert_ne!(a.path("hoops"), a.path("plasma"));
        assert_eq!((a.state("hoops"), a.state("plasma"), a.state("chess")), (State::Missing, State::Missing, State::Missing));
        assert!(asset("plasma").starts_with("blip-plasma-"));
    }
}
