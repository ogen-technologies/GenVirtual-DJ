use super::{Connection, Library, Track, native_path, stamp};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Row, params, params_from_iter, types::Value};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const MAX_CACHED: usize = 65_536;
const MAX_AGE: Duration = Duration::from_secs(2);

/// Only one filter's *ordered identities* are cached. Both halves share the
/// same scan. The result is a short-lived navigation aid, never the truth
/// for deck admission, materialisation, set freeze or playlist export.
pub(super) struct Availability {
    sql: String,
    params: Vec<Value>,
    revision: (u64, u64),
    checked: Instant,
    pages: [Vec<CachedRow>; 2],
}

struct CachedRow {
    rid: i64,
    entry: Option<u64>,
    head: Option<i64>,
}

struct Window {
    offset: usize,
    limit: usize,
    max_total: Option<usize>,
}

const COLUMNS:&str="t.id,t.title,t.artist,coalesce(s.key_name,t.key_name),coalesce(s.bpm,t.bpm),
    t.energy,t.frames*1.0/t.rate,t.confidence,t.favorite,coalesce(c.version,0),coalesce(s.tags,'[]')";
const SNAPSHOT: &str = "LEFT JOIN changes c ON c.version=?2 AND c.track=t.id
    LEFT JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id";
// Project only the changed index keys, prior to filtering, ordering or
// pagination. This also handles duplicate entries in ordered playlists.
// The bound JSON is request-local, never a new persistent set model.
const CONCERT: &str = "(
    SELECT rowid,id,favorite,energy,head,search_text,search_key,search_bpm
    FROM tracks WHERE id NOT IN (SELECT key FROM json_each(?1))
    UNION ALL
    SELECT t.rowid,t.id,t.favorite,t.energy,j.value->>0,j.value->>1,j.value->>2,j.value->>3
    FROM json_each(?1) j JOIN tracks t ON t.id=j.key
)";
const LOCATION: &str = "LEFT JOIN locations l ON l.seq=(SELECT seq FROM locations WHERE track=t.id ORDER BY seq DESC LIMIT 1)";

fn decode(r: &Row<'_>) -> Result<Track> {
    let tags: String = r.get(10)?;
    ensure!(tags.len() <= 32768, "Étiquettes trop longues");
    Ok(Track {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        key: r.get(3)?,
        bpm: r.get(4)?,
        energy: r.get(5)?,
        duration: r.get(6)?,
        confidence: r.get(7)?,
        favorite: r.get(8)?,
        version: r.get(9)?,
        tags: serde_json::from_str(&tags)?,
        entry: r.get(11)?,
        path: Default::default(),
        missing: true,
    })
}

