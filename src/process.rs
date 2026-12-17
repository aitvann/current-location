use std::collections::{HashMap, hash_map};
use std::io::BufRead;

use anyhow::Context;
use rustc_hash::FxBuildHasher;

use crate::tosubstr::ToSubStr;
use crate::walk::Node;

pub type Pid = i32;
pub type ProcessTree = HashMap<Pid, Process, FxBuildHasher>;

const PROCESS_TREE_CAPACITY: usize = 2048;

#[derive(Default, Clone, Debug)]
pub struct ProcessInfo {
    pub pid: Pid,
    pub name: String,
}

impl ProcessInfo {
    pub const fn new(pid: Pid, name: String) -> Self {
        Self { pid, name }
    }
}

#[derive(Clone, Debug)]
pub struct Process {
    info: ProcessInfo,
    children: Vec<Pid>,
}

impl Process {
    pub const fn new(info: ProcessInfo) -> Self {
        Self {
            info,
            children: vec![],
        }
    }

    pub const fn new_with_children(info: ProcessInfo, children: Vec<Pid>) -> Self {
        Self { info, children }
    }
}

impl Node<ProcessInfo> for Process {
    type Context = ProcessTree;

    fn data(&self) -> &ProcessInfo {
        &self.info
    }

    fn data_mut(&mut self) -> &mut ProcessInfo {
        &mut self.info
    }

    fn children<'a>(&'a self, tree: &'a Self::Context) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter_map(|pid| tree.get(pid))
    }
}

#[derive(Debug, Clone)]
struct Status {
    /// Command run by this process.
    pub name: String,
}

impl procfs::FromBufRead for Status {
    fn from_buf_read<R: BufRead>(mut reader: R) -> procfs::ProcResult<Self> {
        let mut line = String::new();
        while reader.read_line(&mut line)? != 0 {
            let Some(name) = line.strip_prefix("Name:") else {
                line.clear();
                continue;
            };

            let range = line.substr_range(name.trim()).expect("name is within line");
            line.to_substr(range);
            let status = Self { name: line };
            return Ok(status);
        }

        let err = procfs::ProcError::NotFound(None);
        Err(err)
    }
}

/// Builds a [`ProcessTree`] from flat `(pid, name, ppid)` edges for tests.
///
/// Every edge inserts its node; a `Some(ppid)` links the node to its
/// parent, creating a placeholder parent if it was not listed. Parents may
/// appear after their children.
#[cfg(test)]
pub(crate) fn test_tree(edges: &[(Pid, &str, Option<Pid>)]) -> ProcessTree {
    let mut tree = ProcessTree::default();
    for &(pid, name, ppid) in edges {
        tree.entry(pid)
            .or_insert_with(|| Process::new(ProcessInfo::new(pid, name.to_string())));
        if let Some(ppid) = ppid {
            let parent = tree
                .entry(ppid)
                .or_insert_with_key(|&pid| Process::new(ProcessInfo::new(pid, String::new())));
            parent.children.push(pid);
        }
    }
    tree
}

/// Builds a [`ProcessTree`] out of every process currently visible in `/proc`.
///
/// Processes that die mid-scan are skipped; children of PID 1 are left out on
/// purpose (their `children` vec would be huge and useless).
///
/// # Errors
///
/// Returns an error when `/proc` cannot be read, or when a process's `stat`
/// or `status` file cannot be read.
pub fn build_process_tree() -> anyhow::Result<ProcessTree> {
    let mut processes = ProcessTree::with_capacity_and_hasher(PROCESS_TREE_CAPACITY, FxBuildHasher);
    for proc in procfs::process::all_processes().context("read /proc")? {
        // Process could die by the time we come to it, it's normal
        let Ok(proc) = proc else { continue };

        let stat = proc.stat().context("read stat file")?;
        let status = proc
            .read::<_, Status>("status")
            .context("read status file")?;
        let info = ProcessInfo::new(proc.pid(), status.name);

        match processes.entry(proc.pid()) {
            hash_map::Entry::Occupied(mut e) => {
                e.get_mut().info = info;
            }
            hash_map::Entry::Vacant(e) => {
                e.insert(Process::new(info));
            }
        }

        // skipping root process because it's `children` vec is going to be huge and useless
        if stat.ppid == 1 {
            continue;
        }

        processes
            .entry(stat.ppid)
            .and_modify(|pproc| pproc.children.push(proc.pid()))
            .or_insert_with(|| {
                Process::new_with_children(ProcessInfo::default(), vec![proc.pid()])
            });
    }

    Ok(processes)
}
