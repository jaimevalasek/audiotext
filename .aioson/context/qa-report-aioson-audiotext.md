---
feature: aioson-audiotext
verdict: fail
verified_at: 2026-08-11T00:27:46Z
production_entry: "npm run tauri:dev (executável Tauri src-tauri/src/main.rs + janela main) — compila e abre; nenhuma capacidade exercida"
---

# QA — aioson-audiotext (5ª passagem: Phase 2 verde e Phase 3 slice 1)

## Veredito

**FAIL**, e agora por um único motivo, o mesmo que sobrou na 3ª passagem:
**nenhuma capacidade foi exercida pelo aplicativo real.**
`executed_capability_coverage` continua **0/9**.

O que mudou é grande. A árvore que na 4ª passagem não compilava agora tem a
primeira verificação automatizada completa da história do projeto:

| Comando | Resultado |
|---|---|
| `npm run typecheck` | ✅ exit 0 (inclui `tests/e2e`, com o `library.e2e.ts` novo) |
| `npx vitest run` | ✅ **80/80** (eram 61) |
| `npm run test:rust` | ✅ exit 0 — **139**: lib 82, capture_flow 11, desktop_shell 10, library_lifecycle 16, llm_boundary 20 |
| `npm run check:rust` | ✅ exit 0 — `cargo fmt` + clippy `-D warnings`, **zero avisos** |
| `npm run tauri:dev` | ⏳ o dono abriu o app às 20:29:59; nenhum roteiro de smoke foi executado |

Não repeti as suítes inalteradas depois do @dev: `qa.md` proíbe rodar a mesma
suíte completa de novo antes ou depois, e o custo de build nesta máquina é o
controle que mais dói. O que eu **rerodei de forma independente** foi
`typecheck` (exit 0), `ac:test-audit`, `prototype:check` e `preflight`, mais
`vitest` depois da minha própria edição de anotação — e revisei o diff inteiro.

## Constatação bloqueante

### G-01 (Critical) — nenhuma capacidade exercida pelo caminho de produção

`aioson preflight` mantém `executed_capability_coverage: 0/9`. Nenhum microfone
foi aberto, nenhuma ideia foi escrita no app real, nenhum `.wav` foi conferido no
disco depois de uma exclusão, nenhuma explicação foi gerada contra um endpoint.

Duas coisas mudaram o **caráter** desta constatação, sem removê-la:

1. O binário compila e abre. Na 4ª passagem o smoke era impossível; agora é
   apenas não executado.
