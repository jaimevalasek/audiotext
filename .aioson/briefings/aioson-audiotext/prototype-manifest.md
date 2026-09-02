---
feature: aioson-audiotext
status: approved
identity: none
design_skill: none
prototype_mode: canonical-briefing
updated_at: 2026-08-09
approved_at: 2026-08-09T05:18:14.401Z
---

# Manifesto do protótipo — AIOSON AudioText

> **Mock only — refresh resets, no backend.** Este protótipo demonstra o contrato visual, os fluxos, as interações e os estados do produto. Ele não grava áudio real, não registra atalhos globais, não lê o clipboard do sistema, não chama STT/LLM/TTS e não comprova integração Rust.

## Visual direction

- **Tese:** um caderno de voz local em que cada fala percorre um trilho visível até virar texto durável, pesquisável e reutilizável.
- **Direção:** intent-first, pois o projeto ainda não possui `design_skill` ou `identity.md` escolhidos.
- **Material:** papel técnico claro, tinta escura, azul para compreensão/organização e coral exclusivamente para voz/gravação.
- **Antiobjetivos:** dashboard genérico de IA; parede de cards; neon/glow; gradientes decorativos; visual de editor profissional de áudio; organização automática opaca.
- **Signature move:** o **trilho do pensamento** conecta origem, waveform, transcrição bruta, texto final, tags e memória recente. Marcas `VO`, `CL` e `TX` mantêm a provenance legível em todas as listas.
- **Decisão de densidade:** biblioteca em linhas editoriais e painéis laterais de índice, não em mosaico de cards equivalentes.

## Screen inventory

| Core object | Route / surface | Management surface | Reachable states |
|---|---|---|---|
| Capture job | ações globais simuladas, `Alt+1`, overlay de gravação, transcrição e resultado | iniciar, parar, cancelar com confirmação própria, tentar novamente, editar, copiar, salvar, copiar e salvar, gravar de novo e descartar | recording, transcribing, ready, cancelled e failed |
| Audio asset | overlay de gravação/resultado, detalhe da ideia e retenção em `#/settings` | áudio temporário, descarte padrão, Keep por item e escolha de retenção por sete dias | in-memory, discarded e retained; corrupção/erro representado no retry da captura |
| Idea | `#/library`, `#/idea/{id}`, `#/archive` e `#/trash` | criar texto, abrir detalhe, editar, copiar, buscar, filtrar, arquivar, restaurar, mover à lixeira e excluir definitivamente | populated, empty, loading, saved, archived, trashed, missing, error e permission-denied |
| Explanation job | ação global simulada, `Alt+2`, preview/consentimento, geração, resposta e player | revisar fonte, consentir, cancelar, tentar novamente, gerar outra versão, play/pause/stop, copiar e salvar | awaiting-consent, generating, ready, speaking, paused, stopped e failed |
| Provider profile | resumo no rail e `#/settings` | testar, gerenciar, verificar modelo, configurar credencial e observar destino/status | ready, validation-pending e failed/degraded por mensagens de recuperação |
| Collection | `#/collections`, filtro da biblioteca e seletor no detalhe | criar, renomear, aplicar a uma ideia, arquivar e restaurar | active, archived, empty e duplicate-name error |
| Tag | detalhe da ideia, linhas da biblioteca e busca textual | criar/aplicar/remover por edição, pesquisar e preservar como metadado | present, empty e edited; merge global permanece fora deste protótipo |
| App/tray chrome | titlebar, rail responsivo e ações de janela simuladas | abrir os dois fluxos, navegar, minimizar/fechar mantendo tray e recuperar pelos settings | active, minimized-to-tray e narrow/mobile navigation |

## Core interactions

