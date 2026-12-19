use super::*;
use serde_json::json;

// All entries deliberately share the same pixels and description key.
fn fixture(root: &Path, pack: &str, category: &str, ids: &[&str]) -> PathBuf {
    let path = root.join(format!("{pack}.zip"));
    let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
    let mut write = |file: &str, bytes: &[u8]| {
        zip.start_file(file, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    };
    let header = json!({"format":1,"id":pack,"name":pack,"version":"1","spine":"4.2","categories":[category]});
    write("manifest.json", header.to_string().as_bytes());
    let texture = fs::read("assets/icons/app.png").unwrap();
    let (w, h) = image::image_dimensions("assets/icons/app.png").unwrap();
    write("spine/dlc.png", &texture);
    let mut atlas = format!("dlc.png\nsize:{w},{h}\nfilter:Linear,Linear\n");
    let mut rows = vec![];
    let mut catalog = json!({});
    let mut languages = json!({"ItemDescrip.Shop":{"english":pack}});
    for id in ids {
        let region = format!("dlc/{pack}/{id}");
        atlas.push_str(&format!("{region}\nbounds:0,0,{w},{h}\n"));
        let (skin, slot, template) = if category == "hats" {
            ("#BASE_ANIMAL", "costumes_hat1", "baseball")
        } else {
            ("default", "costumes_body", "body_template")
        };
        rows.push(json!({"inventoryID":id,"icon":id,"spineParts":[{"skin":skin,"slot":slot,"template":template,"region":region}]}));
        write(&format!("icons/{id}.png"), &texture);
        languages[format!("Item.{id}")] = json!({"english":pack});
        catalog[*id] = json!({"description":"Shop","rarity":2});
    }
    write("spine/dlc.atlas", atlas.as_bytes());
    write(
        &format!("configs/{category}.json"),
        &serde_json::to_vec(&rows).unwrap(),
    );
    write("catalog.json", catalog.to_string().as_bytes());
    write("languages.json", languages.to_string().as_bytes());
    zip.finish().unwrap();
    path
}

#[test]
fn ownership_survives_sort_order_cross_category_conflicts_and_reinstall() {
    let dir = scratch();
    let root = &dir.0;
    let lists = main_lists().unwrap();
    let templates = validate::Templates::new(&lists);
    let first = fixture(root, "zzz", "hats", &["Shared"]);
    let second = fixture(
        root,
        "aaa",
        "clothes",
        &["Shared", "CharFox", "ClothesSuitBlack", "Unique"],
    );
    let third = fixture(root, "bbb", "hats", &["Unique", "Shared"]);
    install(root, &first, &templates).unwrap();
    install(root, &second, &templates).unwrap();
    assert!(
        install(root, &third, &templates)
            .unwrap_err()
            .to_string()
            .contains("No new inventoryID")
    );
    assert!(!root.join("bbb").exists());
    let inspect = || {
        let mut c = Cosmetics {
            lists: lists.clone(),
            library: Library::default(),
            atlases: vec![],
        };
        discover(root, &mut c).unwrap();
        assert!(c.library.errors.is_empty());
        assert_eq!(
            c.library.installed[0].ids,
            HashSet::from(["Unique".to_string()])
        );
        assert_eq!(c.library.metadata.descriptions["Unique"]["english"], "aaa");
        c.library.metadata
    };
    assert_eq!(inspect().names["Shared"]["english"], "zzz");
    assert!(!root.join("aaa/icons/Shared.png").exists());
    remove(root, "zzz", &templates).unwrap();
    assert_eq!(inspect().catalog.len(), 1);
    install(root, &first, &templates).unwrap();
    assert_eq!(inspect().descriptions["Shared"]["english"], "zzz");
}
