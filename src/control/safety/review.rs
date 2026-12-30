//! Merge by musical object. The UI selects versions, never arbitrary values.
use super::*;

#[derive(Clone, Copy)]
enum Field {
    Grid,
    Key,
    Tags,
    Cue(usize),
    Loop(usize),
}

impl Field {
    fn label(self) -> String {
        match self {
            Self::Grid => "Grille".into(),
            Self::Key => "Tonalité".into(),
            Self::Tags => "Tags".into(),
            Self::Cue(i) => format!("Repère {}", i + 1),
            Self::Loop(i) => format!("Boucle {}", i + 1),
        }
    }

    fn equal(self, a: &Preparation, b: &Preparation) -> bool {
        match self {
            Self::Grid => {
                a.bpm == b.bpm
                    && a.first == b.first
                    && a.anchors == b.anchors
                    && a.extrapolate == b.extrapolate
                    && a.approved == b.approved
            }
            Self::Tags => a.tags == b.tags,
            Self::Key => a.key == b.key,
            Self::Cue(i) => a.cues[i] == b.cues[i],
            Self::Loop(i) => a.loops[i] == b.loops[i],
        }
    }

    fn apply(self, src: &Preparation, dest: &mut Preparation) {
        match self {
            Self::Grid => {
                dest.bpm = src.bpm;
                dest.first = src.first;
                dest.approved = src.approved;
                dest.anchors.clone_from(&src.anchors);
                dest.extrapolate = src.extrapolate;
            }
            Self::Tags => dest.tags.clone_from(&src.tags),
            Self::Key => dest.key.clone_from(&src.key),
            Self::Cue(i) => dest.cues[i] = src.cues[i],
            Self::Loop(i) => dest.loops[i].clone_from(&src.loops[i]),
        }
    }

