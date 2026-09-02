---
feature_slug: aioson-audiotext
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-08-10T03:28:21.090Z
status: active
classification: MEDIUM
last_updated_by: dossier-init
last_updated_at: 2026-08-10T03:28:21.090Z
---
## Why

O AIOSON AudioText é uma central desktop pessoal que reduz a distância entre pensar, falar, obter texto reutilizável e reencontrá-lo depois. Dois gestos rápidos — capturar uma ideia por voz e explicar o texto atual do clipboard — alimentam uma biblioteca local única, mantendo fonte, edição humana e conteúdo gerado claramente distinguíveis.

O primeiro release é Windows 11 first, standalone e local-first, com núcleo em Rust. Ele funciona sem AIOSON Play, conta ou nuvem; rede é necessária somente quando o usuário escolhe um provider externo, com destino e consentimento explícitos.

## What

_(preencher manualmente — PRD não encontrado ou sem seção de Escopo)_

## Code Map

```yaml
files: []
modules: []
patterns: []
```

## Rules & Design-Docs aplicáveis

_(vazio — populado a partir da Phase 2)_

## Agent Trail

_(vazio — populado a partir da Phase 2)_

<!-- sha256:01fa5e6148135c133931f0b7bab777589189b6e2c1de4de5298f25a8262888e5 -->
**2026-08-10T04:05:47.548Z** | @dev | _Agent Trail_

