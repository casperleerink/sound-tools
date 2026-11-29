//! Rules about the workspace itself, checked by tests.
//!
//! Extensions live in `extensions/`. They depend on the core, the DSP helpers and small shared
//! contract crates, never on each other. This keeps the build wide and parallel, which protects
//! the extension edit loop.
//!
//! The core depends on no other crate of the workspace, so it knows no music.
//!
//! The top-level docs stay within a word limit, and code never points at them.
//!
//! The tools of a project read nothing of `project.json` that the core does not use.

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::path::{Path, PathBuf};

    use cargo_metadata::{MetadataCommand, PackageId};

    /// Pairs of (extension, other extension it reaches through its dependencies).
    fn extension_dependency_violations<'a>(
        extensions: &HashSet<&'a PackageId>,
        dependencies: &HashMap<&'a PackageId, &'a [PackageId]>,
    ) -> Vec<(&'a PackageId, &'a PackageId)> {
        let mut violations = Vec::new();
        for &extension in extensions {
            let mut visited = HashSet::from([extension]);
            let mut pending = vec![extension];
            while let Some(package) = pending.pop() {
                for dependency in dependencies.get(package).copied().unwrap_or_default() {
                    if !visited.insert(dependency) {
                        continue;
                    }
                    if extensions.contains(dependency) {
                        violations.push((extension, dependency));
                    }
                    pending.push(dependency);
                }
            }
        }
        violations
    }

    #[test]
    fn extensions_do_not_depend_on_each_other() -> anyhow::Result<()> {
        let metadata = MetadataCommand::new().exec()?;
        let extensions_folder = metadata.workspace_root.join("extensions");
        let extensions = metadata
            .workspace_packages()
            .into_iter()
            .filter(|package| package.manifest_path.starts_with(&extensions_folder))
            .map(|package| &package.id)
            .collect();
        let resolve = metadata
            .resolve
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("cargo metadata returned no dependency graph"))?;
        let dependencies = resolve
            .nodes
            .iter()
            .map(|node| (&node.id, node.dependencies.as_slice()))
            .collect();

        let violations = extension_dependency_violations(&extensions, &dependencies);
        assert!(
            violations.is_empty(),
            "extensions must not depend on each other: {violations:?}"
        );
        Ok(())
    }

    #[test]
    fn core_depends_on_no_workspace_crate() -> anyhow::Result<()> {
        let metadata = MetadataCommand::new().exec()?;
        let workspace: HashSet<&str> = metadata
            .workspace_packages()
            .into_iter()
            .map(|package| package.name.as_str())
            .collect();
        let core = metadata
            .workspace_packages()
            .into_iter()
            .find(|package| package.name.as_str() == "sound-core")
            .ok_or_else(|| anyhow::anyhow!("the workspace has no sound-core"))?;
        let violations: Vec<&str> = core
            .dependencies
            .iter()
            .map(|dependency| dependency.name.as_str())
            .filter(|name| workspace.contains(name))
            .collect();
        assert!(
            violations.is_empty(),
            "the core must not depend on a workspace crate: {violations:?}"
        );
        Ok(())
    }

    /// The top-level docs and their word limits.
    const DOCS: [(&str, usize); 4] = [
        ("ARCHITECTURE", 5_000),
        ("DESIGN", 1_800),
        ("ENGINEERING", 2_000),
        ("CONCEPT", 500),
    ];

    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// Docs hold decisions, not what the code already says. Each time they grew past what an
    /// agent should read, most of the growth was code retold. A limit makes a new line push
    /// out an old one.
    #[test]
    fn docs_stay_within_their_word_limits() -> anyhow::Result<()> {
        let mut over = Vec::new();
        for (doc, limit) in DOCS {
            let words = fs::read_to_string(workspace_root().join(format!("{doc}.md")))?
                .split_whitespace()
                .count();
            if words > limit {
                over.push(format!("{doc}.md: {words} words, limit {limit}"));
            }
        }
        assert!(
            over.is_empty(),
            "cut these docs to decisions, see AGENTS.md: {over:?}"
        );
        Ok(())
    }

    /// Every file under `folders`, outside build output and hidden folders.
    fn files(folders: &[&str]) -> anyhow::Result<Vec<PathBuf>> {
        let mut pending: Vec<PathBuf> = folders
            .iter()
            .map(|folder| workspace_root().join(folder))
            .collect();
        let mut files = Vec::new();
        while let Some(path) = pending.pop() {
            if !path.is_dir() {
                files.push(path);
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name == "target" || name == "node_modules" || name.starts_with('.') {
                continue;
            }
            for entry in fs::read_dir(&path)? {
                pending.push(entry?.path());
            }
        }
        Ok(files)
    }

    /// Code that names a doc section breaks silently when the doc is cut or renamed. Docs
    /// point at code instead.
    #[test]
    fn code_does_not_point_at_docs() -> anyhow::Result<()> {
        // Named without the extension here, so this file does not match itself.
        let docs = DOCS.map(|(doc, _)| format!("{doc}.md"));
        let mut violations = Vec::new();
        // The agent eval hands a QA agent the whole design doc to score by: a doc it cannot
        // find fails the eval at once, not silently.
        let reads_a_whole_doc = workspace_root().join("tooling/agent-eval/eval.py");
        for path in files(&["crates", "extensions", "tooling", "Cargo.toml"])? {
            if path.extension().is_some_and(|extension| extension == "md")
                || path == reads_a_whole_doc
            {
                continue;
            }
            // Snapshots and other binary files are not code.
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if docs.iter().any(|doc| text.contains(doc.as_str())) {
                violations.push(path);
            }
        }
        assert!(
            violations.is_empty(),
            "code must not point at the top-level docs: {violations:?}"
        );
        Ok(())
    }

    /// The fields of `ProjectFile` in `file`, its definition.
    fn project_file_fields(file: &str) -> Vec<&str> {
        let body = file
            .split("pub struct ProjectFile {")
            .nth(1)
            .unwrap_or_default();
        let body = body.split("\n}").next().unwrap_or_default();
        (body.lines())
            .filter_map(|line| line.trim().strip_prefix("pub ")?.split_once(':'))
            .map(|(name, _)| name)
            .collect()
    }

    /// Whether `code` reads `.field`, not only writes it with `=`.
    fn reads(code: &str, field: &str) -> bool {
        let pattern = format!(".{field}");
        code.match_indices(&pattern).any(|(at, _)| {
            let rest = &code[at + pattern.len()..];
            let longer = rest.starts_with(|next: char| next.is_alphanumeric() || next == '_');
            let written =
                (rest.trim_start().strip_prefix('=')).is_some_and(|after| !after.starts_with('='));
            !longer && !written
        })
    }

    /// The sections of a song once lived in `project.json`: the core stored them only to hand
    /// them to the tools of the project. What a template needs belongs in a record of its tool.
    /// `crates/typescript` hands the project to those tools, so it reads no field the core
    /// does not read itself.
    #[test]
    fn tools_read_nothing_of_project_json_the_core_does_not_use() -> anyhow::Result<()> {
        let definition = workspace_root().join("crates/core/src/project/file.rs");
        let definition_text = fs::read_to_string(&definition)?;
        let fields = project_file_fields(&definition_text);
        assert!(fields.contains(&"tempo_map"), "no fields found: {fields:?}");
        let code_of = |folder: &str| -> anyhow::Result<String> {
            let mut code = String::new();
            for path in files(&[folder])? {
                if path.extension().is_some_and(|extension| extension == "rs")
                    && !path.ends_with("crates/core/src/project/file.rs")
                {
                    code.push_str(&fs::read_to_string(&path)?);
                }
            }
            Ok(code)
        };
        let (core, tools) = (
            code_of("crates/core/src")?,
            code_of("crates/typescript/src")?,
        );
        let unused: Vec<&str> = (fields.into_iter())
            .filter(|field| reads(&tools, field) && !reads(&core, field))
            .collect();
        assert!(
            unused.is_empty(),
            "tools of a project read {unused:?} of project.json, which the core does not use: keep it in the record of the tool that needs it"
        );
        Ok(())
    }

    #[test]
    fn storing_a_field_is_not_reading_it() {
        assert!(!reads("self.project_file.sections = sections;", "sections"));
        assert!(!reads("file.sections_shown", "sections"));
        assert!(reads("file.sections == sections", "sections"));
        assert!(reads("let spans = file.sections.spans();", "sections"));
    }

    #[test]
    fn finds_direct_and_transitive_extension_dependencies() {
        let id = |name: &str| PackageId {
            repr: name.to_string(),
        };
        let (synth, song, mixer, contract, helper) = (
            id("synth"),
            id("song"),
            id("mixer"),
            id("contract"),
            id("helper"),
        );
        let extensions = HashSet::from([&synth, &song, &mixer]);
        let song_dependencies = [contract.clone(), helper.clone()];
        let synth_dependencies = [contract];
        let helper_dependencies = [mixer.clone()];
        let dependencies = HashMap::from([
            (&song, song_dependencies.as_slice()),
            (&synth, synth_dependencies.as_slice()),
            (&helper, helper_dependencies.as_slice()),
        ]);

        let violations = extension_dependency_violations(&extensions, &dependencies);
        assert_eq!(violations, vec![(&song, &mixer)]);
    }
}
