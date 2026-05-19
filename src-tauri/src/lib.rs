use bzip2::read::BzDecoder;
use bzip2::write::BzEncoder;
use bzip2::Compression as BzCompression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression as GzCompression;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat, ImageReader, RgbImage};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tar::Archive as TarArchive;
use tar::Builder as TarBuilder;
use walkdir::WalkDir;
use xz2::read::XzDecoder;
use xz2::write::XzEncoder;
use zip::{write::FileOptions, CompressionMethod, ZipArchive, ZipWriter};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PathInfo {
    name: String,
    path: String,
    size: u64,
    is_dir: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompressResult {
    output_path: String,
    original_size: u64,
    final_size: u64,
    files_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtractResult {
    output_folder: String,
    extracted: usize,
    files: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConvertImagesResult {
    output_folder: String,
    converted: usize,
    failed: usize,
    files: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConvertVideosResult {
    output_folder: String,
    converted: usize,
    failed: usize,
    files: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DefaultFolders {
    archive: String,
    images: String,
    videos: String,
    extract: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadedFile {
    name: String,
    bytes: Vec<u8>,
}

fn expand_output_path(raw: &str) -> PathBuf {
    let mut path = raw.to_string();

    if let Ok(user_profile) = env::var("USERPROFILE") {
        path = path.replace("%USERPROFILE%", &user_profile);
    }

    if let Ok(home) = env::var("HOME") {
        path = path.replace("$HOME", &home);
        path = path.replace("~", &home);
    }

    let separator = std::path::MAIN_SEPARATOR.to_string();
    path = path.replace("/", &separator);

    PathBuf::from(path)
}

#[cfg(target_os = "windows")]
fn default_downloads_folder() -> PathBuf {
    if let Ok(user_profile) = env::var("USERPROFILE") {
        return PathBuf::from(user_profile).join("Downloads");
    }

    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(target_os = "android")]
fn default_downloads_folder() -> PathBuf {
    PathBuf::from("/storage/emulated/0/Download")
}

#[cfg(target_os = "ios")]
fn default_downloads_folder() -> PathBuf {
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(not(any(target_os = "windows", target_os = "android", target_os = "ios")))]
fn default_downloads_folder() -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home).join("Downloads");
    }

    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[tauri::command]
fn get_default_folders() -> DefaultFolders {
    let downloads = default_downloads_folder();

    DefaultFolders {
        archive: downloads.join("ReiZip").to_string_lossy().to_string(),
        images: downloads.join("ReiZip Imagens").to_string_lossy().to_string(),
        videos: downloads.join("ReiZip Videos").to_string_lossy().to_string(),
        extract: downloads.join("ReiZip Extraido").to_string_lossy().to_string(),
    }
}

fn path_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "arquivo".to_string())
}

fn path_size(path: &Path) -> Result<u64, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;

    if metadata.is_file() {
        return Ok(metadata.len());
    }

    let mut total = 0u64;

    for entry in WalkDir::new(path) {
        let entry = entry.map_err(|error| error.to_string())?;
        let metadata = entry.metadata().map_err(|error| error.to_string())?;

        if metadata.is_file() {
            total += metadata.len();
        }
    }

    Ok(total)
}

fn count_files(path: &Path) -> Result<usize, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;

    if metadata.is_file() {
        return Ok(1);
    }

    let mut total = 0usize;

    for entry in WalkDir::new(path) {
        let entry = entry.map_err(|error| error.to_string())?;
        let metadata = entry.metadata().map_err(|error| error.to_string())?;

        if metadata.is_file() {
            total += 1;
        }
    }

    Ok(total)
}

fn validate_selected_paths(paths: &[String]) -> Result<(u64, usize), String> {
    if paths.is_empty() {
        return Err("Nenhum arquivo foi selecionado.".to_string());
    }

    let mut original_size = 0u64;
    let mut files_count = 0usize;

    for raw_path in paths {
        let path = PathBuf::from(raw_path);

        if !path.exists() {
            return Err(format!("Caminho não encontrado: {}", raw_path));
        }

        original_size += path_size(&path)?;
        files_count += count_files(&path)?;
    }

    Ok((original_size, files_count))
}

fn zip_entry_name(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<String>>()
        .join("/")
}

fn base_path_for(path: &Path) -> &Path {
    if path.is_file() {
        path.parent().unwrap_or_else(|| Path::new(""))
    } else {
        path.parent().unwrap_or_else(|| path)
    }
}

fn add_path_to_zip(
    zip: &mut ZipWriter<File>,
    selected_path: &Path,
    base_path: &Path,
    output_path: &Path,
) -> Result<(), String> {
    let file_options = FileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);

    let dir_options = FileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .unix_permissions(0o755);

    for entry in WalkDir::new(selected_path) {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();

        if path == output_path {
            continue;
        }

        let relative_path = path
            .strip_prefix(base_path)
            .map_err(|error| error.to_string())?;

        if relative_path.as_os_str().is_empty() {
            continue;
        }

        let mut zip_name = zip_entry_name(relative_path);

        if entry.file_type().is_dir() {
            if !zip_name.ends_with('/') {
                zip_name.push('/');
            }

            zip.add_directory(zip_name, dir_options)
                .map_err(|error| error.to_string())?;
        } else {
            zip.start_file(zip_name, file_options)
                .map_err(|error| error.to_string())?;

            let mut file = File::open(path).map_err(|error| error.to_string())?;
            let mut buffer = [0u8; 1024 * 64];

            loop {
                let bytes_read = file.read(&mut buffer).map_err(|error| error.to_string())?;

                if bytes_read == 0 {
                    break;
                }

                zip.write_all(&buffer[..bytes_read])
                    .map_err(|error| error.to_string())?;
            }
        }
    }

    Ok(())
}

