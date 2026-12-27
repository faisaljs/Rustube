//! Build a minimal Android runtime archive by walking FFmpeg's ELF dependencies.
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    env,
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Libraries = ZipArchive<Cursor<Vec<u8>>>;

fn dependencies(path: &Path) -> Result<Vec<String>> {
    let output = Command::new("readelf")
        .env("LC_ALL", "C")
        .arg("-d")
        .arg(path)
        .output()?;
    ensure!(
        output.status.success(),
        "Invalid ELF file {}",
        path.display()
    );
    String::from_utf8(output.stdout)?
        .lines()
        .filter(|line| line.contains("(NEEDED)"))
        .map(|line| {
            line.split_once('[')
                .and_then(|(_, s)| s.split_once(']'))
                .map(|(s, _)| s.to_owned())
                .context("Malformed readelf dependency")
        })
        .collect()
}

fn archive(aar: &Path, member: &str) -> Result<Libraries> {
    let mut bytes = Vec::new();
    ZipArchive::new(File::open(aar)?)?
        .by_name(member)?
        .read_to_end(&mut bytes)?;
    Ok(ZipArchive::new(Cursor::new(bytes))?)
}

fn library(libs: &mut Libraries, name: &str) -> Result<Vec<u8>> {
    // Resolve SONAME links inside the archive, without creating symlinks on disk.
    let mut path = format!("usr/lib/{name}");
    for _ in 0..8 {
        let mut data = Vec::new();
        let mut entry = libs
            .by_name(&path)
            .with_context(|| format!("Missing {path}"))?;
        entry.read_to_end(&mut data)?;
        if !entry.is_symlink() {
            ensure!(data.starts_with(b"\x7fELF"), "Invalid library {path}");
            return Ok(data);
        }
        let next = std::str::from_utf8(&data)?
            .rsplit('/')
            .next()
            .unwrap_or_default();
        path = format!("usr/lib/{next}");
    }
    anyhow::bail!("Too many symlinks for {name}")
}

fn main() -> Result<()> {
    let out = PathBuf::from(
        env::args_os()
            .nth(1)
            .context("Expected APK staging directory")?,
    );
    let abi = env::args().nth(2).context("Expected Android ABI")?;
    ensure!(
        matches!(abi.as_str(), "arm64-v8a" | "armeabi-v7a" | "x86" | "x86_64"),
        "Unknown ABI"
    );
    let dir = out.join("lib").join(&abi);
    fs::create_dir_all(&dir)?;
    let aar = out.join("ffmpeg.aar");
    let executable = dir.join("libffmpeg.so");
    let mut bundle = ZipArchive::new(File::open(&aar)?)?;
    std::io::copy(
        &mut bundle.by_name(&format!("jni/{abi}/libffmpeg.so"))?,
        &mut File::create(&executable)?,
    )?;
    let mut media = archive(&aar, &format!("jni/{abi}/libffmpeg.zip.so"))?;
    // The companion AAR supplies Expat and other shared dependencies.
    let mut support = archive(
        &out.join("library.aar"),
        &format!("jni/{abi}/libpython.zip.so"),
    )?;
    let mut seen: HashSet<String> = [
        "libc.so",
        "libm.so",
        "libdl.so",
        "liblog.so",
        "libandroid.so",
        "libc++_shared.so",
        "libz.so",
        "libmediandk.so",
        "libOpenSLES.so",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let mut todo = dependencies(&executable)?;
    ensure!(!todo.is_empty(), "Missing FFmpeg dependencies");
    let mut zip = ZipWriter::new(File::create(dir.join("libffmpeg.zip.so"))?);
    let scratch = out.join(format!("{abi}.elf"));
    while let Some(name) = todo.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        ensure!(
            name.starts_with("lib") && !name.contains('/') && !name.contains("python"),
            "Invalid dependency {name}"
        );
        let path = format!("usr/lib/{name}");
        let libs = if media.index_for_name(&path).is_some() {
            &mut media
        } else {
            &mut support
        };
        let blob = library(libs, &name)?;
        fs::write(&scratch, &blob)?;
        todo.extend(dependencies(&scratch)?);
        zip.start_file(
            path,
            SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .compression_level(Some(4)),
        )?;
        zip.write_all(&blob)?;
    }
    zip.finish()?;
    fs::remove_file(scratch)?;
    Ok(())
}
