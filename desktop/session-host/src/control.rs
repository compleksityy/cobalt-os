//! The local control channel: `cobalt-session --toggle`.
//!
//! A layer-shell panel cannot receive a global keyboard shortcut. Only the
//! focused client gets key events, and the panel is not focused. Every desktop
//! solves this the same way: the compositor owns the shortcut and tells the
//! shell. The session listens on a Unix socket in the user's runtime directory,
//! and the compositor runs `cobalt-session --toggle` (for example
//! `bindsym $mod+d exec cobalt-session --toggle` in sway, or a custom shortcut
//! in KWin).
//!
//! The socket carries one plain word and a one-word answer. It needs no protocol
//! library, no D-Bus service and no root. It is created with owner-only
//! permissions, so only the logged-in user can talk to their own desktop.

use std::path::PathBuf;

/// What a client can ask a running session to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    /// Open the launcher, or close it when it is already open.
    Toggle,
    /// Stop the session.
    Quit,
}

impl Command {
    pub fn word(self) -> &'static str {
        match self {
            Command::Toggle => "toggle",
            Command::Quit => "quit",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word.trim() {
            "toggle" => Some(Command::Toggle),
            "quit" => Some(Command::Quit),
            _ => None,
        }
    }
}

/// The socket the session listens on.
///
/// `$XDG_RUNTIME_DIR` is a per-user directory that the system creates and
/// removes, which is exactly the right place for a control socket. Without it
/// the temp directory is used, and the file mode still keeps other users out.
pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("cobalt-session.sock")
}

/// Send one command to a session on `path`.
#[cfg(unix)]
pub fn send_to(path: &std::path::Path, command: Command) -> Result<String, String> {
    use std::io::{Read, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(path)
        .map_err(|error| format!("no running session at {}: {error}", path.display()))?;
    stream
        .write_all(format!("{}\n", command.word()).as_bytes())
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .ok();
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    Ok(answer.trim().to_string())
}

/// Send one command to the session in this user's runtime directory.
#[cfg(unix)]
pub fn send(command: Command) -> Result<String, String> {
    send_to(&socket_path(), command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_round_trips_through_its_word() {
        for command in [Command::Toggle, Command::Quit] {
            assert_eq!(Command::parse(command.word()), Some(command));
        }
        assert_eq!(Command::parse("toggle\n"), Some(Command::Toggle));
        assert_eq!(Command::parse("reboot"), None);
        assert_eq!(Command::parse(""), None);
    }

    #[test]
    fn the_socket_lives_in_the_runtime_directory() {
        let path = socket_path();
        assert_eq!(path.file_name().unwrap(), "cobalt-session.sock");
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            assert_eq!(path.parent().unwrap(), std::path::Path::new(&dir));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_client_reaches_a_listening_session_and_gets_an_answer() {
        use std::io::{Read, Write};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server_path = path.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 64];
            let read = stream.read(&mut buf).unwrap();
            stream.write_all(b"ok\n").unwrap();
            // `read` returns once the client's word has arrived; the client waits
            // for the answer, so it does not close its side first.
            String::from_utf8_lossy(&buf[..read]).to_string()
        });
        let answer = send_to(&path, Command::Toggle).unwrap();
        assert_eq!(answer, "ok");
        assert_eq!(server.join().unwrap(), "toggle\n");
        assert!(server_path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_session_gives_a_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = send_to(&dir.path().join("nothing.sock"), Command::Toggle).unwrap_err();
        assert!(error.contains("no running session"), "{error}");
    }
}
