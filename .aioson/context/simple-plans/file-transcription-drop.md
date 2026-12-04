---
slug: file-transcription-drop
status: in_progress
owner: dev
created_at: 2026-11-13
updated_at: 2026-11-13
classification: MICRO
risk: medium
source: direct-user-request
---

# Simple Plan - Transcrever arquivo de áudio arrastado para a janela

## Scope
Arrastar um arquivo de áudio/vídeo para a janela principal decodifica o áudio em Rust e o entrega ao fluxo de captura existente no estágio Transcrevendo, reutilizando Resultado/Salvar/Copiar/Manter áudio.

Pedido direto do dono (2026-11-13). O PRD V1 (`prd-aioson-audiotext.md:120`) deixou "importação extensa de mídia" fora do V1; este plano entrega a versão limitada e explícita pedida agora: um arquivo por vez, até 30 minutos, sem Opus.

Decisões do dono (AskUserQuestion, 2026-11-13):
- Opus (`.ogg` do WhatsApp/Telegram, `.opus`) fica para depois, com aviso claro.
- Duração máxima do arquivo: 30 minutos.

## Context selected
- context:select / fallback evidence: `aioson context:select . --agent=dev --mode=planning` → `source-code-language-convention`, `output-brevity`, `implementation-structure-and-data-access`, `visual-implementation`, `code-size-limits`. `status-flow-drag-and-drop` foi selecionada só pela palavra "arrastar" e não se aplica (é sobre quadro de status).
- Existing pattern to follow: `finish_capture` → `transcription_started` → `transcribe_current` em `src-tauri/src/lib.rs`; `CapturedAudio::write_wav` (16 kHz mono 16-bit) e `resample_to_target` em `audio_capture.rs`; `attach_window_behaviour` em `desktop.rs` para eventos de janela; `onNotice`/`onQuickFlowChange` em `src/lib/bridge.ts`.
- Applicable rule/doc: identificadores em inglês, texto de UI em pt-BR; o frontend nunca recebe filesystem (`capabilities/default.json`).

## Implementation intelligence
- Framework leverage: Tauri 2 já entrega o drop do SO como `WindowEvent::DragDrop(DragDropEvent::Drop { paths })` (drag-drop está habilitado por padrão). O caminho é tratado em Rust e **nunca** volta do webview para um comando — nenhum comando novo aceita caminho do frontend. O webview só escuta `tauri://drag-enter|drag-leave|drag-drop` para o realce visual (`core:event:allow-listen` já concedido). A decodificação usa `symphonia` 0.6.1 (Rust puro, MPL-2.0, 21 M downloads) com `isomp4`, `aac`, `mp3`, `alac` além do default (wav, flac, ogg/vorbis, mkv, pcm, adpcm).
- Structure and data boundary: `src-tauri/src/audio_import.rs` (novo) só decodifica, mistura para mono, reamostra para 16 kHz e aplica limites, devolvendo o mesmo `CapturedAudio` da captura. `quick_flow.rs` ganha a transição `import_started` (reivindicação ociosa → Transcrevendo) e o sinal de cancelamento. `lib.rs` orquestra (reivindica, decodifica fora do runtime, grava WAV temporário, transcreve). Persistência inalterada (`persist_capture`).
- Reuse over custom code: nenhum UI de resultado novo; o overlay de captura já mostra Transcrevendo/Resultado/Falha. Reamostragem reutiliza `resample_to_target` (tornado `pub(crate)`).

## Done criteria
- Soltar `.wav`, `.mp3`, `.m4a`, `.mp4`, `.aac`, `.flac`, `.ogg` (Vorbis) na janela abre o overlay "Transformando voz em texto" e termina no Resultado com o texto, Salvar/Copiar e Manter áudio.
- Arquivo acima de 30 min, sem faixa de áudio, Opus, corrompido, maior que 2 GiB ou silencioso: nenhum overlay fica preso; um aviso em pt-BR explica o motivo e o coordenador volta a ocioso.
- Com captura/explicação em andamento, o drop não inicia outro trabalho e avisa.
- Mais de um arquivo: transcreve o primeiro e avisa.
- Cancelar durante Transcrevendo encerra o processo `whisper-cli` (antes ele seguia rodando e o resultado tardio podia cair no próximo trabalho).
- Timeout do sidecar acompanha a duração do áudio (mínimo 600 s, nunca menor que a duração).
- Enquanto um arquivo é arrastado sobre a janela, aparece o realce "Solte para transcrever".

## Useful options considered
- Include now: cancelamento real do sidecar via `Notify` no coordenador (necessário para arquivos longos; corrige também a captura); timeout proporcional; aviso para múltiplos arquivos; aviso específico para Opus.
- Defer: Opus (decisão do dono — crate Rust puro publicado em 2026-11-12 com 61 downloads; libopus exige CMake no build); botão "Escolher arquivo" (exige `tauri-plugin-dialog`, nova dependência e capability); fila de vários arquivos; barra de progresso por segmento do Whisper; nome do arquivo no overlay.
- Escalate: arquivos acima de 30 min / reuniões com diarização (`@product`, fora do V1).

