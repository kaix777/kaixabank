//! Optional runtime & SDK dependency manifests, SHA-256 verification, and GitHub release checks.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::net;
use crate::paths::Root;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdkId {
    Agility,
    Sdl3,
    Fsr,
    Dlss,
    Streamline,
    Xess,
}

impl SdkId {
    #[cfg(test)]
    pub const ALL: [SdkId; 6] = [
        SdkId::Agility,
        SdkId::Sdl3,
        SdkId::Fsr,
        SdkId::Dlss,
        SdkId::Streamline,
        SdkId::Xess,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Agility => "D3D12 Agility SDK 1.620.2",
            Self::Sdl3 => "SDL3 Gamepad Runtime 3.4.22",
            Self::Fsr => "AMD FidelityFX SDK v2.4.0 (FSR 3.1 / 4 / FG)",
            Self::Dlss => "NVIDIA DLSS v310.9.16",
            Self::Streamline => "NVIDIA Streamline v2.14.16 (DLSS FG + Reflex)",
            Self::Xess => "Intel XeSS v3.0.2 SDK",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SdkHealth {
    Verified,
    PresentUnverified,
    Partial { present: usize, total: usize },
    Missing,
}

#[derive(Clone, Debug)]
pub struct PinnedFile {
    pub url: &'static str,
    pub rel_dest: &'static str,
    pub sha256: &'static str,
}

#[derive(Clone, Debug)]
pub struct ArchiveSpec {
    pub url: &'static str,
    pub archive_sha256: &'static str,
    pub members: &'static [(&'static str, &'static str, &'static str)],
}

pub fn pinned_files(id: SdkId) -> Option<&'static [PinnedFile]> {
    match id {
        SdkId::Fsr => Some(&[
            PinnedFile {
                url: "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_loader_dx12.dll",
                rel_dest: "amd_fidelityfx_loader_dx12.dll",
                sha256: "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB",
            },
            PinnedFile {
                url: "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_upscaler_dx12.dll",
                rel_dest: "amd_fidelityfx_upscaler_dx12.dll",
                sha256: "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE",
            },
            PinnedFile {
                url: "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/v2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_framegeneration_dx12.dll",
                rel_dest: "amd_fidelityfx_framegeneration_dx12.dll",
                sha256: "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6",
            },
        ]),
        SdkId::Dlss => Some(&[
            PinnedFile {
                url: "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/nvngx_dlss.dll",
                rel_dest: "nvngx_dlss.dll",
                sha256: "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E",
            },
            PinnedFile {
                url: "https://raw.githubusercontent.com/NVIDIA/DLSS/v310.9.16/lib/Windows_x86_64/rel/nvngx_dlssg.dll",
                rel_dest: "nvngx_dlssg.dll",
                sha256: "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7",
            },
        ]),
        _ => None,
    }
}

pub fn archive_spec(id: SdkId) -> Option<ArchiveSpec> {
    match id {
        SdkId::Agility => Some(ArchiveSpec {
            url: "https://www.nuget.org/api/v2/package/Microsoft.Direct3D.D3D12/1.620.2",
            archive_sha256: "70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC",
            members: &[
                ("build/native/bin/x64/D3D12Core.dll", "D3D12/D3D12Core.dll", "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0"),
                ("build/native/bin/x64/d3d12SDKLayers.dll", "D3D12/d3d12SDKLayers.dll", "3140822F550003D322B0A0681E0C40AF7364C561296A1D7EEB96B3258C9CD32D"),
            ],
        }),
        SdkId::Sdl3 => Some(ArchiveSpec {
            url: "https://github.com/libsdl-org/SDL/releases/download/release-3.4.22/SDL3-3.4.22-win32-x64.zip",
            archive_sha256: "274A51D063F1E66DC4A529AF80E52E5F9DE382BE3F045B84F0560D76B277F417",
            members: &[("SDL3.dll", "SDL3.dll", "6CFFCF8ABEA2D0368AC7685E1E9BDF02A4F8D02BC33F623801F5898DE70C9AA1")],
        }),
        SdkId::Streamline => Some(ArchiveSpec {
            url: "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip",
            archive_sha256: "32041E51DB0CAB709A271B72A352281B690C2ABBD669A827809401A5DD23956B",
            members: &[
                ("bin/x64/sl.interposer.dll", "streamline/sl.interposer.dll", "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF"),
                ("bin/x64/sl.common.dll", "streamline/sl.common.dll", "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75"),
                ("bin/x64/sl.dlss_g.dll", "streamline/sl.dlss_g.dll", "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F"),
                ("bin/x64/sl.reflex.dll", "streamline/sl.reflex.dll", "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122"),
                ("bin/x64/sl.pcl.dll", "streamline/sl.pcl.dll", "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770"),
            ],
        }),
        SdkId::Xess => Some(ArchiveSpec {
            url: "https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip",
            archive_sha256: "88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990",
            members: &[
                ("bin/libxess_fg.dll", "libxess_fg.dll", "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27"),
                ("bin/libxell.dll", "libxell.dll", "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7"),
            ],
        }),
        SdkId::Fsr | SdkId::Dlss => None,
    }
}

