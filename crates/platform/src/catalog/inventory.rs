use super::*;
use std::collections::BTreeMap;

/// Inventory is only used by the local permission picker. A match grants nothing.
pub fn installed() -> Vec<PathBuf> {
    sources().into_keys().collect()
}

/// Map canonical identities to the OS launchers that carry their icons.
pub fn sources() -> BTreeMap<PathBuf, PathBuf> {
    let mut paths = BTreeMap::new();
    let mut collect = |p: PathBuf, icon: PathBuf| {
        if let Some(c) = canonical(&p) {
            paths.insert(c, icon);
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = r#"
 [Console]::OutputEncoding=[Text.Encoding]::UTF8
 $shell=New-Object -ComObject WScript.Shell
 foreach($folder in 'CommonPrograms','Programs') {
   $dir=[Environment]::GetFolderPath($folder)
   if ($dir) {
     Get-ChildItem -LiteralPath $dir -Filter '*.lnk' -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
       $file=$shell.CreateShortcut($_.FullName).TargetPath
       if($file -match '^[a-z]:\\.*\.exe$' -and $file -notmatch 'unins(tall)?\d*\.exe$'){ $file }
     }
   }
 }"#;
        if let Some(dir) = env::var_os("SystemRoot")
            && let Ok(result) = std::process::Command::new(
                PathBuf::from(dir).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
            )
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(0x08000000)
            .output()
        {
            for line in String::from_utf8_lossy(&result.stdout).lines() {
                collect(line.into(), line.into())
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let mut dirs = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
        ];
        if let Some(home) = env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Applications"))
        }
        for dir in dirs {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let app = entry.path();
                if app.extension().is_none_or(|v| v != "app") {
                    continue;
                }
                if let Ok(out) = std::process::Command::new("/usr/bin/plutil")
                    .args(["-extract", "CFBundleExecutable", "raw", "-o", "-"])
                    .arg(app.join("Contents/Info.plist"))
                    .output()
                    && out.status.success()
                {
                    collect(
                        app.join("Contents/MacOS")
                            .join(String::from_utf8_lossy(&out.stdout).trim()),
                        app,
                    )
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mut dirs = vec![
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
        ];
        if let Some(home) = env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/share/applications"))
        }
        for dir in dirs {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.path().extension().is_none_or(|v| v != "desktop") {
                    continue;
                }
                if let Ok(file) = fs::read_to_string(entry.path())
                    && let Some(bin) = file
                        .lines()
                        .find_map(|l| l.strip_prefix("Exec="))
                        .and_then(|s| s.split_whitespace().next())
                {
                    let bin = bin.trim_matches('"');
                    if matches!(bin, "env" | "sh" | "bash" | "flatpak" | "snap" | "xdg-open") {
                        continue;
                    }
                    for prefix in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
                        collect(Path::new(prefix).join(bin), entry.path());
                    }
                }
            }
        }
    }
    paths
}
