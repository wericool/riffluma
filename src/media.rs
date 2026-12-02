use crate::{
    art::Scene,
    audio::{self, RATE, Track},
};
use anyhow::{Context, Result, bail};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::Duration,
};
use tempfile::TempPath;

#[cfg(test)]
pub static TEST_MEDIA: Mutex<()> = Mutex::new(());

static TOOL_DIR: Mutex<Option<tempfile::TempDir>> = Mutex::new(None);
// Dropped after UI workers have exited, including on an ordinary window close.
pub struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = TOOL_DIR.lock().map(|mut dir| dir.take());
    }
}
pub fn tool() -> Result<Command> {
    let mut slot = TOOL_DIR.lock().unwrap();
    if slot.is_none() {
        let dir = tempfile::Builder::new().prefix("RiffLuma-").tempdir()?;
        let mut gz = flate2::read::GzDecoder::new(&include_bytes!("../resources/media.exe.gz")[..]);
        let mut file = File::create(dir.path().join("media.exe"))?;
        std::io::copy(&mut gz, &mut file).context("Не удалось подготовить медиамодуль")?;
        file.flush()?;
        drop(file);
        *slot = Some(dir);
    }
    let mut cmd = Command::new(slot.as_ref().unwrap().path().join("media.exe"));
    cmd.creation_flags(0x0800_0000);
    Ok(cmd)
}

fn numbered_path(path: &Path, n: u64) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem} ({n}).mp4"))
}
pub fn suggested_output(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    (2..)
        .map(|n| numbered_path(&path, n))
        .find(|p| !p.exists())
        .unwrap()
}

#[derive(Clone, Copy)]
pub enum Destination<'a> {
    File(&'a Path),
    Unique(&'a Path),
}
impl Destination<'_> {
    fn path(&self) -> &Path {
        match self {
            Self::File(p) | Self::Unique(p) => p,
        }
    }
    fn publish(self, mut tmp: TempPath) -> Result<PathBuf> {
        let path = self.path();
        if matches!(self, Self::File(_)) {
            tmp.persist(path)
                .context("Не удалось записать готовый файл. Возможно, он открыт в плеере")?;
            return Ok(path.to_owned());
        }
        let mut candidate = path.to_owned();
        let mut suffix = 2u64;
        loop {
            match tmp.persist_noclobber(&candidate) {
                Ok(()) => return Ok(candidate),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    tmp = e.path;
                    candidate = numbered_path(path, suffix);
                    suffix += 1;
                }
                Err(e) => return Err(e).context("Не удалось записать готовый MP4"),
            }
        }
    }
}

