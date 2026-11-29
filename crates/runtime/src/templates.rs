//! What a new project starts as: the files of a folder of `templates/`, written into its empty
//! folder before it opens. Each folder there is one of [`TEMPLATES`], with what its
//! `template.json` says of it; `build.rs` embeds them. The composer's own are [`Saved`].
//!
//! A project keeps the template's code as it wrote it, in [`KEPT`], so that a later release
//! with a newer template can [`update`] what the project never changed and leave the rest to a
//! merge.

use std::path::Path;

use anyhow::{Context as _, Result, bail};

use crate::PROJECT_FILE;

mod about;
mod imports;
mod moved;
mod saved;
mod written;

pub(crate) use moved::move_sections;
pub use saved::{Keep, Saved, exists_in, save_in, saved_folder, saved_in};

/// What a template says of itself, see [`about::About`].
const ABOUT_FILE: &str = "template.json";

pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    /// Its files by their path in the folder.
    pub files: &'static [(&'static str, &'static str)],
}

/// Every template, in the name order of their folders.
pub const TEMPLATES: &[Template] = include!(concat!(env!("OUT_DIR"), "/templates.rs"));

/// The template called `name`.
pub fn named(name: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|template| template.name == name)
}

/// A template of the app's or one the composer saved, as a list to pick from shows them.
#[derive(Clone)]
pub enum Choice {
    Bundled(&'static Template),
    Saved(Saved),
}

impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Bundled(template) => template.name,
            Self::Saved(template) => &template.name,
        }
    }

    pub fn description(&self) -> &str {
        match self {
            Self::Bundled(template) => template.description,
            Self::Saved(template) => &template.description,
        }
    }

    /// See [`write`] and [`Saved::write`].
    pub fn write(&self, folder: &Path) -> Result<()> {
        match self {
            Self::Bundled(template) => write(folder, template),
            Self::Saved(template) => template.write(folder),
        }
    }
}

/// The templates of the app, then the ones saved on this machine.
pub fn choices() -> Result<Vec<Choice>> {
    let bundled = TEMPLATES.iter().map(Choice::Bundled);
    let saved = saved_in(&saved_folder()?)?.into_iter().map(Choice::Saved);
    Ok(bundled.chain(saved).collect())
}

/// Makes `folder` for a new project unless it is there and has files in it: it must be
/// missing, empty (see [`is_empty`]) or an empty project, see [`is_empty_project`].
fn check_new(folder: &Path) -> Result<()> {
    let empty_project = || -> Result<bool> {
        Ok(folder.join(PROJECT_FILE).exists() && is_empty_project(folder, folder)?)
    };
    if folder.exists() && !is_empty(folder)? && !empty_project()? {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        bail!(
            "“{}” has files in it. Pick a new folder for a new project.",
            name.to_string_lossy()
        );
    }
    std::fs::create_dir_all(folder).with_context(|| format!("could not make {}", folder.display()))
}

/// Writes the files of `template` into `folder`, see [`check_new`].
pub fn write(folder: &Path, template: &Template) -> Result<()> {
    check_new(folder)?;
    for (path, contents) in template.files {
        let target = folder.join(path);
        make_room(&target)?;
        let contents = match *path == PROJECT_FILE {
            true => with_extensions(contents)?,
            false => (*contents).to_string(),
        };
        std::fs::write(&target, contents)
            .with_context(|| format!("could not write {}", target.display()))?;
    }
    let kept = folder.join(KEPT);
    for (path, contents) in code(template) {
        put(&kept.join(path), Some(contents))?;
    }
    write_kept_file(folder, template)
}

/// The hidden folder where a project made from a template keeps the template's name and
/// version, in `template.json`, and its code as the project last took it.
pub const KEPT: &str = ".template";
/// Where a merge puts the template's code from before it, beside the new in [`KEPT`].
const PREVIOUS: &str = "previous";

