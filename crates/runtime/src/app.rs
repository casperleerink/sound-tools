//! The app on this machine, apart from its window: what it remembers in the support folder,
//! starting it again, and the command line tool for agents.
//!
//! Only the window uses these. `--inspect`, `--render`, `--headless` and the tests never
//! write the last project, so a test cannot change what the app opens next.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};

/// The name of the command line tool, and of the program inside `Sound Tools.app`.
pub const TOOL_NAME: &str = "sound-tools";

/// The file of the program: `sound-tools`, and `sound-tools.exe` on Windows.
pub fn program_file_name() -> String {
    format!("{TOOL_NAME}{}", std::env::consts::EXE_SUFFIX)
}

/// One line per folder of a project the window had open, the last one first. Named from when
/// it held only the last one, which an older file still is.
const RECENT_PROJECTS_FILE: &str = "last-project";

/// How many projects the file keeps.
const MAX_RECENT_PROJECTS: usize = 8;

/// One word, `open` or `closed`: the left panel of the window, for every project.
const LEFT_PANEL_FILE: &str = "left-panel";

/// The audio devices the composer chose, for every project. Never in a project, which must not
/// change because it was opened on another computer.
const AUDIO_DEVICES_FILE: &str = "audio-devices.json";

/// How the composer last exported, for every project.
const EXPORT_SETTINGS_FILE: &str = "export-settings.json";

/// The agent programs the sidebar downloads, such as `claude/2.1.286/claude`.
const AGENTS_FOLDER: &str = "agents";

/// The threads of the agent sidebar, out of every project: the agent reads and writes the
/// project folder, and must not read its own chat there.
const THREADS_FOLDER: &str = "agent/threads";

/// How much the agent may do without asking, and its model. Out of every project, so the
/// agent cannot give itself more access by editing a file there.
const AGENT_SETTINGS_FILE: &str = "agent/settings.json";

/// The composer's own keys for the actions of the app and of the tools, for every project. Never
/// in a project, where an agent could change them under the composer.
const SHORTCUTS_FILE: &str = "shortcuts.json";

/// What the composer prefers of each tool, for every project. Never in a project: a piece must
/// not change because it was opened on another computer, and an agent must not change them.
const PREFERENCES_FILE: &str = "preferences.json";

#[cfg(unix)]
fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME is not set, so the app has nowhere to keep the last project")
}

/// `%LOCALAPPDATA%`, the folder of this user on this machine. Not the roaming `%APPDATA%`:
/// the support folder holds big downloads (agents, updates, sample libraries) that must not
/// travel with the account.
#[cfg(windows)]
pub fn local_app_data() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .context("LOCALAPPDATA is not set, so the app has nowhere to keep the last project")
}

