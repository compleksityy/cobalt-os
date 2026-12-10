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

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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

/// The most a client may send. The protocol is one short word.
const MAX_COMMAND_BYTES: u64 = 64;

/// How long the listener waits for a client to send its word.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Commands waiting for the frame timer. The timer drains it; the socket thread
/// only fills it.
pub type CommandQueue = Arc<Mutex<VecDeque<Command>>>;

/// The socket the session listens on.
///
/// `$XDG_RUNTIME_DIR` is a per-user directory that the system creates with mode
/// 0700 and removes at logout. That is the only safe place for a control
/// socket. A shared directory such as `/tmp` lets another user create the
/// well-known name first and deny the real session its channel, so a missing
/// runtime directory is an error instead of a fallback.
pub fn socket_path() -> Result<PathBuf, String> {
    socket_path_in(std::env::var_os("XDG_RUNTIME_DIR"))
}

/// The same rule, from an explicit value, so it can be tested.
fn socket_path_in(runtime: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    let dir = runtime.filter(|value| !value.is_empty()).ok_or_else(|| {
        "XDG_RUNTIME_DIR is not set, so there is no private place for the control socket"
            .to_string()
    })?;
    let dir = PathBuf::from(dir);
    if !dir.is_absolute() {
        return Err(format!(
            "XDG_RUNTIME_DIR must be an absolute path, not {}",
            dir.display()
        ));
    }
    // The runtime directory is created 0700 by the system. Refuse a shared or
    // group-accessible directory such as /tmp before binding a well-known name
    // there. A missing directory is left for bind() to report.
    if let Ok(metadata) = std::fs::metadata(&dir) {
        use std::os::unix::fs::MetadataExt;
        if metadata.mode() & 0o077 != 0 {
            return Err(format!(
                "XDG_RUNTIME_DIR {} is accessible by other users; expected mode 0700",
                dir.display()
            ));
        }
    }
    Ok(dir.join("cobalt-session.sock"))
}

/// The listening end of the control channel.
///
/// The server owns the socket file: it refuses to replace a socket that still
/// answers, removes a stale one, and deletes its own file when it is dropped.
/// Clients speak one line and get one line back.
#[derive(Debug)]
pub struct ControlServer {
    path: PathBuf,
    commands: CommandQueue,
}

impl ControlServer {
    /// Listen in this user's runtime directory.
    pub fn start() -> Result<Self, String> {
        Self::start_at(socket_path()?)
    }

