use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use mm_media::resolve_ffmpeg_binary;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::{AppService, AppServiceConfig, HeadlessDesktopShellHooks};

pub(super) struct TestApp {
    pub app: AppService,
    pub dir: tempfile::TempDir,
    pub hooks: Arc<HeadlessDesktopShellHooks>,
}

pub(super) fn open_app() -> TestApp {
    let dir = tempfile::tempdir().expect("temp dir");
    let hooks = Arc::new(HeadlessDesktopShellHooks::default());
    let mut config = AppServiceConfig::in_memory_for_testing(dir.path());
    config.shell_hooks = Some(hooks.clone());
    let app = AppService::open(config).expect("open app");
    TestApp { app, dir, hooks }
}

pub(super) fn write_wav(path: &Path, duration_ms: u32) {
    let sample_rate = 44_100_u32;
    let frames = u64::from(sample_rate) * u64::from(duration_ms) / 1000;
    let mut data = vec![0_u8; frames as usize * 4];
    for frame in 0..frames as usize {
        let sample =
            ((frame as f64 / f64::from(sample_rate)) * 440.0 * std::f64::consts::TAU).sin();
        let value = (sample * 12_000.0) as i16;
        let bytes = value.to_le_bytes();
        let offset = frame * 4;
        data[offset..offset + 2].copy_from_slice(&bytes);
        data[offset + 2..offset + 4].copy_from_slice(&bytes);
    }
    let data_len = data.len() as u32;
    let mut body = Vec::new();
    body.extend_from_slice(b"RIFF");
    body.extend_from_slice(&(36 + data_len).to_le_bytes());
    body.extend_from_slice(b"WAVE");
    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&16_u32.to_le_bytes());
    body.extend_from_slice(&1_u16.to_le_bytes());
    body.extend_from_slice(&2_u16.to_le_bytes());
    body.extend_from_slice(&sample_rate.to_le_bytes());
    body.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    body.extend_from_slice(&4_u16.to_le_bytes());
    body.extend_from_slice(&16_u16.to_le_bytes());
    body.extend_from_slice(b"data");
    body.extend_from_slice(&data_len.to_le_bytes());
    body.extend_from_slice(&data);
    std::fs::write(path, body).expect("write wav");
}

pub(super) fn ffmpeg() -> PathBuf {
    resolve_ffmpeg_binary().expect("ffmpeg binary")
}

pub(super) fn convert(input: &Path, output: &Path, codec_args: &[&str]) {
    let status = Command::new(ffmpeg())
        .arg("-y")
        .arg("-hide_banner")
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(input)
        .args(codec_args)
        .arg(output)
        .status()
        .expect("spawn ffmpeg");
    assert!(status.success(), "ffmpeg failed for {}", output.display());
}

pub(super) const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub(super) fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let chunk = u32::from_be_bytes([0, bytes[index], bytes[index + 1], bytes[index + 2]]);
        for shift in [18, 12, 6, 0] {
            out.push(TABLE[((chunk >> shift) & 0x3f) as usize] as char);
        }
        index += 3;
    }
    let rest = bytes.len() - index;
    if rest == 1 {
        let chunk = u32::from(bytes[index]) << 16;
        out.push(TABLE[((chunk >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((chunk >> 12) & 0x3f) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rest == 2 {
        let chunk = (u32::from(bytes[index]) << 16) | (u32::from(bytes[index + 1]) << 8);
        out.push(TABLE[((chunk >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((chunk >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((chunk >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
    out
}

pub(super) struct Loopback {
    pub base: String,
}

pub(super) async fn serve_loopback<F>(handler: F) -> Loopback
where
    F: Fn(&str, &str, &str) -> String + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handler = Arc::new(handler);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0_u8; 4096];
                let header_end = loop {
                    let n = socket.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
                        break pos + 4;
                    }
                    if buf.len() > 1024 * 1024 {
                        return;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let length = head.lines().find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                });
                let length = length.unwrap_or(0);
                while buf.len() < header_end + length {
                    let n = socket.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body =
                    String::from_utf8_lossy(&buf[header_end..(header_end + length).min(buf.len())])
                        .to_string();
                let mut parts = head.lines().next().unwrap_or("").split_whitespace();
                let method = parts.next().unwrap_or("GET").to_owned();
                let path = parts.next().unwrap_or("/").to_owned();
                let response = handler(&method, &path, &body);
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    Loopback {
        base: format!("http://127.0.0.1:{port}"),
    }
}

pub(super) fn http_json(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub(super) fn http_sse(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub(super) fn mcp_json(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nmcp-session-id: sess-1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
