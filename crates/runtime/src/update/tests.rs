//! The check, download and install against a release served from local files, with the real
//! curl and no network. Only a Unix runs an installer here, the `install.sh` of the Linux
//! tarball: the release workflow tries the setup program of Windows on a real install.

use serde_json::json;
use sha2::{Digest, Sha256};

use super::*;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `file:///C:/...` on Windows, whose curl reads `file://C:\...` as a computer named `C`.
fn file_url(path: &Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    format!("file:///{}", path.trim_start_matches('/'))
}

/// The JSON GitHub sends for the latest release, in `served/latest.json`, with assets of
/// these names and sizes in `served`.
fn write_release(served: &Path, tag: &str, assets: &[(&str, usize)]) {
    let assets: Vec<_> = assets
        .iter()
        .map(|(name, size)| {
            json!({
                "name": name,
                "browser_download_url": file_url(&served.join(name)),
                "size": size,
            })
        })
        .collect();
    let release = json!({
        "tag_name": tag,
        "html_url": format!("https://github.com/casperleerink/sound-tools/releases/tag/{tag}"),
        "draft": false,
        "prerelease": false,
        "assets": assets,
    });
    fs::write(served.join("latest.json"), release.to_string()).unwrap();
}

/// Publishes `file`, which is in `served`, as release `tag` with its `SHA256SUMS`.
fn publish(served: &Path, tag: &str, file: &Path) {
    let name = file.file_name().unwrap().to_str().unwrap();
    let bytes = fs::read(file).unwrap();
    let sums = format!("{}  {name}\n", sha256_hex(&bytes));
    fs::write(served.join(SUMS), &sums).unwrap();
    write_release(served, tag, &[(name, bytes.len()), (SUMS, sums.len())]);
}

fn updater(root: &Path, os: &'static str, arch: &'static str, place: Place) -> Updater {
    Updater {
        folder: root.join("support/updates"),
        latest: file_url(&root.join("served/latest.json")),
        current: version("0.1.1"),
        os,
        arch,
        place,
    }
}

fn check(updater: &Updater) -> Result<Option<Ready>> {
    smol::block_on(updater.check())
}

/// The system whose release the tests download.
#[cfg(unix)]
const INSTALLER_OS: &str = "linux";
#[cfg(windows)]
const INSTALLER_OS: &str = "windows";

/// The file of 0.2.0 for [`INSTALLER_OS`] in `root/served`, with these bytes.
fn serve(root: &Path, bytes: &[u8]) -> PathBuf {
    let served = root.join("served");
    fs::create_dir_all(&served).unwrap();
    let file = served.join(asset_name(version("0.2.0"), INSTALLER_OS, "x86_64").unwrap());
    fs::write(&file, bytes).unwrap();
    file
}

/// The Linux tarball of 0.2.0 with the install `script`, in `root/served`.
#[cfg(unix)]
fn tarball(root: &Path, script: &str) -> PathBuf {
    let source = root.join("source");
    let name = "sound-tools-0.2.0-linux-x86_64";
    let folder = source.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("sound-tools"), "0.2.0").unwrap();
    fs::write(folder.join("install.sh"), script).unwrap();
    let archive = serve(root, &[]);
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&source)
        .arg(name)
        .status()
        .unwrap();
    assert!(status.success());
    archive
}

/// An install script that writes `installed`.
#[cfg(unix)]
fn copying_script(installed: &Path) -> String {
    format!("#!/bin/sh\ncp sound-tools '{}'\n", installed.display())
}

#[cfg(unix)]
#[test]
fn a_newer_release_is_downloaded_checked_and_installed_by_its_script() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let installed = root.join("installed");
    let archive = tarball(root, &copying_script(&installed));
    publish(&root.join("served"), "v0.2.0", &archive);
    let program = root.join("home/.local/lib/sound-tools/sound-tools");
    let updater = updater(
        root,
        "linux",
        "x86_64",
        Place::Installer {
            program: program.clone(),
        },
    );
    let ready = check(&updater).unwrap();
    assert_eq!(
        ready,
        Some(Ready {
            version: version("0.2.0"),
            action: Action::Restart
        })
    );
    let (pending, unpacked) = updater.pending().unwrap();
    assert_eq!(pending, version("0.2.0"));
    let folder = unpacked.join("sound-tools-0.2.0-linux-x86_64");
    assert!(folder.join("sound-tools").is_file());

    // The next start installs it, and is told what to start.
    assert_eq!(updater.install_pending().unwrap(), Some(program));
    assert_eq!(fs::read_to_string(&installed).unwrap(), "0.2.0");
    assert!(updater.pending().is_none());
    assert!(!updater.version_folder(version("0.2.0")).exists());
    assert_eq!(updater.install_pending().unwrap(), None);
}

/// The download has no name Windows runs, so the setup program waits under one.
#[cfg(windows)]
#[test]
fn the_setup_program_is_kept_to_run_at_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let setup = serve(root, b"the setup program");
    publish(&root.join("served"), "v0.2.0", &setup);
    let updater = updater(
        root,
        "windows",
        "x86_64",
        Place::Installer {
            program: root.join("program"),
        },
    );
    assert_eq!(check(&updater).unwrap().unwrap().action, Action::Restart);

    let (pending, unpacked) = updater.pending().unwrap();
    assert_eq!(pending, version("0.2.0"));
    let kept = only_entry(&unpacked).unwrap();
    assert_eq!(kept.extension().unwrap(), "exe");
    assert_eq!(fs::read(kept).unwrap(), b"the setup program");
}

#[test]
fn a_damaged_download_is_never_ready() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let file = serve(root, &[7; 200]);
    publish(&root.join("served"), "v0.2.0", &file);
    // One byte changes after the checksums were written.
    let mut bytes = fs::read(&file).unwrap();
    bytes[100] ^= 1;
    fs::write(&file, bytes).unwrap();
    let updater = updater(
        root,
        INSTALLER_OS,
        "x86_64",
        Place::Installer {
            program: root.join("program"),
        },
    );

    let failed = check(&updater).unwrap_err();
    assert!(failed.to_string().contains("damaged"), "{failed:#}");
    assert!(updater.pending().is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn the_app_is_replaced_where_it_runs_from() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let app = |folder: &Path, content: &str| {
        let bundle = folder.join("Sound Tools.app");
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(bundle.join("Contents/MacOS/sound-tools"), content).unwrap();
        bundle
    };
    let new = app(&root.join("source"), "0.2.0");
    let served = root.join("served");
    fs::create_dir_all(&served).unwrap();
    let archive = served.join("Sound-Tools-0.2.0-macos-arm64.zip");
    run(Command::new("/usr/bin/ditto")
        .args(["-c", "-k", "--keepParent"])
        .arg(&new)
        .arg(&archive))
    .unwrap();
    publish(&served, "v0.2.0", &archive);
    let applications = root.join("Applications");
    let installed = app(&applications, "0.1.1");
    let updater = updater(root, "macos", "aarch64", Place::Bundle(installed.clone()));

    let ready = check(&updater).unwrap().unwrap();
    assert_eq!(ready.action, Action::Restart);
    // Downloading changes nothing of the app.
    let program = installed.join("Contents/MacOS/sound-tools");
    assert_eq!(fs::read_to_string(&program).unwrap(), "0.1.1");

    assert_eq!(updater.install_pending().unwrap(), Some(program.clone()));
    assert_eq!(fs::read_to_string(&program).unwrap(), "0.2.0");
    let left: Vec<_> = fs::read_dir(&applications)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["Sound Tools.app"]);
}
