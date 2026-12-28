use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::pack;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema_version: u32,
    pub engine: String,
    pub engine_revision: String,
    pub model_revision: String,
    pub api_version: u32,
    pub license: String,
    pub required_assets: Vec<Asset>,
    #[serde(default)]
    pub optional_assets: Vec<Asset>,
    pub packs: Vec<Pack>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub filename: String,
    pub bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub unpacked_bytes: Option<u64>,
    #[serde(default)]
    pub unpacked_sha256: Option<String>,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub id: String,
    pub filename: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub languages: Vec<String>,
    #[serde(default)]
    pub languages_source: Option<String>,
    pub bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub unpacked_bytes: Option<u64>,
    #[serde(default)]
    pub unpacked_sha256: Option<String>,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct CatalogEntry<'a> {
    pub id: &'a str,
    pub filename: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
    pub unpacked_bytes: Option<u64>,
    pub unpacked_sha256: Option<&'a str>,
    pub url: &'a str,
}

impl Catalog {
    pub fn official() -> Result<Self, String> {
        Self::parse(include_str!("../../../catalog/tinyasr-packs.json"))
    }

    pub fn parse(json: &str) -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn find_entry(&self, id: &str) -> Option<CatalogEntry<'_>> {
        self.required_assets
            .iter()
            .chain(self.optional_assets.iter())
            .find(|asset| asset.id == id)
            .map(|asset| CatalogEntry {
                id: &asset.id,
                filename: &asset.filename,
                bytes: asset.bytes,
                sha256: &asset.sha256,
                unpacked_bytes: asset.unpacked_bytes,
                unpacked_sha256: asset.unpacked_sha256.as_deref(),
                url: &asset.url,
            })
            .or_else(|| {
                self.packs.iter().find(|pack| pack.id == id).map(|pack| CatalogEntry {
                    id: &pack.id,
                    filename: &pack.filename,
                    bytes: pack.bytes,
                    sha256: &pack.sha256,
                    unpacked_bytes: pack.unpacked_bytes,
                    unpacked_sha256: pack.unpacked_sha256.as_deref(),
                    url: &pack.url,
                })
            })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1
            || self.engine != "tinyasr"
            || self.api_version != tinyasr::version()
        {
            return Err("unsupported TinyASR catalog or API version".into());
        }
        if !is_hex(&self.engine_revision, 40)
            || !is_hex(&self.model_revision, 40)
            || self.license != "GPL-3.0"
        {
            return Err("invalid source revision or license".into());
        }
        let mut ids = HashSet::new();
        let mut filenames = HashSet::new();
        for asset in self.required_assets.iter().chain(self.optional_assets.iter()) {
            check_file(
                &asset.id,
                &asset.filename,
                asset.bytes,
                &asset.sha256,
                &asset.url,
                &self.model_revision,
            )?;
            check_optional_unpacked(asset.unpacked_bytes, asset.unpacked_sha256.as_deref())?;
            if !ids.insert(asset.id.as_str()) || !filenames.insert(asset.filename.as_str()) {
                return Err("duplicate asset".into());
            }
        }
        if !self.required_assets.iter().any(|a| a.id == "silero-vad") {
            return Err("missing Silero VAD asset".into());
        }
        for pack in &self.packs {
            check_file(
                &pack.id,
                &pack.filename,
                pack.bytes,
                &pack.sha256,
                &pack.url,
                &self.model_revision,
            )?;
            check_optional_unpacked(pack.unpacked_bytes, pack.unpacked_sha256.as_deref())?;
            if !ids.insert(pack.id.as_str()) || !filenames.insert(pack.filename.as_str()) {
                return Err("duplicate pack".into());
            }
            if pack.languages.is_empty() || pack.languages.iter().any(|lang| !valid_code(lang)) {
                return Err(format!("invalid languages for {}", pack.id));
            }
            let unique: HashSet<_> = pack.languages.iter().collect();
            if unique.len() != pack.languages.len() {
                return Err(format!("duplicate language in {}", pack.id));
            }
        }
        if self.packs.is_empty() {
            return Err("no TinyASR packs".into());
        }
        Ok(())
    }

    /// Only verified local packs are eligible for explicit or automatic language selection.
    pub fn installed_languages(&self, directory: &Path) -> Vec<String> {
        if self.verified_asset_path("silero-vad", directory).is_err() {
            return Vec::new();
        }
        let mut languages = Vec::new();
        for pack in &self.packs {
            if self.verified_pack_path(&pack.id, directory).is_ok() {
                languages.extend(pack.languages.iter().cloned());
            }
        }
        languages.sort();
        languages.dedup();
        languages
    }

    pub fn installed_pack_ids(&self, directory: &Path) -> Vec<String> {
        if self.verified_asset_path("silero-vad", directory).is_err() {
            return Vec::new();
        }
        self.packs
            .iter()
            .filter(|pack| self.verified_pack_path(&pack.id, directory).is_ok())
            .map(|pack| pack.id.clone())
            .collect()
    }

    pub fn verified_pack_path(&self, pack_id: &str, directory: &Path) -> Result<PathBuf, String> {
        let pack = self
            .packs
            .iter()
            .find(|pack| pack.id == pack_id)
            .ok_or("unknown TinyASR pack")?;
        let path = installed_path(directory, &pack.filename)?;
        pack::verify_installed_entry(
            &path,
            &pack.id,
            &pack.filename,
            &self.model_revision,
            &pack.sha256,
            pack.unpacked_bytes,
            pack.unpacked_sha256.as_deref(),
        )
        .map_err(|error| error.to_string())?;
        Ok(path)
    }

    pub fn verified_asset_path(&self, asset_id: &str, directory: &Path) -> Result<PathBuf, String> {
        let asset = self
            .required_assets
            .iter()
            .chain(self.optional_assets.iter())
            .find(|asset| asset.id == asset_id)
            .ok_or("unknown TinyASR companion asset")?;
        let path = installed_path(directory, &asset.filename)?;
        pack::verify_installed_entry(
            &path,
            &asset.id,
            &asset.filename,
            &self.model_revision,
            &asset.sha256,
            asset.unpacked_bytes,
            asset.unpacked_sha256.as_deref(),
        )
        .map_err(|error| error.to_string())?;
        Ok(path)
    }

    pub fn verified_language_paths(
        &self,
        pack_id: &str,
        language: &str,
        directory: &Path,
    ) -> Result<(PathBuf, PathBuf), String> {
        let pack = self
            .packs
            .iter()
            .find(|pack| pack.id == pack_id)
            .ok_or("unknown TinyASR pack")?;
        if !pack.languages.iter().any(|code| code.eq_ignore_ascii_case(language)) {
            return Err("language is not in the selected pack".into());
        }
        let model = self.verified_pack_path(pack_id, directory)?;
        let vad = self.verified_asset_path("silero-vad", directory)?;
        Ok((model, vad))
    }
}

