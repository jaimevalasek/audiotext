//! Filtered library queries (CAP-AAT-organize).
//!
//! Every surface that lists ideas comes through `list_filtered`. One builder
//! rather than one query per surface, for the reason the library listing already
//! had one: the parts that are easy to get subtly wrong — wildcard escaping, the
//! batched tag lookup, the date bounds — must not exist in five copies that can
//! drift apart.
//!
//! Two rules hold for everything here:
//!
//! * Only the *shape* of the SQL is built from data — the placeholder count and
//!   which clauses are present. Every value the user typed is bound
//!   (AC-AAT-organize-05).
//! * A date the user picked is a **local** day. The rows are UTC, so the bounds
//!   are converted before they reach SQL; comparing a local date against a UTC
//!   column directly would drop an idea captured at 22:00 out of "today".

use super::library::{CollectionRef, IdeaOrigin, IdeaStatus, IdeaSummary};
use crate::error::{AppError, AppResult, ErrorCode};
use chrono::{Local, NaiveDate, TimeZone, Utc};
use serde::Deserialize;
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;

pub const SEARCH_MAX_CHARS: usize = 500;
pub const TAG_FILTER_MAX_CHARS: usize = 40;
/// Ceiling on one page of results. The library is a personal one; a query that
/// would return more than this is a filter the user has not narrowed yet.
pub const RESULT_LIMIT: i64 = 500;

/// Wire keyword for "every collection". Absent means the same thing.
pub const SCOPE_ALL: &str = "all";
/// Wire keyword for "ideas that belong to no collection".
pub const SCOPE_UNASSIGNED: &str = "none";

/// Which collection the list is scoped to.
///
/// The wire form is a single string because the three cases are mutually
/// exclusive: two fields would allow "unassigned *and* collection X", a request
/// with no meaning that the boundary would have to reject anyway. Collection ids
/// are UUIDs, so neither keyword can collide with a real one — asserted below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectionScope {
    All,
    Unassigned,
    Only(String),
}

impl CollectionScope {
    pub fn parse(raw: Option<&str>) -> Self {
        let trimmed = raw.map(str::trim).unwrap_or_default();
        if trimmed.is_empty() || trimmed == SCOPE_ALL {
            Self::All
        } else if trimmed == SCOPE_UNASSIGNED {
            Self::Unassigned
        } else {
            Self::Only(trimmed.to_string())
        }
    }
}

/// What a list surface is asking for.
///
/// `Default` is the library proper with no filters, which is what the app opens
/// on: a missing field can only ever widen the query in the direction the user
/// already sees.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IdeaFilter {
    pub search: String,
    /// Absent means the active library. The window asks for archived and trashed
    /// explicitly, so a missing status can never widen what is listed.
    pub status: Option<IdeaStatus>,
    /// Empty means every origin. Repeating all three is the same query.
    pub origins: Vec<IdeaOrigin>,
    /// `all` / `none` / a collection id.
    pub collection: Option<String>,
    pub tag: Option<String>,
    /// Inclusive `YYYY-MM-DD` bounds, read as local days.
    pub from: Option<String>,
    pub to: Option<String>,
}

impl IdeaFilter {
    /// Everything the boundary refuses before a statement is prepared.
    pub fn validate(&self) -> AppResult<()> {
        if self.search.chars().count() > SEARCH_MAX_CHARS {
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "A busca excede o tamanho permitido.",
            ));
        }
        if let Some(tag) = self.tag.as_deref() {
            if tag.chars().count() > TAG_FILTER_MAX_CHARS {
                return Err(AppError::with_message(
                    ErrorCode::InvalidInput,
                    "A tag do filtro excede o tamanho permitido.",
                ));
            }
        }
        let from = parse_day(self.from.as_deref())?;
        let to = parse_day(self.to.as_deref())?;
        if let (Some(from), Some(to)) = (from, to) {
            if from > to {
                return Err(AppError::with_message(
                    ErrorCode::InvalidInput,
                    "A data inicial do filtro é posterior à final.",
                ));
            }
        }
        Ok(())
    }

    /// True when nothing beyond the lifecycle state is narrowing the list.
    ///
    /// The empty surface and the empty *slice* have different recoveries — one
    /// is "capture something", the other is "clear the filters" — so the two
    /// have to be distinguishable without asking the window to remember which
    /// controls it drew (AC-AAT-organize-01).
    pub fn is_unfiltered(&self) -> bool {
        self.search.trim().is_empty()
            && self.origins.is_empty()
            && matches!(
                CollectionScope::parse(self.collection.as_deref()),
                CollectionScope::All
            )
            && self.tag.as_deref().unwrap_or_default().trim().is_empty()
            && self.from.is_none()
            && self.to.is_none()
    }
}

