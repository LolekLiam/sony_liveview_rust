use std::io::{Read, Write};
use reqwest::blocking::Client;
use serde_json::Value;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

const CAMERA_API: &str = "http://192.168.122.1:10000/sony/camera";

fn start_liveview() -> String {
    let client = Client::new();
    let payload = serde_json::json!({
        "method": "startLiveview",
        "params": [],
        "id": 1,
        "version": "1.0"
    });
    let resp: Value = client.post(CAMERA_API).json(&payload).send().unwrap().json().unwrap();
    resp["result"][0].as_str().unwrap().to_string()
}

fn main() {
    let stream_url = start_liveview();
    println!("Liveview URL: {}", stream_url);

    let mut resp = reqwest::blocking::get(&stream_url)
        .expect("Failed to open MJPEG stream");

    let mut ffmpeg = Command::new("ffmpeg")
        .args(&[
            "-f", "mjpeg",
            "-i", "pipe:0",
            "-vf", "format=yuv420p",
            "-vcodec", "rawvideo",
            "-pix_fmt", "yuv420p",
            "-f", "v4l2",
            "/dev/video10",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .expect("Failed to start ffmpeg");

    let mut stdin = ffmpeg.stdin.take().unwrap();

    // Phase 1: pipe raw bytes directly to FFmpeg until we've seen at least
    // one complete JPEG frame (FFD8...FFD9). This lets FFmpeg probe the
    // stream and open the output without any reconnection or prebuffering.
    println!("Probing stream...");
    let mut probe_buf = [0u8; 4 * 1024];
    let mut seen_soi = false;
    'probe: loop {
        let n = resp.read(&mut probe_buf).expect("read error during probe");
        if n == 0 { panic!("Stream ended during probe"); }
        let chunk = &probe_buf[..n];

        // Forward everything to FFmpeg during probe phase
        stdin.write_all(chunk).expect("write error during probe");

        // Scan for SOI (FFD8) then EOI (FFD9)
        for i in 0..chunk.len().saturating_sub(1) {
            if !seen_soi && chunk[i] == 0xFF && chunk[i+1] == 0xD8 {
                seen_soi = true;
            } else if seen_soi && chunk[i] == 0xFF && chunk[i+1] == 0xD9 {
                // We've forwarded at least one complete frame — FFmpeg can probe now
                println!("Stream probed, switching to live mode.");
                break 'probe;
            }
        }
    }
    stdin.flush().unwrap();

    // Phase 2: parse complete frames and use a latest-frame slot so that
    // after a WiFi stall we always show the newest frame, not stale backlog
    let latest: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
    let latest_r = Arc::clone(&latest);
    let latest_w = Arc::clone(&latest);

    // Unit signal channel, bound 1 — signals collapse if writer is busy
    let (tx, rx) = mpsc::sync_channel::<()>(1);

    let reader_thread = thread::spawn(move || {
        let mut buf = [0u8; 4 * 1024];
        let mut frame: Vec<u8> = Vec::with_capacity(64 * 1024);
        let mut in_frame = false;
        let mut prev_byte = 0u8;

        loop {
            let n = match resp.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };

            for &byte in &buf[..n] {
                if !in_frame {
                    if prev_byte == 0xFF && byte == 0xD8 {
                        in_frame = true;
                        frame.clear();
                        frame.push(0xFF);
                        frame.push(0xD8);
                    }
                } else {
                    frame.push(byte);
                    if prev_byte == 0xFF && byte == 0xD9 {
                        // Complete frame
                        *latest_r.lock().unwrap() = Some(frame.clone());
                        let _ = tx.try_send(());
                        frame.clear();
                        in_frame = false;
                    }
                }
                prev_byte = byte;
            }
        }
    });

    let writer_thread = thread::spawn(move || {
        for () in rx {
            if let Some(f) = latest_w.lock().unwrap().take() {
                if stdin.write_all(&f).is_err() { return; }
                let _ = stdin.flush();
            }
        }
    });

    reader_thread.join().unwrap();
    writer_thread.join().unwrap();
    ffmpeg.wait().unwrap();
}