Phase 1 (CAP-AAT-standalone + CAP-AAT-capture) implementada. Paths: scripts/build-windows.ps1, scripts/verify-windows-bundle.ps1, .cargo/config.toml, package.json, index.html, tsconfig.json, vite/vitest configs, src/{main.tsx,App.tsx,App.test.tsx,lib/{types,bridge}.ts,components/AppShell.tsx,styles/*,assets/app-icon.svg,features/capture/*,features/library/IdeaDetail.tsx}, src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,icons/*,migrations/0001_initial.sql,resources/providers/whisper.json,src/{main,lib,state,error,desktop,quick_flow,audio_capture,model_store}.rs,src/providers/{mod,stt}.rs,src/storage/{mod,library}.rs,tests/{desktop_shell,capture_flow}.rs}, wdio.conf.ts, tests/e2e/*, README.md, THIRD_PARTY_NOTICES.md, .gitignore. Verificacao executada: npm run typecheck limpo nos dois projetos TS; npx vitest run 28/28; npm run build:dry-run confirmou o guarda de recursos recusando o build. Pins whisper resolvidos de fonte oficial atual (whisper.cpp v1.9.2 sha256 49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a; ggml-small-q5_1 e ggml-large-v3-turbo-q5_0 do repo HF ggerganov/whisper.cpp, MIT). BLOQUEADO: compilacao Rust nao executada porque a maquina tinha 2,9-4,3 GiB livres contra o piso de 5 GiB do coordenador; piso nao foi reduzido e cargo nao foi chamado direto. Corpus pt-BR real ainda ausente, entao selection.selected permanece null. Smoke de producao pendente. Phase 1 NAO concluida.

<!-- sha256:31f3f1d9d5a25ded50dd5aefedb79dd59b9cbb9f527a17d9bce4eb4a3b2327fd -->
**2026-08-10T04:27:00.797Z** | @qa | _Agent Trail_

QA verdict: FAIL. Producao nunca compilou: src-tauri/Cargo.lock e target/ inexistentes; build:dry-run recusado com 3.35 GiB livres contra piso de 5 GiB. Executed capability coverage 0/9. Revisao independente do codigo achou 3 Critical e 2 High: (F-01) tray e os dois atalhos globais emitem gesture://capture, gesture://explain e app://exit-requested sem nenhum ouvinte no frontend, entao o gesto so foca a janela; (F-02) nao existe comando de saida no invoke_handler, Exit durante gravacao/save e impossivel; (F-03) o watchdog de 5 minutos le elapsed_ms que so observe_level escreve e observe_level nao tem chamador de producao, entao o teto nunca dispara; (F-04) capture_start libera o lock sem mudar o stage antes de abrir o dispositivo, permitindo segunda gravacao oculta cujo CaptureHandle e descartado sem abort; (F-05) stdout do whisper-cli nunca e drenado e stderr para em 8 KiB, arriscando timeout de 600s por transcricao. Prototype check ok 41/41, binding current feature-owned. Vitest 28/28 e typecheck limpos, mas os testes mockam src/lib/bridge.ts inteiro e nao provam capability. Smoke de producao nao reproduzivel. Bloqueios do owner: RAM abaixo do piso, corpus pt-BR ausente, smoke real pendente.

<!-- sha256:808eb6c348105db43621f3246f04382c28e159cb8202fad41085781d1f348c53 -->
**2026-08-10T04:54:44.586Z** | @dev | _Agent Trail_

Correcoes do QA FAIL aplicadas (F-01 a F-08). F-01: tray e aceleradores agora chamam lib.rs::begin_capture/begin_explain direto pela async_runtime; evento gesture:// removido e substituido pelo enum Gesture; novo evento notice://message para gestos fora da janela. F-02: novo comando app_exit mais dialogo exit-confirm na janela escutando app://exit-requested. F-03: observe_level removido; snapshot deriva elapsed/level do CaptureHandle e o watchdog usa reached_limit(). F-04: request_capture marca acquiring ao aceitar o gesto, acquisition_failed libera, recording_started aborta o handle perdedor e CaptureHandle ganhou impl Drop. F-05: stdout do sidecar vira Stdio::null e stderr e drenado concorrente com wait via tokio::join. F-06: watchdog tambem consulta recording_device_lost. F-07: capture_save nao segura mais o mutex durante transacao e copia do WAV. F-08: list_ideas usa duas consultas em lote com IN e placeholders numerados, ids ainda ligados como parametros. Low: stt_language removido de AppSettings por ser promessa nao cumprida; validate mede caracteres. Verificacao: typecheck limpo, vitest 32/32 (era 28). Build Rust ainda NAO compilou: coordenador recusou com 1.33 GiB livres contra piso de 5 GiB. Phase 1 continua sem PASS.

<!-- sha256:e53b434b55fa988c094518d83b950bb7e82388144c68627647858bc509421272 -->
**2026-08-10T05:15:27.776Z** | @qa | _Agent Trail_

QA verdict: FAIL (2a passagem, pos-correcoes). F-01..F-08 revisadas linha a linha: as oito corretas no codigo, nenhuma verificada em execucao. Constatacoes: G-01 Critical executed_capability_coverage 0/9 (nada compilou; build:dry-run recusado com 3,74 GiB contra piso de 5); G-02 High teste quick_flow.rs:420 contradiz a correcao F-04 e reprova no primeiro test:rust; G-03 Medium audio_capture::start bloqueia worker do tokio sem limite superior no caminho do atalho global (lib.rs:227). Evidencia: preflight BLOCKED, ac:test-audit 16/48, prototype:check ok 41/41, typecheck PASS, vitest 32/32 mas 100% bridge mockada. Producao smoke: NAO ALCANCADO em Entry/Trigger/Boundary/State/Result. Blockers do dono: RAM acima de 5 GiB (max 2 builds por sessao), corpus pt_br_idea.wav, smoke manual.

<!-- sha256:e8c36c6f7acfe7609cd0f502678866cbccffcd6ae96641345db95f512c1c9f86 -->
**2026-08-10T05:48:47.296Z** | @qa | _Agent Trail_

3a passagem QA, primeira com compilacao. check:rust exit 0 (clippy --all-targets -D warnings, zero avisos) e test:rust exit 0 com 50/50. Veredito segue FAIL por um unico motivo: executed_capability_coverage 0/9, smoke de producao nao executado. Achados novos, todos anteriores as correcoes F-01..F-08 e invisiveis porque a verificacao nunca rodava: C-01 Critical o coordenador reportava exit 0 em cima de falha (Start-Process -PassThru sem Handle); C-02 Critical promote_audio abria staging read-only e chamava sync_all, que no Windows exige GENERIC_WRITE, entao todo Save com Keep falharia e derrubaria a ideia inteira (AC-AAT-data-01 impossivel); C-03 High check/test pulavam beforeBuildCommand e eram inexecutaveis num checkout limpo; C-04 High sqlx sem feature macros, migracoes inalcancaveis; C-05/C-06 derives faltando; C-07 fmt. G-02 resolvida. G-03 (spawn_blocking) segue aberta. Verificado em execucao: escape de LIKE, idempotencia, retry/descarte, listagem em lote.

<!-- sha256:574c9ff0a38d64ae1907cd6c10f9a2ba908b887464b9284c83bae0e5a9be3978 -->
**2026-08-10T23:25:11.701Z** | @qa | _Agent Trail_

QA verdict FAIL (4a passagem). H-01 Critical: a lib nao compila, 3x E0597 em lib.rs:596/653/670. test:rust exit 101; os 50 testes verdes da 3a passagem e os 30+ novos de llm_boundary nao rodam, e tauri:dev nao e executavel. typecheck 0 e vitest 61/61 verdes. G-01 (0/9) e G-03 (lib.rs:451) abertas. Ciclo QA-DEV em limit_reached: precisa decisao do dono.

<!-- sha256:215e467718a4a5deeb8292b44a365cc6cf46f530e66dd91c2e0de9e0eb5b10cc -->
**2026-08-10T23:35:18.556Z** | @dev | _Agent Trail_

Correcao H-01/G-03 (lista do QA, 4a passagem). H-01: lib.rs begin_explain/explain_confirm/explain_regenerate ligam o snapshot a um local antes do Ok; os 3 E0597 sairam. G-03: audio_capture::start em spawn_blocking (lib.rs:451) e o ramo de timeout destaca a thread em vez de join sem limite (audio_capture.rs:205). Verificacao: cargo fmt OK, typecheck OK, vitest 61/61, e o tauri:dev do dono recompilou e linkou target/debug/aioson-audiotext.exe as 20:29:59 com o app rodando. Pendente: test:rust e check:rust (enfileirados atras do tauri:dev); llm_boundary.rs ainda nunca compilou.

<!-- sha256:56f679656f577d72999292e7bb2f4cabc9a40739798c4d26d8f990193efd1146 -->
**2026-08-11T00:15:26.284Z** | @dev | _Agent Trail_

Phase 2 verde e Phase 3 slice 1 (CAP-AAT-library) entregues. Phase 2: llm_boundary rodou pela primeira vez e revelou 2 defeitos, corrigidos -- Debug manual em OpenAiCompatibleClient que redige a chave (um derive vazaria a chave em panic/log) e asserção do teste de injeção trocada por uma mais forte (marcadores contados dentro da mensagem do usuario, nao no request inteiro). Phase 3 slice 1 fecha AC-library-01/-03/-04/-05 e a metade titulo/texto de -02: IdeaStatus, list_ideas_in, create_manual_idea, update_idea, set_status com tabela de transicoes, delete_permanently que apaga o wav antes da linha, library_copy; LibraryWorkspace.tsx com todos os estados, IdeaDetail com edicao e ciclo de vida. Verificacao: typecheck 0, vitest 80/80, test:rust 139/139, check:rust 0 com zero avisos de clippy. Smoke de producao NAO executado.

<!-- sha256:f4d92fbf3b7cc621c81d25c7a878b7df73d13fe2a7ffc9c6c52d090840cdce5f -->
**2026-08-11T00:30:08.094Z** | @qa | _Agent Trail_

QA verdict FAIL (5a passagem), por um unico motivo: 0/9 capacidades exercidas, smoke nao executado. Verificacao automatizada completa e verde e independente: typecheck 0, vitest 80/80, test:rust 139/139, check:rust 0 sem avisos de clippy (primeiro verde da feature). ac:test-audit subiu de 22 para 25/48. Nao bloqueantes achados nesta passagem: N-01 a fiacao do App.tsx nao tem teste (listError, retry, ROUTE_STATUS, os 5 handlers novos) e o audit chama library-04 de weak com razao; N-02 o ramo de falha de remove_kept_file nao tem cobertura, testavel criando um diretorio no caminho do wav; N-03 janela entre apagar o audio e apagar a linha; N-05 AC-library-02 meio fechada, sem escrita de colecao/tag, confirmado no codigo. Controles verificados em execucao: piso de RAM recusou build em 4,23 GiB, lock de compilacao unica enfileirou atras do tauri:dev do dono, exit codes 101/2/0 chegaram ao chamador.

<!-- sha256:bf7bed92113760434048badce47b5cf395c5db5048865446237b6878dc4da41e -->
**2026-08-15T22:49:03.434Z** | @product | _What_

CAP-AAT-capture extended with AC-AAT-capture-07: explicit Insert into the previously focused external target, no Enter, clipboard fallback; prototype current with one approved deviation.

<!-- sha256:e2c4ba85a75074e37d7256fda73fd8badda05bb5c62c69f2ecb1b7269000ee32 -->
**2026-08-15T22:57:05.642Z** | @sheldon | _What_

PRD approved in place after two-pass review; AC-AAT-capture-07/08 close explicit insert, stale/protected target, no Enter, clipboard fallback and ephemeral target metadata; prototype current with explicit deviation; Planner must refresh the legacy implementation delta.

<!-- sha256:4209d0c1fdea2f6c512a0d438b50a3cc4fee3f460ed020bef0a3b2038ac6b4ce -->
**2026-08-15T23:04:40.480Z** | @planner | _Code Map_

Plan: .aioson/context/implementation-plan-aioson-audiotext.md; production entry: src-tauri/src/main.rs -> src-tauri/src/lib.rs -> src-tauri/src/desktop.rs/quick_flow.rs -> React capture overlay; Phase 1 extension inserts reviewed text through new src-tauri/src/text_insertion.rs with clipboard fallback.

<!-- sha256:69be97d98a028eff484ea9220f5a88d5202b3751d1ee3e11256ee8f2151f5d20 -->
**2026-08-15T23:24:37.847Z** | @dev | _Agent Trail_

Implemented AC-AAT-capture-07/08 via src-tauri/src/text_insertion.rs, desktop.rs, state.rs, quick_flow.rs, lib.rs, Cargo.toml/Cargo.lock, bridge/types, useCapture/CaptureOverlay and focused tests. Security class: input limit + stale/recycled target + password/UIPI + race/double-submit. Evidence: typecheck exit 0; Vitest 155/155; cargo fmt check exit 0; cargo metadata offline exit 0; artifact chain VALID. Rust compile/native smoke pending because protected dry-run measured 2.91 GiB free RAM below 5 GiB while AIOSON Play/Chrome were open.

<!-- sha256:7b93138304fa9d82b693fb22b8f722a874a8facb1e32132ac597c660f9906365 -->
**2026-08-16T05:29:40.211Z** | @dev | _Agent Trail_

CAP-AAT-capture AC-AAT-capture-07/08 compiled and automated verification passed: npm run test:rust (lib 143/143 plus all integration suites; one intentional Kokoro ignore), npm run check:rust (Vite/fmt/Clippy clean), release NSIS built and npm run verify:bundle passed. Artifact artifacts/windows/0.1.0/AIOSON AudioText_0.1.0_x64-setup.exe SHA-256 7E7CD03643D2BF0961AC83464EC5A072EACAE815AD0263CF5FCAF557845F5667. Production smoke remains pending on the installed app; no completion claimed.

## Revision Requests

_(vazio — populado a partir da Phase 2)_
