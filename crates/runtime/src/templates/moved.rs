//! What a project made by an older release keeps where this one does not look, moved once as
//! it opens.

use std::path::Path;

use anyhow::{Context as _, Result};
use serde_json::Value;

use crate::PROJECT_FILE;

/// Moves the `sections` of `project.json` in `folder` into the record of the song the project
/// shows, where the song keeps them now, unless that record has its own. With no song to take
/// them, they go: the core reads no `sections`.
pub(crate) fn move_sections(folder: &Path) -> Result<()> {
    let file = folder.join(PROJECT_FILE);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    // One that does not read is the core's to report.
    let Ok(mut project) = serde_json::from_str::<Value>(&text) else {
        return Ok(());
    };
    let Some(sections) = project
        .as_object_mut()
        .and_then(|fields| fields.remove("sections"))
    else {
        return Ok(());
    };
    let main = project["main"].as_str().unwrap_or("song");
    let record = folder.join("state").join(main).join("instance.json");
    if let Some(moved) = song_with(&record, sections)? {
        sound_core::write_atomically(&record, moved.as_bytes())
            .with_context(|| format!("could not write {}", record.display()))?;
    }
    sound_core::write_atomically(&file, serde_json::to_string_pretty(&project)?.as_bytes())
        .with_context(|| format!("could not write {}", file.display()))
}

/// The song record at `path` with `sections`, when it is a song with none of its own.
fn song_with(path: &Path, sections: Value) -> Result<Option<String>> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(None);
    };
    let Ok(mut record) = serde_json::from_str::<Value>(&text) else {
        return Ok(None);
    };
    if record["tool"] != "song" || sections.as_array().is_some_and(Vec::is_empty) {
        return Ok(None);
    }
    let Some(state) = record["state"].as_object_mut() else {
        return Ok(None);
    };
    if state.contains_key("sections") {
        return Ok(None);
    }
    state.insert("sections".to_string(), sections);
    Ok(Some(serde_json::to_string(&record)?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use plugin_host::{Plugins, ScanCache, ScanCommand};
    use serde_json::json;
    use sound_core::{Engine, InstanceId};

    use super::*;

    #[test]
    fn the_sections_of_an_older_project_move_into_its_song() {
        assert!(sound_typescript::has_bun(), "see tooling/fetch-bun.sh");
        let folder = tempfile::tempdir().unwrap();
        crate::templates::write(folder.path(), crate::templates::named("DAW").unwrap()).unwrap();
        let file = folder.path().join(PROJECT_FILE);
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap());
        let mut older = read().unwrap();
        let sections = json!([{ "bar": 1, "name": "Intro" }, { "bar": 9, "name": "Chorus" }]);
        older["sections"] = sections.clone();
        std::fs::write(&file, older.to_string()).unwrap();

        let plugins = Plugins::listing(
            Vec::new(),
            ScanCommand::this_program().unwrap(),
            ScanCache::none(),
        );
        let (control, _engine) = Engine::new(crate::OFFLINE);
        let project = crate::open_or_create_with(folder.path(), control, plugins).unwrap();
        assert_eq!(project.problems(), []);
        let song = project
            .state_json(&InstanceId::new("song").unwrap())
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&song).unwrap()["sections"],
            sections
        );
        assert!(read().unwrap().get("sections").is_none());
    }
}
