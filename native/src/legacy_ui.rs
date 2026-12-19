//! A legacy icon may provide verified artwork for a new draft, never an
//! updated original. The review owns the exact optional draft shown to the user.
use super::*;
use folderpainter_core::native_bridge::legacy_design::{
    LegacyCopyMode, LegacyDesignAssessment, LegacyDesignReview,
};

pub(super) struct LegacyReview {
    pub name: String,
    pub image: Option<Picture>,
    pub assessment: LegacyDesignAssessment,
    pub draft: Option<LegacyDraft>,
    pub blocker: Option<String>,
}

pub(super) struct LegacyDraft {
    pub options: DesignOptions,
    pub assets: LayerAssets,
    pub mode: LegacyCopyMode,
}

impl LegacyReview {
    pub fn prepared(name: String, review: LegacyDesignReview) -> Result<Self, String> {
        let png = NativeBridge::decode_preview(&review.original_preview_data_url)?;
        let pixels = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .map_err(|_| "The original icon preview could not be opened.")?
            .into_rgba8();
        let provider = review.copy.map(|copy| {
            let mode = copy.mode;
            let (options, _) = copy.into_copy_options();
            let (options, assets) = editable_layers(options)?;
            // The backend compared all ICO frames. Recheck the identical
            // renderer input after the editor promotes old single stickers.
            // Do not lose the original preview if a transformation is unsafe.
            if NativeBridge::preview_design_canvas(&options)? != pixels {
                return Err(
                    "The copy does not match the original after opening its layers.".into(),
                );
            }
            Ok(LegacyDraft {
                options,
                assets,
                mode,
            })
        });
        let (draft, blocker) = match provider {
            Some(Ok(draft)) => (Some(draft), None),
            Some(Err(error)) => (None, Some(error)),
            None => (None, None),
        };
        Ok(Self {
            name,
            image: Some(Picture::rgba(pixels)),
            assessment: review.assessment,
            draft,
            blocker,
        })
    }

    pub fn view_only(
        name: String,
        image: Option<Picture>,
        assessment: LegacyDesignAssessment,
        blocker: Option<String>,
    ) -> Self {
        Self {
            name,
            image,
            assessment,
            draft: None,
            blocker,
        }
    }

    pub fn explanation(&self) -> &'static str {
        match self.draft.as_ref().map(|draft| draft.mode) {
            Some(LegacyCopyMode::EditableLayers) => {
                "All four original icon sizes match. You can edit the layers in a new copy."
            }
            Some(LegacyCopyMode::VisibleLayersOnly) => {
                "All four sizes match. You can edit the visible layers in a copy. The old hidden label stays in the original."
            }
            Some(LegacyCopyMode::FrozenEmbeddedBadge | LegacyCopyMode::FrozenRecoveredBadge) => {
                "All four sizes match. The copy keeps the exact label artwork. You can move, resize or rotate it, but not edit its original letters or font."
            }
            None => {
                "An exact editable copy isn't available. Use the original v0.4.1 editor to change the old layers."
            }
        }
    }
}

pub(super) fn editable_layers(
    mut design: DesignOptions,
) -> Result<(DesignOptions, LayerAssets), String> {
    let layers = NativeBridge::editable_sticker_layers(&design)?;
    if design.sticker_layers.is_some() || !layers.is_empty() {
        design.sticker_layers = Some(layers);
        design.sticker_path = None;
        design.sticker_data_url = None;
        design.selected_emoji = None;
    }
    let assets = LayerAssets::from_design(&design);
    Ok((design, assets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use folderpainter_core::{
        commands::{color_icons::encode_png_data_url, icon_designer::render_designed_icon_bytes},
        native_bridge::legacy_design::{assess_legacy_design, verify_legacy_appearance},
        storage::library::sha256_hex,
    };

    #[test]
    fn opens_exact_recovered_label_as_placed_artwork_not_new_text() {
        let canvas = image::RgbaImage::from_fn(256, 256, |x, y| {
            if (110..146).contains(&x) && (149..159).contains(&y) {
                image::Rgba([12, 110, 219, 255])
            } else {
                image::Rgba([0; 4])
            }
        });
        let options = DesignOptions {
            show_base: false,
            show_cover: false,
            show_sticker: false,
            show_text: true,
            text_overlay_data_url: Some(encode_png_data_url(&canvas).unwrap()),
            ..Default::default()
        };
        let document = r#"{"version":1,"showBase":false,"showCover":false,"showSticker":false,"showText":true,"badgeText":"Archived"}"#;
        let (old, _) = render_designed_icon_bytes(&options).unwrap();
        let original = verify_legacy_appearance(document, &old, &sha256_hex(&old), None).unwrap();
        let view = LegacyReview::prepared("Original".into(), original).unwrap();
        assert!(view.image.is_some());
        assert!(view.explanation().contains("exact label artwork"));
        let copy = view.draft.unwrap();
        assert_eq!(copy.mode, LegacyCopyMode::FrozenRecoveredBadge);
        assert!(copy.assets.label.is_some());
        assert_eq!(
            NativeBridge::preview_design_canvas(&copy.options).unwrap(),
            NativeBridge::preview_design_canvas(&options).unwrap()
        );
        let mut moved = copy.options;
        moved.text_offset_x = Some(22.0);
        assert_ne!(
            NativeBridge::preview_design_canvas(&moved).unwrap(),
            NativeBridge::preview_design_canvas(&options).unwrap()
        );
    }

    #[test]
    fn normalized_raster_sticker_retains_exact_pixels_and_color() {
        let sticker = image::RgbaImage::from_pixel(40, 20, image::Rgba([63, 129, 236, 255]));
        let source = encode_png_data_url(&sticker).unwrap();
        let old = DesignOptions {
            sticker_data_url: Some(source.clone()),
            sticker_offset_y: 10.0,
            ..Default::default()
        };
        let raw = format!(
            r##"{{"version":1,"hue":44.0,"showBase":true,"customStickerDataUrl":"{source}","stickerTintHex":"#FFFFFF"}}"##
        );
        let (ico, _) = render_designed_icon_bytes(&old).unwrap();
        let reviewed = verify_legacy_appearance(&raw, &ico, &sha256_hex(&ico), None).unwrap();
        let view = LegacyReview::prepared("Folder sticker".into(), reviewed).unwrap();
        let copy = view.draft.expect("exact sticker should remain editable");
        assert_eq!(copy.mode, LegacyCopyMode::EditableLayers);
        let layers = copy.options.sticker_layers.as_ref().unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].tint_hex, None);
        assert_eq!(layers[0].offset_y, 10.0);
        assert_eq!(
            NativeBridge::preview_design_canvas(&copy.options).unwrap(),
            NativeBridge::preview_design_canvas(&old).unwrap()
        );
    }

    #[test]
    fn unverified_old_layer_has_only_view_and_original_editor_fallback() {
        let data =
            r#"{"version":1,"showText":true,"badgeText":"Original","badgeFont":"Local Font"}"#;
        let assessment = assess_legacy_design(data, None).unwrap();
        let view = LegacyReview::view_only(
            "Older design".into(),
            None,
            assessment,
            Some("The recorded icon could not be verified.".into()),
        );
        assert!(view.draft.is_none());
        assert!(view.explanation().contains("original v0.4.1 editor"));
        assert!(view.blocker.is_some());
    }
}
