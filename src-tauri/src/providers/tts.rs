//! The speech boundary (CAP-AAT-speak).
//!
//! One trait, one implementation at a time. The V1 candidate is Kokoro-82M
//! pt-BR, and it is a *candidate*: PROM-011 makes licence, install cost, CPU and
//! RAM, a p95 of three seconds and the owner's own listening test into gates.
//! Until those pass, the provider installed here is `UnavailableTts`, which
//! answers `TtsNotReady` — a state the window renders, not a failure it hides
//! (AC-AAT-speak-04).
//!
//! What is *not* gated is everything around the engine, and it is what most of
//! this module is: how a long explanation is cut into segments that can be
//! played in order, what happens when one of them fails, and the fact that
//! synthesised audio is temporary and never becomes a Keep file
//! (AC-AAT-speak-05). Those rules are the same whichever engine wins, so they
//! are written and tested now rather than after the decision.

use crate::error::{AppError, AppResult, ErrorCode};
use serde::Serialize;

/// Longest text handed to one synthesis call.
///
/// Engines degrade on long inputs — prosody drifts, and a failure costs the
/// whole utterance instead of one sentence. The number is a boundary, not a
/// quality claim: the segmenter never cuts mid-sentence unless a single
/// sentence is longer than this on its own.
pub const SEGMENT_MAX_CHARS: usize = 600;

/// Ceiling on the whole text. Above it the app refuses instead of queueing
/// minutes of synthesis the user cannot see the end of.
pub const SPEECH_MAX_CHARS: usize = 20_000;

/// One piece of the explanation, in the order it must be heard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechSegment {
    /// Position in the sequence, from zero. The player never reorders.
    pub index: usize,
    pub text: String,
}

/// What a provider produces for one segment.
#[derive(Debug, Clone)]
pub struct SpeechAudio {
    pub index: usize,
    /// WAV bytes. Temporary by construction: nothing here writes to disk, and
    /// the managed audio directory only ever holds Keep recordings.
    pub wav: Vec<u8>,
}

/// The one boundary a speech engine plugs into.
pub trait TtsProvider: Send + Sync {
    /// Whether this provider can speak right now.
    fn is_ready(&self) -> bool;

    /// A sentence naming the voice, for Settings.
    fn voice(&self) -> String;

    /// Synthesises one segment. Implementations must not touch the text they
    /// were given and must not write into the managed audio directory.
    fn synthesise(&self, segment: &SpeechSegment) -> AppResult<SpeechAudio>;
}

/// Cuts text into segments that can be spoken in order (AC-AAT-speak-02).
///
/// Sentence boundaries first, then whitespace, and only then a hard character
/// cut. The order matters: a cut inside a word is audible, a cut inside a
/// sentence is noticeable, and a cut between sentences is not. Nothing is ever
/// dropped — the segments concatenate back to the input with single spaces
/// where the splits happened, which is the property the test asserts.
pub fn segment_text(text: &str) -> AppResult<Vec<SpeechSegment>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Não há texto para falar.",
        ));
    }
    if trimmed.chars().count() > SPEECH_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Este texto passa do limite para leitura em voz.",
        ));
    }

    let mut segments: Vec<SpeechSegment> = Vec::new();
    let mut current = String::new();

    for sentence in split_sentences(trimmed) {
        // A sentence that is itself too long is cut on whitespace; a single
        // "word" longer than the limit is cut by characters, which only happens
        // for pasted data that is not prose.
        for piece in split_to_fit(&sentence, SEGMENT_MAX_CHARS) {
            let separator = if current.is_empty() { 0 } else { 1 };
            if current.chars().count() + separator + piece.chars().count() > SEGMENT_MAX_CHARS {
                push_segment(&mut segments, &mut current);
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(&piece);
        }
    }
    push_segment(&mut segments, &mut current);

    Ok(segments)
}

fn push_segment(segments: &mut Vec<SpeechSegment>, current: &mut String) {
    let text = current.trim().to_string();
    current.clear();
    if text.is_empty() {
        return;
    }
    segments.push(SpeechSegment {
        index: segments.len(),
        text,
    });
}

