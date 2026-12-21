//! The download against local files and a local server, with the real curl and no network.

use std::fs;
use std::path::Path;

use super::*;

/// Bytes that differ along the file, so a part in the wrong place shows.
fn content() -> Vec<u8> {
    (0..300_000u32).map(|index| (index % 251) as u8).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `path` as a `file://` URL. A Windows path starts with its drive, such as `C:\`, and needs
/// a slash before it.
fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let slash = if path.starts_with('/') { "" } else { "/" };
    format!("file://{slash}{path}")
}

/// The download of `content`, served from `source` as a `file://` URL.
fn download(source: &Path, content: &[u8]) -> Download {
    Download {
        name: "tool",
        version: "2.0.0".to_string(),
        url: file_url(source),
        sha256: sha256_hex(content),
        size: content.len() as u64,
    }
}

fn run(download: &Download, agents: &Path) -> (Result<PathBuf, InstallError>, Vec<u64>) {
    let mut heard = Vec::new();
    let result = smol::block_on(install(download, agents, |bytes| heard.push(bytes)));
    (result, heard)
}

#[test]
fn installs_the_program_executable_where_the_version_says() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("source");
    fs::write(&source, content()).unwrap();
    let agents = folder.path().join("agents");
    let download = download(&source, &content());

    let (result, heard) = run(&download, &agents);
    let program = result.unwrap();
    assert_eq!(program, agents.join("tool/2.0.0/tool"));
    assert_eq!(fs::read(&program).unwrap(), content());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&program).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
    }
    assert!(!download.partial(&agents).exists());
    assert_eq!(heard.last(), Some(&download.size));
}

#[test]
fn a_damaged_download_is_deleted() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("source");
    let mut damaged = content();
    damaged[1000] ^= 1;
    fs::write(&source, &damaged).unwrap();
    let agents = folder.path().join("agents");
    let download = download(&source, &content());

    let (result, _) = run(&download, &agents);
    assert!(matches!(result, Err(InstallError::Damaged)), "{result:?}");
    assert!(!download.partial(&agents).exists());
    assert!(!download.program(&agents).exists());
}

#[test]
fn a_broken_download_resumes_where_it_stopped() {
    let folder = tempfile::tempdir().unwrap();
    let content = content();
    let (start, _) = content.split_at(100_000);
    // The source starts with other bytes: only a download that resumes and keeps the start
    // on disk matches the checksum.
    let mut source_bytes = vec![0; start.len()];
    source_bytes.extend_from_slice(&content[start.len()..]);
    let source = folder.path().join("source");
    fs::write(&source, &source_bytes).unwrap();
    let agents = folder.path().join("agents");
    let download = download(&source, &content);
    fs::create_dir_all(download.folder(&agents)).unwrap();
    fs::write(download.partial(&agents), start).unwrap();

    let (result, _) = run(&download, &agents);
    assert_eq!(fs::read(result.unwrap()).unwrap(), content);
}

#[test]
fn two_installs_at_once_download_once_and_both_get_the_program() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("source");
    fs::write(&source, content()).unwrap();
    let agents = folder.path().join("agents");
    let download = download(&source, &content());

    let installs: Vec<_> = (0..2)
        .map(|_| {
            let (download, agents) = (download.clone(), agents.clone());
            std::thread::spawn(move || run(&download, &agents))
        })
        .collect();
    let mut heard = Vec::new();
    for install in installs {
        let (result, progress) = install.join().unwrap();
        assert_eq!(fs::read(result.unwrap()).unwrap(), content());
        heard.push(progress);
    }
    // The one that waited found the program there and downloaded nothing.
    assert!(heard.iter().any(Vec::is_empty), "{heard:?}");
}