    fn display(self, p: &Preparation, rate: u32, anchor: Option<usize>) -> String {
        let clock = |frame: f64| {
            let ms = (frame * 1000. / rate.max(1) as f64).round() as u64;
            format!("{:02}:{:02},{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
        };
        let empty = || "—".to_owned();
        match self {
            Self::Grid => {
                let bpm = format!("{:.2}", p.bpm).replace('.', ",");
                let status = if p.approved {
                    "validée"
                } else {
                    "à vérifier"
                };
                let extension = if p.extrapolate { " · prolongée" } else { "" };
                let detail = anchor.map_or_else(String::new, |index| match p.anchors.get(index) {
                    Some(a) => format!(
                        " · ancre {} à {} (temps {:+})",
                        index + 1,
                        clock(a.frame),
                        a.beat
                    ),
                    None => format!(" · sans ancre {}", index + 1),
                });
                format!(
                    "{bpm} BPM · {} · {} ancres · {status}{extension}{detail}",
                    clock(p.first),
                    p.anchors.len()
                )
            }
            Self::Tags => {
                if p.tags.is_empty() {
                    empty()
                } else {
                    p.tags.join(", ")
                }
            }
            Self::Key => {
                if p.key.is_empty() {
                    empty()
                } else {
                    p.key.clone()
                }
            }
            Self::Cue(i) => p.cues[i].map_or_else(empty, clock),
            Self::Loop(i) => p.loops[i].as_ref().map_or_else(empty, |l| {
                let span = l
                    .beats
                    .map_or_else(|| "manuelle".into(), |n| format!("{n} temps"));
                format!(
                    "{} – {} · {span} · {}",
                    clock(l.start),
                    clock(l.end),
                    l.name
                )
            }),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Choice {
    Draft,
    Common,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    version: String,
    choices: Vec<Choice>,
}

impl Draft {
    // At most 19 fields. The order and decisions are bound to an immutable
    // pair of revisions by the draft token and the current shared revision.
    fn changed(&self, current: &Preparation) -> impl Iterator<Item = Field> {
        [Field::Grid, Field::Key, Field::Tags]
            .into_iter()
            .chain((0..8).map(Field::Cue))
            .chain((0..8).map(Field::Loop))
            .filter(|f| !f.equal(&self.base, &self.edit) && !f.equal(current, &self.edit))
    }

    pub(super) fn differences(&self, current: &Preparation, rate: u32) -> Vec<Value> {
        // Moving an anchor can leave the tempo, first beat and count unchanged.
        // Compare the same index in all three columns.
        let anchor = (0..self.edit.anchors.len().max(current.anchors.len()))
            .find(|&i| self.edit.anchors.get(i) != current.anchors.get(i));
        self.changed(current)
            .map(|field| {
                json!({
                    "label":field.label(), "base":field.display(&self.base, rate, anchor),
                    "draft":field.display(&self.edit, rate, anchor), "common":field.display(current, rate, anchor),
                    "conflict":!field.equal(&self.base, current)
                })
            })
            .collect()
    }

    pub(super) fn merge_for_track(
        &self,
        current: &Preparation,
        request: &str,
        rate: u32,
        len: usize,
    ) -> Result<Preparation> {
        let mut next = self.resolve(current, request)?;
        // A selected musical loop follows the resulting grid, even when
        // the loop and the grid were taken from different revisions.
        for i in 0..next.loops.len() {
            if let Some(saved) = &next.loops[i]
                && let Some(beats) = saved.beats
            {
                let end =
                    editor::musical_end(&next, saved.start, beats, rate).with_context(|| {
                        format!("Boucle {} incompatible avec la grille choisie", i + 1)
                    })?;
                ensure!(
                    end <= len as f64,
                    "Boucle {} hors du titre avec la grille choisie",
                    i + 1
                );
                if let Some(l) = &mut next.loops[i] {
                    l.end = end;
                }
            }
        }
        next.validate(len, rate)?;
        Ok(next)
    }

    fn resolve(&self, current: &Preparation, request: &str) -> Result<Preparation> {
        ensure!(request.len() <= 512, "Choix de comparaison trop longs");
        let choices = if request.starts_with('{') {
            let selection: Selection =
                serde_json::from_str(request).context("Choix de comparaison invalides")?;
            ensure!(
                selection.version == current.version.to_string()
                    && selection.choices.len() == self.changed(current).count(),
                "Comparaison périmée"
            );
            Some(selection.choices)
        } else {
            // Previous clients can still apply an unambiguous draft.
            ensure!(
                request == current.version.to_string(),
                "Comparez la version actuelle avant de valider"
            );
            None
        };
        let mut next = current.clone();
        for (i, field) in self.changed(current).enumerate() {
            if let Some(selected) = &choices {
                if matches!(selected[i], Choice::Common) {
                    continue;
                }
            } else {
                ensure!(
                    field.equal(&self.base, current),
                    "{} en conflit · comparez les deux versions",
                    field.label()
                );
            }
            field.apply(&self.edit, &mut next);
        }
        ensure!(
            next != *current,
            "Aucune modification retenue · conservez ou écartez le brouillon"
        );
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merged_grid_moves_musical_loop_end_or_keeps_the_draft() -> Result<()> {
        let mut base = Preparation {
            bpm: 120.,
            ..Default::default()
        };
        base.loops[0] = Some(gv_media::SavedLoop {
            name: "Intro".into(),
            start: 48_000.,
            end: 144_000.,
            beats: Some(4.),
        });
        let mut d = Draft {
            token: 1,
            id: "x".into(),
            title: "Test".into(),
            deck: 0,
            base: base.clone(),
            edit: base.clone(),
        };
        d.edit.bpm = 60.;
        assert!(d.merge_for_track(&base, "0", 48_000, 192_000).is_err());
        let next = d.merge_for_track(&base, "0", 48_000, 240_000)?;
        assert_eq!(next.loops[0].as_ref().unwrap().end, 240_000.);
        assert_eq!(base.loops[0].as_ref().unwrap().end, 144_000.);
        Ok(())
    }

    #[test]
    fn restored_editor_cannot_alias_an_existing_draft_token() -> Result<()> {
        let d = Draft {
            token: 1,
            id: "x".into(),
            title: "Test".into(),
            deck: 0,
            base: Preparation::default(),
            edit: Preparation::default(),
        };
        let mut state = Checkpoint {
            schema: 1,
            clean: false,
            set: None,
            decks: [None, None],
            reference: 0,
            quantize: false,
            queue: vec![],
            history: vec![],
            drafts: vec![d.clone()],
            editor: None,
        };
        assert!(parse(&serde_json::to_vec(&state)?).is_ok());
        state.editor = Some(d);
        assert!(parse(&serde_json::to_vec(&state)?).is_err());
        Ok(())
    }

    #[test]
    fn moved_anchor_is_visible_even_with_unchanged_tempo_and_count() {
        let base = Preparation {
            bpm: 120.,
            anchors: vec![
                gv_media::Anchor { frame: 0., beat: 0 },
                gv_media::Anchor {
                    frame: 96_000.,
                    beat: 4,
                },
            ],
            ..Default::default()
        };
        let mut d = Draft {
            token: 1,
            id: "x".into(),
            title: "Test".into(),
            deck: 0,
            base: base.clone(),
            edit: base.clone(),
        };
        d.edit.anchors[1].frame += 480.;
        let rows = d.differences(&base, 48_000);
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0]["draft"]
                .as_str()
                .unwrap()
                .contains("00:02,010 (temps +4)")
        );
        assert_ne!(rows[0]["draft"], rows[0]["common"]);
    }

    #[test]
    fn choose_conflicting_cues_without_splitting_grid_or_reverting_other_work() -> Result<()> {
        let base = Preparation {
            bpm: 120.,
            version: 3,
            ..Default::default()
        };
        let mut edit = base.clone();
        edit.bpm = 125.;
        edit.first = 800.;
        edit.cues[1] = Some(100.);
        edit.loops[3] = Some(gv_media::SavedLoop {
            name: "Rappel".into(),
            start: 5.,
            end: 100.,
            beats: None,
        });
        let mut common = base.clone();
        common.version = 5;
        common.approved = true;
        common.cues[1] = Some(200.);
        common.tags.push("bis".into());
        let d = Draft {
            token: 1,
            id: "x".into(),
            title: "Test".into(),
            deck: 0,
            base,
            edit,
        };
        let rows = d.differences(&common, 48000);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["conflict"], true);
        assert_eq!(rows[1]["conflict"], true);
        assert_eq!(rows[2]["conflict"], false);
        assert!(d.resolve(&common, "5").is_err());
        assert!(
            d.resolve(&common, r#"{"version":"5","choices":["draft"]}"#)
                .is_err()
        );
        assert!(
            d.resolve(
                &common,
                r#"{"version":"4","choices":["draft","draft","draft"]}"#
            )
            .is_err()
        );
        let merged = d.resolve(
            &common,
            r#"{"version":"5","choices":["common","draft","draft"]}"#,
        )?;
        assert_eq!(merged.cues[1], Some(100.));
        assert_eq!(merged.loops[3], d.edit.loops[3]);
        assert_eq!(
            (merged.version, merged.bpm, merged.first, merged.approved),
            (5, 120., 0., true)
        );
        assert_eq!(merged.tags, common.tags);
        Ok(())
    }
}
