//! Build on the loading worker. Atlas callbacks register paths only; GPU
//! textures are created by the renderer when a cosmetic becomes visible.
use super::*;

pub(crate) struct Catalog {
    pub(super) items: Arc<[Vec<Item>; 5]>,
    pub(super) equipment_catalog: Arc<equipment::Catalog>,
    pub(super) library: Arc<crate::dlc::Library>,
    pub(super) dlc_atlases: Arc<Vec<Atlas>>,
}

impl Catalog {
    pub(crate) fn load() -> Result<Self, String> {
        let resources = crate::dlc_io::load().map_err(|e| format!("DLC: {e}"))?;
        let [neck, clothes, glasses, hats, beards, umbrellas] = resources.lists;
        let items = [neck, clothes, glasses, hats, beards];
        if items
            .iter()
            .any(|list| list.is_empty() || !list[0].spine_parts.is_empty())
        {
            return Err("Every wardrobe category must start with an empty item".into());
        }
        let mut atlases = Vec::new();
        for (package, text) in resources.library.installed.iter().zip(resources.atlases) {
            let dir = format!("{}/{}/spine", crate::dlc::ROOT, package.manifest.id);
            atlases.push(Atlas::new(text.as_bytes(), &dir).map_err(|e| format!("{dir}: {e:?}"))?);
        }
        Ok(Self {
            items: Arc::new(items),
            equipment_catalog: Arc::new(equipment::Catalog::with_umbrellas(umbrellas)?),
            library: Arc::new(resources.library),
            dlc_atlases: Arc::new(atlases),
        })
    }
}

impl Wardrobe {
    // Never carry positional indices across installs. Removing a package
    // clears only the missing pieces from the live scene, not project files.
    pub(crate) fn refreshed(&self, catalog: &Catalog) -> Self {
        let mut next = self.fork();
        next.items = catalog.items.clone();
        next.equipment_catalog = catalog.equipment_catalog.clone();
        next.library = catalog.library.clone();
        next.dlc_atlases = catalog.dlc_atlases.clone();
        for (i, selected) in next.selected.iter_mut().enumerate() {
            let id = &self.items[i][*selected].inventory_id;
            *selected = next.items[i]
                .iter()
                .position(|item| &item.inventory_id == id)
                .unwrap_or(0);
        }
        if next.equipment.umbrella.as_ref().is_some_and(|id| {
            !next
                .equipment_catalog
                .umbrellas
                .iter()
                .any(|u| &u.inventory_id == id)
        }) {
            next.equipment.umbrella = None;
            next.equipment_catalog
                .initialize_loadout(&mut next.equipment);
        }
        next
    }
}
