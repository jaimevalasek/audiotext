---
active_feature: aioson-audiotext
active_phase: 5
phase_status: capture_insert_compiled_tests_green_bundle_verified_smoke_pending
next_step: "Instalar artifacts/windows/0.1.0/AIOSON AudioText_0.1.0_x64-setup.exe e executar o smoke nativo de Inserir no campo anterior; depois @qa"
last_updated: 2026-08-16
---

# Dev State — aioson-audiotext

## Sessao 2026-08-16 — Rust verde e instalador para smoke

A memoria liberada permitiu concluir os portoes protegidos sem baixar pisos nem
rodar Cargo fora do coordenador. A implementacao de Inserir compilou em todos os
alvos e seus testes unitarios/integrados passaram. A compilacao completa tambem
revelou quatro defeitos preexistentes apenas nos testes (borrow temporario em
`data_safety`, import sem uso em `backup_restore`, `unwrap_err` exigindo
`SpeechRun: Debug` e um marcador ambiguo em `suggestions`) e um lint equivalente
em teste de segmentacao TTS; todos foram corrigidos de forma localizada.

| Comando | Resultado |
|---|---|
| `npm run test:rust` | OK exit 0; lib 143/143 e todas as integracoes verdes; 1 gate Kokoro intencionalmente ignored |
| `npm run check:rust` | OK exit 0; Vite, `cargo fmt --check` e Clippy `-D warnings` |
| `npm run build:desktop` | app release e NSIS gerados; compilacao terminou em 7m12s, RAM minima 3,57 GiB |
| `npm run verify:bundle` | OK; PE, versao 0.1.0 e SHA-256 conferidos |

Artefato: `artifacts/windows/0.1.0/AIOSON AudioText_0.1.0_x64-setup.exe`,
4,03 MiB, SHA-256
`7E7CD03643D2BF0961AC83464EC5A072EACAE815AD0263CF5FCAF557845F5667`.
E um build local sem Authenticode, valido para QA local mas nao publicavel.

O bundle terminou corretamente, mas o passo de promocao encontrou um host sem
`Get-FileHash`. `scripts/build-windows.ps1` agora usa a API SHA-256 do .NET, como
o verificador ja fazia. A copia promovida tinha mesmo tamanho e timestamp da
saida NSIS; o registro foi recalculado e a verificacao independente passou.

Pendente: smoke no app instalado com um campo externo real (capturar alvo,
transcrever, conferir, clicar **Inserir no campo anterior**, confirmar um unico
paste e nenhum Enter). DEV nao declara a feature concluida antes dessa prova.

## Sessao 2026-08-15 — Inserir no campo anterior

Implementada a extensao de CAP-AAT-capture para AC-AAT-capture-07/08:
`text_insertion.rs` captura HWND/PID/inicio do processo/runtime-id UIA antes de
o AudioText tomar foco, aceita apenas ValuePattern editavel/nao senha e compara
integridade. `capture_insert` valida 1..100.000 caracteres no Rust, serializa a
operacao, escreve o clipboard primeiro, revalida o mesmo alvo e envia um unico
Ctrl+V sem Enter. Falha revoga o alvo, refoca o overlay e preserva o clipboard.
Cancel/Discard invalidam uma lease pendente antes de SendInput.

Frontend: `canInsert` e o unico dado projetado; `CaptureOverlay` ganhou a acao
explicita "Inserir no campo anterior", estado pendente, orientacao quando o alvo
nao existe e Copy/Save continuam independentes.

Verificacao executada:

| Comando | Resultado |
|---|---|
| `cargo fmt --all -- --check` em `src-tauri` | OK exit 0 |
| `cargo metadata --manifest-path src-tauri/Cargo.toml --no-deps --format-version 1 --offline` | OK exit 0; features Win32 resolvidas |
| `npm run typecheck` | OK exit 0 |
| `npm test -- --maxWorkers=1` | OK exit 0, 155/155 |
| `aioson artifact:validate . --feature=aioson-audiotext` | VALID |
| `npm run build:dry-run` | BLOQUEADO corretamente: RAM livre 2,91 GiB, piso 5 GiB; disco 20,91 GiB |