## Scope review (budget)
Simple Plan padrão: 5 behavior / 8 paths. Estimativa: 6 behavior / 14 paths.
- Behavior (6): `audio_import.rs` (novo), `lib.rs`, `quick_flow.rs`, `desktop.rs`, `providers/stt.rs`, `FileDropHint.tsx` (novo).
- Support (8): `Cargo.toml`, `Cargo.lock`, `THIRD_PARTY_NOTICES.md`, `bridge.ts`, `App.tsx` (montagem), `App.test.tsx` (mock do bridge), `app.css`, `FileDropHint.test.tsx`. `audio_capture.rs` acabou não sendo tocado (o resampler de streaming ficou em `audio_import.rs`).
- Motivo causal do 6º arquivo de comportamento: o timeout de 600 s de `stt.rs` foi dimensionado para capturas de 5 min; sem escalar, um arquivo de 30 min em máquina mais lenta (ou com o modelo large-turbo) seria morto no meio. Um único resultado observável, sem contrato novo com o frontend: permanece Simple Plan (cabe em MICRO se precisar de rastreabilidade).

## Out of scope
- Opus, seleção por diálogo, fila/lote, arquivos > 30 min, diarização, edição de áudio.
- Mudança no PRD V1 ou no workflow da feature `aioson-audiotext`.

## Expected files
- src-tauri/src/audio_import.rs (behavior, novo)
- src-tauri/src/lib.rs (behavior)
- src-tauri/src/quick_flow.rs (behavior)
- src-tauri/src/desktop.rs (behavior)
- src-tauri/src/providers/stt.rs (behavior)
- src/features/capture/FileDropHint.tsx (behavior, novo)
- src-tauri/Cargo.toml, src-tauri/Cargo.lock (support)
- THIRD_PARTY_NOTICES.md (support)
- src/lib/bridge.ts, src/App.tsx, src/App.test.tsx, src/styles/app.css (support)
- src/features/capture/FileDropHint.test.tsx (support)

## Verification
- `npm test -- FileDropHint` e `npm test` (frontend)
- `npm run test:rust` (inclui testes unitários de `audio_import`, `quick_flow` e `stt`)
- `npm run check:rust` (fmt + clippy -D warnings)
- Smoke: `npm run tauri:dev`, soltar um `.mp3` e um `.m4a` reais na janela → Resultado com texto; soltar arquivo não suportado → aviso.

## Session state
Next step: dono instala `artifacts/windows/0.3.0/AIOSON AudioText_0.3.0_x64-setup.exe` e faz o smoke de drop: mp3/m4a/mp4 reais → Resultado; `.ogg` do WhatsApp → aviso de Opus; Cancelar durante Transcrevendo. Passando, marcar `status: done`.

## Notes
- 2026-11-13: código escrito em todos os paths previstos. `symphonia` 0.6.1 exige Rust 1.85 → `rust-version` subiu de 1.82 para 1.85 (toolchain local 1.95).
- Resampler de streaming próprio em `audio_import.rs` (posição contínua entre pacotes) em vez de reutilizar `resample_to_target`, que arredondaria o tamanho de cada pacote e geraria cliques/deriva; mesmo filtro linear.
- O caminho do arquivo nunca cruza do webview: Rust pega `WindowEvent::DragDrop::Drop`; o frontend só recebe enter/leave/drop para o realce.
- Cancelar durante Transcrevendo agora derruba o `whisper-cli` (`Notify` disparado em `reset`, `select!` em `transcribe_current`) — vale para a captura também.
- Verificação feita: `npx vitest run` 173/173 verde (inclui 5 testes de `FileDropHint`); `tsc --noEmit` limpo.
- 2026-11-13: primeira tentativa de `npm run test:rust` recusada pelo coordenador (disco 7,32 GiB < piso 12 GiB); piso não contornado. Dono liberou disco (128 GiB livres).
- Verificação Rust: `npm run test:rust` verde — 279 passed, 0 failed, 1 ignored (gate Kokoro, pré-existente); inclui os 14 testes novos (`audio_import` 9, `quick_flow` 3, `stt` 2). `npm run check:rust` verde — `cargo fmt --check` + `clippy --all-targets -D warnings` sem avisos. RAM mínima observada 6,34 / 7,24 GiB (piso 5).
- Cobertura automatizada de decodificação: WAV (estéreo 44,1 kHz e mono 8/16 kHz), detecção de Ogg Opus, arquivo não-mídia, arquivo ausente. MP3/M4A/MP4/AAC/FLAC/Vorbis dependem dos decoders da symphonia e só são provados pelo smoke.
- Smoke pendente (humano): arrastar mp3/m4a/mp4 reais para a janela; arrastar `.ogg` do WhatsApp → aviso de Opus.
- 2026-11-13: versão 0.3.0 (minor: funcionalidade visível nova), a pedido do dono. Versão alterada em `package.json`, `package-lock.json` (raiz), `tauri.conf.json`, `Cargo.toml` e `Cargo.lock`. `npm run build:desktop` verde (release em 12m50s, RAM mínima 9,32 GiB). Instalador: `artifacts/windows/0.3.0/AIOSON AudioText_0.3.0_x64-setup.exe`, 4,73 MiB, SHA-256 `EA5F97CB7D82A8A193552670F5E44B66CBD7684CD54D60EC418613AF80256065`. `verify:bundle` PASS (PE, hash, versão); não assinado (build local). `.exe` release: ProductVersion/FileVersion 0.3.0, subsistema PE 2 (GUI, sem console). Nada instalado, publicado nem commitado.
