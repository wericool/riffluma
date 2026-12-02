use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use memmap2::Mmap;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tempfile::NamedTempFile;

pub const RATE: usize = 48_000;
pub const BANDS: usize = 36;
const BLOCK: usize = 48;

pub struct Track {
    pub source: PathBuf,
    pcm: Mmap,
    file: NamedTempFile,
    peaks: Vec<Vec<Envelope>>,
    spectrum: Vec<[u8; BANDS]>,
}
#[derive(Clone, Copy, Default)]
struct Envelope {
    peak: u16,
    power: f32,
}
impl Envelope {
    fn from_pcm(p: &[i16]) -> Self {
        let mut peak = 0;
        let mut sum = 0u64;
        for &s in p {
            peak = peak.max(s.unsigned_abs());
            sum += (s as i32 * s as i32) as u64;
        }
        Self {
            peak,
            power: sum as f32 / (p.len().max(1) as f32 * 32768.0 * 32768.0),
        }
    }
    fn merge(blocks: &[Self]) -> Self {
        let mut peak = 0;
        let mut sum = 0.;
        for b in blocks {
            peak = peak.max(b.peak);
            sum += b.power;
        }
        Self {
            peak,
            power: sum / blocks.len().max(1) as f32,
        }
    }
}

impl Track {
    pub fn load(path: &Path, cancelled: &AtomicBool) -> Result<Self> {
        let file = NamedTempFile::new().context("Не удалось создать временный файл для звука")?;
        let mut cmd = crate::media::tool()?;
        cmd.args(["-v", "error", "-nostdin", "-y", "-i"])
            .arg(path)
            .args([
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-map_metadata",
                "-1",
                "-ac",
                "2",
                "-ar",
                "48000",
                "-c:a",
                "pcm_s16le",
                "-f",
                "s16le",
            ])
            .arg(file.path())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn()?;
        let errors = child.stderr.take().unwrap();
        let log = std::thread::spawn(move || {
            // Drain the pipe even if a damaged source emits many diagnostics.
            let mut last = String::new();
            for line in
                std::io::BufRead::lines(std::io::BufReader::new(errors)).map_while(Result::ok)
            {
                last = line.chars().take(500).collect();
            }
            last
        });
        let result = loop {
            if cancelled.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("Загрузка отменена");
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            std::thread::sleep(Duration::from_millis(18));
        };
        let details = log.join().unwrap_or_default();
        if !result.success() || file.as_file().metadata()?.len() < 4 {
            bail!("Не удалось прочитать аудиодорожку. {details}");
        }
        // The decoder has exited. The private file stays alive and read-only for the entire mapping.
        let pcm = unsafe { Mmap::map(file.as_file())? };
        let samples: &[i16] =
            bytemuck::try_cast_slice(&pcm).map_err(|_| anyhow::anyhow!("Неполный аудиокадр"))?;
        let first = samples
            .chunks(BLOCK * 2)
            .map(Envelope::from_pcm)
            .collect::<Vec<_>>();
        let mut peaks = vec![first];
        while peaks.last().unwrap().len() > 1 {
            let next = peaks
                .last()
                .unwrap()
                .chunks(2)
                .map(Envelope::merge)
                .collect();
            peaks.push(next);
        }
        let mut spectrum = Vec::new();
        for frame in (0..samples.len() / 2).step_by(RATE / 15) {
            if cancelled.load(Ordering::Relaxed) {
                bail!("Загрузка отменена");
            }
            let sig = analyze_pcm(samples, frame, 0, samples.len() / 2);
            spectrum.push(sig.bands.map(|v| (v * 255.).round() as u8));
        }
        Ok(Self {
            source: path.to_owned(),
            pcm,
            file,
            peaks,
            spectrum,
        })
    }
    pub fn samples(&self) -> &[i16] {
        bytemuck::cast_slice(&self.pcm)
    }
    pub fn frames(&self) -> usize {
        self.pcm.len() / 4
    }
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / RATE as f64
    }
    pub fn pcm_path(&self) -> &Path {
        self.file.path()
    }
    pub fn levels(&self, begin: usize, end: usize) -> (f32, f32) {
        if begin >= self.frames() {
            return (0., 0.);
        }
        let end = end.max(begin + 1).min(self.frames());
        let width = end - begin;
        let level = (width / (4 * BLOCK)).max(1).ilog2() as usize;
        let value = if width < BLOCK {
            Envelope::from_pcm(&self.samples()[begin * 2..end * 2])
        } else {
            let step = BLOCK << level;
            let bins = &self.peaks[level];
            Envelope::merge(&bins[begin / step..end.div_ceil(step).min(bins.len())])
        };
        (
            value.peak as f32 / 32768.,
            (value.power.sqrt() * 1.5).min(1.),
        )
    }
}

