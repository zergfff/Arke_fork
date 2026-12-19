//! Compressing and extracting with the 7-Zip or WinRAR the user has installed, when the setting
//! `archive_tool` asks for it (`builtin` keeps Arke's own). Background threads only.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::settings::ArchiveTool;

/// The external program found for the setting.
pub(crate) struct ExtTool {
    program: PathBuf,
    kind: ArchiveTool,
}

/// The external program for the setting; `None` for Arke's own, or when the chosen program isn't
/// installed where it usually is (Arke's own does the job then).
pub(crate) fn for_tool(tool: ArchiveTool) -> Option<ExtTool> {
    match tool {
        ArchiveTool::Builtin => None,
        ArchiveTool::SevenZip => find(&["7z.exe", "7za.exe"]).map(|program| ExtTool {
            program,
            kind: ArchiveTool::SevenZip,
        }),
        ArchiveTool::WinRar => find(&["WinRAR.exe"]).map(|program| ExtTool {
            program,
            kind: ArchiveTool::WinRar,
        }),
    }
}

fn find(names: &[&str]) -> Option<PathBuf> {
    let dirs = ["7-Zip", "WinRAR"];
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(root) = std::env::var_os(var) {
            for dir in dirs {
                for name in names {
                    candidates.push(PathBuf::from(&root).join(dir).join(name));
                }
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in names {
                candidates.push(dir.join(name));
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Compresses `sources` into `dest` (a .zip) with the tool.
pub(crate) fn compress(
    tool: &ExtTool,
    sources: &[PathBuf],
    dest: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut cmd = Command::new(&tool.program);
    match tool.kind {
        ArchiveTool::SevenZip => {
            cmd.arg("a").arg("-tzip").arg("-y");
        }
        ArchiveTool::WinRar => {
            cmd.arg("a").arg("-afzip").arg("-y").arg("-r");
        }
        ArchiveTool::Builtin => unreachable!(),
    }
    cmd.arg(dest);
    for source in sources {
        cmd.arg(source);
    }
    run(cmd, cancel)
}

/// Extracts `archive` into `dest` with the tool.
pub(crate) fn extract(
    tool: &ExtTool,
    archive: &Path,
    dest: &Path,
    password: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut cmd = Command::new(&tool.program);
    match tool.kind {
        ArchiveTool::SevenZip => {
            cmd.arg("x").arg("-y").arg(format!("-o{}", dest.display()));
            if let Some(password) = password {
                cmd.arg(format!("-p{password}"));
            }
            cmd.arg(archive);
        }
        ArchiveTool::WinRar => {
            cmd.arg("x").arg("-y").arg("-ibck").arg(archive);
            let mut folder = dest.as_os_str().to_os_string();
            folder.push("\\");
            cmd.arg(folder);
            if let Some(password) = password {
                cmd.arg(format!("-p{password}"));
            }
        }
        ArchiveTool::Builtin => unreachable!(),
    }
    run(cmd, cancel)
}

fn run(mut cmd: Command, cancel: &AtomicBool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("{} exited with {status}", cmd.get_program().to_string_lossy()))
                };
            }
            Ok(None) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}
