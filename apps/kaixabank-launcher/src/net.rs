//! Native Windows HTTP downloads (WinHTTP), SHA-256 verification (CNG), and ZIP extraction (`tar.exe`).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Networking::WinHttp::*;

use crate::paths::wide;

struct HttpHandle(*mut core::ffi::c_void);

impl Drop for HttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle returned by WinHTTP, closed once.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

const GITHUB_RAW_HEADER: &str = "Accept: application/vnd.github.raw\r\nX-GitHub-Api-Version: 2022-11-28";

pub fn github_api_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://raw.githubusercontent.com/")?;
    let mut parts = rest.splitn(4, '/');
    let (owner, repo, reference, path) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if [owner, repo, reference, path]
        .iter()
        .any(|p| p.is_empty() || p.contains('?') || p.contains('#'))
    {
        return None;
    }
    Some(format!(
        "https://api.github.com/repos/{owner}/{repo}/contents/{path}?ref={reference}"
    ))
}

pub fn split_https(url: &str) -> Result<(String, u16, String)> {
    let rest = url.strip_prefix("https://").context("only HTTPS URLs are supported")?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        bail!("invalid host in URL: {url}");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().with_context(|| format!("invalid port in {url}"))?),
        None => (authority, INTERNET_DEFAULT_HTTPS_PORT),
    };
    Ok((host.to_owned(), port, path.to_owned()))
}

struct Response {
    _session: HttpHandle,
    _conn: HttpHandle,
    request: HttpHandle,
    status: u32,
}