/// Where the app keeps what it remembers between two launches:
/// `~/Library/Application Support/Sound Tools` on macOS, `%LOCALAPPDATA%\Sound Tools` on
/// Windows, and on Linux `sound-tools` in `XDG_CONFIG_HOME`, which is `~/.config` when it is
/// not set.
#[cfg(unix)]
pub fn support_folder() -> Result<PathBuf> {
    let home = home()?;
    if cfg!(target_os = "macos") {
        return Ok(home.join("Library/Application Support/Sound Tools"));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|config| config.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    Ok(config.join("sound-tools"))
}

#[cfg(windows)]
pub fn support_folder() -> Result<PathBuf> {
    Ok(local_app_data()?.join("Sound Tools"))
}

/// The project the window had open last, when its folder is still there.
pub fn last_project() -> Option<PathBuf> {
    recent_folders(&support_folder().ok()?).find(|folder| folder.is_dir())
}

/// The projects the window had open, the last one first, whose folders are still there.
pub fn recent_projects() -> Vec<PathBuf> {
    support_folder()
        .map(|support| recent_projects_in(&support))
        .unwrap_or_default()
}

pub fn recent_projects_in(support: &Path) -> Vec<PathBuf> {
    recent_folders(support)
        .filter(|folder| folder.is_dir())
        .collect()
}

fn recent_folders(support: &Path) -> impl Iterator<Item = PathBuf> {
    recent_lines(support)
        .into_iter()
        .filter_map(|line| path_of_bytes(&line))
}

/// The lines of the file as they are, so a folder that is gone for now, such as one on a
/// drive that is not plugged in, stays remembered.
fn recent_lines(support: &Path) -> Vec<Vec<u8>> {
    let bytes = std::fs::read(support.join(RECENT_PROJECTS_FILE)).unwrap_or_default();
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// The bytes of a path, so that any folder name comes back as it was.
#[cfg(unix)]
fn bytes_of_path(path: &Path) -> Result<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt as _;
    Ok(path.as_os_str().as_bytes().to_vec())
}

#[cfg(unix)]
fn path_of_bytes(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

/// UTF-8 on Windows, whose names are UTF-16: every name a person can type fits.
#[cfg(windows)]
fn bytes_of_path(path: &Path) -> Result<Vec<u8>> {
    let text = path
        .to_str()
        .with_context(|| format!("{} is not a name the app can keep", path.display()))?;
    Ok(text.as_bytes().to_vec())
}

#[cfg(windows)]
fn path_of_bytes(bytes: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(bytes).ok().map(PathBuf::from)
}

/// Remembers `folder` as the project to open when the app starts with no folder, and first of
/// the recent projects.
pub fn remember_project(folder: &Path) -> Result<()> {
    remember_project_in(&support_folder()?, folder)
}

pub fn remember_project_in(support: &Path, folder: &Path) -> Result<()> {
    let folder = dunce::canonicalize(folder)
        .with_context(|| format!("{} is not there", folder.display()))?;
    let first = bytes_of_path(&folder)?;
    let mut lines = recent_lines(support);
    lines.retain(|line| *line != first);
    lines.insert(0, first);
    lines.truncate(MAX_RECENT_PROJECTS);
    let file = support.join(RECENT_PROJECTS_FILE);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("could not make {}", parent.display()))?;
    }
    let mut text = lines.join(&b'\n');
    text.push(b'\n');
    std::fs::write(&file, text).with_context(|| format!("could not write {}", file.display()))
}

/// The output and the input device the composer chose on this machine, by their ids, see
/// [`sound_core::DeviceChoice`]. `None` is the default device of the system.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChosenDevices {
    pub output: Option<String>,
    pub input: Option<String>,
    /// Their names, to say which is missing while it is unplugged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_name: Option<String>,
}

impl ChosenDevices {
    /// What was chosen, or the defaults when nothing was or `file` does not read.
    pub fn read(file: &Path) -> Self {
        let bytes = std::fs::read(file).ok();
        bytes
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn remember(&self, file: &Path) -> Result<()> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not make {}", parent.display()))?;
        }
        std::fs::write(file, serde_json::to_vec_pretty(self)?)
            .with_context(|| format!("could not write {}", file.display()))
    }
}

/// Where the chosen audio devices are kept.
pub fn audio_devices_file(support: &Path) -> PathBuf {
    support.join(AUDIO_DEVICES_FILE)
}

/// The file that remembers whether the left panel is open.
pub fn left_panel_file(support: &Path) -> PathBuf {
    support.join(LEFT_PANEL_FILE)
}

pub fn export_settings_file(support: &Path) -> PathBuf {
    support.join(EXPORT_SETTINGS_FILE)
}

/// Where the agent sidebar keeps the agent programs it downloads, one folder per version.
pub fn agents_folder(support: &Path) -> PathBuf {
    support.join(AGENTS_FOLDER)
}

/// Whether the left panel was open. It is open the first time, and when the file cannot be
/// read: the panel is how a composer finds the agent.
pub fn left_panel_was_open(file: &Path) -> bool {
    std::fs::read_to_string(file).map_or(true, |word| word.trim() != "closed")
}

pub fn remember_left_panel(file: &Path, open: bool) -> Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("could not make {}", parent.display()))?;
    }
    let word = if open { "open\n" } else { "closed\n" };
    std::fs::write(file, word).with_context(|| format!("could not write {}", file.display()))
}

/// Where the composer's own keys are kept.
pub fn shortcuts_file(support: &Path) -> PathBuf {
    support.join(SHORTCUTS_FILE)
}

pub fn preferences_file(support: &Path) -> PathBuf {
    support.join(PREFERENCES_FILE)
}

/// Where the agent sidebar keeps the threads of every project, one folder per project.
pub fn threads_folder(support: &Path) -> PathBuf {
    support.join(THREADS_FOLDER)
}

/// Where the agent sidebar keeps the composer's approval mode and model, for every project.
pub fn agent_settings_file(support: &Path) -> PathBuf {
    support.join(AGENT_SETTINGS_FILE)
}