/// Splits on sentence terminators, keeping the terminator with its sentence.
fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();

    for character in text.chars() {
        current.push(character);
        if matches!(character, '.' | '!' | '?' | '\n') {
            let sentence = current.trim().to_string();
            if !sentence.is_empty() {
                sentences.push(sentence);
            }
            current.clear();
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        sentences.push(tail);
    }
    sentences
}

/// Breaks one sentence down until every piece fits.
fn split_to_fit(sentence: &str, limit: usize) -> Vec<String> {
    if sentence.chars().count() <= limit {
        return vec![sentence.to_string()];
    }

    let mut pieces = Vec::new();
    let mut current = String::new();
    for word in sentence.split_whitespace() {
        // Counted in characters, never bytes: a byte slice would split an
        // accented grapheme and produce text no engine can pronounce.
        if word.chars().count() > limit {
            if !current.is_empty() {
                pieces.push(std::mem::take(&mut current));
            }
            let mut chunk = String::new();
            for character in word.chars() {
                if chunk.chars().count() == limit {
                    pieces.push(std::mem::take(&mut chunk));
                }
                chunk.push(character);
            }
            if !chunk.is_empty() {
                pieces.push(chunk);
            }
            continue;
        }

        let separator = if current.is_empty() { 0 } else { 1 };
        if current.chars().count() + separator + word.chars().count() > limit {
            pieces.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// The provider installed until the pt-BR gate passes (PROM-011,
/// AC-AAT-speak-03).
///
/// It is not a stub standing in for a missing implementation: it is the honest
/// state of this capability. Every caller that would speak instead gets a code
/// the window turns into "there is no approved voice", with the explanation
/// still copyable and savable — which is exactly the degradation
/// AC-AAT-speak-04 requires, exercised for real rather than simulated.
#[derive(Debug, Default)]
pub struct UnavailableTts {
    /// Why it is unavailable, in words the user can act on.
    reason: Option<String>,
}

impl UnavailableTts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_reason(reason: impl Into<String>) -> Self {
        Self {
            reason: Some(reason.into()),
        }
    }
}

impl TtsProvider for UnavailableTts {
    fn is_ready(&self) -> bool {
        false
    }

    fn voice(&self) -> String {
        "nenhuma voz aprovada".to_string()
    }

    fn synthesise(&self, _segment: &SpeechSegment) -> AppResult<SpeechAudio> {
        Err(match &self.reason {
            Some(reason) => AppError::with_message(ErrorCode::TtsNotReady, reason.clone()),
            None => AppError::new(ErrorCode::TtsNotReady),
        })
    }
}

/// Speaks a whole text, stopping at the first segment that fails.
///
/// The partial result is returned with the failure, so the player can keep what
/// was already produced and offer a retry from the segment that broke instead of
/// re-synthesising from the top (AC-AAT-speak-02).
pub struct SpeechRun {
    pub segments: Vec<SpeechSegment>,
    pub audio: Vec<SpeechAudio>,
    /// `None` when every segment succeeded.
    pub failed_at: Option<usize>,
    pub failure: Option<AppError>,
}

pub fn speak_all(provider: &dyn TtsProvider, text: &str) -> AppResult<SpeechRun> {
    let segments = segment_text(text)?;
    let mut audio = Vec::with_capacity(segments.len());

    for segment in &segments {
        match provider.synthesise(segment) {
            Ok(produced) => audio.push(produced),
            Err(failure) => {
                return Ok(SpeechRun {
                    failed_at: Some(segment.index),
                    failure: Some(failure),
                    segments,
                    audio,
                })
            }
        }
    }

    Ok(SpeechRun {
        segments,
        audio,
        failed_at: None,
        failure: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_one_segment() {
        let segments = segment_text("Uma explicação curta.").unwrap();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].index, 0);
        assert_eq!(segments[0].text, "Uma explicação curta.");
    }

    #[test]
    fn empty_or_oversized_text_is_refused_before_any_synthesis() {
        assert_eq!(
            segment_text("   ").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            segment_text(&"a".repeat(SPEECH_MAX_CHARS + 1))
                .unwrap_err()
                .code,
            ErrorCode::InvalidInput
        );
    }

    /// The property that makes segmentation safe: nothing is lost and nothing is
    /// reordered, so the audio says what the text says.
    #[test]
    fn segments_preserve_every_word_in_order() {
        let sentence =
            "Esta é uma frase de teste com palavras suficientes para encher um segmento. ";
        let text = sentence.repeat(12);

        let segments = segment_text(&text).unwrap();
        assert!(segments.len() > 1, "o texto longo deveria ser segmentado");

        for (position, segment) in segments.iter().enumerate() {
            assert_eq!(segment.index, position);
            assert!(segment.text.chars().count() <= SEGMENT_MAX_CHARS);
            assert!(!segment.text.is_empty());
        }

        let rebuilt: Vec<&str> = segments
            .iter()
            .flat_map(|segment| segment.text.split_whitespace())
            .collect();
        let original: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(rebuilt, original, "a segmentação perdeu ou reordenou texto");
    }

    /// Prose is cut between sentences, not inside them.
    ///
    /// The first sentence is sized to fit on its own but not to fit together
    /// with the second: 580 characters plus the terminator, against a 600
    /// limit. With a shorter one the two would share a segment and the
    /// assertion would prove nothing.
    #[test]
    fn a_cut_falls_on_a_sentence_boundary_when_one_is_available() {
        let first = "a ".repeat(290);
        let text = format!("{first}. Segunda frase curta.");
        assert!(first.chars().count() < SEGMENT_MAX_CHARS);
        let segments = segment_text(&text).unwrap();

        assert!(segments.len() >= 2);
        assert!(
            segments[0].text.trim_end().ends_with('.'),
            "o primeiro segmento não terminou numa frase: {:?}",
            segments[0].text
        );
    }

    /// Pasted data is not prose: a single token longer than the limit is cut by
    /// characters rather than making one impossible segment.
    #[test]
    fn a_single_token_longer_than_the_limit_is_still_bounded() {
        let monster = "á".repeat(SEGMENT_MAX_CHARS * 2 + 30);
        let segments = segment_text(&monster).unwrap();

        assert!(segments.len() >= 3);
        for segment in &segments {
            assert!(segment.text.chars().count() <= SEGMENT_MAX_CHARS);
        }
        let rebuilt: String = segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<Vec<_>>()
            .join("");
        assert_eq!(rebuilt.chars().count(), monster.chars().count());
    }

    /// The state the app is actually in until the owner's listening test passes.
    #[test]
    fn the_unavailable_provider_reports_a_code_the_window_can_recover_from() {
        let provider = UnavailableTts::new();
        assert!(!provider.is_ready());

        let error = provider
            .synthesise(&SpeechSegment {
                index: 0,
                text: "oi".into(),
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::TtsNotReady);
        assert!(
            error.message.contains("copiar e salvar"),
            "{}",
            error.message
        );
    }

    #[test]
    fn a_run_against_an_unavailable_provider_fails_at_the_first_segment() {
        let run = speak_all(&UnavailableTts::new(), "Um texto qualquer.").unwrap();
        assert_eq!(run.failed_at, Some(0));
        assert!(run.audio.is_empty());
        assert_eq!(run.failure.expect("failure").code, ErrorCode::TtsNotReady);
        // The segments were still computed: the window can show what it would
        // have spoken, which is what makes a retry meaningful.
        assert_eq!(run.segments.len(), 1);
    }

    /// A provider that breaks partway keeps what it produced, so the player does
    /// not throw away working audio to report a failure.
    #[test]
    fn a_partial_failure_keeps_the_segments_that_worked() {
        struct FailsAfter(usize);
        impl TtsProvider for FailsAfter {
            fn is_ready(&self) -> bool {
                true
            }
            fn voice(&self) -> String {
                "voz de teste".into()
            }
            fn synthesise(&self, segment: &SpeechSegment) -> AppResult<SpeechAudio> {
                if segment.index >= self.0 {
                    return Err(AppError::new(ErrorCode::TtsFailed));
                }
                Ok(SpeechAudio {
                    index: segment.index,
                    wav: b"RIFF".to_vec(),
                })
            }
        }

        let text = "Primeira frase. ".repeat(200);
        let run = speak_all(&FailsAfter(1), &text).unwrap();

        assert_eq!(run.failed_at, Some(1));
        assert_eq!(run.audio.len(), 1);
        assert_eq!(run.audio[0].index, 0);
        assert_eq!(run.failure.expect("failure").code, ErrorCode::TtsFailed);
    }
}
