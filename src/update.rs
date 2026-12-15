//! Updates from GitHub: Pubcraft looks for a newer release when it opens, and when File > Options >
//! Check Now (or File > Check for Updates) is pressed, and offers to put it in place.
//!
//! Adapted from NoteCraft's `update.rs`. Pubcraft asks GitHub for the newest release, and if it is
//! newer than this copy, downloads the file made for this computer, checks it against the SHA-256
//! the release publishes, and puts it in place when the window closes:
//!
//! - Windows, installed in Program Files: the MSI runs with a progress bar only, then Pubcraft
//!   starts again.
//! - Windows, anywhere else: the portable zip is unpacked and copied over this folder, then
//!   Pubcraft starts again.
//! - Linux, AppImage: the new AppImage replaces this one, then it starts.
//! - Linux, deb or rpm: the package is handed to the system's software installer.
//! - macOS: the app bundle is replaced from the disk image, then it starts. If that is not
//!   allowed, the disk image is opened instead.
//!
//! The steps that replace files run in a small script that waits for this window to close first,
//! so nothing is overwritten while it is in use. A file that does not match its published checksum
//! is never run. No code signature is needed: the releases are not signed yet.
//!
//! Pictures and tests never go to the network: their checks answer at once.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use egui::{Button, ProgressBar, Ui, vec2};

use crate::app::App;
use crate::dialogs::{Act, Dialog};
use crate::files::After;
use crate::lang::{tr, trf};

/// This copy's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The newest published release, as GitHub's API describes it.
pub const RELEASES_API: &str = "https://api.github.com/repos/AlienTechSoftware/pubcraft/releases/latest";
/// Every release, for when a check cannot be answered.
pub const RELEASES_PAGE: &str = "https://github.com/AlienTechSoftware/pubcraft/releases";
/// Every file Pubcraft downloads comes from under here: Pubcraft's own releases on GitHub. GitHub
/// writes the repository's name as `Pubcraft`, so case does not count.
const DOWNLOADS: &str = "https://github.com/alientechsoftware/pubcraft/releases/download/";

/// Whether a file's address is one of Pubcraft's own release downloads. Anything else in the
/// release answer is never fetched.
pub fn is_release_download(url: &str) -> bool {
    url.get(..DOWNLOADS.len()).is_some_and(|start| start.eq_ignore_ascii_case(DOWNLOADS)) && {
        let rest = &url[DOWNLOADS.len()..];
        !rest.is_empty() && !rest.contains("..") && !rest.contains(['?', '#', '\\'])
    }
}

/// One file of a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: Option<u64>,
    /// Lower-case hex, when GitHub gives it with the file.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: semver::Version,
    pub tag: String,
    /// The release's page.
    pub page: String,
    pub assets: Vec<Asset>,
}

/// A release tag as a version: `v0.1.1` and `0.1.1` are both 0.1.1.
pub fn parse_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.trim().trim_start_matches('v')).ok()
}

/// Whether `latest` is newer than the running version. A running version that does not parse is
/// treated as older, so the user is not left on it.
pub fn is_newer(latest: &semver::Version, running: &str) -> bool {
    parse_version(running).is_none_or(|r| *latest > r)
}

/// The release in GitHub's `releases/latest` answer.
pub fn parse_release(json: &serde_json::Value) -> Option<Release> {
    let tag = json.get("tag_name")?.as_str()?.to_owned();
    let version = parse_version(&tag)?;
    let page = json.get("html_url").and_then(|u| u.as_str()).unwrap_or(RELEASES_PAGE).to_owned();
    let assets = json
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    let name = a.get("name")?.as_str()?.to_owned();
                    let url = a.get("browser_download_url")?.as_str().filter(|u| is_release_download(u))?.to_owned();
                    let size = a.get("size").and_then(|s| s.as_u64());
                    let sha256 = a
                        .get("digest")
                        .and_then(|d| d.as_str())
                        .and_then(|d| d.strip_prefix("sha256:"))
                        .filter(|h| is_hex_digest(h))
                        .map(str::to_ascii_lowercase);
                    Some(Asset { name, url, size, sha256 })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Release { version, tag, page, assets })
}

fn is_hex_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// How this copy of Pubcraft was installed, which decides the file to download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    WindowsMsi,
    WindowsPortable,
    LinuxAppImage,
    LinuxDeb,
    LinuxRpm,
    MacApp,
    /// A tarball or a build on a system with no file of its own: the release page is the way.
    Other,
}

/// Facts about the computer that decide [`Install`], gathered by [`Install::detect`].
#[derive(Clone, Debug, Default)]
pub struct Machine {
    pub os: &'static str,
    pub exe: PathBuf,
    /// `$APPIMAGE`, set by the AppImage runtime to the AppImage file itself.
    pub appimage: Option<PathBuf>,
    /// Windows' Program Files folders.
    pub program_files: Vec<PathBuf>,
    pub debian: bool,
    pub redhat: bool,
}

