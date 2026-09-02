---
feature: aioson-audiotext
status: approved
source_prd: .aioson/context/prd-aioson-audiotext.md
source_briefing: .aioson/briefings/aioson-audiotext/briefings.md
sheldon_review: required
prototype: .aioson/briefings/aioson-audiotext/prototype.html
prototype_status: current
prototype_feature: aioson-audiotext
---

# Implementation Plan — aioson-audiotext

## Objective

Evoluir o aplicativo Windows 11 standalone já executável para que, após revisar a transcrição, o usuário possa inserir explicitamente o texto no campo externo que tinha foco, mantendo Copy/Save e um fallback seguro pelo clipboard.

## Repository evidence

- Production entry point: o executável Tauri 2 já parte de `src-tauri/src/main.rs`/`src-tauri/src/lib.rs`, monta a UI React em `src/main.tsx` e só é compilado pelos comandos protegidos de `package.json` que delegam a `scripts/build-windows.ps1`.
- Current repository boundary: tray, hotkeys globais, captura, STT, clipboard, biblioteca, Settings, bundle NSIS e testes já existem. `src-tauri/src/desktop.rs` hoje traz a janela principal ao primeiro plano antes de iniciar a captura, `src-tauri/src/quick_flow.rs` projeta o resultado e `src/features/capture/CaptureOverlay.tsx` oferece Copy/Save; não existe ainda captura/validação do alvo externo nem comando de inserção.
- Existing product evidence: `.aioson/briefings/aioson-audiotext/prototype.html` e seu manifesto current são o contrato visual/interacional. Os arquivos de captura/STT/TTS do AIOSON Play foram inspecionados apenas como evidência análoga; pertencem a outro produto, não serão importados como dependência e não provam pt-BR.
- Authority completeness: PROM-001–PROM-013 foram examinados; PROM-006 é o único item deferred. Os nove `CAP-AAT-*` são required, os ACs — incluindo AC-AAT-capture-07/08 adicionados pela autorização de 2026-08-15 — são cobertos uma única vez, o Sheldon review está PASS/current e o protótipo passou em 41/41 interações.
- Toolchain inspected: Windows 11 Pro `10.0.26200`; `rustc 1.95.0`; `cargo 1.95.0`; Node `23.1.0`; npm `10.9.0`; nenhum `cargo-tauri` global. A CLI Tauri será dependência local e fixada no lockfile.
- Reference hardware: Intel Core i7-10700F, 8 cores/16 processadores lógicos, 15,9 GiB de RAM e 59,6 GiB livres na unidade C na inspeção. Havia 7,8 GiB de RAM livre; esse dado justifica o coordenador de build conservador, mas o benchmark de produto deverá registrar novamente RAM, disco e energia no momento do teste.
- Test runner: Vitest para comportamento de UI, testes Rust/SQLx para domínio e boundaries, e WebdriverIO com o serviço Tauri para dirigir o aplicativo Windows real. Todos os comandos que possam compilar passam pelo coordenador de recursos; preview web isolado não vale como evidência de hotkey, tray, áudio, clipboard, keyring, filesystem ou installer.

## Technical path

