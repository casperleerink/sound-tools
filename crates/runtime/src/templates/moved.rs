//! What a project made by an older release keeps where this one does not look, moved once as
//! it opens.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use serde_json::Value;
use sound_core::Registry;

use crate::PROJECT_FILE;

/// Moves the `sections` that `project.json` in `folder` held before the song kept them into
/// the record of the song, with those the record has winning at their bar, once the song's
/// code takes them. Until then they stay where they are, which the core keeps unread, so none
/// is lost and the song plays on. The song is the one `main` names, else the only one at the
/// top. Before the project opens, so the move is part of opening and no point of its own.
pub(crate) fn move_sections(folder: &Path, registry: &Registry) -> Result<()> {
    let file = folder.join(PROJECT_FILE);
    let Some(mut project_file) = read(&file) else {
        return Ok(());
    };
    let Some(sections) = project_file
        .as_object_mut()
        .and_then(|fields| fields.remove("sections"))
    else {
        return Ok(());
    };
    let songs = songs(folder);
    let main = songs
        .iter()
        .find(|(name, _, _)| Some(name.as_str()) == project_file["main"].as_str());
    let Some((_, path, mut record)) = main.or(songs.first().filter(|_| songs.len() == 1)).cloned()
    else {
        return Ok(());
    };
    let kept = record["state"]["sections"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut merged = kept.clone();
    let old = sections.as_array().into_iter().flatten();
    merged.extend(
        old.filter(|section| !kept.iter().any(|each| each["bar"] == section["bar"]))
            .cloned(),
    );
    merged.sort_by_key(|section| section["bar"].as_u64());
    if merged != kept {
        record["state"]["sections"] = Value::Array(merged);
        if !registry.accepts("song", record["state"].clone()) {
            return Ok(());
        }
        sound_core::write_atomically(&path, record.to_string().as_bytes())
            .with_context(|| format!("could not write {}", path.display()))?;
    }
    sound_core::write_atomically(
        &file,
        serde_json::to_string_pretty(&project_file)?.as_bytes(),
    )
    .with_context(|| format!("could not write {}", file.display()))
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The songs at the top of the project in `folder`: name, record file and record.
fn songs(folder: &Path) -> Vec<(String, PathBuf, Value)> {
    let Ok(entries) = std::fs::read_dir(folder.join("state")) else {
        return Vec::new();
    };
    let mut songs: Vec<_> = (entries.flatten())
        .map(|entry| entry.path().join("instance.json"))
        .filter_map(|path| {
            let name = path.parent()?.file_name()?.to_str()?.to_string();
            let record = read(&path).filter(|record| record["tool"] == "song")?;
            Some((name, path, record))
        })
        .collect();
    songs.sort_by(|a, b| a.0.cmp(&b.0));
    songs
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::path::Path;

    use plugin_host::{Plugins, ScanCache, ScanCommand};
    use serde_json::json;
    use sound_core::{InstanceId, Project};

    use super::*;

    fn read(folder: &Path, path: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(folder.join(path)).unwrap()).unwrap()
    }

    /// A DAW project from before the song kept its sections, with `song` as the song's code and
    /// `record` as the song's record.
    fn older(song: Option<&str>, record: Option<Value>) -> (tempfile::TempDir, Project) {
        assert!(sound_typescript::has_bun(), "see tooling/fetch-bun.sh");
        let folder = tempfile::tempdir().unwrap();
        crate::templates::write(folder.path(), crate::templates::named("DAW").unwrap()).unwrap();
        let mut project_file = read(folder.path(), PROJECT_FILE);
        project_file["sections"] = sections();
        let file = folder.path().join(PROJECT_FILE);
        std::fs::write(&file, project_file.to_string()).unwrap();
        if let Some(song) = song {
            std::fs::write(folder.path().join("extensions/song/model.ts"), song).unwrap();
        }
        if let Some(record) = record {
            let path = folder.path().join("state/song/instance.json");
            std::fs::write(path, record.to_string()).unwrap();
        }
        let plugins = Plugins::listing(
            Vec::new(),
            ScanCommand::this_program().unwrap(),
            ScanCache::none(),
        );
        let (control, _engine) = sound_core::Engine::new(crate::OFFLINE);
        let project = crate::open_or_create_with(folder.path(), control, plugins).unwrap();
        (folder, project)
    }

    fn sections() -> Value {
        json!([{ "bar": 1, "name": "Intro" }, { "bar": 9, "name": "Chorus" }])
    }

    /// As part of opening: the first undo is not the move.
    #[test]
    fn the_sections_of_an_older_project_move_into_its_song() {
        let (folder, project) = older(None, None);
        assert_eq!(project.problems(), []);
        assert_eq!(project.undo_label(), None);
        let song = project
            .state_json(&InstanceId::new("song").unwrap())
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&song).unwrap()["sections"],
            sections()
        );
        assert!(read(folder.path(), PROJECT_FILE).get("sections").is_none());
    }

    /// Song code from before keeps playing, and keeps the sections where they were.
    #[test]
    fn song_code_without_sections_keeps_them_in_project_json() {
        let daw = crate::templates::named("DAW").unwrap();
        let (_, model) = (daw.files.iter())
            .find(|(path, _)| *path == "extensions/song/model.ts")
            .unwrap();
        let without = model.replace(
            "  sections: list({ bar: number({ min: 1, max: 100_000, integer: true }), name: text() }, { max: 256, content: true }),\n",
            "",
        );
        assert_ne!(without, *model);
        let (folder, project) = older(Some(&without), None);
        assert!(project.tool_of(&InstanceId::new("song").unwrap()).is_some());
        assert_eq!(read(folder.path(), PROJECT_FILE)["sections"], sections());
    }

    /// The song's own sections stay, and the older ones join them at the other bars.
    #[test]
    fn older_sections_join_those_the_song_has() {
        let own = json!([{ "bar": 9, "name": "Drop" }, { "bar": 3, "name": "Verse" }]);
        let record = json!({ "tool": "song", "state": { "sections": own } });
        let (folder, project) = older(None, Some(record));
        assert_eq!(project.problems(), []);
        let song = project
            .state_json(&InstanceId::new("song").unwrap())
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&song).unwrap()["sections"],
            json!([{ "bar": 1, "name": "Intro" }, { "bar": 3, "name": "Verse" }, { "bar": 9, "name": "Drop" }])
        );
        assert!(read(folder.path(), PROJECT_FILE).get("sections").is_none());
    }
}
