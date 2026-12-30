//! Read-only projection of acknowledged transport, catalogue and editor state.
use super::*;
impl Control {
    /// Only a reviewed bar origin is eligible. A detected downbeat alone is
    /// insufficient. This indication never writes into the mixer.
    fn transition(&self) -> (f64, f64) {
        let decks = self.session.snapshot.state.decks;
        if !decks.iter().all(|d| d.playing)
            || !self.slots[..2].iter().all(|slot| {
                slot.bar_approved
                    && slot
                        .media
                        .as_ref()
                        .is_some_and(|p| p.preparation.approved || p.track.confidence >= 0.95)
            })
        {
            return (-1., 0.);
        }
        if (decks[0].bpm * decks[0].speed - decks[1].bpm * decks[1].speed).abs() > 0.05 {
            return (-1., 0.);
        }
        let mut phases = [0.; 2];
        let mut rms = [0.; 2];
        for i in 0..2 {
            let Some(m) = &self.slots[i].media else {
                return (-1., 0.);
            };
            let d = decks[i];
            let rate = m.source.rate as f64;
            let Some(beat) = d.beat else {
                return (-1., 0.);
            };
            phases[i] = beat.rem_euclid(4.);
            let mut lp = 0.;
            let mut energy = 0.;
            let alpha = 1. - (-std::f64::consts::TAU * 150. / rate).exp();
            let n = (rate * 0.04) as usize;
            for k in 0..n {
                let Some([l, r]) = m.source.pcm.get(d.pos as usize + k) else {
                    return (-1., 0.);
                };
                lp += alpha * ((l as f64 + r as f64) * 0.5 - lp);
                energy += lp * lp;
            }
            rms[i] = (energy / n as f64).sqrt() * f64::from(d.gain * d.eq[0]);
        }
        if ((phases[0] - phases[1] + 2.).rem_euclid(4.) - 2.).abs() > 0.08 {
            return (-1., 0.);
        }
        (
            (4. - phases[self.reference]).rem_euclid(4.),
            (rms[0].min(rms[1]) * 6.).min(1.),
        )
    }
    pub(super) fn fast_refresh(&self) -> bool {
        #[cfg(feature = "ui-test")]
        {
            static REFERENCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *REFERENCE.get_or_init(|| env::var_os("GVDJ_REFERENCE_UI").is_some()) {
                return false;
            }
        }
        self.session.snapshot.state.preview.playing
            || self.session.snapshot.state.decks.iter().any(|d| d.playing)
            || self.session.recorder.active()
    }
    /// Only a new, accepted catalog reply can change the displayed rows.
    /// Serialize them once on the control thread, outside the audio driver.
    pub(super) fn page_rows(&self) -> Value {
        Value::Array(self.tracks.iter().map(|t|json!({
            "id":t.id,"title":t.title,"artist":t.artist,"bpm":t.bpm,"key":t.key,"energy":t.energy,
            "tags":t.tags,"entry":t.entry,"revision":t.version.to_string(),"duration":t.duration,
            "origin":self.track_origin(&t.id),"rowKey":self.row_key(t),
            "versionLabel":self.version_label(&t.id, t.version),
            "missing":t.missing,"favorite":t.favorite,"queued":self.queue.contains(&t.id)
        })).collect())
    }

    pub(super) fn view(&self) -> View {
        self.present(self.projection())
    }