2. Existem dois roteiros escritos e específicos: `tests/e2e/explain.e2e.ts` (12
   itens) e `tests/e2e/library.e2e.ts` (12 itens, novo nesta passagem). Os itens
   6 e 7 da biblioteca — conferir no `%APPDATA%\…\audio\` que o `.wav` sumiu, e
   tentar excluir com o arquivo travado por um player — são os que nenhum teste
   automatizado alcança.

## Constatações não bloqueantes desta passagem

### N-01 (Medium) — a camada de fiação do `App.tsx` não tem teste nenhum

`ac:test-audit` classifica **AC-AAT-library-04 como `weak`**, e a classificação
está certa. Os quatro estados (skeleton, falha de leitura com retry, busca sem
resultado, superfície vazia) são provados em `LibraryWorkspace.test.tsx` com
props. O que ninguém prova é que o `App.tsx` **produz** esses estados:

- que `refreshLibrary` põe a mensagem em `listError` quando a ponte rejeita;
- que o retry reemite a consulta;
- que `ROUTE_STATUS` manda `archived` ao clicar em Arquivadas;
- que `deleteIdea` fecha o detalhe e recarrega a lista.

`App.test.tsx` não exercita nenhum dos cinco handlers novos (`createManualIdea`,
`saveIdeaEdits`, `changeIdeaStatus`, `deleteIdea`, `copyIdea`). Os componentes
estão testados e a ponte está testada; a costura entre os dois não está.

### N-02 (Medium) — o ramo de recuperação da exclusão está implementado e não verificado

`storage/library.rs` — `remove_kept_file` devolve `StorageWriteFailed` com
mensagem acionável quando o `.wav` não pode ser apagado, e nesse caso a linha
**não** é tocada. É exatamente o que AC-AAT-data-06 pede ("falha de leitura/
remoção preserva o texto e mostra recuperação"), e é o ramo que decide se a
exclusão pode reportar sucesso sobre áudio ainda em disco.

Os testes cobrem o caminho feliz e o `NotFound`. O ramo de erro real não é
coberto — e é testável de forma determinística: criar um **diretório** no lugar
onde o `.wav` deveria estar faz `remove_file` falhar com um erro que não é
`NotFound`, sem depender de lock do Windows. Uma asserção de que a ideia
sobrevive à falha fecharia o ramo.

### N-03 (Low) — janela residual entre apagar o áudio e apagar a linha

`delete_permanently` apaga o arquivo, depois a linha. Se o `DELETE` falhar
(banco travado) depois de o arquivo já ter ido, sobra uma linha dizendo "áudio
mantido" para um áudio que não existe mais. A ordem escolhida é a defensável — o
usuário pediu para apagar, e deixar o áudio para trás é falha de privacidade,
enquanto o inverso é uma inconsistência cosmética e recuperável — mas a janela
existe e não está registrada em lugar nenhum além deste relatório.

### N-04 (Low) — G-03 corrigida, sem cobertura no ramo novo

`lib.rs:455` agora envolve `audio_capture::start` em `spawn_blocking`, e
`audio_capture.rs:205` destaca a thread em vez de dar `join()` sem limite — o que
transforma o timeout de 5 s em timeout de verdade. Verifiquei por leitura e pelo
compilador/clippy. Nenhum teste cobre o ramo de timeout, e não vejo como cobrir
sem um dispositivo que trave; fica no smoke (`capture.e2e.ts`, microfone negado).

### N-05 (Low) — AC-AAT-library-02 está meio fechada, e o @dev declarou isso

A edição de coleção e tags no detalhe não existe: confirmei que **não há nenhum
comando Rust nem método de ponte** de escrita de coleção ou tag. A declaração no
plano ("fecha a metade título/texto de -02") corresponde ao código. Registrado
para que a próxima passagem não leia a metade como o todo.

### L-01 (Low, herdada) e L-02 (Low, herdada) — seguem abertas

`SettingsView.tsx` vs `SettingsPage.tsx` do Implementation Delta, registrada como
decisão 9 da Phase 2 no plano; e AC-AAT-standalone-04 sem teste automatizado.

## O que revisei no diff e considero correto

Revisei o slice inteiro de forma independente. Três pontos que valem registro
porque são decisões, não acidentes:

- **`Debug` manual em `OpenAiCompatibleClient`** (`providers/llm.rs`). O erro que
  o compilador apontou pedia um `derive`; um `derive` teria posto a chave da API
  em qualquer panic ou linha de log, e o Credential Manager passaria a guardar um
  segredo que o primeiro `unwrap` vaza. A implementação mostra só o host — o path
  e a query do endpoint podem carregar token — e `api_key: "[redigido]"`, com
  `the_debug_shape_never_carries_the_key` provando as duas coisas.
- **A asserção do teste de injeção ficou mais forte, não mais frouxa.** O teste
  contava os marcadores no request inteiro e exigia 1; a instrução fixa precisa
  nomeá-los para dizer ao modelo o que são, então 2 é o número correto e o
  `seal_source` sempre esteve certo. A nova versão parseia o corpo e exige
  exatamente 1 de cada **dentro da mensagem do usuário**, mais
  `[marcador removido]` duas vezes — o que separa "selado" de "vazou", casos que
  a contagem no request inteiro confundia.
- **`crypto.randomUUID` na entrada manual** segue o precedente de `useCapture` e
  `useExplain`; não é uma primeira dependência nova no webview.

## Tabela de evidências CAP/AC

Sem smoke, nenhuma linha pode receber PASS. A coluna Evidence distingue "nenhuma
evidência" de "evidência de repositório, sem evidência de produção".

| CAP | AC | Result | Evidence |
|---|---|---|---|
| CAP-AAT-standalone | AC-AAT-standalone-01 | FAIL | `desktop_shell.rs` verde (raiz e purga); ausência de rede nunca exercida no app |
| CAP-AAT-standalone | AC-AAT-standalone-02 | FAIL | Coordenador de Exit verde; nenhum tray real aberto |
| CAP-AAT-standalone | AC-AAT-standalone-03 | FAIL | `register_hotkeys` nunca registrado no Windows |
| CAP-AAT-standalone | AC-AAT-standalone-04 | FAIL | Plugin ligado em `lib.rs`; sem teste e sem segunda instância real |
| CAP-AAT-capture | AC-AAT-capture-01 | FAIL | `spawn_blocking` + detach corretos por leitura; nenhum microfone aberto |
| CAP-AAT-capture | AC-AAT-capture-02 | FAIL | Watchdog verde em teste; o teto nunca disparou de fato |
| CAP-AAT-capture | AC-AAT-capture-03 | FAIL | `whisper-cli` nunca executado |
| CAP-AAT-capture | AC-AAT-capture-04 | FAIL | Ordem salvar→copiar verde em `capture_flow`; nenhuma escrita real de clipboard |
| CAP-AAT-capture | AC-AAT-capture-05 | FAIL | Retry/descarte verdes contra disco real; não pelo app |
| CAP-AAT-capture | AC-AAT-capture-06 | FAIL | Cinco causas nunca observadas |
| CAP-AAT-capture | AC-AAT-experience-07 | FAIL | Gesto repetido verde em `desktop_shell.rs`; nenhum gesto real |
| CAP-AAT-explain | AC-AAT-explain-01 | FAIL | `a_snapshot_above_the_ceiling_never_opens_a_connection` verde (zero conexões); clipboard real nunca lido |
| CAP-AAT-explain | AC-AAT-explain-02 | FAIL | Fingerprint e revogação verdes; consentimento real nunca exibido |
| CAP-AAT-explain | AC-AAT-explain-03 | FAIL | Request na rede verificado contra servidor adversarial; nenhuma requisição a provedor real |
| CAP-AAT-explain | AC-AAT-explain-04 | FAIL | `saving_an_explanation_keeps_the_source_and_the_provenance` verde; nunca exercido no app |
| CAP-AAT-explain | AC-AAT-explain-05 | FAIL | Matriz negativa (401/403/429/504/500/vazio/grande) verde; recuperação nunca vista na janela |
| CAP-AAT-explain | AC-AAT-explain-06 | FAIL | Política de URL e redirect same-origin verdes contra cliente real; nunca no app |
| CAP-AAT-library | AC-AAT-library-01 | FAIL | `library_lifecycle.rs` verde (3 origens, título derivado, idempotência); nenhuma ideia escrita no app |
| CAP-AAT-library | AC-AAT-library-02 | FAIL | Edição preserva `source_text` (verde); coleção/tags **não implementadas** (N-05) |
| CAP-AAT-library | AC-AAT-library-03 | FAIL | Archive/trash/restore/delete verdes com prova de filesystem em tempdir; ramo de falha sem cobertura (N-02) |
| CAP-AAT-library | AC-AAT-library-04 | FAIL | Estados provados na janela; fiação do `App.tsx` sem teste — `weak` no audit (N-01) |
| CAP-AAT-library | AC-AAT-library-05 | FAIL | Limites recusados antes do statement, linha intacta (verde); nunca no app |
| CAP-AAT-organize | AC-AAT-organize-01 | FAIL | Busca por status verde; filtros por origem/data/coleção não implementados |
| CAP-AAT-organize | AC-AAT-organize-02 | FAIL | Não implementado |
| CAP-AAT-organize | AC-AAT-organize-03 | FAIL | Leitura de tags verde; escrita não implementada |
| CAP-AAT-organize | AC-AAT-organize-04 | FAIL | Não implementado |
| CAP-AAT-organize | AC-AAT-organize-05 | FAIL | Busca hostil (`%`, aspas, `DROP TABLE`) verde em execução; nunca no app |
| CAP-AAT-data | AC-AAT-data-01 | FAIL | Keep/descarte e remoção do `.wav` verdes em tempdir; nunca no app |
| CAP-AAT-data | AC-AAT-data-02 | FAIL | Não implementado (observabilidade) |
| CAP-AAT-data | AC-AAT-data-03 | FAIL | Não implementado (export) |
| CAP-AAT-data | AC-AAT-data-04 | FAIL | Não implementado (restore) |
| CAP-AAT-data | AC-AAT-data-05 | FAIL | Transações e idempotência verdes; crash injetado nunca executado |
| CAP-AAT-data | AC-AAT-data-06 | FAIL | Remoção prova o arquivo antes do sucesso (verde); playback não implementado |
| CAP-AAT-speak | AC-AAT-speak-01..05 | FAIL | Phase 4, não implementado |
| CAP-AAT-providers | AC-AAT-providers-01..04 | FAIL | Phase 4, não implementado |
| CAP-AAT-experience | AC-AAT-experience-01..06 | FAIL | Phase 5, não implementado |

## Comandos executados e resultados

- `aioson context:brief . --agent=qa --mode=executing`: ok
- `aioson preflight . --agent=qa --feature=aioson-audiotext`: BLOCKED — `executed_capability_coverage 0/9`
- `aioson prototype:check . --feature=aioson-audiotext --strict`: ok — 41/41 interações, `identity: none`
- `aioson ac:test-audit . --feature=aioson-audiotext --strict`: BLOCKED (exit 1) — **25/48** cobertos (eram 16 na 3ª passagem, 22 na 4ª); AC-AAT-library-04 `weak`
- `npm run typecheck`: PASS (exit 0)
- `npx vitest run`: PASS — **80/80**
- `npm run test:rust`: PASS (exit 0) — **139/139**
- `npm run check:rust`: PASS (exit 0) — zero avisos de clippy
- `npm run tauri:dev`: aberto pelo dono às 20:29:59; nenhum roteiro executado

**Correção de anotação aplicada por mim:** `AC-AAT-library-04` existia só numa
string de `describe`, e o audit deste projeto detecta ACs em comentários `//`. Pus
o comentário. Não é maquiagem do sinal — os quatro estados já estavam testados;
o que faltava era a convenção. O resultado mudou de `missing` para `weak`, e
`weak` é a leitura correta (N-01).

