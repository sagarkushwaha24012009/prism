use prism_config::ConfigPaths;
use prism_core::logging::{init_logger, LogLevel};
use prism_core::wallpaper::WallpaperKind;
use prism_core::{log_info, PrismError, PrismResult};
use prism_media::mf_video::{optimize_video_h264, probe_video_and_thumbnail};
use prism_media::wic::{decode_animated_gif, decode_static_image, save_bgra_as_png};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct ProbeResultJson {
    width: u32,
    height: u32,
    fps: f32,
    duration_ms: u64,
    thumbnail_path: Option<String>,
}

fn main() {
    let paths = ConfigPaths::resolve();
    init_logger("prism-media-worker", Some(paths.logs_dir), LogLevel::Info);

    let args: Vec<String> = std::env::args().collect();
    let res = run(&args);
    if let Err(e) = res {
        eprintln!(
            "{{\"error\":{}}}",
            serde_json::to_string(&e.to_string()).unwrap_or_default()
        );
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> PrismResult<()> {
    if args.len() >= 3 && args[1] == "--probe" {
        let input = PathBuf::from(&args[2]);
        let thumb_out = args
            .get(4)
            .filter(|_| args.get(3).map(String::as_str) == Some("--thumb"))
            .map(PathBuf::from);
        return cmd_probe(&input, thumb_out.as_deref());
    }

    if args.len() >= 7 && args[1] == "--optimize" {
        let input = PathBuf::from(&args[2]);
        let output = PathBuf::from(&args[3]);
        let max_w: u32 = args[4]
            .parse()
            .map_err(|_| PrismError::InvalidArgument("Invalid max_w".into()))?;
        let max_h: u32 = args[5]
            .parse()
            .map_err(|_| PrismError::InvalidArgument("Invalid max_h".into()))?;
        let fps: u32 = args[6]
            .parse()
            .map_err(|_| PrismError::InvalidArgument("Invalid fps".into()))?;
        log_info!(
            "Optimizing {} -> {} ({}x{} @ {}fps)",
            input.display(),
            output.display(),
            max_w,
            max_h,
            fps
        );
        optimize_video_h264(&input, &output, max_w, max_h, fps)?;
        println!(
            "{{\"ok\":true,\"output\":{}}}",
            serde_json::to_string(&output).unwrap_or_default()
        );
        return Ok(());
    }

    if args.len() >= 3 && args[1] == "--write-ico" {
        let out = PathBuf::from(&args[2]);
        prism_system::icon::write_prism_ico(&out)?;
        println!(
            "{{\"ok\":true,\"ico\":{}}}",
            serde_json::to_string(&out).unwrap_or_default()
        );
        return Ok(());
    }

    Err(PrismError::InvalidArgument(
        "Usage: PRISM.Media.exe --probe <file> [--thumb <out.png>] | --optimize <in> <out> <w> <h> <fps> | --write-ico <out.ico>".into(),
    ))
}

fn cmd_probe(input: &Path, thumb_out: Option<&Path>) -> PrismResult<()> {
    let kind = WallpaperKind::from_path(input).ok_or_else(|| {
        PrismError::Unsupported(format!("Unsupported media extension: {}", input.display()))
    })?;

    let result = match kind {
        WallpaperKind::Image => {
            let full = decode_static_image(input, None)?;
            if let Some(tp) = thumb_out {
                let thumb = decode_static_image(input, Some((320, 180)))?;
                save_bgra_as_png(tp, thumb.width, thumb.height, &thumb.bgra)?;
            }
            ProbeResultJson {
                width: full.width,
                height: full.height,
                fps: 0.0,
                duration_ms: 0,
                thumbnail_path: thumb_out.map(|p| p.to_string_lossy().to_string()),
            }
        }
        WallpaperKind::AnimatedGif => {
            let gif = decode_animated_gif(input)?;
            if let (Some(tp), Some(first)) = (thumb_out, gif.frames.first()) {
                save_bgra_as_png(tp, gif.width, gif.height, &first.bgra)?;
            }
            let duration_ms: u64 = gif.frames.iter().map(|f| f.delay_ms as u64).sum();
            ProbeResultJson {
                width: gif.width,
                height: gif.height,
                fps: if duration_ms > 0 {
                    (gif.frames.len() as f32 / (duration_ms as f32 / 1000.0)).clamp(1.0, 60.0)
                } else {
                    10.0
                },
                duration_ms,
                thumbnail_path: thumb_out.map(|p| p.to_string_lossy().to_string()),
            }
        }
        WallpaperKind::Video => {
            let (meta, frame_opt) = probe_video_and_thumbnail(input, thumb_out.is_some())?;
            if let (Some(tp), Some(pixels)) = (thumb_out, frame_opt) {
                save_bgra_as_png(tp, meta.width, meta.height, &pixels)?;
            }
            ProbeResultJson {
                width: meta.width,
                height: meta.height,
                fps: meta.fps,
                duration_ms: meta.duration_ms,
                thumbnail_path: thumb_out.map(|p| p.to_string_lossy().to_string()),
            }
        }
    };

    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