impl Install {
    pub fn detect() -> Install {
        let program_files = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
        let machine = Machine {
            os: std::env::consts::OS,
            exe: std::env::current_exe().unwrap_or_default(),
            appimage: std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()),
            program_files,
            debian: Path::new("/etc/debian_version").exists(),
            redhat: Path::new("/etc/redhat-release").exists() || Path::new("/etc/fedora-release").exists() || Path::new("/etc/SuSE-release").exists(),
        };
        Install::of(&machine)
    }

    /// The install kind for the given facts.
    pub fn of(m: &Machine) -> Install {
        match m.os {
            "windows" => {
                if m.program_files.iter().any(|p| !p.as_os_str().is_empty() && starts_with_ignore_case(&m.exe, p)) {
                    Install::WindowsMsi
                } else {
                    Install::WindowsPortable
                }
            }
            "linux" if m.appimage.is_some() => Install::LinuxAppImage,
            // The deb and the rpm put the program in /usr/bin; a tarball or a build is elsewhere.
            "linux" if m.exe.starts_with("/usr/bin") && m.debian => Install::LinuxDeb,
            "linux" if m.exe.starts_with("/usr/bin") && m.redhat => Install::LinuxRpm,
            "macos" if bundle_of(&m.exe).is_some() => Install::MacApp,
            _ => Install::Other,
        }
    }

    /// The end of the release file's name for this install, after `<version>-`.
    fn suffix(self, arch: &str) -> Option<String> {
        let linux_arch = match arch {
            "x86_64" => "x86_64",
            "aarch64" => "aarch64",
            _ => return None,
        };
        Some(match self {
            Install::WindowsMsi if arch == "x86_64" => "windows-x64.msi".into(),
            Install::WindowsPortable if arch == "x86_64" => "windows-x64-portable.zip".into(),
            Install::LinuxAppImage => format!("linux-{linux_arch}.AppImage"),
            Install::LinuxDeb => format!("linux-{linux_arch}.deb"),
            Install::LinuxRpm => format!("linux-{linux_arch}.rpm"),
            Install::MacApp => format!("macos-{linux_arch}.dmg"),
            _ => return None,
        })
    }
}

fn starts_with_ignore_case(path: &Path, prefix: &Path) -> bool {
    let path = path.to_string_lossy().to_lowercase().replace('/', "\\");
    let prefix = prefix.to_string_lossy().to_lowercase().replace('/', "\\");
    let prefix = prefix.trim_end_matches('\\');
    path.starts_with(&format!("{prefix}\\"))
}

/// The `.app` folder an executable sits in: `/Applications/Pubcraft.app/Contents/MacOS/pubcraft`
/// gives `/Applications/Pubcraft.app`.
pub fn bundle_of(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// The release file for this install and processor, if the release has one. `pubcraft-cli-...`
/// files are the command line alone and never match.
pub fn asset_for<'a>(install: Install, arch: &str, release: &'a Release) -> Option<&'a Asset> {
    let name = format!("pubcraft-{}-{}", release.version, install.suffix(arch)?);
    release.assets.iter().find(|a| a.name == name)
}

/// The release file for this copy of Pubcraft.
fn asset_here(release: &Release) -> Option<&Asset> {
    asset_for(Install::detect(), std::env::consts::ARCH, release)
}

/// The SHA-256 a `SHA256SUMS.txt` gives for `name` (the `sha256sum` format: digest, two spaces or
/// a space and a star, then the file name).
pub fn sha256_from_sums(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (digest, rest) = line.trim().split_once(char::is_whitespace)?;
        let file = rest.trim_start().trim_start_matches('*');
        (file == name && is_hex_digest(digest)).then(|| digest.to_ascii_lowercase())
    })
}

/// The SHA-256 of a file, in lower-case hex.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether a file's SHA-256 is `expected` (lower-case hex).
pub fn matches_digest(path: &Path, expected: &str) -> bool {
    sha256_file(path).is_ok_and(|actual| actual == expected)
}

/// Unpacks a zip into `dest`, skipping any entry whose name would land outside it.
pub fn unzip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else { continue };
        let out = dest.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut target = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The folder a portable zip unpacked into: its single top-level folder, or `dest` itself.
pub fn unpacked_root(dest: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = std::fs::read_dir(dest).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    match entries.as_slice() {
        [only] if only.is_dir() => only.clone(),
        _ => dest.to_path_buf(),
    }
}

/// Where downloads go: a folder only this user can write to. Windows and macOS give each user a
/// temporary folder of their own; Linux's `/tmp` is shared, so the user's cache is used there.
pub fn download_root(os: &str, temp: &Path, xdg_cache: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
    let base = match os {
        "linux" => xdg_cache
            .filter(|p| p.is_absolute())
            .or_else(|| home.filter(|p| p.is_absolute()).map(|h| h.join(".cache")))
            .unwrap_or_else(|| temp.to_path_buf()),
        _ => temp.to_path_buf(),
    };
    base.join("pubcraft-update")
}

/// A path written into a POSIX shell script, quoted so spaces and quotes stay part of it.
pub fn sh_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// A path written into a Windows batch file: in double quotes, with `%` doubled so it is not read
/// as a variable. Windows paths cannot contain `"`.
pub fn cmd_quote(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy().replace('%', "%%"))
}

