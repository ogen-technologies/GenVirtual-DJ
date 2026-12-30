//! Seekable, worker-only PCM input. The compressed reader uses a bounded
//! in-memory window, including on the initial analysis pass.
mod stream;
#[cfg(test)]
mod tests;
use anyhow::{Context, Result, bail, ensure};
use gv_core::Stereo;
use serde::Deserialize;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub const PAGE: usize = 4096;
const MAX_PROBE: u64 = 256 << 10;

enum Reader {
    Wav { file: File, offset: u64 },
    Stream(Box<stream::Decoder>),
}

#[derive(Clone, Copy)]
enum Format {
    Unsigned8,
    Signed16,
    Signed24,
    Signed32,
    Float32,
}

impl Format {
    fn sample(self, b: &[u8]) -> f32 {
        match self {
            Self::Unsigned8 => (b[0] as f32 - 128.) / 128.,
            Self::Signed16 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.,
            Self::Signed24 => i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2147483648.,
            Self::Signed32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2147483648.,
            Self::Float32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        }
    }
}

pub(crate) struct Input {
    reader: Reader,
    format: Format,
    width: usize,
    channels: usize,
    pub rate: u32,
    pub frames: usize,
    pub title: String,
    pub artist: String,
}

impl Input {
    pub fn open(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Self> {
        Self::open_inner(path, None, cancelled)
    }

    /// Only for an unchanged indexed file. The saved frame count comes
    /// from a successful full decode, never a container duration estimate.
    pub fn open_indexed(
        path: &Path,
        frames: usize,
        rate: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        check_rate(rate)?;
        ensure!(
            frames > 0 && u32::try_from(frames).is_ok(),
            "Durée indexée invalide"
        );
        let input = Self::open_inner(path, Some(frames), cancelled)?;
        ensure!(
            input.rate == rate && input.frames == frames,
            "Média différent de l’index"
        );
        Ok(input)
    }

    fn open_inner(
        path: &Path,
        frames: Option<usize>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        crate::check_cancel(cancelled)?;
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        match extension.to_ascii_lowercase().as_str() {
            "wav" | "wave" => Self::wav(path),
            "mp3" => stream::open(path, "mp3", frames, cancelled),
            "flac" => stream::open(path, "flac", frames, cancelled),
            _ => bail!("Format non pris en charge. Choisir WAV, MP3 ou FLAC."),
        }
    }

    // Validate RIFF chunk boundaries against the actual file before allocating
    // sample storage. A zero width, truncated chunk or arithmetic wrap is fatal.
    pub fn wav(path: &Path) -> Result<Self> {
        ensure!(path.is_file(), "Fichier WAV introuvable");
        let mut file = File::open(path)?;
        let mut riff = [0; 12];
        file.read_exact(&mut riff)
            .context("En-tête WAV incomplet")?;
        ensure!(
            &riff[..4] == b"RIFF" && &riff[8..] == b"WAVE",
            "Fichier WAV RIFF attendu"
        );
        let u32le = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let end = u64::from(u32le(&riff[4..])) + 8;
        ensure!(end <= file.metadata()?.len(), "WAV tronqué");
        let mut offset = 12_u64;
        let mut spec = None;
        let mut data = None;
        let mut tags = Tags::default();
        for _ in 0..4096 {
            if offset >= end {
                break;
            }
            ensure!(offset + 8 <= end, "Section audio WAV absente");
            file.seek(SeekFrom::Start(offset))?;
            let mut chunk = [0; 8];
            file.read_exact(&mut chunk)?;
            let bytes = u64::from(u32le(&chunk[4..]));
            offset += 8;
            ensure!(offset + bytes <= end, "Section WAV tronquée");
            match &chunk[..4] {
                b"fmt " => {
                    ensure!(bytes >= 16 && spec.is_none(), "Description WAV incorrecte");
                    let mut fmt = [0; 40];
                    file.read_exact(&mut fmt[..bytes.min(40) as usize])?;
                    let field = |i: usize| u16::from_le_bytes([fmt[i], fmt[i + 1]]);
                    let mut encoding = field(0);
                    let channels = field(2) as usize;
                    let rate = u32le(&fmt[4..]);
                    let bits = field(14);
                    if encoding == 0xfffe {
                        ensure!(
                            bytes >= 40 && field(16) >= 22 && field(18) <= bits,
                            "En-tête WAV extensible incorrect"
                        );
                        ensure!(
                            fmt[26..] == [0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113],
                            "Sous-format WAV non pris en charge"
                        );
                        encoding = field(24);
                    }
                    ensure!((1..=2).contains(&channels), "WAV mono ou stéréo requis");
                    check_rate(rate)?;
                    let format = match (encoding, bits) {
                        (1, 8) => Format::Unsigned8,
                        (1, 16) => Format::Signed16,
                        (1, 24) => Format::Signed24,
                        (1, 32) => Format::Signed32,
                        (3, 32) => Format::Float32,
                        _ => bail!("WAV PCM 8, 16, 24, 32 bits ou flottant 32 bits requis"),
                    };
                    let width = bits as usize / 8;
                    ensure!(
                        field(12) as usize == channels * width,
                        "Alignement WAV invalide"
                    );
                    spec = Some((format, rate, channels, width));
                }
                b"data" => {
                    ensure!(data.is_none(), "Plusieurs sections audio WAV");
                    data = Some((offset, bytes));
                }
                b"LIST" if (4..=MAX_PROBE).contains(&bytes) => {
                    let mut list = vec![0; bytes as usize];
                    file.read_exact(&mut list)?;
                    tags.read_info(&list);
                }
                _ => {}
            }
            offset += bytes + (bytes & 1);
        }
        ensure!(offset >= end, "Trop de sections dans le fichier WAV");
        let (offset, bytes) = data.context("Section audio WAV absente")?;
        let (format, rate, channels, width) = spec.context("Description WAV absente")?;
        let stride = (channels * width) as u64;
        ensure!(
            bytes > 0 && bytes.is_multiple_of(stride),
            "Bloc WAV vide ou incomplet"
        );
        Ok(Self {
            reader: Reader::Wav { file, offset },
            format,
            width,
            channels,
            rate,
            frames: usize::try_from(bytes / stride)?,
            title: tags.title,
            artist: tags.artist,
        })
    }

    pub fn read_cancellable(
        &mut self,
        start: usize,
        output: &mut [Stereo],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<()> {
        if cancelled() {
            if let Reader::Stream(stream) = &mut self.reader {
                stream.abort();
            }
            bail!("Préparation annulée");
        }
        ensure!(
            output.len() <= PAGE && start <= self.frames && output.len() <= self.frames - start,
            "Position de lecture hors du média"
        );
        let stride = self.channels * self.width;
        let mut block = [0_u8; PAGE * 8];
        let data = &mut block[..stride * output.len()];
        match &mut self.reader {
            Reader::Wav { file, offset } => {
                file.seek(SeekFrom::Start(*offset + start as u64 * stride as u64))?;
                file.read_exact(data).context("Lecture audio interrompue")?;
            }
            Reader::Stream(stream) => stream.read(start, data, cancelled)?,
        }
        for (frame, bytes) in output.iter_mut().zip(data.chunks_exact(stride)) {
            let left = self.format.sample(bytes);
            let right = if self.channels == 1 {
                left
            } else {
                self.format.sample(&bytes[self.width..])
            };
            ensure!(
                left.is_finite() && right.is_finite(),
                "Échantillon audio non fini"
            );
            *frame = [left, right];
        }
        Ok(())
    }
}

fn check_rate(rate: u32) -> Result<()> {
    ensure!(
        (8_000..=192_000).contains(&rate),
        "Fréquence audio hors plage (8–192 kHz)"
    );
    Ok(())
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    #[serde(default)]
    format: FileInfo,
}
#[derive(Deserialize)]
struct Stream {
    sample_rate: String,
    channels: u8,
}
#[derive(Deserialize, Default)]
struct FileInfo {
    #[serde(default)]
    tags: Tags,
}
#[derive(Deserialize, Default)]
struct Tags {
    #[serde(default, alias = "TITLE")]
    title: String,
    #[serde(default, alias = "ARTIST")]
    artist: String,
}

impl Tags {
    // RIFF INFO is optional. Truncated metadata never changes the PCM range.
    fn read_info(&mut self, data: &[u8]) {
        let Some(mut rows) = data.strip_prefix(b"INFO") else {
            return;
        };
        while rows.len() >= 8 {
            let len = u32::from_le_bytes([rows[4], rows[5], rows[6], rows[7]]) as usize;
            if len > rows.len() - 8 {
                break;
            }
            let text = || {
                String::from_utf8_lossy(&rows[8..8 + len.min(2048)])
                    .trim_end_matches('\0')
                    .trim()
                    .chars()
                    .take(512)
                    .collect()
            };
            match &rows[..4] {
                b"INAM" => self.title = text(),
                b"IART" => self.artist = text(),
                _ => {}
            }
            rows = rows.get(8 + len + (len & 1)..).unwrap_or_default();
        }
    }
}
