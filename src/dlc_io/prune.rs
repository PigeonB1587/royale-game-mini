//! Filter the private staging copy, so a later import cannot take ownership
//! by sorting before an older pack or reappear after uninstalling its owner.
use super::*;
use serde_json::Value;

fn edit(path: PathBuf, change: impl FnOnce(&mut Value)) -> Result<()> {
    let mut json = serde_json::from_slice(&fs::read(&path)?)?;
    change(&mut json);
    fs::write(path, serde_json::to_vec_pretty(&json)?)
}

pub(super) fn duplicates(dir: &Path, pack: &Package, owned: &HashSet<String>) -> Result<()> {
    let mut icons = HashSet::new();
    let mut regions = HashSet::new();
    let mut templates = HashSet::new();
    let mut descriptions = HashSet::new();
    let mut categories = vec![];
    for (category, list) in CATEGORIES.into_iter().zip(&pack.lists) {
        if list.is_empty() {
            continue;
        }
        let path = dir.join(format!("configs/{category}.json"));
        let mut count = 0;
        for item in list
            .iter()
            .filter(|item| !owned.contains(&item.inventory_id))
        {
            count += 1;
            icons.insert(&item.icon);
            if let Some(e) = pack.metadata.catalog.get(&item.inventory_id) {
                descriptions.insert(e.description.as_str());
            }
            for part in &item.spine_parts {
                templates.insert(part.template.as_str());
                regions.insert(part.region.as_str());
                if let Some(cut) = &part.region_cut {
                    regions.insert(cut);
                }
            }
        }
        if count == 0 {
            fs::remove_file(path)?;
        } else {
            categories.push(category);
            edit(path, |v| {
                v.as_array_mut()
                    .unwrap()
                    .retain(|row| !owned.contains(row["inventoryID"].as_str().unwrap()))
            })?;
        }
    }
    if categories.is_empty() {
        return Err(invalid("No new inventoryID in DLC"));
    }
    edit(dir.join("manifest.json"), |v| {
        v["categories"] = serde_json::json!(categories)
    })?;
    for icon in pack
        .lists
        .iter()
        .flatten()
        .map(|i| &i.icon)
        .collect::<HashSet<_>>()
        .difference(&icons)
    {
        fs::remove_file(dir.join(format!("icons/{icon}.png")))?;
    }
    for file in ["catalog.json", "languages.json", "spine/shapes.json"] {
        let path = dir.join(file);
        if path.try_exists()? {
            edit(path, |v| {
                v.as_object_mut().unwrap().retain(|key, _| match file {
                    "catalog.json" => !owned.contains(key),
                    "languages.json" => {
                        key.strip_prefix("Item.")
                            .is_some_and(|id| !owned.contains(id))
                            || key
                                .strip_prefix("ItemDescrip.")
                                .is_some_and(|d| descriptions.contains(d))
                    }
                    _ => templates.contains(key.as_str()),
                })
            })?;
        }
    }
    let mut lines = pack.atlas.lines();
    let mut atlas: Vec<_> = lines.by_ref().take(3).collect();
    while let (Some(name), Some(bounds)) = (lines.next(), lines.next()) {
        if regions.contains(name) {
            atlas.extend([name, bounds]);
        }
    }
    fs::write(dir.join("spine/dlc.atlas"), atlas.join("\n") + "\n")
}