fn parse_day(raw: Option<&str>) -> AppResult<Option<NaiveDate>> {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| {
            AppError::with_message(
                ErrorCode::InvalidInput,
                "Use uma data no formato AAAA-MM-DD no filtro.",
            )
        })
}

/// The UTC instant at which a local calendar day begins.
///
/// A local midnight can be ambiguous or non-existent under a DST transition;
/// taking the earliest valid instant keeps the bound deterministic instead of
/// letting the filter fail on two days of the year.
fn local_day_start(date: NaiveDate) -> AppResult<String> {
    let naive = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidInput))?;
    let local = Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&naive).latest())
        .ok_or_else(|| AppError::new(ErrorCode::InvalidInput))?;
    Ok(local.with_timezone(&Utc).to_rfc3339())
}

/// Escapes LIKE wildcards so a query containing `%`, `_` or `\` is matched as
/// the literal text the user typed (AC-AAT-organize-05).
pub fn escape_like(term: &str) -> String {
    let mut escaped = String::with_capacity(term.len() + 8);
    for character in term.chars() {
        match character {
            '\\' | '%' | '_' => {
                escaped.push('\\');
                escaped.push(character);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

/// `?1,?2,…` for `count` bound values. The ids are our own UUIDs and every one
/// of them is still bound, never interpolated — only the placeholder count is
/// built from data (AC-AAT-organize-05).
pub fn placeholders(count: usize) -> String {
    (1..=count)
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Collects bound values and hands back the placeholder that refers to each.
///
/// The whole point is that a clause can never be written with a value inline:
/// the only thing `add` returns is `?n`.
#[derive(Debug, Default)]
struct Bindings {
    values: Vec<String>,
}

impl Bindings {
    fn add(&mut self, value: impl Into<String>) -> String {
        self.values.push(value.into());
        format!("?{}", self.values.len())
    }
}

fn snippet_of(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 180 {
        return flat;
    }
    flat.chars().take(179).collect::<String>() + "…"
}

/// The library as the user normally sees it: active ideas, newest first.
pub async fn list_ideas(pool: &SqlitePool, search: &str) -> AppResult<Vec<IdeaSummary>> {
    list_ideas_in(pool, search, IdeaStatus::Active).await
}

/// The same listing for the Archive and Trash surfaces (AC-AAT-library-03).
pub async fn list_ideas_in(
    pool: &SqlitePool,
    search: &str,
    status: IdeaStatus,
) -> AppResult<Vec<IdeaSummary>> {
    list_filtered(
        pool,
        &IdeaFilter {
            search: search.to_string(),
            status: Some(status),
            ..IdeaFilter::default()
        },
    )
    .await
}

/// One lifecycle state, narrowed by any combination of the filters
/// (AC-AAT-organize-01).
pub async fn list_filtered(pool: &SqlitePool, filter: &IdeaFilter) -> AppResult<Vec<IdeaSummary>> {
    filter.validate()?;

    let mut binds = Bindings::default();
    let mut clauses: Vec<String> = Vec::new();

    let status = filter.status.unwrap_or(IdeaStatus::Active);
    clauses.push(format!("status = {}", binds.add(status.as_str())));

    let trimmed = filter.search.trim();
    if !trimmed.is_empty() {
        // Tags take part in the search, not only in the filter: a user who
        // tagged something "fiscal" expects to find it by typing "fiscal"
        // (AC-AAT-organize-01).
        let pattern = binds.add(format!("%{}%", escape_like(trimmed)));
        clauses.push(format!(
            "(title LIKE {pattern} ESCAPE '\\' \
              OR final_text LIKE {pattern} ESCAPE '\\' \
              OR IFNULL(source_text, '') LIKE {pattern} ESCAPE '\\' \
              OR EXISTS (SELECT 1 FROM idea_tags it JOIN tags t ON t.id = it.tag_id \
                         WHERE it.idea_id = ideas.id AND t.name LIKE {pattern} ESCAPE '\\'))"
        ));
    }

    if !filter.origins.is_empty() {
        let list = filter
            .origins
            .iter()
            .map(|origin| binds.add(origin.as_str()))
            .collect::<Vec<_>>()
            .join(",");
        clauses.push(format!("origin IN ({list})"));
    }

    match CollectionScope::parse(filter.collection.as_deref()) {
        CollectionScope::All => {}
        CollectionScope::Unassigned => clauses.push(
            "NOT EXISTS (SELECT 1 FROM idea_collections ic WHERE ic.idea_id = ideas.id)"
                .to_string(),
        ),
        CollectionScope::Only(id) => clauses.push(format!(
            "EXISTS (SELECT 1 FROM idea_collections ic \
             WHERE ic.idea_id = ideas.id AND ic.collection_id = {})",
            binds.add(id)
        )),
    }

    if let Some(tag) = filter
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM idea_tags it JOIN tags t ON t.id = it.tag_id \
             WHERE it.idea_id = ideas.id AND t.name = {} COLLATE NOCASE)",
            binds.add(tag)
        ));
    }

    if let Some(from) = parse_day(filter.from.as_deref())? {
        clauses.push(format!(
            "created_at >= {}",
            binds.add(local_day_start(from)?)
        ));
    }
    if let Some(to) = parse_day(filter.to.as_deref())? {
        // The bound is the start of the *next* local day and the comparison is
        // strict, so the last second of the chosen day is inside the slice.
        let next = to
            .succ_opt()
            .ok_or_else(|| AppError::new(ErrorCode::InvalidInput))?;
        clauses.push(format!(
            "created_at < {}",
            binds.add(local_day_start(next)?)
        ));
    }

    let sql = format!(
        "SELECT id, title, final_text, origin, status, created_at, updated_at, audio_filename
         FROM ideas
         WHERE {}
         ORDER BY created_at DESC
         LIMIT {RESULT_LIMIT}",
        clauses.join(" AND ")
    );

    let mut query = sqlx::query(&sql);
    for value in &binds.values {
        query = query.bind(value.as_str());
    }
    let rows = query.fetch_all(pool).await?;

    let mut ids = Vec::with_capacity(rows.len());
    for row in &rows {
        ids.push(row.try_get::<String, _>("id")?);
    }

    // Two batched lookups instead of two per row: a 500-item library used to
    // cost more than a thousand round trips before it could render.
    let mut tags_by_idea = load_tags_for(pool, &ids).await?;
    let mut collection_by_idea = load_collections_for(pool, &ids).await?;

    let mut summaries = Vec::with_capacity(rows.len());
    for row in rows {
        let id: String = row.try_get("id")?;
        let final_text: String = row.try_get("final_text")?;
        let audio_filename: Option<String> = row.try_get("audio_filename")?;
        let origin: String = row.try_get("origin")?;
        let status: String = row.try_get("status")?;

        summaries.push(IdeaSummary {
            snippet: snippet_of(&final_text),
            title: row.try_get("title")?,
            origin: IdeaOrigin::from_wire(&origin)?,
            status: IdeaStatus::from_wire(&status)?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            tags: tags_by_idea.remove(&id).unwrap_or_default(),
            collection: collection_by_idea.remove(&id),
            audio_kept: audio_filename.is_some(),
            id,
        });
    }
    Ok(summaries)
}

pub async fn load_tags_for(
    pool: &SqlitePool,
    idea_ids: &[String],
) -> AppResult<HashMap<String, Vec<String>>> {
    let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
    if idea_ids.is_empty() {
        return Ok(grouped);
    }

    let sql = format!(
        "SELECT it.idea_id AS idea_id, t.name AS name
         FROM tags t
         JOIN idea_tags it ON it.tag_id = t.id
         WHERE it.idea_id IN ({})
         ORDER BY t.name",
        placeholders(idea_ids.len())
    );
    let mut query = sqlx::query(&sql);
    for id in idea_ids {
        query = query.bind(id.as_str());
    }

    for row in query.fetch_all(pool).await? {
        let idea_id: String = row.try_get("idea_id")?;
        let name: String = row.try_get("name")?;
        grouped.entry(idea_id).or_default().push(name);
    }
    Ok(grouped)
}

/// The collection each idea belongs to, including whether that collection is
/// archived — an archived collection keeps its ideas listed and searchable, and
/// the association stays visible instead of quietly disappearing
/// (AC-AAT-organize-02).
pub async fn load_collections_for(
    pool: &SqlitePool,
    idea_ids: &[String],
) -> AppResult<HashMap<String, CollectionRef>> {
    let mut grouped: HashMap<String, CollectionRef> = HashMap::new();
    if idea_ids.is_empty() {
        return Ok(grouped);
    }

    let sql = format!(
        "SELECT ic.idea_id AS idea_id, c.id AS id, c.name AS name, c.status AS status
         FROM collections c
         JOIN idea_collections ic ON ic.collection_id = c.id
         WHERE ic.idea_id IN ({})",
        placeholders(idea_ids.len())
    );
    let mut query = sqlx::query(&sql);
    for id in idea_ids {
        query = query.bind(id.as_str());
    }

    for row in query.fetch_all(pool).await? {
        let idea_id: String = row.try_get("idea_id")?;
        let status: String = row.try_get("status")?;
        grouped.entry(idea_id).or_insert(CollectionRef {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            archived: status == "archived",
        });
    }
    Ok(grouped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_numbered_and_never_carry_a_value() {
        assert_eq!(placeholders(1), "?1");
        assert_eq!(placeholders(3), "?1,?2,?3");
        // Only the count reaches the SQL string; the ids themselves are bound.
        assert!(!placeholders(2).contains('\''));
    }

    #[test]
    fn like_wildcards_are_escaped_as_literals() {
        assert_eq!(escape_like("100%_teste"), "100\\%\\_teste");
        assert_eq!(escape_like("c:\\path"), "c:\\\\path");
    }

    #[test]
    fn every_bound_value_gets_its_own_placeholder() {
        let mut binds = Bindings::default();
        assert_eq!(binds.add("a"), "?1");
        assert_eq!(binds.add("b"), "?2");
        assert_eq!(binds.values, vec!["a".to_string(), "b".to_string()]);
    }

    /// The two scope keywords are chosen so a real id can never be read as one.
    #[test]
    fn a_collection_id_is_never_mistaken_for_a_keyword() {
        let id = uuid::Uuid::new_v4().to_string();
        assert_eq!(CollectionScope::parse(Some(&id)), CollectionScope::Only(id));
        assert_eq!(CollectionScope::parse(None), CollectionScope::All);
        assert_eq!(CollectionScope::parse(Some("  ")), CollectionScope::All);
        assert_eq!(
            CollectionScope::parse(Some(SCOPE_ALL)),
            CollectionScope::All
        );
        assert_eq!(
            CollectionScope::parse(Some(SCOPE_UNASSIGNED)),
            CollectionScope::Unassigned
        );
    }

    #[test]
    fn a_malformed_date_is_refused_before_any_statement() {
        let filter = IdeaFilter {
            from: Some("13/08/2026".into()),
            ..IdeaFilter::default()
        };
        let error = filter.validate().unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("AAAA-MM-DD"), "{}", error.message);
    }

    #[test]
    fn an_inverted_range_is_refused() {
        let filter = IdeaFilter {
            from: Some("2026-08-20".into()),
            to: Some("2026-08-10".into()),
            ..IdeaFilter::default()
        };
        assert_eq!(filter.validate().unwrap_err().code, ErrorCode::InvalidInput);
    }

    #[test]
    fn an_oversized_search_is_refused() {
        let filter = IdeaFilter {
            search: "a".repeat(SEARCH_MAX_CHARS + 1),
            ..IdeaFilter::default()
        };
        assert_eq!(filter.validate().unwrap_err().code, ErrorCode::InvalidInput);
    }

    /// The distinction the two empty states depend on.
    #[test]
    fn a_filter_knows_whether_it_is_narrowing_anything() {
        assert!(IdeaFilter::default().is_unfiltered());
        assert!(IdeaFilter {
            status: Some(IdeaStatus::Trashed),
            ..IdeaFilter::default()
        }
        .is_unfiltered());

        for narrowed in [
            IdeaFilter {
                search: "x".into(),
                ..IdeaFilter::default()
            },
            IdeaFilter {
                origins: vec![IdeaOrigin::Voice],
                ..IdeaFilter::default()
            },
            IdeaFilter {
                collection: Some(SCOPE_UNASSIGNED.into()),
                ..IdeaFilter::default()
            },
            IdeaFilter {
                tag: Some("fiscal".into()),
                ..IdeaFilter::default()
            },
            IdeaFilter {
                from: Some("2026-08-01".into()),
                ..IdeaFilter::default()
            },
        ] {
            assert!(!narrowed.is_unfiltered(), "{narrowed:?}");
        }
    }

    /// The day bound is a local instant expressed in UTC. Rows are written with
    /// `DateTime<Utc>::to_rfc3339`, which always uses `+00:00`, so the string
    /// comparison in SQL orders the same way the instants do.
    #[test]
    fn a_day_bound_is_converted_from_local_time_to_utc() {
        let bound = local_day_start(NaiveDate::from_ymd_opt(2026, 8, 13).unwrap()).unwrap();
        assert!(bound.ends_with("+00:00"), "{bound}");

        let expected = Local
            .with_ymd_and_hms(2026, 8, 13, 0, 0, 0)
            .earliest()
            .unwrap()
            .with_timezone(&Utc)
            .to_rfc3339();
        assert_eq!(bound, expected);
    }
}
