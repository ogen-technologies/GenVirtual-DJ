//! Grille immuable construite hors du moteur. Les intervalles sont fermés
//! à gauche, avec le dernier point inclus. À une ancre intérieure le tempo
//! est donc celui du segment qui commence.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BeatAnchor {
    pub frame: f64,
    pub beat: i64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Segment {
    origin: BeatAnchor,
    pub(crate) period: f64,
    pub(crate) bpm: f64,
    start: f64,
    end: f64,
    last: bool,
}

impl Segment {
    pub(crate) fn contains(self, frame: f64) -> bool {
        frame >= self.start && (frame < self.end || self.last && frame == self.end)
    }

    pub(crate) fn beat(self, frame: f64) -> f64 {
        self.origin.beat as f64 + (frame - self.origin.frame) / self.period
    }
}

#[derive(Debug)]
pub struct BeatMap {
    anchors: Box<[BeatAnchor]>,
    segments: Box<[Segment]>,
    rate: u32,
}

impl BeatMap {
    pub const MAX_ANCHORS: usize = 4096;

    pub fn new(
        anchors: Vec<BeatAnchor>,
        rate: u32,
        extrapolate: bool,
    ) -> Result<Self, &'static str> {
        if !(2..=Self::MAX_ANCHORS).contains(&anchors.len()) || !(1..=768_000).contains(&rate) {
            return Err("Nombre d’ancres ou fréquence hors plage");
        }
        if anchors.iter().any(|a| {
            !(0.0..(1_u64 << 52) as f64).contains(&a.frame) || a.beat.unsigned_abs() > (1_u64 << 40)
        }) {
            return Err("Ancre hors plage");
        }
        let mut segments = Vec::with_capacity(anchors.len() - 1);
        for pair in anchors.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.beat >= b.beat || a.frame >= b.frame {
                return Err("Les ancres doivent être strictement croissantes");
            }
            let period = (b.frame - a.frame) / (b.beat - a.beat) as f64;
            let bpm = 60. * rate as f64 / period;
            if !(20.0..=400.0).contains(&bpm) {
                return Err("Tempo local hors plage (20–400 BPM)");
            }
            segments.push(Segment {
                origin: a,
                period,
                bpm,
                start: a.frame,
                end: b.frame,
                last: false,
            });
        }
        let last = segments.len() - 1;
        segments[last].last = true;
        if extrapolate {
            segments[0].start = 0.;
            segments[last].end = (1_u64 << 52) as f64;
        }
        Ok(Self {
            rate,
            anchors: anchors.into_boxed_slice(),
            segments: segments.into_boxed_slice(),
        })
    }

    /// Les deux extrémités sont incluses. Le domaine conserve toutes les
    /// ancres. Aucune valeur n'est produite en dehors des bornes approuvées.
    pub fn with_approved_range(mut self, start: f64, end: f64) -> Result<Self, &'static str> {
        let last = self.segments.len() - 1;
        if !(0.0..=self.anchors[0].frame).contains(&start)
            || !(self.anchors[last + 1].frame..=(1_u64 << 52) as f64).contains(&end)
        {
            return Err("Plage d’extrapolation invalide");
        }
        self.segments[0].start = start;
        self.segments[last].end = end;
        Ok(self)
    }

    pub fn anchors(&self) -> &[BeatAnchor] {
        &self.anchors
    }

    pub(crate) fn fits(&self, len: usize, rate: u32) -> bool {
        rate == self.rate && self.anchors[self.anchors.len() - 1].frame <= len as f64
    }

    pub(crate) fn segment(&self, frame: f64) -> Option<Segment> {
        let n = self.segments.partition_point(|s| s.start <= frame);
        let s = self.segments[n.saturating_sub(1)];
        s.contains(frame).then_some(s)
    }

    pub fn beat_at(&self, frame: f64) -> Option<f64> {
        self.segment(frame).map(|s| s.beat(frame))
    }

    pub fn frame_at(&self, beat: f64) -> Option<f64> {
        let n = self
            .segments
            .partition_point(|s| s.origin.beat as f64 <= beat);
        let s = self.segments[n.saturating_sub(1)];
        let frame = s.origin.frame + (beat - s.origin.beat as f64) * s.period;
        let last = self.anchors[self.anchors.len() - 1];
        if beat == last.beat as f64 {
            return Some(last.frame);
        }
        s.contains(frame).then_some(frame)
    }

    pub fn bpm_at(&self, frame: f64) -> Option<f64> {
        self.segment(frame).map(|s| s.bpm)
    }
}
