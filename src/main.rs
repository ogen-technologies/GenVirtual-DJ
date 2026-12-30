use anyhow::{Context, Result, bail};
use std::{ffi::OsString, path::Path};

#[cfg(feature = "desktop")]
use genvirtual_dj::desktop;
use genvirtual_dj::{record, simulation};

const HELP: &str = "GenVirtual DJ · Mixez vos WAV, MP3 et FLAC sur deux platines

Pour essayer, lancez genvirtual-dj --demo. Baissez le volume, choisissez
Écouter dans le bandeau, puis appuyez sur Lecture sur la platine A.

  genvirtual-dj                                  Ouvrir la console, son coupé
  genvirtual-dj --demo                           Deux rythmes sans reprise automatique
  genvirtual-dj --diagnostic                     Choisir et tester les sorties audio
  genvirtual-dj --audio-info                     Examiner les sorties sans émettre de son
  genvirtual-dj --version                        Afficher la version
  genvirtual-dj --license                        Afficher la licence GNU GPL
  genvirtual-dj --midi hw:X,Y [--mapping JSON]   Utiliser un contrôleur MIDI ALSA

Sauvegarde et récupération
  genvirtual-dj recover PRISE NOUVEAU.wav        Récupérer une prise interrompue
  genvirtual-dj backup NEUF.gvdj                 Exporter les données sans les médias
  genvirtual-dj restore-backup ARCHIVE DOSSIER   Restaurer dans un nouveau dossier

Outils de vérification
  genvirtual-dj simulate --case CAS --out NEUF   Rendre les bus de diagnostic
  genvirtual-dj corpus INDEX.json NEUF.json      Mesurer les titres annotés localement
  genvirtual-dj bench [SECONDES]                 Mesurer le moteur simulé
  genvirtual-dj --snapshot NEUF.png [L H]        Contrôler le rendu de la démo";

fn run(args: &[OsString]) -> Result<()> {
    match args {
        [a] if a == "--help" || a == "-h" => println!("{HELP}"),
        #[cfg(feature = "ui-test")]
        [a] if a == "--ui-test" => desktop::run(true, Some((Path::new(""), [-1, 0])), None)?,
        #[cfg(feature = "ui-test")]
        [a] if a == "--ui-layout" => desktop::run(false, Some((Path::new(""), [-2, 0])), None)?,
        #[cfg(feature = "ui-test")]
        [a] if a == "--ui-wave" => desktop::run(true, Some((Path::new(""), [-3, 0])), None)?,
        #[cfg(feature = "ui-test")]
        [a] if a == "--ui-stage" => desktop::run(true, Some((Path::new(""), [-4, 0])), None)?,
        #[cfg(feature = "desktop")]
        [a] if a == "--diagnostic" => desktop::diagnostic()?,
        [a] if a == "--audio-info" => println!(
            "{}",
            serde_json::to_string_pretty(&genvirtual_dj::outputs::diagnostic())?
        ),
        [a] if a == "--version" => println!("GenVirtual DJ {}", env!("CARGO_PKG_VERSION")),
        [a] if a == "--license" => {
            use std::io::Write;
            std::io::stdout()
                .lock()
                .write_all(genvirtual_dj::LICENSE_NOTICE.as_bytes())?;
        }
        [a, b, case, c, dir] if a == "simulate" && b == "--case" && c == "--out" => {
            simulation::render(Path::new(case), Path::new(dir))?;
        }
        [a, p, q] if a == "corpus" => genvirtual_dj::corpus::assess(Path::new(p), Path::new(q))?,
        [a, p] if a == "backup" => {
            genvirtual_dj::backup::export(&genvirtual_dj::control::data_root()?, Path::new(p))?
        }
        [a, p, q] if a == "restore-backup" => {
            genvirtual_dj::backup::restore(Path::new(p), Path::new(q))?
        }
        [a, p, q] if a == "recover" => println!(
            "{} trames récupérées",
            record::recover(Path::new(p), Path::new(q))?
        ),
        [a, rest @ ..] if a == "bench" && rest.len() <= 1 => {
            let seconds = rest
                .first()
                .map(|n| {
                    n.to_str()
                        .context("Durée attendue")?
                        .parse::<u32>()
                        .context("Durée invalide")
                })
                .transpose()?
                .unwrap_or(30);
            simulation::benchmark(seconds)?;
        }
        [] | [_] if args.is_empty() || args[0] == "--demo" => {
            #[cfg(feature = "desktop")]
            desktop::run(!args.is_empty(), None, None)?;
            #[cfg(not(feature = "desktop"))]
            bail!(
                "L’interface est optionnelle dans la compilation sans Qt. Utilisez cargo run --locked --features desktop"
            );
        }
        #[cfg(feature = "desktop")]
        [a, p, rest @ ..] if a == "--snapshot" && (rest.is_empty() || rest.len() == 2) => {
            let mut size = [1440, 900];
            for (dim, input) in size.iter_mut().zip(rest) {
                *dim = input
                    .to_str()
                    .context("Dimensions attendues")?
                    .parse::<i32>()?;
                anyhow::ensure!((300..=4096).contains(dim), "Dimensions invalides");
            }
            desktop::run(true, Some((Path::new(p), size)), None)?;
        }
        #[cfg(feature = "desktop")]
        [a, port, rest @ ..] if a == "--midi" => {
            let mapping = match rest {
                [] => None,
                [flag, path] if flag == "--mapping" => Some(std::path::PathBuf::from(path)),
                _ => bail!("{HELP}"),
            };
            desktop::run(
                false,
                None,
                Some((
                    port.to_str().context("Port ALSA invalide")?.to_owned(),
                    mapping,
                )),
            )?;
        }
        _ => bail!("{HELP}"),
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("GenVirtual DJ · {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
