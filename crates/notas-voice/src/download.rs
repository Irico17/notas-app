//! Model / runtime download with pinned SHA-256, resume, atomic rename, progress and cancel.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};

use crate::runtime::{runtime_lib_name, runtime_path};
use crate::ModelStatus;

/// A file of the speech models, pinned by size and SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    /// File name inside the models directory.
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

macro_rules! hf {
    ($name:literal) => {
        concat!(
            "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main/",
            $name
        )
    };
}

pub(crate) const VAD_FILE: &str = "silero_vad.onnx";
pub(crate) const PRE_FILE: &str = "nemo128.onnx";
pub(crate) const ENC_FILE: &str = "encoder-model.int8.onnx";
pub(crate) const DEC_FILE: &str = "decoder_joint-model.int8.onnx";
pub(crate) const VOCAB_FILE: &str = "vocab.txt";
pub(crate) const CONFIG_FILE: &str = "config.json";

const MODELS: [ModelFile; 6] = [
    ModelFile {
        name: VAD_FILE, // Silero VAD v5.1.2 (MIT)
        url: "https://raw.githubusercontent.com/snakers4/silero-vad/v5.1.2/src/silero_vad/data/silero_vad.onnx",
        size: 2_327_524,
        sha256: "2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f",
    },
    ModelFile {
        name: CONFIG_FILE,
        url: hf!("config.json"),
        size: 221,
        sha256: "eaab520009b972fb278a2ecdadb80661031aac7d14cda8b23b6a89eefe1ddd1c",
    },
    ModelFile {
        name: VOCAB_FILE,
        url: hf!("vocab.txt"),
        size: 93_939,
        sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
    },
    ModelFile {
        name: PRE_FILE,
        url: hf!("nemo128.onnx"),
        size: 138_778,
        sha256: "52a876971ab68a567d3654ae5790234601146ca2808381204e00fdc5b99a3c07",
    },
    ModelFile {
        name: DEC_FILE,
        url: hf!("decoder_joint-model.int8.onnx"),
        size: 30_045_854,
        sha256: "f47653b884df8e3ff8fb8153140398c2e3cbc76ef90d1265e2051041e6822c2c",
    },
    ModelFile {
        name: ENC_FILE,
        url: hf!("encoder-model.int8.onnx"),
        size: 636_386_400,
        sha256: "e8d4ad9e39f32d3fa75d7b688bd125fb9e4e471f84ef633254d8407982c80642",
    },
];

/// The pinned model files (Parakeet TDT 0.6B v3 int8, CC-BY-4.0; Silero VAD v5, MIT).
pub fn model_files() -> &'static [ModelFile] {
    &MODELS
}

/// ONNX Runtime release downloaded by [`ensure_runtime`] (matches `ort` 2.0.0-rc.15, API 31).
pub const ORT_VERSION: &str = "1.31.1";

struct RuntimeArchive {
    url: &'static str,
    size: u64,
    sha256: &'static str,
    /// Path of the shared library inside the archive.
    member: &'static str,
}

fn runtime_archive() -> Option<RuntimeArchive> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(RuntimeArchive {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-win-x64-1.31.1.zip",
            size: 82_929_944,
            sha256: "5869e26bb25314375f2d5ef1877e3ea06b1543d6c710e6e4a1ec2f7177ab4b2c",
            member: "onnxruntime-win-x64-1.31.1/lib/onnxruntime.dll",
        })
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        Some(RuntimeArchive {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-win-arm64-1.31.1.zip",
            size: 85_851_069,
            sha256: "817f4129073f84f81cde3ff92b1a4e06d007691e7208deed08a8b6d6df143f7f",
            member: "onnxruntime-win-arm64-1.31.1/lib/onnxruntime.dll",
        })
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(RuntimeArchive {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-osx-arm64-1.31.1.tgz",
            size: 36_936_435,
            sha256: "2e1344a1926ee50eb25b38153cb6992c3567515aef0e677a1a520a1798896d6f",
            member: "onnxruntime-osx-arm64-1.31.1/lib/libonnxruntime.1.31.1.dylib",
        })
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(RuntimeArchive {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-linux-x64-1.31.1.tgz",
            size: 11_413_655,
            sha256: "c849e36a1ef3e22d4ff217b9d1ce4a3cf5b9467b975610913ae959ad5b16bdc9",
            member: "onnxruntime-linux-x64-1.31.1/lib/libonnxruntime.so.1.31.1",
        })
    } else {
        None // e.g. Intel macOS: no official 1.31 build; ship the dylib or set ORT_DYLIB_PATH.
    }
}