fn add_path_to_tar<W: Write>(
    tar: &mut TarBuilder<W>,
    selected_path: &Path,
    base_path: &Path,
    output_path: &Path,
) -> Result<(), String> {
    for entry in WalkDir::new(selected_path) {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();

        if path == output_path {
            continue;
        }

        let relative_path = path
            .strip_prefix(base_path)
            .map_err(|error| error.to_string())?;

        if relative_path.as_os_str().is_empty() {
            continue;
        }

        if entry.file_type().is_dir() {
            tar.append_dir(relative_path, path)
                .map_err(|error| error.to_string())?;
        } else {
            tar.append_path_with_name(path, relative_path)
                .map_err(|error| error.to_string())?;
        }
    }

    Ok(())
}

fn create_zip(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let mut zip = ZipWriter::new(output_file);

    for raw_path in paths {
        let path = PathBuf::from(raw_path);
        let base = base_path_for(&path);
        add_path_to_zip(&mut zip, &path, base, output)?;
    }

    zip.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn create_tar(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let mut tar = TarBuilder::new(output_file);

    for raw_path in paths {
        let path = PathBuf::from(raw_path);
        let base = base_path_for(&path);
        add_path_to_tar(&mut tar, &path, base, output)?;
    }

    tar.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn create_tar_gz(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let encoder = GzEncoder::new(output_file, GzCompression::default());
    let mut tar = TarBuilder::new(encoder);

    for raw_path in paths {
        let path = PathBuf::from(raw_path);
        let base = base_path_for(&path);
        add_path_to_tar(&mut tar, &path, base, output)?;
    }

    tar.finish().map_err(|error| error.to_string())?;
    let encoder = tar.into_inner().map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn create_tar_xz(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let encoder = XzEncoder::new(output_file, 6);
    let mut tar = TarBuilder::new(encoder);

    for raw_path in paths {
        let path = PathBuf::from(raw_path);
        let base = base_path_for(&path);
        add_path_to_tar(&mut tar, &path, base, output)?;
    }

    tar.finish().map_err(|error| error.to_string())?;
    let encoder = tar.into_inner().map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn create_tar_bz2(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let encoder = BzEncoder::new(output_file, BzCompression::default());
    let mut tar = TarBuilder::new(encoder);

    for raw_path in paths {
        let path = PathBuf::from(raw_path);
        let base = base_path_for(&path);
        add_path_to_tar(&mut tar, &path, base, output)?;
    }

    tar.finish().map_err(|error| error.to_string())?;
    let encoder = tar.into_inner().map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn ensure_single_file(paths: &[String], format_name: &str) -> Result<PathBuf, String> {
    if paths.len() != 1 {
        return Err(format!(
            "{} compacta apenas um arquivo por vez. Use TAR.GZ, TAR.XZ ou TAR.BZ2 para vários arquivos ou pastas.",
            format_name.to_uppercase()
        ));
    }

    let path = PathBuf::from(&paths[0]);

    if !path.exists() {
        return Err(format!("Caminho não encontrado: {}", paths[0]));
    }

    if !path.is_file() {
        return Err(format!(
            "{} compacta apenas arquivo único. Para pasta, use TAR.GZ, TAR.XZ ou TAR.BZ2.",
            format_name.to_uppercase()
        ));
    }

    Ok(path)
}

fn compress_single_gz(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let input_path = ensure_single_file(&paths, "gz")?;
    let mut input_file = File::open(input_path).map_err(|error| error.to_string())?;
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let mut encoder = GzEncoder::new(output_file, GzCompression::default());

    std::io::copy(&mut input_file, &mut encoder).map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn compress_single_xz(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let input_path = ensure_single_file(&paths, "xz")?;
    let mut input_file = File::open(input_path).map_err(|error| error.to_string())?;
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let mut encoder = XzEncoder::new(output_file, 6);

    std::io::copy(&mut input_file, &mut encoder).map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn compress_single_bz2(paths: Vec<String>, output: &Path) -> Result<(), String> {
    let input_path = ensure_single_file(&paths, "bz2")?;
    let mut input_file = File::open(input_path).map_err(|error| error.to_string())?;
    let output_file = File::create(output).map_err(|error| error.to_string())?;
    let mut encoder = BzEncoder::new(output_file, BzCompression::default());

    std::io::copy(&mut input_file, &mut encoder).map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())?;
    Ok(())
}

fn normalize_archive_format(format: &str) -> String {
    format.trim().to_lowercase().replace('_', ".")
}

fn is_supported_image_file(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };

    matches!(
        extension.to_lowercase().as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "bmp"
            | "tif"
            | "tiff"
            | "ico"
            | "tga"
            | "qoi"
            | "pnm"
            | "ppm"
            | "pgm"
            | "pbm"
            | "pam"
            | "hdr"
    )
}

fn collect_image_files(paths: Vec<String>) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();

    for raw_path in paths {
        let path = PathBuf::from(&raw_path);

        if !path.exists() {
            return Err(format!("Caminho não encontrado: {}", raw_path));
        }

        if path.is_file() {
            if is_supported_image_file(&path) {
                files.push(path);
            }
            continue;
        }

        if path.is_dir() {
            for entry in WalkDir::new(&path) {
                let entry = entry.map_err(|error| error.to_string())?;
                let entry_path = entry.path().to_path_buf();

                if entry_path.is_file() && is_supported_image_file(&entry_path) {
                    files.push(entry_path);
                }
            }
        }
    }

    Ok(files)
}

fn output_format_from_string(format: &str) -> Result<ImageFormat, String> {
    match format.to_lowercase().as_str() {
        "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
        "png" => Ok(ImageFormat::Png),
        "webp" => Ok(ImageFormat::WebP),
        "gif" => Ok(ImageFormat::Gif),
        "bmp" => Ok(ImageFormat::Bmp),
        "ico" => Ok(ImageFormat::Ico),
        "tif" | "tiff" => Ok(ImageFormat::Tiff),
        "tga" => Ok(ImageFormat::Tga),
        "pnm" | "ppm" | "pgm" | "pbm" | "pam" => Ok(ImageFormat::Pnm),
        "hdr" => Ok(ImageFormat::Hdr),
        "qoi" => Ok(ImageFormat::Qoi),
        "avif" => Err("AVIF está na interface, mas ainda não está habilitado no backend Rust atual.".to_string()),
        "exr" => Err("EXR está na interface, mas ainda não está habilitado no backend Rust atual.".to_string()),
        "dds" => Err("DDS está na interface, mas ainda não está habilitado no backend Rust atual.".to_string()),
        "farbfeld" => Err("Farbfeld está na interface, mas ainda não está habilitado no backend Rust atual.".to_string()),
        other => Err(format!("Formato de saída ainda não suportado: {}", other)),
    }
}

fn extension_from_format(format: &str) -> Result<&'static str, String> {
    match format.to_lowercase().as_str() {
        "jpg" | "jpeg" => Ok("jpg"),
        "png" => Ok("png"),
        "webp" => Ok("webp"),
        "gif" => Ok("gif"),
        "bmp" => Ok("bmp"),
        "ico" => Ok("ico"),
        "tif" | "tiff" => Ok("tiff"),
        "tga" => Ok("tga"),
        "pnm" | "ppm" | "pgm" | "pbm" | "pam" => Ok("pnm"),
        "hdr" => Ok("hdr"),
        "qoi" => Ok("qoi"),
        "avif" => Ok("avif"),
        "exr" => Ok("exr"),
        "dds" => Ok("dds"),
        "farbfeld" => Ok("ff"),
        other => Err(format!("Extensão não suportada: {}", other)),
    }
}

fn sanitize_stem(name: &str) -> String {
    let invalid = ['<', '>', ':', '"', '|', '?', '*', '/', '\\'];

    let mut clean = name
        .chars()
        .map(|ch| if invalid.contains(&ch) { '_' } else { ch })
        .collect::<String>();

    while clean.contains("  ") {
        clean = clean.replace("  ", " ");
    }

    let clean = clean.trim();

    if clean.is_empty() {
        "arquivo".to_string()
    } else {
        clean.chars().take(120).collect()
    }
}

fn unique_output_path(folder: &Path, stem: &str, extension: &str, avoid_overwrite: bool) -> PathBuf {
    let clean_stem = sanitize_stem(stem);
    let mut path = folder.join(format!("{}.{}", clean_stem, extension));

    if !avoid_overwrite {
        return path;
    }

    let mut counter = 1usize;

    while path.exists() {
        path = folder.join(format!("{} ({}).{}", clean_stem, counter, extension));
        counter += 1;
    }

    path
}

fn resize_image(image: DynamicImage, resize_mode: &str, max_size: u32) -> DynamicImage {
    let max_size = max_size.clamp(64, 12000);
    let (width, height) = image.dimensions();

    if width == 0 || height == 0 {
        return image;
    }

    match resize_mode {
        "max-width" => {
            if width <= max_size {
                image
            } else {
                let new_height = ((height as f64) * (max_size as f64 / width as f64)).round() as u32;
                image.resize_exact(max_size, new_height.max(1), FilterType::Lanczos3)
            }
        }
        "max-height" => {
            if height <= max_size {
                image
            } else {
                let new_width = ((width as f64) * (max_size as f64 / height as f64)).round() as u32;
                image.resize_exact(new_width.max(1), max_size, FilterType::Lanczos3)
            }
        }
        "square" => image.resize_to_fill(max_size, max_size, FilterType::Lanczos3),
        _ => image,
    }
}

fn flatten_alpha_to_white(image: &DynamicImage) -> RgbImage {
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut rgb = RgbImage::new(width, height);

    for (x, y, pixel) in rgba.enumerate_pixels() {
        let alpha = pixel[3] as f32 / 255.0;
        let r = (pixel[0] as f32 * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let g = (pixel[1] as f32 * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let b = (pixel[2] as f32 * alpha + 255.0 * (1.0 - alpha)).round() as u8;

        rgb.put_pixel(x, y, image::Rgb([r, g, b]));
    }

    rgb
}

fn save_image(
    image: &DynamicImage,
    output_path: &Path,
    format_name: &str,
    quality: u8,
    keep_transparency: bool,
) -> Result<(), String> {
    let format = output_format_from_string(format_name)?;
    let quality = quality.clamp(1, 100);

    if matches!(format, ImageFormat::Jpeg) {
        let file = File::create(output_path).map_err(|error| error.to_string())?;
        let mut encoder = JpegEncoder::new_with_quality(file, quality);
        let rgb = flatten_alpha_to_white(image);

        encoder
            .encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|error| error.to_string())?;

        return Ok(());
    }

    let image_to_save =
        if !keep_transparency && matches!(format, ImageFormat::Png | ImageFormat::WebP) {
            DynamicImage::ImageRgb8(flatten_alpha_to_white(image))
        } else {
            image.clone()
        };

    image_to_save
        .save_with_format(output_path, format)
        .map_err(|error| error.to_string())
}

fn is_supported_video_file(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };

    matches!(
        extension.to_lowercase().as_str(),
        "mp4"
            | "mkv"
            | "mov"
            | "avi"
            | "webm"
            | "flv"
            | "wmv"
            | "m4v"
            | "ts"
            | "mts"
            | "m2ts"
            | "3gp"
            | "ogv"
            | "mpeg"
            | "mpg"
    )
}

fn collect_video_files(paths: Vec<String>) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();

    for raw_path in paths {
        let path = PathBuf::from(&raw_path);

        if !path.exists() {
            return Err(format!("Caminho não encontrado: {}", raw_path));
        }

        if path.is_file() {
            if is_supported_video_file(&path) {
                files.push(path);
            }
            continue;
        }

        if path.is_dir() {
            for entry in WalkDir::new(&path) {
                let entry = entry.map_err(|error| error.to_string())?;
                let entry_path = entry.path().to_path_buf();

                if entry_path.is_file() && is_supported_video_file(&entry_path) {
                    files.push(entry_path);
                }
            }
        }
    }

    Ok(files)
}

fn is_audio_output(format: &str) -> bool {
    matches!(format.to_lowercase().as_str(), "mp3" | "m4a" | "wav" | "ogg")
}

fn video_extension_from_format(format: &str) -> Result<&'static str, String> {
    match format.to_lowercase().as_str() {
        "mp4" => Ok("mp4"),
        "webm" => Ok("webm"),
        "mkv" => Ok("mkv"),
        "mov" => Ok("mov"),
        "avi" => Ok("avi"),
        "gif" => Ok("gif"),
        "mp3" => Ok("mp3"),
        "m4a" => Ok("m4a"),
        "wav" => Ok("wav"),
        "ogg" => Ok("ogg"),
        other => Err(format!("Formato de vídeo/áudio não suportado: {}", other)),
    }
}

fn ensure_ffmpeg_available() -> Result<(), String> {
    let status = Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| {
            "FFmpeg não encontrado. Instale o FFmpeg ou coloque o ffmpeg.exe no PATH do Windows."
                .to_string()
        })?;

    if !status.success() {
        return Err("FFmpeg foi encontrado, mas não respondeu corretamente.".to_string());
    }

    Ok(())
}

