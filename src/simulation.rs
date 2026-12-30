//! Independent, reproducible rendering of a diagnostic session. Never opens a device.
use anyhow::{Context, Result, bail, ensure};
use gv_core::{Action, Engine, Frame, next_beat};
use serde::Deserialize;
use serde_json::json;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Deck {
    id: String,
    path: PathBuf,
    rate: u32,
    bpm: f64,
    #[serde(rename = "firstBeat")]
    first: u64,
    v: f64,
    volume: f32,
    pfl: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    action: String,
    deck: String,
    requested_frame: u64,
    block_start: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    schema: u32,
    sample_rate: u32,
    quantum: u32,
    mode: String,
    master: [u8; 2],
    headphones: Option<[u8; 2]>,
    reference: String,
    decks: [Deck; 2],
    crossfader: f32,
    request: Request,
}

fn wav(path: &Path, rate: u32) -> Result<hound::WavWriter<std::io::BufWriter<File>>> {
    Ok(hound::WavWriter::new(
        std::io::BufWriter::new(File::create_new(path)?),
        hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?)
}

pub fn render(case_path: &Path, output: &Path) -> Result<()> {
    let file = File::open(case_path).context("Impossible d’ouvrir le cas")?;
    ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= 65536,
        "Cas JSON invalide ou trop grand"
    );
    let case: Case = serde_json::from_reader(file.take(65537)).context("Cas JSON invalide")?;
    ensure!(
        case.schema == 1
            && case.reference == "A"
            && case.request.action == "sync_and_launch"
            && case.request.deck == "B",
        "Seul le lancement synchronisé de B sur A est accepté (schéma 1)"
    );
    let independent = match case.mode.as_str() {
        "master_and_pfl" => true,
        "master_only" => false,
        _ => bail!("Mode de sortie inconnu"),
    };
    let mut used = vec![];
    if independent {
        used.extend(case.headphones.context("Affectation du casque manquante")?);
    }
    used.extend(case.master);
    used.sort_unstable();
    ensure!(
        used[0] > 0 && used.windows(2).all(|p| p[0] != p[1]),
        "Ports nuls ou superposés"
    );
    let rate = case.sample_rate;
    ensure!(
        (8_000..=192_000).contains(&rate) && (1..=4096).contains(&case.quantum),
        "Fréquence ou taille de bloc hors limites"
    );
    let block = case.request.block_start;
    let requested = case.request.requested_frame;
    ensure!(
        block.is_multiple_of(u64::from(case.quantum))
            && requested >= block
            && requested - block < u64::from(case.quantum),
        "Bloc de la demande incohérent"
    );
    let mut engine = Engine::new(rate, false);
    let send =
        |engine: &mut Engine, deck, action| engine.apply(deck, action).map_err(anyhow::Error::msg);
    send(&mut engine, 0, Action::Independent(independent))?;
    send(&mut engine, 0, Action::Cross(case.crossfader))?;
    let mut duration = 0;
    for (i, d) in case.decks.iter().enumerate() {
        ensure!(
            d.id == ["A", "B"][i] && (20.0..=400.0).contains(&d.bpm) && (0.25..=4.0).contains(&d.v),
            "Paramètres de platine invalides"
        );
        let p = case_path.parent().unwrap_or(Path::new(".")).join(&d.path);
        let mut src = gv_media::read_diagnostic_wav(&p)
            .with_context(|| format!("Lecture de la platine {}", d.id))?;
        ensure!(
            src.rate == d.rate && d.first < src.len as u64,
            "Fréquence ou premier temps incohérent"
        );
        src.first = d.first as f64;
        src.bpm = d.bpm;
        if i == 0 {
            duration = (src.len as f64 * rate as f64 / (d.rate as f64 * d.v)).ceil() as u64;
        }
        ensure!(engine.load(i, src).is_none(), "Source rejetée");
        if i == 1 && d.first != 0 {
            send(&mut engine, i, Action::Seek(d.first as f64))?;
        }
        send(&mut engine, i, Action::Fader(d.volume))?;
        send(&mut engine, i, Action::Speed(d.v))?;
        if independent {
            send(&mut engine, i, Action::Pfl(d.pfl))?;
        }
    }
    let [a, b] = &case.decks;
    let speed = a.bpm * a.v / b.bpm;
    let origin = (a.first as f64 * rate as f64 / (a.rate as f64 * a.v)).ceil() as u64;
    let target = next_beat(
        requested,
        origin,
        rate,
        (a.bpm * a.v * 1000.).round() as u32,
    )
    .context("Grille invalide")?;
    ensure!(
        target < duration && duration <= u64::from(rate) * 3600,
        "Lancement hors durée du rendu"
    );
    send(&mut engine, 0, Action::Play(true))?;
    send(&mut engine, 1, Action::Speed(speed))?;
    fs::create_dir(output).context("Choisissez un répertoire de sortie neuf")?;
    let mut master = wav(&output.join("master.wav"), rate)?;
    let mut phones = wav(&output.join("headphones.wav"), rate)?;
    let mut buf = vec![Frame::default(); case.quantum as usize];
    let mut start = 0;
    let mut receipt = None;
    let mut peaks = [0f32; 4];
    let mut first_signal = [None; 4];
    while start < duration {
        let n = (duration - start).min(case.quantum as u64) as usize;
        let mut offset = 0;
        if let Some(delta) = target.checked_sub(start).filter(|v| *v < n as u64) {
            offset = delta as usize;
            if offset > 0 {
                engine.process_block(&mut buf[..offset]);
            }
            send(&mut engine, 1, Action::Play(true))?;
            receipt = Some((engine.state().frame, delta));
        }
        engine.process_block(&mut buf[offset..n]);
        for (i, frame) in buf[..n].iter().enumerate() {
            for (j, v) in frame.master.into_iter().chain(frame.phones).enumerate() {
                ensure!(v.is_finite(), "Signal non fini");
                if v != 0.0 {
                    first_signal[j].get_or_insert(start + i as u64);
                }
                peaks[j] = peaks[j].max(v.abs());
                if j < 2 {
                    master.write_sample(v)?;
                } else {
                    phones.write_sample(v)?;
                }
            }
        }
        start += n as u64;
    }
    master.finalize()?;
    phones.finalize()?;
    let (launch, offset) = receipt.context("Commande non exécutée")?;
    let report = json!({
        "schema":1,"backend":"simulation","sampleRate":rate,"quantum":case.quantum,"frames":duration,
        "launchFrame":launch,"offsetInBlock":offset,"speedB":engine.state().decks[1].speed,
        "loop4SourceB":(b.rate as f64*240./b.bpm).round() as u64,
        "loop4Engine":(rate as f64*240./(a.bpm*a.v)).round() as u64,
        "master":case.master,"headphones":if independent{case.headphones}else{None},
        "peaks":peaks,"firstSignal":first_signal,"requestedFrame":requested,
        "underruns":engine.state().decks.map(|d|d.underruns),
    });
    let log = File::create_new(output.join("report.json"))?;
    serde_json::to_writer_pretty(&log, &report)?;
    log.sync_all()?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

// Optional measurement for the offline benchmark only. A call to
// clock_gettime for the current thread is never made in JACK's audio path.
fn thread_cpu_ns() -> std::io::Result<u64> {
    let mut time = std::mem::MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: Linux initializes this stack value before returning success.
    // The calling thread owns the clock and libc retains no reference.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, time.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the successful call above initialized both fields.
    let time = unsafe { time.assume_init() };
    Ok(time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64)
}

pub fn benchmark(seconds: u32) -> Result<()> {
    use std::time::Instant;
    ensure!(
        (1..=14400).contains(&seconds),
        "Durée attendue entre 1 et 14 400 secondes"
    );
    let mut engine = Engine::new(48000, true);
    for i in 0..2 {
        let _ = engine.load(i, crate::demo::prepare(i).source);
        for action in [
            Action::Play(true),
            Action::Loop(32.),
            Action::Eq(0, 0.87),
            Action::Filter(0.13),
            Action::Fx(1, 0.18),
        ] {
            engine.apply(i, action).map_err(anyhow::Error::msg)?;
        }
    }
    engine.apply(1, Action::Tempo).map_err(anyhow::Error::msg)?;
    engine
        .apply(0, Action::Cross(0.5))
        .map_err(anyhow::Error::msg)?;
    let mut output = [Frame::default(); 128];
    for _ in 0..128 {
        engine.process_block(&mut output);
    }
    const BUDGET: u64 = 2_666_666;
    let paired = std::env::var_os("GVDJ_BENCH_CPU").is_some();
    let mut peak_cpu = 0;
    let mut over_cpu = 0;
    let mut outliers = vec![];
    let mut times = Vec::with_capacity(seconds as usize * 375);
    for block in 0..seconds * 375 {
        let start = paired.then(thread_cpu_ns).transpose()?;
        let now = Instant::now();
        engine.process_block(std::hint::black_box(&mut output));
        let elapsed = now.elapsed().as_nanos() as u64;
        if let Some(start) = start {
            let cpu = thread_cpu_ns()?.saturating_sub(start);
            peak_cpu = peak_cpu.max(cpu);
            over_cpu += u32::from(cpu > BUDGET);
            if elapsed > BUDGET && outliers.len() < 1024 {
                outliers.push([u64::from(block), elapsed, cpu]);
            }
        }
        times.push(elapsed);
    }
    let raw = times.clone();
    times.sort_unstable();
    let percentile = |p: usize| times[(times.len() * p).div_ceil(1000) - 1];
    let report = json!({"simulation":true,"capture":false,"sampleRate":48000,"quantum":128,"seconds":seconds,
        "blocks":times.len(),"medianNs":percentile(500),"p95Ns":percentile(950),"p99Ns":percentile(990),
        "p999Ns":percentile(999),"maxNs":times.last(),"overBudget":times.iter().filter(|v|**v>BUDGET).count(),
        "threadCpu":paired.then(||json!({"maxNs":peak_cpu,"overBudget":over_cpu,
            "columns":["block","elapsedNs","threadNs"],"firstOverruns":outliers})),
        "underruns":engine.state().decks.map(|d|d.underruns),"rawNs":raw});
    println!("{report}");
    Ok(())
}
