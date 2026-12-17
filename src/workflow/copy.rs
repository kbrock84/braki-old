//! A separate copy of a repository for agents that change files, so that nothing happens to the original.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Copy {
    repository: PathBuf,
    /// Where the copy is.
    pub root: PathBuf,
    /// The folder in it that corresponds to where the run was started.
    pub folder: PathBuf,
    pub branch: String,
    start: String,
    /// What connects it to the repository.
    link: String,
    /// Whether the original has changes that were never committed, which the copy doesn't have.
    pub misses_changes: bool,
}

fn git(folder: &Path, arguments: &[&str]) -> Result<String, String> {
    let program = super::find_program("git", folder).ok_or("git isn't installed")?;
    let output = Command::new(program).arg("-C").arg(folder).args(arguments).stdin(Stdio::null()).output();
    let output = output.map_err(|e| format!("can't run git: {e}"))?;
    match output.status.success() {
        true => Ok(String::from_utf8_lossy(&output.stdout).trim().to_string()),
        false => Err(String::from_utf8_lossy(&output.stderr).trim().to_string()),
    }
}

/// The repository that a folder is in, and its last commit.
fn repository(folder: &Path) -> Result<(PathBuf, String), String> {
    if super::find_program("git", folder).is_none() {
        return Err("git isn't installed".to_string());
    }
    let repository = git(folder, &["rev-parse", "--show-toplevel"])
        .map_err(|_| "this folder isn't in a git repository".to_string())?;
    let start = git(folder, &["rev-parse", "--verify", "HEAD"])
        .map_err(|_| "this repository has no commits yet".to_string())?;
    Ok((PathBuf::from(repository), start))
}

impl Copy {
    /// Finds out whether there is something to copy, without changing anything.
    pub fn check(folder: &Path) -> Result<(), String> {
        repository(folder).map(|_| ())
    }

    /// Makes a new working tree, on a branch of its own, from the last commit.
    pub fn create(folder: &Path, root: &Path, name: &str) -> Result<Copy, String> {
        let (repository, start) = repository(folder)?;
        let within = git(folder, &["rev-parse", "--show-prefix"])?;
        let misses_changes = !git(folder, &["status", "--porcelain"])?.is_empty();
        let branch = format!("braki/{name}");
        let place = root.to_str().ok_or("the folder for copies has an unusual name")?;
        git(&repository, &["worktree", "add", "--quiet", "-b", &branch, place, &start])?;
        let link = fs::read_to_string(root.join(".git")).map_err(|e| format!("the copy can't be read: {e}"))?;
        let folder = if within.is_empty() { root.to_path_buf() } else { root.join(within) };
        // A folder that was never committed isn't in the copy.
        let folder = if folder.is_dir() { folder } else { root.to_path_buf() };
        Ok(Copy { repository, root: root.to_path_buf(), folder, branch, start, link, misses_changes })
    }

    /// Removes the copy if nothing was changed in it. Returns whether it is still there.
    pub fn finish(&self) -> bool {
        // An agent could have pointed it at settings of its own, which can make git run any program.
        if fs::read_to_string(self.root.join(".git")).ok().as_ref() != Some(&self.link) {
            return true;
        }
        let same = |arguments: &[&str], expected: &str| git(&self.root, arguments).is_ok_and(|found| found == expected);
        let unchanged = same(&["status", "--porcelain"], "") && same(&["rev-parse", "HEAD"], &self.start);
        let Some(place) = self.root.to_str().filter(|_| unchanged) else { return true };
        let removed = git(&self.repository, &["worktree", "remove", place]).is_ok();
        if removed {
            let _ = git(&self.repository, &["branch", "--quiet", "-D", &self.branch]);
        }
        !removed
    }
}
