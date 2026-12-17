#![feature(slice_range)]

use std::env;
use std::fs::{self, File};
use std::ops::ControlFlow;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::{io, sync::LazyLock};

use anyhow::{Context, anyhow};
use hyprland::{data::Client, shared::HyprDataActiveOptional};
use serde::{Deserialize, Serialize};

use crate::process::{Pid, Process, ProcessInfo, ProcessTree};
use crate::walk::{ContinueFlow, Node, Walker, WalkerNode};

pub mod process;
pub mod tosubstr;
pub mod walk;

const KNOWN_PROCS: &[&str] = &["zsh", "nvim"];
const BFS_HEAP_CAPACITY: usize = 1024;
static LOCATIONS_PATH: LazyLock<PathBuf> =
    LazyLock::new(|| PathBuf::from(format!("/tmp/current-location-{}", nix::unistd::geteuid())));

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LocationData {
    location: PathBuf,
    nvim_pipe: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<bool>,
}

impl LocationData {
    pub fn fallback() -> Self {
        Self {
            location: env::home_dir().unwrap_or_else(|| PathBuf::from("/home/root/")),
            nvim_pipe: None,
            fallback: true.into(),
        }
    }
}

#[derive(Clone, Debug)]
struct LocationSearch<'a> {
    known_procs: Vec<&'a ProcessInfo>,
}

impl<'a> LocationSearch<'a> {
    fn new() -> Self {
        Self {
            known_procs: Vec::with_capacity(KNOWN_PROCS.len() * 4),
        }
    }

    fn handle_node(
        &mut self,
        node: WalkerNode<'a, ProcessInfo, Process>,
    ) -> ControlFlow<Pid, ContinueFlow> {
        if cfg!(debug_assertions) {
            println!(
                "{} - {} process({}): {:?}",
                node.depth,
                node.sibling_no,
                node.inner.data().pid,
                node.inner.data().name
            );
        }

        if KNOWN_PROCS.contains(&node.inner.data().name.as_str()) {
            self.known_procs.push(node.inner.data());
        }

        ControlFlow::Continue(ContinueFlow::Forward)
    }

    fn select(&self) -> Option<&'a ProcessInfo> {
        self.known_procs.last().copied()
    }
}

fn build_path(pid: Pid, name: &str) -> PathBuf {
    let filename = format!("{name}-{pid}.txt");
    LOCATIONS_PATH.join(filename)
}

/// Resolves the registry path of the nearest known process of the active window.
///
/// Returns `Ok(None)` when there is no active window or when no known process
/// is found in the active window's process subtree.
///
/// # Errors
///
/// Returns an error when the process tree cannot be built, when the active
/// client cannot be queried, or when `active_pid` is not part of the process
/// tree.
///
/// # Panics
///
/// Panics if the Hyprland task handle is missing, which cannot happen while
/// `active_pid` is `None`.
pub async fn search(active_pid: Option<Pid>) -> anyhow::Result<Option<PathBuf>> {
    let active_pid_fut = if active_pid.is_none() {
        tokio::spawn(Client::get_active_async()).into()
    } else {
        None
    };

    let processes = process::build_process_tree().context("build processes tree")?;

    let active_pid = if let Some(active_pid) = active_pid {
        active_pid
    } else {
        let Some(active_client) = active_pid_fut
            .expect("fut is present if active_pid is None")
            .await
            .context("join failed")?
            .context("failed to get active client")?
        else {
            return Ok(None);
        };

        active_client.pid
    };

    let Some(selected_proc) =
        find_location_process(&processes, active_pid).context("process not found")?
    else {
        return Ok(None);
    };

    let path = build_path(selected_proc.pid, &selected_proc.name);
    Ok(path.into())
}

