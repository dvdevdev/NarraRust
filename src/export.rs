use crate::model::{safe_join, Project};
use anyhow::{Context, Result};
use std::path::Path;

pub fn export_individual(project: &Project, out: &Path) -> Result<Vec<std::path::PathBuf>> {
    std::fs::create_dir_all(out)?;
    let mut result = vec![];
    for (i, b) in project.blocks.iter().filter(|b| b.narration).enumerate() {
        let take = b
            .selected_take
            .and_then(|n| b.takes.get(n))
            .context(format!("Bloco {} sem tomada selecionada", i + 1))?;
        let src = safe_join(
            project
                .root
                .as_deref()
                .context("Projeto ainda não foi salvo")?,
            &take.path,
        )?;
        let dst = out.join(format!("{:02}_{}.wav", i + 1, sanitize(&b.text)));
        std::fs::copy(src, &dst).context("Falha ao copiar uma tomada para exportação")?;
        result.push(dst);
    }
    Ok(result)
}
pub fn export_mix(project: &Project, out: &Path, silence_seconds: f32) -> Result<()> {
    let mut reader_data = vec![];
    const OUTPUT_RATE: u32 = 48_000;
    for b in project.blocks.iter().filter(|b| b.narration) {
        let t = b
            .selected_take
            .and_then(|n| b.takes.get(n))
            .context("Há bloco narrável sem tomada selecionada")?;
        let path = safe_join(
            project
                .root
                .as_deref()
                .context("Projeto ainda não foi salvo")?,
            &t.path,
        )?;
        let mut r = hound::WavReader::open(path)?;
        let spec = r.spec();
        if spec.sample_format != hound::SampleFormat::Int || spec.bits_per_sample != 16 {
            anyhow::bail!("Formato WAV incompatível no bloco {}", b.id)
        }
        let interleaved = r
            .samples::<i16>()
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let channels = spec.channels as usize;
        let mono: Vec<i16> = interleaved
            .chunks_exact(channels)
            .map(|frame| {
                (frame.iter().map(|sample| *sample as i32).sum::<i32>() / channels as i32)
                    .clamp(i16::MIN as i32, i16::MAX as i32) as i16
            })
            .collect();
        reader_data.push(resample_sinc(&mono, spec.sample_rate, OUTPUT_RATE));
    }
    if reader_data.is_empty() {
        anyhow::bail!("Não há tomadas narráveis para exportar")
    }
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: OUTPUT_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(out, spec)?;
    let silence = (OUTPUT_RATE as f32 * silence_seconds.max(0.0)) as usize;
    for (idx, buf) in reader_data.iter().enumerate() {
        if idx > 0 {
            for _ in 0..silence {
                w.write_sample(0i16)?
            }
        }
        for s in buf {
            w.write_sample(*s)?
        }
    }
    w.finalize()?;
    Ok(())
}

pub fn encode_exports(
    paths: &[std::path::PathBuf],
    out: &Path,
    format: &str,
) -> Result<Vec<std::path::PathBuf>> {
    let exe = std::env::current_exe()?;
    let local = exe.parent().unwrap_or(Path::new(".")).join("ffmpeg.exe");
    let encoder = if local.exists() {
        local
    } else {
        Path::new("ffmpeg.exe").to_path_buf()
    };
    let codec = if format == "MP3" { "libmp3lame" } else { "aac" };
    let extension = if format == "MP3" { "mp3" } else { "aac" };
    let mut encoded = Vec::new();
    for wav in paths {
        let destination = out
            .join(wav.file_stem().unwrap_or_default())
            .with_extension(extension);
        let result = std::process::Command::new(&encoder)
            .args(["-y", "-i"])
            .arg(wav)
            .args(["-vn", "-c:a", codec])
            .arg(&destination)
            .output();
        match result {
            Ok(output) if output.status.success() => { let _ = std::fs::remove_file(wav); encoded.push(destination); }
            Ok(output) => anyhow::bail!("FFmpeg falhou ao exportar {}: {}", wav.display(), String::from_utf8_lossy(&output.stderr)),
            Err(error) => anyhow::bail!("Codificador não encontrado. Coloque ffmpeg.exe ao lado do app ou no PATH. ({error})"),
        }
    }
    Ok(encoded)
}
pub(crate) fn resample_sinc(input: &[i16], from_rate: u32, to_rate: u32) -> Vec<i16> {
    if input.is_empty() || from_rate == to_rate {
        return input.to_vec();
    }
    let output_len =
        ((input.len() as u64 * to_rate as u64 + from_rate as u64 / 2) / from_rate as u64) as usize;
    let ratio = to_rate as f64 / from_rate as f64;
    let cutoff = ratio.min(1.0) * 0.95;
    let radius = 16.0 / cutoff;
    (0..output_len)
        .map(|index| {
            let pos = index as f64 / ratio;
            let first = (pos - radius).floor().max(0.0) as usize;
            let last = (pos + radius).ceil().min((input.len() - 1) as f64) as usize;
            let mut weighted = 0.0;
            let mut weight_sum = 0.0;
            for (sample_index, sample) in input.iter().enumerate().take(last + 1).skip(first) {
                let distance = pos - sample_index as f64;
                let phase = distance * cutoff;
                let sinc = if phase.abs() < 1e-12 {
                    1.0
                } else {
                    (std::f64::consts::PI * phase).sin() / (std::f64::consts::PI * phase)
                };
                let normalized = (distance / radius).abs();
                let window = if normalized >= 1.0 {
                    0.0
                } else {
                    0.42 + 0.5 * (std::f64::consts::PI * normalized).cos()
                        + 0.08 * (2.0 * std::f64::consts::PI * normalized).cos()
                };
                let weight = cutoff * sinc * window;
                weighted += *sample as f64 * weight;
                weight_sum += weight;
            }
            (weighted / weight_sum.max(1e-12))
                .round()
                .clamp(i16::MIN as f64, i16::MAX as f64) as i16
        })
        .collect()
}
fn sanitize(s: &str) -> String {
    let v: String = s
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .take(40)
        .collect();
    if v.is_empty() {
        "bloco".into()
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, Take};
    #[test]
    fn exports_individual_and_mix_with_silence() {
        let root = std::env::temp_dir().join(format!("narrarust-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("audio")).unwrap();
        for (name, sample) in [("a.wav", 100i16), ("b.wav", 200i16)] {
            let mut w = hound::WavWriter::create(
                root.join("audio").join(name),
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 8000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .unwrap();
            for _ in 0..80 {
                w.write_sample(sample).unwrap()
            }
            w.finalize().unwrap()
        }
        let mut p = Project::from_script("x", "A\n\nB");
        p.root = Some(root.clone());
        for (i, n) in ["a.wav", "b.wav"].iter().enumerate() {
            p.blocks[i].takes.push(Take {
                path: format!("audio/{n}"),
                duration_seconds: 0.01,
                stale: false,
            });
            p.blocks[i].selected_take = Some(0)
        }
        let out = root.join("out");
        assert_eq!(export_individual(&p, &out).unwrap().len(), 2);
        let mix = out.join("mix.wav");
        export_mix(&p, &mix, 0.01).unwrap();
        let r = hound::WavReader::open(mix).unwrap();
        assert_eq!(r.spec().sample_rate, 48_000);
        assert_eq!(r.duration(), 1_440);
        let _ = std::fs::remove_dir_all(root);
    }
}