fn run_ffmpeg(args: Vec<String>) -> Result<(), String> {
    let output = Command::new("ffmpeg")
        .args(&args)
        .output()
        .map_err(|error| format!("Erro ao executar FFmpeg: {}", error))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr
            .lines()
            .rev()
            .take(10)
            .collect::<Vec<&str>>()
            .into_iter()
            .rev()
            .collect::<Vec<&str>>()
            .join("\n");

        return Err(format!("FFmpeg falhou:\n{}", message));
    }

    Ok(())
}

fn resolved_video_options(
    preset: &str,
    resolution: &str,
    crf: u8,
    audio_bitrate: &str,
    target_size_mb: Option<u64>,
) -> (String, u8, String) {
    match preset {
        "discord" => ("720".to_string(), 28, "96k".to_string()),
        "discord-basic" => ("1080".to_string(), 24, "128k".to_string()),
        "discord-nitro" => ("1080".to_string(), 22, "160k".to_string()),
        "whatsapp" => ("720".to_string(), 28, "96k".to_string()),
        "small" => ("480".to_string(), 32, "96k".to_string()),
        "high" => (resolution.to_string(), 20, "160k".to_string()),
        "audio" => (resolution.to_string(), crf, audio_bitrate.to_string()),
        _ => {
            if let Some(target) = target_size_mb {
                if target <= 10 {
                    ("720".to_string(), 28, "96k".to_string())
                } else if target <= 50 {
                    ("1080".to_string(), 24, "128k".to_string())
                } else {
                    (resolution.to_string(), crf, audio_bitrate.to_string())
                }
            } else {
                (resolution.to_string(), crf, audio_bitrate.to_string())
            }
        }
    }
}

