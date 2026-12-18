use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const LOCALES: &[(&str, &str)] = &[
    ("../src/lib/zh.ts", "ZH_CN"),
    ("../src/lib/locales/zh-TW.ts", "ZH_TW"),
    ("../src/lib/locales/ja.ts", "JA"),
    ("../src/lib/locales/ko.ts", "KO"),
    ("../src/lib/locales/es.ts", "ES"),
    ("../src/lib/locales/fr.ts", "FR"),
    ("../src/lib/locales/de.ts", "DE"),
    ("../src/lib/locales/pt-BR.ts", "PT_BR"),
    ("../src/lib/locales/ru.ts", "RU"),
];

fn decode_hex4(chars: &mut std::str::Chars<'_>) -> u16 {
    let mut value = 0u16;
    for _ in 0..4 {
        let ch = chars
            .next()
            .expect("truncated \\uXXXX escape in locale file");
        let digit =
            ch.to_digit(16)
                .expect("invalid hex digit in \\uXXXX escape in locale file") as u16;
        value = (value << 4) | digit;
    }
    value
}

fn parse_json_string(raw: &str) -> (String, &str) {
    let inner = raw
        .strip_prefix('"')
        .expect("expected opening quote in locale entry");
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return (out, chars.as_str()),
            '\\' => match chars.next().expect("dangling escape in locale entry") {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let first = decode_hex4(&mut chars);
                    if (0xD800..=0xDBFF).contains(&first) {
                        assert_eq!(chars.next(), Some('\\'), "expected low surrogate");
                        assert_eq!(chars.next(), Some('u'), "expected \\u low surrogate");
                        let second = decode_hex4(&mut chars);
                        assert!(
                            (0xDC00..=0xDFFF).contains(&second),
                            "invalid low surrogate {second:04x}"
                        );
                        let code = 0x10000
                            + (((first - 0xD800) as u32) << 10)
                            + ((second - 0xDC00) as u32);
                        out.push(char::from_u32(code).expect("valid surrogate scalar"));
                    } else {
                        out.push(char::from_u32(first as u32).expect("valid unicode scalar"));
                    }
                }
                other => panic!("unsupported escape \\{other} in locale entry"),
            },
            other => out.push(other),
        }
    }
    panic!("unterminated string literal in locale entry");
}

fn parse_locale_ts(path: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {path}: {e}"));
    let mut map = BTreeMap::new();
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("export const ")
            || trimmed == "};"
        {
            continue;
        }
        let (key, after_key) = parse_json_string(trimmed);
        let after_colon = after_key
            .trim_start()
            .strip_prefix(':')
            .unwrap_or_else(|| panic!("{path}:{}: missing ':' after key", idx + 1))
            .trim_start();
        let (value, rest) = parse_json_string(after_colon);
        let trailing = rest.trim();
        assert!(
            trailing.is_empty() || trailing == ",",
            "{path}:{}: unexpected trailing tokens {trailing:?}",
            idx + 1
        );
        assert!(
            map.insert(key.clone(), value).is_none(),
            "{path}:{}: duplicate key {key:?}",
            idx + 1
        );
    }
    assert!(!map.is_empty(), "{path}: parsed 0 locale entries");
    map
}

fn generate_locales() {
    let mut generated = String::new();
    let mut baseline_keys: Option<Vec<String>> = None;
    for &(rel_path, const_name) in LOCALES {
        println!("cargo:rerun-if-changed={rel_path}");
        let entries = parse_locale_ts(rel_path);
        let keys: Vec<String> = entries.keys().cloned().collect();
        if let Some(expected) = &baseline_keys {
            assert_eq!(
                &keys, expected,
                "locale key mismatch in {rel_path} compared with {}",
                LOCALES[0].0
            );
        } else {
            baseline_keys = Some(keys);
        }
        let _ = writeln!(generated, "const {const_name}: &[(&str, &str)] = &[");
        for (key, value) in entries {
            let _ = writeln!(generated, "    ({key:?}, {value:?}),");
        }
        generated.push_str("];\n");
    }
    let out_path = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("locales.rs");
    fs::write(&out_path, generated).expect("write generated locales.rs");
}

fn main() {
    const RESOURCES: &str = "windows-resources.rc";
    const APP_ICON: &str = "../src-tauri/icons/icon.ico";

    println!("cargo:rerun-if-changed={RESOURCES}");
    println!("cargo:rerun-if-changed={APP_ICON}");

    generate_locales();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // GPUI loads icon group 1 from the application executable. GPUI already
        // provides the DPI and privilege manifest, so compile only the icon here.
        embed_resource::compile_for(RESOURCES, ["FolderPainter-GPUI"], embed_resource::NONE)
            .manifest_required()
            .expect("embed the FolderPainter Windows icon");
    }
}
