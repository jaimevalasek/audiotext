//! Speech boundary — AC-AAT-speak-02, -04 and -05.
//!
//! The engine is a gate (PROM-011): until the owner's listening test passes,
//! the provider installed in the app is `UnavailableTts`. Everything around the
//! engine is not gated and is what this suite covers — segmentation, ordering,
//! partial failure, and the rule that synthesised audio never becomes a Keep
//! file.
//!
//! The gate itself has its own harness in `tts_pt_br_gate.rs`, ignored by
//! default because it needs a voice that is not installed yet.

use aioson_audiotext_lib::error::ErrorCode;
use aioson_audiotext_lib::providers::tts::{
    segment_text, speak_all, SpeechAudio, SpeechSegment, TtsProvider, UnavailableTts,
    SEGMENT_MAX_CHARS, SPEECH_MAX_CHARS,
};
use aioson_audiotext_lib::storage::StorageRoot;

/// A provider that succeeds, so the ordering and lifecycle rules can be
/// exercised without an engine. It writes nothing: that is the property under
/// test, not a shortcut.
struct RecordingTts {
    fail_at: Option<usize>,
}

impl TtsProvider for RecordingTts {
    fn is_ready(&self) -> bool {
        true
    }

    fn voice(&self) -> String {
        "voz de teste pt-BR".to_string()
    }

    fn synthesise(
        &self,
        segment: &SpeechSegment,
    ) -> aioson_audiotext_lib::error::AppResult<SpeechAudio> {
        if Some(segment.index) == self.fail_at {
            return Err(aioson_audiotext_lib::error::AppError::new(
                ErrorCode::TtsFailed,
            ));
        }
        Ok(SpeechAudio {
            index: segment.index,
            // The bytes carry the index so the ordering assertion is about the
            // audio, not about the segment list it came from.
            wav: format!("RIFF{}", segment.index).into_bytes(),
        })
    }
}

// ---------------------------------------------------------------------------
// AC-AAT-speak-02 — segmentation without truncation, in order
// ---------------------------------------------------------------------------

#[test]
fn a_long_explanation_is_spoken_in_order_without_losing_text() {
    let text = "Esta é uma frase da explicação gerada, com tamanho realista. ".repeat(40);

    let run = speak_all(&RecordingTts { fail_at: None }, &text).expect("run");
    assert!(run.failed_at.is_none());
    assert!(run.segments.len() > 1, "o texto deveria ser segmentado");
    assert_eq!(run.audio.len(), run.segments.len());

    // The audio is in the same order as the text, with no gaps.
    for (position, produced) in run.audio.iter().enumerate() {
        assert_eq!(produced.index, position);
        assert_eq!(produced.wav, format!("RIFF{position}").into_bytes());
    }

    // And every word survived the cut.
    let spoken: Vec<&str> = run
        .segments
        .iter()
        .flat_map(|segment| segment.text.split_whitespace())
        .collect();
    let original: Vec<&str> = text.split_whitespace().collect();
    assert_eq!(spoken, original);
}

#[test]
fn every_segment_stays_within_the_declared_limit() {
    let text = "palavra ".repeat(2_000);
    for segment in segment_text(&text).expect("segments") {
        assert!(
            segment.text.chars().count() <= SEGMENT_MAX_CHARS,
            "segmento acima do limite: {}",
            segment.text.chars().count()
        );
    }
}

/// A failure in one segment keeps what was produced and names where it stopped,
/// so a retry starts there instead of at the beginning.
#[test]
fn a_failure_partway_keeps_the_audio_that_worked() {
    let text = "Primeira frase da explicação. ".repeat(60);
    let run = speak_all(&RecordingTts { fail_at: Some(2) }, &text).expect("run");

    assert_eq!(run.failed_at, Some(2));
    assert_eq!(run.audio.len(), 2);
    assert_eq!(run.failure.expect("failure").code, ErrorCode::TtsFailed);
    // The text is untouched: the segments are still the whole explanation.
    assert!(run.segments.len() > 2);
}

#[test]
fn text_outside_the_limits_never_reaches_the_provider() {
    struct Exploding;
    impl TtsProvider for Exploding {
        fn is_ready(&self) -> bool {
            true
        }
        fn voice(&self) -> String {
            "x".into()
        }
        fn synthesise(
            &self,
            _segment: &SpeechSegment,
        ) -> aioson_audiotext_lib::error::AppResult<SpeechAudio> {
            panic!("o provider não deveria ter sido chamado");
        }
    }

    assert!(matches!(
        speak_all(&Exploding, "   "),
        Err(error) if error.code == ErrorCode::InvalidInput
    ));
    assert!(matches!(
        speak_all(&Exploding, &"a".repeat(SPEECH_MAX_CHARS + 1)),
        Err(error) if error.code == ErrorCode::InvalidInput
    ));
}

// ---------------------------------------------------------------------------
// AC-AAT-speak-04 — degradation
// ---------------------------------------------------------------------------

/// The state the app ships in until the gate passes. It is exercised for real
/// here, not simulated: this is the provider `AppState` installs.
#[test]
fn without_an_approved_voice_the_failure_is_actionable_and_local() {
    let provider = UnavailableTts::with_reason(
        "A voz pt-BR ainda não passou pelo gate de qualidade e por isso não está instalada. A explicação continua disponível para copiar e salvar.",
    );
    assert!(!provider.is_ready());

    let run = speak_all(&provider, "Uma explicação qualquer.").expect("run");
    let failure = run.failure.expect("failure");
    assert_eq!(failure.code, ErrorCode::TtsNotReady);
    assert!(
        failure.message.contains("copiar e salvar"),
        "{}",
        failure.message
    );
    // Segmentation still happened, so the window can say what it would speak.
    assert_eq!(run.segments.len(), 1);
    assert!(run.audio.is_empty());
}

// ---------------------------------------------------------------------------
// AC-AAT-speak-05 — synthesised audio is never a Keep file
// ---------------------------------------------------------------------------

/// The managed audio directory is for recordings the user chose to keep. A run
/// of the speech boundary must not put anything in it, and must not leave a
/// temporary file behind either — the bytes live in memory and go when the
/// player does.
#[test]
fn speaking_writes_nothing_into_the_managed_directories() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path().join("AudioText"));
    root.prepare().expect("prepare");

    let text = "Explicação com várias frases. ".repeat(30);
    let run = speak_all(&RecordingTts { fail_at: None }, &text).expect("run");
    assert!(!run.audio.is_empty());

    for directory in [root.kept_audio_dir(), root.temp_audio_dir()] {
        let count = std::fs::read_dir(&directory)
            .expect("read dir")
            .filter_map(Result::ok)
            .count();
        assert_eq!(
            count,
            0,
            "a síntese escreveu em {}",
            directory.to_string_lossy()
        );
    }
}