    fn projection(&self) -> Value {
        let s = &self.session.snapshot;
        let state = &s.state;
        let jack = self.session.jack();
        let card = self.probe.as_ref().or(jack);
        let mode = if self.disarmed {
            "disarmed"
        } else if jack.is_some() {
            "jack"
        } else {
            "simulation"
        };
        let rate = card.map_or(self.session.rate, Client::rate);
        let status = match (mode, self.profile) {
            ("simulation", _) => "Simulation hors ligne · aucune sortie physique",
            ("jack", _) if self.was_lost => "Préécoute coupée · façade maintenue",
            ("jack", Profile::Desktop) => "Bureau · façade et casque séparés",
            ("jack", Profile::Stereo) if self.audio.quick() => self.audio.label(),
            ("jack", Profile::Komplete) => "Casque 1–2 · Façade 3–4",
            ("jack", Profile::Stereo) => "Façade stéréo seule",
            ("jack", Profile::Standard) => "Façade 1–2 · Casque 3–4",
            _ => "Sorties désarmées · testez chaque canal à faible volume",
        };
        let decks: [Value; 2] = std::array::from_fn(|i| {
            let d = state.decks[i];
            let slot = &self.slots[i];
            let p = slot.media.as_deref();
            let pending = s.pending[i]
                .map(|f| {
                    format!(
                        "Dans {:.2} s",
                        f.saturating_sub(state.frame) as f64 / rate as f64
                    )
                })
                .unwrap_or_default();
            let waiting: Vec<_> = s.waiting.iter().flatten().filter(|w| w.deck == i).map(|w| {
                let (name, launch) = match w.action {
                    Action::Launch { bar: false } => ("Départ au temps", "beat"),
                    Action::Launch { bar: true } => ("Départ à la mesure", "bar"),
                    Action::Play(_) => ("Lecture", ""),
                    Action::Hot(_) => ("Repère", ""),
                    Action::Jump(_) => ("Saut", ""),
                    Action::Loop(_) => ("Boucle", ""),
                    _ => ("Action", ""),
                };
                json!({"name":name, "launch":launch, "frame":w.target, "referenceFrame":w.reference_frame,
                    "seq":w.seq.0.to_string(),"reference":w.reference})
            }).collect();
            let issues = self.sync_issues(i);
            json!({"pendingActions":waiting,"keyLock":d.key_lock,"keyActive":d.key_active,"keyReady":d.key_ready,"keyStatus":d.key_status,
                "syncIssue":issues.sync, "beatIssue":issues.beat, "barIssue":issues.bar,
                "title":p.map_or("Platine vide",|m|m.track.title.as_str()),"id":slot.id(),
                "loopStart":d.loop_range.map(|r|r.0),"loopEnd":d.loop_range.map(|r|r.1),
                "beat":d.beat,"barApproved":slot.bar_approved,"loops":p.map(|m|&m.preparation.loops).unwrap_or(&Default::default()),
                "anchors":p.map(|m|m.preparation.anchors.as_slice()).unwrap_or_default(),
                "extrapolate":p.is_some_and(|m|m.preparation.extrapolate),
                "revision":p.map(|m|m.preparation.version),
                "artist":p.map_or("",|m|m.track.artist.as_str()),"key":p.map_or("",|m|m.track.key.as_str()),
                "bpm":d.bpm,"first":d.first,"speed":d.speed,"pos":d.pos,"len":p.map_or(0,|m|m.source.len),
                "rate":p.map_or(rate,|m|m.source.rate),"loaded":p.is_some() && slot.active==s.stamps[i].generation,
                "playing":d.playing,"pfl":d.pfl,"gain":d.gain,"fader":d.fader,"peak":s.channels[i],
                "loop":d.loop_beats,"loopIn":d.loop_in,"cues":d.cues,"cue":d.cue,"slip":d.slip,"lock":d.lock,
                "eq":d.eq,"filter":d.filter,"fx":d.fx,"wet":d.wet,"wave":format!("{}-{}-{}",self.session.epoch.0,slot.active.0,slot.wave_rev),
                "loading":slot.loading,"pending":pending,"confidence":p.map_or(0.,|m|m.track.confidence),
                "held":s.held[i],"live":s.live[i],"underruns":d.underruns})
        });
        let (exchange, overlap) = self.transition();
        json!({
            "audio":self.audio_view(),"importId":self.db.import_id().map(|id| id.to_string()),"exerciceSession":self.exercise_session,
            "keyboard":self.devices.keyboard, "midiSetup":self.devices.view(self.midi.as_ref()),
            "captureAvailable":self.session.recorder.available(),
            "captureSeconds":self.session.recorder.accepted()/u64::from(self.session.rate),
            "draftCount":self.safety.drafts.len(), "safety":self.safety_view(), "captureError":self.safety.capture_error,
            "cutIn":state.cut_in,"querySeq":self.query_seq.to_string(),"queryText":self.query,"queryError":self.query_error,
            "queryPending":self.query_pending,"m3uToken":self.m3u_seq.to_string(),"frame":state.frame,
            "preview":self.preview_view(),"diagnostic":self.diagnostic,
            "inputs":card.map_or(&[][..],|c|c.inputs.as_slice()),"heardMask":jack.map_or(0,Client::heard),
            "testChannel":jack.map_or(-1,Client::testing),"loopbackActive":jack.is_some_and(Client::measuring),
            "sets":self.sets,"playlists":self.playlists,"m3u":self.m3u,
            "setName":self.set.as_ref().map_or("",|s|s.name.as_str()),
            "setId":self.set.as_ref().map_or("",|s|s.id.as_str()),"frozen":self.frozen(),
            "decks":decks,"frameInterval":if self.fast_refresh(){16}else{33},"sharp":state.sharp,"readOnly":self.db.read_only,"cross":state.cross,"blend":state.blend,"headphones":state.headphones,
            "master":state.master,"masterPeak":s.master,"phonesPeak":s.phones,"reduction":state.reduction,
            "mode":mode,"independent":state.independent && !self.disarmed && !self.was_lost,
            "profile":self.profile.label(),"rate":rate,"quantum":if s.quantum==0{128}else{s.quantum},
            "xruns":jack.map_or(0,Client::xruns),"load":self.session.load(),"recording":self.session.recorder.active(),
            "protected":self.protected,"quantize":self.quantize,"reference":self.reference,"notice":self.notice,
            "error":self.error,"total":self.total,"libraryRev":self.library_rev,"audioStatus":status,
            "ports":card.map_or(&[][..],|c|c.available.as_slice()),"selectedPorts":self.selection,
            "pageOffset":self.offset,"pageSize":PAGE,"testable":card.is_some_and(|c|!c.armed()),
            "testedMask":jack.map_or(0,Client::tests),"library":self.mode,"hasQueue":true,
            "midi":self.midi.as_ref().map(|m|m.status()).unwrap_or_default(),"exchangeIn":exchange,"bassOverlap":overlap
        })
    }

