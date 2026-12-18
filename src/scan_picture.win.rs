//! Single-image Windows Image Acquisition through its standard scanner dialog.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use pubcraft_core::model::ImageBytes;

use super::{ScanError, scan_result};

const SCAN: &str = r#"
$ErrorActionPreference = 'Stop'
try {
    $manager = New-Object -ComObject WIA.DeviceManager
    $scanners = @($manager.DeviceInfos | Where-Object { $_.Type -eq 1 })
    if ($scanners.Count -eq 0) { exit 3 }
    $dialog = New-Object -ComObject WIA.CommonDialog
    $picture = $dialog.ShowAcquireImage(1, 0, 0, '{B96B3CAF-0728-11D3-9D7B-0000F81EF32E}', $true, $true, $false)
    if ($null -eq $picture) { exit 2 }
    $picture.SaveFile($env:PUBCRAFT_SCAN_OUTPUT)
    exit 0
} catch {
    exit 4
}
"#;

pub fn scan() -> Result<Option<ImageBytes>, ScanError> {
    let folder = tempfile::tempdir().map_err(|_| ScanError::Unavailable)?;
    let target = folder.path().join("scan.png");
    let windows = std::env::var_os("SystemRoot").ok_or(ScanError::Unavailable)?;
    let shell = Path::new(&windows).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let exit = Command::new(shell)
        .args(["-NoLogo", "-NoProfile", "-STA", "-Command", SCAN])
        .env("PUBCRAFT_SCAN_OUTPUT", &target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .status()
        .map_err(|_| ScanError::Unavailable)?;
    scan_result(exit.code(), || pubcraft_core::import::read_capped(&target).ok().map(ImageBytes::new))
}
