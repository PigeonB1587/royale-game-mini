//! Publish resources from the installed APK before any relative asset reads.
use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

const APK_ID: &str = "assets/royale-resources.id";
const READY: &str = ".android-resources-id";
const STAGE: &str = ".android-resources-stage";
const DLC_SEEDED: &str = ".android-bundled-dlc";
const BUNDLED_DLC: &str = "DLC/mobile-legacy";

pub(super) fn install(apk: &Path, root: &Path) -> io::Result<()> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(apk)?))?;
    let mut id = String::new();
    archive.by_name(APK_ID)?.take(65).read_to_string(&mut id)?;
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(io::Error::other("Invalid bundled resource ID"));
    }
    let ready = root.join(READY);
    let seeded = root.join(DLC_SEEDED);
    if fs::read_to_string(&ready).as_deref().is_ok_and(|s| s == id)
        && root.join("assets").is_dir()
        && seeded.is_file()
    {
        return Ok(());
    }

    // A previous launch may have been interrupted. Only delete app-owned staging
    // and base assets; never replace the writable DLC, projects or settings.
    let stage = root.join(STAGE);
    remove_dir(&stage)?;
    let seed_dlc = !seeded.try_exists()? && !root.join(BUNDLED_DLC).try_exists()?;
    unpack(&mut archive, &stage, seed_dlc)?;
    remove_dir(&root.join("assets"))?;
    fs::rename(stage.join("assets"), root.join("assets"))?;
    if seed_dlc {
        fs::create_dir_all(root.join("DLC"))?;
        fs::rename(stage.join(BUNDLED_DLC), root.join(BUNDLED_DLC))?;
    }
    File::create(seeded)?;
    let marker = stage.join(READY);
    File::create(&marker)?.write_all(id.as_bytes())?;
    fs::rename(marker, ready)?;
    remove_dir(&stage)
}

fn remove_dir(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn resource_path(name: &str, seed_dlc: bool) -> io::Result<Option<PathBuf>> {
    let Some(relative) = name.strip_prefix("assets/") else {
        return Ok(None);
    };
    if !relative.starts_with("assets/") && !(seed_dlc && relative.starts_with("DLC/mobile-legacy/"))
    {
        return Ok(None);
    }
    if relative.contains(['\\', '\0'])
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(io::Error::other(format!("Invalid resource path: {name}")));
    }
    Ok(Some(relative.into()))
}

fn unpack<R: Read + io::Seek>(
    archive: &mut ZipArchive<R>,
    stage: &Path,
    seed_dlc: bool,
) -> io::Result<()> {
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        if let Some(path) = resource_path(entry.name(), seed_dlc)? {
            let output = stage.join(path);
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent)?;
            }
            io::copy(&mut entry, &mut File::create_new(output)?)?;
        }
    }
    if !stage.join("assets").is_dir() || (seed_dlc && !stage.join(BUNDLED_DLC).is_dir()) {
        return Err(io::Error::other("APK is missing bundled resources"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_only_expected_runtime_paths() {
        assert_eq!(
            resource_path("assets/assets/ui/mini animals.png", true).unwrap(),
            Some("assets/ui/mini animals.png".into())
        );
        assert_eq!(resource_path("classes.dex", true).unwrap(), None);
        assert_eq!(
            resource_path("assets/DLC/mobile-legacy/manifest.json", false).unwrap(),
            None
        );
        assert!(resource_path("assets/assets/../../editor_settings.json", true).is_err());
    }

    #[test]
    fn installs_updates_and_respects_removed_dlc() -> io::Result<()> {
        let tmp = std::env::temp_dir().join(crate::persistence::new_id());
        fs::create_dir_all(&tmp)?;
        let apk = tmp.join("test.apk");
        let write_apk = |id: &str, bytes: &[u8]| -> io::Result<()> {
            let mut writer = zip::ZipWriter::new(File::create(&apk)?);
            for (name, data) in [
                (APK_ID, id.as_bytes()),
                ("assets/assets/config.json", bytes),
                ("assets/DLC/mobile-legacy/manifest.json", b"dlc"),
            ] {
                writer.start_file(name, zip::write::SimpleFileOptions::default())?;
                writer.write_all(data)?;
            }
            writer.finish()?;
            Ok(())
        };
        write_apk(&"a".repeat(64), b"initial")?;
        install(&apk, &tmp)?;
        assert_eq!(fs::read(tmp.join("assets/config.json"))?, b"initial");
        assert_eq!(
            fs::read(tmp.join(BUNDLED_DLC).join("manifest.json"))?,
            b"dlc"
        );
        fs::remove_dir_all(tmp.join(BUNDLED_DLC))?;
        fs::write(tmp.join("assets/obsolete"), b"old")?;
        fs::write(tmp.join("editor_settings.json"), b"keep")?;
        write_apk(&"b".repeat(64), b"update")?;
        install(&apk, &tmp)?;
        install(&apk, &tmp)?;
        assert_eq!(fs::read(tmp.join("assets/config.json"))?, b"update");
        assert!(!tmp.join(BUNDLED_DLC).exists());
        assert!(!tmp.join("assets/obsolete").exists());
        assert_eq!(fs::read(tmp.join("editor_settings.json"))?, b"keep");
        fs::remove_dir_all(tmp)
    }

    #[test]
    fn incomplete_apk_does_not_replace_existing_assets() -> io::Result<()> {
        let tmp = std::env::temp_dir().join(crate::persistence::new_id());
        fs::create_dir_all(tmp.join("assets"))?;
        fs::write(tmp.join("assets/config.json"), b"existing")?;
        let apk = tmp.join("test.apk");
        let mut writer = zip::ZipWriter::new(File::create(&apk)?);
        writer.start_file(APK_ID, zip::write::SimpleFileOptions::default())?;
        writer.write_all("a".repeat(64).as_bytes())?;
        writer.start_file(
            "assets/assets/config.json",
            zip::write::SimpleFileOptions::default(),
        )?;
        writer.write_all(b"incomplete update")?;
        writer.finish()?;

        assert!(install(&apk, &tmp).is_err());
        assert_eq!(fs::read(tmp.join("assets/config.json"))?, b"existing");
        assert!(!tmp.join(READY).exists());
        fs::remove_dir_all(tmp)
    }
}
