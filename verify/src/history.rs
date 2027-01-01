use crate::{FILES, Result, ensure};
use std::{fs, io::Read, path::Path, process::Command};

pub const TAG: &str = "b716b993ba954422fff7844b271cef3e7b9b446b";
pub const SNAPSHOT: &str = "eeb0c3a7df789f09e77c1e60fb00fe1b7aaf595e";
const ROOT: &str = "origin/v1.0.0";

fn git(args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        .arg("--no-replace-objects")
        .args(args)
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|_| "git")?;
    ensure(out.status.success(), "history")?;
    Ok(out.stdout)
}

fn exact_dir(path: &Path, names: &[&str]) -> Result<()> {
    ensure(
        path.symlink_metadata().is_ok_and(|m| m.is_dir()),
        "directory",
    )?;
    let entries = fs::read_dir(path).map_err(|_| "directory")?;
    let mut count = 0;
    for entry in entries {
        let name = entry.map_err(|_| "directory")?.file_name();
        ensure(names.iter().any(|&n| name == n), "extra_member")?;
        count += 1;
    }
    ensure(count == names.len(), "missing_member")
}

fn same(path: &Path, bytes: &[u8]) -> Result<()> {
    let meta = path.symlink_metadata().map_err(|_| "missing_file")?;
    ensure(
        meta.is_file() && meta.len() == bytes.len() as u64,
        "file_type_size",
    )?;
    let mut input = Vec::with_capacity(bytes.len() + 1);
    fs::File::open(path)
        .map_err(|_| "working_copy")?
        .take(bytes.len() as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|_| "working_copy")?;
    ensure(input == bytes, "working_copy")
}

pub fn bundle(base: &Path, members: &[Vec<u8>; 3]) -> Result<()> {
    exact_dir(base, &["manifest.json", "server"])?;
    exact_dir(&base.join("server"), &["main.mjs", "wtn.fanout.mjs"])?;
    for (member, (name, _)) in members.iter().zip(FILES) {
        same(&base.join(name), member)?;
    }
    Ok(())
}

pub fn read() -> Result<(Vec<u8>, [Vec<u8>; 3])> {
    ensure(
        git(&["rev-parse", "--verify", "refs/tags/v1.0.0"])? == format!("{TAG}\n").as_bytes(),
        "tag",
    )?;
    git(&["merge-base", "--is-ancestor", TAG, SNAPSHOT])?;
    git(&["merge-base", "--is-ancestor", SNAPSHOT, "HEAD"])?;
    ensure(
        git(&["ls-tree", "-r", "--name-only", TAG])? == b"server.json\n",
        "tag_tree",
    )?;
    let descriptor = git(&["show", &format!("{TAG}:server.json")])?;
    same(Path::new("server.json"), &descriptor)?;
    let paths = ["--", "server.json", ROOT];
    let tree = |rev: &str| git(&[&["ls-tree", "-r", rev][..], &paths].concat());
    ensure(tree(SNAPSHOT)? == tree("HEAD")?, "snapshot_tree")?;
    let base = Path::new(ROOT);
    ensure(
        Path::new("origin")
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir()),
        "directory",
    )?;
    let mut members = [Vec::new(), Vec::new(), Vec::new()];
    for (member, (name, _)) in members.iter_mut().zip(FILES) {
        *member = git(&["show", &format!("{SNAPSHOT}:{ROOT}/{name}")])?;
    }
    bundle(base, &members)?;
    Ok((descriptor, members))
}
