#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod art;
mod audio;
mod effects;
mod fonts;
mod lettering;
mod media;
mod preferences;
mod timeline;
mod ui;
mod video;

use anyhow::{Context, Result, bail};
use art::{CaptionPos, Cover, Design, EFFECTS, Fonts, Scene};
use eframe::egui;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU8},
};

fn render(args: &[OsString]) -> Result<()> {
    if args.len() < 2 {
        bail!("Укажите исходный трек и путь к видео MP4");
    }
    let source = Path::new(&args[0]);
    let out = Path::new(&args[1]);
    let mut design = Design {
        title: ui::title_from_path(source),
        ..Default::default()
    };
    let fonts = Fonts::load()?;
    let mut video = video::VideoSettings::default();
    let (mut start, mut end, mut cover, mut kbps) = (0f64, None, None, 192u16);
    let mut iter = args[2..].iter();
    while let Some(k) = iter.next() {
        let key = k.to_str().context("Недопустимый параметр")?;
        let v = iter.next().context("Укажите значение параметра")?;
        let string = v.to_string_lossy();
        match key {
            "--artist" => design.artist = string.into_owned(),
            "--title" => design.title = string.into_owned(),
            "--cover" => cover = Some(Cover::load(Path::new(v))?),
            "--style" => {
                design.effect = EFFECTS
                    .iter()
                    .find(|e| e.2 == string)
                    .context("Неизвестный эффект")?
                    .0
            }
            "--font" => {
                design.font = fonts::CaptionFont::ALL
                    .into_iter()
                    .find(|f| f.name().eq_ignore_ascii_case(&string) && fonts.available(*f))
                    .context("Шрифт не установлен или не поддерживается")?;
            }
            "--edge" => {
                video.edge = string.parse()?;
                video.manual = true;
            }
            "--fps" => {
                video.fps = string.parse()?;
                video.manual = true;
            }
            "--video-kbps" => {
                video.bitrate = string.parse()?;
                video.manual = true;
            }
            "--aspect" => {
                video.aspect = match string.as_ref() {
                    "cover" => video::Aspect::Cover,
                    "1:1" => video::Aspect::Square,
                    "16:9" => video::Aspect::Landscape,
                    "9:16" => video::Aspect::Portrait,
                    _ => bail!("Неизвестные пропорции кадра"),
                };
                video.manual = true;
            }
            "--color" => {
                let hex = string.trim_start_matches('#');
                if hex.len() != 6 || !hex.is_ascii() {
                    bail!("Цвет задаётся шестью знаками RGB");
                }
                design.accent = [
                    u8::from_str_radix(&hex[0..2], 16)?,
                    u8::from_str_radix(&hex[2..4], 16)?,
                    u8::from_str_radix(&hex[4..6], 16)?,
                ];
            }
            "--intensity" => design.intensity = number(&string, 0.3, 1.6)? as f32,
            "--size" => design.text_scale = number(&string, 0.65, 1.45)? as f32,
            "--placement" => {
                design.bottom = match string.as_ref() {
                    "bottom" => true,
                    "full" => false,
                    _ => bail!("Укажите full или bottom"),
                }
            }
            "--text-position" => {
                design.caption = match string.as_ref() {
                    "top" => CaptionPos::Top,
                    "center" => CaptionPos::Center,
                    "bottom" => CaptionPos::Bottom,
                    _ => bail!("Укажите top, center или bottom"),
                }
            }
            "--start" => start = number(&string, 0., f64::MAX)?,
            "--end" => end = Some(number(&string, 0., f64::MAX)?),
            "--kbps" => kbps = string.parse()?,
            _ => bail!("Неизвестный параметр {key}"),
        }
    }
    if !video.valid() {
        bail!("Недопустимые параметры видео");
    }
    let cancel = AtomicBool::new(false);
    let t = audio::Track::load(source, &cancel)?;
    let scene = Scene::new(&design, cover.as_deref(), &fonts, &video);
    media::export(
        &t,
        &scene,
        ui::sample(start)..ui::sample(end.unwrap_or_else(|| t.seconds())),
        kbps,
        media::Destination::File(out),
        &cancel,
        &AtomicU8::new(0),
    )
    .map(|_| ())
}
fn number(s: &str, min: f64, max: f64) -> Result<f64> {
    let n: f64 = s.parse()?;
    if !n.is_finite() || n < min || n > max {
        bail!("Значение вне диапазона");
    }
    Ok(n)
}
fn run(args: &[OsString]) -> Result<()> {
    let _runtime = media::Runtime;
    if args.first().is_some_and(|x| x == "--render") {
        return render(&args[1..]);
    }
    let measure_startup = args.first().is_some_and(|x| x == "--measure-startup");
    let initial = args
        .iter()
        .filter(|_| !measure_startup)
        .map(PathBuf::from)
        .collect();
    let fonts = Fonts::load()?;
    let icon = image::load_from_memory_with_format(
        include_bytes!("../resources/riffluma.ico"),
        image::ImageFormat::Ico,
    )?
    .to_rgba8();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([989., 711.])
        .with_min_inner_size([540., 520.])
        .with_drag_and_drop(true);
    viewport = viewport.with_icon(egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    });
    let opts = eframe::NativeOptions {
        viewport,
        vsync: true,
        ..Default::default()
    };
    eframe::run_native(
        "RiffLuma",
        opts,
        Box::new(move |cc| {
            Ok(Box::new(ui::Studio::new(
                &cc.egui_ctx,
                fonts,
                initial,
                measure_startup,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Err(e) = run(&args) {
        let message = format!("{e:#}");
        eprintln!("{message}");
        if args
            .first()
            .is_none_or(|a| a != "--render" && a != "--measure-startup")
        {
            rfd::MessageDialog::new()
                .set_title("RiffLuma")
                .set_description(&message)
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
        std::process::exit(1);
    }
}