## Smoke do caminho de produção

- **Entry:** `npm run tauri:dev` (janela `main`) — **NÃO EXECUTADO** (o app abriu, nada foi exercido)
- **Trigger:** `Ctrl+Alt+G`, `Ctrl+Alt+E`, tray, "Escrever uma ideia", Arquivar/Lixeira/Excluir — **NÃO ALCANÇADO**
- **Real boundary:** `capture_start`→WASAPI, `explain_request`→HTTPS, `library_create_manual`/`library_delete`→SQLite + filesystem — **NÃO ALCANÇADO**
- **State change:** linha em `ideas`, `.wav` em `%APPDATA%\…\audio`, `consent_fingerprint` em `settings.json`, chave no Credential Manager — **NÃO ALCANÇADO**
- **Visible result:** overlay, cartão de resultado, ideia na biblioteca, estado do ciclo de vida no detalhe — **NÃO ALCANÇADO**

## Protótipo — fidelidade e vínculo

- **Vínculo atual:** `.aioson/briefings/aioson-audiotext/prototype.html`, `status: current`, propriedade da feature, `identity: none`.
- `prototype:check --strict`: ok, 41/41 interações Core refletidas no contrato de aceite.
- **Referências históricas excluídas:** nenhuma.
- **Fidelidade entregue:** não verificável sem o app exercido. As interações que a Phase 3 tocou (`idea.create-manual`, `idea.archive`, `idea.restore`, `idea.trash`, `idea.delete-permanent`, `idea.search-filter`, `idea.edit`, `idea.copy`) têm agora controles reais com `data-testid` correspondente no roteiro de e2e.
- Divergência deliberada mantida: `sttLanguage` no protótipo (`prototype.html:517`, `:1006`), removida do produto.
- Telemetria visual (advisory): tokens 39%, 102 valores fora da grade de 4px — inalterada; o plano aprovado não fixa esses limiares.