pub fn export(
    track: &Track,
    scene: &Scene,
    range: std::ops::Range<usize>,
    kbps: u16,
    destination: Destination<'_>,
    cancel: &AtomicBool,
    progress: &AtomicU8,
) -> Result<PathBuf> {
    let path = destination.path();
    let (begin, end) = (range.start, range.end);
    if end > track.frames() || end.saturating_sub(begin) < RATE / 20 {
        bail!("Выберите фрагмент длиной хотя бы 0,05 секунды.");
    }
    if !matches!(kbps, 128 | 192 | 256) {
        bail!("Недопустимый битрейт аудио.");
    }
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
    {
        bail!("Для видео нужно расширение .mp4");
    }
    if matches!(destination, Destination::File(_))
        && path.exists()
        && path.canonicalize()? == track.source.canonicalize()?
    {
        bail!("Выберите другое имя, чтобы сохранить исходный файл.");
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp = tempfile::Builder::new()
        .prefix(".demo-")
        .suffix(".mp4")
        .tempfile_in(parent)?
        .into_temp_path();
    let (w, h) = scene.size();
    let fps = scene.fps();
    let step = RATE / fps;
    let len = end - begin;
    let count = len.div_ceil(step);
    let last = len - (count - 1) * step;
    let bsf = format!(
        "filter_units=remove_types=6,setts=duration='if(eq(N,{}),{last},{step})'",
        count - 1
    );
    let mut cmd = tool()?;
    cmd.args([
        "-hide_banner",
        "-v",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        &format!("{w}x{h}"),
        "-framerate",
        &fps.to_string(),
        "-i",
        "pipe:0",
        "-f",
        "s16le",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-skip_initial_bytes",
        &(begin * 4).to_string(),
        "-t",
        &format!("{:.9}", len as f64 / RATE as f64),
        "-i",
    ])
    .arg(track.pcm_path())
    .args([
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-af",
        &format!("atrim=end_sample={len}"),
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-tune",
        if scene.design.effect == crate::art::Effect::None {
            "stillimage"
        } else {
            "animation"
        },
    ]);
    if let Some(target) = scene.format.target_kbps {
        cmd.args([
            "-b:v",
            &format!("{target}k"),
            "-maxrate",
            &format!("{target}k"),
            "-bufsize",
            &format!("{}k", target * 2),
        ]);
    } else {
        let (crf, cap) = if fps == 1 { ("24", 64) } else { ("25", 270) };
        cmd.args([
            "-crf",
            crf,
            "-maxrate",
            &format!("{cap}k"),
            "-bufsize",
            &format!("{}k", cap * 2),
        ]);
    }
    cmd.args([
        "-pix_fmt",
        "yuv420p",
        "-profile:v",
        "baseline",
        "-g",
        &if fps == 1 { 240 } else { 3 * fps }.to_string(),
        "-bf",
        "0",
        "-fps_mode:v",
        "passthrough",
        "-enc_time_base:v",
        "1/48000",
        "-video_track_timescale",
        "48000",
        "-bsf:v",
        &bsf,
        "-c:a",
        "aac",
        "-b:a",
        &format!("{kbps}k"),
        "-fflags",
        "+bitexact",
        "-flags:a",
        "+bitexact",
        "-flags:v",
        "+bitexact",
        "-metadata",
        "encoder=",
        "-metadata:s:v:0",
        "encoder=",
        "-metadata:s:a:0",
        "encoder=",
        "-movflags",
        "+faststart",
        "-write_tmcd",
        "0",
    ])
    .arg(&tmp)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    if cancel.load(Ordering::Relaxed) {
        bail!("Экспорт отменён");
    }
    let mut child = cmd
        .spawn()
        .context("Не удалось запустить кодирование видео")?;
    let stderr = child.stderr.take().unwrap();
    let log = std::thread::spawn(move || {
        let mut message = String::new();
        let _ = std::io::BufReader::new(stderr)
            .take(16_384)
            .read_to_string(&mut message);
        message
    });
    let outcome = (|| -> Result<()> {
        let mut pipe = child.stdin.take().unwrap();
        let still = (scene.design.effect == crate::art::Effect::None)
            .then(|| scene.frame(&Default::default(), 0.));
        for n in 0..count {
            if cancel.load(Ordering::Relaxed) {
                bail!("Экспорт отменён");
            }
            if let Some(frame) = &still {
                pipe.write_all(frame.data())?;
            } else {
                let sig = audio::analyze(
                    track,
                    begin + n * step,
                    begin,
                    end,
                    scene.design.effect.uses_history(),
                );
                let frame = scene.frame(&sig, n as f32 / fps as f32);
                pipe.write_all(frame.data())?;
            }
            progress.store(((n + 1) * 96 / count) as u8, Ordering::Relaxed);
        }
        drop(pipe);
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("Экспорт отменён");
            }
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    bail!("Кодировщик завершился с ошибкой");
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    })();
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let details = log.join().unwrap_or_default();
    if cancel.load(Ordering::Relaxed) {
        bail!("Экспорт отменён");
    }
    outcome.with_context(|| format!("Не удалось сохранить MP4. {}", details.trim()))?;
    progress.store(98, Ordering::Relaxed);
    scrub(&tmp)?;
    if cancel.load(Ordering::Relaxed) {
        bail!("Экспорт отменён");
    }
    let saved = destination.publish(tmp)?;
    progress.store(100, Ordering::Relaxed);
    Ok(saved)
}

fn scrub(path: &Path) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let len = file.metadata()?.len();
    fn zero(file: &mut File, start: u64, mut bytes: u64) -> Result<()> {
        file.seek(SeekFrom::Start(start))?;
        let buf = [0; 4096];
        while bytes > 0 {
            let n = bytes.min(buf.len() as u64);
            file.write_all(&buf[..n as usize])?;
            bytes -= n;
        }
        Ok(())
    }
    fn boxes(file: &mut File, mut pos: u64, end: u64, depth: u8) -> Result<()> {
        if depth > 16 {
            bail!("Некорректная вложенность MP4");
        }
        while pos < end {
            if end - pos < 8 {
                bail!("Некорректный заголовок MP4");
            }
            file.seek(SeekFrom::Start(pos))?;
            let mut hdr = [0; 8];
            file.read_exact(&mut hdr)?;
            let n = u32::from_be_bytes(hdr[..4].try_into()?) as u64;
            let (size, header) = match n {
                0 => (end - pos, 8),
                1 => {
                    let mut b = [0; 8];
                    file.read_exact(&mut b)?;
                    (u64::from_be_bytes(b), 16)
                }
                _ => (n, 8),
            };
            if size < header || size > end - pos {
                bail!("Повреждённый блок MP4");
            }
            let data = pos + header;
            match &hdr[4..] {
                b"udta" | b"meta" | b"uuid" | b"free" | b"skip" => {
                    file.seek(SeekFrom::Start(pos + 4))?;
                    file.write_all(b"free")?;
                    zero(file, data, size - header)?;
                }
                b"hdlr" if size > header + 24 => zero(file, data + 24, size - header - 24)?,
                b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"edts" | b"dinf" | b"mvex"
                | b"moof" | b"traf" => boxes(file, data, pos + size, depth + 1)?,
                _ => {}
            }
            pos += size;
        }
        Ok(())
    }
    boxes(&mut file, 0, len, 0)?;
    file.flush()?;
    Ok(())
}
