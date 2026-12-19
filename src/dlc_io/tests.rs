use super::*;
use std::io::Write;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
mod ownership;

fn scratch() -> Stage {
    let dir = std::env::temp_dir().join(format!("dlc-tests-{}", crate::persistence::new_id()));
    fs::create_dir(&dir).unwrap();
    Stage(dir)
}

const RELEASE: &str = "DLC/小动物之星.zip";

#[test]
fn release_round_trip_preserves_main_ids_and_all_locales() {
    let dir = scratch();
    let root = &dir.0;
    let lists = main_lists().unwrap();
    let templates = validate::Templates::new(&lists);
    install(root, Path::new(RELEASE), &templates).unwrap();
    let mut catalog = Cosmetics {
        lists,
        library: Library::default(),
        atlases: vec![],
    };
    let before: Vec<_> = catalog.lists.iter().map(Vec::len).collect();
    discover(root, &mut catalog).unwrap();
    assert!(catalog.library.errors.is_empty());
    let package = &catalog.library.installed[0];
    assert_eq!(package.manifest.name, "小动物之星");
    assert_eq!(package.manifest.version, "1.0");
    assert_eq!(package.manifest.id, "mobile-legacy");
    assert_eq!(package.ids.len(), 309);
    assert!(package.ids.is_disjoint(&main_ids().unwrap()));
    let meta = &catalog.library.metadata;
    for (locale, _) in crate::i18n::LANGUAGES {
        let expected = match locale {
            "schinese" => "小动物之星",
            "tchinese" => "小動物之星",
            "japanese" => "初代モバイル版・限定衣装集",
            "koreana" => "샤오둥우즈싱",
            "russian" => "Сяо Дун У Чжи Син",
            _ => "Xiao Dong Wu Zhi Xing",
        };
        assert_eq!(package.manifest.names[locale], expected);
        for id in &package.ids {
            assert!(!meta.names[id][locale].is_empty());
            assert!(!meta.descriptions[id][locale].is_empty());
        }
    }
    for ((list, count), added) in catalog
        .lists
        .iter()
        .zip(before)
        .zip([3, 128, 19, 132, 12, 15])
    {
        assert_eq!(list.len(), count + added);
        assert!(
            list[..count]
                .iter()
                .all(|i| !package.ids.contains(&i.inventory_id))
        );
        assert!(
            list[count..]
                .iter()
                .all(|i| package.ids.contains(&i.inventory_id))
        );
    }
    assert_eq!(package.ids.len(), meta.catalog.len());
    assert_eq!(package.ids.len(), meta.names.len());
    assert!(
        catalog.lists[0]
            .iter()
            .any(|i| i.inventory_id == "ClothesBellCollar")
    );
    let id = "ClothesOneyear";
    assert_eq!(meta.catalog[id].rarity, 3);
    assert_eq!(meta.catalog[id].description, "参加周年庆活动获得");
    assert_eq!(meta.names[id]["japanese"], "周年記念衣装");
    assert_eq!(meta.descriptions[id]["japanese"], "周年記念イベントで獲得");
    assert_eq!(
        install(root, Path::new(RELEASE), &templates)
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(remove(root, "main", &templates).is_err());
    remove(root, &package.manifest.id, &templates).unwrap();
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn damaged_atlas_and_unlisted_files_are_not_loaded_or_deleted() {
    let dir = scratch();
    let templates = validate::Templates::new(&main_lists().unwrap());
    install(&dir.0, Path::new(RELEASE), &templates).unwrap();
    let payload = dir.0.join("mobile-legacy");
    let extra = payload.join("characters.json");
    fs::write(&extra, "[]").unwrap();
    assert!(remove(&dir.0, "mobile-legacy", &templates).is_err());
    fs::remove_file(extra).unwrap();
    let atlas = payload.join("spine/dlc.atlas");
    let text = fs::read_to_string(&atlas).unwrap();
    fs::write(atlas, text.replacen("bounds:2,", "bounds:4096,", 1)).unwrap();
    assert!(validate::read(&payload, &templates).is_err());
}

#[test]
fn stored_zip_with_wrapper_extracts_and_checks_crc() {
    let dir = scratch();
    let source = dir.0.join("stored.zip");
    let mut zip = ZipWriter::new(fs::File::create(&source).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.add_directory("pack/", options).unwrap();
    zip.start_file("pack/manifest.json", options).unwrap();
    let payload = br#"{"format":1}"#;
    zip.write_all(payload).unwrap();
    zip.finish().unwrap();
    let output = dir.0.join("out");
    extract::unpack(&source, &output).unwrap();
    assert_eq!(
        fs::read(output.join("pack/manifest.json")).unwrap(),
        payload
    );

    let mut bytes = fs::read(&source).unwrap();
    let index = bytes
        .windows(payload.len())
        .position(|v| v == payload)
        .unwrap();
    bytes[index] = b'[';
    fs::write(&source, bytes).unwrap();
    assert!(extract::unpack(&source, &dir.0.join("damaged")).is_err());
}

#[test]
fn rejects_unsupported_paths_and_links_before_writing() {
    let dir = scratch();
    let source = dir.0.join("invalid.zip");
    let output = dir.0.join("out");
    fs::create_dir(&output).unwrap();
    for path in [
        "../outside.json",
        "icons/../item.png",
        "pack/script.py",
        "link.json",
    ] {
        let mut zip = ZipWriter::new(fs::File::create(&source).unwrap());
        let options = SimpleFileOptions::default();
        if path == "link.json" {
            zip.add_symlink(path, "manifest.json", options).unwrap();
        } else {
            zip.start_file(path, options).unwrap();
        }
        zip.finish().unwrap();
        assert!(extract::unpack(&source, &output).is_err(), "{path}");
        assert!(!dir.0.join("outside.json").exists());
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
    }
}

#[test]
fn invalid_zip_leaves_no_partial_install() {
    let dir = scratch();
    let root = dir.0.join("DLC");
    fs::create_dir(&root).unwrap();
    let zip = dir.0.join("broken.zip");
    fs::write(&zip, b"invalid").unwrap();
    let templates = validate::Templates::new(&main_lists().unwrap());
    assert!(install(&root, &zip, &templates).is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn restricted_package_ids_and_categories() {
    for id in ["", "main", "../assets", "/tmp", "A", &"a".repeat(49)] {
        assert!(!valid_id(id));
    }
    assert!(valid_id(&"a".repeat(48)));
    let mut m = Manifest {
        format: 1,
        id: "addon-1".into(),
        name: "Pack".into(),
        names: Default::default(),
        version: "1".into(),
        spine: "4.2".into(),
        categories: vec!["neck".into()],
    };
    assert!(m.valid());
    assert_eq!(m.display_name("japanese"), "Pack");
    m.names.insert("english".into(), "English name".into());
    m.names.insert("schinese".into(), "中文名".into());
    assert_eq!(m.display_name("japanese"), "English name");
    assert_eq!(m.display_name("schinese"), "中文名");
    for category in ["characters", "skins", "neck"] {
        m.categories.push(category.into());
        assert!(!m.valid());
        m.categories.pop();
    }
    m.spine = "3.8".into();
    assert!(!m.valid());
}
