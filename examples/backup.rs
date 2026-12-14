//! Runs a backup from the terminal, until the app has a window:
//!
//!     cargo run --release --example backup -- PHONE_FOLDER BACKUP_FOLDER [--copy]
//!
//! Without --copy it only shows what would be done.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use photos_backup_tool::plan::{Different, plan};
use photos_backup_tool::{backup, drive, phone, scan};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (from, to, copy) = match args.as_slice() {
        [from, to] => (Path::new(from), Path::new(to), false),
        [from, to, flag] if flag == "--copy" => (Path::new(from), Path::new(to), true),
        _ => return Err("usage: backup PHONE_FOLDER BACKUP_FOLDER [--copy]".into()),
    };
    let on_phone = phone::scan(from)?;
    let on_drive = scan::scan(to)?;
    let rules = drive::rules(to)?;
    let preview = plan(&on_phone.media, &on_drive, rules, &Different::new());
    println!(
        "{} photos and videos on the phone: {} to copy ({:.1} MB), {} already on the drive",
        on_phone.media.len(),
        preview.copy.len(),
        preview.bytes_to_copy() as f64 / 1e6,
        preview.present.len(),
    );
    println!("{} other files will not be copied", on_phone.ignored.len());
    for problem in on_phone.problems.iter().chain(&preview.problems) {
        println!("  {}: {}", problem.path, problem.reason);
    }
    if !copy {
        return Ok(());
    }

    let report = backup::run(
        from,
        to,
        &on_phone.media,
        &on_drive,
        rules,
        &AtomicBool::new(false),
        &mut |p| {
            print!(
                "\r{:?} {}/{} files, {:.0}/{:.0} MB ",
                p.stage,
                p.files_done,
                p.files_total,
                p.bytes_done as f64 / 1e6,
                p.bytes_total as f64 / 1e6
            );
            let _ = std::io::stdout().flush();
        },
    )?;
    println!(
        "\n{} copied and checked, {} already there and checked, {} failed",
        report.copied.len(),
        report.already_there.len(),
        report.failed.len()
    );
    for problem in &report.failed {
        println!("  {}: {}", problem.path, problem.reason);
    }
    match report.stopped {
        Some(reason) => Err(format!("stopped early: {reason}").into()),
        None => Ok(()),
    }
}
