//! Tells a page which song Spotify or SoundCloud is playing on this PC.
//!
//! Windows already knows: it is what the media keys talk to. This program sleeps until Windows says that something changed,
//! looks for a song of those two, and leaves its title and its artist in the mailbox of worker.js. Anything else that plays is
//! passed over and never leaves the PC.
//!
//!     now-playing <address of the mailbox>
//!
//! The key of the mailbox is read from the Windows credential called `now-playing`, never from a file.
#![windows_subsystem = "windows"]

mod post;

use std::{sync::mpsc::{RecvTimeoutError, Sender, channel}, thread::sleep, time::Duration};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{Foundation::{ERROR_ALREADY_EXISTS, GetLastError}, System::Threading::CreateMutexW},
    core::{Result, w},
};

#[derive(PartialEq, Debug)]
pub struct Song { pub from: &'static str, pub name: String, pub by: String }

/// Who plays it. Spotify is a program of its own, from its site or from the Microsoft Store. SoundCloud is one more tab of the
/// browser, so its songs are signed by the extension of soundcloud/: a signature is only good for the title it carries, so one that
/// was left behind says nothing about what plays next.
fn source(app: &str, name: &str, album: &str) -> Option<&'static str> {
    if app == "Spotify.exe" || app.starts_with("SpotifyAB.SpotifyMusic") { Some("spotify") }
    else if album.strip_prefix("soundcloud: ") == Some(name) { Some("soundcloud") }
    else { None }
}

/// The song a player has on, if it is one to tell, and the seconds left of it. Nothing while it is paused.
fn playing(session: &Session) -> Option<(Song, u64)> {
    if session.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? != Status::Playing { return None }
    let now = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let (name, by) = (now.Title().ok()?.to_string(), now.Artist().ok()?.to_string());
    let from = source(&session.SourceAppUserModelId().ok()?.to_string(), &name, &now.AlbumTitle().ok()?.to_string())?;
    if name.is_empty() || by.is_empty() { return None }
    let line = session.GetTimelineProperties().ok()?;
    let left = (line.EndTime().ok()?.Duration - line.Position().ok()?.Duration) / 10_000_000;
    Some((Song { from, name, by }, if left > 0 { left as u64 } else { 300 }))
}

/// With two of them on at once, the one that was told last goes on.
fn pick(mut on: Vec<(Song, u64)>, told: Option<&Song>) -> Option<(Song, u64)> {
    let at = on.iter().position(|(s, _)| told.is_some_and(|t| t.from == s.from)).unwrap_or(0);
    if on.is_empty() { None } else { Some(on.swap_remove(at)) }
}

/// What woke the program up: a song, or a player that was opened or closed.
enum Woken { Song, Player }

/// A player that is open now, and the two calls Windows makes about it.
struct Heard { session: Session, song: i64, state: i64 }

impl Heard {
    fn new(session: Session, wake: &Sender<Woken>) -> Result<Self> {
        let (a, b) = (wake.clone(), wake.clone());
        let song = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Woken::Song); Ok(()) }))?;
        let state = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Woken::Song); Ok(()) }))?;
        Ok(Self { session, song, state })
    }
    fn all(manager: &Manager, wake: &Sender<Woken>) -> Vec<Self> {
        manager.GetSessions().map(|open| open.into_iter().filter_map(|s| Self::new(s, wake).ok()).collect()).unwrap_or_default()
    }
}
impl Drop for Heard {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.song);
        let _ = self.session.RemovePlaybackInfoChanged(self.state);
    }
}

fn main() -> Result<()> {
    let Some(mailbox) = std::env::args().nth(1).and_then(|to| post::Mailbox::new(&to)) else { std::process::exit(2) };
    let _only = unsafe { CreateMutexW(None, false, w!("now-playing"))? };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { return Ok(()) }

    let manager = Manager::RequestAsync()?.join()?;
    let (wake, woken) = channel();
    let opened = wake.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = opened.send(Woken::Player); Ok(()) }))?;

    let mut heard = Heard::all(&manager, &wake);
    let mut told: Option<Option<Song>> = None;
    loop {
        let on = heard.iter().filter_map(|h| playing(&h.session)).collect();
        let (song, left) = pick(on, told.as_ref().and_then(|t| t.as_ref())).unzip();
        let left = left.unwrap_or(0);

        // That everything went quiet is told once, and the mailbox keeps the last song.
        let quiet = song.is_none();
        let done = quiet && told == Some(None) || mailbox.leave(song.as_ref(), left);
        if done { told = Some(song); }

        // Asleep until something changes. A song on repeat starts over without a word, so it is told again when it ends;
        // and when the mailbox did not answer, it is tried again in a minute.
        let what = if !done { woken.recv_timeout(Duration::from_secs(60)) }
            else if quiet { woken.recv().map_err(|_| RecvTimeoutError::Disconnected) }
            else { woken.recv_timeout(Duration::from_secs(left + 3)) };
        let mut look = matches!(what, Ok(Woken::Player));
        sleep(Duration::from_millis(600));      // one change comes as several calls
        while let Ok(more) = woken.try_recv() { look |= matches!(more, Woken::Player); }
        if look { heard = Heard::all(&manager, &wake); }
    }
}

#[cfg(test)]
mod tests {
    use super::{Song, pick, source};

    #[test]
    fn only_the_two_of_them_are_told() {
        assert_eq!(source("Spotify.exe", "a song", "its album"), Some("spotify"));
        assert_eq!(source("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "a song", ""), Some("spotify"));
        assert_eq!(source("chrome.exe", "a song", "soundcloud: a song"), Some("soundcloud"));
        for album in ["", "an album", "soundcloud: a song", "soundcloud: ", "soundcloud"] {
            assert_eq!(source("chrome.exe", "a video", album), None, "{album}");
        }
        assert_eq!(source("chrome.exe", "", ""), None);
    }

    #[test]
    fn two_at_once_do_not_take_turns() {
        let song = |from, name: &str| Song { from, name: name.into(), by: "somebody".into() };
        let both = || vec![(song("spotify", "one"), 9), (song("soundcloud", "two"), 7)];
        assert_eq!(pick(both(), Some(&song("soundcloud", "before"))), Some((song("soundcloud", "two"), 7)));
        assert_eq!(pick(both(), Some(&song("spotify", "before"))), Some((song("spotify", "one"), 9)));
        assert_eq!(pick(both(), None), Some((song("spotify", "one"), 9)));
        assert_eq!(pick(vec![(song("spotify", "one"), 9)], Some(&song("soundcloud", "two"))), Some((song("spotify", "one"), 9)));
        assert_eq!(pick(vec![], Some(&song("spotify", "one"))), None);
    }
}
