# Third-party notices — AIOSON AudioText

Componentes de terceiros distribuídos com o aplicativo ou baixados por ele em
tempo de execução. Assets baixados sob consentimento aparecem com origem,
versão e SHA-256 fixados em `src-tauri/resources/providers/whisper.json`.

Última revisão: 2026-08-10.

## Assets baixados sob consentimento

### whisper.cpp — `whisper-cli` (Windows x64, CPU)

- Versão fixada: `v1.9.2` (publicada em 2026-08-04)
- Origem: <https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip>
- SHA-256: `49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a`
- Licença: MIT — <https://github.com/ggml-org/whisper.cpp/blob/master/LICENSE>

Executado como subprocesso com argumentos fixos, sem shell, com timeout e
saída limitada. Nenhum texto do usuário compõe a linha de comando.

### Modelos Whisper (formato GGML)

Repositório: <https://huggingface.co/ggerganov/whisper.cpp> — licença MIT.

| Modelo | Arquivo | SHA-256 |
|---|---|---|
| small quantizado | `ggml-small-q5_1.bin` | `ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb` |
| large-v3-turbo quantizado | `ggml-large-v3-turbo-q5_0.bin` | `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2` |

Apenas a variante selecionada pelo benchmark pt-BR permanece como produção. A
seleção ainda não foi feita.

## Runtime da aplicação

| Componente | Licença | Uso |
|---|---|---|
| [Tauri 2](https://tauri.app) | MIT / Apache-2.0 | Casca desktop, tray, atalhos globais, clipboard |
| [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) | Microsoft Software License | Renderização da UI (componente do Windows 11) |
| [React 19](https://react.dev) | MIT | Interface |
| [cpal](https://github.com/RustAudio/cpal) | Apache-2.0 | Captura de microfone |
| [hound](https://github.com/ruuda/hound) | Apache-2.0 | Materialização do WAV temporário |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | MPL-2.0 | Decodificação de arquivos de áudio/vídeo arrastados (sem modificação; código-fonte no repositório indicado) |
| [SQLx](https://github.com/launchbadge/sqlx) | MIT / Apache-2.0 | Acesso ao SQLite |
| [SQLite](https://sqlite.org) | Domínio público | Biblioteca local |
| [reqwest](https://github.com/seanmonstar/reqwest) | MIT / Apache-2.0 | Download verificado de modelos |
| [rustls](https://github.com/rustls/rustls) | Apache-2.0 / ISC / MIT | TLS |
| [zip](https://github.com/zip-rs/zip2) | MIT | Extração do pacote do transcritor |
| [tracing](https://github.com/tokio-rs/tracing) | MIT | Observabilidade local |

O inventário completo e transitivo sai de `cargo tree` e `npm ls`, executados
pelo coordenador de build antes de uma publicação.

## Fontes

Nenhuma fonte é distribuída ou baixada. A interface usa stacks locais do
sistema (`Segoe UI Variable`, `Cascadia Code`) com fallbacks genéricos, para
que a aplicação não perca função sem rede.
