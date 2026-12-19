//! Accept a narrow Spine 4.2 subset before handing atlas text to the native
//! parser. The converter unrotates and restores trimmed regions offline.
use super::*;
use crate::wardrobe::Part;

pub(super) struct Templates {
    bindings: [HashSet<(String, String, String)>; 6],
    regions: [HashSet<String>; 6],
}

fn binding(p: &Part) -> (String, String, String) {
    (p.skin.clone(), p.slot.clone(), p.template.clone())
}

impl Templates {
    pub(super) fn new(lists: &[Vec<Item>; 6]) -> Self {
        let parts = |i: usize| lists[i].iter().flat_map(|item| &item.spine_parts);
        Self {
            bindings: std::array::from_fn(|i| parts(i).map(binding).collect()),
            regions: std::array::from_fn(|i| {
                parts(i)
                    .flat_map(|p| [&p.region].into_iter().chain(&p.region_cut))
                    .cloned()
                    .collect()
            }),
        }
    }
}

fn inventory(dir: &Path) -> Result<HashSet<String>> {
    let mut files = HashSet::new();
    let mut dirs = vec![dir.to_owned()];
    let mut total = 0;
    while let Some(folder) = dirs.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            let key = path
                .strip_prefix(dir)
                .map_err(|_| invalid("DLC path"))?
                .to_str()
                .ok_or_else(|| invalid("DLC filename"))?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if kind.is_dir() && matches!(key.as_str(), "icons" | "configs" | "spine") {
                dirs.push(path);
            } else if kind.is_file() && files.len() < MAX_FILES {
                total += entry.metadata()?.len();
                if total > MAX_BYTES {
                    return Err(invalid("Oversized DLC"));
                }
                files.insert(key);
            } else {
                return Err(invalid(format!("Unexpected entry: {key}")));
            }
        }
    }
    Ok(files)
}

fn png(path: &Path, limit: u32) -> Result<(u32, u32)> {
    let (w, h) =
        image::image_dimensions(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    if w == 0 || h == 0 || w.max(h) > limit {
        return Err(invalid("Invalid PNG dimensions"));
    }
    // A valid header alone doesn't guarantee that the renderer can decode
    // the page. Check pixels before publishing an imported package.
    image::load_from_memory_with_format(&fs::read(path)?, image::ImageFormat::Png)
        .map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    Ok((w, h))
}

fn atlas(dir: &Path, id: &str) -> Result<(String, HashSet<String>)> {
    let text = fs::read_to_string(dir.join("spine/dlc.atlas"))?;
    let (width, height) = png(&dir.join("spine/dlc.png"), 4096)?;
    let mut lines = text.lines();
    if lines.next() != Some("dlc.png")
        || lines.next() != Some(&format!("size:{width},{height}"))
        || lines.next() != Some("filter:Linear,Linear")
    {
        return Err(invalid("Expected one Spine 4.2 dlc.png page"));
    }
    let prefix = format!("dlc/{id}/");
    let mut regions = HashSet::new();
    while let Some(name) = lines.next() {
        if !name.starts_with(&prefix)
            || name.len() == prefix.len()
            || name.len() > 160
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_-".contains(&b))
            || !regions.insert(name.to_owned())
        {
            return Err(invalid("Invalid DLC region"));
        }
        let values = lines
            .next()
            .and_then(|s| s.strip_prefix("bounds:"))
            .ok_or_else(|| invalid("Missing bounds"))?;
        let bounds = values
            .split(',')
            .map(str::parse::<u32>)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| invalid("Invalid bounds"))?;
        if !matches!(bounds.as_slice(), &[x,y,w,h] if w>0 && h>0 && x.saturating_add(w)<=width && y.saturating_add(h)<=height)
        {
            return Err(invalid("Out of bounds DLC region"));
        }
    }
    Ok((text, regions))
}

