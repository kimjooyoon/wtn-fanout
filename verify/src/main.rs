mod archive;
mod history;
#[cfg(test)]
mod tests;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, io, process::ExitCode};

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

fn run() -> Result<Value> {
    let mut args = env::args_os().skip(1);
    let arg = args.next().ok_or("command")?;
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
    match run() {
        Ok(evidence) => {
            println!("{evidence}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!(
                "{}",
                json!({"kind":KIND,"ok":false,"error":error,"authority":[],"pq_authorized":false})
            );
            ExitCode::from(2)
        }
    }
}
