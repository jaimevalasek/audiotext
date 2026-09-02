//! The pt-BR listening gate — AC-AAT-speak-03, PROM-011.
//!
//! This is the harness for a decision, not a test of code. It is `#[ignore]`d
//! because it cannot pass without an approved voice installed, and a gate that
//! reports success while the thing it gates is absent is worse than no gate.
//!
//! Run it deliberately:
//!
//! ```text
//! npm run test:rust -- --test tts_pt_br_gate -- --ignored --nocapture
//! ```
//!
//! What the run produces is a report and a set of WAV files for the owner to
//! listen to. The technical budgets below can fail on their own; intelligibility
//! cannot be asserted by a machine, and the plan is explicit that the owner's
//! own listening is the gate. Nothing marks the provider ready but that.

use aioson_audiotext_lib::providers::tts::{segment_text, TtsProvider, UnavailableTts};
use serde::Deserialize;
use std::time::Instant;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Corpus {
    schema_version: u32,
    language: String,
    budgets: Budgets,
    voices: Vec<Voice>,
    items: Vec<Item>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Budgets {
    first_audio_p95_ms: u64,
    #[allow(dead_code)]
    max_resident_mib: u64,
    #[allow(dead_code)]
    max_cpu_cores: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Voice {
    id: String,
    label: String,
    #[allow(dead_code)]
    lang_code: String,
}

#[derive(Debug, Deserialize)]
struct Item {
    id: String,
    why: String,
    text: String,
}

const CORPUS: &str = include_str!("../../tests/fixtures/tts/pt_br_corpus.json");

fn corpus() -> Corpus {
    serde_json::from_str(CORPUS).expect("o corpus pt-BR precisa ser um JSON válido")
}

/// Runs with the normal suite: the corpus is an artefact of this repository and
/// a malformed one must not be discovered only on gate day.
#[test]
fn the_corpus_is_well_formed_and_covers_the_declared_categories() {
    let corpus = corpus();

    assert_eq!(corpus.schema_version, 1);
    assert_eq!(corpus.language, "pt-BR");
    assert!(
        corpus.voices.len() >= 3,
        "o gate exige três vozes candidatas documentadas"
    );
    assert!(corpus.budgets.first_audio_p95_ms > 0);

    for item in &corpus.items {
        assert!(!item.why.trim().is_empty(), "{} sem motivo", item.id);
        assert!(!item.text.trim().is_empty(), "{} sem texto", item.id);
        // Everything in the corpus must be speakable by the boundary as it
        // stands: a corpus item the segmenter refuses could never be judged.
        segment_text(&item.text).unwrap_or_else(|error| {
            panic!("{} não pôde ser segmentado: {}", item.id, error.message)
        });
    }

    // The categories PROM-011 names, by prefix.
    for required in ["prosa", "numeros", "negacao", "tecnico"] {
        assert!(
            corpus
                .items
                .iter()
                .any(|item| item.id.starts_with(required)),
            "o corpus não cobre a categoria {required}"
        );
    }

    // At least one item longer than a single segment, so the seam between
    // segments can be listened to.
    assert!(
        corpus
            .items
            .iter()
            .any(|item| segment_text(&item.text).map(|s| s.len()).unwrap_or(0) > 1),
        "o corpus não tem nenhum item que force mais de um segmento"
    );
}

/// The gate itself.
///
/// It fails on the provider that is installed, which is the honest outcome
/// today: there is no approved pt-BR voice, so there is nothing to judge. When a
/// candidate is wired into `AppState`, this test measures it and writes the
/// files the owner listens to.
#[test]
#[ignore = "needs an installed pt-BR voice; run explicitly for the gate"]
fn kokoro_pt_br_gate() {
    let corpus = corpus();
    let provider: Box<dyn TtsProvider> = Box::new(UnavailableTts::new());

    assert!(
        provider.is_ready(),
        "nenhuma voz pt-BR aprovada está instalada: o gate não tem o que avaliar. \
         Instale o candidato e ligue-o em AppState antes de rodar este gate."
    );

    let output = std::env::temp_dir().join("audiotext-tts-gate");
    std::fs::create_dir_all(&output).expect("diretório de saída do gate");

    let mut first_audio_ms: Vec<u64> = Vec::new();
    let mut report = String::from("# Gate pt-BR — AudioText\n\n");
    report.push_str(&format!("Voz avaliada: {}\n\n", provider.voice()));

    for item in &corpus.items {
        let segments = segment_text(&item.text).expect("segmentos");
        let started = Instant::now();

        let mut produced = 0usize;
        for segment in &segments {
            match provider.synthesise(segment) {
                Ok(audio) => {
                    if produced == 0 {
                        first_audio_ms.push(started.elapsed().as_millis() as u64);
                    }
                    let path = output.join(format!("{}-{}.wav", item.id, segment.index));
                    std::fs::write(&path, &audio.wav).expect("gravar áudio do gate");
                    produced += 1;
                }
                Err(error) => panic!(
                    "{} falhou no trecho {}: {}",
                    item.id, segment.index, error.message
                ),
            }
        }

        report.push_str(&format!(
            "- **{}** ({} trecho(s)) — {}\n  {}\n",
            item.id,
            segments.len(),
            item.why,
            item.text
        ));
    }

    first_audio_ms.sort_unstable();
    let p95 = first_audio_ms
        .get((first_audio_ms.len() * 95 / 100).min(first_audio_ms.len().saturating_sub(1)))
        .copied()
        .unwrap_or_default();

    report.push_str(&format!(
        "\n## Medições\n\n- p95 do primeiro áudio: {p95} ms (teto {} ms)\n",
        corpus.budgets.first_audio_p95_ms
    ));
    report.push_str(
        "\n## Aceite do owner\n\nOuça os arquivos acima e registre, item a item, se a leitura é \
         inteligível: números por extenso corretos, negações com a entonação certa, termos \
         técnicos reconhecíveis e emendas entre trechos sem corte audível. Sem este aceite \
         escrito, o provider não é marcado como pronto.\n",
    );

    std::fs::write(output.join("relatorio-gate.md"), &report).expect("gravar relatório");
    println!("Relatório e áudios em {}", output.to_string_lossy());

    assert!(
        p95 <= corpus.budgets.first_audio_p95_ms,
        "p95 do primeiro áudio ({p95} ms) acima do teto de {} ms",
        corpus.budgets.first_audio_p95_ms
    );
}

/// The candidate voices are documented, which is what makes "três vozes
/// candidatas" checkable rather than a promise in a plan.
#[test]
fn the_candidate_voices_are_named_and_distinct() {
    let corpus = corpus();
    let mut ids: Vec<&str> = corpus
        .voices
        .iter()
        .map(|voice| voice.id.as_str())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(
        ids.len(),
        corpus.voices.len(),
        "vozes candidatas duplicadas"
    );

    for voice in &corpus.voices {
        assert!(!voice.label.trim().is_empty(), "{} sem rótulo", voice.id);
    }
}