/// Finds the nearest known process: BFS from `active_pid` towards its
/// children, returning the last known process visited (the deepest one,
/// behavior on tie is unspecified).
///
/// Returns an error if `active_pid` is not in `processes`.
fn find_location_process(
    processes: &ProcessTree,
    active_pid: Pid,
) -> anyhow::Result<Option<&ProcessInfo>> {
    let root = processes.get(&active_pid).context("process not found")?;
    let mut walker = Walker::with_capacity(root, processes, BFS_HEAP_CAPACITY);
    let mut location_search = LocationSearch::new();
    _ = walker.bfs(|node| location_search.handle_node(node));
    Ok(location_search.select())
}

/// Reads the location registry entry of the active window.
///
/// Falls back to [`LocationData::fallback`] when there is no known process or
/// no registry file for it.
///
/// # Errors
///
/// Returns an error when the location file exists but cannot be opened or
/// deserialized.
pub async fn get(active_pid: Option<Pid>) -> anyhow::Result<LocationData> {
    let Some(path) = search(active_pid).await? else {
        return Ok(LocationData::fallback());
    };

    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(LocationData::fallback()),
        Err(err) => return Err(anyhow!(err).context("open location file")),
    };

    // Blocking executor but it's fine here
    let data: LocationData =
        serde_json::from_reader(file).context("deserialize + write to file")?;
    Ok(data)
}

/// Writes `location` into the registry for every given `pid` under `name`.
///
/// # Errors
///
/// Returns an error when the registry directory cannot be created, its
/// permissions cannot be set, or a location file cannot be opened or written.
pub fn write(
    name: &str,
    pids: Vec<Pid>,
    location: PathBuf,
    nvim_pipe: Option<String>,
) -> anyhow::Result<()> {
    let data = LocationData {
        location,
        nvim_pipe,
        fallback: None,
    };

    fs::create_dir_all(LOCATIONS_PATH.as_path()).context("create location dir")?;
    fs::set_permissions(LOCATIONS_PATH.as_path(), fs::Permissions::from_mode(0o700))
        .context("set permissions for location registry")?;

    for pid in pids {
        let path = build_path(pid, name);
        let file = File::options()
            .write(true)
            .truncate(true)
            .create(true)
            .open(path)
            .context("open location file")?;
        file.metadata()
            .context("access file's metadata")?
            .permissions()
            .set_mode(0o600);

        // Blocking executor but it's fine here
        serde_json::to_writer(file, &data).context("serialize + parse to file")?;
    }

    Ok(())
}

/// Removes the whole location registry directory.
///
/// A missing registry is not an error.
///
/// # Errors
///
/// Returns an error when the registry directory cannot be removed.
pub fn clear() -> anyhow::Result<()> {
    match fs::remove_dir_all(LOCATIONS_PATH.as_path()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_tree;

    /// kitty(100) -> zsh(200) -> nvim(300)
    fn linear_tree() -> ProcessTree {
        test_tree(&[
            (100, "kitty", None),
            (200, "zsh", Some(100)),
            (300, "nvim", Some(200)),
        ])
    }

    #[test]
    fn unknown_active_pid_is_an_error() {
        let tree = linear_tree();
        assert!(find_location_process(&tree, 999).is_err());
    }

    #[test]
    fn finds_deepest_known_process() {
        let tree = linear_tree();
        let found = find_location_process(&tree, 100)
            .expect("kitty is in the tree")
            .expect("a known process exists");
        assert_eq!(found.pid, 300);
        assert_eq!(found.name, "nvim");
    }

    #[test]
    fn no_known_process_returns_none() {
        let tree = test_tree(&[(100, "kitty", None), (200, "fish", Some(100))]);
        let found = find_location_process(&tree, 100).expect("kitty is in the tree");
        assert!(found.is_none());
    }

    #[test]
    fn does_not_leave_the_subtree() {
        let tree = test_tree(&[
            (100, "kitty", None),
            (200, "zsh", Some(100)),
            (400, "kitty", None),
            (300, "nvim", Some(400)),
        ]);
        let found = find_location_process(&tree, 100)
            .expect("kitty is in the tree")
            .expect("zsh is known");
        // the nvim under the other kitty must not be found
        assert_eq!(found.pid, 200);
    }
}