fn build_scale_filter(resolution: &str, output_format: &str) -> Option<String> {
    let target = match resolution {
        "1080" => Some("1080"),
        "720" => Some("720"),
        "480" => Some("480"),
        "360" => Some("360"),
        _ => None,
    };

    if output_format == "gif" {
        return Some(match target {
            Some(height) => format!("fps=12,scale=-2:{}", height),
            None => "fps=12".to_string(),
        });
    }

    target.map(|height| format!("scale=-2:{}", height))
}

fn ffmpeg_speed_preset(speed: &str) -> &str {
    match speed {
        "ultrafast" => "ultrafast",
        "medium" => "medium",
        "slow" => "slow",
        _ => "fast",
    }
}

fn parse_audio_bitrate_kbps(audio_bitrate: &str) -> u64 {
    match audio_bitrate {
        "96k" => 96,
        "128k" => 128,
        "160k" => 160,
        "copy" => 128,
        "none" => 0,
        _ => 128,
    }
}

fn convert_one_video(
    input_path: &Path,
    output_path: &Path,
    output_format: &str,
    preset: &str,
    resolution: &str,
    crf: u8,
    audio_bitrate: &str,
    speed: &str,
    fast_start: bool,
    target_size_mb: Option<u64>,
) -> Result<(), String> {
    let mut format = output_format.to_lowercase();

    if preset == "audio" && !is_audio_output(&format) {
        format = "mp3".to_string();
    }

    let (resolution, crf, audio_bitrate) =
        resolved_video_options(preset, resolution, crf, audio_bitrate, target_size_mb);

    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input_path.to_string_lossy().to_string(),
    ];

    if is_audio_output(&format) {
        args.push("-vn".to_string());

        match format.as_str() {
            "mp3" => {
                args.push("-c:a".to_string());
                args.push("libmp3lame".to_string());
                args.push("-b:a".to_string());
                args.push(if audio_bitrate == "copy" || audio_bitrate == "none" {
                    "160k".to_string()
                } else {
                    audio_bitrate
                });
            }
            "m4a" => {
                args.push("-c:a".to_string());
                args.push("aac".to_string());
                args.push("-b:a".to_string());
                args.push(if audio_bitrate == "copy" || audio_bitrate == "none" {
                    "160k".to_string()
                } else {
                    audio_bitrate
                });
            }
            "wav" => {
                args.push("-c:a".to_string());
                args.push("pcm_s16le".to_string());
            }
            "ogg" => {
                args.push("-c:a".to_string());
                args.push("libvorbis".to_string());
                args.push("-b:a".to_string());
                args.push(if audio_bitrate == "copy" || audio_bitrate == "none" {
                    "160k".to_string()
                } else {
                    audio_bitrate
                });
            }
            _ => {}
        }

        args.push(output_path.to_string_lossy().to_string());
        return run_ffmpeg(args);
    }

    if let Some(filter) = build_scale_filter(&resolution, &format) {
        args.push("-vf".to_string());
        args.push(filter);
    }

    let target_size_mb = target_size_mb.unwrap_or(0);
    let use_target_bitrate = target_size_mb > 0
        && matches!(preset, "discord" | "discord-basic" | "discord-nitro")
        && matches!(format.as_str(), "mp4" | "mkv" | "mov" | "webm");

    match format.as_str() {
        "mp4" | "mkv" | "mov" => {
            args.push("-c:v".to_string());
            args.push("libx264".to_string());
            args.push("-preset".to_string());
            args.push(ffmpeg_speed_preset(speed).to_string());
            args.push("-pix_fmt".to_string());
            args.push("yuv420p".to_string());

            if use_target_bitrate {
                let input_size = fs::metadata(input_path).map_err(|error| error.to_string())?.len();
                let target_bytes = target_size_mb * 1024 * 1024;
                let ratio = (target_bytes as f64 / input_size.max(1) as f64).clamp(0.08, 0.95);
                let estimated_video_kbps = if target_size_mb <= 10 {
                    700
                } else if target_size_mb <= 50 {
                    2200
                } else {
                    6500
                };
                let audio_kbps = parse_audio_bitrate_kbps(&audio_bitrate);
                let video_kbps = ((estimated_video_kbps as f64 * ratio.max(0.45)) as u64).max(260);

                args.push("-b:v".to_string());
                args.push(format!("{}k", video_kbps));
                args.push("-maxrate".to_string());
                args.push(format!("{}k", (video_kbps as f64 * 1.25) as u64));
                args.push("-bufsize".to_string());
                args.push(format!("{}k", (video_kbps * 2).max(520)));

                if audio_kbps == 0 {
                    args.push("-an".to_string());
                }
            } else {
                args.push("-crf".to_string());
                args.push(crf.clamp(16, 36).to_string());
            }
        }
        "webm" => {
            args.push("-c:v".to_string());
            args.push("libvpx-vp9".to_string());

            if use_target_bitrate {
                let bitrate = if target_size_mb <= 10 {
                    "700k"
                } else if target_size_mb <= 50 {
                    "2200k"
                } else {
                    "6500k"
                };

                args.push("-b:v".to_string());
                args.push(bitrate.to_string());
            } else {
                args.push("-b:v".to_string());
                args.push("0".to_string());
                args.push("-crf".to_string());
                args.push(crf.clamp(16, 40).to_string());
            }
        }
        "avi" => {
            args.push("-c:v".to_string());
            args.push("mpeg4".to_string());
            args.push("-q:v".to_string());
            args.push(match crf {
                0..=22 => "3".to_string(),
                23..=28 => "5".to_string(),
                _ => "8".to_string(),
            });
        }
        "gif" => {
            args.push("-loop".to_string());
            args.push("0".to_string());
            args.push(output_path.to_string_lossy().to_string());
            return run_ffmpeg(args);
        }
        _ => {
            return Err(format!("Formato de vídeo não suportado: {}", format));
        }
    }

    match audio_bitrate.as_str() {
        "none" => {
            args.push("-an".to_string());
        }
        "copy" => {
            args.push("-c:a".to_string());
            args.push("copy".to_string());
        }
        bitrate => {
            args.push("-c:a".to_string());

            if format == "webm" {
                args.push("libopus".to_string());
            } else {
                args.push("aac".to_string());
            }

            args.push("-b:a".to_string());
            args.push(bitrate.to_string());
        }
    }

    if fast_start && matches!(format.as_str(), "mp4" | "mov") {
        args.push("-movflags".to_string());
        args.push("+faststart".to_string());
    }

    args.push(output_path.to_string_lossy().to_string());
    run_ffmpeg(args)
}

