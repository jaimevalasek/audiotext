# AIOSON AudioText

Central pessoal de voz e texto para Windows 11. Você fala uma ideia, ela vira
texto editável, e você escolhe se apenas copia ou também guarda numa biblioteca
local. Um segundo gesto lê o texto atual do clipboard e devolve uma explicação
mais humana.

Tudo roda na sua máquina: sem conta, sem nuvem, sem telemetria. A transcrição é
local (whisper.cpp). Rede só é usada quando você mesmo autoriza o download do
transcritor ou configura um provider externo de explicação.

> **Status:** em desenvolvimento ativo (v0.3.0). Só Windows 11 x64. Ainda não há
> instalador assinado publicado — para usar, compile a partir do código.

## O que faz

| Gesto | Resultado |
|---|---|
| **Ctrl+Alt+G** (configurável) | Grava de qualquer lugar; o texto aparece para revisar, copiar ou salvar |
| **Ctrl+Alt+D** | Ditado global: fala e o texto é colado no campo que está em foco |
| **Ctrl+Alt+E** (configurável) | Explica o texto que está no clipboard |
| Arrastar um arquivo para a janela | Transcreve WAV, MP3, M4A, MP4, AAC, FLAC ou OGG, até 30 minutos |

Além disso:

- **Biblioteca** local pesquisável, com organização, recuperação e
  exportação/restauração em pacote de backup;
- **Explicação** por qualquer endpoint compatível com a API de chat da OpenAI
  (local via `http://localhost` ou remoto via HTTPS); a chave fica no
  Gerenciador de Credenciais do Windows;
- **Áudio descartado por padrão**: só vira arquivo o que você marcar como Keep.

### Ainda não pronto

- **Leitura em voz alta (pt-BR):** a interface e a segmentação existem, mas
  nenhum motor de fala foi aprovado ainda — o app mostra o estado
  "indisponível" em vez de fingir.
- **Escolha do modelo Whisper:** depende de um benchmark com corpus pt-BR real
  (ver `tests/fixtures/stt/README.md`). Até lá o padrão é a variante menor.
- **Opus** (`.opus`, áudios de WhatsApp/Telegram) ainda não é aceito no
  arrastar-e-soltar.

## Requisitos

- Windows 11 x64
- Rust 1.85+ (`rustc`, `cargo`)
- Node 20.19+ e npm
- WebView2 Runtime (já presente no Windows 11)

Para os testes end-to-end, dois binários externos:

```powershell
cargo install tauri-driver --locked
# Microsoft Edge WebDriver (msedgedriver) compatível com o WebView2 instalado
```

## Começando

```powershell
git clone https://github.com/jaimevalasek/audiotext.git
cd audiotext
npm ci
npm run build:dry-run     # mostra as decisões de recurso sem compilar
npm run tauri:dev         # aplicativo real, com tray e atalhos
```

