mod archive;
mod history;
#[cfg(test)]
mod tests;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, io, path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, &'static str>;
const PIN: &str = "da55ddf7290b4726a32ec160b4c778a61569283b1f81d3dde0fc34c7a21526f4";
const FILES: [(&str, &str); 3] = [
    ("manifest.json", "manifest_sha256"),
    ("server/main.mjs", "adapter_sha256"),
    ("server/wtn.fanout.mjs", "module_sha256"),
];
const KIND: &str = "wtn.fanout.origin.1";

fn ensure(ok: bool, error: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(error) }
}

fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn verify(descriptor: &[u8], files: &[Vec<u8>; 3], reader: Option<impl io::Read>) -> Result<Value> {
    ensure(hash(descriptor) == PIN, "descriptor_digest")?;
    let record: Value = serde_json::from_slice(descriptor).map_err(|_| "descriptor")?;
    let wtn = &record["_meta"]["io.modelcontextprotocol.registry/publisher-provided"]["wtn"];
    let source = &wtn["source"];
    let package = &record["packages"][0];
    let expected = package["fileSha256"].as_str().ok_or("package")?;
    let mut edges = vec![
        json!([history::TAG, "pins", PIN]),
        json!([PIN, "pins", expected]),
    ];
    for ((path, field), member) in FILES.into_iter().zip(files) {
        let digest = hash(member);
        ensure(source[field] == digest, field)?;
        edges.push(json!([history::SNAPSHOT, "preserves", path, digest]));
    }
    let manifest: Value = serde_json::from_slice(&files[0]).map_err(|_| "manifest")?;
    let entry = &manifest["server"];
    ensure(
        manifest["version"] == record["version"]
            && manifest["repository"]["type"] == "git"
            && record["repository"]["source"] == "github"
            && manifest["repository"]["url"] == record["repository"]["url"]
            && entry["entry_point"] == FILES[1].0
            && entry["mcp_config"]["command"] == wtn["entry"]["command"]
            && entry["mcp_config"]["args"]
                == json!([
                    "--permission",
                    "--allow-fs-read=${__dirname}/server",
                    "${__dirname}/server/main.mjs"
                ]),
        "entry",
    )?;
    edges.push(json!([FILES[0].0, "entry", FILES[1].0]));
    let matched = if let Some(input) = reader {
        archive::compare(input, expected, files)?;
        edges.push(json!([expected, "members_identical", history::SNAPSHOT]));
        Some(true)
    } else {
        None
    };
    Ok(json!({
        "kind": KIND,
        "ok": true,
        "scope": "post_release_content",
        "version": record["version"],
        "archive": package["identifier"],
        "archive_matched": matched,
        "tag_contains_sources": false,
        "snapshot": history::SNAPSHOT,
        "original_build_source": null,
        "builder": null,
        "edges": edges,
        "pq_authorized": false,
        "authority": []
    }))
}

// Run a separately reviewed binary outside the candidate. These modes need neither Git
// nor the source checkout. The pinned descriptor still binds every embedded member.
fn consumer(bundle: Option<&Path>) -> Result<Value> {
    let members = [
        include_bytes!("../../origin/v1.0.0/manifest.json").to_vec(),
        include_bytes!("../../origin/v1.0.0/server/main.mjs").to_vec(),
        include_bytes!("../../origin/v1.0.0/server/wtn.fanout.mjs").to_vec(),
    ];
    let mut evidence = verify(
        include_bytes!("../../server.json"),
        &members,
        bundle.is_none().then(|| io::stdin().lock()),
    )?;
    if let Some(dir) = bundle {
        history::bundle(dir, &members)?;
        evidence["bundle_matched"] = json!(true);
    }
    evidence["scope"] = json!("offline_package_content");
    evidence["history_checked"] = json!(false);
    Ok(evidence)
}

fn run() -> Result<Value> {
    let mut args = env::args_os().skip(1);
    let arg = args.next().ok_or("command")?;
    if arg == "update" || arg == "upgrade" {
        return Err("untrusted_update");
    }
    if arg == "bundle" {
        let dir = args.next().ok_or("command")?;
        ensure(args.next().is_none(), "command")?;
        return consumer(Some(Path::new(&dir)));
    }
    if arg == "package" {
        ensure(args.next().is_none(), "command")?;
        return consumer(None);
    }
    ensure(
        (arg == "source" || arg == "archive") && args.next().is_none(),
        "command",
    )?;
    let (descriptor, files) = history::read()?;
    verify(
        &descriptor,
        &files,
        (arg == "archive").then(|| io::stdin().lock()),
    )
}

fn main() -> ExitCode {
    let (mut reply, status) = match run() {
        Ok(evidence) => (evidence, ExitCode::SUCCESS),
        Err(error) => (
            json!({"kind":KIND,"ok":false,"error":error,"authority":[],"pq_authorized":false}),
            ExitCode::from(2),
        ),
    };
    reply["decision"] = if reply["ok"] == true {
        json!("review_only")
    } else {
        json!("hold")
    };
    reply["update_policy"] = json!({"v":1,"signature":"ML-DSA-87","oid":"2.16.840.1.101.3.4.3.19","trusted_issuer":null,"allow_fallback":false});
    for field in [
        "automatic_update",
        "update",
        "install",
        "run",
        "sign",
        "pay",
    ] {
        reply[field] = json!(false);
    }
    println!("{reply}");
    status
}
