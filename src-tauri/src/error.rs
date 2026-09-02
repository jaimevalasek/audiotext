//! Typed errors crossing the Tauri boundary.
//!
//! Every command returns `AppResult<T>`. The frontend receives `{code, message}`
//! and nothing else: a provider's raw stderr, a filesystem path or a SQL string
//! must never reach the UI, the logs or a toast.

use serde::Serialize;
use std::fmt;

/// Stable machine codes. The UI maps these to recovery copy, so renaming one is
/// a breaking change for `src/lib/types.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Another quick flow already owns the coordinator.
    FlowBusy,
    /// The requested transition is not legal from the current state.
    InvalidTransition,
    MicrophonePermissionDenied,
    MicrophoneUnavailable,
    MicrophoneLost,
    SilentCapture,
    ModelMissing,
    ModelCorrupted,
    TranscriptionTimeout,
    TranscriptionFailed,
    StorageWriteFailed,
    StorageReadFailed,
    ClipboardFailed,
    /// No safe external editable control remains for the current capture.
    TextTargetUnavailable,
    /// Windows refused focus restoration or keyboard injection.
    TextInsertionFailed,

    // ----- Explain flow (CAP-AAT-explain) -----
    //
    // AC-AAT-explain-05 enumerates a recovery for each of these, so they are
    // separate codes on purpose: collapsing them into one "it failed" would
    // leave the UI unable to tell "abra Configurações" from "tente de novo".
    /// The clipboard holds nothing, or nothing textual.
    ClipboardNotText,
    /// The clipboard text is only whitespace.
    ClipboardEmpty,
    /// Above the declared snapshot ceiling. Rejected before any network call.
    SourceTooLarge,
    /// The user has not granted consent for the current destination.
    ConsentRequired,
    /// No endpoint or model configured yet.
    LlmNotConfigured,
    /// The endpoint failed the URL policy (AC-AAT-explain-06).
    LlmEndpointRejected,
    /// No key in the Windows Credential Manager for this provider.
    LlmKeyMissing,
    /// The provider refused the credential.
    LlmUnauthorized,
    LlmRateLimited,
    LlmTimeout,
    /// The endpoint could not be reached at all.
    LlmUnreachable,
    /// A non-2xx answer that is none of the above.
    LlmProviderError,
    /// The provider answered, but with nothing usable.
    LlmEmptyResponse,
    LlmResponseTooLarge,
    /// The Credential Manager itself refused the operation.
    SecretStoreFailed,

    // ----- Speech (CAP-AAT-speak) -----
    //
    // Two codes, not one: "there is no voice installed" and "the voice failed
    // on this text" lead to different sentences and different next steps, and
    // neither may touch the explanation itself (AC-AAT-speak-04).
    /// No approved pt-BR voice is installed.
    TtsNotReady,
    /// Synthesis failed for this text or for one of its segments.
    TtsFailed,
    /// The user cancelled. Never raised by the app on its own.
    Cancelled,

    /// Input rejected at the boundary before any side effect.
    InvalidInput,
    NotFound,
    Internal,
}