fn part_path(final_path: &Path) -> PathBuf {
    let mut s = final_path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

fn file_len(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

pub(crate) fn status(dir: &Path) -> ModelStatus {
    let mut total = 0;
    let mut present = 0;
    let mut ready = true;
    for f in &MODELS {
        total += f.size;
        let p = dir.join(f.name);
        if file_len(&p) == f.size {
            present += f.size;
        } else {
            ready = false;
            present += file_len(&part_path(&p)).min(f.size);
        }
    }
    if runtime_path(dir).is_none() {
        ready = false;
        if let Some(a) = runtime_archive() {
            total += a.size;
            present += file_len(&part_path(&dir.join(archive_name(&a)))).min(a.size);
        }
    }
    ModelStatus {
        ready,
        total_bytes: total,
        present_bytes: present,
    }
}

fn archive_name(a: &RuntimeArchive) -> &'static str {
    a.url.rsplit('/').next().unwrap_or("onnxruntime-archive")
}

fn agent() -> ureq::Agent {
    use ureq::tls::{TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(None)
        .user_agent("notas-voice")
        .build()
        .into()
}

/// Downloads every missing model file into `dir` (and ONNX Runtime when it is not found).
///
/// `progress(done, total)` is called often (bytes over all missing files). Setting `cancel`
/// stops at the next chunk with an error; already downloaded bytes are kept in `.part` files
/// and the next call resumes them.
pub fn download_models(
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let todo: Vec<&ModelFile> = MODELS
        .iter()
        .filter(|f| file_len(&dir.join(f.name)) != f.size)
        .collect();
    let need_runtime = runtime_path(dir).is_none();
    let rt = if need_runtime {
        runtime_archive()
    } else {
        None
    };
    let total: u64 = todo.iter().map(|f| f.size).sum::<u64>() + rt.as_ref().map_or(0, |a| a.size);
    let mut base = 0u64;
    progress(0, total);
    let agent = agent();
    for f in todo {
        let dest = dir.join(f.name);
        fetch(&agent, f.url, &dest, f.size, f.sha256, cancel, &mut |d| {
            progress(base + d, total)
        })
        .with_context(|| format!("downloading {}", f.name))?;
        base += f.size;
    }
    if need_runtime {
        ensure_runtime_with(&agent, dir, cancel, &mut |d| progress(base + d, total))?;
    }
    progress(total, total);
    Ok(())
}

/// Makes sure ONNX Runtime can be loaded: if it is not next to the executable, in `dir` or in
/// `ORT_DYLIB_PATH`, downloads the official Microsoft release (v[`ORT_VERSION`]) for this OS/arch,
/// verifies it and extracts only the shared library into `dir`. Returns the library path.
pub fn ensure_runtime(dir: &Path) -> Result<PathBuf> {
    let never = AtomicBool::new(false);
    ensure_runtime_with(&agent(), dir, &never, &mut |_| {})
}

fn ensure_runtime_with(
    agent: &ureq::Agent,
    dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<PathBuf> {
    if let Some(p) = runtime_path(dir) {
        return Ok(p);
    }
    let a = runtime_archive()
        .ok_or_else(|| anyhow!("no prebuilt ONNX Runtime for this platform; set ORT_DYLIB_PATH"))?;
    fs::create_dir_all(dir)?;
    let archive = dir.join(archive_name(&a));
    fetch(agent, a.url, &archive, a.size, a.sha256, cancel, progress)
        .context("downloading ONNX Runtime")?;
    let dest = dir.join(runtime_lib_name());
    let tmp = part_path(&dest);
    let res = if a.url.ends_with(".zip") {
        extract_zip(&archive, a.member, &tmp)
    } else {
        extract_tgz(&archive, a.member, &tmp)
    };
    let _ = fs::remove_file(&archive);
    res.context("extracting ONNX Runtime")?;
    fs::rename(&tmp, &dest)?;
    Ok(dest)
}

fn extract_zip(archive: &Path, member: &str, out: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    let mut entry = zip
        .by_name(member)
        .with_context(|| format!("{member} not in archive"))?;
    let mut f = File::create(out)?;
    io::copy(&mut entry, &mut f)?;
    f.sync_all()?;
    Ok(())
}

fn extract_tgz(archive: &Path, member: &str, out: &Path) -> Result<()> {
    let gz = flate2::read::GzDecoder::new(File::open(archive)?);
    let mut tar = tar::Archive::new(gz);
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.path()?.to_string_lossy() == member {
            let mut f = File::create(out)?;
            io::copy(&mut entry, &mut f)?;
            f.sync_all()?;
            return Ok(());
        }
    }
    bail!("{member} not in archive")
}

/// Downloads `url` to `dest` via `dest.part` (resumable), verifies size + SHA-256, then renames.
fn fetch(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    size: u64,
    sha256: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<()> {
    let part = part_path(dest);
    let mut have = file_len(&part);
    if have > size {
        fs::remove_file(&part)?;
        have = 0;
    }
    if have < size {
        let mut req = agent.get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let resp = req.call().map_err(|e| anyhow!("GET {url}: {e}"))?;
        let resumed = resp.status().as_u16() == 206;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&part)?;
        if resumed {
            file.seek(SeekFrom::Start(have))?;
        } else {
            file.set_len(0)?;
            have = 0;
        }
        progress(have);
        let mut body = resp.into_body().into_reader();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                file.flush()?;
                bail!("download cancelled");
            }
            let n = body.read(&mut buf)?;
            if n == 0 {
                break;
            }
            have += n as u64;
            if have > size {
                drop(file);
                let _ = fs::remove_file(&part);
                bail!("server sent more than the expected {size} bytes");
            }
            file.write_all(&buf[..n])?;
            progress(have);
        }
        file.sync_all()?;
        if have != size {
            bail!("incomplete download ({have} of {size} bytes); call again to resume");
        }
    }
    let got = sha256_file(&part)?;
    if !got.eq_ignore_ascii_case(sha256) {
        let _ = fs::remove_file(&part);
        bail!("SHA-256 mismatch for {url}: expected {sha256}, got {got}");
    }
    fs::rename(&part, dest).with_context(|| format!("renaming to {}", dest.display()))?;
    Ok(())
}

pub(crate) fn sha256_file(p: &Path) -> Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_table_is_sane() {
        let total: u64 = MODELS.iter().map(|f| f.size).sum();
        assert!(total > 600_000_000 && total < 700_000_000);
        for f in &MODELS {
            assert_eq!(f.sha256.len(), 64);
            assert!(f.url.ends_with(f.name));
        }
    }

    #[test]
    fn sha256_of_small_file() {
        let dir = std::env::temp_dir().join(format!("notas-voice-sha-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("abc.txt");
        fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn status_of_empty_dir() {
        let dir = std::env::temp_dir().join(format!("notas-voice-empty-{}", std::process::id()));
        let s = status(&dir);
        assert!(!s.ready);
        assert_eq!(s.present_bytes, 0);
        assert!(s.total_bytes >= MODELS.iter().map(|f| f.size).sum::<u64>());
    }
}