/// The template's code: what a newer release may change. Its records and `project.json` are
/// the project's own from the start.
fn code(template: &Template) -> impl Iterator<Item = (&'static str, &'static str)> {
    (template.files.iter().copied()).filter(|(path, _)| path.starts_with("extensions/"))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct KeptFile {
    name: String,
    /// The release whose template the kept code is.
    version: String,
}

fn write_kept_file(folder: &Path, template: &Template) -> Result<()> {
    let file = KeptFile {
        name: template.name.to_string(),
        version: crate::VERSION.to_string(),
    };
    put(
        &folder.join(KEPT).join("template.json"),
        Some(&serde_json::to_string_pretty(&file)?),
    )
}

/// A newer template's code for a project that changed the same files: they wait for a merge.
pub struct Update {
    pub template: &'static Template,
    /// Paths in the project.
    pub files: Vec<String>,
}

/// Brings the code of the template the project was made from up to this release's: each file
/// the project never changed becomes the template's, a new one is added and one the template
/// no longer has goes once no file left in the project imports it. A file the project changed
/// stays as it is and is in the [`Update`] for a merge. A project made before the template was kept, or from a template this release has not,
/// is left alone. Doing it again changes nothing.
pub fn update(folder: &Path) -> Result<Option<Update>> {
    let kept = folder.join(KEPT);
    let Ok(file) = std::fs::read_to_string(kept.join("template.json")) else {
        return Ok(None);
    };
    let file: KeptFile = serde_json::from_str(&file)
        .with_context(|| format!("{KEPT}/template.json is not what this release wrote"))?;
    let Some(template) = named(&file.name) else {
        return Ok(None);
    };
    let mut paths: Vec<String> = code(template).map(|(path, _)| path.to_string()).collect();
    for path in files_under(&kept, &kept.join("extensions"))? {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let mut files = Vec::new();
    let mut gone = Vec::new();
    for path in paths {
        let newer = code(template)
            .find(|(each, _)| *each == path)
            .map(|(_, contents)| contents);
        let before = read(&kept.join(&path))?;
        if before.as_deref() == newer {
            continue;
        }
        let ours = read(&folder.join(&path))?;
        if ours == before {
            if newer.is_none() {
                gone.push(path);
                continue;
            }
            put(&folder.join(&path), newer)?;
        } else if ours.as_deref() != newer {
            files.push(path);
            continue;
        }
        put(&kept.join(&path), newer)?;
    }
    for path in unimported(folder, gone)? {
        put(&folder.join(&path), None)?;
        put(&kept.join(&path), None)?;
    }
    if files.is_empty() {
        if file.version != crate::VERSION {
            write_kept_file(folder, template)?;
        }
        return Ok(None);
    }
    Ok(Some(Update { template, files }))
}

/// The files of `gone` that no other file of the project's code imports, also through one of
/// `gone` that stays: older code the project kept may still need them.
fn unimported(folder: &Path, mut gone: Vec<String>) -> Result<Vec<String>> {
    let mut code = Vec::new();
    for path in files_under(folder, &folder.join("extensions"))? {
        if imports::is_code(&path)
            && let Some(contents) = read(&folder.join(&path))?
        {
            code.push((imports::imported(&path, &contents), path));
        }
    }
    loop {
        let stays = |path: &String| !gone.contains(path);
        let needed: Vec<&String> = (code.iter().filter(|(_, path)| stays(path)))
            .flat_map(|(imported, _)| imported)
            .collect();
        let (needed, unneeded): (Vec<_>, Vec<_>) =
            gone.into_iter().partition(|path| needed.contains(&path));
        if needed.is_empty() {
            return Ok(unneeded);
        }
        gone = unneeded;
    }
}

/// Starts the merge of `update`: the kept code becomes the new template's, the code it had
/// moves to `previous`, and what to ask the agent, which merges with the three at hand.
pub fn begin_merge(folder: &Path, update: &Update) -> Result<String> {
    let kept = folder.join(KEPT);
    let previous = kept.join(PREVIOUS);
    for path in &update.files {
        put(&previous.join(path), read(&kept.join(path))?.as_deref())?;
        let newer = code(update.template).find(|(each, _)| each == path);
        put(&kept.join(path), newer.map(|(_, contents)| contents))?;
    }
    write_kept_file(folder, update.template)?;
    let list: String = update
        .files
        .iter()
        .map(|path| format!("\n- {path}"))
        .collect();
    Ok(format!(
        "The {name} template this project was made from has a newer version, and it changes files \
         this project changed too:{list}\n\nFor each, bring the template's change into the \
         project's file and keep the project's own changes. The template's old version of a file \
         is in {KEPT}/{PREVIOUS}/ at the same path, its new one in {KEPT}/; a file missing there \
         is one that version has not. Then delete {KEPT}/{PREVIOUS}.",
        name = update.template.name,
    ))
}

/// The files under `folder`, by their paths from `root`, with `/` between parts. Folders the
/// runtime writes, such as `node_modules`, are left out unread.
fn files_under(root: &Path, folder: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(files),
        Err(error) => {
            return Err(error).with_context(|| format!("could not read {}", folder.display()));
        }
    };
    for entry in entries {
        let path = entry
            .with_context(|| format!("could not read {}", folder.display()))?
            .path();
        let inside = (path.strip_prefix(root)?.to_string_lossy()).replace('\\', "/");
        match path.is_dir() {
            true if written::written_by_the_runtime(&inside) => {}
            true => files.extend(files_under(root, &path)?),
            false => files.push(inside),
        }
    }
    Ok(files)
}

fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

/// Writes `contents` at `path`, making its folder, or removes the file when there are none.
fn put(path: &Path, contents: Option<&str>) -> Result<()> {
    match contents {
        Some(contents) => sound_core::write_atomically(path, contents.as_bytes())
            .with_context(|| format!("could not write {}", path.display())),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(error).with_context(|| format!("could not remove {}", path.display()))
            }
            _ => Ok(()),
        },
    }
}