pub struct Signal {
    pub bands: [f32; BANDS],
    pub wave: [(f32, f32); 96],
    pub level: f32,
    pub history: [[u8; BANDS]; 48],
}

impl Default for Signal {
    fn default() -> Self {
        Self {
            bands: [0.; BANDS],
            wave: [(0., 0.); 96],
            level: 0.,
            history: [[0; BANDS]; 48],
        }
    }
}

pub fn analyze(track: &Track, frame: usize, first: usize, end: usize, history: bool) -> Signal {
    let mut sig = analyze_pcm(track.samples(), frame, first, end);
    if history {
        let current = frame / (RATE / 15);
        for (i, column) in sig.history.iter_mut().enumerate() {
            if let Some(slot) = current.checked_sub(47 - i)
                && slot * (RATE / 15) >= first + 512
                && slot * (RATE / 15) + 1536 <= end
                && let Some(data) = track.spectrum.get(slot)
            {
                *column = *data;
            }
        }
        sig.history[47] = sig.bands.map(|v| (v * 255.) as u8);
    }
    sig
}
fn analyze_pcm(samples: &[i16], frame: usize, first: usize, end: usize) -> Signal {
    static HANN: LazyLock<[f32; 2048]> = LazyLock::new(|| {
        std::array::from_fn(|i| 0.5 - 0.5 * (i as f32 * std::f32::consts::TAU / 2047.).cos())
    });
    let mut sig = Signal::default();
    let mut data = [0f32; 2048];
    let mut energy = 0.;
    let end = end.min(samples.len() / 2);
    for (i, bin) in data.iter_mut().enumerate() {
        let n = frame as isize + i as isize - 512;
        if n < first as isize || n >= end as isize {
            continue;
        }
        let l = samples[n as usize * 2] as f32 / 32768.;
        let r = samples[n as usize * 2 + 1] as f32 / 32768.;
        *bin = (0.62 * l + 0.38 * r) * HANN[i];
        energy += (l * l + r * r) * 0.5;
        let index = i * sig.wave.len() / 2048;
        if l.abs() + r.abs() > sig.wave[index].0.abs() + sig.wave[index].1.abs() {
            sig.wave[index] = (l, r);
        }
    }
    sig.level = (energy / 2048.).sqrt().sqrt().min(1.);
    let bins = microfft::real::rfft_2048(&mut data);
    for (i, band) in sig.bands.iter_mut().enumerate() {
        let hz = |index: usize| 42. * (17_000f32 / 42.).powf(index as f32 / BANDS as f32);
        let bin =
            |index: usize| ((hz(index) * 2048. / RATE as f32).round() as usize).clamp(1, 1023);
        let lo = bin(i);
        let hi = bin(i + 1).max(lo + 1);
        let mag = bins[lo..hi]
            .iter()
            .map(|v| v.re * v.re + v.im * v.im)
            .fold(0., f32::max)
            .sqrt()
            / 400.;
        *band = ((1. + mag * 30.).ln() / 3.5).clamp(0., 1.);
    }
    sig
}

