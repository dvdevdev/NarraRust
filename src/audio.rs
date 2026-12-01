use anyhow::{Context, Result};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat, Stream,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::{self, JoinHandle},
};

pub struct Recorder {
    stream: Stream,
    writer: Option<JoinHandle<Result<()>>>,
    overflow: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    path: PathBuf,
}
impl Recorder {
    pub fn devices() -> Result<Vec<(String, cpal::Device)>> {
        let host = cpal::default_host();
        let default_name = host.default_input_device().and_then(|d| d.name().ok());
        let mut devices: Vec<_> = host
            .input_devices()?
            .map(|d| {
                let n = d.name().unwrap_or_else(|_| "Microfone".into());
                (n, d)
            })
            .collect();
        if let Some(index) = devices
            .iter()
            .position(|(name, _)| Some(name) == default_name.as_ref())
        {
            devices.swap(0, index);
        }
        Ok(devices)
    }
    pub fn start(device: cpal::Device, path: &Path) -> Result<Self> {
        let supported = device
            .default_input_config()
            .context("Não foi possível obter a configuração padrão do microfone")?;
        let rate = supported.sample_rate().0;
        let channels = supported.channels();
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let (tx, rx) = mpsc::sync_channel::<Vec<i16>>(64);
        let overflow = Arc::new(AtomicBool::new(false));
        let level = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let writer_flag = overflow.clone();
        let writer_path = path.to_path_buf();
        let writer = thread::Builder::new()
            .name("narrarust-wav-writer".into())
            .spawn(move || write_worker(rx, writer_path, rate, channels, writer_flag))?;
        let stream = build_stream(
            &device,
            &config,
            format,
            tx,
            overflow.clone(),
            level.clone(),
        )
        .context("Não foi possível iniciar o microfone")?;
        stream
            .play()
            .context("O Windows recusou o acesso ao microfone")?;
        Ok(Self {
            stream,
            writer: Some(writer),
            overflow,
            level,
            path: path.to_path_buf(),
        })
    }
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.swap(0.0f32.to_bits(), Ordering::AcqRel)).clamp(0.0, 1.0)
    }
    pub fn stop(mut self) -> Result<PathBuf> {
        drop(self.stream);
        let j = self.writer.take().context("Gravador já encerrado")?;
        j.join()
            .map_err(|_| anyhow::anyhow!("Thread de gravação terminou inesperadamente"))??;
        if self.overflow.load(Ordering::SeqCst) {
            anyhow::bail!(
                "A gravação foi interrompida porque o armazenamento de áudio ficou sobrecarregado"
            )
        }
        Ok(self.path.clone())
    }
}
fn build_stream(
    device: &cpal::Device,
    cfg: &cpal::StreamConfig,
    fmt: SampleFormat,
    tx: SyncSender<Vec<i16>>,
    overflow: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
) -> Result<Stream> {
    let error_flag = overflow.clone();
    let err = move |_| {
        error_flag.store(true, Ordering::SeqCst);
    };
    let stream = match fmt {
        SampleFormat::F32 => device.build_input_stream(
            cfg,
            move |d: &[f32], _| {
                send(
                    d.iter()
                        .map(|x| (x.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                        .collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            cfg,
            move |d: &[i16], _| send(d.to_vec(), &tx, &overflow, &level),
            err,
            None,
        )?,
        SampleFormat::U16 => device.build_input_stream(
            cfg,
            move |d: &[u16], _| {
                send(
                    d.iter().map(|x| (*x as i32 - 32768) as i16).collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::F64 => device.build_input_stream(
            cfg,
            move |d: &[f64], _| {
                send(
                    d.iter()
                        .map(|x| (x.clamp(-1.0, 1.0) * i16::MAX as f64) as i16)
                        .collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::I8 => device.build_input_stream(
            cfg,
            move |d: &[i8], _| {
                send(
                    d.iter().map(|x| (*x as i16) << 8).collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::U8 => device.build_input_stream(
            cfg,
            move |d: &[u8], _| {
                send(
                    d.iter().map(|x| (*x as i16 - 128) << 8).collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::I32 => device.build_input_stream(
            cfg,
            move |d: &[i32], _| {
                send(
                    d.iter().map(|x| (*x >> 16) as i16).collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::U32 => device.build_input_stream(
            cfg,
            move |d: &[u32], _| {
                send(
                    d.iter()
                        .map(|x| ((*x as i64 - u32::MAX as i64 / 2) >> 16) as i16)
                        .collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::I64 => device.build_input_stream(
            cfg,
            move |d: &[i64], _| {
                send(
                    d.iter().map(|x| (*x >> 48) as i16).collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        SampleFormat::U64 => device.build_input_stream(
            cfg,
            move |d: &[u64], _| {
                send(
                    d.iter()
                        .map(|x| ((*x as i128 - u64::MAX as i128 / 2) >> 48) as i16)
                        .collect(),
                    &tx,
                    &overflow,
                    &level,
                )
            },
            err,
            None,
        )?,
        f => anyhow::bail!("Formato de amostra não suportado: {f:?}"),
    };
    Ok(stream)
}
fn send(samples: Vec<i16>, tx: &SyncSender<Vec<i16>>, overflow: &AtomicBool, level: &AtomicU32) {
    let rms = if samples.is_empty() {
        0.0
    } else {
        let sum = samples
            .iter()
            .map(|s| (*s as f64 / i16::MAX as f64).powi(2))
            .sum::<f64>();
        (sum / samples.len() as f64).sqrt().clamp(0.0, 1.0) as f32
    };
    level.fetch_max(rms.to_bits(), Ordering::Relaxed);
    if tx.try_send(samples).is_err() {
        overflow.store(true, Ordering::SeqCst);
    }
}
fn write_worker(
    rx: Receiver<Vec<i16>>,
    path: PathBuf,
    rate: u32,
    channels: u16,
    overflow: Arc<AtomicBool>,
) -> Result<()> {
    let tmp = path.with_extension("wav.part");
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&tmp, spec)?;
    while let Ok(buffer) = rx.recv() {
        for sample in buffer {
            writer.write_sample(sample)?;
        }
    }
    writer.finalize()?;
    if overflow.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&tmp);
        anyhow::bail!("Sobrecarga: áudio descartado, arquivo temporário removido")
    }
    std::fs::rename(&tmp, &path).context("Não foi possível finalizar o arquivo WAV")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_writer_preserves_stereo_samples_and_device_rate() {
        let path = std::env::temp_dir().join(format!("narrarust-raw-{}.wav", std::process::id()));
        let (tx, rx) = mpsc::sync_channel(8);
        let overflow = Arc::new(AtomicBool::new(false));
        let writer_overflow = overflow.clone();
        let writer_path = path.clone();
        let worker =
            thread::spawn(move || write_worker(rx, writer_path, 44_100, 2, writer_overflow));
        tx.send(vec![101, -202, 303, -404]).unwrap();
        drop(tx);
        worker.join().unwrap().unwrap();
        let mut reader = hound::WavReader::open(&path).unwrap();
        assert_eq!(reader.spec().sample_rate, 44_100);
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(
            reader
                .samples::<i16>()
                .map(Result::unwrap)
                .collect::<Vec<_>>(),
            [101, -202, 303, -404]
        );
        let _ = std::fs::remove_file(path);
    }
}