Compilacao/testes Rust e smoke nativo permanecem pendentes. Na medicao havia
AIOSON Play, 28 processos Chrome, um Cargo do proprio Play e 3,01 GiB de RAM
livre; nenhum piso foi contornado e nenhum processo do usuario foi encerrado.

## Sessao 2026-08-13 — Phases 3, 4 e 5 escritas de ponta a ponta

Escopo pedido pelo dono: implementar todo o restante, intercalando DEV e QA, com
o smoke manual no fim, e analisar memoria antes de qualquer build.

### Entregue

**Phase 3, slice 2 — CAP-AAT-organize.** `storage/search.rs` (novo) passa a ser o
dono de toda leitura filtrada: `IdeaFilter` combina busca, origem, colecao, tag e
intervalo de datas, com todo valor ligado por placeholder e so a *forma* do SQL
vinda de dados. `list_ideas`/`list_ideas_in` viraram casos particulares dele —
uma consulta, nao cinco que divergem. Colecoes e tags ganharam ciclo de vida em
`library.rs`; `suggestions.rs` (novo) pede organizacao ao modelo configurado e
devolve uma *proposta*, sem escrever nada. Janela:
`features/organize/Organization.tsx` com filtros, superficie de Colecoes e o
painel do detalhe. Testes: `tests/organization.rs` (real, SQLite),
`Organization.test.tsx` (23), `tests/e2e/organize.e2e.ts`.

**Phase 3, slice 3 — CAP-AAT-data.** `storage/transactions.rs` (escrita atomica e
rollback de arquivos preparados), `storage/audio.rs` (politica de caminho, leitura
para playback, remocao comprovada), `storage/backup.rs` (export/restore em ZIP
legivel, validacao integral antes de qualquer escrita) e `observability.rs` (log
de eventos por enum fechado, sem campo que possa carregar conteudo). Janela:
`DataSettings.tsx` com aviso antes do botao, restore que reporta conflitos sem
sobrescrever, e o registro visivel dentro do app. Testes: `backup_restore.rs`,
`data_safety.rs`, `DataSettings.test.tsx` (11), `tests/e2e/data.e2e.ts`.

**Phase 4 — CAP-AAT-providers.** `model_store.rs` ganhou `verify_asset`,
`repair_asset`, `installed_bytes`, `origin_of` e progresso por callback;
`providers_detail` projeta destino, idioma, modelo, tamanho local e ultimo erro;
`provider_test` usa uma **amostra fixa** (`LLM_TEST_SAMPLE`), nunca clipboard nem
biblioteca. Janela: painel de providers em `SettingsPage.tsx` com consentimento
que nomeia tamanho, origem e licenca. Testes: `provider_management.rs`,
`SettingsPage.test.tsx` (12), `tests/e2e/providers.e2e.ts`.

**Phase 4 — CAP-AAT-speak (metade nao-gated).** `providers/tts.rs`: trait,
segmentacao com prova de que nada se perde nem se reordena, `speak_all` com falha
parcial preservada, e `UnavailableTts` — que **e** o estado do produto, nao um
stub. `resources/providers/tts.json` declara o candidato e os seis gates;
`tests/fixtures/tts/pt_br_corpus.json` tem 11 itens com o motivo de cada um;
`tts_pt_br_gate.rs` e o harness (ignored). Janela: `speak/AudioPlayer.tsx`, que
**nao desenha transporte** — um Play que nao toca e uma promessa que o app nao
cumpre.

**Phase 5 — CAP-AAT-experience (parte implementavel).**
`components/SystemFeedback.tsx` separa falha (assertive) de aviso (polite) e poe
marca + palavra em cada notice; CSS de reduced motion, de recomposicao em janela
estreita e a garantia de nenhum overflow horizontal; `scripts/benchmark-windows.ps1`
mede p95 a partir do proprio log de eventos; e2e `prototype-contract`,
`accessibility` e `performance`.

### Decisoes que valem registro

1. **`from_str` virou `from_wire`.** Tornar os tres `from_str` publicos fez o
   clippy reclamar de confusao com `std::str::FromStr`. Renomear diz melhor o que
   e: converter a forma de fio/banco, nao implementar um trait padrao.