pub fn expected_files(id: SdkId) -> Vec<(&'static str, &'static str)> {
    if let Some(files) = pinned_files(id) {
        return files.iter().map(|f| (f.rel_dest, f.sha256)).collect();
    }
    if let Some(spec) = archive_spec(id) {
        return spec.members.iter().map(|(_, dst, sha)| (*dst, *sha)).collect();
    }
    Vec::new()
}

pub fn check_sdk_health(bin_dir: &Path, id: SdkId, verify_sha: bool) -> SdkHealth {
    let files = expected_files(id);
    if files.is_empty() {
        return SdkHealth::Missing;
    }
    let mut present = 0usize;
    let mut all_sha_match = true;
    for (rel, expected_sha) in &files {
        let path = bin_dir.join(rel);
        if !path.is_file() {
            continue;
        }
        present += 1;
        if verify_sha {
            match net::sha256_file(&path) {
                Ok(got) if got.eq_ignore_ascii_case(expected_sha) => {}
                _ => all_sha_match = false,
            }
        }
    }
    if present == 0 {
        SdkHealth::Missing
    } else if present < files.len() {
        SdkHealth::Partial {
            present,
            total: files.len(),
        }
    } else if verify_sha {
        if all_sha_match {
            SdkHealth::Verified
        } else {
            SdkHealth::PresentUnverified
        }
    } else {
        SdkHealth::PresentUnverified
    }
}

#[derive(Clone, Debug)]
pub struct SdkSnapshot {
    pub agility: SdkHealth,
    pub sdl3: SdkHealth,
    pub fsr: SdkHealth,
    pub dlss: SdkHealth,
    pub streamline: SdkHealth,
    pub xess: SdkHealth,
}

impl SdkSnapshot {
    pub fn probe(root: &Root, verify_sha: bool) -> Self {
        Self {
            agility: check_sdk_health(&root.bin_dir, SdkId::Agility, verify_sha),
            sdl3: check_sdk_health(&root.bin_dir, SdkId::Sdl3, verify_sha),
            fsr: check_sdk_health(&root.bin_dir, SdkId::Fsr, verify_sha),
            dlss: check_sdk_health(&root.bin_dir, SdkId::Dlss, verify_sha),
            streamline: check_sdk_health(&root.bin_dir, SdkId::Streamline, verify_sha),
            xess: check_sdk_health(&root.bin_dir, SdkId::Xess, verify_sha),
        }
    }

    pub fn health(&self, id: SdkId) -> &SdkHealth {
        match id {
            SdkId::Agility => &self.agility,
            SdkId::Sdl3 => &self.sdl3,
            SdkId::Fsr => &self.fsr,
            SdkId::Dlss => &self.dlss,
            SdkId::Streamline => &self.streamline,
            SdkId::Xess => &self.xess,
        }
    }

    pub fn has_fsr(&self) -> bool {
        matches!(self.fsr, SdkHealth::Verified | SdkHealth::PresentUnverified)
    }

    pub fn has_dlss(&self) -> bool {
        matches!(self.dlss, SdkHealth::Verified | SdkHealth::PresentUnverified)
    }

    pub fn has_streamline(&self) -> bool {
        matches!(self.streamline, SdkHealth::Verified | SdkHealth::PresentUnverified)
    }

    pub fn has_agility(&self) -> bool {
        matches!(self.agility, SdkHealth::Verified | SdkHealth::PresentUnverified)
    }

    pub fn has_sdl3(&self) -> bool {
        matches!(self.sdl3, SdkHealth::Verified | SdkHealth::PresentUnverified)
    }
}