fn send_request(url: &str, verb: &str, extra_headers: &str) -> Result<Response> {
    let (host, port, path) = split_https(url)?;
    let agent = wide(concat!("Kaixabank-Launcher/", env!("CARGO_PKG_VERSION")));
    // SAFETY: terminated UTF-16 strings outlive WinHTTP calls; handles wrapped in RAII HttpHandle.
    unsafe {
        let session = HttpHandle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(anyhow::anyhow!("WinHttpOpen failed ({})", std::io::Error::last_os_error()));
        }
        let host_w = wide(&host);
        let conn = HttpHandle(WinHttpConnect(session.0, host_w.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err(anyhow::anyhow!("WinHttpConnect failed ({})", std::io::Error::last_os_error()));
        }
        let verb_w = wide(verb);
        let path_w = wide(&path);
        let request = HttpHandle(WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(anyhow::anyhow!(
                "WinHttpOpenRequest failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        let headers_w = wide(extra_headers);
        let (hdr_ptr, hdr_len) = if extra_headers.is_empty() {
            (std::ptr::null(), 0)
        } else {
            (headers_w.as_ptr(), u32::MAX)
        };
        if WinHttpSendRequest(request.0, hdr_ptr, hdr_len, std::ptr::null(), 0, 0, 0) == 0 {
            return Err(anyhow::anyhow!(
                "request to {host} failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        if WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return Err(anyhow::anyhow!(
                "response from {host} failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        let mut status = 0u32;
        let mut sz = size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&raw mut status).cast(),
            &mut sz,
            std::ptr::null_mut(),
        );
        Ok(Response {
            _session: session,
            _conn: conn,
            request,
            status,
        })
    }
}

fn content_length(request: &HttpHandle) -> Option<u64> {
    let mut buf = vec![0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: valid answered request handle and buffer.
    let ok = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_LENGTH,
            std::ptr::null(),
            buf.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
        )
    } != 0;
    if !ok {
        return None;
    }
    String::from_utf16_lossy(&buf[..size as usize / 2])
        .trim()
        .parse::<u64>()
        .ok()
}

pub fn fetch_text(url: &str) -> Result<String> {
    let resp = send_request(url, "GET", "")?;
    if resp.status != 200 {
        bail!("{url} returned HTTP {}", resp.status);
    }
    let mut out = Vec::new();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let mut read = 0u32;
        // SAFETY: valid request handle and buffer.
        if unsafe { WinHttpReadData(resp.request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) } == 0 {
            bail!("error reading {url}: {}", std::io::Error::last_os_error());
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&buf[..read as usize]);
        if out.len() > 8 * 1024 * 1024 {
            bail!("response from {url} too large for text");
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub fn download_file(url: &str, out: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<()> {
    match download_direct(url, out, "", &mut progress) {
        Ok(()) => Ok(()),
        Err(first) => {
            if let Some(api) = github_api_url(url) {
                download_direct(&api, out, GITHUB_RAW_HEADER, &mut progress)
                    .map_err(|second| first.context(format!("GitHub API fallback failed: {second:#}")))
            } else {
                Err(first)
            }
        }
    }
}

fn download_direct(
    url: &str,
    out: &Path,
    headers: &str,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let resp = send_request(url, "GET", headers)?;
    if resp.status != 200 {
        bail!("{url} returned HTTP {}", resp.status);
    }
    let total = content_length(&resp.request);
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = out.with_extension("part");
    let mut file = std::io::BufWriter::new(
        std::fs::File::create(&part).with_context(|| format!("creating {}", part.display()))?,
    );
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        let mut read = 0u32;
        // SAFETY: valid request handle and buffer.
        if unsafe { WinHttpReadData(resp.request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) } == 0 {
            drop(file);
            let _ = std::fs::remove_file(&part);
            bail!("error reading {url}: {}", std::io::Error::last_os_error());
        }
        if read == 0 {
            break;
        }
        file.write_all(&buf[..read as usize])?;
        done += u64::from(read);
        progress(done, total);
    }
    file.flush()?;
    drop(file);
    std::fs::rename(&part, out).with_context(|| format!("renaming {} to {}", part.display(), out.display()))?;
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
        BCryptFinishHash, BCryptHashData,
    };

    let mut file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hash: BCRYPT_HASH_HANDLE = std::ptr::null_mut();
    // SAFETY: system SHA-256 algorithm pseudo-handle; destroyed below.
    if unsafe {
        BCryptCreateHash(
            BCRYPT_SHA256_ALG_HANDLE,
            &mut hash,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            0,
            0,
        )
    } != 0
    {
        bail!("BCryptCreateHash failed");
    }
    let mut buf = vec![0u8; 64 * 1024];
    let res = (|| -> Result<[u8; 32]> {
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            // SAFETY: valid hash handle and initialized buffer prefix.
            if unsafe { BCryptHashData(hash, buf.as_ptr(), n as u32, 0) } != 0 {
                bail!("BCryptHashData failed");
            }
        }
        let mut digest = [0u8; 32];
        // SAFETY: valid hash handle and 32-byte digest output.
        if unsafe { BCryptFinishHash(hash, digest.as_mut_ptr(), 32, 0) } != 0 {
            bail!("BCryptFinishHash failed");
        }
        Ok(digest)
    })();
    // SAFETY: destroy hash object once.
    unsafe { BCryptDestroyHash(hash) };
    Ok(res?.iter().map(|b| format!("{b:02X}")).collect())
}

pub fn unzip_members(archive: &Path, out_dir: &Path, members: &[String]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    std::fs::create_dir_all(out_dir).with_context(|| format!("creating {}", out_dir.display()))?;
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    let tar = system.join("System32").join("tar.exe");
    let output = std::process::Command::new(&tar)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(out_dir)
        .args(members)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .with_context(|| format!("running {}", tar.display()))?;
    if !output.status.success() {
        bail!(
            "tar failed on {} ({}): {}",
            archive.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

pub fn zip_directory_contents(src_dir: &Path, zip_out: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    let tar = system.join("System32").join("tar.exe");
    let output = std::process::Command::new(&tar)
        .arg("-a")
        .arg("-c")
        .arg("-f")
        .arg(zip_out)
        .arg("-C")
        .arg(src_dir)
        .arg(".")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .with_context(|| format!("running {}", tar.display()))?;
    if !output.status.success() {
        bail!(
            "tar archive creation failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_vector() {
        let tmp = std::env::temp_dir().join(format!("kaixabank-sha-{}.txt", std::process::id()));
        std::fs::write(&tmp, b"abc").unwrap();
        let digest = sha256_file(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(
            digest,
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        );
    }
}