fn installed_path(directory: &Path, filename: &str) -> Result<PathBuf, String> {
    let name = filename
        .strip_suffix(".gz")
        .ok_or("invalid installed filename")?;
    Ok(directory.join(name))
}

fn check_optional_unpacked(bytes: Option<u64>, sha: Option<&str>) -> Result<(), String> {
    match (bytes, sha) {
        (None, None) => Ok(()),
        (Some(bytes), Some(sha)) => {
            if bytes == 0 || bytes > pack::MAX_UNPACKED_BYTES || !is_hex(sha, 64) {
                return Err("invalid installed asset metadata".into());
            }
            Ok(())
        }
        _ => Err("unpackedBytes and unpackedSha256 must both be set or both omitted".into()),
    }
}

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_code(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(crate) fn valid_filename(value: &str) -> bool {
    !value.is_empty()
        && !value.contains("..")
        && value.ends_with(".gz")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn check_file(
    id: &str,
    name: &str,
    bytes: u64,
    sha: &str,
    url: &str,
    revision: &str,
) -> Result<(), String> {
    if id.is_empty() || !valid_filename(name) || bytes == 0 || !is_hex(sha, 64) {
        return Err(format!("invalid asset metadata: {id}"));
    }
    let expected = format!(
        "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{revision}/models/{name}"
    );
    if url != expected {
        return Err(format!("untrusted or unpinned URL: {id}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    #[test]
    fn official_catalog_is_pinned_and_tinyasr_only() {
        let catalog = Catalog::official().unwrap();
        assert_eq!(catalog.packs.len(), 38);
        assert_eq!(catalog.required_assets.len(), 2);
        assert_eq!(catalog.optional_assets.len(), 1);
        assert!(
            catalog
                .packs
                .iter()
                .any(|p| p.languages.contains(&"en".into()))
        );
        assert!(
            catalog
                .packs
                .iter()
                .any(|p| p.languages.contains(&"ml".into()))
        );
        assert!(
            catalog
                .packs
                .iter()
                .any(|p| p.languages.contains(&"ku-Kurmanji".into())
                    && p.languages.contains(&"ku-Sorani".into()))
        );
    }

    #[test]
    fn rejects_repointed_download_and_path_traversal() {
        let mut catalog = Catalog::official().unwrap();
        catalog.packs[0].url = "https://example.com/model.gz".into();
        assert!(catalog.validate().is_err());
        let mut catalog = Catalog::official().unwrap();
        catalog.packs[0].filename = "../model.gz".into();
        assert!(catalog.validate().is_err());
    }

    #[test]
    fn rejects_wrong_api_duplicate_pack_and_half_unpacked_metadata() {
        let mut catalog = Catalog::official().unwrap();
        catalog.api_version += 1;
        assert!(catalog.validate().is_err());
        let mut catalog = Catalog::official().unwrap();
        catalog.packs.push(catalog.packs[0].clone());
        assert!(catalog.validate().is_err());
        let mut catalog = Catalog::official().unwrap();
        catalog.packs[0].unpacked_sha256 = None;
        assert!(catalog.validate().is_err());
    }

    #[test]
    fn installed_choices_require_verified_pack_and_vad() {
        let mut catalog = Catalog::official().unwrap();
        let dir =
            std::env::temp_dir().join(format!("tinyvoice-catalog-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let pack = &mut catalog.packs[0];
        pack.unpacked_bytes = Some(4);
        pack.unpacked_sha256 = Some(format!("{:x}", Sha256::digest(b"pack")));
        let vad = catalog
            .required_assets
            .iter_mut()
            .find(|asset| asset.id == "silero-vad")
            .unwrap();
        vad.unpacked_bytes = Some(3);
        vad.unpacked_sha256 = Some(format!("{:x}", Sha256::digest(b"vad")));
        fs::write(dir.join("en-ru-uk.tzf"), b"pack").unwrap();
        fs::write(dir.join("silero_vad.onnx"), b"vad").unwrap();
        assert!(catalog.installed_languages(&dir).contains(&"en".into()));
        assert!(
            catalog
                .verified_language_paths("en-ru-uk", "ml", &dir)
                .is_err()
        );
        assert!(
            catalog
                .verified_language_paths("en-ru-uk", "en", &dir)
                .is_ok()
        );
        fs::write(dir.join("en-ru-uk.tzf"), b"evil").unwrap();
        assert!(!catalog.installed_languages(&dir).contains(&"en".into()));
        fs::remove_dir_all(dir).unwrap();
    }
}
