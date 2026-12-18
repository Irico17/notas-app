//! Locating and loading the ONNX Runtime shared library (`ort` with `load-dynamic`).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use anyhow::{anyhow, Context, Result};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;

/// File name of the ONNX Runtime shared library on this OS.
pub fn runtime_lib_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

/// Where ONNX Runtime will be loaded from, in priority order:
/// 1. next to the executable (what the installer ships),
/// 2. `dir` (normally [`crate::models_dir`], filled by [`crate::ensure_runtime`]),
/// 3. the `ORT_DYLIB_PATH` environment variable.
pub fn runtime_path(dir: &Path) -> Option<PathBuf> {
    let name = runtime_lib_name();
    let mut candidates = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        candidates.push(exe_dir.join(name));
        // macOS app bundle: Contents/MacOS/<exe> → Contents/Frameworks/
        candidates.push(exe_dir.join("..").join("Frameworks").join(name));
    }
    candidates.push(dir.join(name));
    if let Some(p) = std::env::var_os("ORT_DYLIB_PATH") {
        candidates.push(PathBuf::from(p));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Result of the one-time initialization (the library cannot be unloaded / reloaded).
static INIT: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static ENV: OnceLock<ort::environment::Environment> = OnceLock::new();

/// Loads ONNX Runtime once per process. Safe to call from any thread, any number of times.
pub(crate) fn init(dir: &Path) -> Result<()> {
    let cell = INIT.get_or_init(|| Mutex::new(None));
    let mut loaded = cell.lock().unwrap_or_else(|e| e.into_inner());
    if loaded.is_some() {
        return Ok(());
    }
    let path = runtime_path(dir).ok_or_else(|| {
        anyhow!(
            "ONNX Runtime ({}) not found next to the executable, in {} or ORT_DYLIB_PATH; run download_models()",
            runtime_lib_name(),
            dir.display()
        )
    })?;
    let builder = ort::init_from(&path).map_err(|e| anyhow!("{e}"))?;
    // NOTE: ort allows one environment per process; this crate owns it.
    let env = builder
        .with_name("notas-voice")
        .with_telemetry(false)
        .build()
        .map_err(|e| anyhow!("creating ONNX Runtime environment: {e}"))?;
    let _ = ENV.set(env);
    log::info!("ONNX Runtime loaded from {}", path.display());
    *loaded = Some(path);
    Ok(())
}

/// Creates a CPU session with full graph optimizations.
pub(crate) fn session(path: &Path, threads: usize) -> Result<Session> {
    let env = ENV
        .get()
        .ok_or_else(|| anyhow!("ONNX Runtime not initialized"))?;
    let mut b = Session::builder(env)
        .map_err(|e| anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow!("{e}"))?
        .with_intra_threads(threads)
        .map_err(|e| anyhow!("{e}"))?
        .with_inter_threads(1)
        .map_err(|e| anyhow!("{e}"))?;
    b.commit_from_file(path)
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("loading {}", path.display()))
}

/// Number of intra-op threads for the big models (override with `NOTAS_VOICE_THREADS`).
pub(crate) fn asr_threads() -> usize {
    if let Some(n) = std::env::var("NOTAS_VOICE_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        return n.clamp(1, 64);
    }
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    // Half the logical CPUs (≈ physical cores), at least 2, at most 8: leaves room for the UI.
    (n / 2).clamp(2, 8).min(n)
}