fn app_uploads_folder() -> Result<PathBuf, String> {
    let base = env::temp_dir().join("ReiZipUploads");
    fs::create_dir_all(&base).map_err(|error| error.to_string())?;
    Ok(base)
}

fn unique_temp_upload_path(folder: &Path, file_name: &str) -> PathBuf {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "arquivo".to_string());

    let extension = Path::new(file_name)
        .extension()
        .map(|ext| ext.to_string_lossy().to_string())
        .unwrap_or_else(|| "bin".to_string());

    let clean_stem = sanitize_stem(&stem);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);

    folder.join(format!("{}_{}.{}", clean_stem, millis, extension))
}

#[tauri::command]
fn import_uploaded_files(files: Vec<UploadedFile>) -> Result<Vec<PathInfo>, String> {
    if files.is_empty() {
        return Err("Nenhum arquivo foi recebido.".to_string());
    }

    let folder = app_uploads_folder()?;
    let mut imported = Vec::new();

    for file in files {
        if file.bytes.is_empty() {
            continue;
        }

        let output = unique_temp_upload_path(&folder, &file.name);
        fs::write(&output, &file.bytes).map_err(|error| error.to_string())?;
        let metadata = fs::metadata(&output).map_err(|error| error.to_string())?;

        imported.push(PathInfo {
            name: path_name(&output),
            path: output.to_string_lossy().to_string(),
            size: metadata.len(),
            is_dir: false,
        });
    }

    if imported.is_empty() {
        return Err("Nenhum arquivo válido foi importado.".to_string());
    }

    Ok(imported)
}