fn location(
    db: &Connection,
    id: &str,
    r: &Row<'_>,
    base: usize,
    alternatives: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<(std::path::PathBuf, bool)> {
    let Some(path) = r.get::<_, Option<Vec<u8>>>(base)? else {
        return Ok((Default::default(), true));
    };
    let latest = native_path(path)?;
    if stamp(&latest).ok() == Some((r.get(base + 1)?, r.get(base + 2)?)) {
        return Ok((latest, false));
    }
    if alternatives {
        let mut statement = db.prepare_cached(
            "SELECT path,bytes,modified FROM locations WHERE track=?1 ORDER BY seq DESC LIMIT -1 OFFSET 1")?;
        let mut paths = statement.query([id])?;
        while let Some(row) = paths.next()? {
            crate::check_cancel(cancelled)?;
            let path = native_path(row.get(0)?)?;
            if stamp(&path).ok() == Some((row.get(1)?, row.get(2)?)) {
                return Ok((path, false));
            }
        }
    }
    Ok((latest, true))
}

impl Library {
    fn projection(
        &self,
        pins: &BTreeMap<String, u64>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<String>> {
        ensure!(pins.len() <= 1026, "Trop de versions dans le set");
        if pins.is_empty() {
            return Ok(None);
        }
        let mut keys = BTreeMap::new();
        let mut st = self.db.prepare_cached(
            "SELECT t.title,t.artist,s.key_name,s.bpm,t.id,p.value
                FROM json_each(?1) p JOIN tracks t ON t.id=p.key
                LEFT JOIN changes c ON c.version=p.value AND c.track=t.id
                LEFT JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id
                WHERE t.head IS NOT p.value OR s.id IS NULL",
        )?;
        let mut rows = st.query([serde_json::to_string(pins)?])?;
        while let Some(r) = rows.next()? {
            crate::check_cancel(cancelled)?;
            let title = r.get_ref(0)?.as_str()?;
            let artist = r.get_ref(1)?.as_str()?;
            let (head, key, bpm) = match r.get::<_, Option<String>>(2)? {
                Some(key) => (r.get::<_, i64>(5)?, key, r.get::<_, f64>(3)?),
                // A missing pin cannot silently use the common index keys.
                None => (-1, String::new(), 0.),
            };
            ensure!(
                title.len() + artist.len() + key.len() <= 16384,
                "Métadonnées hors limites"
            );
            let text = format!("{title} {artist} {key} {bpm}").to_lowercase();
            keys.insert(
                r.get::<_, String>(4)?,
                (head, text, key.to_lowercase(), bpm),
            );
        }
        // Most freshly frozen sets still match the common index. Preserve
        // its B-tree ordering and avoid a full scan in that frequent case.
        if keys.is_empty() {
            return Ok(None);
        }
        Ok(Some(serde_json::to_string(&keys)?))
    }

    pub fn purge_availability(&self) {
        self.availability.replace(None);
    }

    fn cached_page(
        &self,
        cache: &Availability,
        available: bool,
        offset: usize,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<(Vec<Track>, usize)>> {
        let pages = &cache.pages[usize::from(available)];
        let mut tracks = Vec::with_capacity(limit.min(pages.len()));
        let mut stmt = self.db.prepare_cached(&format!(
            "SELECT {COLUMNS},NULL,l.path,l.bytes,l.modified FROM tracks t
            {SNAPSHOT} {LOCATION} WHERE t.rowid=?1"
        ))?;
        for CachedRow { rid, entry, head } in pages.iter().skip(offset).take(limit) {
            crate::check_cancel(cancelled)?;
            let mut rows = stmt.query(params![rid, head])?;
            let Some(r) = rows.next()? else {
                return Ok(None);
            };
            let mut track = decode(r)?;
            if *head != Some(-1) {
                (track.path, track.missing) =
                    location(&self.db, &track.id, r, 12, true, cancelled)?;
            }
            if track.missing == available {
                return Ok(None);
            }
            track.entry = *entry;
            tracks.push(track);
        }
        Ok(Some((tracks, pages.len())))
    }

    pub fn get(&self, id: &str) -> Result<Track> {
        self.get_at(id, None)
    }
    pub fn get_at(&self, id: &str, version: Option<u64>) -> Result<Track> {
        let sql = format!(
            "SELECT {COLUMNS},NULL,l.path,l.bytes,l.modified FROM tracks t
            JOIN changes c ON c.version=coalesce(?2,t.head) AND c.track=t.id
            JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id
            {LOCATION} WHERE t.id=?1"
        );
        let mut st = self.db.prepare_cached(&sql)?;
        let mut rows = st.query(params![id, version])?;
        let row = rows.next()?.context("Titre ou version introuvable")?;
        let mut track = decode(row)?;
        (track.path, track.missing) = location(&self.db, id, row, 12, true, &|| false)?;
        Ok(track)
    }

    pub fn search(
        &mut self,
        text: &str,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<Track>, usize)> {
        self.browse("all", text, offset, limit)
    }

    pub fn browse(
        &mut self,
        mode: &str,
        text: &str,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<Track>, usize)> {
        self.browse_cancellable(mode, text, offset, limit, &|| false)
    }

    pub fn browse_cancellable(
        &self,
        mode: &str,
        text: &str,
        offset: usize,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Vec<Track>, usize)> {
        self.browse_snapshot(mode, text, offset, limit.min(500), None, cancelled)
    }

    pub(super) fn browse_snapshot(
        &self,
        mode: &str,
        text: &str,
        offset: usize,
        limit: usize,
        max_total: Option<usize>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Vec<Track>, usize)> {
        self.browse_scope(
            mode,
            text,
            Window {
                offset,
                limit,
                max_total,
            },
            &BTreeMap::new(),
            cancelled,
        )
    }

    pub fn browse_concert(
        &self,
        mode: &str,
        text: &str,
        offset: usize,
        limit: usize,
        pins: &BTreeMap<String, u64>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Vec<Track>, usize)> {
        let (mut rows, total) = self.browse_scope(
            mode,
            text,
            Window {
                offset,
                limit: limit.min(500),
                max_total: None,
            },
            pins,
            cancelled,
        )?;
        for t in &mut rows {
            if let Some(&v) = pins.get(&t.id)
                && t.version != v
            {
                t.title = format!("{} · version concert introuvable", t.title);
                t.key.clear();
                t.bpm = 0.;
                t.tags.clear();
                t.version = v;
                t.missing = true;
                t.path.clear();
            }
        }
        Ok((rows, total))
    }

    fn browse_scope(
        &self,
        mode: &str,
        text: &str,
        window: Window,
        pins: &BTreeMap<String, u64>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Vec<Track>, usize)> {
        let Window {
            offset,
            limit,
            max_total,
        } = window;
        crate::check_cancel(cancelled)?;
        // One WAL view for both the total and the visible rows. Materializing a
        // dynamic list reads the matching locations once, even for long lists.
        let _snapshot = self.db.unchecked_transaction()?;
        let check_size = |count: usize| -> Result<()> {
            if let Some(max) = max_total {
                ensure!(
                    count <= max,
                    "Liste trop longue pour cette opération (maximum {max})"
                );
            }
            Ok(())
        };
        let mut queries = vec![Query::parse(text)?];
        let mut filters = vec![];
        let mut vars = vec![];
        let table = if let Some(keys) = self.projection(pins, cancelled)? {
            vars.push(Value::Text(keys));
            CONCERT
        } else {
            "tracks"
        };
        let mut order = "t.search_text";
        let mut tie = "t.id";
        let mut direction = "ASC";
        let mut entry = "NULL";
        let mut join = "";
        match mode {
            "all" => {}
            "history" => {
                join = "JOIN (SELECT track,max(seq) AS last FROM history GROUP BY track) h ON h.track=t.id";
                order = "h.last";
                direction = "DESC";
            }
            "favorite" => filters.push("t.favorite=1".to_string()),
            _ => {
                let list: u64 = mode
                    .strip_prefix("list:")
                    .context("Vue de bibliothèque inconnue")?
                    .parse()?;
                if let Some(text) = self.list_query(list)? {
                    queries.push(Query::parse(&text)?);
                } else {
                    join = "JOIN entries x ON x.track=t.id";
                    order = "x.rank";
                    tie = "x.id";
                    filters.push("x.list=?".to_owned());
                    vars.push(Value::Integer(list.try_into()?));
                    entry = "x.id";
                }
            }
        }
        let mut availability = None;
        for q in &queries {
            if let Some(value) = q.available {
                if availability.is_some_and(|v| v != value) {
                    return Ok((vec![], 0));
                }
                availability = Some(value);
            }
            q.sql(&mut filters, &mut vars);
        }
        let condition = if filters.is_empty() {
            "1".into()
        } else {
            filters.join(" AND ")
        };
        let mut tracks = Vec::with_capacity(limit.min(500));
        if let Some(available) = availability {
            // File availability cannot be selected by SQLite. Only project
            // identities and locations during the scan. Metadata and tags
            // are read once for each visible row, and a missing file incurs
            // no extra query when there is no alternate location on record.
            let sql = format!(
                "SELECT t.id,{entry},l.path,l.bytes,l.modified,EXISTS(
                SELECT 1 FROM locations prev WHERE prev.track=t.id AND prev.seq<l.seq),t.rowid,t.head
                FROM {table} t {join} {LOCATION} WHERE {condition}
                ORDER BY {order} {direction},{tie}"
            );
            let revision = (
                self.db
                    .pragma_query_value(None, "data_version", |r| r.get::<_, u64>(0))?,
                self.db.total_changes(),
            );
            if max_total.is_none() {
                let cache = self.availability.take();
                if let Some(cache) = cache
                    && cache.revision == revision
                    && cache.checked.elapsed() < MAX_AGE
                    && cache.sql == sql
                    && cache.params == vars
                    && let Some(page) =
                        self.cached_page(&cache, available, offset, limit, cancelled)?
                {
                    self.availability.replace(Some(cache));
                    return Ok(page);
                }
            }
            let mut cache = max_total.is_none().then(|| Availability {
                sql: sql.clone(),
                params: vars.clone(),
                revision,
                checked: Instant::now(),
                pages: Default::default(),
            });
            let mut candidates = self.db.prepare_cached(&sql)?;
            let mut rows = candidates.query(params_from_iter(vars.iter()))?;
            let mut metadata = self.db.prepare_cached(&format!(
                "SELECT {COLUMNS},NULL FROM tracks t {SNAPSHOT} WHERE t.id=?1"
            ))?;
            let mut total = 0;
            while let Some(r) = rows.next()? {
                crate::check_cancel(cancelled)?;
                let id = r.get_ref(0)?.as_str()?;
                let head: Option<i64> = r.get(7)?;
                let (path, missing) = if head == Some(-1) {
                    (Default::default(), true)
                } else {
                    location(&self.db, id, r, 2, r.get(5)?, cancelled)?
                };
                if let Some(state) = &mut cache {
                    if state.pages[0].len() + state.pages[1].len() == MAX_CACHED {
                        cache = None;
                    } else {
                        state.pages[usize::from(!missing)].push(CachedRow {
                            rid: r.get(6)?,
                            entry: r.get(1)?,
                            head,
                        });
                    }
                }
                if missing == available {
                    continue;
                }
                total += 1;
                check_size(total)?;
                if total <= offset || tracks.len() >= limit {
                    continue;
                }
                let mut row = metadata.query(params![id, head])?;
                let mut track = decode(row.next()?.context("Titre introuvable")?)?;
                track.path = path;
                track.missing = missing;
                track.entry = r.get(1)?;
                tracks.push(track);
            }
            if let Some(state) = cache
                && state.pages[0].len() + state.pages[1].len() >= 500
            {
                self.availability.replace(Some(state));
            }
            return Ok((tracks, total));
        }
        let sql = format!("SELECT count(*) FROM {table} t {join} WHERE {condition}");
        let total = self
            .db
            .prepare_cached(&sql)?
            .query_row(params_from_iter(vars.iter()), |r| r.get(0))?;
        check_size(total)?;
        crate::check_cancel(cancelled)?;
        if limit == 0 || offset >= total {
            return Ok((vec![], total));
        }
        vars.push(Value::Integer(limit as i64));
        vars.push(Value::Integer(offset.try_into()?));
        // Page narrow ordered identities before hydrating any location,
        // metadata or snapshot. The final ORDER BY preserves tie order.
        let sql = format!(
            "WITH page AS MATERIALIZED (
                SELECT t.rowid AS rid,{entry} AS item,{order} AS a,{tie} AS b,t.head AS head
                FROM {table} t {join} WHERE {condition}
                ORDER BY a {direction},b LIMIT ? OFFSET ?)
                SELECT {COLUMNS},p.item,l.path,l.bytes,l.modified
                FROM page p CROSS JOIN tracks t ON t.rowid=p.rid
                LEFT JOIN changes c ON c.version=p.head AND c.track=t.id
                LEFT JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id
                {LOCATION} ORDER BY p.a {direction},p.b"
        );
        let mut st = self.db.prepare_cached(&sql)?;
        let mut rows = st.query(params_from_iter(vars.iter()))?;
        while let Some(r) = rows.next()? {
            crate::check_cancel(cancelled)?;
            let mut t = decode(r)?;
            (t.path, t.missing) = location(&self.db, &t.id, r, 12, true, cancelled)?;
            tracks.push(t);
        }
        Ok((tracks, total))
    }
}

/// A dynamic playlist and a temporary filter are ANDed, never substituted
/// into SQL. Only typed filter operators generate fixed SQL fragments.
pub struct Query {
    text: String,
    bpm: Option<(f64, f64)>,
    energy: Option<(f64, f64)>,
    tags: Vec<String>,
    key: Option<String>,
    available: Option<bool>,
    favorite: Option<bool>,
}

impl Query {
    pub fn matches(&self, t: &Track) -> bool {
        self.bpm.is_none_or(|(a, b)| (a..=b).contains(&t.bpm))
            && self.energy.is_none_or(|(a, b)| (a..=b).contains(&t.energy))
            && self.key.as_ref().is_none_or(|k| k == &t.key.to_lowercase())
            && self.available.is_none_or(|v| v != t.missing)
            && self.favorite.is_none_or(|v| v == t.favorite)
            && self
                .tags
                .iter()
                .all(|tag| t.tags.iter().any(|v| &v.to_lowercase() == tag))
            && (self.text.is_empty()
                || format!("{} {} {} {}", t.title, t.artist, t.key, t.bpm)
                    .to_lowercase()
                    .contains(&self.text))
    }
    fn sql(&self, filters: &mut Vec<String>, vars: &mut Vec<Value>) {
        if let Some(value) = self.favorite {
            filters.push("t.favorite=?".into());
            vars.push(Value::Integer(i64::from(value)));
        }
        if let Some((a, b)) = self.bpm {
            filters.push("t.search_bpm BETWEEN ? AND ?".into());
            vars.extend([Value::Real(a), Value::Real(b)]);
        }
        if let Some((a, b)) = self.energy {
            filters.push("t.energy BETWEEN ? AND ?".into());
            vars.extend([Value::Real(a), Value::Real(b)]);
        }
        if let Some(key) = &self.key {
            filters.push("t.search_key=?".into());
            vars.push(Value::Text(key.clone()));
        }
        for tag in &self.tags {
            filters
                .push("t.head IN (SELECT c.version FROM tag_index i JOIN changes c ON c.snapshot=i.snapshot WHERE i.tag=?)".into());
            vars.push(Value::Text(tag.clone()));
        }
        if !self.text.is_empty() {
            filters.push("instr(t.search_text,?)>0".into());
            vars.push(Value::Text(self.text.clone()));
        }
    }
    pub fn parse(text: &str) -> Result<Self> {
        ensure!(text.len() <= 2048, "Recherche trop longue");
        let mut q = Self {
            text: String::new(),
            bpm: None,
            energy: None,
            tags: vec![],
            key: None,
            available: None,
            favorite: None,
        };
        let mut terms = vec![];
        let text = text.to_lowercase();
        for token in text.split_whitespace() {
            match token.split_once(':') {
                Some(("bpm", value)) => q.bpm = Some(Self::range(value)?),
                Some(("energy" | "énergie", value)) => q.energy = Some(Self::range(value)?),
                Some(("key" | "tonalité", value)) => q.key = Some(value.into()),
                Some(("tag", value)) => {
                    ensure!(
                        !value.is_empty() && q.tags.len() < 64,
                        "Filtre d’étiquettes invalide"
                    );
                    q.tags.push(value.to_owned());
                }
                Some(("missing" | "absent", value)) => q.available = Some(!Self::flag(value)?),
                Some(("available" | "disponible", value)) => q.available = Some(Self::flag(value)?),
                Some(("favorite" | "favori", value)) => q.favorite = Some(Self::flag(value)?),
                _ => terms.push(token),
            }
        }
        q.text = terms.join(" ");
        Ok(q)
    }
    fn flag(text: &str) -> Result<bool> {
        match text {
            "1" | "oui" | "true" | "yes" => Ok(true),
            "0" | "non" | "false" | "no" => Ok(false),
            _ => bail!("Valeur de filtre attendue, oui ou non"),
        }
    }
    fn range(text: &str) -> Result<(f64, f64)> {
        let text = text.replace(',', ".");
        let (lo, hi) = text.split_once('-').unwrap_or((&text, &text));
        let (a, b) = (lo.parse::<f64>()?, hi.parse::<f64>()?);
        ensure!(
            a.is_finite() && b.is_finite() && a <= b,
            "Bornes de filtre invalides"
        );
        Ok((a, b))
    }
}
