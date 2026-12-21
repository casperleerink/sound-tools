//! Which files of a project's code a file imports by a relative path, such as `./song-page`.

/// The paths from the project that the code at `path` may import: for each relative import in
/// `contents`, every file Bun could resolve it to.
pub(super) fn imported(path: &str, contents: &str) -> Vec<String> {
    specifiers(contents)
        .flat_map(|specifier| resolve(path, specifier))
        .collect()
}

/// The endings of code, which an import may leave out.
const CODE: [&str; 6] = [".ts", ".tsx", ".js", ".jsx", ".mts", ".mjs"];

/// Whether a file at `path` is code that can import another.
pub(super) fn is_code(path: &str) -> bool {
    CODE.iter().any(|end| path.ends_with(end))
}

/// The relative specifiers after `from`, `import` or `import(`.
fn specifiers(contents: &str) -> impl Iterator<Item = &str> {
    contents
        .match_indices(['"', '\''])
        .filter_map(move |(at, quote)| {
            let before = contents[..at].trim_end();
            let before = before.strip_suffix('(').unwrap_or(before).trim_end();
            if !(before.ends_with("from") || before.ends_with("import")) {
                return None;
            }
            let rest = &contents[at + quote.len()..];
            let specifier = &rest[..rest.find(quote)?];
            (specifier.starts_with("./") || specifier.starts_with("../")).then_some(specifier)
        })
}

fn resolve(path: &str, specifier: &str) -> Vec<String> {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    for part in specifier.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let base = parts.join("/");
    // Bun takes `./x.js` for `x.ts` too, as TypeScript does.
    let stem = [".js", ".jsx", ".mjs"]
        .iter()
        .find_map(|end| base.strip_suffix(end))
        .unwrap_or(&base);
    let ends = std::iter::once(String::new())
        .chain(CODE.iter().map(|end| end.to_string()))
        .chain(CODE.iter().map(|end| format!("/index{end}")));
    let mut paths: Vec<String> = ends.map(|end| format!("{base}{end}")).collect();
    paths.extend(CODE.iter().map(|end| format!("{stem}{end}")));
    paths
}
