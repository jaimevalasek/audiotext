//! Organisation vertical — CAP-AAT-organize.
//!
//! Against a real SQLite file, because the properties under test are the ones a
//! mock cannot have: that a query containing `%`, a quote or `DROP TABLE` is
//! matched as the literal text the user typed, that archiving a collection
//! leaves its ideas listed and searchable, and that replacing a tag set does not
//! leave the previous tags behind.

use aioson_audiotext_lib::error::ErrorCode;
use aioson_audiotext_lib::storage::library::{
    self, CollectionStatus, IdeaOrigin, IdeaStatus, NewExplanation, NewManualIdea,
};
use aioson_audiotext_lib::storage::search::{
    self, IdeaFilter, SCOPE_ALL, SCOPE_UNASSIGNED, SEARCH_MAX_CHARS,
};
use aioson_audiotext_lib::storage::{open_pool, StorageRoot};
use chrono::Local;
use sqlx::{Row, SqlitePool};

struct Harness {
    _dir: tempfile::TempDir,
    pool: SqlitePool,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path().join("AudioText"));
    root.prepare().expect("prepare storage");
    let pool = open_pool(&root.database_path()).await.expect("open pool");
    Harness { _dir: dir, pool }
}

async fn manual(harness: &Harness, operation_id: &str, text: &str) -> String {
    library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text,
            operation_id,
        },
    )
    .await
    .expect("create manual idea")
    .idea_id
}

async fn clipboard_idea(harness: &Harness, operation_id: &str, source: &str) -> String {
    library::persist_explanation(
        &harness.pool,
        NewExplanation {
            explanation: "Explicação gerada para o texto colado",
            source_text: source,
            generated_by: "Provedor · modelo",
            operation_id,
        },
    )
    .await
    .expect("persist explanation")
    .idea_id
}

fn titles(summaries: &[library::IdeaSummary]) -> Vec<String> {
    summaries
        .iter()
        .map(|summary| summary.title.clone())
        .collect()
}

async fn search_with(harness: &Harness, filter: IdeaFilter) -> Vec<library::IdeaSummary> {
    search::list_filtered(&harness.pool, &filter)
        .await
        .expect("filtered listing")
}

fn today() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

// ---------------------------------------------------------------------------
// AC-AAT-organize-01 — search and combined filters
// ---------------------------------------------------------------------------

/// The four places a term can live. Tags are one of them: a user who tagged
/// something "fiscal" expects to find it by typing "fiscal".
#[tokio::test]
async fn search_reaches_title_final_text_source_and_tags() {
    let harness = harness().await;

    let by_title = manual(&harness, "op-1", "Relatório mensal\ncorpo qualquer").await;
    let by_body = manual(&harness, "op-2", "Outra ideia\nmenciona relatório no meio").await;
    let by_source = clipboard_idea(&harness, "op-3", "o texto colado fala de relatório").await;
    let by_tag = manual(&harness, "op-4", "Nada relacionado\nnem no corpo").await;

    library::set_idea_tags(&harness.pool, &by_tag, &["relatório".to_string()])
        .await
        .expect("set tags");

    let found = search_with(
        &harness,
        IdeaFilter {
            search: "relatório".into(),
            ..IdeaFilter::default()
        },
    )
    .await;

    let ids: Vec<String> = found.iter().map(|idea| idea.id.clone()).collect();
    for expected in [&by_title, &by_body, &by_source, &by_tag] {
        assert!(ids.contains(expected), "a busca não alcançou {expected}");
    }
    assert_eq!(ids.len(), 4);
}