    fn present(&self, json: Value) -> View {
        View {
            seen: self.observation(),
            json: json.to_string(),
            page: self.page.clone(),
            waves: self.slots.each_ref().map(|s| s.wave.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize) -> Vec<Track> {
        (0..count)
            .map(|i| Track {
                id: format!("{i:064x}"),
                title: format!("Titre {i}"),
                artist: format!("Artiste {i}"),
                key: "Am".into(),
                bpm: 120.,
                energy: 0.6,
                duration: 180.,
                confidence: 1.,
                missing: false,
                favorite: false,
                path: PathBuf::new(),
                version: i as u64 + 1,
                tags: vec!["soirée".into()],
                entry: None,
            })
            .collect()
    }

    #[test]
    fn page_is_bound_to_the_displayed_frame_and_only_replaced_by_a_current_reply() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = Control::new(dir.path().into(), false, true)?;
        let seq = c.query_seq;
        c.handle_reply(Reply::Page(seq, Ok((rows(PAGE), 51))))?;
        let first = c.view();
        let first_rows: Vec<Value> = serde_json::from_str(&first.page)?;
        assert_eq!(first_rows.len(), PAGE);
        assert!(first_rows[0]["rowKey"].is_string());
        assert!(first_rows[0]["revision"].is_string());
        let second = c.view();
        assert!(Arc::ptr_eq(&first.page, &second.page));
        let state: Value = serde_json::from_str(&second.json)?;
        assert!(state.get("tracks").is_none());
        c.command("page", 0, 50., "")?;
        c.handle_reply(Reply::Page(seq, Ok((vec![], 0))))?;
        assert!(Arc::ptr_eq(&first.page, &c.view().page));
        let mut last = rows(51);
        c.handle_reply(Reply::Page(c.query_seq, Ok((last.split_off(PAGE), 51))))?;
        let final_view = c.view();
        assert!(!Arc::ptr_eq(&first.page, &final_view.page));
        let current: Vec<Value> = serde_json::from_str(&final_view.page)?;
        assert_eq!(current.len(), 1);
        assert_eq!(current[0]["title"], "Titre 50");
        assert!(
            c.admit(&Intent {
                seen: first.seen,
                serial: admission::sequence(),
                name: "previewLoad".into(),
                deck: 0,
                value: 1.,
                text: first_rows[0]["rowKey"].as_str().unwrap().into(),
            })
            .is_err()
        );
        c.handle_reply(Reply::Page(c.query_seq, Err(anyhow::anyhow!("échec"))))
            .unwrap_err();
        assert_eq!(c.view().page.as_str(), "[]");
        Ok(())
    }

    #[test]
    #[ignore = "profil CPU du contrôleur en mode optimisé"]
    fn benchmark_repeated_page() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut c = Control::new(dir.path().into(), false, true)?;
        c.queue = (1000..2024).map(|i| format!("{i:064x}")).collect();
        c.handle_reply(Reply::Page(c.query_seq, Ok((rows(PAGE), 50_000))))?;
        let render = |mut frame: Value, include_page: bool| {
            if include_page {
                frame["tracks"] = c.page_rows();
            }
            c.present(frame)
        };
        // Compare both encodings of one frame. The simulator's load can
        // change independently between two projections.
        let frame = c.projection();
        let full = render(frame.clone(), true);
        let compact = render(frame, false);
        let mut previous: Value = serde_json::from_str(&full.json)?;
        let expected = previous.as_object_mut().unwrap().remove("tracks").unwrap();
        assert_eq!(expected, serde_json::from_str::<Value>(&compact.page)?);
        assert_eq!(previous, serde_json::from_str::<Value>(&compact.json)?);
        println!(
            "view bytes full={} frame={} page={}",
            full.json.len(),
            compact.json.len(),
            compact.page.len()
        );
        for pass in 0..6 {
            for full in [pass % 2 == 0, pass % 2 != 0] {
                let mut samples = Vec::with_capacity(100);
                for _ in 0..100 {
                    let start = Instant::now();
                    std::hint::black_box(render(c.projection(), full));
                    samples.push(start.elapsed().as_nanos());
                }
                println!("view pass={pass} full={full} ns={samples:?}");
            }
        }
        Ok(())
    }
}