#[tauri::command]
fn describe_paths(paths: Vec<String>) -> Result<Vec<PathInfo>, String> {
    let mut items = Vec::new();

    for raw_path in paths {
        let path = PathBuf::from(&raw_path);

        if !path.exists() {
            return Err(format!("Caminho não encontrado: {}", raw_path));
        }

        let metadata = fs::metadata(&path).map_err(|error| error.to_string())?;

        items.push(PathInfo {
            name: path_name(&path),
            path: path.to_string_lossy().to_string(),
            size: path_size(&path)?,
            is_dir: metadata.is_dir(),
        });
    }

    Ok(items)
}

#[tauri::command]
fn compress_zip(paths: Vec<String>, output_path: String) -> Result<CompressResult, String> {
    compress_archive(paths, output_path, "zip".to_string())
}

#[tauri::command]
fn compress_archive(
    paths: Vec<String>,
    output_path: String,
    output_format: String,
) -> Result<CompressResult, String> {
    let (original_size, files_count) = validate_selected_paths(&paths)?;
    let output = expand_output_path(&output_path);
    let format = normalize_archive_format(&output_format);

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    match format.as_str() {
        "zip" => create_zip(paths, &output)?,
        "tar" => create_tar(paths, &output)?,
        "tar.gz" | "tgz" => create_tar_gz(paths, &output)?,
        "tar.xz" | "txz" => create_tar_xz(paths, &output)?,
        "tar.bz2" | "tbz" => create_tar_bz2(paths, &output)?,
        "gz" => compress_single_gz(paths, &output)?,
        "xz" => compress_single_xz(paths, &output)?,
        "bz2" => compress_single_bz2(paths, &output)?,
        other => {
            return Err(format!(
                "Formato de compactação ainda não suportado pelo backend: {}",
                other
            ))
        }
    }

    let final_size = fs::metadata(&output)
        .map_err(|error| error.to_string())?
        .len();

    Ok(CompressResult {
        output_path: output.to_string_lossy().to_string(),
        original_size,
        final_size,
        files_count,
    })
}

#[tauri::command]
fn convert_images(
    paths: Vec<String>,
    output_format: String,
    output_folder: String,
    quality: u8,
    resize_mode: String,
    max_size: u32,
    keep_transparency: bool,
    keep_metadata: bool,
    avoid_overwrite: bool,
) -> Result<ConvertImagesResult, String> {
    let _ = keep_metadata;

    if paths.is_empty() {
        return Err("Nenhuma imagem foi selecionada.".to_string());
    }

    let output_folder = expand_output_path(&output_folder);
    fs::create_dir_all(&output_folder).map_err(|error| error.to_string())?;

    let image_files = collect_image_files(paths)?;

    if image_files.is_empty() {
        return Err("Nenhuma imagem compatível foi encontrada.".to_string());
    }

    let extension = extension_from_format(&output_format)?;

    let mut converted = 0usize;
    let mut failed = 0usize;
    let mut output_files = Vec::new();

    for input_path in image_files {
        let stem = input_path
            .file_stem()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "imagem".to_string());

        let output_path = unique_output_path(&output_folder, &stem, extension, avoid_overwrite);

        let image = match ImageReader::open(&input_path)
            .map_err(|error| error.to_string())
            .and_then(|reader| reader.with_guessed_format().map_err(|error| error.to_string()))
            .and_then(|reader| reader.decode().map_err(|error| error.to_string()))
        {
            Ok(image) => image,
            Err(_) => {
                failed += 1;
                continue;
            }
        };

        let image = resize_image(image, &resize_mode, max_size);

        match save_image(
            &image,
            &output_path,
            &output_format,
            quality,
            keep_transparency,
        ) {
            Ok(_) => {
                converted += 1;
                output_files.push(output_path.to_string_lossy().to_string());
            }
            Err(_) => {
                failed += 1;
            }
        }
    }

    Ok(ConvertImagesResult {
        output_folder: output_folder.to_string_lossy().to_string(),
        converted,
        failed,
        files: output_files,
    })
}