/// The lines that wait until process `pid` (this window) has gone.
fn sh_wait(pid: u32) -> String {
    format!("while kill -0 {pid} 2>/dev/null; do sleep 0.5; done\n")
}

fn cmd_wait(pid: u32) -> String {
    format!(
        ":wait\r\ntasklist /FI \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul\r\nif not errorlevel 1 (\r\n  timeout /t 1 /nobreak >nul\r\n  goto wait\r\n)\r\n"
    )
}

/// The script that puts a new AppImage in place of the running one and starts it.
pub fn appimage_script(pid: u32, new: &Path, target: &Path) -> String {
    let (new, target) = (sh_quote(new), sh_quote(target));
    format!("#!/bin/sh\n{}chmod 755 {new} && mv -f {new} {target}\nexec {target}\n", sh_wait(pid))
}

/// The script that replaces a macOS app bundle from a disk image and starts it, or opens the disk
/// image when the bundle cannot be replaced (for example without the rights to).
pub fn mac_script(pid: u32, dmg: &Path, bundle: &Path) -> String {
    let (dmg, app) = (sh_quote(dmg), sh_quote(bundle));
    let (new, old) = (sh_quote(&bundle.with_extension("app.new")), sh_quote(&bundle.with_extension("app.old")));
    format!(
        "#!/bin/sh\n{wait}mnt=\"$(mktemp -d)\" || {{ open {dmg}; exit 0; }}\n\
         if ! hdiutil attach -nobrowse -readonly -mountpoint \"$mnt\" {dmg} >/dev/null; then open {dmg}; exit 0; fi\n\
         src=\"$(find \"$mnt\" -maxdepth 1 -name '*.app' | head -n 1)\"\n\
         rm -rf {new} {old}\n\
         if [ -n \"$src\" ] && ditto \"$src\" {new} && mv {app} {old} && mv {new} {app}; then\n\
         \x20 rm -rf {old}\n\
         \x20 hdiutil detach \"$mnt\" -quiet\n\
         \x20 open {app}\n\
         else\n\
         \x20 [ -d {old} ] && [ ! -d {app} ] && mv {old} {app}\n\
         \x20 rm -rf {new}\n\
         \x20 hdiutil detach \"$mnt\" -quiet\n\
         \x20 open {dmg}\n\
         fi\n",
        wait = sh_wait(pid)
    )
}

/// The batch file that runs the MSI with a progress bar only, then starts Pubcraft again.
pub fn msi_script(pid: u32, msi: &Path, exe: &Path) -> String {
    format!("@echo off\r\n{}msiexec /i {} /passive /norestart\r\nstart \"\" {}\r\n", cmd_wait(pid), cmd_quote(msi), cmd_quote(exe))
}

/// The batch file that copies an unpacked portable zip over this folder, then starts Pubcraft
/// again.
pub fn portable_script(pid: u32, unpacked: &Path, folder: &Path, exe: &Path) -> String {
    format!(
        "@echo off\r\n{}robocopy {} {} /E /IS /IT /NFL /NDL /NJH /NJS /NP >nul\r\nstart \"\" {}\r\n",
        cmd_wait(pid),
        cmd_quote(unpacked),
        cmd_quote(folder),
        cmd_quote(exe)
    )
}

/// Where the updater has got to.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    /// This copy is the newest release, or newer.
    UpToDate,
    Available(Box<Release>),
    Downloading {
        release: Box<Release>,
        done: u64,
        total: Option<u64>,
    },
    Verifying(Box<Release>),
    /// Downloaded and checked: the script puts it in place when the window closes.
    Ready(Box<Release>),
    /// The package was handed to the system's installer; nothing more to do here.
    Handed(Box<Release>),
    Failed(String),
}

impl Status {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading { .. } | Self::Verifying(_))
    }
}

/// A script that waits for this window to close, then puts the update in place.
#[derive(Debug)]
struct Script {
    path: PathBuf,
    windows: bool,
}

#[derive(Default)]
struct Shared {
    status: Status,
    /// The check was asked for, so its answer is shown whatever it is.
    asked: bool,
    /// A check that was not asked for found a release the window has not offered yet.
    found: Option<Box<Release>>,
    script: Option<Script>,
}

/// The updater's state, shared with the threads that check and download.
#[derive(Default)]
pub struct Updater {
    shared: Arc<Mutex<Shared>>,
    /// Answer without the network, for pictures and tests.
    offline: bool,
}

