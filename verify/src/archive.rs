use crate::{FILES, Result, ensure, hash};
use flate2::bufread::DeflateDecoder;
use rawzip::{CompressionMethod, ZipArchive};
use std::io::Read;

const SIZE: u64 = 7279;

pub fn compare(reader: impl Read, expected: &str, files: &[Vec<u8>; 3]) -> Result<()> {
    let mut raw = Vec::with_capacity(SIZE as usize + 1);
    reader
        .take(SIZE + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "input")?;
    ensure(raw.len() as u64 == SIZE, "archive_size")?;
    ensure(hash(&raw) == expected, "archive_digest")?;
    members(&raw, files)
}

fn members(raw: &[u8], files: &[Vec<u8>; 3]) -> Result<()> {
    let zip = ZipArchive::from_slice(raw).map_err(|_| "archive")?;
    ensure(zip.entries_hint() == FILES.len() as u64, "entry_count")?;
    let mut entries = zip.entries();
    for ((name, _), source) in FILES.into_iter().zip(files) {
        let item = entries
            .next_entry()
            .map_err(|_| "directory")?
            .ok_or("missing_member")?;
        ensure(
            item.file_path().as_bytes() == name.as_bytes(),
            "member_path",
        )?;
        let len = source.len() as u64;
        ensure(item.uncompressed_size_hint() == len, "member_size")?;
        ensure(
            item.compression_method() == CompressionMethod::DEFLATE,
            "compression",
        )?;
        let local = zip.get_entry(item.wayfinder()).map_err(|_| "member")?;
        let mut decoded = Vec::with_capacity(source.len() + 1);
        local
            .verifying_reader(DeflateDecoder::new(local.data()))
            .take(len + 1)
            .read_to_end(&mut decoded)
            .map_err(|_| "member_crc")?;
        ensure(&decoded == source, "member_bytes")?;
    }
    ensure(
        entries.next_entry().map_err(|_| "directory")?.is_none(),
        "extra_member",
    )
}