#[tauri::command]
fn convert_videos(
    paths: Vec<String>,
    output_format: String,
    output_folder: String,
    preset: String,
    resolution: String,
    crf: u8,
    audio_bitrate: String,
    speed: String,
    target_size_mb: Option<u64>,
    avoid_overwrite: bool,
    fast_start: bool,
) -> Result<ConvertVideosResult, String> {
    if paths.is_empty() {
        return Err("Nenhum vídeo foi selecionado.".to_string());
    }

    #[cfg(target_os = "android")]
    {
        return Err(
            "Vídeos no Android ainda precisam de FFmpeg mobile embutido. Por enquanto, use a aba Vídeos no Windows com FFmpeg instalado."
                .to_string(),
        );
    }

    ensure_ffmpeg_available()?;

    let output_folder = expand_output_path(&output_folder);
    fs::create_dir_all(&output_folder).map_err(|error| error.to_string())?;

    let video_files = collect_video_files(paths)?;

    if video_files.is_empty() {
        return Err("Nenhum vídeo compatível foi encontrado.".to_string());
    }

    let mut final_format = output_format.to_lowercase();

    if preset == "audio" && !is_audio_output(&final_format) {
        final_format = "mp3".to_string();
    }

    let extension = video_extension_from_format(&final_format)?;

    let mut converted = 0usize;
    let mut failed = 0usize;
    let mut output_files = Vec::new();

    for input_path in video_files {
        let stem = input_path
            .file_stem()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "video".to_string());

        let output_path = unique_output_path(&output_folder, &stem, extension, avoid_overwrite);

        match convert_one_video(
            &input_path,
            &output_path,
            &final_format,
            &preset,
            &resolution,
            crf,
            &audio_bitrate,
            &speed,
            fast_start,
            target_size_mb,
        ) {
            Ok(_) => {
                converted += 1;
                output_files.push(output_path.to_string_lossy().to_string());
            }
            Err(_) => {
                failed += 1;
            }
        }
    }

    Ok(ConvertVideosResult {
        output_folder: output_folder.to_string_lossy().to_string(),
        converted,
        failed,
        files: output_files,
    })
}

fn extract_zip_file(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let file = File::open(input_path).map_err(|error| error.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut extracted = Vec::new();

    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|error| error.to_string())?;
        let Some(name) = file.enclosed_name().map(|path| path.to_path_buf()) else {
            continue;
        };

        let output_path = output_folder.join(name);

        if file.name().ends_with('/') {
            fs::create_dir_all(&output_path).map_err(|error| error.to_string())?;
            continue;
        }

        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }

        let mut output_file = File::create(&output_path).map_err(|error| error.to_string())?;
        std::io::copy(&mut file, &mut output_file).map_err(|error| error.to_string())?;

        extracted.push(output_path.to_string_lossy().to_string());
    }

    Ok(extracted)
}

fn extract_tar_file(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let file = File::open(input_path).map_err(|error| error.to_string())?;
    let mut archive = TarArchive::new(file);
    archive.unpack(output_folder).map_err(|error| error.to_string())?;

    let mut extracted = Vec::new();

    for entry in WalkDir::new(output_folder) {
        let entry = entry.map_err(|error| error.to_string())?;

        if entry.path().is_file() {
            extracted.push(entry.path().to_string_lossy().to_string());
        }
    }

    Ok(extracted)
}

fn extract_tar_gz_file(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let file = File::open(input_path).map_err(|error| error.to_string())?;
    let decoder = GzDecoder::new(file);
    let mut archive = TarArchive::new(decoder);
    archive.unpack(output_folder).map_err(|error| error.to_string())?;

    let mut extracted = Vec::new();

    for entry in WalkDir::new(output_folder) {
        let entry = entry.map_err(|error| error.to_string())?;

        if entry.path().is_file() {
            extracted.push(entry.path().to_string_lossy().to_string());
        }
    }

    Ok(extracted)
}

fn extract_tar_xz_file(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let file = File::open(input_path).map_err(|error| error.to_string())?;
    let decoder = XzDecoder::new(file);
    let mut archive = TarArchive::new(decoder);
    archive.unpack(output_folder).map_err(|error| error.to_string())?;

    let mut extracted = Vec::new();

    for entry in WalkDir::new(output_folder) {
        let entry = entry.map_err(|error| error.to_string())?;

        if entry.path().is_file() {
            extracted.push(entry.path().to_string_lossy().to_string());
        }
    }

    Ok(extracted)
}

fn extract_tar_bz2_file(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let file = File::open(input_path).map_err(|error| error.to_string())?;
    let decoder = BzDecoder::new(file);
    let mut archive = TarArchive::new(decoder);
    archive.unpack(output_folder).map_err(|error| error.to_string())?;

    let mut extracted = Vec::new();

    for entry in WalkDir::new(output_folder) {
        let entry = entry.map_err(|error| error.to_string())?;

        if entry.path().is_file() {
            extracted.push(entry.path().to_string_lossy().to_string());
        }
    }

    Ok(extracted)
}

fn decompress_single_gz(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let input_file = File::open(input_path).map_err(|error| error.to_string())?;
    let mut decoder = GzDecoder::new(input_file);

    let stem = input_path
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "arquivo_extraido".to_string());

    fs::create_dir_all(output_folder).map_err(|error| error.to_string())?;
    let output_path = unique_output_path(output_folder, &stem, "bin", true);
    let mut output_file = File::create(&output_path).map_err(|error| error.to_string())?;

    std::io::copy(&mut decoder, &mut output_file).map_err(|error| error.to_string())?;

    Ok(vec![output_path.to_string_lossy().to_string()])
}

fn decompress_single_xz(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let input_file = File::open(input_path).map_err(|error| error.to_string())?;
    let mut decoder = XzDecoder::new(input_file);

    let stem = input_path
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "arquivo_extraido".to_string());

    fs::create_dir_all(output_folder).map_err(|error| error.to_string())?;
    let output_path = unique_output_path(output_folder, &stem, "bin", true);
    let mut output_file = File::create(&output_path).map_err(|error| error.to_string())?;

    std::io::copy(&mut decoder, &mut output_file).map_err(|error| error.to_string())?;

    Ok(vec![output_path.to_string_lossy().to_string()])
}