/// Refuses a folder that holds files but no project: opening it would put a new project's
/// files among somebody's other files. An empty folder, a new one and a project are fine.
/// Hidden files such as `.DS_Store` or `.git` do not count.
pub fn check_project_folder(folder: &Path) -> Result<()> {
    if folder.join(crate::PROJECT_FILE).exists() || !folder.exists() {
        return Ok(());
    }
    if !crate::templates::is_empty(folder)? {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        bail!(
            "“{}” has files in it and is not a Sound Tools project. Pick a project folder, or make a new empty folder for a new project.",
            name.to_string_lossy()
        );
    }
    Ok(())
}

/// Starts this program again with no folder, so that it opens the last project. The window
/// calls it at the very end of a quit, once its own project is closed: the project's lock is
/// free by then, and the plugins have saved their state.
pub fn start_again() -> Result<()> {
    let program = std::env::current_exe().context("could not find this program")?;
    start(&program, std::iter::empty::<OsString>())
}

/// Starts `program`, which lives on after this process ends.
pub fn start(program: &Path, arguments: impl IntoIterator<Item = OsString>) -> Result<()> {
    // The new process lives on after this one ends, so there is nothing to wait for.
    #[allow(clippy::disallowed_methods)]
    let child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .spawn()
        .with_context(|| format!("could not start {}", program.display()))?;
    drop(child);
    Ok(())
}

/// Where the command line tool went, for the message the window shows. Not on Windows: a link
/// there needs developer mode or an administrator, and no folder of the `PATH` takes it.
#[cfg(unix)]
pub struct Installed {
    pub link: PathBuf,
    /// Whether a terminal finds the link without a change to its `PATH`.
    pub on_default_path: bool,
}

/// The first of these that works gets the link. On macOS `/usr/local/bin` is on the `PATH` of
/// every Mac but needs an administrator on many; `~/.local/bin` never does. On Linux the link
/// goes to `~/.local/bin` only, which the common distributions put on the `PATH`.
#[cfg(unix)]
fn link_candidates(home: &Path) -> Vec<PathBuf> {
    let local = home.join(".local/bin").join(TOOL_NAME);
    if cfg!(target_os = "macos") {
        vec![PathBuf::from("/usr/local/bin").join(TOOL_NAME), local]
    } else {
        vec![local]
    }
}

/// Links `sound-tools` to this program, so an agent runs `sound-tools . --inspect` in a
/// project folder. A link, not a copy: it follows the app when the app is updated in place.
#[cfg(unix)]
pub fn install_command_line_tool() -> Result<Installed> {
    let program = std::env::current_exe().context("could not find this program")?;
    let program = program.canonicalize().unwrap_or(program);
    let candidates = link_candidates(&home()?);
    let link = install_link(&program, &candidates)?;
    // An app started from the Finder has the short `PATH` of macOS, so the first choice is
    // the one known to be on it. On Linux the `PATH` of the app is the one of the session.
    let on_default_path = if cfg!(target_os = "macos") {
        candidates.first() == Some(&link)
    } else {
        let folder = link.parent();
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|on| Some(on.as_path()) == folder))
    };
    Ok(Installed {
        link,
        on_default_path,
    })
}

/// Makes the first link of `candidates` that can be made, and says which. A link already
/// there is replaced; a file that is not a link is somebody else's and is left alone.
#[cfg(unix)]
fn install_link(program: &Path, candidates: &[PathBuf]) -> Result<PathBuf> {
    let mut failures = Vec::new();
    for link in candidates {
        match make_link(program, link) {
            Ok(()) => return Ok(link.clone()),
            Err(error) => failures.push(format!("{}: {error:#}", link.display())),
        }
    }
    bail!(
        "the command line tool was not installed. {}",
        failures.join("; ")
    )
}

