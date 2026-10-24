use std::{fs, io::Write, path::Path};
use tauri_app_lib::engine::{detector::FileMapping, extractor::Extractor};
use tempfile::tempdir;

fn archive(root: &Path, extension: &str) -> std::path::PathBuf {
    let path = root.join(format!("source.{extension}"));
    if extension == "zip" {
        let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        writer
            .start_file("pl000d.dat", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"mod payload").unwrap();
        writer.finish().unwrap();
    } else {
        let source = root.join("input");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("pl000d.dat"), b"mod payload").unwrap();
        sevenz_rust::compress_to_path(&source, &path).unwrap();
    }
    path
}

#[test]
fn zip_and_sevenz_updates_preserve_selected_file_contents() {
    for extension in ["zip", "7z"] {
        let temp = tempdir().unwrap();
        let path = archive(temp.path(), extension);
        let internal = Extractor::list_archive_entries(&path)
            .unwrap()
            .into_iter()
            .find(|name| name.ends_with("pl000d.dat"))
            .unwrap();
        let output = temp.path().join("output");
        let mappings = [FileMapping {
            internal_path: internal,
            file_name: "pl000d.dat".into(),
            target_relative_path: "data/pl/pl000d.dat".into(),
        }];
        let files = Extractor::extract_archive(&path, &output, &mappings).unwrap();
        assert_eq!(files, [output.join("pl000d.dat")]);
        assert_eq!(fs::read(&files[0]).unwrap(), b"mod payload");
    }
}

#[test]
fn updated_archive_readers_reject_traversal_absolute_and_windows_destinations() {
    for extension in ["zip", "7z"] {
        let temp = tempdir().unwrap();
        let path = archive(temp.path(), extension);
        let internal = Extractor::list_archive_entries(&path)
            .unwrap()
            .into_iter()
            .find(|name| name.ends_with("pl000d.dat"))
            .unwrap();
        let sentinel = temp.path().join("escape.dat");
        fs::write(&sentinel, b"keep").unwrap();
        for destination in [
            "../escape.dat".to_string(),
            "..\\escape.dat".into(),
            sentinel.to_string_lossy().into_owned(),
            "C:\\escape.dat".into(),
        ] {
            let mappings = [FileMapping {
                internal_path: internal.clone(),
                file_name: destination.clone(),
                target_relative_path: destination,
            }];
            assert!(
                Extractor::extract_archive(&path, &temp.path().join("output"), &mappings).is_err()
            );
            assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
        }
    }
}

#[test]
fn hostile_archive_entry_names_never_write_outside_checked_destination() {
    for extension in ["zip", "7z"] {
        for name in [
            "../escape.dat",
            "..\\escape.dat",
            "/escape.dat",
            "C:\\escape.dat",
        ] {
            let temp = tempdir().unwrap();
            let path = temp.path().join(format!("hostile.{extension}"));
            if extension == "zip" {
                let mut writer = zip::ZipWriter::new(fs::File::create(&path).unwrap());
                writer
                    .start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(b"payload").unwrap();
                writer.finish().unwrap();
            } else {
                let mut writer = sevenz_rust::ArchiveWriter::create(&path).unwrap();
                writer
                    .push_archive_entry(
                        sevenz_rust::ArchiveEntry::new_file(name),
                        Some(std::io::Cursor::new(b"payload")),
                    )
                    .unwrap();
                writer.finish().unwrap();
            }
            let sentinel = temp.path().join("escape.dat");
            fs::write(&sentinel, b"keep").unwrap();
            let output = temp.path().join("output");
            let mappings = [FileMapping {
                internal_path: name.into(),
                file_name: "safe.dat".into(),
                target_relative_path: "data/safe.dat".into(),
            }];
            // Rejection and deliberate flattening both preserve confinement. Never trust the entry path.
            let result = Extractor::extract_archive(&path, &output, &mappings);
            assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
            if let Ok(files) = result {
                assert_eq!(files, [output.join("safe.dat")]);
                assert_eq!(fs::read(&files[0]).unwrap(), b"payload");
            }
        }
    }
}
