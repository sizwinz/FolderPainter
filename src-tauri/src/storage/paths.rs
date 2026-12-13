use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_root: PathBuf,
    pub legacy_root: PathBuf,
}

impl AppPaths {
    pub fn default_local() -> Result<Self, String> {
        let local = dirs::data_local_dir()
            .ok_or_else(|| "Could not locate LocalAppData directory".to_string())?;
        Ok(Self {
            data_root: local.join("com.folderpainter.app"),
            legacy_root: local.join("FolderPainter"),
        })
    }

    pub fn with_roots(data_root: PathBuf, legacy_root: PathBuf) -> Self {
        Self {
            data_root,
            legacy_root,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_root.join("folderpainter.db")
    }

    pub fn icons_dir(&self) -> PathBuf {
        self.data_root.join("icons")
    }

    pub fn custom_icons_dir(&self) -> PathBuf {
        self.data_root.join("custom_icons")
    }

    pub fn designed_icons_dir(&self) -> PathBuf {
        self.data_root.join("designed_icons")
    }

    pub fn design_assets_dir(&self) -> PathBuf {
        self.data_root.join("design_assets")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.data_root.join("cache")
    }

    pub fn community_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("community_packs")
    }

    pub fn gallery_icons_cache_dir(&self) -> PathBuf {
        self.cache_dir().join("gallery_icons")
    }

    pub fn legacy_downloaded_gallery_dir(&self) -> PathBuf {
        self.data_root.join("downloaded_gallery_icons")
    }

    pub fn context_menu_dir(&self) -> PathBuf {
        self.data_root.join("context_menu")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.data_root.join("backups")
    }

    pub fn legacy_history_file(&self) -> PathBuf {
        self.legacy_root.join("history.json")
    }

    pub fn local_history_file(&self) -> PathBuf {
        self.data_root.join("history.json")
    }

    pub fn library_assets_dir(&self) -> PathBuf {
        self.data_root.join("library_assets")
    }

    pub fn legacy_icons_dir(&self) -> PathBuf {
        self.legacy_root.join("icons")
    }

    pub fn legacy_custom_icons_dir(&self) -> PathBuf {
        self.legacy_root.join("custom_icons")
    }

    pub fn ensure_layout(&self) -> Result<(), String> {
        for dir in [
            &self.data_root,
            &self.icons_dir(),
            &self.custom_icons_dir(),
            &self.designed_icons_dir(),
            &self.design_assets_dir(),
            &self.library_assets_dir(),
            &self.cache_dir(),
            &self.context_menu_dir(),
            &self.backups_dir(),
        ] {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("Failed to create directory {}: {}", dir.display(), e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::AppPaths;
    use tempfile::tempdir;

    #[test]
    fn test_separated_app_paths_preserve_legacy_root() {
        let tmp = tempdir().unwrap();
        let data_root = tmp.path().join("com.folderpainter.app");
        let legacy_root = tmp.path().join("FolderPainter");
        std::fs::create_dir_all(legacy_root.join("icons")).unwrap();
        std::fs::write(legacy_root.join("icons").join("keep.ico"), b"ico").unwrap();

        let paths = AppPaths::with_roots(data_root.clone(), legacy_root.clone());
        paths.ensure_layout().expect("ensure_layout failed");

        assert_eq!(paths.db_path(), data_root.join("folderpainter.db"));
        assert_eq!(paths.icons_dir(), data_root.join("icons"));
        assert_eq!(paths.custom_icons_dir(), data_root.join("custom_icons"));
        assert_eq!(paths.designed_icons_dir(), data_root.join("designed_icons"));
        assert_eq!(paths.design_assets_dir(), data_root.join("design_assets"));
        assert_eq!(paths.cache_dir(), data_root.join("cache"));
        assert_eq!(paths.context_menu_dir(), data_root.join("context_menu"));
        assert_eq!(paths.backups_dir(), data_root.join("backups"));
        assert!(paths.icons_dir().is_dir());
        assert!(paths.backups_dir().is_dir());
        assert!(legacy_root.join("icons").join("keep.ico").exists());
    }
}
