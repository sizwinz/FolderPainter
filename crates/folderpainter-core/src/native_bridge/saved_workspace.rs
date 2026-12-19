//! Saved is a projection of the library. Installing a bundled starter pack
//! doesn't make all its artwork personal, and hiding it here must not remove it
//! from the database, the pack browser, History or exports.
use super::{LibraryCollection, NativeBridge};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct StarterMask {
    automatic_rows: HashSet<String>,
    hidden_per_collection: HashMap<String, u32>,
}

impl StarterMask {
    pub fn hides(&self, icon_id: &str) -> bool {
        self.automatic_rows.contains(icon_id)
    }

    /// None means the collection contains *only* redundant pack records.
    /// Keep empty user collections and mixed collections; never infer ownership
    /// from a display name. Actual collection stamps/counts remain untouched.
    pub fn visible_count(&self, collection: &LibraryCollection) -> Option<u32> {
        let hidden = self
            .hidden_per_collection
            .get(&collection.id)
            .copied()
            .unwrap_or(0);
        let visible = collection.icon_count.saturating_sub(hidden);
        (hidden == 0 || visible > 0).then_some(visible)
    }
}

impl NativeBridge {
    pub fn saved_workspace_mask(&self) -> Result<StarterMask, String> {
        let conn = self.store().connect()?;
        let mut stmt = conn
            .prepare(
                "
            SELECT DISTINCT i.id, cm.collection_id
            FROM installed_packs p
            JOIN pack_icons pi ON pi.pack_id = p.pack_id
            JOIN icons i ON i.id = pi.icon_id AND i.provider_id = p.provider_id
            LEFT JOIN collection_memberships cm ON cm.icon_id = i.id
            WHERE p.is_builtin = 1 AND p.source_kind = 'builtin_pack'
              AND pi.detached_by_user = 0 AND i.source_type = 'pack'
              AND i.is_favorite = 0 AND i.pinned_order IS NULL
              AND i.design_json IS NULL
              AND NOT EXISTS (
                SELECT 1 FROM collection_memberships extra WHERE extra.icon_id = i.id
                AND extra.collection_id IS NOT pi.collection_id
              )",
            )
            .map_err(|e| format!("Could not read starter icon ownership: {e}"))?;
        let pairs = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })
            .map_err(|e| format!("Could not list starter icons: {e}"))?;
        let mut mask = StarterMask::default();
        for pair in pairs {
            let (id, collection) = pair.map_err(|e| format!("Could not read starter icon: {e}"))?;
            mask.automatic_rows.insert(id);
            if let Some(collection) = collection {
                *mask.hidden_per_collection.entry(collection).or_default() += 1;
            }
        }
        Ok(mask)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{native_bridge::LibraryQuery, storage::paths::AppPaths};

    #[test]
    fn saved_excludes_only_automatic_starters_without_destroying_anything() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = NativeBridge::open_with_paths(AppPaths::with_roots(
            tmp.path().join("data"),
            tmp.path().join("legacy"),
        ))
        .unwrap();
        bridge.install_builtin("developer-essentials").unwrap();
        let installed = bridge.library(&LibraryQuery::default()).unwrap();
        assert_eq!(installed.len(), 6);
        let starter = bridge.collections().unwrap().pop().unwrap();
        let empty = bridge
            .store()
            .create_collection("My collection", None)
            .unwrap();
        let mask = bridge.saved_workspace_mask().unwrap();
        assert!(installed.iter().all(|icon| mask.hides(&icon.id)));
        assert_eq!(mask.visible_count(&starter), None);
        assert_eq!(mask.visible_count(&empty), Some(0));

        // User actions make those records personal; using a starter pack must
        // not hide a favorite, custom collection, or explicitly saved copy.
        bridge.set_favorite(&installed[0].id, true).unwrap();
        bridge
            .store()
            .add_icons_to_collection(&[installed[1].id.clone()], &empty.id)
            .unwrap();
        let chosen = bridge
            .gallery_item("builtin:developer-essentials", "database")
            .unwrap();
        let saved = bridge.save_gallery_item(&chosen, None).unwrap();
        let mask = bridge.saved_workspace_mask().unwrap();
        assert!(!mask.hides(&saved.id));
        assert!(!mask.hides(&installed[0].id));
        assert!(!mask.hides(&installed[1].id));
        assert_eq!(mask.visible_count(&starter), Some(2));
        assert_eq!(bridge.library(&LibraryQuery::default()).unwrap().len(), 7);
        assert_eq!(bridge.gallery_items(None, "", 0, 24).unwrap().0, 18);
    }
}