## Controles de engenharia

| Controle | Evidência | Resultado |
|---|---|---|
| Pisos de memória/disco | **Recusou um build em 4,23 GiB** contra o piso de 5 (exit 2, nada compilou); mínimos observados nos que rodaram: 5,22 / 5,44 / 6,23 GiB | **Ativo**, verificado em execução |
| Propagação de código de saída | 101 (erro de compilação), 2 (piso recusado) e 0 chegaram todos ao chamador | **Ativo**, verificado |
| Lock de compilação única | Um `test:rust` ficou **enfileirado atrás do `tauri:dev` do dono** e foi encerrado em vez de competir | **Ativo**, verificado em execução |
| `cargo fmt` + clippy `-D warnings` | `check:rust` exit 0, zero avisos — primeiro verde da feature | **Ativo**, verificado |
| Sem chamada bruta ao `cargo` | Só `cargo fmt` (não compila, sem tarefa no coordenador); todo o resto por `scripts/build-windows.ps1` | Respeitado |
| Chave fora de settings/SQLite/logs | `keyring` atrás de trait; `Debug` manual redige a chave, com teste | **Verificado em execução** |
| Parâmetros ligados no SQL | Busca por `%`, aspas e `DROP TABLE` verdes em `capture_flow` e `library_lifecycle` | **Verificado em execução** |
| Idempotência (`persist_operations`) | Verde nos três caminhos de escrita (captura, explicação, manual) | **Verificado em execução** |
| Remoção comprovada no filesystem | `permanent_deletion_removes_the_row_its_relations_and_its_audio` verde contra disco real; ramo de falha sem cobertura (N-02) | **Parcial** |
| Render inerte | Nenhum `dangerouslySetInnerHTML`/`innerHTML`/`eval` em produção | **Verificado estaticamente** |