fn check_item(
    item: &Item,
    i: usize,
    templates: &Templates,
    regions: &HashSet<String>,
    shapes: &crate::wardrobe::Shapes,
) -> Result<()> {
    let key = |s: &str| {
        !s.is_empty()
            && s.len() <= 96
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    if !key(&item.inventory_id) || !key(&item.icon) || !(1..=24).contains(&item.spine_parts.len()) {
        return Err(invalid("Invalid cosmetic ID, icon or part count"));
    }
    for p in &item.spine_parts {
        let known = |r: &String| regions.contains(r) || templates.regions[i].contains(r);
        let custom = shapes.contains_key(&p.template)
            && p.skin == "default"
            && p.include_front.is_none()
            && (templates.bindings[i].iter().any(|(_, s, _)| s == &p.slot)
                || matches!(
                    (CATEGORIES[i], p.slot.as_str()),
                    ("hats", "neck_attachments") | ("clothes", "hand_extra2" | "bodyarmor3_R_arm")
                ));
        if (!custom && !templates.bindings[i].contains(&binding(p)))
            || !known(&p.region)
            || !p.region_cut.as_ref().is_none_or(known)
        {
            return Err(invalid(format!(
                "{}: unknown {} / {} / {}",
                item.inventory_id, p.slot, p.template, p.region
            )));
        }
    }
    Ok(())
}

fn metadata(dir: &Path, files: &mut HashSet<String>, ids: &HashSet<String>) -> Result<Metadata> {
    let mut meta = Metadata::default();
    if files.remove("catalog.json") {
        meta.catalog = serde_json::from_slice(&fs::read(dir.join("catalog.json"))?)?;
        for (id, entry) in &meta.catalog {
            if !ids.contains(id) || entry.rarity > 5 || entry.description.len() > 1024 {
                return Err(invalid(format!("Invalid DLC catalog entry: {id}")));
            }
        }
    }
    if files.remove("languages.json") {
        let texts: std::collections::HashMap<String, Text> =
            serde_json::from_slice(&fs::read(dir.join("languages.json"))?)?;
        let descriptions: HashSet<_> = meta
            .catalog
            .values()
            .map(|e| e.description.as_str())
            .collect();
        for (key, text) in texts {
            if text.is_empty()
                || text.iter().any(|(locale, value)| {
                    value.trim().is_empty()
                        || value.len() > 1024
                        || value.contains(char::is_control)
                        || !crate::i18n::LANGUAGES.iter().any(|(l, _)| l == locale)
                })
            {
                return Err(invalid(format!("Invalid translation: {key}")));
            }
            if let Some(id) = key.strip_prefix("Item.").filter(|s| ids.contains(*s)) {
                meta.names.insert(id.into(), text);
            } else if let Some(desc) = key
                .strip_prefix("ItemDescrip.")
                .filter(|s| descriptions.contains(*s))
            {
                meta.descriptions.insert(desc.into(), text);
            } else {
                return Err(invalid(format!("Unowned DLC translation: {key}")));
            }
        }
    }
    Ok(meta)
}

pub(super) fn read(dir: &Path, templates: &Templates) -> Result<Package> {
    let mut files = inventory(dir)?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(dir.join("manifest.json"))?)?;
    if !manifest.valid() {
        return Err(invalid(
            "Invalid DLC manifest or incompatible Spine version",
        ));
    }
    let (atlas, regions) = atlas(dir, &manifest.id)?;
    for name in ["manifest.json", "spine/dlc.atlas", "spine/dlc.png"] {
        files.remove(name);
    }
    let mut ids = HashSet::new();
    let mut used = HashSet::new();
    let mut lists: [Vec<Item>; 6] = Default::default();
    let mut shapes = crate::wardrobe::Shapes::new();
    if files.remove("spine/shapes.json") {
        shapes = serde_json::from_slice(&fs::read(dir.join("spine/shapes.json"))?)?;
        let prefix = format!("dlc/{}/", manifest.id);
        for (key, variants) in &shapes {
            if !key.starts_with(&prefix)
                || !variants.contains_key("default")
                || variants.values().any(|shape| !shape.valid())
            {
                return Err(invalid(format!("Invalid DLC geometry: {key}")));
            }
        }
    }
    for (i, category) in CATEGORIES.iter().enumerate() {
        if !manifest.categories.iter().any(|v| v == category) {
            continue;
        }
        let config = format!("configs/{category}.json");
        files.remove(&config);
        lists[i] = serde_json::from_slice(&fs::read(dir.join(config))?)?;
        if lists[i].is_empty() {
            return Err(invalid("Empty DLC category"));
        }
        for item in &lists[i] {
            check_item(item, i, templates, &regions, &shapes)?;
            for part in &item.spine_parts {
                for name in std::iter::once(&part.region).chain(&part.region_cut) {
                    if regions.contains(name) {
                        used.insert(name.clone());
                    }
                }
            }
            if !ids.insert(item.inventory_id.clone()) {
                return Err(invalid("Duplicate inventoryID"));
            }
            let icon = format!("icons/{}.png", item.icon);
            files.remove(&icon);
            png(&dir.join(icon), 1024)?;
        }
    }
    let metadata = metadata(dir, &mut files, &ids)?;
    if !files.is_empty() || used != regions {
        return Err(invalid("Missing or unreferenced DLC files or regions"));
    }
    Ok(Package {
        manifest,
        lists,
        metadata,
        shapes,
        atlas,
    })
}
