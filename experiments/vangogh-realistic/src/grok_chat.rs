use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn grok(payload: &Value, key: &str, raw_path: &Path, timeout_seconds: u32) -> Result<Value> {
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail-with-body",
            "--max-time",
            &timeout_seconds.to_string(),
            "--config",
            "-",
            "--header",
            "Content-Type: application/json",
        ])
        .arg("https://api.x.ai/v1/chat/completions")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Streaming the configuration also supports payloads larger than one process argument.
    let mut stdin = child.stdin.take().ok_or("no curl stdin")?;
    let written = writeln!(
        stdin,
        "header = {}\ndata-binary = {}",
        serde_json::to_string(&format!("Authorization: Bearer {key}"))?,
        serde_json::to_string(&payload.to_string())?
    );
    drop(stdin);
    let result = child.wait_with_output()?;
    fs::write(raw_path, &result.stdout)?;
    if !result.status.success() {
        return Err(format!(
            "Grok request failed ({}), response at {}",
            result.status,
            raw_path.display()
        )
        .into());
    }
    written?;
    Ok(serde_json::from_slice(&result.stdout)?)
}