- `capture.open` — botão coral ou Alt+1 abre gravação com indicador inequívoco, microfone, duração e nível.
- `capture.stop` — encerra a gravação simulada e atravessa o estado de transcrição antes do resultado.
- `capture.cancel` — confirmação desenhada no sistema descarta áudio temporário sem criar item.
- `capture.processing-cancel` — interrupção da transcrição conduz a erro recuperável, preservando o retry.
- `capture.retry` — tenta a mesma transcrição novamente ou inicia nova gravação.
- `capture.edit` — resultado editável não altera a transcrição bruta preservada.
- `capture.copy` — copia somente o texto final e fecha o fluxo rápido.
- `capture.save` — cria uma ideia na biblioteca e abre seu detalhe.
- `capture.copy-save` — combina cópia e persistência com uma confirmação única.
- `audio.retention` — settings alterna descarte após transcrição ou retenção por sete dias.
- `audio.keep` — detalhe permite manter ou descartar o áudio do item sem mudar seu texto.
- `explain.open` — botão azul ou Alt+2 lê um texto seed uma única vez e mostra o preview.
- `explain.preview-consent` — expõe fonte, destino externo e opção de lembrar consentimento.
- `explain.generate` — atravessa estado de geração e preserva fonte e derivado separadamente.
- `explain.cancel-retry` — cancelamento demonstra falha recuperável e retry idempotente.
- `explain.playback-toggle` — play/pause altera progresso e estado do player pt-BR.
- `explain.playback-stop` — encerra e reinicia a posição do playback.
- `explain.regenerate` — volta ao preview para ajustar a fonte e gerar outra versão.
- `explain.copy` — copia apenas a explicação derivada.
- `explain.save` — cria uma ideia de origem Clipboard com a fonte relacionada.
- `idea.search-filter` — busca título, texto, fonte e tags; origem e coleção refinam o resultado.
- `idea.open` — linha, teclado ou resultado recém-criado abre o detalhe próprio.
- `idea.create-manual` — modal do sistema cria um texto sem exigir áudio.
- `idea.edit` — título, texto, coleção, tags e Keep mutam o estado simulado.
- `idea.copy` — copia o texto final sem misturá-lo à fonte.
- `idea.archive` — remove a ideia do foco e a mantém recuperável.
- `idea.restore` — restaura itens arquivados ou na lixeira.
- `idea.trash` — move explicitamente para a lixeira.
- `idea.delete-permanent` — confirmação própria exclui o item do estado em memória.
- `collection.create` — modal cria coleção com nome e cor, bloqueando nome duplicado.
- `collection.rename` — altera nome e cor sem mover silenciosamente as ideias.
- `collection.archive-restore` — alterna ciclo de vida preservando os itens vinculados.
- `collection.filter` — filtra a biblioteca sem criar outro silo.
- `tag.edit` — edição por lista separada por vírgulas cria e remove tags do item.
- `settings.hotkey-test` — detecta combinação repetida e o conflito conhecido com Ctrl+Shift+C.
- `settings.microphone-test` — confirma device e nível simulados.
- `provider.test-manage` — testa fronteira e abre gestão/verificação sem depender do Play.
- `settings.privacy` — trusted mode continua opt-in e nunca habilita monitoramento contínuo.
- `library.export` — demonstra o início de um backup local recuperável.
- `demo.state-toggle` — alterna loading, empty, error, permission-denied e populated.
- `keyboard.navigation` — Alt+1, Alt+2, Esc, Enter e Space exercitam fluxos sem depender do mouse.

## State coverage

- O seletor **Estado demonstrado** torna loading, vazio, erro recuperável, permissão negada e conteúdo preenchido diretamente acessíveis.
- Captura demonstra recording, transcribing, ready, cancel com descarte, erro sem item parcial e retry.
- Explicação demonstra preview, consentimento, generating, ready, speaking/paused/stopped, erro, retry e fonte preservada.
- Biblioteca demonstra busca sem resultados, ideia ausente, archive/restore, lixeira, exclusão definitiva e confirmação por toast com `aria-live`.
- Settings demonstra conflito de atalhos, microfone disponível, provider pronto, TTS ainda a validar, consentimento, retenção e export.
- Nenhuma sugestão inteligente move, arquiva ou exclui uma ideia automaticamente.

