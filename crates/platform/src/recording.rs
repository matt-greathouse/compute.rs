use super::*;
#[cfg(not(target_os = "macos"))]
use std::time::Instant;
use std::{
    fs,
    path::Path,
    sync::mpsc,
    thread::{self, JoinHandle},
};

pub struct Recording {
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<Result<PathBuf>>>,
}
impl Recording {
    pub fn start(days: u32) -> Result<Self> {
        let folder = home()?.join("recordings");
        private_dir(&folder)?;
        for item in fs::read_dir(&folder)?.flatten() {
            let p = item.path();
            if p.extension().is_some_and(|x| x == "mp4")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| uuid::Uuid::parse_str(s.trim_end_matches(".partial")).is_ok())
                && item
                    .metadata()?
                    .modified()?
                    .elapsed()
                    .unwrap_or_default()
                    .as_secs()
                    > u64::from(days) * 86400
            {
                let _ = fs::remove_file(p);
            }
        }
        let path = folder.join(format!("{}.mp4", uuid::Uuid::new_v4()));
        let (stop, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            let tmp = path.with_extension("partial.mp4");
            if let Err(e) = capture(&tmp, rx) {
                let _ = fs::remove_file(&tmp);
                #[cfg(target_os = "macos")]
                let _ = fs::remove_file(tmp.with_extension("mov"));
                return Err(e);
            }
            ensure!(fs::metadata(&tmp)?.len() > 0, "empty recording");
            fs::rename(tmp, &path)?;
            Ok(path)
        });
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
    pub fn finish(mut self) -> Result<PathBuf> {
        let _ = self.stop.send(());
        self.thread
            .take()
            .unwrap()
            .join()
            .map_err(|_| anyhow::anyhow!("recording failed"))?
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}
#[cfg(windows)]
fn capture(path: &Path, rx: mpsc::Receiver<()>) -> Result<()> {
    encode(path, rx, frame)
}
#[cfg(windows)]
fn encode(
    path: &Path,
    rx: mpsc::Receiver<()>,
    mut source: impl FnMut() -> Result<DynamicImage>,
) -> Result<()> {
    use windows_capture::encoder::*;
    let start = Instant::now();
    let mut img = source()?;
    let (w, h) = (img.width() & !1, img.height() & !1);
    let mut enc = VideoEncoder::new(
        VideoSettingsBuilder::new(w, h)
            .frame_rate(15)
            .sub_type(VideoSettingsSubType::H264),
        AudioSettingsBuilder::default().disabled(true),
        ContainerSettingsBuilder::default(),
        path,
    )?;
    loop {
        let tick = Instant::now();
        let mut buf = img.crop_imm(0, 0, w, h).to_rgba8().into_raw();
        for pixel in buf.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        enc.send_frame_buffer(&buf, (start.elapsed().as_nanos() / 100) as i64)?;
        if !matches!(
            rx.recv_timeout(Duration::from_millis(67).saturating_sub(tick.elapsed())),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            break;
        }
        img = source()?;
    }
    enc.finish()?;
    Ok(())
}
#[cfg(all(test, windows))]
#[test]
fn synthetic_recording() -> Result<()> {
    let path = std::env::temp_dir().join(format!("compute-test-{}.mp4", uuid::Uuid::new_v4()));
    let (tx, rx) = mpsc::channel();
    let mut seq = 0;
    let result = encode(&path, rx, || {
        seq += 1;
        if seq == 5 {
            tx.send(())?;
        }
        Ok(DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            320,
            240,
            image::Rgba([seq * 30, 45, 75, 255]),
        )))
    });
    let bytes = fs::read(&path);
    let _ = fs::remove_file(&path);
    result?;
    let bytes = bytes?;
    assert_eq!(&bytes[4..8], b"ftyp");
    assert!(bytes.windows(4).any(|w| w == b"moov"));
    assert!(bytes.windows(4).any(|w| w == b"mdat"));
    Ok(())
}
#[cfg(target_os = "macos")]
fn capture(path: &Path, rx: mpsc::Receiver<()>) -> Result<()> {
    let mov = path.with_extension("mov");
    let mut c = Command::new("/usr/sbin/screencapture")
        .args(["-v", "-C", "-x"])
        .arg(&mov)
        .spawn()?;
    let _ = rx.recv();
    if c.try_wait()?.is_none() {
        Command::new("kill")
            .args(["-INT", &c.id().to_string()])
            .status()?;
    }
    ensure!(c.wait()?.success(), "screen recording failed");
    let converted = Command::new("avconvert")
        .args(["--preset", "PresetHighestQuality", "--source"])
        .arg(&mov)
        .arg("--output")
        .arg(path)
        .status()?;
    ensure!(converted.success(), "MP4 export failed");
    fs::remove_file(mov)?;
    Ok(())
}
#[cfg(target_os = "linux")]
fn capture(path: &Path, rx: mpsc::Receiver<()>) -> Result<()> {
    use std::io::Write;
    // PipeWire grants one session per recording, not one grant per frame.
    let (recorder, frames) = primary()?.video_recorder()?;
    recorder.start()?;
    let next = || -> Result<image::RgbaImage> {
        let mut frame = frames.recv_timeout(Duration::from_secs(5))?;
        // Drain a faster producer while retaining the newest frame.
        for _ in 0..16 {
            if let Ok(newer) = frames.try_recv() {
                frame = newer
            } else {
                break;
            }
        }
        image::RgbaImage::from_raw(frame.width, frame.height, frame.raw)
            .context("unexpected recording pixel format")
    };
    let mut img = next()?;
    let (w, h) = img.dimensions();
    let mut c = Command::new("gst-launch-1.0")
        .args([
            "-q",
            "fdsrc",
            "!",
            "rawvideoparse",
            "format=rgba",
            &format!("width={w}"),
            &format!("height={h}"),
            "framerate=15/1",
            "!",
            "videoconvert",
            "!",
            "x264enc",
            "tune=zerolatency",
            "!",
            "mp4mux",
            "!",
            "filesink",
            &format!("location={}", path.display()),
        ])
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    let mut input = c.stdin.take().context("missing GStreamer stdin")?;
    let result = (|| -> Result<()> {
        loop {
            let t = Instant::now();
            input.write_all(&img)?;
            if !matches!(
                rx.recv_timeout(Duration::from_millis(67).saturating_sub(t.elapsed())),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
            img = next()?;
            ensure!(img.dimensions() == (w, h), "display size changed");
        }
        Ok(())
    })();
    let _ = recorder.stop();
    drop(input);
    ensure!(c.wait()?.success(), "GStreamer recording failed");
    result
}
