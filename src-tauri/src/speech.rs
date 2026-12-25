// SPDX-License-Identifier: AGPL-3.0-only
//! The speech model for "talk while you point" (D-270): Whisper base (MIT), fetched once when the
//! user asks for it, checked, and kept in Beryl's data. It runs in the window; no sound leaves
//! the computer.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};

/// One exact revision, so what is fetched is what was tested.
const FROM: &str = "https://huggingface.co/onnx-community/whisper-base_timestamped/resolve/608c49e61301901684bc36cac8f74b95ff6b5a8e/";
/// Name, size, and for the weights their SHA-256.
const FILES: &[(&str, u64, &str)] = &[
    ("config.json", 2243, ""),
    ("generation_config.json", 3832, ""),
    ("preprocessor_config.json", 339, ""),
    ("tokenizer_config.json", 282_682, ""),
    ("tokenizer.json", 2_480_466, ""),
    ("onnx/encoder_model_quantized.onnx", 23_159_167, "2714484ebe1bae7c1646e8eadb768bb9d415cf11763466d21f23039a29c62e6f"),
    ("onnx/decoder_model_merged_quantized.onnx", 53_712_708, "cf9a8d5bcddc0917a0078135b484cedcaf44f28909cd91910abd29dced9171db"),
];
static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct SpeechModel {
    pub ready: bool,
    pub busy: bool,
    /// Megabytes to fetch.
    pub mb: u32,
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data = std::env::var_os("BERYL_DATA_DIR").map(PathBuf::from).or_else(|| app.path().app_data_dir().ok()).ok_or("no data folder")?;
    Ok(data.join("speech").join("whisper-base"))
}

fn have(app: &AppHandle) -> bool {
    dir(app).is_ok_and(|d| FILES.iter().all(|(n, size, _)| std::fs::metadata(d.join(n)).is_ok_and(|m| m.len() == *size)))
}

#[tauri::command]
#[specta::specta]
pub fn speech_model(app: AppHandle) -> SpeechModel {
    SpeechModel { ready: have(&app), busy: BUSY.load(Ordering::Relaxed), mb: (FILES.iter().map(|f| f.1).sum::<u64>() / 1_000_000) as u32 }
}

fn fetch(app: &AppHandle) -> Result<(), String> {
    let dir = dir(app)?;
    let total: u64 = FILES.iter().map(|f| f.1).sum();
    let (mut done, mut told) = (0u64, 0u32);
    for (name, size, sum) in FILES {
        let to = dir.join(name);
        if std::fs::metadata(&to).is_ok_and(|m| m.len() == *size) {
            done += size;
            continue;
        }
        std::fs::create_dir_all(to.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
        let part = to.with_extension("part");
        let r = ureq::get(&format!("{FROM}{name}")).call().map_err(|e| format!("the speech model could not be fetched: {e}"))?;
        let mut body = r.into_body().into_reader().take(size + 1);
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let (mut hash, mut got, mut buf) = (Sha256::new(), 0u64, vec![0u8; 256 * 1024]);
        loop {
            let n = body.read(&mut buf).map_err(|e| format!("the download stopped: {e}"))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            got += n as u64;
            let pct = ((done + got) * 100 / total) as u32;
            if pct != told {
                told = pct;
                let _ = app.emit("speech-model", pct);
            }
        }
        drop(out);
        let real: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != *size || !sum.is_empty() && real != *sum {
            let _ = std::fs::remove_file(&part);
            return Err("the speech model did not arrive whole; try again".into());
        }
        std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
        done += size;
    }
    Ok(())
}

/// Fetches the model, telling `speech-model` how far it is in percent.
#[tauri::command]
#[specta::specta]
pub async fn speech_fetch(app: AppHandle) -> Result<(), String> {
    if BUSY.swap(true, Ordering::Relaxed) {
        return Err("the speech model is already on its way".into());
    }
    let r = tauri::async_runtime::spawn_blocking(move || fetch(&app)).await.map_err(|e| e.to_string());
    BUSY.store(false, Ordering::Relaxed);
    r?
}

/// Where one of the model's files is. Only its own files have a name here.
pub fn file(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    if !FILES.iter().any(|f| f.0 == name) {
        return Err(format!("no speech file {name}"));
    }
    Ok(dir(app)?.join(name))
}