impl Updater {
    /// `offline`: answer without the network, for pictures and tests.
    pub fn new(offline: bool) -> Self {
        Self { offline, ..Default::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        lock(&self.shared)
    }

    pub fn status(&self) -> Status {
        self.lock().status.clone()
    }

    pub fn set(&self, status: Status) {
        self.lock().status = status;
    }

    /// Ask GitHub for the newest release, in the background. `asked`: the user pressed a button,
    /// rather than the window opening.
    pub fn check(&self, ctx: &egui::Context, asked: bool) {
        let mut s = self.lock();
        if s.status.busy() || matches!(s.status, Status::Ready(_)) {
            return;
        }
        s.asked = asked;
        if self.offline {
            s.status = Status::UpToDate;
            return;
        }
        s.status = Status::Checking;
        drop(s);
        self.spawn(ctx, "pubcraft-update-check", |shared| {
            let status = match net::latest() {
                Ok(release) if is_newer(&release.version, VERSION) => Status::Available(Box::new(release)),
                Ok(_) => Status::UpToDate,
                Err(why) => Status::Failed(why),
            };
            let mut s = lock(shared);
            if let (Status::Available(release), false) = (&status, s.asked) {
                s.found = Some(release.clone());
            }
            s.status = status;
        });
    }

    /// A release that a check nobody asked for found, once.
    pub fn take_found(&self) -> Option<Box<Release>> {
        self.lock().found.take()
    }

    /// Download, check and prepare the release on offer, in the background.
    pub fn install(&self, ctx: &egui::Context) {
        let Status::Available(release) = self.status() else { return };
        self.set(Status::Downloading { release: release.clone(), done: 0, total: None });
        let ctx2 = ctx.clone();
        self.spawn(ctx, "pubcraft-update", move |shared| {
            let set = |status: Status| {
                lock(shared).status = status;
                ctx2.request_repaint();
            };
            let status = match net::fetch(&release, &set) {
                Ok(Prepared::Script(script)) => {
                    lock(shared).script = Some(script);
                    Status::Ready(release)
                }
                Ok(Prepared::Handed) => Status::Handed(release),
                Err(why) => Status::Failed(why),
            };
            set(status);
        });
    }

    fn spawn(&self, ctx: &egui::Context, name: &str, work: impl FnOnce(&Mutex<Shared>) + Send + 'static) {
        let (shared, ctx) = (self.shared.clone(), ctx.clone());
        let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
            work(&shared);
            ctx.request_repaint();
        });
        if let Err(e) = spawned {
            self.set(Status::Failed(e.to_string()));
        }
    }

    /// Start the script that puts the update in place, now that the window is closing.
    pub fn finish(&self) {
        if let Some(script) = self.lock().script.take()
            && let Err(e) = if script.windows { run_cmd(&script.path) } else { run_sh(&script.path) }
        {
            eprintln!("The update could not be started: {e}");
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a checked download became.
enum Prepared {
    Script(Script),
    Handed,
}

fn run_sh(script: &Path) -> Result<(), String> {
    std::process::Command::new("/bin/sh")
        .arg(script)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

fn run_cmd(script: &Path) -> Result<(), String> {
    let mut command = std::process::Command::new("cmd");
    command.arg("/C").arg(script);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the batch file waits in the background, not in a console window.
        command.creation_flags(0x0800_0000);
    }
    command.spawn().map(drop).map_err(|e| e.to_string())
}

mod net {
    use std::io::{Read, Write};
    use std::time::Duration;

    use super::*;

    fn agent() -> ureq::Agent {
        let config = ureq::Agent::config_builder()
            .user_agent(format!("Pubcraft/{VERSION}"))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            // The system's own certificates, so a network behind a company proxy that the
            // computer trusts works too.
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
                    .build(),
            )
            .build();
        ureq::Agent::new_with_config(config)
    }

    fn text(agent: &ureq::Agent, url: &str, limit: u64) -> Result<String, String> {
        let mut response = agent.get(url).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
        response.body_mut().with_config().limit(limit).read_to_string().map_err(|e| e.to_string())
    }

    /// The newest non-draft, non-prerelease release on GitHub.
    pub fn latest() -> Result<Release, String> {
        let json: serde_json::Value = serde_json::from_str(&text(&agent(), RELEASES_API, 4 << 20)?).map_err(|e| e.to_string())?;
        parse_release(&json).ok_or_else(|| "the release information could not be read".to_owned())
    }

    pub fn fetch(release: &Release, set: &dyn Fn(Status)) -> Result<Prepared, String> {
        let agent = agent();
        let install = Install::detect();
        let asset = asset_for(install, std::env::consts::ARCH, release).ok_or("the release has no file for this computer")?;
        let expected = match &asset.sha256 {
            Some(h) => h.clone(),
            None => {
                let sums = release.assets.iter().find(|a| a.name == "SHA256SUMS.txt").ok_or("the release has no checksums")?;
                sha256_from_sums(&text(&agent, &sums.url, 1 << 20)?, &asset.name).ok_or("the release has no checksum for this file")?
            }
        };
        let root = download_root(
            std::env::consts::OS,
            &std::env::temp_dir(),
            std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
            std::env::var_os("HOME").map(PathBuf::from),
        );
        let dir = root.join(release.version.to_string());
        // A fresh folder each time, so nothing left there earlier (or put there by someone else)
        // is used.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for d in [&root, &dir] {
                std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
            }
        }
        let file = dir.join(&asset.name);
        download(&agent, release, asset, &file, set)?;
        set(Status::Verifying(Box::new(release.clone())));
        if !matches_digest(&file, &expected) {
            let _ = std::fs::remove_file(&file);
            return Err(format!("the download of {} does not match its published checksum", asset.name));
        }
        prepare(install, &file, &dir, &expected)
    }

    fn download(agent: &ureq::Agent, release: &Release, asset: &Asset, file: &Path, set: &dyn Fn(Status)) -> Result<(), String> {
        if !is_release_download(&asset.url) {
            return Err(format!("{} is not one of Pubcraft's release files", asset.url));
        }
        let mut response = agent.get(&asset.url).call().map_err(|e| e.to_string())?;
        let total = asset.size.or_else(|| response.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()));
        let part = file.with_extension("part");
        // `create_new`: never write through a file or link that is already there.
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|e| e.to_string())?;
        let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
        let mut buf = vec![0u8; 256 * 1024];
        let (mut done, mut shown) = (0u64, 0u64);
        let show = |done| set(Status::Downloading { release: Box::new(release.clone()), done, total });
        show(0);
        loop {
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            if done - shown >= 1 << 20 {
                shown = done;
                show(done);
            }
        }
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        if let Some(size) = asset.size
            && size != done
        {
            let _ = std::fs::remove_file(&part);
            return Err(format!("the download of {} stopped after {done} of {size} bytes", asset.name));
        }
        std::fs::rename(&part, file).map_err(|e| e.to_string())
    }

    /// Writes the script that puts the checked file in place once the window has closed, or hands
    /// a package to the system.
    fn prepare(install: Install, file: &Path, dir: &Path, expected: &str) -> Result<Prepared, String> {
        let pid = std::process::id();
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let write = |name: &str, text: String| -> Result<Prepared, String> {
            let path = dir.join(name);
            std::fs::write(&path, text).map_err(|e| e.to_string())?;
            Ok(Prepared::Script(Script { path, windows: name.ends_with(".cmd") }))
        };
        match install {
            Install::WindowsMsi => write("install.cmd", msi_script(pid, file, &exe)),
            Install::WindowsPortable => {
                let unpacked = dir.join("unpacked");
                let _ = std::fs::remove_dir_all(&unpacked);
                unzip(file, &unpacked)?;
                let folder = exe.parent().ok_or("Pubcraft's folder is unknown")?;
                write("install.cmd", portable_script(pid, &unpacked_root(&unpacked), folder, &exe))
            }
            Install::LinuxAppImage => {
                let target = std::env::var_os("APPIMAGE").map(PathBuf::from).ok_or("this AppImage's path is unknown")?;
                // Next to the old one, so putting it in place is a rename on the same disk.
                let new = target.with_extension("AppImage.new");
                let _ = std::fs::remove_file(&new);
                std::fs::copy(file, &new).map_err(|e| format!("cannot write next to {}: {e}", target.display()))?;
                // The copy is what runs, so the copy is what is checked.
                if !matches_digest(&new, expected) {
                    let _ = std::fs::remove_file(&new);
                    return Err("the copied AppImage does not match its published checksum".into());
                }
                write("install.sh", appimage_script(pid, &new, &target))
            }
            Install::MacApp => {
                let bundle = bundle_of(&exe).ok_or("Pubcraft's app bundle is unknown")?;
                write("install.sh", mac_script(pid, file, &bundle))
            }
            Install::LinuxDeb | Install::LinuxRpm => {
                std::process::Command::new("xdg-open").arg(file).spawn().map_err(|e| e.to_string())?;
                Ok(Prepared::Handed)
            }
            Install::Other => Err("this copy of Pubcraft cannot replace itself".into()),
        }
    }
}

