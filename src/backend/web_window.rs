use super::{paths, session_vault};
use crate::utils::{find_in_path, is_executable_file, running_executable};
use gtk::glib;
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};

const PROGRAM: &str = "xylarblox-web-window";
const BRIDGE_VARIABLE: &str = "ROSEMARY_WEBKIT_BRIDGE";
pub const SOCKET_FOLDER: &str = "xylarblox-web";
const DEFAULT_PREFIX_DATA: &str = "default";
const PREFIX_DIGEST_BYTES: usize = 8;

pub struct WebWindow {
    program: PathBuf,
    socket: PathBuf,
    data_directory: PathBuf,
}

pub struct RunningWebWindow {
    process: Child,
    socket: PathBuf,
}

impl WebWindow {
    pub fn for_prefix(prefix_directory: Option<&Path>, stays_only_in_memory: bool) -> Option<Self> {
        Some(Self {
            program: program()?,
            socket: socket_folder()?.join(unused_socket_name()),
            data_directory: if stays_only_in_memory {
                session_vault::web_window_folder(prefix_directory)
            } else {
                data_directory(prefix_directory)
            },
        })
    }

    pub fn rosemary_environment(&self) -> (&'static str, &Path) {
        (BRIDGE_VARIABLE, &self.socket)
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.arg(&self.socket).arg(&self.data_directory);
        command
    }

    pub fn running(self, process: Child) -> RunningWebWindow {
        RunningWebWindow {
            process,
            socket: self.socket,
        }
    }
}

impl Drop for RunningWebWindow {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = fs::remove_file(&self.socket);
    }
}

pub fn data_directory(prefix_directory: Option<&Path>) -> PathBuf {
    paths::web_window_directory().join(data_name(prefix_directory))
}

fn socket_folder() -> Option<PathBuf> {
    let folder = glib::user_runtime_dir().join(SOCKET_FOLDER);
    match DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)
    {
        Ok(()) => Some(folder),
        Err(error) => {
            eprintln!("Couldn't create {}: {error}", folder.display());
            None
        }
    }
}

fn unused_socket_name() -> String {
    static NAMED_SO_FAR: AtomicU32 = AtomicU32::new(0);
    let number = NAMED_SO_FAR.fetch_add(1, Ordering::Relaxed);
    format!("{}-{number}.sock", process::id())
}

pub fn is_installed() -> bool {
    program().is_some()
}

fn program() -> Option<PathBuf> {
    let beside_xylarblox = running_executable()
        .ok()
        .map(|xylarblox| xylarblox.with_file_name(PROGRAM))
        .filter(|program| is_executable_file(program));
    beside_xylarblox.or_else(|| find_in_path(PROGRAM))
}

pub fn data_name(prefix_directory: Option<&Path>) -> String {
    let Some(prefix_directory) = prefix_directory else {
        return DEFAULT_PREFIX_DATA.to_owned();
    };
    Sha256::digest(prefix_directory.as_os_str().as_encoded_bytes())
        .iter()
        .take(PREFIX_DIGEST_BYTES)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_side_by_side_never_share_a_socket() {
        assert_ne!(unused_socket_name(), unused_socket_name());
    }

    #[test]
    fn each_prefix_keeps_its_own_web_sign_in() {
        let first = data_name(Some(Path::new("/prefixes/first")));

        assert_eq!(first, data_name(Some(Path::new("/prefixes/first"))));
        assert_ne!(first, data_name(Some(Path::new("/prefixes/second"))));
        assert_ne!(first, data_name(None));
        assert_eq!(first.len(), PREFIX_DIGEST_BYTES * 2);
    }
}
