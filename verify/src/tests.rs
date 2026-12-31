use super::*;
use std::io::Read;

const RECORD: &[u8] = include_bytes!("../../server.json");

fn inputs() -> [Vec<u8>; 3] {
    [
        include_bytes!("../../origin/v1.0.0/manifest.json").to_vec(),
        include_bytes!("../../origin/v1.0.0/server/main.mjs").to_vec(),
        include_bytes!("../../origin/v1.0.0/server/wtn.fanout.mjs").to_vec(),
    ]
}

fn local(descriptor: &[u8], files: &[Vec<u8>; 3]) -> Result<Value> {
    verify(descriptor, files, None::<io::Empty>)
}

#[test]
fn source_alone_leaves_archive_and_builder_unobserved() {
    let evidence = local(RECORD, &inputs()).unwrap();
    for key in ["archive_matched", "builder", "original_build_source"] {
        assert_eq!(evidence.get(key), Some(&Value::Null));
    }
    assert_eq!(evidence["snapshot"], history::SNAPSHOT);
    assert_eq!(evidence["tag_contains_sources"], false);
    assert_eq!(evidence["pq_authorized"], false);
    assert_eq!(evidence["authority"], json!([]));
    assert_eq!(evidence["edges"].as_array().unwrap().len(), 6);
}

#[test]
fn every_member_and_its_path_are_bound() {
    for (i, (_, field)) in FILES.into_iter().enumerate() {
        let mut files = inputs();
        files[i][0] ^= 1;
        assert_eq!(local(RECORD, &files), Err(field));
        files[i].clear();
        assert_eq!(local(RECORD, &files), Err(field));
    }
    let mut files = inputs();
    files.swap(1, 2);
    assert_eq!(local(RECORD, &files), Err("adapter_sha256"));
}

#[test]
fn matching_caller_supplied_hash_is_insufficient() {
    let mut files = inputs();
    files[1].push(b'\n');
    let mut descriptor: Value = serde_json::from_slice(RECORD).unwrap();
    descriptor["_meta"]["io.modelcontextprotocol.registry/publisher-provided"]["wtn"]["source"]["adapter_sha256"] =
        hash(&files[1]).into();
    assert_eq!(
        local(&serde_json::to_vec(&descriptor).unwrap(), &files),
        Err("descriptor_digest")
    );
}

#[test]
fn malformed_or_unbounded_archive_never_degrades_to_source_only() {
    let files = inputs();
    for len in [0, 1, 7278, 7280] {
        assert_eq!(
            verify(RECORD, &files, Some(&vec![0u8; len][..])),
            Err("archive_size")
        );
    }
    let mut reader = io::repeat(1).take(1 << 32);
    assert_eq!(
        verify(RECORD, &files, Some(&mut reader)),
        Err("archive_size")
    );
    assert_eq!(reader.limit(), (1 << 32) - 7280);
    assert_eq!(
        verify(RECORD, &files, Some(&[0xffu8; 7279][..])),
        Err("archive_digest")
    );
    assert_eq!(
        archive::compare(&[0u8; 7279][..], &hash(&[0; 7279]), &files),
        Err("archive")
    );
}