/// A release made up for pictures of the dialog.
pub fn posed(version: &str) -> Release {
    let version = parse_version(version).unwrap_or_else(|| semver::Version::new(0, 0, 0));
    let tag = format!("v{version}");
    let name = |end: &str| format!("pubcraft-{version}-{end}");
    let assets =
        ["windows-x64.msi", "windows-x64-portable.zip", "linux-x86_64.AppImage", "linux-aarch64.AppImage", "macos-aarch64.dmg", "macos-x86_64.dmg"]
            .iter()
            .map(|end| Asset { name: name(end), url: format!("{RELEASES_PAGE}/download/{tag}/{}", name(end)), size: None, sha256: None })
            .collect();
    Release { page: format!("{RELEASES_PAGE}/tag/{tag}"), tag, version, assets }
}

impl App {
    /// File > Check for Updates.
    pub fn check_for_updates(&mut self) {
        self.updater.check(&self.ctx, true);
        if !self.dialogs.iter().any(|d| matches!(d, Dialog::Update)) {
            self.dialogs.push(Dialog::Update);
        }
    }

    /// Offer what a check made when the window opened found, unless the user skipped it.
    pub fn poll_updates(&mut self) {
        if let Some(release) = self.updater.take_found()
            && release.tag != self.prefs.skipped_update
            && !self.dialogs.iter().any(|d| matches!(d, Dialog::Update))
        {
            self.dialogs.push(Dialog::Update);
        }
    }

