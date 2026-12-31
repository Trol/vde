use std::{
    fs,
    io::{Cursor, Write},
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{
    InZip, bzipped, everything_below, file_in_tar, folder_in_tar, gzipped, link_in_tar, seven_of,
    tar_of, xzipped, zip_of, zstded,
};
use crate::{Reading, list, scratch::Scratch, unpack};

fn samples() -> Vec<(&'static str, Vec<u8>)> {
    let tar = tar_of(&[
        folder_in_tar("d"),
        file_in_tar("d/a", "some words, some words"),
        link_in_tar("d/l", "a"),
    ]);
    let deflated = {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));

        zip.start_file("d/a", options).unwrap();
        zip.write_all(b"some words, some words").unwrap();
        zip.add_symlink("d/l", "a", options).unwrap();
        zip.finish().unwrap().into_inner()
    };
    let stored = zip_of(&[
        InZip::stored(b"d/a", b"some words"),
        InZip::stored(b"b", b"more"),
    ]);

    vec![
        ("zip", deflated),
        ("stored zip", stored),
        (
            "7z",
            seven_of(&[("d/a", b"some words, some words"), ("b", b"more")]),
        ),
        ("tar", tar.clone()),
        ("tar.gz", gzipped(&tar)),
        ("tar.xz", xzipped(&tar)),
        ("tar.zst", zstded(&tar)),
        ("tar.bz2", bzipped(&tar)),
        ("gz", gzipped(b"some words, some words")),
        ("xz", xzipped(b"some words, some words")),
        ("zst", zstded(b"some words, some words")),
        ("bz2", bzipped(b"some words, some words")),
    ]
}

fn tried(scratch: &Scratch, bytes: &[u8]) {
    let archive = scratch.written("broken.bin", bytes);
    let out = scratch.at("out");

    let _ = list(&archive, &Reading::default());
    let unpacked = unpack(&archive, &out, &Reading::default());

    assert_eq!(unpacked.is_ok(), out.exists(), "{unpacked:?}");

    if out.exists() {
        fs::remove_dir_all(&out).unwrap();
    }

    let left: Vec<_> = everything_below(&scratch.at(".")).into_keys().collect();

    assert_eq!(left, [std::path::PathBuf::from("broken.bin")]);
}

#[test]
fn every_truncation_of_every_kind_is_survived_and_writes_nothing_outside() {
    let scratch = Scratch::new("truncated");

    for (kind, bytes) in samples() {
        for length in 0..bytes.len() {
            let step = if bytes.len() > 2000 && length % 64 != 0 {
                continue;
            } else {
                length
            };

            eprintln!("{kind} cut to {step}");
            tried(&scratch, &bytes[..step]);
        }
    }
}

#[test]
fn flipped_bytes_in_every_kind_are_survived_and_write_nothing_outside() {
    let scratch = Scratch::new("flipped");

    for (kind, bytes) in samples() {
        for at in 0..bytes.len() {
            for flip in [0x01, 0x80, 0xff] {
                let mut flipped = bytes.clone();

                flipped[at] ^= flip;

                eprintln!("{kind} byte {at} by {flip:#x}");
                tried(&scratch, &flipped);
            }
        }
    }
}