2. **`.field` era o input e `.input` nao existia no CSS.** Enquanto so o
   protótipo usava essas classes ninguem viu; com a UI real, toda label ficava
   com borda e todo input sem. Corrigido, e vale para as telas anteriores.
3. **Export/restore sem dialogo de arquivo.** O V1 nao tem o plugin de dialog e o
   plano proibe dar filesystem ao frontend. Export grava em
   `%APPDATA%\…\exports\` e mostra o caminho (com Copiar); restore pede o caminho
   colado. E uma deviation de conveniencia, registrada, e o caminho para
   melhorar e o plugin de dialog — decisao do dono.
4. **Conflito de restore compara conteudo, nao `updated_at`.** Tags, colecao e
   data de edicao sao o que o usuario muda depois do backup; trata-las como
   divergencia faria todo segundo restore virar uma parede de avisos.
5. **Colecao arquivada nao aceita ideia nova.** Manter a associacao existente
   visivel e obrigatorio (AC-organize-02); deixar arquivar dentro de um arquivo
   morto nao e.
6. **N-03 do QA fechado pelo outro lado.** A janela entre apagar o arquivo e
   limpar a coluna continua existindo (a ordem e a defensavel: privacidade
   primeiro). O que mudou e que ela deixou de ser observavel — o playback trata
   `NotFound` limpando a coluna.
7. **A sugestao de organizacao passa pelo mesmo consentimento do Explicar.**
   Mandar o texto de uma ideia para o modelo e um envio externo; ele nao fica
   mais barato por o botao estar em outro lugar.

### Verificacao

| Comando | Resultado |
|---|---|
| `npm run typecheck` | OK exit 0 (inclui `tests/e2e`, com 6 roteiros novos) |
| `npx vitest run` | OK **152/152** (eram 80) |
| `cargo fmt --all` | OK exit 0 |
| `npm run check:rust` (1a rodada) | 4 erros de clippy, **todos corrigidos** |
| `npm run test:rust` | **BLOQUEADO** — ver abaixo |
| `npm run build:dry-run` | Recusa registrada: RAM 4,71 GiB (piso 5) e disco 9,03 GiB (piso 12) |

### Bloqueio: disco

O coordenador recusa por **disco livre**, nao por RAM. `src-tauri/target` ocupa
1,20 GiB — a pressao e do resto da unidade C:. Sao necessarios ~3 GiB livres a
mais para chegar ao piso de 12 GiB.

O que ja foi provado: a rodada de `check:rust` desta sessao compilou a lib
inteira das Phases 3 e 4 (organize + data) e reprovou por 4 erros de clippy,
todos corrigidos em seguida. O que **nao** foi compilado ainda: as commands de
providers, `providers/tts.rs`, e os quatro arquivos de teste novos
(`provider_management.rs`, `tts_playback.rs`, `tts_pt_br_gate.rs` e as adicoes em
`backup_restore.rs`/`data_safety.rs`/`organization.rs`).

### Aberto

1. **`npm run test:rust` e `npm run check:rust`** com ~3 GiB livres a mais em C:.
2. **Gate de voz pt-BR (PROM-011).** A metade do CAP-AAT-speak que depende do
   motor esta parada no gate que o proprio plano chama de unica pausa que exige
   decisao do dono: instalar o candidato Kokoro/VoiRS (dependencia Rust pesada,
   com custo de compilacao nesta maquina) ou registrar o fallback externo. Sem
   isso, AC-AAT-speak-01 e -03 nao fecham e o transporte do player nao existe.
3. **Smoke manual.** Sete roteiros: `capture`, `desktop-shell`, `explain`,
   `library`, `organize`, `data`, `providers`, `speak`, `accessibility`,
   `performance`, `prototype-contract`.
4. **Corpus pt-BR de STT** (`tests/fixtures/stt/pt_br_idea.wav`) continua ausente.
5. **Titlebar propria (Phase 5b)** nao implementada: depende da Phase 1 verde no
   app real.

## Sessao 2026-08-10 (4) — Phase 2 verde e Phase 3 slice 1

### Phase 2 fechada em verificacao automatizada

O `llm_boundary.rs` compilou e rodou pela primeira vez. Dois defeitos apareceram
nessa primeira execucao, ambos corrigidos:

1. **`OpenAiCompatibleClient` sem `Debug`** (`tests/llm_boundary.rs:343` usa
   `unwrap_err`, que exige `Debug` no tipo Ok). Implementado **a mao**, nao
   derivado: um `derive(Debug)` num struct que guarda a chave imprimiria a chave
   em qualquer panic ou linha de log — o Credential Manager guardaria um segredo
   que o primeiro `unwrap` vazaria. Mostra so o host (o path/query do endpoint
   pode carregar token) e `api_key: "[redigido]"`. Teste novo:
   `the_debug_shape_never_carries_the_key`.
2. **Asserção errada em `a_hostile_source_cannot_break_out_of_the_data_block`.**
   O teste contava os marcadores no request inteiro e exigia 1; a instrucao fixa
   precisa nomear os marcadores para dizer ao modelo o que sao, entao 2 e o numero
   correto e o `seal_source` estava certo. Trocada por uma asserção **mais forte**:
   2 no request (mencao da instrucao + moldura), exatamente 1 de cada dentro da
   mensagem do usuario (parseando o JSON do corpo), e `[marcador removido]` duas
   vezes — o que separa "selado" de "vazou" em vez de confundir os dois.
3. `clippy::useless_vec` em `llm_boundary.rs:322` — codigo pre-existente que nunca
   tinha passado pelo linter porque nunca compilava. `vec!` → array.

### Phase 3, slice 1 — CAP-AAT-library

Fecha **AC-AAT-library-01, -03, -04, -05** e a metade titulo/texto de **-02**.
Decisoes de implementacao registradas no plano (secao "Decisoes e progresso da
Phase 3").

- **Rust:** `storage/library.rs` ganhou `IdeaStatus`, `list_ideas_in`,
  `create_manual_idea`, `update_idea`, `set_status` com tabela de transicoes,
  `delete_permanently` (apaga o `.wav` e prova antes de tocar a linha) e
  `remove_kept_file`. `lib.rs`: 6 comandos novos (`library_create_manual`,
  `library_update`, `library_set_status`, `library_delete`, `library_copy`) e
  `library_list` com status opcional.
- **Frontend:** `features/library/LibraryWorkspace.tsx` (biblioteca, arquivadas e
  lixeira num componente, com todos os estados de AC-library-04 e entrada
  manual), `IdeaDetail.tsx` reescrito com edicao, Copiar, ciclo de vida e
  confirmacao de exclusao que nomeia o audio; `App.tsx` roteia
  library/archive/trash → status e a `LibraryView` inline foi removida.
- **Testes:** `src-tauri/tests/library_lifecycle.rs` (16, contra SQLite e disco
  reais) e `src/features/library/LibraryWorkspace.test.tsx` (19).

### Verificacao

| Comando | Resultado |
|---|---|
| `npm run typecheck` | ✅ exit 0 |
| `npx vitest run` | ✅ **80/80** (eram 61; +19) |
| `npm run test:rust` | ✅ exit 0 — **139**: lib 82, capture_flow 11, desktop_shell 10, **library_lifecycle 16**, **llm_boundary 20/20** |
| `npm run check:rust` | ✅ exit 0 — `cargo fmt` + clippy `-D warnings`, **zero avisos** (primeiro verde da feature) |
| Smoke de producao | ❌ nao executado |

RAM minima observada nos builds: 5,44 / 6,23 GiB. O coordenador recusou um build
em 4,23 GiB (piso de 5) e o piso foi respeitado, nao contornado.

### Aberto

1. **Smoke manual.** `tests/e2e/explain.e2e.ts` (12 itens) e
   `tests/e2e/library.e2e.ts` (12 itens, novo). Os itens 6 e 7 da biblioteca —
   exclusao definitiva conferida no filesystem e exclusao com o `.wav` travado —
   sao os que nenhum teste automatizado cobre.
2. **Resto da Phase 3:** colecao/tags no detalhe (fecha AC-library-02),
   CAP-AAT-organize e CAP-AAT-data.
3. **L-01** ainda aberta (`SettingsView` vs `SettingsPage` do Delta), registrada
   como decisao 9 da Phase 2 no plano.

## Sessao 2026-08-10 (3) — correcao H-01/G-03 do QA

Ciclo QA→DEV estava em `limit_reached`; o dono ativou `/dev` diretamente. Escopo:
a lista minima de correcoes do `qa-report-aioson-audiotext.md` (4a passagem).
Nenhum `CAP-*`/`AC-*` novo, nenhuma mudanca de escopo.

### H-01 (Critical) — corrigido

`src-tauri/src/lib.rs` — `begin_explain`, `explain_confirm` e
`explain_regenerate` retornavam `Ok(state.flow.lock().await.snapshot())` na
expressao de cauda. O `MutexGuard` temporario vivia mais que o `State`, que
empresta `app`: 3× `E0597`, e a `lib` inteira nao compilava. Os tres passaram a
ligar o snapshot a um local antes do `Ok`. `explain_cancel` ja fazia isso — era o
padrao correto do proprio arquivo.

### G-03 (Medium, aberta desde a 3a passagem) — corrigida em duas pontas

1. `lib.rs:451` — `audio_capture::start` (sincrona, espera o dispositivo abrir)
   agora roda em `tauri::async_runtime::spawn_blocking`, como `handle.finish()` ja
   fazia. O gesto do usuario nao bloqueia mais uma worker do runtime.
2. `audio_capture.rs:205` — o ramo de timeout fazia `stop.store(true)` seguido de
   `join()`, mas a thread so consulta `stop` **depois** de o dispositivo abrir.
   Enquanto estivesse dentro de `default_input_config`, `build_stream` ou `play`,
   o `join()` transformava o timeout de 5 s em espera sem limite — e com o
   `spawn_blocking` acima isso viraria um `begin_capture` que nunca retorna, com o
   coordenador preso em `acquiring`. A thread passa a ser **destacada**: a flag
   sobe, o `JoinHandle` sai de escopo sem `join`, e a thread encerra (fechando o
   stream) no instante em que a chamada do driver retorna.

### Verificacao

| Comando | Resultado |
|---|---|
| `cargo fmt --all` | OK (nao compila; unico cargo direto, sem tarefa no coordenador) |
| `npm run typecheck` | OK exit 0 |
| `npx vitest run` | OK 61/61 |
| **`tauri:dev` do dono (watcher)** | **compilou e linkou `target/debug/aioson-audiotext.exe` as 20:29:59; app rodando (PID 34524 + WebView2)** |
| `npm run test:rust` | **pendente** — enfileirado atras do `tauri:dev`, encerrei a fila para nao competir |
| `npm run check:rust` | **pendente** — mesmo motivo |

A evidencia de compilacao nao e minha: o dono subiu `npm run tauri:dev` as
20:27:55 e o watcher do Tauri recompilou sozinho quando os arquivos mudaram
(cargo as 20:29:49, link as 20:29:59). Antes da correcao a `lib` nao linkava, e
os fontes daquele link sao os corrigidos — entao o alvo `lib` + `bin` compila. O
que **nao** foi provado e o alvo de teste: `src-tauri/tests/llm_boundary.rs`
nunca compilou nenhuma vez, e clippy `-D warnings` nao rodou.

### Aberto

1. `npm run test:rust` e `npm run check:rust`, com o `tauri:dev` fechado e **sem
   `| tail`** (o pipe come o exit code — ver `learnings/gotchas/`).
2. L-01: `SettingsView.tsx` vs `SettingsPage.tsx` do Implementation Delta.
   Registrado como decisao 9 da Phase 2 no plano; nao renomeei com o app do dono
   rodando, porque o vite dev recarregaria a janela no meio do smoke.
3. L-02: AC-AAT-standalone-04 sem teste automatizado.

## Sessao 2026-08-10 (2) — Phase 2: CAP-AAT-explain

Fase 1 confirmada pelo dono ("configurei e testei e funcionou"), entao a Phase 2
foi implementada por inteiro. Nenhum `CAP-*`/`AC-*` novo; decisoes de
implementacao registradas no plano.

### Entregue

- **Rust:** `settings.rs` (destino LLM, politica de URL, fingerprint de
  consentimento), `providers/secrets.rs` (Credential Manager atras de trait),
  `providers/llm.rs` (cliente OpenAI-compativel, instrucao fixa, sem tools,
  leitura limitada), `explain.rs` (maquina do fluxo com geracao numerada),
  `quick_flow.rs` (o coordenador passa a possuir os dois fluxos),
  `storage/library.rs` (`persist_explanation` + provenance), migracao
  `0002_generated_provenance.sql`, 11 comandos novos em `lib.rs`.
- **Frontend:** `features/explain/{ExplainOverlay.tsx,useExplain.ts}`, painel
  "Linguagem externa" em Configuracoes, provenance no detalhe da ideia, tokens
  de tema para o bloco gerado.
- **Testes:** `src-tauri/tests/llm_boundary.rs` (servidor HTTP adversarial em
  loopback, escrito a mao, sem dependencia nova), `ExplainOverlay.test.tsx`,
  `tests/e2e/explain.e2e.ts` com bloco de smoke manual de 12 itens.
- **Dependencia nova:** `keyring 3` com `windows-native`. `reqwest` ja existia.

### Verificacao

| Comando | Resultado |
|---|---|
| `npm run typecheck` | OK limpo |
| `npx vitest run` | OK **61/61** (eram 43; +18 em ExplainOverlay) |
| `cargo fmt --all` | OK sem alteracoes (achou 2 literais `br"..."` com acento; corrigidos) |
| `npm run test:rust` | **exit 3** — desistiu do lock apos 30 min, nao compilou |
| `npm run check:rust` | nao executado |

**O Rust da Phase 2 nunca compilou.** O motivo nao e RAM (5,7 GiB livres, acima
do piso): um `npm run tauri:dev` (PID 28384, iniciado as 18:40 no smoke da Phase
1) nao liberou o mutex `Local\aioson-audiotext-build`. O processo do app ja saiu
e `src-tauri/target` nao e escrito desde 02:31, entao o lock esta obsoleto.
`-Task test` esperou os 30 minutos e saiu com "Another AudioText build is still
running". Encerrar aquele processo e do dono; nao foi encerrado aqui.

Detalhe registrado em `learnings/gotchas/build-lock-fica-preso-apos-tauri-dev.md`:
o comando foi rodado como `npm run test:rust 2>&1 | tail -80`, e o pipe fez o
exit 3 chegar como 0. Verificacao nao se canaliza por `tail`.

### Defeito colateral encontrado e corrigido

`useExplain` mintava o `operationId` apenas na *entrada* do estado `result`. Um
controller construido ja com um resultado no snapshot nunca ganhava id, e o
Salvar ficava permanentemente morto nesse caso. Agora tambem minta quando ha
resultado sem id. O mesmo padrao existe em `useCapture` (`Phase 1`), mas la o
snapshot so avanca por evento, entao a entrada sempre acontece.

### Aberto na Phase 2

1. **Compilar.** `npm run test:rust` e `npm run check:rust` depois de liberar o
   lock. Os 30+ testes Rust novos nunca rodaram.
2. **Timeout de rede sem cobertura automatica.** `REQUEST_TIMEOUT` e de 60 s e
   nao e configuravel; prender um teste por um minuto nao paga. Fica no smoke
   manual (`explain.e2e.ts` item 4).
3. **Fluxo ativo no boot nao chega a janela.** `useCapture`/`useExplain` leem
   `initial` so no primeiro render, e o Rust so transmite em transicoes. Um
   fluxo que ja estivesse em andamento antes da webview montar ficaria invisivel
   ate a proxima transicao. So acontece no primeiro lancamento; nao corrigido.

## Sessao 2026-08-10 — tema dark, atalhos e titlebar

Lane Simple Plan: `.aioson/context/simple-plans/tema-dark.md`.

- **Tema claro/escuro/sistema** implementado ponta a ponta. As 29 cores literais
  de `app.css` viraram tokens com os mesmos valores no claro, entao o tema claro
  continua byte-identico ao protótipo. Paleta escura em
  `:root[data-theme='dark']`. Preferencia persistida por Rust em `settings.json`
  (`Theme` + `settings_update_theme`), nunca em localStorage. Default: `system`.
- **Atalhos:** default de captura mudou de `Ctrl+Shift+Space` para `Ctrl+Alt+G`
  por colisao real com o AIOSON Capture. PRD e plano atualizados.
- **Titlebar propria:** adicionada ao plano como Phase 5b. Nao implementada.
- **Verificacao:** typecheck limpo; vitest 43/43. `npm run test:rust` foi
  **recusado pelo coordenador** (RAM livre 3,64 GiB < piso 5 GiB) — o Rust
  alterado **ainda nao compilou**. Nao contornar o script.

## Onde parou (Phase 1)

O núcleo em Rust **compila e passa nos testes pela primeira vez**.

| Comando | Resultado |
|---|---|
| `npm run typecheck` | ✅ limpo |
| `npx vitest run` | ✅ 32/32 (bridge mockada) |
| `npm run check:rust` | ✅ **exit 0** — `cargo fmt --check` + `cargo clippy --all-targets -D warnings`, zero avisos |
| `npm run test:rust` | ✅ **exit 0** — **50/50** (29 unit + 11 capture_flow + 10 desktop_shell) |
| `npm run tauri:dev` | ⏳ não executado — é o smoke de produção, precisa do dono |

RAM mínima observada: 2,17 GiB no primeiro build (frio, ~400 crates), depois
5,7 / 4,64 GiB nos incrementais. `src-tauri/target` ocupa 3,8 GiB.

**Limite operacional do dono: no máximo 2 builds por sessão.** Tentativas
repetidas travam a máquina. Não reduzir os pisos de `scripts/build-windows.ps1`
e não chamar `cargo` direto para "fazer passar".

## O que a primeira compilação revelou

Nenhum destes veio das correções F-01..F-08; todos são anteriores e estavam
invisíveis porque a verificação nunca rodou.

### C-01 (Critical) — o coordenador reportava sucesso em cima de falha

`scripts/build-windows.ps1`. `Start-Process -PassThru` só popula `ExitCode` se o
`Handle` tiver sido lido antes; sem isso devolve `$null`, e `exit $null` no
PowerShell vira **exit 0**. A saída dizia `Inner command failed with exit code .`
(código vazio) e o processo terminava com 0.

`check:rust` e `test:rust` são os dois portões de verificação da feature, e os
dois retornavam sucesso reprovando. Qualquer CI ou agente que confiasse no código
de saída leria falha como aprovação.

Corrigido nas duas pontas: leitura do `Handle` após o `Start-Process`, e
fail-closed no retorno (código ilegível vira 1, nunca 0). Prova imediata: a
execução seguinte voltou 101 com a mensagem completa.

### C-02 (Critical) — `promote_audio` falhava em todo Save com Keep

`src-tauri/src/storage/library.rs:472`. O staging era aberto com `File::open`
(somente leitura) e em seguida chamava `sync_all()`. No Windows `sync_all` é
`FlushFileBuffers`, que exige `GENERIC_WRITE` no handle — read-only retorna
acesso negado.

Efeito no app real: **AC-AAT-data-01 nunca funcionaria.** Todo Save com "Manter
áudio" falharia com `StorageWriteFailed`, e falharia *depois* da cópia, no ponto
que dispara o rollback da transação — o usuário perderia a ideia inteira, não só
o áudio. Trocado por `OpenOptions::new().write(true)`.

### C-03 (High) — `check:rust` e `test:rust` eram inexecutáveis

`tauri::generate_context!` exige `frontendDist` (`../dist`) no disco. Só `dev` e
`bundle` passam pelos hooks do Tauri que constroem o frontend; `check` e `test`
chamavam o cargo direto e pulavam o `beforeBuildCommand`. Num checkout limpo os
dois falhavam com `proc macro panicked`, independentemente do código.

Não é que ninguém tenha rodado a verificação — ela **não era executável**.
Corrigido em `package.json`: `check:rust:inner` e `test:rust:inner` agora rodam
`npm run build:web &&` antes do cargo, dentro do coordenador (que impõe o teto de
heap do Node).

### C-04 (High) — `sqlx::migrate!` não resolvia

`Cargo.toml` tinha a feature `migrate` mas não `macros`. A primeira traz o
runtime de migração; a segunda é quem exporta o macro. Sem as duas, as migrações
embutidas eram inalcançáveis — toda a camada de persistência. Adicionada
`"macros"`.

### C-05 (Medium) — `LevelEvent` sem `Clone`

`Emitter::emit` exige `Serialize + Clone`, porque pode replicar o payload para
mais de uma webview. É o evento que alimenta o relógio da gravação. Derive
adicionado.

### C-06 (Medium) — `PersistOutcome` sem `Debug`

`Result::unwrap_err` exige `Debug` no tipo Ok. Quebrava a compilação de
`tests/capture_flow.rs`. Derive adicionado.

### C-07 (Low) — formatação fora do padrão em 8 arquivos

`cargo fmt --check` reprovava, e o `&&` cortava o clippy antes de compilar. Só
quebras de linha, nenhuma semântica, a maior parte em código anterior às
correções. `cargo fmt` aplicado.

## Constatações de QA resolvidas

- **G-02 (High)** — `quick_flow.rs`: o teste `idle_accepts_a_gesture_and_reports_no_active_flow`
  afirmava o contrato anterior a F-04 e reprovaria no primeiro `test:rust`.
  Reescrito como `an_accepted_gesture_makes_the_coordinator_active_at_once`,
  afirmando que o gesto aceito torna o coordenador ativo de imediato. Verde.
- **Teste com expectativa errada** — `capture_flow.rs`:
  `search_treats_wildcards_and_quotes_as_literal_text` exigia que buscar `%`
  retornasse **nada**, mas os dados do próprio teste contêm "Relatório 100%
  pronto". Com o escape correto, buscar `%` **deve** achar essa ideia. A
  asserção foi trocada por uma mais forte, não mais fraca: o resultado tem que
  ser exatamente `["Relatório 100% pronto"]`, o que distingue escape funcionando
  (1 hit) de wildcard vazando (2 hits) — coisas que o `is_empty()` confundia.

## Ainda aberto

1. **G-03 (Medium), não corrigida.** `lib.rs:227` chama `audio_capture::start`,
   que é síncrona, dentro de um contexto async. No ramo de timeout
   (`audio_capture.rs:205`) faz `stop.store(true)` e `join()`, mas a thread só
   consulta `stop` depois de o dispositivo abrir: um WASAPI travado prende uma
   worker do tokio sem limite superior. Caminho do atalho global e do tray.
   Correção: `spawn_blocking`.
2. **Smoke de produção.** Nada foi exercido pelo app real: nenhum microfone
   aberto, nenhum tray clicado, nenhum atalho registrado no Windows. Roteiros em
   `tests/e2e/desktop-shell.e2e.ts` (itens 1, 2, 3, 3b) e `tests/e2e/capture.e2e.ts`
   (itens 6, 6b).
3. **Corpus pt-BR.** `tests/fixtures/stt/pt_br_idea.wav` precisa de fala humana
   real (requisitos em `tests/fixtures/stt/README.md`). Sem ele o benchmark
   `small` vs `large-v3-turbo` não roda e `selection.selected` segue `null`.
4. **AC-AAT-standalone-04** é o único AC da Phase 1 sem teste automatizado
   (segunda instância). O plugin está ligado em `lib.rs:609`; só o smoke manual
   cobre.

## Observação registrada, não corrigida

`capture_cancel` e `capture_discard` continuam idênticos. São comandos distintos
na bridge com semântica distinta na UI; unificá-los mudaria a API sem ganho para
o usuário.

A Phase 1 **não está concluída**. Compilar e passar nos testes não é o mesmo que
funcionar: nenhum AC pode ser declarado PASS antes do smoke no app real.