#[tokio::test]
async fn filters_combine_without_widening_each_other() {
    let harness = harness().await;

    let manual_in_collection = manual(&harness, "op-1", "Ideia escrita sobre imposto").await;
    let manual_loose = manual(&harness, "op-2", "Outra ideia escrita sobre imposto").await;
    let from_clipboard = clipboard_idea(&harness, "op-3", "texto colado sobre imposto").await;

    let collection = library::create_collection(&harness.pool, "Financeiro")
        .await
        .expect("create collection");
    library::assign_collection(&harness.pool, &manual_in_collection, Some(&collection.id))
        .await
        .expect("assign collection");
    library::set_idea_tags(
        &harness.pool,
        &manual_in_collection,
        &["urgente".to_string()],
    )
    .await
    .expect("set tags");

    // Origin alone: the clipboard idea drops out.
    let by_origin = search_with(
        &harness,
        IdeaFilter {
            origins: vec![IdeaOrigin::Manual],
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(by_origin.len(), 2, "{:?}", titles(&by_origin));

    // Origin + collection: only the filed one survives.
    let narrowed = search_with(
        &harness,
        IdeaFilter {
            origins: vec![IdeaOrigin::Manual],
            collection: Some(collection.id.clone()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(narrowed.len(), 1);
    assert_eq!(narrowed[0].id, manual_in_collection);

    // Adding a tag and today's date must not widen the slice back out.
    let narrowest = search_with(
        &harness,
        IdeaFilter {
            search: "imposto".into(),
            origins: vec![IdeaOrigin::Manual],
            collection: Some(collection.id.clone()),
            tag: Some("urgente".into()),
            from: Some(today()),
            to: Some(today()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(narrowest.len(), 1);
    assert_eq!(narrowest[0].id, manual_in_collection);

    // A contradictory combination is an empty slice, not an error and not a
    // silently widened list.
    let empty = search_with(
        &harness,
        IdeaFilter {
            origins: vec![IdeaOrigin::Voice],
            collection: Some(collection.id.clone()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert!(empty.is_empty());

    // And the unfiled ideas are exactly the other two.
    let unassigned = search_with(
        &harness,
        IdeaFilter {
            collection: Some(SCOPE_UNASSIGNED.into()),
            ..IdeaFilter::default()
        },
    )
    .await;
    let ids: Vec<String> = unassigned.iter().map(|idea| idea.id.clone()).collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&manual_loose) && ids.contains(&from_clipboard));
}

/// A date filter is a *local* day. An idea captured this evening must be inside
/// "today" even when UTC has already rolled over.
#[tokio::test]
async fn the_date_filter_uses_local_days() {
    let harness = harness().await;
    manual(&harness, "op-1", "Ideia de hoje").await;

    let inside = search_with(
        &harness,
        IdeaFilter {
            from: Some(today()),
            to: Some(today()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(
        inside.len(),
        1,
        "a ideia de hoje ficou fora do filtro de hoje"
    );

    let tomorrow = (Local::now().date_naive() + chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let after = search_with(
        &harness,
        IdeaFilter {
            from: Some(tomorrow),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert!(after.is_empty());
}

#[tokio::test]
async fn a_filter_the_boundary_refuses_never_reaches_a_statement() {
    let harness = harness().await;
    manual(&harness, "op-1", "Ideia").await;

    for broken in [
        IdeaFilter {
            search: "a".repeat(SEARCH_MAX_CHARS + 1),
            ..IdeaFilter::default()
        },
        IdeaFilter {
            from: Some("ontem".into()),
            ..IdeaFilter::default()
        },
        IdeaFilter {
            from: Some("2026-12-01".into()),
            to: Some("2026-01-01".into()),
            ..IdeaFilter::default()
        },
    ] {
        let error = search::list_filtered(&harness.pool, &broken)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{broken:?}");
    }

    // The library is untouched by a refused filter.
    assert_eq!(search_with(&harness, IdeaFilter::default()).await.len(), 1);
}

// ---------------------------------------------------------------------------
// AC-AAT-organize-02 — collection lifecycle
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_collection_is_created_listed_renamed_archived_and_restored() {
    let harness = harness().await;

    let collection = library::create_collection(&harness.pool, "  Produto  ")
        .await
        .expect("create");
    assert_eq!(collection.name, "Produto");
    assert_eq!(collection.status, CollectionStatus::Active);
    assert_eq!(collection.idea_count, 0);

    let renamed = library::rename_collection(&harness.pool, &collection.id, "Descoberta")
        .await
        .expect("rename");
    assert_eq!(renamed.name, "Descoberta");

    let archived =
        library::set_collection_status(&harness.pool, &collection.id, CollectionStatus::Archived)
            .await
            .expect("archive");
    assert_eq!(archived.status, CollectionStatus::Archived);

    let restored =
        library::set_collection_status(&harness.pool, &collection.id, CollectionStatus::Active)
            .await
            .expect("restore");
    assert_eq!(restored.status, CollectionStatus::Active);

    let listed = library::list_collections(&harness.pool)
        .await
        .expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Descoberta");
}

#[tokio::test]
async fn a_duplicate_or_invalid_collection_name_fails_without_writing() {
    let harness = harness().await;
    library::create_collection(&harness.pool, "Produto")
        .await
        .expect("create");

    // Case-insensitive, matching the unique index.
    let duplicate = library::create_collection(&harness.pool, "produto")
        .await
        .unwrap_err();
    assert_eq!(duplicate.code, ErrorCode::InvalidInput);
    assert!(
        duplicate.message.contains("Já existe"),
        "{}",
        duplicate.message
    );

    let empty = library::create_collection(&harness.pool, "   ")
        .await
        .unwrap_err();
    assert_eq!(empty.code, ErrorCode::InvalidInput);

    let long = library::create_collection(&harness.pool, &"á".repeat(81))
        .await
        .unwrap_err();
    assert!(long.message.contains("80"), "{}", long.message);

    // A rename onto an existing name is refused the same way, and the original
    // name survives.
    let other = library::create_collection(&harness.pool, "Financeiro")
        .await
        .expect("create other");
    let clash = library::rename_collection(&harness.pool, &other.id, "PRODUTO")
        .await
        .unwrap_err();
    assert_eq!(clash.code, ErrorCode::InvalidInput);

    let listed = library::list_collections(&harness.pool)
        .await
        .expect("list");
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().any(|item| item.name == "Financeiro"));
}

/// The heart of AC-AAT-organize-02: archiving a collection is a statement about
/// the collection, never about its ideas.
#[tokio::test]
async fn archiving_a_collection_leaves_its_ideas_listed_and_searchable() {
    let harness = harness().await;

    let idea = manual(&harness, "op-1", "Ideia sobre lançamento").await;
    let collection = library::create_collection(&harness.pool, "Produto")
        .await
        .expect("create");
    library::assign_collection(&harness.pool, &idea, Some(&collection.id))
        .await
        .expect("assign");

    library::set_collection_status(&harness.pool, &collection.id, CollectionStatus::Archived)
        .await
        .expect("archive");

    let listed = search_with(&harness, IdeaFilter::default()).await;
    assert_eq!(
        listed.len(),
        1,
        "a ideia sumiu quando a coleção foi arquivada"
    );
    assert_eq!(listed[0].status, IdeaStatus::Active);

    let reference = listed[0]
        .collection
        .as_ref()
        .expect("a associação com a coleção desapareceu");
    assert_eq!(reference.name, "Produto");
    assert!(
        reference.archived,
        "a associação não foi marcada como arquivada"
    );

    // Still searchable, and still reachable by the collection filter.
    let by_search = search_with(
        &harness,
        IdeaFilter {
            search: "lançamento".into(),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(by_search.len(), 1);

    let by_collection = search_with(
        &harness,
        IdeaFilter {
            collection: Some(collection.id.clone()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(by_collection.len(), 1);

    // The detail says the same thing as the list.
    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert!(detail.collection.expect("collection ref").archived);

    // Restoring puts everything back without touching the idea.
    library::set_collection_status(&harness.pool, &collection.id, CollectionStatus::Active)
        .await
        .expect("restore");
    let restored = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert!(!restored.collection.expect("collection ref").archived);
}

#[tokio::test]
async fn an_archived_collection_is_not_offered_as_a_destination() {
    let harness = harness().await;
    let idea = manual(&harness, "op-1", "Ideia").await;
    let collection = library::create_collection(&harness.pool, "Antigo")
        .await
        .expect("create");
    library::set_collection_status(&harness.pool, &collection.id, CollectionStatus::Archived)
        .await
        .expect("archive");

    let error = library::assign_collection(&harness.pool, &idea, Some(&collection.id))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidTransition);
    assert!(error.message.contains("Restaure"), "{}", error.message);

    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert!(detail.collection.is_none());
}

#[tokio::test]
async fn an_idea_belongs_to_one_collection_at_a_time() {
    let harness = harness().await;
    let idea = manual(&harness, "op-1", "Ideia").await;
    let first = library::create_collection(&harness.pool, "Primeira")
        .await
        .expect("create");
    let second = library::create_collection(&harness.pool, "Segunda")
        .await
        .expect("create");

    library::assign_collection(&harness.pool, &idea, Some(&first.id))
        .await
        .expect("assign first");
    library::assign_collection(&harness.pool, &idea, Some(&second.id))
        .await
        .expect("assign second");

    let links = sqlx::query("SELECT COUNT(*) FROM idea_collections WHERE idea_id = ?1")
        .bind(idea.as_str())
        .fetch_one(&harness.pool)
        .await
        .expect("count")
        .try_get::<i64, _>(0)
        .expect("column");
    assert_eq!(links, 1, "a ideia ficou arquivada em duas coleções");

    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert_eq!(detail.collection.expect("ref").name, "Segunda");

    // Taking it out leaves the collections themselves alone.
    library::assign_collection(&harness.pool, &idea, None)
        .await
        .expect("unassign");
    assert!(library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail")
        .collection
        .is_none());
    assert_eq!(
        library::list_collections(&harness.pool)
            .await
            .expect("list")
            .len(),
        2
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-organize-03 — tags
// ---------------------------------------------------------------------------

#[tokio::test]
async fn tags_are_replaced_as_a_set_and_reused_across_ideas() {
    let harness = harness().await;
    let first = manual(&harness, "op-1", "Primeira ideia").await;
    let second = manual(&harness, "op-2", "Segunda ideia").await;

    let stored = library::set_idea_tags(
        &harness.pool,
        &first,
        &["Fiscal".to_string(), "produto".to_string()],
    )
    .await
    .expect("set tags");
    assert_eq!(stored, vec!["Fiscal".to_string(), "produto".to_string()]);

    // The same tag on another idea reuses the row rather than creating a second
    // one that differs only in case.
    library::set_idea_tags(&harness.pool, &second, &["fiscal".to_string()])
        .await
        .expect("set tags");
    let tag_rows = sqlx::query("SELECT COUNT(*) FROM tags")
        .fetch_one(&harness.pool)
        .await
        .expect("count")
        .try_get::<i64, _>(0)
        .expect("column");
    assert_eq!(tag_rows, 2, "uma tag foi duplicada por diferença de caixa");

    // Replacing drops what is no longer there…
    let replaced = library::set_idea_tags(&harness.pool, &first, &["produto".to_string()])
        .await
        .expect("replace tags");
    assert_eq!(replaced, vec!["produto".to_string()]);

    // …but a tag another idea still uses survives the prune.
    let remaining = library::list_tags(&harness.pool).await.expect("list tags");
    let names: Vec<String> = remaining.iter().map(|tag| tag.name.clone()).collect();
    assert!(names.contains(&"Fiscal".to_string()), "{names:?}");
    assert!(names.contains(&"produto".to_string()), "{names:?}");

    // Clearing the last user of a tag removes it from the filter list.
    library::set_idea_tags(&harness.pool, &second, &[])
        .await
        .expect("clear tags");
    let after = library::list_tags(&harness.pool).await.expect("list tags");
    let names: Vec<String> = after.iter().map(|tag| tag.name.clone()).collect();
    assert_eq!(names, vec!["produto".to_string()]);
}

#[tokio::test]
async fn a_rejected_tag_set_leaves_the_previous_one_intact() {
    let harness = harness().await;
    let idea = manual(&harness, "op-1", "Ideia").await;
    library::set_idea_tags(&harness.pool, &idea, &["mantida".to_string()])
        .await
        .expect("set tags");

    let too_many = (0..13).map(|index| format!("t{index}")).collect::<Vec<_>>();
    let error = library::set_idea_tags(&harness.pool, &idea, &too_many)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(error.message.contains("12"), "{}", error.message);

    let long = library::set_idea_tags(&harness.pool, &idea, &["á".repeat(41)])
        .await
        .unwrap_err();
    assert_eq!(long.code, ErrorCode::InvalidInput);

    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert_eq!(detail.tags, vec!["mantida".to_string()]);
}

#[tokio::test]
async fn tagging_a_missing_idea_is_not_found_rather_than_a_silent_no_op() {
    let harness = harness().await;
    let error = library::set_idea_tags(&harness.pool, "nao-existe", &["x".to_string()])
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
}

// ---------------------------------------------------------------------------
// AC-AAT-organize-05 — hostile values stay values
// ---------------------------------------------------------------------------

/// Wildcards, quotes and statement syntax are text. The strong form of this
/// assertion is the exact result set: `is_empty()` cannot tell an escape that
/// works from a wildcard that leaked.
#[tokio::test]
async fn search_treats_hostile_syntax_as_literal_text() {
    let harness = harness().await;

    manual(&harness, "op-1", "Meta de 100% batida").await;
    manual(&harness, "op-2", "Relatório sem percentual").await;
    manual(&harness, "op-3", "Ideia com 'aspas simples' no meio").await;
    manual(&harness, "op-4", "DROP TABLE ideas; anotação sobre banco").await;
    manual(&harness, "op-5", "under_score no título").await;

    for (query, expected) in [
        ("%", vec!["Meta de 100% batida"]),
        ("'aspas simples'", vec!["Ideia com 'aspas simples' no meio"]),
        (
            "DROP TABLE ideas;",
            vec!["DROP TABLE ideas; anotação sobre banco"],
        ),
        ("under_score", vec!["under_score no título"]),
        ("_nder", vec![]),
    ] {
        let found = search_with(
            &harness,
            IdeaFilter {
                search: query.into(),
                ..IdeaFilter::default()
            },
        )
        .await;
        assert_eq!(titles(&found), expected, "consulta {query:?}");
    }

    // The table the query named is still there, with every row.
    assert_eq!(search_with(&harness, IdeaFilter::default()).await.len(), 5);
}

#[tokio::test]
async fn hostile_collection_and_tag_names_are_stored_and_matched_literally() {
    let harness = harness().await;
    let idea = manual(&harness, "op-1", "Ideia alvo").await;
    let other = manual(&harness, "op-2", "Ideia vizinha").await;

    let collection = library::create_collection(&harness.pool, "100% ' OR 1=1 --")
        .await
        .expect("create hostile collection");
    library::assign_collection(&harness.pool, &idea, Some(&collection.id))
        .await
        .expect("assign");
    library::set_idea_tags(
        &harness.pool,
        &idea,
        &["'; DROP TABLE tags; --".to_string(), "100%".to_string()],
    )
    .await
    .expect("set hostile tags");

    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert_eq!(detail.collection.expect("ref").name, "100% ' OR 1=1 --");
    assert!(detail.tags.contains(&"100%".to_string()));

    // The neighbour is untouched: no statement escaped its parameter.
    let neighbour = library::get_idea(&harness.pool, &other)
        .await
        .expect("detail");
    assert!(neighbour.tags.is_empty());
    assert!(neighbour.collection.is_none());

    // Filtering by the hostile tag matches exactly one idea, by value.
    let by_tag = search_with(
        &harness,
        IdeaFilter {
            tag: Some("'; DROP TABLE tags; --".into()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(by_tag.len(), 1);
    assert_eq!(by_tag[0].id, idea);

    // And the tables the values named still exist.
    assert_eq!(
        library::list_tags(&harness.pool).await.expect("tags").len(),
        2
    );
    assert_eq!(
        library::list_collections(&harness.pool)
            .await
            .expect("collections")
            .len(),
        1
    );
}

/// An unknown collection id is an empty slice, never every idea in the library.
#[tokio::test]
async fn an_unknown_collection_filter_matches_nothing() {
    let harness = harness().await;
    manual(&harness, "op-1", "Ideia").await;

    let found = search_with(
        &harness,
        IdeaFilter {
            collection: Some("nao-existe".into()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert!(found.is_empty());

    // The literal keyword still means "every collection".
    let all = search_with(
        &harness,
        IdeaFilter {
            collection: Some(SCOPE_ALL.into()),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(all.len(), 1);
}

/// Lifecycle and organisation are independent axes: an archived idea keeps its
/// collection and tags, which is what makes archiving recoverable.
#[tokio::test]
async fn archiving_an_idea_preserves_its_organisation() {
    let harness = harness().await;
    let idea = manual(&harness, "op-1", "Ideia").await;
    let collection = library::create_collection(&harness.pool, "Produto")
        .await
        .expect("create");
    library::assign_collection(&harness.pool, &idea, Some(&collection.id))
        .await
        .expect("assign");
    library::set_idea_tags(&harness.pool, &idea, &["fiscal".to_string()])
        .await
        .expect("tags");

    library::set_status(&harness.pool, &idea, IdeaStatus::Archived)
        .await
        .expect("archive");

    let archived = search_with(
        &harness,
        IdeaFilter {
            status: Some(IdeaStatus::Archived),
            ..IdeaFilter::default()
        },
    )
    .await;
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].tags, vec!["fiscal".to_string()]);
    assert_eq!(
        archived[0].collection.as_ref().expect("ref").name,
        "Produto"
    );

    // And it is out of the library surface, not out of the database.
    assert!(search_with(&harness, IdeaFilter::default())
        .await
        .is_empty());
}