#[derive(Default)]
struct Transport {
    track: Option<Arc<Track>>,
    pos: f64,
    end: usize,
    playing: bool,
    error: Option<String>,
}
#[derive(Default)]
pub struct Player {
    state: Arc<Mutex<Transport>>,
    stream: Option<cpal::Stream>,
}
impl Player {
    pub fn position(&self) -> (usize, bool) {
        let s = self.state.lock().unwrap();
        (s.pos as usize, s.playing)
    }
    pub fn pause(&self) {
        self.state.lock().unwrap().playing = false;
    }
    pub fn take_error(&self) -> Option<String> {
        self.state.lock().unwrap().error.take()
    }
    pub fn seek(&self, frame: usize) {
        let mut s = self.state.lock().unwrap();
        s.pos = frame as f64;
        if frame >= s.end {
            s.playing = false;
        }
    }
    pub fn limit(&self, end: usize) {
        let mut s = self.state.lock().unwrap();
        s.end = end;
        if s.pos >= end as f64 {
            s.playing = false;
        }
    }
    pub fn clear(&self) {
        *self.state.lock().unwrap() = Transport::default();
    }
    pub fn set_track(&self, track: Arc<Track>) {
        let end = track.frames();
        *self.state.lock().unwrap() = Transport {
            track: Some(track),
            end,
            ..Default::default()
        };
    }
    pub fn play(&mut self, from: usize, to: usize) -> Result<()> {
        if self.stream.is_none() {
            let device = cpal::default_host()
                .default_output_device()
                .context("Windows не нашла устройство вывода звука")?;
            let config = device.default_output_config()?;
            let ty = config.sample_format();
            let config = config.config();
            let stream = match ty {
                cpal::SampleFormat::F32 => self.connect::<f32>(&device, &config)?,
                cpal::SampleFormat::I16 => self.connect::<i16>(&device, &config)?,
                cpal::SampleFormat::U16 => self.connect::<u16>(&device, &config)?,
                cpal::SampleFormat::I32 => self.connect::<i32>(&device, &config)?,
                _ => bail!("Формат устройства воспроизведения не поддерживается"),
            };
            stream.play()?;
            self.stream = Some(stream);
        }
        let mut s = self.state.lock().unwrap();
        s.pos = from as f64;
        s.end = to;
        s.playing = from < to;
        Ok(())
    }
    fn connect<T: cpal::SizedSample + cpal::FromSample<f32>>(
        &self,
        device: &cpal::Device,
        config: &cpal::StreamConfig,
    ) -> Result<cpal::Stream> {
        let shared = self.state.clone();
        let errors = shared.clone();
        let channels = config.channels as usize;
        let step = RATE as f64 / config.sample_rate.0 as f64;
        Ok(device.build_output_stream(
            config,
            move |output: &mut [T], _| {
                let mut s = shared.lock().unwrap();
                output.fill(T::from_sample(0.0));
                if !s.playing {
                    return;
                }
                let Some(track) = s.track.clone() else {
                    return;
                };
                let end = s.end.min(track.frames());
                let pcm = track.samples();
                for frame in output.chunks_mut(channels) {
                    let i = s.pos as usize;
                    if i >= end {
                        s.pos = end as f64;
                        s.playing = false;
                        break;
                    }
                    let next = (i + 1).min(end - 1);
                    let mix = (s.pos - i as f64) as f32;
                    let sample = |ch| {
                        let a = pcm[2 * i + ch] as f32;
                        let b = pcm[2 * next + ch] as f32;
                        (a + (b - a) * mix) / 32768.
                    };
                    let (l, r) = (sample(0usize), sample(1usize));
                    frame[0] = T::from_sample(if channels == 1 { (l + r) * 0.5 } else { l });
                    if channels > 1 {
                        frame[1] = T::from_sample(r);
                    }
                    s.pos = (s.pos + step).min(end as f64);
                }
            },
            move |e| {
                let mut s = errors.lock().unwrap();
                s.playing = false;
                s.error = Some(format!("Воспроизведение остановлено. {e}"));
            },
            None,
        )?)
    }
}
