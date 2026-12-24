//! The launcher's entry of a build from the source, handed to the installer (Linux).
//!
//! `scripts/install-app.sh` writes an entry that starts the binary where it was built. Rune's installer leaves every entry and icon alone that it did not write, so after `--install-linux` the launcher
//! would go on opening the old build. So an entry that is still, line for line, what that script writes is marked as the installer's own first, and the script's icons go. One that a person changed stays.

use std::path::Path;

/// What `scripts/install-app.sh` writes, but for the program it starts.
const WRITTEN: [&str; 9] = [
    "[Desktop Entry]",
    "Type=Application",
    "Name=rundr",
    "Comment=Agents, terminals and their changes",
    "Exec=",
    "Icon=rundr",
    "Terminal=false",
    "Categories=Development;",
    "StartupWMClass=rundr",
];

/// What the installer (`rune_update::linux`) knows its own entries by.
const MARK: &str = "X-Rune-Managed=true";

fn is_ours(entry: &str) -> bool {
    let lines: Vec<&str> = entry.lines().collect();
    lines.len() == WRITTEN.len() && lines.iter().zip(WRITTEN).all(|(line, want)| if want == "Exec=" { line.starts_with("Exec=\"/") && line.ends_with("/rundr\"") } else { *line == want })
}

/// Marks the script's entry in `data` (`~/.local/share`) and takes its icons away. True when there was one. The entry goes on working as it is if the install then fails.
pub fn source_build(data: &Path) -> std::io::Result<bool> {
    let path = data.join("applications/rundr.desktop");
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Ok(false);
    }
    let entry = std::fs::read_to_string(&path)?;
    if !is_ours(&entry) {
        return Ok(false);
    }
    std::fs::write(&path, format!("{}\n{MARK}\n", entry.trim_end()))?;
    for icon in ["512x512/apps/rundr.png", "scalable/apps/rundr.svg"] {
        match std::fs::remove_file(data.join("icons/hicolor").join(icon)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    /// The script itself writes the entry, so a change of it that this file does not follow fails here.
    #[test]
    fn the_scripts_entry_is_handed_over_and_a_persons_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("share");
        let binary = dir.path().join("my $builds/rundr");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::write(&binary, "").unwrap();
        assert!(Command::new("chmod").arg("+x").arg(&binary).status().unwrap().success());
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install-app.sh");
        let written = Command::new("bash").arg(script).arg("--linux").arg("--binary").arg(&binary).arg("--to").arg(&data).output().unwrap();
        assert!(written.status.success(), "{written:?}");
        let (entry, png) = (data.join("applications/rundr.desktop"), data.join("icons/hicolor/512x512/apps/rundr.png"));
        let as_written = fs::read_to_string(&entry).unwrap();
        assert!(png.exists());

        let changed = as_written.replace("Terminal=false", "Terminal=true");
        fs::write(&entry, &changed).unwrap();
        assert!(!source_build(&data).unwrap());
        assert_eq!(fs::read_to_string(&entry).unwrap(), changed);
        assert!(png.exists());

        fs::write(&entry, &as_written).unwrap();
        assert!(source_build(&data).unwrap());
        assert_eq!(fs::read_to_string(&entry).unwrap(), format!("{as_written}{MARK}\n"));
        assert!(!png.exists());
        assert!(!source_build(&data).unwrap(), "handed over once");
    }
}
