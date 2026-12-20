//! Library organization stays entirely inside the current profile. These
//! commands never remove an ICO that Explorer or History may still use.
use super::{LibraryCollection, LibraryIconView, NativeBridge};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconStamp {
    pub id: String,
    pub name: String,
    asset: String,
}

impl From<&LibraryIconView> for IconStamp {
    fn from(icon: &LibraryIconView) -> Self {
        Self {
            id: icon.id.clone(),
            name: icon.display_name.clone(),
            asset: icon.asset_id.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionStamp {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub count: u32,
    order: i32,
}

impl From<&LibraryCollection> for CollectionStamp {
    fn from(c: &LibraryCollection) -> Self {
        Self {
            id: c.id.clone(),
            name: c.name.clone(),
            description: c.description.clone(),
            count: c.icon_count,
            order: c.sort_order,
        }
    }
}

#[derive(Clone)]
pub enum Edit {
    CreateCollection(String, String),
    RenameCollection(CollectionStamp, String, String),
    DeleteCollection(CollectionStamp),
    ReorderCollections(Vec<CollectionStamp>),
    RenameIcon(IconStamp, String),
    Add {
        icons: Vec<IconStamp>,
        to: CollectionStamp,
    },
    Remove {
        icons: Vec<IconStamp>,
        from: CollectionStamp,
    },
    Move {
        icons: Vec<IconStamp>,
        from: Box<CollectionStamp>,
        to: Box<CollectionStamp>,
    },
    Forget(Vec<IconStamp>),
}

#[derive(Debug)]
pub struct ResultNote {
    pub text: String,
    pub highlight: Option<String>,
}

fn title(value: &str) -> Result<&str, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 || trimmed.chars().any(char::is_control)
    {
        return Err("Enter a name between 1 and 120 characters on one line.".into());
    }
    Ok(trimmed)
}

fn description(value: &str) -> Result<Option<&str>, String> {
    let trimmed = value.trim();
    if trimmed.chars().count() > 600 || trimmed.chars().any(char::is_control) {
        return Err("Use a description under 600 characters on one line.".into());
    }
    Ok((!trimmed.is_empty()).then_some(trimmed))
}

fn simple(text: String) -> ResultNote {
    ResultNote {
        text,
        highlight: None,
    }
}

fn icons(n: usize) -> String {
    format!("{n} icon{}", if n == 1 { "" } else { "s" })
}

impl NativeBridge {
    fn checked_organization_collection(&self, reviewed: &CollectionStamp) -> Result<(), String> {
        let current = self
            .collections()?
            .into_iter()
            .find(|c| c.id == reviewed.id);
        if current.as_ref().map(CollectionStamp::from) != Some(reviewed.clone()) {
            return Err(
                "This collection changed after you selected it. Refresh My Icons and review again."
                    .into(),
            );
        }
        Ok(())
    }

    fn checked_organization_icons(
        &self,
        selected: &[IconStamp],
        in_collection: Option<&str>,
    ) -> Result<Vec<String>, String> {
        if selected.is_empty() || selected.len() > 250 {
            return Err("Select between 1 and 250 icons to organize.".into());
        }
        let mut seen = HashSet::new();
        let mut checked = Vec::with_capacity(selected.len());
        for item in selected {
            if !seen.insert(&item.id) {
                return Err("An icon was selected twice. Please select it again.".into());
            }
            let current = self.library_icon(&item.id)?;
            if &IconStamp::from(&current) != item
                || in_collection.is_some_and(|id| !current.collection_ids.iter().any(|c| c == id))
            {
                return Err(format!(
                    "{} changed after selection. Refresh My Icons before continuing.",
                    item.name
                ));
            }
            checked.push(item.id.clone());
        }
        Ok(checked)
    }

    pub fn organize_library(&self, edit: Edit) -> Result<ResultNote, String> {
        let _guard = self.lock()?;
        let store = self.store();
        Ok(match edit {
            Edit::CreateCollection(name, detail) => {
                let c = store.create_collection(title(&name)?, description(&detail)?)?;
                ResultNote {
                    text: format!("Created {}.", c.name),
                    highlight: Some(c.id),
                }
            }
            Edit::RenameCollection(collection, name, detail) => {
                self.checked_organization_collection(&collection)?;
                let name = title(&name)?;
                store.update_collection(&collection.id, name, description(&detail)?)?;
                ResultNote {
                    text: format!("Updated {name}."),
                    highlight: Some(collection.id),
                }
            }
            Edit::DeleteCollection(collection) => {
                self.checked_organization_collection(&collection)?;
                store.delete_collection(&collection.id)?;
                simple(format!(
                    "Removed the {} collection. Its icons are still in My Icons.",
                    collection.name
                ))
            }
            Edit::ReorderCollections(ordered) => {
                let current = self
                    .collections()?
                    .iter()
                    .map(CollectionStamp::from)
                    .collect::<Vec<_>>();
                let unique = ordered
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect::<HashSet<_>>();
                if current.len() != ordered.len()
                    || unique.len() != ordered.len()
                    || !ordered.iter().all(|c| current.contains(c))
                {
                    return Err("Collections changed. Refresh before reordering.".into());
                }
                store
                    .reorder_collections(&ordered.into_iter().map(|c| c.id).collect::<Vec<_>>())?;
                simple("Updated collection order.".into())
            }
            Edit::RenameIcon(icon, name) => {
                self.checked_organization_icons(std::slice::from_ref(&icon), None)?;
                let name = title(&name)?;
                store.rename_library_icon(&icon.id, name)?;
                simple(format!("Renamed to {name}."))
            }
            Edit::Add {
                icons: selected,
                to,
            } => {
                self.checked_organization_collection(&to)?;
                let n = store.add_icons_to_collection(
                    &self.checked_organization_icons(&selected, None)?,
                    &to.id,
                )?;
                simple(format!("Added {} to {}.", icons(n), to.name))
            }
            Edit::Remove {
                icons: selected,
                from,
            } => {
                self.checked_organization_collection(&from)?;
                let n = store.remove_icons_from_collection(
                    &self.checked_organization_icons(&selected, Some(&from.id))?,
                    &from.id,
                )?;
                simple(format!(
                    "Removed {} from {}. They are still in My Icons.",
                    icons(n),
                    from.name
                ))
            }
            Edit::Move {
                icons: selected,
                from,
                to,
            } => {
                if from.id == to.id {
                    return Err("Choose another collection to move these icons.".into());
                }
                self.checked_organization_collection(&from)?;
                self.checked_organization_collection(&to)?;
                let ids = self.checked_organization_icons(&selected, Some(&from.id))?;
                store.move_icons_between_collections(&ids, &from.id, &to.id)?;
                simple(format!(
                    "Moved {} from {} to {}.",
                    icons(ids.len()),
                    from.name,
                    to.name
                ))
            }
            Edit::Forget(selected) => {
                let ids = self.checked_organization_icons(&selected, None)?;
                store.delete_library_icons(&ids, false)?;
                simple(format!(
                    "Removed {} from My Icons. Icon files were kept.",
                    icons(ids.len())
                ))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::paths::AppPaths;
    #[test]
    fn organize_without_changing_icon_assets_and_reject_stale_selection() {
        let temp = tempfile::tempdir().unwrap();
        let b = NativeBridge::open_with_paths(AppPaths::with_roots(
            temp.path().join("data"),
            temp.path().join("legacy"),
        ))
        .unwrap();
        b.organize_library(Edit::CreateCollection("First".into(), "Notes".into()))
            .unwrap();
        b.organize_library(Edit::CreateCollection("Second".into(), String::new()))
            .unwrap();
        let first = b.collections().unwrap()[0].clone();
        let ico = b.save_design(&Default::default()).unwrap();
        let stamp = IconStamp::from(&ico);
        let before = std::fs::read(&ico.file_path).unwrap();
        b.organize_library(Edit::Add {
            icons: vec![stamp.clone()],
            to: CollectionStamp::from(&first),
        })
        .unwrap();
        assert!(
            b.organize_library(Edit::DeleteCollection(CollectionStamp::from(&first)))
                .unwrap_err()
                .contains("changed")
        );
        let updated = b.collections().unwrap();
        b.organize_library(Edit::Move {
            icons: vec![stamp.clone()],
            from: Box::new(CollectionStamp::from(&updated[0])),
            to: Box::new(CollectionStamp::from(&updated[1])),
        })
        .unwrap();
        assert_eq!(
            b.library_icon(&ico.id).unwrap().collection_ids,
            vec![updated[1].id.clone()]
        );
        b.organize_library(Edit::RenameIcon(stamp.clone(), "New name".into()))
            .unwrap();
        assert!(
            b.organize_library(Edit::Forget(vec![stamp]))
                .unwrap_err()
                .contains("changed")
        );
        let fresh = b.library_icon(&ico.id).unwrap();
        b.organize_library(Edit::Forget(vec![IconStamp::from(&fresh)]))
            .unwrap();
        assert!(b.library_icon(&ico.id).is_err());
        assert_eq!(std::fs::read(&ico.file_path).unwrap(), before);
    }
    #[test]
    fn saved_icon_action_scopes_preserve_painted_folder_and_undo() {
        let temp = tempfile::tempdir().unwrap();
        let b = NativeBridge::open_with_paths(AppPaths::with_roots(
            temp.path().join("data"),
            temp.path().join("legacy"),
        ))
        .unwrap();
        let folder = temp.path().join("painted");
        std::fs::create_dir(&folder).unwrap();
        let icon = b.save_design(&Default::default()).unwrap();
        let stamp = IconStamp::from(&icon);
        for name in ["Games", "Projects"] {
            b.organize_library(Edit::CreateCollection(name.into(), String::new()))
                .unwrap();
        }
        for c in b.collections().unwrap() {
            b.organize_library(Edit::Add {
                icons: vec![stamp.clone()],
                to: CollectionStamp::from(&c),
            })
            .unwrap();
        }
        let op = b.apply_library(&folder, &icon.id, false, true).unwrap();
        assert_eq!(op.status, "completed");
        let ini = std::fs::read(folder.join("desktop.ini")).unwrap();
        let file = std::fs::read(&icon.file_path).unwrap();
        b.set_favorite(&icon.id, true).unwrap();
        b.set_favorite(&icon.id, false).unwrap();
        let live = b.library_icon(&icon.id).unwrap();
        assert!(!live.is_favorite);
        assert_eq!(live.collection_ids.len(), 2);
        let collections = b.collections().unwrap();
        b.organize_library(Edit::Remove {
            icons: vec![stamp.clone()],
            from: CollectionStamp::from(&collections[0]),
        })
        .unwrap();
        assert_eq!(
            b.library_icon(&icon.id).unwrap().collection_ids,
            vec![collections[1].id.clone()]
        );
        b.organize_library(Edit::RenameIcon(stamp, "Personal design".into()))
            .unwrap();
        let renamed = b.library_icon(&icon.id).unwrap();
        assert_eq!(renamed.display_name, "Personal design");
        b.organize_library(Edit::Forget(vec![IconStamp::from(&renamed)]))
            .unwrap();
        assert!(b.library_icon(&icon.id).is_err());
        assert_eq!(std::fs::read(folder.join("desktop.ini")).unwrap(), ini);
        assert_eq!(std::fs::read(icon.file_path).unwrap(), file);
        assert_eq!(b.undo(Some(&op.operation_id)).unwrap().status, "completed");
    }
}