    pub fn update_dialog(&mut self, ui: &mut Ui) -> Act {
        ui.set_max_width(420.0);
        let size = vec2(110.0, 24.0);
        let button = |ui: &mut Ui, text: &str| ui.add(Button::new(tr(text)).min_size(size)).clicked();
        let open = |ui: &mut Ui, url: &str| ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        let mut act = Act::Keep;
        match self.updater.status() {
            Status::Idle | Status::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Looking for a newer version\u{2026}"));
                });
                ui.add_space(10.0);
                if button(ui, "Close") {
                    act = Act::Close;
                }
            }
            Status::UpToDate => {
                ui.label(trf("Pubcraft {version} is the newest version.", &[("version", &VERSION)]));
                ui.add_space(10.0);
                if button(ui, "OK") {
                    act = Act::Close;
                }
            }
            Status::Available(release) => {
                let new = release.version.to_string();
                ui.label(trf("Pubcraft {new} is out. You have {old}.", &[("new", &new), ("old", &VERSION)]));
                ui.hyperlink_to(tr("What is new"), &release.page);
                let here = asset_here(&release).is_some();
                if !here {
                    ui.add_space(4.0);
                    ui.label(tr("This release has no file for this computer. Download it from its page."));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if here {
                        if button(ui, "Update Now") {
                            self.updater.install(&self.ctx);
                        }
                    } else if button(ui, "Open Its Page") {
                        open(ui, &release.page);
                        act = Act::Close;
                    }
                    if button(ui, "Later") {
                        act = Act::Close;
                    }
                    if button(ui, "Skip This Version") {
                        self.prefs.skipped_update = release.tag.clone();
                        self.save_prefs();
                        act = Act::Close;
                    }
                });
            }
            Status::Downloading { release, done, total } => {
                ui.label(trf("Downloading Pubcraft {new}\u{2026}", &[("new", &release.version.to_string())]));
                ui.add_space(6.0);
                let bar = match total.filter(|t| *t > 0) {
                    Some(t) => ProgressBar::new(done as f32 / t as f32).show_percentage(),
                    None => ProgressBar::new(0.0).animate(true),
                };
                ui.add(bar.desired_width(380.0));
            }
            Status::Verifying(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Checking the download\u{2026}"));
                });
            }
            Status::Ready(release) => {
                let new = release.version.to_string();
                ui.label(trf("Pubcraft {new} is ready. It is put in place when Pubcraft closes, and then Pubcraft opens again.", &[("new", &new)]));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if button(ui, "Restart Now") {
                        act = Act::Close;
                        self.leave(After::Close);
                    }
                    if button(ui, "Later") {
                        act = Act::Close;
                    }
                });
            }
            Status::Handed(release) => {
                ui.label(trf(
                    "Pubcraft {new} was handed to the system\u{2019}s installer. Finish there, then open Pubcraft again.",
                    &[("new", &release.version.to_string())],
                ));
                ui.add_space(10.0);
                if button(ui, "OK") {
                    act = Act::Close;
                }
            }
            Status::Failed(why) => {
                ui.label(trf("Pubcraft could not update: {why}", &[("why", &crate::lang::said(&why))]));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if button(ui, "Open Its Page") {
                        open(ui, RELEASES_PAGE);
                        act = Act::Close;
                    }
                    if button(ui, "Close") {
                        act = Act::Close;
                    }
                });
            }
        }
        if act == Act::Close && matches!(self.updater.status(), Status::UpToDate | Status::Failed(_) | Status::Handed(_)) {
            self.updater.set(Status::Idle);
        }
        act
    }

    /// File > Options > Updates.
    pub fn update_options(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.prefs.check_updates, tr("Check when Pubcraft opens"));
        if ui.add_enabled(!self.updater.status().busy(), Button::new(tr("Check Now"))).clicked() {
            self.check_for_updates();
        }
        ui.label(trf("Version {version}", &[("version", &VERSION)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub's answer for v0.1.1, cut down to the fields and files used. Real data, not made up.
    const RELEASE: &str = include_str!("../tests/fixtures/release-v0.1.1.json");
    /// Lines of that release's `SHA256SUMS.txt`.
    const SUMS: &str = "f6cdba3f20677f77f290f605813e12fabecc3a1dbf904eec1ba084997871b2b4  pubcraft-0.1.1-linux-x86_64.AppImage\n\
        b52cf1e7fa66d832544ca38cf0b3e828709044f17bfa25b150658b6a0b423ef0  pubcraft-0.1.1-windows-x64-portable.zip\n\
        f1b4dd8b954214b693086e4dc382eb8f30da8a25bc004b1b628ec11c137706d1 *pubcraft-0.1.1-windows-x64.msi\n";

    fn release() -> Release {
        parse_release(&serde_json::from_str(RELEASE).unwrap()).unwrap()
    }

    #[test]
    fn a_release_answer_gives_its_version_and_files() {
        let r = release();
        assert_eq!(r.version, semver::Version::new(0, 1, 1));
        assert_eq!(r.tag, "v0.1.1");
        assert_eq!(r.page, "https://github.com/AlienTechSoftware/Pubcraft/releases/tag/v0.1.1");
        let msi = r.assets.iter().find(|a| a.name == "pubcraft-0.1.1-windows-x64.msi").unwrap();
        assert_eq!(msi.size, Some(46_997_504));
        assert_eq!(msi.sha256.as_deref(), Some("f1b4dd8b954214b693086e4dc382eb8f30da8a25bc004b1b628ec11c137706d1"));
    }

    #[test]
    fn only_pubcraft_release_files_are_downloaded() {
        assert!(is_release_download("https://github.com/AlienTechSoftware/Pubcraft/releases/download/v0.1.1/pubcraft-0.1.1-windows-x64.msi"));
        assert!(is_release_download("https://github.com/AlienTechSoftware/pubcraft/releases/download/v0.1.1/SHA256SUMS.txt"));
        for bad in [
            "https://github.com/AlienTechSoftware/notecraft/releases/download/v0.1.1/x.msi",
            "https://github.com/AlienTechSoftware/Pubcraft/releases/download/",
            "https://github.com/AlienTechSoftware/Pubcraft/releases/download/../../evil/x.msi",
            "https://github.com/AlienTechSoftware/Pubcraft/releases/download/v1/x.msi?y",
            "http://github.com/AlienTechSoftware/Pubcraft/releases/download/v1/x.msi",
            "https://example.com/AlienTechSoftware/Pubcraft/releases/download/v1/x.msi",
        ] {
            assert!(!is_release_download(bad), "{bad}");
        }
        let json = RELEASE.replace(
            "https://github.com/AlienTechSoftware/Pubcraft/releases/download/v0.1.1/pubcraft-0.1.1-windows-x64.msi",
            "https://example.com/x.msi",
        );
        let r = parse_release(&serde_json::from_str(&json).unwrap()).unwrap();
        assert!(r.assets.iter().all(|a| a.name != "pubcraft-0.1.1-windows-x64.msi"));
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        let v = semver::Version::new(0, 1, 1);
        assert!(is_newer(&v, "0.1.0"));
        assert!(!is_newer(&v, "0.1.1"));
        assert!(!is_newer(&v, "0.2.0"));
        assert!(is_newer(&v, "not a version"));
        assert_eq!(parse_version("v0.1.1"), Some(v));
    }

    #[test]
    fn each_install_gets_its_own_file() {
        let r = release();
        let name = |install, arch| asset_for(install, arch, &r).map(|a| a.name.clone());
        assert_eq!(name(Install::WindowsMsi, "x86_64").as_deref(), Some("pubcraft-0.1.1-windows-x64.msi"));
        assert_eq!(name(Install::WindowsPortable, "x86_64").as_deref(), Some("pubcraft-0.1.1-windows-x64-portable.zip"));
        assert_eq!(name(Install::LinuxAppImage, "x86_64").as_deref(), Some("pubcraft-0.1.1-linux-x86_64.AppImage"));
        assert_eq!(name(Install::LinuxDeb, "x86_64").as_deref(), Some("pubcraft-0.1.1-linux-x86_64.deb"));
        assert_eq!(name(Install::MacApp, "aarch64").as_deref(), Some("pubcraft-0.1.1-macos-aarch64.dmg"));
        // Not in the cut-down answer, or no such file.
        assert_eq!(name(Install::MacApp, "x86_64"), None);
        assert_eq!(name(Install::WindowsMsi, "aarch64"), None);
        assert_eq!(name(Install::Other, "x86_64"), None);
    }

    #[test]
    fn the_install_kind_follows_where_pubcraft_runs_from() {
        let windows = |exe: &str| {
            Install::of(&Machine { os: "windows", exe: exe.into(), program_files: vec![r"C:\Program Files".into()], ..Default::default() })
        };
        assert_eq!(windows(r"C:\Program Files\Pubcraft\pubcraft.exe"), Install::WindowsMsi);
        assert_eq!(windows(r"c:\program files\Pubcraft\pubcraft.exe"), Install::WindowsMsi);
        // Unpacked anywhere else, a build from source included: the portable folder.
        assert_eq!(windows(r"C:\Users\a\Pubcraft\pubcraft.exe"), Install::WindowsPortable);
        assert_eq!(windows(r"C:\Program Files Extra\pubcraft.exe"), Install::WindowsPortable);
        let linux = |exe: &str, appimage: Option<&str>, debian| {
            Install::of(&Machine { os: "linux", exe: exe.into(), appimage: appimage.map(PathBuf::from), debian, ..Default::default() })
        };
        assert_eq!(linux("/tmp/.mount_x/usr/bin/pubcraft", Some("/home/a/Pubcraft.AppImage"), true), Install::LinuxAppImage);
        assert_eq!(linux("/usr/bin/pubcraft", None, true), Install::LinuxDeb);
        assert_eq!(linux("/home/a/pubcraft/pubcraft", None, true), Install::Other);
        let mac = Machine { os: "macos", exe: "/Applications/Pubcraft.app/Contents/MacOS/pubcraft".into(), ..Default::default() };
        assert_eq!(Install::of(&mac), Install::MacApp);
        assert_eq!(bundle_of(&mac.exe), Some(PathBuf::from("/Applications/Pubcraft.app")));
    }

    #[test]
    fn the_checksum_list_gives_each_files_digest() {
        assert_eq!(
            sha256_from_sums(SUMS, "pubcraft-0.1.1-windows-x64.msi").as_deref(),
            Some("f1b4dd8b954214b693086e4dc382eb8f30da8a25bc004b1b628ec11c137706d1")
        );
        assert_eq!(
            sha256_from_sums(SUMS, "pubcraft-0.1.1-windows-x64-portable.zip").as_deref(),
            Some("b52cf1e7fa66d832544ca38cf0b3e828709044f17bfa25b150658b6a0b423ef0")
        );
        assert_eq!(sha256_from_sums(SUMS, "pubcraft-0.1.1-windows-x64"), None);
    }

    #[test]
    fn a_files_digest_is_its_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a");
        std::fs::write(&f, b"abc").unwrap();
        assert!(matches_digest(&f, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert!(!matches_digest(&f, &"0".repeat(64)));
    }

    #[test]
    fn a_zip_unpacks_inside_its_folder_only() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("pubcraft-0.1.1-windows-x64-portable/pubcraft.exe", options).unwrap();
        zip.write_all(b"new").unwrap();
        zip.start_file("../outside.txt", options).unwrap();
        zip.write_all(b"no").unwrap();
        zip.finish().unwrap();
        let out = dir.path().join("out");
        unzip(&path, &out).unwrap();
        let root = unpacked_root(&out);
        assert_eq!(root, out.join("pubcraft-0.1.1-windows-x64-portable"));
        assert_eq!(std::fs::read(root.join("pubcraft.exe")).unwrap(), b"new");
        assert!(!dir.path().join("outside.txt").exists());
    }

    #[test]
    fn downloads_go_to_a_folder_of_this_users_own() {
        // `Path::is_absolute` follows this computer's rules, even for the Linux policy.
        let dir = tempfile::tempdir().unwrap();
        let (temp, home) = (dir.path().join("temp"), dir.path().join("home"));
        let cache = home.join(".c");
        assert_eq!(download_root("linux", &temp, Some(cache.clone()), Some(home.clone())), cache.join("pubcraft-update"));
        assert_eq!(download_root("linux", &temp, Some("relative".into()), Some(home.clone())), home.join(".cache").join("pubcraft-update"));
        assert_eq!(download_root("linux", &temp, None, None), temp.join("pubcraft-update"));
        for os in ["windows", "macos"] {
            assert_eq!(download_root(os, &temp, Some(cache.clone()), Some(home.clone())), temp.join("pubcraft-update"));
        }
    }

    #[test]
    fn paths_in_scripts_keep_spaces_quotes_and_percent_signs() {
        assert_eq!(sh_quote(Path::new("/a b/it's")), r"'/a b/it'\''s'");
        assert_eq!(cmd_quote(Path::new(r"C:\100% sure\a b")), r#""C:\100%% sure\a b""#);
        let msi = msi_script(42, Path::new(r"C:\t\p.msi"), Path::new(r"C:\Program Files\Pubcraft\pubcraft.exe"));
        assert!(
            msi.contains("PID eq 42")
                && msi.contains(r#"msiexec /i "C:\t\p.msi" /passive"#)
                && msi.ends_with("start \"\" \"C:\\Program Files\\Pubcraft\\pubcraft.exe\"\r\n")
        );
        let portable = portable_script(7, Path::new(r"C:\t\u"), Path::new(r"D:\Pubcraft"), Path::new(r"D:\Pubcraft\pubcraft.exe"));
        assert!(portable.contains(r#"robocopy "C:\t\u" "D:\Pubcraft" /E"#));
    }

    #[test]
    fn the_appimage_script_waits_then_swaps_and_starts_the_new_file() {
        let s = appimage_script(9, Path::new("/a/P.AppImage.new"), Path::new("/a/P.AppImage"));
        let (wait, swap) = (s.find("kill -0 9").unwrap(), s.find("mv -f '/a/P.AppImage.new' '/a/P.AppImage'").unwrap());
        assert!(wait < swap && s.ends_with("exec '/a/P.AppImage'\n"));
        let mac = mac_script(9, Path::new("/t/p.dmg"), Path::new("/Applications/Pubcraft.app"));
        assert!(mac.contains("hdiutil attach") && mac.contains("open '/Applications/Pubcraft.app'"));
    }

    #[test]
    fn a_check_without_the_network_answers_at_once() {
        let u = Updater::new(true);
        u.check(&egui::Context::default(), false);
        assert_eq!(u.status(), Status::UpToDate);
        assert!(u.take_found().is_none());
    }

    /// Asks GitHub itself: `cargo test -p pubcraft -- --ignored newest_release`.
    #[test]
    #[ignore = "needs the network"]
    fn the_newest_release_is_read_from_github() {
        let r = net::latest().unwrap();
        assert!(r.tag.starts_with('v'), "{}", r.tag);
        assert!(asset_for(Install::WindowsMsi, "x86_64", &r).is_some_and(|a| a.sha256.is_some()), "{:?}", r.assets);
    }
}