fn decompress_single_bz2(input_path: &Path, output_folder: &Path) -> Result<Vec<String>, String> {
    let input_file = File::open(input_path).map_err(|error| error.to_string())?;
    let mut decoder = BzDecoder::new(input_file);

    let stem = input_path
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "arquivo_extraido".to_string());

    fs::create_dir_all(output_folder).map_err(|error| error.to_string())?;
    let output_path = unique_output_path(output_folder, &stem, "bin", true);
    let mut output_file = File::create(&output_path).map_err(|error| error.to_string())?;

    std::io::copy(&mut decoder, &mut output_file).map_err(|error| error.to_string())?;

    Ok(vec![output_path.to_string_lossy().to_string()])
}

#[tauri::command]
fn extract_archive(input_path: String, output_folder: String) -> Result<ExtractResult, String> {
    if input_path.trim().is_empty() {
        return Err("Nenhum arquivo compactado foi informado.".to_string());
    }

    let input_path = PathBuf::from(input_path);

    if !input_path.exists() {
        return Err("Arquivo compactado não encontrado.".to_string());
    }

    if !input_path.is_file() {
        return Err("O caminho selecionado não é um arquivo.".to_string());
    }

    let output_folder = expand_output_path(&output_folder);
    fs::create_dir_all(&output_folder).map_err(|error| error.to_string())?;

    let lower_name = input_path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let extracted = if lower_name.ends_with(".zip") {
        extract_zip_file(&input_path, &output_folder)?
    } else if lower_name.ends_with(".tar") {
        extract_tar_file(&input_path, &output_folder)?
    } else if lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tgz") {
        extract_tar_gz_file(&input_path, &output_folder)?
    } else if lower_name.ends_with(".tar.xz") || lower_name.ends_with(".txz") {
        extract_tar_xz_file(&input_path, &output_folder)?
    } else if lower_name.ends_with(".tar.bz2") || lower_name.ends_with(".tbz") {
        extract_tar_bz2_file(&input_path, &output_folder)?
    } else if lower_name.ends_with(".gz") {
        decompress_single_gz(&input_path, &output_folder)?
    } else if lower_name.ends_with(".xz") {
        decompress_single_xz(&input_path, &output_folder)?
    } else if lower_name.ends_with(".bz2") {
        decompress_single_bz2(&input_path, &output_folder)?
    } else {
        return Err("Formato de extração ainda não suportado. Use ZIP, TAR, TAR.GZ, TAR.XZ, TAR.BZ2, GZ, XZ ou BZ2.".to_string());
    };

    Ok(ExtractResult {
        output_folder: output_folder.to_string_lossy().to_string(),
        extracted: extracted.len(),
        files: extracted,
    })
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    let path = expand_output_path(&path);

    #[cfg(target_os = "windows")]
    {
        let explorer = "explorer.exe";

        if path.is_file() {
            Command::new(explorer)
                .arg("/select,")
                .arg(&path)
                .spawn()
                .map_err(|error| format!("Não consegui abrir no Explorer: {}", error))?;

            return Ok(());
        }

        if path.is_dir() {
            Command::new(explorer)
                .arg(&path)
                .spawn()
                .map_err(|error| format!("Não consegui abrir a pasta no Explorer: {}", error))?;

            return Ok(());
        }

        if let Some(parent) = path.parent() {
            if parent.exists() {
                Command::new(explorer)
                    .arg(parent)
                    .spawn()
                    .map_err(|error| format!("Não consegui abrir a pasta pai no Explorer: {}", error))?;

                return Ok(());
            }
        }

        return Err(format!(
            "O local não existe ainda ou não foi encontrado: {}",
            path.to_string_lossy()
        ));
    }

    #[cfg(target_os = "macos")]
    {
        if path.exists() {
            Command::new("open")
                .arg(&path)
                .spawn()
                .map_err(|error| format!("Não consegui abrir no Finder: {}", error))?;

            return Ok(());
        }

        if let Some(parent) = path.parent() {
            if parent.exists() {
                Command::new("open")
                    .arg(parent)
                    .spawn()
                    .map_err(|error| format!("Não consegui abrir a pasta pai no Finder: {}", error))?;

                return Ok(());
            }
        }

        return Err(format!("O local não existe: {}", path.to_string_lossy()));
    }

    #[cfg(target_os = "android")]
    {
        return Err("No Android, abra a pasta pelo gerenciador de arquivos em Downloads/ReiZip.".to_string());
    }

    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        if path.exists() {
            Command::new("xdg-open")
                .arg(&path)
                .spawn()
                .map_err(|error| format!("Não consegui abrir com xdg-open: {}", error))?;

            return Ok(());
        }

        if let Some(parent) = path.parent() {
            if parent.exists() {
                Command::new("xdg-open")
                    .arg(parent)
                    .spawn()
                    .map_err(|error| format!("Não consegui abrir a pasta pai com xdg-open: {}", error))?;

                return Ok(());
            }
        }

        return Err(format!("O local não existe: {}", path.to_string_lossy()));
    }

    #[allow(unreachable_code)]
    Err("Sistema não suportado para abrir caminho.".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_default_folders,
            import_uploaded_files,
            describe_paths,
            compress_zip,
            compress_archive,
            convert_images,
            convert_videos,
            extract_archive,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("erro ao executar o ReiZip");
}
