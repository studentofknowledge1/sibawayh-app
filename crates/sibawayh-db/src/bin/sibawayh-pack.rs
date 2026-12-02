//! Makes the shipped form of the dbs: `sibawayh-pack <data dir> <out dir> [zstd level]` reads
//! lexicon.db and books.db from the data dir (read-only) and writes lexicon.db.zst, books.db.zst and manifest.json.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(src), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: sibawayh-pack <data dir> <out dir> [zstd level, 19 by default]");
        return ExitCode::FAILURE;
    };
    let level = match args.get(2).map(|l| l.parse::<i32>()) {
        None => 19,
        Some(Ok(l)) => l,
        Some(Err(e)) => {
            eprintln!("zstd level: {e}");
            return ExitCode::FAILURE;
        }
    };
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
    let workers = u32::try_from(workers).unwrap_or(1);
    match sibawayh_db::firstrun::pack(
        &PathBuf::from(src),
        &PathBuf::from(out),
        &["lexicon.db", "books.db"],
        level,
        workers,
    ) {
        Ok(m) => {
            for d in m.dbs {
                println!("{} → {} ({} bytes, sha256 {})", d.name, d.packed, d.size, d.packed_sha256);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sibawayh-pack: {e}");
            ExitCode::FAILURE
        }
    }
}
