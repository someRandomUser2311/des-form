//! ZIP of the project folder as it is on disk (minus Kiln's `.kiln` metadata and
//! other hidden files), inside a top-level folder named after the project.

use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;

use crate::ExportError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zipped {
    pub files: u32,
    /// Uncompressed size of the files.
    pub bytes: u64,
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let meta = std::fs::symlink_metadata(e.path())?;
        if meta.is_dir() {
            collect(root, &e.path(), out)?;
        } else if meta.is_file() {
            let rel = e
                .path()
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or(name);
            out.push((e.path(), rel));
        }
    }
    Ok(())
}

/// Write `root`'s files to `out` under the folder `prefix/`.
pub fn zip_folder(root: &Path, out: &Path, prefix: &str) -> Result<Zipped, ExportError> {
    let mut files = Vec::new();
    collect(root, root, &mut files)?;
    let dir = out.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".kiln-export-{}.zip", std::process::id()));
    let result = (|| -> Result<Zipped, ExportError> {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        let mut bytes = 0u64;
        for (abs, rel) in &files {
            let data = std::fs::read(abs)?;
            bytes += data.len() as u64;
            let name = if prefix.is_empty() {
                rel.clone()
            } else {
                format!("{prefix}/{rel}")
            };
            zip.start_file(name, opts)?;
            zip.write_all(&data)?;
        }
        zip.finish()?;
        Ok(Zipped {
            files: files.len() as u32,
            bytes,
        })
    })();
    match result {
        Ok(z) => {
            std::fs::rename(&tmp, out)?;
            Ok(z)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn zips_tracked_files_under_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        for (rel, body) in [
            ("index.html", "<h1>hi</h1>"),
            ("css/styles.css", "h1{}"),
            (".kiln/project.json", "{}"),
            (".DS_Store", "x"),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        let out = dir.path().join("out/site.zip");
        let z = zip_folder(&root, &out, "site").unwrap();
        assert_eq!(
            z,
            Zipped {
                files: 2,
                bytes: 15
            }
        );
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let mut names: Vec<_> = archive
            .file_names()
            .map(|n| n.unwrap().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["site/css/styles.css", "site/index.html"]);
        let mut s = String::new();
        archive
            .by_name("site/index.html")
            .unwrap()
            .read_to_string(&mut s)
            .unwrap();
        assert_eq!(s, "<h1>hi</h1>");
        assert_eq!(
            std::fs::read_dir(dir.path().join("out")).unwrap().count(),
            1
        );
    }
}