    /// Listen on one path. Tests use a temporary directory.
    fn start_at(path: PathBuf) -> Result<Self, String> {
        let listener = match std::os::unix::net::UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                // The path is taken. A socket that still answers belongs to a
                // live session and must not be touched. Bind first, probe only
                // after a failed bind: two sessions that start together can then
                // never delete each other's fresh socket.
                if std::os::unix::net::UnixStream::connect(&path).is_ok() {
                    return Err(format!(
                        "another session is already listening on {}",
                        path.display()
                    ));
                }
                // A socket left behind by a session that died does not answer.
                std::fs::remove_file(&path)
                    .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
                std::os::unix::net::UnixListener::bind(&path)
                    .map_err(|error| format!("cannot listen on {}: {error}", path.display()))?
            }
            Err(error) => {
                return Err(format!("cannot listen on {}: {error}", path.display()));
            }
        };
        // Only the logged-in user may drive their own desktop.
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
                .map_err(|error| format!("cannot protect {}: {error}", path.display()))?;
        }

        let commands: CommandQueue = Arc::new(Mutex::new(VecDeque::new()));
        let thread_commands = commands.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                // A client that connects and says nothing owns only its own
                // thread; it cannot hold up the next command.
                let commands = thread_commands.clone();
                std::thread::spawn(move || answer_client(stream, &commands));
            }
        });
        Ok(Self { path, commands })
    }

    /// The queue the frame timer drains.
    pub fn commands(&self) -> CommandQueue {
        self.commands.clone()
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        // Only this server bound the path, so only this server removes it.
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Read one word from one client and send one word back.
fn answer_client(mut stream: std::os::unix::net::UnixStream, commands: &CommandQueue) {
    use std::io::{BufRead, BufReader, Read, Write};

    // A client that connects and says nothing gets an answer, not a stuck
    // thread. The read gives up quickly and the line is capped.
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let mut word = String::new();
    {
        let mut reader = BufReader::new((&stream).take(MAX_COMMAND_BYTES));
        let _ = reader.read_line(&mut word);
    }
    let answer = match Command::parse(&word) {
        Some(command) => {
            commands
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push_back(command);
            "ok"
        }
        None => "unknown command",
    };
    let _ = stream.write_all(format!("{answer}\n").as_bytes());
}

/// Send one command to a session on `path`.
#[cfg(unix)]
pub fn send_to(path: &Path, command: Command) -> Result<String, String> {
    use std::io::{Read, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(path)
        .map_err(|error| format!("no running session at {}: {error}", path.display()))?;
    stream
        .write_all(format!("{}\n", command.word()).as_bytes())
        .map_err(|error| format!("cannot send to {}: {error}", path.display()))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .ok();
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| format!("no answer from {}: {error}", path.display()))?;
    Ok(answer.trim().to_string())
}

/// Send one command to the session in this user's runtime directory.
#[cfg(unix)]
pub fn send(command: Command) -> Result<String, String> {
    send_to(&socket_path()?, command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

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
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let path = socket_path_in(Some(dir.path().as_os_str().to_owned())).expect("path");
        assert_eq!(path, dir.path().join("cobalt-session.sock"));
        if let Ok(path) = socket_path() {
            assert_eq!(path.file_name().unwrap(), "cobalt-session.sock");
            if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
                assert_eq!(path.parent().unwrap(), Path::new(&dir));
            }
        }
    }

    #[test]
    fn a_missing_runtime_directory_is_refused_not_shared_with_other_users() {
        let error = socket_path_in(None).unwrap_err();
        assert!(error.contains("XDG_RUNTIME_DIR"));
        // An empty value is as useless as an unset one.
        assert!(socket_path_in(Some("".into())).is_err());
        // A relative path would silently place the socket in the caller's cwd.
        assert!(socket_path_in(Some("relative/runtime".into())).is_err());
    }

    #[test]
    fn a_world_writable_runtime_directory_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        let error = socket_path_in(Some(dir.path().as_os_str().to_owned())).unwrap_err();
        assert!(error.contains("accessible by other users"), "{error}");
    }

    #[test]
    fn a_server_answers_and_queues_the_command() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let server = ControlServer::start_at(path.clone()).expect("server");
        assert_eq!(send_to(&path, Command::Toggle).unwrap(), "ok");
        assert_eq!(send_to(&path, Command::Quit).unwrap(), "ok");

        let queue_handle = server.commands();
        let mut queue = queue_handle.lock().unwrap();
        let commands: Vec<Command> = queue.drain(..).collect();
        assert_eq!(commands, vec![Command::Toggle, Command::Quit]);
    }

    #[test]
    fn a_second_server_refuses_to_cut_off_a_live_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let _server = ControlServer::start_at(path.clone()).expect("first server");
        let error = ControlServer::start_at(path.clone()).unwrap_err();
        assert!(error.contains("already listening"), "{error}");
        // The first session still answers.
        assert_eq!(send_to(&path, Command::Toggle).unwrap(), "ok");
    }

    #[test]
    fn a_stale_socket_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let dead = std::os::unix::net::UnixListener::bind(&path).unwrap();
        drop(dead);
        assert!(path.exists());
        let _server = ControlServer::start_at(path.clone()).expect("replace the stale socket");
        assert_eq!(send_to(&path, Command::Toggle).unwrap(), "ok");
    }

    #[test]
    fn only_one_of_several_racing_servers_owns_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let mut handles = Vec::new();
        for _ in 0..8 {
            let path = path.clone();
            handles.push(std::thread::spawn(move || ControlServer::start_at(path)));
        }
        let servers: Vec<ControlServer> = handles
            .into_iter()
            .filter_map(|handle| handle.join().unwrap().ok())
            .collect();
        assert_eq!(servers.len(), 1, "exactly one session owns the socket");
        assert_eq!(send_to(&path, Command::Toggle).unwrap(), "ok");
    }

    #[test]
    fn a_silent_client_does_not_block_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let _server = ControlServer::start_at(path.clone()).expect("server");
        let _silent = std::os::unix::net::UnixStream::connect(&path).unwrap();
        assert_eq!(send_to(&path, Command::Toggle).unwrap(), "ok");
    }

    #[test]
    fn an_unknown_word_gets_an_answer_and_queues_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let server = ControlServer::start_at(path.clone()).expect("server");
        let mut stream = std::os::unix::net::UnixStream::connect(&path).unwrap();
        stream.write_all(b"reboot\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert_eq!(answer.trim(), "unknown command");
        assert!(server.commands().lock().unwrap().is_empty());
    }

    #[test]
    fn only_the_owner_can_use_the_socket_and_dropping_removes_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        {
            let _server = ControlServer::start_at(path.clone()).expect("server");
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(!path.exists(), "a clean exit removes its own socket");
    }

    #[test]
    fn a_missing_session_gives_a_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = send_to(&dir.path().join("nothing.sock"), Command::Toggle).unwrap_err();
        assert!(error.contains("no running session"), "{error}");
    }
}