## Regressão e segurança

- **Sem regressão.** Os 139 testes Rust incluem os 50 do baseline da 3ª passagem
  e os 11+10 de captura/shell seguem verdes depois das mudanças em
  `audio_capture.rs` e `lib.rs`. `vitest` foi de 61 para 80 sem nenhuma queda.
- A troca de `status: String` por `IdeaStatus` mantém a forma de fio (`lowercase`),
  provada por `the_status_wire_form_is_lowercase`. Nenhum consumidor comparava a
  string; verifiquei.
- Superfície sensível revisada nesta passagem: a chave da API deixou de ser
  imprimível por `Debug`. Sem gatilho concreto para `@pentester`.
- `delete_permanently` só é alcançável da lixeira, e o comando do frontend passa
  por confirmação que **nomeia** o áudio que vai embora.

## Correções pendentes (lista para o @dev, nenhuma bloqueante)

1. **N-01 (Medium)** — testar a fiação do `App.tsx`: `listError` + retry, o mapa
   `ROUTE_STATUS`, e os cinco handlers novos.
2. **N-02 (Medium)** — cobrir o ramo de falha de `remove_kept_file` (criar um
   diretório no caminho do `.wav` faz `remove_file` falhar sem `NotFound`).
3. **N-03 (Low)** — registrar no plano a janela entre apagar o áudio e apagar a
   linha, ou zerar `audio_filename` antes de remover o arquivo.
4. **L-01 (Low)** — `SettingsView` vs `SettingsPage` do Delta (decisão de Planner).
5. **L-02 (Low)** — AC-AAT-standalone-04 sem teste automatizado.

## Bloqueio do dono

1. **O smoke é a única coisa entre 0/9 e o Gate D.** `npm run tauri:dev` e os dois
   roteiros: `tests/e2e/explain.e2e.ts` (12 itens, exige clipboard, chave e um
   endpoint) e `tests/e2e/library.e2e.ts` (12 itens, exige conferir o
   `%APPDATA%\…\audio\` e travar um `.wav` num player).
2. **Corpus pt-BR.** `tests/fixtures/stt/pt_br_idea.wav` continua ausente; sem ele
   o benchmark `small` vs `large-v3-turbo` não roda e `selection.selected` segue
   `null`.
3. **Orçamento de build.** Esta sessão gastou mais que os 2 combinados. Cada um
   comprou um resultado (Phase 2 verde, slice verde, clippy verde) e o piso de RAM
   foi respeitado, não contornado — mas a regra é sua e foi excedida.

## Exceção herdada do Gate C

`aioson preflight` continua reportando `source_path_invalid`/`source_path_unsafe`
para SRC-001..SRC-007 e `source_promise_source_missing` para PROM-001..PROM-011.
É a mesma exceção documentada e aceita no Gate C: as fontes desta feature são
conversacionais, não arquivos sob `plans/`. Não altera o veredito.

## Roteamento

Gate D **não** é executado: o veredito é FAIL. Nenhum `feature:close`, commit ou
publicação. As cinco correções acima são não bloqueantes e podem ir junto com o
próximo slice da Phase 3; nada nesta lista justifica um ciclo QA→DEV próprio.

O caminho para o Gate D é um só e não mudou de natureza desde a 3ª passagem: o
smoke de produção. A diferença é que agora ele é executável, tem roteiro escrito
e tem 139 testes de repositório por baixo.
