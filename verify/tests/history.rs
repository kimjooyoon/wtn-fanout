use serde_json::{Value, json};
use std::{env, fs, path::PathBuf, process::Command};

struct Copy(PathBuf);
impl Drop for Copy {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Copy {
    fn empty() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = env::temp_dir().join(format!("fanout-{}-{serial}", std::process::id()));
        fs::create_dir(&temp).unwrap();
        Self(temp)
    }

    fn clone(tags: bool) -> Self {
        let copy = Self::empty();
        let mut git = Command::new("git");
        git.args(["clone", "--quiet", "--no-hardlinks", "--local"]);
        if !tags {
            git.arg("--no-tags");
        }
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        assert!(git.arg(repo).arg(&copy.0).status().unwrap().success());
        copy
    }

    fn check(&self, args: &[&str], error: Option<&str>) -> Value {
        let run = Command::new(env!("CARGO_BIN_EXE_wtn-fanout-origin"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(run.stderr.is_empty());
        let reply: Value = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(
            run.status.code(),
            Some(if error.is_some() { 2 } else { 0 }),
            "{reply}"
        );
        assert_eq!(reply["ok"], error.is_none());
        assert_eq!(reply["pq_authorized"], false);
        assert_eq!(reply["authority"], json!([]));
        assert_eq!(reply["error"].as_str(), error);
        for field in [
            "automatic_update",
            "update",
            "install",
            "run",
            "sign",
            "pay",
        ] {
            assert_eq!(reply[field], false);
        }
        assert_eq!(
            reply["update_policy"],
            json!({"v":1,"signature":"ML-DSA-87","oid":"2.16.840.1.101.3.4.3.19","trusted_issuer":null,"allow_fallback":false})
        );
        reply
    }
}

#[test]
fn missing_tag_or_input_stops_without_an_implicit_fetch() {
    Copy::clone(false).check(&["source"], Some("history"));
    let repo = Copy::clone(true);
    repo.check(&["source"], None);
    repo.check(&[], Some("command"));
    repo.check(&["archive"], Some("archive_size"));
    repo.check(&["archive", "source"], Some("command"));
    repo.check(&["install"], Some("command"));
}

#[test]
fn a_working_copy_cannot_substitute_for_the_reviewed_bytes() {
    let repo = Copy::clone(true);
    let server = repo.0.join("origin/v1.0.0/server");
    let path = server.join("main.mjs");
    let extra = server.join("extra.mjs");
    fs::write(&extra, b"").unwrap();
    repo.check(&["source"], Some("extra_member"));
    fs::remove_file(&extra).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes[0] ^= 1;
    fs::write(&path, &bytes).unwrap();
    repo.check(&["source"], Some("working_copy"));
    fs::remove_file(&path).unwrap();
    repo.check(&["source"], Some("missing_member"));
    #[cfg(unix)]
    {
        bytes[0] ^= 1;
        let identical = repo.0.join("other");
        fs::write(&identical, bytes).unwrap();
        std::os::unix::fs::symlink(identical, path).unwrap();
        repo.check(&["source"], Some("file_type_size"));
    }
}

#[test]
fn standalone_checks_never_trust_the_candidate_or_an_update_request() {
    let bundle = Copy::empty();
    fs::create_dir(bundle.0.join("server")).unwrap();
    let origin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../origin/v1.0.0");
    for file in ["manifest.json", "server/main.mjs", "server/wtn.fanout.mjs"] {
        fs::copy(origin.join(file), bundle.0.join(file)).unwrap();
    }
    let check = |args: &[&str], error| bundle.check(args, error);
    let reply = check(&["bundle", "."], None);
    assert_eq!(reply["history_checked"], false);
    assert_eq!(reply["archive_matched"], Value::Null);
    assert_eq!(reply["bundle_matched"], true);
    assert_eq!(reply["decision"], "review_only");
    check(&["package"], Some("archive_size"));
    check(&["bundle"], Some("command"));
    check(&["bundle", ".", "--update"], Some("command"));
    check(&["package", "--update"], Some("command"));
    for suite in ["ML-DSA-87", "ML-DSA-65", "Ed25519"] {
        check(&["update", suite], Some("untrusted_update"));
    }
    check(&["upgrade"], Some("untrusted_update"));
    let member = bundle.0.join("server/main.mjs");
    let mut bytes = fs::read(&member).unwrap();
    bytes[0] ^= 1;
    fs::write(&member, &bytes).unwrap();
    check(&["bundle", "."], Some("working_copy"));
    fs::write(bundle.0.join("other"), b"").unwrap();
    check(&["bundle", "."], Some("extra_member"));
}