impl ErrorCode {
    /// pt-BR sentence shown when a call site has nothing more specific to say.
    fn default_message(self) -> &'static str {
        match self {
            Self::FlowBusy => "Um fluxo rápido já está ativo. Conclua ou cancele antes de iniciar outro.",
            Self::InvalidTransition => "Esta ação não é válida no estado atual.",
            Self::MicrophonePermissionDenied => {
                "O Windows negou acesso ao microfone. Autorize o aplicativo em Configurações > Privacidade > Microfone."
            }
            Self::MicrophoneUnavailable => "Nenhum microfone disponível foi encontrado.",
            Self::MicrophoneLost => "O microfone foi desconectado durante a gravação.",
            Self::SilentCapture => "A gravação não capturou som audível.",
            Self::ModelMissing => "O modelo de transcrição ainda não está instalado.",
            Self::ModelCorrupted => "O modelo de transcrição está corrompido e precisa ser reparado.",
            Self::TranscriptionTimeout => "A transcrição excedeu o tempo limite.",
            Self::TranscriptionFailed => "Não foi possível transcrever este áudio.",
            Self::StorageWriteFailed => "Não foi possível gravar na biblioteca local.",
            Self::StorageReadFailed => "Não foi possível ler a biblioteca local.",
            Self::ClipboardFailed => "Não foi possível acessar a área de transferência.",
            Self::TextTargetUnavailable => {
                "O campo anterior não está mais disponível. Copie e cole o texto manualmente."
            }
            Self::TextInsertionFailed => {
                "O Windows não permitiu inserir no campo anterior. O texto continua copiado para você colar manualmente."
            }

            Self::ClipboardNotText => {
                "A área de transferência está vazia ou não contém texto. Copie um trecho e tente de novo."
            }
            Self::ClipboardEmpty => "O texto copiado não tem conteúdo legível.",
            Self::SourceTooLarge => {
                "O texto copiado passa do limite de 20.000 caracteres. Nada foi enviado."
            }
            Self::ConsentRequired => {
                "Este destino ainda não foi autorizado. Revise o texto e o destino antes de enviar."
            }
            Self::LlmNotConfigured => {
                "Nenhum endpoint de linguagem foi configurado. Abra Configurações para informar destino e modelo."
            }
            Self::LlmEndpointRejected => {
                "O endereço informado não é aceito: use HTTPS, ou HTTP apenas em localhost."
            }
            Self::LlmKeyMissing => {
                "Nenhuma chave foi salva para este provedor. Abra Configurações para informá-la."
            }
            Self::LlmUnauthorized => {
                "O provedor recusou a chave configurada. Verifique-a em Configurações."
            }
            Self::LlmRateLimited => {
                "O provedor recusou por excesso de requisições. Aguarde um instante e tente novamente."
            }
            Self::LlmTimeout => "O provedor não respondeu dentro do tempo limite.",
            Self::LlmUnreachable => {
                "Não foi possível alcançar o endpoint configurado. Verifique a rede e o endereço."
            }
            Self::LlmProviderError => "O provedor respondeu com um erro.",
            Self::LlmEmptyResponse => "O provedor respondeu sem nenhum texto utilizável.",
            Self::LlmResponseTooLarge => {
                "A resposta do provedor passa do limite de 100.000 caracteres e foi descartada."
            }
            Self::SecretStoreFailed => {
                "O Gerenciador de Credenciais do Windows recusou a operação."
            }
            Self::TtsNotReady => {
                "Nenhuma voz pt-BR aprovada está instalada. A explicação continua disponível para copiar e salvar."
            }
            Self::TtsFailed => {
                "Não foi possível gerar o áudio deste texto. A explicação continua intacta."
            }
            Self::Cancelled => "A operação foi cancelada.",

            Self::InvalidInput => "Os dados enviados não são válidos.",
            Self::NotFound => "O item solicitado não existe mais.",
            Self::Internal => "Ocorreu uma falha interna no aplicativo.",
        }
    }

    /// Whether the temporary audio survives this failure, so the UI can offer
    /// Retry instead of only Discard.
    pub fn keeps_audio(self) -> bool {
        matches!(
            self,
            Self::ModelMissing
                | Self::ModelCorrupted
                | Self::TranscriptionTimeout
                | Self::TranscriptionFailed
                | Self::StorageWriteFailed
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
}

impl AppError {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            message: code.default_message().to_string(),
        }
    }

    /// Use only with text that is already safe to show: never interpolate user
    /// content, provider output, secrets or filesystem paths.
    pub fn with_message(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

pub type AppResult<T> = Result<T, AppError>;

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        // The SQL text and any bound values stay in the local trace only.
        tracing::error!(target: "storage", error = %error, "database operation failed");
        match error {
            sqlx::Error::RowNotFound => AppError::new(ErrorCode::NotFound),
            _ => AppError::new(ErrorCode::StorageWriteFailed),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        tracing::error!(target: "io", kind = ?error.kind(), "io operation failed");
        AppError::new(ErrorCode::StorageWriteFailed)
    }
}