/// Makes the folder `path` goes in.
fn make_room(path: &Path) -> Result<()> {
    match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent)
            .with_context(|| format!("could not make {}", parent.display())),
        None => Ok(()),
    }
}

/// The `project.json` of a template, with every bundled extension enabled where it names none.
fn with_extensions(contents: &str) -> Result<String> {
    let mut file: serde_json::Value =
        serde_json::from_str(contents).context("the project.json of a template is no JSON")?;
    if let Some(file) = file.as_object_mut()
        && !file.contains_key("extensions")
    {
        file.insert("extensions".into(), crate::bundled_extensions()?.into());
    }
    Ok(serde_json::to_string_pretty(&file)?)
}

/// Whether `folder`, in the project at `root`, holds no file but `project.json`, what the
/// runtime writes and the code of its template as it wrote it, such as the kit of Bare.
fn is_empty_project(root: &Path, folder: &Path) -> Result<bool> {
    let entries = std::fs::read_dir(folder)
        .with_context(|| format!("could not read {}", folder.display()))?;
    for entry in entries {
        let path = entry
            .with_context(|| format!("could not read {}", folder.display()))?
            .path();
        let inside = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let empty = match path.is_dir() {
            true => written::written_by_the_runtime(&inside) || is_empty_project(root, &path)?,
            false => {
                inside == PROJECT_FILE
                    || written::written_by_the_runtime(&inside)
                    || read(&root.join(KEPT).join(&inside))? == read(&path)?
            }
        };
        if !empty {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether `folder` holds nothing but hidden files.
pub fn is_empty(folder: &Path) -> Result<bool> {
    let entries = std::fs::read_dir(folder)
        .with_context(|| format!("could not read {}", folder.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("could not read {}", folder.display()))?;
        if !entry.file_name().to_string_lossy().starts_with('.') {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_writes_into_a_new_folder_only_with_what_it_plays() {
        let daw = named("DAW").unwrap();
        let folder = tempfile::tempdir().unwrap();
        let new = folder.path().join("new");
        write(&new, daw).unwrap();
        assert!(new.join("extensions/song.tsx").exists());
        assert!(!new.join("template.json").exists());
        let file = std::fs::read_to_string(new.join(PROJECT_FILE)).unwrap();
        let file: serde_json::Value = serde_json::from_str(&file).unwrap();
        // Its tracks play the synth of the `instrument` extension, which it enables.
        let enabled = file["extensions"].as_array().unwrap();
        assert!(enabled.contains(&"instrument".into()), "{enabled:?}");

        // A project, or someone's files: nothing is written, and the error says why.
        let error = write(&new, daw).unwrap_err();
        assert!(error.to_string().contains("Pick a new folder"), "{error}");
        let theirs = folder.path().join("theirs");
        std::fs::create_dir_all(theirs.join("state")).unwrap();
        std::fs::write(theirs.join("state/a.json"), "{}").unwrap();
        write(&theirs, daw).unwrap_err();
        assert!(!theirs.join(crate::PROJECT_FILE).exists());
        // Their own agent docs are theirs too, not what the runtime wrote, while there is no
        // project; hidden files alone are an empty folder.
        let docs = folder.path().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("CLAUDE.md"), "# my rules").unwrap();
        write(&docs, daw).unwrap_err();
        let hidden = folder.path().join("hidden");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::write(hidden.join(".DS_Store"), "").unwrap();
        write(&hidden, daw).unwrap();

        // An empty project the window opened takes it in place.
        let opened = folder.path().join("opened");
        std::fs::create_dir_all(opened.join("state")).unwrap();
        std::fs::create_dir_all(opened.join("extensions/sdk")).unwrap();
        std::fs::write(opened.join(PROJECT_FILE), "{}").unwrap();
        std::fs::write(opened.join("extensions/sdk.ts"), "").unwrap();
        std::fs::write(opened.join("extensions/sdk/sound.ts"), "").unwrap();
        std::fs::write(opened.join("AGENTS.md"), "").unwrap();
        write(&opened, daw).unwrap();
        assert!(opened.join("state/song/instance.json").exists());

        // So does a Bare one, whose kit is as Bare wrote it; not once a file of it changed.
        let bare = folder.path().join("bare");
        write(&bare, named("Bare").unwrap()).unwrap();
        let knob = bare.join("extensions/ui/knob.tsx");
        std::fs::write(&knob, "// mine").unwrap();
        write(&bare, daw).unwrap_err();
        std::fs::remove_file(&knob).unwrap();
        write(&bare, daw).unwrap();
        assert!(bare.join("extensions/song.tsx").exists());
    }

    /// A project from the DAW template whose `song.tsx` and the kept one are `before`, as if an
    /// older release had written it, and whose own is `ours`.
    fn made_earlier(before: Option<&str>, ours: Option<&str>) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), named("DAW").unwrap()).unwrap();
        put(&folder.path().join(KEPT).join(SONG), before).unwrap();
        put(&folder.path().join(SONG), ours).unwrap();
        folder
    }
    const SONG: &str = "extensions/song.tsx";

    fn song(folder: &Path) -> Option<String> {
        read(&folder.join(SONG)).unwrap()
    }
    fn template_song() -> &'static str {
        code(named("DAW").unwrap())
            .find(|(path, _)| *path == SONG)
            .unwrap()
            .1
    }

    #[test]
    fn code_the_project_never_changed_becomes_the_newer_templates() {
        let folder = made_earlier(Some("old"), Some("old"));
        assert!(update(folder.path()).unwrap().is_none());
        assert_eq!(song(folder.path()).as_deref(), Some(template_song()));
        assert_eq!(
            read(&folder.path().join(KEPT).join(SONG))
                .unwrap()
                .as_deref(),
            Some(template_song())
        );

        // A file the newer template adds.
        let folder = made_earlier(None, None);
        assert!(update(folder.path()).unwrap().is_none());
        assert_eq!(song(folder.path()).as_deref(), Some(template_song()));

        // One it no longer has goes, when the project never changed it, and stays for a merge
        // when it did.
        let folder = made_earlier(Some("old"), Some("old"));
        let gone = |folder: &Path| folder.join("extensions/gone.ts");
        put(
            &folder.path().join(KEPT).join("extensions/gone.ts"),
            Some("gone"),
        )
        .unwrap();
        put(&gone(folder.path()), Some("gone")).unwrap();
        assert!(update(folder.path()).unwrap().is_none());
        assert!(!gone(folder.path()).exists());
        put(
            &folder.path().join(KEPT).join("extensions/gone.ts"),
            Some("gone"),
        )
        .unwrap();
        put(&gone(folder.path()), Some("ours")).unwrap();
        let waiting = update(folder.path()).unwrap().unwrap();
        assert_eq!(waiting.files, ["extensions/gone.ts"]);
        assert_eq!(read(&gone(folder.path())).unwrap().as_deref(), Some("ours"));
    }

    #[test]
    fn code_the_project_changed_stays_and_waits_for_a_merge_with_all_three_at_hand() {
        let folder = made_earlier(Some("old"), Some("ours"));
        let waiting = update(folder.path()).unwrap().unwrap();
        assert_eq!(waiting.files, [SONG]);
        assert_eq!(song(folder.path()).as_deref(), Some("ours"));

        let ask = begin_merge(folder.path(), &waiting).unwrap();
        assert!(ask.contains(SONG), "{ask}");
        let kept = folder.path().join(KEPT);
        assert_eq!(
            read(&kept.join(PREVIOUS).join(SONG)).unwrap().as_deref(),
            Some("old")
        );
        assert_eq!(
            read(&kept.join(SONG)).unwrap().as_deref(),
            Some(template_song())
        );
        assert_eq!(song(folder.path()).as_deref(), Some("ours"));
        // Asked once: the agent's merge is what the project has from here.
        assert!(update(folder.path()).unwrap().is_none());
    }

    /// An update writes a new file in place of the old one, never into it: a crash leaves the
    /// old file or the new one whole. A hard link to the old one keeps it.
    #[test]
    fn an_update_never_writes_into_the_old_file() {
        let folder = made_earlier(Some("old"), Some("old"));
        let link = folder.path().join("old-song");
        std::fs::hard_link(folder.path().join(SONG), &link).unwrap();
        assert!(update(folder.path()).unwrap().is_none());
        assert_eq!(song(folder.path()).as_deref(), Some(template_song()));
        assert_eq!(read(&link).unwrap().as_deref(), Some("old"));
    }

    #[test]
    fn a_file_the_newer_template_lacks_stays_while_code_the_project_keeps_imports_it() {
        let folder = made_earlier(Some("old"), Some(r#"import { page } from "./page";"#));
        let page = "extensions/page.ts";
        let time = "extensions/time.ts";
        for (path, contents) in [(page, r#"export * from "./time";"#), (time, "")] {
            put(&folder.path().join(KEPT).join(path), Some(contents)).unwrap();
            put(&folder.path().join(path), Some(contents)).unwrap();
        }
        let waiting = update(folder.path()).unwrap().unwrap();
        assert_eq!(waiting.files, [SONG]);
        assert!(folder.path().join(page).exists() && folder.path().join(time).exists());

        // Once the merged song no longer needs them, they go.
        begin_merge(folder.path(), &waiting).unwrap();
        put(&folder.path().join(SONG), Some(template_song())).unwrap();
        assert!(update(folder.path()).unwrap().is_none());
        assert!(!folder.path().join(page).exists() && !folder.path().join(time).exists());
    }

    #[test]
    fn a_project_that_kept_no_template_is_left_alone() {
        let folder = made_earlier(Some("old"), Some("old"));
        std::fs::remove_dir_all(folder.path().join(KEPT)).unwrap();
        assert!(update(folder.path()).unwrap().is_none());
        assert_eq!(song(folder.path()).as_deref(), Some("old"));
    }
}
