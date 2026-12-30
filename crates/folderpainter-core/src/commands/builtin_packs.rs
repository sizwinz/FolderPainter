use crate::commands::color_icons::{
    encode_multi_res_ico, encode_png_data_url, tint_windows_folder,
};
use crate::commands::packs::{
    PACK_FORMAT_VERSION, PackAuthor, PackCollectionSpec, PackIconEntry, PackLicense, PackManifest,
};
use crate::storage::library::sha256_hex;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::sync::OnceLock;
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinPackSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author_name: String,
    pub license_id: String,
    pub attribution: String,
    pub tags: Vec<String>,
    pub icon_count: usize,
    pub preview_data_url: String,
    pub installed_version: Option<String>,
    pub update_available: bool,
}

#[derive(Clone, Copy)]
enum GlyphOp {
    Segment(f32, f32, f32, f32),
    Rect(f32, f32, f32, f32, f32),
    Circle(f32, f32, f32),
    Dot(f32, f32, f32),
    Ellipse(f32, f32, f32, f32, bool),
}

struct BuiltinIconTemplate {
    id: &'static str,
    name: &'static str,
    hue: f32,
    sat: f32,
    lit: f32,
    tags: &'static [&'static str],
    ops: &'static [GlyphOp],
}

struct BuiltinLicenseMeta {
    author_name: &'static str,
    author_url: Option<&'static str>,
    license_id: &'static str,
    pack_attribution: &'static str,
    icon_attribution: &'static str,
    license_text: &'static str,
}

struct BuiltinPackTemplate {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    version: &'static str,
    collection_id: &'static str,
    collection_name: &'static str,
    tags: &'static [&'static str],
    meta: &'static BuiltinLicenseMeta,
    icons: &'static [BuiltinIconTemplate],
}

pub const BUILTIN_DUAL_LICENSE_TEXT: &str = "\
FolderPainter Built-In Clean-Room Packs License Notice

1. Clean-Room 3D Folder Artwork & Pack Packaging
Copyright (c) FolderPainter Contributors
Licensed under the MIT License:
Permission is hereby granted, free of charge, to any person obtaining a copy of this artwork
and associated files, to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the artwork under the terms of the MIT License, without warranty of any kind.

2. Embedded Front-Pocket Vector Symbol Geometry (Lucide / Feather)
Symbol paths rendered on the folder front pocket follow standard 24x24 Lucide vector primitives:
Copyright (c) 2026 Lucide Icons and Contributors (ISC License)
Copyright (c) 2013-present Cole Bemis (MIT License for Feather-derived icons)

Permission to use, copy, modify, and/or distribute this software/artwork for any purpose with or
without fee is hereby granted, provided that the above copyright notice and this permission
notice appear in all copies.

NO WARRANTY IS PROVIDED FOR ANY PURPOSE.
";

pub const BUILTIN_PASTELLE_MIT_LICENSE_TEXT: &str = "\
FolderPainter Built-In Starter Pack License Notice (Pastelle Folders)

Clean-Room 3D Folder Artwork & Pack Packaging
Copyright (c) FolderPainter Contributors
Palette curation contributed via Issue #17 by Zacchino

Licensed under the MIT License:
Permission is hereby granted, free of charge, to any person obtaining a copy of this artwork
and associated files, to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the artwork under the terms of the MIT License, without warranty of any kind.

NO WARRANTY IS PROVIDED FOR ANY PURPOSE.
";

const DUAL_LICENSE_META: BuiltinLicenseMeta = BuiltinLicenseMeta {
    author_name: "FolderPainter",
    author_url: Some("https://github.com/sizwinz/FolderPainter"),
    license_id: "MIT AND ISC",
    pack_attribution: "Folder Base: FolderPainter (MIT) | Symbol Geometry: Lucide/Feather (ISC/MIT)",
    icon_attribution: "3D Folder Base: FolderPainter (MIT); Glyph Path: Lucide/Feather (ISC/MIT)",
    license_text: BUILTIN_DUAL_LICENSE_TEXT,
};

const PASTELLE_LICENSE_META: BuiltinLicenseMeta = BuiltinLicenseMeta {
    author_name: "Zacchino",
    author_url: None,
    license_id: "MIT",
    pack_attribution: "Folder Base: FolderPainter (MIT) | Pastelle Palette: Zacchino (MIT)",
    icon_attribution: "3D Folder Base: FolderPainter (MIT); Pastelle Palette: Zacchino (MIT)",
    license_text: BUILTIN_PASTELLE_MIT_LICENSE_TEXT,
};