Na primeira transcrição o app pede consentimento para baixar o transcritor
(veja [Transcritor local](#transcritor-local)).

## Regra de build — leia antes do primeiro comando

**`scripts/build-windows.ps1` é o único entry point suportado** para dev,
testes compilados, lint e bundle. Compilar Rust + Tauri consome muita memória e
pode travar uma máquina modesta; o coordenador existe para evitar isso:

- recusa iniciar abaixo de **5 GiB de RAM livre** ou **12 GiB de disco livre**;
- serializa compilações com um mutex — nunca duas ao mesmo tempo;
- usa 1 job de cargo abaixo de 8 GiB livres, no máximo 2 acima;
- fixa o heap do Node em 1536 MiB e roda em prioridade abaixo do normal;
- amostra a RAM a cada 2 s e, após três amostras abaixo de 2,5 GiB, encerra
  **apenas a própria árvore de processos**;
- promove o instalador para `artifacts/windows/<versão>` só depois de sucesso,
  preservando versões anteriores.

Se o build for recusado, feche aplicações e repita o comando em vez de chamar
`cargo` ou `vite` direto.

## Comandos

| Comando | O que faz |
|---|---|
| `npm run build:dry-run` | Avalia RAM/disco/jobs e imprime o comando, sem compilar |
| `npm run tauri:dev` | Sobe o aplicativo desktop real |
| `npm test` | Vitest sobre a camada React (não compila Rust) |
| `npm run typecheck` | `tsc --noEmit` |
| `npm run test:rust` | Testes Rust pelo coordenador |
| `npm run check:rust` | `cargo fmt --check` e `clippy -D warnings` |
| `npm run test:e2e:desktop` | WebdriverIO conduzindo o binário Windows |
| `npm run build:desktop` | Bundle NSIS per-user e promoção do artefato |
| `npm run verify:bundle` | Verifica PE, checksum, versão e assinatura do artefato |

Os scripts `*:inner` existem só para o processo filho já protegido pelo
coordenador. Não os invoque diretamente.

`npm run dev` sobe apenas o Vite (respeita `process.env.PORT`). Serve para
iterar na UI, mas **não** exercita tray, atalhos, áudio, clipboard, keyring nem
instalador.

## Onde ficam os seus dados

Tudo sob a pasta de dados do aplicativo do seu usuário (`%APPDATA%`), fora do
diretório de instalação, para que atualizar ou desinstalar não apague o que é
seu:

```
audiotext.sqlite     biblioteca local (WAL)
settings.json        atalhos e preferências
audio/               apenas o áudio que você marcou Keep
tmp-audio/           áudio temporário; limpo a cada inicialização
models/              transcritor e modelos baixados sob consentimento
```

Segredos ficam no Gerenciador de Credenciais do Windows, nunca no banco, no
backup ou nos logs.

## Transcritor local

O manifesto `src-tauri/resources/providers/whisper.json` fixa origem, versão,
tamanho, SHA-256 e licença de cada asset:

- `whisper-cli` do [whisper.cpp](https://github.com/ggml-org/whisper.cpp)
  v1.9.2 (build CPU x64, MIT);
- modelos `ggml-small-q5_1` e `ggml-large-v3-turbo-q5_0` de
  [ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp) (MIT).

O download só começa após consentimento explícito, transmite para um arquivo
`.part`, é verificado contra o checksum e só então é promovido. Um checksum que
não bate descarta o `.part` e preserva qualquer versão anterior já verificada.

## Estrutura

```
src/                  React 19 + TypeScript — envia intenções, renderiza projeções
  lib/bridge.ts       única porta para o Rust
  features/           captura, ditado, explicação, biblioteca, organização,
                      configurações e fala
src-tauri/src/        núcleo Rust — áudio, STT, storage, tray, atalhos
  quick_flow.rs       coordenador: um fluxo rápido por vez
  text_insertion.rs   colagem do ditado no campo em foco
  audio_import.rs     decodificação de arquivos arrastados
  providers/          STT, LLM, TTS e segredos
  storage/            SQLite, backup e ciclo de vida do áudio
scripts/              coordenador de build e verificação de bundle
tests/e2e/            WebdriverIO sobre o binário real
```

O frontend não recebe capability de filesystem, shell, clipboard ou segredo. Não
há plugin shell.

As pastas `.aioson/`, `agents/` e os arquivos `AGENTS.md`, `CLAUDE.md` e
`OPENCODE.md` são ferramental de desenvolvimento assistido por IA (AIOSON) e não fazem parte
do aplicativo. O
`manifest.json` na raiz só serve para a IDE do AIOSON Play listar o projeto
(`play_integration: false`).

## Distribuição

Instalador NSIS per-user, identificador `com.aioson.audiotext`, sem
auto-updater. Atualizar é instalar a nova versão; os dados acima são
preservados. O instalador gerado localmente não é assinado (Authenticode), então
o Windows SmartScreen vai avisar ao executá-lo.

## Licença

[MIT](LICENSE) © 2026 Jaime Marcelo Valasek.

Componentes de terceiros distribuídos com o app ou baixados por ele mantêm suas
próprias licenças — veja [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
