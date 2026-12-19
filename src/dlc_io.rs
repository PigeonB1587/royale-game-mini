//! Package operations run on the startup or GUI job worker. Only a fully
//! checked directory is published; a failed import never replaces an install.
use crate::{assets, dlc::*, wardrobe::Item};
use std::{
    collections::HashSet,
    fs,
    io::{self, Error, Result},
    path::{Path, PathBuf},
};
mod extract;
#[cfg(test)]
mod tests;
mod validate;

const MAX_FILES: usize = 4096;
const MAX_BYTES: u64 = 192 << 20;

pub(crate) enum Change {
    Import(PathBuf),
    Remove(String),
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(io::ErrorKind::InvalidData, message.into())
}

fn main_lists() -> Result<[Vec<Item>; 6]> {
    let mut lists: [Vec<Item>; 6] = Default::default();
    for (list, category) in lists.iter_mut().zip(CATEGORIES) {
        *list = assets::read_config(category).map_err(invalid)?;
    }
    Ok(lists)
}

fn main_ids() -> Result<HashSet<String>> {
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(rename = "inventoryID")]
        id: Option<String>,
    }
    let mut ids = HashSet::new();
    for name in CATEGORIES
        .into_iter()
        .chain(["characters", "weapons", "pets", "emotes", "boothbg"])
    {
        let rows: Vec<Row> = assets::read_config(name).map_err(invalid)?;
        ids.extend(rows.into_iter().filter_map(|r| r.id));
    }
    Ok(ids)
}

fn check_root(root: &Path) -> Result<()> {
    if !root.symlink_metadata()?.is_dir() {
        return Err(invalid("DLC must be a directory, not a link"));
    }
    Ok(())
}

pub(crate) fn load() -> Result<Cosmetics> {
    let mut result = Cosmetics {
        lists: main_lists()?,
        library: Library::default(),
        atlases: vec![],
    };
    let root = Path::new(ROOT);
    if let Err(error) = discover(root, &mut result) {
        result.library.errors.push(error.to_string());
    }
    for error in &result.library.errors {
        tracing::warn!("DLC: {error}");
    }
    Ok(result)
}

fn discover(root: &Path, result: &mut Cosmetics) -> Result<()> {
    if !root.try_exists()? {
        return Ok(());
    }
    check_root(root)?;
    let templates = validate::Templates::new(&result.lists);
    let mut seen = main_ids()?;
    for path in packages(root)? {
        match validate::read(&path, &templates) {
            Ok(package) if path.ends_with(&package.manifest.id) => {
                result.append(package, &mut seen)
            }
            Ok(_) => result
                .library
                .errors
                .push(format!("{}: ID mismatch", path.display())),
            Err(e) => result
                .library
                .errors
                .push(format!("{}: {e}", path.display())),
        }
    }
    Ok(())
}

fn packages(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && valid_id(&entry.file_name().to_string_lossy()) {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

pub(crate) fn change(change: Change) -> Result<()> {
    let root = Path::new(ROOT);
    fs::create_dir_all(root)?;
    check_root(root)?;
    let templates = validate::Templates::new(&main_lists()?);
    match change {
        Change::Import(zip) => install(root, &zip, &templates),
        Change::Remove(id) => remove(root, &id, &templates),
    }
}

struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0)
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!("Cleaning {}: {e}", self.0.display());
        }
    }
}

fn install(root: &Path, zip: &Path, templates: &validate::Templates) -> Result<()> {
    let dir = root.join(format!(".import-{}", crate::persistence::new_id()));
    fs::create_dir(&dir)?;
    let stage = Stage(dir);
    extract::unpack(zip, &stage.0)?;
    let children = fs::read_dir(&stage.0)?.collect::<Result<Vec<_>>>()?;
    let payload = match children.as_slice() {
        [one] if one.file_type()?.is_dir() => one.path(),
        _ => stage.0.clone(),
    };
    let package = validate::read(&payload, templates)?;
    let dest = root.join(&package.manifest.id);
    if dest.try_exists()? || dest.is_symlink() {
        return Err(Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already installed", dest.display()),
        ));
    }
    let mut owned = main_ids()?;
    for path in packages(root)? {
        if let Ok(existing) = validate::read(&path, templates)
            && path.ends_with(&existing.manifest.id)
        {
            owned.extend(existing.lists.into_iter().flatten().map(|i| i.inventory_id));
        }
    }
    if package
        .lists
        .iter()
        .flatten()
        .any(|item| owned.contains(&item.inventory_id))
    {
        prune::duplicates(&payload, &package, &owned)?;
        validate::read(&payload, templates)?;
    }
    fs::rename(payload, dest)
}

mod prune;

fn remove(root: &Path, id: &str, templates: &validate::Templates) -> Result<()> {
    if !valid_id(id) {
        return Err(invalid("Invalid DLC ID"));
    }
    let dir = root.join(id);
    if !dir.symlink_metadata()?.is_dir() || validate::read(&dir, templates)?.manifest.id != id {
        return Err(invalid("DLC directory mismatch"));
    }
    let trash = root.join(format!(".removed-{}", crate::persistence::new_id()));
    fs::rename(dir, &trash)?;
    drop(Stage(trash));
    Ok(())
}