#[cfg(unix)]
fn make_link(program: &Path, link: &Path) -> Result<()> {
    if let Some(folder) = link.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if let Ok(metadata) = link.symlink_metadata() {
        if !metadata.file_type().is_symlink() {
            bail!("a file that is not a link is there already");
        }
        std::fs::remove_file(link)?;
    }
    std::os::unix::fs::symlink(program, link)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_are_remembered_last_first_and_skipped_while_their_folder_is_gone() {
        let support = tempfile::tempdir().unwrap();
        let projects = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let folder = projects.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            dunce::canonicalize(folder).unwrap()
        };
        let (piece, sketch) = (folder("my piece"), folder("sketch"));

        assert_eq!(recent_projects_in(support.path()), Vec::<PathBuf>::new());
        remember_project_in(support.path(), &piece).unwrap();
        remember_project_in(support.path(), &sketch).unwrap();
        remember_project_in(support.path(), &piece).unwrap();
        assert_eq!(
            recent_projects_in(support.path()),
            [piece.as_path(), &sketch]
        );
        assert!(support.path().join("last-project").is_file());

        // Skipped while it is gone, and back when it is: it may be on a drive.
        std::fs::rename(&piece, projects.path().join("away")).unwrap();
        assert_eq!(recent_projects_in(support.path()), [sketch.as_path()]);
        std::fs::rename(projects.path().join("away"), &piece).unwrap();
        assert_eq!(
            recent_projects_in(support.path()),
            [piece.as_path(), &sketch]
        );

        for index in 0..MAX_RECENT_PROJECTS {
            remember_project_in(support.path(), &folder(&index.to_string())).unwrap();
        }
        let recent = recent_projects_in(support.path());
        assert_eq!(recent.len(), MAX_RECENT_PROJECTS);
        assert!(!recent.contains(&sketch));
    }

    #[test]
    fn the_left_panel_is_open_until_it_is_closed() {
        let support = tempfile::tempdir().unwrap();
        let file = left_panel_file(&support.path().join("Sound Tools"));
        assert!(left_panel_was_open(&file));
        remember_left_panel(&file, false).unwrap();
        assert!(!left_panel_was_open(&file));
        remember_left_panel(&file, true).unwrap();
        assert!(left_panel_was_open(&file));
    }

    #[test]
    fn a_folder_with_other_files_is_not_taken_for_a_new_project() {
        let folder = tempfile::tempdir().unwrap();
        // Empty, or with hidden files only: a new project.
        check_project_folder(folder.path()).unwrap();
        std::fs::write(folder.path().join(".DS_Store"), "").unwrap();
        check_project_folder(folder.path()).unwrap();
        // Missing: the app makes it.
        check_project_folder(&folder.path().join("new")).unwrap();

        std::fs::write(folder.path().join("letter.txt"), "").unwrap();
        let refused = check_project_folder(folder.path()).unwrap_err();
        assert!(refused.to_string().contains("is not a Sound Tools project"));

        // A project may have any other files next to its own.
        std::fs::write(folder.path().join("project.json"), "{}").unwrap();
        check_project_folder(folder.path()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_tool_goes_to_the_first_folder_that_takes_it() {
        let program = Path::new("/Applications/Sound Tools.app/Contents/MacOS/sound-tools");
        let scratch = tempfile::tempdir().unwrap();
        // A folder nobody may write to, as `/usr/local/bin` is on many Macs.
        let locked = scratch.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o555);
        std::fs::set_permissions(&locked, permissions).unwrap();
        let fallback = scratch.path().join("home/.local/bin/sound-tools");
        let candidates = [locked.join(TOOL_NAME), fallback.clone()];

        assert_eq!(install_link(program, &candidates).unwrap(), fallback);
        assert_eq!(std::fs::read_link(&fallback).unwrap(), program);

        // Installing again replaces the link, so it follows a moved app.
        let moved = Path::new("/Users/someone/Applications/Sound Tools.app/Contents/MacOS/x");
        install_link(moved, &candidates).unwrap();
        assert_eq!(std::fs::read_link(&fallback).unwrap(), moved);

        // A file that is not a link is never overwritten.
        std::fs::remove_file(&fallback).unwrap();
        std::fs::write(&fallback, "someone's script").unwrap();
        let refused = install_link(program, &candidates).unwrap_err();
        assert!(refused.to_string().contains("not a link"), "{refused}");
        assert_eq!(
            std::fs::read_to_string(&fallback).unwrap(),
            "someone's script"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_first_choice_is_on_the_path_of_every_mac() {
        assert_eq!(
            link_candidates(Path::new("/Users/someone")),
            [
                Path::new("/usr/local/bin/sound-tools"),
                Path::new("/Users/someone/.local/bin/sound-tools")
            ]
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn on_linux_the_tool_goes_to_the_local_bin_of_the_home_folder() {
        assert_eq!(
            link_candidates(Path::new("/home/someone")),
            [Path::new("/home/someone/.local/bin/sound-tools")]
        );
    }
}