## Responsive behavior

- **Desktop amplo (`>= 1041 px`):** rail com labels e providers, biblioteca editorial + índice da memória, detalhe em documento + propriedades.
- **Desktop estreito (`721–1040 px`):** rail compacto, índice e propriedades recompostos abaixo do conteúdo principal.
- **Viewport estreito (`<= 720 px`):** navegação fixa inferior com labels, titlebar reduzida, overlays como sheet inferior, listas e settings em uma coluna.
- Search e coleção ocupam linhas próprias no mobile; overlays desativam blur de fundo para reduzir custo; nenhuma ação Core depende de hover.
- O controle de estados vira um botão circular compacto no mobile para não cobrir campos e ações.

## Accessibility

- Landmarks semânticos, labels visíveis ou `sr-only`, `aria-label` nas ações icon-only, `aria-live` para status e dialogs com `aria-modal`.
- Ordem de tab acompanha a leitura; controles usam elementos nativos e linhas de ideia aceitam Enter/Space.
- Focus ring de 3 px, estados combinando texto, forma e cor, e contraste preservado sobre os únicos efeitos.
- Movimento de entrada/live usa transform/opacity; toda animação possui fallback global em `prefers-reduced-motion`.
- Fontes são stacks locais reais; nenhum asset, fonte ou serviço externo é necessário.

## Quality evidence

- `prototype.html` possui aproximadamente 84 KB, abaixo do limite de 2 MB.
- JavaScript inline validado por `node:vm.Script` sem erro de sintaxe.
- Dois percursos automatizados em Chrome real cobriram captura → transcrição → Copy & Save → detalhe; CRUD/archive/restore/trash/delete; texto manual; coleção; conflito de hotkey; clipboard → explicação → playback → Save; cancelamentos; retries e todos os estados demonstráveis.
- Os percursos observaram zero `pageerror`; playback avançou, provenance do clipboard permaneceu visível e exclusão removeu o item.
- Inspeção de layout em `1440×900`, `760×820` e `390×844` encontrou `scrollWidth === clientWidth` no documento e workspace, sem overflow horizontal.
- Inspeção visual real foi feita em Chrome a `1440×900` para Biblioteca e overlay de consentimento e a `390×844` para captura e Settings.
- A inspeção encontrou o seletor de coleção comprimindo a busca e o controle de estados cobrindo conteúdo no mobile; ambos foram reparados no passe de qualidade.
- Scan estático não encontrou rede, iframe, script/style externo, `fetch`, XHR, `alert`, `confirm` ou `prompt`.
- A grade de fundo carrega o material de caderno; o blur existe apenas durante modal desktop e é removido no mobile. Pulsos e waveform explicam gravação ativa, não decoração.
- Swap, squint, signature, token, responsive, contrast, interaction-state e reduced-motion checks foram confrontados após a completude funcional.
- `aioson verify:artifact --kind=visual` retornou **OK**, com avisos consultivos de 39% de aderência detectada a tokens e 102 medidas fora da grade de 4 px. A identidade continua explicitamente `none`; consolidar tokens/rhythm antes da escolha visual do owner criaria falsa autoridade.

## Limitations

- Gravação, waveform, STT, clipboard, LLM, TTS, playback, keyring, filesystem, tray, atalhos globais, export e providers são simulações no browser.
- Refresh restaura os dados seed; nenhum comportamento demonstrado comprova persistência, privacidade, latência ou integração backend.
- A direção visual é intent-first e não substitui uma futura escolha explícita de design skill/identity pelo owner.
- O HTML não valida qualidade STT/TTS pt-BR, consumo de RAM/disco, installer, assinatura ou permissões reais do Windows.
- O limite máximo de duração, o adapter concreto do endpoint LLM compatível e os critérios finais do spike Kokoro pt-BR permanecem downstream; toggle com Stop/Cancel e descarte do áudio após transcrição com Keep por item já foram confirmados pelo owner na rodada 1.