- Shell/UI: Tauri 2 com React 19, TypeScript e Vite, CSS próprio baseado no protótipo e sem Tailwind, router ou store global no V1. A UI envia intenções tipadas e renderiza projeções; gravação, clipboard, persistência, rede, segredos, modelos, backup e playback pertencem ao Rust. Tray, instância única, atalhos globais e clipboard usam as extensões oficiais do Tauri, com `single-instance` registrado primeiro. Referências: [global shortcut](https://v2.tauri.app/plugin/global-shortcut/), [clipboard](https://v2.tauri.app/plugin/clipboard/) e [single instance](https://v2.tauri.app/plugin/single-instance/).
- Rust boundary: um `AppState` único contém `QuickFlowCoordinator`, pool SQLite, model store, settings e providers. Comandos Tauri aceitam DTOs pequenos, validam tipo/limite novamente no Rust e retornam erros tipados. O frontend não recebe capability de filesystem, shell ou clipboard direto; não haverá plugin shell.
- Inserção Windows: `src-tauri/src/text_insertion.rs` captura antes do foco da janela AudioText apenas identificadores efêmeros do HWND superior, controle focado e PID, confirma que o alvo continua sendo o mesmo campo editável, habilitado e não secreto, compara o nível de integridade e só então restaura foco e envia um único `Ctrl+V`. O texto é escrito no clipboard antes de qualquer troca de foco; falha, alvo substituído, campo de senha, UIPI ou negação do Windows mantêm o overlay recuperável e nunca redirecionam a colagem. A ponte expõe somente `canInsert`, sem título, conteúdo, path ou identificador nativo.
- Audio/STT: `cpal` captura PCM em memória, `hound` materializa um WAV temporário somente durante transcrição/retry e o processo Rust chama o `whisper-cli` com argumentos estruturados, timeout, cancelamento e working directory controlado. A implementação fixa binário Windows CPU x64, checksum e licença a partir de uma release oficial atual do [whisper.cpp](https://github.com/ggml-org/whisper.cpp/releases); não copia o pin legado do Play. Dentro da Phase 1, um corpus pt-BR escolhe a menor variante entre `small` quantizada e `large-v3-turbo` quantizada que cumpra inteligibilidade e p95; só a selecionada permanece no manifest de produção.
- Storage: SQLx + SQLite em app-data, migration embutida e acesso somente pelo Rust. IDs são UUIDs; datas são UTC; texto original, texto final e derivado permanecem campos/relacionamentos distintos. Operações críticas usam transação, escrita de arquivo em staging, flush e promoção atômica; constraints e parâmetros SQL preservam valores literais.
- LLM: um único adapter OpenAI-compatible de chat completions usa base endpoint/modelo configurados, instrução fixa, nenhuma tool/function e resposta limitada. `reqwest` usa TLS do sistema/rustls, timeout e redirects desativados ou revalidados um a um; HTTPS é permitido e HTTP apenas para loopback. Como o destino é explicitamente configurado e consentido pelo usuário, endpoints HTTPS privados continuam possíveis. Respostas aparecem exclusivamente como text nodes React, sem `dangerouslySetInnerHTML`, link automático ou execução.
- Secrets/consent: a credencial fica no Windows Credential Manager via `keyring`; a UI consulta somente presença. Trusted mode é persistido sem conteúdo, vinculado a provider + endpoint normalizado + modelo e invalidado por qualquer alteração. O primeiro envio externo mostra snapshot, destino e efeito limitado de Cancel.
- TTS: o boundary Rust `TtsProvider` começa com um adapter Kokoro-82M local, fixado a uma revisão auditada do projeto Rust candidato [VoiRS](https://github.com/cool-japan/voirs) e a assets versionados/checksummed. O corpus usa `lang_code='p'`, G2P `pt-br` e vozes pt-BR documentadas pelo [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M/blob/main/VOICES.md). Isso é candidato, não aprovação antecipada: licença/SBOM, instalação, CPU/RAM, p95 de 3 s, segmentação e audição do owner são gates. Se qualquer gate falhar, o mesmo boundary recebe exatamente um fallback externo rotulado e consentido; não ficam dois providers concorrentes no V1.
- Models: `ModelStore` baixa somente após consentimento, transmite para `.part`, limita bytes, verifica SHA-256 e somente então promove. Manifesto declara origem, versão, tamanho, checksum, licença e arquivos esperados; Install/Verify/Repair/Remove são a única forma de mutação.
- Distribution: bundle NSIS per-user, identifier estável `com.aioson.audiotext`, sem auto-updater no V1. Upgrade é uma nova instalação versionada; assinatura Authenticode é requisito externo para publicação, enquanto o instalador local sem assinatura serve somente para QA. App-data e backup ficam fora do diretório do programa.
- End-to-end: WebdriverIO usa o suporte recomendado pelo Tauri para conduzir o binário real no Windows; os testes deixam explícito quando exigem microfone, clipboard, keyring ou listening test. Referência: [Tauri WebDriver testing](https://v2.tauri.app/develop/tests/webdriver/).
- Build: `scripts/build-windows.ps1` é o único coordenador autorizado para dev, testes compilados e bundle. `package.json` expõe comandos amigáveis que chamam esse script; os scripts `*:inner` existem apenas para o processo filho já protegido. Não se executa `cargo tauri build`, `cargo test`, `cargo clippy` ou `vite build` diretamente durante a entrega.

## Binding authority trace

| Decision | Selected authority | Delivery | Preserved behavior |
|---|---|---|---|
| F1 | `library-core` | Phase 3 | Uma biblioteca única é o núcleo; workspace/board permanece deferred e não cria outro silo |
| F2 | `windows-first` | Phases 1 e 5 | Windows 11, tray, hotkeys, installer e smoke no app normal |
| F3 | `hybrid-local-first` | Phases 1, 2 e 4 | STT local, LLM configurável externa e Kokoro local sujeito a gate com um único fallback |
| F4 | `first-use-trusted-mode` | Phase 2 | Primeiro envio mostra snapshot/destino; trusted mode inicia direto, mas continua visível e reversível |
| F5 | `toggle-default` | Phase 1 | Atalho inicia gravação toggle e nunca captura silenciosamente |
| F6 | `discard-with-keep` | Phases 1 e 3 | Áudio é descartado por padrão; somente Keep por item o torna persistente |
| F7 | `accept-intent-first` | Phase 5 | Direção visual/interacional do protótipo é binding, com as cinco deviations aprovadas no PRD |
| F8 | `legacy-recommendation` | Phases 1 e 5 | Produto desktop com núcleo Rust, standalone e `play_integration: false` |

PROM-001–PROM-005 e PROM-007–PROM-013 entram nas fases abaixo por seus CAP/AC vinculados. PROM-006 permanece explicitamente fora do plano. Nenhuma recomendação pending ou referência histórica substitui o briefing, o PRD, o report aplicado ou o protótipo current.

## Engineering Controls

| Concern | Evidence / trigger | Planned control | Verification | Recovery |
|---|---|---|---|---|
| Standalone versus Play | F2/F8, AC-standalone-01 e `manifest.json` já marcado `play_integration: false` | Reutilizar o manifesto apenas como metadata; não adicionar `PORT`, API, auth SDK, ProductBridge ou env `VITE_AIOSON_*`; todo comportamento real fica no executável Tauri | App instalado com Play fechado e rede desligada; busca por contratos Play no código | Remover qualquer integração indevida sem migrar dados; runtime e storage não dependem do Play |
| Build sem esgotar memória | Restrição explícita do owner; máquina atual tem 15,9 GiB e apenas 7,8 GiB livres na inspeção; Rust/Tauri/ONNX podem compilar pesado | `.cargo/config.toml` limita globalmente a no máximo 2 jobs. O coordenador usa mutex local para uma única compilação, recusa iniciar abaixo de 5 GiB livres ou 12 GiB de disco, escolhe 1 job abaixo de 8 GiB e no máximo 2 acima, fixa Node heap em 1536 MiB, usa prioridade abaixo do normal quando suportado e mede RAM a cada 2 s. Se RAM livre ficar abaixo de 2,5 GiB em três amostras, encerra somente sua árvore de processos. `-DryRun` mostra decisões sem compilar | `npm run build:dry-run`; teste de duas invocações; simulação de RAM/disco insuficiente; build real monitorado via `npm run build:desktop`; confirmar ausência de compiladores paralelos fora da árvore | Falhar com instrução para fechar apps/repetir; liberar mutex em `finally`; preservar último installer promovido e dados. Não reduzir os pisos nem usar comando bruto para “fazer passar” |
| Instância única, concorrência e idempotência | AC-standalone-04 e AC-experience-07 proíbem trays, jobs, ideias ou clipboard duplicados | Registrar single-instance antes de tray/plugins; `QuickFlowCoordinator` serializa Idle/Capturing/Transcribing/Explaining/Speaking/Saving; requests repetidos focam o job e cada persistência usa operation ID/idempotency key | Testes Rust de transição e duas inicializações; E2E com os dois atalhos, duplo Save e duplo Copy & Save | Cancelar somente o job dono, desfazer registro parcial e retornar ao último estado íntegro; nunca iniciar fluxo concorrente como fallback |
| Captura e subprocesso STT | Microfone, duração, modelo e sidecar são boundaries não confiáveis; limite de cinco minutos | Enumerar device por ID, limitar frames/duração/bytes, manter PCM/WAV em diretório gerenciado, chamar executável/args fixos sem shell, limitar stdout/stderr, timeout e kill da árvore filha, validar UTF-8/tamanho de saída | Testes com device perdido, silêncio, limite, modelo ausente/corrompido, timeout e output inválido; smoke com microfone real | Preservar áudio temporário apenas enquanto Retry está visível; Discard/close/Exit removem; nunca apresentar item parcial como salvo |
| Foco externo, UIPI e idempotência da inserção | AC-AAT-capture-07/08 e as restrições documentadas de `SetForegroundWindow`/`SendInput`: foco pode ser negado e input não atravessa integridade superior | Capturar alvo antes de focar o AudioText; guardar somente HWND/PID/controle efêmeros; validar existência, PID, controle editável/não senha e integridade; escrever clipboard primeiro; serializar uma inserção pendente; confirmar foreground antes de um único `Ctrl+V`; nunca enviar Enter | Vitest do botão/duplo clique; testes Rust de target ausente, substituído, senha, integridade e operação pendente; `npm run test:e2e:desktop -- --spec tests/e2e/capture.e2e.ts`; smoke em Notepad, navegador, app elevado e campo de senha | Se clipboard falhar, não trocar foco; se validação/foco/input falhar, refocar AudioText, manter resultado editável e informar que o texto já está copiado; limpar metadados no reset/sucesso |
| Clipboard, prompt injection e resposta externa | AC-explain-01–06; fonte e resposta são conteúdo não confiável | Ler um snapshot por gesto via Rust; validar 1–20.000 chars antes de rede; envelopar como dado em instrução fixa; tools ausentes; limitar resposta a 100.000; renderizar texto inerte | Testes adversariais de clipboard/resposta, assert de zero chamadas para input inválido e inspeção DOM sem HTML executável | Cancel/retry mantém fonte; resposta inválida não é salva; Copy/Save anteriores permanecem utilizáveis |
| URL, redirect e destino | Endpoint/modelo configurável e HTTP loopback são autorização restrita | Parse canônico sem credencial/fragmento, HTTPS ou HTTP loopback, limites de 500/200, redirect manual com a mesma política e máximo fixo; destino efetivo aparece no consentimento | Matriz URL IPv4/IPv6/localhost/HTTPS, redirect permitido/barrado, timeout e mudança de endpoint/modelo | Bloquear antes do envio e abrir Settings; alteração invalida trusted mode e não reaproveita request anterior |
| Credenciais e confiança | AC-providers-02 e F4 | Keyring somente; valores nunca retornam à UI/SQLite/backup/log. Trusted mode usa fingerprint de destino e é revogável | Integração Windows Credential Manager, secret scan de DB/backup/log e testes de create/replace/revoke | Revogar entrada/fingerprint, manter provider “não pronto” e preservar biblioteca local |
| Supply chain e modelos | Downloads grandes de Whisper/Kokoro e execução nativa | Manifestos versionados com URL allowlisted, tamanho, SHA-256 e licença; download `.part`, verificação antes de rename, permissões restritas e executável invocado por path canônico | Checksum correto/incorreto, truncamento, sem espaço, repair/remove, SBOM e `cargo tree` pelo coordenador | Apagar somente `.part`/asset inválido; manter versão anterior verificada e marcar provider degradado |
| SQLite, lifecycle e backup | Save/Copy & Save/archive/delete/restore não podem produzir estado parcial; pacote é hostil | WAL, foreign keys, migrations embutidas, parâmetros SQL, staging e transação. ZIP usa nomes relativos allowlisted, limites por arquivo/total/contagem, magic/version; restore valida tudo antes e aplica regras de ID em uma transação | Fault injection + restart; round-trip vazio/existente; zip traversal/bomb/corrupção/conflito/sem espaço; comparação do estado anterior | Rollback DB, remover staging e relatar conflitos; nunca sobrescrever ID divergente nem escrever fora do app-data |
| Retenção, exclusão e observabilidade | F6, AC-data-01/02/06 e AC-speak-05 | Áudio de voz fica temporário até Keep; remoção física antecede confirmação. Áudio TTS sempre temporário e separado. Logs são eventos allowlisted com códigos, durações e tamanhos agregados, sem paths ou conteúdo | Scan de filesystem/backup/log após happy/error/restart; reprodução do áudio Keep e lifecycle do player TTS | Se remoção falhar, preservar texto/registro e exibir recuperação; scrub de logs nunca tenta copiar conteúdo para diagnóstico |
| Kokoro pt-BR e fallback | PROM-011/AC-speak-03; evidência do Play é somente en-US | Gate obrigatório com corpus fixo, três vozes candidatas documentadas, números/negações/termos técnicos, p95/RAM, licença e listening test do owner. Só depois o manifest marca ready. Falha seleciona exatamente um fallback externo pelo mesmo adapter e repete consentimento/testes | `tts_pt_br_gate` ignorado por padrão e executado explicitamente; relatório de benchmark + aceite de audição; matriz offline/falha parcial | Manter explicação textual íntegra, TTS “não pronto” e Copy/Save; nenhuma troca silenciosa ou dois providers ativos |
| Accessibility, fidelity e budgets | Protótipo current, AC-experience-01–07 e metas de 250 ms/15 s/3 s | HTML semântico, foco/trap/restauração, `aria-live`, texto/forma além de cor, reduced motion, assets locais, layouts manifesto, workers canceláveis e medições no caminho normal | Vitest + E2E real de teclado/resize/reduced motion; strict prototype check; 30 amostras warm e relatório do perfil | Bloquear release se ação Core sumir, foco se perder ou p95 falhar; qualquer relaxamento material volta ao owner |
| Code health e boundaries | Greenfield amplo e referências externas monolíticas não são modelo de composição | Features React e módulos Rust coesos, DTOs compartilhados, provider traits estreitos e storage separado por responsabilidade; revisar split ao ultrapassar aproximadamente 350 linhas de componente ou 500 de módulo | lint/clippy, revisão de dependências/ciclos e contagem de linhas no fim de cada fase | Dividir por responsabilidade sem criar abstração genérica antecipada; preservar APIs testadas |
| Installer e atualização | AC-standalone-01; ausência de updater/canal/certificado | NSIS per-user, identifier estável, dados fora do install dir, sem updater. Build promove artefato para `artifacts/windows/<version>` somente após sucesso e verificação | instalação limpa, nova versão sobre anterior, uninstall e relaunch; bundle verificado pelo script protegido | Manter último bundle promovido; upgrade falho não apaga app-data; publicação aguarda assinatura/canal |

Auth, tenant, ownership/IDOR e rate limit de autenticação são não aplicáveis: o V1 é local, single-user e não expõe serviço servidor. Isso não elimina validação de input, consentimento por destino, timeout ou limites de recursos nos clients externos.

## Implementation Delta

Todos os paths são relativos à raiz `C:\dev\playapps\aioson-audiotext`. O delta foi reconciliado com a implementação existente em 2026-08-15; não há paths `retire`.

| CAP | Action | Existing evidence | Exact paths | Required change |
|---|---|---|---|---|
| CAP-AAT-standalone | reuse | Protótipo current define tray/launcher/Settings; manifesto já preserva slug e independência do Play | .aioson/briefings/aioson-audiotext/prototype.html<br>manifest.json | Reproduzir interações binding e manter o manifesto como metadata, sem aplicar contrato Play |
| CAP-AAT-standalone | modify | Ignore atual não cobre toolchains, modelos, DB, áudio temporário ou bundles | .gitignore | Ignorar somente outputs/dependências/dados locais (`node_modules`, `dist`, `target`, `artifacts`, DB/log/model/temp), preservando código, migrations, manifests e lockfiles |
| CAP-AAT-standalone | modify | Shell, runtime, build protegido, tray, hotkey, bridge, installer e testes existem nos paths inspecionados | .cargo/config.toml<br>README.md<br>THIRD_PARTY_NOTICES.md<br>package.json<br>package-lock.json<br>index.html<br>tsconfig.json<br>vite.config.ts<br>vitest.config.ts<br>vitest.setup.ts<br>wdio.conf.ts<br>src/main.tsx<br>src/App.tsx<br>src/App.test.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/components/AppShell.tsx<br>src/styles/tokens.css<br>src/styles/app.css<br>src/assets/app-icon.svg<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/build.rs<br>src-tauri/tauri.conf.json<br>src-tauri/capabilities/default.json<br>src-tauri/icons/icon.ico<br>src-tauri/icons/tray-icon.png<br>src-tauri/src/main.rs<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/error.rs<br>src-tauri/src/desktop.rs<br>src-tauri/src/quick_flow.rs<br>src-tauri/tests/desktop_shell.rs<br>tests/e2e/desktop-shell.e2e.ts<br>scripts/build-windows.ps1<br>scripts/verify-windows-bundle.ps1 | Criar Tauri residente, instância única, tray, atalhos transacionais, shell React já legível, bridge tipado, NSIS e coordenador obrigatório de build/memória |
| CAP-AAT-capture | reuse | Protótipo current fixa captura toggle, processamento, resultado e ações | .aioson/briefings/aioson-audiotext/prototype.html | Levar os estados binding ao app normal; remover timers/dados mock |
| CAP-AAT-capture | modify | Áudio, STT, resultado editável, clipboard, persistência e testes já existem; falta a inserção explícita no alvo externo | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/capture/CaptureOverlay.tsx<br>src/features/capture/useCapture.ts<br>src/features/capture/CaptureOverlay.test.tsx<br>src/features/library/IdeaDetail.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/desktop.rs<br>src-tauri/src/state.rs<br>src-tauri/src/quick_flow.rs<br>src-tauri/src/audio_capture.rs<br>src-tauri/src/model_store.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/stt.rs<br>src-tauri/src/storage/mod.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/migrations/0001_initial.sql<br>src-tauri/resources/providers/whisper.json<br>src-tauri/tests/capture_flow.rs<br>tests/e2e/capture.e2e.ts | Entregar microfone → PCM/WAV temporário → Whisper pt-BR → bruto/final editável → Copy/Save/Copy & Save/Retry/Discard e Inserir explícito, idempotente, sem Enter, com fallback de clipboard e alvo efêmero validado |
| CAP-AAT-capture | modify | `src-tauri/src/text_insertion.rs` agora encapsula captura, validação e colagem no alvo Win32 externo | src-tauri/src/text_insertion.rs | Manter o boundary Windows isolado para alvo efêmero, UI Automation, integridade, restauração de foco e um único Ctrl+V |
| CAP-AAT-library | reuse | Protótipo current fixa biblioteca, detalhe, arquivo, lixeira e criação manual | .aioson/briefings/aioson-audiotext/prototype.html | Usar hierarquia/proveniência binding e substituir seed por dados SQLite |
| CAP-AAT-library | modify | Entidade, queries, lifecycle e UI real existem nos paths inspecionados | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/components/AppShell.tsx<br>src/features/library/LibraryWorkspace.tsx<br>src/features/library/IdeaDetail.tsx<br>src/features/library/LibraryWorkspace.test.tsx<br>src-tauri/src/lib.rs<br>src-tauri/src/storage/mod.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/migrations/0001_initial.sql<br>src-tauri/tests/library_lifecycle.rs<br>tests/e2e/library.e2e.ts | Entregar entradas voz/clipboard/manual, título local, detalhe/proveniência, edição, archive/trash/restore/delete e todos os estados recuperáveis |
| CAP-AAT-organize | reuse | Protótipo current fixa busca/filtros, coleções, tags e sugestões rotuladas | .aioson/briefings/aioson-audiotext/prototype.html | Preservar organização opt-in sem board ou automação opaca |
| CAP-AAT-organize | modify | Consultas, lifecycle de coleção/tag e sugestão reversível existem nos paths inspecionados | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/library/LibraryWorkspace.tsx<br>src/features/library/IdeaDetail.tsx<br>src/features/organize/Organization.tsx<br>src/features/organize/Organization.test.tsx<br>src-tauri/src/lib.rs<br>src-tauri/src/suggestions.rs<br>src-tauri/src/providers/llm.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/src/storage/search.rs<br>src-tauri/tests/organization.rs<br>tests/e2e/organize.e2e.ts | Entregar busca literal combinada, filtros, coleção arquivável, tags por item e sugestões LLM explicitamente aceitas/rejeitadas |
| CAP-AAT-explain | reuse | Protótipo current fixa preview/consentimento, trusted mode, geração, fonte e resultado separados | .aioson/briefings/aioson-audiotext/prototype.html | Preservar fluxo F4 e trocar simulação por snapshot/HTTP reais |
| CAP-AAT-explain | modify | Clipboard Rust, consentimento, keyring, LLM e recuperação existem nos paths inspecionados | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/explain/ExplainOverlay.tsx<br>src/features/explain/useExplain.ts<br>src/features/explain/ExplainOverlay.test.tsx<br>src/features/settings/SettingsPage.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/quick_flow.rs<br>src-tauri/src/explain.rs<br>src-tauri/src/settings.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/llm.rs<br>src-tauri/src/providers/secrets.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/tests/llm_boundary.rs<br>tests/e2e/explain.e2e.ts | Entregar snapshot único validado, configuração LLM mínima, consentimento/trusted mode por destino, request sem tools, resposta inerte e Regenerate/Copy/Save/retry |
| CAP-AAT-speak | reuse | Protótipo current fixa player e separação entre explicação e áudio | .aioson/briefings/aioson-audiotext/prototype.html | Preservar Play/Pause/Stop e completar estados de áudio real |
| CAP-AAT-speak | modify | Boundary, segmentação e gate existem; o motor pt-BR continua condicionado ao listening gate registrado | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/explain/ExplainOverlay.tsx<br>src/features/speak/AudioPlayer.tsx<br>src/features/speak/AudioPlayer.test.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/model_store.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/tts.rs<br>src-tauri/resources/providers/tts.json<br>src-tauri/tests/tts_playback.rs<br>src-tauri/tests/tts_pt_br_gate.rs<br>tests/fixtures/tts/pt_br_corpus.json<br>tests/e2e/speak.e2e.ts | Implementar boundary único, candidato Kokoro Rust, chunking ordenado, áudio temporário, player controlável e fallback externo somente após reprovação documentada |
| CAP-AAT-providers | reuse | Protótipo current fixa Settings, Test/Manage, estado, destino e progresso | .aioson/briefings/aioson-audiotext/prototype.html | Preservar disclosure e não usar conteúdo real nos testes de provider |
| CAP-AAT-providers | modify | Settings persistidas, keyring e gestão de modelo existem nos paths inspecionados | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/components/AppShell.tsx<br>src/features/settings/SettingsPage.tsx<br>src/features/settings/SettingsPage.test.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/settings.rs<br>src-tauri/src/model_store.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/stt.rs<br>src-tauri/src/providers/llm.rs<br>src-tauri/src/providers/tts.rs<br>src-tauri/src/providers/secrets.rs<br>src-tauri/resources/providers/whisper.json<br>src-tauri/resources/providers/tts.json<br>src-tauri/tests/provider_management.rs<br>tests/e2e/providers.e2e.ts | Entregar status/destino/modelo/voz/idioma/erro, keyring, amostra fixa, Install/Verify/Repair/Remove e degradação independente do Play |
| CAP-AAT-data | reuse | Protótipo current fixa Keep, privacidade e Export; PRD aprova Restore e player da fonte | .aioson/briefings/aioson-audiotext/prototype.html | Aplicar as deviations de Keep/Restore/player sem retenção global |
| CAP-AAT-data | modify | Lifecycle de arquivo, observabilidade, backup e controles transacionais existem nos paths inspecionados | src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/library/IdeaDetail.tsx<br>src/features/settings/SettingsPage.tsx<br>src/features/settings/DataSettings.tsx<br>src/features/settings/DataSettings.test.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/storage/mod.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/src/storage/audio.rs<br>src-tauri/src/storage/transactions.rs<br>src-tauri/src/storage/backup.rs<br>src-tauri/src/observability.rs<br>src-tauri/migrations/0001_initial.sql<br>src-tauri/tests/backup_restore.rs<br>src-tauri/tests/data_safety.rs<br>tests/e2e/data.e2e.ts | Entregar Keep opt-in, remoção comprovada, Settings de dados, logs allowlisted, Export legível/versionado e Restore validado/atômico com conflitos não destrutivos |
| CAP-AAT-experience | reuse | Protótipo e manifesto current são o contrato binding; identity extraída não existe | .aioson/briefings/aioson-audiotext/prototype.html<br>.aioson/briefings/aioson-audiotext/prototype-manifest.md | Comparar todas as superfícies/interações e aplicar exatamente as deviations registradas |
| CAP-AAT-experience | modify | Sistema visual, feedback, E2E e benchmark existem nos paths inspecionados | src/App.tsx<br>src/components/AppShell.tsx<br>src/components/SystemFeedback.tsx<br>src/features/capture/CaptureOverlay.tsx<br>src/features/explain/ExplainOverlay.tsx<br>src/features/library/LibraryWorkspace.tsx<br>src/features/library/IdeaDetail.tsx<br>src/features/organize/Organization.tsx<br>src/features/speak/AudioPlayer.tsx<br>src/features/settings/SettingsPage.tsx<br>src/features/settings/DataSettings.tsx<br>src/styles/tokens.css<br>src/styles/app.css<br>src/App.test.tsx<br>src-tauri/src/quick_flow.rs<br>src-tauri/src/observability.rs<br>tests/e2e/prototype-contract.e2e.ts<br>tests/e2e/accessibility.e2e.ts<br>tests/e2e/performance.e2e.ts<br>scripts/benchmark-windows.ps1 | Entregar fidelidade, estados reais, teclado/leitor/contraste, reduced motion, responsive, concorrência visível e budgets medidos no app normal |

## Capability Delivery Plan

| CAP | Phase | Files | Verification |
|---|---|---|---|
| CAP-AAT-standalone | 1 | .aioson/briefings/aioson-audiotext/prototype.html<br>manifest.json<br>.gitignore<br>.cargo/config.toml<br>README.md<br>THIRD_PARTY_NOTICES.md<br>package.json<br>package-lock.json<br>index.html<br>tsconfig.json<br>vite.config.ts<br>vitest.config.ts<br>vitest.setup.ts<br>wdio.conf.ts<br>src/main.tsx<br>src/App.tsx<br>src/App.test.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/components/AppShell.tsx<br>src/styles/tokens.css<br>src/styles/app.css<br>src/assets/app-icon.svg<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/build.rs<br>src-tauri/tauri.conf.json<br>src-tauri/capabilities/default.json<br>src-tauri/icons/icon.ico<br>src-tauri/icons/tray-icon.png<br>src-tauri/src/main.rs<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/error.rs<br>src-tauri/src/desktop.rs<br>src-tauri/src/quick_flow.rs<br>src-tauri/tests/desktop_shell.rs<br>tests/e2e/desktop-shell.e2e.ts<br>scripts/build-windows.ps1<br>scripts/verify-windows-bundle.ps1 | `npm run build:dry-run`; `npm test -- src/App.test.tsx`; `npm run test:rust -- --test desktop_shell`; `npm run test:e2e:desktop -- --spec tests/e2e/desktop-shell.e2e.ts`; tray/hotkeys/segunda abertura no Tauri real |
| CAP-AAT-capture | 1 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/capture/CaptureOverlay.tsx<br>src/features/capture/useCapture.ts<br>src/features/capture/CaptureOverlay.test.tsx<br>src/features/library/IdeaDetail.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/desktop.rs<br>src-tauri/src/text_insertion.rs<br>src-tauri/src/state.rs<br>src-tauri/src/quick_flow.rs<br>src-tauri/src/audio_capture.rs<br>src-tauri/src/model_store.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/stt.rs<br>src-tauri/src/storage/mod.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/migrations/0001_initial.sql<br>src-tauri/resources/providers/whisper.json<br>src-tauri/tests/capture_flow.rs<br>tests/e2e/capture.e2e.ts | `npm test -- src/features/capture/CaptureOverlay.test.tsx`; `npm run test:rust -- --test capture_flow`; `npm run test:e2e:desktop -- --spec tests/e2e/capture.e2e.ts`; microfone real no caminho Copy/Save/Copy & Save e smoke de Inserir em Notepad/navegador, app elevado e senha |
| CAP-AAT-explain | 2 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/explain/ExplainOverlay.tsx<br>src/features/explain/useExplain.ts<br>src/features/explain/ExplainOverlay.test.tsx<br>src/features/settings/SettingsPage.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/quick_flow.rs<br>src-tauri/src/explain.rs<br>src-tauri/src/settings.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/llm.rs<br>src-tauri/src/providers/secrets.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/tests/llm_boundary.rs<br>tests/e2e/explain.e2e.ts | `npm test -- src/features/explain/ExplainOverlay.test.tsx`; `npm run test:rust -- --test llm_boundary`; `npm run test:e2e:desktop -- --spec tests/e2e/explain.e2e.ts`; provider real configurado com consentimento/trusted mode |
| CAP-AAT-library | 3 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/components/AppShell.tsx<br>src/features/library/LibraryWorkspace.tsx<br>src/features/library/IdeaDetail.tsx<br>src/features/library/LibraryWorkspace.test.tsx<br>src-tauri/src/lib.rs<br>src-tauri/src/storage/mod.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/migrations/0001_initial.sql<br>src-tauri/tests/library_lifecycle.rs<br>tests/e2e/library.e2e.ts | `npm test -- src/features/library/LibraryWorkspace.test.tsx`; `npm run test:rust -- --test library_lifecycle`; `npm run test:e2e:desktop -- --spec tests/e2e/library.e2e.ts`; reload/archive/trash/restore/delete no app real |
| CAP-AAT-organize | 3 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/library/LibraryWorkspace.tsx<br>src/features/library/IdeaDetail.tsx<br>src/features/organize/Organization.tsx<br>src/features/organize/Organization.test.tsx<br>src-tauri/src/lib.rs<br>src-tauri/src/suggestions.rs<br>src-tauri/src/providers/llm.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/src/storage/search.rs<br>src-tauri/tests/organization.rs<br>tests/e2e/organize.e2e.ts | `npm test -- src/features/organize/Organization.test.tsx`; `npm run test:rust -- --test organization`; `npm run test:e2e:desktop -- --spec tests/e2e/organize.e2e.ts`; consulta Unicode/hostil e sugestões aceitas/rejeitadas |
| CAP-AAT-data | 3 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/library/IdeaDetail.tsx<br>src/features/settings/SettingsPage.tsx<br>src/features/settings/DataSettings.tsx<br>src/features/settings/DataSettings.test.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/storage/mod.rs<br>src-tauri/src/storage/library.rs<br>src-tauri/src/storage/audio.rs<br>src-tauri/src/storage/transactions.rs<br>src-tauri/src/storage/backup.rs<br>src-tauri/src/observability.rs<br>src-tauri/migrations/0001_initial.sql<br>src-tauri/tests/backup_restore.rs<br>src-tauri/tests/data_safety.rs<br>tests/e2e/data.e2e.ts | `npm test -- src/features/settings/DataSettings.test.tsx`; `npm run test:rust -- --test backup_restore --test data_safety`; `npm run test:e2e:desktop -- --spec tests/e2e/data.e2e.ts`; round-trip/hostile restore e inspeção de filesystem/log |
| CAP-AAT-speak | 4 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/features/explain/ExplainOverlay.tsx<br>src/features/speak/AudioPlayer.tsx<br>src/features/speak/AudioPlayer.test.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/model_store.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/tts.rs<br>src-tauri/resources/providers/tts.json<br>src-tauri/tests/tts_playback.rs<br>src-tauri/tests/tts_pt_br_gate.rs<br>tests/fixtures/tts/pt_br_corpus.json<br>tests/e2e/speak.e2e.ts | `npm test -- src/features/speak/AudioPlayer.test.tsx`; `npm run test:rust -- --test tts_playback`; `npm run test:rust -- --test tts_pt_br_gate -- --ignored --nocapture`; E2E + listening test do owner |
| CAP-AAT-providers | 4 | .aioson/briefings/aioson-audiotext/prototype.html<br>src/App.tsx<br>src/lib/bridge.ts<br>src/lib/types.ts<br>src/components/AppShell.tsx<br>src/features/settings/SettingsPage.tsx<br>src/features/settings/SettingsPage.test.tsx<br>src-tauri/Cargo.toml<br>src-tauri/Cargo.lock<br>src-tauri/src/lib.rs<br>src-tauri/src/state.rs<br>src-tauri/src/settings.rs<br>src-tauri/src/model_store.rs<br>src-tauri/src/providers/mod.rs<br>src-tauri/src/providers/stt.rs<br>src-tauri/src/providers/llm.rs<br>src-tauri/src/providers/tts.rs<br>src-tauri/src/providers/secrets.rs<br>src-tauri/resources/providers/whisper.json<br>src-tauri/resources/providers/tts.json<br>src-tauri/tests/provider_management.rs<br>tests/e2e/providers.e2e.ts | `npm test -- src/features/settings/SettingsPage.test.tsx`; `npm run test:rust -- --test provider_management`; `npm run test:e2e:desktop -- --spec tests/e2e/providers.e2e.ts`; Test/Manage/keyring/download/degradação no app real |
| CAP-AAT-experience | 5 | .aioson/briefings/aioson-audiotext/prototype.html<br>.aioson/briefings/aioson-audiotext/prototype-manifest.md<br>src/App.tsx<br>src/components/AppShell.tsx<br>src/components/SystemFeedback.tsx<br>src/features/capture/CaptureOverlay.tsx<br>src/features/explain/ExplainOverlay.tsx<br>src/features/library/LibraryWorkspace.tsx<br>src/features/library/IdeaDetail.tsx<br>src/features/organize/Organization.tsx<br>src/features/speak/AudioPlayer.tsx<br>src/features/settings/SettingsPage.tsx<br>src/features/settings/DataSettings.tsx<br>src/styles/tokens.css<br>src/styles/app.css<br>src/App.test.tsx<br>src-tauri/src/quick_flow.rs<br>src-tauri/src/observability.rs<br>tests/e2e/prototype-contract.e2e.ts<br>tests/e2e/accessibility.e2e.ts<br>tests/e2e/performance.e2e.ts<br>scripts/benchmark-windows.ps1 | `npm test`; `npm run test:e2e:desktop`; `npm run benchmark:windows`; `aioson prototype:check . --feature=aioson-audiotext --strict`; app instalado em layouts manifesto |

## AC coverage

| Phase | Acceptance criteria delivered exactly here |
|---|---|
| 1 | AC-AAT-standalone-01, AC-AAT-standalone-02, AC-AAT-standalone-03, AC-AAT-standalone-04, AC-AAT-capture-01, AC-AAT-capture-02, AC-AAT-capture-03, AC-AAT-capture-04, AC-AAT-capture-05, AC-AAT-capture-06, AC-AAT-capture-07, AC-AAT-capture-08 |
| 2 | AC-AAT-explain-01, AC-AAT-explain-02, AC-AAT-explain-03, AC-AAT-explain-04, AC-AAT-explain-05, AC-AAT-explain-06 |
| 3 | AC-AAT-library-01, AC-AAT-library-02, AC-AAT-library-03, AC-AAT-library-04, AC-AAT-library-05, AC-AAT-organize-01, AC-AAT-organize-02, AC-AAT-organize-03, AC-AAT-organize-04, AC-AAT-organize-05, AC-AAT-data-01, AC-AAT-data-02, AC-AAT-data-03, AC-AAT-data-04, AC-AAT-data-05, AC-AAT-data-06 |
| 4 | AC-AAT-speak-01, AC-AAT-speak-02, AC-AAT-speak-03, AC-AAT-speak-04, AC-AAT-speak-05, AC-AAT-providers-01, AC-AAT-providers-02, AC-AAT-providers-03, AC-AAT-providers-04 |
| 5 | AC-AAT-experience-01, AC-AAT-experience-02, AC-AAT-experience-03, AC-AAT-experience-04, AC-AAT-experience-05, AC-AAT-experience-06, AC-AAT-experience-07 |

## Phase 1 — Tray/hotkey: voz até texto copiável ou salvo

- CAP/AC: CAP-AAT-standalone e CAP-AAT-capture; AC-AAT-standalone-01–04 e AC-AAT-capture-01–08; F2, F5, F6 e F8.
- User-visible outcome: `npm run tauri:dev` mantém uma instância no tray; `Ctrl+Alt+G` ou tray abre Recording real, Stop transcreve em pt-BR e apresenta bruto/final; Copy, Save, Copy & Save e Inserir são escolhas explícitas após revisão. Inserir cola uma vez no campo externo original quando ele ainda é válido; qualquer negação deixa o texto copiado e o resultado aberto.
- Implementation: preservar o coordenador, shell Tauri/React, `QuickFlowCoordinator`, captura `cpal`, STT e SQLite existentes. Antes de focar o AudioText, capturar o alvo Win32 externo; projetar somente `canInsert`; ao clicar Inserir, validar texto/alvo/integridade, escrever clipboard, serializar a operação, restaurar e confirmar o foreground, enviar um único `Ctrl+V` sem Enter e limpar o alvo apenas no sucesso/reset.
- Create/modify/reuse/retire: exatamente os paths de CAP-AAT-standalone e CAP-AAT-capture no Implementation Delta; nenhum retire.
- Verification: `npm ci`; `npm run build:dry-run`; `npm test -- src/App.test.tsx src/features/capture/CaptureOverlay.test.tsx`; `npm run test:rust -- --test desktop_shell --test capture_flow`; `npm run check:rust`; `npm run test:e2e:desktop -- --spec tests/e2e/desktop-shell.e2e.ts --spec tests/e2e/capture.e2e.ts`; `npm run tauri:dev`.
- Production-path smoke: tray e default/remap/conflito dos dois hotkeys; segunda abertura; microfone permitido/negado/perdido/silêncio; Cancel; limite de cinco minutos por relógio controlado; Stop/Retry/Discard; edição independente do bruto; Copy/Save/Copy & Save; lock/falha de escrita; Exit durante job; modelo ausente/corrompido; Inserir em Notepad e navegador; campo trocado/fechado; senha; app elevado; foco negado; duplo clique.
- Done when: somente um processo/tray/job existe, gravação nunca é silenciosa, Cancel/Discard/Exit não deixam áudio oculto, Copy & Save muda o clipboard somente depois de uma única ideia íntegra e Inserir nunca cola fora do alvo validado, nunca envia Enter, não duplica ativação e mantém fallback recuperável pelo clipboard.

## Phase 2 — Clipboard até explicação segura, copiável ou salva

- CAP/AC: CAP-AAT-explain; AC-AAT-explain-01–06; F3 e F4.
- User-visible outcome: `Ctrl+Alt+E` ou tray lê o clipboard uma vez, apresenta preview/destino no primeiro uso, gera uma explicação humana separada da fonte e permite Regenerate, Copy e Save. Trusted mode inicia direto sem esconder destino, estado ou Cancel.
- Implementation: adicionar snapshot Rust, settings/keyring, fingerprint de confiança, adapter LLM e policy de URL/redirect; delimitar fonte sob instrução fixa sem tools; persistir o derivado com provenance somente após sucesso e renderizar resposta como texto inerte.
- Create/modify/reuse/retire: exatamente os paths de CAP-AAT-explain no Implementation Delta; nenhum retire.
- Verification: `npm test -- src/features/explain/ExplainOverlay.test.tsx`; `npm run test:rust -- --test llm_boundary`; `npm run check:rust`; `npm run test:e2e:desktop -- --spec tests/e2e/explain.e2e.ts`; `npm run tauri:dev` com endpoint saudável e servidor de teste adversarial.
- Production-path smoke: clipboard vazio/não textual/20.001 chars; primeiro consentimento; trusted mode e sua revogação por endpoint/modelo/provider; Cancel depois do envio; prompt e resposta hostis; Regenerate/Copy/Save; key ausente; URL/redirect; timeout/rate limit/erro/resposta vazia ou grande; segundo hotkey durante captura e repetição durante explicação.
- Done when: input inválido causa zero rede, nenhuma fonte/resposta executa ação ou HTML, trusted mode nunca sobrevive a mudança de destino, falha preserva a fonte e Save mantém relação explícita sem derivado parcial.

#### Decisões tomadas na implementação da Phase 2 (2026-08-10)

Nenhuma altera CAP/AC; são escolhas de como cumprir o que já estava escrito.

1. **Revogação por fingerprint, não por flag.** O consentimento é gravado como
   `sha256(provedor|endpoint|modelo)` com prefixo de comprimento por campo. Ele
   deixa de valer sozinho quando qualquer um dos três muda — ninguém precisa
   lembrar de limpar `trustedMode`. `trusted()` é sempre `trusted_mode &&
   consent_granted()`, então uma flag velha contra um destino novo não dispensa
   a pré-visualização.
2. **Redirect é same-origin, não "ainda válido".** A política de URL aceita
   HTTPS em qualquer host, então "o redirect precisa passar na política" não
   impediria um provedor de mandar o texto — e a chave — para outro host. A
   regra implementada é esquema + host + porta idênticos ao endpoint
   configurado, com teto de 3 saltos.
3. **A resposta hostil não é higienizada no Rust.** O texto do provedor é
   persistido e devolvido literalmente; a inércia é do renderizador (React
   escapa por padrão, nada usa `dangerouslySetInnerHTML`). Higienizar no Rust
   mudaria silenciosamente o texto do usuário e ainda deixaria o renderizador
   sem prova.
4. **Delimitador selado.** `seal_source` remove ocorrências dos marcadores no
   texto do usuário antes de montar o corpo. Sem isso o delimitador valeria
   exatamente tanto quanto o conteúdo que ele deveria conter.
5. **Trusted mode não pode ser armado em Configurações antes do primeiro envio
   autorizado.** O Rust recusa com `consent_required`. Dispensar a
   pré-visualização é uma decisão sobre um destino específico e vem depois de
   tê-lo visto ao menos uma vez.
6. **Geração numerada.** Cada envio carrega um `generation`; um cancelamento ou
   um Regenerate incrementa. Uma resposta atrasada de requisição abandonada é
   descartada em vez de repintar a janela.
7. **Provenance em coluna, não em tabela nova.** `generated_by`/`generated_at`
   na própria linha da ideia. A relação com a fonte já existe: `source_text`
   guarda o snapshot do clipboard e `final_text` a explicação, no mesmo registro.
8. **`AppSettings` deixou de ser o DTO da janela.** O snapshot passa
   `SettingsProjection` (atalhos, microfone, tema) e `LlmStatus` separado. O
   fingerprint de consentimento e o endpoint bruto não precisam atravessar a
   ponte como parte de "configurações".
9. **Divergência de path aberta, não resolvida.** O Implementation Delta nomeia
   `src/features/settings/SettingsPage.tsx` (em CAP-AAT-explain, -providers,
   -data e -experience); o painel foi entregue em
   `src/features/settings/SettingsView.tsx`. É só o nome do arquivo — o
   comportamento e o componente são os mesmos. Enquanto persistir, `aioson
   preflight` reporta `capability_delivery_files_missing` para quatro capacidades
   por um motivo que não é de produto. **Decisão de Planner:** renomear o arquivo
   (3 referências: `App.tsx:8`, `App.tsx:234`, o próprio módulo) ou corrigir o
   Delta. Registrado por @dev em 2026-08-10 a pedido do QA (L-01); não alterado
   unilateralmente.

## Phase 3 — Biblioteca pesquisável, recuperável e exportável

- CAP/AC: CAP-AAT-library, CAP-AAT-organize e CAP-AAT-data; AC-AAT-library-01–05, AC-AAT-organize-01–05 e AC-AAT-data-01–06; F1 e F6.
- User-visible outcome: voz, explicação e entrada manual aparecem numa biblioteca local única; detalhe edita/copia/prova origem, coleções e tags organizam sem esconder itens, archive/lixeira/restore/delete são recuperáveis e Settings exporta/restaura um pacote legível. Ideia de voz com Keep reproduz sua fonte original.
- Implementation: completar repositories/queries e todos os estados da biblioteca; usar busca SQL parametrizada com escape literal; entregar lifecycle de coleção/tag e sugestões opt-in pelo adapter existente; separar arquivo de áudio Keep do áudio TTS; criar formato ZIP versionado, staging, validação integral e merge transacional.
- Create/modify/reuse/retire: exatamente os paths de CAP-AAT-library, CAP-AAT-organize e CAP-AAT-data no Implementation Delta; nenhum retire.
- Verification: `npm test -- src/features/library/LibraryWorkspace.test.tsx src/features/organize/Organization.test.tsx src/features/settings/DataSettings.test.tsx`; `npm run test:rust -- --test library_lifecycle --test organization --test backup_restore --test data_safety`; `npm run check:rust`; `npm run test:e2e:desktop -- --spec tests/e2e/library.e2e.ts --spec tests/e2e/organize.e2e.ts --spec tests/e2e/data.e2e.ts`; `npm run tauri:dev`.
- Production-path smoke: três origens e títulos fallback; reload; valores limite/Unicode; busca/filtros combinados/hostis; coleção duplicate/archive/restore com ideias preservadas; tags; aceitar/rejeitar sugestão; archive/trash/restore/delete; Keep/on/off/play; Export com aviso; Restore vazio, merge idêntico, conflito, pacote traversal/corrompido/sem espaço; crash injetado.
- Done when: não existe segundo silo/board, consulta hostil é valor literal, todos os estados vazios/erro têm recuperação, remoção de Keep/delete comprova filesystem antes do sucesso, logs não contêm conteúdo e qualquer falha de restore deixa bytes e registros anteriores íntegros.

#### Decisões e progresso da Phase 3 (2026-08-10)

A fase é grande demais para um slice. Ordem executada, com o que cada slice fecha:

**Slice 1 — CAP-AAT-library (entregue).** Fecha AC-AAT-library-01, -03, -04, -05
e a metade texto/título de -02. Decisões:

1. **`IdeaStatus` como enum, não `String`.** O ciclo de vida virou tipo em
   `storage/library.rs`, com forma de fio `lowercase` idêntica à anterior — o que
   dá casamento exaustivo nas transições sem tocar no contrato da janela.
2. **Uma listagem para as três superfícies.** `list_ideas_in(pool, search,
   status)`; `list_ideas` é o nome do padrão (ativo). Três consultas quase iguais
   fariam o escape de curinga e a busca em lote de tags divergirem entre si.
3. **Tabela de transições explícita.** `transition_allowed` recusa
   lixeira→arquivada (o usuário restaura e arquiva de novo) e a exclusão
   definitiva só é alcançável da lixeira. Pedir o estado em que a ideia já está é
   clique repetido, não erro.
4. **Exclusão apaga o arquivo antes da linha.** Se o `.wav` não puder ser
   removido — player segurando, permissão — a ideia fica intacta e o usuário é
   avisado; o contrário reportaria sucesso sobre áudio ainda em disco
   (AC-AAT-data-01/06). Arquivo ausente conta como concluído.
5. **Entrada manual usa o mesmo `persist_operations`.** Três portas de entrada
   numa biblioteca precisam de uma única resposta a "este clique já aconteceu".
   Ideia manual tem `source_text` nulo: nada foi transcrito nem colado.
6. **Copiar continua no Rust** (`library_copy`). A janela nunca escreve o
   clipboard, aqui como nos dois quick flows.
7. **Um componente para biblioteca/arquivadas/lixeira** (`LibraryWorkspace.tsx`),
   com estado de busca-sem-resultado separado de superfície-vazia: a recuperação
   de um é limpar o filtro, a do outro não existe.
8. **Divergência de path registrada:** o Delta nomeia
   `src/features/library/LibraryWorkspace.test.tsx`, e as asserções de detalhe
   (AC-library-02/-03 na janela) foram para esse mesmo arquivo em vez de um
   `IdeaDetail.test.tsx` novo, para não criar path fora do Delta.

**Slice 2 — CAP-AAT-organize (entregue 2026-08-13).** Fecha a metade
coleção/tags de AC-library-02 e AC-organize-01..05. Decisões:

9. **`storage/search.rs` passa a ser o dono de toda leitura filtrada.** O Delta
   já nomeava o path; `list_ideas_in` virou um caso particular de
   `list_filtered`. Cinco superfícies lendo a mesma tabela por cinco consultas
   quase iguais é como o escape de curinga passa a valer numa e não na outra.
10. **Filtro de data é dia local, convertido para UTC antes do SQL.** As linhas
    são UTC; comparar direto tiraria de "hoje" uma ideia capturada às 22h — que
    num app de captura por voz é o horário que mais importa.
11. **`collection` no filtro é um campo só,** com `all`/`none` reservados. Dois
    campos permitiriam "sem coleção *e* coleção X", um pedido sem significado
    que o boundary teria de recusar de qualquer forma.
12. **Arquivar coleção não toca em ideia nenhuma,** e a associação continua
    visível marcada como arquivada (`CollectionRef.archived`). Por isso
    `collection_name: String` virou `CollectionRef`: um nome não consegue dizer
    "arquivada" sem embutir apresentação no armazenamento.
13. **Coleção arquivada não recebe ideia nova.** Manter o que já está lá é o
    que o AC pede; deixar arquivar dentro de um arquivo morto não é.
14. **Sugestão de organização é proposta, nunca ação,** e passa pelo mesmo
    consentimento por destino do Explicar: mandar o texto de uma ideia para o
    modelo é um envio externo, e não fica mais barato por o botão estar em
    outro lugar.

**Slice 3 — CAP-AAT-data (entregue 2026-08-13).** Fecha AC-data-01..06 no nível
de repositório. Decisões:

15. **Export/restore sem diálogo de arquivo.** O V1 não tem o plugin de dialog e
    o plano proíbe dar filesystem ao frontend. Export grava em
    `%APPDATA%\…\exports\` e mostra o caminho com "Copiar caminho"; restore pede
    o caminho colado. **É uma deviation registrada**, de conveniência e não de
    contrato: o caminho para melhorar é adicionar `tauri-plugin-dialog`, que é
    uma dependência nova e portanto uma decisão do dono.
16. **Conflito de restore compara conteúdo, não `updated_at`/tags/coleção.**
    Esses são exatamente os campos que o usuário muda depois de um backup;
    tratá-los como divergência faria todo segundo restore virar uma parede de
    avisos sobre itens que não têm nada de errado.
17. **Coleção do pacote com nome já existente é reaproveitada,** não duplicada:
    o índice único é NOCASE, e inventar "Produto (2)" seria pior que reusar.
18. **O log de eventos é um enum fechado mais números.** Não existe campo neste
    módulo capaz de guardar uma frase que o usuário escreveu — o requisito
    negativo de AC-data-02 é sustentado pelo tipo, não por revisão.
19. **N-03 do QA (janela entre apagar áudio e apagar linha) permanece,** porque
    a ordem escolhida é a defensável: privacidade primeiro. O que mudou é que
    deixou de ser observável — o playback trata `NotFound` limpando a coluna.

**Pendente na fase:** nada. O smoke de produção dos três roteiros
(`library`, `organize`, `data`) continua sendo do dono.

## Phase 4 — Explicação falada em pt-BR e providers gerenciáveis

- CAP/AC: CAP-AAT-speak e CAP-AAT-providers; AC-AAT-speak-01–05 e AC-AAT-providers-01–04; F3.
- User-visible outcome: Settings apresenta prontidão real de STT/LLM/TTS e gerencia segredos/modelos; Play/Pause/Stop fala a explicação em pt-BR, inclusive texto segmentado, sem perder Copy/Save quando áudio falha.
- Implementation: consolidar traits dos três providers e o model store; implementar Install/Verify/Repair/Remove e testes por amostra fixa; executar primeiro o gate Kokoro/VoiRS no corpus. Somente o candidato aprovado entra no manifest; se reprovar, pausar para registrar o único fallback externo, seu destino/consentimento e sua própria meta antes de implementar pelo mesmo trait.
- Create/modify/reuse/retire: exatamente os paths de CAP-AAT-speak e CAP-AAT-providers no Implementation Delta; nenhum retire.
- Verification: `npm test -- src/features/speak/AudioPlayer.test.tsx src/features/settings/SettingsPage.test.tsx`; `npm run test:rust -- --test tts_playback --test provider_management`; `npm run test:rust -- --test tts_pt_br_gate -- --ignored --nocapture`; `npm run check:rust`; `npm run test:e2e:desktop -- --spec tests/e2e/speak.e2e.ts --spec tests/e2e/providers.e2e.ts`; listening test registrado pelo owner.
- Production-path smoke: vozes/corpus pt-BR; Play/Pause/retomada/Stop; texto longo e falha no segmento; modelo ausente/corrompido/ocupado/sem espaço; áudio temporário após close/restart; create/replace/revoke key; download consentido/checksum/repair/remove; STT local e biblioteca com LLM/TTS/rede desligados.
- Done when: o owner aprova a inteligibilidade e os gates Kokoro, ou um único fallback explícito substitui o candidato; nenhuma falha TTS toca fonte/explicação, nenhum teste de provider envia conteúdo do usuário e nenhum segredo/modelo/trusted mode entra no backup.

#### Decisões e progresso da Phase 4 (2026-08-13)

**CAP-AAT-providers — entregue.** Decisões:

1. **`L-01 resolvida por renomeação.** `SettingsView.tsx` virou
   `SettingsPage.tsx`, o path que o Implementation Delta nomeia em quatro
   capacidades. O componente e o comportamento são os mesmos; o que sai é o
   `capability_delivery_files_missing` que o preflight reportava por um motivo
   que não era de produto.
2. **Teste de provider usa amostra fixa declarada em código** (`LLM_TEST_SAMPLE`),
   exibida na tela antes do botão. O comando `provider_test` recebe apenas qual
   provider testar: não existe parâmetro pelo qual a janela pudesse enviar
   conteúdo do usuário.
3. **Progresso vem do próprio laço de download,** com um `ProgressSink`, e o
   evento carrega três números e um id. Uma barra alimentada por temporizador
   mentiria sobre bytes que não chegaram.
4. **Repair remove antes de instalar,** e por isso o consentimento é checado
   antes de qualquer remoção — um repair recusado no meio teria apagado o modelo
   do usuário.

**CAP-AAT-speak — metade não-gated entregue, metade parada no gate.**

O que está pronto e testado: o boundary `TtsProvider`, a segmentação (com prova
de que nada se perde nem se reordena), a falha parcial que preserva o que já foi
produzido, a regra de que áudio sintetizado nunca vira arquivo Keep, o manifesto
do candidato com os seis gates (`resources/providers/tts.json`), o corpus fixo de
11 itens com o motivo de cada um, e o harness do gate (`tts_pt_br_gate.rs`,
`#[ignore]`).

O que **não** está pronto, deliberadamente:

5. **Nenhum motor de voz foi instalado, e `UnavailableTts` é o estado do
   produto,** não um stub. Ele responde `TtsNotReady` com a frase acionável, e é
   exatamente por ele que AC-AAT-speak-04 é exercido de verdade em vez de
   simulado.
6. **O player não desenha transporte.** Um Play/Pause/Stop que não pode produzir
   áudio é uma promessa que o app não cumpre; a superfície honesta é a que diz
   por quê. O transporte entra junto com a entrega de áudio por segmento, quando
   houver motor.
7. **A decisão é do dono e é a pausa que o próprio plano prevê.** Instalar o
   candidato Kokoro/VoiRS significa uma dependência Rust pesada numa máquina cujo
   coordenador de build já recusa por RAM e disco; o caminho alternativo do plano
   é registrar um único fallback externo, rotulado e consentido. AC-AAT-speak-01
   e -03 não fecham sem essa escolha.

## Phase 5 — Fidelidade, acessibilidade, budgets e instalador validado

- CAP/AC: CAP-AAT-experience; AC-AAT-experience-01–07; F2, F7 e F8.
- User-visible outcome: todas as superfícies seguem o caderno técnico claro e as interações binding, funcionam por teclado/leitor, recompõem em janela ampla/estreita, deixam esperas canceláveis e são distribuídas num NSIS que preserva dados em upgrade.
- Implementation: aplicar tokens/CSS final e feedback compartilhado, eliminar demo toggle/CDN, completar foco/ARIA/reduced motion/responsive e asserts de concorrência; medir os três budgets no executável normal; executar regressão completa, bundle protegido, verificação e lifecycle instalado.
- Create/modify/reuse/retire: exatamente os paths de CAP-AAT-experience no Implementation Delta; nenhum retire.
- Verification: `npm test`; `npm run test:rust`; `npm run check:rust`; `npm run test:e2e:desktop`; `npm run benchmark:windows`; `npm run build:dry-run`; `npm run build:desktop`; `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-windows-bundle.ps1`; `aioson prototype:check . --feature=aioson-audiotext --strict`.
- Production-path smoke: 41 interações do manifesto e cinco deviations; todos os estados; teclado completo/foco/leitor/contraste/reduced motion/offline; viewports binding e resize real; 30 amostras warm do overlay/STT/TTS; dois hotkeys concorrentes e duplo Save; instalação limpa, upgrade, uninstall, Play fechado e app instalado sem rede.
- Done when: os 48 ACs passam, p95 e responsividade estão registrados no perfil de referência, o build monitorado nunca viola os pisos de memória, o installer verificado preserva app-data e nenhuma publicação é feita sem assinatura/canal definidos.

### Phase 5b — Titlebar própria (decisão do owner, 2026-08-10)

Adicionado depois da aprovação do plano. Não altera nenhum `CAP-*`/`AC-*`: é a
mesma chrome persistente da Phase 1 assumindo o espaço que hoje pertence à
decoração nativa do Windows. Fica na Phase 5 porque é fidelidade visual e
acessibilidade, não uma capacidade nova, e porque exige o app instalado para ser
verificada.

- **Motivo:** a `.titlebar` do app já ocupa 64 px logo abaixo da barra nativa do
  Windows. São duas barras empilhadas fazendo o mesmo trabalho; unificá-las
  devolve altura útil à biblioteca e é onde a navegação principal cabe
  naturalmente.
- **Escopo:** `decorations: false` em `src-tauri/tauri.conf.json`;
  `data-tauri-drag-region` na faixa arrastável; minimizar / maximizar-restaurar /
  fechar próprios, com "fechar" mantendo o processo no tray como hoje;
  double-click maximiza e restaura; a navegação (Biblioteca, Arquivadas, Lixeira,
  Coleções, Configurações) migra do rail lateral para a titlebar, e o rail passa
  a carregar só o índice de providers ou desaparece.
- **Riscos que a verificação precisa cobrir, não presumir:**
  - Snap Layouts do Windows 11 deixam de funcionar sem a decoração nativa a menos
    que o botão de maximizar responda ao hover da forma esperada; se o custo for
    alto, manter Snap por atalho (`Win+Seta`) é uma degradação aceitável **se
    registrada**, não silenciosa.
  - a área de arrasto precisa excluir cada botão, senão arrastar dispara o clique;
  - foco e ordem de tabulação atravessam titlebar → rail → workspace sem armadilha,
    e os três botões de janela têm nome acessível (AC-AAT-experience-01/02);
  - a titlebar segue o tema claro/escuro como o resto da janela;
  - as 41 interações do manifesto do protótipo continuam alcançáveis; a navegação
    mudou de lugar, não de comportamento.
- **Verification:** `npm test`; `npm run test:e2e:desktop`;
  `aioson prototype:check . --feature=aioson-audiotext --strict`; smoke no app
  instalado com minimizar/maximizar/restaurar/fechar-para-tray, double-click,
  arrasto entre monitores de DPI diferente e Snap.
- **Gate:** é uma deviation do protótipo aprovado (F7) já registrada no PRD.
  Entra depois da Phase 1 estar verde no app real — não antes, porque uma janela
  sem decoração que falhe ao arrastar deixa o app sem chrome nenhuma.

## Explicit exclusions preserved

- Não adicionar workspace/board/Kanban, sync/cloud, colaboração, mobile, macOS/Linux, conta, auth ou integração Play.
- Não adicionar clipboard monitor, gravação contínua, wake word, push-to-talk, STT remoto, múltiplos providers por categoria ou roteamento automático.
- Não adicionar LLM local, ferramentas/agentes, execução de texto, busca semântica, embeddings, clusters ou organização automática opaca.
- Não adicionar editor de áudio, reunião/diarização, clonagem de voz, áudio TTS em Keep, criptografia própria de backup ou auto-updater.
- Não criar servidor backend, acesso direto do frontend ao filesystem/shell/segredo nem harness que substitua o executável normal como prova final.

## Handoff readiness

- Gate de início da Phase 1: manter PRD/Sheldon/prototype current, confirmar que todos os paths `create` continuam ausentes e executar `npm run build:dry-run` assim que o coordenador existir.
- Ordem de implementação: Phase 1 → Phase 2 → Phase 3 → Phase 4 → Phase 5; não iniciar a seguinte sem testes e smoke real da anterior.
- Build rule: nenhuma compilação pesada paralela e nenhum comando bruto. O coordenador é criado antes do scaffold e permanece o único entry point de build/test/dev/bundle para DEV e QA.
- Pause condition: somente o listening gate Kokoro/fallback pode exigir decisão do owner; falha técnica normal permanece recuperável dentro da fase.
- Release: installer local verificado é saída de engenharia; assinatura Authenticode e canal de distribuição são externos e não autorizam auto-update ou publicação automática.