pub fn install_sdk(bin_dir: &Path, id: SdkId, mut status_cb: impl FnMut(String)) -> Result<()> {
    std::fs::create_dir_all(bin_dir).with_context(|| format!("creating {}", bin_dir.display()))?;
    let temp_dir = std::env::temp_dir().join(format!("kaixabank-sdk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir)?;

    let res = (|| -> Result<()> {
        if let Some(files) = pinned_files(id) {
            for f in files {
                status_cb(format!("Downloading {}...", f.rel_dest));
                let tmp_file = temp_dir.join(f.rel_dest);
                net::download_file(f.url, &tmp_file, |done, total| {
                    if let Some(tot) = total
                        && tot > 0
                    {
                        let pct = (done * 100 / tot).min(100);
                        status_cb(format!("Downloading {} ({pct}%)", f.rel_dest));
                    }
                })?;
                status_cb(format!("Verifying SHA-256 for {}...", f.rel_dest));
                let got = net::sha256_file(&tmp_file)?;
                if !got.eq_ignore_ascii_case(f.sha256) {
                    bail!(
                        "SHA-256 mismatch on {}: expected {}, got {}",
                        f.rel_dest,
                        f.sha256,
                        got
                    );
                }
                let dst = bin_dir.join(f.rel_dest);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p)?;
                }
                let _ = std::fs::remove_file(&dst);
                std::fs::copy(&tmp_file, &dst)
                    .with_context(|| format!("copying {} to {}", tmp_file.display(), dst.display()))?;
            }
            return Ok(());
        }

        if let Some(spec) = archive_spec(id) {
            let archive_path = temp_dir.join("package.zip");
            status_cb(format!("Downloading {}...", id.title()));
            net::download_file(spec.url, &archive_path, |done, total| {
                if let Some(tot) = total
                    && tot > 0
                {
                    let pct = (done * 100 / tot).min(100);
                    status_cb(format!("Downloading {} ({pct}%)", id.title()));
                }
            })?;
            status_cb(format!("Verifying SHA-256 for {}...", id.title()));
            let archive_sha = net::sha256_file(&archive_path)?;
            if !archive_sha.eq_ignore_ascii_case(spec.archive_sha256) {
                bail!(
                    "Archive SHA-256 mismatch for {}: expected {}, got {}",
                    id.title(),
                    spec.archive_sha256,
                    archive_sha
                );
            }
            let unpack_dir = temp_dir.join("unpacked");
            let members: Vec<String> = spec.members.iter().map(|(src, _, _)| (*src).to_owned()).collect();
            status_cb(format!("Extracting {}...", id.title()));
            net::unzip_members(&archive_path, &unpack_dir, &members)?;
            for (src_rel, dst_rel, expected_sha) in spec.members {
                let extracted = find_extracted(&unpack_dir, src_rel)
                    .with_context(|| format!("missing {src_rel} in extracted archive"))?;
                let got = net::sha256_file(&extracted)?;
                if !got.eq_ignore_ascii_case(expected_sha) {
                    bail!(
                        "Member SHA-256 mismatch for {dst_rel}: expected {expected_sha}, got {got}"
                    );
                }
                let dst = bin_dir.join(dst_rel);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p)?;
                }
                let _ = std::fs::remove_file(&dst);
                std::fs::copy(&extracted, &dst)
                    .with_context(|| format!("installing {}", dst.display()))?;
            }
            return Ok(());
        }
        Ok(())
    })();

    let _ = std::fs::remove_dir_all(&temp_dir);
    res
}

fn find_extracted(unpack_dir: &Path, member: &str) -> Option<PathBuf> {
    let direct = unpack_dir.join(member);
    if direct.is_file() {
        return Some(direct);
    }
    let file_name = Path::new(member).file_name()?;
    let candidate = unpack_dir.join(file_name);
    if candidate.is_file() {
        return Some(candidate);
    }
    None
}

#[derive(Clone, Debug)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: Option<String>,
    pub download_url: Option<String>,
    pub message: String,
}

pub fn check_github_release(repo: &str, current_version: &str) -> UpdateCheck {
    let clean_repo = repo.trim().trim_matches('/');
    if clean_repo.is_empty() || !clean_repo.contains('/') {
        return UpdateCheck {
            current: current_version.to_owned(),
            latest: None,
            download_url: None,
            message: "No GitHub repository configured (set update_repo in launcher.ini).".to_owned(),
        };
    }
    let url = format!("https://api.github.com/repos/{clean_repo}/releases/latest");
    match net::fetch_text(&url) {
        Ok(body) => {
            let tag = extract_json_str(&body, "tag_name");
            let html = extract_json_str(&body, "html_url");
            match tag {
                Some(t) => {
                    let norm_latest = t.trim().trim_start_matches(['v', 'V']).to_owned();
                    let norm_cur = current_version.trim().trim_start_matches(['v', 'V']);
                    let up_to_date = norm_latest == norm_cur;
                    let msg = if up_to_date {
                        format!("Up to date (v{norm_cur})")
                    } else {
                        format!("New release available: v{norm_latest} (current v{norm_cur})")
                    };
                    UpdateCheck {
                        current: current_version.to_owned(),
                        latest: Some(norm_latest),
                        download_url: html,
                        message: msg,
                    }
                }
                None => UpdateCheck {
                    current: current_version.to_owned(),
                    latest: None,
                    download_url: html,
                    message: "No published GitHub release tag found yet.".to_owned(),
                },
            }
        }
        Err(err) => UpdateCheck {
            current: current_version.to_owned(),
            latest: None,
            download_url: None,
            message: format!("Update check skipped: {err}"),
        },
    }
}

fn extract_json_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let quoted = after.strip_prefix('"')?;
    let end = quoted.find('"')?;
    Some(quoted[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_helper_reads_tag_name() {
        let sample = r#"{"tag_name": "v2.0.1", "html_url": "https://github.com/example/kaixabank/releases/tag/v2.0.1"}"#;
        assert_eq!(extract_json_str(sample, "tag_name").as_deref(), Some("v2.0.1"));
    }

    #[test]
    fn all_pinned_hashes_are_64_hex() {
        for id in SdkId::ALL {
            for (_, sha) in expected_files(id) {
                assert_eq!(sha.len(), 64, "{id:?}");
                assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
            }
        }
    }
}