const BUILTIN_PACK_TEMPLATES: &[BuiltinPackTemplate] = &[
    BuiltinPackTemplate {
        id: "pastelle-folders",
        name: "Pastelle Folders",
        description: "Ten soft pastel 3D folders designed for both light and dark themes (palette contributed by Zacchino).",
        version: "1.0.0",
        collection_id: "pastelle-folders",
        collection_name: "Pastelle Folders",
        tags: &["pastel", "colors", "minimal", "light-dark"],
        meta: &PASTELLE_LICENSE_META,
        icons: &[
            BuiltinIconTemplate {
                id: "raven",
                name: "Raven",
                hue: 212.6087,
                sat: 0.2091,
                lit: 0.5686,
                tags: &["blue", "gray", "slate", "neutral"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "silver",
                name: "Silver",
                hue: 208.3333,
                sat: 0.3529,
                lit: 0.8000,
                tags: &["gray", "silver", "light", "neutral"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "coral",
                name: "Coral",
                hue: 355.3846,
                sat: 0.6364,
                lit: 0.7196,
                tags: &["red", "coral", "pink", "warm"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "mocha",
                name: "Mocha",
                hue: 1.5789,
                sat: 0.2405,
                lit: 0.6902,
                tags: &["brown", "mocha", "neutral", "warm"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "blush",
                name: "Blush",
                hue: 334.6988,
                sat: 0.6241,
                lit: 0.7392,
                tags: &["pink", "blush", "rose", "warm"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "aqua",
                name: "Aqua",
                hue: 174.8837,
                sat: 0.7207,
                lit: 0.6490,
                tags: &["aqua", "mint", "teal", "cool"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "peach",
                name: "Peach",
                hue: 19.6721,
                sat: 1.0000,
                lit: 0.7608,
                tags: &["orange", "peach", "warm"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "azure",
                name: "Azure",
                hue: 212.126,
                sat: 1.0000,
                lit: 0.7510,
                tags: &["blue", "azure", "sky", "cool"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "violet",
                name: "Violet",
                hue: 233.2584,
                sat: 0.7607,
                lit: 0.7706,
                tags: &["purple", "violet", "indigo", "cool"],
                ops: &[],
            },
            BuiltinIconTemplate {
                id: "cyan",
                name: "Cyan",
                hue: 197.0769,
                sat: 0.9155,
                lit: 0.7216,
                tags: &["cyan", "sky", "blue", "cool"],
                ops: &[],
            },
        ],
    },
    BuiltinPackTemplate {
        id: "developer-essentials",
        name: "Developer Workspaces",
        description: "Clean-room 3D folders tailored for codebases, terminals, databases, Git branches, APIs, and builds.",
        version: "1.0.0",
        collection_id: "dev-essentials",
        collection_name: "Developer Workspaces",
        tags: &["developer", "code", "git", "database"],
        meta: &DUAL_LICENSE_META,
        icons: &[
            BuiltinIconTemplate {
                id: "terminal",
                name: "Terminal & Scripts",
                hue: 208.0,
                sat: 0.79,
                lit: 0.50,
                tags: &["cli", "shell", "terminal"],
                ops: &[
                    GlyphOp::Segment(4.0, 17.0, 10.0, 11.0),
                    GlyphOp::Segment(4.0, 5.0, 10.0, 11.0),
                    GlyphOp::Segment(12.0, 19.0, 20.0, 19.0),
                ],
            },
            BuiltinIconTemplate {
                id: "source-code",
                name: "Source Code",
                hue: 232.0,
                sat: 0.52,
                lit: 0.45,
                tags: &["code", "src", "repo"],
                ops: &[
                    GlyphOp::Segment(8.0, 6.0, 2.0, 12.0),
                    GlyphOp::Segment(2.0, 12.0, 8.0, 18.0),
                    GlyphOp::Segment(16.0, 18.0, 22.0, 12.0),
                    GlyphOp::Segment(22.0, 12.0, 16.0, 6.0),
                ],
            },
            BuiltinIconTemplate {
                id: "database",
                name: "Databases & Data",
                hue: 174.0,
                sat: 0.90,
                lit: 0.30,
                tags: &["sql", "sqlite", "data"],
                ops: &[
                    GlyphOp::Ellipse(12.0, 5.5, 8.5, 3.0, false),
                    GlyphOp::Ellipse(12.0, 12.0, 8.5, 3.0, true),
                    GlyphOp::Ellipse(12.0, 18.5, 8.5, 3.0, true),
                    GlyphOp::Segment(3.5, 5.5, 3.5, 18.5),
                    GlyphOp::Segment(20.5, 5.5, 20.5, 18.5),
                ],
            },
            BuiltinIconTemplate {
                id: "git-branch",
                name: "Git Repositories",
                hue: 356.0,
                sat: 0.78,
                lit: 0.52,
                tags: &["git", "branch", "vcs"],
                ops: &[
                    GlyphOp::Segment(6.0, 3.0, 6.0, 15.0),
                    GlyphOp::Segment(18.0, 9.0, 14.0, 13.0),
                    GlyphOp::Segment(14.0, 13.0, 6.0, 15.0),
                    GlyphOp::Circle(18.0, 6.0, 3.0),
                    GlyphOp::Circle(6.0, 18.0, 3.0),
                ],
            },
            BuiltinIconTemplate {
                id: "hardware-cpu",
                name: "Builds & Toolchains",
                hue: 205.0,
                sat: 0.22,
                lit: 0.42,
                tags: &["build", "hardware", "compiler"],
                ops: &[
                    GlyphOp::Rect(4.5, 4.5, 15.0, 15.0, 2.0),
                    GlyphOp::Rect(8.5, 8.5, 7.0, 7.0, 1.0),
                    GlyphOp::Segment(9.0, 2.0, 9.0, 4.5),
                    GlyphOp::Segment(15.0, 2.0, 15.0, 4.5),
                    GlyphOp::Segment(9.0, 19.5, 9.0, 22.0),
                    GlyphOp::Segment(15.0, 19.5, 15.0, 22.0),
                    GlyphOp::Segment(2.0, 9.0, 4.5, 9.0),
                    GlyphOp::Segment(2.0, 15.0, 4.5, 15.0),
                    GlyphOp::Segment(19.5, 9.0, 22.0, 9.0),
                    GlyphOp::Segment(19.5, 15.0, 22.0, 15.0),
                ],
            },
            BuiltinIconTemplate {
                id: "server-cloud",
                name: "Servers & Services",
                hue: 199.0,
                sat: 0.92,
                lit: 0.44,
                tags: &["server", "api", "backend"],
                ops: &[
                    GlyphOp::Rect(2.5, 3.0, 19.0, 7.5, 2.0),
                    GlyphOp::Rect(2.5, 13.5, 19.0, 7.5, 2.0),
                    GlyphOp::Dot(6.5, 6.75, 1.0),
                    GlyphOp::Dot(6.5, 17.25, 1.0),
                    GlyphOp::Segment(11.0, 6.75, 17.5, 6.75),
                    GlyphOp::Segment(11.0, 17.25, 17.5, 17.25),
                ],
            },
        ],
    },
    BuiltinPackTemplate {
        id: "creative-media",
        name: "Creative & Media",
        description: "Organized workspace folders for photography, audio sessions, video cuts, 3D layers, design, and games.",
        version: "1.0.0",
        collection_id: "creative-media",
        collection_name: "Creative & Media",
        tags: &["media", "design", "audio", "video"],
        meta: &DUAL_LICENSE_META,
        icons: &[
            BuiltinIconTemplate {
                id: "camera-photos",
                name: "Photos & Stills",
                hue: 199.0,
                sat: 0.88,
                lit: 0.46,
                tags: &["photos", "camera", "raw"],
                ops: &[
                    GlyphOp::Rect(2.5, 6.5, 19.0, 13.5, 2.5),
                    GlyphOp::Segment(7.5, 6.5, 9.5, 3.5),
                    GlyphOp::Segment(9.5, 3.5, 14.5, 3.5),
                    GlyphOp::Segment(14.5, 3.5, 16.5, 6.5),
                    GlyphOp::Circle(12.0, 13.2, 3.3),
                ],
            },
            BuiltinIconTemplate {
                id: "music-audio",
                name: "Music & Audio",
                hue: 287.0,
                sat: 0.65,
                lit: 0.42,
                tags: &["music", "audio", "stems"],
                ops: &[
                    GlyphOp::Segment(9.0, 18.0, 9.0, 5.0),
                    GlyphOp::Segment(20.0, 16.0, 20.0, 3.0),
                    GlyphOp::Segment(9.0, 5.0, 20.0, 3.0),
                    GlyphOp::Circle(6.2, 18.0, 2.8),
                    GlyphOp::Circle(17.2, 16.0, 2.8),
                ],
            },
            BuiltinIconTemplate {
                id: "video-film",
                name: "Video & Film",
                hue: 338.0,
                sat: 0.78,
                lit: 0.47,
                tags: &["video", "film", "renders"],
                ops: &[
                    GlyphOp::Rect(3.0, 3.0, 18.0, 18.0, 2.0),
                    GlyphOp::Segment(7.0, 3.0, 7.0, 21.0),
                    GlyphOp::Segment(17.0, 3.0, 17.0, 21.0),
                    GlyphOp::Segment(3.0, 12.0, 21.0, 12.0),
                    GlyphOp::Segment(3.0, 7.5, 7.0, 7.5),
                    GlyphOp::Segment(3.0, 16.5, 7.0, 16.5),
                    GlyphOp::Segment(17.0, 7.5, 21.0, 7.5),
                    GlyphOp::Segment(17.0, 16.5, 21.0, 16.5),
                ],
            },
            BuiltinIconTemplate {
                id: "layers-3d",
                name: "3D & Layers",
                hue: 33.0,
                sat: 0.96,
                lit: 0.49,
                tags: &["3d", "layers", "scenes"],
                ops: &[
                    GlyphOp::Segment(12.0, 2.5, 21.5, 7.5),
                    GlyphOp::Segment(21.5, 7.5, 12.0, 12.5),
                    GlyphOp::Segment(12.0, 12.5, 2.5, 7.5),
                    GlyphOp::Segment(2.5, 7.5, 12.0, 2.5),
                    GlyphOp::Segment(2.5, 12.0, 12.0, 17.0),
                    GlyphOp::Segment(12.0, 17.0, 21.5, 12.0),
                    GlyphOp::Segment(2.5, 16.5, 12.0, 21.5),
                    GlyphOp::Segment(12.0, 21.5, 21.5, 16.5),
                ],
            },
            BuiltinIconTemplate {
                id: "design-compass",
                name: "Design & Explore",
                hue: 264.0,
                sat: 0.62,
                lit: 0.46,
                tags: &["design", "assets", "ui"],
                ops: &[
                    GlyphOp::Circle(12.0, 12.0, 9.5),
                    GlyphOp::Segment(16.2, 7.8, 14.0, 14.0),
                    GlyphOp::Segment(14.0, 14.0, 7.8, 16.2),
                    GlyphOp::Segment(7.8, 16.2, 10.0, 10.0),
                    GlyphOp::Segment(10.0, 10.0, 16.2, 7.8),
                ],
            },
            BuiltinIconTemplate {
                id: "games-play",
                name: "Games & Interactive",
                hue: 123.0,
                sat: 0.48,
                lit: 0.43,
                tags: &["games", "mods", "builds"],
                ops: &[
                    GlyphOp::Rect(2.5, 6.0, 19.0, 12.0, 4.5),
                    GlyphOp::Segment(6.0, 12.0, 10.0, 12.0),
                    GlyphOp::Segment(8.0, 10.0, 8.0, 14.0),
                    GlyphOp::Dot(15.0, 13.0, 1.1),
                    GlyphOp::Dot(17.8, 10.5, 1.1),
                ],
            },
        ],
    },
    BuiltinPackTemplate {
        id: "personal-workspace",
        name: "Workspace & Security",
        description: "Everyday document, work briefcase, backup archive, encrypted vault, tooling, and starred folder sets.",
        version: "1.0.0",
        collection_id: "personal-workspace",
        collection_name: "Workspace & Security",
        tags: &["documents", "archive", "security", "work"],
        meta: &DUAL_LICENSE_META,
        icons: &[
            BuiltinIconTemplate {
                id: "documents-notes",
                name: "Documents & Notes",
                hue: 145.0,
                sat: 0.50,
                lit: 0.40,
                tags: &["docs", "notes", "pdf"],
                ops: &[
                    GlyphOp::Rect(4.5, 2.5, 15.0, 19.0, 2.0),
                    GlyphOp::Segment(8.5, 8.0, 15.5, 8.0),
                    GlyphOp::Segment(8.5, 12.0, 15.5, 12.0),
                    GlyphOp::Segment(8.5, 16.0, 13.0, 16.0),
                ],
            },
            BuiltinIconTemplate {
                id: "work-briefcase",
                name: "Work & Clients",
                hue: 24.0,
                sat: 0.36,
                lit: 0.42,
                tags: &["work", "finance", "clients"],
                ops: &[
                    GlyphOp::Rect(2.5, 7.0, 19.0, 13.5, 2.0),
                    GlyphOp::Segment(8.5, 7.0, 8.5, 3.8),
                    GlyphOp::Segment(8.5, 3.8, 15.5, 3.8),
                    GlyphOp::Segment(15.5, 3.8, 15.5, 7.0),
                    GlyphOp::Segment(2.5, 13.0, 21.5, 13.0),
                ],
            },
            BuiltinIconTemplate {
                id: "archive-backup",
                name: "Archives & Backups",
                hue: 210.0,
                sat: 0.14,
                lit: 0.27,
                tags: &["archive", "backup", "zip"],
                ops: &[
                    GlyphOp::Rect(2.5, 3.5, 19.0, 4.5, 1.2),
                    GlyphOp::Rect(4.5, 8.0, 15.0, 12.5, 1.8),
                    GlyphOp::Segment(9.5, 12.0, 14.5, 12.0),
                ],
            },
            BuiltinIconTemplate {
                id: "security-vault",
                name: "Security & Vault",
                hue: 174.0,
                sat: 0.85,
                lit: 0.28,
                tags: &["security", "keys", "private"],
                ops: &[
                    GlyphOp::Segment(12.0, 2.5, 19.5, 5.5),
                    GlyphOp::Segment(19.5, 5.5, 19.0, 13.5),
                    GlyphOp::Segment(19.0, 13.5, 12.0, 21.2),
                    GlyphOp::Segment(12.0, 21.2, 5.0, 13.5),
                    GlyphOp::Segment(5.0, 13.5, 4.5, 5.5),
                    GlyphOp::Segment(4.5, 5.5, 12.0, 2.5),
                    GlyphOp::Segment(8.8, 12.2, 11.2, 14.5),
                    GlyphOp::Segment(11.2, 14.5, 15.6, 9.6),
                ],
            },
            BuiltinIconTemplate {
                id: "tools-settings",
                name: "Utilities & Setup",
                hue: 215.0,
                sat: 0.72,
                lit: 0.45,
                tags: &["tools", "config", "scripts"],
                ops: &[
                    GlyphOp::Segment(3.0, 7.0, 21.0, 7.0),
                    GlyphOp::Segment(3.0, 17.0, 21.0, 17.0),
                    GlyphOp::Dot(15.5, 7.0, 2.2),
                    GlyphOp::Dot(8.5, 17.0, 2.2),
                ],
            },
            BuiltinIconTemplate {
                id: "starred-root",
                name: "Starred Priority",
                hue: 41.0,
                sat: 0.94,
                lit: 0.56,
                tags: &["star", "pinned", "important"],
                ops: &[
                    GlyphOp::Segment(12.0, 2.4, 14.9, 8.3),
                    GlyphOp::Segment(14.9, 8.3, 21.4, 9.2),
                    GlyphOp::Segment(21.4, 9.2, 16.7, 13.8),
                    GlyphOp::Segment(16.7, 13.8, 17.8, 20.3),
                    GlyphOp::Segment(17.8, 20.3, 12.0, 17.2),
                    GlyphOp::Segment(12.0, 17.2, 6.2, 20.3),
                    GlyphOp::Segment(6.2, 20.3, 7.3, 13.8),
                    GlyphOp::Segment(7.3, 13.8, 2.6, 9.2),
                    GlyphOp::Segment(2.6, 9.2, 9.1, 8.3),
                    GlyphOp::Segment(9.1, 8.3, 12.0, 2.4),
                ],
            },
        ],
    },
];

fn point_segment_dist(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let wx = px - x0;
    let wy = py - y0;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq <= 1e-6 {
        0.0
    } else {
        (wx * vx + wy * vy) / len_sq
    }
    .clamp(0.0, 1.0);
    let dx = px - (x0 + t * vx);
    let dy = py - (y0 + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn rounded_box_ring_dist(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hw = (w * 0.5 - r).max(0.0);
    let hh = (h * 0.5 - r).max(0.0);
    let dx = (px - cx).abs() - hw;
    let dy = (py - cy).abs() - hh;
    let out_d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let in_d = dx.max(dy).min(0.0);
    (out_d + in_d - r).abs()
}

fn ellipse_ring_dist(
    px: f32,
    py: f32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    lower_half_only: bool,
) -> f32 {
    if lower_half_only && py < cy {
        let d_left = ((px - (cx - rx)).powi(2) + (py - cy).powi(2)).sqrt();
        let d_right = ((px - (cx + rx)).powi(2) + (py - cy).powi(2)).sqrt();
        return d_left.min(d_right);
    }
    let nx = (px - cx) / rx.max(1e-3);
    let ny = (py - cy) / ry.max(1e-3);
    let r = (nx * nx + ny * ny).sqrt();
    (r - 1.0).abs() * rx.min(ry)
}

fn glyph_coverage_at(gx: f32, gy: f32, ops: &[GlyphOp]) -> (f32, f32) {
    let stroke_half_w = 1.05f32;
    let mut min_stroke_d = f32::MAX;
    let mut min_fill_d = f32::MAX;

    for op in ops {
        match *op {
            GlyphOp::Segment(x0, y0, x1, y1) => {
                min_stroke_d = min_stroke_d.min(point_segment_dist(gx, gy, x0, y0, x1, y1));
            }
            GlyphOp::Rect(x, y, w, h, r) => {
                min_stroke_d = min_stroke_d.min(rounded_box_ring_dist(gx, gy, x, y, w, h, r));
            }
            GlyphOp::Circle(cx, cy, r) => {
                let d = ((gx - cx).powi(2) + (gy - cy).powi(2)).sqrt();
                min_stroke_d = min_stroke_d.min((d - r).abs());
            }
            GlyphOp::Dot(cx, cy, r) => {
                let d = ((gx - cx).powi(2) + (gy - cy).powi(2)).sqrt() - r;
                min_fill_d = min_fill_d.min(d);
            }
            GlyphOp::Ellipse(cx, cy, rx, ry, lower_only) => {
                min_stroke_d =
                    min_stroke_d.min(ellipse_ring_dist(gx, gy, cx, cy, rx, ry, lower_only));
            }
        }
    }

    let stroke_dist = min_stroke_d - stroke_half_w;
    let combined = stroke_dist.min(min_fill_d);
    let fg = (0.45 - combined).clamp(0.0, 1.0);
    let shadow_d = {
        let mut s_min = f32::MAX;
        let sx = gx;
        let sy = gy - 0.55;
        for op in ops {
            match *op {
                GlyphOp::Segment(x0, y0, x1, y1) => {
                    s_min = s_min.min(point_segment_dist(sx, sy, x0, y0, x1, y1) - stroke_half_w);
                }
                GlyphOp::Rect(x, y, w, h, r) => {
                    s_min = s_min.min(rounded_box_ring_dist(sx, sy, x, y, w, h, r) - stroke_half_w);
                }
                GlyphOp::Circle(cx, cy, r) => {
                    let d = ((sx - cx).powi(2) + (sy - cy).powi(2)).sqrt();
                    s_min = s_min.min((d - r).abs() - stroke_half_w);
                }
                GlyphOp::Dot(cx, cy, r) => {
                    let d = ((sx - cx).powi(2) + (sy - cy).powi(2)).sqrt() - r;
                    s_min = s_min.min(d);
                }
                GlyphOp::Ellipse(cx, cy, rx, ry, lower_only) => {
                    s_min = s_min
                        .min(ellipse_ring_dist(sx, sy, cx, cy, rx, ry, lower_only) - stroke_half_w);
                }
            }
        }
        (0.75 - s_min).clamp(0.0, 1.0) * 0.28
    };
    (fg, shadow_d)
}

fn render_builtin_icon_canvas(tpl: &BuiltinIconTemplate) -> RgbaImage {
    let mut canvas = tint_windows_folder(tpl.hue, tpl.sat, tpl.lit);
    if tpl.ops.is_empty() {
        return canvas;
    }
    let box_x0 = 80.0f32;
    let box_y0 = 92.0f32;
    let box_size = 96.0f32;
    let scale = 24.0f32 / box_size;

    for py in 86..196u32 {
        for px in 74..182u32 {
            let gx = (px as f32 - box_x0) * scale;
            let gy = (py as f32 - box_y0) * scale;
            let (fg, shadow) = glyph_coverage_at(gx, gy, tpl.ops);
            if fg <= 0.001 && shadow <= 0.001 {
                continue;
            }
            let bg = canvas.get_pixel(px, py);
            let mut r = bg[0] as f32;
            let mut g = bg[1] as f32;
            let mut b = bg[2] as f32;

            if shadow > 0.001 {
                r *= 1.0 - shadow;
                g *= 1.0 - shadow;
                b *= 1.0 - shadow;
            }

            if fg > 0.001 {
                let (fg_r, fg_g, fg_b) = if tpl.lit > 0.52 {
                    (34.0f32, 38.0f32, 46.0f32)
                } else {
                    (255.0f32, 255.0f32, 255.0f32)
                };
                let alpha = fg * 0.94;
                r = r * (1.0 - alpha) + fg_r * alpha;
                g = g * (1.0 - alpha) + fg_g * alpha;
                b = b * (1.0 - alpha) + fg_b * alpha;
            }

            canvas.put_pixel(
                px,
                py,
                Rgba([
                    r.round().clamp(0.0, 255.0) as u8,
                    g.round().clamp(0.0, 255.0) as u8,
                    b.round().clamp(0.0, 255.0) as u8,
                    bg[3],
                ]),
            );
        }
    }
    canvas
}

pub fn compose_pack_preview_grid(icons: &[RgbaImage]) -> Result<Vec<u8>, String> {
    if icons.is_empty() {
        return Err("Cannot generate pack preview without icons".to_string());
    }
    let count = icons.len().min(6);
    let cols = if count <= 2 { count } else { 3 };
    let rows = count.div_ceil(cols);
    let tile = 148u32;
    let pad = 20u32;
    let width = (cols as u32) * tile + ((cols as u32) + 1) * pad;
    let height = (rows as u32) * tile + ((rows as u32) + 1) * pad;

    let mut grid = RgbaImage::from_pixel(width, height, Rgba([24, 26, 32, 255]));
    for (idx, icon) in icons.iter().take(count).enumerate() {
        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        let resized = image::imageops::resize(icon, tile, tile, FilterType::Lanczos3);
        let ox = pad + col * (tile + pad);
        let oy = pad + row * (tile + pad);
        image::imageops::overlay(&mut grid, &resized, ox as i64, oy as i64);
    }

    let mut png_bytes = Vec::new();
    let encoder = PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(grid.as_raw(), width, height, ExtendedColorType::Rgba8)
        .map_err(|e| format!("Failed encoding pack preview PNG: {e}"))?;
    Ok(png_bytes)
}

fn build_pack_internal(tpl: &BuiltinPackTemplate) -> Result<(BuiltinPackSummary, Vec<u8>), String> {
    let mut icon_entries = Vec::with_capacity(tpl.icons.len());
    let mut icon_files: Vec<(String, Vec<u8>)> = Vec::with_capacity(tpl.icons.len());
    let mut canvases = Vec::with_capacity(tpl.icons.len());

    for icon in tpl.icons {
        let canvas = render_builtin_icon_canvas(icon);
        let ico_bytes = encode_multi_res_ico(&canvas)
            .map_err(|e| format!("Failed encoding built-in icon {}: {e}", icon.id))?;
        let sha = sha256_hex(&ico_bytes);
        let rel_path = format!("icons/{}.ico", icon.id);
        icon_entries.push(PackIconEntry {
            id: icon.id.to_string(),
            name: icon.name.to_string(),
            path: rel_path.clone(),
            sha256: sha,
            collection_ids: vec![tpl.collection_id.to_string()],
            tags: icon.tags.iter().map(|s| (*s).to_string()).collect(),
            license: Some(tpl.meta.license_id.to_string()),
            attribution: Some(tpl.meta.icon_attribution.to_string()),
            preview: None,
        });
        icon_files.push((rel_path, ico_bytes));
        canvases.push(canvas);
    }

    let preview_png = compose_pack_preview_grid(&canvases)?;
    let preview_img = image::load_from_memory(&preview_png)
        .map_err(|e| format!("Failed reloading pack preview image: {e}"))?
        .to_rgba8();
    let preview_data_url = encode_png_data_url(&preview_img)?;

    let manifest = PackManifest {
        format_version: PACK_FORMAT_VERSION.to_string(),
        id: tpl.id.to_string(),
        name: tpl.name.to_string(),
        description: tpl.description.to_string(),
        version: tpl.version.to_string(),
        author: PackAuthor {
            name: tpl.meta.author_name.to_string(),
            url: tpl.meta.author_url.map(str::to_string),
            email: None,
        },
        license: PackLicense {
            id: tpl.meta.license_id.to_string(),
            text_file: Some("LICENSE".to_string()),
            attribution: tpl.meta.pack_attribution.to_string(),
        },
        homepage: Some("https://github.com/sizwinz/FolderPainter".to_string()),
        preview: Some("preview.png".to_string()),
        tags: tpl.tags.iter().map(|s| (*s).to_string()).collect(),
        collections: vec![PackCollectionSpec {
            id: tpl.collection_id.to_string(),
            name: tpl.collection_name.to_string(),
            description: Some(tpl.description.to_string()),
        }],
        icons: icon_entries,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| format!("Failed serializing built-in manifest: {e}"))?;

    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zw.start_file("manifest.json", opts)
            .map_err(|e| format!("Failed writing manifest.json to zip: {e}"))?;
        zw.write_all(&manifest_bytes)
            .map_err(|e| format!("Failed writing manifest bytes: {e}"))?;

        zw.start_file("LICENSE", opts)
            .map_err(|e| format!("Failed writing LICENSE to zip: {e}"))?;
        zw.write_all(tpl.meta.license_text.as_bytes())
            .map_err(|e| format!("Failed writing LICENSE bytes: {e}"))?;

        zw.start_file("preview.png", opts)
            .map_err(|e| format!("Failed writing preview.png to zip: {e}"))?;
        zw.write_all(&preview_png)
            .map_err(|e| format!("Failed writing preview.png bytes: {e}"))?;

        for (rel_path, ico_bytes) in icon_files {
            zw.start_file(&rel_path, opts)
                .map_err(|e| format!("Failed writing {rel_path} to zip: {e}"))?;
            zw.write_all(&ico_bytes)
                .map_err(|e| format!("Failed writing {rel_path} bytes: {e}"))?;
        }
        zw.finish()
            .map_err(|e| format!("Failed finishing built-in .folderpack archive: {e}"))?;
    }

    let summary = BuiltinPackSummary {
        id: tpl.id.to_string(),
        name: tpl.name.to_string(),
        description: tpl.description.to_string(),
        version: tpl.version.to_string(),
        author_name: tpl.meta.author_name.to_string(),
        license_id: tpl.meta.license_id.to_string(),
        attribution: tpl.meta.pack_attribution.to_string(),
        tags: tpl.tags.iter().map(|s| (*s).to_string()).collect(),
        icon_count: tpl.icons.len(),
        preview_data_url,
        installed_version: None,
        update_available: false,
    };

    Ok((summary, cursor.into_inner()))
}

type BuiltinPackBundle = Vec<(BuiltinPackSummary, Vec<u8>)>;

static BUILTIN_PACK_CACHE: OnceLock<Result<BuiltinPackBundle, String>> = OnceLock::new();

fn cached_builtin_packs() -> Result<&'static [(BuiltinPackSummary, Vec<u8>)], String> {
    let res = BUILTIN_PACK_CACHE.get_or_init(|| {
        let mut items = Vec::with_capacity(BUILTIN_PACK_TEMPLATES.len());
        for tpl in BUILTIN_PACK_TEMPLATES {
            items.push(build_pack_internal(tpl)?);
        }
        Ok(items)
    });
    match res {
        Ok(vec) => Ok(vec.as_slice()),
        Err(e) => Err(e.clone()),
    }
}

pub fn list_builtin_pack_ids() -> Vec<&'static str> {
    BUILTIN_PACK_TEMPLATES.iter().map(|p| p.id).collect()
}

pub fn build_builtin_pack_archive_bytes(pack_id: &str) -> Result<Vec<u8>, String> {
    let items = cached_builtin_packs()?;
    items
        .iter()
        .find(|(summary, _)| summary.id == pack_id)
        .map(|(_, bytes)| bytes.clone())
        .ok_or_else(|| format!("Unknown built-in icon pack '{pack_id}'"))
}

pub fn list_builtin_packs_with_status(
    installed_versions: &[(String, String)],
) -> Result<Vec<BuiltinPackSummary>, String> {
    let version_map: HashMap<&str, &str> = installed_versions
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let items = cached_builtin_packs()?;
    Ok(items
        .iter()
        .map(|(summary, _)| {
            let mut copy = summary.clone();
            if let Some(&inst_ver) = version_map.get(summary.id.as_str()) {
                copy.installed_version = Some(inst_ver.to_string());
                copy.update_available =
                    crate::commands::packs::compare_versions(inst_ver, &summary.version)
                        == "upgrade";
            }
            copy
        })
        .collect())
}
